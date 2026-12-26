//! The Music page as the web Studio lays it out: a band with the title and
//! Studio or Library; the studio with its tan column of presets, the words,
//! the length and the advanced settings on the left, and on the right the
//! four stages of the song being made, the song itself as a waveform to play,
//! and the songs made before; the library of songs kept.

use std::rc::Rc;

use nsh_base::{SliderValue, button, slider};
use nsh_core::{keymap::When, prelude::*};

use crate::{
    api::{
        dto::{JobState, format_bytes},
        media::{MusicMode, SavedSong, music_audio_path, music_audio_url},
    },
    audio::playback::Clip,
    store::music::{self, MusicState, RecentSong},
    ui::{
        area::{AreaStyle, area},
        controls::{CheckLabel, check_row_as},
        icons::{IconName, Tint, icon},
        palette,
        parts::{MONO, SERIF, time_ago, waveform},
        playback::{audio_controls_known, fraction_of, is_playing, restart, seek_to, timecode_of},
        web::{
            self, Dot, Segment, big_accent_button, card, card_title, chip, copy_button,
            field_label, figure, icon_ghost, icon_square, inner_box, mono_badge, mono_chip,
            small_choice, small_field, text_mono,
        },
    },
};

/// The page.
pub fn music_page() -> impl IntoElement {
    music::load();
    // The tab lives in the store, where a Remix from the Library can set it.
    let in_library = move || music::music().with(|state| state.in_library);
    // Space plays or pauses the song, as the web's player does, while no
    // text box has the keyboard; the Library has no player to play.
    on_key_with(
        "space",
        KeyOptions {
            when: When::NotEditing,
            ..Default::default()
        },
        move |_| {
            if !in_library() {
                music::toggle_latest();
            }
        },
    );
    view()
        .flex_1()
        .flex_col()
        .min_h_0()
        .bg(palette::page())
        .child(header())
        .child(when(
            move || !in_library(),
            || {
                view()
                    .flex_1()
                    .min_h_0()
                    .flex_row()
                    .child(composer())
                    .child(stage())
            },
        ))
        .child(when(in_library, library))
}

/// The band over both views: the title, and Studio or Library.
fn header() -> impl IntoElement {
    let in_library = move || music::music().with(|state| state.in_library);
    let count = move || music::library().with(Vec::len).to_string();
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .h(px(48.0))
        .flex_shrink_0()
        .px_5()
        .border_b_1()
        .border_b_color(palette::border_page())
        .bg(palette::card().opacity(0.8))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_3()
                .child(web::head_icon(IconName::Music, 32.0, 16.0, 0.15))
                .child(
                    view()
                        .flex_col()
                        .child(web::heading(
                            // The web's: `text-base leading-tight`.
                            text("ACE-Music Studio")
                                .text_size(px(16.0))
                                .line_height(px(20.0))
                                .font_family(SERIF)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(palette::text()),
                        ))
                        .child(
                            text(
                                "ACE-Music-V1-Flash · -16 LUFS · 24-bit · 48 kHz Stereo Mastering",
                            )
                            .text_size(px(11.0))
                            .text_color(palette::text_muted()),
                        ),
                ),
        )
        // The web's segments touch in their track.
        .child(web::segmented_as(
            web::SegmentSize::Flush,
            vec![
                Segment::new("Studio", false).icon(IconName::Disc),
                Segment::new("Library", true)
                    .icon(IconName::Library)
                    .suffix(count),
            ],
            in_library,
            music::show_library,
        ))
}

// --- The studio: the left column ---------------------------------------------

/// The left column: the presets, the words, the advanced settings, the one
/// action.
fn composer() -> impl IntoElement {
    // The web's first track is `minmax(400px, 470px)`: 470 wherever the two
    // columns stand side by side.
    view()
        .w(px(470.0))
        .flex_shrink_0()
        .min_h_0()
        .bg(palette::aside())
        .child(
            scroll().flex_1().child(
                view()
                    .flex_col()
                    .gap_4()
                    .p_4()
                    .border_r_1()
                    .border_r_color(palette::border_page())
                    .child(inspiration())
                    .child(describe())
                    .child(advanced())
                    .child(when(
                        move || music::music().with(|state| state.error.is_some()),
                        || {
                            view()
                                .rounded(px(12.0))
                                .border_1()
                                .border_color(palette::danger().opacity(0.3))
                                .bg(palette::danger().opacity(0.1))
                                .px_3()
                                .py_2()
                                .child(
                                    text(move || {
                                        music::music()
                                            .with(|state| state.error.clone().unwrap_or_default())
                                    })
                                    .text_xs()
                                    .text_color(palette::danger()),
                                )
                        },
                    ))
                    .child(big_accent_button(
                        move || {
                            SharedString::from(if music::music().with(MusicState::busy) {
                                "Composing…"
                            } else {
                                "Compose Music (⌘+Enter)"
                            })
                        },
                        "Compose Music",
                        || IconName::Sparkles,
                        move || music::music().with(MusicState::busy),
                        || {
                            let _ = music::generate();
                        },
                        move || !music::music().with(MusicState::can_compose),
                    )),
            ),
        )
}

/// 1. Style Inspiration: the category chips and the presets as small cards.
fn inspiration() -> impl IntoElement {
    view()
        .flex_col()
        .gap_2()
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    text(move || {
                        format!("1. Style Inspiration ({})", music::presets().with(Vec::len))
                    })
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette::text()),
                )
                .child(when(
                    move || music::music().with(|state| state.preset.is_some()),
                    || {
                        button()
                            .on_press(music::clear_preset)
                            .accessibility_label("Clear preset")
                            .child(
                                text("Clear preset")
                                    .text_size(px(11.0))
                                    .text_color(palette::accent()),
                            )
                    },
                )),
        )
        .child(view().flex_row().flex_wrap().gap_1().children(
            music::CATEGORY_CHIPS.into_iter().map(|(id, label)| {
                chip(
                    label,
                    move || {
                        let chosen = music::music().with(|state| state.category.clone());
                        chosen.as_deref() == Some(id) || (id == "all" && chosen.is_none())
                    },
                    move || music::set_category((id != "all").then_some(id)),
                )
            }),
        ))
        .child(
            scroll()
                .max_h(px(192.0))
                .child(view().flex_row().flex_wrap().gap_1p5().child(each(
                    || {
                        music::visible_presets(
                            &music::presets().get(),
                            music::music()
                                .with(|state| state.category.clone())
                                .as_deref(),
                        )
                        .into_iter()
                        .map(|preset| preset.id)
                        .collect::<Vec<_>>()
                    },
                    Clone::clone,
                    |id, _| preset_card(id),
                ))),
        )
}

/// A preset: its name, its length and whether it sings.
fn preset_card(id: ReadSignal<String>) -> impl IntoElement {
    let preset = move || {
        music::presets()
            .with(|presets| presets.iter().find(|preset| preset.id == id.get()).cloned())
    };
    let on =
        move || music::music().with(|state| state.preset.as_deref() == Some(id.get().as_str()));
    view().w(px(200.0)).child(
        button()
            .on_press(move || music::pick_preset(id.get_untracked().as_str()))
            .accessibility_label(move || {
                SharedString::from(preset().map_or_else(String::new, |preset| preset.label))
            })
            .w_full()
            .flex_col()
            .items_start()
            .rounded(px(12.0))
            .border_1()
            .border_color(move || {
                if on() {
                    palette::accent()
                } else {
                    palette::border()
                }
            })
            .style_when(on, |s| s.bg(palette::accent().opacity(0.12)))
            .style_when(move || !on(), |s| s.bg(palette::card()))
            .p_2()
            .child(
                text(move || {
                    SharedString::from(preset().map_or_else(String::new, |preset| preset.label))
                })
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .number_of_lines(1)
                .text_color(palette::text()),
            )
            .child(
                text(move || {
                    preset().map_or_else(String::new, |preset| {
                        format!(
                            "{}s · {}",
                            preset.default_duration_secs,
                            if preset.instrumental {
                                "Instrumental"
                            } else {
                                "Vocal"
                            }
                        )
                    })
                })
                .text_size(px(10.0))
                .font_family(MONO)
                .text_color(palette::text_subtle()),
            ),
    )
}

/// 2. Describe Music: the words, whether it sings, how long it runs.
fn describe() -> impl IntoElement {
    view()
        .flex_col()
        .gap_2p5()
        .rounded(px(16.0))
        .border_1()
        .border_color(palette::border())
        .bg(palette::card())
        .p_3p5()
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    text("2. Describe Music")
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette::text()),
                )
                .child(byte_count()),
        )
        // A bare `<textarea>` stands on a line of the card's text in the
        // browser, which leaves 6 under it.
        .child(
            crate::ui::web::takes_page_shortcut(area(
                music::music,
                "Genre, instruments, mood, tempo feel, production aesthetic…",
                AreaStyle::CREAM_RELAXED,
                4,
                |state| state.prompt.clone(),
                |state, value| state.prompt = value,
            ))
            .mb(px(6.0)),
        )
        // The web's: two equal columns in a bordered track.
        .child(web::two_way_switch(
            "Instrumental",
            "With Lyrics",
            move || music::music().with(|state| state.with_lyrics),
            music::set_with_lyrics,
        ))
        .child(when(
            move || music::music().with(|state| state.with_lyrics),
            || {
                view()
                    .flex_col()
                    .gap_1p5()
                    .child(view().flex_row().flex_wrap().gap_1().children(
                        music::LYRIC_TAGS.into_iter().map(|tag| {
                            button()
                                .on_press(move || music::append_lyric_tag(tag))
                                .accessibility_label(format!("Add {tag}"))
                                .rounded(px(6.0))
                                .border_1()
                                .border_color(palette::border())
                                .bg(palette::inner())
                                .px_2()
                                .py_0p5()
                                .child(
                                    text(format!("+ {tag}"))
                                        .text_size(px(10.0))
                                        .font_family(MONO)
                                        .text_color(palette::text_body()),
                                )
                        }),
                    ))
                    .child(area(
                        music::music,
                        "[Verse]\nNeon lights along the wet street...",
                        AreaStyle::CREAM_MONO,
                        4,
                        |state| state.lyrics.clone(),
                        |state, value| state.lyrics = value,
                    ))
            },
        ))
        .child(duration_block())
}

/// `{bytes} / 4096 B` of the prompt, red past the limit.
fn byte_count() -> impl IntoElement {
    text_mono(
        move || {
            format!(
                "{} / 4096 B",
                music::music().with(|state| state.prompt.len())
            )
        },
        10.0,
        move || {
            if music::music().with(|state| state.prompt.len()) > 4096 {
                palette::danger()
            } else {
                palette::text_subtle()
            }
        },
    )
}

/// The length: the label, the figure, the slider and the web's chips.
fn duration_block() -> impl IntoElement {
    view()
        .flex_col()
        .gap_1p5()
        .pt_1()
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    text("Duration")
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette::text_body()),
                )
                .child(text_mono(
                    move || {
                        let secs = music::music().with(|state| state.duration_secs);
                        format!("{secs}s ({}m {}s)", secs / 60, secs % 60)
                    },
                    12.0,
                    palette::text,
                )),
        )
        .child(range_slider(
            "Duration",
            move || f64::from(music::music().with(|state| state.duration_secs)),
            f64::from(music::DURATION_RANGE.0),
            f64::from(music::DURATION_RANGE.1),
            f64::from(music::DURATION_STEP),
            |value| {
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                // a slider's 15..=600, whole and positive
                let secs = value.round() as u16;
                music::set_duration(secs);
            },
        ))
        .child(view().flex_row().flex_wrap().gap_1().children(
            music::DURATION_QUICK.into_iter().map(|(secs, label)| {
                mono_chip(
                    label,
                    move || music::music().with(|state| state.duration_secs) == secs,
                    move || music::set_duration(secs),
                )
            }),
        ))
}

/// The web Studio's range: a thin dark track, the brand's round thumb.
fn range_slider(
    label: &'static str,
    value: impl Fn() -> f64 + 'static,
    min: f64,
    max: f64,
    step: f64,
    set: impl Fn(f64) + 'static,
) -> impl IntoElement {
    slider()
        .accessibility_label(label)
        .w_full()
        .h(px(20.0))
        .value(move || Some(SliderValue::Single(value())))
        .min(min)
        .max(max)
        .step(step)
        .track_style(|style| style.w_full().h(px(20.0)).justify_center())
        .indicator_style(|style| {
            style
                .h(px(4.0))
                .rounded(px(2.0))
                .bg(AdaptiveColor::rgb(0x0014_1413, 0x003A_3A38))
        })
        .range_style(|style| {
            style
                .h(px(4.0))
                .rounded(px(2.0))
                .bg(AdaptiveColor::rgb(0x0014_1413, 0x003A_3A38))
        })
        .thumb_style(|style| style.size(px(14.0)).rounded(px(7.0)).bg(palette::accent()))
        .on_change(move |next: &SliderValue| {
            if let SliderValue::Single(next) = next {
                set(*next);
            }
        })
}

/// The advanced settings, shut until opened.
fn advanced() -> impl IntoElement {
    view()
        .flex_col()
        .rounded(px(16.0))
        .border_1()
        .border_color(palette::border())
        .bg(palette::card())
        .p_3()
        .child(
            button()
                .on_press(music::toggle_advanced)
                .accessibility_label("Advanced Settings")
                .w_full()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    text("Advanced Settings")
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette::text_body()),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .child(text_mono(advanced_summary, 10.0, palette::text_subtle))
                        .child(
                            icon()
                                .name(move || {
                                    if music::music().with(|state| state.advanced_open) {
                                        IconName::ChevronUp
                                    } else {
                                        IconName::ChevronDown
                                    }
                                })
                                .size(14.0)
                                .tint(move || Tint::from(palette::text_subtle())),
                        ),
                ),
        )
        .child(when(
            move || music::music().with(|state| state.advanced_open),
            advanced_body,
        ))
}

/// The advanced settings' fields.
fn advanced_body() -> impl IntoElement {
    view()
        .flex_col()
        .gap_3()
        .mt_3()
        .pt_3()
        .border_t_1()
        .border_t_color(palette::border_soft())
        .child(
            view()
                .flex_row()
                .gap_2p5()
                .items_start()
                .child(
                    view()
                        .flex_1()
                        .flex_col()
                        .gap_1()
                        .items_start()
                        .child(field_label("BPM (blank = Auto)"))
                        .child(small_field(
                            music::music,
                            "Auto",
                            true,
                            |state| state.bpm.clone(),
                            |state, value| state.bpm = value,
                        )),
                )
                .child(
                    view()
                        .flex_1()
                        .flex_col()
                        .gap_1()
                        .items_start()
                        .child(field_label("Schedule Mode"))
                        .child(small_choice(
                            move || {
                                Some(SharedString::from(
                                    music::music().with(|state| state.mode).label(),
                                ))
                            },
                            MusicMode::ALL
                                .iter()
                                .map(|mode| {
                                    (
                                        SharedString::from(mode.label()),
                                        SharedString::from(mode.label()),
                                    )
                                })
                                .collect(),
                            "Streamed (Recommended)",
                            "Schedule Mode",
                            |picked: &SharedString| {
                                if let Some(mode) = MusicMode::ALL
                                    .into_iter()
                                    .find(|mode| mode.label() == picked.as_str())
                                {
                                    music::set_mode(mode);
                                }
                            },
                        )),
                ),
        )
        .child(
            view()
                .flex_row()
                .items_end()
                .gap_2()
                .child(
                    view()
                        .flex_1()
                        .flex_col()
                        .gap_1()
                        .items_start()
                        .child(field_label("Seed (optional)"))
                        .child(small_field(
                            music::music,
                            "Random",
                            true,
                            |state| state.seed.clone(),
                            |state, value| state.seed = value,
                        )),
                )
                .child(icon_square(
                    IconName::Dice,
                    "Randomize seed",
                    music::randomize_seed,
                    || false,
                )),
        )
        .child(check_row_as(
            CheckLabel::Body,
            "Enable ABC symbolic notation intermediate stage",
            move || music::music().with(|state| state.use_abc),
            music::set_use_abc,
        ))
}

fn advanced_summary() -> String {
    music::music().with(|state| {
        let mut parts = Vec::new();
        // As the web's: the tempo as typed, the mode by its id, the seed as
        // typed, then the notation stage.
        let bpm = state.bpm.trim();
        if !bpm.is_empty() {
            parts.push(format!("{bpm} BPM"));
        }
        if state.mode != MusicMode::Streamed {
            parts.push(state.mode.id().to_owned());
        }
        let seed = state.seed.trim();
        if !seed.is_empty() {
            parts.push(format!("seed {seed}"));
        }
        if state.use_abc {
            parts.push("ABC".to_owned());
        }
        if parts.is_empty() {
            "Auto".to_owned()
        } else {
            parts.join(" · ")
        }
    })
}

// --- The studio: the right column --------------------------------------------

/// The right column: the stages, the song, the songs made before.
fn stage() -> impl IntoElement {
    view().flex_1().min_w_0().min_h_0().child(
        scroll().flex_1().child(
            view()
                .w_full()
                .flex_col()
                .gap_4()
                .p_5()
                .child(pipeline_card())
                .child(audition_card())
                .child(recent_card())
                .child(
                    text("Powered by ACE-Music-V1-Flash (ACE Music · acemusic.ai)")
                        .text_size(px(11.0))
                        .text_center()
                        .text_color(palette::text_subtle()),
                ),
        ),
    )
}

/// Which of the four stages the job is on: 0 for the first, 4 once done, or
/// 0 with no job.
fn active_step() -> usize {
    music::music().with(|state| state.job.as_ref().map_or(0, music::stage_step))
}
/// 3. Generation Pipeline: the four stages, how far, the figures, the plan.
fn pipeline_card() -> impl IntoElement {
    let job = Rc::new(move || music::music().with(|state| state.job.clone()));
    let running = move || music::music().with(MusicState::busy);
    let completed = {
        let job = job.clone();
        move || job().is_some_and(|job| job.state == JobState::Completed)
    };
    let has_job = {
        let job = job.clone();
        move || job().is_some()
    };
    let percent = Rc::new({
        let job = job.clone();
        move || job().map_or(0.0, |job| job.progress.clamp(0.0, 1.0) * 100.0)
    });
    let label_percent = percent.clone();
    card()
        .flex_col()
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .mb_3()
                .child(card_title("3. Generation Pipeline", move || {
                    if running() {
                        Dot::Running
                    } else if completed() {
                        Dot::Done
                    } else {
                        Dot::Idle
                    }
                }))
                .child(when(running, || {
                    button()
                        .on_press(music::cancel)
                        .accessibility_label("Cancel")
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .rounded(px(8.0))
                        .border_1()
                        .border_color(palette::danger().opacity(0.35))
                        .bg(palette::danger().opacity(0.1))
                        .px_2p5()
                        .py_1()
                        .child(
                            icon()
                                .name(IconName::Square)
                                .size(14.0)
                                .tint(move || Tint::from(palette::danger())),
                        )
                        .child(
                            text("Cancel")
                                .text_size(px(11.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(palette::danger()),
                        )
                })),
        )
        .child(
            view().flex_row().gap_2().children(
                [
                    "1. Plan",
                    "2. Acoustic Tokens",
                    "3. Audio Render",
                    "4. Master WAV",
                ]
                .into_iter()
                .enumerate()
                .map(|(index, label)| stage_box(index, label)),
            ),
        )
        .child(progress_bar(has_job, {
            let percent = percent.clone();
            move || percent()
        }))
        .child(pipeline_status({
            let label_percent = label_percent.clone();
            move || label_percent()
        }))
        .child(telemetry_row())
        .child(when(
            move || music::music().with(MusicState::plan).is_some(),
            plan_box,
        ))
}

/// What the job is doing in words, and how far in percent.
fn pipeline_status(percent: impl Fn() -> f64 + 'static) -> impl IntoElement {
    view()
        .mt_2()
        .flex_row()
        .items_center()
        .justify_between()
        .child(
            text(move || {
                music::music().with(|state| {
                    if let Some(detail) = state
                        .job
                        .as_ref()
                        .and_then(|job| job.metadata.get("detail"))
                        .and_then(serde_json::Value::as_str)
                    {
                        return detail.to_owned();
                    }
                    state
                        .job
                        .as_ref()
                        .map_or_else(|| "Ready to compose".to_owned(), |job| job.stage.clone())
                })
            })
            .text_xs()
            .number_of_lines(1)
            .flex_1()
            .text_color(palette::text_body()),
        )
        .child(text_mono(
            move || {
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                // a share of a song, 0..=100
                let percent = percent().round() as u32;
                format!("{percent}%")
            },
            12.0,
            palette::text,
        ))
}

/// The four figures the job noted: the substep, the tokens, the frames, the time.
fn telemetry_row() -> impl IntoElement {
    view()
        .mt_3()
        .flex_row()
        .gap_2()
        .child(telemetry("Substep", || {
            meta_text("phase").unwrap_or_else(|| "—".to_owned())
        }))
        .child(telemetry("Acoustic Tokens", || {
            match meta_number("generatedTokens") {
                Some(generated) => format!(
                    "{generated} / {}",
                    meta_number("targetTokens").map_or_else(|| "?".to_owned(), |t| t.to_string())
                ),
                None => "—".to_owned(),
            }
        }))
        .child(telemetry("Decoded Frames (25Hz)", || {
            meta_number("decodedFrames").map_or_else(|| "—".to_owned(), |frames| frames.to_string())
        }))
        .child(telemetry("Elapsed / ETA", elapsed_text))
}

/// The bar of how far the song is: the track's width is measured as it is
/// laid out, the fill follows the percentage.
fn progress_bar(
    has_job: impl Fn() -> bool + 'static,
    percent: impl Fn() -> f64 + 'static,
) -> impl IntoElement {
    let width = signal(0.0_f32);
    let has_job = Rc::new(has_job);
    let percent = Rc::new(percent);
    let fill_job = has_job.clone();
    let fill_percent = percent;
    view()
        .mt_3()
        .h(px(8.0))
        .w_full()
        .rounded(px(4.0))
        .overflow_hidden()
        .bg(palette::border_soft())
        .on_layout(move |b: &Bounds<Points>| width.set(b.size.width.0))
        .child(
            view()
                .h_full()
                .rounded(px(4.0))
                .bg(palette::accent())
                .w(move || {
                    let shown = if fill_job() {
                        fill_percent().max(2.0)
                    } else {
                        0.0
                    };
                    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                    // a share of the track: 0..=100, positive
                    {
                        px(width.get() * (shown / 100.0) as f32)
                    }
                }),
        )
}

/// One of the four stages: done, the one on, or waiting.
fn stage_box(index: usize, label: &'static str) -> impl IntoElement {
    let running = move || music::music().with(MusicState::busy);
    view()
        .flex_1()
        .rounded(px(12.0))
        .border_1()
        .px_3()
        .py_1p5()
        .items_center()
        // As the web's: the step is 0 for the first stage, 4 once done, so
        // a stage before it is done and the one it names is on.
        .border_color(move || {
            let (step, running) = (active_step(), running());
            if step > index {
                palette::ok().opacity(0.35)
            } else if running && step == index {
                palette::accent()
            } else {
                palette::border()
            }
        })
        .bg(move || {
            let (step, running) = (active_step(), running());
            if step > index {
                palette::ok().opacity(0.1)
            } else if running && step == index {
                palette::accent().opacity(0.12)
            } else {
                palette::inner()
            }
        })
        .child(
            text(label)
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_center()
                .text_color(move || {
                    let (step, running) = (active_step(), running());
                    if step > index {
                        palette::ok()
                    } else if running && step == index {
                        palette::accent_deep()
                    } else {
                        palette::text_subtle()
                    }
                }),
        )
}

/// A figure the job noted: `label`, then its value in the monospace face.
fn telemetry(label: &'static str, value: impl Fn() -> String + 'static) -> impl IntoElement {
    inner_box()
        .flex_1()
        .flex_col()
        .items_start()
        .px_3()
        .py_2()
        .child(
            text(label)
                .text_size(px(10.0))
                .text_color(palette::text_subtle()),
        )
        .child(text_mono(value, 12.0, palette::text).font_weight(FontWeight::SEMIBOLD))
}

/// A word the job noted under `key`.
fn meta_text(key: &str) -> Option<String> {
    music::music().with(|state| {
        state
            .job
            .as_ref()
            .and_then(|job| job.metadata.get(key))
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned)
    })
}

/// A number the job noted under `key`.
fn meta_number(key: &str) -> Option<u64> {
    music::music().with(|state| {
        state
            .job
            .as_ref()
            .and_then(|job| job.metadata.get(key))
            .and_then(serde_json::Value::as_u64)
    })
}

fn elapsed_text() -> String {
    music::music().with(|state| {
        let job = state.job.clone();
        // Once the song ended the clock stands where it stopped, as the
        // web's state does; before that it follows the server's clock.
        let elapsed_ms = match (&job, state.ended_elapsed_ms) {
            (Some(job), Some(ended)) if job.state.is_terminal() => ended,
            (Some(job), _) => music::elapsed_ms_of(job),
            _ => return "—".to_owned(),
        };
        #[allow(clippy::cast_precision_loss)]
        // milliseconds, small against a double
        let elapsed = f64::from(u32::try_from(elapsed_ms).unwrap_or(u32::MAX)) / 1000.0;
        if elapsed < 0.05 {
            return "—".to_owned();
        }
        let eta = job
            .filter(|job| !job.state.is_terminal() && job.progress > 0.08 && job.progress < 0.99)
            .map(|job| {
                #[allow(
                    clippy::cast_precision_loss,
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss
                )]
                // seconds over a share, small and positive
                (((elapsed / job.progress) * (1.0 - job.progress)).round() as u64).max(1)
            });
        match eta {
            Some(eta) => format!("{elapsed:.1}s / ~{eta}s"),
            None => format!("{elapsed:.1}s"),
        }
    })
}

/// The plan the model wrote: its tempo, key, time and words, and its score.
fn plan_box() -> impl IntoElement {
    view()
        .mt_3()
        .rounded(px(12.0))
        .border_1()
        .border_color(palette::border())
        .bg(palette::inner())
        .p_3()
        .flex_col()
        .items_start()
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_1p5()
                .child(
                    text("Musical Plan:")
                        .text_size(px(11.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette::text()),
                )
                .child(figure(
                    move || {
                        SharedString::from(
                            plan_text("bpm").map_or_else(String::new, |bpm| format!("{bpm} BPM")),
                        )
                    },
                    palette::accent().opacity(0.15),
                    palette::accent_deep(),
                ))
                .children(
                    ["keyscale", "timesignature", "language"]
                        .into_iter()
                        .map(|key| {
                            figure(
                                move || SharedString::from(plan_text(key).unwrap_or_default()),
                                palette::card(),
                                palette::text(),
                            )
                        }),
                ),
        )
        .child(text_mono(
            move || SharedString::from(plan_text("caption").unwrap_or_default()),
            11.0,
            palette::text_body,
        ))
        .child(when(
            move || {
                !music::music()
                    .with(MusicState::abc)
                    .unwrap_or_default()
                    .is_empty()
            },
            || {
                scroll()
                    .max_h(px(144.0))
                    .mt_2()
                    .w_full()
                    .rounded(px(8.0))
                    .bg(AdaptiveColor::rgb(0x0016_1614, 0x000F_0F0E))
                    .p_2p5()
                    .child(
                        text(move || {
                            SharedString::from(
                                music::music().with(MusicState::abc).unwrap_or_default(),
                            )
                        })
                        .text_size(px(11.0))
                        .font_family(MONO)
                        .text_color(AdaptiveColor::rgb(0x00E7_E5DF, 0x00E7_E5DF)),
                    )
            },
        ))
}

/// A word of the plan (`caption`, `keyscale`...), or its tempo as the
/// server wrote the figure.
fn plan_text(key: &str) -> Option<String> {
    music::music().with(MusicState::plan).and_then(|plan| {
        plan.get(key).and_then(|value| match value {
            serde_json::Value::String(text) => Some(text.clone()),
            serde_json::Value::Number(number) => Some(number.to_string()),
            _ => None,
        })
    })
}

/// Audition & Export (the web's step 4): the song as a waveform, to play,
/// keep and copy the command of.
fn audition_card() -> impl IntoElement {
    let song = shown();
    let wave_opacity = {
        let has = song.has.clone();
        move || if has() { 1.0_f32 } else { 0.4_f32 }
    };
    let save_shown = {
        let has = song.has.clone();
        move || has()
    };
    card()
        .flex_col()
        .gap_3()
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    text("4. Audition & Export")
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette::text()),
                )
                .child(mono_badge(
                    "-16 LUFS · 24-bit · 48 kHz · Space to play/pause",
                )),
        )
        .child(view().opacity(wave_opacity).child(waveform(
            84.0,
            Shown::peaks(),
            song.progress(),
            song.seek(),
        )))
        .child(audition_controls(&song))
        .child(when(save_shown, save_row))
        .child(cli_box())
}

/// The song the audition shows, as closures every part of the card shares.
#[derive(Clone)]
struct Shown {
    /// Whether there is a song.
    has: Rc<dyn Fn() -> bool>,
    /// Its artifact's id.
    id: Rc<dyn Fn() -> String>,
    /// Its WAV's URL.
    url: Rc<dyn Fn() -> String>,
    /// What it is called, as the system's media controls call it.
    title: Rc<dyn Fn() -> String>,
    /// The download button's words (`Download WAV (24.7 MiB)`), empty without a song.
    label: Rc<dyn Fn() -> String>,
    /// How long the song runs, in milliseconds; 0 before its WAV was read.
    duration_ms: Rc<dyn Fn() -> f64>,
}

impl Shown {
    /// The song's waveform bars.
    fn peaks() -> impl Fn() -> Vec<f32> + 'static {
        move || music::music().with(|state| state.peaks.clone())
    }

    /// `00:00.00 / 01:29.95`: where it is and how long it runs, the length
    /// known from the WAV before the first play, as the web's player shows it.
    fn timecode(&self) -> impl Fn() -> SharedString + 'static {
        let id = self.id.clone();
        let duration_ms = self.duration_ms.clone();
        move || {
            let id = id();
            let view = crate::audio::playback::view();
            let shown = if view
                .id
                .with(|current| current.as_deref() == Some(id.as_str()))
            {
                timecode_of(&id)
            } else {
                format!(
                    "{} / {}",
                    crate::ui::playback::timecode(0.0),
                    crate::ui::playback::timecode(duration_ms())
                )
            };
            SharedString::from(shown)
        }
    }

    /// How far the song has played.
    fn progress(&self) -> impl Fn() -> f32 + 'static {
        let id = self.id.clone();
        move || fraction_of(&id())
    }

    /// Seeks the song to a share of the way in.
    fn seek(&self) -> impl Fn(f32) + 'static {
        let (id, url, title) = (self.id.clone(), self.url.clone(), self.title.clone());
        move |fraction: f32| seek_to(&Clip::new(id(), url(), title()), fraction)
    }

    /// Whether the song is playing.
    fn playing(&self) -> impl Fn() -> bool + 'static {
        let id = self.id.clone();
        move || is_playing(&id())
    }
}

/// The song the audition shows, read from the page.
fn shown() -> Shown {
    let shown = Rc::new(move || music::music().with(|state| state.shown.clone()));
    let has = Rc::new({
        let shown = shown.clone();
        move || shown().is_some()
    });
    let id = Rc::new({
        let shown = shown.clone();
        move || shown().map_or_else(String::new, |song| song.id)
    });
    let url = Rc::new({
        let shown = shown.clone();
        move || shown().map_or_else(String::new, |song| song.url())
    });
    let label = Rc::new({
        let shown = shown.clone();
        move || {
            shown().map_or_else(String::new, |song| {
                format!("Download WAV ({})", format_bytes(song.size_bytes))
            })
        }
    });
    let duration_ms = Rc::new({
        let shown = shown.clone();
        move || shown().map_or(0.0, |song| song.duration_ms)
    });
    let title = Rc::new({
        let shown = shown.clone();
        move || shown().map_or_else(String::new, |song| song.title)
    });
    Shown {
        has,
        id,
        url,
        title,
        label,
        duration_ms,
    }
}

/// The row under the waveform: play or pause, restart, the time, and the
/// download.
fn audition_controls(song: &Shown) -> impl IntoElement {
    let glyph = {
        let playing = song.playing();
        move || {
            if playing() {
                IconName::Pause
            } else {
                IconName::Play
            }
        }
    };
    let word = {
        let playing = song.playing();
        move || SharedString::from(if playing() { "Pause" } else { "Play" })
    };
    let restart_song = {
        let (id, url, title) = (song.id.clone(), song.url.clone(), song.title.clone());
        move || restart(&Clip::new(id(), url(), title()))
    };
    let timecode = song.timecode();
    let no_song = {
        let has = song.has.clone();
        move || !has()
    };
    let download_shown = {
        let label = song.label.clone();
        move || !label().is_empty()
    };
    let download_word = Rc::new({
        let label = song.label.clone();
        move || SharedString::from(label())
    });
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .pt_1()
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(
                    button()
                        .on_press(music::toggle_latest)
                        .disabled(no_song.clone())
                        .accessibility_label("Play")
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
                                .name(glyph)
                                .size(14.0)
                                .tint(move || Tint::from(palette::on_accent())),
                        )
                        .child(
                            text(word)
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(palette::on_accent),
                        ),
                )
                .child(icon_ghost(
                    IconName::RotateCcw,
                    "Restart",
                    restart_song,
                    no_song,
                ))
                .child(text_mono(timecode, 12.0, palette::text_muted)),
        )
        .child(when(download_shown, move || {
            let download_word = download_word.clone();
            download_button(move || download_word())
        }))
}

/// The download button with the WAV's size in its words.
fn download_button(word: impl Fn() -> SharedString + 'static) -> impl IntoElement {
    button()
        .on_press(music::save_latest_file)
        .accessibility_label("Download WAV")
        .h(px(32.0))
        .flex_row()
        .items_center()
        .gap_1()
        .rounded(px(8.0))
        .border_1()
        .border_color(palette::border())
        .px_2p5()
        .active(|s| s.bg(palette::track()))
        .child(
            icon()
                .name(IconName::Download)
                .size(14.0)
                .tint(move || Tint::from(palette::text_body())),
        )
        .child(
            text(word)
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(palette::text()),
        )
}

/// The title to keep the song under, and the keeping.
fn save_row() -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .pt_3()
        .border_t_1()
        .border_t_color(palette::border_soft())
        .child(view().flex_1().child(small_field(
            music::music,
            "Track title…",
            false,
            |state| state.title.clone(),
            |state, value| state.title = value,
        )))
        .child(web::card_button(
            web::Look::Fill,
            "Save to Library",
            Some(IconName::Bookmark),
            move || music::music().with(|state| state.saving || state.title.trim().is_empty()),
            music::save_latest,
        ))
        .child(when(
            move || music::music().with(|state| state.saved_notice.is_some()),
            || {
                text(move || {
                    SharedString::from(
                        music::music().with(|state| state.saved_notice.clone().unwrap_or_default()),
                    )
                })
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(palette::ok())
            },
        ))
}

/// The equivalent command, with a way to copy it.
fn cli_box() -> impl IntoElement {
    inner_box()
        .border_1()
        .border_color(palette::border_soft())
        .p_2p5()
        .flex_col()
        .gap_1()
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    text("Equivalent CLI")
                        .text_size(px(10.0))
                        .text_color(palette::text_subtle()),
                )
                .child(copy_button(
                    move || music::music().with(|state| state.copied_cli),
                    music::copy_command,
                )),
        )
        .child(text_mono(music::cli_command, 11.0, palette::text_body))
}

/// Recent Generations: the songs made before, as cards to show again.
fn recent_card() -> impl IntoElement {
    let shown_id =
        move || music::music().with(|state| state.shown.as_ref().map(|song| song.id.clone()));
    card()
        .flex_col()
        .gap_2p5()
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    text(move || {
                        format!(
                            "Recent Generations ({})",
                            music::music().with(|state| state.recent_songs().len())
                        )
                    })
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette::text()),
                )
                .child(ghost_small(
                    IconName::Refresh,
                    "Refresh",
                    music::refresh_recent,
                )),
        )
        .child(when(
            move || music::music().with(|state| state.recent_songs().is_empty()),
            || {
                text("No generated tracks yet.")
                    .text_xs()
                    .text_color(palette::text_subtle())
            },
        ))
        .child(when(
            move || !music::music().with(|state| state.recent_songs().is_empty()),
            {
                move || {
                    // The web's grid (`grid-cols-1 xl:grid-cols-2`): a card
                    // takes the column's whole width until two of the web's
                    // narrowest fit side by side, then half of it.
                    let card_width = signal(RECENT_CARD_WIDTH);
                    view()
                        .flex_row()
                        .flex_wrap()
                        .gap_2()
                        .w_full()
                        .on_layout(move |bounds: &Bounds<Points>| {
                            let width = bounds.size.width.0;
                            card_width.set(if width >= 2.0 * RECENT_NARROWEST + RECENT_GAP {
                                (width - RECENT_GAP) / 2.0
                            } else {
                                width
                            });
                        })
                        .child(each(
                            || {
                                music::music().with(|state| {
                                    state
                                        .recent_songs()
                                        .iter()
                                        .map(|song| song.id.clone())
                                        .collect::<Vec<_>>()
                                })
                            },
                            Clone::clone,
                            move |id, _| recent_row(id, shown_id, card_width),
                        ))
                }
            },
        ))
}

/// A recent generation's card until the column is measured.
const RECENT_CARD_WIDTH: f32 = 430.0;
/// The gap between two cards of recent generations, as the web's `gap-2`.
const RECENT_GAP: f32 = 8.0;
/// The narrowest a card of recent generations is laid out side by side
/// with another: the web's two columns from a 1280 viewport on (`xl`),
/// where each is 327.
const RECENT_NARROWEST: f32 = 327.0;

/// A small square of one glyph for a row's secondary action, as the web's
/// `rounded p-1` round 14 points: 22 on a side.
fn ghost_small(
    name: IconName,
    label: &'static str,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .on_press(on_press)
        .accessibility_label(label)
        .size(px(22.0))
        .items_center()
        .justify_center()
        .rounded(px(4.0))
        .active(|s| s.bg(palette::track()))
        .child(
            icon()
                .name(name)
                .size(14.0)
                .tint(move || Tint::from(palette::text_muted())),
        )
}

/// One recent generation: what it is, its figures, a way to drop it.
fn recent_row(
    id: ReadSignal<String>,
    shown_id: impl Fn() -> Option<String> + 'static,
    card_width: Signal<f32>,
) -> impl IntoElement {
    let shown_id = Rc::new(shown_id);
    let song = move || {
        music::music().with(|state| {
            state
                .recent_songs()
                .into_iter()
                .find(|song| song.id == id.get())
        })
    };
    let selected = Rc::new({
        let shown_id = shown_id.clone();
        move || shown_id().is_some_and(|shown| shown == id.get().as_str())
    });
    let border_selected = selected.clone();
    let fill_selected = selected.clone();
    let base_selected = selected;
    view()
        .w(move || px(card_width.get()))
        .flex_row()
        .items_center()
        .gap_2()
        .rounded(px(12.0))
        .border_1()
        .border_color(move || {
            if border_selected() {
                palette::accent()
            } else {
                palette::border_soft()
            }
        })
        .style_when(
            move || fill_selected(),
            |s| s.bg(palette::accent().opacity(0.1)),
        )
        .style_when(move || !base_selected(), |s| s.bg(palette::inner()))
        .px_3()
        .py_2()
        .child(
            button()
                .on_press(move || music::select_recent(id.get_untracked().as_str()))
                .accessibility_label(move || {
                    SharedString::from(song().map_or_else(String::new, |song| song.title))
                })
                .flex_col()
                .items_start()
                .flex_1()
                .min_w_0()
                .child(
                    text(move || {
                        SharedString::from(song().map_or_else(String::new, |song| song.title))
                    })
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .number_of_lines(1)
                    .text_color(palette::text()),
                )
                // The web's: `mt-0.5 font-mono text-[10px]` under `text-xs`.
                .child(
                    view().mt_0p5().child(
                        text_mono(
                            move || SharedString::from(recent_meta(song().as_ref())),
                            10.0,
                            palette::text_subtle,
                        )
                        .line_height(px(13.0)),
                    ),
                ),
        )
        .child(ghost_small(IconName::Trash, "Delete", move || {
            music::delete_recent(id.get_untracked().as_str());
        }))
}

/// `{bpm} BPM · {secs}s · {size} · {ago}` of a recent generation, each part
/// only once the server noted it.
fn recent_meta(song: Option<&RecentSong>) -> String {
    let Some(song) = song else {
        return String::new();
    };
    let mut parts = Vec::new();
    if let Some(bpm) = song.metadata.get("bpm").and_then(serde_json::Value::as_f64) {
        // As the web's card words it: the figure the server noted.
        parts.push(format!("{bpm} BPM"));
    }
    if let Some(secs) = song
        .metadata
        .get("durationSecs")
        .and_then(serde_json::Value::as_f64)
    {
        parts.push(format!("{}s", secs.round()));
    }
    if song.size_bytes > 0 {
        parts.push(format_bytes(song.size_bytes));
    }
    if song.created_at_unix_s > 0 {
        parts.push(time_ago(song.created_at_unix_s));
    }
    parts.join(" · ")
}

// --- The library --------------------------------------------------------------

/// The songs kept, to search, play, take back into the studio or drop.
fn library() -> impl IntoElement {
    // How wide a card is in the row's columns, the web's `grid` share.
    let share = signal(540.0_f32);
    // The songs the search leaves, as the web Studio's `filteredLibrary`: the
    // empty card shows for a library without songs and for a search that
    // finds none alike.
    let visible_ids = move || {
        music::visible_songs(
            &music::library().get(),
            &music::music().with(|state| state.query.clone()),
        )
        .into_iter()
        .map(|song| song.id.clone())
        .collect::<Vec<_>>()
    };
    let none = move || visible_ids().is_empty();
    view().flex_1().min_h_0().child(
        scroll().flex_1().child(
            view()
                .w_full()
                .flex_col()
                .gap_4()
                .p_5()
                .on_layout(move |b: &Bounds<Points>| {
                    // The web's `grid-cols-1 md:grid-cols-2 xl:grid-cols-3`:
                    // three columns from a 1280 window on and two from a
                    // 768 one (1172 and 660 inside the page's own 20 and 20,
                    // a point less here for the sandbox's view), one under.
                    let inside = b.size.width.0 - 40.0;
                    let count = if inside >= 1170.0 {
                        3.0
                    } else if inside >= 659.0 {
                        2.0
                    } else {
                        1.0
                    };
                    share.set((inside - 16.0 * (count - 1.0)) / count);
                })
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .w(px(448.0))
                                .rounded(px(12.0))
                                .border_1()
                                .border_color(palette::border())
                                .bg(palette::card())
                                .pl_3()
                                .child(
                                    icon()
                                        .name(IconName::Search)
                                        .size(16.0)
                                        .tint(move || Tint::from(palette::text_subtle())),
                                )
                                .child(view().flex_1().child(small_field(
                                    music::music,
                                    "Search saved tracks by title, prompt, or preset…",
                                    false,
                                    |state| state.query.clone(),
                                    |state, value| state.query = value,
                                ))),
                        )
                        // `rounded-xl border px-3 py-2 text-xs font-medium`.
                        .child(web::border_button_working(
                            web::Shape::PanelTall,
                            "Refresh",
                            Some(IconName::Refresh),
                            || false,
                            music::refresh_library,
                            || false,
                        )),
                )
                .child(when(none, || {
                    view()
                        .rounded(px(16.0))
                        .border_1()
                        .border_dashed()
                        .border_color(palette::border())
                        .bg(palette::card().opacity(0.6))
                        .py(px(64.0))
                        .items_center()
                        .child(
                            text(
                                "No saved songs in Library yet. Compose a track in Studio and \
                                 click Save to Library.",
                            )
                            .text_xs()
                            .text_center()
                            .text_color(palette::text_subtle()),
                        )
                }))
                .child(when(
                    move || !none(),
                    move || {
                        view().flex_row().flex_wrap().gap_4().child(each(
                            visible_ids,
                            Clone::clone,
                            move |id, _| library_card(id, share),
                        ))
                    },
                )),
        ),
    )
}

/// A saved song: its name, its figures, its words, and what to do with it.
fn library_card(id: ReadSignal<String>, share: Signal<f32>) -> impl IntoElement {
    let song: Rc<dyn Fn() -> Option<SavedSong>> = Rc::new(move || {
        music::library().with(|songs| songs.iter().find(|song| song.id == id.get()).cloned())
    });
    view()
        // The grid's column: the share the row was cut into, so exactly
        // that many fit, and one card alone keeps the column's width.
        .w(move || px(share.get()))
        .flex_shrink_0()
        .flex_col()
        .justify_between()
        .gap_3()
        .rounded(px(16.0))
        .border_1()
        .border_color(palette::border())
        .bg(palette::card())
        .p_4()
        .child(library_head(id, song))
        .child(library_actions(id))
}

/// A saved song's name, its figures and its words.
fn library_head(
    id: ReadSignal<String>,
    song: Rc<dyn Fn() -> Option<SavedSong>>,
) -> impl IntoElement {
    let title_song = song.clone();
    let figures_song = song.clone();
    let caption_song = song;
    view()
        .flex_col()
        .gap_2()
        .child(
            view()
                .flex_row()
                .items_start()
                .justify_between()
                .gap_2()
                // `font-serif-editorial text-base font-semibold`, on 24-point
                // lines, wrapping in what the row leaves it.
                .child(
                    text(move || {
                        SharedString::from(title_song().map_or_else(String::new, |song| song.title))
                    })
                    .text_size(px(16.0))
                    .line_height(px(24.0))
                    .font_family(SERIF)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette::text())
                    .flex_1()
                    .min_w_0(),
                )
                .child(ghost_small(
                    IconName::Trash,
                    "Delete saved track",
                    move || {
                        music::delete_song(id.get_untracked().as_str());
                    },
                )),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_1()
                .child(figure_chips(figures_song)),
        )
        .child(
            text(move || {
                SharedString::from(caption_song().map_or_else(String::new, |song| song.caption))
            })
            .text_xs()
            .number_of_lines(2)
            .text_color(palette::text_body()),
        )
}

/// The figures of a saved song as chips: the tempo in the brand's tint, the
/// rest in the track's; only what the server noted.
fn figure_chips(song: Rc<dyn Fn() -> Option<SavedSong>>) -> impl IntoElement {
    let figures = Rc::new(move || song().map_or_else(Vec::new, |song| music::song_figures(&song)));
    let shown = figures.clone();
    view().flex_row().flex_wrap().gap_1().child(each(
        move || (0..shown().len()).collect::<Vec<usize>>(),
        Clone::clone,
        move |index: ReadSignal<usize>, _| {
            let text = {
                let figures = figures.clone();
                move || {
                    SharedString::from(
                        figures()
                            .get(index.get())
                            .map_or_else(String::new, |figure| figure.text.clone()),
                    )
                }
            };
            let accent = Rc::new({
                let figures = figures.clone();
                move || {
                    figures()
                        .get(index.get())
                        .is_some_and(|figure| figure.accent)
                }
            });
            let fill_accent = accent.clone();
            view()
                .rounded(px(4.0))
                .px_2()
                .py_0p5()
                .bg(move || {
                    if fill_accent() {
                        palette::accent().opacity(0.12)
                    } else {
                        palette::track()
                    }
                })
                // The web's chips: `px-2 py-0.5 text-[10px] font-mono`.
                .child(text_mono(text, 10.0, move || {
                    if accent() {
                        palette::accent_deep()
                    } else {
                        palette::text_muted()
                    }
                }))
        },
    ))
}

/// What to do with a saved song: play it, take it back into the studio, keep its WAV.
fn library_actions(id: ReadSignal<String>) -> impl IntoElement {
    let title = move || {
        music::library().with(|songs| {
            songs
                .iter()
                .find(|song| song.id == id.get())
                .map_or_else(String::new, |song| song.title.clone())
        })
    };
    // What the system's media controls call the song.
    let named = title();
    // How long the song runs, as the server measured it: the web's
    // `<audio preload>` shows a file's length before it plays.
    #[allow(clippy::cast_precision_loss)] // a song's length in seconds, turned to milliseconds
    let known_ms = move || {
        music::library().with(|songs| {
            songs
                .iter()
                .find(|song| song.id == id.get())
                .map(|song| f64::from(song.duration_secs) * 1000.0)
        })
    };
    view()
        .flex_col()
        .gap_2p5()
        // The web's `<audio controls>`, the card's whole width: play, a
        // track that seeks, and how far it is.
        .child(view().w_full().child(audio_controls_known(
            Clip::new(
                id.get_untracked().clone(),
                music_audio_url(id.get_untracked().as_str()),
                named,
            ),
            known_ms,
            // The web's: `<audio controls class="h-9 w-full">`.
            36.0,
        )))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(remix_button(move || {
                    music::remix_song(id.get_untracked().as_str());
                }))
                .child(web::card_button(
                    web::Look::Plain,
                    "WAV",
                    Some(IconName::Download),
                    || false,
                    move || {
                        let path = music_audio_path(id.get_untracked().as_str());
                        // The web's download attribute: the song's title.
                        let name = music::wav_file_name(&title());
                        crate::store::media::save_url(&path, &name, "WAV", "wav", |error| {
                            music::update(move |state| state.error = Some(error));
                        });
                    },
                )),
        )
}

/// The web Studio's "Remix in Studio": the brand's tint, its deeper text.
fn remix_button(on_press: impl Fn() + 'static) -> impl IntoElement {
    button()
        .on_press(on_press)
        .accessibility_label("Remix in Studio")
        // `flex-1 ... rounded-lg border py-1.5 px-3.5 text-xs font-medium
        // gap-1.5`: 30 tall.
        .flex_1()
        .h(px(30.0))
        .flex_row()
        .items_center()
        .justify_center()
        .gap_1p5()
        .rounded(px(8.0))
        .border_1()
        .border_color(palette::accent().opacity(0.5))
        .bg(palette::accent().opacity(0.1))
        .active(|s| s.bg(palette::accent().opacity(0.2)))
        .child(
            icon()
                .name(IconName::RotateCcw)
                .size(14.0)
                .tint(move || Tint::from(palette::accent_deep())),
        )
        .child(
            text("Remix in Studio")
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(palette::accent_deep()),
        )
}
