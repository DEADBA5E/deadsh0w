//! The QR code of the tracker's address, as a clear RGBA frame: black on
//! white, at the output's bottom right. The android crate holds this frame's
//! `render::LayerSlot`; the pixels themselves are pure and host-testable.

/// The code's side, quiet zone included, and its gap from the frame's edge.
const SIDE: u32 = 232;
const INSET: u32 = 40;

/// A clear frame of `frame` with the code of `url`, black on white, at its
/// bottom right. `None` when the code cannot be made or the frame is too
/// small to hold it.
pub fn picture(url: &str, frame: (u32, u32)) -> Option<Vec<u8>> {
    let code = qrcode::QrCode::new(url.as_bytes()).ok()?;
    let n = code.width() as u32;
    let colors = code.to_colors();
    // whole pixels a module, with a quiet zone of four modules
    let scale = (SIDE / (n + 8)).max(1);
    let side = (n + 8) * scale;
    if frame.0 <= INSET + side || frame.1 <= INSET + side {
        return None;
    }
    let (x0, y0) = (frame.0 - INSET - side, frame.1 - INSET - side);
    let mut out = vec![0u8; (frame.0 * frame.1 * 4) as usize];
    for y in 0..side {
        for x in 0..side {
            let (mx, my) = ((x / scale).wrapping_sub(4), (y / scale).wrapping_sub(4));
            let dark = mx < n && my < n && colors[(my * n + mx) as usize] == qrcode::Color::Dark;
            let at = (((y0 + y) * frame.0 + x0 + x) * 4) as usize;
            let v = if dark { 0 } else { 255 };
            out[at..at + 4].copy_from_slice(&[v, v, v, 255]);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: (u32, u32) = (1920, 1080);

    #[test]
    fn a_code_draws_in_the_bottom_right_corner() {
        let px = picture("http://droid:8790/tracker", FRAME).expect("a QR can be made");
        assert_eq!(px.len(), (FRAME.0 * FRAME.1 * 4) as usize);
        let at = |x: u32, y: u32| -> (u8, u8, u8, u8) {
            let i = ((y * FRAME.0 + x) * 4) as usize;
            (px[i], px[i + 1], px[i + 2], px[i + 3])
        };
        // outside the code box the frame is clear (transparent)
        assert_eq!(at(0, 0), (0, 0, 0, 0));
        // the bottom-right corner holds the code: dark and light modules
        let mut dark = 0;
        let mut light = 0;
        for y in (FRAME.1 - 300)..FRAME.1 {
            for x in (FRAME.0 - 300)..FRAME.0 {
                match at(x, y) {
                    (0, 0, 0, _) => dark += 1,
                    (255, 255, 255, _) => light += 1,
                    _ => {}
                }
            }
        }
        assert!(dark > 0 && light > 0, "the code has dark and light modules");
    }

    #[test]
    fn the_same_url_is_deterministic() {
        assert_eq!(picture("abc", FRAME), picture("abc", FRAME));
        assert_ne!(picture("abc", FRAME), picture("abd", FRAME));
    }

    #[test]
    fn too_much_data_is_no_frame() {
        assert!(picture(&"x".repeat(10_000), FRAME).is_none());
    }

    #[test]
    fn a_small_frame_is_no_code() {
        assert!(picture("abc", (10, 10)).is_none());
        assert!(picture("abc", (300, 10)).is_none());
        assert!(picture("abc", (300, 300)).is_some());
    }
}
