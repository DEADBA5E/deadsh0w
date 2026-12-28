//! Pioneer's ANLZ analysis files (`ANLZ0000.DAT`, `.EXT`, `.2EX`), read.
//!
//! A file is the `PMAI` header, its tagged sections kept byte for byte, and
//! whatever trails them; the tags the deadguild uses are parsed out of those
//! bytes on demand. This is the reader half of DEADCA7's `Anlz` module, ported
//! from Swift.

use crate::rekordbox::{Error, Result};

/// Big-endian `u16` from `bytes` at `at`.
pub(crate) fn be16(bytes: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([bytes[at], bytes[at + 1]])
}

/// Big-endian `u32` from `bytes` at `at`.
pub(crate) fn be32(bytes: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

/// UTF-16BE up to the first NUL.
pub(crate) fn utf16be_string(bytes: &[u8]) -> String {
    let mut units = Vec::with_capacity(bytes.len() / 2);
    let mut i = 0;
    while i + 1 < bytes.len() {
        let c = u16::from_be_bytes([bytes[i], bytes[i + 1]]);
        if c == 0 {
            break;
        }
        units.push(c);
        i += 2;
    }
    String::from_utf16_lossy(&units)
}

/// One beat of a track's grid: its 1-based number in the bar, the tempo at
/// that beat (x100), and its time in milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Beat {
    pub beat_number: u16,
    pub tempo_x100: u16,
    pub time_ms: u32,
}

/// A hot cue or memory point, as `PCOB`/`PCO2` keep it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cue {
    pub hot_cue: u32,
    pub list_type: u32,
    pub loop_time_ms: u32,
    pub time_ms: u32,
    pub source: String,
    /// 1 for a cue, 2 for a loop.
    pub type_: u8,
    pub comment: String,
    pub color_id: u8,
    pub color_code: u8,
    pub red: u8,
    pub green: u8,
    pub blue: u8,
    pub loop_numerator: u16,
    pub loop_denominator: u16,
}

/// A song-structure phrase, as `PSSI` keeps it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Phrase {
    pub beat: u16,
    pub index: u16,
    pub k1: u8,
    pub k2: u8,
    pub k3: u8,
    pub kind: u16,
    pub mood: u16,
}

impl Phrase {
    /// The phrase's kind label (rekordbox's name for it).
    pub fn kind_label(&self) -> String {
        phrase_kind_label(*self)
    }

    /// The phrase's mood label ("high", "mid", "low", or `mood_N`).
    pub fn mood_label(&self) -> String {
        phrase_mood_label(self.mood)
    }
}

/// A waveform section: its fourCC tag, framing, and the raw entry bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Waveform {
    pub fourcc: String,
    /// The entry bytes for the data, or a section kind (PWVC) when not data.
    pub entry_bytes_or_kind: u32,
    pub format: u32,
    pub num_entries: u32,
    /// Entries per second; 0 where the section does not name one.
    pub rate: u16,
    pub source: String,
    pub data: Vec<u8>,
}

impl Waveform {
    /// The entry size in bytes; 1 for the mono previews, else the section's.
    pub fn entry_bytes(&self) -> u32 {
        if self.entry_bytes_or_kind != 0 {
            self.entry_bytes_or_kind
        } else if self.fourcc == "PWAV" || self.fourcc == "PWV2" {
            1
        } else {
            0
        }
    }

    /// The waveform kind's deadguild name (`mono_preview`, `three_band_detail`,
    /// …).
    pub fn kind(&self) -> &'static str {
        waveform_kind_label(&self.fourcc)
    }
}

/// One tagged section, kept whole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tag {
    pub fourcc: String,
    pub len_header: u32,
    pub raw: Vec<u8>,
}

impl Tag {
    /// The bytes after the tag's own header word.
    fn payload(&self) -> &[u8] {
        let n = self.len_header as usize;
        if n > self.raw.len() {
            &[]
        } else {
            &self.raw[n..]
        }
    }

    /// What follows the twelve bytes of framing.
    fn body(&self) -> &[u8] {
        if self.raw.len() <= 12 {
            &[]
        } else {
            &self.raw[12..]
        }
    }
}

/// One ANLZ file, read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnlzFile {
    pub header: Vec<u8>,
    pub tags: Vec<Tag>,
    pub trailer: Vec<u8>,
    /// The file's extension ("DAT", "EXT", or "2EX").
    pub extension: String,
}

impl AnlzFile {
    /// The first tag with this fourCC, if any.
    pub fn tag(&self, fourcc: &str) -> Option<&Tag> {
        self.tags.iter().find(|t| t.fourcc == fourcc)
    }

    /// Every tag with this fourCC.
    pub fn tags(&self, fourcc: &str) -> Vec<&Tag> {
        self.tags.iter().filter(|t| t.fourcc == fourcc).collect()
    }

    /// The audio path `PPTH` records.
    pub fn audio_path(&self) -> String {
        let Some(t) = self.tag("PPTH") else {
            return String::new();
        };
        if t.raw.len() < 16 {
            return String::new();
        }
        let n = be32(&t.raw, 12) as usize;
        let end = (16 + n).min(t.raw.len());
        utf16be_string(&t.raw[16..end])
    }

    /// The beat grid `PQTZ` records.
    pub fn beats(&self) -> Vec<Beat> {
        let Some(t) = self.tag("PQTZ") else {
            return Vec::new();
        };
        if t.raw.len() < 24 {
            return Vec::new();
        }
        let p = t.payload();
        let mut out = Vec::with_capacity(p.len() / 8);
        let mut off = 0;
        while off + 8 <= p.len() {
            out.push(Beat {
                beat_number: be16(p, off),
                tempo_x100: be16(p, off + 2),
                time_ms: be32(p, off + 4),
            });
            off += 8;
        }
        out
    }

    /// Every cue the file keeps (`PCOB` then `PCO2`).
    pub fn cues(&self) -> Vec<Cue> {
        let mut out: Vec<Cue> = Vec::new();
        for t in self.tags("PCOB") {
            out.extend(parse_pcob(&self.extension, t.body()));
        }
        for t in self.tags("PCO2") {
            out.extend(parse_pco2(&self.extension, t.body()));
        }
        out
    }

    /// The phrases `PSSI` records.
    pub fn phrases(&self) -> Vec<Phrase> {
        let Some(t) = self.tag("PSSI") else {
            return Vec::new();
        };
        if t.raw.len() < 20 {
            return Vec::new();
        }
        let b = &t.raw;
        let count = be16(b, 16);
        let masked = &b[18..];
        let mut plain = vec![0u8; masked.len()];
        for (i, &c) in masked.iter().enumerate() {
            plain[i] = c ^ PSSI_MASK[i % PSSI_MASK.len()].wrapping_add((count & 0xff) as u8);
        }
        let mood = if plain.len() >= 2 { be16(&plain, 0) } else { 0 };
        let mut out = Vec::with_capacity(count as usize);
        for i in 0..count as usize {
            let off = 14 + i * 24;
            if off + 14 > plain.len() {
                break;
            }
            out.push(Phrase {
                beat: be16(&plain, off + 2),
                index: be16(&plain, off),
                k1: plain[off + 7],
                k2: plain[off + 9],
                k3: plain[off + 13],
                kind: be16(&plain, off + 4),
                mood,
            });
        }
        out
    }

    /// Every waveform section the file keeps.
    pub fn waveforms(&self) -> Vec<Waveform> {
        self.tags
            .iter()
            .filter_map(|t| parse_waveform(&self.extension, t))
            .collect()
    }
}

/// A track's three files read together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Analysis {
    pub audio_path: String,
    pub files: Vec<AnlzFile>,
}

impl Analysis {
    /// The first file's beats that has any.
    pub fn beats(&self) -> Vec<Beat> {
        self.files
            .iter()
            .map(AnlzFile::beats)
            .find(|b| !b.is_empty())
            .unwrap_or_default()
    }

    /// Every file's cues, one per slot and time, in the order the files list
    /// them (hot cues, then memory cues).
    pub fn cues(&self) -> Vec<Cue> {
        merge_cues(&self.files)
    }

    /// The first file's phrases that has any.
    pub fn phrases(&self) -> Vec<Phrase> {
        self.files
            .iter()
            .map(AnlzFile::phrases)
            .find(|p| !p.is_empty())
            .unwrap_or_default()
    }

    /// Every waveform, by source then kind then file order.
    pub fn waveforms(&self) -> Vec<Waveform> {
        let mut ws: Vec<(usize, Waveform)> = self
            .files
            .iter()
            .enumerate()
            .flat_map(|(i, f)| f.waveforms().into_iter().map(move |w| (i, w)))
            .collect();
        ws.sort_by(|(ia, a), (ib, b)| (&a.source, &a.fourcc, ia).cmp(&(&b.source, &b.fourcc, ib)));
        ws.into_iter().map(|(_, w)| w).collect()
    }
}

/// Read one ANLZ file's bytes.
pub fn read(data: &[u8]) -> Result<AnlzFile> {
    if data.len() < 28 || &data[0..4] != b"PMAI" {
        return Err(Error::new("not an ANLZ file"));
    }
    let len_header = be32(data, 4) as usize;
    let len_file = be32(data, 8) as usize;
    if len_header > data.len() || len_file > data.len() {
        return Err(Error::new(format!(
            "header {len_header} / file {len_file} exceed {} bytes",
            data.len()
        )));
    }
    let header = data[0..len_header].to_vec();
    let mut tags = Vec::new();
    let mut trailer = Vec::new();
    let mut off = len_header;
    while off + 12 <= len_file {
        let fourcc = &data[off..off + 4];
        if !fourcc.iter().all(|&b| (0x20..=0x7e).contains(&b)) {
            trailer = data[off..].to_vec();
            return Ok(AnlzFile {
                header,
                tags,
                trailer,
                extension: String::new(),
            });
        }
        let tag_header = be32(data, off + 4);
        let len_tag = be32(data, off + 8) as usize;
        if len_tag < 12 || off + len_tag > data.len() {
            return Err(Error::new(format!(
                "tag \"{}\" at {off} has invalid length {len_tag}",
                String::from_utf8_lossy(fourcc)
            )));
        }
        tags.push(Tag {
            fourcc: String::from_utf8_lossy(fourcc).into_owned(),
            len_header: tag_header,
            raw: data[off..off + len_tag].to_vec(),
        });
        off += len_tag;
    }
    Ok(AnlzFile {
        header,
        tags,
        trailer,
        extension: String::new(),
    })
}

/// Read an ANLZ file's bytes, tagging it with its extension (`DAT`, `EXT`,
/// `2EX`).
pub fn read_with_extension(data: &[u8], extension: &str) -> Result<AnlzFile> {
    let mut f = read(data)?;
    f.extension = extension.to_ascii_uppercase();
    Ok(f)
}

fn parse_pcob(source: &str, p: &[u8]) -> Vec<Cue> {
    if p.len() < 12 {
        return Vec::new();
    }
    let list_type = be32(p, 0);
    let mut out = Vec::new();
    let mut off = 0;
    while off + 40 <= p.len() {
        if &p[off..off + 4] != b"PCPT" {
            off += 1;
            continue;
        }
        let entry_len = be32(p, off + 8) as usize;
        if entry_len == 0 || off + entry_len > p.len() {
            break;
        }
        out.push(Cue {
            hot_cue: be32(p, off + 12),
            list_type,
            loop_time_ms: be32(p, off + 36),
            time_ms: be32(p, off + 32),
            source: source.to_string(),
            type_: p[off + 28],
            comment: String::new(),
            color_id: 0,
            color_code: 0,
            red: 0,
            green: 0,
            blue: 0,
            loop_numerator: 0,
            loop_denominator: 0,
        });
        off += entry_len;
    }
    out
}

fn parse_pco2(source: &str, p: &[u8]) -> Vec<Cue> {
    if p.len() < 8 {
        return Vec::new();
    }
    let list_type = be32(p, 0);
    let mut out = Vec::new();
    let mut off = 0;
    while off + 44 <= p.len() {
        if &p[off..off + 4] != b"PCP2" {
            off += 1;
            continue;
        }
        let entry_len = be32(p, off + 8) as usize;
        if entry_len == 0 || off + entry_len > p.len() {
            break;
        }
        let mut cue = Cue {
            color_id: p[off + 28],
            hot_cue: be32(p, off + 12),
            list_type,
            loop_time_ms: be32(p, off + 24),
            time_ms: be32(p, off + 20),
            source: source.to_string(),
            type_: p[off + 16],
            comment: String::new(),
            color_code: 0,
            red: 0,
            green: 0,
            blue: 0,
            loop_numerator: 0,
            loop_denominator: 0,
        };
        if off + 34 <= off + entry_len {
            cue.loop_numerator = be16(p, off + 30);
            cue.loop_denominator = be16(p, off + 32);
        }
        let comment_len = be32(p, off + 40) as usize;
        if comment_len > 0 && off + 44 + comment_len <= off + entry_len {
            cue.comment = utf16be_string(&p[off + 44..off + 44 + comment_len]);
        }
        let color_at = off + 44 + comment_len;
        if color_at + 4 <= off + entry_len {
            cue.color_code = p[color_at];
            cue.red = p[color_at + 1];
            cue.green = p[color_at + 2];
            cue.blue = p[color_at + 3];
        }
        out.push(cue);
        off += entry_len;
    }
    out
}

fn parse_waveform(source: &str, t: &Tag) -> Option<Waveform> {
    let p = t.body();
    let mut w = Waveform {
        fourcc: t.fourcc.clone(),
        entry_bytes_or_kind: 0,
        format: 0,
        num_entries: 0,
        rate: 0,
        source: source.to_string(),
        data: Vec::new(),
    };
    match t.fourcc.as_str() {
        "PWAV" | "PWV2" => {
            if p.len() < 8 {
                return None;
            }
            w.num_entries = be32(p, 0);
            w.format = be32(p, 4);
            w.data = p[8..].to_vec();
        }
        "PWV3" | "PWV7" => {
            if p.len() < 12 {
                return None;
            }
            w.entry_bytes_or_kind = be32(p, 0);
            w.num_entries = be32(p, 4);
            w.rate = be16(p, 8);
            w.data = p[12..].to_vec();
        }
        "PWV4" | "PWV5" => {
            if p.len() < 12 {
                return None;
            }
            w.entry_bytes_or_kind = be32(p, 0);
            w.num_entries = be32(p, 4);
            w.data = p[12..].to_vec();
        }
        "PWV6" => {
            if p.len() < 8 {
                return None;
            }
            w.entry_bytes_or_kind = be32(p, 0);
            w.num_entries = be32(p, 4);
            w.data = p[8..].to_vec();
        }
        "PWVC" => {
            if p.len() < 8 {
                return None;
            }
            w.entry_bytes_or_kind = 2;
            w.num_entries = 3;
            w.data = p[2..8].to_vec();
        }
        "PQT2" | "PSSI" => {
            w.entry_bytes_or_kind = 1;
            w.num_entries = t.raw.len() as u32;
            w.data = t.raw.clone();
        }
        _ => return None,
    }
    Some(w)
}

/// The waveform fourCC's deadguild name.
pub fn waveform_kind_label(fourcc: &str) -> &'static str {
    match fourcc {
        "PWAV" => "mono_preview",
        "PWV2" => "mono_tiny_preview",
        "PWV3" => "mono_detail",
        "PWV4" => "color_preview",
        "PWV5" => "color_detail",
        "PWV6" => "three_band_preview",
        "PWV7" => "three_band_detail",
        "PWVC" => "three_band_scales",
        "PQT2" => "pqt2_raw",
        "PSSI" => "pssi_raw",
        _ => "",
    }
}

/// A cue type byte's label.
pub fn cue_type_label(t: u8) -> &'static str {
    match t {
        1 => "cue",
        2 => "loop",
        _ => "",
    }
}

const PSSI_MASK: [u8; 19] = [
    0xCB, 0xE1, 0xEE, 0xFA, 0xE5, 0xEE, 0xAD, 0xEE, 0xE9, 0xD2, 0xE9, 0xEB, 0xE1, 0xE9, 0xF3, 0xE8,
    0xE9, 0xF4, 0xE1,
];

const MID_KINDS: [(u16, &str); 10] = [
    (1, "Intro"),
    (2, "Verse 1"),
    (3, "Verse 2"),
    (4, "Verse 3"),
    (5, "Verse 4"),
    (6, "Verse 5"),
    (7, "Verse 6"),
    (8, "Bridge"),
    (9, "Chorus"),
    (10, "Outro"),
];

const LOW_KINDS: [(u16, &str); 10] = [
    (1, "Intro"),
    (2, "Verse 1"),
    (3, "Verse 1b"),
    (4, "Verse 1c"),
    (5, "Verse 2"),
    (6, "Verse 2b"),
    (7, "Verse 2c"),
    (8, "Bridge"),
    (9, "Chorus"),
    (10, "Outro"),
];

fn phrase_mood_label(code: u16) -> String {
    match code {
        1 => "high".to_string(),
        2 => "mid".to_string(),
        3 => "low".to_string(),
        _ => format!("mood_{code}"),
    }
}

fn phrase_kind_label(p: Phrase) -> String {
    if p.kind == 0 {
        return String::new();
    }
    match p.mood {
        1 => match p.kind {
            1 => return if p.k1 == 1 { "Intro 1" } else { "Intro 2" }.to_string(),
            2 => {
                return match (p.k1, p.k2) {
                    (0, 0) => "Up 1",
                    (0, 1) => "Up 2",
                    (1, 0) => "Up 3",
                    _ => "Up",
                }
                .to_string()
            }
            3 => return "Down".to_string(),
            5 => return if p.k1 == 1 { "Chorus 1" } else { "Chorus 2" }.to_string(),
            6 => return if p.k1 == 1 { "Outro 1" } else { "Outro 2" }.to_string(),
            _ => {}
        },
        2 => {
            if let Some(name) = MID_KINDS.iter().find(|(k, _)| *k == p.kind) {
                return name.1.to_string();
            }
        }
        3 => {
            if let Some(name) = LOW_KINDS.iter().find(|(k, _)| *k == p.kind) {
                return name.1.to_string();
            }
        }
        _ => {}
    }
    format!("Phrase {}", p.kind)
}

/// Merge every file's cues into one per slot and time, keeping the order the
/// files list them (`PCO2` stands for a `PCOB` one).
fn merge_cues(files: &[AnlzFile]) -> Vec<Cue> {
    let mut order: Vec<String> = Vec::new();
    let mut by_key: std::collections::HashMap<String, Cue> = std::collections::HashMap::new();
    for f in files {
        for c in f.cues() {
            let key = cue_key(&c);
            if !by_key.contains_key(&key) {
                order.push(key.clone());
            }
            by_key.insert(key, c);
        }
    }
    order
        .into_iter()
        .map(|k| by_key.remove(&k).unwrap())
        .collect()
}

fn cue_key(c: &Cue) -> String {
    format!("{}/{}/{}/{}", c.hot_cue, c.time_ms, c.type_, c.loop_time_ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_fixture(name: &str) -> Vec<u8> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        std::fs::read(
            root.join("tests/fixtures/rekordbox/PIONEER/USBANLZ/P006/00021556")
                .join(name),
        )
        .unwrap()
    }

    #[test]
    fn anlz_files_read_their_sections() {
        let dat = read_with_extension(&read_fixture("ANLZ0000.DAT"), "DAT").unwrap();
        let ext = read_with_extension(&read_fixture("ANLZ0000.EXT"), "EXT").unwrap();
        let twoex = read_with_extension(&read_fixture("ANLZ0000.2EX"), "2EX").unwrap();

        let fourccs = |f: &AnlzFile| f.tags.iter().map(|t| t.fourcc.clone()).collect::<Vec<_>>();
        assert_eq!(
            fourccs(&dat),
            ["PPTH", "PVBR", "PQTZ", "PWAV", "PWV2", "PCOB", "PCOB"]
        );
        assert_eq!(
            fourccs(&ext),
            ["PPTH", "PWV3", "PCOB", "PCOB", "PCO2", "PCO2", "PQT2", "PWV5", "PWV4", "PSSI",]
        );
        assert_eq!(fourccs(&twoex), ["PPTH", "PWV7", "PWV6", "PWVC"]);
    }

    #[test]
    fn a_non_anlz_file_is_refused() {
        assert_eq!(
            read(b"not an analysis file at all, no")
                .unwrap_err()
                .message,
            "not an ANLZ file"
        );
        // A PQTZ tag whose length runs past the file is refused.
        let mut cut = b"PMAI".to_vec();
        cut.extend([0, 0, 0, 28, 0, 0, 0, 60]);
        cut.extend([0u8; 16]);
        cut.extend(b"PQTZ");
        cut.extend([0, 0, 0, 24, 0, 0, 1, 0]);
        cut.extend(vec![0u8; 60 - cut.len()]);
        let err = read(&cut).unwrap_err();
        assert_eq!(err.message, "tag \"PQTZ\" at 28 has invalid length 256");
    }

    #[test]
    fn the_grid_reads_back_its_beats() {
        let dat = read_with_extension(&read_fixture("ANLZ0000.DAT"), "DAT").unwrap();
        let beats = dat.beats();
        assert_eq!(beats.len(), 656);
        assert_eq!(
            beats[0],
            Beat {
                beat_number: 2,
                tempo_x100: 12500,
                time_ms: 479
            }
        );
        assert_eq!(beats.last().unwrap().time_ms, 314_879);
    }

    #[test]
    fn waveforms_read_back_their_sections() {
        let ext = read_with_extension(&read_fixture("ANLZ0000.EXT"), "EXT").unwrap();
        let twoex = read_with_extension(&read_fixture("ANLZ0000.2EX"), "2EX").unwrap();

        let mono = ext
            .waveforms()
            .into_iter()
            .find(|w| w.fourcc == "PWV3")
            .unwrap();
        assert_eq!(mono.kind(), "mono_detail");
        assert_eq!(mono.entry_bytes(), 1);
        assert_eq!(mono.num_entries, 47260);
        assert_eq!(mono.rate, 150);

        let three_band = twoex
            .waveforms()
            .into_iter()
            .find(|w| w.fourcc == "PWV7")
            .unwrap();
        assert_eq!(three_band.kind(), "three_band_detail");
        assert_eq!(three_band.entry_bytes(), 3);
        assert_eq!(three_band.num_entries, 47260);
        assert_eq!(three_band.rate, 150);
        assert_eq!(three_band.data.len(), 47260 * 3);
    }

    #[test]
    fn phrases_read_back() {
        let ext = read_with_extension(&read_fixture("ANLZ0000.EXT"), "EXT").unwrap();
        let phrases = ext.phrases();
        assert_eq!(phrases.len(), 21);
        assert_eq!(phrases[0].kind_label(), "Intro 1");
        assert_eq!(phrases[0].mood_label(), "high");
    }

    #[test]
    fn utf16be_string_reads_to_the_nul() {
        let bytes: Vec<u8> = "AB\0"
            .encode_utf16()
            .flat_map(|u| u.to_be_bytes())
            .collect();
        assert_eq!(utf16be_string(&bytes), "AB");
    }
}
