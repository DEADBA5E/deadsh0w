//! hyper — the mathematics the higher-dimensional types share, ported to Rust
//! from `sync-the-cuts/public/kit/hyper.js`.
//!
//! One pure, dependency-free module: vectors, matrices, rotation in n
//! dimensions, projection to 3 and 2, quaternions, the track's bands onto
//! rotation planes, and the depth-sorted scene (`scene`, `plan`, and a CPU
//! rasterizer that draws it into a [`Frame`]). Nothing here reads a clock or
//! draws a random number: every answer is a pure function of its inputs, so the
//! same inputs always give the same bytes.
//!
//! Vectors are `&[f64]`; a square matrix is a flat, row-major `Vec<f64>` (n × n);
//! a projection matrix is k × n, its rows the vectors projected onto.

use crate::Frame;

// ---------------------------------------------------------------------------
// vectors
// ---------------------------------------------------------------------------

/// The dot product of two equal-length vectors.
pub fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b.iter()).map(|(x, y)| x * y).sum()
}

/// The length (norm) of a vector.
pub fn norm(a: &[f64]) -> f64 {
    dot(a, a).sqrt()
}

/// `a` scaled by `k`.
pub fn scale(a: &[f64], k: f64) -> Vec<f64> {
    a.iter().map(|x| x * k).collect()
}

/// `a + b`.
pub fn add(a: &[f64], b: &[f64]) -> Vec<f64> {
    a.iter().zip(b.iter()).map(|(x, y)| x + y).collect()
}

/// `a - b`.
pub fn sub(a: &[f64], b: &[f64]) -> Vec<f64> {
    a.iter().zip(b.iter()).map(|(x, y)| x - y).collect()
}

/// `a` over its length (the zero vector stays zero).
pub fn unit(a: &[f64]) -> Vec<f64> {
    let n = norm(a);
    scale(a, if n > 0.0 { 1.0 / n } else { 0.0 })
}

// ---------------------------------------------------------------------------
// matrices: flat, row-major. A square one is n × n; a projection is k × n.
// ---------------------------------------------------------------------------

/// The dimension of a square matrix (the square root of its length, rounded).
pub fn dim(m: &[f64]) -> usize {
    (m.len() as f64).sqrt().round() as usize
}

/// The n × n identity matrix.
pub fn identity(n: usize) -> Vec<f64> {
    let mut m = vec![0.0; n * n];
    for i in 0..n {
        m[i * n + i] = 1.0;
    }
    m
}

/// A list of vectors as one matrix, each a row.
pub fn matrix(rows: &[&[f64]]) -> Vec<f64> {
    let n = rows[0].len();
    let mut m = Vec::with_capacity(rows.len() * n);
    for r in rows {
        m.extend_from_slice(r);
    }
    m
}

/// `A B`, both n × n.
pub fn matmul(a: &[f64], b: &[f64]) -> Vec<f64> {
    let n = dim(a);
    let mut out = vec![0.0; a.len()];
    for i in 0..n {
        for j in 0..n {
            let mut s = 0.0;
            for k in 0..n {
                s += a[i * n + k] * b[k * n + j];
            }
            out[i * n + j] = s;
        }
    }
    out
}

/// The transpose of a square matrix.
pub fn transpose(m: &[f64]) -> Vec<f64> {
    let n = dim(m);
    let mut out = vec![0.0; m.len()];
    for i in 0..n {
        for j in 0..n {
            out[j * n + i] = m[i * n + j];
        }
    }
    out
}

/// `M v`. `M` is rows × n for `v` of n numbers, so a square `M` turns `v` and a
/// k × n one projects it.
pub fn apply(m: &[f64], v: &[f64]) -> Vec<f64> {
    let n = v.len();
    let rows = m.len() / n;
    let mut out = vec![0.0; rows];
    for i in 0..rows {
        let mut s = 0.0;
        for k in 0..n {
            s += m[i * n + k] * v[k];
        }
        out[i] = s;
    }
    out
}

/// The determinant, by elimination with partial pivoting.
pub fn det(m: &[f64]) -> f64 {
    let n = dim(m);
    let mut a = m.to_vec();
    let mut d = 1.0;
    for c in 0..n {
        let mut p = c;
        for r in c + 1..n {
            if a[r * n + c].abs() > a[p * n + c].abs() {
                p = r;
            }
        }
        if a[p * n + c] == 0.0 {
            return 0.0;
        }
        if p != c {
            for k in 0..n {
                a.swap(c * n + k, p * n + k);
            }
            d = -d;
        }
        d *= a[c * n + c];
        for r in c + 1..n {
            let f = a[r * n + c] / a[c * n + c];
            for k in c..n {
                a[r * n + k] -= f * a[c * n + k];
            }
        }
    }
    d
}

/// The inverse of a square matrix by Gauss-Jordan elimination with partial
/// pivoting; `None` where it has none (a pivot comes to nothing).
pub fn inverse(m: &[f64]) -> Option<Vec<f64>> {
    let n = dim(m);
    let mut a = m.to_vec();
    let mut out = identity(n);
    for c in 0..n {
        let mut p = c;
        for r in c + 1..n {
            if a[r * n + c].abs() > a[p * n + c].abs() {
                p = r;
            }
        }
        if a[p * n + c] == 0.0 {
            return None;
        }
        if p != c {
            for k in 0..n {
                a.swap(c * n + k, p * n + k);
                out.swap(c * n + k, p * n + k);
            }
        }
        let d = 1.0 / a[c * n + c];
        for k in 0..n {
            a[c * n + k] *= d;
            out[c * n + k] *= d;
        }
        for r in 0..n {
            let f = a[r * n + c];
            if r == c || f == 0.0 {
                continue;
            }
            for k in 0..n {
                a[r * n + k] -= f * a[c * n + k];
                out[r * n + k] -= f * out[c * n + k];
            }
        }
    }
    Some(out)
}

/// The generalised cross product: n − 1 vectors of R^n to the one orthogonal to
/// them all, its length the volume they span (zero where they depend on each
/// other), on the side that makes `det(v1, ..., v(n-1), cross)` positive. Two
/// vectors of R^3: the cross product; one of R^2: it turned a quarter turn.
pub fn cross(vectors: &[Vec<f64>]) -> Vec<f64> {
    let n = vectors.len() + 1;
    let mut out = vec![0.0; n];
    let mut minor = vec![0.0; (n - 1) * (n - 1)];
    for (i, o) in out.iter_mut().enumerate() {
        for (r, row) in vectors.iter().enumerate() {
            let mut k = 0;
            for (c, &rc) in row.iter().enumerate() {
                if c != i {
                    minor[r * (n - 1) + k] = rc;
                    k += 1;
                }
            }
        }
        let sign = if !(n - 1 + i).is_multiple_of(2) {
            -1.0
        } else {
            1.0
        };
        *o = sign * det(&minor);
    }
    out
}

/// How far a matrix is from orthogonal: the largest entry of |MᵀM − I|.
pub fn ortho_error(m: &[f64]) -> f64 {
    let n = dim(m);
    let mut e = 0.0_f64;
    for i in 0..n {
        for j in 0..n {
            let mut s = 0.0;
            for k in 0..n {
                s += m[k * n + i] * m[k * n + j];
            }
            e = e.max((s - if i == j { 1.0 } else { 0.0 }).abs());
        }
    }
    e
}

// ---------------------------------------------------------------------------
// rotation in n dimensions
// ---------------------------------------------------------------------------

/// The rotation of R^n that turns axis `i` toward axis `j` by `angle` and
/// leaves the other n − 2 axes alone.
pub fn plane_rotation(n: usize, i: usize, j: usize, angle: f64) -> Vec<f64> {
    let mut m = identity(n);
    turn(&mut m, i, j, angle);
    m
}

/// `m` becomes `G m`, `G` the rotation of the plane (i, j) by `angle`: `m`, then
/// one more turn. In place (rows i and j mix).
pub fn turn(m: &mut [f64], i: usize, j: usize, angle: f64) {
    let n = dim(m);
    let c = angle.cos();
    let s = angle.sin();
    for k in 0..n {
        let a = m[i * n + k];
        let b = m[j * n + k];
        m[i * n + k] = c * a - s * b;
        m[j * n + k] = s * a + c * b;
    }
}

/// The product of plane rotations, the first applied first: `planes = [[i, j],
/// ...]`, an angle each. Pure: the same angles give the same matrix.
pub fn rotation(n: usize, planes: &[[usize; 2]], angles: &[f64]) -> Vec<f64> {
    let mut out = identity(n);
    for (k, plane) in planes.iter().enumerate() {
        if angles[k] != 0.0 {
            turn(&mut out, plane[0], plane[1], angles[k]);
        }
    }
    out
}

/// The rotation by `angle` in the plane of two orthonormal vectors `u` and `v`
/// (`u` toward `v`), everything orthogonal to them left alone.
pub fn rotation_in(u: &[f64], v: &[f64], angle: f64) -> Vec<f64> {
    let n = u.len();
    let mut m = identity(n);
    let c = angle.cos() - 1.0;
    let s = angle.sin();
    for i in 0..n {
        for j in 0..n {
            m[i * n + j] += c * (u[i] * u[j] + v[i] * v[j]) + s * (v[i] * u[j] - u[i] * v[j]);
        }
    }
    m
}

/// Every coordinate plane of R^n, `[i, j]` with i < j: n(n − 1)/2 of them.
pub fn planes(n: usize) -> Vec<[usize; 2]> {
    let mut out = Vec::with_capacity(n * (n - 1) / 2);
    for i in 0..n {
        for j in i + 1..n {
            out.push([i, j]);
        }
    }
    out
}

// ---------------------------------------------------------------------------
// projection
// ---------------------------------------------------------------------------

/// Gram-Schmidt (each vector cleared of the ones before it, twice, then made
/// unit); a vector that depends on the ones before it is dropped.
pub fn orthonormal(vectors: &[Vec<f64>], eps: f64) -> Vec<Vec<f64>> {
    let mut out: Vec<Vec<f64>> = Vec::new();
    for v in vectors {
        let mut w = v.clone();
        for _pass in 0..2 {
            for q in &out {
                let k = dot(&w, q);
                for (wi, qi) in w.iter_mut().zip(q.iter()) {
                    *wi -= k * qi;
                }
            }
        }
        let n = norm(&w);
        if n > eps * norm(v).max(1.0) {
            let inv = 1.0 / n;
            for wi in w.iter_mut() {
                *wi *= inv;
            }
            out.push(w);
        }
    }
    out
}

/// An orthonormal basis of R^n that begins with the span of the given vectors,
/// in their order, completed by the coordinate axes in theirs: n vectors.
pub fn complete_basis(vectors: &[Vec<f64>], n: usize) -> Vec<Vec<f64>> {
    let mut axes: Vec<Vec<f64>> = (0..n)
        .map(|i| {
            let mut e = vec![0.0; n];
            e[i] = 1.0;
            e
        })
        .collect();
    let mut all: Vec<Vec<f64>> = vectors.to_vec();
    all.append(&mut axes);
    orthonormal(&all, 1e-9).into_iter().take(n).collect()
}

/// `v`'s coordinate along each of the given vectors (orthogonal projection onto
/// their span when they are orthonormal): from n to `basis.len()`.
pub fn project(basis: &[Vec<f64>], v: &[f64]) -> Vec<f64> {
    basis.iter().map(|b| dot(b, v)).collect()
}

/// Every point (n numbers each, one after another) through the k × n matrix `m`.
pub fn project_all(m: &[f64], points: &[f64], n: usize) -> Vec<f64> {
    let k = m.len() / n;
    let count = points.len() / n;
    let mut out = vec![0.0; count * k];
    for p in 0..count {
        for i in 0..k {
            let mut s = 0.0;
            for c in 0..n {
                s += m[i * n + c] * points[p * n + c];
            }
            out[p * k + i] = s;
        }
    }
    out
}

/// From n to n − 1, seen from the point at `d` on the last axis: the last
/// coordinate is dropped and the rest scaled by `d / (d - last)`. `d` infinite is
/// the orthogonal projection; for a point of the unit sphere, `d = 1` is the
/// stereographic one. A point at or behind the eye (last >= d) has no picture:
/// it is put at infinity.
pub fn perspective(v: &[f64], d: f64) -> Vec<f64> {
    let m = v.len() - 1;
    let k = if d.is_infinite() {
        1.0
    } else if d - v[m] > 0.0 {
        d / (d - v[m])
    } else {
        f64::INFINITY
    };
    let mut out = vec![0.0; m];
    for (i, o) in out.iter_mut().enumerate() {
        *o = v[i] * k;
    }
    out
}

/// A point of the unit sphere S^(n−1) in R^n to R^(n−1), from the pole
/// (0, …, 0, 1): `(x, w)` to `x / (1 - w)`.
pub fn stereographic(p: &[f64]) -> Vec<f64> {
    let m = p.len() - 1;
    let k = 1.0 / (1.0 - p[m]);
    let mut out = vec![0.0; m];
    for (i, o) in out.iter_mut().enumerate() {
        *o = p[i] * k;
    }
    out
}

/// `stereographic`'s inverse: R^(n−1) back to the unit sphere:
/// `x` to `(2x, |x|² − 1) / (|x|² + 1)`.
pub fn unstereographic(q: &[f64]) -> Vec<f64> {
    let s = dot(q, q);
    let m = q.len();
    let mut out = vec![0.0; m + 1];
    for i in 0..m {
        out[i] = 2.0 * q[i] / (s + 1.0);
    }
    out[m] = (s - 1.0) / (s + 1.0);
    out
}

// ---------------------------------------------------------------------------
// quaternions: [a, b, c, d] = a + bi + cj + dk, and the point (a, b, c, d) of R^4
// ---------------------------------------------------------------------------

/// Quaternion product.
pub fn qmul(p: &[f64; 4], q: &[f64; 4]) -> [f64; 4] {
    let [a, b, c, d] = *p;
    let [e, f, g, h] = *q;
    [
        a * e - b * f - c * g - d * h,
        a * f + b * e + c * h - d * g,
        a * g - b * h + c * e + d * f,
        a * h + b * g - c * f + d * e,
    ]
}

/// Quaternion conjugate.
pub fn qconj(q: &[f64; 4]) -> [f64; 4] {
    [q[0], -q[1], -q[2], -q[3]]
}

/// Quaternion norm (its length as a vector of R^4).
pub fn qnorm(q: &[f64; 4]) -> f64 {
    norm(q)
}

/// Quaternion unit.
pub fn qunit(q: &[f64; 4]) -> [f64; 4] {
    let u = unit(q);
    [u[0], u[1], u[2], u[3]]
}

/// The unit quaternion that turns R^3 by `angle` about `axis` (any length).
pub fn qaxis(axis: &[f64; 3], angle: f64) -> [f64; 4] {
    let n = axis.iter().map(|x| x * x).sum::<f64>().sqrt();
    let n = if n == 0.0 { 1.0 } else { n };
    let s = (angle / 2.0).sin() / n;
    [(angle / 2.0).cos(), axis[0] * s, axis[1] * s, axis[2] * s]
}

/// The vector `v` of R^3 turned by the unit quaternion `q`: `q v q*`.
pub fn qrotate(q: &[f64; 4], v: &[f64; 3]) -> [f64; 3] {
    let p = [0.0, v[0], v[1], v[2]];
    let r = qmul(&qmul(q, &p), &qconj(q));
    [r[1], r[2], r[3]]
}

/// Along the great arc from `p` to `q` (the shorter way), `k` from 0 to 1.
pub fn qslerp(p: &[f64; 4], q: &[f64; 4], k: f64) -> [f64; 4] {
    let mut c = dot(p, q);
    let sgn = if c < 0.0 { -1.0 } else { 1.0 };
    c *= sgn;
    let mut a = 1.0 - k;
    let mut b = k;
    if c < 1.0 - 1e-9 {
        let th = c.acos();
        let s = th.sin();
        a = ((1.0 - k) * th).sin() / s;
        b = (k * th).sin() / s;
    }
    let r = [
        a * p[0] + b * sgn * q[0],
        a * p[1] + b * sgn * q[1],
        a * p[2] + b * sgn * q[2],
        a * p[3] + b * sgn * q[3],
    ];
    qunit(&r)
}

/// The 4 × 4 matrix of x → l x.
pub fn qleft(l: &[f64; 4]) -> Vec<f64> {
    let [a, b, c, d] = *l;
    vec![
        a, -b, -c, -d, //
        b, a, -d, c, //
        c, d, a, -b, //
        d, -c, b, a,
    ]
}

/// The 4 × 4 matrix of x → x r.
pub fn qright(r: &[f64; 4]) -> Vec<f64> {
    let [a, b, c, d] = *r;
    vec![
        a, -b, -c, -d, //
        b, a, d, -c, //
        c, -d, a, b, //
        d, c, -b, a,
    ]
}

/// x → l x r, for unit quaternions l and r: every rotation of R^4 is one of
/// these (and (l, r) and (−l, −r) are the same one).
pub fn rotation4(l: &[f64; 4], r: &[f64; 4]) -> Vec<f64> {
    matmul(&qleft(l), &qright(r))
}

/// The double rotation of R^4 that turns the plane (0, 1) by `a` and the plane
/// (2, 3) by `b`, as l x r.
pub fn double_rotation(a: f64, b: f64) -> Vec<f64> {
    let l = [((a + b) / 2.0).cos(), ((a + b) / 2.0).sin(), 0.0, 0.0];
    let r = [((a - b) / 2.0).cos(), ((a - b) / 2.0).sin(), 0.0, 0.0];
    rotation4(&l, &r)
}

// ---------------------------------------------------------------------------
// the track onto rotation planes
// ---------------------------------------------------------------------------

/// The lowest and highest band edges, in Hz.
pub const F0: f64 = 40.0;
pub const F1: f64 = 8000.0;

/// The reading's energy bands, in the shape `bands` reads them.
pub struct Energy<'a> {
    pub hz: f64,
    pub low: &'a [f64],
    pub mid: &'a [f64],
    pub high: &'a [f64],
    pub full: &'a [f64],
}

/// A speed lane: a neutral value and straight pieces between its points.
pub struct Lane<'a> {
    pub neutral: f64,
    pub points: &'a [LanePoint],
}

/// One point of a lane: value `v` at time `t`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LanePoint {
    pub t: f64,
    pub v: f64,
}

/// The landscape a band reads: the band's level in dB between two frequencies.
pub trait LandscapeBand {
    fn band(&self, t: f64, f0: f64, f1: f64) -> f64;
}

/// `count` bands from 40 Hz to 8 kHz, even in log f, each a level 0..1 on the
/// reading's energy clock (20 a second), raised to `power`, a straight line
/// between frames. With a landscape, each band is the landscape's own between
/// its two frequencies (1 at its 99th percentile over the track, 0 at 30 dB
/// under); without, the low, mid and high bands spread across the count.
pub struct Bands {
    pub count: usize,
    pub hz: f64,
    pub frames: usize,
    pub edges: Vec<f64>,
    lev: Vec<Vec<f64>>,
    psum: Vec<Vec<f64>>,
    qsum: Vec<Vec<f64>>,
}

impl Bands {
    fn where_at(&self, t: f64) -> (usize, f64) {
        let n = self.frames;
        let x = (t * self.hz).clamp(0.0, (n as f64) - 1.0);
        let i = ((n as i64) - 2).min(x.floor() as i64).max(0) as usize;
        if n < 2 {
            (0, 0.0)
        } else {
            (i, x - i as f64)
        }
    }

    /// The level of band `k` at `t` (held flat before the clock and past its end).
    pub fn level(&self, k: usize, t: f64) -> f64 {
        let v = &self.lev[k];
        if self.frames < 2 {
            return v.first().copied().unwrap_or(0.0);
        }
        let (i, f) = self.where_at(t);
        v[i] + (v[i + 1] - v[i]) * f
    }

    fn cum(&self, k: usize, t: f64) -> f64 {
        let v = &self.lev[k];
        if self.frames < 2 {
            return v.first().copied().unwrap_or(0.0) * t;
        }
        let end = (self.frames as f64 - 1.0) / self.hz;
        if t < 0.0 {
            return v[0] * t;
        }
        if t > end {
            return self.psum[k][self.frames - 1] + v[self.frames - 1] * (t - end);
        }
        let (i, f) = self.where_at(t);
        let a = v[i];
        let d = v[i + 1] - a;
        self.psum[k][i] + (a * f + d * f * f / 2.0) / self.hz
    }

    fn mom(&self, k: usize, t: f64) -> f64 {
        let v = &self.lev[k];
        if self.frames < 2 {
            return v.first().copied().unwrap_or(0.0) * t * t / 2.0;
        }
        let end = (self.frames as f64 - 1.0) / self.hz;
        if t < 0.0 {
            return v[0] * t * t / 2.0;
        }
        if t > end {
            return self.qsum[k][self.frames - 1] + v[self.frames - 1] * (t * t - end * end) / 2.0;
        }
        let (i, f) = self.where_at(t);
        let a = v[i];
        let d = v[i + 1] - a;
        let i = i as f64;
        self.qsum[k][i as usize]
            + (i * a * f + (a + i * d) * f * f / 2.0 + d * f * f * f / 3.0) / (self.hz * self.hz)
    }

    /// The integral of the level from `a` to `b`, exact.
    pub fn sum(&self, k: usize, a: f64, b: f64) -> f64 {
        self.cum(k, b) - self.cum(k, a)
    }

    /// The integral of s times the level from `a` to `b`, exact.
    pub fn moment(&self, k: usize, a: f64, b: f64) -> f64 {
        self.mom(k, b) - self.mom(k, a)
    }
}

fn bump(d: f64) -> f64 {
    (1.0 - d.abs() / 0.42).max(0.0)
}

/// Build the [`Bands`] for an energy reading (and an optional landscape).
pub fn bands<L: LandscapeBand>(
    e: &Energy,
    landscape: Option<&L>,
    count: usize,
    power: f64,
) -> Bands {
    let n = e.full.len();
    let edges: Vec<f64> = (0..=count)
        .map(|k| F0 * (F1 / F0).powf(k as f64 / count as f64))
        .collect();

    let mut lev = Vec::with_capacity(count);
    let mut psum = Vec::with_capacity(count);
    let mut qsum = Vec::with_capacity(count);

    for k in 0..count {
        let mut v = vec![0.0; n];
        if let Some(l) = landscape {
            for (i, vi) in v.iter_mut().enumerate() {
                *vi = l.band(i as f64 / e.hz, edges[k], edges[k + 1]);
            }
            if n > 0 {
                let mut sorted = v.clone();
                sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
                let top = sorted[((0.99 * (n as f64 - 1.0)).floor() as usize).min(n - 1)];
                for vi in v.iter_mut() {
                    *vi = ((*vi - top + 30.0) / 30.0).clamp(0.0, 1.0);
                }
            }
        } else {
            let x = if count > 1 {
                k as f64 / (count - 1) as f64
            } else {
                0.0
            };
            for (i, vi) in v.iter_mut().enumerate() {
                *vi = (e.low[i] * bump(x) + e.mid[i] * bump(x - 0.45) + e.high[i] * bump(x - 1.0))
                    .min(1.0);
            }
        }
        for vi in v.iter_mut() {
            *vi = vi.powf(power);
        }

        let mut p = vec![0.0; n];
        let mut q = vec![0.0; n];
        for i in 0..n.saturating_sub(1) {
            let a = v[i];
            let d = v[i + 1] - a;
            p[i + 1] = p[i] + (a + d / 2.0) / e.hz;
            q[i + 1] = q[i] + (i as f64 * a + (a + i as f64 * d) / 2.0 + d / 3.0) / (e.hz * e.hz);
        }
        lev.push(v);
        psum.push(p);
        qsum.push(q);
    }

    Bands {
        count,
        hz: e.hz,
        frames: n,
        edges,
        lev,
        psum,
        qsum,
    }
}

/// The lane as straight pieces between `a` and `b`, each `[s0, s1, v0, v1]`
/// (flat before its first point and after its last, its neutral where it has
/// none).
fn lane_pieces(lane: Option<&Lane>, a: f64, b: f64, neutral: f64) -> Vec<[f64; 4]> {
    let mut out = Vec::new();
    if b <= a {
        return out;
    }
    let p = lane.and_then(|l| {
        if l.points.is_empty() {
            None
        } else {
            Some(l.points)
        }
    });
    match p {
        None => {
            let v = lane.map_or(neutral, |l| l.neutral);
            out.push([a, b, v, v]);
            out
        }
        Some(points) => {
            let cut = |s0: f64, s1: f64, v0: f64, v1: f64, out: &mut Vec<[f64; 4]>| {
                let lo = a.max(s0);
                let hi = b.min(s1);
                if hi <= lo {
                    return;
                }
                let f = |x: f64| {
                    if s0.is_finite() && s1.is_finite() && s1 > s0 {
                        v0 + (v1 - v0) * (x - s0) / (s1 - s0)
                    } else {
                        v0
                    }
                };
                out.push([lo, hi, f(lo), f(hi)]);
            };
            cut(
                f64::NEG_INFINITY,
                points[0].t,
                points[0].v,
                points[0].v,
                &mut out,
            );
            for i in 1..points.len() {
                cut(
                    points[i - 1].t,
                    points[i].t,
                    points[i - 1].v,
                    points[i].v,
                    &mut out,
                );
            }
            let last = points[points.len() - 1];
            cut(last.t, f64::INFINITY, last.v, last.v, &mut out);
            out
        }
    }
}

/// The lane's integral from `a` to `b`, exact for its straight lines.
pub fn lane_integral(lane: Option<&Lane>, a: f64, b: f64, neutral: f64) -> f64 {
    if b < a {
        return -lane_integral(lane, b, a, neutral);
    }
    let mut s = 0.0;
    for [s0, s1, v0, v1] in lane_pieces(lane, a, b, neutral) {
        s += (v0 + v1) / 2.0 * (s1 - s0);
    }
    s
}

/// One number per band: the integral from `a` to `b` of
/// `speed(s) * (drift + gain * level_k(s)) ds`, in seconds. Exact.
pub fn band_turns(
    bands: &Bands,
    lane: Option<&Lane>,
    a: f64,
    b: f64,
    drift: f64,
    gain: f64,
    neutral: f64,
) -> Vec<f64> {
    let mut out = vec![0.0; bands.count];
    if b < a {
        let rev = band_turns(bands, lane, b, a, drift, gain, neutral);
        for (o, r) in out.iter_mut().zip(rev.iter()) {
            *o = -*r;
        }
        return out;
    }
    for [s0, s1, v0, v1] in lane_pieces(lane, a, b, neutral) {
        let be = (v1 - v0) / (s1 - s0);
        let al = v0 - be * s0;
        let flat = (v0 + v1) / 2.0 * (s1 - s0);
        for (k, o) in out.iter_mut().enumerate() {
            *o += drift * flat + gain * (al * bands.sum(k, s0, s1) + be * bands.moment(k, s0, s1));
        }
    }
    out
}

/// An angle drawn home by `h`: 0 is the angle as it is, 1 is 0; between, the
/// turn's unit number e^(i angle) is mixed with 1. Under a half it still winds,
/// over a half it swings back.
pub fn pull(angle: f64, h: f64) -> f64 {
    if h <= 0.0 {
        return angle;
    }
    if h >= 1.0 {
        return 0.0;
    }
    let w = ((1.0 - h) * angle.sin()).atan2((1.0 - h) * angle.cos() + h);
    if h < 0.5 {
        w + 2.0 * std::f64::consts::PI * ((angle - w) / (2.0 * std::f64::consts::PI)).round()
    } else {
        w
    }
}

// ---------------------------------------------------------------------------
// drawing: points, lines and faces with a depth, sorted far to near
// ---------------------------------------------------------------------------

/// The floats an instance is on the GPU (the geometry 4, the colour and kind 4,
/// the size 1, a face's other two corners 4).
pub const INSTANCE: usize = 13;

const BUCKETS: usize = 32;
const LEVELS: usize = 16;
const COLOURS: usize = 16;
const WIDTHS: usize = 32;
const LAYERS: usize = 4;
const INDEX: u64 = 1 << 20;
const STYLES: u64 = (COLOURS * LEVELS * WIDTHS) as u64;

/// A scene of depth-cued primitives. It grows as it is filled.
#[derive(Default)]
pub struct Scene {
    n: usize,
    cap: usize,
    geo: Vec<f32>,
    geo2: Vec<f32>,
    z: Vec<f32>,
    kind: Vec<u8>,
    col: Vec<u8>,
    lum: Vec<f32>,
    size: Vec<f32>,
    layer: Vec<u8>,
}

impl Scene {
    /// An empty scene of `cap` primitives (it grows as it is filled).
    pub fn new(cap: usize) -> Self {
        let mut s = Scene::default();
        s.grow(cap.max(1));
        s
    }

    /// Empty the scene, keeping its capacity.
    pub fn clear(&mut self) -> &mut Self {
        self.n = 0;
        self
    }

    /// The number of primitives in the scene.
    pub fn count(&self) -> usize {
        self.n
    }

    fn grow(&mut self, cap: usize) {
        if cap <= self.cap {
            return;
        }
        self.geo.resize(cap * 4, 0.0);
        self.geo2.resize(cap * 4, 0.0);
        self.z.resize(cap, 0.0);
        self.lum.resize(cap, 0.0);
        self.size.resize(cap, 0.0);
        self.kind.resize(cap, 0);
        self.col.resize(cap, 0);
        self.layer.resize(cap, 0);
        self.cap = cap;
    }

    /// Add a line from (x0, y0) to (x1, y1) at depth `z` (larger is nearer).
    #[allow(clippy::too_many_arguments)]
    pub fn line(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        z: f32,
        colour: u8,
        light: f32,
        width: f32,
        layer: u8,
    ) {
        if self.n == self.cap {
            self.grow(self.cap * 2);
        }
        let i = self.n;
        self.n += 1;
        let o = i * 4;
        self.geo[o] = x0;
        self.geo[o + 1] = y0;
        self.geo[o + 2] = x1;
        self.geo[o + 3] = y1;
        self.z[i] = z;
        self.kind[i] = 0;
        self.col[i] = colour;
        self.lum[i] = light;
        self.size[i] = width;
        self.layer[i] = layer;
    }

    /// Add a point at (x, y) at depth `z`, radius `radius` pixels.
    #[allow(clippy::too_many_arguments)]
    pub fn point(
        &mut self,
        x: f32,
        y: f32,
        z: f32,
        radius: f32,
        colour: u8,
        light: f32,
        layer: u8,
    ) {
        if self.n == self.cap {
            self.grow(self.cap * 2);
        }
        let i = self.n;
        self.n += 1;
        let o = i * 4;
        self.geo[o] = x;
        self.geo[o + 1] = y;
        self.geo[o + 2] = x;
        self.geo[o + 3] = y;
        self.z[i] = z;
        self.kind[i] = 1;
        self.col[i] = colour;
        self.lum[i] = light;
        self.size[i] = radius;
        self.layer[i] = layer;
    }

    /// Add a filled quadrilateral, its corners in order round it.
    #[allow(clippy::too_many_arguments)]
    pub fn face(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        x3: f32,
        y3: f32,
        z: f32,
        colour: u8,
        light: f32,
        layer: u8,
    ) {
        if self.n == self.cap {
            self.grow(self.cap * 2);
        }
        let i = self.n;
        self.n += 1;
        let o = i * 4;
        self.geo[o] = x0;
        self.geo[o + 1] = y0;
        self.geo[o + 2] = x1;
        self.geo[o + 3] = y1;
        self.geo2[o] = x2;
        self.geo2[o + 1] = y2;
        self.geo2[o + 2] = x3;
        self.geo2[o + 3] = y3;
        self.z[i] = z;
        self.kind[i] = 2;
        self.col[i] = colour;
        self.lum[i] = light;
        self.size[i] = 0.0;
        self.layer[i] = layer;
    }

    /// A convex polygon of `n` corners (`xy`: x and y of each, in order round
    /// it), as faces fanned from its first corner.
    pub fn poly(&mut self, xy: &[f32], n: usize, z: f32, colour: u8, light: f32, layer: u8) {
        let mut k = 1;
        while k < n.saturating_sub(1) {
            let c = (k + 2).min(n - 1);
            let base = self.n;
            self.face(
                xy[0],
                xy[1],
                xy[2 * k],
                xy[2 * k + 1],
                xy[2 * k + 2],
                xy[2 * k + 3],
                xy[2 * c],
                xy[2 * c + 1],
                z,
                colour,
                light,
                layer,
            );
            if k > 1 {
                self.kind[base] = 3;
            }
            k += 2;
        }
    }

    fn primitive(&self, i: usize) -> Primitive {
        let o = i * 4;
        match self.kind[i] {
            0 => Primitive::Line {
                x0: self.geo[o],
                y0: self.geo[o + 1],
                x1: self.geo[o + 2],
                y1: self.geo[o + 3],
                width: self.size[i],
            },
            1 => Primitive::Point {
                x: self.geo[o],
                y: self.geo[o + 1],
                radius: self.size[i],
            },
            _ => Primitive::Face {
                p: [
                    (self.geo[o], self.geo[o + 1]),
                    (self.geo[o + 2], self.geo[o + 3]),
                    (self.geo2[o], self.geo2[o + 1]),
                    (self.geo2[o + 2], self.geo2[o + 3]),
                ],
            },
        }
    }
}

enum Primitive {
    Line {
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        width: f32,
    },
    Point {
        x: f32,
        y: f32,
        radius: f32,
    },
    Face {
        p: [(f32, f32); 4],
    },
}

/// The plan's options: the ground, the palette, the cueing, and the depths.
#[derive(Clone)]
pub struct PlanOpts {
    pub bg: [u8; 3],
    pub palette: Vec<[u8; 3]>,
    pub cue: f64,
    pub near: Option<f32>,
    pub far: Option<f32>,
    pub alpha: f32,
}

impl Default for PlanOpts {
    fn default() -> Self {
        PlanOpts {
            bg: [0, 0, 0],
            palette: vec![[255, 255, 255]],
            cue: 0.7,
            near: None,
            far: None,
            alpha: 1.0,
        }
    }
}

/// The order and the colours the painter draws by: one depth bucket, colour and
/// place in the order per primitive, computed once and shared by the CPU and
/// (in the JS) the GPU painter.
pub struct Plan {
    /// The primitives' indexes, in drawing order.
    pub order: Vec<u32>,
    /// One style per place (colour index and level and width step).
    pub style: Vec<u32>,
    /// How many primitives are drawn (those with no light are left out).
    pub count: usize,
    bg: [u8; 3],
    palette: Vec<[u8; 3]>,
    pub alpha: f32,
}

impl Plan {
    /// The palette's colour mixed toward the ground by the level, whole numbers
    /// 0..255.
    pub fn rgb(&self, style: u32, face: bool) -> [u8; 3] {
        let c = self.palette[(style as usize / (LEVELS * WIDTHS)) % self.palette.len()];
        let k = if face {
            (style as f64 % (LEVELS * WIDTHS) as f64) / (LEVELS * WIDTHS - 1) as f64
        } else {
            ((style as usize / WIDTHS) % LEVELS) as f64 / (LEVELS - 1) as f64
        };
        [
            (self.bg[0] as f64 + (c[0] as f64 - self.bg[0] as f64) * k).round() as u8,
            (self.bg[1] as f64 + (c[1] as f64 - self.bg[1] as f64) * k).round() as u8,
            (self.bg[2] as f64 + (c[2] as f64 - self.bg[2] as f64) * k).round() as u8,
        ]
    }

    /// A line's width in pixels, from its style.
    pub fn width(&self, style: u32) -> f32 {
        (style % WIDTHS as u32) as f32 / 4.0
    }
}

/// The order and the colours both painters draw by. A primitive whose light
/// comes to nothing is left out.
#[allow(clippy::needless_range_loop)]
pub fn plan(scene: &Scene, opts: &PlanOpts) -> Plan {
    let n = scene.n;
    let cue = opts.cue;
    let (mut near, mut far) = (opts.near, opts.far);
    if near.is_none() || far.is_none() {
        let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
        for i in 0..n {
            lo = lo.min(scene.z[i]);
            hi = hi.max(scene.z[i]);
        }
        if far.is_none() {
            far = Some(lo);
        }
        if near.is_none() {
            near = Some(hi);
        }
    }
    let near = near.unwrap_or(0.0);
    let far = far.unwrap_or(0.0);
    let span = if near - far != 0.0 { near - far } else { 1.0 };

    let mut keys = vec![0_u64; n];
    let mut style_of = vec![0_u32; n];
    let mut m = 0usize;
    for i in 0..n {
        let zn = ((scene.z[i] - far) / span).clamp(0.0, 1.0);
        let b = ((zn * BUCKETS as f32).floor() as usize).min(BUCKETS - 1);
        let light = (scene.lum[i].clamp(0.0, 1.0) as f64)
            * (1.0 - cue * (1.0 - (b as f64 + 0.5) / BUCKETS as f64));
        let kind = scene.kind[i];
        let face = kind >= 2;
        let q = (light * ((if face { LEVELS * WIDTHS } else { LEVELS }) - 1) as f64).round() as i64;
        if q <= 0 {
            continue;
        }
        let w = if kind == 0 {
            ((scene.size[i] * 4.0).round() as i64).clamp(1, (WIDTHS - 1) as i64) as usize
        } else {
            0
        };
        let style = (scene.col[i] as usize % COLOURS) * LEVELS * WIDTHS
            + if face {
                q as usize
            } else {
                q as usize * WIDTHS + w
            };
        let within = if face {
            (((zn * BUCKETS as f32 - b as f32) * WIDTHS as f32).floor() as usize).min(WIDTHS - 1)
                * COLOURS
                * LEVELS
                + style / WIDTHS
        } else {
            style
        };
        let key = (((scene.layer[i] as usize).min(LAYERS - 1) * BUCKETS + b) * 3
            + if face { 0 } else { kind as usize + 1 })
            * STYLES as usize
            + within;
        style_of[i] = style as u32;
        keys[m] = key as u64 * INDEX + i as u64;
        m += 1;
    }

    keys[..m].sort_unstable();
    let mut order = vec![0_u32; m];
    let mut style = vec![0_u32; m];
    for k in 0..m {
        let i = (keys[k] % INDEX) as usize;
        order[k] = i as u32;
        style[k] = style_of[i];
    }

    Plan {
        order,
        style,
        count: m,
        bg: opts.bg,
        palette: opts.palette.clone(),
        alpha: opts.alpha.clamp(0.0, 1.0),
    }
}

/// The plan as the GPU's instances, `INSTANCE` floats each, in drawing order.
pub fn instances(scene: &Scene, plan: &Plan) -> Vec<f32> {
    let mut out = vec![0.0_f32; plan.count * INSTANCE];
    let (mut style, mut kind) = (u32::MAX, u8::MAX);
    let mut c = [0_u8; 3];
    for (k, &i) in plan.order.iter().enumerate() {
        let i = i as usize;
        let o = k * INSTANCE;
        if plan.style[k] != style || scene.kind[i] != kind {
            style = plan.style[k];
            kind = scene.kind[i];
            c = plan.rgb(style, kind >= 2);
        }
        out[o] = scene.geo[i * 4];
        out[o + 1] = scene.geo[i * 4 + 1];
        out[o + 2] = scene.geo[i * 4 + 2];
        out[o + 3] = scene.geo[i * 4 + 3];
        out[o + 4] = c[0] as f32 / 255.0;
        out[o + 5] = c[1] as f32 / 255.0;
        out[o + 6] = c[2] as f32 / 255.0;
        out[o + 7] = scene.kind[i] as f32;
        out[o + 8] = if scene.kind[i] >= 2 {
            plan.alpha
        } else if scene.kind[i] == 1 {
            scene.size[i]
        } else {
            plan.width(style)
        };
        out[o + 9] = scene.geo2[i * 4];
        out[o + 10] = scene.geo2[i * 4 + 1];
        out[o + 11] = scene.geo2[i * 4 + 2];
        out[o + 12] = scene.geo2[i * 4 + 3];
    }
    out
}

// ---------------------------------------------------------------------------
// the CPU painter: the plan rasterized into a Frame
// ---------------------------------------------------------------------------

/// Draw the scene into a frame: the ground first, then the plan's primitives in
/// order, far to near, faces under lines under points at one depth. Opaque over
/// what is behind.
pub fn draw_scene(frame: &mut Frame, scene: &Scene, opts: &PlanOpts) -> Plan {
    let p = plan(scene, opts);
    frame.fill([opts.bg[0], opts.bg[1], opts.bg[2], 0xff]);
    for k in 0..p.count {
        let i = p.order[k] as usize;
        let face = scene.kind[i] >= 2;
        let colour = p.rgb(p.style[k], face);
        match scene.primitive(i) {
            Primitive::Line {
                x0,
                y0,
                x1,
                y1,
                width,
            } => {
                let w = p.width(p.style[k]).max(width);
                raster_line(frame, x0, y0, x1, y1, w, colour);
            }
            Primitive::Point { x, y, radius } => {
                raster_disc(frame, x, y, radius, colour);
            }
            Primitive::Face { p: poly } => {
                raster_convex(frame, &poly, colour, p.alpha);
            }
        }
    }
    p
}

fn raster_line(frame: &mut Frame, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, c: [u8; 3]) {
    let w = frame.size.width as i32;
    let h = frame.size.height as i32;
    if width <= 1.0 {
        crate::paint::draw_line(
            frame,
            x0.round() as i32,
            y0.round() as i32,
            x1.round() as i32,
            y1.round() as i32,
            [c[0], c[1], c[2], 0xff],
        );
        return;
    }
    let half = width / 2.0;
    let (min_x, max_x) = (x0.min(x1) - half, x0.max(x1) + half);
    let (min_y, max_y) = (y0.min(y1) - half, y0.max(y1) + half);
    for y in (min_y.floor() as i32)..=(max_y.ceil() as i32) {
        for x in (min_x.floor() as i32)..=(max_x.ceil() as i32) {
            if x < 0 || y < 0 || x >= w || y >= h {
                continue;
            }
            let d = seg_dist(x as f32 + 0.5, y as f32 + 0.5, x0, y0, x1, y1);
            if d <= half + 0.5 {
                frame.set_pixel(x as u32, y as u32, [c[0], c[1], c[2], 0xff]);
            }
        }
    }
}

fn raster_disc(frame: &mut Frame, cx: f32, cy: f32, r: f32, c: [u8; 3]) {
    let w = frame.size.width as i32;
    let h = frame.size.height as i32;
    let r = r.max(0.5);
    for y in (cy - r).floor() as i32..=(cy + r).ceil() as i32 {
        for x in (cx - r).floor() as i32..=(cx + r).ceil() as i32 {
            if x < 0 || y < 0 || x >= w || y >= h {
                continue;
            }
            let dx = x as f32 + 0.5 - cx;
            let dy = y as f32 + 0.5 - cy;
            if dx * dx + dy * dy <= r * r {
                frame.set_pixel(x as u32, y as u32, [c[0], c[1], c[2], 0xff]);
            }
        }
    }
}

fn raster_convex(frame: &mut Frame, poly: &[(f32, f32); 4], c: [u8; 3], alpha: f32) {
    let w = frame.size.width as i32;
    let h = frame.size.height as i32;
    let (mut min_x, mut max_x) = (f32::INFINITY, f32::NEG_INFINITY);
    let (mut min_y, mut max_y) = (f32::INFINITY, f32::NEG_INFINITY);
    for (x, y) in poly {
        min_x = min_x.min(*x);
        max_x = max_x.max(*x);
        min_y = min_y.min(*y);
        max_y = max_y.max(*y);
    }
    for y in (min_y.floor() as i32)..=(max_y.ceil() as i32) {
        for x in (min_x.floor() as i32)..=(max_x.ceil() as i32) {
            if x < 0 || y < 0 || x >= w || y >= h {
                continue;
            }
            if point_in_convex(poly, x as f32 + 0.5, y as f32 + 0.5) {
                blend_pixel(frame, x as u32, y as u32, c, alpha);
            }
        }
    }
}

fn point_in_convex(poly: &[(f32, f32); 4], x: f32, y: f32) -> bool {
    let mut pos = false;
    let mut neg = false;
    for k in 0..4 {
        let (ax, ay) = poly[k];
        let (bx, by) = poly[(k + 1) % 4];
        let cross = (bx - ax) * (y - ay) - (by - ay) * (x - ax);
        if cross > 0.0 {
            pos = true;
        } else if cross < 0.0 {
            neg = true;
        }
        if pos && neg {
            return false;
        }
    }
    true
}

fn blend_pixel(frame: &mut Frame, x: u32, y: u32, c: [u8; 3], alpha: f32) {
    let i = ((y * frame.size.width + x) as usize) * 4;
    let (r, g, b) = (frame.pixels[i], frame.pixels[i + 1], frame.pixels[i + 2]);
    let a = alpha.clamp(0.0, 1.0);
    frame.pixels[i] = (c[0] as f32 * a + r as f32 * (1.0 - a)).round() as u8;
    frame.pixels[i + 1] = (c[1] as f32 * a + g as f32 * (1.0 - a)).round() as u8;
    frame.pixels[i + 2] = (c[2] as f32 * a + b as f32 * (1.0 - a)).round() as u8;
    frame.pixels[i + 3] = 0xff;
}

fn seg_dist(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let (dx, dy) = (bx - ax, by - ay);
    let len2 = dx * dx + dy * dy;
    if len2 == 0.0 {
        return ((px - ax).powi(2) + (py - ay).powi(2)).sqrt();
    }
    let t = (((px - ax) * dx + (py - ay) * dy) / len2).clamp(0.0, 1.0);
    let (cx, cy) = (ax + t * dx, ay + t * dy);
    ((px - cx).powi(2) + (py - cy).powi(2)).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn worst(a: &[f64], b: &[f64]) -> f64 {
        a.iter()
            .zip(b.iter())
            .map(|(x, y)| (x - y).abs())
            .fold(0.0, f64::max)
    }

    fn vec4(a: f64, b: f64, c: f64, d: f64) -> Vec<f64> {
        vec![a, b, c, d]
    }

    // a deterministic 0..1 stream (mulberry32), as the JS checks use
    fn stream(seed: u32) -> impl FnMut() -> f64 {
        let mut a = seed;
        move || {
            a = a.wrapping_add(0x6d2b79f5);
            let mut t = a;
            t = (t ^ (t >> 15)).wrapping_mul(t | 1);
            t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
            ((t ^ (t >> 14)) >> 8) as f64 / 16_777_216.0
        }
    }

    #[test]
    fn vectors() {
        let a = vec4(1.0, 2.0, 3.0, 4.0);
        let b = vec4(4.0, -3.0, 2.0, -1.0);
        assert_eq!(dot(&a, &b), 0.0);
        assert_eq!(norm(&[3.0, 4.0]), 5.0);
        assert_eq!(worst(&add(&a, &b), &[5.0, -1.0, 5.0, 3.0]), 0.0);
        assert_eq!(worst(&sub(&a, &b), &[-3.0, 5.0, 1.0, 5.0]), 0.0);
        assert_eq!(worst(&scale(&a, 2.0), &[2.0, 4.0, 6.0, 8.0]), 0.0);
        assert!((norm(&unit(&a)) - 1.0).abs() < 1e-15);
        assert_eq!(norm(&unit(&[0.0, 0.0, 0.0])), 0.0);
    }

    #[test]
    fn matrices_associative_and_transpose() {
        let mut rnd = stream(8);
        let n = 5;
        let a: Vec<f64> = (0..n * n).map(|_| rnd() * 2.0 - 1.0).collect();
        let b: Vec<f64> = (0..n * n).map(|_| rnd() * 2.0 - 1.0).collect();
        let c: Vec<f64> = (0..n * n).map(|_| rnd() * 2.0 - 1.0).collect();
        let v: Vec<f64> = (0..n).map(|_| rnd() * 2.0 - 1.0).collect();

        let assoc = worst(&matmul(&matmul(&a, &b), &c), &matmul(&a, &matmul(&b, &c)));
        let tr = worst(
            &transpose(&matmul(&a, &b)),
            &matmul(&transpose(&b), &transpose(&a)),
        );
        let id = worst(&matmul(&identity(n), &a), &a) + worst(&apply(&identity(n), &v), &v);
        let ap = worst(&apply(&matmul(&a, &b), &v), &apply(&a, &apply(&b, &v)));
        assert!(assoc < 1e-13 && tr < 1e-14 && id == 0.0 && ap < 1e-13);
        assert_eq!(dim(&a), n);

        let m = matrix(&[&[1.0, 2.0, 3.0], &[4.0, 5.0, 6.0]]);
        let k = apply(&m, &[1.0, 0.0, -1.0]);
        assert_eq!(m.len(), 6);
        assert_eq!(k.len(), 2);
        assert_eq!(k[0], -2.0);
        assert_eq!(k[1], -2.0);
    }

    #[test]
    fn determinants() {
        let mut rnd = stream(8);
        let n = 5;
        let mut mat = || (0..n * n).map(|_| rnd() * 2.0 - 1.0).collect::<Vec<f64>>();
        let a = mat();
        let b = mat();
        let swap = matrix(&[&[0.0, 1.0, 0.0], &[1.0, 0.0, 0.0], &[0.0, 0.0, 1.0]]);
        let sing = matrix(&[&[1.0, 2.0, 3.0], &[2.0, 4.0, 6.0], &[0.0, 1.0, 1.0]]);
        let zero = matrix(&[&[0.0, 0.0], &[0.0, 0.0]]);
        let dm = (det(&matmul(&a, &b)) - det(&a) * det(&b)).abs();
        assert!(dm < 1e-12);
        assert_eq!(det(&swap), -1.0);
        assert!(det(&sing).abs() < 1e-14);
        assert_eq!(det(&zero), 0.0);
        assert_eq!(det(&identity(7)), 1.0);
    }

    #[test]
    fn inverses() {
        let mut rnd = stream(8);
        let n = 5;
        let a = (0..n * n).map(|_| rnd() * 2.0 - 1.0).collect::<Vec<_>>();
        let ai = inverse(&a).unwrap();
        let im = worst(&matmul(&a, &ai), &identity(n)).max(worst(&matmul(&ai, &a), &identity(n)));
        assert!(im < 1e-12);
        let swap = matrix(&[&[0.0, 1.0, 0.0], &[1.0, 0.0, 0.0], &[0.0, 0.0, 1.0]]);
        assert_eq!(inverse(&swap).unwrap(), swap);
        assert!(inverse(&matrix(&[&[0.0, 0.0], &[0.0, 0.0]])).is_none());
        assert!(inverse(&matrix(&[&[1.0, 2.0], &[2.0, 4.0]])).is_none());
    }

    #[test]
    fn cross_products() {
        let mut rnd = stream(8);
        let (mut ce, mut cv): (f64, f64) = (0.0, 0.0);
        let mut pos = true;
        for m in [2, 3, 5, 7] {
            let vs: Vec<Vec<f64>> = (0..m - 1)
                .map(|_| (0..m).map(|_| rnd() * 2.0 - 1.0).collect())
                .collect();
            let c = cross(&vs);
            for u in &vs {
                ce = ce.max(dot(u, &c).abs());
            }
            let mut rows: Vec<Vec<f64>> = vs.clone();
            rows.push(c.clone());
            let rows_ref: Vec<&[f64]> = rows.iter().map(|r| r.as_slice()).collect();
            let d = det(&matrix(&rows_ref));
            cv = cv.max((d - dot(&c, &c)).abs());
            if d <= 0.0 {
                pos = false;
            }
        }
        assert!(ce < 1e-13 && cv < 1e-12 && pos);
        assert_eq!(
            worst(
                &cross(&[vec4(1.0, 0.0, 0.0, 0.0)[..3].to_vec(), vec![0.0, 1.0, 0.0]]),
                &[0.0, 0.0, 1.0]
            ),
            0.0
        );
        assert_eq!(worst(&cross(&[vec![3.0, 4.0]]), &[-4.0, 3.0]), 0.0);
        assert_eq!(
            norm(&cross(&[vec![1.0, 2.0, 3.0], vec![2.0, 4.0, 6.0]])),
            0.0
        );
    }

    #[test]
    fn every_rotation_is_orthogonal() {
        let mut rnd = stream(8);
        let mut e = 0.0_f64;
        let hold = |m: &[f64], e: &mut f64| *e = e.max(ortho_error(m)).max((det(m) - 1.0).abs());
        for n in 2..=8 {
            for [i, j] in planes(n) {
                for a in [0.3, -2.1, std::f64::consts::PI, 7.7] {
                    hold(&plane_rotation(n, i, j, a), &mut e);
                }
            }
            for _ in 0..20 {
                let p = planes(n);
                let ang: Vec<f64> = p.iter().map(|_| (rnd() - 0.5) * 40.0).collect();
                hold(&rotation(n, &p, &ang), &mut e);
                let u = (0..n).map(|_| rnd() * 2.0 - 1.0).collect::<Vec<_>>();
                let v = (0..n).map(|_| rnd() * 2.0 - 1.0).collect::<Vec<_>>();
                let on = orthonormal(&[u, v], 1e-9);
                hold(&rotation_in(&on[0], &on[1], (rnd() - 0.5) * 20.0), &mut e);
            }
        }
        for _ in 0..200 {
            let l = {
                let q = (0..4).map(|_| rnd() * 2.0 - 1.0).collect::<Vec<_>>();
                qunit(&[q[0], q[1], q[2], q[3]])
            };
            let r = {
                let q = (0..4).map(|_| rnd() * 2.0 - 1.0).collect::<Vec<_>>();
                qunit(&[q[0], q[1], q[2], q[3]])
            };
            hold(&qleft(&l), &mut e);
            hold(&qright(&r), &mut e);
            hold(&rotation4(&l, &r), &mut e);
            hold(
                &double_rotation((rnd() - 0.5) * 20.0, (rnd() - 0.5) * 20.0),
                &mut e,
            );
        }
        let mut m = identity(8);
        for k in 0..1000 {
            let [i, j] = planes(8)[k % 28];
            turn(&mut m, i, j, rnd() * 6.0);
        }
        hold(&m, &mut e);
        assert!(e < 1e-12, "worst {e}");
    }

    #[test]
    fn rotation_product_and_plane() {
        let a = 0.7;
        let b = -1.9;
        let n = 6;
        let r = rotation(n, &[[0, 1], [1, 4]], &[a, b]);
        let w = matmul(&plane_rotation(n, 1, 4, b), &plane_rotation(n, 0, 1, a));
        let again = rotation(n, &[[0, 1], [1, 4]], &[a, b]);
        assert!(worst(&r, &w) < 1e-15);
        assert!(r.iter().zip(again.iter()).all(|(x, y)| x == y));
        assert_eq!(
            worst(&rotation(n, &[[0, 1], [2, 3]], &[0.0, 0.0]), &identity(n)),
            0.0
        );

        let g = plane_rotation(4, 1, 3, std::f64::consts::FRAC_PI_2);
        let e1 = apply(&g, &[0.0, 1.0, 0.0, 0.0]);
        assert!(worst(&e1, &[0.0, 0.0, 0.0, 1.0]) < 1e-15);
        assert_eq!(
            worst(&apply(&g, &[1.0, 0.0, 2.0, 0.0]), &[1.0, 0.0, 2.0, 0.0]),
            0.0
        );
        let u = vec![0.0, 0.0, 1.0, 0.0, 0.0];
        let v = vec![0.0, 0.0, 0.0, 0.0, 1.0];
        assert!(worst(&rotation_in(&u, &v, 0.4), &plane_rotation(5, 2, 4, 0.4)) < 1e-15);
        assert_eq!(planes(8).len(), 28);
        assert_eq!(planes(4).len(), 6);
    }

    #[test]
    fn projections() {
        let mut rnd = stream(8);
        let n = 8;
        let vs: Vec<Vec<f64>> = (0..3)
            .map(|_| (0..n).map(|_| rnd() * 2.0 - 1.0).collect())
            .collect();
        let q = orthonormal(
            &[
                vs[0].clone(),
                vs[1].clone(),
                add(&vs[0], &vs[1]),
                vs[2].clone(),
            ],
            1e-9,
        );
        let cb = complete_basis(&q, n);
        let cb_rows: Vec<&[f64]> = cb.iter().map(|r| r.as_slice()).collect();
        let oe = ortho_error(&matrix(&cb_rows));
        let basis = complete_basis(&[vs[0].clone()], n);
        let x: Vec<f64> = (0..n).map(|_| rnd() * 2.0 - 1.0).collect();
        let span = (dot(&basis[0], &unit(&vs[0])).abs() - 1.0).abs();
        assert_eq!(q.len(), 3);
        assert_eq!(basis.len(), n);
        assert!(oe < 1e-13 && span < 1e-14);

        let q_rows: Vec<&[f64]> = q.iter().map(|r| r.as_slice()).collect();
        let qm = matrix(&q_rows);
        let mut pts = x.clone();
        pts.extend_from_slice(&vs[1]);
        let all = project_all(&qm, &pts, n);
        let pe = worst(&project(&q, &x), &all[0..3])
            .max(worst(&project(&q, &vs[1]), &all[3..6]))
            .max(worst(&apply(&qm, &x), &project(&q, &x)));
        assert!(pe < 1e-15);
        assert_eq!(all.len(), 6);
    }

    #[test]
    fn perspective_and_stereographic() {
        let p = vec![0.3, -0.2, 0.5, 2.0];
        let far = perspective(&p, f64::INFINITY);
        let near = perspective(&p, 4.0);
        let gone = perspective(&p, 2.0);
        let behind = perspective(&p, 1.0);
        assert_eq!(worst(&far, &[0.3, -0.2, 0.5]), 0.0);
        assert!(worst(&near, &[0.6, -0.4, 1.0]) < 1e-15);
        assert!(!gone[0].is_finite());
        assert!(!behind[0].is_finite());

        let mut rnd = stream(8);
        let s = {
            let q = (0..4).map(|_| rnd() * 2.0 - 1.0).collect::<Vec<_>>();
            unit(&q)
        };
        let st = stereographic(&s);
        let back = unstereographic(&st);
        let flat: Vec<f64> = (0..3).map(|_| rnd() * 2.0 - 1.0).collect();
        let up = unstereographic(&flat);
        let se = worst(&st, &perspective(&s, 1.0))
            .max(worst(&back, &s))
            .max((norm(&up) - 1.0).abs())
            .max(worst(&stereographic(&up), &flat));
        assert!(se < 1e-12, "worst {se}");
    }

    #[test]
    fn quaternion_algebra() {
        let i = [0.0, 1.0, 0.0, 0.0];
        let j = [0.0, 0.0, 1.0, 0.0];
        let k = [0.0, 0.0, 0.0, 1.0];
        let m1 = [-1.0, 0.0, 0.0, 0.0];
        let units = worst(&qmul(&i, &i), &m1)
            + worst(&qmul(&j, &j), &m1)
            + worst(&qmul(&k, &k), &m1)
            + worst(&qmul(&qmul(&i, &j), &k), &m1)
            + worst(&qmul(&i, &j), &k);
        assert_eq!(units, 0.0);

        let mut rnd = stream(8);
        let p = [rnd(), rnd(), rnd(), rnd()];
        let q = [rnd(), rnd(), rnd(), rnd()];
        let ne = (qnorm(&qmul(&p, &q)) - qnorm(&p) * qnorm(&q)).abs();
        let ce = worst(&qmul(&p, &qconj(&p)), &[dot(&p, &p), 0.0, 0.0, 0.0]);
        assert!(ne < 1e-14 && ce < 1e-14);
        assert!((qnorm(&qunit(&p)) - 1.0).abs() < 1e-15);

        let z90 = qaxis(&[0.0, 0.0, 2.0], std::f64::consts::FRAC_PI_2);
        let r = qrotate(&z90, &[1.0, 0.0, 0.0]);
        assert!(worst(&r, &[0.0, 1.0, 0.0]) < 1e-15);
        assert!(qrotate(&qaxis(&[0.0, 0.0, 0.0], 1.0), &[1.0, 2.0, 3.0])[0].is_finite());
    }

    #[test]
    fn quaternion_slerp() {
        let mut rnd = stream(8);
        let p = [rnd(), rnd(), rnd(), rnd()];
        let q = [rnd(), rnd(), rnd(), rnd()];
        let a = qunit(&p);
        let b = qunit(&q);
        let mid = qslerp(&a, &b, 0.5);
        let nb = scale(&b, -1.0);
        let nb4 = [nb[0], nb[1], nb[2], nb[3]];
        let sl = worst(&qslerp(&a, &b, 0.0), &a)
            .max(worst(&qslerp(&a, &b, 1.0), &b).min(worst(&qslerp(&a, &b, 1.0), &nb4)))
            .max((dot(&mid, &a).abs() - dot(&mid, &b).abs()).abs())
            .max(worst(&qslerp(&a, &a, 0.3), &a))
            .max(worst(&qslerp(&a, &b, 0.5), &qslerp(&a, &nb4, 0.5)));
        assert!(sl < 1e-12, "worst {sl}");
    }

    #[test]
    fn quaternion_matrices() {
        let mut rnd = stream(8);
        let x = (0..4).map(|_| rnd() * 2.0 - 1.0).collect::<Vec<_>>();
        let l = qunit(&[rnd(), rnd(), rnd(), rnd()]);
        let r = qunit(&[rnd(), rnd(), rnd(), rnd()]);
        let lm = qmul(&l, &[x[0], x[1], x[2], x[3]]);
        let rm = qmul(&[x[0], x[1], x[2], x[3]], &r);
        let le = worst(&apply(&qleft(&l), &x), &lm);
        let re = worst(&apply(&qright(&r), &x), &rm);
        let com = worst(
            &matmul(&qleft(&l), &qright(&r)),
            &matmul(&qright(&r), &qleft(&l)),
        );
        let both = worst(
            &apply(&rotation4(&l, &r), &x),
            &qmul(&qmul(&l, &[x[0], x[1], x[2], x[3]]), &r),
        );
        assert!(le.max(re).max(com).max(both) < 1e-14);

        let mut de: f64 = 0.0;
        for _ in 0..20 {
            let a = (rnd() - 0.5) * 9.0;
            let b = (rnd() - 0.5) * 9.0;
            de = de.max(worst(
                &double_rotation(a, b),
                &matmul(&plane_rotation(4, 2, 3, b), &plane_rotation(4, 0, 1, a)),
            ));
        }
        let iso = double_rotation(0.9, 0.9);
        let u = unit(&(0..4).map(|_| rnd() * 2.0 - 1.0).collect::<Vec<_>>());
        let ie = (dot(&u, &apply(&iso, &u)) - 0.9_f64.cos()).abs();
        assert!(de < 1e-12 && ie < 1e-12);
    }

    struct MockLandscape;
    impl LandscapeBand for MockLandscape {
        fn band(&self, t: f64, _f0: f64, f1: f64) -> f64 {
            -60.0 + 50.0 * (t * f1.log2()).sin().abs()
        }
    }

    fn energy_vectors() -> (Vec<f64>, Vec<f64>, Vec<f64>, Vec<f64>) {
        let n = 121;
        let wave = |f: f64, ph: f64| -> Vec<f64> {
            (0..n)
                .map(|i| 0.5 + 0.5 * (i as f64 / 20.0 * f + ph).sin())
                .collect()
        };
        (
            wave(3.0, 0.0),
            wave(5.0, 1.0),
            wave(7.3, 2.0),
            wave(1.0, 0.0),
        )
    }

    #[test]
    fn bands_levels_and_integrals() {
        let (low, mid, high, full) = energy_vectors();
        let e = Energy {
            hz: 20.0,
            low: &low,
            mid: &mid,
            high: &high,
            full: &full,
        };
        let b = bands(&e, None::<&MockLandscape>, 8, 2.0);
        let fine = |f: &dyn Fn(f64) -> f64, a: f64, b: f64| -> f64 {
            let n = 60000;
            let h = (b - a) / n as f64;
            let mut s = 0.0;
            for i in 0..n {
                s += f(a + (i as f64 + 0.5) * h) * h;
            }
            s
        };
        let (mut se, mut me): (f64, f64) = (0.0, 0.0);
        for k in [0, 3, 7] {
            se = se.max((b.sum(k, 0.37, 5.21) - fine(&|t| b.level(k, t), 0.37, 5.21)).abs());
            me = me.max((b.moment(k, 0.37, 5.21) - fine(&|t| t * b.level(k, t), 0.37, 5.21)).abs());
        }
        let lv = b.level(0, 0.025);
        let want = (e.low[0].powi(2) + e.low[1].powi(2)) / 2.0;
        assert_eq!(b.count, 8);
        assert_eq!(b.frames, 121);
        assert_eq!(b.edges.len(), 9);
        assert!((b.edges[0] - 40.0).abs() < 1e-9);
        assert!((b.edges[8] - 8000.0).abs() < 1e-6);
        assert!((lv - want).abs() < 1e-15);
        assert!(se < 1e-8 && me < 1e-8, "sum {se} moment {me}");

        let out = (b.sum(2, -2.0, 0.0) - 2.0 * b.level(2, 0.0)).abs()
            + (b.sum(2, 6.0, 9.0) - 3.0 * b.level(2, 6.0)).abs()
            + (b.moment(2, 6.0, 9.0) - b.level(2, 6.0) * (81.0 - 36.0) / 2.0).abs()
            + (b.moment(2, -2.0, 0.0) + b.level(2, 0.0) * 2.0).abs();
        assert!(out < 1e-12);
        assert_eq!(b.level(2, -5.0), b.level(2, 0.0));
        assert_eq!(b.level(2, 99.0), b.level(2, 6.0));
    }

    #[test]
    fn bands_with_landscape() {
        let (low, mid, high, full) = energy_vectors();
        let e = Energy {
            hz: 20.0,
            low: &low,
            mid: &mid,
            high: &high,
            full: &full,
        };
        let bl = bands(&e, Some(&MockLandscape), 6, 1.0);
        let (mut lo, mut hi): (f64, f64) = (1.0, 0.0);
        for k in 0..6 {
            let mut t = 0.0;
            while t < 6.0 {
                let v = bl.level(k, t);
                lo = lo.min(v);
                hi = hi.max(v);
                t += 0.05;
            }
        }
        assert_eq!(bl.count, 6);
        assert_eq!(lo, 0.0);
        assert_eq!(hi, 1.0);
    }

    #[test]
    fn bands_small_readings() {
        let one = Energy {
            hz: 20.0,
            low: &[0.5],
            mid: &[0.5],
            high: &[0.5],
            full: &[0.5],
        };
        let one_b = bands(&one, None::<&MockLandscape>, 3, 1.0);
        assert!((one_b.sum(0, 1.0, 3.0) - 2.0 * one_b.level(0, 2.0)).abs() < 1e-15);
        assert!((one_b.moment(0, 0.0, 2.0) - 2.0 * one_b.level(0, 0.0)).abs() < 1e-15);

        let none = Energy {
            hz: 20.0,
            low: &[],
            mid: &[],
            high: &[],
            full: &[],
        };
        let none_b = bands(&none, None::<&MockLandscape>, 2, 1.0);
        assert_eq!(none_b.level(0, 1.0), 0.0);
        assert_eq!(none_b.sum(0, 0.0, 1.0), 0.0);
        assert_eq!(none_b.moment(0, 0.0, 1.0), 0.0);

        let lone = Energy {
            hz: 20.0,
            low: &[0.5, 0.7],
            mid: &[0.0, 0.0],
            high: &[0.0, 0.0],
            full: &[0.5, 0.7],
        };
        let lone_b = bands(&lone, None::<&MockLandscape>, 1, 1.0);
        assert_eq!(lone_b.level(0, 0.0), 0.5);
        assert_eq!(lone_b.count, 1);
    }

    #[test]
    fn lane_integrals() {
        let speed_points = [
            LanePoint { t: 1.03, v: 0.4 },
            LanePoint { t: 2.51, v: 2.2 },
            LanePoint { t: 4.07, v: 0.9 },
        ];
        let speed = Lane {
            neutral: 1.0,
            points: &speed_points,
        };
        let plain_points: [LanePoint; 0] = [];
        let plain = Lane {
            neutral: 1.5,
            points: &plain_points,
        };
        let lane = |t: f64| -> f64 {
            let p = &speed_points;
            if t <= p[0].t {
                return p[0].v;
            }
            for i in 1..p.len() {
                if t <= p[i].t {
                    return p[i - 1].v
                        + (p[i].v - p[i - 1].v) * (t - p[i - 1].t) / (p[i].t - p[i - 1].t);
                }
            }
            p[p.len() - 1].v
        };
        let fine = |f: &dyn Fn(f64) -> f64, a: f64, b: f64| -> f64 {
            let n = 60000;
            let h = (b - a) / n as f64;
            let mut s = 0.0;
            for i in 0..n {
                s += f(a + (i as f64 + 0.5) * h) * h;
            }
            s
        };
        let li = (lane_integral(Some(&speed), 0.2, 5.5, 1.0) - fine(&lane, 0.2, 5.5)).abs();
        assert!(li < 1e-8);
        assert_eq!(lane_integral(None, 1.0, 3.0, 0.5), 1.0);
        assert_eq!(lane_integral(Some(&plain), 1.0, 3.0, 1.0), 3.0);
        assert_eq!(lane_integral(Some(&speed), 2.0, 2.0, 1.0), 0.0);
        assert!(
            (lane_integral(Some(&speed), 5.0, 1.0, 1.0)
                + lane_integral(Some(&speed), 1.0, 5.0, 1.0))
            .abs()
                < 1e-15
        );
        assert_eq!(lane_integral(None, 0.0, 2.0, 3.0), 6.0);
    }

    #[test]
    fn band_turns_are_exact() {
        let (low, mid, high, full) = energy_vectors();
        let e = Energy {
            hz: 20.0,
            low: &low,
            mid: &mid,
            high: &high,
            full: &full,
        };
        let b = bands(&e, None::<&MockLandscape>, 8, 2.0);
        let speed_points = [
            LanePoint { t: 1.03, v: 0.4 },
            LanePoint { t: 2.51, v: 2.2 },
            LanePoint { t: 4.07, v: 0.9 },
        ];
        let speed = Lane {
            neutral: 1.0,
            points: &speed_points,
        };
        let lane = |t: f64| -> f64 {
            let p = &speed_points;
            if t <= p[0].t {
                return p[0].v;
            }
            for i in 1..p.len() {
                if t <= p[i].t {
                    return p[i - 1].v
                        + (p[i].v - p[i - 1].v) * (t - p[i - 1].t) / (p[i].t - p[i - 1].t);
                }
            }
            p[p.len() - 1].v
        };
        let fine = |f: &dyn Fn(f64) -> f64, a: f64, b: f64| -> f64 {
            let n = 60000;
            let h = (b - a) / n as f64;
            let mut s = 0.0;
            for i in 0..n {
                s += f(a + (i as f64 + 0.5) * h) * h;
            }
            s
        };
        let t = band_turns(&b, Some(&speed), 0.2, 5.5, 0.3, 1.7, 1.0);
        let mut te: f64 = 0.0;
        for k in [0, 2, 5, 7] {
            te = te.max((t[k] - fine(&|x| lane(x) * (0.3 + 1.7 * b.level(k, x)), 0.2, 5.5)).abs());
        }
        assert!(te < 1e-8, "worst {te}");
        assert_eq!(t.len(), 8);

        // a seek is the played picture
        let whole = band_turns(&b, Some(&speed), 0.4, 5.9, 0.0, 1.0, 1.0);
        let p1 = band_turns(&b, Some(&speed), 0.4, 2.2, 0.0, 1.0, 1.0);
        let p2 = band_turns(&b, Some(&speed), 2.2, 5.9, 0.0, 1.0, 1.0);
        let mut ae: f64 = 0.0;
        for k in 0..8 {
            ae = ae.max((whole[k] - p1[k] - p2[k]).abs());
        }
        assert!(ae < 1e-12);
        let backw = band_turns(&b, Some(&speed), 5.9, 0.4, 0.0, 1.0, 1.0);
        let mut be: f64 = 0.0;
        for k in 0..8 {
            be = be.max((backw[k] + whole[k]).abs());
        }
        assert!(be < 1e-15);
    }

    #[test]
    fn pull_draws_an_angle_home() {
        assert_eq!(pull(2.5, 0.0), 2.5);
        assert_eq!(pull(2.5, 1.0), 0.0);
        assert_eq!(pull(2.5, -1.0), 2.5);
        assert!((pull(4.0 * std::f64::consts::PI, 0.3) - 4.0 * std::f64::consts::PI).abs() < 1e-12);
        assert!(pull(4.0 * std::f64::consts::PI, 0.8).abs() < 1e-12);
        let mut cont: f64 = 0.0;
        let mut bound: f64 = 0.0;
        for h in [0.2, 0.8] {
            let mut prev = pull(-9.0, h);
            let mut a = -9.0;
            while a <= 9.0 {
                let w = pull(a, h);
                cont = cont.max((w - prev).abs());
                prev = w;
                if h > 0.5 {
                    bound = bound.max(w.abs());
                }
                a += 0.001;
            }
        }
        assert!(cont < 0.01);
        assert!(bound < std::f64::consts::FRAC_PI_2);
    }

    fn opts() -> PlanOpts {
        PlanOpts {
            bg: [16, 32, 48],
            palette: vec![
                [255, 255, 255],
                [255, 204, 0],
                [0, 204, 255],
                [255, 68, 136],
                [136, 255, 68],
            ],
            cue: 0.6,
            near: Some(1.0),
            far: Some(-1.0),
            alpha: 1.0,
        }
    }

    #[test]
    fn scene_grows_and_clears() {
        let mut s = Scene::new(1);
        s.point(1.0, 2.0, 3.0, 2.0, 0, 1.0, 0);
        s.point(4.0, 5.0, 6.0, 2.0, 0, 1.0, 0);
        s.point(7.0, 8.0, 9.0, 2.0, 0, 1.0, 0);
        assert_eq!(s.count(), 3);
        assert_eq!(s.geo[0], 1.0);
        assert_eq!(s.geo[8], 7.0);
        assert_eq!(s.z[1], 6.0);
        assert!(s.cap >= 3);
        s.clear();
        assert_eq!(s.count(), 0);
        assert_eq!(Scene::new(1024).cap, 1024);
    }

    #[test]
    fn plan_sorts_far_to_near() {
        let mut s = Scene::new(4);
        let mut rnd = stream(21);
        for _ in 0..300 {
            s.line(
                (rnd() * 400.0) as f32,
                (rnd() * 300.0) as f32,
                (rnd() * 400.0) as f32,
                (rnd() * 300.0) as f32,
                (rnd() * 2.0 - 1.0) as f32,
                (rnd() * 5.0).floor() as u8,
                (0.25 + 0.75 * rnd()) as f32,
                (0.75 + 2.5 * rnd()) as f32,
                if rnd() < 0.2 { 1 } else { 0 },
            );
        }
        for _ in 0..60 {
            s.point(
                (rnd() * 400.0) as f32,
                (rnd() * 300.0) as f32,
                (rnd() * 2.0 - 1.0) as f32,
                (2.0 + 6.0 * rnd()) as f32,
                (rnd() * 5.0).floor() as u8,
                (0.4 + 0.6 * rnd()) as f32,
                if rnd() < 0.2 { 1 } else { 0 },
            );
        }
        let p = plan(&s, &opts());
        assert_eq!(p.count, 360);
        let depth_of = |i: usize| {
            s.layer[i] as i32 * 100 + ((s.z[i] + 1.0) / 2.0 * 32.0).floor().min(31.0) as i32
        };
        let mut sorted = true;
        let mut lines_first = true;
        for k in 1..p.count {
            let a = p.order[k - 1] as usize;
            let b = p.order[k] as usize;
            if depth_of(a) > depth_of(b) {
                sorted = false;
            }
            if depth_of(a) == depth_of(b) && s.kind[a] > s.kind[b] {
                lines_first = false;
            }
        }
        assert!(sorted && lines_first);
    }

    #[test]
    fn plan_colours_and_drops() {
        let mut t = Scene::new(8);
        t.line(0.0, 0.0, 10.0, 0.0, -1.0, 1, 1.0, 2.0, 0);
        t.line(0.0, 0.0, 10.0, 0.0, 1.0, 1, 1.0, 2.0, 0);
        t.line(0.0, 0.0, 9.0, 9.0, 0.0, 0, 0.0, 1.0, 0);
        t.line(0.0, 0.0, 9.0, 9.0, 0.0, 0, 0.01, 1.0, 0);
        t.point(5.0, 5.0, 9.0, 3.0, 2, 7.0, 0);
        t.point(5.0, 5.0, -9.0, 2.0, 0, 1.0, 0);
        t.line(1.0, 1.0, 2.0, 2.0, 0.0, 0, 1.0, 1.0, 0);
        let q = plan(&t, &PlanOpts { cue: 0.8, ..opts() });
        assert_eq!(q.count, 5);

        let mut z = Scene::new(1);
        z.line(0.0, 0.0, 1.0, 1.0, -1.0, 0, 1.0, 1.0, 0);
        let lost = plan(&z, &PlanOpts { cue: 1.0, ..opts() }).count;
        assert_eq!(lost, 0);
    }

    #[test]
    fn instances_match_the_plan() {
        let mut t = Scene::new(8);
        t.line(0.0, 0.0, 10.0, 0.0, -1.0, 1, 1.0, 2.0, 0);
        t.line(0.0, 0.0, 10.0, 0.0, 1.0, 1, 1.0, 2.0, 0);
        t.point(5.0, 5.0, 9.0, 3.0, 2, 1.0, 0);
        let p = plan(&t, &opts());
        let inst = instances(&t, &p);
        assert_eq!(INSTANCE, 13);
        assert_eq!(inst.len(), p.count * 13);
        // the point (kind 1) carries its radius
        let row = p
            .order
            .iter()
            .position(|&i| t.kind[i as usize] == 1)
            .unwrap();
        assert_eq!(inst[row * 13 + 7], 1.0);
        assert_eq!(inst[row * 13 + 8], 3.0);
    }

    #[test]
    fn draw_scene_near_covers_far() {
        let mut x = Scene::new(4);
        x.line(20.0, 50.0, 80.0, 50.0, 0.9, 1, 1.0, 6.0, 0);
        x.line(50.0, 20.0, 50.0, 80.0, -0.9, 2, 1.0, 6.0, 0);
        let mut frame = Frame::new(crate::Size::new(100, 100));
        draw_scene(&mut frame, &x, &PlanOpts { cue: 0.0, ..opts() });
        let px = |x: u32, y: u32| {
            let i = ((y * 100 + x) as usize) * 4;
            [frame.pixels[i], frame.pixels[i + 1], frame.pixels[i + 2]]
        };
        assert_eq!(px(50, 50), [255, 204, 0]);
        assert_eq!(px(50, 30), [0, 204, 255]);
        assert_eq!(px(5, 5), [16, 32, 48]);
    }
}
