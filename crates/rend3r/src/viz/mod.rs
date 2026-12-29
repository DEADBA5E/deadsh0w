//! The renderer core.
//!
//! A viz is pure in `t`: `draw` depends only on `t` and its inputs, so the same
//! `(seed, t)` always yields the same pixels — a stateful viz (sand) simply
//! draws from its field stepped to `t`. The core resolves the section active at
//! `t`, follows the reading's band or moments, and dispatches to that section's
//! viz.

pub mod bz;
pub mod catalog;
pub mod clip;
pub mod e8;
pub mod landscape;
pub mod loom;
pub mod mandelbrot;
pub mod reading;
pub mod rings;
pub mod sand;
pub mod sandplate;
pub mod turing;
pub mod wave;

pub use bz::Bz;
pub use catalog::{catalog, find};
pub use clip::Clip;
pub use e8::E8;
pub use landscape::Landscape;
pub use loom::Loom;
pub use mandelbrot::Mandelbrot;
pub use rings::Rings;
pub use sand::Sand;
pub use sandplate::SandPlate;
pub use turing::Turing;
pub use wave::Wave;

use crate::model::{FollowKind, Look, Patch, Reading, Section, Timeline};
use crate::viz::reading::{band_at, moment_pulse};
use crate::{paint, Frame, Size};

/// Everything a viz needs to draw one frame at time `t` (seconds).
pub struct DrawCtx<'a> {
    /// The frame's size in pixels.
    pub size: Size,
    /// The section's stable seed.
    pub seed: u32,
    /// The look's follow signal in `[0, 1]`, already scaled by the follow amount.
    pub follow: f32,
    /// The track's reading (wave reads its waveform; sand looks ahead into it).
    pub reading: &'a Reading,
    /// The look's patch (the viz's params).
    pub patch: &'a Patch,
}

/// A viz draws one deterministic frame from `t` and its inputs.
pub trait Draw {
    fn draw(&mut self, t: f32, ctx: &DrawCtx) -> Frame;
}

/// The renderer core: draw the frame for time `t` of a reading's timeline.
///
/// CPU-only and deterministic: the same `(t, reading, timeline, size)` always
/// draws the same pixels, with no wall-clock randomness.
pub fn draw(t: f32, reading: &Reading, timeline: &Timeline, size: Size) -> Frame {
    let Some(section) = active_section(timeline, t) else {
        let mut frame = Frame::new(size);
        frame.fill(paint::BG);
        return frame;
    };

    let look = &section.look;
    let seed = section_seed(section);
    let follow = follow_signal(reading, look, t);

    // sand is stateful: it looks `lookahead` seconds ahead into the reading, so
    // a drop's energy begins to stir the grains before the drop lands.
    match look.viz.as_str() {
        "sand" => {
            let rate = param(&look.patch, "rate", 1.0).max(0.0);
            let lookahead = param(&look.patch, "lookahead", 0.5).max(0.0);
            let ctx = DrawCtx {
                size,
                seed,
                follow: follow_signal(reading, look, t + lookahead),
                reading,
                patch: &look.patch,
            };
            let mut sand = sand::Sand::init(seed, rate, lookahead);
            sand.draw(t, &ctx)
        }
        "clip" => {
            let ctx = DrawCtx {
                size,
                seed,
                follow,
                reading,
                patch: &look.patch,
            };
            let mut clip = clip::Clip;
            clip.draw(t, &ctx)
        }
        // Every other viz is built from its name and seed, and stepped to `t`
        // from there; an unknown name draws loom.
        name => {
            let ctx = DrawCtx {
                size,
                seed,
                follow,
                reading,
                patch: &look.patch,
            };
            let mut viz = live(name, seed).unwrap_or_else(|| Box::new(loom::Loom));
            viz.draw(t, &ctx)
        }
    }
}

/// A long-lived instance of the viz `name`, for a host that draws it frame
/// after frame (the live show): it keeps its state and steps it forward as `t`
/// advances. Every catalog viz but the media (`clip`); an unknown name is
/// `None`.
pub fn live(name: &str, seed: u32) -> Option<Box<dyn Draw + Send>> {
    Some(match name {
        "loom" => Box::new(Loom),
        "sand" => Box::new(Sand::init(seed, 1.0, 0.5)),
        "wave" => Box::new(Wave),
        "turing" => Box::new(Turing::init(seed)),
        "bz" => Box::new(Bz::init(seed)),
        "mandelbrot" => Box::new(Mandelbrot::init(seed)),
        "landscape" => Box::new(Landscape::init(seed)),
        "e8" => Box::new(E8::init(seed)),
        "sandplate" => Box::new(SandPlate::init(seed)),
        "rings" => Box::new(Rings::new()),
        _ => return None,
    })
}

/// The section active at `t`: the last section that has started, else the first.
pub(crate) fn active_section(timeline: &Timeline, t: f32) -> Option<&Section> {
    if timeline.sections.is_empty() {
        return None;
    }
    let mut active = None;
    for s in &timeline.sections {
        if s.span.start <= t {
            active = Some(s);
        }
    }
    active.or_else(|| timeline.sections.first())
}

/// A stable seed for a section, so the same look always draws the same field.
pub(crate) fn section_seed(section: &Section) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    for b in section.look.viz.as_bytes() {
        h ^= *b as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    for b in section.span.start.to_bits().to_le_bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}

/// The look's follow signal in `[0, 1]` at `t`, scaled by the follow amount.
pub(crate) fn follow_signal(reading: &Reading, look: &Look, t: f32) -> f32 {
    let raw = match look.follow.by {
        FollowKind::Low => band_at(&reading.energy.low, reading.energy.hz, t),
        FollowKind::Mid => band_at(&reading.energy.mid, reading.energy.hz, t),
        FollowKind::High => band_at(&reading.energy.high, reading.energy.hz, t),
        FollowKind::Moments => moment_pulse(&reading.moments, t),
    };
    (raw * look.follow.amount).clamp(0.0, 1.0)
}

/// Read a patch value, falling back to the viz's default.
pub(crate) fn param(patch: &Patch, key: &str, default: f32) -> f32 {
    patch.values.get(key).copied().unwrap_or(default)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{BeatGrid, Energy, Follow, MomentKind, Span, Transition, TransitionKind};
    use std::collections::BTreeMap;

    fn reading() -> Reading {
        Reading {
            energy: Energy {
                hz: 20.0,
                low: (0..400)
                    .map(|i| 0.2 + 0.6 * (i as f32 / 20.0).sin().abs())
                    .collect(),
                mid: (0..400)
                    .map(|i| 0.4 + 0.4 * (i as f32 / 20.0).sin())
                    .collect(),
                high: (0..400)
                    .map(|i| 0.1 + 0.3 * (i as f32 / 10.0).sin().abs())
                    .collect(),
                full: (0..400)
                    .map(|i| 0.3 + 0.5 * (i as f32 / 8.0).sin())
                    .collect(),
            },
            moments: vec![
                crate::model::Moment {
                    kind: MomentKind::Drop,
                    time: 30.0,
                },
                crate::model::Moment {
                    kind: MomentKind::Build,
                    time: 15.0,
                },
                crate::model::Moment {
                    kind: MomentKind::Breakdown,
                    time: 60.0,
                },
                crate::model::Moment {
                    kind: MomentKind::Phrase,
                    time: 45.0,
                },
            ],
            hot_cues: vec![],
            beat_grid: BeatGrid {
                bpm: 126.0,
                beats: vec![0.0, 0.47619],
            },
        }
    }

    fn look(viz: &str) -> Look {
        Look {
            viz: viz.to_string(),
            patch: crate::model::Patch {
                name: viz.to_string(),
                values: BTreeMap::new(),
            },
            follow: Follow {
                by: FollowKind::Moments,
                amount: 1.0,
            },
        }
    }

    fn timeline(viz: &str) -> Timeline {
        Timeline {
            sections: vec![
                crate::model::Section {
                    span: Span::new(0.0, 20.0),
                    look: look("loom"),
                    transition: Transition {
                        kind: TransitionKind::Cut,
                        duration: 0.0,
                    },
                },
                crate::model::Section {
                    span: Span::new(20.0, 40.0),
                    look: look(viz),
                    transition: Transition {
                        kind: TransitionKind::Cut,
                        duration: 0.0,
                    },
                },
            ],
        }
    }

    fn any_pixel(frame: &Frame) -> bool {
        frame.pixels.iter().any(|&p| p != 0)
    }

    #[test]
    fn draw_is_deterministic() {
        let r = reading();
        let tl = timeline("sand");
        let a = draw(25.0, &r, &tl, Size::new(48, 48));
        let b = draw(25.0, &r, &tl, Size::new(48, 48));
        assert_eq!(a.pixels, b.pixels);
    }

    #[test]
    fn every_viz_draws_a_frame() {
        let r = reading();
        for viz in ["loom", "sand", "wave"] {
            let tl = timeline(viz);
            for t in [1.0, 21.0, 35.0] {
                let f = draw(t, &r, &tl, Size::new(40, 40));
                assert!(any_pixel(&f), "{viz} blank at t={t}");
            }
        }
    }

    #[test]
    fn the_new_cuts_draw_through_the_dispatch() {
        let r = reading();
        for viz in ["landscape", "e8", "sandplate", "rings", "clip", "nope"] {
            let tl = timeline(viz);
            let a = draw(21.0, &r, &tl, Size::new(40, 40));
            let b = draw(21.0, &r, &tl, Size::new(40, 40));
            assert_eq!(a.pixels, b.pixels, "{viz}");
            assert!(a.pixels.iter().any(|&p| p > 0x20 && p != 0xFF), "{viz}");
        }
    }

    #[test]
    fn live_builds_every_catalog_viz_but_the_media() {
        let r = reading();
        for viz in catalog() {
            let Some(mut made) = live(&viz.name, 7) else {
                assert_eq!(viz.name, "clip");
                continue;
            };
            let ctx = DrawCtx {
                size: Size::new(64, 36),
                seed: 7,
                follow: 0.5,
                reading: &r,
                patch: &viz.patches[0],
            };
            let late = made.draw(3.0, &ctx);
            assert!(
                late.pixels.iter().any(|&p| p > 0x20 && p != 0xFF),
                "{} blank",
                viz.name
            );
            // back to an earlier t, a long-lived viz draws what a fresh one does
            let back = made.draw(1.0, &ctx);
            let fresh = live(&viz.name, 7).unwrap().draw(1.0, &ctx);
            assert_eq!(back.pixels, fresh.pixels, "{} rewind", viz.name);
        }
        assert!(live("nope", 7).is_none());
    }

    #[test]
    fn active_section_resolves_before_during_and_after() {
        let tl = timeline("sand");
        // before the first section: falls back to the first section
        assert_eq!(active_section(&tl, -5.0).unwrap().look.viz, "loom");
        assert_eq!(active_section(&tl, 5.0).unwrap().look.viz, "loom");
        assert_eq!(active_section(&tl, 25.0).unwrap().look.viz, "sand");
        assert_eq!(active_section(&tl, 100.0).unwrap().look.viz, "sand");
    }

    #[test]
    fn empty_timeline_draws_background() {
        let r = reading();
        let tl = Timeline { sections: vec![] };
        let f = draw(0.0, &r, &tl, Size::new(8, 8));
        assert!(any_pixel(&f));
    }

    #[test]
    fn sand_is_pure_in_t_via_step() {
        let r = reading();
        let tl = timeline("sand");
        let ctx = DrawCtx {
            size: Size::new(32, 32),
            seed: 7,
            follow: 0.5,
            reading: &r,
            patch: &tl.sections[1].look.patch,
        };
        let mut fresh = sand::Sand::init(7, 1.0, 0.0);
        let a = fresh.draw(3.0, &ctx);
        let mut stepped = sand::Sand::init(7, 1.0, 0.0);
        stepped.step(1.0);
        stepped.step(1.0);
        stepped.step(1.0);
        let b = stepped.draw(3.0, &ctx);
        assert_eq!(a.pixels, b.pixels);
    }

    #[test]
    fn follow_signal_reads_each_band() {
        let r = reading();
        let mut lk = look("loom");
        for by in [FollowKind::Low, FollowKind::Mid, FollowKind::High] {
            lk.follow.by = by;
            let v = follow_signal(&r, &lk, 1.0);
            assert!((0.0..=1.0).contains(&v), "{by:?}");
        }
        lk.follow.by = FollowKind::Moments;
        let v = follow_signal(&r, &lk, 1.0);
        assert!((0.0..=1.0).contains(&v));
    }

    #[test]
    fn band_at_interpolates_and_clamps() {
        assert_eq!(band_at(&[], 20.0, 1.0), 0.0);
        assert_eq!(band_at(&[0.5, 0.5], 0.0, 1.0), 0.0);
        assert_eq!(band_at(&[0.0, 1.0], 1.0, 0.5), 0.5);
        // past the end clamps to the last sample
        assert_eq!(band_at(&[0.5], 1.0, 5.0), 0.5);
        // i + 1 past the end clamps to the last sample
        assert_eq!(band_at(&[0.5, 1.0], 1.0, 1.5), 1.0);
        // values outside [0, 1] clamp into range
        assert_eq!(band_at(&[2.0, 2.0], 1.0, 0.5), 1.0);
        assert_eq!(band_at(&[-1.0, -1.0], 1.0, 0.5), 0.0);
    }
}
