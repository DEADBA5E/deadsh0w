//! clip — the built-in media type: a clip from the media, played full frame
//! from its section's start. Ported from `sync-the-cuts/public/viz/clip.js`.
//!
//! Its picture is the media, not the reading's drops, so it follows nothing
//! (the catalog declares an empty follow list — the editor reads that as "no
//! follow"). Until the clip's frames are decoded this CPU renderer draws the
//! same placeholder the mockup does: a dark plate with a play mark, so a bare
//! tab of the type shows "no clip".

use crate::paint::{fill_rect, BG};
use crate::Frame;

use super::{Draw, DrawCtx};

pub struct Clip;

impl Draw for Clip {
    fn draw(&mut self, _t: f32, ctx: &DrawCtx) -> Frame {
        let mut frame = Frame::new(ctx.size);
        frame.fill(BG);
        let w = ctx.size.width as i32;
        let h = ctx.size.height as i32;

        // the center plate, the mockup's clip look.
        let pw = ((w as f32 * 0.30).round() as i32).max(8);
        let ph = ((pw as f32 * 52.0 / 84.0).round() as i32).max(5);
        let x0 = w / 2 - pw / 2;
        let y0 = h / 2 - ph / 2;
        fill_rect(&mut frame, x0, y0, pw, ph, [0x2A, 0x2A, 0x2A, 0xFF]);

        // a play triangle (right-pointing), the placeholder's mark.
        let s = (ph / 2).max(2);
        let cx = w / 2;
        let cy = h / 2;
        for i in 0..s {
            let half = i * s / s; // 0..s-1 widening rightward
            let y = cy - s / 2 + i;
            let x1 = cx + half;
            let x0row = cx - s / 2 + half;
            fill_rect(
                &mut frame,
                x0row,
                y,
                (x1 - x0row).max(1),
                1,
                [0xCC, 0xCC, 0xCC, 0xFF],
            );
        }

        frame
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{
        Follow, FollowKind, Look, Patch, Section, Span, Timeline, Transition, TransitionKind,
    };
    use std::collections::BTreeMap;

    #[test]
    fn clip_draws_a_placeholder() {
        let patch = Patch {
            name: "whole clip".to_string(),
            values: BTreeMap::new(),
        };
        let ctx = DrawCtx {
            size: crate::Size::new(64, 64),
            seed: 1,
            follow: 0.0,
            reading: &crate::model::Reading {
                energy: crate::model::Energy {
                    hz: 20.0,
                    low: vec![],
                    mid: vec![],
                    high: vec![],
                    full: vec![],
                },
                moments: vec![],
                hot_cues: vec![],
                beat_grid: crate::model::BeatGrid {
                    bpm: 0.0,
                    beats: vec![],
                },
            },
            patch: &patch,
        };
        let mut clip = Clip;
        let f = clip.draw(0.0, &ctx);
        assert!(f.pixels.iter().any(|&px| px != 0));
    }

    #[test]
    fn declares_no_follow() {
        let clip = super::super::catalog::find("clip").unwrap();
        assert!(clip.follow.is_empty());
        assert!(!clip.supports_moments());
        assert!(!clip.supports_bands());
    }

    #[test]
    fn draws_through_the_renderer_dispatch() {
        let reading = crate::model::Reading {
            energy: crate::model::Energy {
                hz: 20.0,
                low: vec![],
                mid: vec![],
                high: vec![],
                full: vec![],
            },
            moments: vec![],
            hot_cues: vec![],
            beat_grid: crate::model::BeatGrid {
                bpm: 0.0,
                beats: vec![],
            },
        };
        let tl = Timeline {
            sections: vec![Section {
                span: Span::new(0.0, 30.0),
                look: Look {
                    viz: "clip".to_string(),
                    patch: Patch {
                        name: "whole clip".to_string(),
                        values: BTreeMap::new(),
                    },
                    follow: Follow {
                        by: FollowKind::Moments,
                        amount: 0.0,
                    },
                },
                transition: Transition {
                    kind: TransitionKind::Cut,
                    duration: 0.0,
                },
            }],
        };
        let f = crate::viz::draw(0.0, &reading, &tl, crate::Size::new(32, 32));
        assert!(f.pixels.iter().any(|&px| px != 0));
    }
}
