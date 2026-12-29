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

/// The mid band's level at `t`.
pub(crate) fn mid_at(reading: &Reading, t: f32) -> f32 {
    band_at(&reading.energy.mid, reading.energy.hz, t)
}

/// The full-range level at `t`.
pub(crate) fn full_at(reading: &Reading, t: f32) -> f32 {
    band_at(&reading.energy.full, reading.energy.hz, t)
}

/// A reading with a kick on every beat, for the vizzes' tests.
#[cfg(test)]
pub(crate) fn test_reading() -> Reading {
    use crate::model::{BeatGrid, Energy};
    let hz = 20.0;
    let n = 1200;
    let beat = |i: usize| (i as f32 / hz) % 0.5;
    Reading {
        energy: Energy {
            hz,
            low: (0..n).map(|i| 0.9 * (-beat(i) * 6.0).exp()).collect(),
            mid: (0..n)
                .map(|i| 0.4 + 0.2 * (i as f32 / 40.0).sin())
                .collect(),
            high: (0..n).map(|i| 0.5 + 0.3 * (i as f32 / 9.0).sin()).collect(),
            full: (0..n).map(|i| 0.4 + 0.4 * (-beat(i) * 4.0).exp()).collect(),
        },
        moments: vec![Moment {
            kind: MomentKind::Drop,
            time: 4.0,
        }],
        hot_cues: vec![],
        beat_grid: BeatGrid {
            bpm: 120.0,
            beats: (0..120).map(|i| i as f32 * 0.5).collect(),
        },
    }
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
