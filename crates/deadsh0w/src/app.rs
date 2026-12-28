//! The window: deadsh0w as a native app (winit + wgpu + egui, via eframe).
//!
//! The renderer draws live into the window — [`rend3r::draw`] over the active
//! reading + timeline — while egui draws the cut + render controls: pick a
//! reading, build the timeline (sections → viz + patch), and render the cut
//! offline to an mp4 at 1:1 / 4:5 / 9:16 through [`rend3r::render_mp4`].
//!
//! The app state and the cut/render logic are plain functions and fields, so
//! the whole editor is testable without a window; only [`run`] opens one.

use std::path::{Path, PathBuf};

use eframe::egui;
use rend3r::{
    catalog, draw, render_mp4, Follow, FollowKind, Frame, Look, Patch, Reading, RenderSpec,
    Section, Shape, Size, Span, Timeline, Transition, TransitionKind, Viz,
};

use crate::readings::{readings, ReadingListing};
use crate::theme;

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
            readings: readings(),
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
    /// The active reading.
    pub fn reading(&self) -> &Reading {
        &self.readings[self.reading_index].reading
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

    /// Draw the live frame at the current playback time.
    pub fn draw_frame(&self) -> Frame {
        draw(
            self.t,
            self.reading(),
            &self.timeline(),
            self.preview_size(),
        )
    }

    /// The preview's pixel size: the export shape at a third, so the live
    /// window draws the same aspect cheaply.
    pub fn preview_size(&self) -> Size {
        let s = self.shape.size();
        Size::new(s.width / 3, s.height / 3)
    }

    /// Render the cut to mp4 bytes (the offline export path).
    pub fn render_mp4_bytes(&self) -> Vec<u8> {
        render_mp4(self.reading(), &self.timeline(), &self.spec())
    }

    /// Render the cut and write it to `path`; returns a summary line.
    pub fn render_to(&self, path: &Path) -> Result<String, String> {
        let mp4 = self.render_mp4_bytes();
        std::fs::write(path, &mp4).map_err(|e| e.to_string())?;
        Ok(format!("{} bytes → {}", mp4.len(), path.display()))
    }

    /// The default output path for the render button.
    pub fn output_path(&self) -> PathBuf {
        let reading = &self.readings[self.reading_index];
        let name = format!(
            "deadshow-{}-{}-{}fps.mp4",
            reading.id,
            self.shape.name(),
            self.fps
        );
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
        let reading = self.reading().clone();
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

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            mark(ui, "CUT");
            ui.separator();

            ui.label("reading");
            let selected_name = self.readings[self.reading_index].name.clone();
            egui::ComboBox::from_id_salt("reading")
                .selected_text(selected_name)
                .show_ui(ui, |ui| {
                    for (i, r) in self.readings.iter().enumerate() {
                        ui.selectable_value(&mut self.reading_index, i, &r.name);
                    }
                });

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

            let enabled = self.end > self.start && self.render_rx.is_none();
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
                            for k in follow_kinds() {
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

fn follow_kinds() -> [FollowKind; 4] {
    [
        FollowKind::Low,
        FollowKind::Mid,
        FollowKind::High,
        FollowKind::Moments,
    ]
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
        .chunks_exact(4)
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

        // The live frame changes every tick; keep the window repainting.
        ctx.request_repaint();
    }
}

/// Open the window and run the editor until it closes.
pub fn run() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1280.0, 800.0]),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    eframe::run_native(
        "deadsh0w",
        options,
        Box::new(|cc| {
            theme::apply(&cc.egui_ctx);
            Ok(Box::<DeadshowApp>::default())
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let app = DeadshowApp::default();
        let frame = app.draw_frame();
        assert_eq!(frame.size, app.preview_size());
        assert!(frame.pixels.iter().any(|&p| p != 0));
    }

    #[test]
    fn render_mp4_bytes_produces_a_playable_file() {
        // A one-frame cut keeps the test quick.
        let app = DeadshowApp {
            start: 0.0,
            end: 1.0 / 24.0,
            fps: 24,
            ..Default::default()
        };
        let mp4 = app.render_mp4_bytes();
        assert_eq!(&mp4[4..8], b"ftyp");
        assert!(!mp4.is_empty());
    }

    #[test]
    fn render_to_writes_a_file() {
        let app = DeadshowApp {
            start: 0.0,
            end: 1.0 / 24.0,
            fps: 24,
            ..Default::default()
        };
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
        let app = DeadshowApp::default();
        let path = app.output_path();
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        assert!(name.contains("boogie"), "{name}");
        assert!(name.contains("9:16"), "{name}");
        assert!(name.contains("30fps"), "{name}");
    }
}
