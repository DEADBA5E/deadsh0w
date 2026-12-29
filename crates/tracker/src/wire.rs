//! What a tracker on another screen is sent: the same model the droid's own
//! tracker draws, split by how often each part changes.

use crate::Model;
use serde::{Deserialize, Serialize};

/// Many times a second: the model without its heavy parts.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Live {
    pub model: Model,
    /// The host tracker's [`crate::Tracker::stamp`].
    pub stamp: u64,
    /// How long the heavy parts are now: columns, detail, grid, presets, cuts.
    pub shape: [usize; 5],
}

/// Once per track (and again when its detailed waveform arrives).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Heavy {
    pub track: String,
    pub columns: Vec<[u8; 3]>,
    pub detail: Vec<[u8; 3]>,
    pub grid: Vec<u32>,
    pub presets: Vec<String>,
    pub cuts: Vec<String>,
}

impl Live {
    /// `model` without its heavy parts.
    pub fn of(model: &Model, stamp: u64) -> Self {
        Self {
            shape: [
                model.columns.len(),
                model.detail.len(),
                model.grid.len(),
                model.presets.len(),
                model.cuts.len(),
            ],
            stamp,
            model: Model {
                decks: model.decks.clone(),
                focus: model.focus,
                track: model.track.clone(),
                duration_ms: model.duration_ms,
                hot: model.hot.clone(),
                position_ms: model.position_ms,
                beat: model.beat,
                playing: model.playing,
                tempo: model.tempo,
                bpm: model.bpm,
                preset: model.preset.clone(),
                cut: model.cut.clone(),
                controls: model.controls.clone(),
                ..Model::default()
            },
        }
    }

    /// Whether `heavy` is the heavy half of this.
    pub fn fits(&self, heavy: &Heavy) -> bool {
        heavy.track == self.model.track
            && self.shape
                == [
                    heavy.columns.len(),
                    heavy.detail.len(),
                    heavy.grid.len(),
                    heavy.presets.len(),
                    heavy.cuts.len(),
                ]
    }
}

impl Heavy {
    pub fn of(model: &Model) -> Self {
        Self {
            track: model.track.clone(),
            columns: model.columns.clone(),
            detail: model.detail.clone(),
            grid: model.grid.clone(),
            presets: model.presets.clone(),
            cuts: model.cuts.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_and_heavy_make_the_model_again() {
        let model = Model {
            track: "t".into(),
            columns: vec![[1, 2, 3]; 4],
            grid: vec![0, 500],
            presets: vec!["a".into()],
            position_ms: 9,
            ..Model::default()
        };
        let live = Live::of(&model, 7);
        let heavy = Heavy::of(&model);
        assert!(live.model.columns.is_empty());
        assert!(live.fits(&heavy));
        let text = serde_json::to_string(&live).unwrap();
        let back: Live = serde_json::from_str(&text).unwrap();
        assert_eq!(back, live);
        assert!(!live.fits(&Heavy::default()));
    }
}
