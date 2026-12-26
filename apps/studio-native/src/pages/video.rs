//! The Video page: what to show and how, on the left; the clip shown and
//! the stages of the one rendering, in the middle; the clips the server
//! kept, to show again, start from or delete, on the right. `LTX-2.5` and
//! `Wan 2.2` are each asked in their own words, as the web Studio's page
//! asks them.

use std::{cmp::Ordering, rc::Rc};

use nsh_base::{button, theme};
use nsh_core::prelude::*;

use crate::{
    api::media::VideoQuality,
    store::video::{self, VideoEntry, VideoModel, VideoState},
    ui::{
        area::{AreaStyle, area},
        controls::{ghost_icon_button, ghost_row_button, secondary_button, toggle_field},
        icons::{IconName, Tint, icon, spinning},
        palette,
        parts::{self, MONO, job_progress},
        web,
    },
};

pub fn video_page() -> impl IntoElement {
    video::load();
    view()
        .flex_1()
        .min_h_0()
        .flex_row()
        .child(form())
        .child(stage())
        .child(gallery())
}

/// Whether a `Wan 2.2` model is the one a clip is asked of.
fn wan_chosen() -> bool {
    video::active_model().is_some_and(|model| model.is_wan())
}

/// The column's head: the serif title and what the model is.
fn column_head() -> impl IntoElement {
    let model = computed(video::active_model);
    // The web's head of the column: `mb-3 flex items-start justify-between`,
    // the title on a 28-point line and its line under it on a 16-point one,
    // inside the column's own scroll.
    view()
        .w_full()
        .flex_col()
        .items_start()
        .mb_3()
        .child(web::heading(
            text(move || SharedString::from(title_of(model.get().as_ref())))
                .text_size(px(18.0))
                .line_height(px(28.0))
                .font_family(parts::SERIF)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette::text()),
        ))
        .child(
            text(move || SharedString::from(tagline_of(model.get().as_ref())))
                .text_size(px(11.0))
                .line_height(px(16.0))
                .number_of_lines(2)
                .text_color(palette::text_muted()),
        )
}

/// The column's title, as the web Studio words it: `Wan 2.2`'s while a Wan
/// model is the one asked of, else `Video Studio`.
fn title_of(model: Option<&VideoModel>) -> &'static str {
    match model {
        Some(model) if model.is_wan() => "Wan 2.2 Video Studio",
        _ => "Video Studio",
    }
}

/// What the model is, under the title, as the web Studio says of it.
fn tagline_of(model: Option<&VideoModel>) -> &'static str {
    match model {
        Some(model) if model.is_wan() => {
            if model.is_5b() {
                "Apache 2.0 TI2V-5B · 48ch 16× 3D VAE"
            } else {
                "Apache 2.0 A14B MoE FP8 · Native Ada/Metal I2V & T2V"
            }
        }
        _ => "Joint 22B DiT video + synchronized 48 kHz stereo audio",
    }
}

fn form() -> impl IntoElement {
    // Only the model decides which knobs show: a view rebuilt on every
    // keystroke would take the keyboard from the prompt.
    let wan = computed(wan_chosen);
    view()
        // The web's aside: `bg-[#F5F3EC]/70 p-4`, its head inside the scroll.
        .w(px(360.0))
        .min_h_0()
        .flex_shrink_0()
        .bg(AdaptiveColor::rgb(0x00F5_F3EC, 0x0018_1616).opacity(0.7))
        .border_r_1()
        .border_r_color(palette::border_page())
        .child(
            scroll().flex_1().child(
                view().w_full().flex_col().p_4().child(column_head()).child(
                    view()
                        .w_full()
                        .flex_col()
                        .gap_3()
                        .child(model_choice())
                        .child(first_frame())
                        // The web's prompt block (`space-y-2`): its name, the
                        // field — on a line of the page's text, 6 under it —
                        // and the presets.
                        .child(
                            view()
                                .w_full()
                                .flex_col()
                                .gap_2()
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            text("Prompt")
                                                .text_xs()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(palette::text_body),
                                        )
                                        .child(
                                            text("⌘+Enter to generate")
                                                .text_size(px(10.0))
                                                .font_family(MONO)
                                                .text_color(palette::text_subtle),
                                        ),
                                )
                                .child(
                                    web::takes_page_shortcut(area(
                                        video::video,
                                        "Describe camera motion, lighting, subject, and action...",
                                        AreaStyle::CARD_RELAXED,
                                        4,
                                        |state| state.prompt.clone(),
                                        |state, value| state.prompt = value,
                                    ))
                                    .mb(px(6.0)),
                                )
                                .child(preset_chips()),
                        )
                        // The web's controls stand `mt-4` under it: 4 over
                        // the form's 12.
                        .child(view().w_full().mt_1().child(dynamic(move || {
                            if wan.get() {
                                wan_controls().into_element()
                            } else {
                                ltx_controls().into_element()
                            }
                        })))
                        .child(when(
                            move || video::video().with(|state| state.error.is_some()),
                            || {
                                text(move || {
                                    video::video()
                                        .with(|state| state.error.clone().unwrap_or_default())
                                })
                                .text_xs()
                                .text_color(move || theme().destructive)
                            },
                        ))
                        // The stages and the progress show on the stage, over the clip.
                        .child(actions()),
                ),
            ),
        )
}

/// The model a clip is asked of, among those the server lists with the
/// `video` capability; what to pull while it lists none, as the web Studio
/// says. Only a change in the list rebuilds the choice, so a popup stays open
/// while the rest of the runtime's state moves.
fn model_choice() -> impl IntoElement {
    let models = computed(video::models);
    // The web's label stands over the chooser and over its word that there
    // is no model alike.
    view()
        .flex_col()
        .gap_1()
        .items_start()
        .child(field_label("Video Model"))
        .child(dynamic(move || {
            let models = models.get();
            if models.is_empty() {
                return view()
                    .p_3()
                    .rounded(px(12.0))
                    .border_1()
                    .border_dashed()
                    .border_color(palette::border_soft())
                    .child(
                        text(
                            "No video model cached. Run tensa pull wan-2.2-fp8 or tensa pull ltx.",
                        )
                        .text_size(px(11.0))
                        .text_color(palette::text_muted()),
                    )
                    .into_element();
            }
            let items = models
                .iter()
                .map(|model| {
                    (
                        SharedString::from(model.id.clone()),
                        SharedString::from(model.option()),
                    )
                })
                .collect();
            web::small_choice(
                move || video::active_model().map(|model| SharedString::from(model.id)),
                items,
                "Video Model",
                "Video Model",
                |picked: &SharedString| video::pick_model(picked.as_str()),
            )
            .into_element()
        }))
}

/// What an `LTX-2.5` clip is asked with: the quality preset, the size and
/// the frames, the stages and the sound, and the frames to start and end at.
fn ltx_controls() -> impl IntoElement {
    view()
        .flex_col()
        .gap_3()
        .child(field_label("Quality / Speed Preset"))
        .child(quality_cards())
        .child(size_and_frames())
        .child(final_output())
        .child(toggle_card(
            "Two-Stage ×2 Spatial Upscale",
            "Upscale Stage-1 latents ×2 and refine high-frequency detail",
            || video::video().with(|state| state.two_stage),
            |on| video::update(move |state| state.two_stage = on),
            || true,
        ))
        .child(toggle_card(
            "Fast 2-Step Stage-2 Refinement",
            "Distilled 2-step sigma schedule (~33% faster Stage-2)",
            || video::video().with(|state| state.fast_stage2),
            |on| video::update(move |state| state.fast_stage2 = on),
            || video::video().with(|state| state.two_stage),
        ))
        .child(toggle_card(
            "Synchronized 48 kHz Stereo Audio",
            "Joint audio-video DiT generation muxed directly into MP4",
            || video::video().with(|state| state.enable_audio),
            |on| video::update(move |state| state.enable_audio = on),
            || true,
        ))
        .child(ltx_frame_extras())
}

/// What a `Wan 2.2` clip is asked with: the size, the frames, the steps, the
/// guidance, the frame rate and the shift; the seed; the negative prompt,
/// folded away until asked for; and the line under the knobs. The first frame
/// is the shared section above the prompt, as the web Studio places it.
fn wan_controls() -> impl IntoElement {
    view()
        .flex_col()
        .gap_3()
        .child(wan_grid())
        .child(labelled_cell("Seed", seed_field()))
        .child(negative_prompt())
        .child(final_output())
}

/// `Wan 2.2`'s knobs, two to a row.
fn wan_grid() -> impl IntoElement {
    view()
        .flex_col()
        .gap_2()
        .child(pair(
            labelled_cell("Resolution", wan_size_choice()),
            labelled_cell("Frames (4k+1)", wan_frames_choice()),
        ))
        .child(pair(
            labelled_cell("Steps", wan_steps_choice()),
            labelled_cell("CFG Guidance", wan_guidance_field()),
        ))
        .child(pair(
            labelled_cell("Frame Rate", wan_rate_choice()),
            labelled_cell("Flow Shift", wan_shift_field()),
        ))
}

/// A control with its name above it, as the web's Wan controls word it:
/// `block text-[11px] font-medium text-[#57564F]`, then 4.
fn labelled_cell(label: &'static str, control: impl IntoElement) -> impl IntoElement {
    view()
        .flex_col()
        .gap_1()
        .items_start()
        .child(
            text(label)
                .text_size(px(11.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(palette::text_body),
        )
        .child(control)
}

/// Two columns of one row, even in width.
fn pair(left: impl IntoElement, right: impl IntoElement) -> impl IntoElement {
    view()
        .flex_row()
        .gap_2()
        .items_start()
        .child(view().flex_1().child(left))
        .child(view().flex_1().child(right))
}

/// The size a `Wan 2.2` clip is made at, among the Studio's presets; a size
/// put back from a kept clip that is none of them leaves the choice blank.
fn wan_size_choice() -> impl IntoElement {
    web::small_choice(
        move || {
            let (width, height) = video::video().with(|state| state.wan.size());
            video::WAN_SIZE_PRESETS
                .iter()
                .find(|(_, preset_width, preset_height)| {
                    *preset_width == width && *preset_height == height
                })
                .map(|(label, _, _)| SharedString::from(*label))
        },
        video::WAN_SIZE_PRESETS
            .iter()
            .map(|(label, _, _)| (SharedString::from(*label), SharedString::from(*label)))
            .collect(),
        "Resolution",
        "Resolution",
        |picked: &SharedString| {
            if let Some((_, width, height)) = video::WAN_SIZE_PRESETS
                .iter()
                .find(|(label, _, _)| *label == picked.as_str())
            {
                let (width, height) = (*width, *height);
                video::update(move |state| {
                    state.wan.width = width.to_string();
                    state.wan.height = height.to_string();
                });
            }
        },
    )
}

/// The frame count a `Wan 2.2` clip is made of, among the Studio's presets.
fn wan_frames_choice() -> impl IntoElement {
    web::small_choice(
        move || {
            let frames = video::video().with(|state| state.wan.num_frames.clone());
            video::WAN_FRAME_PRESETS
                .iter()
                .find(|(count, _)| count.to_string() == frames)
                .map(|(count, _)| SharedString::from(count.to_string()))
        },
        video::WAN_FRAME_PRESETS
            .iter()
            .map(|(count, label)| {
                (
                    SharedString::from(count.to_string()),
                    SharedString::from(*label),
                )
            })
            .collect(),
        "Frames",
        "Frames (4k+1)",
        |picked: &SharedString| {
            if let Some(count) = video::WAN_FRAME_PRESETS
                .iter()
                .map(|(count, _)| *count)
                .find(|count| count.to_string() == picked.as_str())
            {
                let frames = count.to_string();
                video::update(move |state| state.wan.num_frames = frames);
            }
        },
    )
}

/// The denoising steps a `Wan 2.2` clip is made in, among the Studio's
/// presets: the chosen model's own until another is chosen.
fn wan_steps_choice() -> impl IntoElement {
    web::small_choice(
        move || {
            let defaults = video::WanDefaults::of(video::active_model().as_ref());
            let steps = video::video().with(|state| state.wan.steps_text(defaults));
            video::WAN_STEP_PRESETS
                .iter()
                .find(|(count, _)| count.to_string() == steps)
                .map(|(count, _)| SharedString::from(count.to_string()))
        },
        video::WAN_STEP_PRESETS
            .iter()
            .map(|(count, label)| {
                (
                    SharedString::from(count.to_string()),
                    SharedString::from(*label),
                )
            })
            .collect(),
        "Steps",
        "Steps",
        |picked: &SharedString| {
            if let Some(count) = video::WAN_STEP_PRESETS
                .iter()
                .map(|(count, _)| *count)
                .find(|count| count.to_string() == picked.as_str())
            {
                let steps = Some(count.to_string());
                video::update(move |state| state.wan.steps = steps);
            }
        },
    )
}

/// Classifier-free guidance, mono at the web's size: the chosen model's own
/// number until another is typed.
fn wan_guidance_field() -> impl IntoElement {
    web::small_field(
        video::video,
        "CFG Guidance",
        true,
        |state| {
            let defaults = video::WanDefaults::of(video::active_model().as_ref());
            state.wan.guidance_text(defaults)
        },
        |state, value| state.wan.guidance = Some(value),
    )
}

/// `FlowMatch` timestep shift, mono at the web's size.
fn wan_shift_field() -> impl IntoElement {
    web::small_field(
        video::video,
        "Flow Shift",
        true,
        |state| state.wan.shift.clone(),
        |state, value| state.wan.shift = value,
    )
}

/// The frame rate a `Wan 2.2` clip plays at: its own, or the cinema's; the
/// chosen model's own until another is chosen.
fn wan_rate_choice() -> impl IntoElement {
    web::small_choice(
        move || {
            let defaults = video::WanDefaults::of(video::active_model().as_ref());
            let rate = video::video().with(|state| state.wan.rate_text(defaults));
            video::WAN_RATE_PRESETS
                .iter()
                .find(|(count, _)| count.to_string() == rate)
                .map(|(count, _)| SharedString::from(count.to_string()))
        },
        video::WAN_RATE_PRESETS
            .iter()
            .map(|(count, label)| {
                (
                    SharedString::from(count.to_string()),
                    SharedString::from(*label),
                )
            })
            .collect(),
        "Frame Rate",
        "Frame Rate",
        |picked: &SharedString| {
            if let Some(count) = video::WAN_RATE_PRESETS
                .iter()
                .map(|(count, _)| *count)
                .find(|count| count.to_string() == picked.as_str())
            {
                let rate = Some(count.to_string());
                video::update(move |state| state.wan.frame_rate = rate);
            }
        },
    )
}

/// The negative prompt, folded away until asked for (the web Studio's
/// "Custom Negative Prompt (CFG > 1)"): blank, the model keeps its own out.
fn negative_prompt() -> impl IntoElement {
    let shown = move || video::video().with(|state| state.wan.show_negative);
    view()
        .flex_col()
        .gap_2()
        .items_start()
        .child(
            button()
                .on_press(move || {
                    video::update(|state| state.wan.show_negative = !state.wan.show_negative);
                })
                .accessibility_label(move || {
                    SharedString::from(if shown() {
                        "Hide the negative prompt"
                    } else {
                        "Show the negative prompt"
                    })
                })
                .child(
                    text(move || {
                        SharedString::from(if shown() {
                            "▾ Hide Negative Prompt"
                        } else {
                            "▸ Custom Negative Prompt (CFG > 1)"
                        })
                    })
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(move || theme().muted_foreground),
                ),
        )
        .child(when(shown, move || {
            area(
                video::video,
                "Leave blank to use Wan 2.2 default negative prompt...",
                AreaStyle::CARD_WIDE,
                2,
                |state| state.wan.negative_prompt.clone(),
                |state, value| state.wan.negative_prompt = value,
            )
        }))
}

/// Whether a clip can be asked for now: the prompt says something, and no
/// clip is being rendered.
fn can_generate() -> bool {
    video::video().with(|state| !state.busy() && !state.prompt.trim().is_empty())
}

/// Generate, kept in its place while a clip renders (then dimmed, saying so,
/// with a spinner), and inert while the prompt is blank; Cancel beside it
/// while one renders, as the web Studio's row.
fn actions() -> impl IntoElement {
    let busy = move || video::video().with(VideoState::busy);
    let ready = move || can_generate();
    // The web's button names what it asks for: a clip from a first frame is
    // an image-to-video one.
    let label = move || {
        SharedString::from(if busy() {
            "Generating…"
        } else if video::video().with(|state| state.first_frame.is_some()) {
            "Generate I2V"
        } else {
            "Generate Video"
        })
    };
    view()
        .w_full()
        .flex_row()
        .items_center()
        .gap_2()
        .child(
            button()
                .on_press(move || {
                    let _ = video::generate();
                })
                .disabled(move || !ready())
                .accessibility_label(label)
                .flex_1()
                .min_w_0()
                .flex_row()
                .items_center()
                .justify_center()
                .gap_2()
                .h(px(40.0))
                .px_4()
                .py_2()
                .rounded(move || theme().radius)
                .bg(move || theme().primary)
                .opacity(move || if ready() { 1.0_f32 } else { 0.5_f32 })
                .disabled_style(|style| style.opacity(0.5))
                .child(when(busy, move || {
                    spinning(IconName::LoaderCircle, 16.0, theme().primary_foreground)
                }))
                .child(
                    text(label)
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .number_of_lines(1)
                        .text_color(move || theme().primary_foreground),
                ),
        )
        .child(when(busy, || {
            button()
                .on_press(video::cancel)
                .accessibility_label("Cancel the render")
                .px_3()
                .py_2()
                .flex_shrink_0()
                .rounded(move || theme().radius)
                .border_1()
                .border_color(move || theme().destructive.opacity(0.4))
                .bg(move || theme().destructive.opacity(0.1))
                .active(|s| s.opacity(0.6))
                .child(
                    text("Cancel")
                        .text_sm()
                        .text_color(move || theme().destructive),
                )
        }))
}

/// What `LTX-2.5` takes beyond the web Studio's knobs: the last frame to end
/// at, the loop, and the clip's frame rate.
fn ltx_frame_extras() -> impl IntoElement {
    view().flex_col().gap_2().child(last_frame_row()).child(
        view()
            .flex_row()
            .items_center()
            .gap_3()
            .child(view().flex_1().min_w_0().child(toggle_field(
                "Loop the first frame",
                || video::video().with(|state| state.loop_image),
                |on| video::update(move |state| state.loop_image = on),
            )))
            .child(view().flex_shrink_0().child(fps_field())),
    )
}

/// The frame a clip starts from (the web Studio's First Frame, under the
/// model chooser): none, and the clip starts from the prompt alone. The
/// server calls it the image-to-video conditioning.
fn first_frame() -> impl IntoElement {
    let picked = move || video::video().with(|state| state.first_frame.clone());
    view()
        .flex_col()
        // The web's `space-y-1.5`.
        .gap_1p5()
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(field_label("First Frame (Optional I2V)"))
                .child(when(
                    move || picked().is_some(),
                    move || {
                        button()
                            .on_press(move || video::update(|state| state.first_frame = None))
                            .accessibility_label("Clear the first frame")
                            .flex_row()
                            .items_center()
                            .gap_1()
                            .active(|s| s.opacity(0.6))
                            .child(
                                icon()
                                    .name(IconName::XClose)
                                    .size(10.0)
                                    .tint(move || Tint::from(palette::accent())),
                            )
                            .child(
                                text("Clear")
                                    .text_size(px(10.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(palette::accent),
                            )
                    },
                )),
        )
        .child(when(move || picked().is_none(), first_frame_upload))
        .child(when(move || picked().is_some(), first_frame_preview))
}

/// The box that picks the first frame, as the web Studio's upload button.
fn first_frame_upload() -> impl IntoElement {
    button()
        .on_press(video::pick_first_frame)
        .accessibility_label("Upload first-frame image (PNG / JPEG / WebP)")
        .flex_row()
        .items_center()
        .justify_center()
        .gap_2()
        .w_full()
        .px_3()
        .py_2p5()
        .rounded(px(12.0))
        .border_1()
        .border_color(palette::border())
        .active(|s| s.bg(move || theme().accent))
        .child(
            icon()
                .name(IconName::ImagePlus)
                .size(16.0)
                .tint(move || Tint::from(palette::accent())),
        )
        .child(
            text("Upload first-frame image (PNG / JPEG / WebP)")
                .text_xs()
                .text_color(palette::text_muted),
        )
}

/// The first frame picked: its picture, its name and that the clip starts
/// from it.
fn first_frame_preview() -> impl IntoElement {
    let picked = move || video::video().with(|state| state.first_frame.clone());
    view()
        .w_full()
        .flex_col()
        .rounded(px(12.0))
        .border_1()
        .border_color(palette::accent().opacity(0.5))
        .overflow_hidden()
        .bg(AdaptiveColor::rgb(0x0000_0000, 0x0000_0000))
        .child(
            image(move || {
                SharedString::from(picked().map_or_else(String::new, |frame| frame.data_url))
            })
            .w_full()
            .h(px(112.0))
            .object_fit(ResizeMode::Cover),
        )
        .child(
            view()
                .w_full()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_2()
                .px_2p5()
                .py_1()
                .bg(AdaptiveColor::rgb(0x0009_090B, 0x0009_090B).opacity(0.85))
                .child(
                    text(move || picked().map_or_else(String::new, |frame| frame.name))
                        .flex_1()
                        .min_w_0()
                        .text_size(px(10.0))
                        .font_family(MONO)
                        .number_of_lines(1)
                        .text_color(AdaptiveColor::rgb(0x00D4_D4D8, 0x00D4_D4D8)),
                )
                .child(
                    view()
                        .flex_shrink_0()
                        .rounded(px(4.0))
                        .px_1p5()
                        .py_0p5()
                        .bg(palette::accent().opacity(0.25))
                        .child(
                            text("I2V Active")
                                .text_size(px(10.0))
                                .font_family(MONO)
                                .text_color(AdaptiveColor::rgb(0x00F4_B49E, 0x00F4_B49E)),
                        ),
                ),
        )
}

/// The Stage-1 size and the frames, then the seed and the context, as the
/// web Studio's two rows of two.
fn size_and_frames() -> impl IntoElement {
    view()
        .flex_col()
        .gap_2()
        .child(pair(
            labelled_cell("Stage-1 Resolution", size_choice()),
            labelled_cell("Frames @ 24 fps", frames_choice()),
        ))
        .child(pair(
            labelled_cell("Seed", seed_field()),
            labelled_cell("Text Context", context_choice()),
        ))
}

/// A field's name above it.
fn field_label(label: &'static str) -> impl IntoElement {
    text(label)
        .text_xs()
        .text_color(move || theme().muted_foreground)
}

fn preset_chips() -> impl IntoElement {
    view()
        .flex_row()
        .flex_wrap()
        // The web's: `flex flex-wrap gap-1.5`.
        .gap_1p5()
        .children(video::PROMPT_PRESETS.iter().map(|(label, prompt)| {
            let prompt = *prompt;
            web::prompt_chip(label, move || {
                video::update(move |state| prompt.clone_into(&mut state.prompt));
            })
        }))
}

fn quality_cards() -> impl IntoElement {
    view()
        .flex_row()
        .gap_2()
        .children(VideoQuality::ALL.into_iter().map(|quality| {
            let on = move || video::video().with(|state| state.quality) == quality;
            button()
                .on_press(move || video::pick_quality(quality))
                .accessibility_label(format!("Quality {}", quality.label()))
                .flex_col()
                .items_start()
                .gap_0p5()
                .flex_1()
                .p_2p5()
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
                    text(quality.label())
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette::text()),
                )
                .child(
                    text(quality.summary())
                        .text_size(px(10.0))
                        .font_family(MONO)
                        .text_color(palette::text_subtle()),
                )
        }))
}

/// The seed, mono at the web's size, with the die beside it.
fn seed_field() -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_1()
        .child(view().flex_1().child(web::small_field(
            video::video,
            "Seed",
            true,
            |state| state.seed.clone(),
            |state, value| state.seed = value,
        )))
        .child(web::icon_square(
            IconName::Dice,
            "Randomize seed",
            video::randomize_seed,
            || false,
        ))
}

/// The frame rate, as typed (the web's is fixed at 24).
fn fps_field() -> impl IntoElement {
    view().w(px(96.0)).child(web::small_field(
        video::video,
        "FPS",
        false,
        |state| state.frame_rate.clone(),
        |state, value| state.frame_rate = value,
    ))
}

/// What the clip will be, as the web's Final Output box: `LTX-2.5`'s line,
/// or `Wan 2.2`'s while a Wan model is the one asked of.
fn final_output() -> impl IntoElement {
    view()
        .w_full()
        .flex_row()
        .items_center()
        .gap_3()
        .p_3()
        .rounded(px(12.0))
        .border_1()
        .border_color(palette::border)
        .bg(palette::card)
        .child(
            view().flex_shrink_0().child(
                text("Final\nOutput")
                    .text_xs()
                    .font_family(MONO)
                    .text_color(palette::text_muted),
            ),
        )
        .child(
            text(move || SharedString::from(video::summary()))
                .flex_1()
                .min_w_0()
                .number_of_lines(2)
                .text_xs()
                .font_family(MONO)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette::text),
        )
}

/// A switch with its name and a line under it, as the web's toggle cards.
fn toggle_card(
    title: &'static str,
    description: &'static str,
    on: impl Fn() -> bool + 'static,
    set: impl Fn(bool) + 'static,
    enabled: impl Fn() -> bool + 'static,
) -> impl IntoElement {
    let enabled = Rc::new(enabled);
    let is_on = Rc::new(on);
    let tint_on = is_on.clone();
    let shown = is_on.clone();
    let press_enabled = enabled.clone();
    let press_on = is_on.clone();
    view()
        .flex_row()
        .items_start()
        .justify_between()
        .gap_3()
        .p_3()
        .rounded(move || theme().radius)
        .border_1()
        .border_color(move || theme().border)
        .bg(move || theme().card)
        .opacity(move || if enabled() { 1.0_f32 } else { 0.5_f32 })
        .child(
            view()
                .flex_col()
                .gap_0p5()
                .items_start()
                .flex_1()
                .child(
                    text(title)
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || theme().foreground),
                )
                .child(
                    text(description)
                        .text_xs()
                        .text_color(move || theme().muted_foreground),
                ),
        )
        .child(
            view()
                .size(px(20.0))
                .items_center()
                .justify_center()
                .rounded(px(4.0))
                .border_1()
                .border_color(move || {
                    if tint_on() {
                        theme().primary
                    } else {
                        theme().input
                    }
                })
                .bg(move || {
                    if is_on() {
                        theme().primary
                    } else {
                        theme().card
                    }
                })
                .child(when(
                    move || shown(),
                    move || {
                        text("✓")
                            .text_xs()
                            .font_weight(FontWeight::BOLD)
                            .text_color(move || theme().primary_foreground)
                    },
                )),
        )
        .on_press(move || {
            if press_enabled() {
                set(!press_on());
            }
        })
}

/// Where a stage stands in the strip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StageStand {
    /// Behind the job: ticked, in green.
    Done,
    /// The one it is on: in the brand's color.
    Active,
    /// Still to come: faint.
    Pending,
}

impl StageStand {
    fn colors(self) -> (AdaptiveColor, AdaptiveColor, AdaptiveColor) {
        // The strip lies over the near-black stage in both appearances.
        match self {
            StageStand::Done => (
                AdaptiveColor::rgb(0x0010_B981, 0x0010_B981).opacity(0.4),
                AdaptiveColor::rgb(0x0010_B981, 0x0010_B981).opacity(0.15),
                AdaptiveColor::rgb(0x006E_E7B7, 0x006E_E7B7),
            ),
            StageStand::Active => (
                palette::accent().opacity(0.6),
                palette::accent().opacity(0.2),
                AdaptiveColor::rgb(0x00F4_B49E, 0x00F4_B49E),
            ),
            StageStand::Pending => (
                stage_text().opacity(0.1),
                stage_text().opacity(0.05),
                AdaptiveColor::rgb(0x0071_717A, 0x0071_717A),
            ),
        }
    }
}

/// The three stages of the render, even in width: the ones done ticked in
/// green, the one it is on in the brand's color, the rest faint, as the web
/// Studio's strip over the clip. The stages are the chosen model's.
fn stage_strip() -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .w_full()
        .child(each(
            || {
                video::stages(video::active_model().as_ref())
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
                        .unwrap_or(usize::MAX)
                };
                let stand = {
                    move || {
                        let (index, _) = item.get();
                        match phase().cmp(&index) {
                            Ordering::Greater => StageStand::Done,
                            Ordering::Equal => StageStand::Active,
                            Ordering::Less => StageStand::Pending,
                        }
                    }
                };
                let tint = stand;
                view()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .px_2()
                    .py_1p5()
                    .rounded(px(8.0))
                    .border_1()
                    .border_color(move || tint().colors().0)
                    .bg(move || tint().colors().1)
                    .child(
                        // As the web's tiles: the name alone; the ones done are
                        // told apart by their colour.
                        text(move || item.get().1)
                            .text_size(px(11.0))
                            .font_weight(FontWeight::MEDIUM)
                            .number_of_lines(1)
                            // `Wan 2.2`'s stage names are the longer; at a narrow
                            // stage a ticked one is shrunk rather than cut.
                            .shrink_to_fit(0.7)
                            .text_color(move || stand().colors().2),
                    )
            },
        ))
}

/// The Stage-1 size a clip is made at.
fn size_choice() -> impl IntoElement {
    web::small_choice(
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
        "Stage-1 Resolution",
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
    web::small_choice(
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
        "Frames @ 24 fps",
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
    web::small_choice(
        move || {
            let context = video::video().with(|state| state.text_context_len.trim().to_owned());
            video::CTX_PRESETS
                .iter()
                .find(|tokens| tokens.to_string() == context)
                .map(|tokens| SharedString::from(tokens.to_string()))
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
        "Text Context",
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

/// The last frame's picker: the button, what was picked, and a way to drop
/// it. The server takes it with the first frame; the web Studio has no field
/// for it.
fn last_frame_row() -> impl IntoElement {
    let picked = move || video::video().with(|state| state.last_frame.clone());
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(secondary_button("Last frame", video::pick_last_frame))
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
                ghost_icon_button(IconName::Trash, "Drop the last frame", move || {
                    video::update(|state| state.last_frame = None);
                })
            },
        ))
}

/// The stage behind a clip: near-black in both appearances, as the web's
/// cinema stage is.
fn stage_bg() -> AdaptiveColor {
    AdaptiveColor::rgb(0x0014_1413, 0x000F_0F0E)
}

/// Words on the stage.
fn stage_text() -> AdaptiveColor {
    AdaptiveColor::rgb(0x00F4_F3EE, 0x00F4_F3EE)
}

fn stage() -> impl IntoElement {
    // Only which clip is shown rebuilds the player: a view rebuilt on every
    // keystroke beside it would start the clip again. The line under the
    // stage says what the server notes of the clip, so it reads the clip.
    let shown = computed(move || video::video().with(video::VideoState::play_source));
    let shown_line = computed(move || video::video().with(|state| state.shown().cloned()));
    view()
        .flex_1()
        .flex_col()
        .min_h_0()
        .rounded(move || theme().radius)
        .bg(stage_bg())
        .overflow_hidden()
        .child(
            view()
                .flex_1()
                .min_h_0()
                .relative()
                .items_center()
                .justify_center()
                .p_4()
                .child(dynamic(move || {
                    let Some((_, url)) = shown.get() else {
                        return empty_stage().into_element();
                    };
                    video(url)
                        .controls(true)
                        .repeat(true)
                        .paused(false)
                        .w_full()
                        .max_w(px(760.0))
                        .aspect_ratio(16.0 / 9.0)
                        .rounded(move || theme().radius)
                        .into_element()
                }))
                // The stages and the progress float over the picture alone,
                // at its foot: near-black on the near-black stage, as the
                // web Studio's frosted card, and clear of what the stage
                // says of the clip under the picture.
                .child(when(
                    move || video::video().with(VideoState::busy),
                    || {
                        view()
                            .absolute()
                            .left(px(24.0))
                            .right(px(24.0))
                            .bottom(px(24.0))
                            .z_index(10)
                            .flex_col()
                            .gap_3()
                            .p_4()
                            .rounded(px(16.0))
                            .border_1()
                            .border_color(move || stage_text().opacity(0.15))
                            .bg(AdaptiveColor::rgb(0x0016_1616, 0x0016_1616).opacity(0.85))
                            .child(stage_strip())
                            .child(job_progress(move || {
                                video::video().with(|state| state.job.clone())
                            }))
                    },
                )),
        )
        .child(
            view()
                .flex_col()
                .gap_2()
                .p_3()
                .bg(stage_bg())
                .child(dynamic(move || {
                    let Some(clip) = shown_line.get() else {
                        return view().into_element();
                    };
                    meta_bar(&clip).into_element()
                })),
        )
}

/// The stage while no clip is shown: `Wan 2.2`'s while a Wan model is the
/// one asked of, else the web Studio's.
fn empty_stage() -> impl IntoElement {
    let wan = computed(wan_chosen);
    view()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_2()
        .py(px(40.0))
        .child(
            icon()
                .name(IconName::Film)
                .size(48.0)
                .tint(move || Tint::from(stage_text().opacity(0.3))),
        )
        .child(
            text(move || {
                SharedString::from(if wan.get() {
                    "Wan 2.2 Cinema Stage"
                } else {
                    "Tensa Cinema Stage"
                })
            })
            .text_size(px(20.0))
            .line_height(px(28.0))
            .font_family(parts::SERIF)
            .text_color(stage_text),
        )
        .child(
            text(move || {
                let device = crate::store::runtime().with(|state| {
                    state.status.as_ref().map_or_else(
                        || "local GPU".to_owned(),
                        |status| status.device_name.clone(),
                    )
                });
                format!(
                    "Choose a video model, optionally upload a first frame for I2V, and press \
                     ⌘+Enter to render native MP4 on {device}."
                )
            })
            .text_xs()
            .text_center()
            .max_w(px(340.0))
            .text_color(move || stage_text().opacity(0.7)),
        )
}

fn meta_bar(clip: &VideoEntry) -> impl IntoElement {
    let id = clip.id().to_owned();
    // The web's `flex flex-wrap items-start justify-between gap-3`: the
    // clip's words and its chips take what the two buttons leave. There the
    // column may shrink to nothing, its words cut off at a narrow stage;
    // here it keeps 200, and the buttons drop under it (`shrink-0`) where
    // that does not fit, so nothing is drawn over the words.
    view()
        .flex_row()
        .flex_wrap()
        .items_start()
        .gap_3()
        .child(
            view()
                .flex_col()
                .gap_1p5()
                .items_start()
                .flex_1()
                .min_w(px(200.0))
                .child(
                    // The web's: `text-xs leading-relaxed`, two lines of 19.5.
                    text(clip.shows().to_owned())
                        .text_xs()
                        .line_height(px(19.5))
                        .number_of_lines(2)
                        .text_color(stage_text()),
                )
                // The web's line of chips: the model in the brand's tint,
                // the figures in white, what the first frame and the sound
                // say in emerald.
                .child(
                    view().flex_row().flex_wrap().gap_1p5().children(
                        clip_facts(clip)
                            .into_iter()
                            .map(|(kind, words)| fact_chip(kind, words)),
                    ),
                ),
        )
        .child(
            view()
                .flex_row()
                .flex_shrink_0()
                .items_center()
                .gap_2()
                .child(
                    button()
                        .on_press(move || video::reuse_entry(&id))
                        .accessibility_label("Reuse Seed")
                        .flex_row()
                        .items_center()
                        .gap_1p5()
                        .px_3()
                        .py_1p5()
                        .rounded(px(8.0))
                        .border_1()
                        .border_color(move || stage_text().opacity(0.15))
                        .bg(move || stage_text().opacity(0.05))
                        .active(|s| s.bg(stage_text().opacity(0.1)))
                        .child(
                            icon()
                                .name(IconName::RotateCcw)
                                .size(14.0)
                                .tint(move || Tint::from(stage_text().opacity(0.9))),
                        )
                        .child(
                            text("Reuse Seed")
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(move || stage_text().opacity(0.9)),
                        ),
                )
                .child(
                    button()
                        .on_press(video::save_shown)
                        .accessibility_label("Save the clip as a file")
                        .flex_row()
                        .items_center()
                        .gap_1p5()
                        .px_3()
                        .py_1p5()
                        .rounded(px(8.0))
                        .bg(palette::accent)
                        .active(|s| s.bg(palette::accent_deep))
                        .child(
                            icon()
                                .name(IconName::Download)
                                .size(14.0)
                                .tint(move || Tint::from(palette::on_accent())),
                        )
                        .child(
                            text("Download MP4")
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(palette::on_accent),
                        ),
                ),
        )
}

/// One fact of a clip, and how the web Studio's bar colors it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FactKind {
    /// The model, or the Metal 4 NAX mark: the brand's tint, peach words.
    Model,
    /// A figure in zinc on a wash of white.
    Plain,
    /// The size, in brighter white.
    Bright,
    /// `I2V`: emerald.
    FirstFrame,
    /// The sound: with its mark, emerald; silent, a crossed-out zinc one.
    Sound(bool),
}

impl FactKind {
    /// The chip's fill.
    fn fill(self) -> AdaptiveColor {
        match self {
            Self::Model => palette::accent().opacity(0.2),
            Self::FirstFrame => emerald().opacity(0.2),
            Self::Plain | Self::Bright | Self::Sound(_) => white().opacity(0.08),
        }
    }

    /// The chip's words.
    fn text(self) -> AdaptiveColor {
        match self {
            Self::Model => AdaptiveColor::rgb(0x00F4_B49E, 0x00F4_B49E),
            Self::Plain => AdaptiveColor::rgb(0x00A1_A1AA, 0x00A1_A1AA),
            Self::Bright | Self::Sound(_) => AdaptiveColor::rgb(0x00E4_E4E7, 0x00E4_E4E7),
            Self::FirstFrame => AdaptiveColor::rgb(0x006E_E7B7, 0x006E_E7B7),
        }
    }

    /// The mark before the words, and its color.
    fn icon(self) -> Option<(IconName, AdaptiveColor)> {
        match self {
            Self::Sound(true) => Some((
                IconName::Volume,
                AdaptiveColor::rgb(0x0034_D399, 0x0034_D399),
            )),
            Self::Sound(false) => Some((
                IconName::VolumeX,
                AdaptiveColor::rgb(0x0071_717A, 0x0071_717A),
            )),
            _ => None,
        }
    }
}

/// White.
fn white() -> AdaptiveColor {
    AdaptiveColor::rgb(0x00FF_FFFF, 0x00FF_FFFF)
}

/// Emerald, as the web Studio's `emerald-500`.
fn emerald() -> AdaptiveColor {
    AdaptiveColor::rgb(0x0010_B981, 0x0010_B981)
}

/// One of the web's chips (`rounded px-2 py-0.5 font-mono text-[10px]`),
/// its mark before its words.
fn fact_chip(kind: FactKind, words: String) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_1()
        .px_2()
        .py_0p5()
        .rounded(px(4.0))
        .bg(kind.fill())
        .children(
            kind.icon()
                .map(|(name, tone)| icon().name(name).size(12.0).tint(move || Tint::from(tone))),
        )
        .child(web::text_mono(SharedString::from(words), 10.0, move || {
            kind.text()
        }))
}

/// `{model} · {size} · {frames}f @ {fps}fps · {steps} steps · I2V · seed {seed}
/// · {secs}s · 48kHz Stereo | Silent · Metal 4 NAX`, each part only once the
/// server noted it; a `Wan 2.2` clip has no sound to speak of.
fn clip_facts(clip: &VideoEntry) -> Vec<(FactKind, String)> {
    let meta = &clip.meta;
    let mut facts = vec![(FactKind::Model, clip.entry.model_id.clone())];
    if let Some(size) = meta.size() {
        facts.push((FactKind::Bright, size));
    }
    if let Some(frames) = meta.num_frames {
        // A frame rate is a small whole number (24); the server sends 24.0,
        // and the Studio's 24 stands in when it sent none.
        #[allow(clippy::cast_possible_truncation)]
        let fps = meta.rate() as i64;
        facts.push((FactKind::Plain, format!("{frames}f @ {fps}fps")));
    }
    if let Some(steps) = meta.steps {
        facts.push((FactKind::Plain, format!("{steps} steps")));
    }
    if meta.has_first_frame == Some(true) {
        facts.push((FactKind::FirstFrame, "I2V".to_owned()));
    }
    if let Some(seed) = meta.seed {
        facts.push((FactKind::Plain, format!("seed {seed}")));
    }
    if let Some(secs) = meta.generation_secs {
        facts.push((FactKind::Plain, format!("{secs:.1}s")));
    }
    if !meta.is_wan() {
        let audible = meta.enable_audio != Some(false);
        facts.push((
            FactKind::Sound(audible),
            if audible {
                "48kHz Stereo".to_owned()
            } else {
                "Silent".to_owned()
            },
        ));
    }
    if meta.metal4_nax == Some(true) {
        facts.push((FactKind::Model, "Metal 4 NAX".to_owned()));
    }
    facts
}

/// The clips the server kept: the column on the right, as the web Studio's
/// gallery — its header over a scrolling list, the chosen clip marked and
/// each with a way to delete it.
fn gallery() -> impl IntoElement {
    view()
        .w(px(310.0))
        .flex_col()
        .min_h_0()
        .border_l_1()
        .border_l_color(palette::border_page())
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .px_4()
                .py_2p5()
                .border_b_1()
                .border_b_color(palette::border_soft())
                .child(
                    text(move || {
                        format!(
                            "Gallery ({})",
                            video::video().with(|state| state.history.len())
                        )
                    })
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette::text),
                )
                .child(ghost_icon_button(
                    IconName::Refresh,
                    "Refresh the gallery",
                    video::refresh_history,
                )),
        )
        .child(
            scroll().flex_1().child(
                view()
                    .flex_col()
                    .gap_2()
                    .p_3()
                    .child(when(
                        move || video::video().with(|state| state.history.is_empty()),
                        || {
                            view()
                                .w_full()
                                .items_center()
                                .p_5()
                                .rounded(px(12.0))
                                .border_1()
                                .border_color(palette::border_soft())
                                .child(
                                    text("Generated videos will appear here.")
                                        .text_xs()
                                        .text_center()
                                        .text_color(palette::text_muted),
                                )
                        },
                    ))
                    .child(each(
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
                    )),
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
                .gap_0p5()
                .p_2p5()
                .rounded(px(12.0))
                .border_1()
                .border_color(move || {
                    if shown() {
                        palette::accent()
                    } else {
                        palette::border_soft()
                    }
                })
                .style_when(shown, |style| style.bg(palette::accent().opacity(0.1)))
                .style_when(move || !shown(), |style| style.bg(palette::inner()))
                .accessibility_label(move || {
                    SharedString::from(entry().map_or_else(
                        || "Show the clip".to_owned(),
                        |clip| {
                            format!("Show {}", clip.shows().chars().take(40).collect::<String>())
                        },
                    ))
                })
                .child(
                    text(move || entry().map_or_else(String::new, |clip| clip.headline()))
                        .text_size(px(10.0))
                        .font_family(MONO)
                        .number_of_lines(1)
                        .text_color(palette::text_subtle()),
                )
                .child(
                    text(move || {
                        entry().map_or_else(String::new, |clip| {
                            clip.shows().chars().take(60).collect::<String>()
                        })
                    })
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .number_of_lines(2)
                    .text_color(palette::text()),
                )
                .child(
                    text(move || entry().map_or_else(String::new, |clip| gallery_footnote(&clip)))
                        .text_size(px(10.0))
                        .font_family(MONO)
                        .text_color(palette::text_subtle()),
                ),
        )
        .child(when(entry().is_some(), move || {
            ghost_row_button(IconName::Trash, "Delete the clip", move || {
                video::delete_entry(&id.get_untracked());
            })
        }))
}

/// `{model} · I2V · {age}`: what a gallery line ends with, as the web's does;
/// the mark only of a clip made from a first frame.
fn gallery_footnote(clip: &VideoEntry) -> String {
    let mut parts = vec![clip.entry.model_id.clone()];
    if clip.meta.has_first_frame == Some(true) {
        parts.push("I2V".to_owned());
    }
    parts.push(clip.age());
    parts.join(" · ")
}
