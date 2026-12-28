//! The deck source: a [`DeckWatcher`] and its two implementations.
//!
//! The show's auto-pilot follows a deck, never a clock, so it reads the live
//! deck state — which track, where in it, how fast, and the beat grid — from
//! a [`DeckWatcher`]. Two watchers cover the two ways a show runs:
//!
//! - [`Simulated`] plays a [`DeckScript`] against a clock: the fully-tested
//!   path, for tests and rehearsal. Its position advances and its moments
//!   fire as the position passes them.
//! - [`ProDJLink`] reads cdj10k's live deck state from its `follow` interface
//!   (the logfmt lines `cdj10k-cli follow` prints). Best-effort: the real
//!   players are not on the VPN, so it is tested against a recorded capture
//!   of those lines and fails soft — a line it cannot read leaves the last
//!   good state standing.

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

/// A track's metadata as `cdj10k-cli follow` fetched it: the id, its nominal
/// tempo, and its length.
#[derive(Debug, Clone, PartialEq)]
pub struct TrackInfo {
    pub id: u32,
    /// Nominal tempo in BPM (before pitch).
    pub bpm: f32,
    /// Length in seconds.
    pub length: f32,
    /// The track's title, as `fetched` reports it.
    pub title: String,
    /// The track's artist, as `fetched` reports it.
    pub artist: String,
    /// The track's Camelot key, as `fetched` reports it.
    pub key: String,
}

/// Reads cdj10k's live deck state from its `follow` interface: the logfmt
/// lines `cdj10k-cli follow` prints. Feed it lines as they arrive
/// ([`ProDJLink::take_line`]) or a whole recorded capture
/// ([`ProDJLink::take`], [`ProDJLink::read_from`]); it keeps the latest deck
/// state and the loaded track's grid.
///
/// Best-effort: a line it cannot read is skipped and the last good state
/// stands.
#[derive(Debug, Clone, PartialEq)]
pub struct ProDJLink {
    state: DeckState,
    loaded: Option<TrackInfo>,
}

impl ProDJLink {
    /// A watcher that has heard nothing yet.
    pub fn new() -> Self {
        ProDJLink {
            state: DeckState::empty(),
            loaded: None,
        }
    }

    /// Fold one follow line into the state. Recognizes the `deck=` line
    /// (per-deck state) and the `fetched=` line (the loaded track's grid);
    /// anything else is ignored.
    pub fn take_line(&mut self, line: &str) {
        if let Some(info) = parse_fetched_line(line) {
            self.loaded = Some(info);
        }
        if let Some(state) = parse_deck_line(line) {
            self.state = grid_state(state, self.loaded.as_ref());
        }
    }

    /// Read a whole capture (a file of follow lines) through [`ProDJLink::take_line`].
    pub fn take(&mut self, text: &str) {
        for line in text.lines() {
            self.take_line(line);
        }
    }

    /// Feed every line of `reader` (the stdout of `cdj10k-cli follow`, or a
    /// recorded capture) into the watcher, until EOF or the first read error.
    pub fn read_from<R: BufRead>(&mut self, reader: R) {
        let mut lines = reader.lines();
        while let Some(Ok(line)) = lines.next() {
            self.take_line(&line);
        }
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

/// Combine a parsed deck line's state with the loaded track's grid (a uniform
/// grid from the track's nominal tempo and length), falling back to a
/// tempo-only grid when the track has not been fetched.
fn grid_state(mut state: DeckState, loaded: Option<&TrackInfo>) -> DeckState {
    match loaded {
        Some(info) if state.track_id == Some(info.id) => {
            state.grid = uniform_grid(info.bpm, info.length);
            state.track = Some(Track {
                title: info.title.clone(),
                artist: info.artist.clone(),
                tempo: info.bpm,
                key: info.key.clone(),
            });
        }
        _ => {
            state.grid = BeatGrid {
                bpm: state.bpm,
                beats: Vec::new(),
            };
        }
    }
    state
}

/// Parse one `deck=` follow line into a [`DeckState`] (its grid empty; the
/// watcher fills it from the fetched track).
///
/// The line is the logfmt `cdj10k-cli follow` prints per deck:
///
/// ```text
/// deck=1 track="artist - Title" id=123 src=1/usb pos=1:02.456 beat=4.02 \
/// bar=1 bpm=126.00 pitch=+0.00 state=playing ...
/// ```
///
/// Returns `None` for any other line.
pub fn parse_deck_line(line: &str) -> Option<DeckState> {
    let fields = parse_logfmt(line)?;
    if fields.first().map(|(k, _)| k.as_str()) != Some("deck") {
        return None;
    }
    let mut state = DeckState::empty();
    for (key, value) in &fields {
        match key.as_str() {
            "id" => state.track_id = value.parse().ok(),
            "pos" => state.position = parse_clock(value).unwrap_or(0.0),
            "bpm" => state.bpm = value.parse::<f32>().ok().unwrap_or(0.0),
            _ => {}
        }
    }
    Some(state)
}

/// Parse one `fetched` follow line into a [`TrackInfo`].
///
/// The line is the logfmt `cdj10k-cli follow` prints when it fetches a deck's
/// track — the bare `fetched` marker, then the fields:
///
/// ```text
/// fetched deck=1 id=123 title="Boogie — csquared" artist="boogie" \
/// bpm=126.00 key=8A length=3:24.000 beats=679 ...
/// ```
///
/// Returns `None` for any other line or a line missing its id, bpm, or length.
pub fn parse_fetched_line(line: &str) -> Option<TrackInfo> {
    let fields = parse_logfmt(line.trim_start().strip_prefix("fetched")?)?;
    let mut id = None;
    let mut bpm = None;
    let mut length = None;
    let mut title = String::new();
    let mut artist = String::new();
    let mut key = String::new();
    for (field, value) in &fields {
        match field.as_str() {
            "id" => id = value.parse().ok(),
            "bpm" => bpm = value.parse().ok(),
            "length" => length = parse_clock(value),
            "title" => title = value.clone(),
            "artist" => artist = value.clone(),
            "key" => key = value.clone(),
            _ => {}
        }
    }
    match (id, bpm, length) {
        (Some(id), Some(bpm), Some(length)) => Some(TrackInfo {
            id,
            bpm,
            length,
            title,
            artist,
            key,
        }),
        _ => None,
    }
}

/// Parse a clock value (`M:SS.mmm`) into seconds, or `None` for `-` (the
/// value `follow` prints for a deck with no position).
pub fn parse_clock(value: &str) -> Option<f32> {
    if value == "-" || value.is_empty() {
        return None;
    }
    let (minutes, seconds) = value.split_once(':')?;
    let minutes: f32 = minutes.parse().ok()?;
    let seconds: f32 = seconds.parse().ok()?;
    Some(minutes * 60.0 + seconds)
}

/// Parse one logfmt line into ordered `(key, value)` pairs. Values are
/// unquoted and unescaped; a line with a key and no `=` or with an
/// unterminated quote is `None`.
pub fn parse_logfmt(line: &str) -> Option<Vec<(String, String)>> {
    let bytes = line.as_bytes();
    let mut fields = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let key_start = i;
        while i < bytes.len() && bytes[i] != b'=' && !bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'=' {
            return None;
        }
        let key = line[key_start..i].to_string();
        i += 1;
        let value;
        if i < bytes.len() && bytes[i] == b'"' {
            i += 1;
            let mut out: Vec<u8> = Vec::new();
            let mut closed = false;
            while i < bytes.len() {
                match bytes[i] {
                    b'\\' => {
                        i += 1;
                        if i < bytes.len() {
                            out.push(bytes[i]);
                            i += 1;
                        }
                    }
                    b'"' => {
                        i += 1;
                        closed = true;
                        break;
                    }
                    b => {
                        out.push(b);
                        i += 1;
                    }
                }
            }
            if !closed {
                return None;
            }
            value = String::from_utf8(out).ok()?;
        } else {
            let value_start = i;
            while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            value = line[value_start..i].to_string();
        }
        fields.push((key, value));
    }
    Some(fields)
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

    #[test]
    fn parse_clock_reads_minutes_seconds_and_the_dash() {
        assert_eq!(parse_clock("1:02.456"), Some(62.456));
        assert_eq!(parse_clock("0:00.000"), Some(0.0));
        assert_eq!(parse_clock("3:24.000"), Some(204.0));
        assert_eq!(parse_clock("-"), None);
        assert_eq!(parse_clock(""), None);
        assert_eq!(parse_clock("nocolon"), None);
    }

    #[test]
    fn parse_logfmt_splits_bare_and_quoted_values() {
        let fields = parse_logfmt(r#"deck=1 track="boogie - Boogie" bpm=126.00"#).unwrap();
        assert_eq!(
            fields,
            vec![
                ("deck".to_string(), "1".to_string()),
                ("track".to_string(), "boogie - Boogie".to_string()),
                ("bpm".to_string(), "126.00".to_string()),
            ]
        );
    }

    #[test]
    fn parse_logfmt_unescapes_quotes_and_backslashes() {
        let fields = parse_logfmt(r#"title="a \"quoted\" and \\ backslash" x=1"#).unwrap();
        assert_eq!(fields[0].1, "a \"quoted\" and \\ backslash");
        assert_eq!(fields[1], ("x".to_string(), "1".to_string()));
    }

    #[test]
    fn parse_logfmt_rejects_malformed_lines() {
        assert_eq!(parse_logfmt("noequals"), None);
        assert_eq!(parse_logfmt("key=\"unterminated"), None);
    }

    #[test]
    fn parse_logfmt_skips_trailing_whitespace() {
        let fields = parse_logfmt("a=1 ").unwrap();
        assert_eq!(fields, vec![("a".to_string(), "1".to_string())]);
    }

    #[test]
    fn parse_deck_line_reads_track_position_and_bpm() {
        let line = r#"deck=1 track="boogie - Boogie — csquared" id=123 src=1/usb pos=1:02.456 beat=4.02 bar=1 bpm=126.00 pitch=+0.00 state=playing loop=no onair=yes master=yes live=yes precise=yes jumps=0"#;
        let state = parse_deck_line(line).unwrap();
        assert_eq!(state.track_id, Some(123));
        assert_eq!(state.position, 62.456);
        assert_eq!(state.bpm, 126.0);
    }

    #[test]
    fn parse_deck_line_ignores_other_lines_and_empty_decks() {
        assert!(parse_deck_line("state=listening").is_none());
        assert!(parse_deck_line("fetched deck=1 id=1 bpm=126.00 length=3:24.000").is_none());
        let empty = parse_deck_line("deck=2 track=- pos=- bpm=- pitch=+0.00 state=empty").unwrap();
        assert_eq!(empty.track_id, None);
        assert_eq!(empty.position, 0.0);
        assert_eq!(empty.bpm, 0.0);
    }

    #[test]
    fn parse_fetched_line_reads_id_bpm_and_length() {
        let line = r#"fetched deck=1 id=123 title="Boogie — csquared" artist="boogie" bpm=126.00 key=8A length=3:24.000 beats=679 cues=5 phrases=4 wave=1200 path="/C/Contents/..." via=nfs"#;
        let info = parse_fetched_line(line).unwrap();
        assert_eq!(info.id, 123);
        assert_eq!(info.bpm, 126.0);
        assert_eq!(info.length, 204.0);
        assert_eq!(info.title, "Boogie — csquared");
        assert_eq!(info.artist, "boogie");
        assert_eq!(info.key, "8A");
    }

    #[test]
    fn parse_fetched_line_requires_id_bpm_and_length() {
        assert!(parse_fetched_line("deck=1 id=123 bpm=126.00").is_none());
        assert!(parse_fetched_line("fetched deck=1 id=123 bpm=126.00").is_none());
    }

    #[test]
    fn prodjlink_reads_a_recorded_capture() {
        let capture = "\
state=listening
loaded deck=1 id=123 src=1/usb type=1
fetched deck=1 id=123 title=\"Boogie\" artist=\"boogie\" bpm=126.00 key=8A length=3:24.000 beats=679 cues=5
deck=1 track=\"boogie - Boogie\" id=123 src=1/usb pos=1:02.456 beat=4.02 bar=1 bpm=126.00 pitch=+0.00 state=playing
deck=1 track=\"boogie - Boogie\" id=123 src=1/usb pos=1:03.000 beat=4.10 bar=1 bpm=126.00 pitch=+0.00 state=playing
";
        let mut watcher = ProDJLink::new();
        watcher.take(capture);
        let state = watcher.state();
        assert_eq!(state.track_id, Some(123));
        assert_eq!(state.position, 63.0);
        assert_eq!(state.bpm, 126.0);
        assert_eq!(state.grid, uniform_grid(126.0, 204.0));
        assert_eq!(
            state.track,
            Some(Track {
                title: "Boogie".to_string(),
                artist: "boogie".to_string(),
                tempo: 126.0,
                key: "8A".to_string(),
            })
        );
    }

    #[test]
    fn prodjlink_is_best_effort_and_keeps_the_last_good_state() {
        let mut watcher = ProDJLink::default();
        assert_eq!(watcher.state(), DeckState::empty());
        assert!(watcher.advance(1.0).is_empty());
        watcher.take_line("note: something it cannot parse");
        assert_eq!(watcher.state(), DeckState::empty());
        watcher.take_line("deck=1 id=7 pos=0:01.000 bpm=124.00");
        let state = watcher.state();
        assert_eq!(state.track_id, Some(7));
        assert_eq!(state.bpm, 124.0);
        // No fetched track: the grid is tempo-only, with no beat positions.
        assert_eq!(state.grid.bpm, 124.0);
        assert!(state.grid.beats.is_empty());
        watcher.take_line("garbage no equals");
        assert_eq!(watcher.state(), state);
    }

    #[test]
    fn prodjlink_uses_only_the_matching_fetched_track() {
        let mut watcher = ProDJLink::new();
        watcher.take_line("fetched deck=1 id=1 bpm=126.00 length=3:00.000");
        watcher.take_line("deck=2 id=2 pos=0:01.000 bpm=124.00");
        assert_eq!(watcher.state().grid.bpm, 124.0);
        assert!(watcher.state().grid.beats.is_empty());
        assert_eq!(watcher.state().track, None);
    }

    #[test]
    fn prodjlink_reads_from_a_reader() {
        let mut watcher = ProDJLink::new();
        watcher.read_from(std::io::Cursor::new(
            b"deck=1 id=9 pos=0:02.000 bpm=128.00\n".to_vec(),
        ));
        assert_eq!(watcher.state().track_id, Some(9));
        assert_eq!(watcher.state().position, 2.0);
        assert_eq!(watcher.state().bpm, 128.0);
    }
}
