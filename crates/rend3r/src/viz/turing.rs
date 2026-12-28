//! turing — the Gray-Scott reaction-diffusion system, ported to Rust from
//! `sync-the-cuts/public/viz/20-gray-scott.js`, onto the kit's [`crate::field`]
//! math.
//!
//! Two chemicals `u` and `v` on a grid: `du/dt = Du ∇²u − u v² + F (1 − u)`,
//! `dv/dt = Dv ∇²v + u v² − (F + k) v`. By the feed `F` and the kill `k` it
//! grows spots that divide like cells, stripes, mazes, coral and worms. The
//! track feeds it: a kick (the low band, on a beat) drops `v` at a seeded
//! place; the bass raises `F`; the highs jitter `k`; a drop wipes a seeded
//! half so the pattern regrows into empty space.
//!
//! Stateful: [`Turing::init`] seeds the field, [`Turing::step`] advances it at
//! the fixed 60 Hz rate, and the same `(seed, t)` always draws the same frame.

use crate::field::{self, Field, LapOpts, SheenOpts, Theme, Wrap};
use crate::model::{MomentKind, Patch, Reading};
use crate::paint::{blit_cells, Rng, BG};
use crate::Frame;

use super::reading::{beats_in, drops_before, high_at, low_at, moments_in};
use super::{param, Draw, DrawCtx};

/// The fixed square grid; 128 cells a side keeps the v0 CPU step fast while
/// the named regimes still read (the JS runs 200).
pub const GRID: usize = 128;
/// The fixed step rate, one Gray-Scott unit step per 1/60 s.
pub const RATE: f32 = 60.0;
const DU: f64 = 0.16;
const DV: f64 = 0.08;
const DEFAULT_F: f32 = 0.035;
const DEFAULT_K: f32 = 0.065;

fn seed_of(seed: u32, salt: u32) -> u32 {
    seed.wrapping_add(salt)
}

fn rnd(seed: u32) -> f32 {
    Rng::new(seed).next_f32()
}

/// The Gray-Scott field as one state.
pub struct Turing {
    field: Field,
    seed: u32,
    stepped_to: f32,
}

impl Turing {
    /// Seed a fresh field: the uniform state `u = 1, v = 0`, with four seeded
    /// colonies of `v` to grow from.
    pub fn init(seed: u32) -> Self {
        let mut field = Field::new(GRID, GRID, 2, Wrap::Periodic);
        let n = GRID * GRID;
        field.data[..n].fill(1.0); // u = 1 everywhere
        for i in 0..4 {
            let x = rnd(seed_of(seed, 31 * i)) * GRID as f32;
            let y = rnd(seed_of(seed, 31 * i + 1)) * GRID as f32;
            field::kick(&mut field, 1, x as f64, y as f64, 3.0, 0.5);
        }
        Turing {
            field,
            seed,
            stepped_to: 0.0,
        }
    }

    /// One Gray-Scott unit step (explicit Euler on the classic 9-point
    /// Laplacian), with the track's effective feed and kill.
    fn step_field(&mut self, f: f32, k: f32) {
        let n = self.field.w * self.field.h;
        let mut lu = vec![0.0; n];
        let mut lv = vec![0.0; n];
        let lap = LapOpts {
            ortho: 0.2,
            diag: 0.05,
            center: None,
        };
        field::lap(&self.field, 0, &mut lu, lap);
        field::lap(&self.field, 1, &mut lv, lap);
        let d = &mut self.field.data;
        let f = f as f64;
        let k = k as f64;
        for i in 0..n {
            let u = d[i];
            let v = d[n + i];
            let uvv = u * v * v;
            d[i] = (u + DU * lu[i] - uvv + f * (1.0 - u)).clamp(0.0, 1.0);
            d[n + i] = (v + DV * lv[i] + uvv - (f + k) * v).clamp(0.0, 1.0);
        }
    }

    /// One 1/60 s step: the track's drive, then one Gray-Scott step.
    fn advance(&mut self, t: f32, dt: f32, reading: &Reading, patch: &Patch) {
        let feed = param(patch, "feed", DEFAULT_F);
        let kill = param(patch, "kill", DEFAULT_K);
        let growth = param(patch, "growth", 0.006);
        let jitter = param(patch, "jitter", 0.004);

        let low = low_at(reading, t);
        let high = high_at(reading, t);
        let f = (feed + growth * low).clamp(0.02, 0.075);
        let k = (kill + jitter * high).clamp(0.045, 0.08);

        if beats_in(reading, t - dt, t) > 0 && low > 0.45 {
            let n = drops_before(reading, t);
            let x = rnd(seed_of(self.seed, 7919 + n as u32 * 2)) * GRID as f32;
            let y = rnd(seed_of(self.seed, 7920 + n as u32 * 2)) * GRID as f32;
            field::kick(
                &mut self.field,
                1,
                x as f64,
                y as f64,
                3.0,
                (0.3 + 0.4 * low) as f64,
            );
        }
        if moments_in(reading, MomentKind::Drop, t - dt, t) > 0 {
            let n = drops_before(reading, t);
            let halves = [
                field::Half::Left,
                field::Half::Right,
                field::Half::Top,
                field::Half::Bottom,
            ];
            let half = halves[(rnd(seed_of(self.seed, 1301 + n as u32)) * 4.0) as usize % 4];
            field::wipe(&mut self.field, 1, half);
        }
        self.step_field(f, k);
    }

    /// Step the field forward to `t`, rewinding from the seed if `t` goes
    /// backwards, so the field is pure in `t`.
    pub fn step_to(&mut self, t: f32, reading: &Reading, patch: &Patch) {
        if t < self.stepped_to {
            *self = Turing::init(self.seed);
        }
        let h = 1.0 / RATE;
        while self.stepped_to + h <= t + 1e-6 {
            self.advance(self.stepped_to + h, h, reading, patch);
            self.stepped_to += h;
        }
    }
}

impl Draw for Turing {
    fn draw(&mut self, t: f32, ctx: &DrawCtx) -> Frame {
        self.step_to(t, ctx.reading, ctx.patch);
        let mut frame = Frame::new(ctx.size);
        frame.fill(BG);

        let n = self.field.w * self.field.h;
        let mut cells = vec![0_u32; n];
        let theme = Theme {
            bg: [0x0B, 0x0B, 0x0B],
            fg: [0x0A, 0x84, 0xFF],
            head: [0xFF, 0xFF, 0xFF],
        };
        let opts = SheenOpts {
            contrast: param(ctx.patch, "contrast", 1.5) as f64,
            height: param(ctx.patch, "relief", 2.5) as f64,
            ..SheenOpts::default()
        };
        field::paint_liquid(&mut cells, &self.field, 1, &theme, opts);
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

    fn ctx<'a>(r: &'a Reading, patch: &'a Patch) -> DrawCtx<'a> {
        DrawCtx {
            size: crate::Size::new(48, 48),
            seed: 7,
            follow: 0.5,
            reading: r,
            patch,
        }
    }

    fn patch() -> Patch {
        Patch {
            name: "mitosis".to_string(),
            values: BTreeMap::from([("feed".to_string(), 0.0367), ("kill".to_string(), 0.0649)]),
        }
    }

    #[test]
    fn init_steps_and_draws_deterministically() {
        let r = reading();
        let p = patch();
        let c = ctx(&r, &p);
        let mut a = Turing::init(7);
        let mut b = Turing::init(7);
        let fa = a.draw(0.5, &c);
        let fb = b.draw(0.5, &c);
        assert_eq!(fa.pixels, fb.pixels);
        assert!(fa.pixels.iter().any(|&px| px != 0));
    }

    #[test]
    fn step_to_rewinds_from_the_seed() {
        let r = reading();
        let p = patch();
        let c = ctx(&r, &p);
        let mut a = Turing::init(7);
        let at5 = a.draw(5.0 / 60.0, &c).pixels.clone();
        let back = a.draw(1.0 / 60.0, &c);
        let mut fresh = Turing::init(7);
        let want = fresh.draw(1.0 / 60.0, &c);
        assert_eq!(back.pixels, want.pixels);
        // and it is not the frame we had at 5 steps
        assert_ne!(at5, want.pixels);
    }

    #[test]
    fn declares_moments_support() {
        // The registry entry declares moments, so the editor shows it.
        let turing = super::super::catalog::find("turing").unwrap();
        assert!(turing.supports_moments());
        assert!(turing.supports_bands());
    }

    // The dispatch path (through viz::draw) exercises the turing arm too.
    #[test]
    fn draws_through_the_renderer_dispatch() {
        let r = reading();
        let tl = Timeline {
            sections: vec![Section {
                span: Span::new(0.0, 30.0),
                look: Look {
                    viz: "turing".to_string(),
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
