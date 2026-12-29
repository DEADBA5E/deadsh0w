//! Turn ISOSCELES's preset previews into the tracker's scene pictures.
//!
//! The Cream of the Crop archive ships a 150x150 preview beside each of the
//! 9,795 presets. The tracker shows a 16:9 tile, so each preview is scaled to
//! cover 160x90 (centred) and written back as JPEG quality 80 — the same
//! size and quality the droid keeps when it takes a scene's picture itself.
//!
//! Usage: scene-pictures <src> <dst>
//! Walks <src> for `*.jpg`, writes each to the same relative path under <dst>,
//! skipping pictures already made.

use image::imageops::FilterType;
use std::path::{Path, PathBuf};

const W: u32 = 160;
const H: u32 = 90;
const QUALITY: u8 = 80;

fn main() {
    let mut args = std::env::args_os().skip(1);
    let (Some(src), Some(dst)) = (args.next(), args.next()) else {
        eprintln!("usage: scene-pictures <src> <dst>");
        std::process::exit(2);
    };
    let src = PathBuf::from(src);
    let dst = PathBuf::from(dst);

    let mut found: Vec<PathBuf> = Vec::new();
    let mut walked = |path: &Path| {
        if path.extension().is_some_and(|e| e == "jpg") {
            found.push(path.to_path_buf());
        }
    };
    walk(&src, &mut walked);
    found.sort();

    let mut made = 0usize;
    let mut kept = 0usize;
    let mut failed: Vec<String> = Vec::new();
    for (i, file) in found.iter().enumerate() {
        let rel = file.strip_prefix(&src).unwrap_or(file);
        let out = dst.join(rel);
        if out.is_file() {
            kept += 1;
            continue;
        }
        match make(file, &out) {
            Ok(()) => made += 1,
            Err(e) => failed.push(format!("{rel}: {e}", rel = rel.display())),
        }
        if (i + 1) % 1000 == 0 {
            eprintln!("scene-pictures: {}/{}", i + 1, found.len());
        }
    }
    println!(
        "scene-pictures: {} made, {} already there, {} failed",
        made,
        kept,
        failed.len()
    );
    for f in &failed {
        eprintln!("scene-pictures: {f}");
    }
    if !failed.is_empty() {
        std::process::exit(1);
    }
}

/// A JPEG preview, scaled to cover 160x90 and written at quality 80.
fn make(src: &Path, dst: &Path) -> Result<(), String> {
    let img = image::open(src).map_err(|e| e.to_string())?;
    let filled = img.resize_to_fill(W, H, FilterType::Triangle);
    let rgb = filled.to_rgb8();
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, QUALITY)
        .encode(rgb.as_raw(), W, H, image::ExtendedColorType::Rgb8)
        .map_err(|e| e.to_string())?;
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = dst.with_extension("jpg.tmp");
    std::fs::write(&tmp, &jpeg).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, dst).map_err(|e| e.to_string())?;
    Ok(())
}

/// Recursively walk a directory, calling `f` for every file.
fn walk(dir: &Path, f: &mut dyn FnMut(&Path)) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, f);
        } else {
            f(&path);
        }
    }
}
