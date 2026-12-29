//! landscape — a skyline of accent bars, ported from V1Z's `Landscape` sketch
//! (`web/site/src/play/deadsh0w/sketches.ts`).
//!
//! Params: `columns` (how many bars), `react` (how far the follow signal lifts
//! and drops the whole skyline). A sine rolls slowly along the bars, each bar
//! carries a little seeded jitter. Pure in `t`: the seed fixes the jitter and
//! nothing else is kept.

use crate::paint::{fill_rect, Rng, ACCENT, BG};
use crate::Frame;

use super::{param, Draw, DrawCtx};

/// The most bars a patch can ask for (the jitter table's length).
const MAX_COLUMNS: usize = 128;

pub struct Landscape {
    jitter: Vec<f32>,
}

impl Landscape {
    /// Seed the skyline's per-bar jitter.
    pub fn init(seed: u32) -> Self {
        let mut rng = Rng::new(seed);
        Landscape {
            jitter: (0..MAX_COLUMNS).map(|_| rng.next_f32()).collect(),
        }
    }
}

impl Draw for Landscape {
    fn draw(&mut self, t: f32, ctx: &DrawCtx) -> Frame {
        let mut frame = Frame::new(ctx.size);
        frame.fill(BG);
        let w = ctx.size.width as f32;
        let h = ctx.size.height as f32;

        let columns = (param(ctx.patch, "columns", 48.0).round() as usize).clamp(8, MAX_COLUMNS);
        let react = param(ctx.patch, "react", 0.5).clamp(0.0, 1.0);
        let lift = 1.0 + react * (ctx.follow - 0.5);
        let step = w / columns as f32;

        for (i, jitter) in self.jitter.iter().take(columns).enumerate() {
            let v = (0.5 + 0.4 * (i as f32 * 0.4 + t * 0.5).sin() + 0.1 * jitter) * lift;
            let v = v.clamp(0.0, 1.0);
            let x0 = (i as f32 * step).round() as i32;
            let x1 = (i as f32 * step + step * 0.7).round() as i32;
            let top = (h * (1.0 - v)).round() as i32;
            fill_rect(
                &mut frame,
                x0,
                top,
                (x1 - x0).max(1),
                ctx.size.height as i32 - top,
                ACCENT,
            );
        }
        frame
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Patch;
    use crate::viz::reading::test_reading;

    fn frame(viz: &mut Landscape, t: f32, follow: f32) -> Frame {
        let r = test_reading();
        let patch = Patch {
            name: "skyline".to_string(),
            values: Default::default(),
        };
        viz.draw(
            t,
            &DrawCtx {
                size: crate::Size::new(96, 54),
                seed: 7,
                follow,
                reading: &r,
                patch: &patch,
            },
        )
    }

    fn lit(f: &Frame) -> usize {
        f.pixels
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| **px == ACCENT)
            .count()
    }

    #[test]
    fn draws_deterministically_and_is_not_blank() {
        let a = frame(&mut Landscape::init(7), 5.0, 0.5);
        let b = frame(&mut Landscape::init(7), 5.0, 0.5);
        assert_eq!(a.pixels, b.pixels);
        assert!(lit(&a) > 200);
        // another seed is another skyline
        let c = frame(&mut Landscape::init(8), 5.0, 0.5);
        assert_ne!(a.pixels, c.pixels);
    }

    #[test]
    fn rewinds_to_the_same_frame() {
        let mut viz = Landscape::init(7);
        let early = frame(&mut viz, 1.0, 0.5);
        let late = frame(&mut viz, 9.0, 0.5);
        assert_ne!(early.pixels, late.pixels);
        assert_eq!(frame(&mut viz, 1.0, 0.5).pixels, early.pixels);
    }

    #[test]
    fn follow_lifts_the_skyline() {
        let mut viz = Landscape::init(7);
        assert!(lit(&frame(&mut viz, 3.0, 1.0)) > lit(&frame(&mut viz, 3.0, 0.0)));
    }
}
