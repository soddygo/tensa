//! The Transcribe page: an audio file picked, or the microphone recorded
//! here with its meter; what was said, as said and as written, or a reference
//! script placed on the words, with their times; the server's history.

use nsh_base::{button, theme};
use nsh_core::prelude::*;

use crate::{
    api::speech::{
        AlignResult, DiffSegment, DualTranscript, Transcript, TranscriptMetrics, TranscriptStyle,
        WordTimestamp,
    },
    store::asr::{self, AsrMode, AsrState},
    ui::{
        area::{AreaStyle, area},
        controls::{ghost_icon_button, ghost_row_button},
        icons::{IconName, Tint, icon},
        palette,
        parts::{capitalized, time_ago, waveform_highlighted},
        web,
        web::text_mono,
    },
};

/// The page.
pub fn asr_page() -> impl IntoElement {
    asr::load();
    view()
        .flex_1()
        .min_h_0()
        // The history's drawer stands over the page's right edge.
        .relative()
        .flex_row()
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
        .child(
            view()
                .flex_1()
                .min_w_0()
                .flex_col()
                .min_h_0()
                .gap_4()
                .p_5()
                .child(player_card())
                .child(results()),
        )
        .child(when(
            move || asr::asr().with(|state| state.history_open),
            history_drawer,
        ))
}

/// The languages the model hears, as the web Studio lists them.
const LANGUAGES: [(&str, &str); 15] = [
    ("", "Auto-detect"),
    ("en", "English (en)"),
    ("zh", "Chinese (zh)"),
    ("ja", "Japanese (ja)"),
    ("ko", "Korean (ko)"),
    ("de", "German (de)"),
    ("fr", "French (fr)"),
    ("es", "Spanish (es)"),
    ("it", "Italian (it)"),
    ("pt", "Portuguese (pt)"),
    ("nl", "Dutch (nl)"),
    ("pl", "Polish (pl)"),
    ("vi", "Vietnamese (vi)"),
    ("ar", "Arabic (ar)"),
    ("el", "Greek (el)"),
];

fn history_toggle() -> impl IntoElement {
    button()
        .on_press(asr::toggle_history)
        .accessibility_label("History")
        .flex_row()
        .items_center()
        .gap_1()
        // The web's is squeezed in the head's row to its first word's
        // width, and wraps its count under it.
        .max_w(px(82.0))
        .px_2p5()
        .py_1()
        .rounded(px(8.0))
        .border_1()
        .border_color(palette::border())
        .bg(palette::card())
        .active(|s| s.bg(palette::track()))
        .child(
            icon()
                .name(IconName::History)
                .size(14.0)
                .tint(move || Tint::from(palette::text_body())),
        )
        .child(
            text(move || {
                SharedString::from(format!(
                    "History ({})",
                    asr::asr().with(|state| state.history.len())
                ))
            })
            .text_size(px(11.0))
            .font_weight(FontWeight::MEDIUM)
            .text_color(palette::text_body()),
        )
}

/// The column's head: the serif title, what it does, and History.
fn column_head() -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .child(
            view()
                .flex_1()
                .min_w_0()
                // The web's: the title on a 28-point line, its line under it
                // wrapping in what History leaves.
                .flex_col()
                .items_start()
                .child(web::heading(
                    text("Cohere Transcribe 2")
                        .text_size(px(18.0))
                        .line_height(px(28.0))
                        .font_family(crate::ui::parts::SERIF)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette::text()),
                ))
                .child(
                    text("15-language ASR, CutDesk dual filler diff & 10ms alignment")
                        .text_size(px(11.0))
                        .number_of_lines(2)
                        .text_color(palette::text_muted()),
                ),
        )
        .child(history_toggle())
}

// --- The controls ------------------------------------------------------------

fn controls() -> impl IntoElement {
    view()
        .w(px(360.0))
        .flex_col()
        .min_h_0()
        .flex_shrink_0()
        .bg(move || AdaptiveColor::rgb(0x00F5_F3EC, 0x0018_1816).opacity(0.7))
        .border_r_1()
        .border_r_color(palette::border_page())
        .child(
            scroll().flex_1().child(
                // The web's: the head 12 above the mode tabs (`mb-3`), and
                // 16 between what follows (`mt-4`).
                view()
                    .w_full()
                    .flex_col()
                    .gap_4()
                    .p_4()
                    .child(
                        view()
                            .flex_col()
                            .gap_3()
                            .child(column_head())
                            .child(mode_switch()),
                    )
                    .child(audio_card())
                    .child(parameters_card())
                    .child(when(
                        move || asr::asr().with(|state| state.error.is_some()),
                        || {
                            view()
                                .px_3()
                                .py_2()
                                .rounded(px(12.0))
                                .border_1()
                                .border_color(palette::danger().opacity(0.3))
                                .bg(palette::danger().opacity(0.1))
                                .child(
                                    text(move || {
                                        asr::asr()
                                            .with(|state| state.error.clone().unwrap_or_default())
                                    })
                                    .text_xs()
                                    .text_color(palette::danger()),
                                )
                        },
                    ))
                    // Always there, as the web's: dimmed until there is audio,
                    // and made again per mode so its name follows the mode.
                    .child(each(
                        move || vec![asr::asr().with(|state| state.mode)],
                        |mode| format!("{mode:?}"),
                        |mode, _| {
                            web::big_accent_button(
                                move || {
                                    SharedString::from(if asr::asr().with(|state| state.busy) {
                                        "Analyzing Audio…".to_owned()
                                    } else {
                                        label_of(mode.get()).to_owned()
                                    })
                                },
                                run_label(),
                                // The web's icon follows the mode: scissors
                                // for the diff, sparks for a reading.
                                move || icon_of(mode.get()),
                                move || asr::asr().with(|state| state.busy),
                                || {
                                    let _ = asr::transcribe();
                                },
                                move || {
                                    asr::asr().with(|state| {
                                        state.audio.is_none() || state.busy || state.meter.recording
                                    })
                                },
                            )
                        },
                    )),
            ),
        )
}

/// What the run button says for the mode, as the web Studio's does.
fn run_label() -> &'static str {
    label_of(asr::asr().with(|state| state.mode))
}

/// What the run button says for a mode.
fn label_of(mode: AsrMode) -> &'static str {
    match mode {
        AsrMode::Dual => "Run Dual CutDesk Diff",
        AsrMode::Transcribe => "Transcribe Audio",
        AsrMode::Align => "Align Words (10ms)",
    }
}

/// The run button's icon for the mode, as the web Studio's: scissors for
/// the diff, sparks for a reading.
fn icon_of(mode: AsrMode) -> IconName {
    match mode {
        AsrMode::Dual => IconName::Scissors,
        AsrMode::Transcribe | AsrMode::Align => IconName::Sparkles,
    }
}

/// The three ways to read audio, as the web Studio's segmented switch.
fn mode_switch() -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_1()
        .p_1()
        .rounded(px(12.0))
        .border_1()
        .border_color(palette::border())
        .bg(move || AdaptiveColor::rgb(0x00EC_E9DF, 0x0014_1413).opacity(0.7))
        .children(AsrMode::ALL.into_iter().map(|mode| {
            let on = move || asr::asr().with(|state| state.mode == mode);
            button()
                .on_press(move || asr::asr().update(move |state| state.mode = mode))
                .accessibility_label(mode.web_label())
                .flex_1()
                .px_2()
                .py_1p5()
                .rounded(px(8.0))
                .style_when(on, |style| style.bg(palette::card()))
                .child(
                    text(mode.web_label())
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_center()
                        .text_color(move || {
                            if on() {
                                palette::text()
                            } else {
                                palette::text_muted()
                            }
                        }),
                )
        }))
}

fn drop_zone() -> impl IntoElement {
    // Copy: read by every part of the dropzone.
    let loaded = move || asr::asr().with(|state| state.audio.is_some());
    view()
        .flex_col()
        .w_full()
        .items_center()
        .gap_2p5()
        .p_3p5()
        .rounded(px(16.0))
        .bg(move || theme().card)
        .border_1()
        .border_color(move || theme().border)
        .child(browse_button(loaded))
        .child(
            view()
                .w_full()
                .pt_2p5()
                .border_t_1()
                .border_t_color(palette::border_soft())
                // The web's compact recorder: the time inside the Stop
                // label, the bar and its CLIP only while it records.
                .child(web::mic_recorder_compact(
                    move || asr::asr().with(|state| state.meter),
                    "Record Mic",
                    "Stop",
                    toggle_recording,
                )),
        )
}

/// The web's dropzone, a press away from picking a file: empty, the upload
/// mark over its words and the formats it takes; with a file, the file's
/// mark, its name and its size.
fn browse_button(loaded: impl Fn() -> bool + Copy + 'static) -> impl IntoElement {
    button()
        .on_press(asr::pick_audio)
        .accessibility_label("Choose a file")
        .w_full()
        .flex_col()
        .items_center()
        .py_3p5()
        .rounded(px(12.0))
        .border_2()
        .border_dashed()
        .border_color(move || {
            if loaded() {
                palette::border()
            } else {
                palette::border_soft()
            }
        })
        .bg(palette::inner())
        .hover(|style| style.border_color(palette::accent().opacity(0.6)))
        .active(|s| s.bg(palette::accent().opacity(0.1)))
        // Empty, the web's dropzone has the upload mark over its words
        // (`mb-1`), on a line of its own.
        .child(when(
            move || !loaded(),
            || {
                view().mb(px(4.0)).child(
                    icon()
                        .name(IconName::Upload)
                        .size(20.0)
                        .tint(move || Tint::from(palette::accent())),
                )
            },
        ))
        .child(file_line(loaded))
        // The formats are said only while there is nothing loaded, 2 under
        // the line (`mt-0.5`).
        .child(when(
            move || !loaded(),
            || {
                view().mt(px(2.0)).child(
                    text("WAV, MP3, FLAC, M4A, OGG, WebM")
                        .text_size(px(10.0))
                        .text_color(move || theme().muted_foreground),
                )
            },
        ))
}

/// The file's line: its name (the words asking for one while there is
/// none), led by its mark and followed by its size once there is.
fn file_line(loaded: impl Fn() -> bool + Copy + 'static) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(when(loaded, move || {
            icon()
                .name(IconName::AudioLines)
                .size(14.0)
                .tint(move || Tint::from(palette::accent()))
        }))
        .child(
            text(move || {
                asr::asr().with(|state| {
                    state.audio.as_ref().map_or_else(
                        || "Drop audio or click to browse".to_owned(),
                        |audio| audio.name.clone(),
                    )
                })
            })
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .number_of_lines(1)
            .text_color(move || theme().foreground),
        )
        // The file's size beside its name, as the web's dropzone shows a
        // loaded file.
        .child(when(loaded, move || {
            text(move || {
                asr::asr().with(|state| {
                    state
                        .audio
                        .as_ref()
                        .map_or_else(String::new, |audio| asr::size_label(audio.bytes.len()))
                })
            })
            .text_size(px(10.0))
            .font_family(crate::ui::parts::MONO)
            .text_color(move || theme().muted_foreground)
        }))
}

/// Starts or stops the microphone.
fn toggle_recording() {
    if asr::asr().with(|state| state.meter.recording) {
        asr::stop_recording();
    } else {
        asr::start_recording();
    }
}

/// The audio card: the dropzone, and the recorder under it, as the web's.
fn audio_card() -> impl IntoElement {
    drop_zone()
}

/// The parameters card, as the web's: the language, then what the mode
/// asks for. In the browser a `<span>` that is not a block stands on a line
/// of the card's own 16-point text, 24 tall, its words 6 under its top: the
/// select and the script follow that line; the style's name is a block of
/// its own, with no line round it.
fn parameters_card() -> impl IntoElement {
    view()
        .flex_col()
        .items_start()
        .w_full()
        .p_3p5()
        .rounded(px(16.0))
        .bg(move || theme().card)
        .border_1()
        .border_color(move || theme().border)
        .child(view().w_full().mt(px(6.0)).child(web::form_label(
            "Language (15 supported)",
            palette::text_body,
        )))
        .child(view().w_full().mt(px(1.5)).child(language_choice()))
        .child(when(
            move || asr::asr().with(|state| state.mode == AsrMode::Transcribe),
            || {
                // The web's `space-y-1.5` after the card's 12.
                view()
                    .w_full()
                    .mt(px(12.0))
                    .flex_col()
                    .items_start()
                    .gap_1p5()
                    .child(web::form_label("Transcript Style", palette::text_body))
                    .child(style_choice())
            },
        ))
        .child(when(
            move || asr::asr().with(|state| state.mode == AsrMode::Align),
            || {
                view()
                    .w_full()
                    .mt(px(12.0))
                    .flex_col()
                    .items_start()
                    // As the web's: the name over the field, and its hint only
                    // as the placeholder the typed text replaces.
                    .child(view().w_full().mt(px(6.0)).child(web::form_label(
                        "Reference Script (Decoder-Free 10ms Alignment)",
                        palette::text_body,
                    )))
                    // A bare `<textarea>` leaves 6 under its line.
                    .child(
                        view().w_full().mt(px(1.5)).mb(px(6.0)).child(
                            area(
                                asr::asr,
                                "Paste the exact spoken transcript to align every word at 10ms \
                                 resolution…",
                                AreaStyle::CREAM_RELAXED,
                                5,
                                |state: &AsrState| state.script.clone(),
                                |state, value| state.script = value,
                            )
                            .label("Reference Script (Decoder-Free 10ms Alignment)"),
                        ),
                    )
            },
        ))
}

/// A field under its name: the web's `<label class="block space-y-1">`,
/// The language heard, among the web Studio's fifteen.
fn language_choice() -> impl IntoElement {
    // The web's: `w-full rounded-lg bg-[#FAF9F5] px-2.5 py-2 text-xs`.
    web::choice_in(
        move || {
            let code = asr::asr().with(|state| state.language.trim().to_owned());
            Some(SharedString::from(
                LANGUAGES
                    .iter()
                    .find(|(value, _)| *value == code)
                    .map_or("Auto-detect", |(_, label)| *label),
            ))
        },
        LANGUAGES
            .iter()
            .map(|(value, label)| (SharedString::from(*value), SharedString::from(*label)))
            .collect(),
        "Auto-detect",
        "Language",
        |picked: &SharedString| {
            let code = picked.to_string();
            asr::asr().update(move |state| state.language = code);
        },
        web::Dress::new(web::Room::Tall, web::Fill::Cream),
    )
}

fn style_choice() -> impl IntoElement {
    view()
        // The web's two-column grid: the chips share the card's width, so
        // `Verbatim` has room for its last letter.
        .w_full()
        .flex_row()
        .gap_1p5()
        .children(TranscriptStyle::ALL.into_iter().map(|style| {
            let on = move || asr::asr().with(|state| state.style) == style;
            button()
                .on_press(move || asr::asr().update(move |state| state.style = style))
                .accessibility_label(style.label())
                .flex_1()
                .px_2p5()
                .py_1p5()
                .rounded(px(8.0))
                .border_1()
                .border_color(move || {
                    if on() {
                        palette::accent()
                    } else {
                        palette::border()
                    }
                })
                .style_when(on, |style| style.bg(palette::accent().opacity(0.12)))
                .child(
                    text(capitalized(style.label()))
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_center()
                        .text_color(move || {
                            if on() {
                                palette::accent_deep()
                            } else {
                                palette::text_muted()
                            }
                        }),
                )
        }))
}

/// The web Studio's drawer of kept transcriptions: over the page's right
/// edge, the page's whole height and 320 wide, with its name, a way to read
/// the list again and a way to shut it. A press on an entry loads it back,
/// and the bin beside it drops it; empty, it says so.
fn history_drawer() -> impl IntoElement {
    let count = move || {
        format!(
            "ASR History ({})",
            asr::asr().with(|state| state.history.len())
        )
    };
    view()
        .absolute()
        .top(px(0.0))
        .bottom(px(0.0))
        .right(px(0.0))
        .w(px(320.0))
        .flex_col()
        .bg(palette::drawer())
        .border_l_1()
        .border_l_color(palette::border())
        .shadow_2xl()
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .px_4()
                .py_3()
                .border_b_1()
                .border_b_color(palette::border_page())
                .child(
                    text(count)
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette::text()),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .child(ghost_icon_button(
                            IconName::Refresh,
                            "Refresh the history",
                            asr::refresh_history,
                        ))
                        .child(ghost_icon_button(
                            IconName::XClose,
                            "Close the history",
                            asr::toggle_history,
                        )),
                ),
        )
        .child(history_list())
}

/// The drawer's list: each kept transcription as the web Studio's card, in
/// a column that scrolls; empty, the web's word that nothing is kept.
fn history_list() -> impl IntoElement {
    scroll().flex_1().min_h_0().child(
        view()
            .flex_col()
            .gap_2()
            .w_full()
            .p_3()
            .child(when(
                move || asr::asr().with(|state| state.history.is_empty()),
                || {
                    text("No saved transcriptions yet.")
                        .text_xs()
                        .text_center()
                        .py_8()
                        .text_color(palette::text_subtle())
                },
            ))
            .child(each(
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
            )),
    )
}

/// One entry of the history as the web Studio's drawer shows it: what kind
/// it is, its title, the start of what was said, what it cost and when; a
/// press loads it, and the bin beside it drops it.
fn history_row(id: ReadSignal<String>) -> impl IntoElement {
    view()
        .flex_row()
        .items_start()
        .gap_1()
        .p_2p5()
        .rounded(px(12.0))
        .border_1()
        .border_color(palette::border())
        .bg(palette::inner())
        .child(history_entry_button(&id.get_untracked()))
        .child(ghost_row_button(
            IconName::Trash,
            "Delete entry",
            move || {
                asr::delete_history_item(&id.get_untracked());
            },
        ))
}

/// What a history entry says of itself, as the web Studio reads it: its
/// kind (else `asr`), the start of what was said (else its title), and the
/// realtime factor it cost, when it noted one.
#[derive(Debug, Clone, Default, PartialEq)]
struct HistoryFacts {
    /// The title.
    title: String,
    /// `dual`, `transcribe`, `align`, else `ASR`.
    kind: String,
    /// The start of what was said.
    preview: String,
    /// The realtime factor, when noted.
    realtime_factor: Option<f64>,
    /// When it was made, in Unix seconds.
    created_at_unix_s: u64,
}

impl HistoryFacts {
    /// Read off the entry with this `id`, as far as the history has it.
    fn of(id: &str) -> Self {
        let Some(entry) =
            asr::asr().with(|state| state.history.iter().find(|entry| entry.id == id).cloned())
        else {
            return Self::default();
        };
        let noted = |name: &str| {
            entry
                .metadata
                .get(name)
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
        };
        Self {
            kind: noted("kind")
                .unwrap_or_else(|| "asr".to_owned())
                .to_uppercase(),
            preview: noted("preview").unwrap_or_else(|| entry.title.clone()),
            realtime_factor: entry
                .metadata
                .get("realtimeFactor")
                .and_then(serde_json::Value::as_f64),
            created_at_unix_s: entry.created_at_unix_s,
            title: entry.title,
        }
    }
}

/// The entry's own button, saying what the entry says of itself (read once:
/// an entry does not change while it is listed); pressed, the entry is
/// loaded back.
fn history_entry_button(id: &str) -> impl IntoElement {
    let HistoryFacts {
        title,
        kind,
        preview,
        realtime_factor,
        created_at_unix_s,
    } = HistoryFacts::of(id);
    let accessibility = SharedString::from(title.clone());
    let kind = SharedString::from(kind);
    let title = SharedString::from(title);
    let preview = SharedString::from(preview);
    let cost = realtime_factor.map(|rtf| SharedString::from(format!("{rtf:.1}× RT")));
    let ago = SharedString::from(time_ago(created_at_unix_s));
    let id = id.to_owned();
    button()
        .on_press(move || asr::load_history_item(&id))
        .accessibility_label(accessibility)
        .flex_col()
        .items_start()
        .gap_1()
        .flex_1()
        .min_w_0()
        .rounded(move || theme().radius)
        .active(|s| s.bg(palette::track()))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_1p5()
                .w_full()
                .child(
                    view()
                        .rounded(px(4.0))
                        .bg(palette::accent().opacity(0.15))
                        .px_1p5()
                        .py_0p5()
                        .child(text_mono(kind, 10.0, palette::accent_deep)),
                )
                .child(
                    text(title)
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .number_of_lines(1)
                        .min_w_0()
                        .text_color(palette::text()),
                ),
        )
        .child(
            text(preview)
                .text_size(px(11.0))
                .number_of_lines(2)
                .text_color(palette::text_body()),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .children(cost.map(|cost| text_mono(cost, 10.0, palette::text_muted)))
                .child(text_mono(ago, 10.0, palette::text_muted)),
        )
}

// --- The results -------------------------------------------------------------

fn player_card() -> impl IntoElement {
    let has_audio = move || asr::asr().with(|state| state.audio.is_some());
    let peaks = move || asr::asr().with(|state| state.waveform.clone());
    let (spans, audio_seconds) = filler_overlays();
    view()
        .flex_col()
        .w_full()
        // The web's player: `p-3.5`, and its row of controls 4 under the
        // wave (`pt-1`, nothing between).
        .gap(px(4.0))
        .p_3p5()
        .rounded(px(12.0))
        .bg(palette::card())
        .border_1()
        .border_color(palette::border())
        .child(waveform_highlighted(
            88.0,
            peaks,
            move || crate::ui::playback::fraction_of(asr::PLAYER_ID),
            // The web's waveform: a press moves the playhead, and plays on
            // only if the audio played.
            asr::seek,
            spans,
            audio_seconds,
        ))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(play_button(has_audio))
                .child(web::icon_ghost(
                    IconName::RotateCcw,
                    "Restart",
                    move || asr::play_from(0.0),
                    move || !has_audio(),
                ))
                .child(text_mono(
                    move || {
                        SharedString::from(crate::ui::playback::timecode_known(
                            asr::PLAYER_ID,
                            asr::audio_length_ms(),
                        ))
                    },
                    12.0,
                    palette::text_muted,
                ))
                .child(filler_badge()),
        )
}

/// The player's button: Play, Pause while it plays, and Resume once a
/// pause left it somewhere; inert without audio.
fn play_button(has_audio: impl Fn() -> bool + 'static) -> impl IntoElement {
    let playing = move || crate::ui::playback::is_playing(asr::PLAYER_ID);
    let has_position = move || {
        crate::audio::playback::is_current(asr::PLAYER_ID)
            && crate::ui::playback::position_of(asr::PLAYER_ID) > 0.0
    };
    let word = move || {
        if playing() {
            "Pause"
        } else if has_position() {
            "Resume"
        } else {
            "Play"
        }
    };
    button()
        .on_press(asr::toggle_play)
        .disabled(move || !has_audio())
        .accessibility_label(move || SharedString::from(word()))
        .h(px(32.0))
        .flex_row()
        .items_center()
        .gap_1p5()
        .rounded(px(8.0))
        .px_3()
        .bg(palette::accent())
        .active(|s| s.bg(palette::accent_deep()))
        .disabled_style(|s| s.opacity(0.4))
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
                .tint(move || Tint::from(palette::on_accent())),
        )
        .child(
            text(move || SharedString::from(word()))
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(palette::on_accent),
        )
}

/// What the player draws over the bars for the dual read: the filler
/// spans' seconds, and how long the audio is.
fn filler_overlays() -> (
    impl Fn() -> Vec<(f64, f64)> + 'static,
    impl Fn() -> Option<f64> + 'static,
) {
    let spans = move || {
        asr::asr().with(|state| {
            state.dual_shown().map_or_else(Vec::new, |dual| {
                dual.fillers
                    .iter()
                    .filter_map(|filler| filler.start.zip(filler.end))
                    .collect()
            })
        })
    };
    let seconds = move || {
        asr::asr().with(|state| {
            state
                .dual_shown()
                .and_then(|dual| dual.metrics)
                .and_then(|metrics| metrics.audio_duration_s)
        })
    };
    (spans, seconds)
}

/// The web's pill under the player: how many filler spans the dual read
/// found, and how much they add up to.
fn filler_badge() -> impl IntoElement {
    let spans = move || {
        asr::asr().with(|state| {
            state.dual_shown().map_or_else(Vec::new, |dual| {
                dual.fillers
                    .iter()
                    .filter_map(|filler| filler.start.zip(filler.end))
                    .collect::<Vec<(f64, f64)>>()
            })
        })
    };
    let red = AdaptiveColor::rgb(0x00DC_2626, 0x00F8_7171);
    when(
        move || !spans().is_empty(),
        move || {
            let spans = spans();
            let count = spans.len();
            let trimmable: f64 = spans
                .iter()
                .map(|(start, end)| (end - start).max(0.0))
                .sum();
            view()
                .flex_row()
                .items_center()
                .gap_1p5()
                .rounded_full()
                .px_2p5()
                .py_0p5()
                .bg(move || red.opacity(0.12))
                .child(
                    icon()
                        .name(IconName::Scissors)
                        .size(12.0)
                        .tint(move || Tint::from(red)),
                )
                .child(text_mono(
                    move || {
                        SharedString::from(format!(
                            "{count} filler spans · {trimmable:.2}s trimmable"
                        ))
                    },
                    11.0,
                    move || red,
                ))
        },
    )
}

/// What the results show of the page's state, and only that: the mode, and
/// each mode's result. Equal from one change of the page's state to the
/// next (a meter's tick while recording, a word clicked), the results are
/// not made again; and the picked file's bytes are never copied for them.
#[derive(Debug, Clone, PartialEq)]
struct ShownResults {
    /// The mode, which says which result shows.
    mode: AsrMode,
    /// The dual read, when one was had.
    dual: Option<DualTranscript>,
    /// The one-way read, when one was had.
    transcript: Option<Transcript>,
    /// The placed script, when one was had.
    align: Option<AlignResult>,
}

impl ShownResults {
    /// The page's state as the results read it.
    fn of(state: &AsrState) -> Self {
        Self {
            mode: state.mode,
            dual: state.dual_result.clone(),
            transcript: state.transcript.clone(),
            align: state.align_result.clone(),
        }
    }

    /// Whether the mode has a result to show.
    fn has_result(&self) -> bool {
        self.each(|_| (), |_| (), |_| ()).is_some()
    }

    /// What the mode's result cost.
    fn metrics(&self) -> TranscriptMetrics {
        self.each(
            |dual| dual.metrics,
            |transcript| transcript.metrics,
            |align| align.metrics,
        )
        .flatten()
        .unwrap_or_default()
    }

    /// How many words the mode's result has.
    fn words_len(&self) -> usize {
        self.each(
            |dual| dual.words.len(),
            |transcript| transcript.words.len(),
            |align| align.words.len(),
        )
        .unwrap_or(0)
    }

    /// What the mode's result says under `read`; `None` without one. The
    /// mode chooses which result shows, as the web Studio's does: a dual
    /// read had before stays had, but is not shown once the mode is
    /// Transcribe.
    fn each<T>(
        &self,
        dual: impl FnOnce(&DualTranscript) -> T,
        transcript: impl FnOnce(&Transcript) -> T,
        align: impl FnOnce(&AlignResult) -> T,
    ) -> Option<T> {
        match self.mode {
            AsrMode::Dual => self.dual.as_ref().map(dual),
            AsrMode::Transcribe => self.transcript.as_ref().map(transcript),
            AsrMode::Align => self.align.as_ref().map(align),
        }
    }
}

/// The workspace: the result the mode shows under its export bar, or, until
/// there is one, what the page is for.
fn results() -> impl IntoElement {
    let shown = computed(move || asr::asr().with(ShownResults::of));
    scroll().flex_1().child(dynamic(move || {
        let results = shown.get();
        let export = export_bar(
            results.metrics(),
            results.words_len() > 0,
            results.has_result(),
        );
        let (has_result, shown): (bool, AnyElement) = match results.mode {
            AsrMode::Dual => match results.dual {
                Some(dual) => (true, dual_result(&dual).into_element()),
                None => (false, view().into_element()),
            },
            AsrMode::Transcribe => match results.transcript {
                Some(transcript) => (true, single_result(&transcript).into_element()),
                None => (false, view().into_element()),
            },
            AsrMode::Align => match results.align {
                Some(align) => (true, align_result(&align).into_element()),
                None => (false, view().into_element()),
            },
        };
        if !has_result {
            return no_result().into_element();
        }
        view()
            .w_full()
            .flex_col()
            .gap_4()
            .child(export)
            .child(shown)
            .into_element()
    }))
}

/// The web's empty workspace: what the page is for, until there is a result.
fn no_result() -> impl IntoElement {
    view()
        .w_full()
        .flex_col()
        .items_center()
        .justify_center()
        .py(px(64.0))
        .rounded(px(16.0))
        .border_1()
        .border_dashed()
        .border_color(palette::border_soft())
        .bg(palette::card().opacity(0.5))
        // The web's: the mark with `mb-3`, the name, then its words at
        // `mt-1`.
        .child(
            view().mb(px(12.0)).child(
                icon()
                    .name(IconName::Mic)
                    .size(40.0)
                    .tint(move || Tint::from(palette::accent().opacity(0.6))),
            ),
        )
        .child(
            text("Ready to Transcribe & Align")
                .text_size(px(20.0))
                .line_height(px(28.0))
                .font_family(crate::ui::parts::SERIF)
                .text_color(move || theme().foreground),
        )
        .child(
            text(
                "Drop an audio file or record directly from your microphone on the left. Click \
                 any word or filler span in the result to jump straight to that timestamp on the \
                 waveform.",
            )
            .mt(px(4.0))
            .text_xs()
            .text_center()
            // `max-w-md`.
            .max_w(px(448.0))
            .text_color(move || theme().muted_foreground),
        )
}

/// The web's telemetry and export bar: what the read cost, and the ways
/// out — Copy, TXT, SRT, VTT (the last two only with words) and JSON.
fn export_bar(metrics: TranscriptMetrics, has_words: bool, has_result: bool) -> impl IntoElement {
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_2()
        .w_full()
        .px_4()
        .py_2p5()
        .rounded(px(12.0))
        .border_1()
        .border_color(palette::border())
        .bg(palette::card())
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .children(
                    metrics
                        .telemetry()
                        .into_iter()
                        .enumerate()
                        .map(|(index, part)| {
                            if index == 0 && metrics.realtime_factor.is_some() {
                                view()
                                    .px_2()
                                    .py_0p5()
                                    .rounded(px(6.0))
                                    .bg(palette::accent().opacity(0.15))
                                    .child(
                                        text(part)
                                            .text_size(px(11.0))
                                            .font_family(crate::ui::parts::MONO)
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(palette::accent_deep()),
                                    )
                                    .into_element()
                            } else {
                                text_mono(
                                    move || SharedString::from(part.clone()),
                                    11.0,
                                    palette::text_body,
                                )
                                .into_element()
                            }
                        }),
                ),
        )
        .child(export_buttons(has_words, has_result))
}

/// The result's ways out, as the web Studio's row of compact buttons: the
/// copy, saying `Copied` with a tick for a moment once it copied, then the
/// transcript and its three forms.
fn export_buttons(has_words: bool, has_result: bool) -> impl IntoElement {
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_1p5()
        .child(web::shaped_button_as(
            web::Shape::Compact,
            web::Look::Plain,
            move || {
                SharedString::from(if asr::asr().with(|state| state.copied) {
                    "Copied"
                } else {
                    "Copy"
                })
            },
            "Copy",
            move || {
                Some(if asr::asr().with(|state| state.copied) {
                    IconName::Check
                } else {
                    IconName::Copy
                })
            },
            || false,
            move || !has_result,
            asr::copy_result,
        ))
        .child(web::compact_button(
            web::Look::Plain,
            "TXT",
            Some(IconName::Download),
            move || !has_result,
            asr::save_transcript,
        ))
        .child(web::compact_button(
            web::Look::Plain,
            "SRT",
            Some(IconName::Download),
            move || !has_words,
            || asr::save_subtitles(false),
        ))
        .child(web::compact_button(
            web::Look::Plain,
            "VTT",
            Some(IconName::Download),
            move || !has_words,
            || asr::save_subtitles(true),
        ))
        .child(web::compact_button(
            web::Look::Plain,
            "JSON",
            Some(IconName::Download),
            move || !has_result,
            asr::save_json,
        ))
}

/// The web's result of a one-way read: what was said, and its words with
/// their times, each a press to play from where it was said.
fn single_result(transcript: &Transcript) -> impl IntoElement {
    let words_list = transcript.words.clone();
    view()
        .flex_col()
        .gap_4()
        .w_full()
        .child(card("Transcript", selectable(&transcript.text)))
        .child(when(!words_list.is_empty(), move || {
            words_card(words_list.clone())
        }))
}

fn dual_result(dual: &DualTranscript) -> impl IntoElement {
    let fillers: Vec<crate::api::speech::FillerSpan> = dual.fillers.clone();
    let diff = dual.diff.clone();
    let diff_words = dual.words.clone();
    let clean = dual.clean.clone();
    view()
        .flex_col()
        .gap_4()
        .w_full()
        .child(card("", interactive_diff(&diff, &diff_words)))
        .child(
            view()
                .flex_row()
                .items_start()
                .gap_4()
                .child(
                    view()
                        .flex_1()
                        .min_w_0()
                        .child(card("Clean Transcript", selectable(&clean))),
                )
                .child(
                    view()
                        .flex_1()
                        .min_w_0()
                        .child(card("", filler_spans(&fillers))),
                ),
        )
}

/// The web Studio's `Detected CutDesk Filler Spans`: its title and count,
/// then the filler words the clean read leaves out, each with where it was
/// said — pressed, the audio plays from there — or the word that none was
/// found.
fn filler_spans(fillers: &[crate::api::speech::FillerSpan]) -> impl IntoElement {
    let count = fillers.len();
    view()
        .flex_col()
        .gap_2()
        .w_full()
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .child(
                    text("Detected CutDesk Filler Spans")
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette::text()),
                )
                .child(text_mono(
                    move || SharedString::from(format!("{count} spans")),
                    10.0,
                    palette::text_subtle,
                )),
        )
        .child(if fillers.is_empty() {
            text("No removable filler spans detected — recording is already clean.")
                .text_xs()
                .text_color(palette::text_subtle())
                .into_element()
        } else {
            view()
                .flex_row()
                .flex_wrap()
                .gap_1p5()
                .children(fillers.iter().map(|filler| {
                    let (text_word, start, end) = (
                        filler.text.clone(),
                        filler.start.unwrap_or(0.0),
                        filler.end.unwrap_or(0.0),
                    );
                    let label_word = text_word.clone();
                    button()
                        .on_press(move || asr::play_from(start))
                        .accessibility_label(move || {
                            SharedString::from(format!("Play from {label_word}"))
                        })
                        .flex_row()
                        .items_center()
                        .gap_1p5()
                        .px_2p5()
                        .py_1()
                        .rounded(px(8.0))
                        .border_1()
                        .border_color(move || palette::danger().opacity(0.3))
                        .bg(move || palette::danger().opacity(0.1))
                        .child(
                            text(text_word)
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(palette::text()),
                        )
                        .child(text_mono(
                            move || SharedString::from(format!("{start:.2}s–{end:.2}s")),
                            10.0,
                            move || palette::danger().opacity(0.85),
                        ))
                }))
                .into_element()
        })
}

/// A word of the said-vs-written diff: whether the clean read removed it
/// or wrote it, and when it was said.
#[derive(Debug, Clone)]
struct DiffWord {
    /// A filler the clean read left out.
    removed: bool,
    /// A word only the clean read has.
    inserted: bool,
    /// The word.
    text: String,
    /// When it was said, when the timestamps place it.
    time: Option<(f64, f64)>,
}

/// The web Studio's "Verbatim vs Clean Interactive Diff": each word in its
/// kind's colour — the removed fillers struck through in red, the
/// normalized words green — pressed to play from where it was said, the
/// word playing in the brand's colour. Without a diff, the words themselves.
fn interactive_diff(diff: &[DiffSegment], words: &[WordTimestamp]) -> impl IntoElement {
    let removed_ink = AdaptiveColor::rgb(0x00B9_1C1C, 0x00F8_7171);
    let removed_bg = AdaptiveColor::rgb(0x00EF_4444, 0x00EF_4444).opacity(0.15);
    let inserted_ink = AdaptiveColor::rgb(0x0004_7857, 0x006E_E7B7);
    let inserted_bg = AdaptiveColor::rgb(0x0010_B981, 0x0010_B981).opacity(0.15);
    let segments: Vec<DiffWord> = diff_words(diff, words);
    view()
        .flex_col()
        .gap_2p5()
        .w_full()
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .w_full()
                .child(
                    text("Verbatim vs Clean Interactive Diff (click any word to seek)")
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette::text()),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(legend_chip("Removed filler", removed_ink, removed_bg, true))
                        .child(legend_chip("Normalized", inserted_ink, inserted_bg, false)),
                ),
        )
        .child(
            view().flex_row().flex_wrap().gap_1().children(
                segments
                    .into_iter()
                    .enumerate()
                    .map(|(index, word)| diff_word_chip(index, word)),
            ),
        )
}

/// The diff's words: the server's diff, or the words themselves when it
/// gave none, as the web's.
fn diff_words(diff: &[DiffSegment], words: &[WordTimestamp]) -> Vec<DiffWord> {
    if diff.is_empty() {
        return words
            .iter()
            .map(|word| DiffWord {
                removed: false,
                inserted: false,
                text: word.text.clone(),
                time: Some((word.start, word.end)),
            })
            .collect();
    }
    diff.iter()
        .map(|segment| {
            let kind = segment.kind.to_ascii_lowercase();
            DiffWord {
                removed: matches!(kind.as_str(), "removed" | "delete"),
                inserted: matches!(kind.as_str(), "inserted" | "insert"),
                text: segment.text.clone(),
                time: segment.start.zip(segment.end),
            }
        })
        .collect()
}

/// One word of the diff: a green tag when only the clean read has it, else
/// a button that plays from where it was said, struck through in red when
/// it was removed, tinted while it plays.
fn diff_word_chip(index: usize, word: DiffWord) -> impl IntoElement {
    let removed_ink = AdaptiveColor::rgb(0x00B9_1C1C, 0x00F8_7171);
    let removed_bg = AdaptiveColor::rgb(0x00EF_4444, 0x00EF_4444).opacity(0.15);
    let removed_active = AdaptiveColor::rgb(0x00DC_2626, 0x00DC_2626);
    let inserted_ink = AdaptiveColor::rgb(0x0004_7857, 0x006E_E7B7);
    let inserted_bg = AdaptiveColor::rgb(0x0010_B981, 0x0010_B981).opacity(0.15);
    let key = format!("{index}");
    let DiffWord {
        removed,
        inserted,
        text: word,
        time,
    } = word;
    if inserted {
        return view()
            .key(key)
            .rounded(px(6.0))
            .px_1p5()
            .py_0p5()
            .bg(move || inserted_bg)
            .child(text(word).text_sm().text_color(move || inserted_ink))
            .into_element();
    }
    let start = time.map(|(start, _)| start);
    let active = move || {
        time.is_some_and(|(start, end)| {
            let now = crate::ui::playback::position_of(asr::PLAYER_ID);
            now >= start && now <= end
        })
    };
    let label = word.clone();
    let ink = if removed {
        removed_ink
    } else {
        palette::text()
    };
    let tinted = active;
    button()
        .key(key)
        .on_press(move || {
            if let Some(start) = start {
                asr::play_from(start);
            }
        })
        .accessibility_label(move || SharedString::from(format!("Play from {label}")))
        .rounded(px(6.0))
        .px(if removed { px(1.5) } else { px(1.0) })
        .py_0p5()
        .when(removed, |button| button.bg(move || removed_bg))
        .style_when(active, move |style| {
            style.bg(if removed {
                removed_active
            } else {
                palette::accent()
            })
        })
        .child(
            text(word)
                .text_sm()
                .when(removed, Styled::line_through)
                .text_color(move || if tinted() { palette::on_accent() } else { ink }),
        )
        .into_element()
}

/// A legend chip: the words in their colour over their tint, struck through
/// when `struck`.
fn legend_chip(
    words: &'static str,
    ink: AdaptiveColor,
    bg: AdaptiveColor,
    struck: bool,
) -> impl IntoElement {
    view()
        .rounded(px(4.0))
        .px_1p5()
        .py_0p5()
        .bg(move || bg)
        .child(
            text(words)
                .text_size(px(10.0))
                .when(struck, Styled::line_through)
                .text_color(move || ink),
        )
}

fn align_result(align: &AlignResult) -> impl IntoElement {
    let words_list = align.words.clone();
    view()
        .flex_col()
        .gap_4()
        .w_full()
        .child(card("Aligned Script", selectable(&align.text)))
        .child(when(!words_list.is_empty(), move || {
            words_card(words_list.clone())
        }))
}

/// A card of the page: `title` over `body` (no title when it is empty).
fn card(title: &'static str, body: impl IntoElement) -> impl IntoElement {
    view()
        .flex_col()
        .gap_2()
        .p_4()
        .w_full()
        .rounded(px(16.0))
        .bg(move || theme().card)
        .border_1()
        .border_color(move || theme().border)
        .items_start()
        .child(when(
            move || !title.is_empty(),
            move || {
                text(title)
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(move || theme().foreground)
            },
        ))
        .child(body)
}

/// The server's history drawer's card: `title` over `body`, with `actions`
/// at the title's right.
fn titled_card_as(
    title: impl Fn() -> String + 'static,
    actions: Option<AnyElement>,
    body: impl IntoElement,
) -> impl IntoElement {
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
                    text(move || SharedString::from(title()))
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                )
                .children(actions),
        )
        .child(body)
}

/// The words as they were said (their marks are only characters), as they
/// can be selected and copied; `(empty)` when nothing was, as the web's.
fn selectable(text_value: &str) -> impl IntoElement {
    let text_value = if text_value.is_empty() {
        "(empty)".to_owned()
    } else {
        text_value.to_owned()
    };
    web::plain(move || text_value.clone())
        .text_size(px(14.0))
        .line_height(px(28.0))
        .font_family(crate::ui::parts::SERIF)
        .text_color(move || theme().foreground)
        .w_full()
}

/// The web's `Word Timestamps (N words — click to jump)`: its card.
fn words_card(words: Vec<WordTimestamp>) -> impl IntoElement {
    let count = words.len();
    titled_card_as(
        move || format!("Word Timestamps ({count} words — click to jump)"),
        None,
        words_chips(words),
    )
}

/// The words with their times, as the web Studio's chips: each a press that
/// plays the audio from the word, the one playing in the brand's colour.
fn words_chips(words: Vec<WordTimestamp>) -> impl IntoElement {
    let rows: Vec<(usize, String, String, f64, f64)> = words
        .into_iter()
        .enumerate()
        .map(|(index, word)| {
            (
                index,
                word.text.clone(),
                format!("{:.2}s", word.start),
                word.start,
                word.end,
            )
        })
        .collect();
    scroll()
        .max_h(px(320.0))
        .child(view().flex_row().flex_wrap().gap_1p5().child(each(
            move || rows.clone(),
            |row| row.0,
            |row, _| {
                let current = move || {
                    let now = crate::ui::playback::position_of(asr::PLAYER_ID);
                    let (start, end) = row.with(|(_, _, _, start, end)| (*start, *end));
                    now >= start && now <= end
                };
                let word = move || row.with(|(_, word, _, _, _)| word.clone());
                button()
                    .on_press(move || asr::play_from(row.with(|(_, _, _, start, _)| *start)))
                    .accessibility_label(move || {
                        SharedString::from(format!("Play from {}", word()))
                    })
                    .flex_row()
                    .items_baseline()
                    .gap_1()
                    .px_2()
                    .py_1()
                    .rounded(px(8.0))
                    .border_1()
                    .border_color(palette::border)
                    .bg(palette::card)
                    .style_when(current, |style| {
                        style.bg(palette::accent()).border_color(palette::accent())
                    })
                    .child(text(word).text_xs().text_color(move || {
                        if current() {
                            palette::on_accent()
                        } else {
                            palette::text()
                        }
                    }))
                    .child(
                        text(move || row.with(|(_, _, time, _, _)| time.clone()))
                            .text_size(px(9.0))
                            .font_family(crate::ui::parts::MONO)
                            .text_color(move || {
                                if current() {
                                    palette::on_accent().opacity(0.85)
                                } else {
                                    palette::text_muted()
                                }
                            }),
                    )
            },
        )))
}
