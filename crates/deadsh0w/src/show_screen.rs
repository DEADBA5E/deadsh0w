//! The show screen: auto-pilot on air, the window's default face.
//!
//! Holds the live [`Show`] over a [`Source`] (deck / mic / rehearsal) and draws
//! the on-air frame plus the controls: the deck watch, the queue (cue an action
//! to a moment), take-now, the hands (shot / band / opacity + blackout), and the
//! next track. Go-live with nothing prepared: an empty set draws the fallback
//! until a prepared set matches.

use eframe::egui;
use rend3r::{catalog, Action, Anchor, Cue, Follow, FollowKind, Frame, Look, Set, SetEntry, Size};

use crate::deck::{DeckScript, Source};
use crate::readings::synthetic_readings;
use crate::show::{Band, Cut, Shot, Show};
use crate::theme;

/// The on-air frame size: 9:16 at a third, the same aspect the offline export
/// ships, drawn cheaply in the window.
const SHOW_SIZE: Size = Size::new(360, 640);

/// Which live source the show screen is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceKind {
    Deck,
    Mic,
    Rehearsal,
}

impl SourceKind {
    /// The source's short name, for the deck watch.
    fn name(self) -> &'static str {
        match self {
            SourceKind::Deck => "deck",
            SourceKind::Mic => "mic",
            SourceKind::Rehearsal => "rehearsal",
        }
    }
}

/// The show screen's state: the live [`Show`] and the staged controls.
pub struct ShowScreen {
    show: Show<Source>,
    source: SourceKind,
    /// `None` is go-live with nothing prepared; `Some` is the prepared set.
    prepared: Option<Set>,
    /// The look staged for the queue / take-now controls.
    staged_viz: String,
    staged_patch: String,
    staged_blackout: bool,
    /// The moment anchor the staged cue fires at.
    staged_anchor: Anchor,
    staged_bar: u32,
    message: Option<String>,
    texture: Option<egui::TextureHandle>,
}

impl Default for ShowScreen {
    fn default() -> Self {
        Self::new()
    }
}

impl ShowScreen {
    /// A show that goes live with nothing prepared, tracking the live deck.
    pub fn new() -> Self {
        ShowScreen {
            show: Show::empty(Source::deck(), SHOW_SIZE),
            source: SourceKind::Deck,
            prepared: None,
            staged_viz: "loom".to_string(),
            staged_patch: "the look".to_string(),
            staged_blackout: false,
            staged_anchor: Anchor::NextDrop,
            staged_bar: 1,
            message: None,
            texture: None,
        }
    }

    /// Advance the show to `now` and draw the on-air frame + controls.
    pub fn show(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time) as f32;
        self.show.tick(now);

        let frame = self.show.frame();
        let image = frame_image(&frame);
        let texture = ctx.load_texture("show-frame", image, egui::TextureOptions::LINEAR);
        self.texture = Some(texture.clone());

        egui::SidePanel::right("show-rail")
            .min_width(320.0)
            .show(ctx, |ui| self.rail(ui));
        egui::CentralPanel::default().show(ctx, |ui| self.frame_pane(ui));
    }

    /// Rebuild the show when the source or the prepared set changes.
    fn rebuild(&mut self) {
        let (set, cuts) = match &self.prepared {
            Some(set) => (set.clone(), cuts_for_set(set)),
            None => (Set::empty(), Vec::new()),
        };
        let deck = match self.source {
            SourceKind::Deck => Source::deck(),
            SourceKind::Mic => Source::mic(),
            SourceKind::Rehearsal => Source::rehearsal(rehearsal_script()),
        };
        self.show = Show::new(set, deck, cuts, SHOW_SIZE);
        self.message = None;
    }

    /// The staged action (a look, or a blackout).
    fn staged_action(&self) -> Action {
        if self.staged_blackout {
            Action::Blackout
        } else {
            Action::Look {
                viz: self.staged_viz.clone(),
                patch: self.staged_patch.clone(),
            }
        }
    }

    fn frame_pane(&mut self, ui: &mut egui::Ui) {
        let state = self.show.state();
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("● ON AIR").color(theme::GREEN).strong());
            ui.label(action_name(&state.on_air));
        });
        ui.add_space(6.0);
        if let Some(tex) = &self.texture {
            let avail = ui.available_size();
            let tex_size = tex.size_vec2();
            let scale = (avail.x / tex_size.x).min(avail.y / tex_size.y).min(1.0);
            ui.centered_and_justified(|ui| {
                ui.add(egui::Image::new(tex).fit_to_exact_size(tex_size * scale));
            });
        }
    }

    fn rail(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            self.status_group(ui);
            ui.separator();
            self.source_group(ui);
            ui.separator();
            self.queue_group(ui);
            ui.separator();
            self.hands_group(ui);
            ui.separator();
            self.next_group(ui);
            if let Some(message) = &self.message {
                ui.separator();
                ui.label(egui::RichText::new(message).color(theme::DIM));
            }
        });
    }

    /// The auto-pilot status and the deck watch.
    fn status_group(&mut self, ui: &mut egui::Ui) {
        ui.label(egui::RichText::new("AUTO-PILOT").color(theme::DIM2).small());
        let state = self.show.state();

        ui.label(format!(
            "source · {} · {}",
            self.source.name(),
            match &state.track {
                Some(track) => format!(
                    "{} · {:.0} bpm · {:.1}s",
                    track.title, state.bpm, state.position
                ),
                None => "room / line-in".to_string(),
            }
        ));

        match &state.matched {
            Some(matched) => {
                ui.label(format!(
                    "tracking → {} · {} · {}",
                    matched.title, matched.viz, matched.patch
                ));
            }
            None => {
                ui.label(format!(
                    "fallback · {} (nothing prepared)",
                    action_name(&state.on_air)
                ));
            }
        }
    }

    /// The live-source selector and the prepared-set toggle.
    fn source_group(&mut self, ui: &mut egui::Ui) {
        ui.label(
            egui::RichText::new("LIVE SOURCE")
                .color(theme::DIM2)
                .small(),
        );
        let mut changed = false;
        let mut source = self.source;
        ui.horizontal(|ui| {
            changed |= ui
                .radio_value(&mut source, SourceKind::Deck, "deck")
                .changed();
            changed |= ui
                .radio_value(&mut source, SourceKind::Mic, "mic")
                .changed();
            changed |= ui
                .radio_value(&mut source, SourceKind::Rehearsal, "rehearsal")
                .changed();
        });

        let mut prepared = self.prepared.is_some();
        changed |= ui
            .checkbox(&mut prepared, "prepared set · Tonight @ The Hole")
            .changed();

        if changed {
            self.source = source;
            self.prepared =
                prepared.then(|| Set::from_playlist(rend3r::CDB_PLAYLIST_FIXTURE).unwrap());
            self.rebuild();
        }
    }

    /// The queue: pending cues, and the staged cue + take-now controls.
    fn queue_group(&mut self, ui: &mut egui::Ui) {
        ui.label(egui::RichText::new("QUEUE").color(theme::DIM2).small());
        let state = self.show.state();
        if state.queue.is_empty() {
            ui.label(egui::RichText::new("(empty · cue an action below)").color(theme::DIM2));
        }
        for (i, cue) in state.queue.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(format!("{i:02}")).color(theme::DIM2));
                ui.label(anchor_name(cue.anchor));
                ui.label("→");
                ui.label(action_name(&cue.action));
            });
        }

        ui.add_space(6.0);
        self.cue_picker(ui);

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let action = self.staged_action();
            if ui.button("+ queue").clicked() {
                let cue = Cue {
                    action: action.clone(),
                    anchor: self.staged_anchor,
                };
                self.message = if self.show.queue(cue) {
                    Some(format!(
                        "queued · {} at {}",
                        action_name(&action),
                        anchor_name(self.staged_anchor)
                    ))
                } else {
                    Some("queue rejected · no reading or no moment left".to_string())
                };
            }
            let take = egui::Button::new(egui::RichText::new("now").color(theme::BLACK))
                .fill(theme::ACCENT);
            if ui.add(take).clicked() {
                self.show.take_now(action.clone());
                self.message = Some(format!("on air · {}", action_name(&action)));
            }
        });
    }

    /// The staged look + moment anchor picker.
    fn cue_picker(&mut self, ui: &mut egui::Ui) {
        let vizzes = catalog();
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("cue-viz")
                .selected_text(self.staged_viz.clone())
                .show_ui(ui, |ui| {
                    for viz in &vizzes {
                        if ui
                            .selectable_value(
                                &mut self.staged_viz,
                                viz.name.clone(),
                                viz.name.clone(),
                            )
                            .changed()
                        {
                            self.staged_patch = viz
                                .patches
                                .first()
                                .map(|p| p.name.clone())
                                .unwrap_or_default();
                        }
                    }
                });

            let patches: Vec<String> = vizzes
                .iter()
                .find(|v| v.name == self.staged_viz)
                .map(|v| v.patches.iter().map(|p| p.name.clone()).collect())
                .unwrap_or_default();
            if !patches.is_empty() {
                egui::ComboBox::from_id_salt("cue-patch")
                    .selected_text(self.staged_patch.clone())
                    .show_ui(ui, |ui| {
                        for patch in &patches {
                            ui.selectable_value(&mut self.staged_patch, patch.clone(), patch);
                        }
                    });
            }
            ui.checkbox(&mut self.staged_blackout, "blackout");
        });

        ui.horizontal(|ui| {
            ui.label("at");
            let is_bar = matches!(self.staged_anchor, Anchor::Bar(_));
            for anchor in [
                Anchor::Now,
                Anchor::NextDrop,
                Anchor::NextBuild,
                Anchor::NextBreak,
                Anchor::NextPhrase,
            ] {
                if ui
                    .selectable_label(!is_bar && self.staged_anchor == anchor, anchor_name(anchor))
                    .clicked()
                {
                    self.staged_anchor = anchor;
                }
            }
            if ui.selectable_label(is_bar, "bar").clicked() {
                self.staged_anchor = Anchor::Bar(self.staged_bar);
            }
            if is_bar {
                let response = ui.add(egui::DragValue::new(&mut self.staged_bar).range(1..=999));
                if response.changed() {
                    self.staged_anchor = Anchor::Bar(self.staged_bar);
                }
            }
        });
    }

    /// The hands: shot / band / opacity + blackout.
    fn hands_group(&mut self, ui: &mut egui::Ui) {
        ui.label(egui::RichText::new("HANDS").color(theme::DIM2).small());
        let mut hands = self.show.state().hands;

        ui.horizontal(|ui| {
            ui.label("shot");
            ui.radio_value(&mut hands.shot, Shot::Top, "top");
            ui.radio_value(&mut hands.shot, Shot::Mid, "mid");
            ui.radio_value(&mut hands.shot, Shot::Off, "off");
        });
        ui.horizontal(|ui| {
            ui.label("band");
            ui.radio_value(&mut hands.band, Band::Low, "low");
            ui.radio_value(&mut hands.band, Band::High, "high");
            ui.radio_value(&mut hands.band, Band::Off, "off");
        });
        ui.horizontal(|ui| {
            ui.label("opacity");
            ui.add(egui::Slider::new(&mut hands.opacity, 0.0..=1.0));
            if ui.button("blackout").clicked() {
                hands.opacity = if hands.opacity > 0.0 { 0.0 } else { 1.0 };
            }
        });

        self.show.set_shot(hands.shot);
        self.show.set_band(hands.band);
        self.show.set_opacity(hands.opacity);
    }

    /// The next track in the set.
    fn next_group(&mut self, ui: &mut egui::Ui) {
        ui.label(egui::RichText::new("NEXT TRACK").color(theme::DIM2).small());
        match &self.show.state().next {
            Some(next) => {
                ui.label(format!("{} · {}", next.title, next.viz));
            }
            None => {
                ui.label(
                    egui::RichText::new("— (end of set / nothing prepared)").color(theme::DIM2),
                );
            }
        }
    }
}

/// The look a set entry plays with: its viz + patch, following the moments.
fn look_for(entry: &SetEntry) -> Look {
    Look {
        viz: entry.viz.clone(),
        patch: entry.patch.clone(),
        follow: Follow {
            by: FollowKind::Moments,
            amount: 1.0,
        },
    }
}

/// One cut per set entry: the entry's reading (matched by title + tempo) and a
/// single-look timeline drawing the entry's look.
fn cuts_for_set(set: &Set) -> Vec<Cut> {
    let listings = synthetic_readings();
    set.tracks
        .iter()
        .map(|entry| {
            let reading = listings
                .iter()
                .find(|r| r.name == entry.track.title && (r.bpm - entry.track.tempo).abs() < 0.01)
                .map(|r| r.reading.clone())
                .unwrap_or_else(|| listings[0].reading.clone());
            Cut::single(reading, look_for(entry))
        })
        .collect()
}

/// The rehearsal deck: plays the first prepared track (Boogie), so the show
/// demonstrably matches a prepared set without the real players on the wire.
fn rehearsal_script() -> DeckScript {
    DeckScript {
        track_id: 1,
        bpm: 126.0,
        duration: 32.0,
        title: "Boogie — csquared".to_string(),
        artist: "boogie".to_string(),
        key: "8A".to_string(),
        moments: vec![],
    }
}

/// The name an anchor shows in the queue and pickers.
fn anchor_name(anchor: Anchor) -> String {
    match anchor {
        Anchor::Now => "now".to_string(),
        Anchor::NextDrop => "next drop".to_string(),
        Anchor::NextBuild => "next build".to_string(),
        Anchor::NextBreak => "next break".to_string(),
        Anchor::NextPhrase => "next phrase".to_string(),
        Anchor::Bar(n) => format!("bar {n}"),
    }
}

/// The name an action shows in the queue and on-air tag.
fn action_name(action: &Action) -> String {
    match action {
        Action::Look { viz, patch } => format!("{viz} · {patch}"),
        Action::Blackout => "blackout".to_string(),
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cuts_for_set_builds_one_cut_per_track_in_order() {
        let set = Set::from_playlist(rend3r::CDB_PLAYLIST_FIXTURE).unwrap();
        let cuts = cuts_for_set(&set);
        assert_eq!(cuts.len(), 4);
        assert_eq!(cuts[0].timeline.sections[0].look.viz, "loom");
        assert_eq!(cuts[1].timeline.sections[0].look.viz, "landscape");
        assert_eq!(cuts[2].timeline.sections[0].look.viz, "e8");
        assert_eq!(cuts[3].timeline.sections[0].look.viz, "sand");
        // Each cut reads the track it is built for.
        assert!((cuts[0].reading.beat_grid.bpm - 126.0).abs() < 0.01);
        assert!((cuts[1].reading.beat_grid.bpm - 124.0).abs() < 0.01);
    }

    #[test]
    fn rehearsal_script_matches_the_first_prepared_track() {
        let script = rehearsal_script();
        let set = Set::from_playlist(rend3r::CDB_PLAYLIST_FIXTURE).unwrap();
        let entry = set.look_for(&script.identity().unwrap()).unwrap();
        assert_eq!(entry.viz, "loom");
        assert_eq!(entry.track.title, "Boogie — csquared");
    }

    #[test]
    fn anchor_and_action_names_match_the_mockup() {
        assert_eq!(anchor_name(Anchor::NextDrop), "next drop");
        assert_eq!(anchor_name(Anchor::NextBreak), "next break");
        assert_eq!(anchor_name(Anchor::NextPhrase), "next phrase");
        assert_eq!(anchor_name(Anchor::Bar(4)), "bar 4");
        assert_eq!(anchor_name(Anchor::Now), "now");
        assert_eq!(
            action_name(&Action::Look {
                viz: "loom".to_string(),
                patch: "the look".to_string(),
            }),
            "loom · the look"
        );
        assert_eq!(action_name(&Action::Blackout), "blackout");
    }

    #[test]
    fn source_kind_names_the_live_source() {
        assert_eq!(SourceKind::Deck.name(), "deck");
        assert_eq!(SourceKind::Mic.name(), "mic");
        assert_eq!(SourceKind::Rehearsal.name(), "rehearsal");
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
    }
}
