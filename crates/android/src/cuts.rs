//! The cuts: deadsh0w's own vizzes (`rend3r`: loom, sand, wave, turing, bz…)
//! drawn on a worker thread and laid over MilkDrop. A cut follows the on-air
//! track itself: its reading is built from what `prodjlink` read off the deck
//! (the waveform as energy bands, the beat grid, the cues), and its clock is
//! the deck's position.

use rend3r::model::{BeatGrid, Energy, HotCue, Moment, MomentKind, Patch, Reading};
use rend3r::{Draw, DrawCtx, Frame, Loom, Size};
use render::LayerSlot;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const SIZE: Size = Size::new(640, 360);
const FRAME: Duration = Duration::from_millis(33);
const IDLE: Duration = Duration::from_millis(100);
/// Cuts that need media of their own, which the droid does not carry.
const SKIP: [&str; 1] = ["clip"];

/// What the worker should be drawing, set from the render loop each frame.
#[derive(Clone, Default)]
struct Want {
    name: String,
    opacity: f32,
    /// The on-air track and where its deck is, when there is one.
    track: Option<Arc<prodjlink::Track>>,
    position: f32,
    playing: bool,
    tempo: f32,
    at: Option<Instant>,
}

pub struct Cuts {
    pub slot: Arc<LayerSlot>,
    want: Arc<Mutex<Want>>,
}

/// Every cut the droid can draw, by name.
pub fn names() -> Vec<String> {
    rend3r::catalog()
        .into_iter()
        .map(|v| v.name)
        .filter(|n| !SKIP.contains(&n.as_str()))
        .collect()
}

/// A small still of every cut, drawn off the render loop: each arrives when
/// it is ready (the liquid ones take a moment to grow).
pub fn previews() -> std::sync::mpsc::Receiver<(String, Frame)> {
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = std::thread::Builder::new()
        .name("cut-previews".into())
        .spawn(move || {
            let n = 20 * 90;
            let mut reading = reading(None);
            // a stand-in track: a beat at 120, a drop every 16 s
            reading.beat_grid.beats = (0..180).map(|i| i as f32 * 0.5).collect();
            reading.moments = (0..4)
                .map(|i| Moment {
                    kind: MomentKind::Drop,
                    time: 8.0 + 16.0 * i as f32,
                })
                .collect();
            reading.energy = Energy {
                hz: 20.0,
                low: vec![0.7; n],
                mid: vec![0.5; n],
                high: vec![0.4; n],
                full: vec![0.7; n],
            };
            for name in names() {
                let seed = name.bytes().fold(0x811c_9dc5_u32, |h, b| {
                    (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
                });
                let patch = rend3r::find(&name)
                    .and_then(|v| v.patches.into_iter().next())
                    .unwrap_or(Patch {
                        name: "live".into(),
                        values: Default::default(),
                    });
                let ctx = DrawCtx {
                    size: Size::new(160, 90),
                    seed,
                    follow: 0.7,
                    reading: &reading,
                    patch: &patch,
                };
                let frame = viz(&name, seed).draw(54.0, &ctx);
                if tx.send((name, frame)).is_err() {
                    return;
                }
            }
        });
    rx
}

/// The cartridge: a deck's track as the reading every viz draws from.
fn reading(track: Option<&prodjlink::Track>) -> Reading {
    let Some(t) = track else {
        return Reading {
            energy: Energy {
                hz: 20.0,
                low: vec![],
                mid: vec![],
                high: vec![],
                full: vec![],
            },
            moments: vec![],
            hot_cues: vec![],
            beat_grid: BeatGrid {
                bpm: 120.0,
                beats: vec![],
            },
        };
    };
    let (columns, hz) = if t.detail.is_empty() || t.detail_rate == 0 {
        let n = (t.waveform.len() / 3).max(1) as f32;
        (&t.waveform, n / t.duration.max(1) as f32)
    } else {
        (&t.detail, t.detail_rate as f32)
    };
    let band = |i: usize| {
        columns
            .as_chunks::<3>()
            .0
            .iter()
            .map(|c| f32::from(c[i]) / 127.0)
            .collect::<Vec<_>>()
    };
    let full = columns
        .as_chunks::<3>()
        .0
        .iter()
        .map(|c| f32::from(c[0].max(c[1]).max(c[2])) / 127.0)
        .collect();
    Reading {
        energy: Energy {
            hz,
            low: band(0),
            mid: band(1),
            high: band(2),
            full,
        },
        // ! The DJ's cues mark the track's big moments: the vizzes treat each as a drop.
        moments: t
            .cues
            .iter()
            .map(|c| Moment {
                kind: MomentKind::Drop,
                time: c.time as f32 / 1000.0,
            })
            .collect(),
        hot_cues: t
            .cues
            .iter()
            .map(|c| HotCue {
                label: if c.hot.is_empty() {
                    c.name.clone()
                } else {
                    c.hot.clone()
                },
                time: c.time as f32 / 1000.0,
            })
            .collect(),
        beat_grid: BeatGrid {
            bpm: t.bpm as f32,
            beats: t.grid.iter().map(|ms| *ms as f32 / 1000.0).collect(),
        },
    }
}

fn sample(band: &[f32], hz: f32, t: f32) -> f32 {
    band.get((t.max(0.0) * hz) as usize).copied().unwrap_or(0.0)
}

/// How much of MilkDrop a cut's brightest pixel hides. Low, so a cut adds
/// its light to V1Z and never covers it: a preset change always shows.
const COVER: f32 = 0.3;

/// A viz frame as a premultiplied layer: what is bright adds its light, what
/// is dark lets MilkDrop through untouched.
fn layer(frame: &Frame, opacity: f32, out: &mut Vec<u8>) {
    out.clear();
    out.reserve(frame.pixels.len());
    for px in frame.pixels.as_chunks::<4>().0 {
        let top = f32::from(px[0].max(px[1]).max(px[2])) / 255.0;
        let a = ((top - 0.06) * 1.8).clamp(0.0, 1.0) * opacity;
        let light = |c: u8| (f32::from(c) * a) as u8;
        out.extend_from_slice(&[
            light(px[0]),
            light(px[1]),
            light(px[2]),
            (a * COVER * 255.0) as u8,
        ]);
    }
}

struct Drawing {
    name: String,
    track: usize,
    reading: Reading,
    viz: Box<dyn Draw + Send>,
    patch: Patch,
    started: Instant,
}

fn viz(name: &str, seed: u32) -> Box<dyn Draw + Send> {
    rend3r::live(name, seed).unwrap_or_else(|| Box::new(Loom))
}

impl Cuts {
    pub fn start(device: wgpu::Device, queue: wgpu::Queue) -> anyhow::Result<Self> {
        let slot = LayerSlot::new();
        let want = Arc::new(Mutex::new(Want {
            opacity: 1.0,
            tempo: 1.0,
            ..Default::default()
        }));
        let (out, wanted) = (slot.clone(), want.clone());
        std::thread::Builder::new()
            .name("cuts".into())
            .spawn(move || work(&device, &queue, &out, &wanted))?;
        Ok(Self { slot, want })
    }

    /// Put this cut on air; "" takes the cut off.
    pub fn load(&self, name: &str) {
        self.want.lock().unwrap().name = name.into();
    }

    /// Tell the worker where the on-air deck is.
    pub fn follow(
        &self,
        track: Option<&Arc<prodjlink::Track>>,
        position_ms: u32,
        playing: bool,
        tempo: f32,
        opacity: f32,
    ) {
        let mut w = self.want.lock().unwrap();
        if w.track.as_ref().map(Arc::as_ptr) != track.map(Arc::as_ptr) {
            w.track = track.cloned();
        }
        let position = position_ms as f32 / 1000.0;
        if position != w.position || playing != w.playing {
            (w.position, w.at) = (position, Some(Instant::now()));
        }
        (w.playing, w.tempo, w.opacity) = (playing, tempo, opacity);
    }
}

fn work(device: &wgpu::Device, queue: &wgpu::Queue, slot: &LayerSlot, want: &Mutex<Want>) {
    let mut drawing: Option<Drawing> = None;
    let mut pixels = vec![];
    let extent = wgpu::Extent3d {
        width: SIZE.width,
        height: SIZE.height,
        depth_or_array_layers: 1,
    };
    loop {
        let began = Instant::now();
        let w = want.lock().unwrap().clone();
        if w.name.is_empty() {
            if drawing.take().is_some() {
                slot.clear();
            }
            std::thread::sleep(IDLE);
            continue;
        }
        let track = w.track.as_ref().map_or(0, |t| Arc::as_ptr(t) as usize);
        if drawing.as_ref().is_none_or(|d| d.name != w.name) {
            let seed = w.name.bytes().fold(0x811c_9dc5_u32, |h, b| {
                (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
            });
            let patch = rend3r::find(&w.name)
                .and_then(|v| v.patches.into_iter().next())
                .unwrap_or(Patch {
                    name: "live".into(),
                    values: Default::default(),
                });
            drawing = Some(Drawing {
                name: w.name.clone(),
                track,
                reading: reading(w.track.as_deref()),
                viz: viz(&w.name, seed),
                patch,
                started: Instant::now(),
            });
        }
        let d = drawing.as_mut().unwrap();
        if d.track != track {
            (d.track, d.reading) = (track, reading(w.track.as_deref()));
        }
        // ! With a track on air the cut's clock is the deck's; without one it is the cut's own.
        let t = match (&w.track, w.at) {
            (Some(_), Some(at)) => {
                w.position
                    + if w.playing {
                        at.elapsed().as_secs_f32().min(1.0) * w.tempo
                    } else {
                        0.0
                    }
            }
            _ => d.started.elapsed().as_secs_f32(),
        };
        let follow = sample(&d.reading.energy.low, d.reading.energy.hz, t).clamp(0.0, 1.0);
        let frame = d.viz.draw(
            t,
            &DrawCtx {
                size: SIZE,
                seed: 0,
                follow,
                reading: &d.reading,
                patch: &d.patch,
            },
        );
        layer(&frame, w.opacity.clamp(0.0, 1.0), &mut pixels);
        let _ = slot.publish(
            device,
            queue,
            extent,
            wgpu::TextureFormat::Rgba8Unorm,
            |_, texture| {
                queue.write_texture(
                    texture.as_image_copy(),
                    &pixels,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(SIZE.width * 4),
                        rows_per_image: None,
                    },
                    extent,
                );
            },
        );
        std::thread::sleep(FRAME.saturating_sub(began.elapsed()));
    }
}
