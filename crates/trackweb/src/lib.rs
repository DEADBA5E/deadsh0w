//! The tracker in a browser. It is the droid's tracker, the same code: the
//! droid sends the model it draws from, this draws it and sends back what was
//! touched. Cues are the droid's to keep; the two pass them by stamp.
#![cfg(target_arch = "wasm32")]

use eframe::egui;
use eframe::wasm_bindgen::{self, prelude::*};
use std::sync::{Arc, Mutex};
use tracker::sync::{Action, CueSync};
use tracker::wire::{Heavy, Live};
use tracker::{Model, Sheet, Thumb, Tracker};

const LIVE_EVERY: f64 = 0.08;

#[derive(Default)]
struct Inbox {
    live: Option<Live>,
    heavy: Option<Heavy>,
    sheet: Option<Sheet>,
    /// The stamp the droid answered our cue post with.
    ack: Option<u64>,
    thumbs: Vec<Thumb>,
    live_out: bool,
    heavy_out: bool,
    sheet_out: bool,
    /// The tape's columns fetched for a range, with the grid version they
    /// were asked under and the index they start at.
    columns: Option<(u64, u32, Vec<[u8; 3]>)>,
    columns_out: bool,
}

struct App {
    tracker: Tracker,
    inbox: Arc<Mutex<Inbox>>,
    live: Live,
    heavy: Heavy,
    model: Model,
    asked: f64,
    /// Keeps this tracker's cues and the droid's the same.
    sync: CueSync,
    thumbs_for: usize,
    /// Scene pictures asked for, once each.
    pictures: std::collections::HashSet<String>,
    /// The tape's waveform, as this tracker holds it: how many of the heavy
    /// detail's columns are heard, and the grid version they belong to.
    tape: u32,
    tape_grid: u64,
}

fn get<T: serde::de::DeserializeOwned + Send + 'static>(
    ctx: &egui::Context,
    url: &str,
    done: impl FnOnce(Option<T>) + Send + 'static,
) {
    let ctx = ctx.clone();
    ehttp::fetch(ehttp::Request::get(url), move |res| {
        let value = res
            .ok()
            .filter(|r| r.ok)
            .and_then(|r| serde_json::from_slice(&r.bytes).ok());
        done(value);
        ctx.request_repaint();
    });
}

/// Fetch a small picture and hand it to the tracker under `name`.
fn fetch_picture(ctx: &egui::Context, to: &Arc<Mutex<Inbox>>, url: String, name: String) {
    let (to, ctx) = (to.clone(), ctx.clone());
    ehttp::fetch(ehttp::Request::get(url), move |res| {
        let Ok(res) = res else { return };
        let Ok(img) = image::load_from_memory(&res.bytes) else {
            return;
        };
        let img = img.thumbnail(160, 90).to_rgba8();
        let size = [img.width() as usize, img.height() as usize];
        to.lock().unwrap().thumbs.push(Thumb {
            name,
            size,
            rgba: Arc::new(img.into_raw()),
        });
        ctx.request_repaint();
    });
}

fn post<T: serde::Serialize>(url: &str, value: &T) {
    let Ok(body) = serde_json::to_vec(value) else {
        return;
    };
    let mut req = ehttp::Request::post(url, body);
    req.headers.insert("Content-Type", "application/json");
    ehttp::fetch(req, |_| {});
}

/// Post a sheet and hand the droid's answer — the stamp it produced — back,
/// so an edit stays pending until the droid has acknowledged it.
fn post_sheet(url: &str, value: &Sheet, to: &Arc<Mutex<Inbox>>) {
    let Ok(body) = serde_json::to_vec(value) else {
        return;
    };
    let mut req = ehttp::Request::post(url, body);
    req.headers.insert("Content-Type", "application/json");
    let to = to.clone();
    ehttp::fetch(req, move |res| {
        let stamp = res
            .ok()
            .filter(|r| r.ok)
            .and_then(|r| serde_json::from_slice::<u64>(&r.bytes).ok());
        if let Some(stamp) = stamp {
            to.lock().unwrap().ack = Some(stamp);
        }
    });
}

impl App {
    fn new() -> Self {
        Self {
            tracker: {
                let mut t = Tracker::new(None);
                t.keyboard = true;
                t
            },
            inbox: Arc::default(),
            live: Live::default(),
            heavy: Heavy::default(),
            model: Model::default(),
            asked: f64::MIN,
            sync: CueSync::new(),
            thumbs_for: 0,
            pictures: Default::default(),
            tape: 0,
            tape_grid: 0,
        }
    }

    fn take(&mut self, ctx: &egui::Context, now: f64) {
        let (live, heavy, thumbs, columns) = {
            let mut inbox = self.inbox.lock().unwrap();
            (
                inbox.live.take(),
                inbox.heavy.take(),
                std::mem::take(&mut inbox.thumbs),
                inbox.columns.take(),
            )
        };
        let mut changed = !thumbs.is_empty();
        self.model.thumbs.extend(thumbs);
        if let Some(heavy) = heavy {
            self.heavy = heavy;
            // the heavy half is the tape's base: where its waveform stood
            // when the droid wrote it out
            self.tape = self.heavy.tape;
            self.tape_grid = self.heavy.tape_grid;
            changed = true;
        }
        if let Some(live) = live {
            self.live = live;
            changed = true;
        }
        if let Some((grid, from, cols)) = columns {
            // splice them in, unless the tape moved on since they were asked
            if grid == self.tape_grid {
                let full = self.live.shape[1];
                let detail = &mut self.heavy.detail;
                if detail.len() < full {
                    detail.resize(full, [0; 3]);
                }
                let end = ((from as usize) + cols.len()).min(detail.len());
                if (from as usize) < end {
                    detail[from as usize..end].copy_from_slice(&cols[..end - from as usize]);
                }
                self.tape = self.tape.max(end as u32);
                changed = true;
            }
        }
        if changed {
            let thumbs = std::mem::take(&mut self.model.thumbs);
            self.model = self.live.model.clone();
            self.model.thumbs = thumbs;
            // the heavy half, when it is this track's (an older one is better than none for the lists)
            self.model.presets.clone_from(&self.heavy.presets);
            self.model.cuts.clone_from(&self.heavy.cuts);
            if self.heavy.track == self.model.track {
                self.model.columns.clone_from(&self.heavy.columns);
                self.model.detail.clone_from(&self.heavy.detail);
                self.model.grid.clone_from(&self.heavy.grid);
            }
        }

        let mut inbox = self.inbox.lock().unwrap();
        if !inbox.live_out && now - self.asked >= LIVE_EVERY {
            inbox.live_out = true;
            self.asked = now;
            let to = self.inbox.clone();
            get::<Live>(ctx, "/api/tracker/live", move |live| {
                let mut inbox = to.lock().unwrap();
                inbox.live_out = false;
                if live.is_some() {
                    inbox.live = live;
                }
            });
        }
        if !inbox.heavy_out && !self.live.fits(&self.heavy) {
            inbox.heavy_out = true;
            let to = self.inbox.clone();
            get::<Heavy>(ctx, "/api/tracker/heavy", move |heavy| {
                let mut inbox = to.lock().unwrap();
                inbox.heavy_out = false;
                if heavy.is_some() {
                    inbox.heavy = heavy;
                }
            });
        }
        if !inbox.columns_out
            && self.live.model.live
            && self.live.model.tape_grid == self.tape_grid
            && self.live.model.tape > self.tape
        {
            inbox.columns_out = true;
            let grid = self.tape_grid;
            let from = self.tape;
            let to = self.live.model.tape;
            let url = format!("/api/tracker/columns?from={from}&to={to}");
            let inbox = self.inbox.clone();
            get::<Vec<[u8; 3]>>(ctx, &url, move |cols| {
                let mut inbox = inbox.lock().unwrap();
                inbox.columns_out = false;
                if let Some(cols) = cols {
                    inbox.columns = Some((grid, from, cols));
                }
            });
        }
        drop(inbox);

        // a picture for each cut, asked for once the cuts are known
        if self.thumbs_for != self.heavy.cuts.len() {
            self.thumbs_for = self.heavy.cuts.len();
            for name in self.heavy.cuts.clone() {
                fetch_picture(ctx, &self.inbox, format!("/cuts/thumbs/{name}.jpg"), name);
            }
        }
    }

    fn fetch_scenes(&mut self, ctx: &egui::Context, names: Vec<String>) {
        for name in names {
            if !self.pictures.insert(name.clone()) {
                continue;
            }
            let path: String = name
                .bytes()
                .map(|b| match b {
                    b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                        (b as char).to_string()
                    }
                    b => format!("%{b:02X}"),
                })
                .collect();
            fetch_picture(ctx, &self.inbox, format!("/tracker/scene/{path}.jpg"), name);
        }
    }

    /// Keep this tracker's cues and the droid's the same: an edit here goes
    /// to the droid, a change there comes here.
    fn sync_cues(&mut self, ctx: &egui::Context, now: f64) {
        let (theirs, ack) = {
            let mut inbox = self.inbox.lock().unwrap();
            (inbox.sheet.take(), inbox.ack.take())
        };

        let actions = self.sync.step(
            &mut self.tracker,
            now,
            self.live.stamp,
            &self.live.model.track,
            theirs,
            ack,
        );

        let mut fetch = false;
        for action in actions {
            match action {
                Action::Fetch => fetch = true,
                Action::Post(sheet) => post_sheet("/api/tracker/cues", &sheet, &self.inbox),
            }
        }
        if fetch {
            let mut inbox = self.inbox.lock().unwrap();
            if !inbox.sheet_out {
                inbox.sheet_out = true;
                let to = self.inbox.clone();
                get::<Sheet>(ctx, "/api/tracker/cues", move |sheet| {
                    let mut inbox = to.lock().unwrap();
                    inbox.sheet_out = false;
                    inbox.sheet = sheet;
                });
            }
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        self.take(&ctx, now);
        for intent in self.tracker.ui(&ctx, &self.model, None, now) {
            match intent {
                // pictures are fetched here: the droid serves each beside its preset
                tracker::Intent::Thumbs(names) => self.fetch_scenes(&ctx, names),
                intent => post("/api/tracker/intent", &intent),
            }
        }
        self.sync_cues(&ctx, now);
        place_preview(self.tracker.preview_rect());
        ctx.request_repaint();
    }
}

/// The page's video of the output goes where the tracker drew its preview.
fn place_preview(at: Option<egui::Rect>) {
    let Some(video) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id("preview"))
        .and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok())
    else {
        return;
    };
    let style = video.style();
    let css = match at {
        Some(r) => format!(
            "display:block;left:{}px;top:{}px;width:{}px;height:{}px",
            r.left(),
            r.top(),
            r.width(),
            r.height()
        ),
        None => "display:none".into(),
    };
    if style.css_text() != css {
        style.set_css_text(&css);
    }
}

#[wasm_bindgen(start)]
pub async fn start() -> Result<(), JsValue> {
    let canvas = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id("tracker"))
        .ok_or("no canvas")?
        .dyn_into::<web_sys::HtmlCanvasElement>()?;
    eframe::WebRunner::new()
        .start(
            canvas,
            eframe::WebOptions::default(),
            Box::new(|_cc| Ok(Box::new(App::new()))),
        )
        .await
}

/// The headless-browser check drives this: prove, in a real browser against a
/// fake droid that drops the first POST, that a cue edit is retried until the
/// droid acknowledges it. `scripts/check-trackweb-sync.mjs` builds the wasm,
/// serves a fake droid and calls [`sync_check_start`], then reads
/// [`sync_check_result`]. Not part of the tracker's UI.
mod sync_check {
    use super::*;
    use std::sync::OnceLock;

    static RESULT: OnceLock<Mutex<Option<String>>> = OnceLock::new();
    pub(super) fn slot() -> &'static Mutex<Option<String>> {
        RESULT.get_or_init(|| Mutex::new(None))
    }

    /// The sheet the check posts: one cue the droid should end up holding.
    fn sheet() -> Sheet {
        Sheet {
            track: "check".into(),
            cues: vec![tracker::Cue {
                id: 1,
                beat: 5,
                action: tracker::CueAction::PresetNext,
                cut: None,
            }],
            delay_ms: 0,
        }
    }

    pub(super) fn post(attempt: u32) {
        let body = serde_json::to_vec(&sheet()).unwrap();
        let mut req = ehttp::Request::post("/api/tracker/cues", body);
        req.headers.insert("Content-Type", "application/json");
        ehttp::fetch(req, move |res| {
            let ack = res
                .ok()
                .filter(|r| r.ok)
                .and_then(|r| serde_json::from_slice::<u64>(&r.bytes).ok());
            match ack {
                Some(stamp) => {
                    *slot().lock().unwrap() = Some(format!("ack {stamp} after {attempt} post(s)"));
                }
                None if attempt < 4 => retry(attempt + 1),
                None => {
                    *slot().lock().unwrap() = Some(format!("no ack after {attempt} posts"));
                }
            }
        });
    }

    fn retry(attempt: u32) {
        let again = Closure::wrap(Box::new(move || post(attempt)) as Box<dyn FnMut()>);
        let _ = web_sys::window().and_then(|w| {
            w.set_timeout_with_callback_and_timeout_and_arguments_0(
                again.as_ref().unchecked_ref(),
                150,
            )
            .ok()
        });
        again.forget();
    }
}

/// Start the headless-browser check's scenario (see [`sync_check_result`]).
#[wasm_bindgen]
pub fn sync_check_start() {
    *sync_check::slot().lock().unwrap() = None;
    sync_check::post(1);
}

/// The check's result once it has run: `Some("ack <stamp> after N post(s)")`.
#[wasm_bindgen]
pub fn sync_check_result() -> Option<String> {
    sync_check::slot().lock().unwrap().clone()
}
