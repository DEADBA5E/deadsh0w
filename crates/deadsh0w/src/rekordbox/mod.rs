//! The rekordbox reader: a USB export's `PIONEER/` tree and the desktop
//! library's `master.db`, read into readings.
//!
//! In: `rekordbox.xml` (the USB export's tracks), the `USBANLZ/` analysis
//! files (each track's grid, cues, phrases, and waveforms), and the desktop
//! library's SQLCipher-encrypted `master.db` (the same tracks, joined to
//! artist, album, genre, key, and label). Out: one [`Reading`] per track,
//! with the track's identity, its beat grid, and its waveforms — and a
//! [`Reading::to_render`] view that hands the renderer the analysis it draws
//! from. A pure parser: nothing here writes, and nothing touches the audio.
//!
//! This is the reader half of DEADCA7's rekordbox work (`Rekordbox`'s
//! `MasterDB` and `Pioneer`'s `Anlz`), ported from Swift.

pub mod anlz;
pub mod masterdb;
pub mod xml;

mod aes;
mod blowfish;
mod sha512;
mod sqlcipher;

use std::path::Path;

use rend3r::{BeatGrid, Energy, HotCue, Moment, MomentKind};

pub use anlz::{Analysis, AnlzFile, Beat, Cue, Phrase, Waveform};

/// A reader failure, in words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    pub message: String,
}

impl Error {
    pub fn new(message: impl Into<String>) -> Self {
        Error {
            message: message.into(),
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

/// The crate's result type.
pub type Result<T> = std::result::Result<T, Error>;

/// A track as `rekordbox.xml` lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    /// The export's `TrackID`.
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub genre: String,
    /// The musical key (`12A`, `06A`, …), as `Tonality`.
    pub key: String,
    /// The record label, as `Label` (`rekordbox.xml`) or `djmdLabel`
    /// (`master.db`).
    pub label: String,
    /// Tempo in BPM.
    pub bpm: f32,
    /// Length in seconds.
    pub duration: f32,
    /// The `Location` as written (a `file://` URI).
    pub location: String,
    /// The path on the stick (`/Contents/…`), derived from `Location`.
    pub content_path: String,
    /// The audio file's name.
    pub file_name: String,
}

/// A beat grid: the tempo and the beat positions in seconds.
#[derive(Debug, Clone, PartialEq)]
pub struct Grid {
    pub bpm: f32,
    pub beats: Vec<f32>,
}

/// One track read whole: its identity, its grid, and its analysis.
#[derive(Debug, Clone, PartialEq)]
pub struct Reading {
    pub track: Track,
    pub grid: Grid,
    /// Every waveform section the analysis files keep, by source then kind.
    pub waveforms: Vec<Waveform>,
    /// Hot cues and memory points, one per slot and time.
    pub cues: Vec<Cue>,
    /// The song structure (`PSSI`).
    pub phrases: Vec<Phrase>,
}

impl Reading {
    /// The renderer's view of this reading: energy bands from the three-band
    /// waveform, the beat grid, hot cues, and phrase moments.
    pub fn to_render(&self) -> rend3r::Reading {
        rend3r::Reading {
            energy: self.energy(),
            moments: self.moments(),
            hot_cues: self.hot_cues(),
            beat_grid: BeatGrid {
                bpm: self.grid.bpm,
                beats: self.grid.beats.clone(),
            },
        }
    }

    /// Energy bands: low/mid/high from the three-band detail, full from the
    /// mono detail (or the bands' peak when there is no mono detail).
    fn energy(&self) -> Energy {
        let three_band = self
            .waveforms
            .iter()
            .find(|w| w.kind() == "three_band_detail");
        let mono_detail = self.waveforms.iter().find(|w| w.kind() == "mono_detail");

        let hz = three_band
            .map(|w| w.rate as f32)
            .filter(|r| *r > 0.0)
            .or_else(|| mono_detail.map(|w| w.rate as f32).filter(|r| *r > 0.0))
            .unwrap_or(20.0);

        let (low, mid, high) = match three_band {
            Some(w) => {
                let n = (w.data.len() / 3).min(w.num_entries as usize);
                let mut low = Vec::with_capacity(n);
                let mut mid = Vec::with_capacity(n);
                let mut high = Vec::with_capacity(n);
                for i in 0..n {
                    low.push((w.data[i * 3] as f32 / 127.0).clamp(0.0, 1.0));
                    mid.push((w.data[i * 3 + 1] as f32 / 127.0).clamp(0.0, 1.0));
                    high.push((w.data[i * 3 + 2] as f32 / 127.0).clamp(0.0, 1.0));
                }
                (low, mid, high)
            }
            None => (Vec::new(), Vec::new(), Vec::new()),
        };

        let full = match mono_detail {
            Some(w) => {
                let n = (w.data.len()).min(w.num_entries as usize);
                w.data[..n]
                    .iter()
                    .map(|&v| (v as f32 / 255.0).clamp(0.0, 1.0))
                    .collect()
            }
            None => low
                .iter()
                .zip(mid.iter())
                .zip(high.iter())
                .map(|((l, m), h)| l.max(*m).max(*h))
                .collect(),
        };

        Energy {
            hz,
            low,
            mid,
            high,
            full,
        }
    }

    /// Each phrase as a phrase moment at its beat's time.
    fn moments(&self) -> Vec<Moment> {
        self.phrases
            .iter()
            .filter_map(|p| {
                let at = p.beat as usize;
                if at == 0 {
                    return None;
                }
                let time = *self.grid.beats.get(at - 1)?;
                Some(Moment {
                    kind: MomentKind::Phrase,
                    time,
                })
            })
            .collect()
    }

    /// The hot cues, one per slot, in time order.
    fn hot_cues(&self) -> Vec<HotCue> {
        let mut seen = std::collections::HashSet::new();
        let mut out: Vec<HotCue> = self
            .cues
            .iter()
            .filter(|c| c.hot_cue > 0 && c.type_ == 1)
            .filter(|c| seen.insert(c.hot_cue))
            .map(|c| HotCue {
                label: hot_cue_label(c.hot_cue),
                time: c.time_ms as f32 / 1000.0,
            })
            .collect();
        out.sort_by(|a, b| {
            a.time
                .partial_cmp(&b.time)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        out
    }
}

/// A hot cue slot (1 = A) as its label.
fn hot_cue_label(slot: u32) -> String {
    if (1..=8).contains(&slot) {
        char::from(b'A' + (slot - 1) as u8).to_string()
    } else {
        format!("cue {slot}")
    }
}

/// The `USBANLZ` directory rekordbox derives for a content path, as
/// `/PIONEER/USBANLZ/Pxxx/xxxxxxxx`.
pub fn usbanlz_directory(content_path: &str) -> String {
    let mut hash: u32 = 0;
    for c in content_path.chars() {
        hash = hash
            .wrapping_mul(0x34F5_501D)
            .wrapping_add((c as u32).wrapping_mul(0x93B6));
    }
    let part2 = hash % 0x30D43;
    let mut part1 = ((part2 >> 2) & 0x4000) | (part2 & 0x2000);
    part1 = (part1 >> 3) | (part2 & 0x200);
    part1 = (part1 >> 1) | (part2 & 0xC0);
    part1 >>= 3;
    part1 = (part1 | (part2 & 0x4)) >> 1;
    part1 |= part2 & 0x1;
    format!("/PIONEER/USBANLZ/P{part1:03X}/{part2:08X}")
}

/// Read a `PIONEER/` export tree into one [`Reading`] per track.
pub fn read_export(root: &Path) -> Result<Vec<Reading>> {
    let xml_path = root.join("rekordbox.xml");
    let xml = std::fs::read_to_string(&xml_path)
        .map_err(|e| Error::new(format!("read {}: {e}", xml_path.display())))?;
    read_tracks(&xml)?
        .into_iter()
        .map(|track| {
            let analysis = read_analysis(root, &track.content_path)?;
            Ok(reading_from(track, analysis))
        })
        .collect()
}

/// The tracks `rekordbox.xml` lists, in order.
pub fn read_tracks(xml: &str) -> Result<Vec<Track>> {
    Ok(xml::elements(xml)?
        .into_iter()
        .filter(|e| e.name == "TRACK" && e.attr("Location").is_some())
        .map(|e| track_from(&e))
        .collect())
}

fn track_from(e: &xml::Element) -> Track {
    let location = e.attr("Location").unwrap_or_default().to_string();
    let content_path = content_path(&location);
    let file_name = content_path
        .rsplit('/')
        .next()
        .unwrap_or(&content_path)
        .to_string();
    Track {
        id: e.attr("TrackID").unwrap_or_default().to_string(),
        title: e.attr("Name").unwrap_or_default().to_string(),
        artist: e.attr("Artist").unwrap_or_default().to_string(),
        album: e.attr("Album").unwrap_or_default().to_string(),
        genre: e.attr("Genre").unwrap_or_default().to_string(),
        key: e.attr("Tonality").unwrap_or_default().to_string(),
        label: e.attr("Label").unwrap_or_default().to_string(),
        bpm: e
            .attr("AverageBpm")
            .and_then(|s| s.parse().ok())
            .unwrap_or(0.0),
        duration: e
            .attr("TotalTime")
            .and_then(|s| s.parse().ok())
            .unwrap_or(0.0),
        location,
        content_path,
        file_name,
    }
}

/// The content path from a `file://` `Location` (the host dropped).
fn content_path(location: &str) -> String {
    let Some(rest) = location.strip_prefix("file://") else {
        return location.to_string();
    };
    match rest.find('/') {
        Some(slash) => rest[slash..].to_string(),
        None => rest.to_string(),
    }
}

fn reading_from(track: Track, analysis: Option<Analysis>) -> Reading {
    let Some(analysis) = analysis else {
        return Reading {
            track,
            grid: Grid {
                bpm: 0.0,
                beats: Vec::new(),
            },
            waveforms: Vec::new(),
            cues: Vec::new(),
            phrases: Vec::new(),
        };
    };
    let beats = analysis.beats();
    let grid = Grid {
        bpm: bpm_from_beats(&beats),
        beats: beats.iter().map(|b| b.time_ms as f32 / 1000.0).collect(),
    };
    Reading {
        track,
        grid,
        waveforms: analysis.waveforms(),
        cues: analysis.cues(),
        phrases: analysis.phrases(),
    }
}

/// The track's tempo from its beats: the average across them, or the first
/// beat's own tempo when there is only one.
fn bpm_from_beats(beats: &[Beat]) -> f32 {
    match (beats.first(), beats.last()) {
        (Some(first), Some(last)) if beats.len() > 1 && last.time_ms > first.time_ms => {
            60_000.0 * (beats.len() as f32 - 1.0) / (last.time_ms - first.time_ms) as f32
        }
        (Some(first), _) => first.tempo_x100 as f32 / 100.0,
        _ => 0.0,
    }
}

fn read_analysis(root: &Path, content_path: &str) -> Result<Option<Analysis>> {
    let full = usbanlz_directory(content_path);
    let rel = full
        .trim_start_matches('/')
        .strip_prefix("PIONEER/")
        .unwrap_or_else(|| full.trim_start_matches('/'));
    let dir = root.join(rel);
    let mut files = Vec::new();
    for (name, extension) in [
        ("ANLZ0000.DAT", "DAT"),
        ("ANLZ0000.EXT", "EXT"),
        ("ANLZ0000.2EX", "2EX"),
    ] {
        let path = dir.join(name);
        let Ok(data) = std::fs::read(&path) else {
            continue;
        };
        files.push(anlz::read_with_extension(&data, extension)?);
    }
    if files.is_empty() {
        return Ok(None);
    }
    let audio_path = files
        .iter()
        .map(AnlzFile::audio_path)
        .find(|p| !p.is_empty())
        .unwrap_or_default();
    Ok(Some(Analysis { audio_path, files }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture_root() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/rekordbox/PIONEER")
    }

    #[test]
    fn usbanlz_directories_match_rekordbox() {
        let cases = [
            ("", "/PIONEER/USBANLZ/P000/00000000"),
            (
                "/Contents/Artist/Title.mp3",
                "/PIONEER/USBANLZ/P00C/0002D9EA",
            ),
            ("/Contents/a.aiff", "/PIONEER/USBANLZ/P04D/000309E1"),
            (
                "/Contents/\u{dc} \u{e9}/\u{65e5}\u{672c} #1.wav",
                "/PIONEER/USBANLZ/P068/00016482",
            ),
        ];
        for (path, want) in cases {
            assert_eq!(usbanlz_directory(path), want, "{path}");
        }
    }

    #[test]
    fn a_fixture_export_reads_into_readings_with_grids_and_waveforms() {
        let readings = read_export(&fixture_root()).unwrap();
        assert_eq!(readings.len(), 2);

        let acid = &readings[0];
        assert_eq!(acid.track.title, "Acid Gato");
        assert_eq!(acid.track.artist, "Leo Leonski, Shoao");
        assert_eq!(acid.track.key, "12A");
        assert_eq!(acid.track.bpm, 125.0);
        assert_eq!(
            acid.track.file_name,
            "12A - 125 - Leo Leonski, Shoao - Acid Gato .aiff"
        );

        // The grid: 656 beats at 125 BPM.
        assert_eq!(acid.grid.beats.len(), 656);
        assert!(
            (acid.grid.bpm - 125.0).abs() < 0.01,
            "bpm {}",
            acid.grid.bpm
        );
        assert_eq!(acid.grid.beats[0], 0.479);
        assert_eq!(*acid.grid.beats.last().unwrap(), 314.879);

        // The waveforms: mono preview/detail and the three-band detail.
        let kinds: Vec<&str> = acid.waveforms.iter().map(|w| w.kind()).collect();
        assert!(kinds.contains(&"mono_preview"));
        assert!(kinds.contains(&"mono_detail"));
        assert!(kinds.contains(&"three_band_detail"));
        assert!(kinds.contains(&"three_band_preview"));

        // The renderer's view has the bands, grid, and hot cues.
        let render = acid.to_render();
        assert_eq!(render.energy.hz, 150.0);
        assert_eq!(render.energy.low.len(), 47260);
        assert_eq!(render.energy.mid.len(), 47260);
        assert_eq!(render.energy.high.len(), 47260);
        assert_eq!(render.energy.full.len(), 47260);
        assert_eq!(render.beat_grid.bpm, 125.0);
        assert_eq!(render.beat_grid.beats.len(), 656);
        assert!(!render.hot_cues.is_empty());
        assert!(!render.moments.is_empty());

        // The second track has no analysis files: empty grid and waveforms.
        let windowlicker = &readings[1];
        assert_eq!(windowlicker.track.title, "Windowlicker");
        assert!(windowlicker.grid.beats.is_empty());
        assert!(windowlicker.waveforms.is_empty());
        assert_eq!(windowlicker.to_render().energy.low.len(), 0);
    }

    #[test]
    fn content_path_drops_the_file_host() {
        assert_eq!(
            content_path("file://localhost/Contents/A/a.mp3"),
            "/Contents/A/a.mp3"
        );
        assert_eq!(content_path("file:///Contents/a.aiff"), "/Contents/a.aiff");
        assert_eq!(
            content_path("/Volumes/S/Contents/a.mp3"),
            "/Volumes/S/Contents/a.mp3"
        );
    }

    #[test]
    fn bpm_comes_from_the_grid_span() {
        let beats = vec![
            Beat {
                beat_number: 2,
                tempo_x100: 12500,
                time_ms: 479,
            },
            Beat {
                beat_number: 3,
                tempo_x100: 12500,
                time_ms: 959,
            },
        ];
        assert!((bpm_from_beats(&beats) - 125.0).abs() < 0.01);
        let one = vec![Beat {
            beat_number: 1,
            tempo_x100: 12400,
            time_ms: 0,
        }];
        assert_eq!(bpm_from_beats(&one), 124.0);
        assert_eq!(bpm_from_beats(&[]), 0.0);
    }

    #[test]
    fn hot_cue_labels_run_a_to_h() {
        assert_eq!(hot_cue_label(1), "A");
        assert_eq!(hot_cue_label(8), "H");
        assert_eq!(hot_cue_label(9), "cue 9");
    }
}
