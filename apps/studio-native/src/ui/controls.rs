//! The app's buttons: `nsh_base`'s `button` with the Studio's look, so no
//! page writes a button's colors or radius itself.

use nsh_base::{button, theme};
use nsh_core::prelude::*;

use super::icons::{IconName, Tint, icon};

/// A round button of one glyph, for an action the page shows an icon for
/// (Send, Stop); `label` is what screen readers say, `disabled` whether it
/// can be pressed.
pub fn icon_button(
    name: IconName,
    label: &'static str,
    on_press: impl Fn() + 'static,
    disabled: impl Fn() -> bool + 'static,
) -> impl IntoElement {
    button()
        .on_press(on_press)
        .disabled(disabled)
        .size(px(36.0))
        .items_center()
        .justify_center()
        .rounded(px(18.0))
        .bg(move || theme().primary)
        .active(|s| s.opacity(0.6))
        .disabled_style(|s| s.opacity(0.35))
        .accessibility_label(label)
        .child(
            icon()
                .name(name)
                .size(16.0)
                .tint(move || Tint::from(theme().primary_foreground)),
        )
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
