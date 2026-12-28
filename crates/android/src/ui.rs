//! The tracker UI, drawn with egui: the deck watch on top, the waveform on the
//! left (top-to-bottom, tracker-style), and the cue list on the right.

use crate::deck::DeckState;
use std::sync::{Arc, Mutex};

/// Draw the tracker for one frame.
pub fn tracker(ctx: &egui::Context, deck: &Arc<Mutex<DeckState>>) {
    let d = *deck.lock().unwrap();

    egui::CentralPanel::default().show(ctx, |ui| {
        ui.heading("DEADSH0W");
        ui.separator();

        // The deck watch: what prolink hears on the wire.
        if d.seen {
            ui.horizontal(|ui| {
                let (dot, word) = if d.playing {
                    (egui::Color32::from_rgb(0, 220, 80), "playing")
                } else {
                    (egui::Color32::from_rgb(255, 160, 0), "paused")
                };
                ui.colored_label(dot, "●");
                ui.label(word);
                ui.separator();
                ui.label(format!("{:.1} BPM", d.bpm));
                ui.separator();
                ui.label(format!("beat {}/4", d.beat_in_bar));
                ui.separator();
                ui.label(format!("{:.1}s", d.position));
                if d.track != 0 {
                    ui.separator();
                    ui.label(format!("track {}", d.track));
                }
            });
        } else {
            ui.label("listening for decks…");
        }

        ui.separator();

        // The tracker: waveform left (top-to-bottom), cues right.
        ui.columns(2, |cols| {
            cols[0].group(|ui| {
                ui.label("wave");
                ui.add_space(200.0);
            });
            cols[1].group(|ui| {
                ui.label("cues");
                ui.add_space(200.0);
            });
        });
    });
}
