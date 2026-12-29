//! V1Z's cuts are JavaScript, and Android's WebView is the engine that runs
//! them: `MainActivity` draws V1Z's display page on a display nobody sees and
//! hands every frame of it here. The render loop lays the newest one over
//! MilkDrop, so a cut is in everything the renderer puts out.

use render::LayerSlot;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

struct Frame {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

static NEWEST: Mutex<Option<Frame>> = Mutex::new(None);
/// The page's frames carry real alpha (seen once, believed from then on).
static ALPHA: AtomicBool = AtomicBool::new(false);

/// `MainActivity.cut(ByteBuffer pixels, int width, int height, int stride)`.
#[unsafe(no_mangle)]
extern "system" fn Java_com_deadguild_deadsh0w_MainActivity_cut(
    env: *mut jni_sys::JNIEnv,
    _this: *mut c_void,
    pixels: jni_sys::jobject,
    width: i32,
    height: i32,
    stride: i32,
) {
    let (Ok(w), Ok(h), Ok(stride)) = (
        usize::try_from(width),
        usize::try_from(height),
        usize::try_from(stride),
    ) else {
        return;
    };
    if env.is_null() || pixels.is_null() || w == 0 || h == 0 || stride < w * 4 {
        return;
    }
    // ! Safety: the buffer is the image plane Java holds open for the length of this call.
    let rows = unsafe {
        let (Some(address), Some(capacity)) = (
            (**env).GetDirectBufferAddress,
            (**env).GetDirectBufferCapacity,
        ) else {
            return;
        };
        let (at, len) = (address(env, pixels), capacity(env, pixels));
        if at.is_null() || len < 0 || (len as usize) < stride * (h - 1) + w * 4 {
            return;
        }
        std::slice::from_raw_parts(at.cast::<u8>(), len as usize)
    };
    let mut frame = NEWEST
        .lock()
        .unwrap()
        .take()
        .filter(|f| f.pixels.len() == w * h * 4)
        .unwrap_or_else(|| Frame {
            width: 0,
            height: 0,
            pixels: vec![0; w * h * 4],
        });
    (frame.width, frame.height) = (w as u32, h as u32);
    for (y, out) in frame.pixels.chunks_exact_mut(w * 4).enumerate() {
        out.copy_from_slice(&rows[y * stride..y * stride + w * 4]);
    }
    *NEWEST.lock().unwrap() = Some(frame);
}

pub struct WebCuts {
    pub slot: Arc<LayerSlot>,
}

impl WebCuts {
    pub fn new() -> Self {
        Self {
            slot: LayerSlot::new(),
        }
    }

    /// Put the newest frame of the page, if there is one, on the layer.
    pub fn tend(&self, device: &wgpu::Device, queue: &wgpu::Queue) {
        let Some(mut f) = NEWEST.lock().unwrap().take() else {
            return;
        };
        // A display's picture comes back opaque, black where the page drew
        // nothing: then a pixel hides what is under it only as much as it is
        // lit. Real alpha, when the page's frames have it, is kept as it is.
        if !ALPHA.load(Ordering::Relaxed) && f.pixels.as_chunks::<4>().0.iter().any(|p| p[3] != 255)
        {
            ALPHA.store(true, Ordering::Relaxed);
        }
        if !ALPHA.load(Ordering::Relaxed) {
            for p in f.pixels.as_chunks_mut::<4>().0 {
                p[3] = p[0].max(p[1]).max(p[2]);
            }
        }
        let extent = wgpu::Extent3d {
            width: f.width,
            height: f.height,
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
                    &f.pixels,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(f.width * 4),
                        rows_per_image: None,
                    },
                    extent,
                );
            },
        );
    }
}
