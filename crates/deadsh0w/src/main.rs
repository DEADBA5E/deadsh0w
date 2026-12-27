use std::collections::BTreeMap;
use std::path::PathBuf;

use rend3r::{
    probe_mp4, render, render_mp4, BeatGrid, Energy, Follow, FollowKind, Look, Moment, MomentKind,
    Patch, Reading, RenderSpec, Section, Shape, Size, Span, Timeline, Transition, TransitionKind,
    VizKind,
};

mod server;

/// A small cut to render when none is supplied: a reading with two moments and
/// a three-look timeline, the same shape the preview example uses.
fn fixture() -> (Reading, Timeline) {
    let reading = Reading {
        energy: Energy {
            hz: 20.0,
            low: (0..400).map(|i| 0.2 + 0.6 * (i as f32 / 20.0).sin().abs()).collect(),
            mid: (0..400).map(|i| 0.4 + 0.4 * (i as f32 / 20.0).sin()).collect(),
            high: (0..400).map(|i| 0.1 + 0.3 * (i as f32 / 10.0).sin().abs()).collect(),
            full: (0..400).map(|i| 0.3 + 0.5 * (i as f32 / 8.0).sin()).collect(),
        },
        moments: vec![
            Moment { kind: MomentKind::Drop, time: 0.5 },
            Moment { kind: MomentKind::Build, time: 1.0 },
        ],
        hot_cues: vec![],
        beat_grid: BeatGrid { bpm: 126.0, beats: vec![0.0, 0.47619] },
    };
    let section = |start: f32, end: f32, viz: &str| Section {
        span: Span::new(start, end),
        look: Look {
            viz: viz.to_string(),
            patch: Patch { name: viz.to_string(), values: BTreeMap::new() },
            follow: Follow { by: FollowKind::Moments, amount: 1.0 },
        },
        transition: Transition { kind: TransitionKind::Cut, duration: 0.0 },
    };
    let timeline = Timeline {
        sections: vec![
            section(0.0, 0.8, "loom"),
            section(0.8, 1.6, "sand"),
            section(1.6, 2.4, "wave"),
        ],
    };
    (reading, timeline)
}

fn render_frame(viz: VizKind) {
    let frame = render(viz, Size::new(1080, 1920), 1);
    println!(
        "deadsh0w v0 — rend3r {viz:?} {}x{} ({} rgba bytes)",
        frame.size.width,
        frame.size.height,
        frame.pixels.len(),
    );
}

fn render_cut(out: &str, args: &[String]) {
    let mut shape = Shape::Portrait9x16;
    let mut fps = 30u32;
    let mut start = 0.0f32;
    let mut end = 1.0f32;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--shape" => {
                i += 1;
                if let Some(v) = args.get(i).and_then(|s| Shape::from_name(s)) {
                    shape = v;
                }
            }
            "--fps" => {
                i += 1;
                if let Some(v) = args.get(i).and_then(|s| s.parse().ok()) {
                    fps = v;
                }
            }
            "--start" => {
                i += 1;
                if let Some(v) = args.get(i).and_then(|s| s.parse().ok()) {
                    start = v;
                }
            }
            "--end" => {
                i += 1;
                if let Some(v) = args.get(i).and_then(|s| s.parse().ok()) {
                    end = v;
                }
            }
            _ => {}
        }
        i += 1;
    }

    let (reading, timeline) = fixture();
    let spec = RenderSpec { shape, fps, start, end };
    let mp4 = render_mp4(&reading, &timeline, &spec);
    std::fs::write(out, &mp4).expect("write mp4");
    let dims = probe_mp4(&mp4).map(|i| format!("{}x{}", i.width, i.height));
    println!(
        "deadsh0w — rendered {out}: {} ({}) {} frames @ {fps} fps ({} bytes)",
        shape.name(),
        dims.as_deref().unwrap_or("unknown"),
        spec.frame_count(),
        mp4.len(),
    );
}

fn serve(args: &[String]) {
    let mut port = 8080u16;
    let mut public = server::default_public_dir();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--port" => {
                if let Some(v) = it.next().and_then(|s| s.parse().ok()) {
                    port = v;
                }
            }
            "--public" => {
                if let Some(v) = it.next() {
                    public = PathBuf::from(v);
                }
            }
            _ => {}
        }
    }
    let addr = format!("127.0.0.1:{port}");
    let listener = match std::net::TcpListener::bind(&addr) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("deadsh0w: cannot bind {addr}: {e}");
            std::process::exit(1);
        }
    };
    eprintln!("deadsh0w — serving {} on http://{addr}", public.display());
    if let Err(e) = server::run(listener, public) {
        eprintln!("deadsh0w: server stopped: {e}");
        std::process::exit(1);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(|s| s.as_str()) {
        Some("serve") => serve(&args[1..]),
        Some("render") => {
            let mut rest = args.iter().skip(1);
            match rest.next() {
                Some(out) => {
                    let opts: Vec<String> = rest.cloned().collect();
                    render_cut(out, &opts);
                }
                None => {
                    eprintln!("usage: deadsh0w render OUT.mp4 [--shape 1:1|4:5|9:16] [--fps 24|30|60] [--start S] [--end E]");
                    std::process::exit(2);
                }
            }
        }
        _ => {
            let viz = args
                .first()
                .map(|s| VizKind::from_name(s))
                .unwrap_or(VizKind::Loom);
            render_frame(viz);
        }
    }
}
