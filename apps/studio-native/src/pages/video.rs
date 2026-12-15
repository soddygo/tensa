//! The Video page: what to show and how, on the left; the clip being rendered
//! and the last one, to play and save, on the right.

use nsh_base::theme;
use nsh_core::prelude::*;

use crate::{
    api::media::VideoQuality,
    store::video::{self, VideoState},
    ui::{
        controls::{
            choice_field, ghost_icon_button, primary_button, secondary_button, toggle_field,
        },
        form::{bound_area, bound_field},
        icons::IconName,
        parts::job_progress,
    },
};

/// The page.
pub fn video_page() -> impl IntoElement {
    view()
        .flex_1()
        .flex_row()
        .min_h_0()
        .gap_4()
        .p_5()
        .child(form())
        .child(view().flex_1().flex_col().gap_4().min_h_0().child(latest()))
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
                .child(job_progress(
                    move || video::video().with(|state| state.job.clone()),
                    300.0,
                ))
                .child(
                    when(
                        move || video::video().with(VideoState::busy),
                        || secondary_button("Cancel", video::cancel).into_element(),
                    )
                    .otherwise(|| {
                        primary_button("Generate", || {
                            let _ = video::generate();
                        })
                        .into_element()
                    }),
                ),
        ),
    )
}
/// The rendering knobs: frames, rate and seed; the stages; sound; the prompt
/// the model reads.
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
                ))),
        )
        .child(toggle_field(
            "Two stages",
            || video::video().with(|state| state.two_stage),
            |on| video::update(move |state| state.two_stage = on),
        ))
        .child(toggle_field(
            "Fast second stage",
            || video::video().with(|state| state.fast_stage2),
            |on| video::update(move |state| state.fast_stage2 = on),
        ))
        .child(bound_field(
            video::video,
            "Prompt length read",
            |state| state.text_context_len.clone(),
            |state, value| state.text_context_len = value,
        ))
        .child(toggle_field(
            "Sound",
            || video::video().with(|state| state.enable_audio),
            |on| video::update(move |state| state.enable_audio = on),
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
                video::update(move |state| state.quality = quality);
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

fn latest() -> impl IntoElement {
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
                .items_center()
                .justify_between()
                .child(
                    text("Latest")
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                )
                .child(when(
                    move || video::video().with(|state| state.latest.is_some()),
                    || {
                        ghost_icon_button(
                            IconName::Download,
                            "Save the clip as a file",
                            video::save_latest,
                        )
                    },
                )),
        )
        .child(dynamic(move || {
            let Some(clip) = video::video().with(|state| state.latest.clone()) else {
                return text("Nothing yet: describe a clip and generate.")
                    .text_sm()
                    .text_color(move || theme().muted_foreground)
                    .into_element();
            };
            view()
                .flex_col()
                .gap_3()
                .child(
                    video(clip.url())
                        .controls(true)
                        .w_full()
                        .max_w(px(760.0))
                        .aspect_ratio(16.0 / 9.0)
                        .rounded(move || theme().radius)
                        .bg(move || theme().muted),
                )
                .child(
                    text(clip.title)
                        .text_sm()
                        .number_of_lines(2)
                        .text_color(move || theme().foreground),
                )
                .into_element()
        }))
}
