//! The Speech page: what to say and how, on the left; the clip made and the
//! clips kept, to play and save, on the right.

use nsh_base::{button, theme};
use nsh_core::prelude::*;

use crate::{
    api::speech::TtsEngine,
    store::speech,
    ui::{
        controls::{choice, ghost_icon_button, primary_button, secondary_button},
        form::{bound_area, bound_field},
        icons::IconName,
        parts::{clock, pill, time_ago},
        playback::{play_button, progress_of},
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
        .child(engine_choice())
        .child(bound_field(
            speech::speech,
            "Voice (a preset's name, or a .itts_voice profile)",
            |state| state.voice.clone(),
            |state, value| state.voice = value,
        ))
        .child(bound_field(
            speech::speech,
            "How to say it, in words",
            |state| state.instruct.clone(),
            |state, value| state.instruct = value,
        ))
        .child(rate_row())
        .child(bound_area(
            speech::speech,
            "Text",
            140.0,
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

fn engine_choice() -> impl IntoElement {
    choice(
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
    )
}

fn rate_row() -> impl IntoElement {
    view()
        .flex_row()
        .gap_3()
        .items_start()
        .child(view().flex_1().child(bound_field(
            speech::speech,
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
        .child(view().flex_1().child(bound_field(
            speech::speech,
            "Language",
            |state| state.language.clone(),
            |state, value| state.language = value,
        )))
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
                .child(play_button(clip.id.clone(), clip.url()))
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
                        .child(progress_of(&clip.id, 220.0)),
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
                    clip().map(|clip| play_button(clip.id.clone(), clip.url()).into_element())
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
