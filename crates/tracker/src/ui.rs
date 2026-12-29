//! The egui side: header (preview + decks), the scrolling lane, the cue sheet.
//! Everything is painted by hand on one background area so the host only has
//! to run the context; touch targets are at least 48 pt.

use crate::logic::{self, Grid};
use crate::{preset_name, Control, Cue, CueAction, Deck, Intent, Model, Scope, Setting, Tracker};
use egui::{
    pos2, vec2, Align2, Color32, FontId, Id, Mesh, Order, Painter, Pos2, Rect, Sense, Shape,
    Stroke, StrokeKind, TextureId, Ui, UiBuilder, Vec2,
};

const BG: Color32 = Color32::from_rgb(0x07, 0x09, 0x0c);
const PANEL: Color32 = Color32::from_rgb(0x0d, 0x11, 0x17);
const LANE: Color32 = Color32::from_rgb(0x0a, 0x0d, 0x12);
const RAISED: Color32 = Color32::from_rgb(0x16, 0x1c, 0x25);
const LINE: Color32 = Color32::from_rgb(0x24, 0x2d, 0x39);
const TEXT: Color32 = Color32::from_rgb(0xc8, 0xd3, 0xe0);
const DIM: Color32 = Color32::from_rgb(0x6f, 0x7c, 0x8c);
const TEAL: Color32 = Color32::from_rgb(0x2a, 0xa1, 0x98);
const ORANGE: Color32 = Color32::from_rgb(0xcb, 0x4b, 0x16);
const RED: Color32 = Color32::from_rgb(0xff, 0x45, 0x3a);
const GREEN: Color32 = Color32::from_rgb(0x30, 0xd1, 0x58);
const STEEL: Color32 = Color32::from_rgb(0x8a, 0x96, 0xa6);

/// Minimum touch target, in points (dp).
const TOUCH: f32 = 48.0;
const GAP: f32 = 6.0;
/// Where the playhead sits along the lane when live.
const HEAD_AT: f32 = 0.25;
const MIN_MS_PER_PT: f32 = 2.0;
const MAX_MS_PER_PT: f32 = 1500.0;

/// A chip being dragged: which cue, and where on the chip the finger took it.
pub(crate) struct ChipDrag {
    id: u64,
    grab: f32,
}

/// Time runs down the screen in portrait and across it in landscape. `t` is
/// points along time from the lane's start, `c` is points across it.
#[derive(Clone, Copy)]
struct Axis {
    vert: bool,
    rect: Rect,
}

impl Axis {
    fn len(&self) -> f32 {
        if self.vert {
            self.rect.height()
        } else {
            self.rect.width()
        }
    }
    fn cross(&self) -> f32 {
        if self.vert {
            self.rect.width()
        } else {
            self.rect.height()
        }
    }
    fn pt(&self, t: f32, c: f32) -> Pos2 {
        if self.vert {
            pos2(self.rect.left() + c, self.rect.top() + t)
        } else {
            pos2(self.rect.left() + t, self.rect.top() + c)
        }
    }
    fn span(&self, t: (f32, f32), c: (f32, f32)) -> Rect {
        Rect::from_min_max(self.pt(t.0, c.0), self.pt(t.1, c.1))
    }
    fn t_of(&self, p: Pos2) -> f32 {
        if self.vert {
            p.y - self.rect.top()
        } else {
            p.x - self.rect.left()
        }
    }
    fn along(&self, v: Vec2) -> f32 {
        if self.vert {
            v.y
        } else {
            v.x
        }
    }
}

pub(crate) fn draw(
    t: &mut Tracker,
    ctx: &egui::Context,
    model: &Model,
    preview: Option<TextureId>,
    now: f64,
) -> Vec<Intent> {
    t.head
        .feed(model.position_ms, model.playing, model.tempo, now);
    let screen = ctx.content_rect();
    let mut out = Vec::new();
    egui::Area::new(Id::unique("deadsh0w-tracker"))
        .order(Order::Background)
        .fixed_pos(screen.min)
        .constrain(false)
        .show(ctx, |ui| {
            ui.set_clip_rect(screen);
            ui.allocate_rect(screen, Sense::hover());
            ui.painter().rect_filled(screen, 0.0, BG);

            let landscape = screen.width() > screen.height();
            let short = screen.width().min(screen.height());
            let header_h = (short * 0.28).clamp(96.0, 150.0);
            let (header, rest) = screen.split_top_bottom_at_y(screen.top() + header_h);
            header_ui(t, ui, header, model, preview, &mut out);

            // a cue picked while the drawer is open takes its place
            if t.selected.is_some() && t.drawer_seen_selected != t.selected {
                t.drawer = false;
            }
            t.drawer_seen_selected = t.selected;
            let cue = t
                .selected
                .filter(|_| !t.drawer)
                .and_then(|id| t.cues.iter().find(|c| c.id == id).cloned());
            let (body, sheet) = match (cue.is_some() || t.drawer, landscape) {
                (false, _) => (rest, None),
                (true, true) => {
                    let w = (rest.width() * 0.42).clamp(300.0, 420.0);
                    let (a, b) = rest.split_left_right_at_x(rest.right() - w);
                    (a, Some(b))
                }
                (true, false) => {
                    // the drawer is tall: its cuts are picked by picture and need the room
                    let h = if cue.is_none() {
                        (rest.height() * 0.72).max(300.0)
                    } else {
                        (rest.height() * 0.5).clamp(300.0, 430.0)
                    };
                    let (a, b) = rest.split_top_bottom_at_y(rest.bottom() - h);
                    (a, Some(b))
                }
            };
            body_ui(t, ui, body, rest, landscape, model, now, &mut out);
            match (sheet, cue) {
                (Some(rect), Some(cue)) => sheet_ui(t, ui, rect, landscape, &cue, model, &mut out),
                (Some(rect), None) => {
                    t.sheet_for = None;
                    drawer_ui(t, ui, rect, landscape, model, &mut out);
                }
                _ => t.sheet_for = None,
            }
        });
    if model.playing {
        ctx.request_repaint();
    }
    out
}

// ---------------------------------------------------------------- header

fn header_ui(
    t: &mut Tracker,
    ui: &Ui,
    rect: Rect,
    model: &Model,
    preview: Option<TextureId>,
    out: &mut Vec<Intent>,
) {
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 0.0, PANEL);
    p.line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(1.0, LINE),
    );

    // left: the renderer output, 16:9
    let h = rect.height() - 2.0 * GAP;
    let w = (h * 16.0 / 9.0).min(rect.width() * 0.5);
    let view = Rect::from_min_size(rect.min + vec2(GAP, GAP), vec2(w, w * 9.0 / 16.0));
    p.rect_filled(view, 2.0, Color32::from_rgb(2, 3, 4));
    t.preview_at = Some(Rect::from_min_max(
        view.min,
        pos2(view.right(), view.bottom() - 17.0),
    ));
    match preview {
        Some(tex) => {
            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            p.image(tex, view, uv, Color32::WHITE);
        }
        None => {
            p.text(
                view.center(),
                Align2::CENTER_CENTER,
                "NO OUTPUT",
                FontId::monospace(11.0),
                DIM,
            );
        }
    }
    p.rect_stroke(view, 2.0, Stroke::new(1.0, LINE), StrokeKind::Inside);
    // the output is the handle of its own controls: tap it for the drawer
    if !model.controls.is_empty() {
        let tap = ui.interact(view, Id::unique("tracker-drawer"), Sense::click());
        if tap.clicked() {
            t.drawer = !t.drawer;
        }
        let tag = Rect::from_min_size(pos2(view.right() - 46.0, view.top()), vec2(46.0, 18.0));
        let fill = if t.drawer {
            TEAL
        } else {
            Color32::from_black_alpha(190)
        };
        p.rect_filled(tag, 0.0, fill);
        p.text(
            tag.center(),
            Align2::CENTER_CENTER,
            "MIX",
            FontId::monospace(11.0),
            Color32::WHITE,
        );
    }
    let small = FontId::proportional(11.0);
    if !model.preset.is_empty() {
        let strip = Rect::from_min_max(pos2(view.left(), view.bottom() - 17.0), view.max);
        p.rect_filled(strip, 0.0, Color32::from_black_alpha(190));
        let label = fit(&p, preset_name(&model.preset), &small, strip.width() - 10.0);
        p.text(
            strip.left_center() + vec2(5.0, 0.0),
            Align2::LEFT_CENTER,
            label,
            small.clone(),
            TEXT,
        );
    }
    if !model.cut.is_empty() {
        let label = fit(
            &p,
            &format!("CUT {}", model.cut),
            &small,
            view.width() - 16.0,
        );
        let size = p.layout_no_wrap(label.clone(), small.clone(), TEXT).size();
        let tag = Rect::from_min_size(view.min + vec2(3.0, 3.0), size + vec2(8.0, 3.0));
        p.rect_filled(tag, 2.0, ORANGE);
        p.text(
            tag.center(),
            Align2::CENTER_CENTER,
            label,
            small,
            Color32::WHITE,
        );
    }

    // right: the decks
    let list = Rect::from_min_max(
        pos2(view.right() + GAP, rect.top() + GAP),
        rect.max - vec2(GAP, GAP),
    );
    if model.decks.is_empty() {
        p.text(
            list.center(),
            Align2::CENTER_CENTER,
            "NO DECKS",
            FontId::monospace(12.0),
            DIM,
        );
        return;
    }
    let n = model.decks.len() as f32;
    let gap = 4.0;
    let row_h = ((list.height() - gap * (n - 1.0)) / n).min(58.0);
    for (i, deck) in model.decks.iter().enumerate() {
        let row = Rect::from_min_size(
            pos2(list.left(), list.top() + i as f32 * (row_h + gap)),
            vec2(list.width(), row_h),
        );
        let resp = ui.interact(
            row,
            Id::unique(("tracker-deck", deck.player)),
            Sense::click(),
        );
        if resp.clicked() {
            // the deck in the lane is the handle of its own controls, when it has some
            if deck.player == model.focus && model.controls.iter().any(input_control) {
                t.drawer = true;
                t.tab = Tab::Input;
            }
            out.push(Intent::Focus(deck.player));
        }
        deck_row(&p, row, deck, deck.player == model.focus);
    }
}

fn deck_row(p: &Painter, row: Rect, deck: &Deck, focused: bool) {
    let fill = if focused {
        Color32::from_rgb(0x10, 0x2c, 0x2c)
    } else {
        RAISED
    };
    p.rect_filled(row, 4.0, fill);
    if focused {
        p.rect_stroke(row, 4.0, Stroke::new(1.5, TEAL), StrokeKind::Inside);
    }
    let two_lines = row.height() >= 38.0;

    // player number, with the on-air dot
    let badge_w = 30.0;
    let badge = Rect::from_min_size(row.min, vec2(badge_w, row.height()));
    p.text(
        badge.center() + vec2(-1.0, 0.0),
        Align2::CENTER_CENTER,
        deck.player,
        FontId::monospace(if two_lines { 20.0 } else { 15.0 }),
        if focused { Color32::WHITE } else { TEXT },
    );
    let dot = pos2(
        badge.right() + 5.0,
        row.center().y - if two_lines { 8.0 } else { 0.0 },
    );
    if deck.on_air {
        p.circle_filled(dot, 4.5, RED);
    } else {
        p.circle_stroke(dot, 4.0, Stroke::new(1.0, DIM));
    }
    // play state: a triangle or two bars
    let icon = if two_lines {
        pos2(dot.x, row.center().y + 9.0)
    } else {
        pos2(dot.x + 14.0, row.center().y)
    };
    if deck.playing {
        p.add(Shape::convex_polygon(
            vec![
                icon + vec2(-4.0, -5.0),
                icon + vec2(5.0, 0.0),
                icon + vec2(-4.0, 5.0),
            ],
            TEAL,
            Stroke::NONE,
        ));
    } else {
        for dx in [-3.5, 1.5] {
            p.rect_filled(
                Rect::from_min_size(icon + vec2(dx, -4.5), vec2(2.5, 9.0)),
                0.0,
                DIM,
            );
        }
    }

    // bpm on the right, track in the middle
    let bpm_font = FontId::monospace(13.0);
    let bpm = if deck.bpm > 0.0 {
        format!("{:.1}", deck.bpm)
    } else {
        "--.-".to_owned()
    };
    let right = row.right() - 7.0;
    let bpm_w = p
        .layout_no_wrap(bpm.clone(), bpm_font.clone(), TEXT)
        .size()
        .x;
    let text_left = if two_lines {
        dot.x + 11.0
    } else {
        icon.x + 11.0
    };
    let text_w = (right - bpm_w - 8.0 - text_left).max(0.0);
    let title_font = FontId::proportional(13.0);
    let title = if deck.title.is_empty() {
        "(no track)"
    } else {
        &deck.title
    };
    let title_color = if deck.title.is_empty() { DIM } else { TEXT };
    if two_lines {
        let top = row.center().y - 8.0;
        let bottom = row.center().y + 9.0;
        p.text(
            pos2(text_left, top),
            Align2::LEFT_CENTER,
            fit(p, title, &title_font, text_w),
            title_font,
            title_color,
        );
        let sub = FontId::proportional(11.0);
        p.text(
            pos2(text_left, bottom),
            Align2::LEFT_CENTER,
            fit(p, &deck.artist, &sub, text_w),
            sub.clone(),
            DIM,
        );
        p.text(
            pos2(right, top),
            Align2::RIGHT_CENTER,
            bpm,
            bpm_font,
            if deck.master { ORANGE } else { TEXT },
        );
        let tag = match (deck.master, deck.key.is_empty()) {
            (true, true) => "MASTER".to_owned(),
            (true, false) => format!("M {}", deck.key),
            (false, _) => deck.key.clone(),
        };
        p.text(pos2(right, bottom), Align2::RIGHT_CENTER, tag, sub, DIM);
    } else {
        let line = if deck.artist.is_empty() || deck.title.is_empty() {
            title.to_owned()
        } else {
            format!("{title} · {}", deck.artist)
        };
        p.text(
            pos2(text_left, row.center().y),
            Align2::LEFT_CENTER,
            fit(p, &line, &title_font, text_w),
            title_font,
            title_color,
        );
        p.text(
            pos2(right, row.center().y),
            Align2::RIGHT_CENTER,
            bpm,
            bpm_font,
            if deck.master { ORANGE } else { TEXT },
        );
    }
}

// ------------------------------------------------------------------ body

#[allow(clippy::too_many_lines, clippy::too_many_arguments)]
fn body_ui(
    t: &mut Tracker,
    ui: &Ui,
    body: Rect,
    full: Rect,
    landscape: bool,
    model: &Model,
    now: f64,
    out: &mut Vec<Intent>,
) {
    let ax = Axis {
        vert: !landscape,
        rect: body,
    };
    let p = ui.painter_at(body);
    let len = ax.len();
    let duration = f64::from(model.duration_ms);
    let has_track = duration > 0.0;
    let pos = if has_track {
        t.head.at(now).min(duration)
    } else {
        t.head.at(now)
    };
    let grid = t.grid;

    // the zoom is ms per point; the default shows ~16 bars on the whole lane,
    // measured without the sheet so opening it does not rescale the lane
    let full_len = if landscape {
        full.width()
    } else {
        full.height()
    };
    let default_mpp = logic::default_ms_per_pt(grid.map(|g| g.beat_ms), full_len);
    let mut mpp = t
        .zoom
        .unwrap_or(default_mpp)
        .clamp(MIN_MS_PER_PT, MAX_MS_PER_PT);
    let pinching = ui.input(|i| i.multi_touch().is_some());
    let pinch = ui.input(|i| i.zoom_delta());
    if (pinch - 1.0).abs() > f32::EPSILON && (pinching || ui.rect_contains_pointer(body)) {
        mpp = (mpp / pinch).clamp(MIN_MS_PER_PT, MAX_MS_PER_PT);
        t.zoom = Some(mpp);
    }

    // three timelines across: the waveform, V1Z's cues, the cuts' cues
    let cross = ax.cross();
    let split = (cross * 0.46).round();
    let mid = ((split + cross) / 2.0).round();
    let (wc0, wc1) = (0.0, split - 1.0);
    let (cc0, cc1) = (split + 1.0, cross);
    let (vc, kc) = ((cc0, mid - 1.0), (mid + 1.0, cc1));
    let wave_rect = ax.span((0.0, len), (wc0, wc1));
    let cue_rect = ax.span((0.0, len), (cc0, cc1));

    // touches on the lanes: drag scrubs the view, tap/long-press drops a cue
    let wave = ui.interact(
        wave_rect,
        Id::unique("tracker-wave"),
        Sense::click_and_drag(),
    );
    let lane = ui.interact(
        cue_rect,
        Id::unique("tracker-cues"),
        Sense::click_and_drag(),
    );
    if t.live {
        t.view_ms = pos;
    }
    if !pinching {
        for r in [&wave, &lane] {
            let d = ax.along(r.drag_delta());
            if r.dragged() && d != 0.0 {
                t.live = false;
                t.view_ms -= f64::from(d * mpp);
            }
        }
    }
    if has_track {
        t.view_ms = t.view_ms.clamp(0.0, duration);
    }
    // the picture moves in whole device pixels, so nothing shimmers as it scrolls
    let px_ms = f64::from(mpp / ui.ctx().pixels_per_point().max(0.5));
    let view = (t.view_ms / px_ms).round() * px_ms;
    let head_t = (len * HEAD_AT).round();
    let to_t = |ms: f64| head_t + ((ms - view) / f64::from(mpp)) as f32;
    let to_ms = |pt: f32| view + f64::from((pt - head_t) * mpp);

    if let Some(grid) = grid.filter(|_| !t.track.is_empty()) {
        let dropped = if lane.clicked() {
            lane.interact_pointer_pos()
        } else if wave.secondary_clicked() {
            wave.interact_pointer_pos()
        } else {
            None
        };
        if let Some(at) = dropped {
            let beat = grid.snap(to_ms(ax.t_of(at)), model.duration_ms);
            let c = if ax.vert {
                at.x - ax.rect.left()
            } else {
                at.y - ax.rect.top()
            };
            // the lane the finger is on says what kind of cue this is
            let action = if c >= kc.0 && lane.clicked() {
                let cut = t.last_cut.clone().or_else(|| model.cuts.first().cloned());
                CueAction::Cut(cut.unwrap_or_default())
            } else {
                t.last_action.clone()
            };
            t.selected = t.add_cue(beat, action);
        } else if wave.clicked() {
            t.selected = None;
        }
    }

    // backgrounds: the track's extent is lit, outside it is void
    let (first_ms, last_ms) = (to_ms(0.0).max(0.0), to_ms(len));
    let last_ms = if has_track {
        last_ms.min(duration)
    } else {
        last_ms
    };
    if has_track && last_ms > first_ms {
        let ext = (to_t(first_ms), to_t(last_ms));
        p.rect_filled(ax.span(ext, (wc0, wc1)), 0.0, LANE);
        p.rect_filled(ax.span(ext, vc), 0.0, PANEL);
        p.rect_filled(ax.span(ext, kc), 0.0, PANEL);
        waveform(
            &p,
            ax,
            model,
            pos,
            (first_ms, last_ms),
            (wc0, wc1),
            mpp,
            &to_t,
        );
    } else if !has_track {
        p.text(
            wave_rect.center(),
            Align2::CENTER_CENTER,
            "NO TRACK",
            FontId::monospace(14.0),
            DIM,
        );
    }

    if let (Some(grid), true) = (grid, last_ms > first_ms) {
        grid_lines(&p, ax, &grid, (first_ms, last_ms), (wc1, cross), mpp, &to_t);
    }

    // rekordbox cues: a line across the waveform and a flag with letter + name
    let flag_font = FontId::proportional(11.0);
    for c in &model.hot {
        let ct = to_t(f64::from(c.time_ms));
        if ct < -160.0 || ct > len + 2.0 {
            continue;
        }
        let color = parse_hex(&c.color).unwrap_or(if c.hot.is_empty() { RED } else { GREEN });
        p.rect_filled(ax.span((ct - 1.0, ct + 1.0), (wc0, wc1)), 0.0, color);
        let label = match (c.hot.is_empty(), c.name.is_empty()) {
            (true, true) => "cue".to_owned(),
            (false, true) => c.hot.clone(),
            (true, false) => c.name.clone(),
            (false, false) => format!("{} {}", c.hot, c.name),
        };
        let label = fit(&p, &label, &flag_font, 130.0);
        let size = p
            .layout_no_wrap(label.clone(), flag_font.clone(), color)
            .size();
        let flag = Rect::from_min_size(ax.pt(ct, wc0), vec2(size.x + 10.0, 17.0));
        p.rect_filled(flag, 0.0, color);
        p.text(
            flag.left_center() + vec2(5.0, 0.0),
            Align2::LEFT_CENTER,
            label,
            flag_font.clone(),
            ink_on(color),
        );
    }

    // our cues
    if let Some(grid) = grid {
        // a cue on both lines runs across both lanes
        for (cuts, lane_c) in [
            (Scope::V1z, vc),
            (Scope::Cuts, kc),
            (Scope::Both, (vc.0, kc.1)),
        ] {
            chips(
                t,
                ui,
                &p,
                ax,
                &grid,
                model.duration_ms,
                (cuts, lane_c),
                &to_t,
                &to_ms,
            );
        }
    }
    // each cue lane says what it is, at the end the track is coming from
    for (name, lane_c, color) in [("V1Z", vc, TEAL), ("CUTS", kc, ORANGE)] {
        let tag = if landscape {
            ax.pt(len - 6.0, lane_c.0 + 4.0)
        } else {
            ax.pt(len - 6.0, lane_c.0 + 6.0)
        };
        let align = if landscape {
            Align2::RIGHT_TOP
        } else {
            Align2::LEFT_BOTTOM
        };
        p.text(tag, align, name, FontId::monospace(11.0), scale(color, 0.8));
    }

    // the playhead
    let pt = to_t(pos);
    if (-4.0..=len + 4.0).contains(&pt) {
        p.rect_filled(
            ax.span((pt - 3.0, pt + 3.0), (0.0, cross)),
            0.0,
            Color32::from_rgba_unmultiplied(0xff, 0x45, 0x3a, 70),
        );
        p.rect_filled(
            ax.span((pt - 1.0, pt + 1.0), (0.0, cross)),
            0.0,
            Color32::WHITE,
        );
        let mut label = logic::clock(pos);
        if let Some(g) = grid {
            let (bar, beat) = Grid::bar_of(g.beat_at(pos).floor().max(1.0) as u32);
            label = format!("{label}  {bar}.{beat}");
        }
        let font = FontId::monospace(12.0);
        let size = p.layout_no_wrap(label.clone(), font.clone(), TEXT).size();
        // on the past side of the line, at the far edge of the waveform
        let corner = ax.pt(pt - 3.0, wc1 - 3.0);
        let tag = Rect::from_min_max(corner - size - vec2(10.0, 6.0), corner);
        p.rect_filled(tag, 2.0, Color32::from_black_alpha(215));
        p.text(
            tag.center(),
            Align2::CENTER_CENTER,
            label,
            font,
            Color32::WHITE,
        );
    }

    // zoom and live, at the far end of the waveform lane
    let size = vec2(TOUCH, TOUCH);
    let live_size = vec2(TOUCH + 18.0, TOUCH);
    let (minus, plus, live) = if landscape {
        let y = wave_rect.top() + GAP;
        let live = Rect::from_min_size(pos2(wave_rect.right() - GAP - live_size.x, y), live_size);
        let plus = Rect::from_min_size(pos2(live.left() - GAP - TOUCH, y), size);
        let minus = Rect::from_min_size(pos2(plus.left() - GAP - TOUCH, y), size);
        (minus, plus, live)
    } else {
        let y = wave_rect.bottom() - GAP - TOUCH;
        let minus = Rect::from_min_size(pos2(wave_rect.left() + GAP, y), size);
        let plus = Rect::from_min_size(pos2(minus.right() + GAP, y), size);
        let live = Rect::from_min_size(pos2(plus.right() + GAP, y), live_size);
        (minus, plus, live)
    };
    // the track's delay: true the grid up against the waveform, 5 ms a tap
    if !t.track.is_empty() {
        let label_size = vec2(TOUCH + 34.0, TOUCH);
        let (less, label, more) = if landscape {
            let y = wave_rect.top() + GAP;
            let more = Rect::from_min_size(pos2(minus.left() - GAP * 3.0 - TOUCH, y), size);
            let label = Rect::from_min_size(pos2(more.left() - label_size.x, y), label_size);
            let less = Rect::from_min_size(pos2(label.left() - TOUCH, y), size);
            (less, label, more)
        } else {
            let y = minus.top() - GAP - TOUCH;
            let less = Rect::from_min_size(pos2(wave_rect.left() + GAP, y), size);
            let label = Rect::from_min_size(pos2(less.right(), y), label_size);
            let more = Rect::from_min_size(pos2(label.right(), y), size);
            (less, label, more)
        };
        if body.contains_rect(less.union(more)) {
            if button(ui, less, "tracker-delay-less", "−", Look::Glass, 22.0) {
                t.nudge_delay(-5);
            }
            if button(ui, more, "tracker-delay-more", "+", Look::Glass, 22.0) {
                t.nudge_delay(5);
            }
            p.rect_filled(label, 2.0, Color32::from_black_alpha(190));
            p.text(
                label.center(),
                Align2::CENTER_CENTER,
                format!("{:+} ms", t.delay_ms()),
                FontId::monospace(12.0),
                if t.delay_ms() == 0 {
                    DIM
                } else {
                    Color32::WHITE
                },
            );
        }
    }
    // a live input's tempo: nudge it, or tap it in
    if model.live {
        let label_size = vec2(TOUCH + 34.0, TOUCH);
        let rows = if t.track.is_empty() { 1.0 } else { 2.0 };
        let (less, label, more, tap) = if landscape {
            let y = wave_rect.top() + GAP + (rows - 1.0) * (TOUCH + GAP);
            let tap = Rect::from_min_size(
                pos2(minus.left() - GAP * 3.0 - TOUCH * 1.4, y),
                vec2(TOUCH * 1.4, TOUCH),
            );
            let more = Rect::from_min_size(pos2(tap.left() - GAP - TOUCH, y), size);
            let label = Rect::from_min_size(pos2(more.left() - label_size.x, y), label_size);
            let less = Rect::from_min_size(pos2(label.left() - TOUCH, y), size);
            (less, label, more, tap)
        } else {
            let y = minus.top() - rows * (GAP + TOUCH);
            let less = Rect::from_min_size(pos2(wave_rect.left() + GAP, y), size);
            let label = Rect::from_min_size(pos2(less.right(), y), label_size);
            let more = Rect::from_min_size(pos2(label.right(), y), size);
            let tap = Rect::from_min_size(pos2(more.right() + GAP, y), vec2(TOUCH * 1.4, TOUCH));
            (less, label, more, tap)
        };
        if body.contains_rect(less.union(tap)) {
            let mut press = |key: &str| out.push(Intent::Set(key.into(), Setting::Press));
            if button(ui, less, "tracker-bpm-less", "−", Look::Glass, 22.0) {
                press("live.slower");
            }
            if button(ui, more, "tracker-bpm-more", "+", Look::Glass, 22.0) {
                press("live.faster");
            }
            if button(ui, tap, "tracker-bpm-tap", "TAP", Look::Glass, 13.0) {
                press("live.tap");
            }
            p.rect_filled(label, 2.0, Color32::from_black_alpha(190));
            p.text(
                label.center(),
                Align2::CENTER_CENTER,
                format!("{:.1} bpm", model.bpm),
                FontId::monospace(12.0),
                Color32::WHITE,
            );
        }
    }
    if body.contains_rect(minus.union(live)) {
        if button(ui, minus, "tracker-zoom-out", "−", Look::Glass, 22.0) {
            t.zoom = Some((mpp * 1.5).clamp(MIN_MS_PER_PT, MAX_MS_PER_PT));
        }
        if button(ui, plus, "tracker-zoom-in", "+", Look::Glass, 22.0) {
            t.zoom = Some((mpp / 1.5).clamp(MIN_MS_PER_PT, MAX_MS_PER_PT));
        }
        let look = if t.live { Look::GlassOn } else { Look::Call };
        if button(ui, live, "tracker-live", "LIVE", look, 13.0) {
            t.live = !t.live;
        }
    }
}

/// Colored columns mirrored around the lane's center: at most one rect per
/// pixel along time, in buckets fixed to track time so they do not shimmer.
#[allow(clippy::too_many_arguments)]
fn waveform(
    p: &Painter,
    ax: Axis,
    model: &Model,
    pos: f64,
    (first_ms, last_ms): (f64, f64),
    (c0, c1): (f32, f32),
    mpp: f32,
    to_t: &dyn Fn(f64) -> f32,
) {
    // the detailed waveform once the deck has sent it, the preview until then
    let columns = if model.detail.is_empty() {
        &model.columns
    } else {
        &model.detail
    };
    let n = columns.len();
    if n == 0 {
        return;
    }
    let col_ms = f64::from(model.duration_ms) / n as f64;
    // buckets are whole device pixels wide and fixed to track time: each
    // column of pixels shows the same slice of the track on every frame
    let px_ms = f64::from(mpp / p.ctx().pixels_per_point().max(0.5));
    let bucket_ms = px_ms * (col_ms / px_ms).floor().max(1.0);
    let k0 = (first_ms / bucket_ms).floor().max(0.0) as usize;
    let k1 = ((last_ms.min(f64::from(model.duration_ms)) / bucket_ms).ceil()).max(0.0) as usize;
    let loud = logic::loudest(columns);
    let mid = (c0 + c1) / 2.0;
    let half = (c1 - c0) / 2.0 - 3.0;
    let mut mesh = Mesh::default();
    for k in k0..k1 {
        let a = ((k as f64 * bucket_ms / col_ms) as usize).min(n - 1);
        let b = (((k + 1) as f64 * bucket_ms / col_ms).ceil() as usize).clamp(a + 1, n);
        let cols = &columns[a..b];
        let Some(col) = cols.iter().max_by_key(|c| c[0].max(c[1]).max(c[2])) else {
            continue;
        };
        let Some((height, [r, g, b])) = logic::column_look(*col, loud) else {
            continue;
        };
        let start = k as f64 * bucket_ms;
        // what has played is dimmed
        let color = if start + bucket_ms / 2.0 < pos {
            Color32::from_rgb(r / 3, g / 3, b / 3)
        } else {
            Color32::from_rgb(r, g, b)
        };
        let h = (height * half).max(0.5);
        mesh.add_colored_rect(
            ax.span((to_t(start), to_t(start + bucket_ms)), (mid - h, mid + h)),
            color,
        );
    }
    p.add(Shape::mesh(mesh));
}

/// A faint line each beat, stronger each bar, strongest and numbered every 4 bars.
fn grid_lines(
    p: &Painter,
    ax: Axis,
    grid: &Grid,
    (first_ms, last_ms): (f64, f64),
    (label_c, cross): (f32, f32),
    mpp: f32,
    to_t: &dyn Fn(f64) -> f32,
) {
    let beat_pt = (grid.beat_ms / f64::from(mpp)) as f32;
    // when zoomed far out, thin the numbered lines so they stay apart
    let mut stride = 1_u32;
    while beat_pt * 16.0 * (stride as f32) < 26.0 && stride < 64 {
        stride *= 2;
    }
    let b0 = grid.beat_at(first_ms).ceil().max(1.0) as u32;
    let b1 = grid.beat_at(last_ms).floor().max(0.0) as u32;
    let font = FontId::monospace(10.0);
    for beat in b0..=b1 {
        let (bar, in_bar) = Grid::bar_of(beat);
        let phrase = (beat - 1) % 16 == 0;
        let alpha = if phrase {
            if ((beat - 1) / 16) % stride != 0 {
                continue;
            }
            120
        } else if in_bar == 1 {
            if beat_pt * 4.0 < 6.0 {
                continue;
            }
            46
        } else {
            if beat_pt < 6.0 {
                continue;
            }
            16
        };
        let bt = to_t(grid.time_of(beat)).round();
        p.line_segment(
            [ax.pt(bt, 0.0), ax.pt(bt, cross)],
            Stroke::new(1.0, Color32::from_white_alpha(alpha)),
        );
        if phrase {
            // just past the line, at the far edge of the waveform
            let (at, align) = if ax.vert {
                (ax.pt(bt + 2.0, label_c - 3.0), Align2::RIGHT_TOP)
            } else {
                (ax.pt(bt + 3.0, label_c - 2.0), Align2::LEFT_BOTTOM)
            };
            p.text(at, align, bar, font.clone(), STEEL);
        }
    }
}

/// The renderer cues: chips in the cue lane, cascading where they are close.
#[allow(clippy::too_many_arguments)]
fn chips(
    t: &mut Tracker,
    ui: &Ui,
    p: &Painter,
    ax: Axis,
    grid: &Grid,
    duration_ms: u32,
    (scope, (c0, c1)): (Scope, (f32, f32)),
    to_t: &dyn Fn(f64) -> f32,
    to_ms: &dyn Fn(f32) -> f64,
) {
    // a cue on both lines takes the whole width, so it reads as both
    let slots: usize = if scope == Scope::Both { 1 } else { 2 };
    let chip_len = if ax.vert { 40.0 } else { 116.0 };
    let len = ax.len();
    let mut order: Vec<Cue> = t
        .cues
        .iter()
        .filter(|c| c.scope() == scope)
        .cloned()
        .collect();
    order.sort_by_key(|c| (c.beat, c.id));
    let mut slot_end = [f32::MIN; 2];
    let font = FontId::proportional(12.0);
    for cue in order {
        let t0 = to_t(grid.time_of(cue.beat));
        let slot = (0..slots).find(|k| slot_end[*k] <= t0).unwrap_or_else(|| {
            (0..slots)
                .min_by(|a, b| slot_end[*a].total_cmp(&slot_end[*b]))
                .unwrap_or(0)
        });
        slot_end[slot] = t0 + chip_len + 2.0;
        if t0 > len || t0 + chip_len < 0.0 {
            continue;
        }
        let from = c0 + slot as f32 * ((c1 - c0) / slots as f32) + 2.0;
        // portrait: a chip runs to the lane's edge, later ones overlap it;
        // landscape: chips sit in rows
        let to = if ax.vert {
            c1 - 3.0
        } else {
            from + (c1 - c0) / slots as f32 - 4.0
        };
        let rect = ax.span((t0, t0 + chip_len), (from, to));
        let grow = ((TOUCH - rect.width()) / 2.0).max(0.0);
        let grow_y = ((TOUCH - rect.height()) / 2.0).max(0.0);
        let hit = rect.expand2(vec2(grow, grow_y)).intersect(ax.rect);
        let resp = ui.interact(
            hit,
            Id::unique(("tracker-chip", cue.id)),
            Sense::click_and_drag(),
        );
        if resp.drag_started() {
            if let Some(at) = resp.interact_pointer_pos() {
                t.drag = Some(ChipDrag {
                    id: cue.id,
                    grab: ax.t_of(at) - t0,
                });
            }
        }
        if resp.dragged() {
            if let (Some(drag), Some(at)) = (&t.drag, resp.interact_pointer_pos()) {
                if drag.id == cue.id {
                    let beat = grid.snap(to_ms(ax.t_of(at) - drag.grab), duration_ms);
                    if let Some(c) = t.cue_mut(cue.id) {
                        c.beat = beat;
                    }
                }
            }
        }
        if resp.drag_stopped() {
            t.drag = None;
            t.commit();
        }
        if resp.clicked() {
            t.selected = if t.selected == Some(cue.id) {
                None
            } else {
                Some(cue.id)
            };
        }

        let color = cue_color(&cue);
        let selected = t.selected == Some(cue.id);
        let held = resp.dragged() || resp.is_pointer_button_down_on();
        // the beat itself: a tick across the lane, then the chip after it
        p.rect_filled(ax.span((t0 - 1.0, t0 + 1.0), (c0, c1)), 0.0, color);
        let fill = if selected {
            color
        } else {
            scale(color, if held { 0.6 } else { 0.38 })
        };
        p.rect_filled(rect, 3.0, fill);
        p.rect_stroke(
            rect,
            3.0,
            if selected {
                Stroke::new(2.0, Color32::WHITE)
            } else {
                Stroke::new(1.0, color)
            },
            StrokeKind::Inside,
        );
        let label = fit(p, &cue.label(), &font, rect.width() - 12.0);
        let ink = if selected {
            ink_on(color)
        } else {
            Color32::WHITE
        };
        p.text(
            rect.left_center() + vec2(7.0, 0.0),
            Align2::LEFT_CENTER,
            label,
            font.clone(),
            ink,
        );
    }
}

// ---------------------------------------------------------------- drawer

/// The drawer's pages.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tab {
    /// Switches and levels.
    Mix,
    /// V1Z's scenes (the presets), by folder and picture.
    Scenes,
    /// The cuts, by picture.
    Cuts,
    /// The input in the lane (the microphone), when it has controls.
    Input,
}

/// A control of the input in the lane: the host names those `mic.` or `live.`.
fn input_control(c: &Control) -> bool {
    c.key.starts_with("mic.") || c.key.starts_with("live.")
}

/// The folder a scene is in: "" at the top.
fn scene_dir(name: &str) -> &str {
    name.rsplit_once('/').map_or("", |(dir, _)| dir)
}

/// How many pictures of scenes are kept before the ones off screen are let go.
const SCENE_THUMBS: usize = 240;

/// The renderer's controls: switches first, then levels and choices.
fn drawer_ui(
    t: &mut Tracker,
    ui: &mut Ui,
    rect: Rect,
    landscape: bool,
    model: &Model,
    out: &mut Vec<Intent>,
) {
    const PER: usize = 3;
    load_thumbs(t, ui, model);
    let thumbs = t.thumbs.clone();
    ui.interact(
        rect,
        Id::unique("tracker-drawer-bg"),
        Sense::click_and_drag(),
    );
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 0.0, PANEL);
    let edge = if landscape {
        Rect::from_min_size(rect.min, vec2(2.0, rect.height()))
    } else {
        Rect::from_min_size(rect.min, vec2(rect.width(), 2.0))
    };
    p.rect_filled(edge, 0.0, TEAL);
    let inner = rect.shrink(8.0);
    let close = Rect::from_min_size(pos2(inner.right() - 76.0, inner.top()), vec2(76.0, 34.0));
    let has_input = model.controls.iter().any(input_control);
    if t.tab == Tab::Input && !has_input {
        t.tab = Tab::Mix;
    }
    let tabs = [
        (Tab::Mix, "MIX"),
        (Tab::Scenes, "SCENES"),
        (Tab::Cuts, "CUTS"),
        (Tab::Input, "INPUT"),
    ];
    let tab_w = ((inner.width() - 76.0 - GAP * 4.0) / 4.0).min(78.0);
    for (i, (tab, label)) in tabs.into_iter().enumerate() {
        if tab == Tab::Input && !has_input {
            continue;
        }
        let at = Rect::from_min_size(
            pos2(inner.left() + i as f32 * (tab_w + GAP), inner.top()),
            vec2(tab_w, 34.0),
        );
        let look = if t.tab == tab { Look::On } else { Look::Plain };
        if button(ui, at, ("tracker-tab", label), label, look, 11.0) {
            t.tab = tab;
        }
    }
    let tab = t.tab;
    // every folder of scenes, found once per list
    if t.scene_dirs.0 != model.presets.len() {
        let mut dirs: Vec<String> = model
            .presets
            .iter()
            .map(|n| scene_dir(n).to_owned())
            .collect();
        dirs.sort();
        dirs.dedup();
        t.scene_dirs = (model.presets.len(), dirs);
        if !t.scene_dirs.1.contains(&t.scene_dir) {
            t.scene_dir = scene_dir(&model.preset).to_owned();
        }
    }
    let dirs = t.scene_dirs.1.clone();
    let mut dir = t.scene_dir.clone();
    let mut open = t.scene_open;
    let mut wanted: Vec<String> = vec![];
    if button(
        ui,
        close,
        "tracker-drawer-close",
        "CLOSE",
        Look::Plain,
        12.0,
    ) {
        t.drawer = false;
    }
    let list = Rect::from_min_max(pos2(inner.left(), close.bottom() + GAP), inner.max);
    let set =
        |out: &mut Vec<Intent>, c: &Control, v: Setting| out.push(Intent::Set(c.key.clone(), v));
    ui.scope_builder(UiBuilder::new().max_rect(list), |ui| {
        ui.set_clip_rect(list);
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        egui::ScrollArea::vertical()
            .id_salt("tracker-drawer-list")
            .auto_shrink(false)
            .show(ui, |ui| {
                let w = ui.available_width();
                let bw = (w - GAP * (PER as f32 - 1.0)) / PER as f32;
                let cell = |r: Rect, j: usize| {
                    Rect::from_min_size(r.min + vec2(j as f32 * (bw + GAP), 0.0), vec2(bw, TOUCH))
                };
                // what to do now comes first, then the switches
                let switches: Vec<&Control> = model
                    .controls
                    .iter()
                    .filter(|c| {
                        (tab == Tab::Mix && !input_control(c))
                            || (tab == Tab::Input && input_control(c))
                    })
                    .filter(|c| matches!(c.value, Setting::Press))
                    .chain(
                        model
                            .controls
                            .iter()
                            .filter(|c| {
                                (tab == Tab::Mix && !input_control(c))
                                    || (tab == Tab::Input && input_control(c))
                            })
                            .filter(|c| matches!(c.value, Setting::On(_))),
                    )
                    .collect();
                for row in switches.chunks(PER) {
                    let (r, _) = ui.allocate_exact_size(vec2(w, TOUCH + GAP), Sense::hover());
                    for (j, c) in row.iter().enumerate() {
                        let (on, next) = match c.value {
                            Setting::On(on) => (on, Setting::On(!on)),
                            _ => (false, Setting::Press),
                        };
                        let look = match (&c.value, on) {
                            (Setting::Press, _) => Look::Call,
                            (_, true) => Look::On,
                            _ => Look::Plain,
                        };
                        if button(
                            ui,
                            cell(r, j),
                            ("tracker-switch", &c.key),
                            &c.label,
                            look,
                            12.0,
                        ) {
                            set(out, c, next);
                        }
                    }
                }
                for c in &model.controls {
                    // the cuts have a page of their own, the scenes another
                    if tab == Tab::Scenes
                        || (tab == Tab::Cuts) != (c.key == "cut")
                        || (tab == Tab::Input) != input_control(c)
                    {
                        continue;
                    }
                    match &c.value {
                        Setting::On(_) | Setting::Press => {}
                        Setting::Level(v) => {
                            let (r, _) =
                                ui.allocate_exact_size(vec2(w, TOUCH + GAP), Sense::hover());
                            let bar = Rect::from_min_size(r.min, vec2(w, TOUCH));
                            let resp = ui.interact(
                                bar,
                                Id::unique(("tracker-level", &c.key)),
                                Sense::click_and_drag(),
                            );
                            let mut v = v.clamp(0.0, 1.0);
                            let held = resp.dragged()
                                || resp.clicked()
                                || resp.is_pointer_button_down_on();
                            if let (true, Some(at)) = (held, resp.interact_pointer_pos()) {
                                let to = ((at.x - bar.left()) / bar.width()).clamp(0.0, 1.0);
                                if (to - v).abs() > 0.004 {
                                    v = to;
                                    set(out, c, Setting::Level(to));
                                }
                            }
                            let p = ui.painter();
                            p.rect_filled(bar, 3.0, RAISED);
                            let fill =
                                Rect::from_min_size(bar.min, vec2(bar.width() * v, bar.height()));
                            p.rect_filled(fill, 3.0, scale(TEAL, 0.55));
                            p.rect_stroke(bar, 3.0, Stroke::new(1.0, LINE), StrokeKind::Inside);
                            p.text(
                                bar.left_center() + vec2(12.0, 0.0),
                                Align2::LEFT_CENTER,
                                &c.label,
                                FontId::proportional(13.0),
                                Color32::WHITE,
                            );
                            p.text(
                                bar.right_center() - vec2(12.0, 0.0),
                                Align2::RIGHT_CENTER,
                                format!("{:.0}", v * 100.0),
                                FontId::monospace(12.0),
                                TEXT,
                            );
                        }
                        Setting::Pick(now) => {
                            let (h, _) = ui.allocate_exact_size(vec2(w, 26.0), Sense::hover());
                            ui.painter().text(
                                h.left_bottom() + vec2(2.0, -5.0),
                                Align2::LEFT_BOTTOM,
                                &c.label,
                                FontId::monospace(11.0),
                                DIM,
                            );
                            // the cuts are picked by their picture
                            if c.key == "cut" {
                                let tile = (w - GAP * (PER as f32 - 1.0)) / PER as f32;
                                let tall = tile * 9.0 / 16.0 + 18.0;
                                for row in c.options.chunks(PER) {
                                    let (r, _) =
                                        ui.allocate_exact_size(vec2(w, tall + GAP), Sense::hover());
                                    for (j, o) in row.iter().enumerate() {
                                        let at = Rect::from_min_size(
                                            pos2(r.left() + j as f32 * (tile + GAP), r.top()),
                                            vec2(tile, tall),
                                        );
                                        let hit = ui.interact(
                                            at,
                                            Id::unique(("tracker-cut-tile", o)),
                                            Sense::click(),
                                        );
                                        if hit.clicked() {
                                            set(out, c, Setting::Pick(o.clone()));
                                        }
                                        let p = ui.painter();
                                        p.rect_filled(at, 2.0, Color32::from_rgb(2, 3, 4));
                                        let pic = Rect::from_min_size(
                                            at.min,
                                            vec2(tile, tile * 9.0 / 16.0),
                                        );
                                        if let Some(tex) = thumbs.get(o) {
                                            let uv =
                                                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                                            p.image(tex.id(), pic, uv, Color32::WHITE);
                                        }
                                        let name = if o.is_empty() { "off" } else { o.as_str() };
                                        let font = FontId::proportional(10.0);
                                        p.text(
                                            pos2(at.left() + 3.0, at.bottom() - 9.0),
                                            Align2::LEFT_CENTER,
                                            fit(p, name, &font, tile - 6.0),
                                            font,
                                            Color32::WHITE,
                                        );
                                        let edge = if o == now {
                                            Stroke::new(2.0, TEAL)
                                        } else {
                                            Stroke::new(1.0, LINE)
                                        };
                                        p.rect_stroke(at, 2.0, edge, StrokeKind::Inside);
                                    }
                                }
                                continue;
                            }
                            for row in c.options.chunks(PER) {
                                let (r, _) =
                                    ui.allocate_exact_size(vec2(w, TOUCH + GAP), Sense::hover());
                                for (j, o) in row.iter().enumerate() {
                                    let look = if o == now { Look::On } else { Look::Plain };
                                    let name = if o.is_empty() { "off" } else { o.as_str() };
                                    if button(
                                        ui,
                                        cell(r, j),
                                        ("tracker-pick", &c.key, o),
                                        name,
                                        look,
                                        12.0,
                                    ) {
                                        set(out, c, Setting::Pick(o.clone()));
                                    }
                                }
                            }
                        }
                    }
                }
                if tab == Tab::Scenes {
                    let chips = |ui: &mut Ui, names: &[(String, String)], on: &str, per: usize| {
                        let mut picked = None;
                        let cw = (w - GAP * (per as f32 - 1.0)) / per as f32;
                        for row in names.chunks(per) {
                            let (r, _) =
                                ui.allocate_exact_size(vec2(w, 36.0 + GAP), Sense::hover());
                            for (j, (path, label)) in row.iter().enumerate() {
                                let at = Rect::from_min_size(
                                    pos2(r.left() + j as f32 * (cw + GAP), r.top()),
                                    vec2(cw, 36.0),
                                );
                                let look = if path == on { Look::On } else { Look::Plain };
                                let font = FontId::proportional(11.0);
                                let text = fit(ui.painter(), label, &font, cw - 10.0);
                                if button(ui, at, ("tracker-scene-dir", path), &text, look, 11.0) {
                                    picked = Some(path.clone());
                                }
                            }
                        }
                        picked
                    };
                    // a folder is open on its scenes, or the folders show: the
                    // top ones, then those inside the one chosen
                    let top = dir.split('/').next().unwrap_or("").to_owned();
                    if open {
                        let (r, _) = ui.allocate_exact_size(vec2(w, 36.0 + GAP), Sense::hover());
                        let at = Rect::from_min_size(r.min, vec2(w, 36.0));
                        let font = FontId::proportional(12.0);
                        let name = if dir.is_empty() { "top" } else { &dir };
                        let text = fit(ui.painter(), &format!("<  {name}"), &font, w - 12.0);
                        if button(ui, at, "tracker-scene-up", &text, Look::Plain, 12.0) {
                            open = false;
                        }
                    } else {
                        let mut tops: Vec<(String, String)> = dirs
                            .iter()
                            .map(|d| d.split('/').next().unwrap_or("").to_owned())
                            .map(|d| (d.clone(), if d.is_empty() { "top".into() } else { d }))
                            .collect();
                        tops.dedup();
                        if let Some(to) = chips(ui, &tops, &top, 4) {
                            // a folder that holds scenes itself opens; else its folders show
                            open = dirs.contains(&to)
                                && !dirs.iter().any(|d| d.starts_with(&format!("{to}/")));
                            dir = to;
                        }
                        let top = dir.split('/').next().unwrap_or("").to_owned();
                        let subs: Vec<(String, String)> = dirs
                            .iter()
                            .filter(|d| !top.is_empty() && d.starts_with(&format!("{top}/")))
                            .map(|d| (d.clone(), d[top.len() + 1..].to_owned()))
                            .collect();
                        if !subs.is_empty() {
                            ui.allocate_exact_size(vec2(w, GAP), Sense::hover());
                            if let Some(to) = chips(ui, &subs, &dir, 3) {
                                dir = to;
                                open = true;
                            }
                        }
                    }
                    ui.allocate_exact_size(vec2(w, GAP), Sense::hover());
                    // the scenes of the folder, by picture
                    let here: Vec<&String> = model
                        .presets
                        .iter()
                        .filter(|n| scene_dir(n) == dir)
                        .collect();
                    let tile = (w - GAP * (PER as f32 - 1.0)) / PER as f32;
                    let tall = tile * 9.0 / 16.0 + 18.0;
                    for row in here.chunks(PER) {
                        let (r, _) = ui.allocate_exact_size(vec2(w, tall + GAP), Sense::hover());
                        if !ui.is_rect_visible(r) {
                            continue;
                        }
                        for (j, name) in row.iter().enumerate() {
                            let at = Rect::from_min_size(
                                pos2(r.left() + j as f32 * (tile + GAP), r.top()),
                                vec2(tile, tall),
                            );
                            let hit = ui.interact(
                                at,
                                Id::unique(("tracker-scene", *name)),
                                Sense::click(),
                            );
                            if hit.clicked() {
                                out.push(Intent::Fire(CueAction::Preset((*name).clone())));
                            }
                            let p = ui.painter();
                            p.rect_filled(at, 2.0, Color32::from_rgb(2, 3, 4));
                            let pic = Rect::from_min_size(at.min, vec2(tile, tile * 9.0 / 16.0));
                            match thumbs.get(*name) {
                                Some(tex) => {
                                    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                                    p.image(tex.id(), pic, uv, Color32::WHITE);
                                }
                                None => wanted.push((*name).clone()),
                            }
                            let font = FontId::proportional(10.0);
                            let label = name.rsplit('/').next().unwrap_or(name);
                            p.text(
                                pos2(at.left() + 3.0, at.bottom() - 9.0),
                                Align2::LEFT_CENTER,
                                fit(p, label, &font, tile - 6.0),
                                font,
                                Color32::WHITE,
                            );
                            let edge = if **name == model.preset {
                                Stroke::new(2.0, TEAL)
                            } else {
                                Stroke::new(1.0, LINE)
                            };
                            p.rect_stroke(at, 2.0, edge, StrokeKind::Inside);
                        }
                    }
                }
            });
    });
    t.scene_dir = dir;
    t.scene_open = open;
    if !wanted.is_empty() {
        // room for the pictures coming: let go of scenes' pictures off screen
        if t.thumbs.len() > SCENE_THUMBS {
            t.thumbs.retain(|name, _| !name.contains('/'));
        }
        out.push(Intent::Thumbs(wanted));
    }
}

// ----------------------------------------------------------------- sheet

/// A cut's preview that has arrived becomes a texture, once.
fn load_thumbs(t: &mut Tracker, ui: &Ui, model: &Model) {
    for th in &model.thumbs {
        if !t.thumbs.contains_key(&th.name) && th.rgba.len() == th.size[0] * th.size[1] * 4 {
            let image = egui::ColorImage::from_rgba_unmultiplied(th.size, &th.rgba);
            let handle = ui.ctx().load_texture(
                format!("cut-{}", th.name),
                image,
                egui::TextureOptions::LINEAR,
            );
            t.thumbs.insert(th.name.clone(), handle);
        }
    }
}

#[derive(Clone)]
enum Act {
    Set(CueAction),
    Scope(Scope),
    Nudge(i64),
    Fire,
    Delete,
    Close,
}

enum Row {
    Head(&'static str),
    Pick(CueAction, String),
}

#[allow(clippy::too_many_lines)]
fn sheet_ui(
    t: &mut Tracker,
    ui: &mut Ui,
    rect: Rect,
    landscape: bool,
    cue: &Cue,
    model: &Model,
    out: &mut Vec<Intent>,
) {
    // swallow touches so nothing under the sheet reacts
    ui.interact(rect, Id::unique("tracker-sheet"), Sense::click_and_drag());
    load_thumbs(t, ui, model);
    let thumbs = t.thumbs.clone();
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 0.0, PANEL);
    let color = cue_color(cue);
    let scope = cue.scope();
    if landscape {
        p.rect_filled(
            Rect::from_min_size(rect.min, vec2(2.0, rect.height())),
            0.0,
            color,
        );
    } else {
        p.rect_filled(
            Rect::from_min_size(rect.min, vec2(rect.width(), 2.0)),
            0.0,
            color,
        );
    }
    let inner = rect.shrink(8.0);

    // what is selected: where, when, what
    let (bar, beat) = Grid::bar_of(cue.beat);
    let mut title = if landscape {
        format!("{bar}.{beat}")
    } else {
        format!("CUE  {bar}.{beat}")
    };
    if let Some(g) = t.grid {
        title = format!("{title}  {}", logic::clock(g.time_of(cue.beat)));
    }
    let title_h = 22.0;
    let title_font = FontId::monospace(12.0);
    let title_w = p
        .layout_no_wrap(title.clone(), title_font.clone(), DIM)
        .size()
        .x;
    p.text(
        inner.left_top() + vec2(1.0, title_h / 2.0 - 2.0),
        Align2::LEFT_CENTER,
        title,
        title_font,
        DIM,
    );
    let name_font = FontId::proportional(13.0);
    let (buttons, list) = if landscape {
        let top = inner.top() + title_h;
        let w = (inner.width() * 0.47).round();
        (
            Rect::from_min_max(
                pos2(inner.left(), top),
                pos2(inner.left() + w, inner.bottom()),
            ),
            Rect::from_min_max(pos2(inner.left() + w + GAP, inner.top()), inner.max),
        )
    } else {
        let top = inner.top() + title_h;
        let h = 4.0 * TOUCH + 3.0 * GAP;
        (
            Rect::from_min_max(pos2(inner.left(), top), pos2(inner.right(), top + h)),
            Rect::from_min_max(pos2(inner.left(), top + h + GAP), inner.max),
        )
    };
    let name_w = if landscape {
        buttons.width() - title_w - 12.0
    } else {
        inner.width() - title_w - 12.0
    };
    p.text(
        inner.left_top() + vec2(title_w + 12.0, title_h / 2.0 - 2.0),
        Align2::LEFT_CENTER,
        fit(&p, &cue.label(), &name_font, name_w),
        name_font,
        Color32::WHITE,
    );

    let set = |label: &'static str, a: CueAction| (label, Act::Set(a));
    let next = set("NEXT", CueAction::PresetNext);
    let random = set(
        if landscape { "RAND" } else { "RANDOM" },
        CueAction::PresetRandom,
    );
    let blackout = set(
        if landscape { "BLACK" } else { "BLACKOUT" },
        CueAction::Blackout,
    );
    // which line the cue is on comes first: V1Z, the cuts, or both
    let lines = vec![
        ("V1Z", Act::Scope(Scope::V1z)),
        ("CUTS", Act::Scope(Scope::Cuts)),
        ("BOTH", Act::Scope(Scope::Both)),
    ];
    let v1z = vec![next, random, blackout];
    let back = vec![("− BAR", Act::Nudge(-4)), ("− BEAT", Act::Nudge(-1))];
    let on = vec![("+ BEAT", Act::Nudge(1)), ("+ BAR", Act::Nudge(4))];
    let ends = vec![
        (if landscape { "FIRE" } else { "FIRE NOW" }, Act::Fire),
        (if landscape { "DEL" } else { "DELETE" }, Act::Delete),
        ("CLOSE", Act::Close),
    ];
    let mut rows: Vec<Vec<(&'static str, Act)>> = vec![lines];
    if scope != Scope::Cuts {
        rows.push(v1z);
    }
    if landscape {
        rows.extend([back, on]);
    } else {
        rows.push(back.into_iter().chain(on).collect());
    }
    rows.push(ends);
    let mut hit: Option<Act> = None;
    let n = rows.len() as f32;
    let row_h = ((buttons.height() - GAP * (n - 1.0)) / n).min(54.0);
    for (i, row) in rows.iter().enumerate() {
        let m = row.len() as f32;
        let w = (buttons.width() - GAP * (m - 1.0)) / m;
        for (j, (label, act)) in row.iter().enumerate() {
            let r = Rect::from_min_size(
                buttons.min + vec2(j as f32 * (w + GAP), i as f32 * (row_h + GAP)),
                vec2(w, row_h),
            );
            let look = match act {
                Act::Set(a) if *a == cue.action => Look::On,
                Act::Scope(s) if *s == scope => Look::On,
                Act::Fire => Look::Call,
                Act::Delete => Look::Danger,
                _ => Look::Plain,
            };
            if button(ui, r, ("tracker-sheet-btn", i, j), label, look, 13.0) {
                hit = Some(act.clone());
            }
        }
    }

    // the long lists: cuts (when there are any), then the preset library
    let mut picks = Vec::with_capacity(model.cuts.len() + model.presets.len() + 3);
    if scope != Scope::V1z {
        picks.push(Row::Head("CUTS"));
        picks.push(Row::Pick(CueAction::Cut(String::new()), "cut off".into()));
        for c in &model.cuts {
            picks.push(Row::Pick(CueAction::Cut(c.clone()), c.clone()));
        }
    }
    if scope != Scope::Cuts && !model.presets.is_empty() {
        picks.push(Row::Head("PRESETS"));
        for name in &model.presets {
            picks.push(Row::Pick(
                CueAction::Preset(name.clone()),
                preset_name(name).to_owned(),
            ));
        }
    }
    p.rect_filled(list, 3.0, LANE);
    if picks.is_empty() {
        p.text(
            list.center(),
            Align2::CENTER_CENTER,
            "NO PRESET LIST",
            FontId::monospace(11.0),
            DIM,
        );
    } else {
        let row_font = FontId::proportional(14.0);
        // a sheet opening on a cue starts its list at that cue's choice; the
        // offset only holds once the list has been laid out, so ask for a few frames
        let frames = match t.sheet_for {
            Some((id, n)) if id == cue.id => n,
            _ => 0,
        };
        let jump = (frames < 3).then(|| {
            picks
                .iter()
                .position(|r| matches!(r, Row::Pick(a, _) if *a == cue.action))
                .unwrap_or(0)
        });
        t.sheet_for = Some((cue.id, frames.saturating_add(1)));
        ui.scope_builder(UiBuilder::new().max_rect(list), |ui| {
            ui.set_clip_rect(list);
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let mut area = egui::ScrollArea::vertical()
                .id_salt("tracker-sheet-list")
                .auto_shrink(false);
            if let Some(row) = jump {
                area = area.vertical_scroll_offset((row as f32 - 1.0).max(0.0) * TOUCH);
            }
            area.show_rows(ui, TOUCH, picks.len(), |ui, range| {
                for row in &picks[range] {
                    let (r, resp) =
                        ui.allocate_exact_size(vec2(ui.available_width(), TOUCH), Sense::click());
                    let p = ui.painter();
                    match row {
                        Row::Head(name) => {
                            p.text(
                                r.left_bottom() + vec2(10.0, -7.0),
                                Align2::LEFT_BOTTOM,
                                name,
                                FontId::monospace(11.0),
                                DIM,
                            );
                        }
                        Row::Pick(action, label) => {
                            let on = *action == cue.action
                                || matches!((action, &cue.cut), (CueAction::Cut(a), Some(b)) if a == b);
                            let c = action_color(action);
                            if on {
                                p.rect_filled(r, 0.0, scale(c, 0.45));
                                p.rect_filled(
                                    Rect::from_min_size(r.min, vec2(4.0, r.height())),
                                    0.0,
                                    c,
                                );
                            } else if resp.is_pointer_button_down_on() {
                                p.rect_filled(r, 0.0, RAISED);
                            }
                            // a cut shows what it looks like
                            let mut indent = 14.0;
                            if let (CueAction::Cut(_), Some(tex)) = (action, thumbs.get(label)) {
                                let h = r.height() - 6.0;
                                let pic = Rect::from_min_size(
                                    r.min + vec2(8.0, 3.0),
                                    vec2(h * 16.0 / 9.0, h),
                                );
                                let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                                p.image(tex.id(), pic, uv, Color32::WHITE);
                                indent = pic.width() + 18.0;
                            }
                            p.text(
                                r.left_center() + vec2(indent, 0.0),
                                Align2::LEFT_CENTER,
                                fit(p, label, &row_font, r.width() - indent - 12.0),
                                row_font.clone(),
                                if on { Color32::WHITE } else { TEXT },
                            );
                            if resp.clicked() {
                                hit = Some(Act::Set(action.clone()));
                            }
                        }
                    }
                    p.line_segment(
                        [r.left_bottom(), r.right_bottom()],
                        Stroke::new(1.0, Color32::from_white_alpha(12)),
                    );
                }
            });
        });
    }

    match hit {
        Some(Act::Set(action)) => {
            match &action {
                CueAction::Cut(name) => t.last_cut = Some(name.clone()),
                _ => t.last_action = action.clone(),
            }
            if let Some(c) = t.cue_mut(cue.id) {
                match (action, c.scope()) {
                    // on a cue on both lines a cut is its cut half
                    (CueAction::Cut(name), Scope::Both) => c.cut = Some(name),
                    (action, _) => c.action = action,
                }
            }
            t.commit();
        }
        Some(Act::Scope(to)) => {
            let last_cut = t.last_cut.clone().or_else(|| model.cuts.first().cloned());
            let last_v1z = t.last_action.clone();
            if let Some(c) = t.cue_mut(cue.id) {
                // keep each half the cue already has; fill the other from the last one used
                let (v1z, cut) = match (&c.action, &c.cut) {
                    (CueAction::Cut(name), _) => (None, Some(name.clone())),
                    (a, cut) => (Some(a.clone()), cut.clone()),
                };
                let v1z = v1z.unwrap_or(last_v1z);
                (c.action, c.cut) = match to {
                    Scope::V1z => (v1z, None),
                    Scope::Cuts => (CueAction::Cut(cut.or(last_cut).unwrap_or_default()), None),
                    // a blackout on both lines takes the cut off too
                    Scope::Both if v1z == CueAction::Blackout => {
                        (v1z, Some(cut.unwrap_or_default()))
                    }
                    Scope::Both => (v1z, Some(cut.or(last_cut).unwrap_or_default())),
                };
            }
            t.commit();
        }
        Some(Act::Nudge(by)) => {
            let mut beat = (i64::from(cue.beat) + by).max(1) as u32;
            if let Some(g) = t.grid {
                beat = beat.min(g.snap(f64::MAX, model.duration_ms));
            }
            if let Some(c) = t.cue_mut(cue.id) {
                c.beat = beat;
            }
            t.commit();
        }
        Some(Act::Fire) => out.extend(cue.actions().into_iter().map(Intent::Fire)),
        Some(Act::Delete) => t.remove_cue(cue.id),
        Some(Act::Close) => t.selected = None,
        None => {}
    }
}

// --------------------------------------------------------------- helpers

#[derive(Clone, Copy)]
enum Look {
    /// A normal choice.
    Plain,
    /// The choice that is on.
    On,
    /// Asks to be pressed.
    Call,
    Danger,
    /// Floating over the lane.
    Glass,
    /// Floating over the lane, and on.
    GlassOn,
}

fn button(
    ui: &Ui,
    rect: Rect,
    id: impl std::hash::Hash + std::fmt::Debug,
    label: &str,
    look: Look,
    size: f32,
) -> bool {
    let resp = ui.interact(rect, Id::unique(id), Sense::click());
    let down = resp.is_pointer_button_down_on();
    let (fill, line, ink) = match look {
        Look::Plain => (RAISED, LINE, TEXT),
        Look::On => (TEAL, TEAL, Color32::WHITE),
        Look::Call => (scale(ORANGE, 0.35), ORANGE, Color32::WHITE),
        Look::Danger => (scale(RED, 0.22), scale(RED, 0.7), TEXT),
        Look::Glass => (Color32::from_black_alpha(200), LINE, TEXT),
        Look::GlassOn => (Color32::from_black_alpha(200), TEAL, TEAL),
    };
    let fill = if down { lighten(fill) } else { fill };
    let p = ui.painter();
    p.rect_filled(rect, 4.0, fill);
    p.rect_stroke(rect, 4.0, Stroke::new(1.0, line), StrokeKind::Inside);
    let font = FontId::proportional(size);
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        fit(p, label, &font, rect.width() - 6.0),
        font,
        ink,
    );
    resp.clicked()
}

/// A cue's color says its line: V1Z teal, cuts orange, both violet.
fn cue_color(cue: &Cue) -> Color32 {
    match cue.scope() {
        Scope::Both => Color32::from_rgb(0x9b, 0x6d, 0xff),
        _ => action_color(&cue.action),
    }
}

fn action_color(a: &CueAction) -> Color32 {
    match a {
        CueAction::PresetNext | CueAction::PresetRandom | CueAction::Preset(_) => TEAL,
        CueAction::Cut(_) => ORANGE,
        CueAction::Blackout => STEEL,
    }
}

/// The text, cut with an ellipsis to fit `max_w`.
fn fit(p: &Painter, text: &str, font: &FontId, max_w: f32) -> String {
    let width = |s: String| p.layout_no_wrap(s, font.clone(), Color32::WHITE).size().x;
    if width(text.to_owned()) <= max_w {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    let cut = |n: usize| -> String {
        let mut s: String = chars[..n].iter().collect();
        s.truncate(s.trim_end().len());
        s.push('…');
        s
    };
    // the longest prefix that fits
    let (mut lo, mut hi) = (0, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if width(cut(mid)) <= max_w {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    if lo == 0 {
        String::new()
    } else {
        cut(lo)
    }
}

fn parse_hex(s: &str) -> Option<Color32> {
    let h = s.strip_prefix('#')?;
    if h.len() != 6 || !h.is_ascii() {
        return None;
    }
    let v = u32::from_str_radix(h, 16).ok()?;
    Some(Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

/// Black or white, whichever reads on the color (the web's rule).
fn ink_on(c: Color32) -> Color32 {
    let luma = 0.3 * f32::from(c.r()) + 0.59 * f32::from(c.g()) + 0.11 * f32::from(c.b());
    if luma > 110.0 {
        Color32::BLACK
    } else {
        Color32::WHITE
    }
}

fn scale(c: Color32, f: f32) -> Color32 {
    let s = |v: u8| (f32::from(v) * f).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb(s(c.r()), s(c.g()), s(c.b()))
}

fn lighten(c: Color32) -> Color32 {
    let s = |v: u8| v.saturating_add(38);
    Color32::from_rgba_premultiplied(s(c.r()), s(c.g()), s(c.b()), c.a())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_colors() {
        assert_eq!(parse_hex("#cb4b16"), Some(ORANGE));
        assert_eq!(parse_hex(""), None);
        assert_eq!(parse_hex("cb4b16"), None);
        assert_eq!(parse_hex("#cb4b1"), None);
        assert_eq!(parse_hex("#zzzzzz"), None);
    }

    #[test]
    fn ink_reads_on_its_color() {
        assert_eq!(ink_on(GREEN), Color32::BLACK);
        assert_eq!(ink_on(Color32::from_rgb(0x20, 0x20, 0x80)), Color32::WHITE);
    }

    #[test]
    fn axis_turns_with_the_screen() {
        let rect = Rect::from_min_size(pos2(10.0, 100.0), vec2(400.0, 800.0));
        let down = Axis { vert: true, rect };
        assert_eq!(down.len(), 800.0);
        assert_eq!(down.pt(50.0, 7.0), pos2(17.0, 150.0));
        assert_eq!(down.t_of(pos2(17.0, 150.0)), 50.0);
        assert_eq!(down.along(vec2(3.0, 9.0)), 9.0);
        let across = Axis { vert: false, rect };
        assert_eq!(across.len(), 400.0);
        assert_eq!(across.pt(50.0, 7.0), pos2(60.0, 107.0));
        assert_eq!(across.t_of(pos2(60.0, 107.0)), 50.0);
        assert_eq!(across.along(vec2(3.0, 9.0)), 3.0);
    }

    /// The whole screen runs headless, both ways up, with the sheet open.
    #[test]
    fn draws_headless() {
        let model = Model {
            decks: vec![Deck {
                player: 1,
                playing: true,
                bpm: 125.0,
                title: "A very long title that must be cut to fit the row".into(),
                ..Default::default()
            }],
            focus: 1,
            track: "t".into(),
            columns: (0..4800_u32).map(|i| [(i % 200) as u8, 40, 90]).collect(),
            duration_ms: 360_000,
            position_ms: 30_000,
            beat: 60,
            playing: true,
            tempo: 1.0,
            bpm: 120.0,
            cuts: vec!["strobe".into()],
            presets: (0..300).map(|i| format!("pack/preset {i}.milk")).collect(),
            ..Default::default()
        };
        for size in [vec2(432.0, 970.0), vec2(970.0, 432.0)] {
            let ctx = egui::Context::default();
            let mut t = Tracker::new(None);
            t.due(&model);
            let id = t.add_cue(65, CueAction::PresetNext);
            t.select(id);
            for frame in 0..3 {
                let input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                    ..Default::default()
                };
                let mut intents = Vec::new();
                let mut full = ctx.run_ui(input, |ui| {
                    intents = t.ui(ui.ctx(), &model, None, f64::from(frame) / 60.0);
                });
                assert!(intents.is_empty());
                assert!(!full.shapes.is_empty());
                full.textures_delta.clear();
            }
        }
    }
}
