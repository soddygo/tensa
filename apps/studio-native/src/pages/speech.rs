//! The Speech page: what to say and how, on the left; the clip made and the
//! clips kept, to play and save, on the right.

use nsh_base::{SliderValue, button, slider, theme};
use nsh_core::prelude::*;

use crate::{
    api::speech::{TtsEngine, Voices},
    store::speech::{self, TONE_PRESETS, VoiceChoice},
    ui::{
        controls::{choice, ghost_icon_button, primary_button, secondary_button, toggle_field},
        form::{bound_area, bound_field},
        icons::IconName,
        parts::{clock, pill, time_ago},
        playback::{play_button, progress_of},
    },
};

/// The page: the voice studio, or the recording studio that trains a voice.
pub fn speech_page() -> impl IntoElement {
    speech::load();
    let studio = signal(false);
    view()
        .flex_1()
        .flex_col()
        .min_h_0()
        .child(
            view()
                .flex_row()
                .gap_2()
                .px_5()
                .pt_4()
                .child(stage_button("Voice studio", studio, false))
                .child(stage_button("Recording studio", studio, true)),
        )
        .child(
            when(
                move || studio.get(),
                || {
                    view()
                        .flex_1()
                        .flex_col()
                        .min_h_0()
                        .p_5()
                        .child(crate::pages::recording::recording_studio())
                        .into_element()
                },
            )
            .otherwise(|| {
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
                            .min_h_0()
                            .child(latest())
                            .child(clips()),
                    )
                    .into_element()
            }),
        )
}

/// A stage of the page: pressed to show it; the one shown is filled.
fn stage_button(label: &'static str, studio: Signal<bool>, to_studio: bool) -> impl IntoElement {
    button()
        .on_press(move || studio.set(to_studio))
        .accessibility_label(label)
        .px_3()
        .py_1p5()
        .rounded(move || theme().radius)
        .style_when(
            move || studio.get() == to_studio,
            |s| s.bg(theme().primary.opacity(0.15)),
        )
        .child(
            text(label)
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || {
                    if studio.get() == to_studio {
                        theme().primary
                    } else {
                        theme().muted_foreground
                    }
                }),
        )
}

// --- The form ----------------------------------------------------------------

fn form() -> impl IntoElement {
    view().w(px(340.0)).flex_col().min_h_0().child(
        scroll().flex_1().child(
            view()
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
                .child(voice_choice())
                .child(tone_choice())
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
                    120.0,
                    |state| state.text.clone(),
                    |state, value| state.text = value,
                ))
                .child(sample_texts())
                .child(chunk_actions())
                .child(reference_audio())
                .child(save_voice_row())
                .child(toggle_field(
                    "Stream while it is made",
                    || speech::speech().with(|state| state.stream),
                    |on| speech::update(move |state| state.stream = on),
                ))
                .child(toggle_field(
                    "Advanced",
                    || speech::speech().with(|state| state.advanced),
                    |on| speech::update(move |state| state.advanced = on),
                ))
                .child(when(
                    move || speech::speech().with(|state| state.advanced),
                    advanced,
                ))
                .child(when(
                    move || speech::speech().with(|state| state.error.is_some()),
                    || {
                        text(move || {
                            speech::speech().with(|state| state.error.clone().unwrap_or_default())
                        })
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
                        text(move || {
                            speech::speech().with(|state| {
                                if state.streaming {
                                    match &state.sentence {
                                        Some(sentence) => format!("Streaming: {sentence}"),
                                        None => "Streaming the audio as it is made…".to_owned(),
                                    }
                                } else {
                                    "Synthesizing… the first clip loads the model first.".to_owned()
                                }
                            })
                        })
                        .text_xs()
                        .text_color(move || theme().muted_foreground)
                    },
                )),
        ),
    )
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

/// The saved cloned voice chosen, when it is one the server keeps.
fn previewed_voice_name() -> Option<String> {
    speech::speech().with(|state| match &state.voice {
        VoiceChoice::Saved(name) => speech::voices()
            .with(|voices| voices.voices.iter().any(|voice| &voice.name == name))
            .then(|| name.clone()),
        VoiceChoice::Default | VoiceChoice::Preset(_) => None,
    })
}

fn voice_previewable() -> bool {
    previewed_voice_name().is_some()
}

/// The voices a choice lists for `engine`: the default, then the ones the
/// server has for it.
fn voice_items(engine: TtsEngine, voices: &Voices) -> Vec<(SharedString, SharedString)> {
    let mut items = vec![(
        SharedString::from(VoiceChoice::Default.value()),
        SharedString::from("Default voice"),
    )];
    match engine {
        TtsEngine::VoxCpm => {
            for preset in &voices.presets {
                items.push((
                    SharedString::from(format!("preset:{}", preset.id)),
                    SharedString::from(format!("Preset · {}", preset.label)),
                ));
            }
            for saved in &voices.voices {
                items.push((
                    SharedString::from(format!("voice:{}", saved.name)),
                    SharedString::from(format!("Cloned · {}", saved.name)),
                ));
            }
        }
        TtsEngine::IndexTts => {
            for voice in &voices.indextts_voices {
                items.push((
                    SharedString::from(format!("voice:{}", voice.id)),
                    SharedString::from(voice.id.clone()),
                ));
            }
        }
    }
    items
}

/// The voice the server has for the engine, rebuilt when they arrive.
fn voice_choice() -> impl IntoElement {
    dynamic(move || {
        let engine = speech::speech().get().engine;
        let list = speech::voices().get();
        let items = voice_items(engine, &list);
        let shown = items.clone();
        view()
            .flex_row()
            .items_end()
            .gap_2()
            .child(view().flex_1().child(choice(
                move || {
                    let current = speech::speech().with(|state| state.voice.value());
                    shown
                        .iter()
                        .find(|(value, _)| value.as_str() == current)
                        .map(|(_, title)| title.clone())
                },
                items,
                "Default voice",
                "Voice",
                |picked: &SharedString| speech::pick_voice(picked.as_str()),
            )))
            .child(delete_voice_button())
            .child(when(voice_previewable, || {
                ghost_icon_button(IconName::Play, "Preview the voice's clip", || {
                    if let Some(name) = previewed_voice_name() {
                        speech::preview_voice(&name);
                    }
                })
            }))
            .child(ghost_icon_button(
                IconName::Refresh,
                "Refresh the voices",
                speech::reload_voices,
            ))
            .into_element()
    })
}

fn tone_choice() -> impl IntoElement {
    choice(
        move || {
            Some(SharedString::from(speech::tone_label(
                speech::speech().with(|state| speech::tone_of(&state.instruct)),
            )))
        },
        TONE_PRESETS
            .iter()
            .map(|(_, label, _)| (SharedString::from(*label), SharedString::from(*label)))
            .collect(),
        "Tone",
        "Tone",
        |picked: &SharedString| {
            if let Some((id, _, _)) = TONE_PRESETS
                .iter()
                .find(|(_, label, _)| *label == picked.as_str())
            {
                speech::pick_tone(id);
            }
        },
    )
}

fn rate_row() -> impl IntoElement {
    let index_only = move || speech::speech().with(|state| state.engine == TtsEngine::IndexTts);
    view()
        .flex_col()
        .gap_3()
        .child(
            view()
                .flex_row()
                .gap_3()
                .items_start()
                .child(view().flex_1().child(bound_field(
                    speech::speech,
                    "Speed",
                    |state| format!("{:.2}", state.speed),
                    |state, value| {
                        if let Ok(speed) = value.trim().parse::<f32>()
                            && (0.25..=4.0).contains(&speed)
                        {
                            state.speed = speed;
                        }
                    },
                )))
                .child(view().flex_1().child(bound_field(
                    speech::speech,
                    "Pitch",
                    |state| format!("{:.1}", state.pitch),
                    |state, value| {
                        if let Ok(pitch) = value.trim().parse::<f32>()
                            && (-6.0..=6.0).contains(&pitch)
                        {
                            state.pitch = pitch;
                        }
                    },
                ))),
        )
        .child(toggle_field(
            "Keep the pitch when sped up",
            || speech::speech().with(|state| state.preserve_pitch),
            |on| speech::update(move |state| state.preserve_pitch = on),
        ))
        .child(when(index_only, || {
            bound_field(
                speech::speech,
                "Language (en, zh)",
                |state| state.language.clone(),
                |state, value| state.language = value,
            )
        }))
}

/// The advanced knobs: the CFM's steps and scale, the sampling, the chunks.
fn advanced() -> impl IntoElement {
    view()
        .flex_col()
        .gap_3()
        .child(advanced_cfm())
        .child(advanced_sampling())
        .child(advanced_chunks())
        .child(toggle_field(
            "Auto chunk",
            || speech::speech().with(|state| state.auto_chunk),
            |on| speech::update(move |state| state.auto_chunk = on),
        ))
        .child(toggle_field(
            "Trim silence of the reference clip",
            || speech::speech().with(|state| state.trim_vad),
            |on| speech::update(move |state| state.trim_vad = on),
        ))
        .child(toggle_field(
            "CFG-Zero*",
            || speech::speech().with(|state| state.cfg_zero_star),
            |on| speech::update(move |state| state.cfg_zero_star = on),
        ))
        .child(when(
            move || speech::speech().with(|state| state.engine == TtsEngine::IndexTts),
            advanced_indextts,
        ))
}

/// One field's parts: its label, what it shows, and what typing sets.
type BoundFn = (
    &'static str,
    fn(&speech::SpeechState) -> String,
    fn(&mut speech::SpeechState, String),
);

/// Two fields side by side, each bound to the page's state.
fn pair(first: BoundFn, second: BoundFn) -> impl IntoElement {
    view()
        .flex_row()
        .gap_3()
        .items_start()
        .child(
            view()
                .flex_1()
                .child(bound_field(speech::speech, first.0, first.1, first.2)),
        )
        .child(
            view()
                .flex_1()
                .child(bound_field(speech::speech, second.0, second.1, second.2)),
        )
}

fn advanced_cfm() -> impl IntoElement {
    pair(
        (
            "CFG",
            |state| state.cfg.clone(),
            |state, value| state.cfg = value,
        ),
        (
            "Steps",
            |state| state.steps.clone(),
            |state, value| state.steps = value,
        ),
    )
}

fn advanced_sampling() -> impl IntoElement {
    pair(
        (
            "Temperature",
            |state| state.temperature.clone(),
            |state, value| state.temperature = value,
        ),
        (
            "Seed",
            |state| state.seed.clone(),
            |state, value| state.seed = value,
        ),
    )
}

fn advanced_chunks() -> impl IntoElement {
    view()
        .flex_col()
        .gap_3()
        .child(pair(
            (
                "Max patches",
                |state| state.max_tokens.clone(),
                |state, value| state.max_tokens = value,
            ),
            (
                "Chunk units",
                |state| state.chunk_units.clone(),
                |state, value| state.chunk_units = value,
            ),
        ))
        .child(bound_field(
            speech::speech,
            "Stream patches",
            |state| state.stream_patches.clone(),
            |state, value| state.stream_patches = value,
        ))
}

fn advanced_indextts() -> impl IntoElement {
    view()
        .flex_col()
        .gap_3()
        .child(bound_field(
            speech::speech,
            "Emotion (happy:0.6,calm:0.2)",
            |state| state.emo.clone(),
            |state, value| state.emo = value,
        ))
        .child(pair(
            (
                "Emotion alpha",
                |state| state.emo_alpha.clone(),
                |state, value| state.emo_alpha = value,
            ),
            (
                "Top-k",
                |state| state.top_k.clone(),
                |state, value| state.top_k = value,
            ),
        ))
        .child(bound_field(
            speech::speech,
            "Paragraph pause (ms)",
            |state| state.paragraph_pause_ms.clone(),
            |state, value| state.paragraph_pause_ms = value,
        ))
        .child(toggle_field(
            "48 kHz (high fidelity)",
            || speech::speech().with(|state| state.hifi),
            |on| speech::update(move |state| state.hifi = on),
        ))
        .child(toggle_field(
            "Carry the voice over sentences",
            || speech::speech().with(|state| state.continuity),
            |on| speech::update(move |state| state.continuity = on),
        ))
        .child(toggle_field(
            "Sample greedily",
            || speech::speech().with(|state| state.greedy),
            |on| speech::update(move |state| state.greedy = on),
        ))
        .child(emotion_sliders())
        .child(clip_picker(
            "Emotion clip",
            |state| state.emo_audio.clone(),
            speech::pick_emo_audio,
            speech::drop_emo_audio,
        ))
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

/// The 8-class emotion vector, slider by slider, with a reset.
fn emotion_sliders() -> impl IntoElement {
    view()
        .flex_col()
        .gap_2()
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    text("Emotions")
                        .text_xs()
                        .text_color(move || theme().muted_foreground),
                )
                .child(secondary_button("Reset emotions", speech::reset_emotions)),
        )
        .children((0..8).map(emotion_slider))
}

fn emotion_slider(index: usize) -> impl IntoElement {
    let value = move || speech::speech().with(|state| state.emo_vector[index]);
    view()
        .flex_col()
        .gap_1()
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    text(EMOTION_LABELS[index])
                        .text_xs()
                        .text_color(move || theme().muted_foreground),
                )
                .child(
                    text(move || format!("{:.2}", value()))
                        .text_xs()
                        .tabular_nums()
                        .text_color(move || theme().muted_foreground),
                ),
        )
        .child(
            slider()
                .accessibility_label(EMOTION_LABELS[index])
                .value(move || Some(SliderValue::Single(f64::from(value()))))
                .min(0.0)
                .max(1.0)
                .step(0.05)
                .track_style(|style| style.w_full().h(px(14.0)))
                .thumb_style(|style| style.size(px(12.0)))
                .on_change(move |next: &SliderValue| {
                    if let SliderValue::Single(next) = next {
                        #[allow(clippy::cast_possible_truncation)] // 0..=1, snapped to 0.05
                        speech::set_emotion(index, *next as f32);
                    }
                }),
        )
}

fn reference_audio() -> impl IntoElement {
    clip_picker(
        "Reference clip",
        |state| state.ref_audio.clone(),
        speech::pick_reference_audio,
        speech::drop_reference_audio,
    )
}

/// A clip of the page's state: a button that picks one, its name, and a way
/// to drop it.
fn clip_picker(
    label: &'static str,
    get: impl Fn(&speech::SpeechState) -> Option<speech::ReferenceAudio> + Copy + 'static,
    pick: fn(),
    drop: impl Fn() + Copy + 'static,
) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(secondary_button(label, pick))
        .child(
            text(move || {
                speech::speech().with(|state| {
                    get(state).map_or_else(|| "none".to_owned(), |audio| audio.name.clone())
                })
            })
            .text_xs()
            .number_of_lines(1)
            .flex_1()
            .text_color(move || theme().muted_foreground),
        )
        .child(when(
            move || speech::speech().with(|state| get(state).is_some()),
            move || ghost_icon_button(IconName::Trash, "Drop the clip", drop),
        ))
}

/// Saves the reference clip as a voice: a name and a button, once a clip is
/// picked.
fn save_voice_row() -> impl IntoElement {
    view()
        .flex_row()
        .items_end()
        .gap_2()
        .child(view().flex_1().child(bound_field(
            speech::speech,
            "Save it as a voice",
            |state| state.save_name.clone(),
            |state, value| state.save_name = value,
        )))
        .child(when(
            move || {
                speech::speech()
                    .with(|state| state.ref_audio.is_some() && !state.save_name.trim().is_empty())
            },
            || {
                secondary_button("Save voice", || {
                    let _ = speech::save_voice();
                })
            },
        ))
        .child(view().flex_1().child(bound_field(
            speech::speech,
            "What the clip says (high fidelity)",
            |state| state.prompt_text.clone(),
            |state, value| state.prompt_text = value,
        )))
        .child(ghost_icon_button(
            IconName::Copy,
            "Use the sample prompt",
            speech::fill_sample_prompt,
        ))
}

/// Deletes the cloned voice chosen, when it is one the server keeps.
fn delete_voice_button() -> impl IntoElement {
    let saved = move || {
        speech::speech().with(|state| match &state.voice {
            VoiceChoice::Saved(name) => speech::voices()
                .with(|voices| voices.voices.iter().any(|voice| &voice.name == name))
                .then(|| name.clone()),
            VoiceChoice::Default | VoiceChoice::Preset(_) => None,
        })
    };
    when(
        move || saved().is_some(),
        move || {
            ghost_icon_button(IconName::Trash, "Delete the saved voice", move || {
                if let Some(name) = saved() {
                    speech::delete_voice(&name);
                }
            })
        },
    )
}

/// The two sample texts the web Studio offers, as buttons.
fn sample_texts() -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(
            text("Samples")
                .text_xs()
                .text_color(move || theme().muted_foreground),
        )
        .children(speech::SAMPLE_TEXTS.iter().map(|(label, sample_text)| {
            let sample = *sample_text;
            button()
                .on_press(move || speech::fill_text(sample))
                .accessibility_label(format!("Use the sample text: {label}"))
                .text_xs()
                .px_2()
                .py_1()
                .rounded(px(8.0))
                .border_1()
                .border_color(move || theme().border)
                .active(|s| s.bg(move || theme().accent))
                .child(
                    text(*label)
                        .text_xs()
                        .text_color(move || theme().muted_foreground),
                )
        }))
}

/// The chunk preview, and `IndexTTS`'s script annotation with its key.
fn chunk_actions() -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(secondary_button("Preview chunks", speech::preview_chunks))
        .child(when(
            move || speech::speech().with(|state| state.engine == TtsEngine::IndexTts),
            || {
                view()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(secondary_button("Annotate the script", speech::annotate))
                    .child(view().w(px(150.0)).child(bound_field(
                        speech::speech,
                        "DeepSeek key (optional)",
                        |state| state.deepseek_key.clone(),
                        |state, value| state.deepseek_key = value,
                    )))
            },
        ))
        .child(view().flex_1().child(chunk_line()))
}

/// The chunks the text would be made in, when previewed.
fn chunk_line() -> impl IntoElement {
    when(
        move || speech::speech().with(|state| !state.chunks.is_empty()),
        || {
            text(move || {
                speech::speech().with(|state| {
                    let count = state.chunks.len();
                    let first = state.chunks.first().map_or_else(String::new, |chunk| {
                        chunk.chars().take(60).collect::<String>()
                    });
                    format!("{count} chunks · the first: {first}…")
                })
            })
            .text_xs()
            .text_color(move || theme().muted_foreground)
        },
    )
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
