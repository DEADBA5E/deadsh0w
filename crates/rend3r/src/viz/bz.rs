//! bz — the Belousov–Zhabotinsky reaction, ported to Rust from
//! `sync-the-cuts/public/viz/21-bz.js`, onto the kit's [`crate::field`] math.
//!
//! Two variables `u` (the wave front) and `v` (the refractory tail) on a grid,
//! stepped by Barkley's excitable-medium model:
//!
//! ```text
//! du/dt = (1/eps) u (1 − u) (u − (v + b)/a) + ∇²u,   dv/dt = u − v
//! ```
//!
//! A kick (the low band on a beat) starts a ring from a seeded pacemaker; a
//! snare (the high band on a beat) cuts the dish, each cut end curling into a
//! pair of counter-rotating spirals; a drop resets the dish to rest. Stateful:
//! [`Bz::init`] seeds the dish, [`Bz::step`] advances it at the fixed 60 Hz
//! rate (two 1/120 s sub-steps each), and the same `(seed, t)` always draws
//! the same frame.

use crate::field::{self, Field, Wrap};
use crate::model::{MomentKind, Patch, Reading};
use crate::paint::{blit_cells, Rng, BG};
use crate::Frame;

use super::reading::{beats_in, drops_before, high_at, low_at, moments_in};
use super::{param, Draw, DrawCtx};

/// The fixed square dish; 128 cells a side keeps the v0 CPU step fast (the JS
/// runs 200).
pub const GRID: usize = 128;
/// The fixed step rate: two Barkley sub-steps per 1/60 s.
pub const RATE: f32 = 60.0;
const NSUB: usize = 2;
const DA: f32 = 0.75;
const DB: f32 = 0.01;
const DEPS: f32 = 0.02;

fn rnd(seed: u32) -> f32 {
    Rng::new(seed).next_f32()
}

fn seed_of(seed: u32, salt: u32) -> u32 {
    seed.wrapping_add(salt)
}

/// The BZ dish as one state.
pub struct Bz {
    field: Field,
    seed: u32,
    stepped_to: f32,
}

impl Bz {
    /// Seed a fresh dish: the rest state, with one broken wave (a half-plane
    /// front cut by a refractory half-plane) so a pair of spirals is already
    /// alive before the track stirs it.
    pub fn init(seed: u32) -> Self {
        let mut field = Field::new(GRID, GRID, 2, Wrap::Periodic);
        let n = GRID * GRID;
        let cx = GRID as f32 * (0.3 + 0.4 * rnd(seed_of(seed, 7)));
        let cy = GRID as f32 * (0.3 + 0.4 * rnd(seed_of(seed, 8)));
        for y in 0..GRID {
            for x in 0..GRID {
                let i = y * GRID + x;
                let dx = ((x as f32 - cx).rem_euclid(GRID as f32)) as f64;
                let dy = ((y as f32 - cy).rem_euclid(GRID as f32)) as f64;
                field.data[i] = if dx < GRID as f64 / 2.0 { 1.0 } else { 0.0 };
                field.data[n + i] = if dy < GRID as f64 / 2.0 { 0.5 } else { 0.0 };
            }
        }
        Bz {
            field,
            seed,
            stepped_to: 0.0,
        }
    }

    /// One Barkley sub-step of the field (u = channel 0, v = channel 1).
    fn step_field(&mut self, a: f32, b: f32, eps: f32, dt: f64) {
        let n = self.field.w * self.field.h;
        let mut lu = vec![0.0; n];
        field::lap(&self.field, 0, &mut lu, field::LapOpts::default());
        let d = &mut self.field.data;
        let ieps = 1.0 / eps as f64;
        let a = a as f64;
        let b = b as f64;
        for i in 0..n {
            let u = d[i];
            let v = d[n + i];
            let th = (v + b) / a;
            let nu = u + dt * (ieps * u * (1.0 - u) * (u - th) + lu[i]);
            let nv = v + dt * (u - v);
            d[i] = nu.clamp(0.0, 1.0);
            d[n + i] = nv.clamp(0.0, 1.0);
        }
    }

    /// One 1/60 s step: the track's drive, then the sub-steps.
    fn advance(&mut self, t: f32, dt: f32, reading: &Reading, patch: &Patch) {
        let a = param(patch, "excite", DA).clamp(0.65, 0.9);
        let b = param(patch, "refract", DB).clamp(0.006, 0.04);
        let eps = param(patch, "sharp", DEPS).clamp(0.02, 0.06);
        let low = low_at(reading, t);
        let high = high_at(reading, t);
        let beat = beats_in(reading, t - dt, t) > 0;
        let kick_at = beat && low > 0.45;
        let cut_at = beat && high > 0.6 && low < 0.45;
        let n = drops_before(reading, t);

        if kick_at {
            let x = rnd(seed_of(self.seed, 7919 + n as u32 * 2)) * GRID as f32;
            let y = rnd(seed_of(self.seed, 7920 + n as u32 * 2)) * GRID as f32;
            field::kick(
                &mut self.field,
                0,
                x as f64,
                y as f64,
                4.0,
                (0.6 + 0.4 * low) as f64,
            );
        }
        if cut_at {
            let vertical = rnd(seed_of(self.seed, 1301 + n as u32)) > 0.5;
            let at_pos = rnd(seed_of(self.seed, 1302 + n as u32));
            let (w, h) = (self.field.w, self.field.h);
            let half = 2isize;
            if vertical {
                let x0 = (at_pos * w as f32) as isize;
                for x in x0 - half..=x0 + half {
                    let xx = x.rem_euclid(w as isize) as usize;
                    for y in 0..h {
                        self.field.data[y * w + xx] = 0.0;
                        self.field.data[w * h + y * w + xx] = 0.0;
                    }
                }
            } else {
                let y0 = (at_pos * h as f32) as isize;
                for y in y0 - half..=y0 + half {
                    let yy = y.rem_euclid(h as isize) as usize;
                    for x in 0..w {
                        self.field.data[yy * w + x] = 0.0;
                        self.field.data[w * h + yy * w + x] = 0.0;
                    }
                }
            }
        }
        if moments_in(reading, MomentKind::Drop, t - dt, t) > 0 {
            self.field.data.fill(0.0);
        }

        let h = dt as f64 / NSUB as f64;
        for _ in 0..NSUB {
            self.step_field(a, b, eps, h);
        }
    }

    /// Step the dish forward to `t`, rewinding from the seed if `t` goes
    /// backwards, so the dish is pure in `t`.
    pub fn step_to(&mut self, t: f32, reading: &Reading, patch: &Patch) {
        if t < self.stepped_to {
            *self = Bz::init(self.seed);
        }
        let h = 1.0 / RATE;
        while self.stepped_to + h <= t + 1e-6 {
            self.advance(self.stepped_to + h, h, reading, patch);
            self.stepped_to += h;
        }
    }
}

fn mix3(a: [f64; 3], b: [f64; 3], k: f64) -> [f64; 3] {
    [
        a[0] + (b[0] - a[0]) * k,
        a[1] + (b[1] - a[1]) * k,
        a[2] + (b[2] - a[2]) * k,
    ]
}

/// The dish's colour of a cell: the front bright in the head on the ground,
/// the tail fading in the link, lit from the gradient (the sheen's light).
fn bz_color(u: f64, v: f64, gx: f64, gy: f64, contrast: f64, relief: f64) -> u32 {
    let bg = [11.0, 11.0, 11.0];
    let head = [255.0, 255.0, 255.0];
    let link = [10.0, 132.0, 255.0];
    let c = mix3(bg, head, 1.0 - (-contrast * u).exp());
    let c = mix3(c, link, (1.0 - u) * v * 0.8);
    let nx = -relief * gx;
    let ny = -relief * gy;
    let nn = (nx * nx + ny * ny + 1.0).sqrt();
    let light = [0.55_f64, -0.75, 0.42];
    let ln = (light[0] * light[0] + light[1] * light[1] + light[2] * light[2]).sqrt();
    let diff = (((nx * light[0] + ny * light[1] + light[2]) / ln) / nn).max(0.0);
    let b = 0.52 + 0.48 * diff;
    let (mut r, mut g, mut bl) = (c[0] * b, c[1] * b, c[2] * b);
    let s = diff.powf(24.0) * 0.35 * 255.0;
    r += s;
    g += s;
    bl += s;
    let pk = |x: f64| x.round().clamp(0.0, 255.0) as u32;
    (0xff << 24) | (pk(bl) << 16) | (pk(g) << 8) | pk(r)
}

fn paint_cells(field: &Field, cells: &mut [u32], contrast: f64, relief: f64) {
    let (w, h) = (field.w, field.h);
    let n = w * h;
    let d = &field.data;
    for y in 0..h {
        let ym = if y == 0 { h - 1 } else { y - 1 };
        let yp = if y == h - 1 { 0 } else { y + 1 };
        let r0 = y * w;
        let rm = ym * w;
        let rp = yp * w;
        for x in 0..w {
            let xm = if x == 0 { w - 1 } else { x - 1 };
            let xp = if x == w - 1 { 0 } else { x + 1 };
            let gx = (d[r0 + xp] - d[r0 + xm]) * 0.5;
            let gy = (d[rp + x] - d[rm + x]) * 0.5;
            cells[y * w + x] = bz_color(d[r0 + x], d[n + r0 + x], gx, gy, contrast, relief);
        }
    }
}

impl Draw for Bz {
    fn draw(&mut self, t: f32, ctx: &DrawCtx) -> Frame {
        self.step_to(t, ctx.reading, ctx.patch);
        let mut frame = Frame::new(ctx.size);
        frame.fill(BG);
        let n = self.field.w * self.field.h;
        let mut cells = vec![0_u32; n];
        let contrast = param(ctx.patch, "contrast", 1.6) as f64;
        let relief = param(ctx.patch, "relief", 2.5) as f64;
        paint_cells(&self.field, &mut cells, contrast, relief);
        blit_cells(&mut frame, &cells, self.field.w, self.field.h, BG);
        frame
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{
        Energy, Follow, FollowKind, Look, Section, Span, Timeline, Transition, TransitionKind,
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
            moments: vec![crate::model::Moment {
                kind: MomentKind::Drop,
                time: 1.0,
            }],
            hot_cues: vec![],
            beat_grid: crate::model::BeatGrid {
                bpm: 120.0,
                beats: (0..240).map(|i| i as f32 * 0.5).collect(),
            },
        }
    }

    fn patch() -> Patch {
        Patch {
            name: "spiral".to_string(),
            values: BTreeMap::from([
                ("excite".to_string(), 0.78),
                ("refract".to_string(), 0.009),
                ("sharp".to_string(), 0.018),
            ]),
        }
    }

    fn ctx<'a>(r: &'a Reading, p: &'a Patch) -> DrawCtx<'a> {
        DrawCtx {
            size: crate::Size::new(48, 48),
            seed: 7,
            follow: 0.5,
            reading: r,
            patch: p,
        }
    }

    #[test]
    fn init_steps_and_draws_deterministically() {
        let r = reading();
        let p = patch();
        let c = ctx(&r, &p);
        let mut a = Bz::init(7);
        let mut b = Bz::init(7);
        assert_eq!(a.draw(0.5, &c).pixels, b.draw(0.5, &c).pixels);
        assert!(a.draw(0.5, &c).pixels.iter().any(|&px| px != 0));
    }

    #[test]
    fn step_to_rewinds_from_the_seed() {
        let r = reading();
        let p = patch();
        let c = ctx(&r, &p);
        let mut a = Bz::init(7);
        let at5 = a.draw(5.0 / 60.0, &c).pixels.clone();
        let back = a.draw(1.0 / 60.0, &c);
        let mut fresh = Bz::init(7);
        let want = fresh.draw(1.0 / 60.0, &c);
        assert_eq!(back.pixels, want.pixels);
        assert_ne!(at5, want.pixels);
    }

    #[test]
    fn declares_moments_support() {
        let bz = super::super::catalog::find("bz").unwrap();
        assert!(bz.supports_moments());
        assert!(bz.supports_bands());
    }

    #[test]
    fn draws_through_the_renderer_dispatch() {
        let r = reading();
        let tl = Timeline {
            sections: vec![Section {
                span: Span::new(0.0, 30.0),
                look: Look {
                    viz: "bz".to_string(),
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
