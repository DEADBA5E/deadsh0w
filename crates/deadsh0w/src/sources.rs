//! The sources the editor cuts from: a cdb library (playlists → tracks), a
//! rekordbox USB export, the ProDJLink deck, and the room input.
//!
//! The cdb and USB sources open their files once and hand back each track's
//! parsed [`rend3r::Reading`] when the editor asks; the deck and the input are
//! live monitors with nothing to open. The synthetic readings in
//! [`crate::readings`] are test fixtures only — never this path's source.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use rend3r::Reading;

use crate::cdb::{Catalog, Playlist, PlaylistKind};
use crate::deck::{DeckState, DeckWatcher, ProDJLink};
use crate::rekordbox;

/// The sources screen's tabs, in the mockup's order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceTab {
    Cdb,
    Usb,
    Deck,
    Input,
}

impl SourceTab {
    /// Every tab, in the mockup's order.
    pub const ALL: [SourceTab; 4] = [
        SourceTab::Cdb,
        SourceTab::Usb,
        SourceTab::Deck,
        SourceTab::Input,
    ];

    /// The mockup's tab label.
    pub fn name(self) -> &'static str {
        match self {
            SourceTab::Cdb => "cdb",
            SourceTab::Usb => "USB",
            SourceTab::Deck => "ProDJLink",
            SourceTab::Input => "input",
        }
    }
}

/// A track as a source lists it, before its reading is loaded.
#[derive(Debug, Clone, PartialEq)]
pub struct SourceTrack {
    /// The source's own id for the track (its uuid or export id).
    pub id: String,
    pub title: String,
    pub artist: String,
    pub bpm: f32,
    pub key: String,
    /// Length in seconds.
    pub duration: f32,
}

impl SourceTrack {
    /// A cdb track's listing: identity + tempo, from the catalog's row.
    pub fn from_cdb(track: crate::cdb::Track) -> Self {
        let bpm = track.bpm();
        SourceTrack {
            id: track.uuid,
            title: track.title,
            artist: track.artist,
            bpm,
            key: track.key,
            duration: track.duration as f32,
        }
    }

    /// A rekordbox USB track's listing.
    pub fn from_usb(reading: &rekordbox::Reading) -> Self {
        SourceTrack {
            id: reading.track.id.clone(),
            title: reading.track.title.clone(),
            artist: reading.track.artist.clone(),
            bpm: reading.track.bpm,
            key: reading.track.key.clone(),
            duration: reading.track.duration,
        }
    }

    /// The mockup's `m:ss` length.
    pub fn duration_label(&self) -> String {
        let secs = self.duration.max(0.0) as u32;
        format!("{}:{:02}", secs / 60, secs % 60)
    }
}

/// An opened cdb library: its playlists and the tracks behind each.
pub struct CdbLibrary {
    pub path: PathBuf,
    pub name: String,
    pub catalog: Catalog,
    /// The library's playlists, in catalog order (folders are not browsable).
    pub playlists: Vec<Playlist>,
}

impl CdbLibrary {
    /// Open a `.cdb` library and list its playlists.
    pub fn open(path: PathBuf) -> Result<Self, crate::cdb::Error> {
        let catalog = Catalog::open(&path)?;
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("cdb")
            .to_string();
        let playlists = catalog
            .playlists()?
            .into_iter()
            .filter(|p| p.kind == PlaylistKind::Playlist)
            .collect();
        Ok(CdbLibrary {
            path,
            name,
            catalog,
            playlists,
        })
    }

    /// The tracks of one playlist, in the playlist's order.
    pub fn tracks(&self, playlist_uuid: &str) -> Result<Vec<SourceTrack>, crate::cdb::Error> {
        Ok(self
            .catalog
            .playlist_tracks(playlist_uuid)?
            .into_iter()
            .map(SourceTrack::from_cdb)
            .collect())
    }

    /// The track's parsed reading, `None` when the track has no analysis.
    pub fn reading(&self, track_uuid: &str) -> Result<Option<Reading>, crate::cdb::Error> {
        self.catalog.reading(track_uuid)
    }
}

/// An opened rekordbox USB export: every track and its analysis.
pub struct UsbLibrary {
    pub root: PathBuf,
    pub readings: Vec<rekordbox::Reading>,
}

impl UsbLibrary {
    /// Open a `PIONEER/` export tree.
    pub fn open(root: &Path) -> Result<Self, rekordbox::Error> {
        Ok(UsbLibrary {
            root: root.to_path_buf(),
            readings: rekordbox::read_export(root)?,
        })
    }

    /// The export's tracks, in `rekordbox.xml` order.
    pub fn tracks(&self) -> Vec<SourceTrack> {
        self.readings.iter().map(SourceTrack::from_usb).collect()
    }

    /// The track at `index` (into [`UsbLibrary::tracks`]) as a reading.
    pub fn reading(&self, index: usize) -> Option<Reading> {
        self.readings.get(index).map(rekordbox::Reading::to_render)
    }
}

/// The ProDJLink deck source: the player's live state, read from the wire by
/// the listener ([`crate::listener`]) or fed a recorded capture in tests.
#[derive(Default)]
pub struct DeckSource {
    pub link: Arc<Mutex<ProDJLink>>,
}

impl DeckSource {
    /// The live deck state (a lock over the listener's shared state).
    pub fn state(&self) -> DeckState {
        self.link.lock().expect("deck lock").state()
    }
}

/// Every source the editor can cut from.
pub struct Sources {
    pub cdb: Option<CdbLibrary>,
    pub usb: Option<UsbLibrary>,
    pub deck: DeckSource,
}

impl Sources {
    /// No sources: the editor opens empty until a source is discovered.
    pub fn empty() -> Self {
        Sources {
            cdb: None,
            usb: None,
            deck: DeckSource::default(),
        }
    }

    /// Open one cdb library (the `DEADSH0W_CDB` path, and the tests').
    pub fn from_cdb(path: PathBuf) -> Result<Self, crate::cdb::Error> {
        Ok(Sources {
            cdb: Some(CdbLibrary::open(path)?),
            usb: None,
            deck: DeckSource::default(),
        })
    }

    /// Best-effort discovery: the cdb library and the USB export the app
    /// should browse on this host. A source that is not found is absent, so
    /// the sources screen shows an empty state instead of failing to open.
    pub fn discover() -> Self {
        Sources {
            cdb: discover_cdb().and_then(|path| CdbLibrary::open(path).ok()),
            usb: discover_usb().and_then(|root| UsbLibrary::open(&root).ok()),
            deck: DeckSource::default(),
        }
    }
}

/// The cdb library to open at startup: `DEADSH0W_CDB` (a `.cdb` file) when
/// set, else none — the sources screen's in-app picker chooses one. There is
/// no hardcoded library name or path.
fn discover_cdb() -> Option<PathBuf> {
    let path = std::env::var_os("DEADSH0W_CDB").map(PathBuf::from)?;
    path.is_file().then_some(path)
}

/// The mounted rekordbox USB export: `DEADSH0W_USB` (the `PIONEER/` dir) when
/// set, else the first `PIONEER/rekordbox.xml` under the mount roots.
fn discover_usb() -> Option<PathBuf> {
    if let Ok(path) = std::env::var("DEADSH0W_USB") {
        let path = PathBuf::from(path);
        if path.join("rekordbox.xml").is_file() {
            return Some(path);
        }
    }
    for root in mount_roots() {
        let pioneer = root.join("PIONEER");
        if pioneer.join("rekordbox.xml").is_file() {
            return Some(pioneer);
        }
    }
    None
}

/// The volume mount roots a rekordbox stick appears under, per platform.
fn mount_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if cfg!(target_os = "macos") {
        if let Ok(dir) = std::fs::read_dir("/Volumes") {
            roots.extend(dir.flatten().map(|entry| entry.path()));
        }
    } else if let Some(user) = std::env::var_os("USER") {
        roots.push(Path::new("/run/media").join(&user));
        roots.push(Path::new("/media").join(&user));
    }
    roots
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture_cdb() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fixture.cdb")
    }

    fn fixture_usb() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/rekordbox/PIONEER")
    }

    #[test]
    fn empty_sources_have_no_library() {
        let sources = Sources::empty();
        assert!(sources.cdb.is_none());
        assert!(sources.usb.is_none());
    }

    #[test]
    fn a_cdb_playlist_hands_back_its_tracks_and_readings() {
        let lib = CdbLibrary::open(fixture_cdb()).unwrap();
        assert_eq!(lib.name, "fixture");
        assert!(!lib.playlists.is_empty());
        // Every browsable playlist is a playlist, never a folder.
        assert!(lib
            .playlists
            .iter()
            .all(|p| p.kind == PlaylistKind::Playlist));

        // Browse every playlist until one yields the analyzed track, the same
        // walk the sources screen makes when a track is picked.
        let mut found = None;
        for playlist in &lib.playlists {
            for track in lib.tracks(&playlist.uuid).unwrap() {
                if let Some(reading) = lib.reading(&track.id).unwrap() {
                    found = Some((track, reading));
                    break;
                }
            }
        }
        let (track, reading) = found.expect("a track with an analysis");
        assert_eq!(
            track.title,
            "The Rapture - Sister Saviour (Blackstrobe Remix)"
        );
        assert_eq!(track.artist, "Various Artists");
        assert!((track.bpm - 117.02).abs() < 0.001);
        assert_eq!(track.key, "7A");
        assert_eq!(track.duration_label(), "7:05");

        // The parsed reading: grid, cues, phrases, and energy, all real.
        assert_eq!(reading.beat_grid.beats.len(), 830);
        assert!((reading.beat_grid.bpm - 117.02).abs() < 0.1);
        assert_eq!(reading.hot_cues.len(), 4);
        assert_eq!(reading.moments.len(), 20);
        assert_eq!(reading.energy.hz, 150.0);
        assert!(!reading.energy.low.is_empty());
    }

    #[test]
    fn a_track_without_an_analysis_has_no_reading() {
        let lib = CdbLibrary::open(fixture_cdb()).unwrap();
        let unanalyzed = lib
            .playlists
            .iter()
            .flat_map(|p| lib.tracks(&p.uuid).unwrap())
            .find(|t| lib.reading(&t.id).unwrap().is_none());
        assert!(unanalyzed.is_some(), "the fixture has an unanalyzed track");
    }

    #[test]
    fn a_usb_export_lists_tracks_and_their_readings() {
        let lib = UsbLibrary::open(&fixture_usb()).unwrap();
        let tracks = lib.tracks();
        assert_eq!(tracks.len(), 2);
        assert_eq!(tracks[0].title, "Acid Gato");
        assert_eq!(tracks[0].key, "12A");
        assert!((tracks[0].bpm - 125.0).abs() < 0.01);

        // The analyzed track has a full reading; the unanalyzed one has an
        // empty energy but is still a reading (the renderer draws its grid).
        let render = lib.reading(0).unwrap();
        assert_eq!(render.energy.hz, 150.0);
        assert_eq!(render.beat_grid.beats.len(), 656);
        let windowlicker = lib.reading(1).unwrap();
        assert!(windowlicker.energy.low.is_empty());
        assert!(windowlicker.beat_grid.beats.is_empty());
    }

    #[test]
    fn from_cdb_opens_the_fixture_as_the_single_library() {
        let sources = Sources::from_cdb(fixture_cdb()).unwrap();
        let lib = sources.cdb.as_ref().unwrap();
        assert!(!lib.playlists.is_empty());
        assert!(sources.usb.is_none());
    }

    #[test]
    fn source_track_labels_match_the_mockups_shape() {
        assert_eq!(
            SourceTrack {
                id: "x".to_string(),
                title: "t".to_string(),
                artist: "a".to_string(),
                bpm: 126.0,
                key: "8A".to_string(),
                duration: 204.0,
            }
            .duration_label(),
            "3:24"
        );
    }
}
