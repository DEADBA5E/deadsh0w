//! field — what the liquid types share, ported to Rust from
//! `sync-the-cuts/public/kit/field.js`: a 2D grid of one to four channels
//! stepped on a fixed clock (the CPU step here), the Laplacian, diffusion,
//! advection, the pressure projection, the stamps that put the track into the
//! field, and the palette (sheen) that turns a field's values into colours.
//!
//! The grid is a planar `Vec<f64>`: channel `c` lives at
//! `data[c*w*h .. (c+1)*w*h)`, cell (x, y) at `y*w + x`. Edges are periodic
//! (wrap) or walled (zero-flux: an outside neighbour clamps to the edge).
//! Every function is pure in its inputs and deterministic, and nothing here
//! draws a random number.

use std::f64::consts::PI;

/// How a field's edges behave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wrap {
    /// Outside neighbours wrap around (a torus).
    Periodic,
    /// Outside neighbours clamp to the edge (zero-flux walls).
    Wall,
}

/// A 2D grid of `n` channels, planar `f64`.
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    pub w: usize,
    pub h: usize,
    pub n: usize,
    pub wrap: Wrap,
    pub data: Vec<f64>,
}

impl Field {
    pub fn new(w: usize, h: usize, channels: usize, wrap: Wrap) -> Self {
        Field {
            w,
            h,
            n: channels,
            wrap,
            data: vec![0.0; w * h * channels],
        }
    }

    /// Channel `ch` as a slice (read-only).
    pub fn plane(&self, ch: usize) -> &[f64] {
        &self.data[ch * self.w * self.h..(ch + 1) * self.w * self.h]
    }

    /// Channel `ch` as a mutable slice.
    pub fn plane_mut(&mut self, ch: usize) -> &mut [f64] {
        let start = ch * self.w * self.h;
        let end = start + self.w * self.h;
        &mut self.data[start..end]
    }

    /// The value of channel `ch` at (x, y), with the field's wrap applied.
    pub fn at(&self, ch: usize, x: i64, y: i64) -> f64 {
        let (w, h) = (self.w as i64, self.h as i64);
        let (mut x, mut y) = (x, y);
        if self.wrap == Wrap::Periodic {
            x = (x % w + w) % w;
            y = (y % h + h) % h;
        } else {
            x = x.clamp(0, w - 1);
            y = y.clamp(0, h - 1);
        }
        self.data[ch * self.w * self.h + (y as usize) * self.w + (x as usize)]
    }
}

// ---------------------------------------------------------------------------
// the laplacian, gradient, diffusion and advection
// ---------------------------------------------------------------------------

/// The Laplacian stencil: `ortho` the orthogonal weight, `diag` the diagonal
/// weight, `center` the centre (defaults to `-(4·ortho + 4·diag)` so every
/// stencil is conservative). The default is the consistent 5-point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LapOpts {
    pub ortho: f64,
    pub diag: f64,
    pub center: Option<f64>,
}

impl Default for LapOpts {
    fn default() -> Self {
        LapOpts {
            ortho: 1.0,
            diag: 0.0,
            center: None,
        }
    }
}

/// The discrete Laplacian of channel `ch` (cell units), written to `out`.
pub fn lap(f: &Field, ch: usize, out: &mut [f64], opts: LapOpts) {
    let (w, h) = (f.w, f.h);
    let p = ch * w * h;
    let periodic = f.wrap == Wrap::Periodic;
    let cc = opts.center.unwrap_or(-(4.0 * opts.ortho + 4.0 * opts.diag));
    for y in 0..h {
        let ym = if y == 0 {
            if periodic {
                h - 1
            } else {
                0
            }
        } else {
            y - 1
        };
        let yp = if y == h - 1 {
            if periodic {
                0
            } else {
                h - 1
            }
        } else {
            y + 1
        };
        let r0 = p + y * w;
        let rm = p + ym * w;
        let rp = p + yp * w;
        for x in 0..w {
            let xm = if x == 0 {
                if periodic {
                    w - 1
                } else {
                    0
                }
            } else {
                x - 1
            };
            let xp = if x == w - 1 {
                if periodic {
                    0
                } else {
                    w - 1
                }
            } else {
                x + 1
            };
            let c = f.data[r0 + x];
            let mut s =
                opts.ortho * (f.data[rm + x] + f.data[rp + x] + f.data[r0 + xm] + f.data[r0 + xp]);
            if opts.diag != 0.0 {
                s += opts.diag
                    * (f.data[rm + xm] + f.data[rm + xp] + f.data[rp + xm] + f.data[rp + xp]);
            }
            out[y * w + x] = s + cc * c;
        }
    }
}

/// The central difference of channel `ch`, `[dx, dy]` interleaved (cell units).
pub fn gradient(f: &Field, ch: usize, out: &mut [f64]) {
    let (w, h) = (f.w, f.h);
    let p = ch * w * h;
    let periodic = f.wrap == Wrap::Periodic;
    for y in 0..h {
        let ym = if y == 0 {
            if periodic {
                h - 1
            } else {
                0
            }
        } else {
            y - 1
        };
        let yp = if y == h - 1 {
            if periodic {
                0
            } else {
                h - 1
            }
        } else {
            y + 1
        };
        let r0 = p + y * w;
        let rm = p + ym * w;
        let rp = p + yp * w;
        for x in 0..w {
            let xm = if x == 0 {
                if periodic {
                    w - 1
                } else {
                    0
                }
            } else {
                x - 1
            };
            let xp = if x == w - 1 {
                if periodic {
                    0
                } else {
                    w - 1
                }
            } else {
                x + 1
            };
            let o = (y * w + x) * 2;
            out[o] = (f.data[r0 + xp] - f.data[r0 + xm]) * 0.5;
            out[o + 1] = (f.data[rp + x] - f.data[rm + x]) * 0.5;
        }
    }
}

/// One explicit diffusion step in place, `c += D·dt·lap(c)` on the consistent
/// 5-point stencil. Stable for D·dt ≤ 1/4; conservative on a periodic field.
pub fn diffuse(f: &mut Field, ch: usize, d: f64, dt: f64) {
    let n = f.w * f.h;
    let mut lp = vec![0.0; n];
    lap(f, ch, &mut lp, LapOpts::default());
    let k = d * dt;
    let p = ch * f.w * f.h;
    for (cell, l) in f.data[p..p + n].iter_mut().zip(lp.iter()) {
        *cell += k * l;
    }
}

/// A velocity: a uniform scalar, or a per-cell plane.
#[derive(Clone, Copy)]
pub enum Velocity<'a> {
    Uniform(f64),
    Plane(&'a [f64]),
}

/// A semi-Lagrangian advection step for channel `ch`: each cell back-traces
/// `x - v·dt` and samples bilinearly. Unconditionally stable. Returns the
/// advected plane.
pub fn advect(f: &Field, ch: usize, vx: Velocity, vy: Velocity, dt: f64) -> Vec<f64> {
    let (w, h) = (f.w, f.h);
    let periodic = f.wrap == Wrap::Periodic;
    let mut out = vec![0.0; w * h];
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let u = match vx {
                Velocity::Uniform(u) => u,
                Velocity::Plane(p) => p[i],
            };
            let v = match vy {
                Velocity::Uniform(v) => v,
                Velocity::Plane(p) => p[i],
            };
            let (mut sx, mut sy) = (x as f64 - u * dt, y as f64 - v * dt);
            if periodic {
                sx = sx.rem_euclid(w as f64);
                sy = sy.rem_euclid(h as f64);
            } else {
                sx = sx.clamp(0.0, w as f64 - 1.0);
                sy = sy.clamp(0.0, h as f64 - 1.0);
            }
            let x0 = sx.floor() as i64;
            let y0 = sy.floor() as i64;
            let fx = sx - x0 as f64;
            let fy = sy - y0 as f64;
            let x1 = if x0 == w as i64 - 1 {
                if periodic {
                    0
                } else {
                    x0
                }
            } else {
                x0 + 1
            };
            let y1 = if y0 == h as i64 - 1 {
                if periodic {
                    0
                } else {
                    y0
                }
            } else {
                y0 + 1
            };
            let a = f.at(ch, x0, y0);
            let b = f.at(ch, x1, y0);
            let c = f.at(ch, x0, y1);
            let d = f.at(ch, x1, y1);
            out[i] = a + (b - a) * fx + (c - a) * fy + (a - b - c + d) * fx * fy;
        }
    }
    out
}

/// Semi-Lagrangian advection of every channel at once, by the velocity planes
/// `vx`, `vy` (one back-trace per cell). Returns the new field data.
pub fn advect_all(f: &Field, vx: &[f64], vy: &[f64], dt: f64) -> Vec<f64> {
    let (w, h, n) = (f.w, f.h, f.n);
    let periodic = f.wrap == Wrap::Periodic;
    let mut out = vec![0.0; w * h * n];
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let u = vx[i];
            let v = vy[i];
            let (mut sx, mut sy) = (x as f64 - u * dt, y as f64 - v * dt);
            if periodic {
                sx = sx.rem_euclid(w as f64);
                sy = sy.rem_euclid(h as f64);
            } else {
                sx = sx.clamp(0.0, w as f64 - 1.0);
                sy = sy.clamp(0.0, h as f64 - 1.0);
            }
            let x0 = sx.floor() as i64;
            let y0 = sy.floor() as i64;
            let fx = sx - x0 as f64;
            let fy = sy - y0 as f64;
            let x1 = if x0 == w as i64 - 1 {
                if periodic {
                    0
                } else {
                    x0
                }
            } else {
                x0 + 1
            };
            let y1 = if y0 == h as i64 - 1 {
                if periodic {
                    0
                } else {
                    y0
                }
            } else {
                y0 + 1
            };
            let a = (y0 as usize) * w + (x0 as usize);
            let b = (y0 as usize) * w + (x1 as usize);
            let c = (y1 as usize) * w + (x0 as usize);
            let d = (y1 as usize) * w + (x1 as usize);
            for ch in 0..n {
                let p = ch * w * h;
                let (av, bv, cv, dv) = (f.data[p + a], f.data[p + b], f.data[p + c], f.data[p + d]);
                out[p + i] = av + (bv - av) * fx + (cv - av) * fy + (av - bv - cv + dv) * fx * fy;
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// the fixed-rate stepper
// ---------------------------------------------------------------------------

/// The stateful core a liquid type exports: `advance(st, t, dt)` is the
/// equation, run `substeps` times a step (each `h = dt/substeps`), so the state
/// at t is one thing however the steps were reached (a seek equals playing).
pub struct Stepper<S, F>
where
    F: FnMut(&mut S, f64, f64),
{
    pub rate: f64,
    pub substeps: usize,
    pub advance: F,
    _marker: std::marker::PhantomData<fn(&mut S)>,
}

impl<S, F> Stepper<S, F>
where
    F: FnMut(&mut S, f64, f64),
{
    pub fn new(rate: f64, substeps: usize, advance: F) -> Self {
        Stepper {
            rate,
            substeps: substeps.max(1),
            advance,
            _marker: std::marker::PhantomData,
        }
    }

    /// Advance `st` by `dt`, in `substeps` equal sub-steps.
    pub fn step(&mut self, st: &mut S, t: f64, dt: f64) {
        let h = dt / self.substeps as f64;
        for s in 1..=self.substeps {
            (self.advance)(st, t - dt + s as f64 * h, h);
        }
    }
}

// ---------------------------------------------------------------------------
// the stamps: the track into the field
// ---------------------------------------------------------------------------

/// A gaussian drop of `amount` of channel `ch` at (x, y) in cell units, radius
/// `r` cells (it reaches 3r, then cuts).
pub fn kick(f: &mut Field, ch: usize, x: f64, y: f64, r: f64, amount: f64) {
    let (w, h) = (f.w, f.h);
    let p = ch * w * h;
    let periodic = f.wrap == Wrap::Periodic;
    let dwrap = |d: f64, n: f64| {
        let d = d.rem_euclid(n);
        if d > n / 2.0 {
            d - n
        } else {
            d
        }
    };
    let rr = r * r;
    let span = (3.0 * r).ceil() as i64;
    let (y0, y1) = if periodic {
        (0, h as i64)
    } else {
        (
            0.max((y - span as f64).floor() as i64),
            (h as i64).min((y + span as f64).ceil() as i64 + 1),
        )
    };
    let (x0, x1) = if periodic {
        (0, w as i64)
    } else {
        (
            0.max((x - span as f64).floor() as i64),
            (w as i64).min((x + span as f64).ceil() as i64 + 1),
        )
    };
    for j in y0..y1 {
        let dy = if periodic {
            dwrap(j as f64 - y, h as f64)
        } else {
            j as f64 - y
        };
        let row = p + j as usize * w;
        for i in x0..x1 {
            let dx = if periodic {
                dwrap(i as f64 - x, w as f64)
            } else {
                i as f64 - x
            };
            let d2 = dx * dx + dy * dy;
            if d2 < 9.0 * rr {
                f.data[row + i as usize] += amount * (-d2 / rr).exp();
            }
        }
    }
}

/// Which half `wipe` clears.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Half {
    Left,
    Right,
    Top,
    Bottom,
}

/// Zero channel `ch` on one half of the field.
pub fn wipe(f: &mut Field, ch: usize, half: Half) {
    let (w, h) = (f.w, f.h);
    let p = ch * w * h;
    for y in 0..h {
        for x in 0..w {
            let hit = match half {
                Half::Left => (x as f64) < w as f64 / 2.0,
                Half::Right => (x as f64) >= w as f64 / 2.0,
                Half::Top => (y as f64) < h as f64 / 2.0,
                Half::Bottom => (y as f64) >= h as f64 / 2.0,
            };
            if hit {
                f.data[p + y * w + x] = 0.0;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// the palette: field value to theme colours, lit from the gradient
// ---------------------------------------------------------------------------

/// The theme's three colours: background, foreground, and head.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    pub bg: [u8; 3],
    pub fg: [u8; 3],
    pub head: [u8; 3],
}

fn pack(c: [f64; 3]) -> u32 {
    let b = c[2].round().clamp(0.0, 255.0) as u32;
    let g = c[1].round().clamp(0.0, 255.0) as u32;
    let r = c[0].round().clamp(0.0, 255.0) as u32;
    (0xff << 24) | (b << 16) | (g << 8) | r
}

/// The 256 colour ramp the sheen runs a field value through, packed RGBA:
/// depth `d = 1 − e^(−contrast·v)`, then bg → fg over the low half and
/// fg → head over the high half.
pub fn depth_lut(theme: &Theme, contrast: f64) -> [u32; 256] {
    let mix = |a: [u8; 3], b: [u8; 3], k: f64| -> [f64; 3] {
        [
            a[0] as f64 + (b[0] as f64 - a[0] as f64) * k,
            a[1] as f64 + (b[1] as f64 - a[1] as f64) * k,
            a[2] as f64 + (b[2] as f64 - a[2] as f64) * k,
        ]
    };
    let mut out = [0_u32; 256];
    for (i, o) in out.iter_mut().enumerate() {
        let d = 1.0 - (-contrast * (i as f64 + 0.5) / 255.0).exp();
        let c = if d < 0.5 {
            mix(theme.bg, theme.fg, d / 0.5)
        } else {
            mix(theme.fg, theme.head, (d - 0.5) / 0.5)
        };
        *o = pack(c);
    }
    out
}

/// The palette's options.
#[derive(Debug, Clone, Copy)]
pub struct SheenOpts {
    pub contrast: f64,
    pub height: f64,
    pub light: [f64; 3],
    pub ambient: f64,
    pub spec: f64,
    pub shine: f64,
}

impl Default for SheenOpts {
    fn default() -> Self {
        SheenOpts {
            contrast: 1.5,
            height: 2.5,
            light: [0.55, -0.75, 0.42],
            ambient: 0.52,
            spec: 0.35,
            shine: 24.0,
        }
    }
}

/// The palette with soft lighting: a surface normal
/// `n = normalize(−height·g, 1)`, a diffuse light, a wet highlight.
pub struct Sheen {
    lut: [u32; 256],
    lx: f64,
    ly: f64,
    lz: f64,
    height: f64,
    ambient: f64,
    spec: f64,
    shine: f64,
}

impl Sheen {
    pub fn new(theme: &Theme, opts: SheenOpts) -> Self {
        let l = (opts.light[0] * opts.light[0]
            + opts.light[1] * opts.light[1]
            + opts.light[2] * opts.light[2])
            .sqrt();
        let l = if l == 0.0 { 1.0 } else { l };
        Sheen {
            lut: depth_lut(theme, opts.contrast),
            lx: opts.light[0] / l,
            ly: opts.light[1] / l,
            lz: opts.light[2] / l,
            height: opts.height,
            ambient: opts.ambient,
            spec: opts.spec,
            shine: opts.shine,
        }
    }

    /// The packed colour of a cell whose value is `v` (0..1) and whose gradient
    /// is (gx, gy).
    pub fn light(&self, v: f64, gx: f64, gy: f64) -> u32 {
        let vi = if v <= 0.0 {
            0
        } else if v >= 1.0 {
            255
        } else {
            (v * 255.0) as usize
        };
        let base = self.lut[vi];
        let nx = -self.height * gx;
        let ny = -self.height * gy;
        let nn = (nx * nx + ny * ny + 1.0).sqrt();
        let diff = ((nx * self.lx + ny * self.ly + self.lz) / nn).max(0.0);
        let b = self.ambient + (1.0 - self.ambient) * diff;
        let mut r = ((base >> 16) & 255) as f64 * b;
        let mut g = ((base >> 8) & 255) as f64 * b;
        let mut bl = (base & 255) as f64 * b;
        if self.spec > 0.0 {
            let s = diff.powf(self.shine) * self.spec * 255.0;
            r += s;
            g += s;
            bl += s;
        }
        (0xff << 24)
            | ((bl.min(255.0) as u32) << 16)
            | ((g.min(255.0) as u32) << 8)
            | (r.min(255.0) as u32)
    }
}

/// The whole channel's sheen into a packed RGBA buffer of w·h cells. The
/// gradient is taken on the fly (central difference).
pub fn paint_liquid(out: &mut [u32], f: &Field, ch: usize, theme: &Theme, opts: SheenOpts) {
    let (w, h) = (f.w, f.h);
    let p = ch * w * h;
    let periodic = f.wrap == Wrap::Periodic;
    let s = Sheen::new(theme, opts);
    for y in 0..h {
        let ym = if y == 0 {
            if periodic {
                h - 1
            } else {
                0
            }
        } else {
            y - 1
        };
        let yp = if y == h - 1 {
            if periodic {
                0
            } else {
                h - 1
            }
        } else {
            y + 1
        };
        let r0 = p + y * w;
        let rm = p + ym * w;
        let rp = p + yp * w;
        for x in 0..w {
            let xm = if x == 0 {
                if periodic {
                    w - 1
                } else {
                    0
                }
            } else {
                x - 1
            };
            let xp = if x == w - 1 {
                if periodic {
                    0
                } else {
                    w - 1
                }
            } else {
                x + 1
            };
            let i = y * w + x;
            let gx = (f.data[r0 + xp] - f.data[r0 + xm]) * 0.5;
            let gy = (f.data[rp + x] - f.data[rm + x]) * 0.5;
            out[i] = s.light(f.data[r0 + x], gx, gy);
        }
    }
}

// ---------------------------------------------------------------------------
// the pressure projection: make a velocity field divergence-free
// ---------------------------------------------------------------------------

/// The backward-difference divergence of a velocity field: `vx(x,y) −
/// vx(x−1,y) + vy(x,y) − vy(x,y−1)`.
pub fn divergence(f: &Field, vx: Velocity, vy: Velocity, out: &mut [f64]) {
    let (w, h) = (f.w, f.h);
    let periodic = f.wrap == Wrap::Periodic;
    for y in 0..h {
        let ym = if y == 0 {
            if periodic {
                h - 1
            } else {
                0
            }
        } else {
            y - 1
        };
        let r0 = y * w;
        let rm = ym * w;
        for x in 0..w {
            let xm = if x == 0 {
                if periodic {
                    w - 1
                } else {
                    0
                }
            } else {
                x - 1
            };
            let i = r0 + x;
            let u = match vx {
                Velocity::Uniform(u) => u,
                Velocity::Plane(p) => p[i],
            };
            let ul = match vx {
                Velocity::Uniform(u) => u,
                Velocity::Plane(p) => p[r0 + xm],
            };
            let v = match vy {
                Velocity::Uniform(v) => v,
                Velocity::Plane(p) => p[i],
            };
            let vd = match vy {
                Velocity::Uniform(v) => v,
                Velocity::Plane(p) => p[rm + x],
            };
            out[i] = (u - ul) + (v - vd);
        }
    }
}

/// The forward-difference gradient of `p`, subtracted from the velocity planes
/// in place: `vx −= p(x+1) − p(x)`, `vy −= p(y+1) − p(y)`.
pub fn subtract_gradient(f: &Field, vx: &mut [f64], vy: &mut [f64], p: &[f64]) {
    let (w, h) = (f.w, f.h);
    let periodic = f.wrap == Wrap::Periodic;
    for y in 0..h {
        let yp = if y == h - 1 {
            if periodic {
                0
            } else {
                h - 1
            }
        } else {
            y + 1
        };
        let r0 = y * w;
        let rp = yp * w;
        for x in 0..w {
            let xp = if x == w - 1 {
                if periodic {
                    0
                } else {
                    w - 1
                }
            } else {
                x + 1
            };
            let i = r0 + x;
            vx[i] -= p[r0 + xp] - p[i];
            vy[i] -= p[rp + x] - p[i];
        }
    }
}

/// An in-place radix-2 Cooley–Tukey FFT (n a power of two), forward with the
/// e^(−i·2π/n) convention, inverse dividing by n.
fn fft1d(re: &mut [f64], im: &mut [f64], n: usize, inverse: bool) {
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = if inverse { 2.0 } else { -2.0 } * PI / len as f64;
        let (wr, wi) = (ang.cos(), ang.sin());
        let half = len >> 1;
        let mut i = 0;
        while i < n {
            let (mut cr, mut ci) = (1.0, 0.0);
            for k in 0..half {
                let a = i + k;
                let b = i + k + half;
                let tr = re[b] * cr - im[b] * ci;
                let ti = re[b] * ci + im[b] * cr;
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
                let ncr = cr * wr - ci * wi;
                let nci = cr * wi + ci * wr;
                cr = ncr;
                ci = nci;
            }
            i += len;
        }
        len <<= 1;
    }
    if inverse {
        for (r, i) in re.iter_mut().zip(im.iter_mut()) {
            *r /= n as f64;
            *i /= n as f64;
        }
    }
}

/// A separable 2D FFT on a w×w complex array (w a power of two): each row,
/// then each column.
pub fn fft2d(re: &mut [f64], im: &mut [f64], w: usize, inverse: bool) {
    for y in 0..w {
        fft1d(
            &mut re[y * w..(y + 1) * w],
            &mut im[y * w..(y + 1) * w],
            w,
            inverse,
        );
    }
    let mut cr = vec![0.0; w];
    let mut ci = vec![0.0; w];
    for x in 0..w {
        for y in 0..w {
            cr[y] = re[y * w + x];
            ci[y] = im[y * w + x];
        }
        fft1d(&mut cr, &mut ci, w, inverse);
        for y in 0..w {
            re[y * w + x] = cr[y];
            im[y * w + x] = ci[y];
        }
    }
}

/// The compact 5-point Poisson equation `lap(p) = rhs` on a w×w periodic grid,
/// solved exactly in the Fourier basis. Returns `p` (mean zero).
pub fn poisson(rhs: &[f64], w: usize) -> Vec<f64> {
    let n = w * w;
    let mut re = rhs.to_vec();
    let mut im = vec![0.0; n];
    fft2d(&mut re, &mut im, w, false);
    for ky in 0..w {
        let cy = 2.0 * (2.0 * PI * ky as f64 / w as f64).cos();
        for kx in 0..w {
            let i = ky * w + kx;
            if kx == 0 && ky == 0 {
                re[i] = 0.0;
                im[i] = 0.0;
                continue;
            }
            let lam = 2.0 * (2.0 * PI * kx as f64 / w as f64).cos() + cy - 4.0;
            re[i] /= lam;
            im[i] /= lam;
        }
    }
    fft2d(&mut re, &mut im, w, true);
    re
}

/// Make a velocity field divergence-free by the pressure projection:
/// `div = divergence`, `lap(p) = div` solved exactly by `poisson`, then the
/// forward gradient subtracted.
pub fn project(f: &Field, vx: &mut [f64], vy: &mut [f64]) {
    let n = f.w * f.h;
    let mut div = vec![0.0; n];
    divergence(f, Velocity::Plane(vx), Velocity::Plane(vy), &mut div);
    let p = poisson(&div, f.w);
    subtract_gradient(f, vx, vy, &p);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn field_planes_and_wrap() {
        let mut f = Field::new(3, 2, 2, Wrap::Periodic);
        assert_eq!(f.data.len(), 3 * 2 * 2);
        f.plane_mut(1)[0] = 7.0;
        assert_eq!(f.plane(1)[0], 7.0);
        assert_eq!(f.plane(0)[0], 0.0);

        let mut w = Field::new(3, 3, 1, Wrap::Wall);
        w.data[0] = 1.0;
        w.data[8] = 9.0;
        assert_eq!(w.at(0, -1, 0), 1.0); // wall clamps
        assert_eq!(w.at(0, 9, 9), 9.0);

        let mut p = Field::new(3, 3, 1, Wrap::Periodic);
        p.data[8] = 5.0;
        assert_eq!(p.at(0, -1, -1), 5.0); // wraps
        assert_eq!(p.at(0, 3, 3), p.data[0]);
    }

    #[test]
    fn lap_is_conservative_on_a_periodic_field() {
        let w = 16;
        let mut f = Field::new(w, w, 1, Wrap::Periodic);
        for (i, v) in f.data.iter_mut().enumerate() {
            *v = (i as f64 * 0.37).sin() + (i as f64 * 0.13).cos();
        }
        let mut lp = vec![0.0; w * w];
        lap(&f, 0, &mut lp, LapOpts::default());
        let total: f64 = lp.iter().sum();
        assert!(total.abs() < 1e-9, "total {total}");
    }

    #[test]
    fn diffusion_decays_a_sine_mode_as_stated() {
        let w = 128;
        let mut f = Field::new(w, 1, 1, Wrap::Periodic);
        let m = 1;
        let k = 2.0 * PI * m as f64 / w as f64;
        for (x, slot) in f.data.iter_mut().enumerate() {
            *slot = (k * x as f64).sin();
        }
        let d_dt = 0.01;
        let before = f.data[w / 4];
        diffuse(&mut f, 0, 1.0, d_dt);
        let after = f.data[w / 4];
        let ratio = after / before;
        let want = (-d_dt * k * k).exp();
        assert!(
            (ratio - want).abs() / want.abs() < 0.01,
            "ratio {ratio} want {want}"
        );
    }

    #[test]
    fn gradient_is_central_difference() {
        let w = 4;
        let mut f = Field::new(w, 1, 1, Wrap::Wall);
        for (x, slot) in f.data.iter_mut().enumerate() {
            *slot = x as f64;
        }
        let mut g = vec![0.0; w * 2];
        gradient(&f, 0, &mut g);
        // interior: dx = (x+1 - (x-1))/2 = 1
        assert!((g[2] - 1.0).abs() < 1e-12);
        assert!((g[2 * 2] - 1.0).abs() < 1e-12);
        // walls clamp: at x=0, dx = (1 - 0)/2 = 0.5
        assert!((g[0] - 0.5).abs() < 1e-12);
    }

    #[test]
    fn advect_keeps_a_constant_field_exact() {
        let w = 8;
        let mut f = Field::new(w, w, 1, Wrap::Periodic);
        for v in f.data.iter_mut() {
            *v = 3.0;
        }
        let out = advect(&f, 0, Velocity::Uniform(2.0), Velocity::Uniform(-1.0), 0.3);
        assert!(out.iter().all(|&v| (v - 3.0).abs() < 1e-12));
    }

    #[test]
    fn advect_moves_a_linear_field_exactly() {
        let w = 16;
        let mut f = Field::new(w, 1, 1, Wrap::Wall);
        for (x, slot) in f.data.iter_mut().enumerate() {
            *slot = x as f64;
        }
        let out = advect(&f, 0, Velocity::Uniform(1.0), Velocity::Uniform(0.0), 0.5);
        assert!((out[10] - 9.5).abs() < 1e-12);
        assert!((out[5] - 4.5).abs() < 1e-12);
        assert!((out[0]).abs() < 1e-12); // clamped at the wall
    }

    #[test]
    fn advect_all_shares_one_backtrace() {
        let w = 8;
        let mut f = Field::new(w, w, 2, Wrap::Periodic);
        for i in 0..w * w {
            f.data[i] = i as f64;
            f.data[w * w + i] = 2.0 * i as f64;
        }
        let vx = vec![1.0; w * w];
        let vy = vec![0.0; w * w];
        let out = advect_all(&f, &vx, &vy, 0.5);
        let one = advect(&f, 0, Velocity::Plane(&vx), Velocity::Plane(&vy), 0.5);
        let two = advect(&f, 1, Velocity::Plane(&vx), Velocity::Plane(&vy), 0.5);
        assert_eq!(&out[0..w * w], &one[..]);
        assert_eq!(&out[w * w..], &two[..]);
    }

    #[test]
    fn stepper_substeps_are_equivalent_to_one_step() {
        let advance = |st: &mut f64, _t: f64, dt: f64| *st += dt;
        let mut one = Stepper::new(60.0, 1, advance);
        let mut four = Stepper::new(60.0, 4, advance);
        let mut a = 0.0;
        let mut b = 0.0;
        one.step(&mut a, 0.0, 0.6);
        four.step(&mut b, 0.0, 0.6);
        assert!((a - b).abs() < 1e-15);
        assert!((a - 0.6).abs() < 1e-15);
        // a seek equals playing
        let mut c = 0.0;
        four.step(&mut c, 0.0, 0.3);
        four.step(&mut c, 0.3, 0.3);
        assert!((c - a).abs() < 1e-15);
    }

    #[test]
    fn kick_drops_a_gaussian_at_the_centre() {
        let mut f = Field::new(32, 32, 1, Wrap::Wall);
        kick(&mut f, 0, 16.0, 16.0, 4.0, 1.0);
        assert!((f.at(0, 16, 16) - 1.0).abs() < 1e-12);
        assert!(f.at(0, 0, 0) < 1e-6); // far away is untouched
    }

    #[test]
    fn wipe_clears_one_half() {
        let w = 8;
        let mut f = Field::new(w, 1, 1, Wrap::Periodic);
        for v in f.data.iter_mut() {
            *v = 1.0;
        }
        wipe(&mut f, 0, Half::Left);
        for (x, &v) in f.data.iter().enumerate() {
            if x < w / 2 {
                assert_eq!(v, 0.0);
            } else {
                assert_eq!(v, 1.0);
            }
        }
    }

    #[test]
    fn depth_lut_ramps_brighter() {
        let theme = Theme {
            bg: [0, 0, 0],
            fg: [128, 128, 128],
            head: [255, 255, 255],
        };
        let lut = depth_lut(&theme, 1.5);
        let sum = |u: u32| ((u >> 16) & 255) + ((u >> 8) & 255) + (u & 255);
        assert!(sum(lut[255]) > sum(lut[0]));
        assert!((lut[0] & 0xff) < 8); // bg is black, the red channel stays dark
        assert!((lut[255] & 0xff00_0000) == 0xff00_0000);
    }

    #[test]
    fn sheen_is_deterministic_and_opaque() {
        let theme = Theme {
            bg: [11, 11, 11],
            fg: [200, 200, 200],
            head: [255, 255, 255],
        };
        let s = Sheen::new(&theme, SheenOpts::default());
        let a = s.light(0.5, 0.1, -0.1);
        let b = s.light(0.5, 0.1, -0.1);
        assert_eq!(a, b);
        assert_eq!(a >> 24, 0xff);
        // paint_liquid fills every cell with an opaque packed colour
        let mut f = Field::new(4, 4, 1, Wrap::Periodic);
        for v in f.data.iter_mut() {
            *v = 0.5;
        }
        let mut out = vec![0_u32; 16];
        paint_liquid(&mut out, &f, 0, &theme, SheenOpts::default());
        assert!(out.iter().all(|&c| c >> 24 == 0xff));
    }

    #[test]
    fn fft_round_trips() {
        let w = 16;
        let n = w * w;
        let mut re: Vec<f64> = (0..n).map(|i| (i as f64 * 0.31).sin()).collect();
        let mut im = vec![0.0; n];
        let orig = re.clone();
        fft2d(&mut re, &mut im, w, false);
        fft2d(&mut re, &mut im, w, true);
        for (a, b) in re.iter().zip(orig.iter()) {
            assert!((a - b).abs() < 1e-9);
        }
    }

    #[test]
    fn projection_leaves_a_velocity_divergence_free() {
        let w = 32;
        let f = Field::new(w, w, 1, Wrap::Periodic);
        let n = w * w;
        let mut vx: Vec<f64> = (0..n).map(|i| ((i as f64) * 0.7).sin()).collect();
        let mut vy: Vec<f64> = (0..n).map(|i| ((i as f64) * 0.9 + 1.0).cos()).collect();
        project(&f, &mut vx, &mut vy);
        let mut div = vec![0.0; n];
        divergence(&f, Velocity::Plane(&vx), Velocity::Plane(&vy), &mut div);
        let worst = div.iter().fold(0.0_f64, |m, &d| m.max(d.abs()));
        assert!(worst < 1e-9, "worst divergence {worst}");
    }
}
