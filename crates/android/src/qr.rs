//! The QR code of the tracker's address, in a corner of the output. V1Z's
//! page draws its own, but here that page only draws the cuts, so the code is
//! a layer of its own.

use render::LayerSlot;
use std::sync::Arc;

/// The code's side, quiet zone included, and its gap from the frame's edge.
const SIDE: u32 = 232;
const INSET: u32 = 40;

pub struct Qr {
    pub slot: Arc<LayerSlot>,
    shown: Option<(String, (u32, u32))>,
}

impl Qr {
    pub fn new() -> Self {
        Self {
            slot: LayerSlot::new(),
            shown: None,
        }
    }

    /// Show the code of `url`, or nothing, at the compositor's `frame` size:
    /// drawn again only when either changes.
    pub fn tend(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        url: Option<&str>,
        frame: (u32, u32),
    ) {
        let url = url.unwrap_or("");
        if self
            .shown
            .as_ref()
            .is_some_and(|(u, f)| u.as_str() == url && *f == frame)
        {
            return;
        }
        self.shown = Some((url.to_owned(), frame));
        let Some(pixels) = picture(url, frame) else {
            return self.slot.clear();
        };
        let extent = wgpu::Extent3d {
            width: frame.0,
            height: frame.1,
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
                        bytes_per_row: Some(frame.0 * 4),
                        rows_per_image: None,
                    },
                    extent,
                );
            },
        );
    }
}

/// A clear frame with the code, black on white, at its bottom right.
fn picture(url: &str, frame: (u32, u32)) -> Option<Vec<u8>> {
    droid::qr::picture(url, frame)
}
