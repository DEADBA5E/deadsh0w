//! What the tracker draws, built each frame from the decks `prodjlink` reads.

use std::sync::Arc;
use tracker::{Deck, HotCue, Model};

pub struct Builder {
    /// The deck on air, for the cuts: its track, position (ms), playing, tempo.
    pub air: Option<(Arc<prodjlink::Track>, u32, bool, f32)>,
    focus: Option<u8>,
    model: Arc<Model>,
    track: usize,
    /// The microphone's tape is in the lane; how much of it the model has,
    /// and the grid it was laid by.
    live: bool,
    taped: (usize, u64),
}

impl Builder {
    pub fn new(presets: Vec<String>, cuts: Vec<String>) -> Self {
        Self {
            air: None,
            focus: None,
            model: Arc::new(Model {
                presets,
                cuts,
                ..Default::default()
            }),
            track: 0,
            live: false,
            taped: (0, u64::MAX),
        }
    }

    /// Show this player in the lane, whatever the mixer says is on air.
    /// A cut's preview has been drawn.
    pub fn thumb(&mut self, name: String, size: [usize; 2], rgba: Vec<u8>) {
        let thumbs = &mut Arc::make_mut(&mut self.model).thumbs;
        // the tracker holds what it shows: here, only the newest scenes and every cut
        if thumbs.len() > 300 {
            let old = thumbs.len() - 200;
            let mut n = 0;
            thumbs.retain(|t| {
                n += 1;
                n > old || !t.name.contains('/')
            });
        }
        thumbs.push(tracker::Thumb {
            name,
            size,
            rgba: Arc::new(rgba),
        });
    }

    pub fn focus(&mut self, player: u32) {
        self.live = player == crate::mic::PLAYER;
        self.focus = u8::try_from(player).ok();
    }

    pub fn build(
        &mut self,
        state: &hud::State,
        decks: Option<&Arc<prodjlink::Link>>,
    ) -> Arc<Model> {
        let mut snap = decks.map(|d| d.snapshot()).unwrap_or_default();
        // ! Players are numbered 1-6; anything above is a mixer or a laptop, never a deck to cue from.
        snap.decks.retain(|d| (1..=6).contains(&d.player));
        let focus = self
            .focus
            .filter(|p| snap.decks.iter().any(|d| d.player == *p))
            .unwrap_or(snap.focus);
        let deck = snap.decks.iter().find(|d| d.player == focus);
        let track = deck.and_then(|d| d.track.as_ref());
        let key = track.map_or(0, |t| Arc::as_ptr(t) as usize);
        let tempo = |d: &prodjlink::Deck| {
            if d.bpm > 0.0 && d.track_bpm > 0.0 {
                (d.bpm / d.track_bpm) as f32
            } else {
                1.0
            }
        };
        self.air = snap
            .decks
            .iter()
            .find(|d| d.player == snap.focus)
            .and_then(|d| Some((d.track.clone()?, d.position, d.playing, tempo(d))));
        let live = crate::mic::live();
        let taped = self.live || (snap.decks.is_empty() && live.on);
        let m = Arc::make_mut(&mut self.model);
        if !taped && key != self.track {
            self.track = key;
            m.track = track
                .map(|t| format!("{} - {} [{}]", t.artist, t.title, t.duration))
                .unwrap_or_default();
            m.columns = track
                .map(|t| t.waveform.as_chunks::<3>().0.to_vec())
                .unwrap_or_default();
            m.detail = track
                .map(|t| t.detail.as_chunks::<3>().0.to_vec())
                .unwrap_or_default();
            m.grid = track.map(|t| t.grid.clone()).unwrap_or_default();
            m.duration_ms = track.map_or(0, |t| t.duration.saturating_mul(1000));
            m.hot = track
                .map(|t| {
                    t.cues
                        .iter()
                        .map(|c| HotCue {
                            time_ms: c.time,
                            beat: c.beat,
                            hot: c.hot.clone(),
                            name: c.name.clone(),
                            color: c.color.clone(),
                        })
                        .collect()
                })
                .unwrap_or_default();
        }
        m.decks = snap
            .decks
            .iter()
            .map(|d| Deck {
                player: d.player.into(),
                playing: d.playing,
                master: d.master,
                on_air: d.on_air,
                bpm: d.bpm as f32,
                beat_in_bar: d.beat_in_bar.into(),
                title: d
                    .track
                    .as_ref()
                    .map(|t| t.title.clone())
                    .unwrap_or_default(),
                artist: d
                    .track
                    .as_ref()
                    .map(|t| t.artist.clone())
                    .unwrap_or_default(),
                key: d.track.as_ref().map(|t| t.key.clone()).unwrap_or_default(),
            })
            .collect();
        // the microphone's tape is always a deck, in the lane when it is picked,
        // or when it listens and there is no other
        m.decks.push(Deck {
            player: crate::mic::PLAYER,
            playing: live.on,
            master: false,
            on_air: live.on && !snap.decks.iter().any(|d| d.playing),
            bpm: live.bpm,
            beat_in_bar: (live.beat.max(1) - 1) % 4 + 1,
            title: "MIC".into(),
            artist: match crate::mic::status() {
                crate::mic::Status::On => "listening",
                crate::mic::Status::Asked => "starting",
                crate::mic::Status::Blocked => "not allowed",
                crate::mic::Status::Off => "off",
            }
            .into(),
            key: String::new(),
        });
        let taped = taped.then_some(live);
        m.live = taped.is_some();
        if let Some(live) = taped {
            if self.track != usize::MAX {
                self.track = usize::MAX;
                m.track = "MIC (live input)".into();
                m.columns = Vec::new();
                m.detail = Vec::new();
                m.hot = Vec::new();
                m.duration_ms = crate::mic::TAPE_MS;
                self.taped = (0, u64::MAX);
            }
            if self.taped.1 != live.grid {
                m.grid = crate::mic::grid(&live);
                // a new tape starts empty
                if live.position_ms < 1000 {
                    m.detail = Vec::new();
                    self.taped.0 = 0;
                }
                self.taped.1 = live.grid;
            }
            m.detail
                .resize(crate::mic::TAPE_MS as usize * 150 / 1000, [0; 3]);
            self.taped.0 = crate::mic::columns(self.taped.0, &mut m.detail);
            m.focus = crate::mic::PLAYER;
            m.position_ms = live.position_ms;
            m.beat = live.beat;
            m.playing = live.on;
            m.bpm = live.bpm;
            m.tempo = 1.0;
            return self.finish(state);
        }
        m.focus = focus.into();
        m.position_ms = deck.map_or(0, |d| d.position);
        m.beat = deck.map_or(0, |d| d.beat);
        m.playing = deck.is_some_and(|d| d.playing);
        m.bpm = deck.map_or(0.0, |d| d.bpm as f32);
        m.tempo = deck
            .filter(|d| d.bpm > 0.0 && d.track_bpm > 0.0)
            .map_or(1.0, |d| (d.bpm / d.track_bpm) as f32);
        self.finish(state)
    }

    /// The part of the model that is the show's, whatever deck is in the lane.
    fn finish(&mut self, state: &hud::State) -> Arc<Model> {
        let m = Arc::make_mut(&mut self.model);
        if m.preset != state.preset {
            m.preset.clone_from(&state.preset);
        }
        if m.cut != state.cut {
            m.cut.clone_from(&state.cut);
        }
        let controls = crate::controls::list(state, &m.cuts);
        if m.controls != controls {
            m.controls = controls;
        }
        self.model.clone()
    }
}
