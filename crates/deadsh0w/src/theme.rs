//! theme — the DEADGUILD face.
//!
//! deadsh0w is the first egui app wearing the DEADGUILD style (deadca7 /
//! deadstream): near-black `#0B0B0B`, white, the system accent `#0A84FF`,
//! Orbitron for the mark only, JetBrains Mono everywhere else. The palette and
//! the fonts match `public/mockups.html` and DEADCA7's brand; both fonts are
//! self-hosted (SIL OFL 1.1, embedded in the binary via [`include_bytes!`]),
//! so nothing is fetched off the VPN.
//!
//! [`apply`] sets the fonts and the visuals on an [`egui::Context`] before the
//! first frame; [`font_definitions`] and [`visuals`] are the pieces, kept
//! public so a test can hold the values and the look cannot drift.

use std::sync::Arc;

use eframe::egui::{
    style::WidgetVisuals, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId,
    Stroke, Visuals,
};

// ---- palette ---------------------------------------------------------------

/// The near-black background, `#0B0B0B`.
pub const BG: Color32 = Color32::from_rgb(0x0B, 0x0B, 0x0B);
/// Panel fill, `#141414`.
pub const PANEL: Color32 = Color32::from_rgb(0x14, 0x14, 0x14);
/// Second panel fill, `#1A1A1A`.
pub const PANEL2: Color32 = Color32::from_rgb(0x1A, 0x1A, 0x1A);
/// A hairline rule, `#262626`.
pub const RULE: Color32 = Color32::from_rgb(0x26, 0x26, 0x26);
/// A stronger rule, `#333333`.
pub const RULE2: Color32 = Color32::from_rgb(0x33, 0x33, 0x33);
/// Foreground (text), `#FFFFFF`.
pub const FG: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
/// Dimmed foreground, `#8A8A8A`.
pub const DIM: Color32 = Color32::from_rgb(0x8A, 0x8A, 0x8A);
/// Dimmer foreground, `#5A5A5A`.
pub const DIM2: Color32 = Color32::from_rgb(0x5A, 0x5A, 0x5A);
/// The system accent, `#0A84FF`.
pub const ACCENT: Color32 = Color32::from_rgb(0x0A, 0x84, 0xFF);
/// The accent-tinted fill behind selected pads, tabs, and rows, `#16233A`.
pub const ACCENT_BG: Color32 = Color32::from_rgb(0x16, 0x23, 0x3A);
/// Warning amber, `#FF9F0A`.
pub const AMBER: Color32 = Color32::from_rgb(0xFF, 0x9F, 0x0A);
/// Error red, `#FF453A`.
pub const RED: Color32 = Color32::from_rgb(0xFF, 0x45, 0x3A);
/// Live green, `#30D158`.
pub const GREEN: Color32 = Color32::from_rgb(0x30, 0xD1, 0x58);
/// Button/pad ink, the mockup's `#111`.
pub const INK: Color32 = Color32::from_rgb(0x11, 0x11, 0x11);
/// The near-black behind the live frame and thumbnails, the mockup's `#050505`.
pub const FRAME: Color32 = Color32::from_rgb(0x05, 0x05, 0x05);
/// The black behind the render button's label, `#000000`.
pub const BLACK: Color32 = Color32::from_rgb(0x00, 0x00, 0x00);

// ---- fonts ---------------------------------------------------------------

/// The mark font — Orbitron Bold, self-hosted (SIL OFL 1.1).
pub const ORBITRON_BOLD: &[u8] = include_bytes!("../assets/fonts/Orbitron-Bold.ttf");
/// The UI font — JetBrains Mono Regular, self-hosted (SIL OFL 1.1).
pub const JETBRAINS_MONO_REGULAR: &[u8] =
    include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf");
/// The UI font, bold weight — JetBrains Mono Bold, self-hosted (SIL OFL 1.1).
pub const JETBRAINS_MONO_BOLD: &[u8] = include_bytes!("../assets/fonts/JetBrainsMono-Bold.ttf");

/// The family name the mark renders in (Orbitron).
pub const MARK_FONT: &str = "Orbitron";
/// The family name the UI renders in (JetBrains Mono).
pub const MONO_FONT: &str = "JetBrains Mono";
/// The bold UI family name.
pub const MONO_BOLD_FONT: &str = "JetBrains Mono Bold";

/// A [`FontId`] in the mark face (Orbitron) at `size` points.
pub fn mark_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(MARK_FONT.into()))
}

/// The egui font set: Orbitron for the mark, JetBrains Mono for the UI, with
/// egui's bundled fallbacks kept beneath for glyphs the mono face lacks
/// (emoji, √ and friends).
pub fn font_definitions() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();

    fonts.font_data.insert(
        MARK_FONT.to_owned(),
        Arc::new(FontData::from_static(ORBITRON_BOLD)),
    );
    fonts.font_data.insert(
        MONO_FONT.to_owned(),
        Arc::new(FontData::from_static(JETBRAINS_MONO_REGULAR)),
    );
    fonts.font_data.insert(
        MONO_BOLD_FONT.to_owned(),
        Arc::new(FontData::from_static(JETBRAINS_MONO_BOLD)),
    );

    // The mark is its own family, so it is used only where asked for.
    fonts.families.insert(
        FontFamily::Name(MARK_FONT.into()),
        vec![MARK_FONT.to_owned()],
    );

    // JetBrains Mono leads both UI families; the bundled defaults fall back.
    let proportional = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    fonts.families.insert(
        FontFamily::Proportional,
        std::iter::once(MONO_FONT.to_owned())
            .chain(proportional)
            .collect(),
    );
    let monospace = fonts
        .families
        .get(&FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();
    fonts.families.insert(
        FontFamily::Monospace,
        std::iter::once(MONO_FONT.to_owned())
            .chain(monospace)
            .collect(),
    );

    fonts
}

/// One widget state, tinted to the DEADGUILD palette.
fn widget(
    fg: Color32,
    fill: Color32,
    weak_fill: Color32,
    stroke: Stroke,
    radius: u8,
) -> WidgetVisuals {
    WidgetVisuals {
        bg_fill: fill,
        weak_bg_fill: weak_fill,
        bg_stroke: stroke,
        corner_radius: CornerRadius::same(radius),
        fg_stroke: Stroke::new(1.0_f32, fg),
        expansion: 0.0,
    }
}

/// The DEADGUILD visuals: near-black panels, white text, `#0A84FF` accent, and
/// the mockup's accent-tinted selection fill.
pub fn visuals() -> Visuals {
    let mut v = Visuals::dark();

    let rule = Stroke::new(1.0_f32, RULE);
    let rule2 = Stroke::new(1.0_f32, RULE2);
    let accent = Stroke::new(1.0_f32, ACCENT);

    v.widgets.noninteractive = widget(FG, PANEL2, PANEL, rule, 4);
    v.widgets.inactive = widget(DIM, INK, PANEL, rule2, 4);
    v.widgets.hovered = widget(FG, ACCENT_BG, PANEL2, accent, 4);
    v.widgets.active = widget(FG, ACCENT_BG, PANEL2, accent, 4);
    v.widgets.open = widget(FG, PANEL2, PANEL2, accent, 4);

    v.selection.bg_fill = ACCENT_BG;
    v.selection.stroke = accent;

    v.hyperlink_color = ACCENT;
    v.panel_fill = BG;
    v.window_fill = PANEL;
    v.faint_bg_color = PANEL2;
    v.extreme_bg_color = FRAME;
    v.code_bg_color = PANEL2;
    v.warn_fg_color = AMBER;
    v.error_fg_color = RED;

    v
}

/// Put the DEADGUILD face on an [`egui::Context`]: the self-hosted fonts and
/// the palette. Call once, before the first frame.
pub fn apply(ctx: &eframe::egui::Context) {
    ctx.set_fonts(font_definitions());
    ctx.set_visuals(visuals());
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::FontFamily;

    /// A TrueType file begins with the scaler type `0x00010000`.
    fn is_truetype(bytes: &[u8]) -> bool {
        bytes.len() >= 4 && bytes[0..4] == [0x00, 0x01, 0x00, 0x00]
    }

    #[test]
    fn palette_holds_the_deadguild_colors() {
        assert_eq!(BG.to_hex(), "#0b0b0bff");
        assert_eq!(FG.to_hex(), "#ffffffff");
        assert_eq!(ACCENT.to_hex(), "#0a84ffff");
        assert_eq!(PANEL.to_hex(), "#141414ff");
        assert_eq!(PANEL2.to_hex(), "#1a1a1aff");
        assert_eq!(RULE.to_hex(), "#262626ff");
        assert_eq!(RULE2.to_hex(), "#333333ff");
        assert_eq!(DIM.to_hex(), "#8a8a8aff");
        assert_eq!(DIM2.to_hex(), "#5a5a5aff");
        assert_eq!(ACCENT_BG.to_hex(), "#16233aff");
        assert_eq!(AMBER.to_hex(), "#ff9f0aff");
        assert_eq!(RED.to_hex(), "#ff453aff");
        assert_eq!(GREEN.to_hex(), "#30d158ff");
    }

    #[test]
    fn fonts_are_embedded_truetype_assets() {
        assert!(is_truetype(ORBITRON_BOLD), "Orbitron is a ttf");
        assert!(
            is_truetype(JETBRAINS_MONO_REGULAR),
            "JetBrains Mono is a ttf"
        );
        assert!(
            is_truetype(JETBRAINS_MONO_BOLD),
            "JetBrains Mono Bold is a ttf"
        );
    }

    #[test]
    fn font_definitions_wear_the_deadguild_fonts() {
        let fonts = font_definitions();

        // Orbitron is present, and it is the mark family only.
        assert_eq!(
            fonts.font_data[MARK_FONT].font.as_ref(),
            ORBITRON_BOLD,
            "the mark is Orbitron"
        );
        assert_eq!(
            fonts.families[&FontFamily::Name(MARK_FONT.into())],
            vec![MARK_FONT.to_owned()]
        );

        // JetBrains Mono leads both UI families (it is the face, not the mark).
        assert!(fonts.font_data.contains_key(MONO_FONT));
        assert_eq!(
            fonts.families[&FontFamily::Proportional][0],
            MONO_FONT,
            "the UI body face is JetBrains Mono"
        );
        assert_eq!(
            fonts.families[&FontFamily::Monospace][0],
            MONO_FONT,
            "the UI mono face is JetBrains Mono"
        );

        // Orbitron never leads a UI family: it is the mark only.
        assert_ne!(fonts.families[&FontFamily::Proportional][0], MARK_FONT);
        assert_ne!(fonts.families[&FontFamily::Monospace][0], MARK_FONT);
    }

    #[test]
    fn visuals_wear_the_deadguild_palette() {
        let v = visuals();
        assert_eq!(v.panel_fill, BG);
        assert_eq!(v.window_fill, PANEL);
        assert_eq!(v.selection.bg_fill, ACCENT_BG);
        assert_eq!(v.selection.stroke.color, ACCENT);
        assert_eq!(v.hyperlink_color, ACCENT);
        assert_eq!(v.warn_fg_color, AMBER);
        assert_eq!(v.error_fg_color, RED);
        // White text on the near-black panels.
        assert_eq!(v.widgets.noninteractive.fg_stroke.color, FG);
    }
}
