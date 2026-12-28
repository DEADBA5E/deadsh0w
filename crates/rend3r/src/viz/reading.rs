//! Shared reading access for the vizzes: band interpolation, moment and beat
//! detection. Everything here is pure in `t` — the same reading and `t` give
//! the same answer — so the stateful vizzes stay deterministic.

use crate::model::{Moment, MomentKind, Reading};

/// Linear-interpolate a band at `t`; clamps past the end and into `[0, 1]`.
pub(crate) fn band_at(series: &[f32], hz: f32, t: f32) -> f32 {
    if series.is_empty() || hz <= 0.0 {
        return 0.0;
    }
    let pos = t * hz;
    let i = pos as usize;
    let frac = pos - i as f32;
    let a = series
        .get(i)
        .copied()
        .unwrap_or_else(|| *series.last().unwrap());
    let b = series.get(i + 1).copied().unwrap_or(a);
    (a + (b - a) * frac).clamp(0.0, 1.0)
}

/// The low band's level at `t`.
pub(crate) fn low_at(reading: &Reading, t: f32) -> f32 {
    band_at(&reading.energy.low, reading.energy.hz, t)
}

/// The high band's level at `t`.
pub(crate) fn high_at(reading: &Reading, t: f32) -> f32 {
    band_at(&reading.energy.high, reading.energy.hz, t)
}

/// How many beats land in `(a, b]`.
pub(crate) fn beats_in(reading: &Reading, a: f32, b: f32) -> usize {
    if b <= a {
        return 0;
    }
    reading
        .beat_grid
        .beats
        .iter()
        .filter(|&&t| t > a && t <= b)
        .count()
}

/// How many moments of `kind` land in `(a, b]`.
pub(crate) fn moments_in(reading: &Reading, kind: MomentKind, a: f32, b: f32) -> usize {
    if b <= a {
        return 0;
    }
    reading
        .moments
        .iter()
        .filter(|m| m.kind == kind && m.time > a && m.time <= b)
        .count()
}

/// How many drops have landed by `t` (a per-section seed for re-seeding).
pub(crate) fn drops_before(reading: &Reading, t: f32) -> usize {
    reading
        .moments
        .iter()
        .filter(|m| m.kind == MomentKind::Drop && m.time <= t)
        .count()
}

/// A pulse that anticipates each moment for two seconds and decays for four.
pub(crate) fn moment_pulse(moments: &[Moment], t: f32) -> f32 {
    let mut best = 0.0_f32;
    for m in moments {
        let lead = if t <= m.time {
            m.time - t
        } else {
            (t - m.time) * 0.5
        };
        let v = (1.0 - lead / 2.0).clamp(0.0, 1.0);
        best = best.max(v);
    }
    best
}
