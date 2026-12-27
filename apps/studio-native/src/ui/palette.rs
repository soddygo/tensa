//! The web Studio's own colors: the handful it names in its classes, for the
//! pages that draw their own cards (the Music page's tan aside, its white
//! cards on the cream page), light and dark.

use nsh_core::prelude::*;

/// The page: `#FAF9F5`, `#141413` at night.
#[must_use]
pub fn page() -> AdaptiveColor {
    AdaptiveColor::rgb(0x00FA_F9F5, 0x0014_1413)
}

/// A card on the page.
#[must_use]
pub fn card() -> AdaptiveColor {
    AdaptiveColor::rgb(0x00FF_FFFF, 0x001C_1C1A)
}

/// A box inside a card: the page's own cream.
#[must_use]
pub fn inner() -> AdaptiveColor {
    page()
}

/// The tan a segmented control's track, a chip or the left column sits on.
#[must_use]
pub fn track() -> AdaptiveColor {
    AdaptiveColor::rgb(0x00F5_F3EC, 0x0014_1413)
}

/// What slides over a page at its right edge (the Transcribe page's
/// history): white by day, `#181816` at night.
#[must_use]
pub fn drawer() -> AdaptiveColor {
    AdaptiveColor::rgb(0x00FF_FFFF, 0x0018_1816)
}

/// The left column of a page laid out in two.
#[must_use]
pub fn aside() -> AdaptiveColor {
    AdaptiveColor::rgb(0x00F5_F3EC, 0x0018_1816)
}

/// The drawer of parameters at the Chat page's right: `#F0EEE6`, and at
/// night `#1F1E1C`, a step above the conversation list's `#171715`.
#[must_use]
pub fn settings() -> AdaptiveColor {
    AdaptiveColor::rgb(0x00F0_EEE6, 0x001F_1E1C)
}

/// The band under the drawer's head and the line at its left: `#E5E2D9`,
/// `#3A3935` at night.
#[must_use]
pub fn settings_edge() -> AdaptiveColor {
    AdaptiveColor::rgb(0x00E5_E2D9, 0x003A_3935)
}

/// A field in the drawer: the page's cream by day, `#2A2926` at night.
#[must_use]
pub fn settings_fill() -> AdaptiveColor {
    AdaptiveColor::rgb(0x00FA_F9F5, 0x002A_2926)
}

/// The line around the drawer's fields and cards: `#DFDCD2`, `#3D3C38` at
/// night.
#[must_use]
pub fn settings_line() -> AdaptiveColor {
    AdaptiveColor::rgb(0x00DF_DCD2, 0x003D_3C38)
}

/// The drawer's white, as the web's `bg-white` is there: white by day,
/// `#1F1E1C` at night (its schema's field).
#[must_use]
pub fn settings_card() -> AdaptiveColor {
    AdaptiveColor::rgb(0x00FF_FFFF, 0x001F_1E1C)
}

/// The drawer's muted words, its labels: `#6B685E`, `#A6A39A` at night.
#[must_use]
pub fn settings_muted() -> AdaptiveColor {
    AdaptiveColor::rgb(0x006B_685E, 0x00A6_A39A)
}

/// The ground of a count pill on a card: `#F5F3EC`, `#262624` at night (the
/// web's `bg-[#F5F3EC] dark:bg-[#262624]`).
#[must_use]
pub fn pill() -> AdaptiveColor {
    AdaptiveColor::rgb(0x00F5_F3EC, 0x0026_2624)
}

/// The veil of a history column at a page's right: white at seven tenths by
/// day, `#181816` at nine at night (`bg-white/70 dark:bg-[#181816]/90`).
#[must_use]
pub fn veil() -> AdaptiveColor {
    let mut veil = AdaptiveColor::rgb(0x00FF_FFFF, 0x0018_1816);
    veil.light = veil.light.opacity(0.7);
    veil.dark = veil.dark.opacity(0.9);
    veil
}

/// A card's border.
#[must_use]
pub fn border() -> AdaptiveColor {
    AdaptiveColor::rgb(0x00E5_E2D9, 0x002E_2E2B)
}

/// The softer border of a box inside a card.
#[must_use]
pub fn border_soft() -> AdaptiveColor {
    AdaptiveColor::rgb(0x00EC_E9DF, 0x002A_2A27)
}

/// The ground of an idle pill (a model's `UNLOADED`): the web's `#E5E2D9`
/// on a light page, `#262624` on a dark one.
#[must_use]
pub fn well() -> AdaptiveColor {
    AdaptiveColor::rgb(0x00E5_E2D9, 0x0026_2624)
}

/// The page's own border (the band under the header, the column divide).
#[must_use]
pub fn border_page() -> AdaptiveColor {
    AdaptiveColor::rgb(0x00E5_E2D9, 0x002A_2A27)
}

/// Text: `#141413`.
#[must_use]
pub fn text() -> AdaptiveColor {
    AdaptiveColor::rgb(0x0014_1413, 0x00F4_F3EE)
}

/// A paragraph: `#57564F`.
#[must_use]
pub fn text_body() -> AdaptiveColor {
    AdaptiveColor::rgb(0x0057_564F, 0x00B5_B3AB)
}

/// A label: `#6B6A64`.
#[must_use]
pub fn text_muted() -> AdaptiveColor {
    AdaptiveColor::rgb(0x006B_6A64, 0x009E_9C94)
}

/// A sample's name under its picture: `#57564F`, and `#A3A199` at night.
#[must_use]
pub fn text_caption() -> AdaptiveColor {
    AdaptiveColor::rgb(0x0057_564F, 0x00A3_A199)
}

/// A hint, a figure's name: `#8C8A82`.
#[must_use]
pub fn text_subtle() -> AdaptiveColor {
    AdaptiveColor::rgb(0x008C_8A82, 0x008A_8880)
}

/// The brand's orange.
#[must_use]
pub fn accent() -> AdaptiveColor {
    AdaptiveColor::rgb(0x00D9_7757, 0x00D9_7757)
}

/// The brand's orange, pressed or in text.
#[must_use]
pub fn accent_deep() -> AdaptiveColor {
    AdaptiveColor::rgb(0x00C6_6545, 0x00E8_9174)
}

/// White, as the segment chosen out of a track.
#[must_use]
pub fn segment() -> AdaptiveColor {
    AdaptiveColor::rgb(0x00FF_FFFF, 0x0026_2624)
}

/// What is written or drawn over the brand's fill (or the danger's): white
/// by day and by night, the web Studio's `text-white`, which has no dark
/// variant of its own.
#[must_use]
pub fn on_accent() -> AdaptiveColor {
    AdaptiveColor::rgb(0x00FF_FFFF, 0x00FF_FFFF)
}

/// The success's fill, under white words (`Mount Live`, `Send`): the web's
/// `emerald-600`, which has no dark variant of its own.
#[must_use]
pub fn ok_fill() -> AdaptiveColor {
    AdaptiveColor::rgb(0x0005_9669, 0x0005_9669)
}

/// A field of the Realtime page on its card: the white at four fifths over
/// the page, black at three tenths at night (`bg-white/80
/// dark:bg-black/30`).
#[must_use]
pub fn veiled() -> AdaptiveColor {
    AdaptiveColor {
        light: Hsla::white().opacity(0.8),
        dark: Hsla::black().opacity(0.3),
    }
}

/// The success's brighter green: its washes (`bg-emerald-500/10`) and the
/// validation curve's stroke; the web's `emerald-500`.
#[must_use]
pub fn emerald() -> AdaptiveColor {
    AdaptiveColor::rgb(0x0010_B981, 0x0010_B981)
}

/// What is written over the page's ink when it is a button's fill
/// (`Compare Base vs Tuned`, `Merge Offline`): white by day; at night the
/// ink itself, on the paper's white that the fill then is.
#[must_use]
pub fn on_ink() -> AdaptiveColor {
    AdaptiveColor::rgb(0x00FF_FFFF, 0x0014_1413)
}

/// The ink's fill while pressed: black at four fifths by day; at night
/// white at four fifths, which keeps the ink's words readable where the
/// web's black would swallow them.
#[must_use]
pub fn ink_pressed() -> AdaptiveColor {
    AdaptiveColor::rgb(0x0000_0000, 0x00FF_FFFF).opacity(0.8)
}

/// What asks for care before it is done (`Unload All Idle`): the web's
/// `amber-700`, `amber-300` at night.
#[must_use]
pub fn warn() -> AdaptiveColor {
    AdaptiveColor::rgb(0x00B4_5309, 0x00FC_D34D)
}

/// The amber a warning's wash is made of (the web's `amber-500`), at the
/// share its `bg-amber-500/10` asks.
#[must_use]
pub fn warn_wash() -> AdaptiveColor {
    AdaptiveColor::rgb(0x00F5_9E0B, 0x00F5_9E0B)
}

/// The amber a warning's border is made of (the web's `amber-600`), at the
/// share its `border-amber-600/40` asks.
#[must_use]
pub fn warn_line() -> AdaptiveColor {
    AdaptiveColor::rgb(0x00D9_7706, 0x00D9_7706)
}

/// Something finished, ready, saved.
#[must_use]
pub fn ok() -> AdaptiveColor {
    AdaptiveColor::rgb(0x0004_7857, 0x006E_E7B7)
}

/// Something that failed, or the one thing that cannot be undone, in words:
/// `red-600` by day, `red-300` at night.
#[must_use]
pub fn danger() -> AdaptiveColor {
    AdaptiveColor::rgb(0x00DC_2626, 0x00FC_A5A5)
}

/// The danger's fill (`bg-red-600`): the same red by day and by night, as
/// the web Studio's `Stop` and its record button.
#[must_use]
pub fn danger_fill() -> AdaptiveColor {
    AdaptiveColor::rgb(0x00DC_2626, 0x00DC_2626)
}

/// The danger's fill while pressed (`hover:bg-red-500`).
#[must_use]
pub fn danger_deep() -> AdaptiveColor {
    AdaptiveColor::rgb(0x00EF_4444, 0x00EF_4444)
}

/// The danger in a sentence of what went wrong, where the web says
/// `text-red-700 dark:text-red-300` (the `F5-TTS` workbench's error).
#[must_use]
pub fn danger_words() -> AdaptiveColor {
    AdaptiveColor::rgb(0x00B9_1C1C, 0x00FC_A5A5)
}

/// The danger in an icon's glyph, where the web says `text-red-600
/// dark:text-red-400` (a delete beside a voice).
#[must_use]
pub fn danger_glyph() -> AdaptiveColor {
    AdaptiveColor::rgb(0x00DC_2626, 0x00F8_7171)
}

/// A warning in a sentence: `amber-800` by day, `amber-200` at night (the
/// `F5-TTS` workbench's banner).
#[must_use]
pub fn warn_words() -> AdaptiveColor {
    AdaptiveColor::rgb(0x0092_400E, 0x00FD_E68A)
}

/// What a dialog is shown over: black at half, as the web Studio's
/// `bg-black/50` backdrop, through which the page still shows.
#[must_use]
pub fn scrim() -> AdaptiveColor {
    AdaptiveColor::rgb(0x0000_0000, 0x0000_0000).opacity(0.5)
}

/// The dot before an idle card's title: `#B8B5AC`.
#[must_use]
pub fn idle_dot() -> AdaptiveColor {
    AdaptiveColor::rgb(0x00B8_B5AC, 0x005A_5852)
}
