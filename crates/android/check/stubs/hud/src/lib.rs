//! Host-check stub of V1Z's `hud` crate. Only the surface crates/android calls
//! is here; the real crate is built with the app (`android/build.sh`).

#![allow(dead_code, unused_variables, unused_imports, clippy::all)]

use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// A hub action the show acts on.
#[non_exhaustive]
#[derive(Clone, Debug)]
pub enum Action {
    LightsAccess,
    PresetNext,
    PresetPrev,
    PresetRandom,
    PresetAuto(bool),
    PresetLoad(String),
}

impl Action {
    pub fn label(&self) -> &'static str {
        match self {
            Action::LightsAccess => "lights access",
            Action::PresetNext => "next",
            Action::PresetPrev => "previous",
            Action::PresetRandom => "random",
            Action::PresetAuto(_) => "auto",
            Action::PresetLoad(_) => "load",
        }
    }
}

/// A log line's severity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Error,
    Warn,
    Info,
}

/// The fade the cues use when they switch scenes or lights.
pub const CUE_BLEND: f32 = 0.5;

/// The track on air, as the HUD draws it.
#[derive(Clone, Debug, Default)]
pub struct Now {
    pub artist: String,
    pub title: String,
}

/// The published playhead and its friends.
pub mod protocol {
    use super::Level;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum ArtEffect {
        None,
        Vinyl,
        Vhs,
        Bounce,
        Pixel,
        Ascii,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum HudMode {
        Full,
        Compact,
        Hidden,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum LightsStatus {
        Connected,
        Unplugged,
        Blocked,
        None,
    }

    #[derive(Clone, Debug)]
    pub struct LogLine {
        pub level: Level,
        pub source: String,
        pub text: String,
    }

    #[derive(Clone, Debug)]
    pub struct Palette {
        pub name: String,
        pub colors: Vec<String>,
    }

    #[derive(Clone, Copy, Debug, Default)]
    pub struct Playhead {
        pub beat: u32,
        pub playing: bool,
        pub position: u32,
        pub tempo: f32,
    }

    /// A deck as the tracker/HUD draws it.
    #[derive(Clone, Debug)]
    pub struct Deck {
        pub player: u32,
        pub playing: bool,
        pub on_air: bool,
        pub artist: String,
        pub title: String,
    }
}

pub use protocol::HudMode;

/// The deck/link feed, and the methods the show reads from it.
pub mod link {
    use super::protocol::Playhead;
    use super::Now;

    /// A deck in L1NK's shape, as published to the link feed.
    #[derive(Clone, Debug)]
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
        pub track: Option<Track>,
    }
    impl Default for Deck {
        fn default() -> Self {
            Deck {
                player: 0,
                model: String::new(),
                address: String::new(),
                playing: false,
                master: false,
                sync: false,
                on_air: false,
                audible: 0.0,
                bpm: 0.0,
                track_bpm: 0.0,
                pitch: 0.0,
                beat: 0,
                beat_in_bar: 0,
                position: 0,
                track_id: 0,
                art: String::new(),
                track: None,
            }
        }
    }

    #[derive(Clone, Debug)]
    pub struct Track {
        pub title: String,
        pub artist: String,
        pub album: String,
        pub genre: String,
        pub key: String,
        pub bpm: f64,
        pub duration: u32,
        pub cues: Vec<Cue>,
        pub waveform: String,
    }

    #[derive(Clone, Debug)]
    pub struct Cue {
        pub beat: u32,
        pub color: String,
        pub end: u32,
        pub hot: String,
        pub name: String,
        pub time: u32,
        pub moment: Option<String>,
    }

    pub trait Show {
        fn decks(&self) -> Vec<super::protocol::Deck>;
        fn now(&self, shown: &str) -> Now;
        fn waveform(&self, encoded: &str) -> String;
        fn playhead(&self) -> Playhead;
    }

    pub struct Feed {
        pub name: String,
        pub decks: Vec<(u8, Deck)>,
        pub focus: u8,
    }
    impl Show for Feed {
        fn decks(&self) -> Vec<super::protocol::Deck> {
            unimplemented!()
        }
        fn now(&self, _shown: &str) -> Now {
            Now::default()
        }
        fn waveform(&self, _encoded: &str) -> String {
            String::new()
        }
        fn playhead(&self) -> Playhead {
            Playhead::default()
        }
    }
}

/// The deck that leads the show.
pub struct Lead {
    pub bpm: f64,
    pub playing: bool,
}
impl Lead {
    pub fn beats(&self, _now: Instant) -> f64 {
        unimplemented!()
    }
    pub fn levels(&self, _now: Instant) -> [f32; 3] {
        [0.0; 3]
    }
}

/// Tracks the lead deck across the feed.
#[derive(Default)]
pub struct LeadTracker;
impl LeadTracker {
    pub fn follow(&mut self, _feed: &link::Feed, _key: Option<&str>, _now: Instant) -> Lead {
        unimplemented!()
    }
}

/// The published show state.
#[derive(Clone, Debug)]
pub struct State {
    pub mode: protocol::HudMode,
    pub url: String,
    pub host: String,
    pub engine: String,
    pub scene: String,
    pub audio: String,
    pub viz_opacity: f32,
    pub art: bool,
    pub art_opacity: f32,
    pub art_warp: f32,
    pub art_grade: f32,
    pub art_follow: bool,
    pub hud_opacity: f32,
    pub lights_on: bool,
    pub lights_level: f32,
    pub lights_strobe: bool,
    pub lights: protocol::LightsStatus,
    pub qr: Option<bool>,
    pub id: bool,
    pub palettes: Vec<protocol::Palette>,
    pub art_palette: String,
    pub art_effect: protocol::ArtEffect,
    pub art_image: String,
    pub auto_switch: bool,
    pub autopilot: bool,
    pub switch_on_track: bool,
    pub switch_seconds: f32,
    pub output: String,
    pub preset: String,
    pub presets: u32,
    pub cut: String,
    pub cut_opacity: f32,
    pub link: String,
    pub decks: Vec<protocol::Deck>,
    pub focus: u32,
    pub now: Now,
    pub waveform: String,
    pub playhead: protocol::Playhead,
}

impl Default for State {
    fn default() -> Self {
        State {
            mode: protocol::HudMode::Hidden,
            url: String::new(),
            host: String::new(),
            engine: String::new(),
            scene: String::new(),
            audio: String::new(),
            viz_opacity: 1.0,
            art: true,
            art_opacity: 1.0,
            art_warp: 0.0,
            art_grade: 0.0,
            art_follow: false,
            hud_opacity: 1.0,
            lights_on: true,
            lights_level: 1.0,
            lights_strobe: false,
            lights: protocol::LightsStatus::None,
            qr: None,
            id: false,
            palettes: Vec::new(),
            art_palette: String::new(),
            art_effect: protocol::ArtEffect::None,
            art_image: String::new(),
            auto_switch: false,
            autopilot: false,
            switch_on_track: false,
            switch_seconds: 30.0,
            output: String::new(),
            preset: String::new(),
            presets: 0,
            cut: String::new(),
            cut_opacity: 1.0,
            link: String::new(),
            decks: Vec::new(),
            focus: 0,
            now: Now::default(),
            waveform: String::new(),
            playhead: protocol::Playhead::default(),
        }
    }
}

impl State {
    pub fn lane_on(&self, _in_use: bool) -> bool {
        unimplemented!()
    }
    pub fn look(&self) -> render::Look {
        render::Look { viz: self.viz_opacity }
    }
}

/// The meter that samples a frame's timing.
#[derive(Default)]
pub struct Meter;
impl Meter {
    pub fn sample(&self, _stats: &render::Stats, _sound: Sound) -> Telemetry {
        Telemetry
    }
}

/// A frame's telemetry, published to the hub.
pub struct Telemetry;

/// The pace the show holds.
pub struct Pace;
impl Pace {
    pub fn new(_period: Duration, _now: Instant) -> Self {
        Pace
    }
    pub fn restart(&mut self, _now: Instant) {}
    pub fn wait(&mut self, _now: Instant) -> Duration {
        Duration::ZERO
    }
    pub fn too_slow(&self, _now: Instant) -> bool {
        false
    }
}

/// The preset rotation.
pub struct Rotation {
    pub auto: bool,
}
impl Rotation {
    pub fn new(_seconds: f32, _now: Instant) -> Self {
        Rotation { auto: false }
    }
    pub fn switched(&mut self, _now: Instant) {}
    pub fn on_track(&self) -> bool {
        false
    }
    pub fn due(&self, _now: Instant, _track: Option<&str>) -> bool {
        false
    }
}

/// The sound levels MilkDrop hears.
pub struct Sound {
    pub levels: [f32; 3],
}
impl Sound {
    pub fn new(_wave: &[u8], _spectrum: &[u8], levels: [f32; 3]) -> Self {
        Sound { levels }
    }
}

/// V1Z's synth: plays the lead deck's waveform.
#[derive(Default)]
pub struct Synth;
impl Synth {
    pub fn window(&self, _lead: &Lead, _now: Instant, _frames: usize) -> (Vec<u8>, Vec<u8>) {
        (Vec::new(), Vec::new())
    }
}

/// The files the hub serves.
pub struct Files {
    pub milkdrop_data: PathBuf,
    pub milkdrop_textures: PathBuf,
    pub presets: PathBuf,
    pub hidden: Vec<String>,
    pub art: Vec<()>,
}

/// The hub's artwork store.
pub struct Art;
impl Art {
    pub fn set_dir(&self, _dir: PathBuf) {}
    pub fn get(&self, _key: &str) -> Option<Arc<[u8]>> {
        None
    }
    pub fn put(&self, _key: &str, _bytes: Arc<[u8]>) {}
}

/// The mDNS announcer.
pub struct Mdns;
impl Mdns {
    pub fn new() -> anyhow::Result<Self> {
        unimplemented!()
    }
    pub fn announce(&self, _name: &str, _kind: &str, _port: u16, _url: &str) -> anyhow::Result<()> {
        unimplemented!()
    }
}

/// The hub the show and the tracker share.
pub struct Hub {
    state: State,
    art: Art,
}
impl Hub {
    pub fn new(_state: State) -> (Arc<Self>, mpsc::Receiver<Action>) {
        unimplemented!()
    }
    pub fn log(&self, _source: &str, _level: Level, _text: impl Into<String>) {}
    pub fn update(&self, _f: impl FnOnce(&mut State)) {}
    pub fn read<T>(&self, _f: impl FnOnce(&State) -> T) -> T {
        unimplemented!()
    }
    pub fn state(&self) -> State {
        self.state.clone()
    }
    pub fn lead(&self) -> Option<Lead> {
        None
    }
    pub fn publish_audio(&self, _left: &[u8], _right: &[u8]) {}
    pub fn followed(&self) -> Option<Arc<render::art::Image>> {
        None
    }
    pub fn set_followed(&self, _img: Option<Arc<render::art::Image>>) {}
    pub fn publish(&self, _telemetry: Telemetry) {}
    pub fn fly(&self) -> bool {
        false
    }
    pub fn logs(&self) -> Vec<protocol::LogLine> {
        Vec::new()
    }
    pub fn set_lead(&self, _lead: Lead) {}
    pub fn set_autopilot(&self, _on: bool) {}
    pub fn accents(&self, _state: &State) -> [[f32; 3]; 3] {
        [[0.0; 3]; 3]
    }
    pub fn set_cuts(&self, _cuts: usize) {}
    pub fn load_cut(&self, _cut: String) {}
    pub fn art(&self) -> &Art {
        &self.art
    }
}

/// The track key of the `now` track, for cue sync.
pub fn track_key(_now: &Now) -> Option<String> {
    None
}

/// Whether the show has stalled, from three instants.
pub fn froze(_loaded: Instant, _drawn: Instant, _now: Instant) -> Option<Duration> {
    None
}

/// How many bundled cuts the hub advertises.
pub fn bundled_cuts(_n: usize) -> usize {
    0
}

/// The hub's HTTP routes, merged with the tracker's.
pub fn router(_hub: Arc<Hub>, _files: Files) -> axum::Router {
    axum::Router::new()
}
