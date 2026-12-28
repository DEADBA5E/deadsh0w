//! Drive the show end to end with a simulated deck: match the playing track to
//! the set, draw the frame on air, and fire a queued 'next drop' cue on the
//! drop. Prints the state API before and after the drop. `cargo run --example
//! show`.

use deadsh0w::deck::{DeckScript, Simulated};
use deadsh0w::show::{Cut, Show};
use rend3r::{
    Action, Anchor, BeatGrid, Cue, Energy, Follow, FollowKind, Frame, Look, Moment, MomentKind,
    Patch, Reading, Section, Set, Size, Span, Timeline, Transition, TransitionKind,
    CDB_PLAYLIST_FIXTURE,
};
use std::collections::BTreeMap;

fn main() {
    let set = Set::from_playlist(CDB_PLAYLIST_FIXTURE).unwrap();
    let deck = Simulated::new(DeckScript {
        track_id: 1,
        bpm: 126.0,
        duration: 80.0,
        title: "Boogie — csquared".to_string(),
        artist: "boogie".to_string(),
        key: "8A".to_string(),
        moments: vec![Moment {
            kind: MomentKind::Drop,
            time: 32.0,
        }],
    });

    let reading = Reading {
        energy: Energy {
            hz: 20.0,
            low: (0..400)
                .map(|i| 0.2 + 0.6 * (i as f32 / 20.0).sin().abs())
                .collect(),
            mid: (0..400)
                .map(|i| 0.4 + 0.4 * (i as f32 / 20.0).sin())
                .collect(),
            high: (0..400)
                .map(|i| 0.1 + 0.3 * (i as f32 / 10.0).sin().abs())
                .collect(),
            full: (0..400)
                .map(|i| 0.3 + 0.5 * (i as f32 / 8.0).sin())
                .collect(),
        },
        moments: vec![Moment {
            kind: MomentKind::Drop,
            time: 32.0,
        }],
        hot_cues: vec![],
        beat_grid: BeatGrid {
            bpm: 126.0,
            beats: vec![0.0, 60.0 / 126.0],
        },
    };
    let timeline = Timeline {
        sections: vec![Section {
            span: Span::new(0.0, 80.0),
            look: Look {
                viz: "loom".to_string(),
                patch: Patch {
                    name: "the look".to_string(),
                    values: BTreeMap::new(),
                },
                follow: Follow {
                    by: FollowKind::Moments,
                    amount: 1.0,
                },
            },
            transition: Transition {
                kind: TransitionKind::Cut,
                duration: 0.0,
            },
        }],
    };
    let cut = Cut { reading, timeline };

    let mut show = Show::new(set, deck, vec![cut; 4], Size::new(48, 24));
    assert!(show.queue(Cue {
        action: Action::Look {
            viz: "e8".to_string(),
            patch: "the gate".to_string(),
        },
        anchor: Anchor::NextDrop,
    }));

    println!("== before the drop ==");
    println!("{}", serde_json::to_string_pretty(&show.state()).unwrap());

    let mut fired = Vec::new();
    for now in [0.0, 8.0, 16.0, 24.0, 31.0, 32.0] {
        fired.extend(show.tick(now));
    }

    println!("== after the drop ==");
    for cue in &fired {
        println!("fired: {}", serde_json::to_string(cue).unwrap());
    }
    println!("{}", serde_json::to_string_pretty(&show.state()).unwrap());
    println!("== on air ==");
    println!("{}", ascii(&show.frame()));
}

fn ascii(frame: &Frame) -> String {
    const CHARS: &[u8] = b" .:-=+*#%@";
    let mut out = String::new();
    for y in 0..frame.size.height {
        for x in 0..frame.size.width {
            let i = ((y * frame.size.width + x) as usize) * 4;
            let lum = 0.299 * frame.pixels[i] as f32
                + 0.587 * frame.pixels[i + 1] as f32
                + 0.114 * frame.pixels[i + 2] as f32;
            let lum = lum * (frame.pixels[i + 3] as f32 / 255.0);
            let idx = (lum / 255.0 * (CHARS.len() - 1) as f32).round() as usize;
            out.push(CHARS[idx] as char);
        }
        out.push('\n');
    }
    out
}
