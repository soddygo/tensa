//! Small pieces the pages and the header share: pills, bars and dots.

use std::rc::Rc;

use nsh_base::theme;
use nsh_core::prelude::*;

/// What a pill says about its subject.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// Nothing to warn about.
    Neutral,
    /// The brand's color: resident, live.
    Accent,
    /// Something went wrong.
    Danger,
}

impl Tone {
    fn colors(self) -> (AdaptiveColor, AdaptiveColor) {
        let theme = theme();
        match self {
            Tone::Neutral => (theme.muted, theme.muted_foreground),
            Tone::Accent => (theme.primary.opacity(0.15), theme.primary),
            Tone::Danger => (theme.destructive.opacity(0.15), theme.destructive),
        }
    }
}

/// A small rounded label (`device · 12.4 GiB / 64 GiB`, `qwen4 · ready`), in
/// the look of `tone`, which may follow the state it names.
pub fn pill(
    content: impl IntoReactive<SharedString>,
    tone: impl Fn() -> Tone + 'static,
) -> impl IntoElement {
    let tone = Rc::new(tone);
    let fill_tone = tone.clone();
    view()
        .px_2()
        .py_1()
        .rounded(px(6.0))
        .bg(move || fill_tone().colors().0)
        .child(
            text(content)
                .text_xs()
                .text_color(move || tone().colors().1),
        )
}

/// A bar `width` points wide showing `fraction` of a whole (GPU memory
/// against its budget).
pub fn bar(width: f32, fraction: impl Fn() -> f32 + 'static) -> impl IntoElement {
    view()
        .w(px(width))
        .h(px(6.0))
        .rounded(px(3.0))
        .bg(move || theme().muted)
        .child(
            view()
                .h_full()
                .rounded(px(3.0))
                .bg(move || theme().primary)
                .w(move || px(width * fraction().clamp(0.0, 1.0))),
        )
}
