//! Renders the droid's native WGSL scenes headless, into PNGs, so the report
//! can show what the shader draws at a few times without a phone. It compiles
//! the identical module the android crate does (`scene::wgsl`) and drives the
//! zoom with the identical `scene::advance`, so the frames are what the droid
//! would draw given the same uniforms.

use scene::SceneUniform;
use std::error::Error;
use std::path::PathBuf;

/// The mandelbrot scene, exactly as `android/build.sh` bundles it.
const MANDELBROT: &str = include_str!("../../../android/scenes/mandelbrot.wgsl");

/// 120 BPM: two beats a second when nothing else leads.
const BPM: f32 = 120.0;
/// The report renders these times.
const TIMES: [f32; 3] = [5.0, 30.0, 120.0];
const SIZE: (u32, u32) = (1280, 720);

fn main() -> Result<(), Box<dyn Error>> {
    let out = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("shots"));
    std::fs::create_dir_all(&out)?;

    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends: wgpu::Backends::all(),
        ..Default::default()
    });
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .ok_or("no wgpu adapter: is a GPU (or lavapipe) present?")?;
    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("scene-render"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::downlevel_defaults(),
            memory_hints: wgpu::MemoryHints::default(),
        },
        None,
    ))?;
    eprintln!(
        "scene-render: {} ({:?})",
        adapter.get_info().name,
        adapter.get_info().backend
    );

    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("scene"),
        size: wgpu::Extent3d {
            width: SIZE.0,
            height: SIZE.1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });

    let source = scene::wgsl(MANDELBROT);
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("scene"),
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
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("mandelbrot"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: &[&layout],
        push_constant_ranges: &[],
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("mandelbrot"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: wgpu::TextureFormat::Rgba8Unorm,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview: None,
        cache: None,
    });
    let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("scene"),
        size: scene::SIZE as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("scene"),
        layout: &layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: uniform_buffer.as_entire_binding(),
        }],
    });

    // The palette's three accents, skipping the base: "neon".
    let accents = [
        [1.0, 0.239, 0.604],
        [0.545, 0.361, 1.0],
        [0.239, 0.878, 1.0],
    ];

    for t in TIMES {
        let (zoom, fade) = simulate(t);
        let beat = t * BPM / 60.0;
        let bass = 0.3 + 0.7 * (-6.0 * beat.fract()).exp();
        let u = SceneUniform::new(
            t,
            beat,
            [bass, 0.5, 0.35],
            [SIZE.0 as f32, SIZE.1 as f32],
            accents,
            zoom,
            fade,
        );
        queue.write_buffer(&uniform_buffer, 0, &u.to_bytes());
        let mut enc = device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("mandelbrot"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.create_view(&Default::default()),
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &bind, &[]);
            pass.draw(0..3, 0..1);
        }
        let pixels = readback(&device, &queue, enc, &target, SIZE);
        let path = out.join(format!("mandelbrot-t{t:.0}.png"));
        write_png(&path, SIZE.0, SIZE.1, &pixels)?;
        eprintln!(
            "scene-render: wrote {} (zoom {zoom:.0}, fade {fade:.2})",
            path.display()
        );
    }
    Ok(())
}

/// The zoom and crossfade at `t`, driven exactly as the droid drives them:
/// one `advance` a frame at 60 fps, the bass riding a synthetic kick.
fn simulate(target: f32) -> (f32, f32) {
    let dt = 1.0 / 60.0;
    let mut t = 0.0f32;
    let mut zoom = 1.0f32;
    let mut reset_at = -1.0f32;
    while t < target {
        let beat = t * BPM / 60.0;
        let bass = 0.3 + 0.7 * (-6.0 * beat.fract()).exp();
        let (next, reset) = scene::advance(zoom, bass, dt);
        zoom = next;
        if reset {
            reset_at = t;
        }
        t += dt;
    }
    let fade = if reset_at < 0.0 {
        1.0
    } else {
        ((target - reset_at) / 0.4).clamp(0.0, 1.0)
    };
    (zoom, fade)
}

fn readback(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    mut enc: wgpu::CommandEncoder,
    tex: &wgpu::Texture,
    (w, h): (u32, u32),
) -> Vec<u8> {
    let bpr = (w * 4).div_ceil(256) * 256;
    let buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("readback"),
        size: u64::from(bpr * h),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    enc.copy_texture_to_buffer(
        tex.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buf,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(bpr),
                rows_per_image: None,
            },
        },
        wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
    );
    queue.submit([enc.finish()]);
    buf.slice(..).map_async(wgpu::MapMode::Read, |_| {});
    let _ = device.poll(wgpu::Maintain::Wait);
    let mapped = buf.slice(..).get_mapped_range();
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for row in mapped.chunks_exact(bpr as usize) {
        out.extend_from_slice(&row[..(w * 4) as usize]);
    }
    out
}

fn write_png(path: &std::path::Path, w: u32, h: u32, rgba: &[u8]) -> Result<(), Box<dyn Error>> {
    let f = std::io::BufWriter::new(std::fs::File::create(path)?);
    let mut enc = png::Encoder::new(f, w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()?.write_image_data(rgba)?;
    Ok(())
}
