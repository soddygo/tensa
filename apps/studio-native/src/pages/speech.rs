//! The Speech page: the voice, its speed, pitch and tone on the left; the
//! text, the clip made and the clips kept on the right, as the web Studio
//! lays it out; the voice cloning and the recording studio a tab away; the
//! `F5-TTS` workbench its own view ([`super::f5tts`]).

use std::rc::Rc;

use nsh_base::{button, theme};
use nsh_core::prelude::*;

use crate::{
    api::speech::{SavedVoice, TtsEngine, Voices, VoxTelemetry},
    audio::playback::Clip,
    store::speech::{
        self, CloneMode, ReferenceAudio, SpeechState, Stage, TONE_PRESETS, VoiceChoice,
    },
    ui::{
        area::{AreaStyle, area},
        controls::{
            self, card_icon_button, check_row, check_row_as, ghost_icon_button, secondary_button,
        },
        icons::{IconName, Tint, icon},
        palette,
        parts::{MONO, time_ago, waveform},
        playback::{
            audio_controls_known, fraction_of, is_playing, restart, seek_to, timecode_known,
        },
        web,
        web::{copy_button, icon_ghost, inner_box, small_chip, snug_chip, text_mono},
    },
};

/// The page: the voice studio, or the recording studio that trains a voice.
pub fn speech_page() -> impl IntoElement {
    speech::load();
    crate::store::f5tts::load();
    // `IndexTTS` speaks in the first registered voice until another is chosen.
    effect(move || {
        speech::speech().with(|state| state.engine);
        speech::voices().with(|voices| voices.indextts_voices.len());
        speech::set_default_index_voice();
    });
    // `F5-TTS` in the first listed profile until another is chosen, and never
    // in one the server no longer lists.
    effect(move || {
        speech::voices().with(|voices| voices.f5tts_voices.clone());
        crate::store::f5tts::follow_voices();
    });
    let stage = speech::stage();
    let voxcpm = move || speech::speech().with(|state| state.engine) == TtsEngine::VoxCpm;
    view()
        .flex_1()
        .flex_col()
        .min_h_0()
        .child(header())
        // The strip is `VoxCPM`'s workbench's own: the web's IndexTTS
        // workbench has none, and its page starts under the head.
        .child(when(voxcpm, move || {
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_3()
                .px_5()
                .py_2()
                .border_b_1()
                .border_b_color(palette::border())
                .bg(move || AdaptiveColor::rgb(0x00F5_F3EC, 0x0016_1614).opacity(0.8))
                // The stages are `VoxCPM`'s workbench's, as the web's are.
                .child(when(voxcpm, move || {
                    let cloned = Rc::new(|| speech::voices().with(|voices| voices.voices.len()));
                    view()
                        .flex_row()
                        .items_center()
                        .rounded(px(12.0))
                        .border_1()
                        .border_color(palette::border())
                        .bg(palette::card())
                        .p_0p5()
                        .child(stage_tab(
                            "Text to Speech",
                            IconName::AudioLines,
                            stage,
                            Stage::Speak,
                            None::<fn() -> String>,
                        ))
                        // Always counted, as the web's tab is (`Voice Cloning (N)`).
                        .child(stage_tab(
                            "Voice Cloning",
                            IconName::Sparkles,
                            stage,
                            Stage::Clone,
                            Some(move || cloned().to_string()),
                        ))
                        // The open dataset's clips, as the web's tab shows
                        // them (`LoRA Recording Studio (R/T)`).
                        .child(stage_tab(
                            "LoRA Recording Studio",
                            IconName::Mic,
                            stage,
                            Stage::Record,
                            Some(crate::store::recording::open_dataset_progress),
                        ))
                }))
                // `VoxCPM`'s own line, as its workbench's header has it.
                .child(when(voxcpm, || {
                    // The web's: `font-mono text-[11px] text-[#8C8A82]`.
                    text("48 kHz Native Streaming · Apple AUNewTimePitch · CFG-Zero*")
                        .text_size(px(11.0))
                        .font_family(MONO)
                        .text_color(palette::text_subtle())
                }))
        }))
        .child(error_bar())
        .child(when(
            move || voxcpm() && stage.get() == Stage::Record,
            // As the web's: the studio fills the stage itself (its toolbar
            // edge to edge), with nothing around it to scroll.
            move || {
                view()
                    .flex_1()
                    .flex_col()
                    .min_h_0()
                    .child(crate::pages::recording::recording_studio())
            },
        ))
        .child(when(
            move || voxcpm() && stage.get() == Stage::Clone,
            move || {
                scroll()
                    .flex_1()
                    .child(view().flex_col().p_5().child(cloning_view()))
            },
        ))
        .child(when(
            move || stage.get() == Stage::Speak,
            move || speak_view(stage),
        ))
}

/// The web's error line, under the tabs in red on a wash: whatever the
/// open stage last failed at.
fn error_bar() -> impl IntoElement {
    when(
        move || page_error().is_some(),
        || {
            view()
                .mx_5()
                .mt_3()
                .px_3p5()
                .py_2()
                .rounded(px(12.0))
                .border_1()
                .border_color(palette::danger().opacity(0.3))
                .bg(palette::danger().opacity(0.1))
                .child(
                    text(move || SharedString::from(page_error().unwrap_or_default()))
                        .text_xs()
                        .text_color(palette::danger()),
                )
        },
    )
}

/// What the open stage last failed at: the recording studio keeps its own,
/// the speech workbench its own; the web has one for the whole page.
/// `F5-TTS`'s workbench says its own within it.
fn page_error() -> Option<String> {
    if speech::speech().with(|state| state.engine) == TtsEngine::F5Tts {
        return None;
    }
    if speech::stage().get_untracked() == Stage::Record {
        crate::store::recording::recording().with(|state| state.error.clone())
    } else {
        speech::speech().with(|state| state.error.clone())
    }
}

/// The Text to Speech view: `VoxCPM`'s (the voice column, then the text),
/// `IndexTTS`'s, or `F5-TTS`'s, the web Studio's own layout for each.
fn speak_view(stage: Signal<Stage>) -> impl IntoElement {
    // Only the engine decides the layout: a view rebuilt on every keystroke
    // would take the keyboard from the text box.
    let engine = computed(move || speech::speech().with(|state| state.engine));
    dynamic(move || {
        if engine.get() == TtsEngine::IndexTts {
            indextts_view().into_element()
        } else if engine.get() == TtsEngine::F5Tts {
            crate::pages::f5tts::workbench().into_element()
        } else {
            view()
                .flex_1()
                .min_h_0()
                .flex_row()
                .child(voice_and_tone(stage))
                .child(
                    scroll().flex_1().min_w_0().child(
                        view()
                            .flex_col()
                            .gap_4()
                            .p_5()
                            .child(synthesize_card())
                            .child(output_audio(true))
                            .child(clips()),
                    ),
                )
                .into_element()
        }
    })
}

/// How many bytes the director script may run to, as the web's.
const SCRIPT_MAX_BYTES: usize = 16_384;

/// The web Studio's `IndexTTS` workbench: the script, what it costs, its
/// result and its clips on the left; the voice, the pacing, the emotions and
/// the sampling on the right.
fn indextts_view() -> impl IntoElement {
    view()
        .flex_1()
        .min_h_0()
        .flex_row()
        .child(
            scroll().flex_1().min_w_0().child(
                view()
                    .flex_col()
                    .gap_4()
                    .p_5()
                    .child(script_card())
                    .child(audition_strip())
                    .child(output_audio(false))
                    .child(clips()),
            ),
        )
        .child(
            view()
                .w(px(360.0))
                .flex_shrink_0()
                .min_h_0()
                .border_l_1()
                .border_l_color(palette::border())
                .bg(move || AdaptiveColor::rgb(0x00F5_F3EC, 0x0018_1616).opacity(0.7))
                .child(
                    scroll().flex_1().child(
                        view()
                            .flex_col()
                            .gap_4()
                            .p_4()
                            .child(index_card(
                                "01 · Speaker Voice",
                                8.0,
                                view()
                                    .flex_col()
                                    .gap_2()
                                    .child(speaker_voice_body())
                                    .child(zero_shot_reference()),
                            ))
                            // What follows the name stands where the browser
                            // puts a bare control on its line, so these two
                            // keep no room of their own: their parts say.
                            .child(index_card("02 · Language & Pacing", 0.0, language_pacing()))
                            .child(index_card_as(
                                "03 · 8-Class Emotion Mixer",
                                0.0,
                                Some(reset_button()),
                                emotion_mixer(),
                            ))
                            .child(advanced_sampling_card()),
                    ),
                ),
        )
}

/// One of the right column's cards: the web's white card with its numbered
/// name, `gap` between its parts (`space-y-*`).
fn index_card(name: &'static str, gap: f32, body: impl IntoElement) -> impl IntoElement {
    index_card_as(name, gap, None::<AnyElement>, body)
}

/// [`index_card`] with something beside the card's name: the web's refresh
/// beside the first card's, its `Reset` beside the third's.
fn index_card_as(
    name: &'static str,
    gap: f32,
    beside: Option<impl IntoElement>,
    body: impl IntoElement,
) -> impl IntoElement {
    let refresh = name == "01 · Speaker Voice";
    view()
        .flex_col()
        .gap(px(gap))
        .p_3p5()
        .rounded(px(16.0))
        .border_1()
        .border_color(palette::border())
        .bg(palette::card())
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    text(name)
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette::text()),
                )
                // The `.itts_voice` list is read again, as the web's does: its
                // `rounded p-1` round a 14-point glyph, 22 on a side.
                .child(when(
                    move || refresh,
                    || {
                        button()
                            .on_press(speech::reload_voices)
                            .accessibility_label("Refresh .itts_voice list")
                            .p_1()
                            .rounded(px(4.0))
                            .active(|s| s.bg(move || theme().accent))
                            .child(
                                icon()
                                    .name(IconName::Refresh)
                                    .size(14.0)
                                    .tint(move || Tint::from(palette::text_muted())),
                            )
                    },
                ))
                .children(beside),
        )
        .child(body)
}

/// The web's `Reset`: the brand's small word that puts the emotions back.
fn reset_button() -> impl IntoElement {
    button()
        .on_press(speech::reset_emotions)
        .accessibility_label("Reset")
        .child(
            text("Reset")
                .text_size(px(10.0))
                .text_color(palette::accent()),
        )
}

/// The script: the web's Expressive Director Script card, with its byte
/// count, the inline control chips, the `DeepSeek` annotation and the cheatsheet.
fn script_card() -> impl IntoElement {
    // The chips put their snippet in where the caret is, as the web's do: the
    // box is asked to insert it, as an edit of the user's own.
    let script = element_ref();
    let bytes = move || speech::speech().with(|state| state.draft().text.len());
    view()
        .flex_col()
        .gap_3()
        .p_4()
        .rounded(px(16.0))
        .border_1()
        .border_color(palette::border())
        .bg(palette::card())
        .child(
            // The web's head: `flex flex-wrap items-center justify-between
            // gap-2`, the title on a 24-point line and its line under it
            // on a 16-point one.
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    // The web's block: as wide as the count at the right
                    // leaves, its line under the title wrapping in it.
                    view()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .child(
                            text("Expressive Director Script")
                                .text_size(px(16.0))
                                .font_family(crate::ui::parts::SERIF)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(palette::text()),
                        )
                        .child(
                            text(
                                "Separate paragraphs with blank lines; embed inline [[emo=...]] / \
                                 [[speed=...]] / [[pause=...]] controls",
                            )
                            .text_size(px(11.0))
                            .text_color(palette::text_muted()),
                        ),
                )
                .child(
                    // As the web's counter: the bytes grouped by thousands.
                    text(move || {
                        format!(
                            "{} / {} B",
                            thousands(bytes() as u64),
                            thousands(SCRIPT_MAX_BYTES as u64)
                        )
                    })
                    .text_size(px(11.0))
                    .font_family(MONO)
                    .text_color(move || {
                        if bytes() > SCRIPT_MAX_BYTES {
                            palette::danger()
                        } else {
                            palette::text_subtle()
                        }
                    }),
                ),
        )
        // The web's order: the quick-insert chips under the head, the script
        // under them.
        .child(director_snippets(script))
        .child(
            area(
                speech::speech,
                "Paste prose, poetry, or dialogue here…",
                AreaStyle::EDITORIAL,
                8,
                |state| state.draft().text.clone(),
                |state, value| state.draft_mut().text = value,
            )
            .element_ref(&script)
            // A bare `<textarea>` stands on a line of the card's text in the
            // browser, which leaves 6 under it.
            .mb(px(6.0)),
        )
        .child(annotation_bar())
        .child(cheatsheet())
}

/// The `DeepSeek` annotation bar, as the web's: under a hairline and 10
/// below the script (`border-t border-[#ECE9DF] pt-2.5`), the annotate
/// button and the way back to the text before it at the left, the key at
/// the right.
fn annotation_bar() -> impl IntoElement {
    view()
        .w_full()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_2()
        .border_t_1()
        .border_t_color(palette::border_soft())
        .pt_2p5()
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(web::inline_action_button_working(
                    web::Look::Tint,
                    "AI Reading Annotation · DeepSeek",
                    Some(IconName::Wand),
                    move || speech::speech().with(|state| state.annotating),
                    speech::annotate,
                    || !speech::speech().with(SpeechState::can_annotate),
                ))
                .child(when(
                    move || speech::speech().with(|state| state.text_before_annotate.is_some()),
                    || secondary_button("Restore Original", speech::restore_before_annotate),
                )),
        )
        // The web's key is `w-56 … px-2.5 py-1 text-[11px]`.
        .child(web::short_secret_field(
            speech::speech,
            "Optional DeepSeek API Key (or env)",
            |state| state.deepseek_key.clone(),
            |state, value| state.deepseek_key = value,
        ))
}

/// A count as the web's `toLocaleString` writes it: `16,384`.
#[must_use]
pub fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3);
    for (place, digit) in digits.chars().enumerate() {
        if place > 0 && (digits.len() - place).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    grouped
}

/// The action strip: stream and audition live, how far it is, mute the
/// preview, stop, synthesize.
fn audition_strip() -> impl IntoElement {
    let index_tts = move || speech::speech().with(|state| state.engine) == TtsEngine::IndexTts;
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_3()
        .px_4()
        .py_3()
        .rounded(px(16.0))
        .border_1()
        .border_color(palette::border())
        .bg(palette::card())
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_3()
                .child(when(index_tts, || {
                    check_row_as(
                        controls::CheckLabel::Strong,
                        "Stream & Audition Live",
                        || speech::speech().with(|state| state.stream),
                        |on| speech::update(move |state| state.stream = on),
                    )
                }))
                .child(when(
                    move || speech::speech().with(|state| state.status.is_some()),
                    move || {
                        text(move || {
                            speech::speech().with(|state| state.status.clone().unwrap_or_default())
                        })
                        .text_size(px(11.0))
                        .font_family(MONO)
                        .text_color(palette::text_muted())
                    },
                )),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(when(
                    move || speech::speech().with(|state| state.auditioning),
                    || {
                        web::border_button(
                            "Mute Preview",
                            Some(IconName::VolumeX),
                            speech::mute_preview,
                            || false,
                        )
                    },
                ))
                .child(when(
                    move || speech::speech().with(|state| state.busy),
                    || web::danger_button("Stop", Some(IconName::Square), speech::stop),
                ))
                .child(web::accent_button_as(
                    // As the web's: the button says so while it synthesizes.
                    move || {
                        SharedString::from(if speech::speech().with(|state| state.busy) {
                            "Synthesizing…"
                        } else {
                            "Synthesize Speech"
                        })
                    },
                    "Synthesize Speech",
                    // The web's glyph follows its stream toggle too: a
                    // radio when the audition streams, sparks when it does
                    // not; the loader takes its place while either works.
                    move || {
                        Some(if speech::speech().with(|state| state.stream) {
                            IconName::Radio
                        } else {
                            IconName::Sparkles
                        })
                    },
                    move || speech::speech().with(|state| state.busy),
                    || {
                        let _ = speech::generate();
                    },
                    || {
                        speech::speech().with(|state| state.draft().text.len() > SCRIPT_MAX_BYTES)
                            || !speech::can_generate()
                    },
                )),
        )
}

/// 02 · Language & Pacing: the language, the speed, the paragraph pause, the
/// high-fidelity rate and the cross-segment continuity. The browser stands a
/// bare select and a bare range on a line of the card's text, and the room
/// around them is that line's: the margins say where, as the web measures.
fn language_pacing() -> impl IntoElement {
    let speed = move || f64::from(speech::speech().with(|state| state.draft().speed));
    let pause = move || {
        speech::speech().with(|state| {
            state
                .paragraph_pause_ms
                .trim()
                .parse::<f64>()
                .unwrap_or(0.0)
        })
    };
    view()
        .flex_col()
        .items_start()
        .w_full()
        // `space-y-3` under the name, and the 6.5 the label's line takes more.
        .child(
            view()
                .mt(px(18.5))
                .child(web::field_label("Language (7 supported)")),
        )
        // The select stands under the label's line, 24 tall in the browser,
        // which holds its 16.5 of words 7 under its top: half a point under
        // the words here.
        .child(
            view().w_full().mt(px(0.5)).child(web::small_choice(
                move || {
                    let code = speech::speech().with(|state| state.language.clone());
                    Some(SharedString::from(if code.is_empty() {
                        "zh".to_owned()
                    } else {
                        code
                    }))
                },
                speech::INDEX_LANGUAGES
                    .iter()
                    .map(|(code, label)| (SharedString::from(*code), SharedString::from(*label)))
                    .collect(),
                "普通话 (zh)",
                "Language",
                |picked: &SharedString| {
                    let code = picked.to_string();
                    speech::update(move |state| state.language.clone_from(&code));
                },
            )),
        )
        // A name 12 under the select, its range 6 under it (the line's own).
        .child(view().w_full().mt(px(12.0)).child(knob_label(
            11.0,
            "Default Speed",
            ValueTone::Strong,
            move || format!("{:.1}×", speed()),
        )))
        .child(view().w_full().mt(px(6.0)).child(knob_slider(
            "Default Speed",
            speed,
            0.5,
            2.0,
            0.1,
            |next| {
                #[allow(clippy::cast_possible_truncation)] // a speed within 0.5..=2.0
                speech::update(move |state| state.draft_mut().speed = next as f32);
            },
        )))
        // As the web's label: the pause, and the same in seconds. A name
        // after a range stands 12 under its line, which ends 5.5 under it.
        .child(view().w_full().mt(px(17.75)).child(knob_label(
            11.0,
            "Paragraph Pause",
            ValueTone::Strong,
            move || format!("{} ms ({:.1}s)", pause(), pause() / 1000.0),
        )))
        .child(view().w_full().mt(px(6.0)).child(knob_slider(
            "Paragraph Pause",
            pause,
            0.0,
            2000.0,
            100.0,
            |next| speech::update(move |state| state.paragraph_pause_ms = format!("{next:.0}")),
        )))
        // The web's: both on one row, 12 apart and 4 under the range's line
        // (`flex flex-wrap gap-3 pt-1`).
        .child(
            view()
                .w_full()
                .mt(px(20.5))
                .flex_row()
                .flex_wrap()
                .gap_3()
                .child(check_row(
                    "48 kHz Hi-Fi",
                    || speech::speech().with(|state| state.hifi),
                    |on| speech::update(move |state| state.hifi = on),
                ))
                .child(check_row(
                    "Cross-segment continuity",
                    || speech::speech().with(|state| state.continuity),
                    |on| speech::update(move |state| state.continuity = on),
                )),
        )
}

/// 03 · The eight emotions, how strongly they color the voice, and the clip
/// that carries the emotion instead. The browser stands each short range on
/// a line of the card's text, 12.5 over it and 5.5 under: the margins say so.
fn emotion_mixer() -> impl IntoElement {
    let alpha =
        move || speech::speech().with(|state| state.emo_alpha.trim().parse::<f64>().unwrap_or(1.0));
    let emo_name = move || {
        speech::speech().with(|state| {
            state
                .emo_audio
                .as_ref()
                .map_or_else(String::new, ReferenceAudio::label)
        })
    };
    view()
        .flex_col()
        .items_start()
        .w_full()
        // `space-y-2.5` under the name.
        .child(view().w_full().mt(px(10.0)).child(emotion_sliders()))
        // The last range's line ends 5.5 under it, then 10, the hairline and
        // 8 of room (`border-t pt-2`).
        .child(
            view()
                .w_full()
                .mt(px(15.5))
                .border_t_1()
                .border_t_color(palette::border_soft())
                .pt_2()
                .flex_col()
                .items_start()
                .child(view().w_full().child(knob_label(
                    11.0,
                    "Emotion Alpha",
                    ValueTone::Strong,
                    move || format!("{:.2}", alpha()),
                )))
                .child(view().w_full().mt(px(6.0)).child(knob_slider(
                    "Emotion Alpha",
                    alpha,
                    0.0,
                    2.0,
                    0.05,
                    |next| speech::update(move |state| state.emo_alpha = format!("{next:.2}")),
                ))),
        )
        // The range's line again, then `pt-1`.
        .child(
            view()
                .w_full()
                .mt(px(19.5))
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(view().child(when(
                    move || emo_name().is_empty(),
                    move || {
                        web::shaped_button(
                            web::Shape::CompactTall,
                            web::Look::Plain,
                            "Emotion Ref Audio",
                            Some(IconName::Upload),
                            || false,
                            speech::pick_emo_audio,
                        )
                    },
                )))
                .child(when(
                    move || !emo_name().is_empty(),
                    move || {
                        web::shaped_button(
                            web::Shape::CompactTall,
                            web::Look::Plain,
                            "Replace Emo Ref",
                            Some(IconName::Upload),
                            || false,
                            speech::pick_emo_audio,
                        )
                    },
                ))
                .child(when(
                    move || !emo_name().is_empty(),
                    move || {
                        text(move || format!("Emo Ref: {}", emo_name()))
                            .text_size(px(10.0))
                            .font_family(MONO)
                            .text_color(palette::ok())
                    },
                ))
                .child(when(
                    move || !emo_name().is_empty(),
                    move || {
                        button()
                            .on_press(speech::drop_emo_audio)
                            .accessibility_label("Clear the emotion reference")
                            .child(
                                text("Clear")
                                    .text_size(px(10.0))
                                    .text_color(palette::danger()),
                            )
                    },
                )),
        )
}

/// 04 · Advanced Sampling: the temperature, the top-k, the seed, and the
/// deterministic decoding; a `details` on the web, shut until opened.
fn advanced_sampling_card() -> impl IntoElement {
    view()
        .flex_col()
        .p_3()
        .rounded(px(16.0))
        .border_1()
        .border_color(palette::border())
        .bg(palette::card())
        .child(
            button()
                .on_press(speech::toggle_index_advanced)
                .accessibility_label("04 · Advanced Sampling")
                .w_full()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    text("04 · Advanced Sampling")
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette::text_body()),
                )
                .child(
                    icon()
                        .name(IconName::ChevronDown)
                        .size(14.0)
                        .tint(move || Tint::from(palette::text_muted())),
                ),
        )
        .child(when(
            move || speech::speech().with(|state| state.index_advanced_open),
            advanced_sampling_body,
        ))
}

fn advanced_sampling_body() -> impl IntoElement {
    let temperature = move || {
        speech::speech().with(|state| {
            state
                .draft()
                .temperature
                .trim()
                .parse::<f64>()
                .unwrap_or(0.8)
        })
    };
    view()
        .w_full()
        .flex_col()
        .gap_2p5()
        .pt_2p5()
        .border_t_1()
        .border_t_color(palette::border_soft())
        .child(knob_label(
            11.0,
            "Temperature",
            ValueTone::Quiet,
            move || format!("{:.2}", temperature()),
        ))
        .child(knob_slider(
            "Temperature",
            temperature,
            0.05,
            2.0,
            0.05,
            |next| {
                speech::update(move |state| {
                    state.draft_mut().temperature = format!("{next:.2}");
                });
            },
        ))
        .child(web::small_field(
            speech::speech,
            "Top-K",
            false,
            |state| state.top_k.clone(),
            |state, value| state.top_k = value,
        ))
        .child(
            view()
                .flex_col()
                .gap_1()
                .items_start()
                .child(web::field_label("Seed"))
                .child(web::small_field(
                    speech::speech,
                    "Random",
                    false,
                    |state| state.draft().seed.clone(),
                    |state, value| state.draft_mut().seed = value,
                )),
        )
        .child(check_row(
            "Deterministic greedy decoding",
            || speech::speech().with(|state| state.greedy),
            |on| speech::update(move |state| state.greedy = on),
        ))
}

/// The page's head: the icon, the title, the line under it following the
/// engine, and the engine switch.
fn header() -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_3()
        .h(px(48.0))
        .flex_shrink_0()
        .px_5()
        .border_b_1()
        .border_b_color(palette::border())
        .bg(palette::card().opacity(0.85))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_3()
                .child(web::head_icon(IconName::AudioLines, 32.0, 16.0, 0.15))
                .child(
                    view()
                        .flex_col()
                        .items_start()
                        .child(web::heading(
                            text("Speech Studio")
                                .text_size(px(16.0))
                                .font_family(crate::ui::parts::SERIF)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(palette::text()),
                        ))
                        .child(
                            text(move || {
                                SharedString::from(engine_subtitle(
                                    speech::speech().with(|state| state.engine),
                                ))
                            })
                            .text_size(px(11.0))
                            .text_color(palette::text_muted()),
                        ),
                ),
        )
        .child(engine_switch())
}

/// What the head says under its title of the engine shown, as the web's
/// one line does.
fn engine_subtitle(engine: TtsEngine) -> &'static str {
    match engine {
        TtsEngine::IndexTts => {
            "IndexTTS-2.5 · Director scripts [[emo=...]], DeepSeek pacing & live streaming audition"
        }
        TtsEngine::F5Tts => {
            "F5-TTS v1 · Pure-Rust BF16 NAX faster-than-real-time bilingual TTS & hot-swappable \
             LoRA voices"
        }
        TtsEngine::VoxCpm => {
            "VoxCPM2 · 48 kHz streaming TTS, 3-step voice cloning & LoRA recording studio"
        }
    }
}

/// `VoxCPM2`, `IndexTTS-2.5` or `F5-TTS`, as the web Studio's segmented
/// switch: the chosen engine on a white segment of the tan track.
fn engine_switch() -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_0p5()
        .rounded(px(12.0))
        .border_1()
        .border_color(palette::border())
        .bg(move || AdaptiveColor::rgb(0x00F5_F3EC, 0x0014_1413))
        .p_0p5()
        .children(TtsEngine::ALL.into_iter().map(|engine| {
            let on = move || speech::speech().with(|state| state.engine) == engine;
            button()
                .on_press(move || speech::select_engine(engine))
                .accessibility_label(engine.label())
                .flex_row()
                .items_center()
                .gap_1p5()
                .px_3()
                .py_1()
                .rounded(px(8.0))
                .style_when(on, |style| {
                    style.bg(AdaptiveColor::rgb(0x00FF_FFFF, 0x0026_2624))
                })
                .child(
                    icon()
                        .name(match engine {
                            TtsEngine::VoxCpm => IconName::AudioLines,
                            TtsEngine::IndexTts => IconName::Sparkles,
                            TtsEngine::F5Tts => IconName::Cpu,
                        })
                        .size(14.0)
                        .tint(move || {
                            Tint::from(if on() {
                                palette::text()
                            } else {
                                palette::text_muted()
                            })
                        }),
                )
                .child(
                    text(engine.label())
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette::text),
                )
                // The model's id, as the web's switch shows it when the
                // server lists one.
                .child(when(
                    move || engine.listed_id().is_some(),
                    move || {
                        text(move || SharedString::from(format!("({})", engine.id())))
                            .text_size(px(10.0))
                            .font_family(MONO)
                            .text_color(palette::text_subtle)
                    },
                ))
        }))
}

/// A stage of the page: pressed to show it; the one shown in the brand's
/// fill, as the web Studio's sub-navigation tabs.
fn stage_tab(
    label: &'static str,
    glyph: IconName,
    stage: Signal<Stage>,
    it: Stage,
    note: Option<impl Fn() -> String + 'static>,
) -> impl IntoElement {
    let note = note.map(Rc::new);
    let noted = note.clone();
    button()
        .on_press(move || stage.set(it))
        .accessibility_label(label)
        .flex_row()
        .items_center()
        .gap_1p5()
        .px_3()
        .py_1()
        .rounded(px(8.0))
        .style_when(move || stage.get() == it, |s| s.bg(palette::accent()))
        .child(icon().name(glyph).size(14.0).tint(move || {
            Tint::from(if stage.get() == it {
                palette::on_accent()
            } else {
                palette::text_muted()
            })
        }))
        .child(
            text(label)
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || {
                    if stage.get() == it {
                        palette::on_accent()
                    } else {
                        palette::text_muted()
                    }
                }),
        )
        // What the tab counts, as the web's "Voice Cloning (1)" and "LoRA
        // Recording Studio (3/12)": whenever there is something to say.
        .child(when(
            move || noted.as_ref().is_some_and(|note| !note().is_empty()),
            move || {
                let note = note.clone();
                text(move || {
                    let shown = note.clone().map_or_default(|note| note());
                    format!("({shown})")
                })
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || {
                    if stage.get() == it {
                        palette::on_accent()
                    } else {
                        palette::text_muted()
                    }
                })
            },
        ))
}

// --- The voice, the speed, the pitch and the tone ------------------------------

/// The left column: the voice (cloned, or a design preset), then the speed,
/// the pitch and the tone, then the advanced settings.
fn voice_and_tone(stage: Signal<Stage>) -> impl IntoElement {
    // The web's first track is `minmax(380px, 460px)`: 460 wherever the two
    // columns stand side by side.
    view()
        .w(px(460.0))
        .flex_shrink_0()
        .flex_col()
        .min_h_0()
        .bg(move || AdaptiveColor::rgb(0x00F5_F3EC, 0x0018_1816).opacity(0.6))
        .border_r_1()
        .border_r_color(palette::border())
        .child(
            scroll().flex_1().child(
                view()
                    .flex_col()
                    .gap_4()
                    .p_4()
                    .child(choose_voice(stage))
                    .child(speed_pitch_tone())
                    .child(advanced_settings()),
            ),
        )
}

/// A section's name, as the web Studio's `text-xs font-semibold`: 12 points,
/// semibold, in the foreground.
fn section_label(label: impl Fn() -> String + 'static) -> impl IntoElement {
    text(move || SharedString::from(label()))
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(move || theme().foreground)
}

/// A small caps label under a section (`MY CLONED VOICES`): the web's
/// `text-[10px] font-medium tracking-wider uppercase`, in the muted color.
fn small_caps(label: impl Fn() -> String + 'static) -> impl IntoElement {
    // The web's: `text-[10px] font-medium tracking-wider uppercase`.
    text(move || SharedString::from(label()))
        .text_size(px(10.0))
        .letter_spacing(px(0.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(move || theme().muted_foreground)
}

/// The Choose Voice section: for `VoxCPM` the cloned voices and then the
/// design presets; for `IndexTTS` the web Studio's "01 · Speaker Voice":
/// its `.itts_voice` profiles and the zero-shot reference `WAV`.
fn choose_voice(stage: Signal<Stage>) -> impl IntoElement {
    vox_choose_voice(stage)
}

/// The registered `.itts_voice` profiles in a select, as the web's card
/// has them, with the chosen one's reference under it; or the web's word that
/// there are none.
fn speaker_voice_body() -> impl IntoElement {
    dynamic(move || {
        let voices: Voices = speech::voices().get();
        if voices.indextts_voices.is_empty() {
            // The web's word in its box: `rounded-lg bg-[#FAF9F5] p-2
            // text-[11px]`.
            return view()
                .w_full()
                .rounded(px(8.0))
                .bg(palette::inner())
                .p_2()
                .child(
                    text(
                        "No `.itts_voice` profiles found. Upload a reference WAV below for \
                         zero-shot synthesis.",
                    )
                    .text_size(px(11.0))
                    .text_color(move || theme().muted_foreground),
                )
                .into_element();
        }
        let items: Vec<(SharedString, SharedString)> = voices
            .indextts_voices
            .iter()
            .map(|voice| {
                let title = voice.duration_secs.map_or_else(
                    || voice.id.clone(),
                    |secs| format!("{} ({secs:.1}s)", voice.id),
                );
                (
                    SharedString::from(voice.id.clone()),
                    SharedString::from(title),
                )
            })
            .collect();
        let chosen = voices
            .indextts_voices
            .iter()
            .find(|voice| {
                speech::speech()
                    .with(|state| state.index_voice.as_deref() == Some(voice.id.as_str()))
            })
            .and_then(|voice| voice.duration_secs);
        view()
            .flex_col()
            .gap_2()
            .items_start()
            .w_full()
            .child(web::small_choice(
                move || {
                    speech::speech()
                        .with(|state| state.index_voice.clone())
                        .map(SharedString::from)
                },
                items,
                "",
                "Voice",
                |picked: &SharedString| speech::pick_index_voice(picked),
            ))
            .child(when(
                move || chosen.is_some(),
                move || {
                    text(format!(
                        "Ref audio {:.1}s · registered .itts_voice",
                        chosen.unwrap_or_default()
                    ))
                    .text_size(px(10.0))
                    .font_family(MONO)
                    .text_color(palette::text_muted())
                },
            ))
            .into_element()
    })
}

/// The zero-shot reference `WAV`, as the web's: chosen, replaced, cleared,
/// and named while it stands in for a voice.
fn zero_shot_reference() -> impl IntoElement {
    let has = move || speech::speech().with(|state| state.index_ref_audio.is_some());
    view()
        .flex_col()
        .gap_1()
        .items_start()
        .pt_1()
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(
                    button()
                        .on_press(speech::pick_index_reference_audio)
                        .accessibility_label("Zero-shot Ref WAV")
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .px_2p5()
                        .py_1()
                        .rounded(px(8.0))
                        .border_1()
                        .border_color(palette::border())
                        .bg(palette::inner())
                        .child(
                            icon()
                                .name(IconName::Upload)
                                .size(12.0)
                                .tint(move || Tint::from(palette::text())),
                        )
                        .child(
                            text(move || {
                                if has() {
                                    "Replace Ref WAV"
                                } else {
                                    "Zero-shot Ref WAV"
                                }
                            })
                            .text_size(px(11.0))
                            .text_color(palette::text()),
                        ),
                )
                .child(when(has, || {
                    button()
                        .on_press(speech::drop_index_reference_audio)
                        .accessibility_label("Clear the reference WAV")
                        .child(
                            text("Clear")
                                .text_size(px(10.0))
                                .text_color(palette::danger()),
                        )
                })),
        )
        .child(when(has, move || {
            text(move || {
                format!(
                    "Using: {}",
                    speech::speech().with(|state| {
                        state
                            .index_ref_audio
                            .as_ref()
                            .map_or_else(String::new, ReferenceAudio::label)
                    })
                )
            })
            .text_size(px(10.0))
            .font_family(crate::ui::parts::MONO)
            .text_color(palette::ok())
        }))
}

/// The `VoxCPM` voice: the cloned voices, then the built-in design presets.
fn vox_choose_voice(stage: Signal<Stage>) -> impl IntoElement {
    view()
        .flex_col()
        // The web's `space-y-2.5`.
        .gap_2p5()
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(section_label(|| "1. Choose Voice".to_owned()))
                .child(
                    button()
                        .on_press(move || stage.set(Stage::Clone))
                        .accessibility_label("Clone a new voice")
                        .active(|s| s.opacity(0.6))
                        .child(
                            text("+ Clone new voice")
                                .text_size(px(11.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(palette::accent()),
                        ),
                ),
        )
        .child(cloned_voices())
        .child(design_presets())
}

/// MY CLONED VOICES: two across, as the web's grid, each with a way to hear
/// it or drop it; none saved, nothing is shown (as the web Studio's column).
fn cloned_voices() -> impl IntoElement {
    dynamic(move || {
        let voices = speech::voices().get();
        if voices.voices.is_empty() {
            return view().into_element();
        }
        let chosen = speech::speech().with(|state| state.voice.clone());
        // Two to a row; a lone card on the last row keeps its width.
        let mut rows = view().flex_col().gap_1p5().w_full();
        for pair in voices.voices.chunks(2) {
            let mut row = view().flex_row().gap_1p5().w_full();
            for voice in pair {
                let on = chosen == VoiceChoice::Saved(voice.name.clone());
                row = row.child(cloned_voice_card(voice, on));
            }
            if pair.len() == 1 {
                row = row.child(view().flex_1());
            }
            rows = rows.child(row);
        }
        // The web's `space-y-1.5` between the name and the cards.
        view()
            .flex_col()
            .gap_1p5()
            .items_start()
            .child(small_caps(|| "MY CLONED VOICES".to_owned()))
            .child(rows)
            .into_element()
    })
}

/// A cloned voice as the web's card: its name and how it was cloned, and at
/// its right the way to hear it and the way to drop it; lit while chosen.
fn cloned_voice_card(voice: &SavedVoice, on: bool) -> impl IntoElement {
    let name = Rc::new(voice.name.clone());
    let shown = voice
        .description
        .clone()
        .filter(|description| !description.is_empty())
        .unwrap_or_else(|| voice.name.clone());
    let kind = format!(
        "{}{}",
        if voice.has_prompt_audio {
            "Hi-Fi Clone"
        } else {
            "Fast Clone"
        },
        voice
            .duration_secs
            .map_or_else(String::new, |secs| format!(" · {secs:.1}s"))
    );
    let pick = name.clone();
    let preview = name.clone();
    let label = format!("Voice {name}");
    let delete = name.clone();
    button()
        .on_press(move || speech::pick_voice(&format!("voice:{pick}")))
        .accessibility_label(label)
        .flex_1()
        .min_w_0()
        .flex_row()
        .items_center()
        // The web's card: `gap-1`, so a name as long as "Recommended HiFi"
        // keeps whole at the web's own card width.
        .gap_1()
        .px_2p5()
        .py_2()
        .rounded(px(12.0))
        .border_1()
        .border_color(move || {
            if on {
                palette::accent()
            } else {
                palette::border()
            }
        })
        .style_when(on, |style| style.bg(palette::accent().opacity(0.12)))
        .style_when(move || !on, |style| style.bg(palette::card()))
        .child(
            icon()
                .name(IconName::WarmSpark)
                .size(12.0)
                .tint(move || Tint::from(palette::accent())),
        )
        .child(
            view()
                .flex_col()
                .gap_0p5()
                .items_start()
                .flex_1()
                .min_w_0()
                .child(
                    text(shown)
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .number_of_lines(1)
                        .text_color(palette::text()),
                )
                .child(
                    // Under the card's `text-xs`, a line is four thirds of it.
                    text(kind)
                        .text_size(px(9.0))
                        .line_height(px(12.0))
                        .font_family(MONO)
                        .text_color(palette::text_subtle()),
                ),
        )
        .child(when(voice.has_ref_audio, move || {
            let preview = preview.clone();
            card_icon_button(IconName::Play, "Preview the voice", move || {
                speech::preview_voice(&preview);
            })
        }))
        .child(card_icon_button(
            IconName::Trash,
            "Delete the voice",
            move || {
                speech::delete_voice(&delete);
            },
        ))
}

/// BUILT-IN VOICE DESIGN PRESETS as cards, two across; the default voice first.
fn design_presets() -> impl IntoElement {
    // The web's `space-y-1.5` between the name and the cards.
    view()
        .flex_col()
        .gap_1p5()
        .items_start()
        .child(small_caps(|| "BUILT-IN VOICE DESIGN PRESETS".to_owned()))
        // Made again only as the voices or the one chosen change, not as
        // the page's state moves (a script typed, a clip streaming).
        .child({
            let listed = computed(move || {
                (
                    speech::voices().get(),
                    speech::speech().with(|state| state.voice.clone()),
                )
            });
            dynamic(move || {
                let (voices, chosen) = listed.get();
                let mut cards: Vec<(String, String, String, bool)> = vec![(
                    "default".to_owned(),
                    "Default Natural".to_owned(),
                    "Base VoxCPM2 voice".to_owned(),
                    chosen == VoiceChoice::Default,
                )];
                for preset in &voices.presets {
                    cards.push((
                        format!("preset:{}", preset.id),
                        preset.label.clone(),
                        preset
                            .label_zh
                            .clone()
                            .unwrap_or_else(|| preset.category.clone()),
                        chosen == VoiceChoice::Preset(preset.id.clone()),
                    ));
                }
                voice_card_grid(cards)
            })
        })
}

/// Voice cards two across: the value picked on press, its name, a line under,
/// and whether it is the one chosen. The web's card: 8 above and under, a
/// 12-point name over a 10-point line, 6 between the cards.
#[allow(
    clippy::needless_pass_by_value,
    reason = "the cards are consumed into the rows, and a borrow would tie the view to it"
)]
fn voice_card_grid(cards: Vec<(String, String, String, bool)>) -> impl IntoElement {
    let mut rows = view().flex_col().gap(px(6.0)).w_full();
    for pair in cards.chunks(2) {
        let mut row = view().flex_row().gap(px(6.0)).w_full();
        for (value, label, sub, on) in pair {
            let value = value.clone();
            let label = label.clone();
            let sub = sub.clone();
            let on = *on;
            row = row.child(
                button()
                    .on_press(move || speech::pick_voice(&value))
                    .accessibility_label(format!("Voice {label}"))
                    .flex_col()
                    .items_start()
                    .w_full()
                    .min_w_0()
                    .flex_1()
                    // `p-2` round a 10-point line the browser draws a third
                    // short of 14, which the client rounds up: the card's
                    // room gives the third back, 47 and a third in all.
                    .py(px(8.0 - 1.0 / 6.0))
                    .px(px(10.0))
                    .rounded(px(12.0))
                    .border_1()
                    .border_color(move || if on { theme().primary } else { theme().border })
                    .style_when(on, |style| style.bg(theme().primary.opacity(0.12)))
                    .bg(move || theme().card)
                    .child(
                        text(label.clone())
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .number_of_lines(1)
                            .text_color(move || theme().foreground),
                    )
                    .child(
                        // Under the card's `text-xs`, a line is four thirds of it.
                        text(sub.clone())
                            .text_size(px(10.0))
                            .line_height(px(40.0 / 3.0))
                            .number_of_lines(1)
                            .text_color(move || theme().muted_foreground),
                    ),
            );
        }
        rows = rows.child(row);
    }
    rows
}
/// Speed, Pitch & Tone (the web's step 2): the speed with its chips and
/// the pitch kept, the pitch shift with its chips, and the tone as chips.
fn speed_pitch_tone() -> impl IntoElement {
    view()
        .flex_col()
        .gap_3()
        .p_3p5()
        .rounded(move || theme().radius)
        .bg(move || theme().card)
        .border_1()
        .border_color(move || theme().border)
        .child(section_label(|| "2. Speed, Pitch & Tone".to_owned()))
        .child(speed_block())
        .child(pitch_block())
        .child(
            view()
                .flex_col()
                .items_start()
                .gap_1p5()
                .child(
                    text("Tone / Speaking Style")
                        .text_xs()
                        .text_color(palette::text_body),
                )
                .child(tone_chips()),
        )
        .child(when(
            move || speech::speech().with(|state| state.engine) == TtsEngine::IndexTts,
            || {
                view()
                    .flex_col()
                    .gap_1()
                    .items_start()
                    .child(web::field_label("Language"))
                    .child(web::small_choice(
                        move || {
                            let code = speech::speech().with(|state| state.language.clone());
                            let code = if code.is_empty() {
                                "zh".to_owned()
                            } else {
                                code
                            };
                            Some(SharedString::from(code))
                        },
                        speech::INDEX_LANGUAGES
                            .iter()
                            .map(|(code, label)| {
                                (SharedString::from(*code), SharedString::from(*label))
                            })
                            .collect(),
                        "普通话 (zh)",
                        "Language",
                        |picked: &SharedString| {
                            let code = picked.to_string();
                            speech::update(move |state| state.language.clone_from(&code));
                        },
                    ))
            },
        ))
}

/// How a knob's figure reads: the web's `font-mono font-semibold` in the
/// foreground, or plain monospace in the muted color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ValueTone {
    /// Semibold, in the foreground.
    Strong,
    /// Plain, in the muted color.
    Quiet,
}

/// A knob's name with its value at its right, as the web Studio shows a
/// slider's: `size` points. A 12-point name is the `VoxCPM` column's
/// (`Speed`, in the body color); a smaller one is the `IndexTTS` cards'
/// (muted).
fn knob_label(
    size: f32,
    name: &'static str,
    tone: ValueTone,
    value: impl Fn() -> String + 'static,
) -> impl IntoElement {
    let name_color = move || {
        if size >= 12.0 {
            palette::text_body()
        } else {
            palette::text_muted()
        }
    };
    let value_color = move || {
        if tone == ValueTone::Strong {
            palette::text()
        } else {
            palette::text_muted()
        }
    };
    view()
        .flex_row()
        .items_center()
        .justify_between()
        // A 12-point name is the web's `text-xs`, on its own 16-point line.
        .child(
            text(name)
                .when(size >= 12.0, nsh_core::element::Styled::text_xs)
                .when(size < 12.0, |text| text.text_size(px(size)))
                .text_color(name_color),
        )
        .child(
            text(value)
                .when(size >= 12.0, nsh_core::element::Styled::text_xs)
                .when(size < 12.0, |text| text.text_size(px(size)))
                .font_family(MONO)
                .when(tone == ValueTone::Strong, |text| {
                    text.font_weight(FontWeight::SEMIBOLD)
                })
                .text_color(value_color),
        )
}

/// The speed: the slider, the web's chips, and the pitch kept.
fn speed_block() -> impl IntoElement {
    view()
        .flex_col()
        .gap_1p5()
        .child(knob_label(12.0, "Speed", ValueTone::Strong, move || {
            format!("{:.2}×", speech::speech().with(|state| state.draft().speed))
        }))
        // A bare range stands 2 under the top of its line, which follows
        // its name's at the block's gap of 6.
        .child(view().mt(px(2.0)).child(knob_slider(
            "Speed",
            move || f64::from(speech::speech().with(|state| state.draft().speed)),
            0.5,
            2.0,
            0.05,
            |value| {
                #[allow(clippy::cast_possible_truncation)] // a slider's 0.5..=2.0
                let speed = (value as f32).clamp(0.25, 4.0);
                speech::update(move |state| state.draft_mut().speed = speed);
            },
        )))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_1()
                .child(speed_chip("0.8x", 0.8))
                .child(speed_chip("1x", 1.0))
                .child(speed_chip("1.2x", 1.2))
                .child(speed_chip("1.5x", 1.5))
                .child(view().flex_1())
                .child(check_row(
                    "Preserve pitch",
                    || speech::speech().with(|state| state.preserve_pitch),
                    |on| speech::update(move |state| state.preserve_pitch = on),
                )),
        )
}

/// A speed preset: pressed, the speed is that.
fn speed_chip(label: &'static str, speed: f32) -> impl IntoElement {
    // The web's: `rounded-full px-2 py-0.5 font-mono text-[10px]`.
    snug_chip(
        label,
        true,
        move || (speech::speech().with(|state| state.draft().speed) - speed).abs() < 0.001,
        move || speech::update(move |state| state.draft_mut().speed = speed),
    )
}

/// The pitch shift: the slider and the web's chips.
fn pitch_block() -> impl IntoElement {
    view()
        .flex_col()
        .gap_1p5()
        .child(knob_label(
            12.0,
            "Pitch Shift",
            ValueTone::Strong,
            move || {
                let pitch = speech::speech().with(|state| state.pitch);
                format!("{pitch:+.1} st")
            },
        ))
        .child(view().mt(px(2.0)).child(knob_slider(
            "Pitch shift",
            move || f64::from(speech::speech().with(|state| state.pitch)),
            -4.0,
            4.0,
            0.5,
            |value| {
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                // a slider's -4..=4
                let pitch = value as f32;
                speech::update(move |state| state.pitch = pitch);
            },
        )))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_1()
                .child(pitch_chip("Deep -2", -2.0))
                .child(pitch_chip("Warm -1", -1.0))
                .child(pitch_chip("Original 0", 0.0))
                .child(pitch_chip("Bright +1", 1.0))
                .child(pitch_chip("Higher +2", 2.0)),
        )
}

/// A knob's slider: the web Studio's track with the brand's thumb.
fn knob_slider(
    label: &'static str,
    value: impl Fn() -> f64 + 'static,
    min: f64,
    max: f64,
    step: f64,
    set: impl Fn(f64) + 'static,
) -> impl IntoElement {
    controls::track_slider(label, value, min, max, step, set, || false)
}

/// A pitch preset: pressed, the pitch is that many semitones.
fn pitch_chip(label: &'static str, semitones: f32) -> impl IntoElement {
    // The web's: `rounded-full px-2 py-0.5 text-[10px]`.
    snug_chip(
        label,
        false,
        move || (speech::speech().with(|state| state.pitch) - semitones).abs() < 0.001,
        move || speech::update(move |state| state.pitch = semitones),
    )
}

/// The tone presets as chips, the one whose instruction fills the field lit.
fn tone_chips() -> impl IntoElement {
    view()
        .flex_col()
        .gap_1p5()
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_1()
                .children(TONE_PRESETS.iter().map(|(id, label, _)| {
                    small_chip(
                        label,
                        {
                            let id = *id;
                            move || speech::speech().with(|state| state.tone == id)
                        },
                        move || speech::pick_tone(id),
                    )
                })),
        )
        // The custom instruction, under the chips while `Custom…` is chosen.
        .child(when(
            move || speech::speech().with(|state| state.tone == "__custom__"),
            || {
                web::small_field(
                    speech::speech,
                    "Custom voice-design style instruction…",
                    false,
                    |state| state.custom_instruct.clone(),
                    |state, value| state.custom_instruct = value,
                )
            },
        ))
}

/// Advanced Synthesis Settings, shut until opened.
fn advanced_settings() -> impl IntoElement {
    view()
        .flex_col()
        .gap_2()
        .child(
            button()
                .on_press(move || speech::update(|state| state.advanced = !state.advanced))
                .accessibility_label("Advanced synthesis settings")
                .w_full()
                .flex_row()
                .items_center()
                .justify_between()
                .px_4()
                .py_3()
                .rounded(move || theme().radius)
                .border_1()
                .border_color(move || theme().border)
                .bg(move || theme().card)
                .child(
                    text("Advanced Synthesis Settings")
                        .text_sm()
                        .text_color(move || theme().foreground),
                )
                // As the web's summary, open or shut: the steps and the scale.
                .child(
                    text(move || {
                        let steps = speech::speech().with(|state| state.steps.clone());
                        let cfg = speech::speech().with(|state| state.cfg.clone());
                        let cfg = cfg.trim().parse::<f64>().unwrap_or(2.0);
                        format!("{steps} steps · CFG {cfg:.1}")
                    })
                    .font_family(MONO)
                    .text_size(px(10.0))
                    .text_color(move || theme().muted_foreground),
                ),
        )
        .child(when(
            move || speech::speech().with(|state| state.advanced),
            advanced,
        ))
}

// --- The text, the clip and the clips ------------------------------------------

/// Enter Text & Synthesize (the web's step 3): the samples, the text, and
/// the two ways to say it, each inert while it would do nothing.
fn synthesize_card() -> impl IntoElement {
    view()
        .flex_col()
        .gap_3()
        .p_4()
        .rounded(move || theme().radius)
        .bg(move || theme().card)
        .border_1()
        .border_color(move || theme().border)
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .child(section_label(|| "3. Enter Text & Synthesize".to_owned()))
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap_1p5()
                        .child(sample_texts())
                        .child(
                            text(move || {
                                let chars = speech::speech()
                                    .with(|state| state.draft().text.chars().count());
                                format!("{chars} chars · ⌘+Enter")
                            })
                            .text_size(px(10.0))
                            .font_family(MONO)
                            .text_color(move || theme().muted_foreground),
                        ),
                ),
        )
        // A bare `<textarea>` stands on a line of the card's text in the
        // browser, which leaves 6 under it.
        .child(
            web::takes_page_shortcut(area(
                speech::speech,
                "Type text to speak in Chinese, English, or mixed…",
                AreaStyle::PROSE,
                6,
                |state| state.draft().text.clone(),
                |state, value| state.draft_mut().text = value,
            ))
            .mb(px(6.0)),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(web::accent_button_working(
                    web::Shape::PageAction,
                    "Speak Now (Live Stream)",
                    Some(IconName::Radio),
                    move || speech::speech().with(|state| state.busy && state.streaming),
                    || {
                        let _ = speech::generate_live();
                    },
                    || !speech::can_generate(),
                ))
                .child(web::border_button_working(
                    web::Shape::PageAction,
                    "Generate & Save WAV",
                    Some(IconName::Sparkles),
                    move || speech::speech().with(|state| state.busy && !state.streaming),
                    || {
                        let _ = speech::generate_saved();
                    },
                    || !speech::can_generate(),
                ))
                .child(when(
                    move || speech::speech().with(|state| state.busy),
                    || web::danger_button("Stop", Some(IconName::Square), speech::stop),
                ))
                .child(when(
                    move || speech::speech().with(|state| state.note.is_some()),
                    || {
                        text(move || {
                            SharedString::from(
                                speech::speech()
                                    .with(|state| state.note.clone().unwrap_or_default()),
                            )
                        })
                        .text_size(px(11.0))
                        .font_family(MONO)
                        // The web's `ml-auto`: at the row's right end, and at
                        // the right of the line it wraps to when it must.
                        .ml(Length::Auto)
                        .text_color(palette::text_muted())
                    },
                )),
        )
}

/// The web Studio's inline control quick-insert chips: pressed, the snippet
/// goes in at the script's caret (in place of what it selected), and the
/// caret rests after it.
fn director_snippets(script: ElementRef) -> impl IntoElement {
    view()
        .flex_row()
        .flex_wrap()
        .gap_1()
        .children(
            speech::DIRECTOR_SNIPPETS
                .into_iter()
                .map(|(label, insert)| {
                    button()
                        .on_press(move || {
                            script.insert_text(insert);
                            script.focus();
                        })
                        .accessibility_label(label)
                        .rounded(px(6.0))
                        .border_1()
                        .border_color(palette::border())
                        .bg(palette::inner())
                        .px_2()
                        .py_0p5()
                        .active(|s| s.bg(palette::track()))
                        .child(
                            text(label)
                                .text_size(px(10.0))
                                .font_family(MONO)
                                .text_color(palette::text_body()),
                        )
                }),
        )
}

/// The collapsible inline control reference: the syntax and what it does.
fn cheatsheet() -> impl IntoElement {
    view()
        .flex_col()
        .rounded(px(12.0))
        .border_1()
        .border_color(palette::border_soft())
        .bg(palette::inner())
        .px_3()
        .py_2()
        .child(
            button()
                .on_press(speech::toggle_cheatsheet)
                .accessibility_label("Inline Control Syntax Cheatsheet")
                .w_full()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    text("Inline Control Syntax Cheatsheet")
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette::text_body()),
                )
                .child(
                    icon()
                        .name(move || {
                            if speech::speech().with(|state| state.cheatsheet_open) {
                                IconName::ChevronUp
                            } else {
                                IconName::ChevronDown
                            }
                        })
                        .size(14.0)
                        .tint(move || Tint::from(palette::text_body())),
                ),
        )
        .child(when(
            move || speech::speech().with(|state| state.cheatsheet_open),
            || {
                // The web's `grid grid-cols-2 gap-1.5`: two entries to a row.
                view()
                    .flex_col()
                    .gap(px(6.0))
                    .mt_2()
                    .pt_2()
                    .border_t_1()
                    .border_t_color(palette::border())
                    .children(speech::DIRECTOR_REFERENCE.chunks(2).map(|pair| {
                        view().flex_row().gap(px(6.0)).children(pair.iter().map(
                            |(syntax, what)| {
                                view()
                                    .flex_row()
                                    .items_baseline()
                                    .gap_1()
                                    .flex_wrap()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        text(*syntax)
                                            .text_size(px(10.0))
                                            .font_family(MONO)
                                            .text_color(palette::text_body()),
                                    )
                                    .child(
                                        text(format!("— {}", *what))
                                            .text_size(px(10.0))
                                            .text_color(palette::text_muted()),
                                    )
                            },
                        ))
                    }))
            },
        ))
}

fn output_audio(with_cli: bool) -> impl IntoElement {
    let clip = move || speech::speech().with(|state| state.latest.clone());
    let has_clip = move || clip().is_some();
    let clip_id = move || clip().map_or_else(String::new, |clip| clip.id);
    // What the player is asked for, by the name the system's media controls
    // give it; none while there is no clip.
    let played = move || {
        clip().map_or_else(
            || Clip::again("", ""),
            |clip| Clip::new(&clip.id, clip.url(), &clip.title),
        )
    };
    let wave_opacity = move || if has_clip() { 1.0_f32 } else { 0.4_f32 };
    view()
        .flex_col()
        .gap(px(if with_cli { 12.0 } else { 10.0 }))
        .p_4()
        .rounded(px(16.0))
        .bg(palette::card())
        .border_1()
        .border_color(palette::border())
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(section_label(move || {
                            if with_cli {
                                "Output Audio"
                            } else {
                                "Generated Audio"
                            }
                            .to_owned()
                        }))
                        // The web's summary line: what the clip cost.
                        .child(when(
                            move || speech::speech().with(|state| state.summary.is_some()),
                            move || {
                                text(move || {
                                    speech::speech()
                                        .with(|state| state.summary.clone().unwrap_or_default())
                                })
                                .text_size(px(10.0))
                                .font_family(MONO)
                                .text_color(palette::text_muted())
                            },
                        )),
                )
                .child(when(
                    move || speech::speech().with(|state| state.telemetry.is_some()),
                    telemetry_pills,
                )),
        )
        .child(view().opacity(wave_opacity).child(waveform(
            76.0,
            move || speech::speech().with(|state| state.peaks.clone()),
            move || fraction_of(&clip_id()),
            // A press seeks only where there is a clip, as the web's player
            // ignores clicks while it has no source.
            move |fraction: f32| {
                if has_clip() {
                    seek_to(&played(), fraction);
                }
            },
        )))
        // The web's player keeps 8 between its wave and its controls, and 4
        // more over the row of them: the card's gap under VoxCPM (12) is
        // that room itself, and IndexTTS's (10) 2 short of it.
        .child(
            view()
                .pt(px(if with_cli { 0.0 } else { 2.0 }))
                .child(output_controls(
                    has_clip,
                    played,
                    // The clip's own length, before the player has loaded it.
                    move || clip().and_then(|clip| clip.duration_ms).map(length_ms),
                    // The web's download: `WAV` under `VoxCPM`, `Download WAV`
                    // under `IndexTTS`; and its Clone This Voice under `VoxCPM`.
                    Some(save_buttons(with_cli, has_clip)),
                )),
        )
        .child(when(move || with_cli, cli_box))
}

/// A count of milliseconds as the player measures it.
pub(crate) fn length_ms(ms: u64) -> f64 {
    f64::from(u32::try_from(ms).unwrap_or(u32::MAX))
}

/// The row under a waveform, as the web Studio's player draws it: play or
/// pause, restart, the time, then the page's own `trailing` buttons at the
/// right end.
pub(crate) fn output_controls(
    has_clip: impl Fn() -> bool + Copy + 'static,
    clip: impl Fn() -> Clip + Copy + 'static,
    clip_duration: impl Fn() -> Option<f64> + Copy + 'static,
    trailing: Option<AnyElement>,
) -> impl IntoElement {
    let playing = move || {
        let id = clip().id().to_owned();
        is_playing(&id)
    };
    let no_clip = move || !has_clip();
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(
            button()
                .on_press(move || crate::audio::playback::toggle(&clip()))
                .disabled(no_clip)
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
                    text(move || SharedString::from(if playing() { "Pause" } else { "Play" }))
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette::on_accent),
                ),
        )
        .child(icon_ghost(
            IconName::RotateCcw,
            "Restart",
            move || restart(&clip()),
            no_clip,
        ))
        .child(text_mono(
            move || {
                let id = clip().id().to_owned();
                SharedString::from(timecode_known(&id, clip_duration()))
            },
            12.0,
            palette::text_muted,
        ))
        .child(view().flex_1())
        .children(trailing)
}

/// What follows the time in the player's row: `VoxCPM`'s Clone This Voice
/// while the clip made last can be cloned, and the WAV's download.
fn save_buttons(with_cli: bool, has_clip: impl Fn() -> bool + Copy + 'static) -> AnyElement {
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(when(speech::can_clone_latest, move || {
            web::shaped_button(
                web::Shape::CompactText,
                web::Look::Tint,
                "Clone This Voice",
                Some(IconName::Sparkles),
                || false,
                speech::clone_latest,
            )
        }))
        .child(when(has_clip, move || {
            web::border_button(
                if with_cli { "WAV" } else { "Download WAV" },
                Some(IconName::Download),
                speech::save_latest,
                || false,
            )
        }))
        .into_element()
}

/// What the `VoxCPM` clip made last cost, as the web's pills say it: the time
/// to its first audio, the realtime factor, how long it is, the memory.
fn telemetry_pills() -> impl IntoElement {
    let telemetry = move || speech::speech().with(|state| state.telemetry.clone());
    let pill = |shown: fn(VoxTelemetry) -> Option<String>, accent: bool| {
        view().child(when(
            move || telemetry().and_then(shown).is_some(),
            move || {
                view()
                    .px_2()
                    .py_0p5()
                    .rounded(px(4.0))
                    .bg(move || {
                        if accent {
                            palette::accent().opacity(0.12)
                        } else {
                            palette::inner()
                        }
                    })
                    .child(
                        text(move || telemetry().and_then(shown).unwrap_or_default())
                            .text_size(px(10.0))
                            .font_family(MONO)
                            .text_color(move || {
                                if accent {
                                    palette::accent()
                                } else {
                                    palette::text_muted()
                                }
                            }),
                    )
            },
        ))
    };
    let first = |t: VoxTelemetry| t.ttfa_ms.map(|ms| format!("TTFA {ms}ms"));
    let rate = |t: VoxTelemetry| t.rtf.map(|rtf| format!("RTF {rtf}"));
    let long = |t: VoxTelemetry| t.duration_secs;
    let peak = |t: VoxTelemetry| t.peak.map(|peak| format!("Peak {peak}"));
    view()
        .flex_row()
        .flex_wrap()
        .gap_1p5()
        .child(pill(first, true))
        .child(pill(rate, false))
        .child(pill(long, false))
        .child(pill(peak, false))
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
                    move || speech::speech().with(|state| state.copied_cli),
                    speech::copy_cli,
                )),
        )
        // The web's `<code>`: `block overflow-x-auto whitespace-nowrap`, a
        // block that scrolls: the browser's line under its words leaves 6,
        // 22.5 in all.
        .child(
            view()
                .h(px(22.5))
                .child(text_mono(speech::cli_command, 11.0, palette::text_body).number_of_lines(1)),
        )
}

/// The history: the clips the server kept under the engine shown, to play
/// again; the web's word when there are none.
fn clips() -> impl IntoElement {
    let engine = move || speech::speech().with(|state| state.engine);
    view()
        .flex_col()
        .gap(px(10.0))
        .p_4()
        .rounded(px(16.0))
        .bg(palette::card())
        .border_1()
        .border_color(palette::border())
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(section_label(move || {
                    let engine = engine();
                    format!(
                        "{} ({})",
                        speech::history_words(engine).0,
                        speech::clips_for(engine).len()
                    )
                }))
                // The web's refresh: `rounded p-1` round a 14-point glyph.
                .child(
                    button()
                        .on_press(|| crate::store::media::root_spawn(speech::load_clips()))
                        .accessibility_label("Refresh the history")
                        .p_1()
                        .rounded(px(4.0))
                        .active(|s| s.bg(move || theme().accent))
                        .child(
                            icon()
                                .name(IconName::Refresh)
                                .size(14.0)
                                .tint(move || Tint::from(palette::text_muted())),
                        ),
                ),
        )
        .child(when(
            move || speech::clips_for(engine()).is_empty(),
            move || {
                text(speech::history_words(engine()).1)
                    .text_xs()
                    .text_color(palette::text_subtle())
            },
        ))
        .child(when(
            move || !speech::clips_for(engine()).is_empty(),
            move || {
                view().flex_col().gap_2().child(each(
                    || {
                        speech::history_for(speech::speech().with(|state| state.engine))
                            .into_iter()
                            .map(|clip| clip.id)
                            .collect::<Vec<_>>()
                    },
                    Clone::clone,
                    |id, _| clip_row(id),
                ))
            },
        ))
}

fn clip_row(id: ReadSignal<String>) -> impl IntoElement {
    let clip = move || {
        speech::speech().with(|state| state.clips.iter().find(|clip| clip.id == id.get()).cloned())
    };
    let title = move || clip().map_or_default(|clip| clip.title);
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_2()
        .px_3()
        .py_2()
        .rounded(px(12.0))
        .border_1()
        .border_color(palette::border_soft())
        .bg(palette::inner())
        .child(
            view()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(
                    text(title)
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .number_of_lines(1)
                        .text_color(move || theme().foreground),
                )
                .child(
                    text(move || {
                        clip().map_or_default(|clip| {
                            // The web's row: the file's size, then how long ago.
                            if clip.size_bytes > 0 {
                                format!(
                                    "{} · {}",
                                    crate::api::dto::format_bytes(clip.size_bytes),
                                    time_ago(clip.created_at)
                                )
                            } else {
                                time_ago(clip.created_at)
                            }
                        })
                    })
                    // Under the row's `text-xs`, a line is four thirds of it.
                    .text_size(px(10.0))
                    .line_height(px(40.0 / 3.0))
                    .font_family(MONO)
                    .text_color(palette::text_subtle()),
                ),
        )
        // The web's `<audio controls>`: play, seek, and the time.
        .child(dynamic(move || {
            let Some(clip) = clip() else {
                return view().into_element();
            };
            // The clip's length is known from its decoding: shown before the
            // player loads it, as the web's player shows a blob's.
            let known_ms = clip.duration_ms;
            view()
                .w(px(176.0))
                // The web's row: `<audio controls class="h-8 w-44">`.
                .child(audio_controls_known(
                    Clip::new(&clip.id, clip.url(), &clip.title),
                    // A clip's length in whole milliseconds, for the clock.
                    #[allow(clippy::cast_precision_loss)]
                    move || known_ms.map(|ms| ms as f64),
                    32.0,
                ))
                .into_element()
        }))
        // The web's row offers the download under `VoxCPM` alone.
        .child(when(
            move || clip().is_some_and(|clip| !clip.is_index_tts()),
            move || {
                row_icon_button(
                    IconName::Download,
                    "Download WAV",
                    palette::text_body(),
                    move || {
                        if let Some(clip) = clip() {
                            speech::save_clip(&clip);
                        }
                    },
                )
            },
        ))
        .child(when(
            move || clip().is_some_and(|clip| clip.is_kept_by_server()),
            move || {
                row_icon_button(
                    IconName::Trash,
                    "Delete the clip",
                    palette::text_subtle(),
                    move || {
                        if let Some(clip) = clip() {
                            speech::delete_clip(&clip);
                        }
                    },
                )
            },
        ))
}

// --- Voice cloning ---------------------------------------------------------------

/// Voice Cloning: the web Studio's three steps — the reference clip, from the
/// microphone or a file; how it is cloned; the name it is saved under — and
/// the voices kept.
fn cloning_view() -> impl IntoElement {
    let has_clip = move || speech::speech().with(|state| state.ref_audio.is_some());
    view()
        // The web's `grid gap-5 xl:grid-cols-[minmax(0,1.2fr)_minmax(0,0.8fr)]`:
        // the parts go to bare wrappers, since a flex item is never less than
        // its own room and edge, and a card's would take from its share.
        .flex_row()
        .items_start()
        .gap_5()
        .child(
            view().flex_1().flex_grow(1.2).min_w_0().child(
                view()
                    .w_full()
                    .flex_col()
                    .gap_4()
                    .p_5()
                    .rounded(px(16.0))
                    .bg(palette::card())
                    .border_1()
                    .border_color(palette::border())
                    .child(
                        view()
                            .flex_col()
                            .items_start()
                            // The web's `text-lg`: its title on a 28-point line.
                            .child(
                                text("Clone a Voice in 3 Steps")
                                    .text_size(px(18.0))
                                    .line_height(px(28.0))
                                    .font_family(crate::ui::parts::SERIF)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(move || theme().foreground),
                            )
                            .child(
                                text(
                                    "Provide 5–15 seconds of clean speech from mic or any audio \
                                     file (auto-converted to 16-bit mono WAV).",
                                )
                                .text_xs()
                                .text_color(move || theme().muted_foreground),
                            ),
                    )
                    // 1. The clip, from the microphone or from a file: the web's
                    // two columns, one under the other where the card is narrow
                    // (its `md:grid-cols-2`).
                    .child(
                        view()
                            .flex_row()
                            .flex_wrap()
                            .items_start()
                            .gap_3()
                            .child(clone_recorder_card())
                            .child(clone_upload_card()),
                    )
                    .child(when(has_clip, reference_ready))
                    .child(clone_mode_step())
                    .child(clone_name_step()),
            ),
        )
        .child(
            view()
                .flex_1()
                .flex_grow(0.8)
                .min_w_0()
                .child(saved_voices()),
        )
}

/// 1A. The microphone recording the reference clip, over the script the web
/// Studio recommends for it.
fn clone_recorder_card() -> impl IntoElement {
    view()
        .flex_1()
        .min_w(px(300.0))
        .flex_col()
        .items_start()
        .gap_2p5()
        .p_3p5()
        .rounded(px(12.0))
        .border_1()
        .border_color(palette::border())
        .bg(palette::page())
        .child(
            text("1A. Record Microphone")
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || theme().foreground),
        )
        .child(
            text(format!(
                "Recommended script: “{}”",
                speech::CLONE_SAMPLE_PROMPT
            ))
            // The web's: `p-2 text-[11px] leading-relaxed` (a line of five
            // eighths more than the size), on `#57564F`.
            .text_size(px(11.0))
            .line_height(px(17.875))
            .p_2()
            .rounded(px(8.0))
            .bg(palette::card())
            .text_color(palette::text_caption()),
        )
        .child(clone_recorder())
}

/// 2. How the clip is cloned: from its timbre alone, or with what it says.
fn clone_mode_step() -> impl IntoElement {
    view()
        .flex_col()
        .gap_2()
        .items_start()
        .child(
            text("2. Cloning Mode")
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || theme().foreground),
        )
        .child(
            view()
                .w_full()
                .flex_row()
                .items_start()
                .gap_2()
                .children(CloneMode::ALL.into_iter().map(clone_mode_card)),
        )
        .child(when(
            move || speech::speech().with(|state| state.clone_mode == CloneMode::HighFidelity),
            transcript_box,
        ))
}

/// 3. The name the voice is saved under, and the way to save it.
fn clone_name_step() -> impl IntoElement {
    view()
        .flex_row()
        .flex_wrap()
        .items_end()
        .gap_3()
        .pt_4()
        .border_t_1()
        .border_t_color(palette::border_soft())
        .child(
            view()
                .flex_1()
                .min_w(px(200.0))
                .flex_col()
                .gap_1()
                .items_start()
                .child(
                    text("3. Voice Name (Chinese or English)")
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                )
                // The web's: `w-full rounded-xl border px-3 py-2 text-xs` on
                // the cream.
                .child(web::field_in(
                    speech::speech,
                    "e.g. Tyr Podcast Voice / 播客音色",
                    web::Dress::new(web::Room::Tall, web::Fill::Cream).rounded(12.0),
                    |state| state.save_name.clone(),
                    |state, value| state.save_name = value,
                )),
        )
        .child(web::accent_button_working(
            web::Shape::WideAction,
            "Save & Use Voice",
            Some(IconName::Sparkles),
            move || speech::speech().with(|state| state.saving_voice),
            || {
                let _ = speech::save_voice();
            },
            || !speech::speech().with(SpeechState::can_save_voice),
        ))
}

/// The microphone recording the reference clip: the web Studio's recorder,
/// with the words its clone wizard gives the button.
fn clone_recorder() -> impl IntoElement {
    web::mic_recorder(
        move || speech::speech().with(|state| state.clone_meter),
        "Record Reference",
        "Stop Recording",
        || {
            if speech::speech().with(|state| state.clone_meter.recording) {
                speech::stop_clone_recording();
            } else {
                speech::start_clone_recording();
            }
        },
    )
}

/// The other way to the reference clip: a file, decoded to 16-bit mono WAV.
fn clone_upload_card() -> impl IntoElement {
    button()
        .on_press(speech::pick_reference_audio)
        .accessibility_label("Upload Audio File")
        .flex_1()
        .min_w(px(300.0))
        .flex_col()
        .items_center()
        .justify_center()
        .gap_0p5()
        .p_4()
        .rounded(px(12.0))
        .border_2()
        .border_dashed()
        .border_color(palette::border())
        .bg(palette::page())
        .hover(|style| style.border_color(palette::accent()))
        .active(|style| style.opacity(0.7))
        .child(
            icon()
                .name(IconName::Upload)
                .size(24.0)
                .tint(move || Tint::from(palette::accent())),
        )
        .child(
            text("1B. Upload Audio File")
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || theme().foreground),
        )
        .child(
            text("WAV, MP3, M4A, OGG, FLAC (decoded on this device)")
                .text_size(px(11.0))
                .text_color(move || theme().muted_foreground),
        )
}

/// The reference clip at hand, how long it is, a way to hear it and a way to
/// drop it.
fn reference_ready() -> impl IntoElement {
    let clip = move || speech::speech().with(|state| state.ref_audio.clone());
    view()
        .w_full()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_2()
        .p_3()
        .rounded(px(12.0))
        .border_1()
        .border_color(palette::ok().opacity(0.35))
        .bg(palette::ok().opacity(0.1))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(
                    icon()
                        .name(IconName::Check)
                        .size(16.0)
                        .tint(move || Tint::from(palette::ok())),
                )
                .child(
                    text(move || {
                        format!(
                            "Reference audio ready{}",
                            clip()
                                .and_then(|clip| clip.duration_secs)
                                .map_or_else(String::new, |secs| format!(" ({secs:.1}s)"))
                        )
                    })
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(palette::ok()),
                ),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                // The web's `<audio controls>`: play, seek, and the time.
                .child(dynamic(move || {
                    let Some(url) = speech::reference_url() else {
                        return view().into_element();
                    };
                    let known_secs = speech::speech()
                        .with(|state| state.ref_audio.as_ref().and_then(|clip| clip.duration_secs));
                    view()
                        .w(px(224.0))
                        // The web's: `<audio controls class="h-8 w-56">`.
                        .child(audio_controls_known(
                            Clip::new(speech::REFERENCE_ID, url, "Reference clip"),
                            move || known_secs.map(|secs| secs * 1000.0),
                            32.0,
                        ))
                        .into_element()
                }))
                .child(web::compact_button(
                    web::Look::Danger,
                    "Clear",
                    None,
                    || false,
                    speech::drop_reference_audio,
                )),
        )
}

/// A way to clone, as the web's card: its name and what it does, marked while
/// chosen.
fn clone_mode_card(mode: CloneMode) -> impl IntoElement {
    let on = move || speech::speech().with(|state| state.clone_mode) == mode;
    button()
        .on_press(move || speech::pick_clone_mode(mode))
        .accessibility_label(mode.label())
        .flex_1()
        .min_w_0()
        .flex_col()
        .items_start()
        .gap_0p5()
        .p_3()
        .rounded(px(12.0))
        .border_1()
        .border_color(move || {
            if on() {
                palette::accent()
            } else {
                palette::border()
            }
        })
        .style_when(on, |style| style.bg(palette::accent().opacity(0.12)))
        .style_when(move || !on(), |style| style.bg(palette::card()))
        .child(
            text(mode.label())
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || theme().foreground),
        )
        .child(
            text(mode.summary())
                .text_size(px(11.0))
                .text_color(move || theme().muted_foreground),
        )
}

/// What the reference clip says, word for word, for a high-fidelity clone;
/// the recommended script a press away.
fn transcript_box() -> impl IntoElement {
    view()
        .w_full()
        .flex_col()
        .gap_1p5()
        .items_start()
        .child(
            view()
                .w_full()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    text("Exact transcript of reference audio")
                        .text_xs()
                        .text_color(move || theme().foreground),
                )
                .child(
                    button()
                        .on_press(speech::fill_sample_prompt)
                        .accessibility_label("Fill recommended script")
                        .child(
                            text("Fill recommended script")
                                .text_size(px(11.0))
                                .text_color(palette::accent),
                        ),
                ),
        )
        .child(area(
            speech::speech,
            "Enter the exact words spoken in the reference recording…",
            AreaStyle::CREAM,
            2,
            |state| state.prompt_text.clone(),
            |state, value| state.prompt_text = value,
        ))
}

/// The voices saved on the server, as the web's library, with a way to read
/// them again.
fn saved_voices() -> impl IntoElement {
    view()
        .w_full()
        .flex_col()
        .gap_3()
        .p_5()
        .rounded(px(16.0))
        .bg(palette::card())
        .border_1()
        .border_color(palette::border())
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    text(move || {
                        format!(
                            "My Saved Voices ({})",
                            speech::voices().with(|voices| voices.voices.len())
                        )
                    })
                    // The web's `text-base`: on a 24-point line.
                    .line_height(px(24.0))
                    .font_family(crate::ui::parts::SERIF)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(move || theme().foreground),
                )
                // The web's: `rounded-lg p-1.5` around a 14-point glyph, 22
                // on a side.
                .child(
                    button()
                        .on_press(speech::reload_voices)
                        .accessibility_label("Refresh the voices")
                        .p_1p5()
                        .rounded(px(8.0))
                        .active(|s| s.bg(move || theme().accent))
                        .child(
                            icon()
                                .name(IconName::Refresh)
                                .size(14.0)
                                .tint(move || Tint::from(palette::text_muted())),
                        ),
                ),
        )
        .child(when(
            move || speech::voices().with(|voices| voices.voices.is_empty()),
            || {
                view()
                    .w_full()
                    .py_8()
                    .border_1()
                    .border_dashed()
                    .border_color(palette::border())
                    .rounded(px(12.0))
                    .child(
                        text(
                            "No cloned voices saved yet. Record or upload a 5–15s sample on the \
                             left.",
                        )
                        .text_center()
                        .text_xs()
                        .text_color(palette::text_muted()),
                    )
            },
        ))
        .child(cloned_list())
}

/// The saved voices as the web's rows.
fn cloned_list() -> impl IntoElement {
    view().flex_col().gap_2p5().child(each(
        || {
            speech::voices().with(|voices| {
                voices
                    .voices
                    .iter()
                    .map(|voice: &SavedVoice| voice.name.clone())
                    .collect::<Vec<_>>()
            })
        },
        Clone::clone,
        |name, _| saved_voice_row(name),
    ))
}

/// A saved voice as the web's row: what it is called and how it was cloned,
/// then Preview, Use and Delete.
fn saved_voice_row(name: ReadSignal<String>) -> impl IntoElement {
    let voice = move || {
        speech::voices().with(|voices| {
            voices
                .voices
                .iter()
                .find(|voice| voice.name == name.get())
                .cloned()
        })
    };
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_2()
        .p_3()
        .rounded(px(12.0))
        .border_1()
        .border_color(palette::border_soft())
        .bg(palette::page())
        .child(
            // The web's two lines touch: the name, then the id under it.
            view()
                .flex_1()
                .min_w_0()
                .flex_col()
                .items_start()
                .child(
                    text(move || {
                        voice().map_or_else(String::new, |voice| {
                            voice
                                .description
                                .filter(|description| !description.is_empty())
                                .unwrap_or(voice.name)
                        })
                    })
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(move || theme().foreground),
                )
                .child(
                    text(move || {
                        voice().map_or_else(String::new, |voice| {
                            let way = if voice.has_prompt_audio {
                                "Hi-Fi Clone"
                            } else {
                                "Fast Clone"
                            };
                            format!("id: {} · {way}", voice.name)
                        })
                    })
                    .text_size(px(10.0))
                    // The web's `text-[10px]` under the row's `text-xs` stands
                    // on 13.33; the client would draw that at 14, so the row
                    // takes 13: a third under the web's, not two thirds over.
                    .line_height(px(13.0))
                    .font_family(MONO)
                    .text_color(palette::text_subtle()),
                ),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_1p5()
                .child(when(
                    move || voice().is_some_and(|voice| voice.has_ref_audio),
                    move || {
                        // The web's: `gap-1 rounded-lg border px-2 py-1
                        // text-[11px]` with the play mark.
                        web::shaped_button(
                            web::Shape::CompactNarrow,
                            web::Look::Plain,
                            "Preview",
                            Some(IconName::Play),
                            || false,
                            move || speech::preview_voice(&name.get_untracked()),
                        )
                    },
                ))
                .child(web::compact_button(
                    web::Look::Fill,
                    "Use",
                    None,
                    || false,
                    move || speech::use_saved_voice(&name.get_untracked()),
                ))
                // The web's: `rounded p-1`, red, around a 14-point glyph.
                .child(
                    button()
                        .on_press(move || speech::delete_voice(&name.get_untracked()))
                        .accessibility_label("Delete the voice")
                        .p_1()
                        .rounded(px(4.0))
                        .active(|s| s.bg(palette::danger().opacity(0.15)))
                        .child(
                            icon()
                                .name(IconName::Trash)
                                .size(14.0)
                                .tint(move || Tint::from(palette::danger())),
                        ),
                ),
        )
}

/// The advanced knobs: the CFM's steps and scale, the sampling, the chunks.
fn advanced() -> impl IntoElement {
    // The web's order: the CFM, the sampling, the seed with the patches,
    // the chunks with their preview, then the three switches.
    view()
        .flex_col()
        .gap_3()
        .child(advanced_cfm())
        .child(advanced_sampling())
        .child(advanced_chunks())
        .child(
            view()
                .flex_row()
                .items_end()
                .gap_2()
                .child(view().flex_1().child(knob_of(
                    "Chunk Units",
                    |state| state.chunk_units.clone(),
                    |state, value| state.chunk_units = value,
                    40.0,
                    1000.0,
                    10.0,
                    180.0,
                    0,
                )))
                .child(web::compact_button(
                    web::Look::Plain,
                    "Preview Chunks",
                    Some(IconName::Scissors),
                    || false,
                    speech::preview_chunks,
                )),
        )
        .child(check_row(
            "Auto-chunk",
            || speech::speech().with(|state| state.auto_chunk),
            |on| speech::update(move |state| state.auto_chunk = on),
        ))
        .child(check_row(
            "CFG-Zero*",
            || speech::speech().with(|state| state.cfg_zero_star),
            |on| speech::update(move |state| state.cfg_zero_star = on),
        ))
        .child(check_row(
            "Trim Ref VAD",
            || speech::speech().with(|state| state.trim_vad),
            |on| speech::update(move |state| state.trim_vad = on),
        ))
        .child(chunk_preview())
}

fn advanced_cfm() -> impl IntoElement {
    view()
        .flex_row()
        .gap_3()
        .items_start()
        .child(view().flex_1().child(knob_of(
            "CFM Steps",
            |state| state.steps.clone(),
            |state, value| state.steps = value,
            1.0,
            32.0,
            1.0,
            15.0,
            0,
        )))
        .child(view().flex_1().child(knob_of(
            "CFG Scale",
            |state| state.cfg.clone(),
            |state, value| state.cfg = value,
            0.5,
            5.0,
            0.1,
            2.0,
            1,
        )))
}

fn advanced_sampling() -> impl IntoElement {
    view()
        .flex_row()
        .gap_3()
        .items_start()
        .child(view().flex_1().child(knob_of(
            "Temperature",
            |state| state.draft().temperature.clone(),
            |state, value| state.draft_mut().temperature = value,
            0.1,
            2.0,
            0.05,
            1.0,
            2,
        )))
        .child(view().flex_1().child(knob_of(
            "Stream Patches",
            |state| state.stream_patches.clone(),
            |state, value| state.stream_patches = value,
            1.0,
            8.0,
            1.0,
            2.0,
            0,
        )))
}

fn advanced_chunks() -> impl IntoElement {
    view().flex_col().gap_3().child(
        view()
            .flex_row()
            .gap_3()
            .items_start()
            // The web's order: the seed, then the most patches.
            .child(view().flex_1().child(seed_field()))
            .child(view().flex_1().child(web::small_field(
                speech::speech,
                "Max Patches",
                false,
                |state| state.max_tokens.clone(),
                |state, value| state.max_tokens = value,
            ))),
    )
}

/// A knob of the page's state as a slider over the web's range: what is
/// typed there is read (else `fallback`), and the slider writes it back with
/// `digits` decimals.
#[allow(clippy::too_many_arguments)] // a slider's label, field, range and format
fn knob_of(
    label: &'static str,
    field: fn(&SpeechState) -> String,
    set: fn(&mut SpeechState, String),
    min: f64,
    max: f64,
    step: f64,
    fallback: f64,
    digits: usize,
) -> impl IntoElement {
    let value = move || {
        speech::speech()
            .with(|state| field(state).trim().to_owned())
            .parse::<f64>()
            .unwrap_or(fallback)
            .clamp(min, max)
    };
    view()
        .flex_col()
        .gap_2()
        .child(knob_label(11.0, label, ValueTone::Quiet, move || {
            let shown = value();
            format!("{shown:.digits$}")
        }))
        .child(knob_slider(label, value, min, max, step, move |next| {
            speech::update(move |state| set(state, format!("{next:.digits$}")));
        }))
}

/// The seed as the web has it: a field that is blank for a random one, and
/// a die beside it.
fn seed_field() -> impl IntoElement {
    view()
        .flex_col()
        .gap_1()
        .items_start()
        .child(web::field_label("Seed"))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_1()
                .child(view().flex_1().child(web::small_field(
                    speech::speech,
                    "Random",
                    false,
                    |state| state.draft().seed.clone(),
                    |state, value| state.draft_mut().seed = value,
                )))
                .child(ghost_icon_button(IconName::Dice, "Roll a seed", || {
                    let seed = speech::roll_seed();
                    speech::update(move |state| state.draft_mut().seed = seed);
                })),
        )
}

/// The 8 emotions `IndexTTS` reads, as the web Studio names them.
const EMOTION_LABELS: [&str; 8] = [
    "Happy / 高兴",
    "Angry / 愤怒",
    "Sad / 悲伤",
    "Afraid / 恐惧",
    "Disgusted / 反感",
    "Melancholic / 低落",
    "Surprised / 惊讶",
    "Calm / 平静",
];

/// The 8-class emotion vector, slider by slider (the card's `Reset` puts
/// them back).
fn emotion_sliders() -> impl IntoElement {
    view()
        .flex_col()
        .items_start()
        .w_full()
        .children((0..8).map(emotion_slider))
}

/// One emotion: its name and figure over the web's short range (`h-1.5`).
/// After the first, 6 (`space-y-1.5`) and 5.5 more for the line under the
/// range before.
fn emotion_slider(index: usize) -> impl IntoElement {
    view()
        .flex_col()
        .items_start()
        .w_full()
        .mt(px(if index == 0 { 0.0 } else { 11.5 }))
        .child(view().w_full().child(knob_label(
            10.0,
            EMOTION_LABELS[index],
            ValueTone::Quiet,
            move || {
                format!(
                    "{:.2}",
                    speech::speech().with(|state| state.emo_vector[index])
                )
            },
        )))
        .child(
            view()
                .w_full()
                .mt(px(14.5))
                .child(controls::sized_track_slider(
                    6.0,
                    EMOTION_LABELS[index],
                    move || f64::from(speech::speech().with(|state| state.emo_vector[index])),
                    0.0,
                    1.0,
                    0.05,
                    move |next| {
                        #[allow(clippy::cast_possible_truncation)] // 0..=1, snapped to 0.05
                        speech::set_emotion(index, next as f32);
                    },
                    || false,
                )),
        )
}

/// The two sample texts the web Studio offers, as chips at the head of the
/// text card: pressed, the text is that sample's.
fn sample_texts() -> impl IntoElement {
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_1p5()
        .children(speech::SAMPLE_TEXTS.iter().map(|(label, sample_text)| {
            web::plain_chip(label, move || speech::fill_text(sample_text))
        }))
}

/// The web's chunk preview: every segment the text would be made in, each
/// numbered, once they were previewed.
fn chunk_preview() -> impl IntoElement {
    let chunks = move || speech::speech().with(|state| state.chunks.clone());
    view().w_full().child(when(
        move || !chunks().is_empty(),
        move || {
            view()
                .flex_col()
                .gap_1()
                .w_full()
                .p_2()
                .rounded(px(12.0))
                .bg(palette::inner())
                .child(
                    text(move || format!("Chunk Preview ({} segments)", chunks().len()))
                        .text_size(px(10.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette::text_muted()),
                )
                .child(each(
                    move || chunks().into_iter().enumerate().collect::<Vec<_>>(),
                    |chunk| chunk.0,
                    |chunk, index| {
                        let words =
                            move || SharedString::from(chunk.with(|(_, chunk)| chunk.clone()));
                        view()
                            .flex_row()
                            .items_baseline()
                            .gap_1p5()
                            .px_2()
                            .py_1()
                            .rounded(px(8.0))
                            .border_1()
                            .border_color(palette::border())
                            .bg(palette::card())
                            .child(
                                text(move || SharedString::from(format!("#{}", index.get() + 1)))
                                    .text_size(px(10.0))
                                    .font_family(MONO)
                                    .text_color(palette::accent()),
                            )
                            .child(text(words).text_size(px(11.0)).text_color(palette::text()))
                    },
                ))
        },
    ))
}

/// A row's one glyph, as the web's clips rows draw theirs: `rounded p-1`
/// round 14 points, 22 on a side.
fn row_icon_button(
    name: IconName,
    label: &'static str,
    tint: AdaptiveColor,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .on_press(on_press)
        .accessibility_label(label)
        .p_1()
        .rounded(px(4.0))
        .active(|s| s.bg(move || theme().accent))
        .child(icon().name(name).size(14.0).tint(move || Tint::from(tint)))
}
