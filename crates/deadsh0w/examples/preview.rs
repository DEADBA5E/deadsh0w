//! Render each core viz to an ASCII preview, so a headless CPU frame can be
//! eyeballed without a display. `cargo run --example preview`.

use rend3r::{
    draw, BeatGrid, Energy, Follow, FollowKind, Frame, Look, Moment, MomentKind, Patch, Reading,
    Section, Size, Span, Timeline, Transition, TransitionKind,
};
use std::collections::BTreeMap;

fn reading() -> Reading {
    Reading {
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
        moments: vec![
            Moment {
                kind: MomentKind::Drop,
                time: 12.0,
            },
            Moment {
                kind: MomentKind::Build,
                time: 22.0,
            },
        ],
        hot_cues: vec![],
        beat_grid: BeatGrid {
            bpm: 126.0,
            beats: vec![0.0, 0.47619],
        },
    }
}

fn section(start: f32, end: f32, viz: &str) -> Section {
    Section {
        span: Span::new(start, end),
        look: Look {
            viz: viz.to_string(),
            patch: Patch {
                name: viz.to_string(),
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
    }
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

fn main() {
    let r = reading();
    let tl = Timeline {
        sections: vec![
            section(0.0, 10.0, "loom"),
            section(10.0, 20.0, "sand"),
            section(20.0, 30.0, "wave"),
        ],
    };
    let size = Size::new(64, 28);
    for (name, t) in [("loom", 5.0), ("sand", 15.0), ("wave", 25.0)] {
        let f = draw(t, &r, &tl, size);
        println!("== {name} @ t={t} ==");
        println!("{}", ascii(&f));
    }
}
