//! ChutesDay theme — the light palette of chutes.ai.
//!
//! Light counterpart to ChutesNight: warm paper, deep ink and a copper brand
//! accent, with the semantic colours deepened for contrast on the cream paper.

use ratatui::style::{Color, Modifier};

use super::tokyonight::Theme;

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::Rgb(r, g, b)
}

#[allow(dead_code)]
mod palette {
    use super::*;

    // ── Backgrounds (warm paper) ────────────────────────────────────────
    pub const BG: Color = rgb(243, 240, 232); // #f3f0e8 — chutes.ai cream
    pub const BG_DARK: Color = rgb(236, 232, 222); // #ece8de
    pub const BG_STORM_DARK: Color = rgb(226, 220, 205); // #e2dccd
    pub const BG_STORM: Color = rgb(243, 240, 232); // #f3f0e8 — main bg
    pub const BG_HIGHLIGHT: Color = rgb(230, 224, 211); // #e6e0d3 — highlight

    // ── Text / grays (warm ink) ──────────────────────────────────────────
    pub const FG: Color = rgb(25, 30, 35); // #191e23 — chutes.ai ink
    pub const FG_DARK: Color = rgb(63, 70, 75); // #3f464b — secondary text
    pub const FG_GUTTER: Color = rgb(163, 164, 157); // #a3a49d — dim
    pub const COMMENT: Color = rgb(110, 119, 127); // #6e777f — muted
    pub const DARK3: Color = rgb(137, 147, 155); // #89939b — medium gray
    pub const DARK5: Color = rgb(72, 81, 87); // #485157 — bright gray

    // ── Accent colors (deepened for light-background contrast) ───────────
    pub const BLUE: Color = rgb(47, 100, 210); // #2F64D2
    pub const BLUE0: Color = rgb(40, 68, 138); // #28448A
    pub const BLUE1: Color = rgb(15, 135, 162); // #0F87A2
    pub const CYAN: Color = rgb(0, 130, 170); // #0082AA
    pub const GREEN: Color = rgb(55, 142, 35); // #378E23
    pub const GREEN1: Color = rgb(12, 148, 124); // #0C947C
    pub const MAGENTA: Color = rgb(125, 75, 198); // #7D4BC6
    pub const ORANGE: Color = rgb(195, 105, 30); // #C3691E
    pub const PURPLE: Color = rgb(108, 62, 178); // #6C3EB2
    pub const RED: Color = rgb(205, 48, 72); // #CD3048
    pub const RED1: Color = rgb(175, 35, 35); // #AF2323
    pub const TEAL: Color = rgb(10, 142, 112); // #0A8E70
    pub const YELLOW: Color = rgb(162, 118, 18); // #A27612

    pub const RED_LIGHT: Color = rgb(245, 218, 222); // #F5DADE — diff delete bg
    pub const GREEN_LIGHT: Color = rgb(218, 242, 220); // #DAF2DC — diff insert bg
}
use palette::*;

impl Theme {
    pub const fn chutesday() -> Self {
        Self {
            bg_base: BG_STORM,
            bg_light: BG_HIGHLIGHT,
            bg_dark: rgb(228, 228, 228),
            bg_highlight: BG_HIGHLIGHT,
            bg_hover: rgb(208, 208, 208),
            bg_terminal: BG,

            accent_user: FG_DARK,
            accent_assistant: ORANGE,
            accent_thinking: ORANGE,
            accent_tool: DARK5,
            accent_system: BLUE,
            accent_error: RED,
            accent_success: GREEN,
            accent_running: TEAL,
            accent_skill: BLUE,

            text_primary: FG,
            text_secondary: FG_DARK,

            gray_dim: rgb(165, 165, 165), // #a5a5a5 — slightly darker than FG_GUTTER
            gray: COMMENT,
            gray_bright: DARK5,

            command: YELLOW,
            path: ORANGE,
            running: CYAN,
            warning: YELLOW,

            fuzzy_accent: BLUE,

            accent_plan: rgb(168, 120, 10), // #A8780A — deep golden

            accent_verify: rgb(120, 80, 160), // deep violet (readable on light bg)

            accent_remember: GREEN, // semantic success green, readable on the cream paper

            selection_border: rgb(185, 185, 190),
            prompt_border: rgb(200, 200, 205), // #C8C8CD — dimmer prompt chrome
            prompt_border_active: rgb(165, 165, 175), // #A5A5AF — darker (more apparent) when focused
            hover_border: rgb(212, 212, 216),

            accent_model: TEAL,

            scrollbar_bg: BG_HIGHLIGHT,
            scrollbar_fg: FG_GUTTER,

            diff_delete_bg: RED_LIGHT,
            diff_delete_fg: RED,
            diff_insert_bg: GREEN_LIGHT,
            diff_insert_fg: GREEN,
            diff_equal_fg: COMMENT,
            diff_gutter_fg: COMMENT,

            bg_visual: rgb(198, 198, 198),

            paste_bg: BG_HIGHLIGHT,
            paste_fg: FG_DARK,
            paste_dim: FG_GUTTER,

            md_heading_h1: TEAL,
            md_heading_h1_mod: Modifier::BOLD,
            md_heading_h2: BLUE,
            md_heading_h2_mod: Modifier::BOLD,
            md_heading_h3: PURPLE,
            md_heading_h3_mod: Modifier::BOLD,
            md_heading_h4: DARK5,
            md_heading_h4_mod: Modifier::BOLD,
            md_heading_h5: COMMENT,
            md_heading_h5_mod: Modifier::BOLD,
            md_heading_h6: DARK3,
            md_heading_h6_mod: Modifier::empty(),
            md_code: BLUE1,
            md_task_checked: GREEN,
            md_task_unchecked: FG_DARK,
            md_muted: COMMENT,
            md_code_bg: rgb(228, 228, 228),
            md_text: FG_DARK,
            link_fg: BLUE, // #2F64D2 -- deep blue for light bg
        }
    }
}
