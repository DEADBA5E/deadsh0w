//! deadsh0w's data model: the mockup's words as serde types.
//!
//! Everything here round-trips through JSON (`serde` + `serde_json`), so a
//! `Reading` can be parsed from a JSON reading file and a `Viz`, `Patch`,
//! `Look`, or `Timeline` can be saved and loaded unchanged.
//!
//! The model has four layers, matching the mockup's "a viz is a synth, a
//! patch is a preset":
//!
//! - [`Reading`] — a track's analysis: energy bands, moments, hot cues, and a
//!   beat grid.
//! - [`Timeline`] — ordered [`Section`]s; each section spans a range and
//!   carries a [`Look`] and a [`Transition`].
//! - [`Look`] — a viz id, a [`Patch`], and a [`Follow`] (how the look rides the
//!   track: low/mid/high/moments with an amount).
//! - [`Viz`] — a viz's contract: name, params, lanes, choices, and a patch bank.
//!   [`describe`] returns that contract as a plain struct.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// A track's analysis, as read from a JSON reading file.
///
/// `energy` is four bands sampled at a fixed rate; `moments` are the drop,
/// build, breakdown, and phrase markers; `hot_cues` are the performer's jump
/// points; `beat_grid` is the tempo and the beat positions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reading {
    pub energy: Energy,
    pub moments: Vec<Moment>,
    pub hot_cues: Vec<HotCue>,
    pub beat_grid: BeatGrid,
}

/// Energy bands, sampled at `hz` samples per second.
///
/// `low`, `mid`, `high`, and `full` are parallel series — one value per sample —
/// so `low[i]`, `mid[i]`, `high[i]`, and `full[i]` describe sample `i`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Energy {
    /// Sample rate in Hz. The mockup's analysis runs at 20 Hz.
    pub hz: f32,
    pub low: Vec<f32>,
    pub mid: Vec<f32>,
    pub high: Vec<f32>,
    pub full: Vec<f32>,
}

/// A moment in the track, with the time it lands at (seconds).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Moment {
    pub kind: MomentKind,
    pub time: f32,
}

/// The kinds of moment a reading marks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MomentKind {
    Drop,
    Build,
    Breakdown,
    Phrase,
}

/// A hot cue: a named jump point in the track (seconds).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HotCue {
    pub label: String,
    pub time: f32,
}

/// The beat grid: tempo in BPM and the beat positions (seconds).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BeatGrid {
    pub bpm: f32,
    pub beats: Vec<f32>,
}

/// A cut's timeline: ordered sections.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Timeline {
    pub sections: Vec<Section>,
}

/// One timeline section: a span, the look it shows, and how it gets there.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Section {
    pub span: Span,
    pub look: Look,
    pub transition: Transition,
}

/// A half-open time span, `start..end`, in seconds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Span {
    pub start: f32,
    pub end: f32,
}

impl Span {
    pub const fn new(start: f32, end: f32) -> Self {
        Self { start, end }
    }

    /// Length of the span in seconds.
    pub fn length(&self) -> f32 {
        self.end - self.start
    }
}

/// A look: which viz, which patch, and what it follows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Look {
    /// The viz id (the viz's [`Viz::name`]).
    pub viz: String,
    pub patch: Patch,
    pub follow: Follow,
}

/// How a look follows the track: one band or the moments, with an amount.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Follow {
    pub by: FollowKind,
    pub amount: f32,
}

/// The lanes a look can follow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FollowKind {
    Low,
    Mid,
    High,
    Moments,
}

/// How a section enters: a hard cut or a crossfade over `duration` seconds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Transition {
    pub kind: TransitionKind,
    /// Seconds over which the transition runs. Zero for a cut.
    pub duration: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TransitionKind {
    Cut,
    Crossfade,
}

/// A viz's contract: its name, knobs, follow kinds, choices, and patch bank.
///
/// "A viz is a synth, a patch is a preset": a viz declares the params a patch
/// can set, the follow kinds it can ride, the discrete choices, and the
/// presets already made for it. The follow kinds are the declaration of what
/// the viz follows: a generative viz lists the energy bands **and** the
/// moments, a band viz lists only the energy bands, and a media viz lists
/// nothing (its picture is the media, not the reading).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Viz {
    pub name: String,
    pub params: Vec<Param>,
    /// The follow kinds this viz declares it can follow: [`FollowKind::Low`],
    /// [`FollowKind::Mid`], [`FollowKind::High`], and — for the generative
    /// vizzes — [`FollowKind::Moments`]. Empty for media vizzes.
    pub follow: Vec<FollowKind>,
    pub choices: Vec<Choice>,
    pub patches: Vec<Patch>,
}

impl Viz {
    /// Whether the viz follows the track's moments (drop, build, breakdown,
    /// phrase), not only the energy bands. This is what the editor shows as
    /// "supports moments".
    pub fn supports_moments(&self) -> bool {
        self.follow.contains(&FollowKind::Moments)
    }

    /// Whether the viz follows any energy band (low, mid, high).
    pub fn supports_bands(&self) -> bool {
        self.follow
            .iter()
            .any(|k| matches!(k, FollowKind::Low | FollowKind::Mid | FollowKind::High))
    }
}

/// A continuous param: a keyed knob with a range and a default.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Param {
    pub key: String,
    pub min: f32,
    pub max: f32,
    pub default: f32,
}

/// A discrete choice: a keyed selector with options and a default.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Choice {
    pub key: String,
    pub options: Vec<String>,
    pub default: String,
}

/// A patch: a named set of values over a viz's params.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Patch {
    pub name: String,
    /// Param key → value. `BTreeMap` keeps JSON output ordered and stable.
    pub values: BTreeMap<String, f32>,
}

/// What [`describe`] returns: a viz's contract, minus its name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VizDescription {
    pub params: Vec<Param>,
    pub follow: Vec<FollowKind>,
    pub choices: Vec<Choice>,
    pub patches: Vec<Patch>,
}

/// A viz's contract: `{ params, follow, choices, patches }`.
pub fn describe(viz: &Viz) -> VizDescription {
    VizDescription {
        params: viz.params.clone(),
        follow: viz.follow.clone(),
        choices: viz.choices.clone(),
        patches: viz.patches.clone(),
    }
}

/// A track's identity: the four fields a set matches a playing track on.
///
/// The mockup's deck reports a track as its title, artist, tempo, and key;
/// a [`Set`] matches that identity to the track's look, so the show's
/// auto-pilot can follow the right viz + patch as the track plays.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub title: String,
    pub artist: String,
    /// Tempo in BPM.
    pub tempo: f32,
    /// The Camelot key (`8A`, `3B`, …), as the deck reports it.
    pub key: String,
}

/// One entry in a set: a track and the look it plays with (viz + patch).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SetEntry {
    pub track: Track,
    /// The viz id (the viz's [`Viz::name`]).
    pub viz: String,
    pub patch: Patch,
}

/// A set: an ordered tracklist read from a cdb playlist, with a look per track.
///
/// The mockup's render + show screens list the set in order — "Tonight @ The
/// Hole" is four tracks, each with its own viz + patch. A set reads from a JSON
/// cdb playlist fixture ([`CDB_PLAYLIST_FIXTURE`]) and matches a playing track
/// to its look by identity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Set {
    pub name: String,
    pub tracks: Vec<SetEntry>,
}

impl Set {
    /// Build a set from a JSON cdb playlist fixture.
    pub fn from_playlist(json: &str) -> Result<Set, serde_json::Error> {
        serde_json::from_str(json)
    }

    /// An empty set: no tracks, no looks. The show's go-live state — a set is
    /// optional, never required, and an empty one means the fallback is on air
    /// until a track matches.
    pub fn empty() -> Set {
        Set {
            name: "go-live".to_string(),
            tracks: Vec::new(),
        }
    }

    /// Match a playing track to its look by identity (title, artist, tempo,
    /// key). Returns the entry whose track matches all four fields, or `None`
    /// when the set has no look for the track.
    pub fn look_for(&self, track: &Track) -> Option<&SetEntry> {
        self.tracks.iter().find(|entry| entry.track == *track)
    }
}

/// The mockup's cdb playlist "Tonight @ The Hole" as a JSON fixture: four
/// tracks in order, each with the look (viz + patch) it plays with.
///
/// This is the set the render + show screens preview: Boogie → loom, Somebody
/// To Love → landscape, Midnight City → e8, Windowlicker → sand.
pub const CDB_PLAYLIST_FIXTURE: &str = r#"{
  "name": "Tonight @ The Hole",
  "tracks": [
    {
      "track": { "title": "Boogie — csquared", "artist": "boogie", "tempo": 126.0, "key": "8A" },
      "viz": "loom",
      "patch": { "name": "the look", "values": { "density": 0.75 } }
    },
    {
      "track": { "title": "Somebody To Love", "artist": "queen", "tempo": 124.0, "key": "3B" },
      "viz": "landscape",
      "patch": { "name": "cymatics", "values": {} }
    },
    {
      "track": { "title": "Midnight City", "artist": "m83", "tempo": 128.0, "key": "5A" },
      "viz": "e8",
      "patch": { "name": "the gate", "values": {} }
    },
    {
      "track": { "title": "Windowlicker", "artist": "aphex twin", "tempo": 122.0, "key": "6A" },
      "viz": "sand",
      "patch": { "name": "drift", "values": { "rate": 1.0, "lookahead": 0.5 } }
    }
  ]
}"#;

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_reading() -> Reading {
        Reading {
            energy: Energy {
                hz: 20.0,
                low: vec![0.1, 0.2, 0.3],
                mid: vec![0.4, 0.5, 0.6],
                high: vec![0.7, 0.8, 0.9],
                full: vec![1.0, 1.1, 1.2],
            },
            moments: vec![
                Moment {
                    kind: MomentKind::Drop,
                    time: 32.0,
                },
                Moment {
                    kind: MomentKind::Build,
                    time: 24.0,
                },
                Moment {
                    kind: MomentKind::Breakdown,
                    time: 60.0,
                },
                Moment {
                    kind: MomentKind::Phrase,
                    time: 16.0,
                },
            ],
            hot_cues: vec![
                HotCue {
                    label: "A".to_string(),
                    time: 0.0,
                },
                HotCue {
                    label: "drop".to_string(),
                    time: 32.0,
                },
            ],
            beat_grid: BeatGrid {
                bpm: 126.0,
                beats: vec![0.0, 0.47619, 0.95238, 1.42857],
            },
        }
    }

    fn sample_viz() -> Viz {
        Viz {
            name: "loom".to_string(),
            params: vec![Param {
                key: "density".to_string(),
                min: 0.0,
                max: 1.0,
                default: 0.5,
            }],
            follow: vec![
                FollowKind::Low,
                FollowKind::Mid,
                FollowKind::High,
                FollowKind::Moments,
            ],
            choices: vec![Choice {
                key: "shape".to_string(),
                options: vec!["1:1".to_string(), "9:16".to_string()],
                default: "9:16".to_string(),
            }],
            patches: vec![Patch {
                name: "the look".to_string(),
                values: BTreeMap::from([("density".to_string(), 0.75)]),
            }],
        }
    }

    fn sample_timeline() -> Timeline {
        Timeline {
            sections: vec![
                Section {
                    span: Span::new(0.0, 30.0),
                    look: Look {
                        viz: "loom".to_string(),
                        patch: Patch {
                            name: "the look".to_string(),
                            values: BTreeMap::from([("density".to_string(), 0.75)]),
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
                },
                Section {
                    span: Span::new(30.0, 45.0),
                    look: Look {
                        viz: "clip".to_string(),
                        patch: Patch {
                            name: "a film".to_string(),
                            values: BTreeMap::new(),
                        },
                        follow: Follow {
                            by: FollowKind::High,
                            amount: 0.5,
                        },
                    },
                    transition: Transition {
                        kind: TransitionKind::Crossfade,
                        duration: 1.0,
                    },
                },
            ],
        }
    }

    #[test]
    fn reading_round_trips_through_json() {
        let reading = sample_reading();
        let json = serde_json::to_string(&reading).unwrap();
        let back: Reading = serde_json::from_str(&json).unwrap();
        assert_eq!(reading, back);
    }

    #[test]
    fn reading_parses_a_json_reading_file() {
        let json = r#"{
            "energy": {
                "hz": 20.0,
                "low": [0.1, 0.2],
                "mid": [0.3, 0.4],
                "high": [0.5, 0.6],
                "full": [0.7, 0.8]
            },
            "moments": [
                { "kind": "drop", "time": 32.0 },
                { "kind": "build", "time": 24.0 },
                { "kind": "breakdown", "time": 60.0 },
                { "kind": "phrase", "time": 16.0 }
            ],
            "hot_cues": [
                { "label": "A", "time": 0.0 }
            ],
            "beat_grid": { "bpm": 126.0, "beats": [0.0, 0.476] }
        }"#;
        let reading: Reading = serde_json::from_str(json).unwrap();
        assert_eq!(reading.energy.hz, 20.0);
        assert_eq!(reading.energy.low, vec![0.1, 0.2]);
        assert_eq!(reading.moments[0].kind, MomentKind::Drop);
        assert_eq!(reading.moments[2].kind, MomentKind::Breakdown);
        assert_eq!(reading.moments[3].kind, MomentKind::Phrase);
        assert_eq!(reading.hot_cues[0].label, "A");
        assert_eq!(reading.beat_grid.bpm, 126.0);
        assert_eq!(reading.beat_grid.beats.len(), 2);
    }

    #[test]
    fn timeline_round_trips_through_json() {
        let timeline = sample_timeline();
        let json = serde_json::to_string(&timeline).unwrap();
        let back: Timeline = serde_json::from_str(&json).unwrap();
        assert_eq!(timeline, back);
    }

    #[test]
    fn span_length_is_end_minus_start() {
        assert_eq!(Span::new(10.0, 40.0).length(), 30.0);
    }

    #[test]
    fn viz_round_trips_through_json() {
        let viz = sample_viz();
        let json = serde_json::to_string(&viz).unwrap();
        let back: Viz = serde_json::from_str(&json).unwrap();
        assert_eq!(viz, back);
    }

    #[test]
    fn look_and_follow_round_trip_through_json() {
        let look = sample_timeline().sections[0].look.clone();
        let json = serde_json::to_string(&look).unwrap();
        let back: Look = serde_json::from_str(&json).unwrap();
        assert_eq!(look, back);
    }

    #[test]
    fn follow_kinds_serialize_lowercase() {
        assert_eq!(serde_json::to_string(&FollowKind::Low).unwrap(), "\"low\"");
        assert_eq!(serde_json::to_string(&FollowKind::Mid).unwrap(), "\"mid\"");
        assert_eq!(
            serde_json::to_string(&FollowKind::High).unwrap(),
            "\"high\""
        );
        assert_eq!(
            serde_json::to_string(&FollowKind::Moments).unwrap(),
            "\"moments\""
        );
    }

    #[test]
    fn moment_kinds_serialize_lowercase() {
        assert_eq!(
            serde_json::to_string(&MomentKind::Drop).unwrap(),
            "\"drop\""
        );
        assert_eq!(
            serde_json::to_string(&MomentKind::Build).unwrap(),
            "\"build\""
        );
        assert_eq!(
            serde_json::to_string(&MomentKind::Breakdown).unwrap(),
            "\"breakdown\""
        );
        assert_eq!(
            serde_json::to_string(&MomentKind::Phrase).unwrap(),
            "\"phrase\""
        );
    }

    #[test]
    fn transition_kinds_serialize_lowercase() {
        assert_eq!(
            serde_json::to_string(&TransitionKind::Cut).unwrap(),
            "\"cut\""
        );
        assert_eq!(
            serde_json::to_string(&TransitionKind::Crossfade).unwrap(),
            "\"crossfade\""
        );
    }

    #[test]
    fn describe_returns_the_viz_contract() {
        let viz = sample_viz();
        let desc = describe(&viz);
        assert_eq!(desc.params, viz.params);
        assert_eq!(desc.follow, viz.follow);
        assert_eq!(desc.choices, viz.choices);
        assert_eq!(desc.patches, viz.patches);
    }

    #[test]
    fn viz_declares_its_follow_kinds() {
        let viz = sample_viz();
        assert!(viz.supports_moments());
        assert!(viz.supports_bands());

        // A band-only viz follows the energy bands, never the moments.
        let bands_only = Viz {
            follow: vec![FollowKind::Low, FollowKind::Mid, FollowKind::High],
            ..viz.clone()
        };
        assert!(bands_only.supports_bands());
        assert!(!bands_only.supports_moments());

        // A media viz follows nothing.
        let media = Viz {
            follow: vec![],
            ..viz
        };
        assert!(!media.supports_bands());
        assert!(!media.supports_moments());
    }

    #[test]
    fn describe_round_trips_through_json() {
        let desc = describe(&sample_viz());
        let json = serde_json::to_string(&desc).unwrap();
        let back: VizDescription = serde_json::from_str(&json).unwrap();
        assert_eq!(desc, back);
    }

    #[test]
    fn patch_values_keep_stable_json_order() {
        let patch = Patch {
            name: "p".to_string(),
            values: BTreeMap::from([
                ("z".to_string(), 1.0),
                ("a".to_string(), 2.0),
                ("m".to_string(), 3.0),
            ]),
        };
        let json = serde_json::to_string(&patch).unwrap();
        assert_eq!(json, r#"{"name":"p","values":{"a":2.0,"m":3.0,"z":1.0}}"#);
    }

    #[test]
    fn set_builds_from_the_cdb_playlist_fixture() {
        let set = Set::from_playlist(CDB_PLAYLIST_FIXTURE).unwrap();
        assert_eq!(set.name, "Tonight @ The Hole");
        assert_eq!(set.tracks.len(), 4);

        // An ordered tracklist, one entry per track.
        let titles: Vec<&str> = set.tracks.iter().map(|e| e.track.title.as_str()).collect();
        assert_eq!(
            titles,
            vec![
                "Boogie — csquared",
                "Somebody To Love",
                "Midnight City",
                "Windowlicker",
            ]
        );

        // A look per track: viz + patch, as the mockup lists them.
        assert_eq!(set.tracks[0].viz, "loom");
        assert_eq!(set.tracks[0].patch.name, "the look");
        assert_eq!(set.tracks[1].viz, "landscape");
        assert_eq!(set.tracks[1].patch.name, "cymatics");
        assert_eq!(set.tracks[2].viz, "e8");
        assert_eq!(set.tracks[2].patch.name, "the gate");
        assert_eq!(set.tracks[3].viz, "sand");
        assert_eq!(set.tracks[3].patch.name, "drift");
    }

    #[test]
    fn set_empty_has_no_tracks() {
        let set = Set::empty();
        assert_eq!(set.name, "go-live");
        assert!(set.tracks.is_empty());
        assert!(set
            .look_for(&Track {
                title: "anything".to_string(),
                artist: "anyone".to_string(),
                tempo: 120.0,
                key: "1A".to_string(),
            })
            .is_none());
    }

    #[test]
    fn set_matches_a_playing_track_by_identity() {
        let set = Set::from_playlist(CDB_PLAYLIST_FIXTURE).unwrap();
        let playing = Track {
            title: "Somebody To Love".to_string(),
            artist: "queen".to_string(),
            tempo: 124.0,
            key: "3B".to_string(),
        };
        let entry = set.look_for(&playing).unwrap();
        assert_eq!(entry.viz, "landscape");
        assert_eq!(entry.patch.name, "cymatics");
    }

    #[test]
    fn set_returns_none_for_an_unknown_track() {
        let set = Set::from_playlist(CDB_PLAYLIST_FIXTURE).unwrap();
        let unknown = Track {
            title: "Nope".to_string(),
            artist: "nobody".to_string(),
            tempo: 100.0,
            key: "1A".to_string(),
        };
        assert!(set.look_for(&unknown).is_none());
    }

    #[test]
    fn set_matching_requires_every_identity_field() {
        let set = Set::from_playlist(CDB_PLAYLIST_FIXTURE).unwrap();
        // Same title, artist, and key, but a different tempo: no match.
        let wrong_tempo = Track {
            title: "Somebody To Love".to_string(),
            artist: "queen".to_string(),
            tempo: 123.0,
            key: "3B".to_string(),
        };
        assert!(set.look_for(&wrong_tempo).is_none());
    }

    #[test]
    fn set_round_trips_through_json() {
        let set = Set::from_playlist(CDB_PLAYLIST_FIXTURE).unwrap();
        let json = serde_json::to_string(&set).unwrap();
        let back: Set = serde_json::from_str(&json).unwrap();
        assert_eq!(set, back);
    }

    #[test]
    fn set_from_playlist_rejects_invalid_json() {
        assert!(Set::from_playlist("not json").is_err());
    }
}
