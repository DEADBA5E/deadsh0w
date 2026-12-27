//! sand — a stateful grain field.
//!
//! [`Sand::init`] seeds the field, [`Sand::step`] advances it, [`Clone`] copies
//! it, and `rate` / `lookahead` tune how it flows. A frame is drawn from the
//! field stepped to `t` (plus `lookahead`), so — like every viz — the same
//! `(seed, t)` draws the same frame no matter the call order.

use crate::paint::{fill_rect, Rng, BG};
use crate::Frame;

use super::{Draw, DrawCtx};

#[derive(Clone, Copy)]
struct Grain {
    x: f32,
    y: f32,
    size: f32,
    bright: f32,
    vx: f32,
    vy: f32,
}

#[derive(Clone)]
pub struct Sand {
    seed: u32,
    grains: Vec<Grain>,
    /// How fast the field flows: a time-scale on grain motion.
    pub rate: f32,
    /// How far ahead of `t` the field is shown (anticipation).
    pub lookahead: f32,
    stepped_to: f32,
}

impl Sand {
    /// Seed a grain field. `rate` scales grain motion; `lookahead` is how far
    /// ahead of `t` the field is drawn (seconds).
    pub fn init(seed: u32, rate: f32, lookahead: f32) -> Self {
        let mut rng = Rng::new(seed);
        let grains = (0..720)
            .map(|_| Grain {
                x: rng.next_f32(),
                y: rng.next_f32(),
                size: 1.0 + rng.next_f32() * 1.6,
                bright: 0.25 + rng.next_f32() * 0.75,
                vx: (rng.next_f32() - 0.5) * 0.08,
                vy: 0.02 + rng.next_f32() * 0.10,
            })
            .collect();
        Self {
            seed,
            grains,
            rate: rate.max(0.0),
            lookahead: lookahead.max(0.0),
            stepped_to: 0.0,
        }
    }

    /// Advance the field by `dt` seconds, scaled by `rate`.
    pub fn step(&mut self, dt: f32) {
        if dt <= 0.0 {
            return;
        }
        let scaled = dt * self.rate;
        for g in &mut self.grains {
            g.x = wrap01(g.x + g.vx * scaled);
            g.y = wrap01(g.y + g.vy * scaled);
        }
        self.stepped_to += dt;
    }

    /// Step the field to `t`, rewinding from the seed if `t` goes backwards, so
    /// the field is pure in `t`.
    pub fn step_to(&mut self, t: f32) {
        if t < self.stepped_to {
            *self = Sand::init(self.seed, self.rate, self.lookahead);
        }
        self.step(t - self.stepped_to);
    }
}

impl Draw for Sand {
    fn draw(&mut self, t: f32, ctx: &DrawCtx) -> Frame {
        self.step_to(t + self.lookahead);
        let mut frame = Frame::new(ctx.size);
        frame.fill(BG);
        let w = ctx.size.width as f32;
        let h = ctx.size.height as f32;
        let lift = ctx.follow.clamp(0.0, 1.0);

        for g in &self.grains {
            let x = (g.x * w).round() as i32;
            let y = (g.y * h).round() as i32;
            let s = (g.size + lift * 1.5).round() as i32;
            // Brightness lifts with the follow signal: the field glows on a drop.
            let v = (g.bright * (0.6 + 0.4 * lift)).clamp(0.0, 1.0);
            let color = [
                (96.0 + 119.0 * v).round() as u8, // r: 0x60..0xD7
                (80.0 + 105.0 * v).round() as u8, // g: 0x50..0xB9
                (56.0 + 82.0 * v).round() as u8,  // b: 0x38..0x8A
                0xFF,
            ];
            fill_rect(&mut frame, x, y, s, s, color);
        }

        frame
    }
}

fn wrap01(v: f32) -> f32 {
    let mut v = v;
    while v < 0.0 {
        v += 1.0;
    }
    while v >= 1.0 {
        v -= 1.0;
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn init_step_clone() {
        let mut a = Sand::init(7, 1.0, 0.0);
        let b = a.clone();
        assert_eq!(a.grains.len(), b.grains.len());
        assert_eq!(a.grains[0].x, b.grains[0].x);
        a.step(1.0);
        assert_ne!(a.grains[0].x, b.grains[0].x);
        assert_eq!(a.stepped_to, 1.0);
        assert_eq!(b.stepped_to, 0.0);
    }

    #[test]
    fn rate_scales_step() {
        let mut a = Sand::init(7, 2.0, 0.0);
        let mut b = Sand::init(7, 1.0, 0.0);
        a.step(1.0);
        b.step(2.0);
        assert!((a.grains[0].x - b.grains[0].x).abs() < 1e-5);
        assert!((a.grains[0].y - b.grains[0].y).abs() < 1e-5);
    }

    #[test]
    fn step_to_rewinds_from_seed() {
        let mut s = Sand::init(7, 1.0, 0.0);
        s.step_to(5.0);
        let at5 = s.grains.clone();
        s.step_to(1.0);
        assert!(s
            .grains
            .iter()
            .zip(at5.iter())
            .any(|(g, h)| (g.x - h.x).abs() > 1e-5));
    }
}
