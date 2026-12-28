//! The deadguild cdb reader.
//!
//! A `.cdb` is deadcatalog's SQLite database; this module reads one with the
//! pure-Rust [`sqlite`] reader and turns it into the values the renderer
//! works with: a tracklist ([`Catalog::playlists`], [`Catalog::playlist_tracks`])
//! and each track's analysis as a [`rend3r::model::Reading`]
//! ([`Catalog::reading`], [`Catalog::readings`]).
//!
//! This is the start of the deadguild rust cdb, ported from DEADCA7's Swift
//! reference parser (deadca7-macos/Sources/Cdb). It reads schema 1 as
//! deadcatalog lays it out; it never writes.

pub mod sqlite;

use std::collections::BTreeMap;
use std::path::Path;

use rend3r::model::{BeatGrid, Energy, HotCue, Moment, MomentKind, Reading};
use sqlite::{Database, Table, Value};

pub use sqlite::Error;

/// A cdb read error. The underlying SQLite reader's error, kept so callers
/// have one error type for the whole parse.
pub type Result<T> = std::result::Result<T, Error>;

/// A canonical track: one `tracks` row, the identity playlists point at.
#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    pub uuid: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    /// Tempo in BPM × 100, as the catalog stores it (`11702` = 117.02 BPM).
    pub tempo: i64,
    /// The Camelot key (`8A`, `3B`, …), as the deck reports it.
    pub key: String,
    /// Length in seconds.
    pub duration: i64,
    pub genre: String,
    pub year: i64,
    pub file_path: String,
    pub file_name: String,
}

impl Track {
    /// Tempo in BPM.
    pub fn bpm(&self) -> f32 {
        self.tempo as f32 / 100.0
    }
}

/// A playlist or folder in the catalog tree.
#[derive(Debug, Clone, PartialEq)]
pub struct Playlist {
    pub catalog_uuid: String,
    pub kind: PlaylistKind,
    pub name: String,
    pub parent_uuid: Option<String>,
    pub position: i64,
    pub uuid: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaylistKind {
    Folder,
    Playlist,
}

impl PlaylistKind {
    fn from_kind(kind: &str) -> PlaylistKind {
        match kind {
            "folder" => PlaylistKind::Folder,
            _ => PlaylistKind::Playlist,
        }
    }
}

/// An opened catalog file.
pub struct Catalog {
    db: Database,
}

impl Catalog {
    /// Open a catalog from the bytes of a `.cdb` file.
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Catalog> {
        let db = Database::open(bytes)?;
        Ok(Catalog { db })
    }

    /// Open a catalog from a path on disk.
    pub fn open(path: &Path) -> Result<Catalog> {
        let bytes =
            std::fs::read(path).map_err(|e| Error::new(format!("open {}: {e}", path.display())))?;
        Self::from_bytes(bytes)
    }

    /// Every canonical track, in `tracks` row order.
    pub fn tracks(&self) -> Result<Vec<Track>> {
        let tracks = self.db.read_table("tracks")?;
        let artists = self.db.read_table("artists")?;
        let albums = self.db.read_table("albums")?;
        Ok(tracks
            .rows
            .iter()
            .map(|row| track_from_row(&tracks, &artists, &albums, row))
            .collect())
    }

    /// Every playlist and folder, ordered by catalog, then parent, then position.
    pub fn playlists(&self) -> Result<Vec<Playlist>> {
        let table = self.db.read_table("catalog_playlists")?;
        let mut out: Vec<Playlist> = table
            .rows
            .iter()
            .map(|row| Playlist {
                catalog_uuid: text(&table, row, "catalog_uuid"),
                kind: PlaylistKind::from_kind(&text(&table, row, "kind")),
                name: text(&table, row, "name"),
                parent_uuid: {
                    let p = text(&table, row, "parent_uuid");
                    if p.is_empty() {
                        None
                    } else {
                        Some(p)
                    }
                },
                position: int(&table, row, "position"),
                uuid: text(&table, row, "uuid"),
            })
            .collect();
        out.sort_by(|a, b| {
            (
                &a.catalog_uuid,
                a.parent_uuid.as_deref().unwrap_or(""),
                a.position,
            )
                .cmp(&(
                    &b.catalog_uuid,
                    b.parent_uuid.as_deref().unwrap_or(""),
                    b.position,
                ))
        });
        Ok(out)
    }

    /// The tracks of one playlist, in the playlist's order (`position`).
    pub fn playlist_tracks(&self, playlist_uuid: &str) -> Result<Vec<Track>> {
        let members = self.db.read_table("catalog_playlist_tracks")?;
        let catalog_tracks = self.db.read_table("catalog_tracks")?;
        let tracks = self.db.read_table("tracks")?;
        let artists = self.db.read_table("artists")?;
        let albums = self.db.read_table("albums")?;

        // Playlist members, in position order, resolving each member's
        // catalog_track to its canonical track (as the reference's
        // playlistTracks SQL does: join on catalog_uuid and uuid).
        let mut members: Vec<(i64, String)> = members
            .rows
            .iter()
            .filter(|row| text(&members, row, "playlist_uuid") == playlist_uuid)
            .map(|row| {
                (
                    int(&members, row, "position"),
                    text(&members, row, "catalog_track_uuid"),
                )
            })
            .collect();
        members.sort_by_key(|(position, _)| *position);

        let mut out = Vec::with_capacity(members.len());
        for (_, catalog_track_uuid) in members {
            let catalog_row = catalog_tracks
                .rows
                .iter()
                .find(|row| text(&catalog_tracks, row, "uuid") == catalog_track_uuid);
            let Some(catalog_row) = catalog_row else {
                continue;
            };
            let track_uuid = text(&catalog_tracks, catalog_row, "track_uuid");
            let Some(track_row) = tracks
                .rows
                .iter()
                .find(|row| text(&tracks, row, "uuid") == track_uuid)
            else {
                continue;
            };
            out.push(track_from_row(&tracks, &artists, &albums, track_row));
        }
        Ok(out)
    }

    /// The analysis of one track, as a [`Reading`], or `None` when the track
    /// has no analysis. The grid's beats come from the track's selected
    /// analysis (`beats_json`); the cues, phrases, and energy from that same
    /// analysis.
    pub fn reading(&self, track_uuid: &str) -> Result<Option<Reading>> {
        let analyses = self.db.read_table("analyses")?;
        let Some(analysis_id) = selected_analysis(&analyses, track_uuid) else {
            return Ok(None);
        };
        let reading = self.reading_for_analysis(analysis_id)?;
        Ok(Some(reading))
    }

    /// Every track's reading, keyed by canonical track uuid. Tracks without an
    /// analysis are absent (a reading is an analysis, and a grid needs beats).
    pub fn readings(&self) -> Result<BTreeMap<String, Reading>> {
        let tracks = self.db.read_table("tracks")?;
        let mut out = BTreeMap::new();
        for row in &tracks.rows {
            let uuid = text(&tracks, row, "uuid");
            if let Some(reading) = self.reading(&uuid)? {
                out.insert(uuid, reading);
            }
        }
        Ok(out)
    }

    fn reading_for_analysis(&self, analysis_id: i64) -> Result<Reading> {
        let beats = self.db.read_table("beats")?;
        let cues = self.db.read_table("cues")?;
        let phrases = self.db.read_table("phrases")?;
        let waveforms = self.db.read_table("waveforms")?;

        let beats_json = beats
            .rows
            .iter()
            .find(|row| int(&beats, row, "analysis_id") == analysis_id)
            .map(|row| text(&beats, row, "beats_json"))
            .unwrap_or_default();
        let grid = decode_grid(&beats_json);

        let mut seen = std::collections::HashSet::new();
        let mut hot_cues = Vec::new();
        for row in cues
            .rows
            .iter()
            .filter(|row| int(&cues, row, "analysis_id") == analysis_id)
        {
            if text(&cues, row, "kind") == "loop" {
                continue;
            }
            let slot = int(&cues, row, "hot_cue");
            if slot <= 0 || !seen.insert(slot) {
                continue;
            }
            hot_cues.push(HotCue {
                label: hot_cue_label(slot),
                time: int(&cues, row, "time_ms") as f32 / 1000.0,
            });
        }
        hot_cues.sort_by(|a, b| a.time.total_cmp(&b.time));

        let mut moments = Vec::new();
        for row in phrases
            .rows
            .iter()
            .filter(|row| int(&phrases, row, "analysis_id") == analysis_id)
        {
            let beat = int(&phrases, row, "beat");
            let Some(ms) = beat_time(&grid, beat) else {
                continue;
            };
            moments.push(Moment {
                kind: MomentKind::Phrase,
                time: ms as f32 / 1000.0,
            });
        }
        moments.sort_by(|a, b| a.time.total_cmp(&b.time));

        let energy = self.energy_for_analysis(&waveforms, analysis_id);

        Ok(Reading {
            energy,
            moments,
            hot_cues,
            beat_grid: grid_to_beat_grid(&grid),
        })
    }

    /// The four energy bands from the analysis's detail waveforms: low/mid/high
    /// from the three-band detail (0..127), full from the mono detail (0..255),
    /// both at the detail rate. When the mono detail is missing, full is the
    /// bands' peak at each sample; without the three-band detail the bands are
    /// empty.
    fn energy_for_analysis(&self, waveforms: &Table, analysis_id: i64) -> Energy {
        let three_band = waveforms.rows.iter().find(|row| {
            int(waveforms, row, "analysis_id") == analysis_id
                && text(waveforms, row, "kind") == "three_band_detail"
        });
        let mono = waveforms.rows.iter().find(|row| {
            int(waveforms, row, "analysis_id") == analysis_id
                && text(waveforms, row, "kind") == "mono_detail"
        });

        let hz = three_band
            .map(|row| int(waveforms, row, "rate") as f32)
            .filter(|r| *r > 0.0)
            .or_else(|| {
                mono.map(|row| int(waveforms, row, "rate") as f32)
                    .filter(|r| *r > 0.0)
            })
            .unwrap_or(20.0);

        let (low, mid, high) = match three_band {
            Some(row) => {
                let data = blob(waveforms, row, "data");
                let n = (data.len() / 3).min(int(waveforms, row, "entry_count") as usize);
                let mut low = Vec::with_capacity(n);
                let mut mid = Vec::with_capacity(n);
                let mut high = Vec::with_capacity(n);
                for i in 0..n {
                    low.push((data[i * 3] as f32 / 127.0).clamp(0.0, 1.0));
                    mid.push((data[i * 3 + 1] as f32 / 127.0).clamp(0.0, 1.0));
                    high.push((data[i * 3 + 2] as f32 / 127.0).clamp(0.0, 1.0));
                }
                (low, mid, high)
            }
            None => (Vec::new(), Vec::new(), Vec::new()),
        };

        let full = match mono {
            Some(row) => {
                let data = blob(waveforms, row, "data");
                let n = data.len().min(int(waveforms, row, "entry_count") as usize);
                data[..n]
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
}

/// The analysis a track reads: selected first, then the latest.
fn selected_analysis(analyses: &Table, track_uuid: &str) -> Option<i64> {
    let mut rows: Vec<&[Value]> = analyses
        .rows
        .iter()
        .map(Vec::as_slice)
        .filter(|row| text(analyses, row, "track_uuid") == track_uuid)
        .collect();
    rows.sort_by_key(|row| (int(analyses, row, "selected"), int(analyses, row, "id")));
    rows.last().map(|row| int(analyses, row, "id"))
}

fn track_from_row(tracks: &Table, artists: &Table, albums: &Table, row: &[Value]) -> Track {
    let artist_id = int(tracks, row, "artist_id");
    let album_id = int(tracks, row, "album_id");
    Track {
        uuid: text(tracks, row, "uuid"),
        title: text(tracks, row, "title"),
        artist: lookup_name(artists, artist_id),
        album: lookup_album(albums, album_id),
        tempo: int(tracks, row, "tempo"),
        key: text(tracks, row, "key"),
        duration: int(tracks, row, "duration"),
        genre: text(tracks, row, "genre"),
        year: int(tracks, row, "year"),
        file_path: text(tracks, row, "file_path"),
        file_name: text(tracks, row, "file_name"),
    }
}

fn lookup_name(artists: &Table, id: i64) -> String {
    artists
        .rows
        .iter()
        .find(|row| int(artists, row, "id") == id)
        .map(|row| text(artists, row, "name"))
        .unwrap_or_default()
}

fn lookup_album(albums: &Table, id: i64) -> String {
    albums
        .rows
        .iter()
        .find(|row| int(albums, row, "id") == id)
        .map(|row| text(albums, row, "name"))
        .unwrap_or_default()
}

/// One grid beat, as `beats_json` carries it: `[number, tempo_x100, ms]`.
#[derive(Debug, Clone, Copy)]
struct GridBeat {
    tempo_x100: i64,
    ms: i64,
}

/// The grid's beats, decoded from `beats_json` (`[[number, bpm×100, ms], …]`).
/// An unparsable or empty grid is an empty list, as the reference's `try?`
/// read leaves it.
fn decode_grid(beats_json: &str) -> Vec<GridBeat> {
    let tuples: Vec<Vec<i64>> = serde_json::from_str(beats_json).unwrap_or_default();
    tuples
        .into_iter()
        .filter(|beat| beat.len() == 3)
        .map(|beat| GridBeat {
            tempo_x100: beat[1],
            ms: beat[2],
        })
        .collect()
}

/// The beat's time in milliseconds, given its 1-based beat number. `None` for
/// beat 0 or a beat that falls off the grid.
fn beat_time(grid: &[GridBeat], beat: i64) -> Option<i64> {
    if beat <= 0 {
        return None;
    }
    grid.get((beat - 1) as usize).map(|b| b.ms)
}

fn grid_to_beat_grid(grid: &[GridBeat]) -> BeatGrid {
    let bpm = match (grid.first(), grid.last()) {
        (Some(first), Some(last)) if grid.len() > 1 && last.ms > first.ms => {
            60_000.0 * (grid.len() - 1) as f32 / (last.ms - first.ms) as f32
        }
        (Some(first), _) => first.tempo_x100 as f32 / 100.0,
        (None, _) => 0.0,
    };
    BeatGrid {
        bpm,
        beats: grid.iter().map(|b| b.ms as f32 / 1000.0).collect(),
    }
}

/// A hot cue slot (1 = A) as its label, as the rekordbox reader names them.
fn hot_cue_label(slot: i64) -> String {
    if (1..=8).contains(&slot) {
        char::from(b'A' + (slot - 1) as u8).to_string()
    } else {
        format!("cue {slot}")
    }
}

// Row accessors, in the reference's shapes.

fn text(table: &Table, row: &[Value], column: &str) -> String {
    table
        .get(row, column)
        .map(Value::as_string)
        .unwrap_or_default()
}

fn int(table: &Table, row: &[Value], column: &str) -> i64 {
    table.get(row, column).and_then(Value::as_i64).unwrap_or(0)
}

fn blob(table: &Table, row: &[Value], column: &str) -> Vec<u8> {
    table
        .get(row, column)
        .and_then(Value::as_blob)
        .unwrap_or(&[])
        .to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Catalog {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/fixture.cdb");
        Catalog::open(Path::new(path)).expect("open fixture.cdb")
    }

    /// The analyzed track: the one `analyses` points at.
    const RAPTURE: &str = "01a10eed-a2a3-745a-9d76-f685f50502c9";

    #[test]
    fn reads_every_canonical_track() {
        let catalog = fixture();
        let tracks = catalog.tracks().unwrap();
        assert_eq!(tracks.len(), 3);
        let by_title: BTreeMap<&str, &Track> =
            tracks.iter().map(|t| (t.title.as_str(), t)).collect();

        let rapture = by_title["The Rapture - Sister Saviour (Blackstrobe Remix)"];
        assert_eq!(rapture.uuid, RAPTURE);
        assert_eq!(rapture.artist, "Various Artists");
        assert_eq!(rapture.album, "The WIRED CD : Rip. Sample. Mash. Share.");
        assert_eq!(rapture.tempo, 11702);
        assert!((rapture.bpm() - 117.02).abs() < 0.001);
        assert_eq!(rapture.key, "7A");
        assert_eq!(rapture.duration, 425);

        let stonehenge = by_title["Stonehenge"];
        assert_eq!(stonehenge.artist, "Spinal Tap");
        assert_eq!(stonehenge.album, "This Is Spinal Tap");
        assert_eq!(stonehenge.genre, "Mock Rock");
    }

    #[test]
    fn reads_playlists_and_their_tracks() {
        let catalog = fixture();
        let playlists = catalog.playlists().unwrap();
        assert_eq!(playlists.len(), 7);
        assert!(playlists.iter().all(|p| p.kind == PlaylistKind::Playlist));

        // "Jazz Odyssey" holds two tracks in order; "Indie Dance" one.
        let jazz = playlists.iter().find(|p| p.name == "Jazz Odyssey").unwrap();
        let jazz_tracks = catalog.playlist_tracks(&jazz.uuid).unwrap();
        assert_eq!(jazz_tracks.len(), 2);
        assert_eq!(jazz_tracks[0].title, "Tonight I'm Gonna Rock You Tonight");
        assert_eq!(jazz_tracks[1].title, "Stonehenge");

        let indie = playlists
            .iter()
            .find(|p| p.name == "Indie Dance" && p.catalog_uuid.contains("738d"))
            .unwrap();
        let indie_tracks = catalog.playlist_tracks(&indie.uuid).unwrap();
        assert_eq!(indie_tracks.len(), 1);
        assert_eq!(
            indie_tracks[0].title,
            "The Rapture - Sister Saviour (Blackstrobe Remix)"
        );
    }

    #[test]
    fn reads_the_analyzed_track_into_a_reading_with_a_grid() {
        let catalog = fixture();
        let reading = catalog.reading(RAPTURE).unwrap().expect("a reading");

        // The grid: 830 beats on the catalog's 117.02 BPM tempo.
        assert_eq!(reading.beat_grid.beats.len(), 830);
        assert!((reading.beat_grid.bpm - 117.02).abs() < 0.1);
        assert!((reading.beat_grid.beats[0] - 0.140).abs() < 0.001);
        assert!((reading.beat_grid.beats[829] - 425.205).abs() < 0.001);

        // Four hot cues, lettered A..D, in time order.
        assert_eq!(reading.hot_cues.len(), 4);
        assert_eq!(reading.hot_cues[0].label, "A");
        assert_eq!(reading.hot_cues[0].time, 0.142);
        assert_eq!(reading.hot_cues[3].label, "D");
        assert_eq!(reading.hot_cues[3].time, 328.297);

        // Every phrase is a phrase moment at its beat's time, as the
        // rekordbox reader maps them.
        assert_eq!(reading.moments.len(), 20);
        assert!(reading.moments.iter().all(|m| m.kind == MomentKind::Phrase));
        assert_eq!(reading.moments[0].time, 0.140);

        // The four energy bands at the detail waveform's 150 Hz.
        assert_eq!(reading.energy.hz, 150.0);
        assert_eq!(reading.energy.low.len(), 63823);
        assert_eq!(reading.energy.full.len(), 63823);
        assert!(reading.energy.low.iter().any(|&v| v > 0.0));
        assert!(reading.energy.low.iter().all(|&v| (0.0..=1.0).contains(&v)));
    }

    #[test]
    fn tracks_without_an_analysis_have_no_reading() {
        let catalog = fixture();
        let tracks = catalog.tracks().unwrap();
        let readings = catalog.readings().unwrap();
        assert_eq!(readings.len(), 1);
        assert!(readings.contains_key(RAPTURE));
        let unanalyzed = tracks
            .iter()
            .filter(|t| t.uuid != RAPTURE)
            .map(|t| t.uuid.as_str())
            .collect::<Vec<_>>();
        assert_eq!(unanalyzed.len(), 2);
        for uuid in unanalyzed {
            assert!(catalog.reading(uuid).unwrap().is_none());
        }
    }
}
