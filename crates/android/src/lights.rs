//! The DMX adapter, as Java hands it over (`Dmx.java`): V1Z's own lights, lit
//! from the show by `hud`. Taken from V1Z (MIT).

use dmx::OpenDmx;
use hud::protocol::LightsStatus;
use hud::{Hub, Level};
use std::ffi::{c_int, c_void};
use std::io;
use std::os::fd::{BorrowedFd, OwnedFd};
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
static RIG: Mutex<Option<dmx::Rig>> = Mutex::new(None);
static SENDER: Mutex<Option<dmx::Sender>> = Mutex::new(None);

/// The visuals changed: the lights take their next scene, over `seconds`.
pub fn advance(seconds: f32) {
    RIG.lock()
        .unwrap()
        .get_or_insert_with(Default::default)
        .advance(seconds, Instant::now());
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

fn light(hub: &Arc<Hub>, port: impl dmx::Port) -> io::Result<()> {
    let mut sender = SENDER.lock().unwrap();
    sender.take();
    let (feed, lost) = (hub.clone(), hub.clone());
    *sender = Some(dmx::Sender::spawn(
        port,
        move || {
            let now = Instant::now();
            let (controls, colors) = feed.read(|s| {
                (
                    dmx::Controls {
                        level: s.lights_level,
                        on: s.lights_on,
                        strobe: s.lights_strobe,
                    },
                    feed.accents(s),
                )
            });
            let music = music(&feed, now);
            let mut rig = RIG.lock().unwrap();
            let rig = rig.get_or_insert_with(Default::default);
            rig.paint(colors, now);
            rig.light(music, controls, now)
        },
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
