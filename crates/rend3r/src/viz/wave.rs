//! wave — a waveform-driven bar field.
//!
//! Pure in `t`: bars read the reading's `full` waveform around `t`, with the
//! look's follow band adding emphasis. Falls back to a plain sine when the
//! reading has no waveform, so it always draws.

use crate::paint::{fill_rect, hsla, BG};
use crate::Frame;

use super::{param, Draw, DrawCtx};

pub struct Wave;

impl Draw for Wave {
    fn draw(&mut self, t: f32, ctx: &DrawCtx) -> Frame {
        let mut frame = Frame::new(ctx.size);
        frame.fill(BG);
        let w = ctx.size.width as f32;
        let h = ctx.size.height as f32;

        let bars =
            (param(ctx.patch, "bars", 64.0).round() as usize).clamp(1, ctx.size.width as usize);
        let span = param(ctx.patch, "span", 2.0).clamp(0.1, 8.0);
        let bw = w / bars as f32;
        let bar_w = (bw * 0.75).round().max(1.0) as i32;
        let hz = ctx.reading.energy.hz;
        let full = &ctx.reading.energy.full;

        for i in 0..bars {
            // Each bar mirrors the waveform a little further along, so the field
            // reads left-to-right as the waveform reads forward in time.
            let tt = t - span / 2.0 + span * (i as f32 / bars as f32);
            let v = sample_wave(full, hz, tt);
            let amp = (0.25 + 0.75 * (v * 0.7 + ctx.follow * 0.6).clamp(0.0, 1.0)) * h;
            let x = (i as f32 * bw).round() as i32;
            let hue = (i as f32 / bars as f32 * 220.0 + t * 30.0) % 360.0;
            fill_rect(
                &mut frame,
                x,
                (h - amp).round() as i32,
                bar_w,
                amp.round() as i32,
                hsla(hue, 0.75, 0.55, 0.9),
            );
        }

        frame
    }
}

/// Linear-interpolate the waveform at `t`; a plain sine when there's no reading.
fn sample_wave(full: &[f32], hz: f32, t: f32) -> f32 {
    if full.is_empty() || hz <= 0.0 {
        return 0.5 + 0.5 * (t * 2.0).sin();
    }
    let pos = t * hz;
    let i = pos as usize;
    let frac = pos - i as f32;
    let a = full
        .get(i)
        .copied()
        .unwrap_or_else(|| *full.last().unwrap());
    let b = full.get(i + 1).copied().unwrap_or(a);
    (a + (b - a) * frac).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_wave_falls_back_to_a_sine() {
        let v = sample_wave(&[], 20.0, 0.25);
        assert!((0.0..=1.0).contains(&v));
        assert!((v - (0.5 + 0.5 * (0.5_f32).sin())).abs() < 1e-6);
        // hz <= 0 also falls back, even with data present
        let w = sample_wave(&[0.9], 0.0, 0.0);
        assert!((0.0..=1.0).contains(&w));
    }
}
