//! Chutes Night theme — the official Chutes dark palette.
//!
//! The canonical palette is defined in RGB (`Color::Rgb`). At startup the
//! theme is run through [`Theme::quantized`] which downgrades every color
//! to the terminal's detected capability level (256-color, 16-color, etc.).

use ratatui::style::{Color, Modifier};

use super::tokyonight::Theme;

/// Helper for concise const `Color::Rgb` definitions.
const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::Rgb(r, g, b)
}

// Chutes Night palette — the dark palette of chutes.ai: warm ink surfaces,
// paper text, a copper brand accent and a pale-blue information accent.
//
// Green is kept for what it *means* — success and diff insertions. Blue,
// amber and red remain semantic too, so copper stays the brand signal.
#[allow(dead_code)]
mod palette {
    use super::*;

    // ── Backgrounds ─────────────────────────────────────────────────────
    pub const BG_TERMINAL: Color = rgb(17, 22, 27); // #11161b — terminal well
    pub const BG_DARK: Color = rgb(20, 25, 30); // #14191e — deepest surface
    pub const BG_BASE: Color = rgb(25, 30, 35); // #191e23 — chutes.ai paper
    pub const BG_RAISED: Color = rgb(36, 43, 49); // #242b31 — chutes.ai field
    pub const BG_HIGHLIGHT: Color = rgb(40, 48, 55); // #283037 — selection band
    pub const BG_HOVER: Color = rgb(49, 58, 66); // #313a42 — active hover

    // ── Text / grays ────────────────────────────────────────────────────
    pub const FG: Color = rgb(242, 237, 227); // #f2ede3 — chutes.ai ink
    pub const FG_SECONDARY: Color = rgb(208, 207, 200); // #d0cfc8 — reading
    pub const FG_GUTTER: Color = rgb(72, 81, 87); // #485157 — chutes.ai rule
    pub const COMMENT: Color = rgb(137, 147, 155); // #89939b — boundary
    pub const GRAY: Color = rgb(98, 108, 116); // #626c74 — medium gray
    pub const GRAY_BRIGHT: Color = rgb(171, 178, 184); // #abb2b8 — muted

    // ── Brand: copper ────────────────────────────────────────────────────
    //
    // The chrome a person reads as "this product" — the wordmark, the active
    // prompt border, the assistant, the model and command labels. Copper is
    // the brand signal; the ink and muted grays leave room for it.
    pub const COPPER: Color = rgb(228, 174, 128); // #e4ae80 — brand accent
    pub const COPPER_SOFT: Color = rgb(243, 209, 173); // #f3d1ad — light copper
    pub const COPPER_MUTED: Color = rgb(166, 122, 89); // #a67a59 — subdued copper

    // ── Semantic accents ─────────────────────────────────────────────────
    //
    // Green stays where green *means* something: success, and the insertion side
    // of a diff against its red counterpart. Those are not branding, and a
    // monochrome diff would be unreadable.
    pub const ACCENT: Color = rgb(156, 205, 173); // #9ccdad — success / insertions
    pub const ACCENT_SOFT: Color = rgb(196, 225, 208); // #c4e1d0 — light green
    pub const ACCENT_MUTED: Color = rgb(92, 125, 108); // #5c7d6c — subdued green
    pub const BLUE: Color = rgb(150, 180, 255); // #96b4ff — informational
    pub const CYAN: Color = rgb(135, 191, 199); // #87bfc7 — verification/running
    pub const AMBER: Color = rgb(224, 183, 108); // #e0b76c — plan/warning
    pub const ORANGE: Color = rgb(214, 156, 112); // #d69c70 — paths/numbers
    pub const RED: Color = rgb(255, 171, 156); // #ffab9c — errors/deletions

    pub const RED_DARK: Color = rgb(57, 42, 44); // #392a2c — chutes.ai error surface
    pub const ACCENT_DARK: Color = rgb(33, 52, 46); // #21342e — chutes.ai success surface
}
use palette::*;

impl Theme {
    /// Chutes Night theme — chutes.ai ink surfaces with a copper accent.
    ///
    /// Colors are defined in RGB. Call [`Theme::quantized`] to downgrade
    /// them to the terminal's supported color level before rendering.
    pub const fn chutesnight() -> Self {
        Self {
            bg_base: BG_BASE,
            bg_light: BG_HIGHLIGHT,
            bg_dark: BG_RAISED,
            bg_highlight: BG_HIGHLIGHT,
            bg_hover: BG_HOVER,
            bg_terminal: BG_TERMINAL,

            accent_user: FG_SECONDARY,
            accent_assistant: COPPER,
            accent_thinking: COPPER_SOFT,
            accent_tool: GRAY_BRIGHT,
            accent_system: BLUE,
            accent_error: RED,
            accent_success: ACCENT,
            accent_running: COPPER,
            accent_skill: COPPER_SOFT,

            text_primary: FG,
            text_secondary: FG_SECONDARY,

            gray_dim: FG_GUTTER,
            gray: COMMENT,
            gray_bright: GRAY_BRIGHT,

            command: COPPER_SOFT,
            path: ORANGE,
            running: CYAN,
            warning: AMBER,

            fuzzy_accent: COPPER,

            accent_plan: AMBER,

            accent_verify: CYAN,

            accent_remember: COPPER_MUTED,

            selection_border: rgb(88, 99, 110),
            prompt_border: rgb(48, 54, 50),
            prompt_border_active: COPPER_MUTED,
            hover_border: rgb(42, 48, 44),

            accent_model: COPPER,

            scrollbar_bg: BG_DARK,
            scrollbar_fg: BG_HIGHLIGHT,

            diff_delete_bg: RED_DARK,
            diff_delete_fg: RED,
            diff_insert_bg: ACCENT_DARK,
            diff_insert_fg: ACCENT,
            diff_equal_fg: COMMENT,
            diff_gutter_fg: COMMENT,

            bg_visual: rgb(42, 47, 53),

            paste_bg: BG_DARK,
            paste_fg: FG_SECONDARY,
            paste_dim: FG_GUTTER,

            md_heading_h1: COPPER,
            md_heading_h1_mod: Modifier::BOLD,
            md_heading_h2: BLUE,
            md_heading_h2_mod: Modifier::BOLD,
            md_heading_h3: COPPER_SOFT,
            md_heading_h3_mod: Modifier::BOLD,
            md_heading_h4: GRAY_BRIGHT,
            md_heading_h4_mod: Modifier::BOLD,
            md_heading_h5: COMMENT,
            md_heading_h5_mod: Modifier::BOLD,
            md_heading_h6: GRAY,
            md_heading_h6_mod: Modifier::empty(),
            md_code: CYAN,
            md_task_checked: ACCENT,
            md_task_unchecked: FG_SECONDARY,
            md_muted: COMMENT,
            md_code_bg: BG_RAISED,
            md_text: FG_SECONDARY,
            link_fg: BLUE,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_chutesnight_theme() {
        let theme = Theme::chutesnight();
        assert_eq!(theme.bg_base, Color::Rgb(25, 30, 35));
        assert_eq!(theme.bg_terminal, Color::Rgb(17, 22, 27));
        // Brand chrome is copper; green survives only where it carries meaning.
        assert_eq!(theme.accent_assistant, Color::Rgb(228, 174, 128));
        assert_eq!(theme.accent_model, Color::Rgb(228, 174, 128));
        assert_eq!(theme.accent_success, Color::Rgb(156, 205, 173));
        assert_eq!(theme.diff_insert_fg, Color::Rgb(156, 205, 173));
        assert_eq!(theme.text_primary, Color::Rgb(242, 237, 227));
    }
}
