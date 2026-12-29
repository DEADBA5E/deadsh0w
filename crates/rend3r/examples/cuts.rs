//! Time every live cut and write a frame of each.
//!
//! `cargo run --release --offline -p rend3r --example cuts -- <dir> [seconds]`
//! draws every viz `rend3r::live` builds for `seconds` (10) of a
//! kick-on-every-beat reading at the droid's size (640x360, 30 fps), prints
//! the mean and worst frame time, and writes `<dir>/<name>.ppm`: the last
//! frame, 480x270.

use rend3r::model::{BeatGrid, Energy, Moment, MomentKind, Reading};
use rend3r::{catalog, live, DrawCtx, Frame, Size};
use std::time::Instant;

const LIVE: Size = Size::new(640, 360);
const STILL: Size = Size::new(480, 270);
const FPS: f32 = 30.0;

/// A 120 bpm track: a kick on every beat, hats between, a drop at 40 s.
fn reading() -> Reading {
    let hz = 50.0;
    let n = (hz * 60.0) as usize;
    let beat = |i: usize| (i as f32 / hz) % 0.5;
    Reading {
        energy: Energy {
            hz,
            low: (0..n).map(|i| 0.95 * (-beat(i) * 7.0).exp()).collect(),
            mid: (0..n)
                .map(|i| 0.45 + 0.2 * (i as f32 / 90.0).sin())
                .collect(),
            high: (0..n)
                .map(|i| 0.12 + 0.3 * (-((beat(i) + 0.25) % 0.5) * 9.0).exp())
                .collect(),
            full: (0..n).map(|i| 0.4 + 0.4 * (-beat(i) * 4.0).exp()).collect(),
        },
        moments: vec![Moment {
            kind: MomentKind::Drop,
            time: 40.0,
        }],
        hot_cues: vec![],
        beat_grid: BeatGrid {
            bpm: 120.0,
            beats: (0..120).map(|i| i as f32 * 0.5).collect(),
        },
    }
}

fn low(reading: &Reading, t: f32) -> f32 {
    let i = (t.max(0.0) * reading.energy.hz) as usize;
    reading.energy.low.get(i).copied().unwrap_or(0.0)
}

fn write_ppm(path: &std::path::Path, frame: &Frame) -> std::io::Result<()> {
    let mut out = format!("P6\n{} {}\n255\n", frame.size.width, frame.size.height).into_bytes();
    for px in frame.pixels.as_chunks::<4>().0 {
        out.extend_from_slice(&px[..3]);
    }
    std::fs::write(path, out)
}

fn main() -> std::io::Result<()> {
    let dir = std::env::args().nth(1).map(std::path::PathBuf::from);
    let seconds: f32 = std::env::args()
        .nth(2)
        .and_then(|s| s.parse().ok())
        .unwrap_or(10.0);
    let reading = reading();
    println!("{:<10} {:>9} {:>9}", "viz", "mean ms", "worst ms");
    for viz in catalog() {
        let Some(mut made) = live(&viz.name, 7) else {
            continue;
        };
        let patch = &viz.patches[0];
        let ctx = |size: Size, t: f32| DrawCtx {
            size,
            seed: 7,
            follow: low(&reading, t),
            reading: &reading,
            patch,
        };
        let frames = (seconds * FPS) as usize;
        let (mut total, mut worst) = (0.0_f64, 0.0_f64);
        for i in 0..=frames {
            let t = i as f32 / FPS;
            let began = Instant::now();
            let frame = made.draw(t, &ctx(LIVE, t));
            let ms = began.elapsed().as_secs_f64() * 1000.0;
            std::hint::black_box(frame);
            total += ms;
            worst = worst.max(ms);
        }
        println!(
            "{:<10} {:>9.3} {:>9.3}",
            viz.name,
            total / (frames + 1) as f64,
            worst
        );
        if let Some(dir) = &dir {
            std::fs::create_dir_all(dir)?;
            let still = made.draw(seconds, &ctx(STILL, seconds));
            write_ppm(&dir.join(format!("{}.ppm", viz.name)), &still)?;
        }
    }
    Ok(())
}
