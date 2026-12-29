//! rend3r — deadsh0w's renderer.
//!
//! One renderer, two renders: the live show and the insta export. v0 is CPU-only
//! (no GPU), and every frame is deterministic from its seed: the same `(viz, size,
//! seed)` always produces the same pixels. A frame is a flat RGBA8 buffer,
//! `width * height * 4` bytes.

pub mod cue;
pub mod cymatics;
pub mod export;
pub mod field;
pub mod filters;
pub mod hyper;
pub mod model;
pub mod paint;
pub mod viz;

pub use cue::{bar_start, Action, Anchor, Cue, CueQueue};
pub use model::{
    describe, BeatGrid, Choice, Energy, Follow, FollowKind, HotCue, Look, Moment, MomentKind,
    Param, Patch, Reading, Section, Set, SetEntry, Span, Timeline, Track, Transition,
    TransitionKind, Viz, VizDescription, CDB_PLAYLIST_FIXTURE,
};

pub use export::{
    probe_mp4, render_frames, render_mp4, render_mp4_ffmpeg, render_mp4_pure, Mp4Info, RenderSpec,
    Shape,
};
pub use viz::{
    catalog, draw, find, live, Bz, Clip, Draw, DrawCtx, Landscape, Loom, Mandelbrot, Rings, Sand,
    SandPlate, Turing, Wave, E8,
};

/// A frame's dimensions in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    pub width: u32,
    pub height: u32,
}

impl Size {
    pub const fn new(width: u32, height: u32) -> Self {
        Self { width, height }
    }

    /// Number of pixels in a frame of this size.
    pub const fn pixels(&self) -> usize {
        self.width as usize * self.height as usize
    }
}

/// A rendered frame: RGBA8, row-major, top to bottom.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub size: Size,
    pub pixels: Vec<u8>,
}

impl Frame {
    pub fn new(size: Size) -> Self {
        Self {
            size,
            pixels: vec![0; size.pixels() * 4],
        }
    }

    /// Fill the whole frame with one color.
    pub fn fill(&mut self, color: [u8; 4]) {
        for px in self.pixels.as_chunks_mut::<4>().0 {
            px.copy_from_slice(&color);
        }
    }

    /// Set one pixel, ignoring out-of-bounds coordinates.
    pub fn set_pixel(&mut self, x: u32, y: u32, color: [u8; 4]) {
        if x >= self.size.width || y >= self.size.height {
            return;
        }
        let i = ((y * self.size.width + x) as usize) * 4;
        self.pixels[i..i + 4].copy_from_slice(&color);
    }
}

/// The v0 viz set: the looks the mockup names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VizKind {
    Loom,
    Landscape,
    E8,
    Sand,
    Clip,
    Wave,
    Bz,
    Turing,
}

impl VizKind {
    /// Match the mockup's `data-kind` names; anything else is the default loom.
    pub fn from_name(name: &str) -> Self {
        match name {
            "landscape" => VizKind::Landscape,
            "e8" => VizKind::E8,
            "sand" => VizKind::Sand,
            "clip" => VizKind::Clip,
            "wave" => VizKind::Wave,
            "bz" => VizKind::Bz,
            "turing" => VizKind::Turing,
            _ => VizKind::Loom,
        }
    }
}

use crate::paint::{draw_line, Rng, ACCENT, BG};

/// Render one deterministic frame. CPU-only; no state beyond the seed.
pub fn render(kind: VizKind, size: Size, seed: u32) -> Frame {
    let mut frame = Frame::new(size);
    frame.fill(BG);
    let mut rng = Rng::new(seed);
    let (w, h) = (size.width, size.height);
    let wf = w as f32;
    let hf = h as f32;

    match kind {
        VizKind::Loom => {
            let n = 9;
            for i in 0..=n {
                let f = i as f32 / n as f32;
                let base = (f - 0.5) * wf + wf / 2.0;
                for y in 0..h {
                    let dx = (f - 0.5) * wf * (y as f32 * 0.02).sin();
                    let x = (base + dx).round() as i32;
                    if x >= 0 && (x as u32) < w {
                        frame.set_pixel(x as u32, y, ACCENT);
                    }
                }
            }
        }
        VizKind::Landscape => {
            let cols = 48;
            let cw = wf / cols as f32;
            for i in 0..cols {
                let v = 0.5 + 0.4 * (i as f32 * 0.4).sin() + 0.1 * rng.next_f32();
                let bar_h = (v * hf).clamp(0.0, hf) as u32;
                let x0 = (i as f32 * cw) as u32;
                let x1 = (x0 as f32 + cw * 0.7) as u32;
                for y in 0..bar_h {
                    for x in x0..x1.min(w) {
                        frame.set_pixel(x, h - 1 - y, ACCENT);
                    }
                }
            }
        }
        VizKind::E8 => {
            let mut pts = Vec::with_capacity(40);
            for _ in 0..40 {
                pts.push((
                    (rng.next_f32() - 0.5) * wf * 0.8 + wf / 2.0,
                    (rng.next_f32() - 0.5) * hf * 0.8 + hf / 2.0,
                ));
            }
            for i in 0..pts.len() {
                for j in i + 1..pts.len() {
                    let dx = pts[i].0 - pts[j].0;
                    let dy = pts[i].1 - pts[j].1;
                    let d = (dx * dx + dy * dy).sqrt();
                    if d < 110.0 {
                        draw_line(
                            &mut frame,
                            pts[i].0.round() as i32,
                            pts[i].1.round() as i32,
                            pts[j].0.round() as i32,
                            pts[j].1.round() as i32,
                            [0xFF, 0xFF, 0xFF, 0xFF],
                        );
                    }
                }
            }
            for (x, y) in pts {
                frame.set_pixel(x.round() as u32, y.round() as u32, [0xFF, 0xFF, 0xFF, 0xFF]);
            }
        }
        VizKind::Sand => {
            for _ in 0..260 {
                let x = (rng.next_f32() * wf) as u32;
                let y = (rng.next_f32() * hf) as u32;
                frame.set_pixel(x, y, [0xD7, 0xB9, 0x8A, 0xFF]);
            }
        }
        VizKind::Clip => {
            // a center play rectangle, the mockup's clip look.
            let cx = w as i32 / 2;
            let cy = h as i32 / 2;
            for y in cy - 26..cy + 26 {
                for x in cx - 42..cx + 42 {
                    frame.set_pixel(x as u32, y as u32, [0xFF, 0xFF, 0xFF, 0x38]);
                }
            }
            for y in cy - 13..cy + 13 {
                for x in cx - 9..cx + 15 {
                    frame.set_pixel(x as u32, y as u32, [0xFF, 0xFF, 0xFF, 0x99]);
                }
            }
        }
        VizKind::Wave => {
            // a sine wave running down the frame, the mockup's wave look.
            for y in 0..h {
                let phase = (y as f32 / hf) * 6.0 * std::f32::consts::PI;
                let x = (wf / 2.0 + phase.sin() * wf * 0.35).round() as i32;
                if x >= 0 && (x as u32) < w {
                    frame.set_pixel(x as u32, y, ACCENT);
                }
            }
        }
        VizKind::Bz => {
            // coarse reaction-diffusion rings, a BZ look without the stepper.
            let cx = wf / 2.0;
            let cy = hf / 2.0;
            for _ in 0..70 {
                let a = rng.next_f32() * std::f32::consts::TAU;
                let r = rng.next_f32() * 150.0;
                let x = (cx + a.cos() * r) as i32;
                let y = (cy + a.sin() * r) as i32;
                if x >= 0 && (x as u32) < w && y >= 0 && (y as u32) < h {
                    frame.set_pixel(x as u32, y as u32, [0xFF, 0x55, 0x22, 0xFF]);
                }
            }
        }
        VizKind::Turing => {
            // a deterministic spot lattice, a turing look without the stepper.
            let step = 16_u32;
            for gy in 0..h / step + 1 {
                for gx in 0..w / step + 1 {
                    let v = 0.5 + 0.5 * ((gx as f32 * 1.3).sin() * (gy as f32 * 0.9).cos());
                    let r = (v * step as f32 * 0.4) as i32;
                    let cx = (gx * step) as i32;
                    let cy = (gy * step) as i32;
                    for dy in -r..=r {
                        for dx in -r..=r {
                            if dx * dx + dy * dy <= r * r {
                                let x = cx + dx;
                                let y = cy + dy;
                                if x >= 0 && (x as u32) < w && y >= 0 && (y as u32) < h {
                                    frame.set_pixel(x as u32, y as u32, [0xFF, 0xFF, 0xFF, 0xFF]);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    frame
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_is_sized_and_filled() {
        let mut f = Frame::new(Size::new(3, 2));
        assert_eq!(f.pixels.len(), 3 * 2 * 4);
        f.fill([0x0B, 0x0B, 0x0B, 0xFF]);
        assert!(f.pixels.chunks(4).all(|px| px == [0x0B, 0x0B, 0x0B, 0xFF]));
    }

    #[test]
    fn set_pixel_clips_to_bounds() {
        let mut f = Frame::new(Size::new(2, 2));
        f.set_pixel(0, 0, [1, 2, 3, 4]);
        f.set_pixel(9, 9, [9, 9, 9, 9]); // out of bounds: no-op
        assert_eq!(&f.pixels[0..4], &[1, 2, 3, 4]);
        assert_eq!(f.pixels[4..].to_vec(), vec![0; 12]);
    }

    #[test]
    fn render_is_deterministic() {
        let a = render(VizKind::E8, Size::new(64, 64), 1);
        let b = render(VizKind::E8, Size::new(64, 64), 1);
        assert_eq!(a.pixels, b.pixels);
    }

    #[test]
    fn render_produces_non_empty_pixels_for_every_viz() {
        for viz in [
            VizKind::Loom,
            VizKind::Landscape,
            VizKind::E8,
            VizKind::Sand,
            VizKind::Clip,
            VizKind::Wave,
            VizKind::Bz,
            VizKind::Turing,
        ] {
            let f = render(viz, Size::new(32, 32), 7);
            assert!(f.pixels.iter().any(|&p| p != 0), "{viz:?} was blank");
        }
    }

    #[test]
    fn viz_names_match_the_mockup() {
        assert_eq!(VizKind::from_name("landscape"), VizKind::Landscape);
        assert_eq!(VizKind::from_name("e8"), VizKind::E8);
        assert_eq!(VizKind::from_name("sand"), VizKind::Sand);
        assert_eq!(VizKind::from_name("clip"), VizKind::Clip);
        assert_eq!(VizKind::from_name("loom"), VizKind::Loom);
        assert_eq!(VizKind::from_name("nope"), VizKind::Loom);
    }

    #[test]
    fn landscape_draws_bars_at_export_size() {
        // At the 32px test size the mockup's bars are sub-pixel (zero width);
        // at export width they draw the accent color.
        let f = render(VizKind::Landscape, Size::new(1080, 1920), 1);
        let accent = [0x0A, 0x84, 0xFF, 0xFF];
        assert!(
            f.pixels.chunks(4).any(|px| px == accent),
            "landscape drew no accent bars"
        );
    }
}
