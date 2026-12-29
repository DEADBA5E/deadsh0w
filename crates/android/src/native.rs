//! The native scenes, drawn into the same target MilkDrop blits to. Anything
//! that implements [`Native`] is one: it is handed the GPU and the frame each
//! tick and draws what it likes. There are two kinds. The drop-in kind is one
//! `.wgsl` file under `native/`, a full-frame shader pass ([`Scene`]), compiled
//! under a shared prologue (the fullscreen triangle and the one uniform block
//! in `scene::PROLOGUE`). A shader that fails to compile is an error the caller
//! logs and skips — never a crash — because it is compiled inside a wgpu
//! validation scope. The other kind is written in Rust and compiled into the
//! app (`crate::kernel`).

use std::path::{Path, PathBuf};
use std::time::Instant;

/// How long a scene takes to crossfade in (and the same blend the presets use).
const BLEND: f32 = 2.7;

/// What a native scene is handed each frame: the GPU, the pass to draw into,
/// and what the show knows.
pub struct Frame<'a> {
    /// For a scene that makes textures or buffers as it goes.
    #[allow(dead_code)]
    pub device: &'a wgpu::Device,
    pub queue: &'a wgpu::Queue,
    pub enc: &'a mut wgpu::CommandEncoder,
    /// The scene's target. It holds the frame before; a scene that loads it
    /// and blends by its own fade dissolves in.
    pub target: &'a wgpu::TextureView,
    pub info: &'a render::FrameInfo,
    /// The lead deck's beat, or two a second with no deck.
    pub beat: f32,
    /// Bass, mid, treble, as MilkDrop hears them (near 1 on a steady track).
    pub levels: [f32; 3],
    /// The palette's three accent colors.
    pub accents: [[f32; 3]; 3],
}

/// A native scene: one WGSL file, or Rust in `crate::kernel`.
pub trait Native: Send {
    fn frame(&mut self, f: &mut Frame<'_>);
}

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
}

impl Native for Scene {
    /// Draw one frame into the target. The pass loads (never clears) and blends
    /// by the crossfade, so a load dissolves from the frame
    /// already in the target — the same cheap blend the presets get.
    fn frame(&mut self, f: &mut Frame<'_>) {
        let Frame {
            queue,
            enc,
            target,
            info,
            beat,
            levels,
            accents,
            ..
        } = f;
        let (beat, levels, accents) = (*beat, *levels, *accents);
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

/// The native scenes: the `.wgsl` files under `native/` and the kernel's.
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
        names.extend(crate::kernel::names());
        names.sort();
        names.dedup();
        Self {
            root: root.to_path_buf(),
            names,
        }
    }

    pub fn names(&self) -> &[String] {
        &self.names
    }

    /// Whether there is a scene of this name: a kernel scene or a file.
    pub fn has(&self, name: &str) -> bool {
        crate::kernel::find(name).is_some() || self.find(name).is_some()
    }

    fn find(&self, name: &str) -> Option<PathBuf> {
        scene::file(&self.root, name).filter(|p| p.is_file())
    }

    /// Make the scene ready to draw. A kernel scene wins over a file of its
    /// name; a bad shader is an `Err`, never a crash.
    pub fn open(
        &self,
        device: &wgpu::Device,
        name: &str,
        format: wgpu::TextureFormat,
    ) -> anyhow::Result<Box<dyn Native>> {
        if let Some(make) = crate::kernel::find(name) {
            return make(device, format);
        }
        let source = self.source(name)?;
        Ok(Box::new(Scene::compile(device, name, &source, format)?))
    }

    fn source(&self, name: &str) -> anyhow::Result<String> {
        let path = self
            .find(name)
            .ok_or_else(|| anyhow::anyhow!("no scene named {name:?}"))?;
        std::fs::read_to_string(&path).map_err(|e| anyhow::anyhow!("read {}: {e}", path.display()))
    }
}
