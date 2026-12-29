//! The renderer's show: V1Z's MilkDrop stage, its preset rotation and pacing,
//! ported from V1Z's Android app (MIT) and driven by the hub's actions.

use crate::bundle::Files;
use crate::link::Link;
use hud::{Action, Hub, Level, Meter, Pace, Rotation, Sound};
use milkdrop::presets::Library;
use milkdrop::{Config, Milkdrop};
use render::{Compositor, FrameInfo, Gpu, Scene};
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const BLEND: f32 = 2.7;
const HISTORY: usize = 64;
const MESH: u32 = 32;
const REDUCED: f32 = 2.0 / 3.0;
const SKIP: [&str; 5] = ["strobe", "empty", "broken", "transition", "slow"];
const SWITCH_SECONDS: f32 = 30.0;

struct Stage {
    hub: Arc<Hub>,
    md: Milkdrop,
    synth: hud::Synth,
    audio: &'static str,
    warp: Vec<[f32; 2]>,
}

impl Scene for Stage {
    fn render(
        &mut self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        info: &FrameInfo,
    ) {
        let heard = self.listen();
        let heard = heard.as_ref().map(|(l, r)| (l.as_slice(), r.as_slice()));
        if let Err(e) = self.md.frame(info.time, heard) {
            self.hub.log("milkdrop", Level::Error, format!("{e:#}"));
        }
        for (fatal, m) in self.md.messages() {
            self.hub.log(
                "milkdrop",
                if fatal { Level::Error } else { Level::Warn },
                m,
            );
        }
        self.md.blit(&gpu.device, enc, target, info.format);
    }

    fn warp(&mut self) -> Option<(&[[f32; 2]], u32, u32)> {
        let (w, h) = self.md.warp(&mut self.warp);
        Some((&self.warp, w, h))
    }
}

impl Stage {
    /// What MilkDrop hears: the microphone when it is on, else the lead
    /// deck's track played back from its waveform (V1Z's synth), else
    /// MilkDrop's own test pulse. The drawer's audio source pick can force
    /// any of the three; "auto" keeps this preference order.
    fn listen(&mut self) -> Option<(Vec<u8>, Vec<u8>)> {
        let frames = milkdrop::window_size();
        let mic = crate::mic::window(frames);
        let lead = self.hub.lead();
        let heard = mix::resolve(crate::source::source(), mic.is_some(), lead.is_some());
        let audio = heard.label();
        if audio != self.audio {
            self.audio = audio;
            self.hub.update(|s| s.audio = audio.into());
        }
        let window = match heard {
            mix::Heard::Microphone => mic,
            mix::Heard::Deck => Some(self.synth.window(&lead?, Instant::now(), frames)),
            mix::Heard::TestPulse => None,
        }?;
        self.hub.publish_audio(&window.0, &window.1);
        Some(window)
    }
}

fn tags(files: &Files) -> anyhow::Result<HashMap<String, Vec<String>>> {
    #[derive(serde::Deserialize)]
    struct Survey {
        presets: HashMap<String, Vec<String>>,
    }
    let survey: Survey = serde_json::from_slice(&std::fs::read(files.root.join("presets.json"))?)?;
    Ok(survey.presets)
}

fn library(
    files: &Files,
    tags: &HashMap<String, Vec<String>>,
    seed: u64,
) -> anyhow::Result<Library> {
    let mut library = Library::scan(&files.presets, seed);
    anyhow::ensure!(
        !library.presets.is_empty(),
        "no presets in {}",
        files.presets.display()
    );
    library.tag(tags, &SKIP.map(String::from));
    for name in std::fs::read_to_string(&files.skipped)
        .unwrap_or_default()
        .lines()
    {
        if let Some(path) = library.find(name).map(Path::to_path_buf) {
            library.avoid(&path);
        }
    }
    Ok(library)
}

pub struct Show {
    abandoned: u32,
    blackout: bool,
    drawn: Option<Instant>,
    followed: Option<PathBuf>,
    heavy: HashSet<PathBuf>,
    history: Vec<PathBuf>,
    library: Library,
    link: Link,
    loaded: Instant,
    meter: Meter,
    meters: [f32; 3],
    pace: Pace,
    output: (u32, u32),
    palette: String,
    plug: crate::lights::Plug,
    rotation: Rotation,
    skipped: PathBuf,
    stage: Stage,
}

impl Show {
    pub fn new(comp: &Compositor, files: &Files) -> anyhow::Result<Self> {
        let gpu = comp.gpu();
        let (width, height) = comp.scene_size();
        let seed = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos() as u64;
        let tags = tags(files)?;
        let library = library(files, &tags, seed)?;
        let hidden = tags
            .into_iter()
            .filter(|(_, t)| t.iter().any(|t| SKIP.contains(&t.as_str())))
            .map(|(name, _)| name)
            .collect();
        let link = Link::start(files, hidden)?;
        let hub = link.hub.clone();
        let cfg = Config {
            root: files.root.clone(),
            preset_dir: Some(files.presets.clone()),
            width,
            height,
            seed: 1,
            mesh: crate::property("debug.v1z.mesh")
                .and_then(|m| m.parse().ok())
                .unwrap_or(MESH),
            ..Config::default()
        };
        let mut md = Milkdrop::new(&gpu.device, &gpu.queue, &cfg)?;
        let log = hub.clone();
        md.set_log(move |m| log.log("milkdrop", Level::Warn, m));
        hub.log(
            "deadsh0w",
            Level::Info,
            format!(
                "{} presets, skipping {}",
                library.presets.len(),
                library.avoided()
            ),
        );
        let presets = library.presets.len() as u32;
        hub.update(|s| {
            s.presets = presets;
            s.auto_switch = true;
            s.switch_seconds = SWITCH_SECONDS;
        });
        let mut show = Self {
            abandoned: 0,
            blackout: false,
            drawn: None,
            followed: None,
            heavy: HashSet::new(),
            history: vec![],
            library,
            link,
            loaded: Instant::now(),
            meter: Meter::default(),
            meters: [0.0; 3],
            pace: Pace::new(
                Duration::from_secs_f64(comp.period_ms() / 1000.0),
                Instant::now(),
            ),
            output: comp.size(),
            palette: String::new(),
            plug: Default::default(),
            rotation: Rotation::new(SWITCH_SECONDS, Instant::now()),
            skipped: files.skipped.clone(),
            stage: Stage {
                hub,
                md,
                synth: Default::default(),
                audio: "",
                warp: vec![],
            },
        };
        show.advance(false, 0.0);
        Ok(show)
    }

    pub fn hub(&self) -> &Hub {
        &self.link.hub
    }

    /// The bass, mid and treb levels the HUD's meters draw.
    pub fn meters(&self) -> [f32; 3] {
        self.meters
    }

    fn load(&mut self, path: &Path, blend: f32) -> bool {
        let start = Instant::now();
        self.rotation.switched(start);
        let name = self.library.name(path);
        let loaded = self.stage.md.load(path, blend);
        self.pace.restart(Instant::now());
        match loaded {
            Ok(()) => {
                self.loaded = Instant::now();
                self.set_reduced(self.heavy.contains(path));
                self.hub().log(
                    "milkdrop",
                    Level::Info,
                    format!("{name} ({:.0} ms)", start.elapsed().as_secs_f32() * 1000.0),
                );
                self.hub().update(|s| s.preset = name.clone());
                crate::lights::advance(blend);
                true
            }
            Err(e) => {
                self.hub()
                    .log("milkdrop", Level::Warn, format!("skipping {name}: {e:#}"));
                if self.gave_up() {
                    self.avoid_slow_compile(path);
                }
                false
            }
        }
    }

    fn play(&mut self, path: PathBuf, blend: f32) -> bool {
        let loaded = self.load(&path, blend);
        if loaded {
            self.history.push(path);
            if self.history.len() > HISTORY {
                self.history.remove(0);
            }
        }
        loaded
    }

    fn advance(&mut self, random: bool, blend: f32) {
        for _ in 0..8 {
            let Some(path) = (if random {
                self.library.random()
            } else {
                self.library.next()
            })
            .map(Path::to_path_buf) else {
                return;
            };
            if self.play(path, blend) {
                return;
            }
        }
    }

    pub fn next(&mut self) {
        self.advance(false, BLEND);
    }

    pub fn back(&mut self) {
        if self.history.len() > 1 {
            self.history.pop();
            let path = self.history[self.history.len() - 1].clone();
            self.load(&path, BLEND);
        }
    }

    fn set_reduced(&mut self, reduced: bool) {
        let scale = if reduced { REDUCED } else { 1.0 };
        self.stage.md.set_scale(scale);
        let (w, h) = self.stage.md.size();
        let side = |n: u32| (n as f32 * scale).round() as u32;
        let output = self.output;
        self.hub().update(|s| {
            s.output = format!("{}x{} · scene {}x{}", output.0, output.1, side(w), side(h))
        });
    }

    fn too_slow(&mut self) {
        let Some(path) = self.history.last().cloned() else {
            return;
        };
        let name = self.library.name(&path);
        if self.heavy.insert(path.clone()) {
            self.hub().log(
                "deadsh0w",
                Level::Info,
                format!("drawing at a lower resolution: {name}"),
            );
            self.set_reduced(true);
            self.pace.restart(Instant::now());
            return;
        }
        if !self.rotation.auto {
            return;
        }
        self.history.pop();
        self.hub().log(
            "deadsh0w",
            Level::Info,
            format!("too slow here, won't play again: {name}"),
        );
        self.avoid(&path);
        self.next();
    }

    fn avoid(&mut self, path: &Path) {
        let name = self.library.name(path);
        self.library.avoid(path);
        let saved = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.skipped)
            .and_then(|mut f| writeln!(f, "{name}"));
        if let Err(e) = saved {
            self.hub().log(
                "deadsh0w",
                Level::Warn,
                format!("can't remember {name}: {e}"),
            );
        }
    }

    fn gave_up(&mut self) -> bool {
        let abandoned = self.stage.md.abandoned();
        std::mem::replace(&mut self.abandoned, abandoned) != abandoned
    }

    fn avoid_slow_compile(&mut self, path: &Path) {
        self.hub().log(
            "deadsh0w",
            Level::Warn,
            format!(
                "takes too long to compile, won't play again: {}",
                self.library.name(path)
            ),
        );
        self.avoid(path);
    }

    fn froze(&mut self) {
        let now = Instant::now();
        if self.stage.md.loading() {
            self.loaded = now;
            self.pace.restart(now);
        }
        if self.gave_up()
            && let Some(path) = self.history.pop()
        {
            self.avoid_slow_compile(&path);
            self.next();
        }
        let Some(stall) = self
            .drawn
            .replace(now)
            .and_then(|drawn| hud::froze(self.loaded, drawn, now))
        else {
            return;
        };
        let Some(path) = self.history.last().cloned() else {
            return;
        };
        self.hub().log(
            "deadsh0w",
            Level::Info,
            format!(
                "froze for {:.1} s, won't play again: {}",
                stall.as_secs_f32(),
                self.library.name(&path)
            ),
        );
        self.avoid(&path);
    }

    fn set_auto(&mut self, on: bool) {
        self.rotation.auto = on;
        self.rotation.switched(Instant::now());
        self.hub().update(|s| s.auto_switch = on);
    }

    /// The time to sleep before the next frame, to hold the output's rate.
    pub fn wait(&mut self) -> Duration {
        self.pace.wait(Instant::now())
    }

    /// The tracker on other screens.
    pub fn remote(&self) -> &crate::remote::Remote {
        &self.link.remote
    }

    pub fn decks(&self) -> Option<&Arc<prodjlink::Link>> {
        self.link.decks.as_ref()
    }

    /// Every preset the rotation can play, by name.
    pub fn presets(&self) -> Vec<String> {
        self.library
            .presets
            .iter()
            .map(|p| self.library.name(p))
            .collect()
    }

    /// Whether the stage is blacked out: V1Z (MilkDrop and art) dark, the cut
    /// untouched.
    pub fn blackout(&self) -> bool {
        self.blackout
    }

    /// Blackout or come back: the flag only. The level stays whatever the
    /// slider says, and the slider never changes this flag.
    pub fn set_blackout(&mut self, on: bool) {
        self.blackout = on;
    }

    pub fn act(&mut self, action: Action) {
        match action {
            Action::LightsAccess => crate::lights::ask(),
            Action::PresetNext => self.next(),
            Action::PresetPrev => self.back(),
            Action::PresetRandom => self.advance(true, BLEND),
            Action::PresetAuto(on) => self.set_auto(on),
            Action::PresetLoad(name) => match self
                .library
                .find(name.trim_end_matches(".milk"))
                .map(Path::to_path_buf)
            {
                Some(path) => _ = self.play(path, BLEND),
                None => self.hub().log(
                    "milkdrop",
                    Level::Warn,
                    format!("no preset named {name:?} in the library"),
                ),
            },
            other => self.hub().log(
                "deadsh0w",
                Level::Warn,
                format!("{other:?} isn't available on the droid yet"),
            ),
        }
    }

    fn switch(&mut self, track: Option<&str>) {
        let before = self.rotation.on_track();
        let due = self.rotation.due(Instant::now(), track);
        let on_track = self.rotation.on_track();
        if on_track != before {
            self.hub().update(|s| s.switch_on_track = on_track);
        }
        if due {
            self.next();
        } else if self.pace.too_slow(Instant::now()) {
            self.too_slow();
        }
    }

    fn follow(&mut self, comp: &mut Compositor, state: &hud::State) {
        let want = state.art_follow.then(|| self.hub().followed()).flatten();
        if want.as_ref().map(|i| &i.path) != self.followed.as_ref() {
            match &want {
                Some(img) => comp.present_artwork(img),
                None => comp.release_artwork(),
            }
            self.followed = want.map(|i| i.path.clone());
            let name = self
                .followed
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default();
            self.hub().update(|s| s.art_image = name);
        }
        if state.art_palette != self.palette {
            self.palette.clone_from(&state.art_palette);
            comp.set_palette(&self.palette);
        }
        let mut look = state.look();
        look.viz = mix::effective_viz(self.blackout, state.viz_opacity);
        comp.set_look(look);
    }

    pub fn frame(&mut self, comp: &mut Compositor) -> anyhow::Result<()> {
        self.plug.check(&self.link.hub);
        while let Ok(action) = self.link.actions.try_recv() {
            self.act(action);
        }
        let cue = self.hub().fly();
        let state = self.hub().state();
        self.follow(comp, &state);
        let stats = comp.frame(&mut self.stage)?;
        let (wave, spectrum) = self.stage.md.sound();
        let sound = Sound::new(&wave, &spectrum, self.stage.md.levels());
        comp.set_bass(sound.levels[0]);
        self.meters = sound.levels;
        let telemetry = self.meter.sample(&stats, sound);
        self.hub().publish(telemetry);
        self.froze();
        self.switch(hud::track_key(&state.now).as_deref());
        if cue && self.rotation.auto {
            self.advance(false, hud::CUE_BLEND);
        }
        Ok(())
    }
}
