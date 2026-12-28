//! The editor's [`ReadingListing`] and the synthetic readings used as test
//! fixtures.
//!
//! The app's readings come from the real sources in [`crate::sources`] — a cdb
//! library, a rekordbox USB, the deck — each handing back its own parsed
//! `Reading`. The four synthetic tracks here are the mockup's demo tracks and
//! stay as test fixtures only, never the app's source.

use rend3r::{BeatGrid, Energy, HotCue, Moment, MomentKind, Reading};

/// A reading plus its editor metadata.
#[derive(Debug, Clone, PartialEq)]
pub struct ReadingListing {
    pub id: String,
    pub name: String,
    pub bpm: f32,
    pub reading: Reading,
}

/// The mockup's four synthetic tracks, as test fixtures: deterministic
/// analyses with no files and no wall clock. The editor never sources its
/// readings from these.
pub fn synthetic_readings() -> Vec<ReadingListing> {
    vec![
        synthetic_reading("boogie", "Boogie — csquared", 126.0, 1),
        synthetic_reading("queen", "Somebody To Love", 124.0, 2),
        synthetic_reading("m83", "Midnight City", 128.0, 3),
        synthetic_reading("aphex", "Windowlicker", 122.0, 4),
    ]
}

/// A small deterministic LCG, enough to vary each synthetic reading.
struct Lcg(u32);

impl Lcg {
    fn new(seed: u32) -> Self {
        Lcg(seed.wrapping_mul(0x9E37_79B9).wrapping_add(1))
    }

    fn next_f32(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        ((self.0 >> 8) as f32) / 16_777_216.0
    }
}

/// A synthetic reading: an energy series over `duration` seconds, a beat grid,
/// and the drop/build/breakdown/phrase moments, all from one seed.
fn synthetic_reading(id: &str, name: &str, bpm: f32, seed: u32) -> ReadingListing {
    let hz = 20.0;
    let duration = 32.0f32; // enough to cut and render a demo, not a whole track
    let n = (duration * hz) as usize;
    let mut rng = Lcg::new(seed);

    let mut low = Vec::with_capacity(n);
    let mut mid = Vec::with_capacity(n);
    let mut high = Vec::with_capacity(n);
    let mut full = Vec::with_capacity(n);
    let phase = rng.next_f32() * std::f32::consts::TAU;
    for i in 0..n {
        let t = i as f32 / hz;
        let swing = (t * 0.7 + phase).sin().abs();
        low.push((0.25 + 0.35 * swing + 0.1 * rng.next_f32()).clamp(0.0, 1.0));
        mid.push(
            (0.35 + 0.4 * (t * 1.3 + phase).sin().abs() + 0.1 * rng.next_f32()).clamp(0.0, 1.0),
        );
        let spark = (t * 2.1 + phase).sin().abs().powf(3.0);
        high.push((0.1 + 0.5 * spark + 0.08 * rng.next_f32()).clamp(0.0, 1.0));
        full.push(
            (0.3 * low[i] + 0.4 * mid[i] + 0.3 * high[i] + 0.1 * rng.next_f32()).clamp(0.0, 1.0),
        );
    }

    let beat = 60.0 / bpm;
    let beats: Vec<f32> = (0..)
        .map(|i| i as f32 * beat)
        .take_while(|&t| t <= duration)
        .collect();

    let mut moments = vec![
        Moment {
            kind: MomentKind::Phrase,
            time: 0.0,
        },
        Moment {
            kind: MomentKind::Build,
            time: duration * 0.3,
        },
        Moment {
            kind: MomentKind::Drop,
            time: duration * 0.42,
        },
        Moment {
            kind: MomentKind::Breakdown,
            time: duration * 0.68,
        },
        Moment {
            kind: MomentKind::Drop,
            time: duration * 0.86,
        },
    ];
    for m in &mut moments {
        m.time = (m.time / beat).round() * beat; // land on the grid
    }

    let hot_cues = vec![
        HotCue {
            label: "A".to_string(),
            time: 0.0,
        },
        HotCue {
            label: "drop".to_string(),
            time: moments[2].time,
        },
        HotCue {
            label: "break".to_string(),
            time: moments[3].time,
        },
    ];

    ReadingListing {
        id: id.to_string(),
        name: name.to_string(),
        bpm,
        reading: Reading {
            energy: Energy {
                hz,
                low,
                mid,
                high,
                full,
            },
            moments,
            hot_cues,
            beat_grid: BeatGrid { bpm, beats },
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synthetic_readings_are_the_mockups_four_tracks() {
        let rs = synthetic_readings();
        assert_eq!(rs.len(), 4);
        assert_eq!(rs[0].name, "Boogie — csquared");
        assert_eq!(rs[1].name, "Somebody To Love");
        assert_eq!(rs[2].name, "Midnight City");
        assert_eq!(rs[3].name, "Windowlicker");
    }

    #[test]
    fn every_synthetic_reading_has_energy_moments_and_a_beat_grid() {
        for r in synthetic_readings() {
            assert_eq!(r.reading.energy.hz, 20.0);
            assert_eq!(r.reading.energy.low.len(), r.reading.energy.mid.len());
            assert!(!r.reading.energy.low.is_empty());
            assert!(!r.reading.moments.is_empty());
            assert!(!r.reading.beat_grid.beats.is_empty());
            assert_eq!(r.reading.beat_grid.bpm, r.bpm);
        }
    }

    #[test]
    fn synthetic_readings_are_deterministic() {
        let a = synthetic_readings();
        let b = synthetic_readings();
        assert_eq!(a, b);
    }
}
