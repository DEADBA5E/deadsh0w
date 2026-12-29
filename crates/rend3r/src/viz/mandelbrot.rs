//! mandelbrot — the Mandelbrot set, zooming in without end.
//!
//! Every frame iterates `z = z² + c` for each pixel and colors the escape by
//! the smooth (continuous) iteration count. The set's interior and the far
//! exterior stay black — only the colored escape bands carry light — so laid
//! over MilkDrop the cut is transparent where it is dark. The seed picks the
//! zoom target (a deep, known point) and the palette; the zoom is exponential
//! in `t`, and when f64 precision runs out (around 1e13) the view crossfades
//! back to the whole set over a bar or two, so it loops forever with no cut.
//! The track breathes into it: `follow` pushes the color cycle and brightness,
//! and each beat nudges the zoom rate.

use crate::model::Reading;
use crate::paint::{hsla, Rng};
use crate::Frame;

use super::{param, Draw, DrawCtx};

/// Pure black: the transparent (over MilkDrop) outside of the color bands.
const BLACK: [u8; 4] = [0, 0, 0, 255];

/// The real-axis width of the whole-set view at zoom 1.
const BASE_WIDTH: f64 = 4.0;
/// The whole-set view's center at zoom 1.
const START_C: (f64, f64) = (-0.5, 0.0);
/// f64 runs out of precision near this zoom; the view crossfades back here.
const ZOOM_MAX: f64 = 1.0e13;
/// The center completes its move to the target by this zoom (2^3 = 8), so the
/// deep zoom is pure zoom at the target and never crosses the black interior
/// for long.
const TRAVEL_OCTAVES: f64 = 3.0;
/// Past this zoom the frame renders at half resolution: the boundary band is
/// already f64-limited and smooth, so 2×2 blocks are invisible and the frame
/// stays in budget (a CPU deep zoom is otherwise ~4× the work).
const HALF_RES_ZOOM: f64 = 256.0;

/// Deep, known points the seed picks from.
const TARGETS: [(f64, f64); 3] = [
    // The seahorse valley.
    (-0.743643887037151, 0.131825904205330),
    // The elephant valley, on the boundary just right of the cardioid cusp.
    (0.269, 0.005_508),
    // A period-3 mini-brot on the real axis (its cardioid cusp).
    (-1.749_705, 0.0),
];

/// A stateless viz: the same `(seed, t)` always draws the same frame.
pub struct Mandelbrot {
    target: (f64, f64),
    /// Base hue, in degrees.
    hue0: f32,
    /// How many hue cycles the escape band spans.
    hue_span: f32,
}

impl Mandelbrot {
    /// Pick the zoom target and the palette from the seed.
    pub fn init(seed: u32) -> Self {
        let mut rng = Rng::new(seed);
        let target = TARGETS[(rng.next() as usize) % TARGETS.len()];
        let hue0 = rng.next_f32() * 360.0;
        let hue_span = 4.0 + rng.next_f32() * 2.0;
        Mandelbrot {
            target,
            hue0,
            hue_span,
        }
    }

    /// The view at `t`: `(zoom, center)` in the complex plane, looping.
    fn view(
        &self,
        t: f64,
        rate: f64,
        fade: f64,
        reading: &Reading,
        follow: f32,
    ) -> (f64, (f64, f64)) {
        let octaves = ZOOM_MAX.log2();
        let zoom_time = octaves / rate.max(1.0e-6);
        let period = zoom_time + fade;
        let phase = t.rem_euclid(period);

        let base_exp = if phase < zoom_time {
            let s = (phase / zoom_time).clamp(0.0, 1.0);
            octaves * smooth(s)
        } else {
            let s = ((phase - zoom_time) / fade).clamp(0.0, 1.0);
            octaves * (1.0 - smooth(s))
        };

        // The center completes its move to the target early (by TRAVEL_OCTAVES
        // of zoom), then the deep zoom is pure zoom at the target. Measured on
        // the zoom exponent so the two ends of the loop land on the same
        // center and never jump.
        let travel = smooth((base_exp / TRAVEL_OCTAVES).clamp(0.0, 1.0));
        let center = if phase < zoom_time {
            lerp(START_C, self.target, travel)
        } else {
            lerp(self.target, START_C, 1.0 - travel)
        };

        let exp = base_exp + self.breath(phase, zoom_time, t, reading, follow);
        (exp.exp2(), center)
    }

    /// A gated beat-frequency breath on the zoom exponent, so each beat nudges
    /// the zoom rate; it ramps to zero at both ends of the zoom so the loop
    /// never jumps.
    fn breath(&self, phase: f64, zoom_time: f64, t: f64, reading: &Reading, follow: f32) -> f64 {
        if phase >= zoom_time {
            return 0.0;
        }
        let gate = (std::f64::consts::PI * (phase / zoom_time).clamp(0.0, 1.0)).sin();
        if gate <= 0.0 {
            return 0.0;
        }
        let ph = beat_phase(&reading.beat_grid.beats, reading.beat_grid.bpm, t as f32);
        let amp = 0.06 + 0.06 * f64::from(follow);
        gate * amp * (std::f64::consts::TAU * f64::from(ph)).sin()
    }
}

fn smooth(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

fn lerp(a: (f64, f64), b: (f64, f64), k: f64) -> (f64, f64) {
    (a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k)
}

/// The fraction `[0, 1)` through the current beat interval at `t`, continuous
/// across the whole track (extrapolating a steady grid before the first and
/// after the last beat).
fn beat_phase(beats: &[f32], bpm: f32, t: f32) -> f32 {
    if beats.len() < 2 {
        let dur = if bpm > 0.0 { 60.0 / bpm } else { 0.0 };
        if dur <= 0.0 {
            return 0.0;
        }
        let start = beats.first().copied().unwrap_or(0.0);
        return ((t - start) / dur).rem_euclid(1.0);
    }
    let first = beats[0];
    let last = beats[beats.len() - 1];
    let steady = (beats[1] - beats[0]).max(1.0e-3);
    let (prev, dur) = if t < first {
        let k = ((t - first) / steady).floor();
        (first + k * steady, steady)
    } else if t >= last {
        let k = ((t - last) / steady).floor();
        (last + k * steady, steady)
    } else {
        let i = beats.partition_point(|&b| b <= t) - 1;
        (beats[i], beats[i + 1] - beats[i])
    };
    ((t - prev) / dur.max(1.0e-3)).rem_euclid(1.0)
}

/// The main cardioid, checked cheaply so its interior stays black without
/// iterating to the max.
fn in_cardioid(re: f64, im: f64) -> bool {
    let x = re - 0.25;
    let y = im;
    let q = x * x + y * y;
    q * (q + x) <= 0.25 * y * y
}

/// The period-2 bulb, the other large interior region.
fn in_period2_bulb(re: f64, im: f64) -> bool {
    let x = re + 1.0;
    let y = im;
    x * x + y * y <= 0.0625
}

/// Palette table size: the smooth escape count is quantized into this many
/// colors, computed once a frame instead of per pixel.
const PALETTE_N: usize = 256;

/// The frame's palette: `v` (the normalized smooth escape count, 0..1) maps to
/// a color. Built once a frame so the inner loop is a single table lookup.
fn palette(
    hue0: f32,
    hue_span: f32,
    hue_off: f32,
    hue_cycle: f32,
    bright: f32,
    follow: f32,
) -> [[u8; 4]; PALETTE_N] {
    let mut table = [[0_u8; 4]; PALETTE_N];
    let sat = 0.75 + 0.25 * follow;
    let light_max = bright * (0.35 + 0.65 * follow);
    for (i, slot) in table.iter_mut().enumerate() {
        let v = i as f32 / (PALETTE_N - 1) as f32;
        let light = v.powf(0.4) * light_max;
        let hue = (hue0 + hue_off + v * hue_span * 360.0 + hue_cycle).rem_euclid(360.0);
        *slot = hsla(hue, sat, light, 1.0);
    }
    table
}

impl Draw for Mandelbrot {
    fn draw(&mut self, t: f32, ctx: &DrawCtx) -> Frame {
        let mut frame = Frame::new(ctx.size);
        frame.fill(BLACK);
        let (w, h) = (ctx.size.width, ctx.size.height);
        if w == 0 || h == 0 {
            return frame;
        }

        let follow = ctx.follow.clamp(0.0, 1.0);
        let rate = param(ctx.patch, "rate", 1.3).clamp(0.2, 4.0) as f64;
        let fade = param(ctx.patch, "fade", 3.8).clamp(0.5, 8.0) as f64;
        let iter_ceiling = param(ctx.patch, "iter", 64.0).clamp(16.0, 256.0).round() as u32;
        let bright = param(ctx.patch, "bright", 0.6).clamp(0.0, 1.0);
        let hue_off = param(ctx.patch, "hue", 0.0);

        let (zoom, center) = self.view(t as f64, rate, fade, ctx.reading, follow);

        // The escape time needed to resolve the boundary band grows with the
        // zoom (about log2(zoom) + a margin); a floor keeps the whole-set view
        // detailed, and the user's `iter` is the ceiling. This keeps the frame
        // cost bounded instead of paying the ceiling at every zoom.
        let needed = (zoom.log2() + 14.0).round().clamp(32.0, 256.0) as u32;
        let max_iter = iter_ceiling.min(needed);

        let aspect = w as f64 / h as f64;
        let width = BASE_WIDTH / zoom;
        let height = width / aspect;
        let left = center.0 - width * 0.5;
        let top = center.1 + height * 0.5;

        let hue_cycle = follow * 120.0;
        let table = palette(self.hue0, self.hue_span, hue_off, hue_cycle, bright, follow);

        let re_step = width / f64::from(w);
        let im_step = height / f64::from(h);
        let stride = w as usize * 4;
        let pixels = &mut frame.pixels[..];
        let scale = (PALETTE_N - 1) as f64 / f64::from(max_iter);

        let step = if zoom >= HALF_RES_ZOOM { 2_u32 } else { 1_u32 };
        let s = f64::from(step);
        let gw = w.div_ceil(step);
        let gh = h.div_ceil(step);

        for gy in 0..gh {
            let im = top - (f64::from(gy) * s + 0.5 * s) * im_step;
            for gx in 0..gw {
                let re = left + (f64::from(gx) * s + 0.5 * s) * re_step;
                if in_cardioid(re, im) || in_period2_bulb(re, im) {
                    continue;
                }
                let mut zr = 0.0_f64;
                let mut zi = 0.0_f64;
                let mut n = 0_u32;
                let mut mag2 = 0.0_f64;
                while n < max_iter {
                    let zr2 = zr * zr;
                    let zi2 = zi * zi;
                    mag2 = zr2 + zi2;
                    if mag2 > 4.0 {
                        break;
                    }
                    zi = 2.0 * zr * zi + im;
                    zr = zr2 - zi2 + re;
                    n += 1;
                }
                if n >= max_iter {
                    continue;
                }
                // The smooth fractional part: 1 - log2(log2(|z|)), with the
                // outer log replaced by a cubic (a single log2 per escaped
                // pixel keeps the deep-zoom frames in budget).
                let t = (0.5 * mag2.log2() - 1.0).clamp(0.0, 1.5);
                let log2_1pt = t * (1.405_694_9 + t * (-0.525_454_8 + t * 0.118_735_5));
                let mu = f64::from(n) + 1.0 - log2_1pt;
                let idx = (mu * scale).clamp(0.0, (PALETTE_N - 1) as f64) as usize;
                let color = table[idx];
                let y0 = gy * step;
                let x0 = gx * step;
                for by in 0..step {
                    let y = y0 + by;
                    if y >= h {
                        continue;
                    }
                    let row = y as usize * stride;
                    for bx in 0..step {
                        let x = x0 + bx;
                        if x >= w {
                            continue;
                        }
                        let o = row + x as usize * 4;
                        pixels[o..o + 4].copy_from_slice(&color);
                    }
                }
            }
        }
        frame
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{
        BeatGrid, Energy, Follow, FollowKind, Look, Patch, Section, Span, Timeline, Transition,
        TransitionKind,
    };
    use std::collections::BTreeMap;

    fn reading() -> Reading {
        Reading {
            energy: Energy {
                hz: 20.0,
                low: vec![0.5; 400],
                mid: vec![0.3; 400],
                high: vec![0.4; 400],
                full: vec![0.5; 400],
            },
            moments: vec![],
            hot_cues: vec![],
            beat_grid: BeatGrid {
                bpm: 126.0,
                beats: (0..240).map(|i| i as f32 * 0.47619).collect(),
            },
        }
    }

    /// A reading whose follow signal is constant, for the loop test.
    fn still_reading() -> Reading {
        let mut r = reading();
        r.beat_grid.beats = vec![];
        r.beat_grid.bpm = 0.0;
        r
    }

    fn patch() -> Patch {
        Patch {
            name: "deep dive".to_string(),
            values: BTreeMap::new(),
        }
    }

    fn ctx<'a>(r: &'a Reading, p: &'a Patch, follow: f32) -> DrawCtx<'a> {
        DrawCtx {
            size: crate::Size::new(64, 36),
            seed: 7,
            follow,
            reading: r,
            patch: p,
        }
    }

    #[test]
    fn init_and_draw_are_deterministic() {
        let r = reading();
        let p = patch();
        let c = ctx(&r, &p, 0.5);
        let mut a = Mandelbrot::init(7);
        let mut b = Mandelbrot::init(7);
        let fa = a.draw(5.0, &c);
        let fb = b.draw(5.0, &c);
        assert_eq!(fa.pixels, fb.pixels);
    }

    fn has_color(frame: &Frame) -> bool {
        frame
            .pixels
            .chunks_exact(4)
            .any(|px| px[0] != 0 || px[1] != 0 || px[2] != 0)
    }

    #[test]
    fn not_blank_at_several_t() {
        let r = reading();
        let p = patch();
        let c = ctx(&r, &p, 0.5);
        let mut m = Mandelbrot::init(7);
        // The whole-set view and the mid-zoom views carry color; the very
        // deepest zoom (past f64/iteration precision) is black by design and
        // is what the crossfade covers.
        for t in [0.0, 5.0, 120.0] {
            let f = m.draw(t, &c);
            assert!(has_color(&f), "blank at t={t}");
        }
    }

    #[test]
    fn loops_without_a_jump() {
        // With no beats and a constant follow, the schedule is periodic: the
        // end of the crossfade lands exactly on the start of the zoom.
        let r = still_reading();
        let m = Mandelbrot::init(7);
        let rate = 1.3_f64;
        let fade = 3.8_f64;
        let period = ZOOM_MAX.log2() / rate + fade;
        let (z0, c0) = m.view(0.0, rate, fade, &r, 0.0);
        let (z1, c1) = m.view(period, rate, fade, &r, 0.0);
        assert!((z0 - z1).abs() < 1e-6, "zoom jumps: {z0} vs {z1}");
        assert!((c0.0 - c1.0).abs() < 1e-9 && (c0.1 - c1.1).abs() < 1e-9);
        // Just before the wrap the crossfade has already returned to the
        // whole-set view, so the loop continues with no cut.
        let (z2, c2) = m.view(period - 0.001, rate, fade, &r, 0.0);
        assert!(
            (z2 - 1.0).abs() < 0.01,
            "crossfade did not return to zoom 1"
        );
        assert!((c2.0 - START_C.0).abs() < 1e-3 && (c2.1 - START_C.1).abs() < 1e-3);
    }

    #[test]
    fn rewinds_from_any_t() {
        let r = reading();
        let p = patch();
        let c = ctx(&r, &p, 0.5);
        let mut m = Mandelbrot::init(7);
        m.draw(30.0, &c);
        let back = m.draw(5.0, &c);
        let mut fresh = Mandelbrot::init(7);
        let want = fresh.draw(5.0, &c);
        assert_eq!(back.pixels, want.pixels);
    }

    #[test]
    fn declares_moments_support() {
        let mb = super::super::catalog::find("mandelbrot").unwrap();
        assert!(mb.supports_moments());
        assert!(mb.supports_bands());
    }

    #[test]
    fn draws_through_the_renderer_dispatch() {
        let r = reading();
        let tl = Timeline {
            sections: vec![Section {
                span: Span::new(0.0, 30.0),
                look: Look {
                    viz: "mandelbrot".to_string(),
                    patch: patch(),
                    follow: Follow {
                        by: FollowKind::Moments,
                        amount: 1.0,
                    },
                },
                transition: Transition {
                    kind: TransitionKind::Cut,
                    duration: 0.0,
                },
            }],
        };
        let f = crate::viz::draw(0.2, &r, &tl, crate::Size::new(32, 32));
        assert!(f.pixels.iter().any(|&px| px != 0));
    }
}
