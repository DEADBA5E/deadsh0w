//! The microphone as an input (`Mic.java` records it): what the room sounds
//! like, for when no deck says. It feeds MilkDrop, and it is a deck of its
//! own in the tracker: a tape that fills with what is heard, under a grid
//! laid at a tempo that is tapped or nudged.

use std::collections::VecDeque;
use std::ffi::{c_int, c_void};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

pub const RATE: u32 = 48_000;
/// The tracker's detailed waveform has about 150 columns a second.
const COLUMN: usize = RATE as usize / 150;
/// The tape's length. At its end it starts over.
pub const TAPE_MS: u32 = 15 * 60 * 1000;
const COLUMNS: usize = TAPE_MS as usize * 150 / 1000;
/// The newest samples kept for the renderer's window.
const RECENT: usize = 4096;
/// The player number the tape has among the decks: the real ones are 1 to 6.
pub const PLAYER: u32 = 7;
const BPM: (f32, f32) = (60.0, 200.0);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    Off,
    /// Wanted, and not recording yet.
    Asked,
    On,
    /// Android has not allowed it.
    Blocked,
}

struct Tape {
    status: Status,
    recent: VecDeque<i16>,
    /// One column per 1/150 s since the tape began: low, mid and high.
    columns: Vec<[u8; 3]>,
    began: Option<Instant>,
    /// Where the tape stood when listening stopped.
    stopped: Option<f64>,
    /// The column being filled: its peaks, its samples so far.
    peak: [f32; 3],
    filled: usize,
    /// The band filters' memory.
    low: f32,
    high: f32,
    bpm: f32,
    /// Where beat 1 is on the tape, in ms.
    anchor: f64,
    taps: Vec<Instant>,
    /// Counts every change of tempo or anchor, and every new tape.
    grid: u64,
}

static WANTED: (Mutex<(bool, bool)>, Condvar) = (Mutex::new((false, false)), Condvar::new());
static TAPE: Mutex<Option<Tape>> = Mutex::new(None);
/// The gain's setting, 0 to 1, in thousandths: a half is as heard.
static GAIN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(500);
/// A gain that changed and has not yet been written down: (since, thousandths).
static GAIN_CHANGED: Mutex<Option<(Instant, u32)>> = Mutex::new(None);
/// Write the gain only once it has held still this long (a drag's end).
const GAIN_SETTLE: Duration = Duration::from_millis(400);

pub fn gain() -> f32 {
    GAIN.load(std::sync::atomic::Ordering::Relaxed) as f32 / 1000.0
}

pub fn set_gain(v: f32) {
    let g = (v.clamp(0.0, 1.0) * 1000.0) as u32;
    GAIN.store(g, std::sync::atomic::Ordering::Relaxed);
    let mut changed = GAIN_CHANGED.lock().unwrap();
    if changed.as_ref().is_none_or(|(_, last)| *last != g) {
        *changed = Some((Instant::now(), g));
    }
}

/// Called once a frame from the render loop: write the gain only once it has
/// held still, so a GAIN drag writes once, when it settles.
pub fn tend() {
    let Some(file) = KEPT.get() else { return };
    let mut changed = GAIN_CHANGED.lock().unwrap();
    let Some((since, g)) = *changed else { return };
    if since.elapsed() < GAIN_SETTLE {
        return;
    }
    *changed = None;
    let (on, bpm) = tape(|t| (t.status != Status::Off, t.bpm));
    let _ = std::fs::write(
        file,
        format!(
            "{} {bpm} {}\n",
            if on { "on" } else { "off" },
            g as f32 / 1000.0
        ),
    );
}

/// What the setting multiplies by: a sixteenth at the bottom, sixteen at the top.
fn boost() -> f32 {
    16f32.powf(gain() * 2.0 - 1.0)
}

fn tape<T>(f: impl FnOnce(&mut Tape) -> T) -> T {
    f(TAPE.lock().unwrap().get_or_insert_with(|| Tape {
        status: Status::Off,
        recent: VecDeque::with_capacity(RECENT),
        columns: Vec::new(),
        began: None,
        stopped: None,
        peak: [0.0; 3],
        filled: 0,
        low: 0.0,
        high: 0.0,
        bpm: 120.0,
        anchor: 0.0,
        taps: Vec::new(),
        grid: 0,
    }))
}

/// Where the microphone's setting is kept between runs: on or off, tempo, gain.
static KEPT: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

/// Take up the setting of the last run, and keep it in `file` from now on.
pub fn restore(file: std::path::PathBuf) {
    let kept = std::fs::read_to_string(&file).unwrap_or_default();
    let _ = KEPT.set(file);
    let mut words = kept.split_whitespace();
    let on = words.next() == Some("on");
    if let Some(bpm) = words.next().and_then(|w| w.parse::<f32>().ok()) {
        tape(|t| t.bpm = bpm.clamp(BPM.0, BPM.1));
    }
    if let Some(gain) = words.next().and_then(|w| w.parse::<f32>().ok()) {
        GAIN.store(
            (gain.clamp(0.0, 1.0) * 1000.0) as u32,
            std::sync::atomic::Ordering::Relaxed,
        );
    }
    if on {
        want(true);
    }
}

fn keep() {
    let Some(file) = KEPT.get() else { return };
    let (on, bpm) = tape(|t| (t.status != Status::Off, t.bpm));
    let _ = std::fs::write(
        file,
        format!("{} {bpm} {}\n", if on { "on" } else { "off" }, gain()),
    );
}

/// Turn the microphone on or off.
pub fn want(on: bool) {
    // asked again while it is on (a second tracker's switch): nothing to do
    if on && status() != Status::Off {
        return;
    }
    tape(|t| {
        if on {
            // a new tape
            t.columns.clear();
            t.began = None;
            t.stopped = None;
            t.grid += 1;
        } else if t.status != Status::Off {
            t.stopped = Some(t.position());
        }
        t.status = if on { Status::Asked } else { Status::Off };
    });
    *WANTED.0.lock().unwrap() = (on, true);
    WANTED.1.notify_one();
    keep();
}

pub fn status() -> Status {
    tape(|t| t.status)
}

/// The newest `frames` samples as MilkDrop takes them: signed bytes, the one
/// channel twice. `None` when the microphone is not recording.
pub fn window(frames: usize) -> Option<(Vec<u8>, Vec<u8>)> {
    tape(|t| {
        if t.status != Status::On {
            return None;
        }
        let have = t.recent.len().min(frames);
        let boost = boost();
        let byte = |s: &i16| ((f32::from(*s) * boost / 256.0).clamp(-128.0, 127.0) as i8) as u8;
        let mut out = vec![0u8; frames - have];
        out.extend(t.recent.iter().skip(t.recent.len() - have).map(byte));
        Some((out.clone(), out))
    })
}

/// What the tracker draws of the tape.
pub struct Live {
    pub bpm: f32,
    pub position_ms: u32,
    /// 1-based, counted from the anchor.
    pub beat: u32,
    /// Changes when the grid has to be laid again.
    pub grid: u64,
    pub anchor: f64,
    /// Listening: off, the tape stands where it stopped.
    pub on: bool,
}

/// The tape, listening or not: the deck is always there.
pub fn live() -> Live {
    tape(|t| {
        let position = t.position();
        let period = 60_000.0 / f64::from(t.bpm);
        Live {
            on: t.status == Status::On,
            bpm: t.bpm,
            position_ms: position as u32,
            beat: ((position - t.anchor) / period).floor().max(0.0) as u32 + 1,
            grid: t.grid,
            anchor: t.anchor,
        }
    })
}

/// How loud the low band is now, 0 to 1: the tape's newest column.
pub fn low() -> f32 {
    tape(|t| t.columns.last().map_or(0.0, |c| f32::from(c[0]) / 255.0))
}

/// Copy the columns the tape has gained since `have` of them were taken.
pub fn columns(have: usize, into: &mut [[u8; 3]]) -> usize {
    tape(|t| {
        let to = t.columns.len().min(into.len());
        if have < to {
            into[have..to].copy_from_slice(&t.columns[have..to]);
        }
        to
    })
}

/// The tape's columns `[from, to)`, for a browser to fill only what it lacks.
pub fn range(from: usize, to: usize) -> Vec<[u8; 3]> {
    tape(|t| {
        if from >= to || from >= t.columns.len() {
            return Vec::new();
        }
        t.columns[from..to.min(t.columns.len())].to_vec()
    })
}

/// The time of every beat on the tape, in ms.
pub fn grid(live: &Live) -> Vec<u32> {
    let period = 60_000.0 / f64::from(live.bpm);
    let first = live.anchor.rem_euclid(period);
    (0..)
        .map(|k| first + f64::from(k) * period)
        .take_while(|t| *t < f64::from(TAPE_MS))
        .map(|t| t as u32)
        .collect()
}

/// Nudge the tempo by `by` bpm.
pub fn nudge(by: f32) {
    tape(|t| {
        // the beat under the playhead stays where it is
        let (position, was) = (t.position(), 60_000.0 / f64::from(t.bpm));
        let beats = ((position - t.anchor) / was).floor();
        let held = t.anchor + beats * was;
        t.bpm = ((t.bpm + by) * 10.0).round() / 10.0;
        t.bpm = t.bpm.clamp(BPM.0, BPM.1);
        t.anchor = held - beats * 60_000.0 / f64::from(t.bpm);
        t.grid += 1;
    });
    keep();
}

/// A tap on the beat: it puts a beat here, and from the second tap on the
/// taps' spacing is the tempo.
pub fn tap() {
    let now = Instant::now();
    tape(|t| {
        if t.taps
            .last()
            .is_some_and(|last| now.duration_since(*last).as_secs_f32() > 2.0)
        {
            t.taps.clear();
        }
        t.taps.push(now);
        if t.taps.len() > 8 {
            t.taps.remove(0);
        }
        if let [first, .., last] = t.taps[..] {
            let beat = last.duration_since(first).as_secs_f32() / (t.taps.len() - 1) as f32;
            t.bpm = ((60.0 / beat) * 10.0).round() / 10.0;
            t.bpm = t.bpm.clamp(BPM.0, BPM.1);
        }
        t.anchor = t.position();
        t.grid += 1;
    });
    keep();
}

impl Tape {
    /// Where the tape is, in ms: by the clock, so it runs smoothly between blocks.
    fn position(&self) -> f64 {
        self.stopped.unwrap_or_else(|| {
            self.began
                .map_or(0.0, |at| at.elapsed().as_secs_f64() * 1000.0)
        })
    }

    fn hear(&mut self, samples: &[i16]) {
        if self.began.is_none() || self.columns.len() >= COLUMNS {
            // a new tape; the grid keeps its phase across the join
            let period = 60_000.0 / f64::from(self.bpm);
            self.anchor = (self.anchor - self.position()).rem_euclid(period);
            self.began = Some(Instant::now());
            self.columns.clear();
            self.grid += 1;
        }
        let boost = boost();
        for &s in samples {
            if self.recent.len() == RECENT {
                self.recent.pop_front();
            }
            self.recent.push_back(s);
            // three bands by two one-pole filters: under ~200 Hz, over ~4 kHz, between
            let x = f32::from(s) / 32768.0 * boost;
            self.low += 0.026 * (x - self.low);
            self.high += 0.41 * (x - self.high);
            let high = x - self.high;
            let mid = self.high - self.low;
            for (peak, v) in self.peak.iter_mut().zip([self.low, mid, high]) {
                *peak = peak.max(v.abs());
            }
            self.filled += 1;
            if self.filled == COLUMN {
                // a room is quiet next to a line: lift it, and keep the bands apart
                let lift = |v: f32, by: f32| ((v * by).sqrt().min(1.0) * 255.0) as u8;
                self.columns.push([
                    lift(self.peak[0], 6.0),
                    lift(self.peak[1], 8.0),
                    lift(self.peak[2], 12.0),
                ]);
                self.peak = [0.0; 3];
                self.filled = 0;
            }
        }
    }
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_deadguild_deadsh0w_Mic_awaitWanted(
    _env: *mut c_void,
    _class: *mut c_void,
) -> bool {
    let mut wanted = WANTED
        .1
        .wait_while(WANTED.0.lock().unwrap(), |w| !w.1)
        .unwrap();
    wanted.1 = false;
    wanted.0
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_deadguild_deadsh0w_Mic_state(
    _env: *mut c_void,
    _class: *mut c_void,
    state: c_int,
) {
    tape(|t| {
        t.status = match (state, t.status) {
            (_, Status::Off) => Status::Off,
            (1, _) => Status::On,
            (-1, _) => Status::Blocked,
            _ => Status::Asked,
        }
    });
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_deadguild_deadsh0w_Mic_pcm(
    env: *mut jni_sys::JNIEnv,
    _class: *mut c_void,
    block: jni_sys::jobject,
    bytes: c_int,
) {
    // ! `block` is the direct buffer Mic.java allocated and filled: `bytes` of it are samples.
    let Some(address) = (unsafe { (**env).GetDirectBufferAddress }) else {
        return;
    };
    let at = unsafe { address(env, block) } as *const i16;
    if at.is_null() || bytes <= 0 {
        return;
    }
    let samples = unsafe { std::slice::from_raw_parts(at, bytes as usize / 2) };
    tape(|t| t.hear(samples));
}
