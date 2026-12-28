//! The show: auto-pilot.
//!
//! The live render in one place: track the deck, match the playing track to the
//! set, resolve the active cut (a reading + timeline), draw the frame on air,
//! and fire the queued cues when the deck crosses their moment anchors — never
//! on a wall clock.
//!
//! The show is a service: a [`ShowState`] snapshot (on air, queue, matched,
//! next, track, hands) and commands ([`Show::queue`], [`Show::take_now`], and
//! the hands — [`Show::set_shot`], [`Show::set_band`], [`Show::set_opacity`]).
//! A show can go live with nothing prepared ([`Show::empty`]): an empty set and
//! no cuts draw a fallback (a default reading cycling the core vizzes) until a
//! track matches a prepared set, so the room or an empty deck is never black.

use std::collections::BTreeMap;

use rend3r::{
    draw, Action, BeatGrid, Cue, CueQueue, Energy, Follow, FollowKind, Frame, Look, Moment,
    MomentKind, Patch, Reading, Section, Set, SetEntry, Size, Span, Timeline, Track, Transition,
    TransitionKind,
};

use crate::deck::DeckWatcher;

/// A cut: the reading + timeline the show resolves for a matched track. The
/// same inputs the offline renderer draws, reused live.
#[derive(Debug, Clone, PartialEq)]
pub struct Cut {
    pub reading: Reading,
    pub timeline: Timeline,
}

impl Cut {
    /// A cut that always draws `look` over `reading`: a one-section timeline.
    pub fn single(reading: Reading, look: Look) -> Self {
        Cut {
            reading,
            timeline: single_look_timeline(&look),
        }
    }
}

/// The phone's shot hand: which band of the frame is on air.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Shot {
    /// The top half of the frame.
    Top,
    /// The middle band of the frame.
    Mid,
    /// No crop: the full frame.
    Off,
}

/// The phone's band hand: which energy band the on-air look follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Band {
    Low,
    High,
    /// Off: the look keeps its own follow.
    Off,
}

impl Band {
    /// The follow kind this band forces, `None` for off (the look's own follow).
    fn follow_kind(self) -> Option<FollowKind> {
        match self {
            Band::Low => Some(FollowKind::Low),
            Band::High => Some(FollowKind::High),
            Band::Off => None,
        }
    }
}

/// The phone's hands: shot / band / opacity.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Hands {
    pub shot: Shot,
    pub band: Band,
    /// 1.0 full, 0.0 black.
    pub opacity: f32,
}

impl Default for Hands {
    fn default() -> Self {
        Hands {
            shot: Shot::Off,
            band: Band::Off,
            opacity: 1.0,
        }
    }
}

/// A matched track and its look, as the state API reports it.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Matched {
    pub title: String,
    pub viz: String,
    pub patch: String,
}

impl Matched {
    fn from_entry(entry: &SetEntry) -> Self {
        Matched {
            title: entry.track.title.clone(),
            viz: entry.viz.clone(),
            patch: entry.patch.name.clone(),
        }
    }
}

/// The show's state snapshot: what the state API answers.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ShowState {
    /// The action currently on air (a look or a blackout).
    pub on_air: Action,
    /// The queued cues still waiting to fire, in queue order.
    pub queue: Vec<Cue>,
    /// The matched track and its look, `None` when the deck's track is not in
    /// the set.
    pub matched: Option<Matched>,
    /// The next track in the set and its look, `None` at the end.
    pub next: Option<Matched>,
    pub hands: Hands,
    /// The deck's playback position, seconds into the track.
    pub position: f32,
    /// The deck's reported track identity, before set matching, `None` when
    /// the deck is empty. The deck watch reads this; `matched` is the set's
    /// resolution of it.
    pub track: Option<Track>,
    /// The deck's live tempo in BPM (0 when silent).
    pub bpm: f32,
}

/// The show: auto-pilot over a deck and a set.
pub struct Show<D: DeckWatcher> {
    set: Set,
    deck: D,
    /// One cut per set entry, aligned by index.
    cuts: Vec<Cut>,
    size: Size,
    hands: Hands,
    /// The on-air override: `None` draws the active cut's timeline; `Some`
    /// draws that action (a cue fired, or take-now).
    on_air: Option<Action>,
    /// Queued cues, in queue order.
    pending: Vec<Cue>,
    /// `pending` armed against the active reading.
    armed: CueQueue,
    /// The matched set index, `None` when the deck's track is not in the set.
    matched: Option<usize>,
    /// The fallback cut: drawn when nothing is matched (no set, no track, or
    /// a track the set has no look for).
    fallback: Cut,
    /// The live clock the fallback follows (the mic), last tick time.
    now: f32,
}

impl<D: DeckWatcher> Show<D> {
    /// A show over a deck and a set, with one cut per set track (aligned by
    /// index) and an output size.
    pub fn new(set: Set, deck: D, cuts: Vec<Cut>, size: Size) -> Self {
        let mut show = Show {
            set,
            deck,
            cuts,
            size,
            hands: Hands::default(),
            on_air: None,
            pending: Vec::new(),
            armed: CueQueue::default(),
            matched: None,
            fallback: fallback_cut(),
            now: 0.0,
        };
        show.sync();
        show
    }

    /// A show that goes live with nothing prepared: an empty set, no cuts, and
    /// the fallback on air until the deck matches a set (or forever, on the
    /// mic). This is the go-live path the app opens into.
    pub fn empty(deck: D, size: Size) -> Self {
        Show::new(Set::empty(), deck, Vec::new(), size)
    }

    /// Advance the deck to `now`, match, and fire the cues the deck has reached.
    /// Returns the cues fired, in queue order.
    pub fn tick(&mut self, now: f32) -> Vec<Cue> {
        self.now = now;
        self.deck.advance(now);
        self.sync();
        let fired = self.armed.poll(self.deck.state().position);
        for cue in &fired {
            self.on_air = Some(cue.action.clone());
        }
        self.pending.retain(|c| !fired.contains(c));
        fired
    }

    /// Draw the frame on air at the deck's position, with the hands applied.
    pub fn frame(&self) -> Frame {
        let mut frame = match &self.on_air {
            Some(Action::Blackout) => black_frame(self.size),
            Some(Action::Look { viz, patch }) => {
                let look = self.look_for_override(viz, patch);
                match self.matched.and_then(|i| self.cuts.get(i)) {
                    Some(cut) => {
                        let t = self.deck.state().position;
                        draw(t, &cut.reading, &single_look_timeline(&look), self.size)
                    }
                    // A look taken with nothing matched still draws, over the
                    // fallback reading: go-live lets you take a look on air
                    // before any set is prepared.
                    None => {
                        let t = self.fallback_time();
                        draw(
                            t,
                            &self.fallback.reading,
                            &single_look_timeline(&look),
                            self.size,
                        )
                    }
                }
            }
            None => match self.matched.and_then(|i| self.cuts.get(i)) {
                Some(cut) => {
                    let t = self.deck.state().position;
                    let timeline = timeline_with_band(&cut.timeline, self.hands.band);
                    draw(t, &cut.reading, &timeline, self.size)
                }
                // Nothing matched: the fallback (a default reading cycling the
                // core vizzes) is on air.
                None => self.fallback_frame(),
            },
        };
        frame = apply_shot(frame, self.hands.shot);
        apply_opacity(&mut frame, self.hands.opacity);
        frame
    }

    /// Queue a cue. Returns `false` when there is no active reading or the
    /// cue's anchor has no moment left to cross (so it can never fire).
    pub fn queue(&mut self, cue: Cue) -> bool {
        let Some(reading) = self.active_reading() else {
            return false;
        };
        let position = self.deck.state().position;
        if cue.fire_at(reading, position).is_none() {
            return false;
        }
        self.pending.push(cue);
        self.rearm();
        true
    }

    /// Take an action on air right now.
    pub fn take_now(&mut self, action: Action) {
        self.on_air = Some(action);
    }

    /// Take the next queued cue on air right now, removing it from the queue.
    /// Returns `false` when the queue is empty (nothing to take).
    pub fn take_next(&mut self) -> bool {
        let Some(cue) = self.pending.first().cloned() else {
            return false;
        };
        self.on_air = Some(cue.action);
        self.pending.remove(0);
        self.rearm();
        true
    }

    /// Set the shot hand.
    pub fn set_shot(&mut self, shot: Shot) {
        self.hands.shot = shot;
    }

    /// Set the band hand.
    pub fn set_band(&mut self, band: Band) {
        self.hands.band = band;
    }

    /// Set the opacity hand, clamped to `0.0..=1.0`.
    pub fn set_opacity(&mut self, opacity: f32) {
        self.hands.opacity = opacity.clamp(0.0, 1.0);
    }

    /// The show's state snapshot.
    pub fn state(&self) -> ShowState {
        let (matched, next) = self.matched_next();
        let deck = self.deck.state();
        ShowState {
            on_air: self.effective_on_air(),
            queue: self.pending.clone(),
            matched,
            next,
            hands: self.hands,
            position: deck.position,
            track: deck.track,
            bpm: deck.bpm,
        }
    }

    /// Re-match and, when the track changed, reset on-air to auto-pilot and
    /// re-arm the queue against the new reading.
    fn sync(&mut self) {
        let new_matched = self.match_index();
        if new_matched != self.matched {
            self.matched = new_matched;
            self.on_air = None;
            self.rearm();
        }
    }

    fn match_index(&self) -> Option<usize> {
        let state = self.deck.state();
        let track = state.track.as_ref()?;
        self.set.tracks.iter().position(|e| e.track == *track)
    }

    /// The reading of the matched cut, `None` when nothing matched.
    fn active_reading(&self) -> Option<&Reading> {
        self.matched
            .and_then(|i| self.cuts.get(i))
            .map(|cut| &cut.reading)
    }

    /// Re-arm `pending` against the active reading at the deck's position,
    /// dropping cues whose anchor has no moment left.
    fn rearm(&mut self) {
        let Some(reading) = self.active_reading().cloned() else {
            self.armed = CueQueue::default();
            return;
        };
        let position = self.deck.state().position;
        self.pending
            .retain(|cue| cue.fire_at(&reading, position).is_some());
        self.armed = CueQueue::arm(self.pending.clone(), &reading, position);
    }

    fn matched_entry(&self) -> Option<&SetEntry> {
        self.matched.and_then(|i| self.set.tracks.get(i))
    }

    fn matched_next(&self) -> (Option<Matched>, Option<Matched>) {
        let matched = self.matched_entry().map(Matched::from_entry);
        let next = self
            .matched
            .and_then(|i| self.set.tracks.get(i + 1))
            .map(Matched::from_entry);
        (matched, next)
    }

    fn effective_on_air(&self) -> Action {
        match &self.on_air {
            Some(action) => action.clone(),
            None => self
                .matched_entry()
                .map(|entry| Action::Look {
                    viz: entry.viz.clone(),
                    patch: entry.patch.name.clone(),
                })
                .unwrap_or_else(|| {
                    let look = self.fallback_look();
                    Action::Look {
                        viz: look.viz,
                        patch: look.patch.name,
                    }
                }),
        }
    }

    /// The time into the fallback cycle the fallback draws at (the mic clock).
    fn fallback_time(&self) -> f32 {
        self.now.rem_euclid(fallback_cycle())
    }

    /// The fallback look on air at the current cycle time.
    fn fallback_look(&self) -> Look {
        let t = self.fallback_time();
        let step = (t / FALLBACK_STEP).floor() as usize % FALLBACK_VIZS.len();
        Look {
            viz: FALLBACK_VIZS[step].to_string(),
            patch: Patch {
                name: "fallback".to_string(),
                values: BTreeMap::new(),
            },
            follow: Follow {
                by: FollowKind::Moments,
                amount: 1.0,
            },
        }
    }

    /// Draw the fallback frame: the cycling core vizzes, following the band hand.
    fn fallback_frame(&self) -> Frame {
        let t = self.fallback_time();
        let timeline = timeline_with_band(&self.fallback.timeline, self.hands.band);
        draw(t, &self.fallback.reading, &timeline, self.size)
    }

    /// The look for an on-air override: the cue's viz + patch, following the
    /// band hand (or the moments when the band hand is off).
    fn look_for_override(&self, viz: &str, patch: &str) -> Look {
        Look {
            viz: viz.to_string(),
            patch: Patch {
                name: patch.to_string(),
                values: BTreeMap::new(),
            },
            follow: Follow {
                by: self.hands.band.follow_kind().unwrap_or(FollowKind::Moments),
                amount: 1.0,
            },
        }
    }
}

/// Seconds the fallback shows each core viz before cycling to the next.
const FALLBACK_STEP: f32 = 8.0;
/// The core vizzes the fallback cycles through, in order.
const FALLBACK_VIZS: [&str; 3] = ["loom", "sand", "wave"];

/// The fallback's cycle length: one full pass through the core vizzes.
fn fallback_cycle() -> f32 {
    FALLBACK_VIZS.len() as f32 * FALLBACK_STEP
}

/// The fallback cut: a default reading and a timeline that cycles the core
/// vizzes forever. This is what go-live draws when nothing is prepared and no
/// track matches — the room's (or an empty deck's) signal, never black.
fn fallback_cut() -> Cut {
    Cut {
        reading: fallback_reading(),
        timeline: fallback_timeline(),
    }
}

/// The fallback's default reading: a sine energy series over the full cycle,
/// a steady 120 bpm grid, and a phrase/build/drop/breakdown in each viz's
/// segment, so each viz in the cycle follows a live signal.
fn fallback_reading() -> Reading {
    let hz = 20.0;
    let n = (fallback_cycle() * hz) as usize;
    let band = |i: usize, f: f32, p: f32| {
        (0.3 + 0.5 * ((i as f32 / hz) * f + p).sin().abs()).clamp(0.0, 1.0)
    };
    let low: Vec<f32> = (0..n).map(|i| band(i, 0.7, 0.0)).collect();
    let mid: Vec<f32> = (0..n).map(|i| band(i, 1.3, 1.0)).collect();
    let high: Vec<f32> = (0..n)
        .map(|i| (0.1 + 0.6 * (i as f32 / hz * 2.1).sin().abs().powf(3.0)).clamp(0.0, 1.0))
        .collect();
    let full: Vec<f32> = (0..n)
        .map(|i| 0.3 * low[i] + 0.4 * mid[i] + 0.3 * high[i])
        .collect();

    let bpm = 120.0;
    let beat = 60.0 / bpm;
    let mut moments = Vec::new();
    for seg in 0..FALLBACK_VIZS.len() {
        let base = seg as f32 * FALLBACK_STEP;
        moments.push(Moment {
            kind: MomentKind::Phrase,
            time: base,
        });
        moments.push(Moment {
            kind: MomentKind::Build,
            time: base + FALLBACK_STEP * 0.375,
        });
        moments.push(Moment {
            kind: MomentKind::Drop,
            time: base + FALLBACK_STEP * 0.5,
        });
        moments.push(Moment {
            kind: MomentKind::Breakdown,
            time: base + FALLBACK_STEP * 0.75,
        });
    }

    Reading {
        energy: Energy {
            hz,
            low,
            mid,
            high,
            full,
        },
        moments,
        hot_cues: vec![],
        beat_grid: BeatGrid {
            bpm,
            beats: (0..)
                .map(|i| i as f32 * beat)
                .take_while(|&t| t <= fallback_cycle())
                .collect(),
        },
    }
}

/// The fallback timeline: one section per core viz, in cycle order.
fn fallback_timeline() -> Timeline {
    Timeline {
        sections: FALLBACK_VIZS
            .iter()
            .enumerate()
            .map(|(i, viz)| Section {
                span: Span::new(i as f32 * FALLBACK_STEP, (i + 1) as f32 * FALLBACK_STEP),
                look: Look {
                    viz: (*viz).to_string(),
                    patch: Patch {
                        name: "fallback".to_string(),
                        values: BTreeMap::new(),
                    },
                    follow: Follow {
                        by: FollowKind::Moments,
                        amount: 1.0,
                    },
                },
                transition: Transition {
                    kind: TransitionKind::Cut,
                    duration: 0.0,
                },
            })
            .collect(),
    }
}

/// A black frame (blackout).
fn black_frame(size: Size) -> Frame {
    let mut frame = Frame::new(size);
    frame.fill([0, 0, 0, 0xFF]);
    frame
}

/// A one-section timeline that always draws `look`.
fn single_look_timeline(look: &Look) -> Timeline {
    Timeline {
        sections: vec![Section {
            span: Span::new(0.0, f32::MAX),
            look: look.clone(),
            transition: Transition {
                kind: TransitionKind::Cut,
                duration: 0.0,
            },
        }],
    }
}

/// Clone a timeline with every section's follow forced to `band`, or the
/// original when the band hand is off.
fn timeline_with_band(timeline: &Timeline, band: Band) -> Timeline {
    let Some(follow) = band.follow_kind() else {
        return timeline.clone();
    };
    Timeline {
        sections: timeline
            .sections
            .iter()
            .map(|section| {
                let mut section = section.clone();
                section.look.follow.by = follow;
                section
            })
            .collect(),
    }
}

/// Crop the frame to `shot` (Off returns the frame unchanged).
fn apply_shot(frame: Frame, shot: Shot) -> Frame {
    let (x0, y0, x1, y1) = match shot {
        Shot::Top => (0.0, 0.0, 1.0, 0.5),
        Shot::Mid => (0.0, 0.25, 1.0, 0.75),
        Shot::Off => return frame,
    };
    crop(&frame, x0, y0, x1, y1)
}

/// Nearest-neighbor crop of a normalized rect into a frame of the same size.
fn crop(src: &Frame, x0: f32, y0: f32, x1: f32, y1: f32) -> Frame {
    let mut out = Frame::new(src.size);
    let w = src.size.width as f32;
    let h = src.size.height as f32;
    for oy in 0..src.size.height {
        for ox in 0..src.size.width {
            let sx = ((x0 + (ox as f32 / w) * (x1 - x0)) * w).min(w - 1.0) as u32;
            let sy = ((y0 + (oy as f32 / h) * (y1 - y0)) * h).min(h - 1.0) as u32;
            let si = ((sy * src.size.width + sx) as usize) * 4;
            let di = ((oy * src.size.width + ox) as usize) * 4;
            out.pixels[di..di + 4].copy_from_slice(&src.pixels[si..si + 4]);
        }
    }
    out
}

/// Scale the frame's brightness by the opacity hand (a no-op at 1.0).
fn apply_opacity(frame: &mut Frame, opacity: f32) {
    if opacity >= 1.0 {
        return;
    }
    let k = opacity.clamp(0.0, 1.0);
    for px in frame.pixels.as_chunks_mut::<4>().0 {
        px[0] = (px[0] as f32 * k).round() as u8;
        px[1] = (px[1] as f32 * k).round() as u8;
        px[2] = (px[2] as f32 * k).round() as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deck::{DeckScript, DeckState, Mic, Simulated};
    use rend3r::{Anchor, BeatGrid, Energy, Moment, MomentKind, Track, CDB_PLAYLIST_FIXTURE};

    const SIZE: Size = Size::new(16, 16);

    fn reading() -> Reading {
        Reading {
            energy: Energy {
                hz: 20.0,
                low: vec![0.5; 4],
                mid: vec![0.5; 4],
                high: vec![0.5; 4],
                full: vec![0.5; 4],
            },
            moments: vec![Moment {
                kind: MomentKind::Drop,
                time: 32.0,
            }],
            hot_cues: vec![],
            beat_grid: BeatGrid {
                bpm: 126.0,
                beats: vec![0.0, 60.0 / 126.0],
            },
        }
    }

    fn loom_timeline() -> Timeline {
        Timeline {
            sections: vec![Section {
                span: Span::new(0.0, 100.0),
                look: Look {
                    viz: "loom".to_string(),
                    patch: Patch {
                        name: "the look".to_string(),
                        values: BTreeMap::new(),
                    },
                    follow: Follow {
                        by: FollowKind::Moments,
                        amount: 1.0,
                    },
                },
                transition: Transition {
                    kind: TransitionKind::Cut,
                    duration: 0.0,
                },
            }],
        }
    }

    fn cut() -> Cut {
        Cut {
            reading: reading(),
            timeline: loom_timeline(),
        }
    }

    fn boogie_script() -> DeckScript {
        DeckScript {
            track_id: 1,
            bpm: 126.0,
            duration: 80.0,
            title: "Boogie — csquared".to_string(),
            artist: "boogie".to_string(),
            key: "8A".to_string(),
            moments: vec![Moment {
                kind: MomentKind::Drop,
                time: 32.0,
            }],
        }
    }

    fn entry(title: &str, artist: &str, tempo: f32, key: &str, viz: &str) -> SetEntry {
        SetEntry {
            track: Track {
                title: title.to_string(),
                artist: artist.to_string(),
                tempo,
                key: key.to_string(),
            },
            viz: viz.to_string(),
            patch: Patch {
                name: "the look".to_string(),
                values: BTreeMap::new(),
            },
        }
    }

    fn deck_state(title: &str, artist: &str, tempo: f32, key: &str) -> DeckState {
        DeckState {
            track_id: Some(1),
            position: 0.0,
            bpm: tempo,
            grid: BeatGrid {
                bpm: tempo,
                beats: vec![0.0],
            },
            track: Some(Track {
                title: title.to_string(),
                artist: artist.to_string(),
                tempo,
                key: key.to_string(),
            }),
        }
    }

    /// A deck that switches its reported track at a clock time, to exercise the
    /// show's re-match path.
    struct SwitchingDeck {
        before: DeckState,
        after: DeckState,
        switch_at: f32,
        current: DeckState,
    }

    impl DeckWatcher for SwitchingDeck {
        fn state(&self) -> DeckState {
            self.current.clone()
        }

        fn advance(&mut self, now: f32) -> Vec<Moment> {
            self.current = if now >= self.switch_at {
                self.after.clone()
            } else {
                self.before.clone()
            };
            Vec::new()
        }
    }

    #[test]
    fn simulated_deck_drives_the_show_end_to_end() {
        let set = Set::from_playlist(CDB_PLAYLIST_FIXTURE).unwrap();
        let deck = Simulated::new(boogie_script());
        let mut show = Show::new(set, deck, vec![cut(), cut(), cut(), cut()], SIZE);

        let cue = Cue {
            action: Action::Look {
                viz: "e8".to_string(),
                patch: "the gate".to_string(),
            },
            anchor: Anchor::NextDrop,
        };
        assert!(show.queue(cue.clone()));

        let mut fired = Vec::new();
        for now in [0.0, 8.0, 16.0, 24.0, 31.0, 32.0, 33.0] {
            fired.extend(show.tick(now));
        }
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].anchor, Anchor::NextDrop);
        assert_eq!(fired[0].action, cue.action);

        let state = show.state();
        assert_eq!(state.on_air, cue.action);
        assert!(state.queue.is_empty());
        assert_eq!(state.matched.as_ref().unwrap().viz, "loom");
        assert_eq!(state.matched.as_ref().unwrap().patch, "the look");
        assert_eq!(state.next.as_ref().unwrap().viz, "landscape");

        let frame = show.frame();
        assert!(frame.pixels.iter().any(|&p| p != 0));
    }

    #[test]
    fn unmatched_deck_draws_the_fallback_and_reports_nothing() {
        let set = Set::from_playlist(CDB_PLAYLIST_FIXTURE).unwrap();
        let deck = Simulated::new(DeckScript {
            track_id: 9,
            bpm: 100.0,
            duration: 10.0,
            title: "Unknown".to_string(),
            artist: "?".to_string(),
            key: "1A".to_string(),
            moments: vec![],
        });
        let show = Show::new(set, deck, vec![cut(), cut(), cut(), cut()], SIZE);
        let state = show.state();
        assert_eq!(state.matched, None);
        assert_eq!(state.next, None);
        // Nothing matched: the fallback is on air, never black.
        assert_eq!(
            state.on_air,
            Action::Look {
                viz: "loom".to_string(),
                patch: "fallback".to_string(),
            }
        );
        let frame = show.frame();
        assert!(frame.pixels.iter().any(|&p| p != 0));
    }

    #[test]
    fn deck_without_identity_never_matches() {
        let set = Set::from_playlist(CDB_PLAYLIST_FIXTURE).unwrap();
        let deck = Simulated::new(DeckScript {
            track_id: 9,
            bpm: 100.0,
            duration: 10.0,
            title: String::new(),
            artist: String::new(),
            key: String::new(),
            moments: vec![],
        });
        let show = Show::new(set, deck, vec![cut(), cut(), cut(), cut()], SIZE);
        assert_eq!(show.state().matched, None);
        assert_eq!(
            show.state().on_air,
            Action::Look {
                viz: "loom".to_string(),
                patch: "fallback".to_string(),
            }
        );
    }

    #[test]
    fn queue_rejects_cues_with_no_reading_or_no_future_moment() {
        let set = Set::from_playlist(CDB_PLAYLIST_FIXTURE).unwrap();
        let deck = Simulated::new(DeckScript {
            track_id: 9,
            bpm: 100.0,
            duration: 10.0,
            title: "Unknown".to_string(),
            artist: "?".to_string(),
            key: "1A".to_string(),
            moments: vec![],
        });
        let mut show = Show::new(set, deck, vec![cut(), cut(), cut(), cut()], SIZE);
        assert!(!show.queue(Cue {
            action: Action::Blackout,
            anchor: Anchor::Now,
        }));

        let set = Set::from_playlist(CDB_PLAYLIST_FIXTURE).unwrap();
        let deck = Simulated::new(boogie_script());
        let mut show = Show::new(set, deck, vec![cut(), cut(), cut(), cut()], SIZE);
        assert!(!show.queue(Cue {
            action: Action::Blackout,
            anchor: Anchor::Bar(0),
        }));
    }

    #[test]
    fn take_now_and_hands_change_the_state_and_frame() {
        let set = Set::from_playlist(CDB_PLAYLIST_FIXTURE).unwrap();
        let deck = Simulated::new(boogie_script());
        let mut show = Show::new(set, deck, vec![cut(), cut(), cut(), cut()], SIZE);

        show.take_now(Action::Blackout);
        assert_eq!(show.state().on_air, Action::Blackout);
        let frame = show.frame();
        assert!(frame
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .all(|px| px[..3] == [0, 0, 0]));

        let look = Action::Look {
            viz: "sand".to_string(),
            patch: "drift".to_string(),
        };
        show.take_now(look.clone());
        assert_eq!(show.state().on_air, look);
        assert!(show.frame().pixels.iter().any(|&p| p != 0));

        show.set_shot(Shot::Top);
        show.set_band(Band::Low);
        show.set_opacity(0.5);
        // The override look now follows the low band, cropped and dimmed.
        let _ = show.frame();
        let state = show.state();
        assert_eq!(state.hands.shot, Shot::Top);
        assert_eq!(state.hands.band, Band::Low);
        assert_eq!(state.hands.opacity, 0.5);

        show.set_opacity(2.0);
        assert_eq!(show.state().hands.opacity, 1.0);
        show.set_opacity(-1.0);
        assert_eq!(show.state().hands.opacity, 0.0);
    }

    #[test]
    fn take_next_fires_the_first_queued_cue_and_drops_it() {
        let set = Set::from_playlist(CDB_PLAYLIST_FIXTURE).unwrap();
        let deck = Simulated::new(boogie_script());
        let mut show = Show::new(set, deck, vec![cut(), cut(), cut(), cut()], SIZE);

        let first = Cue {
            action: Action::Look {
                viz: "e8".to_string(),
                patch: "the gate".to_string(),
            },
            anchor: Anchor::NextDrop,
        };
        let second = Cue {
            action: Action::Blackout,
            anchor: Anchor::NextDrop,
        };
        assert!(show.queue(first.clone()));
        assert!(show.queue(second.clone()));

        assert!(show.take_next());
        let state = show.state();
        assert_eq!(state.on_air, first.action);
        assert_eq!(state.queue, vec![second]);

        assert!(show.take_next());
        let state = show.state();
        assert_eq!(state.on_air, Action::Blackout);
        assert!(state.queue.is_empty());

        // Nothing left to take.
        assert!(!show.take_next());
    }

    #[test]
    fn band_hand_overrides_the_timeline_follow() {
        let set = Set {
            name: "one".to_string(),
            tracks: vec![entry("A", "a", 120.0, "1A", "loom")],
        };
        let deck = Simulated::new(DeckScript {
            track_id: 1,
            bpm: 120.0,
            duration: 10.0,
            title: "A".to_string(),
            artist: "a".to_string(),
            key: "1A".to_string(),
            moments: vec![],
        });
        let mut show = Show::new(set, deck, vec![cut()], SIZE);
        // On-air None draws the cut's timeline; band Off keeps the look's own follow.
        let _ = show.frame();
        show.set_band(Band::Low);
        // The timeline's sections now follow the low band.
        let _ = show.frame();
        assert_eq!(show.state().hands.band, Band::Low);
    }

    #[test]
    fn track_change_resets_on_air_and_reports_the_next_track() {
        let set = Set {
            name: "two".to_string(),
            tracks: vec![
                entry("A", "a", 120.0, "1A", "loom"),
                entry("B", "b", 124.0, "2A", "sand"),
            ],
        };
        let before = deck_state("A", "a", 120.0, "1A");
        let deck = SwitchingDeck {
            before: before.clone(),
            after: deck_state("B", "b", 124.0, "2A"),
            switch_at: 10.0,
            current: before,
        };
        let mut show = Show::new(set, deck, vec![cut(), cut()], SIZE);
        assert_eq!(show.state().matched.as_ref().unwrap().viz, "loom");

        show.tick(1.0); // still before the switch: the deck reports the first track
        show.take_now(Action::Blackout);
        assert_eq!(show.state().on_air, Action::Blackout);

        show.tick(20.0);
        let state = show.state();
        assert_eq!(state.matched.as_ref().unwrap().viz, "sand");
        assert_eq!(state.next, None);
        assert_eq!(
            state.on_air,
            Action::Look {
                viz: "sand".to_string(),
                patch: "the look".to_string(),
            }
        );
    }

    #[test]
    fn track_change_to_unknown_clears_on_air() {
        let set = Set {
            name: "one".to_string(),
            tracks: vec![entry("A", "a", 120.0, "1A", "loom")],
        };
        let before = deck_state("A", "a", 120.0, "1A");
        let deck = SwitchingDeck {
            before: before.clone(),
            after: deck_state("Z", "z", 100.0, "9A"),
            switch_at: 5.0,
            current: before,
        };
        let mut show = Show::new(set, deck, vec![cut()], SIZE);
        show.tick(10.0);
        assert_eq!(show.state().matched, None);
        // The fallback is on air, cycling (at t=10 the second core viz, sand).
        assert_eq!(
            show.state().on_air,
            Action::Look {
                viz: "sand".to_string(),
                patch: "fallback".to_string(),
            }
        );
        assert!(show.frame().pixels.iter().any(|&p| p != 0));
    }

    #[test]
    fn hands_default_is_full_frame_no_band() {
        let hands = Hands::default();
        assert_eq!(hands.shot, Shot::Off);
        assert_eq!(hands.band, Band::Off);
        assert_eq!(hands.opacity, 1.0);
    }

    #[test]
    fn band_follow_kind_maps_hands_to_lanes() {
        assert_eq!(Band::Low.follow_kind(), Some(FollowKind::Low));
        assert_eq!(Band::High.follow_kind(), Some(FollowKind::High));
        assert_eq!(Band::Off.follow_kind(), None);
    }

    #[test]
    fn shot_crop_and_opacity_are_applied() {
        // A 4x4 frame with each row a distinct value.
        let mut src = Frame::new(Size::new(4, 4));
        for y in 0..4u32 {
            for x in 0..4u32 {
                src.set_pixel(x, y, [y as u8 * 10, x as u8 * 10, 0, 0xFF]);
            }
        }

        // Off returns the frame unchanged.
        let off = apply_shot(src.clone(), Shot::Off);
        assert_eq!(off.pixels, src.pixels);

        // Top half resamples source rows 0..2 into all four output rows.
        let top = apply_shot(src.clone(), Shot::Top);
        assert_eq!(top.size, src.size);
        assert_eq!(&top.pixels[0..4], &src.pixels[0..4]);
        // Output row 3 samples source row 1 (sy = (3/4 * 0.5) * 4 = 1.5 -> 1).
        assert_eq!(&top.pixels[48..52], &src.pixels[16..20]);

        // Mid band runs: it resamples the middle and still fills the frame.
        let mid = apply_shot(src.clone(), Shot::Mid);
        assert_eq!(mid.size, src.size);

        // Opacity 1.0 is a no-op.
        let mut full = src.clone();
        apply_opacity(&mut full, 1.0);
        assert_eq!(full.pixels, src.pixels);

        // Opacity 0.5 dims the brightest pixel but keeps the alpha channel.
        let mut dim = src.clone();
        apply_opacity(&mut dim, 0.5);
        assert_eq!(dim.pixels[0..4], [0, 0, 0, 0xFF]);
        assert_eq!(dim.pixels[15 * 4..15 * 4 + 4], [15, 15, 0, 0xFF]);
    }

    #[test]
    fn empty_show_goes_live_with_the_fallback() {
        // Go-live with nothing prepared: an empty set and no cuts. The mic is
        // the source, so nothing ever matches, and the fallback is on air.
        let mut show = Show::empty(Mic, SIZE);
        show.tick(1.0);
        let state = show.state();
        assert_eq!(state.matched, None);
        assert_eq!(state.next, None);
        assert_eq!(state.track, None);
        assert_eq!(state.bpm, 0.0);
        assert!(matches!(state.on_air, Action::Look { .. }));
        let frame = show.frame();
        assert!(frame.pixels.iter().any(|&p| p != 0));
    }

    #[test]
    fn fallback_cycles_through_the_core_vizzes() {
        let mut show = Show::empty(Mic, SIZE);
        let viz_at = |show: &Show<Mic>| match show.state().on_air {
            Action::Look { viz, .. } => viz,
            Action::Blackout => String::new(),
        };
        show.tick(0.0);
        assert_eq!(viz_at(&show), "loom");
        show.tick(FALLBACK_STEP + 0.5);
        assert_eq!(viz_at(&show), "sand");
        show.tick(FALLBACK_STEP * 2.0 + 0.5);
        assert_eq!(viz_at(&show), "wave");
        // Past one full cycle, it wraps to the first viz.
        show.tick(fallback_cycle() + 0.25);
        assert_eq!(viz_at(&show), "loom");
    }

    #[test]
    fn take_a_look_with_nothing_prepared_draws_over_the_fallback() {
        let mut show = Show::empty(Mic, SIZE);
        show.tick(0.0);
        let look = Action::Look {
            viz: "sand".to_string(),
            patch: "drift".to_string(),
        };
        show.take_now(look.clone());
        assert_eq!(show.state().on_air, look);
        assert!(show.frame().pixels.iter().any(|&p| p != 0));
    }
}
