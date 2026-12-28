//! The rekordbox desktop library: `master.db`, read.
//!
//! The file is SQLCipher 4 (see [`sqlcipher`]); the key is the rekordbox
//! Agent's `dp` in `options.json`, Blowfish-ECB'd under a fixed key. The
//! decrypted database is read in memory by the crate's shared SQLite reader
//! ([`crate::cdb::sqlite`]) — never written, so nothing here can touch the
//! live library.
//!
//! Out: the tracks `djmdContent` holds, joined to artist, album, genre, key
//! and label, in the same shape the USB export's `rekordbox.xml` gives.

use std::collections::HashMap;

use crate::cdb::sqlite::{Database, Table, Value};
use crate::rekordbox::{blowfish, sqlcipher};
use crate::rekordbox::{Error, Result, Track};

/// Where the library is and the passphrase that opens it.
#[derive(Debug, Clone)]
pub struct Config {
    pub db_path: String,
    pub passphrase: String,
}

/// The Agent's `dp`: base64 of Blowfish-ECB under the fixed key, padded.
pub fn agent_password(dp: &str) -> Result<String> {
    let ciphertext = base64_decode(dp)?;
    if ciphertext.len() % 8 != 0 {
        return Err(Error::new(format!(
            "rekordbox agent dp length {} is not a multiple of 8",
            ciphertext.len()
        )));
    }
    let mut plain = blowfish::decrypt_ecb(&ciphertext, blowfish::AGENT_MAGIC);
    if let Some(&pad) = plain.last() {
        if (1..=8).contains(&pad)
            && pad as usize <= plain.len()
            && plain[plain.len() - pad as usize..]
                .iter()
                .all(|&b| b == pad)
        {
            plain.truncate(plain.len() - pad as usize);
        }
    }
    Ok(String::from_utf8_lossy(&plain).trim().to_string())
}

/// Parse the rekordbox Agent's `options.json` into a [`Config`].
pub fn locate(options_json: &[u8]) -> Result<Config> {
    let root: serde_json::Value = serde_json::from_slice(options_json)
        .map_err(|e| Error::new(format!("parse rekordbox agent options: {e}")))?;
    let options = root
        .get("options")
        .and_then(|o| o.as_array())
        .ok_or_else(|| Error::new("parse rekordbox agent options"))?;
    let mut db_path = String::new();
    let mut dp = String::new();
    for pair in options {
        let Some(pair) = pair.as_array() else {
            continue;
        };
        if pair.len() != 2 {
            continue;
        }
        let key = pair[0].as_str().unwrap_or_default();
        let value = pair[1].as_str().unwrap_or_default();
        match key {
            "db-path" => db_path = value.to_string(),
            "dp" => dp = value.to_string(),
            _ => {}
        }
    }
    if db_path.is_empty() {
        return Err(Error::new(
            "rekordbox agent options did not contain db-path",
        ));
    }
    if dp.is_empty() {
        return Err(Error::new("rekordbox agent options did not contain dp"));
    }
    Ok(Config {
        db_path,
        passphrase: agent_password(&dp)?,
    })
}

/// `db` (an encrypted master.db) decrypted and read into its tracks.
pub fn read_tracks(db: &[u8], passphrase: &str) -> Result<Vec<Track>> {
    let plain = sqlcipher::decrypt(db, passphrase)?;
    let database = Database::open(plain).map_err(sqlite_error)?;
    track_rows(&database)
}

/// Read the library at `config.db_path`.
pub fn read(config: &Config) -> Result<Vec<Track>> {
    let db = std::fs::read(&config.db_path)
        .map_err(|e| Error::new(format!("read {}: {e}", config.db_path)))?;
    read_tracks(&db, &config.passphrase)
}

fn sqlite_error(e: crate::cdb::sqlite::Error) -> Error {
    Error::new(e.message)
}

fn track_rows(db: &Database) -> Result<Vec<Track>> {
    let content = db.read_table("djmdContent").map_err(sqlite_error)?;
    let artists = id_name(db.read_table("djmdArtist").ok().as_ref(), "ID", "Name");
    let albums = id_name(db.read_table("djmdAlbum").ok().as_ref(), "ID", "Name");
    let genres = id_name(db.read_table("djmdGenre").ok().as_ref(), "ID", "Name");
    let keys = id_name(db.read_table("djmdKey").ok().as_ref(), "ID", "ScaleName");
    let labels = id_name(db.read_table("djmdLabel").ok().as_ref(), "ID", "Name");

    let mut tracks = Vec::new();
    for row in &content.rows {
        if content
            .get(row, "rb_local_deleted")
            .and_then(Value::as_i64)
            .unwrap_or(0)
            != 0
        {
            continue;
        }
        let id = value_text(content.get(row, "ID"));
        let folder = value_text(content.get(row, "FolderPath"));
        // A streaming track's FolderPath names nothing on disk.
        if id.is_empty() || !is_absolute(&folder) {
            continue;
        }
        let file_name = {
            let named = value_text(content.get(row, "FileNameL"));
            if named.is_empty() {
                folder.rsplit('/').next().unwrap_or(&folder).to_string()
            } else {
                named
            }
        };
        tracks.push(Track {
            id,
            title: value_text(content.get(row, "Title")),
            artist: artists
                .get(&value_text(content.get(row, "ArtistID")))
                .cloned()
                .unwrap_or_default(),
            album: albums
                .get(&value_text(content.get(row, "AlbumID")))
                .cloned()
                .unwrap_or_default(),
            genre: genres
                .get(&value_text(content.get(row, "GenreID")))
                .cloned()
                .unwrap_or_default(),
            key: keys
                .get(&value_text(content.get(row, "KeyID")))
                .cloned()
                .unwrap_or_default(),
            label: labels
                .get(&value_text(content.get(row, "LabelID")))
                .cloned()
                .unwrap_or_default(),
            bpm: content.get(row, "BPM").and_then(Value::as_i64).unwrap_or(0) as f32 / 100.0,
            duration: content
                .get(row, "Length")
                .and_then(Value::as_i64)
                .unwrap_or(0) as f32,
            location: folder.clone(),
            content_path: folder,
            file_name,
        });
    }
    tracks.sort_by(|a, b| {
        let (an, as_) = (a.id.parse::<i64>().unwrap_or(0), a.id.as_str());
        let (bn, bs) = (b.id.parse::<i64>().unwrap_or(0), b.id.as_str());
        an.cmp(&bn).then(as_.cmp(bs))
    });
    Ok(tracks)
}

fn value_text(value: Option<&Value>) -> String {
    value.map(Value::as_string).unwrap_or_default()
}

/// A table's ID -> name pairs.
fn id_name(table: Option<&Table>, id_column: &str, name_column: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let Some(table) = table else {
        return out;
    };
    for row in &table.rows {
        let id = value_text(table.get(row, id_column));
        let name = value_text(table.get(row, name_column));
        if !id.is_empty() {
            out.insert(id, name);
        }
    }
    out
}

/// A local file's path as rekordbox writes it: `/…` or `C:/…`.
fn is_absolute(path: &str) -> bool {
    if path.starts_with('/') {
        return true;
    }
    let bytes = path.as_bytes();
    bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'/' || bytes[2] == b'\\')
}

/// Standard base64, ignoring whitespace and stopping at `=`.
fn base64_decode(input: &str) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut buffer: u32 = 0;
    let mut bits = 0u32;
    for byte in input.bytes() {
        if byte.is_ascii_whitespace() || byte == b'=' {
            continue;
        }
        let value = match byte {
            b'A'..=b'Z' => u32::from(byte - b'A'),
            b'a'..=b'z' => u32::from(byte - b'a' + 26),
            b'0'..=b'9' => u32::from(byte - b'0' + 52),
            b'+' => 62,
            b'/' => 63,
            _ => return Err(Error::new("decode rekordbox agent dp")),
        };
        buffer = (buffer << 6) | value;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
            buffer &= (1 << bits) - 1;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PASSWORD: &str = "402fd482c38817c35ffa8ffb8c7d93143b749e7d315df7a81732a1ff43608497";
    const DP: &str = "FJ9s0iA+hiPZgURNVQNg+Aj/UQ41IlitwloFsPnU3sISVHn5EVNQwthYGuUdAryEcCzJZHnZ5Q7JoupTY9FDR5wEfafvvb/Q";

    fn fixture_master_db() -> Vec<u8> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/rekordbox/master.db");
        std::fs::read(path).unwrap()
    }

    #[test]
    fn the_fixture_master_db_reads_its_tracks() {
        let tracks = read_tracks(&fixture_master_db(), PASSWORD).unwrap();
        assert_eq!(tracks.len(), 3);

        let first = &tracks[0];
        assert_eq!(first.id, "1");
        assert_eq!(
            first.title,
            "The Rapture - Sister Saviour (Blackstrobe Remix)"
        );
        assert_eq!(first.artist, "Various Artists");
        assert_eq!(first.album, "The WIRED CD : Rip. Sample. Mash. Share.");
        assert_eq!(first.key, "7A");
        assert_eq!(first.bpm, 117.02);
        assert_eq!(first.duration, 425.0);
        assert_eq!(
            first.file_name,
            "12 - The Rapture - Sister Saviour (Blackstrobe Remix).mp3"
        );
        assert_eq!(
            first.location,
            "/Music/Various Artists/The WIRED CD _ Rip. Sample. Mash. Share/12 - The Rapture - Sister Saviour (Blackstrobe Remix).mp3"
        );
        assert_eq!(first.genre, "");
        assert_eq!(first.label, "");

        let second = &tracks[1];
        assert_eq!(second.title, "Tonight I'm Gonna Rock You Tonight");
        assert_eq!(second.artist, "Spinal Tap");
        assert_eq!(second.album, "This Is Spinal Tap");
        assert_eq!(second.duration, 426.0);

        let third = &tracks[2];
        assert_eq!(third.title, "Stonehenge");
        assert_eq!(third.artist, "Spinal Tap");
    }

    #[test]
    fn locate_then_read_opens_the_fixture() {
        let db_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/rekordbox/master.db");
        let options = format!(
            r#"{{"options":[["db-path","{}"],["dp","{DP}"],["port","30001"]]}}"#,
            db_path.display()
        );
        let config = locate(options.as_bytes()).unwrap();
        assert_eq!(config.db_path, db_path.display().to_string());
        assert_eq!(config.passphrase, PASSWORD);
        assert_eq!(read(&config).unwrap().len(), 3);
    }

    #[test]
    fn the_agent_dp_unwraps() {
        assert_eq!(agent_password(DP).unwrap(), PASSWORD);
    }

    #[test]
    fn locate_reads_the_agent_options() {
        let json = br#"{"options":[["db-path","/Lib/master.db"],["dp","FJ9s0iA+hiPZgURNVQNg+Aj/UQ41IlitwloFsPnU3sISVHn5EVNQwthYGuUdAryEcCzJZHnZ5Q7JoupTY9FDR5wEfafvvb/Q"],["port","30001"]]}"#;
        let config = locate(json).unwrap();
        assert_eq!(config.db_path, "/Lib/master.db");
        assert_eq!(config.passphrase, PASSWORD);
    }

    #[test]
    fn base64_decodes_and_paths_are_absolute() {
        assert_eq!(base64_decode("Wm8=").unwrap(), b"Zo");
        assert!(is_absolute("/Music/a.mp3"));
        assert!(is_absolute("C:/Music/a.mp3"));
        assert!(!is_absolute("Music/a.mp3"));
    }
}
