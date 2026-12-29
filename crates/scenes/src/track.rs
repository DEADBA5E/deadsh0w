//! The stand-in track the harness plays a scene: 128 BPM, a kick on every
//! beat, hats between, a break from 8 s to 14 s and the drop at 14 s. Pure in
//! `t`, so two runs see the same music.

pub const BPM: f64 = 128.0;
/// The break: the kicks stop here and come back at the drop.
pub const BREAK: (f64, f64) = (8.0, 14.0);

pub fn beat(t: f64) -> f32 {
    (t * BPM / 60.0) as f32
}

/// Bass, mid, treble at `t`, on MilkDrop's scale (near 1 on a steady track).
pub fn levels(t: f64) -> [f32; 3] {
    let phase = (t * BPM / 60.0).fract();
    let off = (t * BPM / 60.0 + 0.5).fract();
    let quiet = t >= BREAK.0 && t < BREAK.1;
    let bass = if quiet {
        0.15
    } else {
        0.35 + 1.9 * (-6.0 * phase).exp()
    };
    let mid = 0.9 + 0.3 * (t * 1.7).sin();
    let treb = 0.4 + 1.2 * (-8.0 * off).exp();
    [bass as f32, mid as f32, treb as f32]
}

/// Nothing playing.
pub fn silence() -> [f32; 3] {
    [0.0; 3]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_kick_lands_on_the_beat_and_stops_for_the_break() {
        let on = levels(60.0 / BPM * 4.0 + 0.005)[0];
        let between = levels(60.0 / BPM * 4.5)[0];
        assert!(on > 2.0 && between < 0.6, "{on} {between}");
        assert!(levels(10.0)[0] < 0.2);
        let after = (0..50).map(|i| levels(14.0 + f64::from(i) * 0.01)[0]);
        assert!(after.fold(0.0, f32::max) > 1.5);
    }
}
