//! The deck source: a [`DeckWatcher`] and its two implementations.
//!
//! The show's auto-pilot follows a deck, never a clock, so it reads the live
//! deck state — which track, where in it, how fast, and the beat grid — from
//! a [`DeckWatcher`]. Two watchers cover the two ways a show runs:
//!
//! - [`Simulated`] plays a [`DeckScript`] against a clock: the fully-tested
//!   path, for tests and rehearsal. Its position advances and its moments
//!   fire as the position passes them.
//! - [`ProDJLink`] reads the Pro DJ Link packets a deck sends — its status,
//!   beat and precise position — straight off the wire, or a recorded
//!   capture of them. The real players are not on the VPN, so it is tested
//!   against recorded captures and held to L1NK's reading of the same bytes.

use std::io::BufRead;

use rend3r::{BeatGrid, Moment, Track};

/// Live deck state, one sample: which track, where in it, how fast, and the
/// beat grid.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DeckState {
    /// The loaded track's id (the deck's rekordbox id), `None` when empty.
    pub track_id: Option<u32>,
    /// Playback position in seconds.
    pub position: f32,
    /// The deck's live tempo in BPM (0 when no track).
    pub bpm: f32,
    /// The loaded track's beat grid.
    pub grid: BeatGrid,
    /// The loaded track's identity (title, artist, tempo, key) when the deck
    /// knows it; the show matches this to a set.
    pub track: Option<Track>,
}

impl DeckState {
    /// An empty deck: no track, no tempo, no grid.
    pub fn empty() -> Self {
        DeckState {
            track_id: None,
            position: 0.0,
            bpm: 0.0,
            grid: BeatGrid {
                bpm: 0.0,
                beats: Vec::new(),
            },
            track: None,
        }
    }
}

/// Watches a deck's live state.
pub trait DeckWatcher {
    /// The deck's state at the last [`DeckWatcher::advance`].
    fn state(&self) -> DeckState;

    /// Advance the watcher to `now` (seconds on its own clock), returning the
    /// moments fired since the previous advance. A watcher with no scripted
    /// moments ([`ProDJLink`]) returns an empty list.
    fn advance(&mut self, now: f32) -> Vec<Moment>;
}

/// A uniform beat grid: a beat every `60 / bpm` seconds from 0 to `length`.
///
/// This is the grid both watchers fall back to when the track's real beat
/// positions are not known: a steady 4/4 tempo.
pub fn uniform_grid(bpm: f32, length: f32) -> BeatGrid {
    if bpm <= 0.0 || length <= 0.0 {
        return BeatGrid {
            bpm,
            beats: Vec::new(),
        };
    }
    let beat = 60.0 / bpm;
    let beats: Vec<f32> = (0..)
        .map(|i| i as f32 * beat)
        .take_while(|&t| t <= length)
        .collect();
    BeatGrid { bpm, beats }
}

/// A scripted track for the simulated deck: what plays and when its moments
/// fire.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DeckScript {
    /// The loaded track's id.
    pub track_id: u32,
    /// The track's tempo in BPM.
    pub bpm: f32,
    /// The track's length in seconds.
    pub duration: f32,
    /// The track's title (set matching needs it).
    pub title: String,
    /// The track's artist (set matching needs it).
    pub artist: String,
    /// The track's Camelot key (set matching needs it).
    pub key: String,
    /// The moments that fire as the position passes them (any order; they
    /// fire in time order).
    pub moments: Vec<Moment>,
}

impl DeckScript {
    /// The track's beat grid: a beat every `60 / bpm` seconds from 0 to the
    /// track's end.
    pub fn grid(&self) -> BeatGrid {
        uniform_grid(self.bpm, self.duration)
    }

    /// The track's identity for set matching, `None` when the script names no
    /// title (matching is by title/artist/tempo/key, so an unnamed script can't
    /// match a set).
    pub fn identity(&self) -> Option<Track> {
        if self.title.is_empty() {
            return None;
        }
        Some(Track {
            title: self.title.clone(),
            artist: self.artist.clone(),
            tempo: self.bpm,
            key: self.key.clone(),
        })
    }
}

/// A scripted deck: plays a [`DeckScript`] against a clock. Deterministic
/// given the clock, no network — the fully-tested path.
#[derive(Debug, Clone, PartialEq)]
pub struct Simulated {
    script: DeckScript,
    grid: BeatGrid,
    /// The script's moments, sorted by time.
    moments: Vec<Moment>,
    /// The clock time (seconds) when play began; `None` before the first
    /// advance.
    origin: Option<f32>,
    last_now: f32,
    /// Track seconds per clock second: 1.0 playing, 0.0 paused.
    rate: f32,
    position: f32,
    /// How many moments have fired (a cursor into `moments`).
    fired: usize,
}

impl Simulated {
    /// A scripted deck, stopped at the start of its track.
    pub fn new(script: DeckScript) -> Self {
        let grid = script.grid();
        let mut moments = script.moments.clone();
        moments.sort_by(|a, b| a.time.total_cmp(&b.time));
        Simulated {
            script,
            grid,
            moments,
            origin: None,
            last_now: 0.0,
            rate: 1.0,
            position: 0.0,
            fired: 0,
        }
    }

    /// Start (or resume) playback.
    pub fn play(&mut self) {
        self.rate = 1.0;
    }

    /// Pause playback.
    pub fn pause(&mut self) {
        self.rate = 0.0;
    }

    /// The playback rate: 1.0 playing, 0.0 paused.
    pub fn rate(&self) -> f32 {
        self.rate
    }

    /// The playback position in seconds.
    pub fn position(&self) -> f32 {
        self.position
    }

    /// The script this deck plays.
    pub fn script(&self) -> &DeckScript {
        &self.script
    }

    /// Fire every moment the position has passed since the last call.
    fn fire(&mut self, position: f32) -> Vec<Moment> {
        let mut fired = Vec::new();
        while self.fired < self.moments.len() && self.moments[self.fired].time <= position {
            fired.push(self.moments[self.fired].clone());
            self.fired += 1;
        }
        fired
    }
}

impl DeckWatcher for Simulated {
    fn state(&self) -> DeckState {
        DeckState {
            track_id: Some(self.script.track_id),
            position: self.position,
            bpm: self.script.bpm,
            grid: self.grid.clone(),
            track: self.script.identity(),
        }
    }

    fn advance(&mut self, now: f32) -> Vec<Moment> {
        match self.origin {
            None => {
                self.origin = Some(now);
                self.last_now = now;
            }
            Some(_) => {
                let dt = (now - self.last_now).max(0.0);
                self.last_now = now;
                self.position = (self.position + self.rate * dt).min(self.script.duration);
                if self.position >= self.script.duration {
                    self.rate = 0.0;
                }
            }
        }
        self.fire(self.position)
    }
}

/// Reads a deck's live state from the Pro DJ Link packets it sends — the
/// status packet (what is loaded and how fast), the beat packet, and the
/// CDJ-3000's precise position packet. Feed it datagrams as they arrive
/// ([`ProDJLink::take_packet`]) or a whole recorded capture
/// ([`ProDJLink::take_session`], [`ProDJLink::read_session`]); it keeps the
/// latest deck state and the loaded track's grid.
///
/// The wire reference is L1NK's reading of the status packet and cdj10k's of
/// the beat and position, held by the recorded captures in
/// `tests/fixtures`; the differential test holds the status reading to
/// L1NK's own output.
#[derive(Debug, Clone, PartialEq)]
pub struct ProDJLink {
    state: DeckState,
    /// The loaded track's own tempo in BPM, from the status packet.
    track_bpm: Option<f32>,
    /// The loaded track's length in seconds, from the position packet.
    track_length: Option<f32>,
}

impl ProDJLink {
    /// A deck source that has heard nothing yet.
    pub fn new() -> Self {
        ProDJLink {
            state: DeckState::empty(),
            track_bpm: None,
            track_length: None,
        }
    }

    /// Fold one recorded or live datagram into the deck state. A datagram of
    /// another kind (a claim, a media query) is ignored.
    pub fn take_packet(&mut self, bytes: &[u8]) {
        if let Some(status) = crate::prodjlink::parse_cdj_status(bytes) {
            self.take_status(status);
        } else if let Some(position) = crate::prodjlink::parse_position(bytes) {
            self.take_position(position);
        } else if let Some(beat) = crate::prodjlink::parse_beat(bytes) {
            self.take_beat(beat);
        }
    }

    /// Fold one recorded or live datagram (with the port it came on).
    pub fn take(&mut self, packet: &crate::prodjlink::SessionPacket) {
        self.take_packet(&packet.bytes);
    }

    /// Read a whole `prodjlink-session/1` capture, in arrival order.
    pub fn take_session(&mut self, text: &str) -> Result<(), crate::prodjlink::SessionError> {
        for packet in crate::prodjlink::parse_session(text)? {
            self.take(&packet);
        }
        Ok(())
    }

    /// Feed every line of a recorded capture `reader` into the deck source,
    /// until EOF or the first read error.
    pub fn read_session<R: BufRead>(&mut self, reader: R) {
        let mut lines = reader.lines();
        while let Some(Ok(line)) = lines.next() {
            if let Ok(Some(packet)) = crate::prodjlink::parse_session_line(&line, 0) {
                self.take(&packet);
            }
        }
    }

    fn take_status(&mut self, status: crate::prodjlink::CdjStatus) {
        if status.has_track() {
            self.state.track_id = Some(status.rekordbox_id);
            self.track_bpm = status.track_bpm();
            if let Some(bpm) = status.bpm() {
                self.state.bpm = bpm;
            }
        } else {
            self.state.track_id = None;
            self.track_bpm = None;
            self.track_length = None;
        }
        self.rebuild_grid();
    }

    fn take_position(&mut self, position: crate::prodjlink::PositionPacket) {
        self.state.position = position.position();
        self.track_length = Some(position.track_length_seconds as f32);
        self.rebuild_grid();
    }

    fn take_beat(&mut self, beat: crate::prodjlink::BeatPacket) {
        if let Some(tempo) = beat.tempo_x100 {
            self.track_bpm = Some(tempo as f32 / 100.0);
        }
        if let Some(bpm) = beat.effective_bpm() {
            self.state.bpm = bpm;
        }
        self.rebuild_grid();
    }

    /// The beat grid is the track's own tempo as a steady 4/4 from its start
    /// to its end, when the link has said both; a tempo-only grid otherwise.
    fn rebuild_grid(&mut self) {
        self.state.grid = match (self.track_bpm, self.track_length) {
            (Some(bpm), Some(length)) => uniform_grid(bpm, length),
            _ => BeatGrid {
                bpm: self.state.bpm,
                beats: Vec::new(),
            },
        };
    }
}

impl Default for ProDJLink {
    fn default() -> Self {
        Self::new()
    }
}

impl DeckWatcher for ProDJLink {
    fn state(&self) -> DeckState {
        self.state.clone()
    }

    fn advance(&mut self, _now: f32) -> Vec<Moment> {
        Vec::new()
    }
}

/// The line-in (mic) source: the room, with no track identity.
///
/// The show's fallback follows the mic when the deck is silent or absent. A
/// mic reports an empty [`DeckState`] (no track, no tempo, no grid); its
/// presence is the signal, not any track. The show draws the fallback off the
/// live clock for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Mic;

impl DeckWatcher for Mic {
    fn state(&self) -> DeckState {
        DeckState::empty()
    }

    fn advance(&mut self, _now: f32) -> Vec<Moment> {
        Vec::new()
    }
}

/// Which live source the show tracks: the deck ([`ProDJLink`]), the room
/// ([`Mic`], line-in), or a scripted rehearsal deck ([`Simulated`]).
///
/// The show is generic over one [`DeckWatcher`]; this enum is the one the app
/// holds, so the source can switch (deck / mic / rehearsal) without the show's
/// type changing.
#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    Deck(ProDJLink),
    Mic(Mic),
    Rehearsal(Simulated),
}

impl Source {
    /// The live deck, heard nothing yet: it draws the fallback until packets
    /// arrive.
    pub fn deck() -> Self {
        Source::Deck(ProDJLink::new())
    }

    /// The room: line-in, no track. Always the fallback.
    pub fn mic() -> Self {
        Source::Mic(Mic)
    }

    /// A scripted rehearsal deck playing `script` against the clock.
    pub fn rehearsal(script: DeckScript) -> Self {
        Source::Rehearsal(Simulated::new(script))
    }

    /// The source's short name, for the deck watch.
    pub fn name(&self) -> &'static str {
        match self {
            Source::Deck(_) => "deck",
            Source::Mic(_) => "mic",
            Source::Rehearsal(_) => "rehearsal",
        }
    }
}

impl DeckWatcher for Source {
    fn state(&self) -> DeckState {
        match self {
            Source::Deck(deck) => deck.state(),
            Source::Mic(mic) => mic.state(),
            Source::Rehearsal(deck) => deck.state(),
        }
    }

    fn advance(&mut self, now: f32) -> Vec<Moment> {
        match self {
            Source::Deck(deck) => deck.advance(now),
            Source::Mic(mic) => mic.advance(now),
            Source::Rehearsal(deck) => deck.advance(now),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rend3r::MomentKind;

    fn script() -> DeckScript {
        DeckScript {
            track_id: 42,
            bpm: 120.0,
            duration: 10.0,
            title: "Boogie — csquared".to_string(),
            artist: "boogie".to_string(),
            key: "8A".to_string(),
            moments: vec![
                Moment {
                    kind: MomentKind::Drop,
                    time: 2.0,
                },
                Moment {
                    kind: MomentKind::Build,
                    time: 1.0,
                },
                Moment {
                    kind: MomentKind::Breakdown,
                    time: 1.0,
                },
            ],
        }
    }

    #[test]
    fn deck_state_empty_is_a_blank_deck() {
        let empty = DeckState::empty();
        assert_eq!(empty.track_id, None);
        assert_eq!(empty.position, 0.0);
        assert_eq!(empty.bpm, 0.0);
        assert_eq!(empty.grid.bpm, 0.0);
        assert!(empty.grid.beats.is_empty());
        assert_eq!(empty.track, None);
    }

    #[test]
    fn deck_state_round_trips_through_json() {
        let state = DeckState {
            track_id: Some(1),
            position: 1.5,
            bpm: 126.0,
            grid: uniform_grid(126.0, 2.0),
            track: Some(Track {
                title: "Boogie — csquared".to_string(),
                artist: "boogie".to_string(),
                tempo: 126.0,
                key: "8A".to_string(),
            }),
        };
        let json = serde_json::to_string(&state).unwrap();
        let back: DeckState = serde_json::from_str(&json).unwrap();
        assert_eq!(state, back);
    }

    #[test]
    fn script_grid_is_a_uniform_grid_from_bpm() {
        let script = DeckScript {
            track_id: 1,
            bpm: 120.0,
            duration: 1.0,
            title: String::new(),
            artist: String::new(),
            key: String::new(),
            moments: vec![],
        };
        let grid = script.grid();
        assert_eq!(grid.bpm, 120.0);
        assert_eq!(grid.beats, vec![0.0, 0.5, 1.0]);
    }

    #[test]
    fn script_identity_requires_a_title() {
        let mut s = script();
        assert_eq!(
            s.identity(),
            Some(Track {
                title: "Boogie — csquared".to_string(),
                artist: "boogie".to_string(),
                tempo: 120.0,
                key: "8A".to_string(),
            })
        );
        s.title.clear();
        assert_eq!(s.identity(), None);
    }

    #[test]
    fn script_round_trips_through_json() {
        let script = script();
        let json = serde_json::to_string(&script).unwrap();
        let back: DeckScript = serde_json::from_str(&json).unwrap();
        assert_eq!(script, back);
    }

    #[test]
    fn uniform_grid_guards_degenerate_inputs() {
        assert_eq!(uniform_grid(0.0, 10.0).beats, Vec::<f32>::new());
        assert_eq!(uniform_grid(120.0, 0.0).beats, Vec::<f32>::new());
        assert_eq!(uniform_grid(120.0, 0.5).beats, vec![0.0, 0.5]);
    }

    #[test]
    fn simulated_advances_position_with_the_clock() {
        let mut deck = Simulated::new(script());
        assert_eq!(deck.position(), 0.0);
        assert!(deck.advance(0.0).is_empty());
        assert_eq!(deck.position(), 0.0);
        deck.advance(1.0);
        assert_eq!(deck.position(), 1.0);
        deck.advance(2.5);
        assert_eq!(deck.position(), 2.5);
    }

    #[test]
    fn simulated_fires_moments_in_time_order_once() {
        let mut deck = Simulated::new(script());
        deck.advance(0.0);
        let fired = deck.advance(1.5);
        assert_eq!(fired.len(), 2);
        assert_eq!(fired[0].kind, MomentKind::Build);
        assert_eq!(fired[0].time, 1.0);
        assert_eq!(fired[1].kind, MomentKind::Breakdown);
        assert!(deck.advance(1.9).is_empty(), "moments must not re-fire");
        let fired = deck.advance(2.0);
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].kind, MomentKind::Drop);
    }

    #[test]
    fn simulated_pause_freezes_and_resume_continues() {
        let mut deck = Simulated::new(script());
        deck.advance(0.0);
        deck.advance(1.0);
        deck.pause();
        assert_eq!(deck.rate(), 0.0);
        deck.advance(3.0);
        assert_eq!(deck.position(), 1.0);
        deck.play();
        assert_eq!(deck.rate(), 1.0);
        deck.advance(4.0);
        assert_eq!(deck.position(), 2.0);
    }

    #[test]
    fn simulated_stops_at_the_end_of_the_track() {
        let mut deck = Simulated::new(DeckScript {
            track_id: 1,
            bpm: 120.0,
            duration: 2.0,
            title: String::new(),
            artist: String::new(),
            key: String::new(),
            moments: vec![],
        });
        deck.advance(0.0);
        deck.advance(5.0);
        assert_eq!(deck.position(), 2.0);
        assert_eq!(deck.rate(), 0.0);
    }

    #[test]
    fn simulated_state_reports_track_position_bpm_and_grid() {
        let script = script();
        let mut deck = Simulated::new(script.clone());
        deck.advance(0.0);
        deck.advance(1.0);
        let state = deck.state();
        assert_eq!(state.track_id, Some(script.track_id));
        assert_eq!(state.position, 1.0);
        assert_eq!(state.bpm, script.bpm);
        assert_eq!(state.grid, script.grid());
        assert_eq!(state.track, script.identity());
        assert_eq!(deck.script(), &script);
    }

    #[test]
    fn simulated_is_deterministic_given_the_clock() {
        fn run(nows: &[f32]) -> (DeckState, Vec<Vec<Moment>>) {
            let mut deck = Simulated::new(script());
            let mut events = Vec::new();
            for &now in nows {
                events.push(deck.advance(now));
            }
            (deck.state(), events)
        }
        let (a_state, a_events) = run(&[0.0, 1.0, 2.0]);
        let (b_state, b_events) = run(&[0.0, 1.0, 2.0]);
        assert_eq!(a_state, b_state);
        assert_eq!(a_events, b_events);
    }

    /// L1NK's reading of a capture: one line per status packet and per
    /// keep-alive, exactly as L1NK's own code reads them (its `ParseStatus`
    /// and `Discovery.Read`, via `tools/prodjlink-contract`).
    fn l1nk_reading(session: &str) -> String {
        let mut out = String::new();
        for packet in crate::prodjlink::parse_session(session).unwrap() {
            let Some(typ) = crate::prodjlink::packet_type(&packet.bytes) else {
                continue;
            };
            if packet.port == crate::prodjlink::port::STATUS
                && typ == crate::prodjlink::packet_type::CDJ_STATUS
            {
                if let Some(status) = crate::prodjlink::parse_status(&packet.bytes) {
                    out.push_str("status ");
                    out.push_str(&status.l1nk_string());
                    out.push('\n');
                }
            } else if packet.port == crate::prodjlink::port::ANNOUNCE
                && typ == crate::prodjlink::packet_type::KEEP_ALIVE
            {
                if let Some(alive) = crate::prodjlink::parse_keep_alive(&packet.bytes) {
                    out.push_str(&alive.l1nk_string());
                    out.push('\n');
                }
            }
        }
        out
    }

    #[test]
    fn prodjlink_reads_a_decks_state_from_a_recorded_capture() {
        let mut deck = ProDJLink::new();
        deck.take_session(include_str!(
            "../tests/fixtures/cdj-3000-playing-link-track.session"
        ))
        .unwrap();
        let state = deck.state();
        assert_eq!(state.track_id, Some(1_996_050_412));
        assert_eq!(state.position, 2.47f32);
        assert!((state.bpm - 120.13f32).abs() < 0.01, "bpm {}", state.bpm);
        assert_eq!(state.grid, uniform_grid(120.13, 40.0));
        // The link carries no title: the show matches the track by its id.
        assert_eq!(state.track, None);
    }

    #[test]
    fn prodjlink_reads_a_track_loading_into_a_deck() {
        let mut deck = ProDJLink::new();
        deck.take_session(include_str!(
            "../tests/fixtures/cdj-3000-loading-link-track.session"
        ))
        .unwrap();
        let state = deck.state();
        assert_eq!(state.track_id, Some(1_996_050_412));
        assert!((state.bpm - 120.13f32).abs() < 0.01, "bpm {}", state.bpm);
        assert_eq!(state.grid, uniform_grid(120.13, 40.0));
    }

    #[test]
    fn prodjlink_reads_an_older_decks_tempo_and_beat() {
        let mut deck = ProDJLink::new();
        deck.take_session(include_str!(
            "../tests/fixtures/xdj-1000mk2-playing.session"
        ))
        .unwrap();
        let state = deck.state();
        assert_eq!(state.track_id, Some(63));
        assert!((state.bpm - 126.0f32).abs() < 0.01, "bpm {}", state.bpm);
        // No position packet: the grid is tempo-only, with no beat positions.
        assert_eq!(state.grid.bpm, 126.0f32);
        assert!(state.grid.beats.is_empty());
        assert_eq!(state.position, 0.0f32);
    }

    #[test]
    fn prodjlink_keeps_the_last_good_state() {
        let mut deck = ProDJLink::default();
        assert_eq!(deck.state(), DeckState::empty());
        assert!(deck.advance(1.0).is_empty());
        // A datagram that is not a link packet leaves the state standing.
        deck.take_packet(b"not a link packet");
        assert_eq!(deck.state(), DeckState::empty());
    }

    #[test]
    fn prodjlink_reads_a_capture_from_a_reader() {
        let mut deck = ProDJLink::new();
        deck.read_session(include_str!("../tests/fixtures/xdj-1000mk2-playing.session").as_bytes());
        assert_eq!(deck.state().track_id, Some(63));
    }

    #[test]
    fn prodjlink_reads_l1nks_reading_of_the_captures() {
        // The differential check: the same capture read by L1NK (its Go, via
        // tools/prodjlink-contract) and by the Rust port, diffed. A mismatch
        // is a bug in one of them.
        for (session, golden) in [
            (
                include_str!("../tests/fixtures/cdj-3000-playing-link-track.session"),
                include_str!("../tests/fixtures/cdj-3000-playing-link-track.l1nk"),
            ),
            (
                include_str!("../tests/fixtures/cdj-3000-loading-link-track.session"),
                include_str!("../tests/fixtures/cdj-3000-loading-link-track.l1nk"),
            ),
            (
                include_str!("../tests/fixtures/cdj-3000-joining.session"),
                include_str!("../tests/fixtures/cdj-3000-joining.l1nk"),
            ),
            (
                include_str!("../tests/fixtures/xdj-1000mk2-playing.session"),
                include_str!("../tests/fixtures/xdj-1000mk2-playing.l1nk"),
            ),
        ] {
            assert_eq!(l1nk_reading(session), golden);
        }
    }

    #[test]
    fn mic_reports_an_empty_deck_and_no_moments() {
        let mut mic = Mic;
        assert_eq!(mic.state(), DeckState::empty());
        assert!(mic.advance(10.0).is_empty());
        assert_eq!(mic.state(), DeckState::empty());
    }

    #[test]
    fn source_names_each_kind() {
        assert_eq!(Source::deck().name(), "deck");
        assert_eq!(Source::mic().name(), "mic");
        assert_eq!(
            Source::rehearsal(DeckScript {
                track_id: 1,
                bpm: 120.0,
                duration: 10.0,
                title: String::new(),
                artist: String::new(),
                key: String::new(),
                moments: vec![],
            })
            .name(),
            "rehearsal"
        );
    }

    #[test]
    fn source_delegates_to_each_watcher() {
        let mut rehearsal = Source::rehearsal(DeckScript {
            track_id: 9,
            bpm: 126.0,
            duration: 10.0,
            title: "Boogie — csquared".to_string(),
            artist: "boogie".to_string(),
            key: "8A".to_string(),
            moments: vec![],
        });
        assert_eq!(rehearsal.state().track_id, Some(9));
        rehearsal.advance(0.0);
        rehearsal.advance(1.0);
        assert_eq!(rehearsal.state().position, 1.0);

        let mut deck = Source::deck();
        assert_eq!(deck.state(), DeckState::empty());
        assert!(deck.advance(1.0).is_empty());

        let mut mic = Source::mic();
        assert_eq!(mic.state(), DeckState::empty());
        assert!(mic.advance(1.0).is_empty());
    }
}
