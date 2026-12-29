//! e8 — a seeded constellation whose links breathe with the track, ported from
//! V1Z's `E8` sketch (`web/site/src/play/deadsh0w/sketches.ts`).
//!
//! Forty seeded points; every pair nearer than the link length is joined by a
//! line that fades with distance. Params: `reach` (the link length), `react`
//! (how far the follow signal stretches and shrinks it). Pure in `t`: the seed
//! fixes the points and nothing else is kept.

use crate::paint::{blend_line, fill_rect, Rng, BG};
use crate::Frame;

use super::{param, Draw, DrawCtx};

const POINTS: usize = 40;
/// The link length at `reach = 1`, as a share of the frame's short side.
const LINK: f32 = 0.2;
const WHITE: [u8; 3] = [0xFF, 0xFF, 0xFF];
/// A point: white at 0.85 over the background.
const DOT: [u8; 4] = [0xDA, 0xDA, 0xDA, 0xFF];
/// The sketch's design height: strokes thicken above it, never thin below.
const DESIGN_HEIGHT: f32 = 1080.0;

pub struct E8 {
    points: Vec<(f32, f32)>,
}

impl E8 {
    /// Seed the constellation's points, in the middle 80% of the frame.
    pub fn init(seed: u32) -> Self {
        let mut rng = Rng::new(seed);
        E8 {
            points: (0..POINTS)
                .map(|_| (rng.next_f32() * 0.8 + 0.1, rng.next_f32() * 0.8 + 0.1))
                .collect(),
        }
    }
}

impl Draw for E8 {
    fn draw(&mut self, _t: f32, ctx: &DrawCtx) -> Frame {
        let mut frame = Frame::new(ctx.size);
        frame.fill(BG);
        let w = ctx.size.width as f32;
        let h = ctx.size.height as f32;
        let short = w.min(h);

        let reach = param(ctx.patch, "reach", 1.0).clamp(0.25, 2.0);
        let react = param(ctx.patch, "react", 0.5).clamp(0.0, 1.0);
        let link = LINK * short * reach * (1.0 + react * (2.0 * ctx.follow - 1.0));

        let points: Vec<(f32, f32)> = self.points.iter().map(|p| (p.0 * w, p.1 * h)).collect();
        for (i, a) in points.iter().enumerate() {
            for b in &points[i + 1..] {
                let d = (a.0 - b.0).hypot(a.1 - b.1);
                if d < link {
                    blend_line(&mut frame, *a, *b, WHITE, (1.0 - d / link) * 0.6);
                }
            }
        }
        let dot = (3.2 * (short / DESIGN_HEIGHT).max(1.0)).round() as i32;
        for (x, y) in points {
            fill_rect(
                &mut frame,
                (x - dot as f32 / 2.0).round() as i32,
                (y - dot as f32 / 2.0).round() as i32,
                dot,
                dot,
                DOT,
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

    fn frame(viz: &mut E8, t: f32, follow: f32) -> Frame {
        let r = test_reading();
        let patch = Patch {
            name: "constellation".to_string(),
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
            .filter(|px| **px != BG)
            .count()
    }

    #[test]
    fn draws_deterministically_and_is_not_blank() {
        let a = frame(&mut E8::init(7), 5.0, 0.5);
        let b = frame(&mut E8::init(7), 5.0, 0.5);
        assert_eq!(a.pixels, b.pixels);
        assert!(lit(&a) >= POINTS);
        let c = frame(&mut E8::init(8), 5.0, 0.5);
        assert_ne!(a.pixels, c.pixels);
    }

    #[test]
    fn rewinds_to_the_same_frame() {
        let mut viz = E8::init(7);
        let early = frame(&mut viz, 1.0, 0.2);
        frame(&mut viz, 9.0, 0.9);
        assert_eq!(frame(&mut viz, 1.0, 0.2).pixels, early.pixels);
    }

    #[test]
    fn follow_stretches_the_links() {
        let mut viz = E8::init(7);
        assert!(lit(&frame(&mut viz, 3.0, 1.0)) > lit(&frame(&mut viz, 3.0, 0.0)));
    }
}
