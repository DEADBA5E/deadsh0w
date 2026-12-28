//! filters — the image type's filters, ported to Rust from
//! `sync-the-cuts/public/kit/filters.js`. Each filter is a pure, deterministic
//! function of a pixel's colour (and, for the finish stage, its place and the
//! picture's clock): exposure, contrast, saturation, hue, temperature,
//! posterize, threshold, black and white, duotone (the grade pass), then
//! halftone, invert, vignette and grain (the finish pass), with blur and edge
//! as the space pass that samples around the pixel.
//!
//! The grain is a hash of the pixel and the frame t falls in at the picture's
//! own frame rate (`grain_frame`): integer arithmetic, so the same on any CPU,
//! never a random number drawn per draw.

/// An image: RGB, 0..1 each, row-major.
#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    pub w: usize,
    pub h: usize,
    pub pixels: Vec<[f64; 3]>,
}

impl Image {
    pub fn new(w: usize, h: usize) -> Self {
        Image {
            w,
            h,
            pixels: vec![[0.0, 0.0, 0.0]; w * h],
        }
    }

    /// Bilinear sample, clamped to the edge.
    pub fn sample(&self, x: f64, y: f64) -> [f64; 3] {
        let sx = x.clamp(0.0, self.w as f64 - 1.0);
        let sy = y.clamp(0.0, self.h as f64 - 1.0);
        let x0 = sx.floor() as usize;
        let y0 = sy.floor() as usize;
        let x1 = (x0 + 1).min(self.w - 1);
        let y1 = (y0 + 1).min(self.h - 1);
        let fx = sx - x0 as f64;
        let fy = sy - y0 as f64;
        let a = self.pixels[y0 * self.w + x0];
        let b = self.pixels[y0 * self.w + x1];
        let c = self.pixels[y1 * self.w + x0];
        let d = self.pixels[y1 * self.w + x1];
        let mut out = [0.0; 3];
        for i in 0..3 {
            out[i] = a[i]
                + (b[i] - a[i]) * fx
                + (c[i] - a[i]) * fy
                + (a[i] - b[i] - c[i] + d[i]) * fx * fy;
        }
        out
    }
}

/// The perceptual brightness of a colour.
pub fn luma(c: [f64; 3]) -> f64 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

/// The integer hash the grain is built from (as the shader's `pcg`).
pub fn pcg(v: u32) -> u32 {
    let s = v.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
    let w = ((s >> ((s >> 28) + 4)) ^ s).wrapping_mul(277_803_737);
    (w >> 22) ^ w
}

/// A hash of three integers in 0..1.
pub fn hash3(a: u32, b: u32, c: u32) -> f64 {
    pcg(a ^ pcg(b ^ pcg(c))) as f64 / 4_294_967_295.0
}

/// The grain's frame at `t`, for a picture of `fps` frames a second.
pub fn grain_frame(t: f64, fps: f64) -> u32 {
    (t * fps + 1e-6).floor() as u32
}

fn clamp01(c: [f64; 3]) -> [f64; 3] {
    [
        c[0].clamp(0.0, 1.0),
        c[1].clamp(0.0, 1.0),
        c[2].clamp(0.0, 1.0),
    ]
}

fn mix(a: [f64; 3], b: [f64; 3], k: f64) -> [f64; 3] {
    [
        a[0] + (b[0] - a[0]) * k,
        a[1] + (b[1] - a[1]) * k,
        a[2] + (b[2] - a[2]) * k,
    ]
}

/// The black-and-white lens-filter weights, by index (0 none, 1 yellow,
/// 2 orange, 3 red, 4 green).
pub fn bw_lens_weights(lens: usize) -> [f64; 3] {
    match lens {
        1 => [0.40, 0.55, 0.05],
        2 => [0.56, 0.42, 0.02],
        3 => [0.82, 0.24, -0.06],
        4 => [0.14, 0.80, 0.06],
        _ => [0.30, 0.59, 0.11],
    }
}

/// The black-and-white tone (dark and light), by index (0 neutral, 1 warm,
/// 2 cold, 3 ink on paper).
pub fn bw_tone(tone: usize, ink: [f64; 3], paper: [f64; 3]) -> ([f64; 3], [f64; 3]) {
    match tone {
        1 => ([0.07, 0.045, 0.025], [1.0, 0.95, 0.86]),
        2 => ([0.025, 0.045, 0.075], [0.90, 0.95, 1.0]),
        3 => (ink, paper),
        _ => ([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]),
    }
}

/// The grade pass: one pixel's colour through the colour filters, in order.
#[derive(Debug, Clone)]
pub struct Grade {
    pub exposure: f64,
    pub contrast: f64,
    pub saturation: f64,
    pub hue: f64,
    pub temperature: f64,
    pub posterize: f64,
    pub threshold: f64,
    pub level: f64,
    pub bw: f64,
    pub curve: f64,
    pub lens: usize,
    pub tone: usize,
    pub duotone: f64,
    pub ink: [f64; 3],
    pub paper: [f64; 3],
}

impl Default for Grade {
    fn default() -> Self {
        Grade {
            exposure: 0.0,
            contrast: 1.0,
            saturation: 1.0,
            hue: 0.0,
            temperature: 0.0,
            posterize: 0.0,
            threshold: 0.0,
            level: 0.5,
            bw: 0.0,
            curve: 0.5,
            lens: 0,
            tone: 0,
            duotone: 0.0,
            ink: [0.0, 0.0, 0.0],
            paper: [1.0, 1.0, 1.0],
        }
    }
}

fn smoothstep(e0: f64, e1: f64, x: f64) -> f64 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Grade {
    /// One pixel's colour through the grade filters.
    pub fn apply(&self, c: [f64; 3]) -> [f64; 3] {
        let mut c = c;

        // exposure: stops of light, on the encoded value
        c = [
            c[0] * (self.exposure / 2.2).exp2(),
            c[1] * (self.exposure / 2.2).exp2(),
            c[2] * (self.exposure / 2.2).exp2(),
        ];

        // contrast
        c = clamp01([
            (c[0] - 0.5) * self.contrast + 0.5,
            (c[1] - 0.5) * self.contrast + 0.5,
            (c[2] - 0.5) * self.contrast + 0.5,
        ]);

        // saturation
        let l = luma(c);
        c = clamp01(mix([l, l, l], c, self.saturation));

        // hue: a turn about the grey axis in YIQ
        if self.hue != 0.0 {
            let a = self.hue.to_radians();
            let (cs, sn) = (a.cos(), a.sin());
            let yiq = [
                0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2],
                0.596 * c[0] - 0.274 * c[1] - 0.322 * c[2],
                0.211 * c[0] - 0.523 * c[1] + 0.312 * c[2],
            ];
            let (i, q) = (cs * yiq[1] + sn * yiq[2], -sn * yiq[1] + cs * yiq[2]);
            c = clamp01([
                1.0 * yiq[0] + 0.956 * i + 0.621 * q,
                1.0 * yiq[0] - 0.272 * i - 0.647 * q,
                1.0 * yiq[0] - 1.106 * i + 1.703 * q,
            ]);
        }

        // temperature
        c = clamp01([
            c[0] * (1.0 + 0.22 * self.temperature),
            c[1] * (1.0 + 0.04 * self.temperature),
            c[2] * (1.0 - 0.22 * self.temperature),
        ]);

        // posterize
        if self.posterize > 0.0 {
            let n = (16.0 + (2.0 - 16.0) * self.posterize + 0.5).floor() - 1.0;
            let k = smoothstep(0.0, 0.1, self.posterize);
            c = mix(
                c,
                clamp01([
                    (c[0] * n + 0.5).floor() / n,
                    (c[1] * n + 0.5).floor() / n,
                    (c[2] * n + 0.5).floor() / n,
                ]),
                k,
            );
        }

        // threshold: black or white by the brightness against the level
        let t = smoothstep(self.level - 0.015, self.level + 0.015, luma(c));
        c = mix(c, [t, t, t], self.threshold);

        // black and white, as a photographer makes it
        if self.bw > 0.0 {
            let w = bw_lens_weights(self.lens);
            let mut g = (c[0] * w[0] + c[1] * w[1] + c[2] * w[2]).clamp(0.0, 1.0);
            let k = 0.05 + self.curve * 12.0;
            let lo = 1.0 / (1.0 + (k * 0.5).exp());
            let hi = 1.0 / (1.0 + (-k * 0.5).exp());
            g = (1.0 / (1.0 + (-k * (g - 0.5)).exp()) - lo) / (hi - lo);
            let (dk, lt) = bw_tone(self.tone, self.ink, self.paper);
            c = mix(c, mix(dk, lt, g), self.bw);
        }

        // duotone: the darks in ink and the lights in paper
        let l = luma(c);
        c = mix(c, mix(self.ink, self.paper, l), self.duotone);

        c
    }
}

// ---------------------------------------------------------------------------
// the finish pass
// ---------------------------------------------------------------------------

/// A negative: dark for light, each colour for its opposite.
pub fn invert(c: [f64; 3], amount: f64) -> [f64; 3] {
    mix(c, [1.0 - c[0], 1.0 - c[1], 1.0 - c[2]], amount)
}

/// Darken the corners, drawing the eye to the middle. `p` is the pixel in
/// output pixels (y down), `res` the frame's size.
pub fn vignette(c: [f64; 3], px: f64, py: f64, res: [f64; 2], amount: f64) -> [f64; 3] {
    let vx = (px / res[0] - 0.5) * (res[0] / res[1]) * 2.0;
    let vy = (py / res[1] - 0.5) * 2.0;
    let m = 1.0 - amount * smoothstep(0.35, 1.35, (vx * vx + vy * vy).sqrt());
    [c[0] * m, c[1] * m, c[2] * m]
}

/// Film grain, a hash of the pixel and the frame, strongest in the mid-tones.
#[allow(clippy::too_many_arguments)]
pub fn grain(
    c: [f64; 3],
    px: f64,
    py: f64,
    res_x: f64,
    frame: u32,
    amount: f64,
    size: f64,
    hold: f64,
) -> [f64; 3] {
    if amount <= 0.0 {
        return c;
    }
    let cell = 1.5 * (1.0 + 3.0 * size);
    let gx = (px * 1080.0 / res_x / cell).floor() as u32;
    let gy = (py * 1080.0 / res_x / cell).floor() as u32;
    let f = frame / (1.0 + (3.0 * hold + 0.5).floor()) as u32;
    let n = hash3(gx, gy, f) + hash3(gx.wrapping_add(7919), gy, f) - 1.0;
    let m = 1.0 - (2.0 * luma(c) - 1.0).abs() * 0.6;
    clamp01([
        c[0] + n * amount * 0.35 * m,
        c[1] + n * amount * 0.35 * m,
        c[2] + n * amount * 0.35 * m,
    ])
}

/// Ink dots on paper: a screen at 45°, each cell's dot as big as the cell is
/// dark. `graded` is the grade pass applied to the source image sampled at
/// another pixel.
#[allow(clippy::too_many_arguments)]
pub fn halftone(
    c: [f64; 3],
    px: f64,
    py: f64,
    res_x: f64,
    amount: f64,
    dots: f64,
    ink: [f64; 3],
    paper: [f64; 3],
    graded: &dyn Fn(f64, f64) -> [f64; 3],
) -> [f64; 3] {
    if amount <= 0.0 {
        return c;
    }
    let s = dots * res_x / 1080.0;
    // R = mat2(0.7071, 0.7071, -0.7071, 0.7071), column-major
    let qx = std::f64::consts::FRAC_1_SQRT_2 * px - std::f64::consts::FRAC_1_SQRT_2 * py;
    let qy = std::f64::consts::FRAC_1_SQRT_2 * px + std::f64::consts::FRAC_1_SQRT_2 * py;
    let cx = (qx / s).floor() + 0.5;
    let cy = (qy / s).floor() + 0.5;
    // transpose(R) * cell
    let tx = std::f64::consts::FRAC_1_SQRT_2 * cx + std::f64::consts::FRAC_1_SQRT_2 * cy;
    let ty = -std::f64::consts::FRAC_1_SQRT_2 * cx + std::f64::consts::FRAC_1_SQRT_2 * cy;
    let dark = 1.0 - luma(graded(tx * s, ty * s));
    let r = s * std::f64::consts::FRAC_1_SQRT_2 * dark.sqrt();
    let dist = ((qx - cx * s).powi(2) + (qy - cy * s).powi(2)).sqrt();
    let m = 1.0 - smoothstep(r - 0.75, r + 0.75, dist);
    mix(c, mix(paper, ink, m), amount)
}

// ---------------------------------------------------------------------------
// the space pass
// ---------------------------------------------------------------------------

/// A gaussian blur over 24 taps on a golden-angle spiral, sampled bilinearly.
pub fn blur_pass(img: &Image, amount: f64, res_x: f64) -> Image {
    let mut out = Image::new(img.w, img.h);
    if amount <= 0.0 {
        return img.clone();
    }
    let r = amount * 48.0 * res_x / 1080.0;
    for y in 0..img.h {
        for x in 0..img.w {
            let (mut acc, mut wsum) = ([0.0, 0.0, 0.0], 0.0);
            for i in 0..24 {
                let f = (i as f64 + 0.5) / 24.0;
                let a = i as f64 * 2.39996;
                let (ox, oy) = (a.cos() * f.sqrt() * r, a.sin() * f.sqrt() * r);
                let w = (-3.0 * f).exp();
                let s = img.sample(x as f64 + ox, y as f64 + oy);
                for (a, &sv) in acc.iter_mut().zip(s.iter()) {
                    *a += sv * w;
                }
                wsum += w;
            }
            for (o, &a) in out.pixels[y * img.w + x].iter_mut().zip(acc.iter()) {
                *o = a / wsum;
            }
        }
    }
    out
}

/// A Sobel on the brightness, wider as blur widens; the lines dark on white.
pub fn edge_pass(img: &Image, amount: f64, blur: f64) -> Image {
    let mut out = img.clone();
    if amount <= 0.0 {
        return out;
    }
    let s = 1.5 + blur * 12.0;
    for y in 0..img.h {
        for x in 0..img.w {
            let l = |dx: f64, dy: f64| luma(img.sample(x as f64 + dx * s, y as f64 + dy * s));
            let tl = l(-1.0, -1.0);
            let tc = l(0.0, -1.0);
            let tr = l(1.0, -1.0);
            let ml = l(-1.0, 0.0);
            let mr = l(1.0, 0.0);
            let bl = l(-1.0, 1.0);
            let bc = l(0.0, 1.0);
            let br = l(1.0, 1.0);
            let gx = tr + 2.0 * mr + br - tl - 2.0 * ml - bl;
            let gy = bl + 2.0 * bc + br - tl - 2.0 * tc - tr;
            let e = smoothstep(0.1, 0.45, (gx * gx + gy * gy).sqrt());
            out.pixels[y * img.w + x] = mix(img.pixels[y * img.w + x], [1.0 - e; 3], amount);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn luma_is_perceptual() {
        assert!((luma([1.0, 1.0, 1.0]) - 1.0).abs() < 1e-12);
        assert!((luma([0.0, 0.0, 0.0])).abs() < 1e-12);
        assert!((luma([1.0, 0.0, 0.0]) - 0.2126).abs() < 1e-12);
    }

    #[test]
    fn grade_default_is_identity() {
        let g = Grade::default();
        for c in [
            [0.0, 0.0, 0.0],
            [0.25, 0.5, 0.75],
            [1.0, 1.0, 1.0],
            [0.8, 0.2, 0.4],
        ] {
            let out = g.apply(c);
            for k in 0..3 {
                assert!((out[k] - c[k]).abs() < 1e-12, "{c:?} -> {out:?}");
            }
        }
    }

    #[test]
    fn exposure_multiplies_by_stops() {
        let g = Grade {
            exposure: 2.2,
            ..Grade::default()
        };
        let out = g.apply([0.5, 0.5, 0.5]);
        // 2.2 stops -> exp2(1) = 2x
        assert!((out[0] - 1.0).abs() < 1e-9, "{out:?}");
    }

    #[test]
    fn contrast_keeps_midpoint_and_pulls_apart() {
        let g = Grade {
            contrast: 2.0,
            ..Grade::default()
        };
        let mid = g.apply([0.5, 0.5, 0.5]);
        assert!((mid[0] - 0.5).abs() < 1e-12);
        let dark = g.apply([0.25, 0.25, 0.25]);
        assert!(dark[0] < 0.25);
        let light = g.apply([0.75, 0.75, 0.75]);
        assert!(light[0] > 0.75);
    }

    #[test]
    fn saturation_zero_is_grey() {
        let g = Grade {
            saturation: 0.0,
            ..Grade::default()
        };
        let out = g.apply([1.0, 0.0, 0.0]);
        let l = luma([1.0, 0.0, 0.0]);
        for o in &out {
            assert!((*o - l).abs() < 1e-12);
        }
    }

    #[test]
    fn hue_rotates_about_the_grey_axis() {
        let g = Grade {
            hue: 180.0,
            ..Grade::default()
        };
        // a pure red rotated 180 degrees turns away from pure red
        let out = g.apply([1.0, 0.0, 0.0]);
        assert!(out[0] < 0.9, "{out:?}");
        // hue 0 is the identity
        let id = Grade::default().apply([0.3, 0.6, 0.9]);
        for k in 0..3 {
            assert!((id[k] - [0.3, 0.6, 0.9][k]).abs() < 1e-12);
        }
    }

    #[test]
    fn temperature_cools_and_warms() {
        let warm = Grade {
            temperature: 1.0,
            ..Grade::default()
        };
        let out = warm.apply([0.5, 0.5, 0.5]);
        assert!(out[0] > out[2]); // warm: more red than blue

        let cool = Grade {
            temperature: -1.0,
            ..Grade::default()
        };
        let out2 = cool.apply([0.5, 0.5, 0.5]);
        assert!(out2[2] > out2[0]); // cool: more blue than red
    }

    #[test]
    fn threshold_binarizes_around_the_level() {
        let g = Grade {
            threshold: 1.0,
            level: 0.5,
            ..Grade::default()
        };
        let dark = g.apply([0.1, 0.1, 0.1]);
        let light = g.apply([0.9, 0.9, 0.9]);
        assert!(dark[0] < 0.1);
        assert!(light[0] > 0.9);
        assert!((dark[0] - light[0]).abs() > 0.8);
    }

    #[test]
    fn bw_makes_a_grey_and_tones() {
        let g = Grade {
            bw: 1.0,
            lens: 0,
            tone: 0,
            ..Grade::default()
        };
        let out = g.apply([1.0, 0.0, 0.0]);
        assert!((out[0] - out[1]).abs() < 1e-12);
        assert!((out[1] - out[2]).abs() < 1e-12);

        let warm = Grade {
            bw: 1.0,
            tone: 1,
            ..Grade::default()
        };
        let outw = warm.apply([0.5, 0.5, 0.5]);
        assert!(outw[0] > outw[2], "warm tone {outw:?}");
    }

    #[test]
    fn duotone_maps_to_ink_and_paper() {
        let g = Grade {
            duotone: 1.0,
            ink: [0.1, 0.1, 0.1],
            paper: [0.9, 0.9, 0.9],
            ..Grade::default()
        };
        let dark = g.apply([0.0, 0.0, 0.0]);
        assert!(dark[0] < 0.2, "{dark:?}");
        let light = g.apply([1.0, 1.0, 1.0]);
        assert!(light[0] > 0.8, "{light:?}");
    }

    #[test]
    fn invert_complements() {
        let out = invert([0.1, 0.2, 0.3], 1.0);
        assert!((out[0] - 0.9).abs() < 1e-12);
        assert!((out[1] - 0.8).abs() < 1e-12);
        assert!((out[2] - 0.7).abs() < 1e-12);
        assert_eq!(invert([0.5, 0.5, 0.5], 0.0), [0.5, 0.5, 0.5]);
    }

    #[test]
    fn vignette_darkens_the_corners() {
        let centre = vignette([1.0, 1.0, 1.0], 50.0, 50.0, [100.0, 100.0], 1.0);
        let corner = vignette([1.0, 1.0, 1.0], 2.0, 2.0, [100.0, 100.0], 1.0);
        assert!(centre[0] > corner[0], "centre {centre:?} corner {corner:?}");
        assert!((centre[0] - 1.0).abs() < 1e-12);
    }

    #[test]
    fn grain_is_deterministic_and_frame_dependent() {
        let a = grain([0.5, 0.5, 0.5], 10.0, 20.0, 1080.0, 7, 1.0, 0.0, 0.0);
        let b = grain([0.5, 0.5, 0.5], 10.0, 20.0, 1080.0, 7, 1.0, 0.0, 0.0);
        let other = grain([0.5, 0.5, 0.5], 10.0, 20.0, 1080.0, 8, 1.0, 0.0, 0.0);
        assert_eq!(a, b);
        assert_ne!(a, other);
        // values stay in 0..1
        for v in a {
            assert!((0.0..=1.0).contains(&v));
        }
        // grain off is the colour itself
        assert_eq!(
            grain([0.5, 0.5, 0.5], 0.0, 0.0, 1080.0, 7, 0.0, 0.0, 0.0),
            [0.5, 0.5, 0.5]
        );
    }

    #[test]
    fn grain_frame_matches_the_picture_clock() {
        assert_eq!(grain_frame(1.0, 30.0), 30);
        assert_eq!(grain_frame(1.0 / 30.0, 30.0), 1);
        assert_eq!(grain_frame(0.0, 24.0), 0);
    }

    #[test]
    fn hash3_is_in_unit_range_and_seeded() {
        for i in 0..100 {
            let h = hash3(i, i + 1, i + 2);
            assert!((0.0..1.0).contains(&h));
        }
        assert_ne!(hash3(1, 2, 3), hash3(1, 2, 4));
    }

    #[test]
    fn blur_leaves_a_constant_image_exact() {
        let mut img = Image::new(8, 8);
        for p in img.pixels.iter_mut() {
            *p = [0.4, 0.5, 0.6];
        }
        let out = blur_pass(&img, 0.7, 1080.0);
        for p in out.pixels {
            assert!((p[0] - 0.4).abs() < 1e-9);
            assert!((p[1] - 0.5).abs() < 1e-9);
            assert!((p[2] - 0.6).abs() < 1e-9);
        }
        // blur off returns the image
        assert_eq!(blur_pass(&img, 0.0, 1080.0), img);
    }

    #[test]
    fn edge_finds_a_vertical_line() {
        let mut img = Image::new(16, 16);
        for y in 0..16 {
            for x in 0..16 {
                img.pixels[y * 16 + x] = if x < 8 {
                    [1.0, 1.0, 1.0]
                } else {
                    [0.0, 0.0, 0.0]
                };
            }
        }
        let out = edge_pass(&img, 1.0, 0.0);
        // at the boundary the Sobel edge is strong (near dark line on white)
        let edge_luma = luma(out.pixels[8 * 16 + 8]);
        let interior_luma = luma(out.pixels[8 * 16 + 4]);
        assert!(
            edge_luma < interior_luma,
            "edge {edge_luma} interior {interior_luma}"
        );
    }

    #[test]
    fn halftone_puts_ink_dots_on_paper() {
        let mut img = Image::new(32, 32);
        for y in 0..32 {
            for x in 0..32 {
                img.pixels[y * 32 + x] = if (x + y) % 8 < 4 {
                    [1.0, 1.0, 1.0]
                } else {
                    [0.0, 0.0, 0.0]
                };
            }
        }
        let grade = Grade {
            duotone: 1.0,
            ink: [0.0, 0.0, 0.0],
            paper: [1.0, 1.0, 1.0],
            ..Grade::default()
        };
        let graded = |x: f64, y: f64| grade.apply(img.sample(x, y));
        let mut any_dark = false;
        let mut any_light = false;
        for y in 0..32 {
            for x in 0..32 {
                let out = halftone(
                    img.pixels[y * 32 + x],
                    x as f64,
                    y as f64,
                    1080.0,
                    1.0,
                    10.0,
                    [0.0, 0.0, 0.0],
                    [1.0, 1.0, 1.0],
                    &graded,
                );
                any_dark |= out[0] < 0.1;
                any_light |= out[0] > 0.9;
            }
        }
        assert!(any_dark && any_light);
    }
}
