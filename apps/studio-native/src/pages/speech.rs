//! The Speech page: what to say and how, on the left; the clip made and the
//! clips kept, to play and save, on the right.

use nsh_base::{button, input, theme};
use nsh_core::{element::SubmitBehavior, prelude::*};

use crate::{
    api::speech::TtsEngine,
    audio::playback::{self, PlaybackState},
    store::speech::{self, SpeechState},
    ui::{
        controls::{choice, ghost_icon_button, primary_button, secondary_button},
        icons::{IconName, Tint, icon},
        parts::{bar, pill},
    },
};

/// The page.
pub fn speech_page() -> impl IntoElement {
    drop(spawn(async move {
        speech::load_clips().await;
    }));
    view()
        .flex_1()
        .flex_row()
        .min_h_0()
        .gap_4()
        .p_5()
        .child(form())
        .child(
            view()
                .flex_1()
                .flex_col()
                .gap_4()
                .child(latest())
                .child(clips()),
        )
}

// --- The form ----------------------------------------------------------------

fn form() -> impl IntoElement {
    view()
        .w(px(340.0))
        .flex_col()
        .gap_3()
        .p_4()
        .rounded(move || theme().radius)
        .bg(move || theme().card)
        .border_1()
        .border_color(move || theme().border)
        .child(
            text("Say it")
                .text_lg()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || theme().foreground),
        )
        .child(choice(
            move || {
                Some(SharedString::from(
                    speech::speech().with(|state| state.engine.label()),
                ))
            },
            TtsEngine::ALL
                .iter()
                .map(|engine| {
                    (
                        engine.label().to_owned().into(),
                        engine.label().to_owned().into(),
                    )
                })
                .collect(),
            "Engine",
            "Engine",
            move |picked: &SharedString| {
                if let Some(engine) = TtsEngine::ALL
                    .into_iter()
                    .find(|engine| engine.label() == picked.as_str())
                {
                    speech::update(move |state| state.engine = engine);
                }
            },
        ))
        .child(text_field(
            "Voice (a preset's name, or a .itts_voice profile)",
            |state| state.voice.clone(),
            |state, value| state.voice = value,
        ))
        .child(text_field(
            "How to say it, in words",
            |state| state.instruct.clone(),
            |state, value| state.instruct = value,
        ))
        .child(
            view()
                .flex_row()
                .gap_3()
                .items_start()
                .child(view().flex_1().child(text_field(
                    "Speed",
                    |state| format!("{:.1}", state.speed),
                    |state, value| {
                        if let Ok(speed) = value.trim().parse::<f32>()
                            && (0.5..=2.0).contains(&speed)
                        {
                            state.speed = speed;
                        }
                    },
                )))
                .child(view().flex_1().child(text_field(
                    "Language",
                    |state| state.language.clone(),
                    |state, value| state.language = value,
                ))),
        )
        .child(text_area(
            |state| state.text.clone(),
            |state, value| state.text = value,
        ))
        .child(reference_audio())
        .child(when(
            move || speech::speech().with(|state| state.error.is_some()),
            || {
                text(move || speech::speech().with(|state| state.error.clone().unwrap_or_default()))
                    .text_xs()
                    .text_color(move || theme().destructive)
            },
        ))
        .child(primary_button("Generate", || {
            let _ = speech::generate();
        }))
        .child(when(
            move || speech::speech().with(|state| state.busy),
            || {
                text("Synthesizing… the first clip loads the model first.")
                    .text_xs()
                    .text_color(move || theme().muted_foreground)
            },
        ))
}

/// A field of the page's state, bound to it both ways.
fn text_field(
    label: &'static str,
    get: impl Fn(&SpeechState) -> String + Copy + 'static,
    set: impl Fn(&mut SpeechState, String) + Copy + 'static,
) -> impl IntoElement {
    view()
        .flex_col()
        .gap_1()
        .items_start()
        .child(
            text(label)
                .text_xs()
                .text_color(move || theme().muted_foreground),
        )
        .child(
            input()
                .multiline(false)
                .value(move || speech::speech().with(get))
                .on_change(move |text: &str| {
                    let value = text.to_owned();
                    speech::update(move |state| set(state, value));
                })
                .placeholder(label)
                .label(label)
                .h_9()
                .px_3()
                .text_sm()
                .rounded(move || theme().radius)
                .border_1()
                .border_color(move || theme().input)
                .bg(move || theme().background)
                .text_color(move || theme().foreground)
                .focus(|s| s.border_color(move || theme().ring))
                .w_full(),
        )
}

/// The text to say: several lines.
fn text_area(
    get: impl Fn(&SpeechState) -> String + Copy + 'static,
    set: impl Fn(&mut SpeechState, String) + Copy + 'static,
) -> impl IntoElement {
    view()
        .flex_col()
        .gap_1()
        .items_start()
        .child(
            text("Text")
                .text_xs()
                .text_color(move || theme().muted_foreground),
        )
        .child(
            input()
                .multiline(true)
                .submit_behavior(SubmitBehavior::Newline)
                .value(move || speech::speech().with(get))
                .on_change(move |text: &str| {
                    let value = text.to_owned();
                    speech::update(move |state| set(state, value));
                })
                .placeholder("Text")
                .label("Text")
                .h(px(140.0))
                .p_3()
                .text_sm()
                .rounded(move || theme().radius)
                .border_1()
                .border_color(move || theme().input)
                .bg(move || theme().background)
                .text_color(move || theme().foreground)
                .focus(|s| s.border_color(move || theme().ring))
                .w_full(),
        )
}

fn reference_audio() -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(secondary_button(
            "Reference clip",
            speech::pick_reference_audio,
        ))
        .child(
            text(move || {
                speech::speech().with(|state| {
                    state.ref_audio.as_ref().map_or_else(
                        || "none: the preset's voice".to_owned(),
                        |audio| audio.name.clone(),
                    )
                })
            })
            .text_xs()
            .number_of_lines(1)
            .flex_1()
            .text_color(move || theme().muted_foreground),
        )
        .child(when(
            move || speech::speech().with(|state| state.ref_audio.is_some()),
            || {
                ghost_icon_button(IconName::Trash, "Drop the reference clip", || {
                    speech::update(|state| state.ref_audio = None);
                })
            },
        ))
}

// --- The clips ---------------------------------------------------------------

fn latest() -> impl IntoElement {
    view()
        .flex_col()
        .gap_2()
        .p_4()
        .rounded(move || theme().radius)
        .bg(move || theme().card)
        .border_1()
        .border_color(move || theme().border)
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    text("Latest")
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                )
                .child(when(
                    move || speech::speech().with(|state| state.latest.is_some()),
                    move || {
                        ghost_icon_button(
                            IconName::Download,
                            "Save the clip as a file",
                            speech::save_latest,
                        )
                    },
                )),
        )
        .child(dynamic(move || {
            let Some(clip) = speech::speech().with(|state| state.latest.clone()) else {
                return text("Nothing yet: write something and generate.")
                    .text_sm()
                    .text_color(move || theme().muted_foreground)
                    .into_element();
            };
            view()
                .flex_row()
                .items_center()
                .gap_3()
                .child(play_button(&clip))
                .child(
                    view()
                        .flex_col()
                        .gap_1()
                        .items_start()
                        .flex_1()
                        .child(
                            text(clip.title)
                                .text_sm()
                                .number_of_lines(2)
                                .text_color(move || theme().foreground),
                        )
                        .child(progress_of(&clip.id)),
                )
                .into_element()
        }))
}

fn clips() -> impl IntoElement {
    view()
        .flex_col()
        .gap_2()
        .flex_1()
        .min_h_0()
        .child(
            text("Clips")
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || theme().foreground),
        )
        .child(
            scroll()
                .flex_1()
                .child(view().flex_col().gap_1().child(each(
                    || {
                        speech::speech().with(|state| {
                            state
                                .clips
                                .iter()
                                .map(|clip| clip.id.clone())
                                .collect::<Vec<_>>()
                        })
                    },
                    Clone::clone,
                    |id, _| clip_row(id),
                ))),
        )
}

fn clip_row(id: ReadSignal<String>) -> impl IntoElement {
    let clip = move || {
        speech::speech().with(|state| state.clips.iter().find(|clip| clip.id == id.get()).cloned())
    };
    let pressed = move || {
        if let Some(clip) = clip() {
            speech::toggle(&clip);
        }
    };
    let title = move || clip().map_or_default(|clip| clip.title);
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(
            button()
                .on_press(pressed)
                .accessibility_label(move || SharedString::from(title()))
                .flex_row()
                .items_center()
                .gap_3()
                .flex_1()
                .px_2()
                .py_1p5()
                .rounded(move || theme().radius)
                .active(|s| s.bg(move || theme().accent))
                .child(dynamic(move || {
                    clip().map(|clip| play_button(&clip).into_element())
                }))
                .child(
                    text(title)
                        .text_sm()
                        .number_of_lines(1)
                        .flex_1()
                        .text_color(move || theme().foreground),
                )
                .child(
                    text(move || clip().map_or_default(|clip| time_ago(clip.created_at)))
                        .text_xs()
                        .text_color(move || theme().muted_foreground),
                ),
        )
        .child(when(
            move || clip().is_some(),
            move || {
                pill(
                    move || {
                        clip().map_or_default(|clip| {
                            clip.duration_ms.map_or_else(|| "—".to_owned(), clock)
                        })
                    },
                    || crate::ui::parts::Tone::Neutral,
                )
            },
        ))
}

/// A round button that plays or stops `clip`, showing which it would do.
fn play_button(clip: &crate::store::speech::Clip) -> impl IntoElement {
    let id = clip.id.clone();
    let url = clip.url();
    let icon_id = clip.id.clone();
    let playing = move || {
        playback::view()
            .id
            .with(|current| current.as_deref() == Some(icon_id.as_str()))
            && playback::view()
                .state
                .with(|state| *state == PlaybackState::Playing || *state == PlaybackState::Loading)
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

/// How far the clip is, and how long, while it is the one playing.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a player's position in milliseconds: non-negative, far below u64::MAX
fn progress_of(id: &str) -> impl IntoElement {
    let playback_view = playback::view();
    let id = id.to_owned();
    let id_for_bar = id.clone();
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(bar(220.0, move || {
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
                    clock(playback_view.position_ms.get() as u64),
                    playback_view
                        .duration_ms
                        .get()
                        .map_or_else(|| "—".to_owned(), |ms| clock(ms as u64))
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

/// `m:ss` of a duration in milliseconds.
fn clock(millis: u64) -> String {
    let seconds = millis / 1000;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

fn time_ago(unix_seconds: u64) -> String {
    crate::api::dto::format_time_ago(
        (unix_seconds * 1000).cast_signed(),
        crate::api::dto::unix_millis().cast_signed(),
    )
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn test_should_clock_a_duration() {
        assert_eq!(clock(0), "0:00");
        assert_eq!(clock(61_500), "1:01");
        assert_eq!(clock(600_000), "10:00");
    }
}
