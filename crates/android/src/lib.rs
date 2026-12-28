//! deadsh0w's Android app: the tracker. A native activity that reads the
//! decks with prodjlink and draws the tracker UI with egui (wgpu). The
//! MilkDrop renderer plugs in beside this later.

#![cfg(target_os = "android")]

mod deck;
mod ui;

use android_activity::{AndroidApp, MainEvent, PollEvent};
use raw_window_handle::HasWindowHandle;
use std::sync::{Arc, Mutex};

/// The on-air frame size, fixed for v0.
const SIZE: [u32; 2] = [1280, 720];

#[unsafe(no_mangle)]
fn android_main(app: AndroidApp) {
    let deck = deck::spawn();
    let code = match run(&app, deck) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("deadsh0w: {e}");
            1
        }
    };
    // MilkDrop allows one instance per process; Android starts the next
    // activity in this one.
    std::process::exit(code);
}

fn run(app: &AndroidApp, deck: Arc<Mutex<deck::DeckState>>) -> Result<(), String> {
    let window = app
        .native_window()
        .as_ref()
        .ok_or("no native window")?
        .clone();

    let instance = wgpu::Instance::default();
    let handle = window
        .window_handle()
        .map_err(|e| format!("window handle: {e}"))?;
    let surface = instance
        .create_surface(handle)
        .map_err(|e| format!("surface: {e}"))?;

    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: Some(&surface),
        force_fallback_adapter: false,
    }))
    .ok_or("no adapter")?;

    let (device, queue) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default(), None))
            .map_err(|e| format!("device: {e}"))?;

    let caps = surface.get_capabilities(&adapter);
    let format = caps.formats[0];
    let mut config = wgpu::SurfaceConfiguration {
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        format,
        width: SIZE[0],
        height: SIZE[1],
        present_mode: wgpu::PresentMode::Fifo,
        alpha_mode: caps.alpha_modes[0],
        view_formats: vec![],
        desired_maximum_frame_latency: 2,
    };
    surface.configure(&device, &config);

    let egui = egui::Context::default();
    let mut renderer = egui_wgpu::Renderer::new(&device, format, None, 1, false);

    let mut running = true;
    while running {
        let mut quit = false;
        app.poll_events(None, |event| match event {
            PollEvent::Event(MainEvent::Destroy)
            | PollEvent::Event(MainEvent::TerminateWindow { .. }) => quit = true,
            _ => {}
        });
        if quit {
            running = false;
            break;
        }

        // Build the tracker UI.
        let mut raw = egui::RawInput::default();
        raw.screen_rect = Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(SIZE[0] as f32, SIZE[1] as f32),
        ));
        let output = egui.run(raw, |ctx| ui::tracker(ctx, &deck));
        let jobs = egui.tessellate(output.shapes, egui.pixels_per_point());

        // Draw it to the surface.
        let frame = match surface.get_current_texture() {
            Ok(f) => f,
            Err(_) => {
                surface.configure(&device, &config);
                continue;
            }
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());

        let screen = egui_wgpu::ScreenDescriptor {
            size_in_pixels: SIZE,
            pixels_per_point: egui.pixels_per_point(),
        };
        for (id, delta) in &output.textures_delta.set {
            renderer.update_texture(&device, &queue, *id, delta);
        }
        renderer.update_buffers(&device, &queue, &mut enc, &jobs, &screen);

        {
            let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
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
            renderer.render(&mut rp, &jobs, &screen);
        }

        queue.submit(Some(enc.finish()));
        frame.present();

        for id in &output.textures_delta.free {
            renderer.free_texture(id);
        }

        std::thread::sleep(std::time::Duration::from_millis(16));
    }

    Ok(())
}
