//! TEMPORARY: the shape of prodjlink's live client, until it lands.
#![allow(dead_code)]
use std::sync::Arc;
pub struct Link;
impl Link {
    pub fn spawn(_name: &str) -> std::io::Result<Link> {
        Ok(Link)
    }
    pub fn snapshot(&self) -> Snapshot {
        Snapshot::default()
    }
    pub fn art(&self, _key: &str) -> Option<Arc<[u8]>> {
        None
    }
}
#[derive(Default, Clone)]
pub struct Snapshot {
    pub decks: Vec<Deck>,
    pub focus: u8,
}
#[derive(Default, Clone)]
pub struct Deck {
    pub player: u8,
    pub model: String,
    pub address: String,
    pub playing: bool,
    pub master: bool,
    pub sync: bool,
    pub on_air: bool,
    pub audible: f64,
    pub bpm: f64,
    pub track_bpm: f64,
    pub pitch: f64,
    pub beat: u32,
    pub beat_in_bar: u8,
    pub position: u32,
    pub track_id: u32,
    pub art: String,
    pub track: Option<Arc<Track>>,
}
#[derive(Default, Clone)]
pub struct Track {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub genre: String,
    pub key: String,
    pub bpm: f64,
    pub duration: u32,
    pub cues: Vec<Cue>,
    pub waveform: Vec<u8>,
    pub grid: Vec<u32>,
}
#[derive(Default, Clone)]
pub struct Cue {
    pub beat: u32,
    pub color: String,
    pub end: u32,
    pub hot: String,
    pub name: String,
    pub time: u32,
}
