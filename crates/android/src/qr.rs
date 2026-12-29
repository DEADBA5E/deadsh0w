//! The QR code of the tracker's address, in a corner of the output. V1Z's
//! page draws its own, but here that page only draws the cuts, so the code is
//! a layer of its own.

use render::LayerSlot;
use std::sync::Arc;

const FRAME: (u32, u32) = (1920, 1080);
/// The code's side, quiet zone included, and its gap from the frame's edge.
const SIDE: u32 = 232;
const INSET: u32 = 40;

pub struct Qr {
    pub slot: Arc<LayerSlot>,
    shown: Option<String>,
}

impl Qr {
    pub fn new() -> Self {
        Self {
            slot: LayerSlot::new(),
            shown: None,
        }
    }

    /// Show the code of `url`, or nothing: drawn again only when that changes.
    pub fn tend(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, url: Option<&str>) {
        if self.shown.as_deref() == url {
            return;
        }
        self.shown = url.map(str::to_owned);
        let Some(pixels) = url.and_then(picture) else {
            return self.slot.clear();
        };
        let extent = wgpu::Extent3d {
            width: FRAME.0,
            height: FRAME.1,
            depth_or_array_layers: 1,
        };
        let _ = self.slot.publish(
            device,
            queue,
            extent,
            wgpu::TextureFormat::Rgba8Unorm,
            |_, texture| {
                queue.write_texture(
                    texture.as_image_copy(),
                    &pixels,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(FRAME.0 * 4),
                        rows_per_image: None,
                    },
                    extent,
                );
            },
        );
    }
}

/// A clear frame with the code, black on white, at its bottom right.
fn picture(url: &str) -> Option<Vec<u8>> {
    let code = qrcode::QrCode::new(url.as_bytes()).ok()?;
    let n = code.width() as u32;
    let colors = code.to_colors();
    // whole pixels a module, with a quiet zone of four modules
    let scale = (SIDE / (n + 8)).max(1);
    let side = (n + 8) * scale;
    let (x0, y0) = (FRAME.0 - INSET - side, FRAME.1 - INSET - side);
    let mut out = vec![0u8; (FRAME.0 * FRAME.1 * 4) as usize];
    for y in 0..side {
        for x in 0..side {
            let (mx, my) = ((x / scale).wrapping_sub(4), (y / scale).wrapping_sub(4));
            let dark = mx < n && my < n && colors[(my * n + mx) as usize] == qrcode::Color::Dark;
            let at = (((y0 + y) * FRAME.0 + x0 + x) * 4) as usize;
            let v = if dark { 0 } else { 255 };
            out[at..at + 4].copy_from_slice(&[v, v, v, 255]);
        }
    }
    Some(out)
}
