//! The DMX adapter, as Java hands it over (`Dmx.java`): V1Z's own lights, lit
//! from the show by `hud`. Taken from V1Z (MIT).

use dmx::OpenDmx;
use hud::protocol::LightsStatus;
use hud::{Hub, Level};
use std::ffi::{c_int, c_void};
use std::io;
use std::os::fd::{BorrowedFd, OwnedFd};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

const RETRY: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, PartialEq)]
enum Ask {
    Again,
    Permission,
}

enum Plugged {
    Blocked,
    Usb(io::Result<OwnedFd>),
}

static ASKED: (Mutex<Option<Ask>>, Condvar) = (Mutex::new(None), Condvar::new());
static PLUGGED: Mutex<Option<Plugged>> = Mutex::new(None);

fn wake(ask: Ask) {
    ASKED.0.lock().unwrap().replace(ask);
    ASKED.1.notify_one();
}

pub fn ask() {
    wake(Ask::Permission);
}

#[derive(Default)]
pub struct Plug {
    lost: Option<Instant>,
}

impl Plug {
    pub fn check(&mut self, hub: &Arc<Hub>) {
        if let Some(plugged) = PLUGGED.lock().unwrap().take() {
            connect(hub, plugged);
        }
        if hub.read(|s| s.lights) != LightsStatus::Unplugged {
            self.lost = None;
        } else if self.lost.get_or_insert_with(Instant::now).elapsed() >= RETRY {
            self.lost = None;
            wake(Ask::Again);
        }
    }
}

/// The rig, and the thread that sends it. V1Z's hub has a rig of its own, but
/// that one only hears a deck and only changes scene under autopilot; this
/// one also hears the microphone's tape, and turns with every scene and cut.
///
/// The droid's lights lane can hold the lights: a cue sets a look or a state
/// that stands until the next lights cue, and FOLLOW hands the lights back to
/// the visuals. V1Z's `Rig` only advances its scene, so the held scene and the
/// forced dark live here, around the rig it wraps.
struct Lights {
    rig: dmx::Rig,
    /// Follow the visuals (advance on scene and cut change). A lights cue
    /// holds by turning this off; FOLLOW turns it back on.
    follow: bool,
    /// Forced dark: LIGHTS OFF.
    dark: bool,
    /// A held strobe, when a strobe cue set one; else the MIX drawer's.
    strobe: Option<bool>,
    /// The scene the rig is on, 0..6, kept in step with its turn.
    scene: usize,
}

/// The six looks of V1Z's rig, in the rig's scene order (LOOK 1 = scene 0).
const SCENES: usize = 6;

impl Default for Lights {
    fn default() -> Self {
        Self {
            rig: Default::default(),
            follow: true,
            dark: false,
            strobe: None,
            scene: 0,
        }
    }
}

impl Lights {
    fn advance(&mut self, seconds: f32, now: Instant) {
        if !self.follow {
            return;
        }
        self.rig.advance(seconds, now);
        self.scene = (self.scene + 1) % SCENES;
    }

    fn set_look(&mut self, look: u8, seconds: f32, now: Instant) {
        self.follow = false;
        self.dark = false;
        self.strobe = None;
        let target = usize::from(look.saturating_sub(1)) % SCENES;
        let delta = (target + SCENES - self.scene) % SCENES;
        for _ in 0..delta {
            self.rig.advance(seconds, now);
        }
        self.scene = target;
    }

    fn next_look(&mut self, seconds: f32, now: Instant) {
        self.follow = false;
        self.dark = false;
        self.strobe = None;
        self.rig.advance(seconds, now);
        self.scene = (self.scene + 1) % SCENES;
    }

    fn follow(&mut self) {
        self.follow = true;
        self.dark = false;
        self.strobe = None;
    }

    fn off(&mut self) {
        self.follow = false;
        self.dark = true;
    }

    fn on(&mut self) {
        self.follow = false;
        self.dark = false;
        self.strobe = None;
    }

    fn strobe(&mut self, on: bool) {
        self.follow = false;
        self.dark = false;
        self.strobe = Some(on);
    }
}

static RIG: Mutex<Option<Lights>> = Mutex::new(None);
static SENDER: Mutex<Option<dmx::Sender>> = Mutex::new(None);

/// The visuals changed: the lights take their next scene, over `seconds`,
/// while they follow. A held cue stops this.
pub fn advance(seconds: f32) {
    RIG.lock()
        .unwrap()
        .get_or_insert_with(Default::default)
        .advance(seconds, Instant::now());
}

/// A lights cue: hold a named look (LOOK 1..6).
pub fn set_look(look: u8, seconds: f32) {
    RIG.lock()
        .unwrap()
        .get_or_insert_with(Default::default)
        .set_look(look, seconds, Instant::now());
}

/// A lights cue: hold the next look (NEXT LOOK).
pub fn next_look(seconds: f32) {
    RIG.lock()
        .unwrap()
        .get_or_insert_with(Default::default)
        .next_look(seconds, Instant::now());
}

/// A lights cue: back to changing with the visuals (FOLLOW).
pub fn follow() {
    RIG.lock()
        .unwrap()
        .get_or_insert_with(Default::default)
        .follow();
}

/// A lights cue: dark, and stay dark (LIGHTS OFF).
pub fn off() {
    RIG.lock()
        .unwrap()
        .get_or_insert_with(Default::default)
        .off();
}

/// A lights cue: back to lit (LIGHTS ON).
pub fn on() {
    RIG.lock()
        .unwrap()
        .get_or_insert_with(Default::default)
        .on();
}

/// A lights cue: the strobe on or off, and held.
pub fn strobe(on: bool) {
    RIG.lock()
        .unwrap()
        .get_or_insert_with(Default::default)
        .strobe(on);
}

/// What the lights move to: the lead deck, else the microphone's tape.
fn music(hub: &Hub, now: Instant) -> Option<dmx::Music> {
    if let Some(l) = hub.lead() {
        return Some(dmx::Music {
            beats: l.beats(now),
            bpm: l.bpm as f32,
            low: l.levels(now)[0],
            playing: l.playing,
        });
    }
    let live = Some(crate::mic::live()).filter(|l| l.on)?;
    let period = 60_000.0 / f64::from(live.bpm);
    Some(dmx::Music {
        beats: (f64::from(live.position_ms) - live.anchor) / period,
        bpm: live.bpm,
        low: crate::mic::low(),
        playing: true,
    })
}

/// The lights' next frame, worked out from the show, and kept for whoever
/// else sends it.
fn frame(hub: &Hub) -> dmx::Universe {
    let now = Instant::now();
    let (mut controls, colors) = hub.read(|s| {
        (
            dmx::Controls {
                level: s.lights_level,
                on: s.lights_on,
                strobe: s.lights_strobe,
            },
            hub.accents(s),
        )
    });
    let music = music(hub, now);
    let universe = {
        let mut rig = RIG.lock().unwrap();
        let lights = rig.get_or_insert_with(Default::default);
        // a held lights cue overrides the MIX drawer
        if lights.dark {
            controls.on = false;
            controls.level = 0.0;
        }
        if let Some(strobe) = lights.strobe {
            controls.strobe = strobe;
        }
        lights.rig.paint(colors, now);
        lights.rig.light(music, controls, now)
    };
    *LAST.lock().unwrap() = universe;
    universe
}

/// The frame last worked out.
static LAST: Mutex<dmx::Universe> = Mutex::new([0; 512]);

// ---------------------------------------------------------------- Art-Net
//
// The same frame over the network: ArtDmx packets (Art-Net 4, OpCode 0x5000),
// universe 0, broadcast on the wifi at 40 a second. A node at the fixtures
// turns them back into DMX, so the lights need no cable to the droid.

const ARTNET_PORT: u16 = 6454;
const ARTNET_EVERY: Duration = Duration::from_millis(25);

static ARTNET: AtomicBool = AtomicBool::new(false);
static ARTNET_KEPT: Mutex<Option<std::path::PathBuf>> = Mutex::new(None);

pub fn artnet() -> bool {
    ARTNET.load(Ordering::Relaxed)
}

pub fn set_artnet(on: bool) {
    ARTNET.store(on, Ordering::Relaxed);
    if let Some(file) = &*ARTNET_KEPT.lock().unwrap() {
        let _ = std::fs::write(file, if on { "on" } else { "off" });
    }
}

/// An ArtDmx packet for the universe.
fn art_dmx(sequence: u8, universe: u16, data: &dmx::Universe) -> Vec<u8> {
    let mut p = Vec::with_capacity(18 + data.len());
    p.extend_from_slice(b"Art-Net\0");
    p.extend_from_slice(&0x5000u16.to_le_bytes());
    p.extend_from_slice(&14u16.to_be_bytes());
    p.push(sequence);
    p.push(0);
    p.extend_from_slice(&universe.to_le_bytes());
    p.extend_from_slice(&(data.len() as u16).to_be_bytes());
    p.extend_from_slice(data);
    p
}

/// Start the Art-Net sender; whether it sends is the switch, remembered in `file`.
pub fn start_artnet(hub: Arc<Hub>, file: std::path::PathBuf) {
    ARTNET.store(
        std::fs::read_to_string(&file).is_ok_and(|s| s.trim() == "on"),
        Ordering::Relaxed,
    );
    *ARTNET_KEPT.lock().unwrap() = Some(file);
    let _ = std::thread::Builder::new()
        .name("artnet".into())
        .spawn(move || {
            let mut socket: Option<std::net::UdpSocket> = None;
            let mut sequence = 0u8;
            let mut said = false;
            loop {
                std::thread::sleep(ARTNET_EVERY);
                if !artnet() {
                    socket = None;
                    said = false;
                    continue;
                }
                // the adapter's thread works the frame out when there is one
                let universe = if SENDER.lock().unwrap().is_some() {
                    *LAST.lock().unwrap()
                } else {
                    frame(&hub)
                };
                if socket.is_none() {
                    socket = std::net::UdpSocket::bind(("0.0.0.0", 0))
                        .and_then(|s| s.set_broadcast(true).map(|()| s))
                        .ok();
                }
                let Some(s) = &socket else { continue };
                // 0 is "no sequence" in Art-Net: count 1..=255
                sequence = sequence % 255 + 1;
                match s.send_to(
                    &art_dmx(sequence, 0, &universe),
                    ("255.255.255.255", ARTNET_PORT),
                ) {
                    Ok(_) if !said => {
                        said = true;
                        hub.log(
                            "lights",
                            Level::Info,
                            "Art-Net: sending universe 0 on the wifi",
                        );
                    }
                    Ok(_) => {}
                    Err(e) => {
                        if said {
                            hub.log("lights", Level::Warn, format!("Art-Net: {e}"));
                        }
                        said = false;
                        socket = None;
                        std::thread::sleep(Duration::from_secs(1));
                    }
                }
            }
        });
}

fn light(hub: &Arc<Hub>, port: impl dmx::Port) -> io::Result<()> {
    let mut sender = SENDER.lock().unwrap();
    sender.take();
    let (feed, lost) = (hub.clone(), hub.clone());
    *sender = Some(dmx::Sender::spawn(
        port,
        move || frame(&feed),
        move |e| {
            lost.log("lights", Level::Warn, format!("lost the DMX adapter: {e}"));
            lost.update(|s| s.lights = LightsStatus::Unplugged);
        },
    )?);
    hub.log("lights", Level::Info, "DMX adapter connected");
    hub.update(|s| s.lights = LightsStatus::Connected);
    Ok(())
}

fn connect(hub: &Arc<Hub>, plugged: Plugged) {
    let connected = match plugged {
        Plugged::Blocked => {
            hub.log(
                "lights",
                Level::Warn,
                "DEADSH0W needs permission to use the DMX adapter",
            );
            return hub.update(|s| s.lights = LightsStatus::Blocked);
        }
        Plugged::Usb(usb) => usb.and_then(OpenDmx::new).and_then(|port| light(hub, port)),
    };
    if let Err(e) = connected {
        hub.log(
            "lights",
            Level::Warn,
            format!("can't use the DMX adapter: {e}"),
        );
        hub.update(|s| s.lights = LightsStatus::Unplugged);
    }
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_deadguild_deadsh0w_Dmx_awaitAsk(
    _env: *mut c_void,
    _class: *mut c_void,
) -> bool {
    ASKED
        .1
        .wait_while(ASKED.0.lock().unwrap(), |asked| asked.is_none())
        .unwrap()
        .take()
        == Some(Ask::Permission)
}

// ! Java closes its descriptor after this. The copy keeps the claimed interface.
#[unsafe(no_mangle)]
extern "system" fn Java_com_deadguild_deadsh0w_Dmx_connect(
    _env: *mut c_void,
    _class: *mut c_void,
    fd: c_int,
) {
    let plugged = if fd < 0 {
        Plugged::Blocked
    } else {
        Plugged::Usb(unsafe { BorrowedFd::borrow_raw(fd) }.try_clone_to_owned())
    };
    *PLUGGED.lock().unwrap() = Some(plugged);
}
