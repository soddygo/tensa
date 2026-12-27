//! The app's controls: `nsh_base` has no look, so each of its components the
//! app uses is wrapped here once, with the Studio's, so no page writes a
//! button's colors, a field's border or a menu's look itself.

use std::rc::Rc;

use nsh_base::{SliderValue, button, checkbox, menu_item, slider, switch, theme};
use nsh_core::{element::Input, prelude::*};

use super::{
    icons::{IconName, Tint, icon},
    palette,
};

/// The main action of a row: the brand's fill, a label.
pub fn primary_button(label: &'static str, on_press: impl Fn() + 'static) -> impl IntoElement {
    button()
        .on_press(on_press)
        .px_4()
        .py_2()
        .rounded(move || theme().radius)
        .bg(move || theme().primary)
        .active(|s| s.opacity(0.6))
        .accessibility_label(label)
        .child(
            text(label)
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || theme().primary_foreground),
        )
}

/// A secondary action: the surface's fill and a border.
pub fn secondary_button(label: &'static str, on_press: impl Fn() + 'static) -> impl IntoElement {
    button()
        .on_press(on_press)
        .px_3()
        .py_2()
        .rounded(move || theme().radius)
        .border_1()
        .border_color(move || theme().border)
        .active(|s| s.opacity(0.6))
        .accessibility_label(label)
        .child(text(label).text_sm().text_color(move || theme().foreground))
}

/// A round button of one glyph on the surface, for a secondary action.
pub fn ghost_icon_button(
    name: IconName,
    label: &'static str,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .on_press(on_press)
        .size(px(32.0))
        .items_center()
        .justify_center()
        .rounded(px(16.0))
        .active(|s| s.bg(move || theme().accent))
        .accessibility_label(label)
        .child(
            icon()
                .name(name)
                .size(16.0)
                .tint(move || Tint::from(theme().muted_foreground)),
        )
}

/// A small square button of one glyph on the surface, for a row's secondary
/// action (a conversation's delete).
pub fn ghost_row_button(
    name: IconName,
    label: &'static str,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .on_press(on_press)
        .size(px(26.0))
        .items_center()
        .justify_center()
        .rounded(px(6.0))
        .active(|s| s.bg(move || theme().accent))
        .accessibility_label(label)
        .child(
            icon()
                .name(name)
                .size(14.0)
                .tint(move || Tint::from(theme().muted_foreground)),
        )
}

/// The smallest square button of one glyph, for the two a small card keeps
/// at its right (the web's `p-1` around a `h-3` icon): a cloned voice's
/// preview and delete.
pub fn card_icon_button(
    name: IconName,
    label: &'static str,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .on_press(on_press)
        .size(px(20.0))
        .items_center()
        .justify_center()
        .rounded(px(4.0))
        .active(|s| s.bg(move || theme().accent))
        .accessibility_label(label)
        .child(
            icon()
                .name(name)
                .size(12.0)
                .tint(move || Tint::from(theme().muted_foreground)),
        )
}

/// A text field as the web Studio's take typing: what was typed stays as
/// typed. NSH's `auto_correct` is one switch for all the system's
/// corrections — on macOS the spelling underline with the automatic
/// correction, the smart quotes, the dashes and the text replacement of the
/// user's settings; on Windows, since 0.11, the correction as you type — and
/// a browser underlines a misspelt word but never changes a character typed
/// into a prompt. Every field of the client is made from this one: clippy's
/// `disallowed-methods` keeps `input` itself out of the pages.
#[must_use]
#[allow(
    clippy::disallowed_methods,
    reason = "the one place a field is made, with typing kept as typed"
)]
pub fn typed_input() -> Input {
    nsh_core::element::input().auto_correct(false)
}

/// A text field with its label above it.
pub fn field(label: &'static str, value: Signal<String>) -> impl IntoElement {
    view()
        .flex_col()
        .gap_1()
        .items_start()
        .child(
            text(label)
                .text_xs()
                .text_color(move || theme().muted_foreground),
        )
        .child(text_field(value).placeholder(label).label(label).w_full())
}

/// The app's one-line text field, bound to a value read through `get` and
/// written through `set`.
#[must_use]
pub fn input_bound(get: impl Fn() -> String + 'static, set: impl Fn(String) + 'static) -> Input {
    typed_input()
        .value(get)
        .on_change(move |text: &str| set(text.to_owned()))
        .h_9()
        .px_3()
        .text_sm()
        .rounded(move || theme().radius)
        .border_1()
        .border_color(move || theme().input)
        .bg(move || theme().card)
        .text_color(move || theme().foreground)
        .focus(|s| s.border_color(move || theme().ring))
}

/// The web Studio's range input: the label and its value as `shown` words
/// it, over the slider from `min` to `max` by `step` (the brand's thumb).
pub fn range_field(
    label: &'static str,
    value: impl Fn() -> f64 + 'static,
    min: f64,
    max: f64,
    step: f64,
    shown: impl Fn(f64) -> String + 'static,
    set: impl Fn(f64) + 'static,
) -> impl IntoElement {
    range_field_enabled(label, value, min, max, step, shown, set, || true)
}

/// [`range_field`] that goes inert while `enabled` is false (a penalty the
/// protocol shown has no use for).
#[allow(clippy::too_many_arguments)] // a slider's label, field, range, format and state
pub fn range_field_enabled(
    label: &'static str,
    value: impl Fn() -> f64 + 'static,
    min: f64,
    max: f64,
    step: f64,
    shown: impl Fn(f64) -> String + 'static,
    set: impl Fn(f64) + 'static,
    enabled: impl Fn() -> bool + 'static,
) -> impl IntoElement {
    range_field_as(
        move || SharedString::from(label),
        label,
        value,
        min,
        max,
        step,
        shown,
        set,
        enabled,
    )
}

/// [`range_field_enabled`] with a label that follows the page's state, named
/// `accessibility` for assistive technology.
#[allow(clippy::too_many_arguments)] // a slider's label, field, range, format and state
pub fn range_field_as(
    label: impl Fn() -> SharedString + 'static,
    accessibility: &'static str,
    value: impl Fn() -> f64 + 'static,
    min: f64,
    max: f64,
    step: f64,
    shown: impl Fn(f64) -> String + 'static,
    set: impl Fn(f64) + 'static,
    enabled: impl Fn() -> bool + 'static,
) -> impl IntoElement {
    let shown = Rc::new(shown);
    let value = Rc::new(value);
    let shown_value = value.clone();
    let enabled = Rc::new(enabled);
    let view_enabled = Rc::clone(&enabled);
    let slider_enabled = Rc::clone(&enabled);
    view()
        .flex_col()
        .gap_1()
        .items_start()
        .w_full()
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .child(
                    text(label)
                        .text_xs()
                        .text_color(move || theme().muted_foreground),
                )
                .child(text_mono(move || SharedString::from(shown(shown_value())))),
        )
        // The view's own `disabled` is what assistive technology and the
        // driver read; the slider's keeps its thumbs from dragging.
        .child(
            view()
                .w_full()
                .disabled(move || !view_enabled())
                .child(track_slider(
                    accessibility,
                    move || value(),
                    min,
                    max,
                    step,
                    set,
                    move || !slider_enabled(),
                )),
        )
}

/// The fill of the range input's track where the thumb has not come: the
/// browser's own gray, `#EFEFEF` by day and `#3B3B3B` at night.
#[must_use]
fn track_fill() -> AdaptiveColor {
    AdaptiveColor::rgb(0x00EF_EFEF, 0x003B_3B3B)
}

/// The hairline around that track: the browser's `#767676` at half over the
/// fill by day, `#858585` at night.
#[must_use]
fn track_line() -> AdaptiveColor {
    AdaptiveColor::rgb(0x00B3_B3B3, 0x0085_8585)
}

/// The web Studio's range input on its own: a track the width of its column,
/// the part up to the thumb in the brand's color, the thumb a round as wide
/// as the input is tall; `disabled` leaves it inert. The one slider every
/// page draws.
#[allow(clippy::too_many_arguments)] // a slider's label, value, range, step and state
pub fn track_slider(
    accessibility: &'static str,
    value: impl Fn() -> f64 + 'static,
    min: f64,
    max: f64,
    step: f64,
    set: impl Fn(f64) + 'static,
    disabled: impl Fn() -> bool + 'static,
) -> impl IntoElement {
    sized_track_slider(16.0, accessibility, value, min, max, step, set, disabled)
}

/// [`track_slider`] `height` tall, as the web's `h-*` on a range makes it: at
/// 16 the browser's own (a track of 8 round a hairline, a thumb as wide as
/// itself), at less a track that fills it, as Chrome draws a short one.
#[allow(clippy::too_many_arguments)] // a slider's height, label, value, range, step and state
pub fn sized_track_slider(
    height: f32,
    accessibility: &'static str,
    value: impl Fn() -> f64 + 'static,
    min: f64,
    max: f64,
    step: f64,
    set: impl Fn(f64) + 'static,
    disabled: impl Fn() -> bool + 'static,
) -> impl IntoElement {
    let track = if height >= 12.0 { height / 2.0 } else { height };
    let round = |side: f32| px(side / 2.0);
    slider()
        .accessibility_label(accessibility)
        .disabled(disabled)
        .w_full()
        .h(px(height))
        .value(move || Some(SliderValue::Single(value())))
        .min(min)
        .max(max)
        .step(step)
        .track_style(move |style| style.w_full().h(px(height)).justify_center())
        .indicator_style(move |style| {
            style
                .h(px(track))
                .rounded(round(track))
                .border_1()
                .border_color(track_line())
                .bg(track_fill())
        })
        .range_style(move |style| {
            style
                .h(px(track))
                .rounded(round(track))
                .bg(palette::accent())
        })
        .thumb_style(move |style| {
            style
                .size(px(height))
                .rounded(round(height))
                .bg(palette::accent())
        })
        .on_change(move |next: &SliderValue| {
            if let SliderValue::Single(next) = next {
                set(*next);
            }
        })
}

/// A figure in the monospace face, 12 points.
fn text_mono(content: impl Fn() -> SharedString + 'static) -> Text {
    text(content)
        .text_xs()
        .font_family(super::parts::MONO)
        .text_color(move || theme().foreground)
}

/// The web's checkbox drawn, as Chrome draws `<input type="checkbox"
/// accent-[#D97757]>`: a 13-point square with the browser's small corners,
/// filled with the brand's color and ticked while on, an empty white square
/// with the browser's gray border while off, in either theme. Only a picture:
/// the control around it says its state to assistive technology.
pub fn tick_square(on: impl Fn() -> bool + 'static) -> impl IntoElement {
    tick_square_sized(13.0, on)
}

/// [`tick_square`] `size` on a side (the settings drawer's are the web's
/// `h-4 w-4`: 16), its tick growing with it.
pub fn tick_square_sized(size: f32, on: impl Fn() -> bool + 'static) -> impl IntoElement {
    let border_on = Rc::new(on);
    let fill_on = Rc::clone(&border_on);
    let tick_on = Rc::clone(&border_on);
    view()
        .size(px(size))
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .rounded(px(size * 2.0 / 13.0))
        .border_1()
        .border_color(move || {
            if border_on() {
                palette::accent()
            } else {
                // The browser's own box unchecked: `#767676` by day, white
                // at night, round its white.
                AdaptiveColor::rgb(0x0076_7676, 0x00FF_FFFF)
            }
        })
        .bg(move || {
            if fill_on() {
                palette::accent()
            } else {
                palette::on_accent()
            }
        })
        .child(when(
            move || tick_on(),
            move || {
                icon()
                    .name(IconName::Check)
                    .size(size * 9.0 / 13.0)
                    .tint(move || Tint::from(palette::on_accent()))
            },
        ))
}
/// How the web Studio words a checkbox's label beside it, as its class lists
/// give them: none of them heavy but `IndexTTS`'s one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckLabel {
    /// `gap-1.5` under `text-[11px] text-[#57564F]`: a workbench's switches.
    Small,
    /// `gap-1.5 font-medium text-[#141413]` under `text-xs`: `IndexTTS`'s.
    Strong,
    /// `gap-2 text-xs text-[#57564F]`: a page's own switch (Music, SVG).
    Body,
    /// `gap-1.5 text-xs text-[#141413]`: the `F5-TTS` workbench's switches,
    /// their words in the text's own color.
    Plain,
}

impl CheckLabel {
    /// The room between the box and its words, how big they are, how heavy,
    /// and in what tone.
    fn measures(self) -> (f32, f32, FontWeight, AdaptiveColor) {
        match self {
            Self::Small => (6.0, 11.0, FontWeight::NORMAL, palette::text_body()),
            Self::Strong => (6.0, 12.0, FontWeight::MEDIUM, palette::text()),
            Self::Body => (8.0, 12.0, FontWeight::NORMAL, palette::text_body()),
            Self::Plain => (6.0, 12.0, FontWeight::NORMAL, palette::text()),
        }
    }

    /// Its words' line: a 12-point one stands on `text-xs`'s 16, a smaller
    /// one on the page's own (one and a half of it).
    fn line(self) -> f32 {
        match self {
            Self::Small => 11.0 * 1.5,
            Self::Strong | Self::Body | Self::Plain => 16.0,
        }
    }
}

/// The web's checkbox, on its own or with its words beside it (a press on
/// either asks for the other way, as its `<label>` wraps them): one
/// control to assistive technology, named and checked, never a named
/// button around an unnamed box.
pub fn check_row(
    label: &'static str,
    on: impl Fn() -> bool + 'static,
    set: impl Fn(bool) + 'static,
) -> impl IntoElement {
    check_row_as(CheckLabel::Small, label, on, set)
}

/// [`check_row`] with its words as `style` gives them.
pub fn check_row_as(
    style: CheckLabel,
    label: &'static str,
    on: impl Fn() -> bool + 'static,
    set: impl Fn(bool) + 'static,
) -> impl IntoElement {
    check_row_of(style, label, None, on, set)
}

/// [`check_row_as`] with a glyph between its box and its words, in the
/// brand's color, as the web's first switch shows one (the `F5-TTS`
/// workbench's Stream Playback and its radio).
pub fn check_row_glyph(
    style: CheckLabel,
    label: &'static str,
    glyph: IconName,
    on: impl Fn() -> bool + 'static,
    set: impl Fn(bool) + 'static,
) -> impl IntoElement {
    check_row_of(style, label, Some(glyph), on, set)
}

/// The web's checkbox with its words, and a glyph ahead of them when it
/// has one.
fn check_row_of(
    style: CheckLabel,
    label: &'static str,
    glyph: Option<IconName>,
    on: impl Fn() -> bool + 'static,
    set: impl Fn(bool) + 'static,
) -> impl IntoElement {
    let on = Rc::new(on);
    let square_on = Rc::clone(&on);
    let (gap, size, weight, tone) = style.measures();
    checkbox()
        .checked(move || on())
        .on_change(move |next: &bool| set(*next))
        .accessibility_label(label)
        .flex_row()
        .items_center()
        .gap(px(gap))
        .indicator_style(|style| style.size(px(13.0)).items_center().justify_center())
        .indicator(tick_square(move || square_on()))
        .children(glyph.map(|glyph| {
            icon()
                .name(glyph)
                .size(14.0)
                .tint(move || Tint::from(palette::accent()))
        }))
        .child(
            text(label)
                .text_size(px(size))
                .line_height(px(style.line()))
                .font_weight(weight)
                .text_color(move || tone),
        )
}

/// The app's text field: one line, the Studio's border and fill.
pub fn text_field(value: Signal<String>) -> Input {
    typed_input()
        .value(move || value.get())
        .on_change(move |text: &str| value.set(text.to_owned()))
        .h_9()
        .px_3()
        .text_sm()
        .rounded(move || theme().radius)
        .border_1()
        .border_color(move || theme().input)
        .bg(move || theme().card)
        .text_color(move || theme().foreground)
        .focus(|s| s.border_color(move || theme().ring))
}

/// A labeled row with a switch at its end, bound to its state both ways.
pub fn toggle_field(
    label: &'static str,
    on: impl Fn() -> bool + 'static,
    set: impl Fn(bool) + 'static,
) -> impl IntoElement {
    toggle_field_enabled(label, on, set, || true)
}

/// [`toggle_field`] that goes dim and inert while `enabled` is false (a
/// switch that only means something with another one on).
pub fn toggle_field_enabled(
    label: &'static str,
    on: impl Fn() -> bool + 'static,
    set: impl Fn(bool) + 'static,
    enabled: impl Fn() -> bool + 'static,
) -> impl IntoElement {
    let dim = Rc::new(enabled);
    let inert = dim.clone();
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_3()
        .w_full()
        .opacity(move || if dim() { 1.0_f32 } else { 0.5_f32 })
        // The words give way to the switch, wrapping as they need to.
        .child(
            text(label)
                .text_sm()
                .flex_1()
                .min_w_0()
                .text_color(move || theme().foreground),
        )
        .child(
            switch()
                .checked(on)
                .disabled(move || !inert())
                .on_change(move |next: &bool| set(*next))
                .accessibility_label(label)
                .track_style(|s| {
                    s.w(px(36.0))
                        .h(px(20.0))
                        .rounded(px(10.0))
                        .bg(move || theme().input)
                        .checked(|s| s.bg(move || theme().primary))
                })
                .thumb_style(|s| {
                    s.size(px(16.0))
                        .rounded(px(8.0))
                        .bg(move || theme().background)
                        .translate_x(px(2.0))
                        .checked(|s| s.translate_x(px(18.0)))
                }),
        )
}

/// One row of a menu.
pub fn menu_entry(label: &'static str, on_select: impl Fn() + 'static) -> impl IntoElement {
    menu_item()
        .on_select(on_select)
        .px_3()
        .py_2()
        .rounded_md()
        .hover(|s| s.bg(move || theme().accent))
        .child(text(label).text_sm().text_color(move || theme().foreground))
}

/// A menu's heading: a row that cannot be chosen.
pub fn menu_heading(label: &'static str) -> impl IntoElement {
    view().px_3().py_1().child(
        text(label)
            .text_xs()
            .text_color(move || theme().muted_foreground),
    )
}

/// How big an avatar is, as the web Studio draws it: 20 points in the
/// header's user switcher (`h-5 w-5`), 24 in its menu's rows and the chat's
/// sidebar (`h-6 w-6`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AvatarSide {
    /// The header's switcher: 20, its letter 10 points bold.
    Switcher,
    /// A row's: 24, its letter 11 points bold.
    Row,
}

impl AvatarSide {
    /// Its width and height.
    fn side(self) -> f32 {
        match self {
            Self::Switcher => 20.0,
            Self::Row => 24.0,
        }
    }

    /// Its letter's points: `text-[10px]` at 20, `text-[11px]` at 24.
    fn letter(self) -> f32 {
        match self {
            Self::Switcher => 10.0,
            Self::Row => 11.0,
        }
    }
}

/// A round avatar of `color` with the first letter of `name`, each read as
/// it changes (another user made active).
pub fn avatar(
    side: AvatarSide,
    color: impl Fn() -> AdaptiveColor + 'static,
    name: impl Fn() -> String + 'static,
) -> impl IntoElement {
    let points = px(side.side());
    view()
        .size(points)
        .items_center()
        .justify_center()
        .rounded(points / 2.0)
        .bg(color)
        .child(
            text(move || {
                SharedString::from(
                    name()
                        .chars()
                        .next()
                        .map_or_else(String::new, |first| first.to_uppercase().collect()),
                )
            })
            .text_size(px(side.letter()))
            .font_weight(FontWeight::BOLD)
            .text_color(move || theme().primary_foreground),
        )
}

/// A user's color as a tint; the brand's when it cannot be read.
#[must_use]
pub fn avatar_tint(hex: &str) -> Tint {
    match Hsla::parse_hex(hex) {
        Ok(light) => Tint { light, dark: light },
        Err(_) => Tint::from(theme().primary),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::AvatarSide;

    #[test]
    fn test_should_letter_an_avatar_as_the_web_does_by_its_side() {
        // The header's switcher: `h-5 w-5` round `text-[10px]`; a row's:
        // `h-6 w-6` round `text-[11px]`.
        assert_eq!(AvatarSide::Switcher.side(), 20.0);
        assert_eq!(AvatarSide::Switcher.letter(), 10.0);
        assert_eq!(AvatarSide::Row.side(), 24.0);
        assert_eq!(AvatarSide::Row.letter(), 11.0);
    }
}
