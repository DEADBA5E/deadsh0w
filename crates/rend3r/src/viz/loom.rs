//! loom — a 2D weave of threads.
//!
//! Params: `density` (how tightly the weft is woven), `threads` (warp count),
//! `tension` (how taut the threads are pulled), `hue_drift` (how far the hue
//! drifts across the weave and over time). Pure in `t`: the same `(seed, t)`
//! always weaves the same frame.

use crate::paint::{hsla, polyline, BG};
use crate::Frame;

use super::{param, Draw, DrawCtx};

pub struct Loom;

impl Draw for Loom {
    fn draw(&mut self, t: f32, ctx: &DrawCtx) -> Frame {
        let mut frame = Frame::new(ctx.size);
        frame.fill(BG);
        let w = ctx.size.width as f32;
        let h = ctx.size.height as f32;

        let threads = param(ctx.patch, "threads", 16.0).clamp(2.0, 64.0).round() as usize;
        let density = param(ctx.patch, "density", 0.5).clamp(0.0, 1.0);
        let tension = param(ctx.patch, "tension", 0.5).clamp(0.0, 1.0);
        let hue_drift = param(ctx.patch, "hue_drift", 0.5).clamp(0.0, 1.0);

        // Follow loosens the weave: more energy means more deflection.
        let amp = (1.0 - tension) * (0.04 + ctx.follow * 0.10) * w;

        // Cross-threads: density maps 0..1 to a sparse..tight weft.
        let wefts = (4.0 + density * 20.0).round() as usize;
        let hue = |i: usize, n: usize, phase: f32| {
            (i as f32 / n.max(1) as f32 * hue_drift * 360.0 + t * 40.0 * hue_drift + phase) % 360.0
        };

        // Warp: vertical threads waving left and right.
        for i in 0..=threads {
            let x0 = i as f32 / threads as f32 * w;
            let mut pts = Vec::with_capacity(65);
            for s in 0..=64 {
                let y = s as f32 / 64.0 * h;
                let phase = i as f32 * 0.7 + t * 1.1;
                let x = x0 + amp * (y / h * std::f32::consts::TAU * 2.0 + phase).sin();
                pts.push((x, y));
            }
            polyline(
                &mut frame,
                &pts,
                hsla(hue(i, threads, 0.0), 0.7, 0.62, 0.85),
            );
        }

        // Weft: horizontal threads waving up and down.
        for j in 0..=wefts {
            let y0 = j as f32 / wefts as f32 * h;
            let mut pts = Vec::with_capacity(65);
            for s in 0..=64 {
                let x = s as f32 / 64.0 * w;
                let phase = j as f32 * 0.9 + t * 0.9;
                let y = y0 + amp * 0.6 * (x / w * std::f32::consts::TAU * 2.0 + phase).sin();
                pts.push((x, y));
            }
            polyline(&mut frame, &pts, hsla(hue(j, wefts, 30.0), 0.7, 0.55, 0.6));
        }

        frame
    }
}
