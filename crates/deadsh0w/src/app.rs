//! The window: deadsh0w as a native app (winit + wgpu + egui, via eframe).
//!
//! The app opens on the show screen (auto-pilot on air, [`crate::show_screen`])
//! and switches to the sources screen — browse a cdb library (playlists →
//! tracks), a rekordbox USB export, the deck, or the input — and the cut
//! editor, which draws the renderer live into the window ([`rend3r::draw`]
//! over the active reading + timeline) while egui draws the cut + render
//! controls, and renders the cut offline to an mp4 at 1:1 / 4:5 / 9:16 through
//! [`rend3r::render_mp4`].
//!
//! The app state and the cut/render logic are plain functions and fields, so
//! the whole editor is testable without a window; only [`run`] opens one.

use std::path::{Path, PathBuf};

use eframe::egui;
use rend3r::{
    catalog, draw, render_mp4, Follow, FollowKind, Frame, Look, Patch, Reading, RenderSpec,
    Section, Shape, Size, Span, Timeline, Transition, TransitionKind, Viz,
};

use crate::deck::DeckState;
use crate::readings::ReadingListing;
use crate::show_screen::ShowScreen;
use crate::sources::{CdbLibrary, DeckSource, SourceTab, SourceTrack, Sources, UsbLibrary};
use crate::theme;

/// The app's three screens: show (the default face), sources, and cut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Show,
    Sources,
    Cut,
}

impl Screen {
    /// The mark's section word.
    fn word(self) -> &'static str {
        match self {
            Screen::Show => "SHOW",
            Screen::Sources => "SOURCES",
            Screen::Cut => "CUT",
        }
    }
}

/// The viz choices the editor offers: the v0 core set, in catalog order.
fn viz_choices() -> Vec<Viz> {
    catalog()
}

/// The viz contract for `name`, or the first viz in the catalog.
fn viz(name: &str) -> Viz {
    viz_choices()
        .into_iter()
        .find(|v| v.name == name)
        .unwrap_or_else(|| viz_choices()[0].clone())
}

/// The patch names a viz offers, or an empty name when it has none.
fn patches_for(viz_name: &str) -> Vec<String> {
    let v = viz(viz_name);
    if v.patches.is_empty() {
        return vec![String::new()];
    }
    v.patches.iter().map(|p| p.name.clone()).collect()
}

/// One editable timeline section: a viz, a patch, what it follows, and its span.
#[derive(Debug, Clone, PartialEq)]
pub struct EditableSection {
    pub viz: String,
    pub patch: String,
    pub follow: FollowKind,
    pub start: f32,
    pub end: f32,
}

impl EditableSection {
    /// A section over `start..end` showing `viz` with `patch`, following
    /// `follow`.
    pub fn new(viz: &str, patch: &str, follow: FollowKind, start: f32, end: f32) -> Self {
        EditableSection {
            viz: viz.to_string(),
            patch: patch.to_string(),
            follow,
            start,
            end,
        }
    }
}

/// The default cut: the three core vizzes in a 24-second timeline, following
/// the moments — the same shape the CLI fixture uses.
fn default_sections() -> Vec<EditableSection> {
    vec![
        EditableSection::new("loom", "the look", FollowKind::Moments, 0.0, 8.0),
        EditableSection::new("sand", "drift", FollowKind::Moments, 8.0, 16.0),
        EditableSection::new("wave", "gate", FollowKind::Moments, 16.0, 24.0),
    ]
}

/// The editor: a reading, a timeline of sections, and the export settings.
pub struct DeadshowApp {
    screen: Screen,
    show_screen: ShowScreen,
    sources: Sources,
    src_tab: SourceTab,
    src_playlist: usize,
    cdb_browse: PathBuf,
    cdb_error: Option<String>,
    usb_browse: PathBuf,
    usb_error: Option<String>,
    readings: Vec<ReadingListing>,
    reading_index: usize,
    sections: Vec<EditableSection>,
    selected: usize,
    shape: Shape,
    fps: u32,
    start: f32,
    end: f32,
    t: f32,
    message: Option<String>,
    texture: Option<egui::TextureHandle>,
    render_rx: Option<std::sync::mpsc::Receiver<Result<String, String>>>,
}

impl Default for DeadshowApp {
    fn default() -> Self {
        let sections = default_sections();
        let (start, end) = sections_span(&sections);
        DeadshowApp {
            screen: Screen::Show,
            show_screen: ShowScreen::new(),
            sources: Sources::empty(),
            src_tab: SourceTab::Cdb,
            src_playlist: 0,
            cdb_browse: home_dir(),
            cdb_error: None,
            usb_browse: home_dir(),
            usb_error: None,
            readings: Vec::new(),
            reading_index: 0,
            sections,
            selected: 0,
            shape: Shape::Portrait9x16,
            fps: 30,
            start,
            end,
            t: 0.0,
            message: None,
            texture: None,
            render_rx: None,
        }
    }
}

impl DeadshowApp {
    /// The active reading, `None` until a track is picked in sources.
    pub fn reading(&self) -> Option<&Reading> {
        self.readings.get(self.reading_index).map(|r| &r.reading)
    }

    /// Open a track into the cut editor (selecting it when it is already
    /// open) and switch to the cut screen.
    pub fn open_track(&mut self, listing: ReadingListing) {
        if let Some(i) = self.readings.iter().position(|r| r.id == listing.id) {
            self.reading_index = i;
        } else {
            self.readings.push(listing);
            self.reading_index = self.readings.len() - 1;
        }
        self.screen = Screen::Cut;
    }

    /// The timeline built from the editor's sections, each as a `Look`.
    pub fn timeline(&self) -> Timeline {
        Timeline {
            sections: self
                .sections
                .iter()
                .map(|s| Section {
                    span: Span::new(s.start, s.end),
                    look: Look {
                        viz: s.viz.clone(),
                        patch: Patch {
                            name: s.patch.clone(),
                            values: std::collections::BTreeMap::new(),
                        },
                        follow: Follow {
                            by: s.follow,
                            amount: 1.0,
                        },
                    },
                    transition: Transition {
                        kind: TransitionKind::Cut,
                        duration: 0.0,
                    },
                })
                .collect(),
        }
    }

    /// The export spec, from the editor's shape/fps/range.
    pub fn spec(&self) -> RenderSpec {
        RenderSpec {
            shape: self.shape,
            fps: self.fps,
            start: self.start,
            end: self.end,
        }
    }

    /// Draw the live frame at the current playback time; a near-black frame
    /// before a reading is loaded.
    pub fn draw_frame(&self) -> Frame {
        match self.reading() {
            Some(reading) => draw(self.t, reading, &self.timeline(), self.preview_size()),
            None => {
                let mut frame = Frame::new(self.preview_size());
                frame.fill([0x0B, 0x0B, 0x0B, 0xFF]);
                frame
            }
        }
    }

    /// The preview's pixel size: the export shape at a third, so the live
    /// window draws the same aspect cheaply.
    pub fn preview_size(&self) -> Size {
        let s = self.shape.size();
        Size::new(s.width / 3, s.height / 3)
    }

    /// Render the cut to mp4 bytes (the offline export path); empty until a
    /// reading is loaded.
    pub fn render_mp4_bytes(&self) -> Vec<u8> {
        match self.reading() {
            Some(reading) => render_mp4(reading, &self.timeline(), &self.spec()),
            None => Vec::new(),
        }
    }

    /// Render the cut and write it to `path`; returns a summary line.
    pub fn render_to(&self, path: &Path) -> Result<String, String> {
        if self.reading().is_none() {
            return Err("no reading loaded — pick a track in sources".to_string());
        }
        let mp4 = self.render_mp4_bytes();
        std::fs::write(path, &mp4).map_err(|e| e.to_string())?;
        Ok(format!("{} bytes → {}", mp4.len(), path.display()))
    }

    /// The default output path for the render button.
    pub fn output_path(&self) -> PathBuf {
        let name = match self.readings.get(self.reading_index) {
            Some(reading) => format!(
                "deadshow-{}-{}-{}fps.mp4",
                reading.id,
                self.shape.name(),
                self.fps
            ),
            None => format!("deadshow-{}-{}fps.mp4", self.shape.name(), self.fps),
        };
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(name)
    }

    /// Add a section after the selected one.
    pub fn add_section(&mut self) {
        let (start, end) = sections_span(&self.sections);
        let section = EditableSection::new("loom", "the look", FollowKind::Moments, start, end);
        let at = (self.selected + 1).min(self.sections.len());
        self.sections.insert(at, section);
        self.selected = at;
    }

    /// Remove the selected section (keeping at least one).
    pub fn remove_selected(&mut self) {
        if self.sections.len() > 1 {
            self.sections.remove(self.selected);
            self.selected = self.selected.min(self.sections.len() - 1);
        }
    }

    /// Queue an offline render on a background thread so the window stays live.
    fn queue_render(&mut self) {
        if self.render_rx.is_some() {
            return; // a render is already running
        }
        let Some(reading) = self.reading().cloned() else {
            return;
        };
        let timeline = self.timeline();
        let spec = self.spec();
        let path = self.output_path();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mp4 = render_mp4(&reading, &timeline, &spec);
            let result = std::fs::write(&path, &mp4)
                .map(|()| format!("{} bytes → {}", mp4.len(), path.display()))
                .map_err(|e| format!("render failed: {e}"));
            let _ = tx.send(result);
        });
        self.render_rx = Some(rx);
        self.message = Some("rendering…".to_string());
    }

    /// Collect a finished render's summary into the message line.
    fn poll_render(&mut self) {
        let Some(rx) = &self.render_rx else {
            return;
        };
        if let Ok(result) = rx.try_recv() {
            self.message = Some(match result {
                Ok(summary) => summary,
                Err(e) => e,
            });
            self.render_rx = None;
        }
    }

    fn switcher_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            mark(ui, self.screen.word());
            ui.separator();
            ui.selectable_value(&mut self.screen, Screen::Show, "show");
            ui.selectable_value(&mut self.screen, Screen::Sources, "sources");
            ui.selectable_value(&mut self.screen, Screen::Cut, "cut");
        });
    }

    fn sources_screen(&mut self, ui: &mut egui::Ui) {
        let mut tab = self.src_tab;
        ui.horizontal(|ui| {
            for t in SourceTab::ALL {
                if ui.selectable_label(tab == t, t.name()).clicked() {
                    tab = t;
                }
            }
        });
        self.src_tab = tab;
        ui.separator();

        let mut picked = None;
        let mut playlist = self.src_playlist;
        match self.src_tab {
            SourceTab::Cdb => {
                picked = cdb_tab(
                    ui,
                    &mut self.sources,
                    &mut self.cdb_browse,
                    &mut self.cdb_error,
                    &mut playlist,
                )
            }
            SourceTab::Usb => {
                picked = usb_tab(
                    ui,
                    &mut self.sources,
                    &mut self.usb_browse,
                    &mut self.usb_error,
                )
            }
            SourceTab::Deck => deck_tab(ui, &self.sources.deck),
            SourceTab::Input => input_tab(ui),
        }
        self.src_playlist = playlist;
        if let Some(listing) = picked {
            self.open_track(listing);
        }
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            mark(ui, "CUT");
            ui.separator();

            ui.label("reading");
            if self.readings.is_empty() {
                ui.colored_label(theme::DIM, "none — pick a track in sources");
            } else {
                let selected_name = self.readings[self.reading_index].name.clone();
                egui::ComboBox::from_id_salt("reading")
                    .selected_text(selected_name)
                    .show_ui(ui, |ui| {
                        for (i, r) in self.readings.iter().enumerate() {
                            ui.selectable_value(&mut self.reading_index, i, &r.name);
                        }
                    });
            }
            if ui.button("sources").clicked() {
                self.screen = Screen::Sources;
            }

            ui.separator();

            ui.label("shape");
            ui.radio_value(&mut self.shape, Shape::Square, "1:1");
            ui.radio_value(&mut self.shape, Shape::Portrait4x5, "4:5");
            ui.radio_value(&mut self.shape, Shape::Portrait9x16, "9:16");

            ui.separator();

            ui.label("fps");
            for rate in [24_u32, 25, 30, 50, 60] {
                ui.radio_value(&mut self.fps, rate, rate.to_string());
            }

            ui.separator();

            ui.label("range");
            ui.add(egui::DragValue::new(&mut self.start).speed(0.1).suffix("s"));
            ui.label("–");
            ui.add(egui::DragValue::new(&mut self.end).speed(0.1).suffix("s"));

            ui.separator();

            let enabled =
                self.end > self.start && self.render_rx.is_none() && self.reading().is_some();
            let render_btn =
                egui::Button::new(egui::RichText::new("render → mp4").color(theme::BLACK))
                    .fill(theme::ACCENT);
            if ui.add_enabled(enabled, render_btn).clicked() {
                self.queue_render();
            }
        });
    }

    fn timeline_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("timeline");
            if ui.button("+ section").clicked() {
                self.add_section();
            }
            if ui.button("− section").clicked() {
                self.remove_selected();
            }
        });

        let mut selected = self.selected;
        egui::ScrollArea::horizontal().show(ui, |ui| {
            for (i, section) in self.sections.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    if ui
                        .selectable_label(selected == i, format!("{i:02}"))
                        .clicked()
                    {
                        selected = i;
                    }

                    let patches = patches_for(&section.viz);
                    egui::ComboBox::from_id_salt(("viz", i))
                        .selected_text(section.viz.clone())
                        .show_ui(ui, |ui| {
                            for v in viz_choices() {
                                ui.selectable_value(&mut section.viz, v.name.clone(), v.name);
                            }
                        });

                    egui::ComboBox::from_id_salt(("patch", i))
                        .selected_text(section.patch.clone())
                        .show_ui(ui, |ui| {
                            for p in &patches {
                                ui.selectable_value(&mut section.patch, p.clone(), p);
                            }
                        });

                    egui::ComboBox::from_id_salt(("follow", i))
                        .selected_text(follow_name(section.follow))
                        .show_ui(ui, |ui| {
                            let kinds = viz(&section.viz).follow;
                            if kinds.is_empty() {
                                // A media viz follows nothing.
                                ui.add_enabled(false, egui::Label::new("media"));
                            }
                            for k in kinds {
                                ui.selectable_value(&mut section.follow, k, follow_name(k));
                            }
                        });

                    ui.add(
                        egui::DragValue::new(&mut section.start)
                            .speed(0.1)
                            .suffix("s"),
                    );
                    ui.label("–");
                    ui.add(
                        egui::DragValue::new(&mut section.end)
                            .speed(0.1)
                            .suffix("s"),
                    );
                });
            }
        });
        self.selected = selected;
    }

    fn status_line(&self, ui: &mut egui::Ui) {
        if let Some(message) = &self.message {
            ui.label(message);
        }
    }
}

/// The cdb tab: playlists on the left, the selected playlist's tracks on the
/// right. Clicking a track returns the listing to open in the cut editor.
/// The directory the cdb picker starts in: HOME, else the root.
fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

/// What the in-app picker picks: a `.cdb` file or a directory.
#[derive(Clone, Copy, PartialEq)]
enum Pick {
    Cdb,
    Folder,
}

/// The in-app picker: navigate a directory tree and choose a `.cdb` file (Cdb)
/// or the current directory (Folder). A small browser rather than a native
/// dialog, so the offline vendored build stays intact — works on mac and linux.
fn browser(ui: &mut egui::Ui, dir: &mut PathBuf, pick: Pick) -> Option<PathBuf> {
    let mut picked = None;

    let title = match pick {
        Pick::Cdb => "BROWSE FOR A .cdb LIBRARY",
        Pick::Folder => "BROWSE FOR A REKORDBOX EXPORT (the PIONEER folder)",
    };
    ui.label(egui::RichText::new(title).size(10.0).color(theme::DIM2));
    ui.monospace(dir.display().to_string());
    ui.horizontal(|ui| {
        if ui.small_button("home").clicked() {
            *dir = home_dir();
        }
        if ui.small_button("up").clicked() {
            if let Some(parent) = dir.parent() {
                *dir = parent.to_path_buf();
            }
        }
        if pick == Pick::Folder && ui.small_button("use this folder").clicked() {
            picked = Some(dir.clone());
        }
    });
    ui.separator();

    egui::ScrollArea::vertical()
        .max_height(300.0)
        .show(ui, |ui| {
            let entries = match std::fs::read_dir(&*dir) {
                Ok(rd) => rd.filter_map(Result::ok).collect::<Vec<_>>(),
                Err(e) => {
                    ui.colored_label(theme::DIM, format!("could not read {dir:?}: {e}"));
                    return;
                }
            };

            let mut rows: Vec<_> = entries
                .iter()
                .map(|e| {
                    (
                        e.path().is_dir(),
                        e.path(),
                        e.file_name().to_string_lossy().to_string(),
                    )
                })
                .collect();
            rows.sort_by(|a, b| {
                b.0.cmp(&a.0)
                    .then_with(|| a.2.to_lowercase().cmp(&b.2.to_lowercase()))
            });

            for (is_dir, path, name) in rows {
                if is_dir {
                    if ui.selectable_label(false, format!("{name}/")).clicked() {
                        *dir = path;
                    }
                } else if pick == Pick::Cdb
                    && path.extension().and_then(|e| e.to_str()) == Some("cdb")
                    && ui.selectable_label(false, name).clicked()
                {
                    picked = Some(path);
                }
            }
        });
    picked
}

fn cdb_tab(
    ui: &mut egui::Ui,
    sources: &mut Sources,
    browse: &mut PathBuf,
    error: &mut Option<String>,
    playlist_index: &mut usize,
) -> Option<ReadingListing> {
    // The open-library header: its path, and a way to switch.
    let mut switch = false;
    if let Some(lib) = &sources.cdb {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("LIBRARY").size(10.0).color(theme::DIM2));
            ui.monospace(lib.path.display().to_string());
            switch = ui.small_button("switch…").clicked();
        });
    }
    if switch {
        sources.cdb = None;
    }

    // No library open: the in-app picker.
    if sources.cdb.is_none() {
        if let Some(path) = browser(ui, browse, Pick::Cdb) {
            match CdbLibrary::open(path) {
                Ok(lib) => {
                    *error = None;
                    sources.cdb = Some(lib);
                }
                Err(e) => *error = Some(e.to_string()),
            }
        }
        if let Some(err) = error {
            ui.colored_label(theme::RED, format!("could not open library: {err}"));
        }
        return None;
    }

    let lib = sources.cdb.as_ref().expect("just checked");
    if lib.playlists.is_empty() {
        ui.colored_label(theme::DIM, "this library has no playlists");
        return None;
    }
    *playlist_index = (*playlist_index).min(lib.playlists.len() - 1);

    let mut picked = None;
    ui.columns(2, |cols| {
        egui::ScrollArea::vertical().show(&mut cols[0], |ui| {
            ui.label(
                egui::RichText::new("PLAYLISTS")
                    .size(10.0)
                    .color(theme::DIM2),
            );
            for (i, playlist) in lib.playlists.iter().enumerate() {
                if ui
                    .selectable_label(*playlist_index == i, &playlist.name)
                    .clicked()
                {
                    *playlist_index = i;
                }
            }
        });

        egui::ScrollArea::vertical().show(&mut cols[1], |ui| {
            let playlist = &lib.playlists[*playlist_index];
            match lib.tracks(&playlist.uuid) {
                Ok(tracks) => {
                    for track in &tracks {
                        if track_row(ui, track).clicked() {
                            picked = lib.reading(&track.id).ok().flatten().map(|reading| {
                                ReadingListing {
                                    id: track.id.clone(),
                                    name: track.title.clone(),
                                    bpm: track.bpm,
                                    reading,
                                }
                            });
                        }
                    }
                    if tracks.is_empty() {
                        ui.colored_label(theme::DIM, "this playlist is empty");
                    }
                }
                Err(e) => {
                    ui.colored_label(theme::RED, format!("could not read playlist: {e}"));
                }
            }
        });
    });
    picked
}

/// The USB tab: the export's tracks, in `rekordbox.xml` order.
fn usb_tab(
    ui: &mut egui::Ui,
    sources: &mut Sources,
    browse: &mut PathBuf,
    error: &mut Option<String>,
) -> Option<ReadingListing> {
    // The open-stick header: its root, and a way to switch.
    let mut switch = false;
    if let Some(lib) = &sources.usb {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("STICK · PIONEER")
                    .size(10.0)
                    .color(theme::DIM2),
            );
            ui.monospace(lib.root.display().to_string());
            switch = ui.small_button("switch…").clicked();
        });
    }
    if switch {
        sources.usb = None;
    }

    if sources.usb.is_none() {
        if let Some(path) = browser(ui, browse, Pick::Folder) {
            match UsbLibrary::open(&path) {
                Ok(lib) => {
                    *error = None;
                    sources.usb = Some(lib);
                }
                Err(e) => *error = Some(e.to_string()),
            }
        }
        if let Some(err) = error {
            ui.colored_label(theme::RED, format!("could not open export: {err}"));
        }
        return None;
    }

    let lib = sources.usb.as_ref().expect("just checked");
    let mut picked = None;
    let tracks = lib.tracks();
    egui::ScrollArea::vertical().show(ui, |ui| {
        for (i, track) in tracks.iter().enumerate() {
            if track_row(ui, track).clicked() {
                if let Some(reading) = lib.reading(i) {
                    picked = Some(ReadingListing {
                        id: track.id.clone(),
                        name: track.title.clone(),
                        bpm: track.bpm,
                        reading,
                    });
                }
            }
        }
    });
    picked
}

/// One track row in the library browser: title, artist · length, tempo · key,
/// and the mockup's "open in cut →".
fn track_row(ui: &mut egui::Ui, track: &SourceTrack) -> egui::Response {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(&track.title).color(theme::FG).strong());
        ui.label(
            egui::RichText::new(format!("{} · {}", track.artist, track.duration_label()))
                .color(theme::DIM),
        );
        ui.label(
            egui::RichText::new(format!("{:.0} · {}", track.bpm, track.key))
                .monospace()
                .color(theme::DIM),
        );
        ui.colored_label(theme::ACCENT, "open in cut →");
    })
    .response
}

/// The ProDJLink tab: the decks, read off the wire. The live listener is not
/// wired in yet, so every deck reads empty until one feeds it packets.
fn deck_tab(ui: &mut egui::Ui, deck: &DeckSource) {
    ui.colored_label(
        theme::DIM2,
        "ProDJLink · the players, read live off the wire",
    );
    ui.add_space(8.0);
    let state = deck.state();
    deck_row(ui, 1, Some(&state));
    for number in 2..=4u8 {
        deck_row(ui, number, None);
    }
    ui.add_space(8.0);
    ui.colored_label(
        theme::DIM2,
        "listening on 50000/50001/50002 — feed it a deck on the wire",
    );
}

/// One deck row: its number (red when a track is loaded), title, and position.
fn deck_row(ui: &mut egui::Ui, number: u8, state: Option<&DeckState>) {
    ui.horizontal(|ui| {
        let live = state.is_some_and(|s| s.track_id.is_some());
        ui.label(
            egui::RichText::new(format!("DECK {number}"))
                .monospace()
                .strong()
                .color(if live { theme::RED } else { theme::DIM2 }),
        );
        match state.and_then(|s| s.track.as_ref()) {
            Some(track) => {
                ui.label(egui::RichText::new(&track.title).color(theme::FG));
                ui.label(
                    egui::RichText::new(format!(
                        "{} · {}",
                        track.key,
                        format_position(state.map_or(0.0, |s| s.position))
                    ))
                    .monospace()
                    .color(theme::DIM),
                );
            }
            None => {
                ui.label(egui::RichText::new("empty").color(theme::DIM2));
            }
        }
    });
}

/// The input tab: the room meter (mic / line-in). Not wired yet — nothing to
/// open in cut.
fn input_tab(ui: &mut egui::Ui) {
    ui.colored_label(theme::DIM2, "input · the mic / line-in");
    ui.add_space(8.0);
    meter_band(ui, "LOW", 0.0);
    meter_band(ui, "MID", 0.0);
    meter_band(ui, "HIGH", 0.0);
    ui.add_space(8.0);
    ui.label(
        egui::RichText::new("beat · — bpm · 4/4 · line-in")
            .monospace()
            .color(theme::DIM),
    );
    ui.add_space(8.0);
    ui.colored_label(theme::DIM2, "the room meter is not wired yet");
}

/// One input meter band: a label and a level bar.
fn meter_band(ui: &mut egui::Ui, label: &str, value: f32) {
    ui.horizontal(|ui| {
        ui.add_sized(
            [48.0, 0.0],
            egui::Label::new(egui::RichText::new(label).size(10.0).color(theme::DIM2)),
        );
        ui.add(
            egui::ProgressBar::new(value.clamp(0.0, 1.0))
                .fill(theme::ACCENT)
                .desired_width(ui.available_width()),
        );
    });
}

/// A position in seconds as the mockup's `m:ss`.
fn format_position(secs: f32) -> String {
    let secs = secs.max(0.0) as u32;
    format!("{}:{:02}", secs / 60, secs % 60)
}

/// The span a list of sections covers (start of the first, end of the last).
fn sections_span(sections: &[EditableSection]) -> (f32, f32) {
    if sections.is_empty() {
        return (0.0, 1.0);
    }
    let start = sections
        .iter()
        .map(|s| s.start)
        .fold(f32::INFINITY, f32::min);
    let end = sections
        .iter()
        .map(|s| s.end)
        .fold(f32::NEG_INFINITY, f32::max);
    if end <= start {
        (0.0, 1.0)
    } else {
        (start, end)
    }
}

fn follow_name(kind: FollowKind) -> &'static str {
    match kind {
        FollowKind::Low => "low",
        FollowKind::Mid => "mid",
        FollowKind::High => "high",
        FollowKind::Moments => "moments",
    }
}

/// The DEADSHOW wordmark: Orbitron, uppercase, letter-spaced, with the
/// separator dot in the system accent — the mockup's `.mark` + `.x`.
fn mark(ui: &mut egui::Ui, section: &str) {
    let face = theme::mark_font(14.0);
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("DEADSHOW")
                .font(face.clone())
                .color(theme::FG)
                .extra_letter_spacing(4.0),
        );
        ui.label(
            egui::RichText::new("·")
                .font(face.clone())
                .color(theme::ACCENT)
                .extra_letter_spacing(4.0),
        );
        ui.label(
            egui::RichText::new(section)
                .font(face)
                .color(theme::FG)
                .extra_letter_spacing(4.0),
        );
    });
}

/// A rendered frame as an egui color image (straight RGBA8 → premultiplied).
fn frame_image(frame: &Frame) -> egui::ColorImage {
    let pixels = frame
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .map(|px| egui::Color32::from_rgba_unmultiplied(px[0], px[1], px[2], px[3]))
        .collect();
    egui::ColorImage {
        size: [frame.size.width as usize, frame.size.height as usize],
        pixels,
    }
}

impl eframe::App for DeadshowApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.t = ctx.input(|i| i.time) as f32;
        self.poll_render();

        egui::TopBottomPanel::top("switcher").show(ctx, |ui| self.switcher_bar(ui));

        match self.screen {
            Screen::Show => self.show_screen.show(ctx),
            Screen::Sources => {
                egui::CentralPanel::default().show(ctx, |ui| self.sources_screen(ui));
            }
            Screen::Cut => {
                // Draw the live frame and load it as a texture.
                let image = frame_image(&self.draw_frame());
                let texture = ctx.load_texture("live-frame", image, egui::TextureOptions::LINEAR);
                self.texture = Some(texture.clone());

                egui::TopBottomPanel::top("controls").show(ctx, |ui| self.top_bar(ui));
                egui::TopBottomPanel::bottom("status").show(ctx, |ui| self.status_line(ui));
                egui::TopBottomPanel::bottom("timeline").show(ctx, |ui| self.timeline_bar(ui));
                egui::CentralPanel::default().show(ctx, |ui| {
                    if let Some(tex) = &self.texture {
                        let avail = ui.available_size();
                        let tex_size = tex.size_vec2();
                        let scale = (avail.x / tex_size.x).min(avail.y / tex_size.y).min(1.0);
                        ui.centered_and_justified(|ui| {
                            ui.add(egui::Image::new(tex).fit_to_exact_size(tex_size * scale));
                        });
                    }
                });
            }
        }

        // The live frame changes every tick; keep the window repainting.
        ctx.request_repaint();
    }
}

/// Open the window and run the editor until it closes.
pub fn run() -> eframe::Result<()> {
    // The live sources start before the window: the Pro DJ Link listener (feeds
    // the deck source) and the hand channel (the phone remote). Both are
    // best-effort on their own threads, so the window opens with or without
    // decks on the wire or a phone connected.
    let link = crate::listener::spawn();
    std::thread::spawn(|| {
        let _ = crate::channel::serve(&format!("127.0.0.1:{}", crate::channel::DEFAULT_PORT));
    });

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1280.0, 800.0]),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    eframe::run_native(
        "deadsh0w",
        options,
        Box::new(move |cc| {
            theme::apply(&cc.egui_ctx);
            let mut sources = Sources::discover();
            sources.deck.link = link;
            let app = DeadshowApp {
                sources,
                ..Default::default()
            };
            Ok(Box::new(app))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An app with the mockup's first synthetic fixture opened in the cut
    /// editor (the synthetic readings are test fixtures, never the app's
    /// source, so they only enter the editor here).
    fn app_with_reading() -> DeadshowApp {
        let mut app = DeadshowApp::default();
        app.open_track(crate::readings::synthetic_readings()[0].clone());
        app
    }

    #[test]
    fn default_opens_on_show_with_no_reading() {
        let app = DeadshowApp::default();
        assert_eq!(app.screen, Screen::Show);
        assert!(app.reading().is_none());
        assert!(app.render_mp4_bytes().is_empty());
    }

    #[test]
    fn open_track_loads_the_reading_into_the_cut_editor() {
        let mut app = DeadshowApp::default();
        let listing = crate::readings::synthetic_readings()[0].clone();
        app.open_track(listing.clone());
        assert_eq!(app.screen, Screen::Cut);
        assert_eq!(app.reading().unwrap(), &listing.reading);
        // Opening the same track again selects it, not a duplicate.
        app.open_track(listing);
        assert_eq!(app.readings.len(), 1);
        assert_eq!(app.reading_index, 0);
    }

    #[test]
    fn default_sections_cover_the_core_vizzes() {
        let sections = default_sections();
        assert_eq!(sections.len(), 3);
        assert_eq!(sections[0].viz, "loom");
        assert_eq!(sections[1].viz, "sand");
        assert_eq!(sections[2].viz, "wave");
        assert_eq!(sections_span(&sections), (0.0, 24.0));
    }

    #[test]
    fn timeline_matches_the_editor_sections() {
        let app = DeadshowApp::default();
        let timeline = app.timeline();
        assert_eq!(timeline.sections.len(), 3);
        assert_eq!(timeline.sections[0].look.viz, "loom");
        assert_eq!(timeline.sections[0].look.patch.name, "the look");
        assert_eq!(timeline.sections[0].look.follow.by, FollowKind::Moments);
        assert_eq!(timeline.sections[0].span, Span::new(0.0, 8.0));
    }

    #[test]
    fn preview_size_keeps_the_shape_aspect() {
        let square = DeadshowApp {
            shape: Shape::Square,
            ..Default::default()
        };
        assert_eq!(square.preview_size(), Size::new(360, 360));
        let four_five = DeadshowApp {
            shape: Shape::Portrait4x5,
            ..Default::default()
        };
        assert_eq!(four_five.preview_size(), Size::new(360, 450));
        let nine_sixteen = DeadshowApp {
            shape: Shape::Portrait9x16,
            ..Default::default()
        };
        assert_eq!(nine_sixteen.preview_size(), Size::new(360, 640));
    }

    #[test]
    fn draw_frame_draws_the_live_frame() {
        let app = app_with_reading();
        let frame = app.draw_frame();
        assert_eq!(frame.size, app.preview_size());
        assert!(frame.pixels.iter().any(|&p| p != 0));
    }

    #[test]
    fn draw_frame_is_near_black_before_a_reading() {
        let app = DeadshowApp::default();
        let frame = app.draw_frame();
        assert_eq!(frame.size, app.preview_size());
        assert!(frame
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .all(|px| px[..3] == [0x0B, 0x0B, 0x0B]));
    }

    #[test]
    fn render_mp4_bytes_produces_a_playable_file() {
        // A one-frame cut keeps the test quick.
        let mut app = app_with_reading();
        app.start = 0.0;
        app.end = 1.0 / 24.0;
        app.fps = 24;
        let mp4 = app.render_mp4_bytes();
        assert_eq!(&mp4[4..8], b"ftyp");
        assert!(!mp4.is_empty());
    }

    #[test]
    fn render_to_writes_a_file() {
        let mut app = app_with_reading();
        app.start = 0.0;
        app.end = 1.0 / 24.0;
        app.fps = 24;
        let dir = std::env::temp_dir().join(format!("deadsh0w-app-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let out = dir.join("cut.mp4");
        let summary = app.render_to(&out).unwrap();
        assert!(summary.contains("bytes"), "{summary}");
        let bytes = std::fs::read(&out).unwrap();
        assert_eq!(&bytes[4..8], b"ftyp");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn render_to_errors_without_a_reading() {
        let app = DeadshowApp::default();
        let out = std::env::temp_dir().join(format!("deadsh0w-none-{}", std::process::id()));
        assert!(app.render_to(&out).is_err());
    }

    #[test]
    fn add_and_remove_sections_edit_the_timeline() {
        let mut app = DeadshowApp::default();
        let before = app.timeline().sections.len();
        app.add_section();
        assert_eq!(app.timeline().sections.len(), before + 1);
        app.remove_selected();
        app.remove_selected();
        assert!(!app.timeline().sections.is_empty());
    }

    #[test]
    fn frame_image_converts_rgba_to_color32() {
        let mut frame = Frame::new(Size::new(2, 1));
        frame.set_pixel(0, 0, [10, 20, 30, 40]);
        frame.set_pixel(1, 0, [200, 100, 50, 255]);
        let image = frame_image(&frame);
        assert_eq!(image.size, [2, 1]);
        assert_eq!(image.pixels.len(), 2);
        assert_eq!(
            image.pixels[0],
            egui::Color32::from_rgba_unmultiplied(10, 20, 30, 40)
        );
        assert_eq!(
            image.pixels[1],
            egui::Color32::from_rgba_unmultiplied(200, 100, 50, 255)
        );
    }

    #[test]
    fn output_path_names_the_reading_shape_and_fps() {
        let app = app_with_reading();
        let path = app.output_path();
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        assert!(name.contains("boogie"), "{name}");
        assert!(name.contains("9:16"), "{name}");
        assert!(name.contains("30fps"), "{name}");
    }
}
