//! The Transcribe page: an audio file picked, or the microphone recorded
//! here with its meter; what was said, as said and as written, or a reference
//! script placed on the words, with their times; the server's history.

use nsh_base::{button, text_view, theme};
use nsh_core::prelude::*;

use crate::{
    api::speech::{
        AlignResult, DiffSegment, DualTranscript, Transcript, TranscriptStyle, WordTimestamp,
    },
    store::asr::{self, AsrMode, AsrState},
    ui::{
        controls::{
            choice_field, ghost_icon_button, ghost_row_button, primary_button, secondary_button,
        },
        form::bound_field,
        icons::{IconName, Tint, icon},
        parts::{Tone, meter, pill, time_ago},
    },
};

/// The page.
pub fn asr_page() -> impl IntoElement {
    asr::load();
    view()
        .flex_1()
        .flex_row()
        .min_h_0()
        .gap_4()
        .p_5()
        .on_file_drop(|event: &FileDropEvent| {
            if let Some(path) = event
                .uris
                .first()
                .and_then(|uri| nsh_core::access::file_url_path(uri))
            {
                asr::drop_audio(path);
            }
        })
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
        .child(choice_field(
            "How to read it",
            move || {
                Some(SharedString::from(
                    asr::asr().with(|state| state.mode.label()),
                ))
            },
            AsrMode::ALL
                .iter()
                .map(|mode| {
                    (
                        SharedString::from(mode.label()),
                        SharedString::from(mode.label()),
                    )
                })
                .collect(),
            "How to read it",
            |picked: &SharedString| {
                if let Some(mode) = AsrMode::ALL
                    .into_iter()
                    .find(|mode| mode.label() == picked.as_str())
                {
                    asr::asr().update(move |state| state.mode = mode);
                }
            },
        ))
        .child(when(
            move || asr::asr().with(|state| state.mode == AsrMode::Transcribe),
            style_choice,
        ))
        .child(when(
            move || asr::asr().with(|state| state.mode == AsrMode::Align),
            || {
                bound_field(
                    asr::asr,
                    "Reference script",
                    |state: &AsrState| state.script.clone(),
                    |state, value| state.script = value,
                )
            },
        ))
        .child(bound_field(
            asr::asr,
            "Language (en, zh, or blank for a guess)",
            |state: &AsrState| state.language.clone(),
            |state, value| state.language = value,
        ))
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
            move || {
                primary_button("Transcribe", || {
                    let _ = asr::transcribe();
                })
            },
        ))
        .child(when(
            move || asr::asr().with(|state| state.busy),
            || {
                text("Transcribing… the first request loads the model first.")
                    .text_xs()
                    .text_color(move || theme().muted_foreground)
            },
        ))
        .child(history())
}

fn style_choice() -> impl IntoElement {
    choice_field(
        "Style",
        move || {
            Some(SharedString::from(
                asr::asr().with(|state| state.style.label()),
            ))
        },
        TranscriptStyle::ALL
            .iter()
            .map(|style| {
                (
                    SharedString::from(style.label()),
                    SharedString::from(style.label()),
                )
            })
            .collect(),
        "Style",
        |picked: &SharedString| {
            if let Some(style) = TranscriptStyle::ALL
                .into_iter()
                .find(|style| style.label() == picked.as_str())
            {
                asr::asr().update(move |state| state.style = style);
            }
        },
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
                    state.align_result = None;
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
                        .flex_row()
                        .items_center()
                        .self_start()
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

/// The server's history of transcriptions, to load back or delete.
fn history() -> impl IntoElement {
    view()
        .flex_col()
        .gap_1()
        .w_full()
        .child(
            text("History")
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || theme().muted_foreground),
        )
        .child(
            scroll()
                .max_h(px(150.0))
                .child(view().flex_col().gap_1().child(each(
                    || {
                        asr::asr().with(|state| {
                            state
                                .history
                                .iter()
                                .map(|entry| entry.id.clone())
                                .collect::<Vec<_>>()
                        })
                    },
                    Clone::clone,
                    |id, _| history_row(id),
                ))),
        )
}

fn history_row(id: ReadSignal<String>) -> impl IntoElement {
    let entry = move || {
        asr::asr().with(|state| {
            state
                .history
                .iter()
                .find(|entry| entry.id == id.get())
                .cloned()
        })
    };
    view()
        .flex_row()
        .items_center()
        .gap_1()
        .child(
            button()
                .on_press(move || asr::load_history_item(&id.get_untracked()))
                .accessibility_label(move || {
                    SharedString::from(entry().map_or_default(|entry| entry.title))
                })
                .flex_row()
                .items_center()
                .gap_2()
                .flex_1()
                .px_1()
                .py_1()
                .rounded(move || theme().radius)
                .active(|s| s.bg(move || theme().accent))
                .child(
                    text(move || entry().map_or_default(|entry| entry.title))
                        .text_xs()
                        .number_of_lines(1)
                        .flex_1()
                        .text_color(move || theme().foreground),
                )
                .child(
                    text(move || entry().map_or_default(|entry| time_ago(entry.created_at_unix_s)))
                        .text_xs()
                        .text_color(move || theme().muted_foreground),
                ),
        )
        .child(ghost_row_button(
            IconName::Trash,
            "Delete the entry",
            move || {
                asr::delete_history_item(&id.get_untracked());
            },
        ))
}

// --- The results -------------------------------------------------------------

fn results() -> impl IntoElement {
    scroll().flex_1().child(dynamic(move || {
        let state = asr::asr().get();
        if let Some(dual) = state.dual_result {
            return dual_result(&dual).into_element();
        }
        if let Some(transcript) = state.transcript {
            return single_result(&transcript).into_element();
        }
        if let Some(align) = state.align_result {
            return align_result(&align).into_element();
        }
        text("Nothing heard yet: choose a file or record.")
            .text_sm()
            .text_color(move || theme().muted_foreground)
            .into_element()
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
    let realtime = dual.metrics.and_then(|metrics| metrics.realtime_factor);
    let duration = dual.metrics.and_then(|metrics| metrics.audio_duration_s);
    let count = dual.words.len();
    let diff_line = diff_line(&dual.diff);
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
            .child(metrics_line(realtime, duration, count))
            .child(when(filler_count > 0, move || {
                text(format!("{filler_count} left out: {}", fillers.join(", ")))
                    .text_xs()
                    .text_color(move || theme().muted_foreground)
            }))
            .child(when(diff_line.is_some(), move || {
                text(diff_line.clone().unwrap_or_default())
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

/// The words the two texts differ by: what was said and left out, and what
/// was written and not said.
fn diff_line(diff: &[DiffSegment]) -> Option<String> {
    let removed: Vec<String> = diff
        .iter()
        .filter(|segment| segment.kind == "removed")
        .map(|segment| segment.text.clone())
        .collect();
    let inserted: Vec<String> = diff
        .iter()
        .filter(|segment| segment.kind == "inserted")
        .map(|segment| segment.text.clone())
        .collect();
    let mut parts = Vec::new();
    if !removed.is_empty() {
        parts.push(format!("− {}", removed.join(" ")));
    }
    if !inserted.is_empty() {
        parts.push(format!("+ {}", inserted.join(" ")));
    }
    (!parts.is_empty()).then(|| format!("diff: {}", parts.join(" · ")))
}

fn align_result(align: &AlignResult) -> impl IntoElement {
    let warning = align.alignment_warning.clone();
    let unaligned = align.unaligned_words.clone();
    let words_list = align.words.clone();
    let realtime = align.metrics.and_then(|metrics| metrics.realtime_factor);
    let duration = align.metrics.and_then(|metrics| metrics.audio_duration_s);
    let count = align.words.len();
    card(
        "Script placed",
        view()
            .flex_col()
            .gap_3()
            .w_full()
            .child(selectable(&align.text))
            .child(metrics_line(realtime, duration, count))
            .child(when(!unaligned.is_empty(), move || {
                text(format!("Not placed: {}", unaligned.join(", ")))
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
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .child(
                    text(title)
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .child(when(
                            move || asr::asr().with(|state| state.copied),
                            || pill("copied", || Tone::Accent),
                        ))
                        .child(when(
                            move || asr::asr().with(|state| state.audio.is_some()),
                            || {
                                ghost_icon_button(IconName::Play, "Play the audio", || {
                                    asr::play_from(0.0);
                                })
                            },
                        ))
                        .child(when(
                            move || asr::asr().with(AsrState::has_result),
                            || ghost_icon_button(IconName::Copy, "Copy the text", asr::copy_result),
                        )),
                ),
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

/// The words with their times, one line each; a press plays the audio from
/// the word.
fn words(words: Vec<WordTimestamp>) -> impl IntoElement {
    let rows: Vec<(String, String, String, f64)> = words
        .into_iter()
        .map(|word| {
            (
                format!("{:>5.2}", word.start),
                format!("{:<5.2}", word.end),
                word.text.clone(),
                word.start,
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
                button()
                    .on_press(move || asr::play_from(row.with(|(_, _, _, start)| *start)))
                    .accessibility_label(move || {
                        SharedString::from(format!(
                            "Play from {}",
                            row.with(|(_, _, word, _)| word.clone())
                        ))
                    })
                    .flex_row()
                    .gap_3()
                    .px_1()
                    .rounded(move || theme().radius)
                    .active(|s| s.bg(move || theme().accent))
                    .child(
                        text(move || row.with(|(start, _, _, _)| start.clone()))
                            .text_xs()
                            .tabular_nums()
                            .text_color(move || theme().muted_foreground),
                    )
                    .child(
                        text(move || row.with(|(_, end, _, _)| end.clone()))
                            .text_xs()
                            .tabular_nums()
                            .text_color(move || theme().muted_foreground),
                    )
                    .child(
                        text(move || row.with(|(_, _, word, _)| word.clone()))
                            .text_xs()
                            .text_color(move || theme().foreground),
                    )
            },
        ))
}
