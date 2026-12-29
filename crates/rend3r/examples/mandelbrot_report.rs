//! Render the `mandelbrot` viz to PNG frames and time one frame.
//!
//! std-only (the PNG is written with a stored-deflate zlib stream, no new
//! dependencies). Run in release to get a real frame time:
//!
//! ```sh
//! cargo run --release --example mandelbrot_report -- <out-dir>
//! ```

use std::collections::BTreeMap;
use std::time::Instant;

use rend3r::model::{BeatGrid, Energy, Patch, Reading};
use rend3r::{Draw, DrawCtx, Frame, Mandelbrot, Size};

const W: u32 = 640;
const H: u32 = 360;

fn reading() -> Reading {
    let bpm = 126.0;
    let beat = 60.0 / bpm;
    Reading {
        energy: Energy {
            hz: 20.0,
            low: vec![],
            mid: vec![],
            high: vec![],
            full: vec![],
        },
        moments: vec![],
        hot_cues: vec![],
        beat_grid: BeatGrid {
            bpm,
            beats: (0..640).map(|i| i as f32 * beat).collect(),
        },
    }
}

/// The default patch: every param at its catalog default.
fn patch_default() -> Patch {
    Patch {
        name: "report".to_string(),
        values: BTreeMap::new(),
    }
}

fn draw_at(m: &mut Mandelbrot, r: &Reading, p: &Patch, t: f32) -> Frame {
    m.draw(
        t,
        &DrawCtx {
            size: Size::new(W, H),
            seed: 7,
            follow: 0.6,
            reading: r,
            patch: p,
        },
    )
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

fn adler32(data: &[u8]) -> u32 {
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for &byte in data {
        a = (a + u32::from(byte)) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut c = kind.to_vec();
    c.extend_from_slice(data);
    out.extend_from_slice(&crc32(&c).to_be_bytes());
}

/// A minimal PNG writer (RGBA8, stored deflate — no compression dependency).
fn write_png(frame: &Frame, path: &str) {
    let (w, h) = (frame.size.width as usize, frame.size.height as usize);
    let mut raw = Vec::with_capacity((w * 4 + 1) * h);
    for row in frame.pixels.chunks_exact(w * 4) {
        raw.push(0); // filter: none
        raw.extend_from_slice(row);
    }
    let mut zlib = vec![0x78, 0x01];
    let mut pos = 0;
    while pos < raw.len() {
        let n = (raw.len() - pos).min(65535);
        let last = pos + n == raw.len();
        zlib.push(if last { 0x01 } else { 0x00 });
        let len = n as u16;
        zlib.extend_from_slice(&len.to_le_bytes());
        zlib.extend_from_slice(&(!len).to_le_bytes());
        zlib.extend_from_slice(&raw[pos..pos + n]);
        pos += n;
    }
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());

    let mut png = Vec::new();
    png.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&(w as u32).to_be_bytes());
    ihdr.extend_from_slice(&(h as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    chunk(&mut png, b"IHDR", &ihdr);
    chunk(&mut png, b"IDAT", &zlib);
    chunk(&mut png, b"IEND", &[]);
    std::fs::write(path, png).expect("write png");
}

/// The fraction of pixels that carry color (not the black background).
fn colored_fraction(frame: &Frame) -> f64 {
    let colored = frame
        .pixels
        .chunks_exact(4)
        .filter(|px| px[0] != 0 || px[1] != 0 || px[2] != 0)
        .count();
    colored as f64 / (frame.size.width as usize * frame.size.height as usize) as f64
}

fn time(m: &mut Mandelbrot, r: &Reading, p: &Patch, t: f32) -> f64 {
    // Warm up once, then take the best of five (single-threaded CPU timing is
    // noisy; the minimum is the least disturbed by the OS).
    draw_at(m, r, p, t);
    let mut best = f64::INFINITY;
    for _ in 0..5 {
        let started = Instant::now();
        draw_at(m, r, p, t);
        best = best.min(started.elapsed().as_secs_f64());
    }
    best * 1000.0
}

fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| ".".to_string());
    std::fs::create_dir_all(&out).expect("create out dir");
    let r = reading();
    let p = patch_default();
    let mut m = Mandelbrot::init(7);

    for t in [5.0_f32, 30.0, 120.0] {
        let frame = draw_at(&mut m, &r, &p, t);
        let path = format!("{out}/mandelbrot_t{t}.png");
        write_png(&frame, &path);
        println!(
            "wrote {path}  ({:.0}% colored)",
            100.0 * colored_fraction(&frame)
        );
    }

    // The deepest view is just before the crossfade: zoom_time − 1 s.
    let octaves = 1.0e13_f64.log2();
    let rate = 1.3_f64;
    let zoom_time = octaves / rate;
    let mut worst = 0.0_f64;
    for t in [0.0_f32, 5.0, 30.0, 120.0, (zoom_time - 1.0) as f32] {
        let ms = time(&mut m, &r, &p, t);
        worst = worst.max(ms);
        println!("t={t:>7}  {ms:.2} ms");
    }
    println!("worst frame: {worst:.2} ms");
}
