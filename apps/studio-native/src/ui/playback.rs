//! The pieces that play a clip: the round button that plays or stops it, and
//! how far in it is.

use nsh_base::{button, theme};
use nsh_core::prelude::*;

use crate::{
    audio::playback::{self, PlaybackState},
    ui::{
        icons::{IconName, Tint, icon},
        parts::bar,
    },
};

/// A round button that plays or stops the clip `id` at `url`, showing which
/// it would do.
pub fn play_button(id: String, url: String) -> impl IntoElement {
    let icon_id = id.clone();
    let playing = move || {
        playback::view()
            .id
            .with(|current| current.as_deref() == Some(icon_id.as_str()))
            && playback::view()
                .state
                .with(|state| matches!(*state, PlaybackState::Playing | PlaybackState::Loading))
    };
    button()
        .on_press(move || playback::toggle(&id, &url))
        .size(px(32.0))
        .items_center()
        .justify_center()
        .rounded(px(16.0))
        .bg(move || theme().primary)
        .active(|s| s.opacity(0.6))
        .accessibility_label("Play or stop")
        .child(
            icon()
                .name(move || {
                    if playing() {
                        IconName::Pause
                    } else {
                        IconName::Play
                    }
                })
                .size(14.0)
                .tint(move || Tint::from(theme().primary_foreground)),
        )
}

/// How far the clip `id` is, and how long, while it is the one playing.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a player's position in milliseconds: non-negative, far below u64::MAX
pub fn progress_of(id: &str, bar_width: f32) -> impl IntoElement {
    let playback_view = playback::view();
    let id = id.to_owned();
    let id_for_bar = id.clone();
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(bar(bar_width, move || {
            let is_this = playback_view
                .id
                .with(|current| current.as_deref() == Some(id_for_bar.as_str()));
            if !is_this {
                return 0.0;
            }
            let duration = playback_view.duration_ms.get().unwrap_or(0.0);
            if duration <= 0.0 {
                return 0.0;
            }
            #[allow(clippy::cast_possible_truncation)] // a 0..1 fraction
            {
                (playback_view.position_ms.get() / duration) as f32
            }
        }))
        .child(
            text(move || {
                let is_this = playback_view
                    .id
                    .with(|current| current.as_deref() == Some(id.as_str()));
                if !is_this {
                    return String::new();
                }
                let state = playback_view.state.get();
                if state == PlaybackState::Failed {
                    return "could not play".to_owned();
                }
                let text = format!(
                    "{} / {}",
                    crate::ui::parts::clock(playback_view.position_ms.get() as u64),
                    playback_view
                        .duration_ms
                        .get()
                        .map_or_else(|| "—".to_owned(), |ms| crate::ui::parts::clock(ms as u64))
                );
                if state.label().is_empty() {
                    text
                } else {
                    format!("{} · {text}", state.label())
                }
            })
            .text_xs()
            .text_color(move || theme().muted_foreground),
        )
}
