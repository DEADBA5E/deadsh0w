//! Host-check stub of V1Z's `render` crate. Only the surface crates/android
//! calls is here; the real crate is built with the app (`android/build.sh`).

#![allow(dead_code, unused_variables, unused_imports, clippy::all)]

use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;

/// The GPU the show draws with.
pub struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub adapter: wgpu::Adapter,
}

/// Where the compositor draws.
pub enum Target {
    Offscreen { instance: wgpu::Instance },
}

/// How to build the compositor.
pub struct Options {
    pub target: Target,
    pub size: (u32, u32),
    pub scene_size: (u32, u32),
    pub frame_latency: u32,
    pub grade_table: bool,
}

/// What a frame knows about itself.
pub struct FrameInfo {
    pub time: f64,
    pub width: u32,
    pub height: u32,
    pub format: wgpu::TextureFormat,
}

/// A scene the compositor renders each frame.
pub trait Scene {
    fn render(
        &mut self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        info: &FrameInfo,
    );
    fn warp(&mut self) -> Option<(&[[f32; 2]], u32, u32)> {
        None
    }
}

/// One layer of the finished frame (cut, HUD, QR, ...).
pub struct LayerSlot;
impl LayerSlot {
    pub fn new() -> Arc<Self> {
        Arc::new(LayerSlot)
    }
    pub fn clear(&self) {}
    pub fn publish(
        &self,
        _device: &wgpu::Device,
        _queue: &wgpu::Queue,
        _extent: wgpu::Extent3d,
        _format: wgpu::TextureFormat,
        _f: impl FnOnce(&wgpu::Device, &wgpu::Texture),
    ) -> anyhow::Result<()> {
        unimplemented!()
    }
}

/// The look the compositor draws (viz, blackout, ...).
pub struct Look {
    pub viz: f32,
}

/// A frame's timing, handed to the meter.
pub struct Stats {
    /// What the GPU spent on the frame, in ms.
    pub gpu_ms: f32,
}

/// The scene's target format.
pub const SCENE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// A fresh wgpu instance.
pub fn instance() -> wgpu::Instance {
    unimplemented!()
}

pub mod art {
    use std::path::Path;
    use std::path::PathBuf;

    /// A decoded artwork image.
    pub struct Image {
        pub path: PathBuf,
    }

    /// The palettes, by name: a base stop and three accents, as `0xRRGGBB`.
    pub const PALETTES: &[(&str, [u32; 4])] = &[];

    pub fn decode(_bytes: &[u8], _path: &Path) -> anyhow::Result<Image> {
        unimplemented!()
    }
}

/// The renderer's compositor: the finished frame, its layers, and its GPU.
pub struct Compositor;
impl Compositor {
    pub fn new(_options: Options) -> anyhow::Result<Self> {
        unimplemented!()
    }
    pub fn gpu(&self) -> &Gpu {
        unimplemented!()
    }
    pub fn scene_size(&self) -> (u32, u32) {
        unimplemented!()
    }
    pub fn period_ms(&self) -> f64 {
        unimplemented!()
    }
    pub fn size(&self) -> (u32, u32) {
        unimplemented!()
    }
    pub fn add_layer(&mut self, _slot: Arc<LayerSlot>) {}
    pub fn present_artwork(&mut self, _img: &art::Image) {}
    pub fn release_artwork(&mut self) {}
    pub fn set_palette(&mut self, _palette: &str) {}
    pub fn set_look(&mut self, _look: Look) {}
    pub fn frame(&mut self, _scene: &mut dyn Scene) -> anyhow::Result<Stats> {
        unimplemented!()
    }
    pub fn set_bass(&mut self, _bass: f32) {}
    pub fn output_texture(&self) -> Option<&wgpu::Texture> {
        None
    }
    pub fn palette(&self) -> Option<[[f32; 3]; 9]> {
        None
    }
    pub fn scene_texture(&self) -> &wgpu::Texture {
        unimplemented!()
    }
}
