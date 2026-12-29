//! The endless Mandelbrot zoom: [`advance`] multiplies the zoom each frame by
//! a factor that rides the bass, and resets to 1 before f32 precision runs
//! out. The caller hides the reset with a crossfade (the `fade` uniform) and
//! the kick on the beat.

/// The deepest zoom f32 can still draw. Around here the plane window is a few
/// parts in 1e5 of the center point, and the boundary detail the shader adds
/// washes out into f32's ~7 significant digits.
pub const MAX_ZOOM: f32 = 262_144.0; // 2^18

/// One frame's step of the zoom. `bass` is 0..1 (the band MilkDrop hears);
/// `dt` is the frame time in seconds. Returns the next zoom and whether it
/// reset (so the caller can start the crossfade).
pub fn advance(zoom: f32, bass: f32, dt: f32) -> (f32, bool) {
    let bass = bass.clamp(0.0, 1.0);
    let dt = dt.max(0.0);
    // 0.35 at rest to 2.25 with the bass pegged: a kick picks the zoom up.
    let speed = 0.35 + 1.9 * bass;
    let next = zoom * (speed * dt).exp();
    if next >= MAX_ZOOM {
        (1.0, true)
    } else {
        (next.max(1.0), false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grows_and_resets_at_the_limit() {
        let mut zoom = 1.0f32;
        let mut resets = 0;
        for _ in 0..200_000 {
            let (next, reset) = advance(zoom, 1.0, 1.0 / 60.0);
            if reset {
                resets += 1;
                assert_eq!(next, 1.0, "a reset starts over at the widest");
                assert!(zoom >= 0.9 * MAX_ZOOM, "it only resets near the limit");
                if resets >= 3 {
                    break;
                }
            } else {
                assert!(next > zoom, "the zoom only ever deepens");
                assert!(next < MAX_ZOOM, "it never passes the limit");
            }
            zoom = next;
        }
        assert!(resets >= 3, "an endless zoom resets again and again");
    }

    #[test]
    fn rests_slow_and_never_reverses() {
        let (rest, _) = advance(1.0, 0.0, 1.0 / 60.0);
        let (hot, _) = advance(1.0, 1.0, 1.0 / 60.0);
        assert!(hot > rest, "the bass speeds the zoom up");
        assert!(rest > 1.0);
    }

    #[test]
    fn clamps_bad_inputs() {
        assert_eq!(
            advance(10.0, -1.0, 1.0 / 60.0).0,
            advance(10.0, 0.0, 1.0 / 60.0).0
        );
        assert_eq!(advance(10.0, 1.0, -5.0), (10.0, false));
    }
}
