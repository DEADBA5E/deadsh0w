//! rings — glowing rings rolling out from the centre, ported from V1Z's
//! `Rings` shader (`web/site/src/play/rings.ts`) onto the CPU.
//!
//! Each pixel is `ring = (½ + ½ cos 2π·wave)¹²` where `wave` counts rings along
//! the radius, rolls inward with time (faster with the mids) and is bent into
//! six lobes by the highs; the bass lifts the glow on a kick and the hue turns
//! along the radius. Params: `gain` (brightness), `rings` (how many across the
//! short side).
//!
//! The shader's bands run around 1 (MilkDrop's), the reading's in `[0, 1]`, so
//! a band here is doubled. One thing is kept: the roll's phase, the integral
//! of its speed, stepped at 60 Hz and rewound from zero when `t` goes
//! backwards, so the same `t` always draws the same frame and a change in the
//! mids changes the speed without jumping the rings.

use crate::model::Reading;
use crate::paint::BG;
use crate::Frame;

use super::reading::{high_at, low_at, mid_at};
use super::{param, Draw, DrawCtx};

/// The phase's fixed step rate.
const RATE: f32 = 60.0;
/// Entries in the ring-profile and hue tables (one period each).
const TABLE: usize = 4096;
const TAU: f32 = std::f32::consts::TAU;

pub struct Rings {
    /// `(½ + ½ cos 2πx)¹²` over one period.
    ring: Vec<f32>,
    /// `½ + ½ cos 2π(x + (0, ⅓, ⅔))` over one period, as 0..255.
    hue: Vec<[f32; 3]>,
    phase: f64,
    stepped_to: f32,
}

impl Default for Rings {
    fn default() -> Self {
        Self::new()
    }
}

/// The roll's speed in ring periods a second, by the mids.
fn speed(reading: &Reading, t: f32) -> f32 {
    0.6 + 0.8 * 2.0 * mid_at(reading, t)
}

impl Rings {
    pub fn new() -> Self {
        let at = |i: usize| i as f32 / TABLE as f32;
        Rings {
            ring: (0..TABLE)
                .map(|i| (0.5 + 0.5 * (TAU * at(i)).cos()).powi(12))
                .collect(),
            hue: (0..TABLE)
                .map(|i| [0.0, 0.33, 0.67].map(|o| 255.0 * (0.5 + 0.5 * (TAU * (at(i) + o)).cos())))
                .collect(),
            phase: 0.0,
            stepped_to: 0.0,
        }
    }

    /// The roll's phase at `t`: whole 1/60 s steps kept, the leftover added.
    fn phase_at(&mut self, t: f32, reading: &Reading) -> f32 {
        if t < self.stepped_to {
            self.phase = 0.0;
            self.stepped_to = 0.0;
        }
        let h = 1.0 / RATE;
        while self.stepped_to + h <= t + 1e-6 {
            self.stepped_to += h;
            self.phase += f64::from(h * speed(reading, self.stepped_to));
        }
        let rest = f64::from((t - self.stepped_to) * speed(reading, t));
        // One period is all a ring shows, and keeps the f32 exact on a long track.
        (self.phase + rest).rem_euclid(1.0) as f32
    }
}

impl Draw for Rings {
    fn draw(&mut self, t: f32, ctx: &DrawCtx) -> Frame {
        let phase = self.phase_at(t, ctx.reading);
        let mut frame = Frame::new(ctx.size);
        frame.fill(BG);
        let (w, h) = (ctx.size.width as usize, ctx.size.height as usize);
        if w == 0 || h == 0 {
            return frame;
        }
        let short = w.min(h) as f32;

        let gain = param(ctx.patch, "gain", 1.0).clamp(0.0, 2.0);
        let rings = param(ctx.patch, "rings", 8.0).clamp(2.0, 24.0);
        let kick = (2.0 * low_at(ctx.reading, t) - 1.0).max(0.0);
        let treb = 2.0 * high_at(ctx.reading, t);
        let level = (0.5 + kick) * gain;
        let bend = 0.15 * treb;
        let (sin_t, cos_t) = t.rem_euclid(TAU).sin_cos();
        let turn = (t * 0.05 + 0.2 * treb).rem_euclid(1.0);
        let bg = f32::from(BG[0]);
        let cell = |x: f32| ((x - x.floor()) * TABLE as f32) as usize % TABLE;

        for (y, row) in frame.pixels.chunks_exact_mut(w * 4).enumerate() {
            let py = (y as f32 + 0.5 - 0.5 * h as f32) / short;
            for (x, px) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let p = (x as f32 + 0.5 - 0.5 * w as f32) / short;
                let r = (p * p + py * py).sqrt();
                // smoothstep(0.9, 0.05, r): full at the centre, gone by 0.9.
                let s = ((0.9 - r) / 0.85).clamp(0.0, 1.0);
                let fade = s * s * (3.0 - 2.0 * s);
                // sin(6a + t) without the angle: (p/r)⁶ is (cos 6a, sin 6a).
                let (c, n) = if r > 1e-6 {
                    (p / r, py / r)
                } else {
                    (1.0, 0.0)
                };
                let (c2, n2) = (c * c - n * n, 2.0 * c * n);
                let (c3, n3) = (c2 * c - n2 * n, c2 * n + n2 * c);
                let (c6, n6) = (c3 * c3 - n3 * n3, 2.0 * c3 * n3);
                let lobes = n6 * cos_t + c6 * sin_t;
                let wave = r * rings - phase + bend * lobes;
                let alpha = (self.ring[cell(wave)] * level * fade).min(1.0);
                if alpha < 1.0 / 255.0 {
                    continue;
                }
                let hue = self.hue[cell(r * 0.6 + turn)];
                for (out, c) in px.iter_mut().zip(hue) {
                    *out = (bg + (c - bg).max(0.0) * alpha) as u8;
                }
            }
        }
        frame
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Patch;
    use crate::viz::reading::test_reading;

    fn frame(viz: &mut Rings, t: f32) -> Frame {
        let r = test_reading();
        let patch = Patch {
            name: "rings".to_string(),
            values: Default::default(),
        };
        viz.draw(
            t,
            &DrawCtx {
                size: crate::Size::new(96, 54),
                seed: 7,
                follow: 0.5,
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
            .filter(|px| px[0].max(px[1]).max(px[2]) > 60)
            .count()
    }

    #[test]
    fn draws_deterministically_and_is_not_blank() {
        let a = frame(&mut Rings::new(), 5.0);
        let b = frame(&mut Rings::default(), 5.0);
        assert_eq!(a.pixels, b.pixels);
        assert!(lit(&a) > 100, "{} lit", lit(&a));
        // the corners stay dark: the layer is keyed by brightness
        assert_eq!(&a.pixels[..4], &BG);
    }

    #[test]
    fn rewinds_to_the_same_frame() {
        let mut viz = Rings::new();
        let early = frame(&mut viz, 1.0);
        let late = frame(&mut viz, 9.0);
        assert_ne!(early.pixels, late.pixels);
        assert_eq!(frame(&mut viz, 1.0).pixels, early.pixels);
        // stepping there frame by frame is the same as jumping there
        let mut walked = Rings::new();
        for i in 0..=270 {
            frame(&mut walked, i as f32 / 30.0);
        }
        assert_eq!(frame(&mut walked, 9.0).pixels, late.pixels);
    }

    #[test]
    fn an_empty_frame_is_left_alone() {
        let r = test_reading();
        let patch = Patch {
            name: "rings".to_string(),
            values: Default::default(),
        };
        let f = Rings::new().draw(
            1.0,
            &DrawCtx {
                size: crate::Size::new(0, 0),
                seed: 7,
                follow: 0.5,
                reading: &r,
                patch: &patch,
            },
        );
        assert!(f.pixels.is_empty());
    }
}
