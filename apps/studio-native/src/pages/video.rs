//! The Video page: what to show and how, on the left; the clip shown and
//! the stages of the one rendering, in the middle; the clips the server
//! kept, to show again, start from or delete, on the right.

use nsh_base::{button, theme};
use nsh_core::prelude::*;

use crate::{
    api::media::VideoQuality,
    store::video::{self, VideoEntry, VideoState},
    ui::{
        controls::{
            choice_field, ghost_icon_button, ghost_row_button, primary_button, secondary_button,
            toggle_field, toggle_field_enabled,
        },
        form::{bound_area, bound_field},
        icons::IconName,
        parts::{Tone, job_progress, pill},
    },
};

/// The page.
pub fn video_page() -> impl IntoElement {
    video::load();
    view()
        .flex_1()
        .flex_row()
        .min_h_0()
        .gap_4()
        .p_5()
        .child(form())
        .child(stage())
        .child(gallery())
}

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
                    text("Make a video")
                        .text_lg()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                )
                .child(preset_choice())
                .child(bound_area(
                    video::video,
                    "What it shows",
                    110.0,
                    |state| state.prompt.clone(),
                    |state, value| state.prompt = value,
                ))
                .child(quality_choice())
                .child(size_choice())
                .child(knobs())
                .child(frame_row("First frame", true))
                .child(frame_row("Last frame", false))
                .child(toggle_field(
                    "Loop the first frame",
                    || video::video().with(|state| state.loop_image),
                    |on| video::update(move |state| state.loop_image = on),
                ))
                .child(summary_pill())
                .child(when(
                    move || video::video().with(|state| state.error.is_some()),
                    || {
                        text(move || {
                            video::video().with(|state| state.error.clone().unwrap_or_default())
                        })
                        .text_xs()
                        .text_color(move || theme().destructive)
                    },
                ))
                .child(when(
                    move || video::video().with(VideoState::busy),
                    || {
                        view()
                            .flex_col()
                            .gap_2()
                            .child(stage_strip())
                            .child(job_progress(
                                move || video::video().with(|state| state.job.clone()),
                                300.0,
                            ))
                            .child(secondary_button("Cancel", video::cancel))
                    },
                ))
                .child(when(
                    move || !video::video().with(VideoState::busy),
                    || {
                        primary_button("Generate", || {
                            let _ = video::generate();
                        })
                    },
                )),
        ),
    )
}

/// The rendering knobs: frames, rate and seed; the stages; the prompt the
/// model reads; sound.
fn knobs() -> impl IntoElement {
    view()
        .flex_col()
        .gap_3()
        .child(frames_choice())
        .child(
            view()
                .flex_row()
                .gap_3()
                .items_start()
                .child(view().flex_1().child(bound_field(
                    video::video,
                    "FPS",
                    |state| state.frame_rate.clone(),
                    |state, value| state.frame_rate = value,
                )))
                .child(view().flex_1().child(bound_field(
                    video::video,
                    "Seed",
                    |state| state.seed.clone(),
                    |state, value| state.seed = value,
                )))
                .child(view().pt(px(20.0)).child(ghost_icon_button(
                    IconName::Refresh,
                    "Pick another seed",
                    video::randomize_seed,
                ))),
        )
        .child(toggle_field(
            "Two stages",
            || video::video().with(|state| state.two_stage),
            |on| video::update(move |state| state.two_stage = on),
        ))
        .child(toggle_field_enabled(
            "Fast second stage",
            || video::video().with(|state| state.fast_stage2),
            |on| video::update(move |state| state.fast_stage2 = on),
            || video::video().with(|state| state.two_stage),
        ))
        .child(context_choice())
        .child(toggle_field(
            "Sound",
            || video::video().with(|state| state.enable_audio),
            |on| video::update(move |state| state.enable_audio = on),
        ))
}

/// What the clip will be: its final size, frames, stages and context.
fn summary_pill() -> impl IntoElement {
    pill(
        move || video::video().with(VideoState::summary),
        || Tone::Neutral,
    )
}

/// The three stages of the render, the one it is on lit, the ones done
/// ticked.
fn stage_strip() -> impl IntoElement {
    view().flex_row().items_center().gap_1().child(each(
        || {
            video::STAGES
                .iter()
                .enumerate()
                .map(|(index, label)| (index, SharedString::from(*label)))
                .collect::<Vec<_>>()
        },
        |(index, _)| *index,
        |item, _| {
            let phase = move || {
                video::video()
                    .with(|state| state.job.as_ref().map(video::stage_phase))
                    .unwrap_or(0)
            };
            pill(
                move || {
                    let (index, label) = item.get();
                    match phase() {
                        phase if phase > index => SharedString::from(format!("✓ {label}")),
                        phase if phase == index => label,
                        _ => label,
                    }
                },
                move || {
                    let (index, _) = item.get();
                    if phase() >= index {
                        Tone::Accent
                    } else {
                        Tone::Neutral
                    }
                },
            )
        },
    ))
}

fn quality_choice() -> impl IntoElement {
    choice_field(
        "Quality",
        move || {
            Some(SharedString::from(
                video::video().with(|state| state.quality.label()),
            ))
        },
        VideoQuality::ALL
            .iter()
            .map(|quality| {
                (
                    SharedString::from(quality.label()),
                    SharedString::from(format!("{} · {}", quality.label(), quality.summary())),
                )
            })
            .collect(),
        "Quality",
        |picked: &SharedString| {
            if let Some(quality) = VideoQuality::ALL
                .into_iter()
                .find(|quality| quality.label() == picked.as_str())
            {
                video::pick_quality(quality);
            }
        },
    )
}

/// The Stage-1 size a clip is made at.
fn size_choice() -> impl IntoElement {
    choice_field(
        "Size",
        move || {
            Some(SharedString::from(video::video().with(|state| {
                video::SIZE_PRESETS
                    .get(state.size)
                    .map_or("256×384 (Fast HD)", |(label, _, _)| *label)
            })))
        },
        video::SIZE_PRESETS
            .iter()
            .map(|(label, _, _)| (SharedString::from(*label), SharedString::from(*label)))
            .collect(),
        "Size",
        |picked: &SharedString| {
            if let Some(index) = video::SIZE_PRESETS
                .iter()
                .position(|(label, _, _)| *label == picked.as_str())
            {
                video::update(move |state| state.size = index);
            }
        },
    )
}

/// The frame count a clip is made of, among the Studio's presets.
fn frames_choice() -> impl IntoElement {
    choice_field(
        "Frames",
        move || {
            let frames = video::video().with(|state| state.num_frames.clone());
            video::FRAME_PRESETS
                .iter()
                .find(|(count, _)| count.to_string() == frames)
                .map(|(_, label)| SharedString::from(*label))
        },
        video::FRAME_PRESETS
            .iter()
            .map(|(_, label)| (SharedString::from(*label), SharedString::from(*label)))
            .collect(),
        "Frames",
        |picked: &SharedString| {
            if let Some((count, _)) = video::FRAME_PRESETS
                .iter()
                .find(|(_, label)| *label == picked.as_str())
            {
                let frames = count.to_string();
                video::update(move |state| state.num_frames = frames);
            }
        },
    )
}

/// How much of the prompt the text encoder reads, in tokens.
fn context_choice() -> impl IntoElement {
    choice_field(
        "Text context",
        move || {
            let context = video::video().with(|state| state.text_context_len.trim().to_owned());
            video::CTX_PRESETS
                .iter()
                .find(|tokens| tokens.to_string() == context)
                .map(|tokens| SharedString::from(format!("{tokens} tokens")))
        },
        video::CTX_PRESETS
            .iter()
            .map(|tokens| {
                (
                    SharedString::from(tokens.to_string()),
                    SharedString::from(format!("{tokens} tokens")),
                )
            })
            .collect(),
        "Text context",
        |picked: &SharedString| {
            if let Some(tokens) = video::CTX_PRESETS
                .iter()
                .find(|tokens| tokens.to_string() == picked.as_str())
            {
                let context = tokens.to_string();
                video::update(move |state| state.text_context_len = context);
            }
        },
    )
}

/// A prompt preset to start a clip from: picking one fills the prompt.
fn preset_choice() -> impl IntoElement {
    choice_field(
        "Preset",
        move || None,
        video::PROMPT_PRESETS
            .iter()
            .map(|(label, _)| (SharedString::from(*label), SharedString::from(*label)))
            .collect(),
        "none: write it yourself",
        |picked: &SharedString| {
            if let Some((_, prompt)) = video::PROMPT_PRESETS
                .iter()
                .find(|(label, _)| *label == picked.as_str())
            {
                let prompt = (*prompt).to_owned();
                video::update(move |state| state.prompt = prompt);
            }
        },
    )
}

/// A frame's picker: the button, what was picked, and a way to drop it.
fn frame_row(label: &'static str, first: bool) -> impl IntoElement {
    let pick = move || {
        if first {
            video::pick_first_frame();
        } else {
            video::pick_last_frame();
        }
    };
    let picked = move || {
        video::video().with(|state| {
            if first {
                state.first_frame.clone()
            } else {
                state.last_frame.clone()
            }
        })
    };
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(secondary_button(label, pick))
        .child(
            text(move || picked().map_or_else(|| "none: text only".to_owned(), |frame| frame.name))
                .text_xs()
                .number_of_lines(1)
                .flex_1()
                .text_color(move || theme().muted_foreground),
        )
        .child(when(
            move || picked().is_some(),
            move || {
                ghost_icon_button(IconName::Trash, "Drop the frame", move || {
                    video::update(move |state| {
                        if first {
                            state.first_frame = None;
                        } else {
                            state.last_frame = None;
                        }
                    });
                })
            },
        ))
}

/// The clip shown, playing, with what the server noted of it and the ways
/// to make it again or keep it; the stages of the one rendering.
fn stage() -> impl IntoElement {
    view()
        .flex_1()
        .flex_col()
        .min_h_0()
        .gap_3()
        .p_4()
        .rounded(move || theme().radius)
        .bg(move || theme().card)
        .border_1()
        .border_color(move || theme().border)
        .child(dynamic(move || {
            let Some(clip) = video::video().with(|state| state.shown().cloned()) else {
                return empty_stage().into_element();
            };
            view()
                .flex_col()
                .gap_3()
                .child(
                    video(clip.url())
                        .controls(true)
                        .repeat(true)
                        .paused(false)
                        .w_full()
                        .max_w(px(760.0))
                        .aspect_ratio(16.0 / 9.0)
                        .rounded(move || theme().radius)
                        .bg(move || theme().muted),
                )
                .child(meta_bar(&clip))
                .into_element()
        }))
        .child(when(
            move || video::video().with(VideoState::busy),
            || {
                view()
                    .flex_col()
                    .gap_2()
                    .child(stage_strip())
                    .child(job_progress(
                        move || video::video().with(|state| state.job.clone()),
                        420.0,
                    ))
            },
        ))
}

fn empty_stage() -> impl IntoElement {
    view()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_2()
        .py(px(40.0))
        .child(
            text("LTX-2.5 Cinema Stage")
                .text_lg()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || theme().foreground),
        )
        .child(
            text("Choose a scene preset or describe your shot on the left, then press Generate.")
                .text_sm()
                .text_color(move || theme().muted_foreground),
        )
}

/// What the clip is, in a line, and the two things to do with it.
fn meta_bar(clip: &VideoEntry) -> impl IntoElement {
    let id = clip.id().to_owned();
    let facts = clip_facts(clip);
    view()
        .flex_col()
        .gap_2()
        .child(
            text(clip.shows().to_owned())
                .text_sm()
                .number_of_lines(2)
                .text_color(move || theme().foreground),
        )
        .child(
            text(facts)
                .text_xs()
                .text_color(move || theme().muted_foreground),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(secondary_button("Reuse Seed", move || {
                    video::reuse_entry(&id);
                }))
                .child(ghost_icon_button(
                    IconName::Download,
                    "Save the clip as a file",
                    video::save_shown,
                )),
        )
}

/// `{size} · {frames}f @ {fps}fps · seed {seed} · {secs}s · 48kHz Stereo ·
/// Metal 4 NAX`, each part only once the server noted it.
fn clip_facts(clip: &VideoEntry) -> String {
    let meta = &clip.meta;
    let mut facts = Vec::new();
    if let Some(size) = meta.size() {
        facts.push(size);
    }
    if let Some(frames) = meta.num_frames {
        // A frame rate is a small whole number (24); the server sends 24.0.
        #[allow(clippy::cast_possible_truncation)]
        let fps = meta
            .frame_rate
            .map_or_else(String::new, |rate| format!(" @ {}fps", rate as i64));
        facts.push(format!("{frames}f{fps}"));
    }
    if let Some(seed) = meta.seed {
        facts.push(format!("seed {seed}"));
    }
    if let Some(secs) = meta.generation_secs {
        facts.push(format!("{secs:.1}s"));
    }
    facts.push(if meta.enable_audio == Some(false) {
        "Silent".to_owned()
    } else {
        "48kHz Stereo".to_owned()
    });
    if meta.metal4_nax == Some(true) {
        facts.push("Metal 4 NAX".to_owned());
    }
    facts.join(" · ")
}

/// The clips the server kept: the one shown marked, each one click to show
/// and with a way to delete it.
fn gallery() -> impl IntoElement {
    view().w(px(300.0)).flex_col().min_h_0().gap_2().child(
        view()
            .flex_col()
            .flex_1()
            .min_h_0()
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
                        text(move || {
                            format!(
                                "Gallery ({})",
                                video::video().with(|state| state.history.len())
                            )
                        })
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                    )
                    .child(ghost_icon_button(
                        IconName::Refresh,
                        "Refresh the gallery",
                        video::refresh_history,
                    )),
            )
            .child(when(
                move || video::video().with(|state| state.history.is_empty()),
                || {
                    text("Generated videos will appear here.")
                        .text_sm()
                        .text_color(move || theme().muted_foreground)
                },
            ))
            .child(
                scroll()
                    .flex_1()
                    .child(view().flex_col().gap_2().child(each(
                        || {
                            video::video().with(|state| {
                                state
                                    .history
                                    .iter()
                                    .map(|entry| entry.id().to_owned())
                                    .collect::<Vec<_>>()
                            })
                        },
                        Clone::clone,
                        |id, _| gallery_row(id),
                    ))),
            ),
    )
}

fn gallery_row(id: ReadSignal<String>) -> impl IntoElement {
    let entry = move || {
        video::video().with(|state| {
            state
                .history
                .iter()
                .find(|entry| entry.id() == id.get())
                .cloned()
        })
    };
    let shown = move || {
        video::video().with(|state| state.shown().is_some_and(|clip| clip.id() == id.get()))
    };
    view()
        .flex_row()
        .items_center()
        .gap_1()
        .child(
            button()
                .on_press(move || video::select_entry(&id.get_untracked()))
                .flex_1()
                .min_w_0()
                .flex_col()
                .items_start()
                .gap_1()
                .p_2()
                .rounded(move || theme().radius)
                .border_1()
                .border_color(move || {
                    if shown() {
                        theme().primary
                    } else {
                        theme().border
                    }
                })
                .style_when(shown, |style| style.bg(theme().primary.opacity(0.1)))
                .active(|s| s.bg(move || theme().accent))
                .accessibility_label(move || {
                    SharedString::from(entry().map_or_else(
                        || "Show the clip".to_owned(),
                        |clip| {
                            format!("Show {}", clip.shows().chars().take(40).collect::<String>())
                        },
                    ))
                })
                .child(
                    text(move || entry().map_or_else(String::new, |clip| gallery_headline(&clip)))
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                )
                .child(
                    text(move || {
                        entry().map_or_else(String::new, |clip| {
                            clip.shows().chars().take(80).collect::<String>()
                        })
                    })
                    .text_xs()
                    .number_of_lines(2)
                    .text_color(move || theme().muted_foreground),
                )
                .child(
                    text(move || entry().map_or_else(String::new, |clip| gallery_footnote(&clip)))
                        .text_xs()
                        .text_color(move || theme().muted_foreground),
                ),
        )
        .child(when(entry().is_some(), move || {
            ghost_row_button(IconName::Trash, "Delete the clip", move || {
                video::delete_entry(&id.get_untracked());
            })
        }))
}

/// `{size} · {frames}f · {secs}s`: what a gallery line leads with.
fn gallery_headline(clip: &VideoEntry) -> String {
    let meta = &clip.meta;
    let mut parts = vec![meta.size().unwrap_or_else(|| "MP4".to_owned())];
    if let Some(frames) = meta.num_frames {
        parts.push(format!("{frames}f"));
    }
    if let Some(secs) = meta.generation_secs {
        parts.push(format!("{secs:.1}s"));
    }
    parts.join(" · ")
}

/// `seed {seed} · AV | Video · {age}`: what a gallery line ends with.
fn gallery_footnote(clip: &VideoEntry) -> String {
    let meta = &clip.meta;
    let mut parts = Vec::new();
    if let Some(seed) = meta.seed {
        parts.push(format!("seed {seed}"));
    }
    parts.push(if meta.enable_audio == Some(false) {
        "Video".to_owned()
    } else {
        "AV".to_owned()
    });
    parts.push(clip.age());
    parts.join(" · ")
}
