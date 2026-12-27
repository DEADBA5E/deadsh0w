//! The v0 viz catalog: the renderer's viz set as [`Viz`] contracts.
//!
//! "A viz is a synth, a patch is a preset." Each viz declares the params a
//! patch can set, the lanes it can follow, the discrete choices, and the
//! patches already made for it. `find` returns a viz's contract by name; the
//! web app's `GET /api/describe/<viz>` serves exactly this.

use std::collections::BTreeMap;

use crate::model::{Choice, Lane, Param, Patch, Viz};

fn lanes() -> Vec<Lane> {
    ["low", "mid", "high", "moments"]
        .into_iter()
        .map(|name| Lane {
            name: name.to_string(),
        })
        .collect()
}

fn shape_choice() -> Choice {
    Choice {
        key: "shape".to_string(),
        options: vec!["1:1".to_string(), "4:5".to_string(), "9:16".to_string()],
        default: "9:16".to_string(),
    }
}

fn param(key: &str, min: f32, max: f32, default: f32) -> Param {
    Param {
        key: key.to_string(),
        min,
        max,
        default,
    }
}

fn patch(name: &str, values: &[(&str, f32)]) -> Patch {
    Patch {
        name: name.to_string(),
        values: values
            .iter()
            .map(|(k, v)| (k.to_string(), *v))
            .collect::<BTreeMap<_, _>>(),
    }
}

/// The v0 core viz set: `loom`, `sand`, and `wave`, with their contracts.
pub fn catalog() -> Vec<Viz> {
    vec![
        Viz {
            name: "loom".to_string(),
            params: vec![
                param("density", 0.0, 1.0, 0.5),
                param("threads", 2.0, 64.0, 16.0),
                param("tension", 0.0, 1.0, 0.5),
                param("hue_drift", 0.0, 1.0, 0.5),
            ],
            lanes: lanes(),
            choices: vec![shape_choice()],
            patches: vec![
                patch("the look", &[("density", 0.75)]),
                patch("tight", &[("density", 0.3), ("tension", 0.85)]),
                patch("loose", &[("density", 0.9), ("tension", 0.15)]),
            ],
        },
        Viz {
            name: "sand".to_string(),
            params: vec![
                param("rate", 0.0, 4.0, 1.0),
                param("lookahead", 0.0, 2.0, 0.5),
            ],
            lanes: lanes(),
            choices: vec![shape_choice()],
            patches: vec![
                patch("drift", &[("rate", 1.0), ("lookahead", 0.5)]),
                patch("storm", &[("rate", 3.0), ("lookahead", 1.0)]),
                patch("settle", &[("rate", 0.3), ("lookahead", 0.0)]),
            ],
        },
        Viz {
            name: "wave".to_string(),
            params: vec![
                param("bars", 1.0, 128.0, 64.0),
                param("span", 0.1, 8.0, 2.0),
            ],
            lanes: lanes(),
            choices: vec![shape_choice()],
            patches: vec![
                patch("gate", &[("bars", 96.0), ("span", 1.5)]),
                patch("wide", &[("bars", 48.0), ("span", 3.0)]),
                patch("pulse", &[("bars", 64.0), ("span", 0.8)]),
            ],
        },
    ]
}

/// Find a viz's contract by name. Unknown names are `None` (the renderer's
/// `draw` falls back to loom for unknown vizzes; the describe API 404s).
pub fn find(name: &str) -> Option<Viz> {
    catalog().into_iter().find(|v| v.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_has_the_core_viz_set() {
        let names: Vec<String> = catalog().into_iter().map(|v| v.name).collect();
        assert_eq!(names, vec!["loom", "sand", "wave"]);
    }

    #[test]
    fn every_viz_declares_params_lanes_choices_and_patches() {
        for viz in catalog() {
            assert!(!viz.params.is_empty(), "{} has no params", viz.name);
            assert_eq!(
                viz.lanes
                    .iter()
                    .map(|l| l.name.as_str())
                    .collect::<Vec<_>>(),
                vec!["low", "mid", "high", "moments"],
                "{} lanes",
                viz.name
            );
            assert!(!viz.choices.is_empty(), "{} has no choices", viz.name);
            assert!(!viz.patches.is_empty(), "{} has no patches", viz.name);
        }
    }

    /// Every patch value names a known param and sits within its range.
    fn patch_in_range(viz: &Viz, patch: &Patch) -> bool {
        for (key, value) in &patch.values {
            let Some(param) = viz.params.iter().find(|q| q.key == *key) else {
                return false;
            };
            if !(value >= &param.min && value <= &param.max) {
                return false;
            }
        }
        true
    }

    #[test]
    fn patch_values_fall_within_param_ranges() {
        for viz in catalog() {
            for p in &viz.patches {
                assert!(patch_in_range(&viz, p), "{} patch {}", viz.name, p.name);
            }
        }
    }

    #[test]
    fn patch_in_range_rejects_unknown_and_out_of_range() {
        let loom = find("loom").unwrap();
        let unknown = Patch {
            name: "x".to_string(),
            values: BTreeMap::from([("nope".to_string(), 0.5)]),
        };
        assert!(!patch_in_range(&loom, &unknown));
        let out_of_range = Patch {
            name: "x".to_string(),
            values: BTreeMap::from([("density".to_string(), 2.0)]),
        };
        assert!(!patch_in_range(&loom, &out_of_range));
    }

    #[test]
    fn find_returns_contracts_and_none_for_unknown() {
        assert_eq!(find("loom").map(|v| v.name), Some("loom".to_string()));
        assert_eq!(find("wave").map(|v| v.name), Some("wave".to_string()));
        assert!(find("nope").is_none());
    }

    #[test]
    fn catalog_round_trips_through_json() {
        let json = serde_json::to_string(&catalog()).unwrap();
        let back: Vec<Viz> = serde_json::from_str(&json).unwrap();
        assert_eq!(back, catalog());
    }
}
