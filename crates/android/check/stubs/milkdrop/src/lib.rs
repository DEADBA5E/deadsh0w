//! Host-check stub of V1Z's `milkdrop` crate. Only the surface crates/android
//! calls is here; the real crate is built with the app (`android/build.sh`).

#![allow(dead_code, unused_variables, unused_imports, clippy::all)]

use std::path::Path;
use std::path::PathBuf;

/// How to build MilkDrop.
pub struct Config {
    pub root: PathBuf,
    pub preset_dir: Option<PathBuf>,
    pub width: u32,
    pub height: u32,
    pub seed: u32,
    pub mesh: u32,
}
impl Default for Config {
    fn default() -> Self {
        Config {
            root: PathBuf::new(),
            preset_dir: None,
            width: 0,
            height: 0,
            seed: 0,
            mesh: 0,
        }
    }
}

/// The MilkDrop stage.
pub struct Milkdrop;
impl Milkdrop {
    pub fn new(
        _device: &wgpu::Device,
        _queue: &wgpu::Queue,
        _cfg: &Config,
    ) -> anyhow::Result<Self> {
        unimplemented!()
    }
    pub fn frame(&mut self, _time: f64, _heard: Option<(&[u8], &[u8])>) -> anyhow::Result<()> {
        unimplemented!()
    }
    pub fn messages(&mut self) -> Vec<(bool, String)> {
        Vec::new()
    }
    pub fn blit(
        &self,
        _device: &wgpu::Device,
        _enc: &mut wgpu::CommandEncoder,
        _target: &wgpu::TextureView,
        _format: wgpu::TextureFormat,
    ) {
    }
    pub fn levels(&self) -> [f32; 3] {
        [0.0; 3]
    }
    pub fn warp(&mut self, _warp: &mut Vec<[f32; 2]>) -> (u32, u32) {
        (0, 0)
    }
    pub fn load(&mut self, _path: &Path, _blend: f32) -> anyhow::Result<()> {
        unimplemented!()
    }
    pub fn set_scale(&mut self, _scale: f32) {}
    pub fn size(&self) -> (u32, u32) {
        (0, 0)
    }
    pub fn abandoned(&self) -> u32 {
        0
    }
    pub fn loading(&self) -> bool {
        false
    }
    pub fn sound(&self) -> ([f32; 576], [f32; 512]) {
        ([0.0; 576], [0.0; 512])
    }
    pub fn set_log(&mut self, _log: impl FnMut(String) + Send + 'static) {}
}

/// The preset library.
pub mod presets {
    use std::path::Path;
    use std::path::PathBuf;

    pub struct Library {
        pub presets: Vec<PathBuf>,
    }
    impl Library {
        pub fn scan(_dir: &Path, _seed: u64) -> Library {
            unimplemented!()
        }
        pub fn name(&self, _path: &Path) -> String {
            unimplemented!()
        }
        pub fn find(&self, _name: &str) -> Option<&Path> {
            None
        }
    }
}

/// How many samples MilkDrop takes a frame.
pub fn window_size() -> usize {
    0
}
