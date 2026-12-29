//! The pure part of the tracker: grid math, snapping, playhead smoothing,
//! crossing detection and the waveform column look. No egui in here.

use crate::HotCue;

/// How long the playhead coasts on its own after the last position update.
pub const COAST_S: f64 = 1.0;
/// A forward step longer than this many beats is a jump: nothing in it fires.
pub const JUMP_BEATS: f64 = 2.0;
/// The grid anchor only moves when a new reading disagrees by more than this.
pub const ANCHOR_TOL_MS: f64 = 4.0;

/// The beat grid of one track, in track time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    /// Time of beat 1, in track ms (can be slightly negative).
    pub anchor_ms: f64,
    /// Length of one beat, in track ms.
    pub beat_ms: f64,
}

impl Grid {
    /// Track time of a 1-based beat.
    pub fn time_of(&self, beat: u32) -> f64 {
        self.anchor_ms + (f64::from(beat) - 1.0) * self.beat_ms
    }

    /// Fractional 1-based beat at a track time (beat 1 starts at 1.0).
    pub fn beat_at(&self, ms: f64) -> f64 {
        (ms - self.anchor_ms) / self.beat_ms + 1.0
    }

    /// The nearest beat to a track time, never below beat 1 and never past the
    /// last beat that starts inside `duration_ms` (0 = no upper bound).
    pub fn snap(&self, ms: f64, duration_ms: u32) -> u32 {
        let mut beat = self.beat_at(ms).round().max(1.0);
        if duration_ms > 0 {
            let last = self.beat_at(f64::from(duration_ms)).floor().max(1.0);
            beat = beat.min(last);
        }
        beat as u32
    }

    /// 1-based bar and beat-in-bar (4/4) of a beat.
    pub fn bar_of(beat: u32) -> (u32, u32) {
        let b = beat.max(1) - 1;
        (b / 4 + 1, b % 4 + 1)
    }
}

/// Beat length in track ms from the effective bpm and the playback rate.
pub fn beat_ms(bpm: f32, tempo: f32) -> Option<f64> {
    let tempo = if tempo > 0.0 { tempo } else { 1.0 };
    let track_bpm = f64::from(bpm) / f64::from(tempo);
    (track_bpm.is_finite() && track_bpm > 20.0).then_some(60_000.0 / track_bpm)
}

/// Beat length from two rekordbox cues that know their beats (the furthest
/// apart): exact where the bpm/tempo quotient is only rounded.
pub fn beat_ms_from_hot(hot: &[HotCue]) -> Option<f64> {
    let known = || hot.iter().filter(|c| c.beat > 0);
    let first = known().min_by_key(|c| c.beat)?;
    let last = known().max_by_key(|c| c.beat)?;
    if last.beat - first.beat < 4 || last.time_ms <= first.time_ms {
        return None;
    }
    let ms = f64::from(last.time_ms - first.time_ms) / f64::from(last.beat - first.beat);
    (200.0..3000.0).contains(&ms).then_some(ms)
}

/// Keep the held beat length while a new reading agrees with it to rounding,
/// so pitch-fader noise in bpm/tempo does not breathe the grid.
pub fn hold_beat_ms(held: Option<f64>, seen: f64) -> f64 {
    match held {
        Some(h) if ((seen - h) / h).abs() < 0.0005 => h,
        _ => seen,
    }
}

/// Beat 1 from a rekordbox cue that knows its beat: exact, so preferred.
pub fn anchor_from_hot(hot: &[HotCue], beat_ms: f64) -> Option<f64> {
    hot.iter()
        .find(|c| c.beat > 0)
        .map(|c| f64::from(c.time_ms) - (f64::from(c.beat) - 1.0) * beat_ms)
}

/// Beat 1 from the playhead: `position - (beat-1) * beat_ms`. The position is
/// somewhere inside the beat, so this reads late by up to one beat.
pub fn anchor_from_head(position_ms: u32, beat: u32, beat_ms: f64) -> Option<f64> {
    (beat > 0).then(|| f64::from(position_ms) - (f64::from(beat) - 1.0) * beat_ms)
}

/// Hold the anchor steady against playhead readings. A reading is late by
/// `0..beat_ms`, so the earliest one seen is the best: move down when a reading
/// is earlier, start over when one cannot belong to the held grid at all.
pub fn hold_anchor(held: Option<f64>, seen: f64, beat_ms: f64) -> f64 {
    match held {
        None => seen,
        Some(h) if seen < h - ANCHOR_TOL_MS => seen,
        Some(h) if seen > h + beat_ms + ANCHOR_TOL_MS => seen,
        Some(h) => h,
    }
}

/// Did the playhead cross `cue_ms` going from `prev` to `cur`? Backwards never
/// fires (and so re-arms); a forward step over `max_jump_ms` is a seek.
pub fn crossed(prev_ms: f64, cur_ms: f64, cue_ms: f64, max_jump_ms: f64) -> bool {
    cur_ms > prev_ms && cur_ms - prev_ms <= max_jump_ms && prev_ms < cue_ms && cue_ms <= cur_ms
}

/// Smooth playhead between position updates that arrive at 10-30 Hz.
#[derive(Clone, Copy, Debug, Default)]
pub struct Playhead {
    base_ms: f64,
    base_t: f64,
    heard_t: f64,
    tempo: f64,
    /// A small change of rate that closes the last disagreement with the deck
    /// over the next `GLIDE_S`, so the picture never steps.
    trim: f64,
    playing: bool,
    sample: Option<(u32, bool)>,
}

/// How long a small disagreement with the deck takes to close.
const GLIDE_S: f64 = 0.5;

impl Playhead {
    /// Give it the latest reading every frame; only a changed one counts.
    pub fn feed(&mut self, position_ms: u32, playing: bool, tempo: f32, now: f64) {
        let tempo = if tempo > 0.0 { f64::from(tempo) } else { 1.0 };
        if self.sample == Some((position_ms, playing)) {
            self.tempo = tempo;
            return;
        }
        let predicted = self.at(now);
        let fresh = f64::from(position_ms);
        let err = fresh - predicted;
        // a small disagreement is clock jitter: glide toward it instead of
        // jumping, by running a touch fast or slow, and never backwards
        let glide = self.sample.is_some() && self.playing && playing && err.abs() < 120.0;
        self.base_ms = if glide { predicted } else { fresh };
        self.trim = if glide {
            (err / (GLIDE_S * 1000.0)).clamp(-0.5 * tempo, 0.5)
        } else {
            0.0
        };
        self.base_t = now;
        self.heard_t = now;
        self.tempo = tempo;
        self.playing = playing;
        self.sample = Some((position_ms, playing));
    }

    /// Track position in ms at `now`.
    pub fn at(&self, now: f64) -> f64 {
        if !self.playing {
            return self.base_ms;
        }
        let run = (now.min(self.heard_t + COAST_S) - self.base_t).max(0.0);
        self.base_ms + run * 1000.0 * self.tempo + run.min(GLIDE_S) * 1000.0 * self.trim
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// The grid a track's own beat times give: beat 1 where the first beat is,
/// beats as long as they average over the track. `None` under two beats.
pub fn grid_from_beats(beats: &[u32]) -> Option<Grid> {
    let (first, last) = (*beats.first()?, *beats.last()?);
    (beats.len() > 1 && last > first).then(|| Grid {
        anchor_ms: f64::from(first),
        beat_ms: f64::from(last - first) / (beats.len() - 1) as f64,
    })
}

/// The loudest channel value in a waveform (at least 1), the height scale.
pub fn loudest(columns: &[[u8; 3]]) -> u8 {
    columns
        .iter()
        .map(|c| c[0].max(c[1]).max(c[2]))
        .max()
        .unwrap_or(1)
        .max(1)
}

/// One waveform column as the web draws it: height is the strongest channel
/// over the loudest in the track, color is the triple scaled so its strongest
/// channel is 255. `None` for silence.
pub fn column_look(col: [u8; 3], loudest: u8) -> Option<(f32, [u8; 3])> {
    let top = col[0].max(col[1]).max(col[2]);
    if top == 0 {
        return None;
    }
    let shade = |v: u8| ((f32::from(v) / f32::from(top)) * 255.0).round() as u8;
    Some((
        f32::from(top) / f32::from(loudest.max(1)),
        [shade(col[0]), shade(col[1]), shade(col[2])],
    ))
}

/// Default zoom: about 16 bars along a lane `len_pt` long.
pub fn default_ms_per_pt(beat_ms: Option<f64>, len_pt: f32) -> f32 {
    let span = beat_ms.map_or(32_000.0, |b| b * 64.0);
    (span / f64::from(len_pt.max(1.0))) as f32
}

/// `m:ss.t`
pub fn clock(ms: f64) -> String {
    let tenths = (ms.max(0.0) / 100.0).floor() as u64;
    format!("{}:{:02}.{}", tenths / 600, (tenths / 10) % 60, tenths % 10)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_comes_from_the_tracks_own_beats() {
        let beats: Vec<u32> = (0..64).map(|i| 60 + i * 500).collect();
        let g = grid_from_beats(&beats).unwrap();
        assert_eq!(g.anchor_ms, 60.0);
        assert_eq!(g.beat_ms, 500.0);
        assert_eq!(g.time_of(65), 32060.0);
        assert!(grid_from_beats(&[]).is_none());
        assert!(grid_from_beats(&[60]).is_none());
    }

    fn hot(time_ms: u32, beat: u32) -> HotCue {
        HotCue {
            time_ms,
            beat,
            hot: "A".into(),
            name: String::new(),
            color: String::new(),
        }
    }

    #[test]
    fn live_example_grid() {
        // bpm 125.004 at +4.17% is a 120 bpm track; hot cue beat 65 at 32060 ms
        let b = beat_ms(125.004, 1.0417).unwrap();
        assert!((b - 500.0).abs() < 0.01, "{b}");
        let anchor = anchor_from_hot(&[hot(32060, 65)], b).unwrap();
        assert!((anchor - 60.0).abs() < 1.0, "{anchor}");
        let g = Grid {
            anchor_ms: 60.0,
            beat_ms: 500.0,
        };
        assert_eq!(g.time_of(1), 60.0);
        assert_eq!(g.time_of(65), 32060.0);
        assert!((g.beat_at(32060.0) - 65.0).abs() < 1e-9);
    }

    #[test]
    fn beat_length_from_cues_and_held() {
        assert_eq!(
            beat_ms_from_hot(&[hot(32060, 65), hot(60, 1), hot(16060, 33)]),
            Some(500.0)
        );
        assert_eq!(beat_ms_from_hot(&[hot(32060, 65)]), None);
        assert_eq!(beat_ms_from_hot(&[hot(32060, 0), hot(100, 0)]), None);
        assert_eq!(hold_beat_ms(None, 500.0), 500.0);
        assert_eq!(hold_beat_ms(Some(500.0), 500.01), 500.0);
        assert_eq!(hold_beat_ms(Some(500.0), 468.75), 468.75);
    }

    #[test]
    fn beat_ms_needs_a_tempo() {
        assert!(beat_ms(0.0, 1.0).is_none());
        assert!(beat_ms(f32::NAN, 1.0).is_none());
        assert_eq!(beat_ms(120.0, 0.0), Some(500.0));
    }

    #[test]
    fn snap_to_nearest_beat_in_range() {
        let g = Grid {
            anchor_ms: 60.0,
            beat_ms: 500.0,
        };
        assert_eq!(g.snap(60.0, 0), 1);
        assert_eq!(g.snap(300.0, 0), 1);
        assert_eq!(g.snap(320.0, 0), 2);
        assert_eq!(g.snap(-5000.0, 0), 1);
        assert_eq!(g.snap(32100.0, 0), 65);
        // a 10 s track: beats start at 60, 560, .. 9560 (beat 20)
        assert_eq!(g.snap(99_000.0, 10_000), 20);
    }

    #[test]
    fn bars() {
        assert_eq!(Grid::bar_of(1), (1, 1));
        assert_eq!(Grid::bar_of(4), (1, 4));
        assert_eq!(Grid::bar_of(5), (2, 1));
        assert_eq!(Grid::bar_of(65), (17, 1));
    }

    #[test]
    fn anchor_holds_then_improves() {
        // readings arrive late by 0..beat: keep the earliest
        let mut held = None;
        for seen in [400.0, 250.0, 300.0, 62.0, 63.5, 480.0, 61.0] {
            held = Some(hold_anchor(held, seen, 500.0));
        }
        assert_eq!(held, Some(62.0));
        // a reading the grid cannot explain starts over
        assert_eq!(hold_anchor(Some(62.0), 900.0, 500.0), 900.0);
        assert_eq!(hold_anchor(Some(62.0), 20.0, 500.0), 20.0);
    }

    #[test]
    fn anchor_from_playhead() {
        assert_eq!(anchor_from_head(32060, 65, 500.0), Some(60.0));
        assert_eq!(anchor_from_head(32060, 0, 500.0), None);
    }

    #[test]
    fn crossing() {
        let jump = 1000.0;
        assert!(crossed(900.0, 1010.0, 1000.0, jump));
        assert!(crossed(900.0, 1000.0, 1000.0, jump));
        // already on it: fired by the step that arrived there
        assert!(!crossed(1000.0, 1050.0, 1000.0, jump));
        // not reached
        assert!(!crossed(900.0, 990.0, 1000.0, jump));
        // backwards
        assert!(!crossed(1100.0, 900.0, 1000.0, jump));
        // a jump over it
        assert!(!crossed(0.0, 5000.0, 1000.0, jump));
    }

    #[test]
    fn playhead_interpolates_and_coasts() {
        let mut p = Playhead::default();
        p.feed(1000, true, 1.0417, 10.0);
        assert!((p.at(10.0) - 1000.0).abs() < 1e-6);
        assert!((p.at(10.1) - 1104.17).abs() < 0.01);
        // the same sample again changes nothing
        p.feed(1000, true, 1.0417, 10.05);
        assert!((p.at(10.1) - 1104.17).abs() < 0.01);
        // no updates: stops after the coast
        assert!((p.at(20.0) - (1000.0 + 1041.7)).abs() < 0.01);
    }

    #[test]
    fn playhead_slews_small_errors_and_jumps_big_ones() {
        let mut p = Playhead::default();
        p.feed(1000, true, 1.0, 0.0);
        // predicted 1100 at t=0.1, told 1108: no step now, the 8 ms closes
        // over the next half second
        p.feed(1108, true, 1.0, 0.1);
        assert!((p.at(0.1) - 1100.0).abs() < 1e-6);
        assert!((p.at(0.35) - (1350.0 + 4.0)).abs() < 1e-6);
        assert!((p.at(0.6) - (1600.0 + 8.0)).abs() < 1e-6);
        // told it is behind: it slows, and never runs backwards
        let mut q = Playhead::default();
        q.feed(1000, true, 1.0, 0.0);
        q.feed(1010, true, 1.0, 0.1);
        assert!(q.at(0.1) < q.at(0.11) && q.at(0.5) < q.at(0.51));
        // a seek lands exactly
        p.feed(90_000, true, 1.0, 0.3);
        assert!((p.at(0.3) - 90_000.0).abs() < 1e-6);
        // paused holds
        p.feed(90_010, false, 1.0, 0.4);
        assert!((p.at(5.0) - 90_010.0).abs() < 1e-6);
    }

    #[test]
    fn column_matches_the_web_waveform() {
        assert_eq!(column_look([0, 0, 0], 200), None);
        let (h, c) = column_look([100, 50, 25], 200).unwrap();
        assert!((h - 0.5).abs() < 1e-6);
        assert_eq!(c, [255, 128, 64]);
        assert_eq!(loudest(&[[1, 2, 3], [9, 200, 4]]), 200);
        assert_eq!(loudest(&[]), 1);
    }

    #[test]
    fn default_zoom_is_sixteen_bars() {
        // 64 beats of 500 ms over 640 pt
        assert_eq!(default_ms_per_pt(Some(500.0), 640.0), 50.0);
        assert_eq!(default_ms_per_pt(None, 320.0), 100.0);
    }

    #[test]
    fn clocks() {
        assert_eq!(clock(0.0), "0:00.0");
        assert_eq!(clock(32_060.0), "0:32.0");
        assert_eq!(clock(83_450.0), "1:23.4");
    }
}
