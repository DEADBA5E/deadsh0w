//! The viz catalog: the renderer's viz set as [`Viz`] contracts.
//!
//! "A viz is a synth, a patch is a preset." Each viz declares the params a
//! patch can set, the follow kinds it can ride, the discrete choices, and the
//! patches already made for it. `find` returns a viz's contract by name; the
//! editor's viz + patch pickers read exactly this, and the follow kinds are
//! what the editor shows as "supports moments" (a generative viz) versus
//! energy bands only versus nothing (media).

use crate::model::{Choice, FollowKind, Param, Patch, Viz};

/// The follow kinds of a generative viz: the energy bands and the moments.
fn follow_all() -> Vec<FollowKind> {
    vec![
        FollowKind::Low,
        FollowKind::Mid,
        FollowKind::High,
        FollowKind::Moments,
    ]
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
            .collect::<std::collections::BTreeMap<_, _>>(),
    }
}

/// The viz set: the core looks, the liquid family (the kit's `field` math),
/// and the media types. Every entry declares its follow kinds.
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
            follow: follow_all(),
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
            follow: follow_all(),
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
            follow: follow_all(),
            choices: vec![shape_choice()],
            patches: vec![
                patch("gate", &[("bars", 96.0), ("span", 1.5)]),
                patch("wide", &[("bars", 48.0), ("span", 3.0)]),
                patch("pulse", &[("bars", 64.0), ("span", 0.8)]),
            ],
        },
        // The liquid family: real equations stepped on the kit's field grid.
        Viz {
            name: "turing".to_string(),
            params: vec![
                param("feed", 0.02, 0.07, 0.035),
                param("kill", 0.05, 0.072, 0.065),
                param("growth", 0.0, 0.02, 0.006),
                param("jitter", 0.0, 0.02, 0.004),
                param("contrast", 0.5, 3.0, 1.5),
                param("relief", 0.5, 6.0, 2.5),
            ],
            follow: follow_all(),
            choices: vec![shape_choice()],
            patches: vec![
                patch("mitosis", &[("feed", 0.0367), ("kill", 0.0649)]),
                patch("coral", &[("feed", 0.0545), ("kill", 0.062)]),
                patch("maze", &[("feed", 0.029), ("kill", 0.057)]),
                patch("worms", &[("feed", 0.058), ("kill", 0.065)]),
                patch("holes", &[("feed", 0.039), ("kill", 0.058)]),
                patch("chaos", &[("feed", 0.03), ("kill", 0.062)]),
            ],
        },
        Viz {
            name: "bz".to_string(),
            params: vec![
                param("excite", 0.65, 0.9, 0.75),
                param("refract", 0.006, 0.04, 0.01),
                param("sharp", 0.02, 0.06, 0.02),
                param("contrast", 0.5, 3.0, 1.6),
                param("relief", 0.5, 6.0, 2.5),
            ],
            follow: follow_all(),
            choices: vec![shape_choice()],
            patches: vec![
                patch(
                    "targets",
                    &[("excite", 0.7), ("refract", 0.03), ("sharp", 0.05)],
                ),
                patch(
                    "spiral",
                    &[("excite", 0.78), ("refract", 0.009), ("sharp", 0.02)],
                ),
                patch(
                    "pairs",
                    &[("excite", 0.75), ("refract", 0.012), ("sharp", 0.02)],
                ),
                patch(
                    "turbulence",
                    &[
                        ("excite", 0.82),
                        ("refract", 0.007),
                        ("sharp", 0.02),
                        ("contrast", 2.0),
                    ],
                ),
                patch(
                    "slow",
                    &[("excite", 0.72), ("refract", 0.02), ("sharp", 0.055)],
                ),
            ],
        },
        // The cuts ported from V1Z's sketches.
        Viz {
            name: "landscape".to_string(),
            params: vec![
                param("columns", 8.0, 128.0, 48.0),
                param("react", 0.0, 1.0, 0.5),
            ],
            follow: follow_all(),
            choices: vec![shape_choice()],
            patches: vec![
                patch("skyline", &[("columns", 48.0), ("react", 0.5)]),
                patch("city", &[("columns", 96.0), ("react", 0.8)]),
                patch("still", &[("columns", 32.0), ("react", 0.0)]),
            ],
        },
        Viz {
            name: "e8".to_string(),
            params: vec![
                param("reach", 0.25, 2.0, 1.0),
                param("react", 0.0, 1.0, 0.5),
            ],
            follow: follow_all(),
            choices: vec![shape_choice()],
            patches: vec![
                patch("constellation", &[("reach", 1.0), ("react", 0.5)]),
                patch("web", &[("reach", 1.6), ("react", 0.7)]),
                patch("sparse", &[("reach", 0.6), ("react", 1.0)]),
            ],
        },
        Viz {
            name: "sandplate".to_string(),
            params: vec![
                param("slice", 0.5, 2.0, 1.0),
                param("drive", 0.0, 2.0, 1.0),
                param("chord", 0.0, 2.0, 1.0),
                param("grain", 0.5, 3.0, 1.4),
            ],
            follow: follow_all(),
            choices: vec![shape_choice()],
            patches: vec![
                patch("plate", &[("slice", 1.0), ("drive", 1.0), ("chord", 1.0)]),
                patch("octave", &[("slice", 2.0), ("grain", 1.0)]),
                patch("one note", &[("chord", 0.0), ("drive", 1.5)]),
            ],
        },
        Viz {
            name: "rings".to_string(),
            params: vec![param("gain", 0.0, 2.0, 1.0), param("rings", 2.0, 24.0, 8.0)],
            follow: follow_all(),
            choices: vec![shape_choice()],
            patches: vec![
                patch("rings", &[("gain", 1.0), ("rings", 8.0)]),
                patch("tight", &[("gain", 1.2), ("rings", 16.0)]),
                patch("bloom", &[("gain", 1.6), ("rings", 4.0)]),
            ],
        },
        Viz {
            name: "mandelbrot".to_string(),
            params: vec![
                param("rate", 0.2, 4.0, 1.3),
                param("fade", 0.5, 8.0, 3.8),
                param("iter", 16.0, 256.0, 64.0),
                param("hue", 0.0, 360.0, 0.0),
                param("bright", 0.0, 1.0, 0.6),
            ],
            follow: follow_all(),
            choices: vec![shape_choice()],
            patches: vec![
                patch("live", &[]),
                patch("deep dive", &[("rate", 1.0), ("iter", 96.0)]),
                patch("breathe", &[("rate", 0.9), ("bright", 0.8)]),
                patch("tight", &[("iter", 128.0), ("bright", 0.5)]),
            ],
        },
        // Media: the picture is the media, not the reading, so it follows
        // nothing (the empty follow declaration is what the editor reads as
        // "no follow").
        Viz {
            name: "clip".to_string(),
            params: vec![
                param("zoom", 1.0, 2.0, 1.0),
                param("panx", -1.0, 1.0, 0.0),
                param("pany", -1.0, 1.0, 0.0),
            ],
            follow: vec![],
            choices: vec![Choice {
                key: "fit".to_string(),
                options: vec!["fill".to_string(), "fit".to_string()],
                default: "fill".to_string(),
            }],
            patches: vec![
                patch("whole clip", &[]),
                patch("slow push in", &[("zoom", 1.4)]),
                patch("drift", &[("zoom", 1.25), ("panx", 0.9), ("pany", 0.6)]),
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
    use std::collections::BTreeMap;

    #[test]
    fn catalog_has_the_core_viz_set() {
        let names: Vec<String> = catalog().into_iter().map(|v| v.name).collect();
        assert_eq!(
            names,
            vec![
                "loom",
                "sand",
                "wave",
                "turing",
                "bz",
                "landscape",
                "e8",
                "sandplate",
                "rings",
                "mandelbrot",
                "clip"
            ]
        );
    }

    #[test]
    fn every_viz_declares_params_follow_choices_and_patches() {
        for viz in catalog() {
            assert!(!viz.params.is_empty(), "{} has no params", viz.name);
            assert!(!viz.choices.is_empty(), "{} has no choices", viz.name);
            assert!(!viz.patches.is_empty(), "{} has no patches", viz.name);
        }
    }

    #[test]
    fn generative_vizzes_declare_moments_media_declares_nothing() {
        for viz in catalog() {
            if viz.name == "clip" {
                assert!(!viz.supports_moments(), "clip follows nothing");
                assert!(!viz.supports_bands(), "clip follows nothing");
                assert!(viz.follow.is_empty());
            } else {
                assert!(viz.supports_moments(), "{} supports moments", viz.name);
                assert!(viz.supports_bands(), "{} supports bands", viz.name);
                assert_eq!(
                    viz.follow,
                    vec![
                        FollowKind::Low,
                        FollowKind::Mid,
                        FollowKind::High,
                        FollowKind::Moments
                    ],
                    "{} follow kinds",
                    viz.name
                );
            }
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
        assert_eq!(find("turing").map(|v| v.name), Some("turing".to_string()));
        assert_eq!(find("bz").map(|v| v.name), Some("bz".to_string()));
        assert!(find("nope").is_none());
    }

    #[test]
    fn catalog_round_trips_through_json() {
        let json = serde_json::to_string(&catalog()).unwrap();
        let back: Vec<Viz> = serde_json::from_str(&json).unwrap();
        assert_eq!(back, catalog());
    }
}
