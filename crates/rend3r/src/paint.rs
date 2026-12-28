//! Shared painting primitives for the CPU renderer: the deterministic RNG
//! (mulberry32, the mockup's), color helpers, and pixel/line drawing.
//!
//! Everything here is pure: no wall-clock, no ambient state. A viz combines
//! these to turn `(seed, t)` into pixels.

use crate::Frame;

/// The mockup's near-black, its canvas background.
pub(crate) const BG: [u8; 4] = [0x0B, 0x0B, 0x0B, 0xFF];
/// The mockup's accent blue.
pub(crate) const ACCENT: [u8; 4] = [0x0A, 0x84, 0xFF, 0xFF];

/// mulberry32 — the mockup's deterministic RNG, in Rust.
pub(crate) struct Rng(u32);

impl Rng {
    pub(crate) fn new(seed: u32) -> Self {
        Rng(seed)
    }

    pub(crate) fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_add(0x6D2B_79F5);
        let mut t = self.0;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        t ^ (t >> 14)
    }

    pub(crate) fn next_f32(&mut self) -> f32 {
        (self.next() >> 8) as f32 / 16_777_216.0
    }
}

/// Draw a Bresenham line, one pixel per step, clipped to the frame.
pub(crate) fn draw_line(frame: &mut Frame, x0: i32, y0: i32, x1: i32, y1: i32, color: [u8; 4]) {
    let mut x = x0;
    let mut y = y0;
    let dx = (x1 - x0).abs();
    let sx = if x0 < x1 { 1 } else { -1 };
    let dy = -(y1 - y0).abs();
    let sy = if y0 < y1 { 1 } else { -1 };
    let mut err = dx + dy;
    loop {
        if x >= 0 && y >= 0 && (x as u32) < frame.size.width && (y as u32) < frame.size.height {
            frame.set_pixel(x as u32, y as u32, color);
        }
        if x == x1 && y == y1 {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x += sx;
        }
        if e2 <= dx {
            err += dx;
            y += sy;
        }
    }
}

/// Fill an axis-aligned rect, clipped to the frame.
pub(crate) fn fill_rect(frame: &mut Frame, x0: i32, y0: i32, w: i32, h: i32, color: [u8; 4]) {
    let w = w.max(0);
    let h = h.max(0);
    for y in y0..y0 + h {
        if y < 0 || y as u32 >= frame.size.height {
            continue;
        }
        for x in x0..x0 + w {
            if x < 0 || x as u32 >= frame.size.width {
                continue;
            }
            frame.set_pixel(x as u32, y as u32, color);
        }
    }
}

/// Draw a polyline through the given points (line segments between neighbors).
pub(crate) fn polyline(frame: &mut Frame, pts: &[(f32, f32)], color: [u8; 4]) {
    for pair in pts.windows(2) {
        draw_line(
            frame,
            pair[0].0.round() as i32,
            pair[0].1.round() as i32,
            pair[1].0.round() as i32,
            pair[1].1.round() as i32,
            color,
        );
    }
}

/// Convert HSL to RGBA8. `h` in degrees (wraps), `s`/`l`/`a` in `[0, 1]`.
pub(crate) fn hsla(h: f32, s: f32, l: f32, a: f32) -> [u8; 4] {
    let h = h.rem_euclid(360.0) / 360.0;
    let a = a.clamp(0.0, 1.0);
    let (r, g, b) = if s <= 0.0 {
        let v = (l.clamp(0.0, 1.0) * 255.0).round() as u8;
        (v, v, v)
    } else {
        let s = s.clamp(0.0, 1.0);
        let l = l.clamp(0.0, 1.0);
        let q = if l < 0.5 {
            l * (1.0 + s)
        } else {
            l + s - l * s
        };
        let p = 2.0 * l - q;
        (
            (hue2rgb(p, q, h + 1.0 / 3.0) * 255.0).round() as u8,
            (hue2rgb(p, q, h) * 255.0).round() as u8,
            (hue2rgb(p, q, h - 1.0 / 3.0) * 255.0).round() as u8,
        )
    };
    [r, g, b, (a * 255.0).round() as u8]
}

fn hue2rgb(p: f32, q: f32, t: f32) -> f32 {
    let mut t = t;
    if t < 0.0 {
        t += 1.0;
    }
    if t > 1.0 {
        t -= 1.0;
    }
    if t < 1.0 / 6.0 {
        p + (q - p) * 6.0 * t
    } else if t < 1.0 / 2.0 {
        q
    } else if t < 2.0 / 3.0 {
        p + (q - p) * (2.0 / 3.0 - t) * 6.0
    } else {
        p
    }
}

/// Blit a `gw`×`gh` grid of packed RGBA cells (r in the low byte, as
/// [`crate::field::paint_liquid`] packs them) into the frame, scaled to cover
/// it (centred, side = max(w, h)); the bars outside the square stay `bg`.
pub(crate) fn blit_cells(frame: &mut Frame, cells: &[u32], gw: usize, gh: usize, bg: [u8; 4]) {
    let w = frame.size.width as usize;
    let h = frame.size.height as usize;
    let side = w.max(h);
    let ox = (w as f32 - side as f32) / 2.0;
    let oy = (h as f32 - side as f32) / 2.0;
    for y in 0..h {
        for x in 0..w {
            let fx = x as f32 - ox;
            let fy = y as f32 - oy;
            if fx < 0.0 || fy < 0.0 || fx >= side as f32 || fy >= side as f32 {
                frame.set_pixel(x as u32, y as u32, bg);
                continue;
            }
            let cx = (((fx / side as f32) * gw as f32) as usize).min(gw - 1);
            let cy = (((fy / side as f32) * gh as f32) as usize).min(gh - 1);
            let p = cells[cy * gw + cx];
            let color = [
                (p & 0xFF) as u8,
                ((p >> 8) & 0xFF) as u8,
                ((p >> 16) & 0xFF) as u8,
                0xFF,
            ];
            frame.set_pixel(x as u32, y as u32, color);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hsla_grayscale_when_saturation_is_zero() {
        let c = hsla(120.0, 0.0, 0.5, 1.0);
        assert_eq!(c[0], c[1]);
        assert_eq!(c[1], c[2]);
        assert_eq!(c[3], 255);
    }

    #[test]
    fn hsla_uses_the_dark_ramp_below_half_lightness() {
        let dark = hsla(0.0, 1.0, 0.25, 1.0);
        let bright = hsla(0.0, 1.0, 0.75, 1.0);
        assert!(dark[0] > 0);
        assert!(dark.iter().zip(bright.iter()).all(|(d, b)| d <= b));
    }
}
