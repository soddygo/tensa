//! The Transcribe page: an audio file picked, or the microphone recorded
//! here with its meter; what was said, with the words' times, and when asked
//! twice at once, as written too.

use nsh_base::{button, text_view, theme};
use nsh_core::prelude::*;

use crate::{
    api::speech::{DualTranscript, Transcript, WordTimestamp},
    store::asr,
    ui::{
        controls::{ghost_icon_button, primary_button, secondary_button, toggle_field},
        icons::{IconName, Tint, icon},
        parts::{Tone, meter, pill},
    },
};

/// The page.
pub fn asr_page() -> impl IntoElement {
    view()
        .flex_1()
        .flex_row()
        .min_h_0()
        .gap_4()
        .p_5()
        .child(controls())
        .child(view().flex_1().flex_col().min_h_0().child(results()))
}

// --- The controls ------------------------------------------------------------

fn controls() -> impl IntoElement {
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
            text("Hear it")
                .text_lg()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || theme().foreground),
        )
        .child(
            view()
                .flex_row()
                .gap_3()
                .items_start()
                .child(view().flex_1().child(field(
                    "Language",
                    |state| state.language.clone(),
                    |state, value| state.language = value,
                )))
                .child(view().flex_1().child(toggle_field(
                    "As said and as written",
                    || asr::asr().with(|state| state.dual),
                    |next| asr::asr().update(|state| state.dual = next),
                ))),
        )
        .child(dynamic(move || file_row().into_element()))
        .child(recorder())
        .child(when(
            move || asr::asr().with(|state| state.error.is_some()),
            || {
                text(move || asr::asr().with(|state| state.error.clone().unwrap_or_default()))
                    .text_xs()
                    .text_color(move || theme().destructive)
            },
        ))
        .child(when(
            move || asr::asr().with(|state| state.audio.is_some() && !state.recording),
            move || primary_button("Transcribe", asr::transcribe),
        ))
        .child(when(
            move || asr::asr().with(|state| state.busy),
            || {
                text("Transcribing… the first request loads the model first.")
                    .text_xs()
                    .text_color(move || theme().muted_foreground)
            },
        ))
}

/// A field of the page's state, bound to it both ways.
fn field(
    label: &'static str,
    get: impl Fn(&asr::AsrState) -> String + Copy + 'static,
    set: impl Fn(&mut asr::AsrState, String) + Copy + 'static,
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
            crate::ui::controls::text_field(signal(String::new()))
                .value(move || asr::asr().with(get))
                .on_change(move |text: &str| asr::asr().update(|state| set(state, text.to_owned())))
                .placeholder(label)
                .label(label)
                .w_full(),
        )
}

fn file_row() -> impl IntoElement {
    let audio = asr::asr().with(|state| state.audio.clone());
    let name = audio.as_ref().map_or_else(
        || "none: choose or record".to_owned(),
        |audio| audio.name.clone(),
    );
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(secondary_button("Choose a file", asr::pick_audio))
        .child(
            text(name)
                .text_xs()
                .number_of_lines(1)
                .flex_1()
                .text_color(move || theme().muted_foreground),
        )
        .child(when(audio.is_some(), || {
            ghost_icon_button(IconName::Trash, "Drop the audio", || {
                asr::asr().update(|state| {
                    state.audio = None;
                    state.transcript = None;
                    state.dual_result = None;
                });
            })
        }))
}

/// The microphone: a button to record or stop, the time, the meter while it
/// records and the last recording's shape after.
fn recorder() -> impl IntoElement {
    let recording = move || asr::asr().with(|state| state.recording);
    view()
        .flex_col()
        .gap_2()
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_3()
                .child(
                    button()
                        .on_press(move || {
                            if recording() {
                                asr::stop_recording();
                            } else {
                                asr::start_recording();
                            }
                        })
                        .accessibility_label(move || {
                            SharedString::from(if recording() {
                                "Stop recording"
                            } else {
                                "Record"
                            })
                        })
                        .px_3()
                        .py_2()
                        .gap_2()
                        .rounded(move || theme().radius)
                        .bg(move || {
                            if recording() {
                                theme().destructive
                            } else {
                                theme().primary
                            }
                        })
                        .active(|s| s.opacity(0.6))
                        .child(
                            icon()
                                .name(move || {
                                    if recording() {
                                        IconName::Square
                                    } else {
                                        IconName::Mic
                                    }
                                })
                                .size(14.0)
                                .tint(move || Tint::from(theme().primary_foreground)),
                        )
                        .child(
                            text(move || if recording() { "Stop" } else { "Record" })
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(move || theme().primary_foreground),
                        ),
                )
                .child(
                    text(move || {
                        asr::asr().with(|state| {
                            format!(
                                "{}.{:01} s",
                                state.elapsed_ms / 1000,
                                (state.elapsed_ms % 1000) / 100
                            )
                        })
                    })
                    .text_xs()
                    .tabular_nums()
                    .text_color(move || theme().muted_foreground),
                ),
        )
        .child(meter(px(300.0), px(40.0), move || {
            asr::asr().with(|state| {
                let mut bars = state.waveform.clone();
                if state.recording && !bars.is_empty() {
                    let last = bars.len() - 1;
                    bars[last] = state.level;
                }
                bars
            })
        }))
}

// --- The results -------------------------------------------------------------

fn results() -> impl IntoElement {
    scroll().flex_1().child(dynamic(move || {
        match asr::asr().with(|state| (state.dual_result.clone(), state.transcript.clone())) {
            (Some(dual), _) => dual_result(&dual).into_element(),
            (None, Some(transcript)) => single_result(&transcript).into_element(),
            (None, None) => text("Nothing heard yet: choose a file or record.")
                .text_sm()
                .text_color(move || theme().muted_foreground)
                .into_element(),
        }
    }))
}

fn single_result(transcript: &Transcript) -> impl IntoElement {
    let realtime = transcript
        .metrics
        .and_then(|metrics| metrics.realtime_factor);
    let duration = transcript.duration;
    let count = transcript.words.len();
    let words_list = transcript.words.clone();
    card(
        "Transcript",
        view()
            .flex_col()
            .gap_3()
            .w_full()
            .child(selectable(&transcript.text))
            .child(metrics_line(realtime, duration, count))
            .child(when(!words_list.is_empty(), move || {
                words(words_list.clone())
            })),
    )
}

fn dual_result(dual: &DualTranscript) -> impl IntoElement {
    let fillers: Vec<String> = dual
        .fillers
        .iter()
        .map(|filler| filler.text.clone())
        .collect();
    let filler_count = fillers.len();
    let warning = dual.alignment_warning.clone();
    let words_list = dual.words.clone();
    let verbatim = dual.verbatim.clone();
    let clean = dual.clean.clone();
    card(
        "As said and as written",
        view()
            .flex_col()
            .gap_3()
            .w_full()
            .child(
                view()
                    .flex_row()
                    .gap_2()
                    .items_start()
                    .child(pill(move || "as said".to_owned(), || Tone::Neutral))
                    .child(selectable(&verbatim)),
            )
            .child(
                view()
                    .flex_row()
                    .gap_2()
                    .items_start()
                    .child(pill(move || "as written".to_owned(), || Tone::Accent))
                    .child(selectable(&clean)),
            )
            .child(when(filler_count > 0, move || {
                text(format!("{filler_count} left out: {}", fillers.join(", ")))
                    .text_xs()
                    .text_color(move || theme().muted_foreground)
            }))
            .child(when(warning.is_some(), move || {
                text(warning.clone().unwrap_or_default())
                    .text_xs()
                    .text_color(move || theme().destructive)
            }))
            .child(when(!words_list.is_empty(), move || {
                words(words_list.clone())
            })),
    )
}

fn card(title: &'static str, body: impl IntoElement) -> impl IntoElement {
    view()
        .flex_col()
        .gap_2()
        .p_4()
        .w_full()
        .rounded(move || theme().radius)
        .bg(move || theme().card)
        .border_1()
        .border_color(move || theme().border)
        .items_start()
        .child(
            text(title)
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || theme().foreground),
        )
        .child(body)
}

/// The words as they can be selected and copied.
fn selectable(text_value: &str) -> impl IntoElement {
    let text_value = text_value.to_owned();
    text_view()
        .markdown(move || Some(SharedString::from(text_value.clone())))
        .selectable(true)
        .gap_2()
        .text_size(px(15.0))
        .line_height(px(22.0))
        .text_color(move || theme().foreground)
        .w_full()
}

fn metrics_line(realtime: Option<f64>, duration: Option<f64>, count: usize) -> impl IntoElement {
    let mut parts = vec![format!("{count} words")];
    if let Some(duration) = duration {
        parts.push(format!("{duration:.1} s of audio"));
    }
    if let Some(factor) = realtime {
        parts.push(format!("{factor:.1}× real time"));
    }
    let line = parts.join(" · ");
    text(line)
        .text_xs()
        .text_color(move || theme().muted_foreground)
}

/// The words with their times, one line each.
fn words(words: Vec<WordTimestamp>) -> impl IntoElement {
    let rows: Vec<(String, String, String)> = words
        .into_iter()
        .map(|word| {
            (
                format!("{:>5.2}", word.start),
                format!("{:<5.2}", word.end),
                word.text.clone(),
            )
        })
        .collect();
    view()
        .flex_col()
        .gap_0p5()
        .w_full()
        .max_h(px(260.0))
        .child(each(
            move || rows.clone(),
            |row| row.2.clone(),
            |row, _| {
                view()
                    .flex_row()
                    .gap_3()
                    .child(
                        text(move || row.with(|(start, _, _)| start.clone()))
                            .text_xs()
                            .tabular_nums()
                            .text_color(move || theme().muted_foreground),
                    )
                    .child(
                        text(move || row.with(|(_, end, _)| end.clone()))
                            .text_xs()
                            .tabular_nums()
                            .text_color(move || theme().muted_foreground),
                    )
                    .child(
                        text(move || row.with(|(_, _, word)| word.clone()))
                            .text_xs()
                            .text_color(move || theme().foreground),
                    )
            },
        ))
}
