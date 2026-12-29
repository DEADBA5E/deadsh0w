//! sandplate — sand on a driven Chladni plate, ported from V1Z's `SandPlate`
//! sketch (`web/site/src/play/sayless/sandPlate.ts`) onto the kit's
//! [`crate::cymatics::plate`] physics.
//!
//! A square of aluminium 320 mm across and 1 mm thick, free at its edges and
//! driven at its centre. The track plays it: the bass (or the whole mix, a
//! little quieter) drives the section's note and the highs drive the fifth
//! above it, so the grains hop wherever the plate shakes harder than 1 g and
//! gather on the lines where it is still. A drop moves to the next note of the
//! chord and throws fresh sand.
//!
//! Params: `slice` (transposes the note), `drive` (how hard the bass shakes
//! the plate), `chord` (how hard the highs shake the fifth), `grain` (the
//! grain's size).
//!
//! Stateful: [`SandPlate::init`] scatters the sand, [`SandPlate::step_to`]
//! advances it at the fixed 60 Hz rate (rewinding from the seed when `t` goes
//! backwards), so the same `(seed, t)` always draws the same frame.

use crate::cymatics::plate::{self, FieldBuf, Grains, Plate, MODEL};
use crate::model::{MomentKind, Patch, Reading};
use crate::paint::{draw_line, fill_rect, BG};
use crate::Frame;

use super::reading::{full_at, high_at, low_at, moments_in};
use super::{param, Draw, DrawCtx};

/// The plate's grid, in cells a side.
const GRID: usize = 128;
/// The fixed step rate.
pub const RATE: f32 = 60.0;
const GRAINS: usize = 12000;
/// The note's peak acceleration at full drive, in g.
const MAX_G: f32 = 40.0;
/// The fifth's peak acceleration at full highs, in g.
const CHORD_G: f32 = 12.0;
const ROOT: f64 = 440.0;
/// The chord, in semitones above the root: one note per section.
const DEGREES: [f64; 6] = [0.0, 7.0, 12.0, 15.0, 19.0, 5.0];
/// The fields kept: every note and fifth of the chord, with room to spare.
const KEPT: usize = 16;

// A kick is the bass crossing HIT (bands here run to 1, the sketch's to 2);
// a kick after DROP_SECONDS without one is a drop.
const HIT: f32 = 1.25 / 2.0;
const REARM: f32 = 1.05 / 2.0;
const HIT_GAP_SECONDS: f32 = 0.2;
const DROP_SECONDS: f32 = 6.0;
/// How long the sand shows white after a drop.
const STRIKE_SECONDS: f32 = 0.05;

/// Sand at 0.9 over the background.
const SAND: [u8; 4] = [0xCC, 0xC5, 0xB7, 0xFF];
const STRIKE: [u8; 4] = [0xFF, 0xFF, 0xFF, 0xFF];
/// The plate's edge: sand at 0.2 over the background.
const EDGE: [u8; 4] = [0x36, 0x34, 0x31, 0xFF];
/// The sketch's design height: grains grow above it, never shrink below.
const DESIGN_HEIGHT: f32 = 1080.0;

/// A note's field, levelled so its strongest point moves at 1 g.
struct Note {
    key: i32,
    field: FieldBuf,
}

pub struct SandPlate {
    seed: u32,
    plate: Plate,
    stiffness: f64,
    grains: Grains,
    notes: Vec<Note>,
    /// The field a step hops on: a note's, sized to the track.
    live: FieldBuf,
    section: usize,
    armed: bool,
    since_kick: f32,
    struck_at: f32,
    stepped_to: f32,
}

impl SandPlate {
    /// Scatter fresh sand over the plate.
    pub fn init(seed: u32) -> Self {
        let material = plate::material("aluminium");
        let plate = Plate::new("square", "free", material.nu);
        let mut grains = plate::grains(GRAINS, seed);
        plate::scatter(&mut grains, &plate);
        SandPlate {
            seed,
            plate,
            stiffness: plate::stiffness(material, 0.32, 0.001),
            grains,
            notes: Vec::new(),
            live: FieldBuf::new(GRID),
            section: 0,
            armed: true,
            since_kick: f32::INFINITY,
            struck_at: f32::NEG_INFINITY,
            stepped_to: 0.0,
        }
    }

    /// The index of the field for `f` Hz, made once per 1/96 octave.
    fn note(&mut self, f: f64) -> usize {
        let key = (96.0 * (f / ROOT).log2()).round() as i32;
        if let Some(i) = self.notes.iter().position(|n| n.key == key) {
            return i;
        }
        if self.notes.len() >= KEPT {
            self.notes.remove(0);
        }
        let f = ROOT * 2f64.powf(f64::from(key) / 96.0);
        let mut field = FieldBuf::new(GRID);
        let peak = self
            .plate
            .field(f, self.stiffness, MODEL.q, 0.5, 0.5, 1.0, &mut field);
        let level = if peak > 0.0 { 1.0 / peak } else { 0.0 };
        for v in field.re.iter_mut().chain(field.im.iter_mut()) {
            *v *= level;
        }
        field.hop = MODEL.hop * plate::reach(f, self.stiffness);
        self.notes.push(Note { key, field });
        self.notes.len() - 1
    }

    /// One step of sand on the note at `f` Hz, its peak at `peak` g.
    fn hop(&mut self, f: f64, peak: f32) {
        if peak <= 1.0 {
            return;
        }
        let i = self.note(f);
        let note = &self.notes[i].field;
        for (out, v) in self.live.re.iter_mut().zip(&note.re) {
            *out = v * peak;
        }
        for (out, v) in self.live.im.iter_mut().zip(&note.im) {
            *out = v * peak;
        }
        plate::step(
            &mut self.grains,
            &self.live,
            false,
            note.hop,
            MODEL.gref,
            MODEL.floor,
        );
    }

    /// Whether a drop lands in `(t - dt, t]`: one of the reading's, or a kick
    /// after a long quiet.
    fn drop_in(&mut self, t: f32, dt: f32, reading: &Reading, low: f32) -> bool {
        let mut drop = moments_in(reading, MomentKind::Drop, t - dt, t) > 0;
        self.since_kick += dt;
        if low < REARM {
            self.armed = true;
        }
        if self.armed && low >= HIT && self.since_kick >= HIT_GAP_SECONDS {
            self.armed = false;
            drop |= self.since_kick.is_finite() && self.since_kick >= DROP_SECONDS;
            self.since_kick = 0.0;
        }
        drop
    }

    /// One 1/60 s step: the track's drive, then the sand's hops.
    fn advance(&mut self, t: f32, dt: f32, reading: &Reading, patch: &Patch) {
        let slice = param(patch, "slice", 1.0).clamp(0.5, 2.0);
        let drive = param(patch, "drive", 1.0).clamp(0.0, 2.0);
        let chord = param(patch, "chord", 1.0).clamp(0.0, 2.0);

        let low = low_at(reading, t);
        let high = high_at(reading, t);
        let full = full_at(reading, t);

        if self.drop_in(t, dt, reading, low) {
            self.section = (self.section + 1) % DEGREES.len();
            plate::scatter(&mut self.grains, &self.plate);
            self.struck_at = t;
        }

        let f = ROOT * 2f64.powf(DEGREES[self.section] / 12.0) * f64::from(slice);
        self.hop(f, MAX_G * low.max(0.6 * full).powi(2) * drive);
        self.hop(f * 1.5, CHORD_G * high * high * chord);
    }

    /// Step the sand forward to `t`, rewinding from the seed if `t` goes
    /// backwards, so the plate is pure in `t`.
    pub fn step_to(&mut self, t: f32, reading: &Reading, patch: &Patch) {
        if t < self.stepped_to {
            // The fields are the plate's, not the sand's: they outlive a rewind.
            let notes = std::mem::take(&mut self.notes);
            *self = SandPlate::init(self.seed);
            self.notes = notes;
        }
        let h = 1.0 / RATE;
        while self.stepped_to + h <= t + 1e-6 {
            self.advance(self.stepped_to + h, h, reading, patch);
            self.stepped_to += h;
        }
    }
}

impl Draw for SandPlate {
    fn draw(&mut self, t: f32, ctx: &DrawCtx) -> Frame {
        self.step_to(t, ctx.reading, ctx.patch);
        let mut frame = Frame::new(ctx.size);
        frame.fill(BG);
        let w = ctx.size.width as f32;
        let h = ctx.size.height as f32;
        let short = w.min(h);

        let side = short * 0.88;
        let x0 = (w - side) / 2.0;
        let y0 = (h - side) / 2.0;
        let (l, r) = (x0.round() as i32, (x0 + side).round() as i32);
        let (top, bottom) = (y0.round() as i32, (y0 + side).round() as i32);
        draw_line(&mut frame, l, top, r, top, EDGE);
        draw_line(&mut frame, r, top, r, bottom, EDGE);
        draw_line(&mut frame, r, bottom, l, bottom, EDGE);
        draw_line(&mut frame, l, bottom, l, top, EDGE);

        let grain = param(ctx.patch, "grain", 1.4).clamp(0.5, 3.0);
        let size = 1.6 * grain * (short / DESIGN_HEIGHT).max(1.0);
        let dot = (size.round() as i32).max(1);
        let color = if (0.0..STRIKE_SECONDS).contains(&(t - self.struck_at)) {
            STRIKE
        } else {
            SAND
        };
        for (gx, gy) in self.grains.x.iter().zip(&self.grains.y) {
            fill_rect(
                &mut frame,
                (x0 + gx * side - size / 2.0).round() as i32,
                (y0 + gy * side - size / 2.0).round() as i32,
                dot,
                dot,
                color,
            );
        }
        frame
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::viz::reading::test_reading;

    fn patch() -> Patch {
        Patch {
            name: "plate".to_string(),
            values: Default::default(),
        }
    }

    fn frame(viz: &mut SandPlate, t: f32, reading: &Reading) -> Frame {
        let patch = patch();
        viz.draw(
            t,
            &DrawCtx {
                size: crate::Size::new(96, 54),
                seed: 7,
                follow: 0.5,
                reading,
                patch: &patch,
            },
        )
    }

    /// The share of grains lying where the note's field is under a third of its peak.
    fn settled(viz: &mut SandPlate, f: f64) -> f64 {
        let i = viz.note(f);
        let field = &viz.notes[i].field;
        let still = (0..viz.grains.n)
            .filter(|&p| {
                plate::sample(
                    field,
                    f64::from(viz.grains.x[p]),
                    f64::from(viz.grains.y[p]),
                ) < 0.33
            })
            .count();
        still as f64 / viz.grains.n as f64
    }

    #[test]
    fn draws_deterministically_and_is_not_blank() {
        let r = test_reading();
        let a = frame(&mut SandPlate::init(7), 3.0, &r);
        let b = frame(&mut SandPlate::init(7), 3.0, &r);
        assert_eq!(a.pixels, b.pixels);
        let sand = a.pixels.as_chunks::<4>().0.iter().filter(|px| **px == SAND);
        assert!(sand.count() > 200);
        let c = frame(&mut SandPlate::init(8), 3.0, &r);
        assert_ne!(a.pixels, c.pixels);
    }

    #[test]
    fn rewinds_from_the_seed() {
        let r = test_reading();
        let mut viz = SandPlate::init(7);
        let early = frame(&mut viz, 1.0, &r);
        let late = frame(&mut viz, 3.0, &r);
        assert_ne!(early.pixels, late.pixels);
        assert_eq!(frame(&mut viz, 1.0, &r).pixels, early.pixels);
        // stepping there frame by frame is the same as jumping there
        let mut walked = SandPlate::init(7);
        for i in 0..=90 {
            frame(&mut walked, i as f32 / 30.0, &r);
        }
        assert_eq!(frame(&mut walked, 3.0, &r).pixels, late.pixels);
    }

    #[test]
    fn the_track_gathers_the_sand_on_the_still_lines() {
        let mut r = test_reading();
        r.moments.clear();
        let mut viz = SandPlate::init(7);
        let before = settled(&mut viz, ROOT);
        viz.step_to(3.5, &r, &patch());
        let after = settled(&mut viz, ROOT);
        assert!(after > before + 0.2, "{before} -> {after}");
    }

    #[test]
    fn a_drop_moves_to_the_next_note_and_strikes() {
        let r = test_reading(); // its drop is at 4 s
        let mut viz = SandPlate::init(7);
        viz.step_to(3.9, &r, &patch());
        assert_eq!(viz.section, 0);
        let f = frame(&mut viz, 4.02, &r);
        assert_eq!(viz.section, 1);
        assert!(f.pixels.as_chunks::<4>().0.contains(&STRIKE));
        let later = frame(&mut viz, 4.5, &r);
        assert!(!later.pixels.as_chunks::<4>().0.contains(&STRIKE));
    }

    #[test]
    fn a_kick_after_a_long_quiet_is_a_drop() {
        let mut r = test_reading();
        r.moments.clear();
        // quiet from 2 s to 9 s, then the kicks come back
        for (i, v) in r.energy.low.iter_mut().enumerate() {
            if (40..180).contains(&i) {
                *v = 0.0;
            }
        }
        let mut viz = SandPlate::init(7);
        viz.step_to(8.9, &r, &patch());
        assert_eq!(viz.section, 0);
        viz.step_to(9.2, &r, &patch());
        assert_eq!(viz.section, 1);
    }

    #[test]
    fn silence_leaves_the_sand_where_it_fell() {
        let mut r = test_reading();
        for band in [
            &mut r.energy.low,
            &mut r.energy.mid,
            &mut r.energy.high,
            &mut r.energy.full,
        ] {
            band.fill(0.0);
        }
        r.moments.clear();
        let mut viz = SandPlate::init(7);
        let at = viz.grains.clone();
        viz.step_to(2.0, &r, &patch());
        assert_eq!(viz.grains, at);
        assert!(viz.notes.is_empty());
    }

    #[test]
    fn the_fields_kept_are_bounded() {
        let mut viz = SandPlate::init(7);
        for i in 0..KEPT + 4 {
            viz.note(ROOT * 2f64.powf(i as f64 / 24.0));
        }
        assert_eq!(viz.notes.len(), KEPT);
    }
}
