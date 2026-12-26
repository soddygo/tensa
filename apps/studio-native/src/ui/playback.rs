//! The pieces that play a clip: the round button that plays or stops it, and
//! how far in it is.

use std::{cell::RefCell, rc::Rc};

use nsh_base::{button, theme};
use nsh_core::prelude::*;

use crate::{
    audio::playback::{self, Clip, PlaybackState},
    ui::icons::{IconName, Tint, icon},
};

/// Whether the clip `id` is the one loading or playing.
#[must_use]
pub fn is_playing(id: &str) -> bool {
    let view = playback::view();
    view.id.with(|current| current.as_deref() == Some(id))
        && view
            .state
            .with(|state| matches!(*state, PlaybackState::Playing | PlaybackState::Loading))
}

/// How far the clip `id` has played, 0..1; 0 when it is not the one playing
/// or its length is not known yet.
#[must_use]
pub fn fraction_of(id: &str) -> f32 {
    let view = playback::view();
    if !view.id.with(|current| current.as_deref() == Some(id)) {
        return 0.0;
    }
    let duration = view.duration_ms.get().unwrap_or(0.0);
    if duration <= 0.0 {
        return 0.0;
    }
    #[allow(clippy::cast_possible_truncation)] // a share of a clip, 0..=1
    {
        (view.position_ms.get() / duration).clamp(0.0, 1.0) as f32
    }
}

/// Where the clip `id` has played to, in seconds; 0 when it is not the one
/// playing.
#[must_use]
pub fn position_of(id: &str) -> f64 {
    let view = playback::view();
    if !view.id.with(|current| current.as_deref() == Some(id)) {
        return 0.0;
    }
    view.position_ms.get() / 1000.0
}

/// `00:00.00 / 01:29.95`: where the clip `id` is and how long it runs.
#[must_use]
pub fn timecode_of(id: &str) -> String {
    timecode_known(id, None)
}

/// [`timecode_of`] for a clip the page knows to be `known_ms` long before the
/// player loads it: one just made, as the web's player shows a blob's length
/// at once.
#[must_use]
pub fn timecode_known(id: &str, known_ms: Option<f64>) -> String {
    let view = playback::view();
    let (position, duration) = if view.id.with(|current| current.as_deref() == Some(id)) {
        (
            view.position_ms.get(),
            view.duration_ms.get().or(known_ms).unwrap_or(0.0),
        )
    } else {
        (0.0, known_ms.unwrap_or(0.0))
    };
    format!("{} / {}", timecode(position), timecode(duration))
}

/// `mm:ss.cc` of a position in milliseconds.
#[must_use]
pub fn timecode(ms: f64) -> String {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    // a position in milliseconds, non-negative and far below u64::MAX
    let centis = (ms.max(0.0).round() / 10.0) as u64;
    format!(
        "{:02}:{:02}.{:02}",
        centis / 6000,
        (centis / 100) % 60,
        centis % 100
    )
}

/// A seek asked before the clip said how long it is: the clip and where,
/// in 0..1; played once its duration is known.
#[derive(Debug, Clone, PartialEq)]
struct PendingSeek {
    /// The clip.
    id: String,
    /// Where, in 0..1.
    fraction: f32,
}

#[derive(Default)]
struct Pending(Rc<RefCell<Option<PendingSeek>>>);

/// Moves `clip`'s playhead to `fraction` of the way in, as the web Studio's
/// waveform click does: the audio plays on if it played, and a clip that
/// stood still stays paused where it moved. A clip not loaded yet is loaded
/// and jumps to the place once it says how long it is.
pub fn seek_to(clip: &Clip, fraction: f32) {
    let view = playback::view();
    let duration = view.duration_ms.get().unwrap_or(0.0);
    let sounding = playback::is_current(clip.id())
        && matches!(
            view.state.get_untracked(),
            PlaybackState::Playing | PlaybackState::Loading
        );
    let fraction = fraction.clamp(0.0, 1.0);
    if playback::is_current(clip.id()) && duration > 0.0 {
        #[allow(clippy::cast_precision_loss)] // a share of a clip, 0..=1
        let from = f64::from(fraction) * duration;
        if sounding {
            playback::play(clip, Some(from));
        } else {
            playback::load_paused(clip, Some(from));
        }
        return;
    }
    global::<Pending>().with(|pending| {
        pending.0.replace(Some(PendingSeek {
            id: clip.id().to_owned(),
            fraction,
        }))
    });
    // From the start, until the length is known.
    if sounding {
        playback::play(clip, None);
    } else {
        playback::load_paused(clip, None);
    }
}

/// The jump a [`seek_to`] asked of the clip `id` before its length was
/// known, in milliseconds of `duration_ms`; taken, so it is asked once.
pub fn take_pending_seek(id: &str, duration_ms: f64) -> Option<f64> {
    global::<Pending>().with(|pending| {
        let mut pending = pending.0.borrow_mut();
        let asked = pending.as_ref().filter(|asked| asked.id == id)?;
        let fraction = asked.fraction;
        *pending = None;
        #[allow(clippy::cast_precision_loss)] // a share of a clip, 0..=1
        Some(f64::from(fraction) * duration_ms)
    })
}

/// Plays `clip` from the start again.
pub fn restart(clip: &Clip) {
    playback::play(clip, Some(0.0));
}

/// A round button that plays, pauses or resumes `clip`, showing which it
/// would do.
pub fn play_button(clip: Clip) -> impl IntoElement {
    let icon_id = clip.id().to_owned();
    let playing = move || {
        playback::view()
            .id
            .with(|current| current.as_deref() == Some(icon_id.as_str()))
            && playback::view()
                .state
                .with(|state| matches!(*state, PlaybackState::Playing | PlaybackState::Loading))
    };
    button()
        .on_press(move || playback::toggle(&clip))
        .size(px(32.0))
        .items_center()
        .justify_center()
        .rounded(px(16.0))
        .bg(move || theme().primary)
        .active(|s| s.opacity(0.6))
        .accessibility_label("Play or pause")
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

/// The web Studio's `<audio controls>`: the play button, a track that seeks
/// to where it is pressed (starting the clip there, as the web's does), and
/// how far the clip is of its length (`0:01 / 0:05`).
pub fn audio_controls(clip: Clip) -> impl IntoElement {
    audio_controls_known(clip, || None, 36.0)
}

/// [`audio_controls`] for a clip the page knows to be some length before
/// the player loads it: the web's `<audio preload>` shows a file's length
/// at once, so `known_ms` stands in for it until the player says its own.
/// `height` is the web's own for its `<audio>`: 36 where it is `h-9` (a
/// card's whole width), 32 where it is `h-8` (a row's).
pub fn audio_controls_known(
    clip: Clip,
    known_ms: impl Fn() -> Option<f64> + 'static,
    height: f32,
) -> impl IntoElement {
    // A press on the track plays the clip again, under its name.
    let track = clip.clone();
    let shown_id = clip.id().to_owned();
    let width = signal(0.0_f32);
    let filled_id = shown_id.clone();
    let clock_id = shown_id;
    view()
        .flex_1()
        .min_w_0()
        .h(px(height))
        .flex_row()
        .items_center()
        .gap_2()
        .px_2()
        .rounded(px(8.0))
        .bg(move || theme().muted)
        .child(play_button(clip))
        .child(
            view()
                .flex_1()
                .min_w_0()
                .h(px(8.0))
                .rounded(px(4.0))
                .overflow_hidden()
                .bg(move || theme().input)
                .on_layout(move |b: &Bounds<Points>| width.set(b.size.width.0))
                .on_press(move |e: &PressEvent| {
                    let width = width.get();
                    if width > 0.0 {
                        seek_to(&track, (e.position.x.0 / width).clamp(0.0, 1.0));
                    }
                })
                .child(
                    view()
                        .h_full()
                        .bg(move || theme().primary)
                        .w(move || relative(fraction_of(&filled_id))),
                ),
        )
        .child(
            text(move || SharedString::from(audio_clock_known(&clock_id, known_ms())))
                .text_xs()
                .tabular_nums()
                .text_color(move || theme().foreground),
        )
}

/// `0:01 / 0:05`: where the clip `id` is and how long it runs, as a
/// browser's audio controls word it. Before the player loads the clip, a
/// length the page knows stands in for its own (`0:00` until either).
#[must_use]
pub fn audio_clock_known(id: &str, known_ms: Option<f64>) -> String {
    let view = playback::view();
    let (position, duration) = if view.id.with(|current| current.as_deref() == Some(id)) {
        (
            view.position_ms.get(),
            view.duration_ms.get().or(known_ms).unwrap_or(0.0),
        )
    } else {
        (0.0, known_ms.unwrap_or(0.0))
    };
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a player's position and length in milliseconds: non-negative, far below u64::MAX"
    )]
    {
        format!(
            "{} / {}",
            crate::ui::parts::clock(position as u64),
            crate::ui::parts::clock(duration as u64)
        )
    }
}
