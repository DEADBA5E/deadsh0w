//! A track's analysis: the cartridge interface.
//!
//! What the Pro DJ Link side hands the rendering engine, and what every
//! renderer reads: the high/mid/low waveform, the hot cues, the phrase
//! moments, the beat grid, and the tempo. Everything round-trips through JSON
//! (`serde` + `serde_json`), so a `Reading` is parsed from a JSON reading file
//! and the renderers read it unchanged.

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
}
