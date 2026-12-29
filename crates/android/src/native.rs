//! The native WGSL scenes: full-frame shader passes drawn into the same target
//! MilkDrop blits to. A scene is one `.wgsl` file under `native/`, compiled
//! under a shared prologue (the fullscreen triangle and the one uniform block
//! in `scene::PROLOGUE`). A shader that fails to compile is an error the caller
//! logs and skips — never a crash — because it is compiled inside a wgpu
//! validation scope.

use std::path::{Path, PathBuf};
use std::time::Instant;

/// How long a scene takes to crossfade in (and the same blend the presets use).
const BLEND: f32 = 2.7;

/// The compiled scene: its pipeline and the uniform block it reads.
pub struct Scene {
    name: String,
    pipeline: wgpu::RenderPipeline,
    uniform: wgpu::Buffer,
    bind: wgpu::BindGroup,
    /// The zoom's depth in e-folds, and the period the scene keeps it inside.
    zoom: f64,
    period: Option<f64>,
    loaded: Instant,
    last_time: f64,
}

impl Scene {
    /// Compile a scene from its fragment source. Fails (returns `Err`) instead
    /// of panicking when the WGSL is bad.
    pub fn compile(
        device: &wgpu::Device,
        name: &str,
        source: &str,
        format: wgpu::TextureFormat,
    ) -> anyhow::Result<Self> {
        let wgsl = scene::wgsl(source);
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(name),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        // wgpu reports shader and pipeline errors through an uncaptured handler
        // that panics by default; a validation scope captures them instead.
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let pipeline = render::fullscreen_pipeline(
            device,
            &layout,
            &wgsl,
            "fs",
            format,
            Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
        );
        let scope_error = pollster::block_on(scope.pop());
        if let Some(e) = scope_error {
            anyhow::bail!("{name}: {e}");
        }
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(name),
            size: scene::SIZE as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(name),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        Ok(Self {
            name: name.to_owned(),
            pipeline,
            uniform,
            bind,
            zoom: 0.0,
            period: scene::period(source),
            loaded: Instant::now(),
            last_time: 0.0,
        })
    }

    /// Draw one frame into `target`. The pass loads (never clears) and blends
    /// by the crossfade, so a load dissolves from the frame
    /// already in the target — the same cheap blend the presets get.
    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        _device: &wgpu::Device,
        queue: &wgpu::Queue,
        enc: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        info: &render::FrameInfo,
        beat: f32,
        levels: [f32; 3],
        accents: [[f32; 3]; 3],
    ) {
        let mut dt = (info.time - self.last_time) as f32;
        self.last_time = info.time;
        if !(dt > 0.0 && dt < 1.0) {
            dt = 0.0;
        }
        self.zoom = scene::advance(self.zoom, levels[0], dt, self.period);
        let now = Instant::now();
        let fade_in = (now.duration_since(self.loaded).as_secs_f32() / BLEND).clamp(0.0, 1.0);
        let uniform = scene::SceneUniform::new(
            info.time as f32,
            beat,
            levels,
            [info.width as f32, info.height as f32],
            accents,
            self.zoom as f32,
            fade_in,
        );
        queue.write_buffer(&self.uniform, 0, &uniform.to_bytes());
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(&self.name),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind, &[]);
        pass.draw(0..3, 0..1);
    }
}

/// The scenes under `native/`: their names and their sources.
pub struct Scenes {
    root: PathBuf,
    names: Vec<String>,
}

impl Scenes {
    /// Scan the bundle root for the `.wgsl` scenes under `native/`.
    pub fn scan(root: &Path) -> Self {
        let dir = root.join(scene::DIR);
        let mut names: Vec<String> = std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file())
            .filter_map(|p| scene::name(root, &p))
            .collect();
        names.sort();
        Self {
            root: root.to_path_buf(),
            names,
        }
    }

    pub fn names(&self) -> &[String] {
        &self.names
    }

    pub fn find(&self, name: &str) -> Option<PathBuf> {
        scene::file(&self.root, name).filter(|p| p.is_file())
    }

    pub fn source(&self, name: &str) -> anyhow::Result<String> {
        let path = self
            .find(name)
            .ok_or_else(|| anyhow::anyhow!("no scene named {name:?}"))?;
        std::fs::read_to_string(&path).map_err(|e| anyhow::anyhow!("read {}: {e}", path.display()))
    }
}
