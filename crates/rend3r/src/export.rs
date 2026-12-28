//! Offline render: draw a cut over a range, then encode + mux to mp4.
//!
//! One renderer, two renders. The live show draws a frame at a time; the insta
//! export draws the same frames over a `[start, end)` range at a shape and rate,
//! and hands them to an encoder. Two encoders, picked in order:
//!
//! - **ffmpeg** when it is on `PATH` (the real export path), and
//! - a **pure-Rust** Motion-JPEG + ISO-BMFF muxer when it is not (the
//!   always-available fallback, and what the test uses — a tiny range needs no
//!   ffmpeg).
//!
//! The frame count is the range length times the rate, rounded to the nearest
//! frame: `round((end - start) * fps)`.

use crate::model::{Reading, Timeline};
use crate::viz::draw;
use crate::{Frame, Size};

/// The three export shapes, at their 1080-wide pixel sizes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// 1:1 — 1080x1080
    Square,
    /// 4:5 — 1080x1350
    Portrait4x5,
    /// 9:16 — 1080x1920
    Portrait9x16,
}

impl Shape {
    /// Match a shape name (`1:1`, `4:5`, `9:16`, or `WxH`-style).
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "1:1" | "1x1" | "square" => Some(Shape::Square),
            "4:5" | "4x5" => Some(Shape::Portrait4x5),
            "9:16" | "9x16" => Some(Shape::Portrait9x16),
            _ => None,
        }
    }

    /// The shape's export name.
    pub fn name(&self) -> &'static str {
        match self {
            Shape::Square => "1:1",
            Shape::Portrait4x5 => "4:5",
            Shape::Portrait9x16 => "9:16",
        }
    }

    /// The shape's pixel dimensions.
    pub fn size(&self) -> Size {
        match self {
            Shape::Square => Size::new(1080, 1080),
            Shape::Portrait4x5 => Size::new(1080, 1350),
            Shape::Portrait9x16 => Size::new(1080, 1920),
        }
    }
}

/// What to render: a shape, a rate, and a half-open time range in seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RenderSpec {
    pub shape: Shape,
    pub fps: u32,
    pub start: f32,
    pub end: f32,
}

impl RenderSpec {
    /// The number of frames in the render: the range length times the rate,
    /// rounded to the nearest frame.
    pub fn frame_count(&self) -> usize {
        ((self.end - self.start).max(0.0) * self.fps as f32).round() as usize
    }

    /// The time of each frame: `start + i / fps`.
    pub fn frame_times(&self) -> Vec<f32> {
        (0..self.frame_count())
            .map(|i| self.start + i as f32 / self.fps as f32)
            .collect()
    }
}

/// Draw every frame of the render. The same `draw` as the live show, so the
/// export is the live show over the range.
pub fn render_frames(reading: &Reading, timeline: &Timeline, spec: &RenderSpec) -> Vec<Frame> {
    let size = spec.shape.size();
    spec.frame_times()
        .iter()
        .map(|&t| draw(t, reading, timeline, size))
        .collect()
}

/// Render a cut to mp4 bytes, preferring ffmpeg and falling back to the
/// pure-Rust encoder when ffmpeg is missing or fails.
pub fn render_mp4(reading: &Reading, timeline: &Timeline, spec: &RenderSpec) -> Vec<u8> {
    let size = spec.shape.size();
    let frames = render_frames(reading, timeline, spec);
    encode_mp4(
        &frames,
        size.width,
        size.height,
        spec.fps,
        ffmpeg_path().as_deref(),
    )
}

/// Render a cut to mp4 through ffmpeg, or `None` when ffmpeg is unavailable or
/// the encode fails.
pub fn render_mp4_ffmpeg(
    reading: &Reading,
    timeline: &Timeline,
    spec: &RenderSpec,
) -> Option<Vec<u8>> {
    let size = spec.shape.size();
    let frames = render_frames(reading, timeline, spec);
    encode_ffmpeg_with("ffmpeg", &frames, size.width, size.height, spec.fps)
}

/// Render a cut to mp4 through the pure-Rust Motion-JPEG encoder and muxer.
/// Always available, no external process.
pub fn render_mp4_pure(reading: &Reading, timeline: &Timeline, spec: &RenderSpec) -> Vec<u8> {
    let size = spec.shape.size();
    let frames = render_frames(reading, timeline, spec);
    encode_pure(&frames, size.width, size.height, spec.fps)
}

/// What `probe_mp4` reads back out of an mp4: its display size and frame count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mp4Info {
    pub width: u32,
    pub height: u32,
    pub frame_count: usize,
}

/// Read an mp4's display size (from `tkhd`) and frame count (from `stsz`).
/// Enough to verify a render produced the right shape and the right number of
/// frames, with no ffprobe required.
pub fn probe_mp4(data: &[u8]) -> Option<Mp4Info> {
    let moov = top_box(data, b"moov")?;
    let trak = child_box(data, moov, b"trak")?;

    let tkhd = child_box(data, trak, b"tkhd")?;
    let (tstart, _tend) = tkhd;
    let width = read_u32(data, tstart + 76)? >> 16;
    let height = read_u32(data, tstart + 80)? >> 16;

    let mdia = child_box(data, trak, b"mdia")?;
    let minf = child_box(data, mdia, b"minf")?;
    let stbl = child_box(data, minf, b"stbl")?;
    let stsz = child_box(data, stbl, b"stsz")?;
    let (sstart, _) = stsz;
    // stsz: version/flags (4) sample_size (4) sample_count (4) at +8 within box.
    let frame_count = read_u32(data, sstart + 8)? as usize;

    Some(Mp4Info {
        width,
        height,
        frame_count,
    })
}

// ---------------------------------------------------------------------------
// ffmpeg path
// ---------------------------------------------------------------------------

/// Probe a candidate ffmpeg binary: `Some(bin)` when it runs and exits 0.
fn probe_ffmpeg(bin: &str) -> Option<String> {
    match std::process::Command::new(bin)
        .arg("-version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
    {
        Ok(s) if s.success() => Some(bin.to_string()),
        _ => None,
    }
}

/// The ffmpeg on `PATH`, if it runs.
fn ffmpeg_path() -> Option<String> {
    probe_ffmpeg("ffmpeg")
}

/// Encode frames through an explicit ffmpeg binary, or `None` on any failure.
fn encode_ffmpeg_with(bin: &str, frames: &[Frame], w: u32, h: u32, fps: u32) -> Option<Vec<u8>> {
    let size = format!("{w}x{h}");
    let rate = fps.to_string();
    let mut child = std::process::Command::new(bin)
        .args([
            "-y",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "-s",
            &size,
            "-r",
            &rate,
            "-i",
            "pipe:0",
            "-an",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-pix_fmt",
            "yuv420p",
            "-movflags",
            "+frag_keyframe+empty_moov",
            "-f",
            "mp4",
            "pipe:1",
        ])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;

    let mut stdin = child.stdin.take()?;
    let mut stdout = child.stdout.take()?;
    let mut out = Vec::new();

    let io_result = std::thread::scope(|scope| -> std::io::Result<()> {
        let writer = scope.spawn(move || -> std::io::Result<()> {
            for f in frames {
                std::io::Write::write_all(&mut stdin, &f.pixels)?;
            }
            Ok(())
        });
        std::io::Read::read_to_end(&mut stdout, &mut out)?;
        // The writer only does `write_all`, which returns io::Result and never
        // panics; `thread::scope` would re-panic if it did, so the join here
        // just unwraps the writer's io::Result.
        writer.join().unwrap()?;
        Ok(())
    });

    let status = child.wait().ok()?;
    if io_result.is_err() || !status.success() || out.is_empty() {
        return None;
    }
    Some(out)
}

/// Encode frames: ffmpeg when given and it succeeds, else the pure encoder.
fn encode_mp4(frames: &[Frame], w: u32, h: u32, fps: u32, ffmpeg: Option<&str>) -> Vec<u8> {
    if let Some(bin) = ffmpeg {
        if let Some(mp4) = encode_ffmpeg_with(bin, frames, w, h, fps) {
            return mp4;
        }
    }
    encode_pure(frames, w, h, fps)
}

// ---------------------------------------------------------------------------
// pure-Rust path: Motion-JPEG in an ISO-BMFF (mp4) container
// ---------------------------------------------------------------------------

fn encode_pure(frames: &[Frame], w: u32, h: u32, fps: u32) -> Vec<u8> {
    let jpegs: Vec<Vec<u8>> = frames
        .iter()
        .map(|f| encode_jpeg(&f.pixels, w, h))
        .collect();
    mux_mp4(&jpegs, w, h, fps)
}

// --- ISO-BMFF muxer ----------------------------------------------------------

fn box_new(typ: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(payload.len() + 8);
    v.extend_from_slice(&((payload.len() + 8) as u32).to_be_bytes());
    v.extend_from_slice(typ);
    v.extend_from_slice(payload);
    v
}

fn full_box(typ: &[u8; 4], version: u8, flags: [u8; 3], payload: &[u8]) -> Vec<u8> {
    let mut p = Vec::with_capacity(payload.len() + 4);
    p.push(version);
    p.extend_from_slice(&flags);
    p.extend_from_slice(payload);
    box_new(typ, &p)
}

fn identity_matrix() -> [u8; 36] {
    let mut m = [0u8; 36];
    let vals = [0x0001_0000u32, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000];
    for (i, v) in vals.iter().enumerate() {
        m[i * 4..i * 4 + 4].copy_from_slice(&v.to_be_bytes());
    }
    m
}

fn jpeg_sample_entry(width: u32, height: u32) -> Vec<u8> {
    let mut inner = Vec::new();
    inner.extend_from_slice(b"jpeg");
    inner.extend_from_slice(&[0u8; 6]); // reserved
    inner.extend_from_slice(&1u16.to_be_bytes()); // data_reference_index
    inner.extend_from_slice(&0u16.to_be_bytes()); // pre_defined
    inner.extend_from_slice(&0u16.to_be_bytes()); // reserved
    inner.extend_from_slice(&[0u8; 12]); // pre_defined[3]
    inner.extend_from_slice(&(width as u16).to_be_bytes());
    inner.extend_from_slice(&(height as u16).to_be_bytes());
    inner.extend_from_slice(&0x0048_0000u32.to_be_bytes()); // 72 dpi
    inner.extend_from_slice(&0x0048_0000u32.to_be_bytes());
    inner.extend_from_slice(&0u32.to_be_bytes()); // reserved
    inner.extend_from_slice(&1u16.to_be_bytes()); // frame_count
    inner.extend_from_slice(&[0u8; 32]); // compressor name (empty)
    inner.extend_from_slice(&0x0018u16.to_be_bytes()); // depth 24
    inner.extend_from_slice(&0xFFFFu16.to_be_bytes()); // pre_defined -1
    let mut e = Vec::with_capacity(inner.len() + 8);
    e.extend_from_slice(&((inner.len() + 8) as u32).to_be_bytes());
    e.extend_from_slice(&inner);
    e
}

fn stco(offset: u32, n: u32) -> Vec<u8> {
    if n > 0 {
        full_box(b"stco", 0, [0, 0, 0], &{
            let mut p = Vec::new();
            p.extend_from_slice(&1u32.to_be_bytes());
            p.extend_from_slice(&offset.to_be_bytes());
            p
        })
    } else {
        full_box(b"stco", 0, [0, 0, 0], &0u32.to_be_bytes())
    }
}

fn mux_mp4(jpegs: &[Vec<u8>], width: u32, height: u32, fps: u32) -> Vec<u8> {
    let n = jpegs.len() as u32;
    let timescale = fps.max(1);

    let ftyp = box_new(b"ftyp", &{
        let mut p = Vec::new();
        p.extend_from_slice(b"isom");
        p.extend_from_slice(&0x0000_0200u32.to_be_bytes());
        p.extend_from_slice(b"isomiso2mp41");
        p
    });

    let mvhd = full_box(b"mvhd", 0, [0, 0, 0], &{
        let mut p = Vec::new();
        p.extend_from_slice(&0u32.to_be_bytes()); // creation
        p.extend_from_slice(&0u32.to_be_bytes()); // modification
        p.extend_from_slice(&timescale.to_be_bytes());
        p.extend_from_slice(&n.to_be_bytes()); // duration
        p.extend_from_slice(&0x0001_0000u32.to_be_bytes()); // rate 1.0
        p.extend_from_slice(&0x0100u16.to_be_bytes()); // volume
        p.extend_from_slice(&0u16.to_be_bytes()); // reserved
        p.extend_from_slice(&[0u8; 8]);
        p.extend_from_slice(&identity_matrix());
        p.extend_from_slice(&[0u8; 24]);
        p.extend_from_slice(&2u32.to_be_bytes()); // next_track_id
        p
    });

    let tkhd = full_box(b"tkhd", 0, [0, 0, 3], &{
        let mut p = Vec::new();
        p.extend_from_slice(&0u32.to_be_bytes()); // creation
        p.extend_from_slice(&0u32.to_be_bytes()); // modification
        p.extend_from_slice(&1u32.to_be_bytes()); // track_id
        p.extend_from_slice(&0u32.to_be_bytes()); // reserved
        p.extend_from_slice(&n.to_be_bytes()); // duration
        p.extend_from_slice(&[0u8; 8]);
        p.extend_from_slice(&0u16.to_be_bytes()); // layer
        p.extend_from_slice(&0u16.to_be_bytes()); // alternate_group
        p.extend_from_slice(&0u16.to_be_bytes()); // volume
        p.extend_from_slice(&0u16.to_be_bytes()); // reserved
        p.extend_from_slice(&identity_matrix());
        p.extend_from_slice(&(width << 16).to_be_bytes());
        p.extend_from_slice(&(height << 16).to_be_bytes());
        p
    });

    let mdhd = full_box(b"mdhd", 0, [0, 0, 0], &{
        let mut p = Vec::new();
        p.extend_from_slice(&0u32.to_be_bytes());
        p.extend_from_slice(&0u32.to_be_bytes());
        p.extend_from_slice(&timescale.to_be_bytes());
        p.extend_from_slice(&n.to_be_bytes());
        p.extend_from_slice(&0x55C4u16.to_be_bytes()); // language 'und'
        p.extend_from_slice(&0u16.to_be_bytes());
        p
    });

    let hdlr = full_box(b"hdlr", 0, [0, 0, 0], &{
        let mut p = Vec::new();
        p.extend_from_slice(&0u32.to_be_bytes());
        p.extend_from_slice(b"vide");
        p.extend_from_slice(&[0u8; 12]);
        p.extend_from_slice(b"VideoHandler\0");
        p
    });

    let vmhd = full_box(b"vmhd", 0, [0, 0, 1], &{
        let mut p = Vec::new();
        p.extend_from_slice(&0u16.to_be_bytes()); // graphics mode
        p.extend_from_slice(&[0u8; 6]); // opcolor
        p
    });

    let url = full_box(b"url ", 0, [0, 0, 1], &[]);

    let dref = full_box(b"dref", 0, [0, 0, 0], &{
        let mut p = Vec::new();
        p.extend_from_slice(&1u32.to_be_bytes());
        p.extend_from_slice(&url);
        p
    });

    let dinf = box_new(b"dinf", &dref);

    let stsd = full_box(b"stsd", 0, [0, 0, 0], &{
        let mut p = Vec::new();
        p.extend_from_slice(&1u32.to_be_bytes());
        p.extend_from_slice(&jpeg_sample_entry(width, height));
        p
    });

    let stts = if n > 0 {
        full_box(b"stts", 0, [0, 0, 0], &{
            let mut p = Vec::new();
            p.extend_from_slice(&1u32.to_be_bytes());
            p.extend_from_slice(&n.to_be_bytes());
            p.extend_from_slice(&1u32.to_be_bytes()); // sample_delta = 1 tick
            p
        })
    } else {
        full_box(b"stts", 0, [0, 0, 0], &0u32.to_be_bytes())
    };

    let stsz = full_box(b"stsz", 0, [0, 0, 0], &{
        let mut p = Vec::new();
        p.extend_from_slice(&0u32.to_be_bytes()); // sample_size 0 = per-sample
        p.extend_from_slice(&n.to_be_bytes());
        for j in jpegs {
            p.extend_from_slice(&(j.len() as u32).to_be_bytes());
        }
        p
    });

    let stsc = if n > 0 {
        full_box(b"stsc", 0, [0, 0, 0], &{
            let mut p = Vec::new();
            p.extend_from_slice(&1u32.to_be_bytes());
            p.extend_from_slice(&1u32.to_be_bytes()); // first_chunk
            p.extend_from_slice(&n.to_be_bytes()); // samples_per_chunk
            p.extend_from_slice(&1u32.to_be_bytes()); // sample_description_index
            p
        })
    } else {
        full_box(b"stsc", 0, [0, 0, 0], &0u32.to_be_bytes())
    };

    let moov_with = |data_offset: u32| -> Vec<u8> {
        let stbl = box_new(
            b"stbl",
            &[
                stsd.clone(),
                stts.clone(),
                stsz.clone(),
                stsc.clone(),
                stco(data_offset, n),
            ]
            .concat(),
        );
        let minf = box_new(b"minf", &[vmhd.clone(), dinf.clone(), stbl].concat());
        let mdia = box_new(b"mdia", &[mdhd.clone(), hdlr.clone(), minf].concat());
        let trak = box_new(b"trak", &[tkhd.clone(), mdia].concat());
        box_new(b"moov", &[mvhd.clone(), trak].concat())
    };

    // Build once with a placeholder to learn the moov size, then point `stco`
    // at the mdat payload that follows it.
    let moov_placeholder = moov_with(0);
    let moov_size = moov_placeholder.len();
    let data_offset = ftyp.len() as u32 + moov_size as u32 + 8;
    let moov = moov_with(data_offset);

    let mdat = box_new(b"mdat", &jpegs.concat());

    let mut out = Vec::with_capacity(ftyp.len() + moov.len() + mdat.len());
    out.extend_from_slice(&ftyp);
    out.extend_from_slice(&moov);
    out.extend_from_slice(&mdat);
    out
}

// --- box walking (for `probe_mp4`) ------------------------------------------

fn read_u32(data: &[u8], at: usize) -> Option<u32> {
    let b = data.get(at..at + 4)?;
    Some(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

fn top_box(data: &[u8], typ: &[u8; 4]) -> Option<(usize, usize)> {
    let mut pos = 0usize;
    while pos + 8 <= data.len() {
        let size = read_u32(data, pos)? as usize;
        if size < 8 || pos + size > data.len() {
            return None;
        }
        if &data[pos + 4..pos + 8] == typ {
            return Some((pos + 8, pos + size));
        }
        pos += size;
    }
    None
}

fn child_box(data: &[u8], parent: (usize, usize), typ: &[u8; 4]) -> Option<(usize, usize)> {
    let (mut pos, end) = parent;
    while pos + 8 <= end {
        let size = read_u32(data, pos)? as usize;
        if size < 8 || pos + size > end {
            return None;
        }
        if &data[pos + 4..pos + 8] == typ {
            return Some((pos + 8, pos + size));
        }
        pos += size;
    }
    None
}

// --- baseline JPEG encoder ---------------------------------------------------

const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

const LUMA_QUANT: [u8; 64] = [
    16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55, 14, 13, 16, 24, 40, 57, 69, 56,
    14, 17, 22, 29, 51, 87, 80, 62, 18, 22, 37, 56, 68, 109, 103, 77, 24, 35, 55, 64, 81, 104, 113,
    92, 49, 64, 78, 87, 103, 121, 120, 101, 72, 92, 95, 98, 112, 100, 103, 99,
];

const CHROMA_QUANT: [u8; 64] = [
    17, 18, 24, 47, 99, 99, 99, 99, 18, 21, 26, 66, 99, 99, 99, 99, 24, 26, 56, 99, 99, 99, 99, 99,
    47, 66, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
];

// Standard JPEG Huffman tables (ITU-T T.81 Annex K).
const DC_LUMA_BITS: [u8; 16] = [0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0];
const DC_CHROMA_BITS: [u8; 16] = [0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0];
const DC_VALUES: [u8; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];

const AC_LUMA_BITS: [u8; 16] = [0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 0x7D];
const AC_CHROMA_BITS: [u8; 16] = [0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 0x77];

const AC_VALUES: [u8; 162] = [
    0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12, 0x21, 0x31, 0x41, 0x06, 0x13, 0x51, 0x61, 0x07,
    0x22, 0x71, 0x14, 0x32, 0x81, 0x91, 0xA1, 0x08, 0x23, 0x42, 0xB1, 0xC1, 0x15, 0x52, 0xD1, 0xF0,
    0x24, 0x33, 0x62, 0x72, 0x82, 0x09, 0x0A, 0x16, 0x17, 0x18, 0x19, 0x1A, 0x25, 0x26, 0x27, 0x28,
    0x29, 0x2A, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3A, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49,
    0x4A, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5A, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69,
    0x6A, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7A, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89,
    0x8A, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9A, 0xA2, 0xA3, 0xA4, 0xA5, 0xA6, 0xA7,
    0xA8, 0xA9, 0xAA, 0xB2, 0xB3, 0xB4, 0xB5, 0xB6, 0xB7, 0xB8, 0xB9, 0xBA, 0xC2, 0xC3, 0xC4, 0xC5,
    0xC6, 0xC7, 0xC8, 0xC9, 0xCA, 0xD2, 0xD3, 0xD4, 0xD5, 0xD6, 0xD7, 0xD8, 0xD9, 0xDA, 0xE1, 0xE2,
    0xE3, 0xE4, 0xE5, 0xE6, 0xE7, 0xE8, 0xE9, 0xEA, 0xF1, 0xF2, 0xF3, 0xF4, 0xF5, 0xF6, 0xF7, 0xF8,
    0xF9, 0xFA,
];

type HuffTable = [(u32, u32); 256];

fn build_huffman(bits: &[u8; 16], values: &[u8]) -> HuffTable {
    let mut table = [(0u32, 0u32); 256];
    let mut code = 0u32;
    let mut k = 0usize;
    for len in 1..=16u32 {
        for _ in 0..bits[(len - 1) as usize] {
            let sym = values[k] as usize;
            table[sym] = (code, len);
            k += 1;
            code += 1;
        }
        code <<= 1;
    }
    table
}

struct BitWriter {
    buf: Vec<u8>,
    cur: u32,
    nbits: u32,
}

impl BitWriter {
    fn new() -> Self {
        BitWriter {
            buf: Vec::new(),
            cur: 0,
            nbits: 0,
        }
    }

    fn write_bits(&mut self, value: u32, n: u32) {
        for i in (0..n).rev() {
            self.cur = (self.cur << 1) | ((value >> i) & 1);
            self.nbits += 1;
            if self.nbits == 8 {
                let byte = self.cur as u8;
                self.buf.push(byte);
                if byte == 0xFF {
                    self.buf.push(0x00); // byte stuffing
                }
                self.cur = 0;
                self.nbits = 0;
            }
        }
    }

    fn finish(mut self) -> Vec<u8> {
        if self.nbits > 0 {
            while self.nbits < 8 {
                self.cur = (self.cur << 1) | 1;
                self.nbits += 1;
            }
            let byte = self.cur as u8;
            self.buf.push(byte);
            if byte == 0xFF {
                self.buf.push(0x00);
            }
        }
        self.buf
    }
}

fn write_symbol(w: &mut BitWriter, table: &HuffTable, sym: u8) {
    let (code, len) = table[sym as usize];
    w.write_bits(code, len);
}

fn category(v: i32) -> u32 {
    let mut n = 0u32;
    let mut m = v.unsigned_abs();
    while m > 0 {
        m >>= 1;
        n += 1;
    }
    n
}

fn write_amplitude(w: &mut BitWriter, v: i32, size: u32) {
    let bits = if v >= 0 {
        v as u32
    } else {
        (v + (1i32 << size) - 1) as u32
    };
    w.write_bits(bits, size);
}

fn build_cos() -> [[f32; 8]; 8] {
    let mut t = [[0.0f32; 8]; 8];
    for (n, row) in t.iter_mut().enumerate() {
        for (k, cell) in row.iter_mut().enumerate() {
            *cell = ((2 * n + 1) as f32 * k as f32 * std::f32::consts::PI / 16.0).cos();
        }
    }
    t
}

fn dct1d(src: &[f32; 8], cos: &[[f32; 8]; 8]) -> [f32; 8] {
    let mut out = [0.0f32; 8];
    for (k, cell) in out.iter_mut().enumerate() {
        let mut sum = 0.0f32;
        for n in 0..8 {
            sum += src[n] * cos[n][k];
        }
        let c = if k == 0 {
            std::f32::consts::FRAC_1_SQRT_2
        } else {
            1.0
        };
        *cell = 0.5 * c * sum;
    }
    out
}

fn fdct_block(block: &mut [f32; 64], cos: &[[f32; 8]; 8]) {
    let mut tmp = [0.0f32; 64];
    for y in 0..8 {
        let mut row = [0.0f32; 8];
        for x in 0..8 {
            row[x] = block[y * 8 + x];
        }
        let d = dct1d(&row, cos);
        for x in 0..8 {
            tmp[y * 8 + x] = d[x];
        }
    }
    for x in 0..8 {
        let mut col = [0.0f32; 8];
        for y in 0..8 {
            col[y] = tmp[y * 8 + x];
        }
        let d = dct1d(&col, cos);
        for y in 0..8 {
            block[y * 8 + x] = d[y];
        }
    }
}

/// The fixed tables an encoder pass shares across its 8x8 blocks.
struct EncodeTables<'a> {
    qtable: &'a [u8; 64],
    dc_table: &'a HuffTable,
    ac_table: &'a HuffTable,
    cos: &'a [[f32; 8]; 8],
}

fn encode_block(
    plane: &[u8],
    stride: u32,
    bx: u32,
    by: u32,
    tables: &EncodeTables,
    prev_dc: &mut i32,
    w: &mut BitWriter,
) {
    let x0 = (bx * 8) as usize;
    let y0 = (by * 8) as usize;
    let mut block = [0.0f32; 64];
    for y in 0..8 {
        for x in 0..8 {
            let idx = (y0 + y) * stride as usize + (x0 + x);
            block[y * 8 + x] = plane[idx] as f32 - 128.0;
        }
    }
    fdct_block(&mut block, tables.cos);

    let mut q = [0i32; 64];
    for i in 0..64 {
        q[i] = (block[i] / tables.qtable[i] as f32).round() as i32;
    }

    let diff = q[0] - *prev_dc;
    *prev_dc = q[0];
    let cat = category(diff);
    write_symbol(w, tables.dc_table, cat as u8);
    if cat > 0 {
        write_amplitude(w, diff, cat);
    }

    let mut run = 0u32;
    for i in 1..64 {
        let v = q[ZIGZAG[i]];
        if v == 0 {
            run += 1;
            continue;
        }
        while run > 15 {
            write_symbol(w, tables.ac_table, 0xF0);
            run -= 16;
        }
        let size = category(v);
        let sym = ((run << 4) | size) as u8;
        write_symbol(w, tables.ac_table, sym);
        write_amplitude(w, v, size);
        run = 0;
    }
    if run > 0 {
        write_symbol(w, tables.ac_table, 0x00); // EOB
    }
}

fn rgb_to_planes(rgba: &[u8], w: u32, h: u32) -> (Vec<u8>, Vec<u8>, Vec<u8>, u32, u32, u32, u32) {
    let cw = w.div_ceil(2);
    let ch = h.div_ceil(2);
    let mut y = vec![0u8; (w * h) as usize];
    let mut cb = vec![0u8; (cw * ch) as usize];
    let mut cr = vec![0u8; (cw * ch) as usize];

    for py in 0..h {
        for px in 0..w {
            let i = ((py * w + px) as usize) * 4;
            let r = rgba[i] as f32;
            let g = rgba[i + 1] as f32;
            let b = rgba[i + 2] as f32;
            let yy = 0.299 * r + 0.587 * g + 0.114 * b;
            y[(py * w + px) as usize] = yy.round().clamp(0.0, 255.0) as u8;
        }
    }

    for cy in 0..ch {
        for cx in 0..cw {
            let x0 = (cx * 2).min(w - 1);
            let x1 = (cx * 2 + 1).min(w - 1);
            let y0 = (cy * 2).min(h - 1);
            let y1 = (cy * 2 + 1).min(h - 1);
            let mut r = 0.0f32;
            let mut g = 0.0f32;
            let mut b = 0.0f32;
            for &(sx, sy) in &[(x0, y0), (x1, y0), (x0, y1), (x1, y1)] {
                let i = ((sy * w + sx) as usize) * 4;
                r += rgba[i] as f32;
                g += rgba[i + 1] as f32;
                b += rgba[i + 2] as f32;
            }
            r /= 4.0;
            g /= 4.0;
            b /= 4.0;
            let cbv = 128.0 - 0.168736 * r - 0.331264 * g + 0.5 * b;
            let crv = 128.0 + 0.5 * r - 0.418688 * g - 0.081312 * b;
            cb[(cy * cw + cx) as usize] = cbv.round().clamp(0.0, 255.0) as u8;
            cr[(cy * cw + cx) as usize] = crv.round().clamp(0.0, 255.0) as u8;
        }
    }

    (y, cb, cr, w, h, cw, ch)
}

fn pad_plane(src: &[u8], sw: u32, sh: u32, dw: u32, dh: u32) -> Vec<u8> {
    let mut dst = vec![0u8; (dw * dh) as usize];
    for y in 0..dh {
        let sy = y.min(sh - 1);
        for x in 0..dw {
            let sx = x.min(sw - 1);
            dst[(y * dw + x) as usize] = src[(sy * sw + sx) as usize];
        }
    }
    dst
}

fn segment(marker: u8, payload: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(payload.len() + 4);
    v.push(0xFF);
    v.push(marker);
    v.extend_from_slice(&((payload.len() + 2) as u16).to_be_bytes());
    v.extend_from_slice(payload);
    v
}

fn dht_table(class_id: u8, bits: &[u8; 16], values: &[u8]) -> Vec<u8> {
    let mut t = Vec::with_capacity(1 + 16 + values.len());
    t.push(class_id);
    t.extend_from_slice(bits);
    t.extend_from_slice(values);
    t
}

fn encode_jpeg(rgba: &[u8], w: u32, h: u32) -> Vec<u8> {
    let (y, cb, cr, yw, yh, cw, ch) = rgb_to_planes(rgba, w, h);

    let yw_pad = yw.div_ceil(16) * 16;
    let yh_pad = yh.div_ceil(16) * 16;
    let cw_pad = cw.div_ceil(8) * 8;
    let ch_pad = ch.div_ceil(8) * 8;

    let y = pad_plane(&y, yw, yh, yw_pad, yh_pad);
    let cb = pad_plane(&cb, cw, ch, cw_pad, ch_pad);
    let cr = pad_plane(&cr, cw, ch, cw_pad, ch_pad);

    let dc_luma = build_huffman(&DC_LUMA_BITS, &DC_VALUES);
    let ac_luma = build_huffman(&AC_LUMA_BITS, &AC_VALUES);
    let dc_chroma = build_huffman(&DC_CHROMA_BITS, &DC_VALUES);
    let ac_chroma = build_huffman(&AC_CHROMA_BITS, &AC_VALUES);

    let cos = build_cos();
    let luma = EncodeTables {
        qtable: &LUMA_QUANT,
        dc_table: &dc_luma,
        ac_table: &ac_luma,
        cos: &cos,
    };
    let chroma = EncodeTables {
        qtable: &CHROMA_QUANT,
        dc_table: &dc_chroma,
        ac_table: &ac_chroma,
        cos: &cos,
    };

    let mut wbits = BitWriter::new();
    let mut prev_y = 0i32;
    let mut prev_cb = 0i32;
    let mut prev_cr = 0i32;

    for my in 0..(yh_pad / 16) {
        for mx in 0..(yw_pad / 16) {
            let ybx = mx * 2;
            let yby = my * 2;
            for (dx, dy) in [(0u32, 0u32), (1, 0), (0, 1), (1, 1)] {
                encode_block(
                    &y,
                    yw_pad,
                    ybx + dx,
                    yby + dy,
                    &luma,
                    &mut prev_y,
                    &mut wbits,
                );
            }
            encode_block(&cb, cw_pad, mx, my, &chroma, &mut prev_cb, &mut wbits);
            encode_block(&cr, cw_pad, mx, my, &chroma, &mut prev_cr, &mut wbits);
        }
    }
    let entropy = wbits.finish();

    // JFIF APP0
    let mut app0 = Vec::new();
    app0.extend_from_slice(b"JFIF\0");
    app0.extend_from_slice(&[1, 1]); // version 1.1
    app0.push(0); // units: aspect ratio only
    app0.extend_from_slice(&[0, 1, 0, 1]); // density
    app0.push(0); // thumbnail width
    app0.push(0); // thumbnail height

    // DQT: both tables in one segment
    let mut dqt = Vec::new();
    dqt.push(0x00);
    dqt.extend_from_slice(&LUMA_QUANT);
    dqt.push(0x01);
    dqt.extend_from_slice(&CHROMA_QUANT);

    // SOF0
    let mut sof = Vec::new();
    sof.push(8); // precision
    sof.extend_from_slice(&(h as u16).to_be_bytes());
    sof.extend_from_slice(&(w as u16).to_be_bytes());
    sof.push(3); // three components
    sof.extend_from_slice(&[1, 0x22, 0x00]); // Y 4:2:0, qtable 0
    sof.extend_from_slice(&[2, 0x11, 0x01]); // Cb, qtable 1
    sof.extend_from_slice(&[3, 0x11, 0x01]); // Cr, qtable 1

    // DHT: four tables in one segment
    let mut dht = Vec::new();
    dht.extend_from_slice(&dht_table(0x00, &DC_LUMA_BITS, &DC_VALUES));
    dht.extend_from_slice(&dht_table(0x01, &DC_CHROMA_BITS, &DC_VALUES));
    dht.extend_from_slice(&dht_table(0x10, &AC_LUMA_BITS, &AC_VALUES));
    dht.extend_from_slice(&dht_table(0x11, &AC_CHROMA_BITS, &AC_VALUES));

    // SOS
    let mut sos = Vec::new();
    sos.push(3);
    sos.extend_from_slice(&[1, 0x00]); // Y: DC 0, AC 0
    sos.extend_from_slice(&[2, 0x11]); // Cb: DC 1, AC 1
    sos.extend_from_slice(&[3, 0x11]); // Cr: DC 1, AC 1
    sos.extend_from_slice(&[0, 63, 0]); // Ss, Se, AhAl

    let mut jpeg = Vec::new();
    jpeg.extend_from_slice(&[0xFF, 0xD8]); // SOI
    jpeg.extend_from_slice(&segment(0xE0, &app0));
    jpeg.extend_from_slice(&segment(0xDB, &dqt));
    jpeg.extend_from_slice(&segment(0xC0, &sof));
    jpeg.extend_from_slice(&segment(0xC4, &dht));
    jpeg.extend_from_slice(&segment(0xDA, &sos));
    jpeg.extend_from_slice(&entropy);
    jpeg.extend_from_slice(&[0xFF, 0xD9]); // EOI
    jpeg
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{
        BeatGrid, Energy, Follow, FollowKind, Look, Moment, MomentKind, Patch, Section, Span,
        Transition, TransitionKind,
    };
    use std::collections::BTreeMap;

    fn reading() -> Reading {
        Reading {
            energy: Energy {
                hz: 20.0,
                low: (0..40)
                    .map(|i| 0.2 + 0.6 * (i as f32 / 20.0).sin().abs())
                    .collect(),
                mid: (0..40)
                    .map(|i| 0.4 + 0.4 * (i as f32 / 20.0).sin())
                    .collect(),
                high: (0..40)
                    .map(|i| 0.1 + 0.3 * (i as f32 / 10.0).sin().abs())
                    .collect(),
                full: (0..40)
                    .map(|i| 0.3 + 0.5 * (i as f32 / 8.0).sin())
                    .collect(),
            },
            moments: vec![
                Moment {
                    kind: MomentKind::Drop,
                    time: 0.5,
                },
                Moment {
                    kind: MomentKind::Build,
                    time: 1.0,
                },
            ],
            hot_cues: vec![],
            beat_grid: BeatGrid {
                bpm: 126.0,
                beats: vec![0.0, 0.47619],
            },
        }
    }

    fn section(start: f32, end: f32, viz: &str) -> Section {
        Section {
            span: Span::new(start, end),
            look: Look {
                viz: viz.to_string(),
                patch: Patch {
                    name: viz.to_string(),
                    values: BTreeMap::new(),
                },
                follow: Follow {
                    by: FollowKind::Moments,
                    amount: 1.0,
                },
            },
            transition: Transition {
                kind: TransitionKind::Cut,
                duration: 0.0,
            },
        }
    }

    fn timeline() -> Timeline {
        Timeline {
            sections: vec![
                section(0.0, 10.0, "loom"),
                section(10.0, 20.0, "sand"),
                section(20.0, 30.0, "wave"),
            ],
        }
    }

    #[test]
    fn shape_sizes_cover_the_three_exports() {
        assert_eq!(Shape::Square.size(), Size::new(1080, 1080));
        assert_eq!(Shape::Portrait4x5.size(), Size::new(1080, 1350));
        assert_eq!(Shape::Portrait9x16.size(), Size::new(1080, 1920));
        assert_eq!(Shape::from_name("1:1"), Some(Shape::Square));
        assert_eq!(Shape::from_name("4:5"), Some(Shape::Portrait4x5));
        assert_eq!(Shape::from_name("9:16"), Some(Shape::Portrait9x16));
        assert_eq!(Shape::from_name("bogus"), None);
    }

    #[test]
    fn frame_count_is_range_times_rate() {
        let spec = |fps| RenderSpec {
            shape: Shape::Square,
            fps,
            start: 0.0,
            end: 0.5,
        };
        assert_eq!(spec(24).frame_count(), 12);
        assert_eq!(spec(30).frame_count(), 15);
        assert_eq!(spec(60).frame_count(), 30);
        // a range offset by a beat start still counts the same length
        let shifted = RenderSpec {
            shape: Shape::Square,
            fps: 30,
            start: 0.25,
            end: 0.75,
        };
        assert_eq!(shifted.frame_count(), 15);
    }

    #[test]
    fn pure_mp4_records_shape_and_frame_count() {
        let r = reading();
        let tl = timeline();
        // Three frames at the full 9:16 size.
        let spec = RenderSpec {
            shape: Shape::Portrait9x16,
            fps: 24,
            start: 0.0,
            end: 3.0 / 24.0,
        };
        let mp4 = render_mp4_pure(&r, &tl, &spec);
        let info = probe_mp4(&mp4).expect("mp4 should be parseable");
        assert_eq!(info.width, 1080);
        assert_eq!(info.height, 1920);
        assert_eq!(info.frame_count, 3);
    }

    #[test]
    fn every_shape_renders_its_dimensions() {
        let r = reading();
        let tl = timeline();
        for (shape, w, h) in [
            (Shape::Square, 1080, 1080),
            (Shape::Portrait4x5, 1080, 1350),
            (Shape::Portrait9x16, 1080, 1920),
        ] {
            let spec = RenderSpec {
                shape,
                fps: 24,
                start: 0.0,
                end: 1.0 / 24.0,
            };
            let mp4 = render_mp4_pure(&r, &tl, &spec);
            let info = probe_mp4(&mp4).expect("mp4 should be parseable");
            assert_eq!((info.width, info.height), (w, h), "shape {shape:?}");
            assert_eq!(info.frame_count, 1, "shape {shape:?}");
        }
    }

    #[test]
    fn render_mp4_produces_a_playable_file() {
        let r = reading();
        let tl = timeline();
        let spec = RenderSpec {
            shape: Shape::Portrait9x16,
            fps: 24,
            start: 0.0,
            end: 1.0 / 24.0,
        };
        let mp4 = render_mp4(&r, &tl, &spec);
        assert!(!mp4.is_empty());
        assert_eq!(&mp4[4..8], b"ftyp", "mp4 must start with an ftyp box");
        let info = probe_mp4(&mp4).expect("mp4 should be parseable");
        assert_eq!((info.width, info.height), (1080, 1920));
    }

    #[test]
    fn shape_name_matches_its_spelling() {
        assert_eq!(Shape::Square.name(), "1:1");
        assert_eq!(Shape::Portrait4x5.name(), "4:5");
        assert_eq!(Shape::Portrait9x16.name(), "9:16");
    }

    #[test]
    fn probe_ffmpeg_accepts_running_binaries_and_rejects_others() {
        assert_eq!(probe_ffmpeg("true").as_deref(), Some("true"));
        assert_eq!(probe_ffmpeg("false"), None);
        assert_eq!(probe_ffmpeg("/definitely/not/a/binary"), None);
    }

    #[test]
    fn render_mp4_ffmpeg_runs() {
        let r = reading();
        let tl = timeline();
        let spec = RenderSpec {
            shape: Shape::Square,
            fps: 24,
            start: 0.0,
            end: 1.0 / 24.0,
        };
        // ffmpeg may or may not be installed; the function must run either way.
        let mp4 = render_mp4_ffmpeg(&r, &tl, &spec);
        assert!(mp4.as_deref().is_none_or(|m| &m[4..8] == b"ftyp"));
    }

    #[test]
    fn encode_mp4_picks_pure_when_no_or_broken_ffmpeg() {
        let r = reading();
        let tl = timeline();
        let spec = RenderSpec {
            shape: Shape::Square,
            fps: 24,
            start: 0.0,
            end: 1.0 / 24.0,
        };
        let frames = render_frames(&r, &tl, &spec);
        let size = spec.shape.size();

        let no_ffmpeg = encode_mp4(&frames, size.width, size.height, spec.fps, None);
        assert_eq!(&no_ffmpeg[4..8], b"ftyp");
        let broken = encode_mp4(
            &frames,
            size.width,
            size.height,
            spec.fps,
            Some("/nonexistent"),
        );
        assert_eq!(&broken[4..8], b"ftyp");
        assert_eq!(no_ffmpeg, broken);
    }

    #[test]
    fn encode_ffmpeg_with_returns_none_when_the_encoder_fails() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("deadsh0w-ffmpeg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let fake = dir.join("fake-ffmpeg");
        // Reads its input to EOF, then exits non-zero: the encode reports failure.
        std::fs::write(&fake, "#!/bin/sh\ncat > /dev/null\nexit 1\n").unwrap();
        let mut perms = std::fs::metadata(&fake).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&fake, perms).unwrap();

        let r = reading();
        let tl = timeline();
        let spec = RenderSpec {
            shape: Shape::Square,
            fps: 24,
            start: 0.0,
            end: 1.0 / 24.0,
        };
        let frames = render_frames(&r, &tl, &spec);
        let size = spec.shape.size();
        let out = encode_ffmpeg_with(
            fake.to_str().unwrap(),
            &frames,
            size.width,
            size.height,
            spec.fps,
        );
        assert_eq!(out, None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn mux_mp4_handles_no_frames() {
        let mp4 = mux_mp4(&[], 1080, 1920, 24);
        assert_eq!(&mp4[4..8], b"ftyp");
        let info = probe_mp4(&mp4).expect("empty muxer is still parseable");
        assert_eq!((info.width, info.height), (1080, 1920));
        assert_eq!(info.frame_count, 0);
    }

    #[test]
    fn box_walking_rejects_malformed_input() {
        assert_eq!(read_u32(&[1, 2, 3], 0), None);
        assert_eq!(top_box(b"", b"moov"), None);
        assert_eq!(top_box(&[0, 0, 0, 4, 0, 0, 0, 0], b"moov"), None);
        assert_eq!(top_box(&[0, 0, 0, 200, 0, 0, 0, 0], b"moov"), None);
        assert_eq!(
            top_box(&[0, 0, 0, 8, b'f', b't', b'y', b'p'], b"moov"),
            None
        );
        let parent = (0usize, 8usize);
        assert_eq!(child_box(b"", parent, b"trak"), None);
        assert_eq!(
            child_box(&[0, 0, 0, 200, 0, 0, 0, 0], parent, b"trak"),
            None
        );
        assert_eq!(
            child_box(&[0, 0, 0, 8, b'm', b'd', b'i', b'a'], parent, b"trak"),
            None
        );
    }

    #[test]
    fn bit_writer_finish_stuffs_a_trailing_0xff() {
        let mut w = BitWriter::new();
        w.write_bits(0b1111, 4);
        let out = w.finish();
        assert_eq!(out, vec![0xFF, 0x00]);
    }
}
