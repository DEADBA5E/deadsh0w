//! Moment-anchored cues: when a queued action fires, without a wall clock.
//!
//! A cue is `{ action, anchor }`. The action is what to do when the cue fires
//! (take a look, or go black); the anchor is *when*: a moment in the track,
//! named relative to the deck's position (`now`, `next-drop`, `next-build`,
//! `next-break`, `next-phrase`) or absolute (`bar-N`).
//!
//! [`Cue::fire_at`] is the pure core: given a reading and the deck's position
//! (seconds into the track), it computes the next time the deck crosses the
//! anchor's moment. No wall clock, no ambient state — the same reading and
//! position always give the same answer. A [`CueQueue`] holds ordered cues,
//! latches each cue's fire time when armed, and fires each cue exactly once as
//! the deck crosses its moment.

use serde::{Deserialize, Serialize};

use crate::model::{MomentKind, Reading};

/// When a cue fires: a moment named relative to the deck, or an absolute bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Anchor {
    /// Fire immediately, at the deck's current position.
    Now,
    /// The next drop moment.
    NextDrop,
    /// The next build moment.
    NextBuild,
    /// The next breakdown moment (the mockup's "break").
    NextBreak,
    /// The next phrase moment.
    NextPhrase,
    /// The start of bar `N`. Bars are 1-indexed, in 4/4 (four beats per bar).
    Bar(u32),
}

/// What a cue does when it fires.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Action {
    /// Take a look: switch to a viz and a patch (the patch's name).
    Look { viz: String, patch: String },
    /// Go black.
    Blackout,
}

/// A queued cue: an action and the moment it fires at.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cue {
    pub action: Action,
    pub anchor: Anchor,
}

impl Cue {
    /// The next time the deck crosses this cue's anchor, given the deck is at
    /// `position` seconds into the track.
    ///
    /// - `now` fires immediately at `position`.
    /// - `next-*` fires at the earliest moment of that kind strictly after
    ///   `position`.
    /// - `bar-N` fires at bar `N`'s start when the deck is at or before it.
    ///
    /// Returns `None` when the anchor has no moment left to cross (or cannot
    /// be placed), so the cue can never fire.
    pub fn fire_at(&self, reading: &Reading, position: f32) -> Option<f32> {
        match self.anchor {
            Anchor::Now => Some(position),
            Anchor::NextDrop => next_moment(reading, MomentKind::Drop, position),
            Anchor::NextBuild => next_moment(reading, MomentKind::Build, position),
            Anchor::NextBreak => next_moment(reading, MomentKind::Breakdown, position),
            Anchor::NextPhrase => next_moment(reading, MomentKind::Phrase, position),
            Anchor::Bar(n) => bar_start(reading, n).filter(|&t| t >= position),
        }
    }
}

/// The earliest moment of `kind` strictly after `position`, if any.
fn next_moment(reading: &Reading, kind: MomentKind, position: f32) -> Option<f32> {
    let mut best: Option<f32> = None;
    for m in &reading.moments {
        if m.kind == kind && m.time > position {
            best = Some(best.map_or(m.time, |b| b.min(m.time)));
        }
    }
    best
}

/// The start time of bar `n` (bars are 1-indexed; 4/4, four beats per bar).
///
/// Prefers the reading's beat grid; when the grid is too short, falls back to
/// the tempo. Returns `None` for bar 0, or when the reading has neither a beat
/// at the bar's start nor a tempo to place it.
pub fn bar_start(reading: &Reading, n: u32) -> Option<f32> {
    if n == 0 {
        return None;
    }
    let beat = (n as usize - 1) * 4;
    if let Some(&t) = reading.beat_grid.beats.get(beat) {
        return Some(t);
    }
    if reading.beat_grid.bpm > 0.0 {
        Some((n as f32 - 1.0) * 4.0 * 60.0 / reading.beat_grid.bpm)
    } else {
        None
    }
}

/// An ordered queue of cues.
///
/// [`CueQueue::arm`] latches each cue's fire time against a reading at the
/// deck's position; [`CueQueue::poll`] then fires (and removes) every cue whose
/// moment the deck has reached, so each cue fires exactly once.
#[derive(Debug, Default)]
pub struct CueQueue {
    /// Armed cues in queue order: `(cue, fire_time)`.
    armed: Vec<(Cue, f32)>,
}

impl CueQueue {
    /// Arm an ordered list of cues against a reading at the deck's position.
    ///
    /// Each cue latches the moment it will fire at. A cue whose anchor has no
    /// moment left to cross is dropped, since it can never fire.
    pub fn arm(cues: Vec<Cue>, reading: &Reading, position: f32) -> Self {
        let armed = cues
            .into_iter()
            .filter_map(|cue| cue.fire_at(reading, position).map(|t| (cue, t)))
            .collect();
        Self { armed }
    }

    /// The number of cues still waiting to fire.
    pub fn len(&self) -> usize {
        self.armed.len()
    }

    /// Whether no cues are left waiting to fire.
    pub fn is_empty(&self) -> bool {
        self.armed.is_empty()
    }

    /// Fire every cue whose moment the deck has reached at `position`, in queue
    /// order. Fired cues are removed, so a cue fires exactly once.
    pub fn poll(&mut self, position: f32) -> Vec<Cue> {
        let mut fired = Vec::new();
        let mut waiting = Vec::new();
        for (cue, time) in self.armed.drain(..) {
            if position >= time {
                fired.push(cue);
            } else {
                waiting.push((cue, time));
            }
        }
        self.armed = waiting;
        fired
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{BeatGrid, Energy, Moment, Reading};

    /// A reading whose moments sit at known times, with a 120 bpm grid
    /// (0.5s per beat, 2.0s per bar) long enough for bars 1 and 2.
    fn reading() -> Reading {
        Reading {
            energy: Energy {
                hz: 20.0,
                low: vec![],
                mid: vec![],
                high: vec![],
                full: vec![],
            },
            moments: vec![
                Moment {
                    kind: MomentKind::Phrase,
                    time: 0.0,
                },
                Moment {
                    kind: MomentKind::Build,
                    time: 24.0,
                },
                Moment {
                    kind: MomentKind::Drop,
                    time: 32.0,
                },
                Moment {
                    kind: MomentKind::Breakdown,
                    time: 60.0,
                },
                Moment {
                    kind: MomentKind::Drop,
                    time: 64.0,
                },
                Moment {
                    kind: MomentKind::Phrase,
                    time: 16.0,
                },
            ],
            hot_cues: vec![],
            beat_grid: BeatGrid {
                bpm: 120.0,
                beats: (0..8).map(|i| i as f32 * 0.5).collect(),
            },
        }
    }

    /// A reading with no tempo and a too-short grid: bars past 1 can't be placed.
    fn no_tempo_reading() -> Reading {
        let mut r = reading();
        r.beat_grid = BeatGrid {
            bpm: 0.0,
            beats: vec![0.0],
        };
        r
    }

    fn look(viz: &str, patch: &str) -> Action {
        Action::Look {
            viz: viz.to_string(),
            patch: patch.to_string(),
        }
    }

    fn cue(action: Action, anchor: Anchor) -> Cue {
        Cue { action, anchor }
    }

    #[test]
    fn fire_at_now_fires_immediately() {
        let r = reading();
        let c = cue(look("loom", "the look"), Anchor::Now);
        assert_eq!(c.fire_at(&r, 0.0), Some(0.0));
        assert_eq!(c.fire_at(&r, 7.5), Some(7.5));
    }

    #[test]
    fn fire_at_next_drop_is_strictly_after() {
        let r = reading();
        let c = cue(look("e8", "the gate"), Anchor::NextDrop);
        assert_eq!(c.fire_at(&r, 0.0), Some(32.0));
        assert_eq!(c.fire_at(&r, 31.5), Some(32.0));
        // Already on the drop: the next one, not this one.
        assert_eq!(c.fire_at(&r, 32.0), Some(64.0));
        assert_eq!(c.fire_at(&r, 64.0), None);
    }

    #[test]
    fn fire_at_covers_build_break_and_phrase() {
        let r = reading();
        assert_eq!(
            cue(look("loom", "x"), Anchor::NextBuild).fire_at(&r, 0.0),
            Some(24.0)
        );
        assert_eq!(
            cue(look("loom", "x"), Anchor::NextBreak).fire_at(&r, 0.0),
            Some(60.0)
        );
        // The phrase at 0.0 is not strictly after 0.0; the next one is 16.0.
        assert_eq!(
            cue(look("loom", "x"), Anchor::NextPhrase).fire_at(&r, 0.0),
            Some(16.0)
        );
        assert_eq!(
            cue(look("loom", "x"), Anchor::NextPhrase).fire_at(&r, 16.0),
            None
        );
    }

    #[test]
    fn next_moment_takes_the_earliest_after() {
        let r = reading();
        assert_eq!(next_moment(&r, MomentKind::Drop, 0.0), Some(32.0));
        assert_eq!(next_moment(&r, MomentKind::Phrase, 0.0), Some(16.0));
        assert_eq!(next_moment(&r, MomentKind::Build, 24.0), None);
        assert_eq!(next_moment(&r, MomentKind::Breakdown, 100.0), None);
    }

    #[test]
    fn bar_start_uses_the_grid_then_the_tempo() {
        let r = reading();
        assert_eq!(bar_start(&r, 1), Some(0.0));
        assert_eq!(bar_start(&r, 2), Some(2.0));
        // Past the grid's end: placed by tempo (4 * 60 / 120 = 2.0s per bar).
        assert_eq!(bar_start(&r, 3), Some(4.0));
    }

    #[test]
    fn bar_start_rejects_bar_zero_and_an_unplaceable_bar() {
        let r = reading();
        assert_eq!(bar_start(&r, 0), None);
        let no_tempo = no_tempo_reading();
        assert_eq!(bar_start(&no_tempo, 1), Some(0.0));
        assert_eq!(bar_start(&no_tempo, 2), None);
    }

    #[test]
    fn fire_at_bar_fires_at_or_before_and_none_after() {
        let r = reading();
        let c = cue(look("loom", "x"), Anchor::Bar(3)); // bar 3 = 4.0s
        assert_eq!(c.fire_at(&r, 0.0), Some(4.0));
        assert_eq!(c.fire_at(&r, 4.0), Some(4.0));
        assert_eq!(c.fire_at(&r, 5.0), None);

        // Bar 0 cannot be placed, so the cue never fires.
        assert_eq!(
            cue(look("loom", "x"), Anchor::Bar(0)).fire_at(&r, 0.0),
            None
        );
    }

    #[test]
    fn queue_fires_next_drop_exactly_once_on_the_drop() {
        let r = reading();
        let drop_cue = cue(look("e8", "the gate"), Anchor::NextDrop);
        let mut queue = CueQueue::arm(vec![drop_cue], &r, 0.0);

        // A scripted deck advancing through the track, crossing the 32.0 drop.
        let mut fires = Vec::new();
        for pos in [0.0, 8.0, 16.0, 24.0, 31.5, 32.0, 32.5, 40.0, 64.0, 80.0] {
            let due = queue.poll(pos);
            if !due.is_empty() {
                assert_eq!(due.len(), 1);
                assert_eq!(due[0].anchor, Anchor::NextDrop);
                fires.push(pos);
            }
        }
        assert_eq!(
            fires,
            vec![32.0],
            "the cue must fire exactly once, on the drop"
        );
        assert!(queue.is_empty());
    }

    #[test]
    fn queue_fires_cues_in_moment_order() {
        let r = reading();
        let mut queue = CueQueue::arm(
            vec![
                cue(look("e8", "the gate"), Anchor::NextDrop),
                cue(look("landscape", "cymatics"), Anchor::NextPhrase),
                cue(Action::Blackout, Anchor::NextBreak),
            ],
            &r,
            0.0,
        );
        assert_eq!(queue.len(), 3);
        assert!(!queue.is_empty());

        assert!(queue.poll(10.0).is_empty());

        let fired = queue.poll(16.0); // phrase
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].anchor, Anchor::NextPhrase);

        let fired = queue.poll(32.0); // drop
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].anchor, Anchor::NextDrop);

        let fired = queue.poll(60.0); // break
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].anchor, Anchor::NextBreak);

        assert!(queue.is_empty());
    }

    #[test]
    fn queue_drops_cues_with_no_future_moment() {
        let r = reading();
        // Armed at 64.0, past both drops and the build/break/phrase moments,
        // so the next-drop cue has no moment left and is dropped; now survives.
        let mut queue = CueQueue::arm(
            vec![
                cue(look("e8", "the gate"), Anchor::NextDrop),
                cue(look("loom", "the look"), Anchor::Now),
            ],
            &r,
            64.0,
        );
        assert_eq!(queue.len(), 1);
        let fired = queue.poll(64.0);
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].anchor, Anchor::Now);
        assert!(queue.is_empty());
    }

    #[test]
    fn queue_is_default_constructible_and_empty() {
        let mut queue = CueQueue::default();
        assert!(queue.is_empty());
        assert_eq!(queue.len(), 0);
        assert!(queue.poll(0.0).is_empty());
    }

    #[test]
    fn anchors_serialize_like_the_mockup() {
        assert_eq!(serde_json::to_string(&Anchor::Now).unwrap(), "\"now\"");
        assert_eq!(
            serde_json::to_string(&Anchor::NextDrop).unwrap(),
            "\"next-drop\""
        );
        assert_eq!(
            serde_json::to_string(&Anchor::NextBuild).unwrap(),
            "\"next-build\""
        );
        assert_eq!(
            serde_json::to_string(&Anchor::NextBreak).unwrap(),
            "\"next-break\""
        );
        assert_eq!(
            serde_json::to_string(&Anchor::NextPhrase).unwrap(),
            "\"next-phrase\""
        );
        assert_eq!(
            serde_json::to_string(&Anchor::Bar(4)).unwrap(),
            "{\"bar\":4}"
        );
    }

    #[test]
    fn anchor_round_trips_through_json() {
        for anchor in [
            Anchor::Now,
            Anchor::NextDrop,
            Anchor::NextBuild,
            Anchor::NextBreak,
            Anchor::NextPhrase,
            Anchor::Bar(4),
        ] {
            let json = serde_json::to_string(&anchor).unwrap();
            let back: Anchor = serde_json::from_str(&json).unwrap();
            assert_eq!(anchor, back);
        }
    }

    #[test]
    fn action_and_cue_round_trip_through_json() {
        assert_eq!(
            serde_json::to_string(&look("loom", "the look")).unwrap(),
            r#"{"kind":"look","viz":"loom","patch":"the look"}"#
        );
        assert_eq!(
            serde_json::to_string(&Action::Blackout).unwrap(),
            r#"{"kind":"blackout"}"#
        );

        let c = cue(look("e8", "the gate"), Anchor::NextDrop);
        let json = serde_json::to_string(&c).unwrap();
        let back: Cue = serde_json::from_str(&json).unwrap();
        assert_eq!(c, back);

        let blackout = cue(Action::Blackout, Anchor::Now);
        let json = serde_json::to_string(&blackout).unwrap();
        let back: Cue = serde_json::from_str(&json).unwrap();
        assert_eq!(blackout, back);
    }
}
