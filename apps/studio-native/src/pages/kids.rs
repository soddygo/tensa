//! The Kids page: a topic and what kind of story, on the left; the storyboard
//! the model wrote and the episode rendered from it, on the right.

use nsh_base::{input, theme};
use nsh_core::prelude::*;

use crate::{
    store::kids::{self, CATEGORIES, KidsState, SceneField, StoryboardView},
    ui::{
        controls::{
            choice, choice_field, ghost_icon_button, primary_button, secondary_button, toggle_field,
        },
        form::bound_field,
        icons::IconName,
        parts::job_progress,
    },
};

/// The page.
pub fn kids_page() -> impl IntoElement {
    view()
        .flex_1()
        .flex_row()
        .min_h_0()
        .gap_4()
        .p_5()
        .child(form())
        .child(
            scroll().flex_1().child(
                view()
                    .flex_col()
                    .gap_4()
                    .child(storyboard())
                    .child(episode()),
            ),
        )
}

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
            text("Make a kids' episode")
                .text_lg()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || theme().foreground),
        )
        .child(bound_field(
            kids::kids,
            "What it is about",
            |state| state.topic.clone(),
            |state, value| state.topic = value,
        ))
        .child(category_choice())
        .child(
            view()
                .flex_row()
                .gap_3()
                .items_start()
                .child(view().flex_1().child(bound_field(
                    kids::kids,
                    "Language",
                    |state| state.language.clone(),
                    |state, value| state.language = value,
                )))
                .child(view().flex_1().child(bound_field(
                    kids::kids,
                    "Ages",
                    |state| state.age.clone(),
                    |state, value| state.age = value,
                ))),
        )
        .child(extra_fields())
        .child(when(
            move || kids::kids().with(|state| state.error.is_some()),
            || {
                text(move || kids::kids().with(|state| state.error.clone().unwrap_or_default()))
                    .text_xs()
                    .text_color(move || theme().destructive)
            },
        ))
        .child(when(
            move || kids::kids().with(|state| state.writing),
            || {
                text("Writing the storyboard…")
                    .text_xs()
                    .text_color(move || theme().muted_foreground)
            },
        ))
        .child(job_progress(
            move || kids::kids().with(|state| state.job.clone()),
            300.0,
        ))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(secondary_button("Write storyboard", || {
                    let _ = kids::write_storyboard();
                }))
                .child(when(
                    move || kids::kids().with(|state| state.storyboard.is_some() && !state.busy()),
                    || {
                        primary_button("Render episode", || {
                            let _ = kids::render();
                        })
                    },
                ))
                .child(when(
                    move || kids::kids().with(KidsState::busy),
                    || secondary_button("Cancel", kids::cancel),
                )),
        )
}

fn preset_choice() -> impl IntoElement {
    choice_field(
        "Or start from a preset",
        move || None,
        CATEGORIES
            .iter()
            .map(|(_, label)| (SharedString::from(*label), SharedString::from(*label)))
            .collect(),
        "a preset storyboard",
        |picked: &SharedString| {
            if let Some((id, _)) = CATEGORIES
                .iter()
                .find(|(_, label)| *label == picked.as_str())
            {
                kids::load_preset(id);
            }
        },
    )
}

/// The switches and the preset storyboards the form ends with.
fn extra_fields() -> impl IntoElement {
    view()
        .flex_col()
        .gap_3()
        .child(toggle_field(
            "Render offline",
            || kids::kids().with(|state| state.offline),
            |on| kids::update(move |state| state.offline = on),
        ))
        .child(toggle_field(
            "Burn in the narration",
            || kids::kids().with(|state| state.burn_subtitles),
            |on| kids::update(move |state| state.burn_subtitles = on),
        ))
        .child(preset_choice())
}

fn category_choice() -> impl IntoElement {
    choice_field(
        "Kind of story",
        move || {
            Some(SharedString::from(kids::kids().with(|state| {
                CATEGORIES
                    .iter()
                    .find(|(id, _)| *id == state.category)
                    .map_or_else(|| state.category.clone(), |(_, label)| (*label).to_owned())
            })))
        },
        CATEGORIES
            .iter()
            .map(|(_, label)| (SharedString::from(*label), SharedString::from(*label)))
            .collect(),
        "Kind of story",
        |picked: &SharedString| {
            if let Some((id, _)) = CATEGORIES
                .iter()
                .find(|(_, label)| *label == picked.as_str())
            {
                let id = (*id).to_owned();
                kids::update(move |state| state.category = id);
            }
        },
    )
}

fn storyboard() -> impl IntoElement {
    when(
        move || kids::kids().with(|state| state.storyboard.is_some()),
        || storyboard_card().into_element(),
    )
    .otherwise(|| {
        text("No storyboard yet: give it a topic and write one.")
            .text_sm()
            .text_color(move || theme().muted_foreground)
            .into_element()
    })
}

/// The storyboard with its scenes, each editable before the episode renders.
fn storyboard_card() -> impl IntoElement {
    view()
        .flex_col()
        .gap_2()
        .p_4()
        .rounded(move || theme().radius)
        .bg(move || theme().card)
        .border_1()
        .border_color(move || theme().border)
        .child(
            text(move || kids::kids().with(|state| state.view().map_or_default(|view| view.title)))
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || theme().foreground),
        )
        .child(
            text(move || {
                kids::kids().with(|state| state.view().map_or_default(|view| meta_line(&view)))
            })
            .text_xs()
            .text_color(move || theme().muted_foreground),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(
                    text(move || {
                        kids::kids().with(|state| {
                            format!(
                                "{} scenes",
                                state.view().map_or(0, |view| view.scenes.len())
                            )
                        })
                    })
                    .text_xs()
                    .text_color(move || theme().muted_foreground),
                )
                .child(secondary_button("Add scene", kids::add_scene)),
        )
        .child(view().flex_col().gap_3().child(each(
            || {
                kids::kids().with(|state| {
                    state
                        .view()
                        .map_or_else(Vec::new, |view| (0..view.scenes.len()).collect::<Vec<_>>())
                })
            },
            Clone::clone,
            |index, _| scene_editor(index),
        )))
}

/// One scene: its title, what is said over it, what it shows, and how it
/// renders.
fn scene_editor(index: ReadSignal<usize>) -> impl IntoElement {
    view()
        .flex_col()
        .gap_2()
        .p_2()
        .rounded(move || theme().radius)
        .border_1()
        .border_color(move || theme().border)
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    text(move || format!("Scene {}", index.get() + 1))
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().muted_foreground),
                )
                .child(ghost_icon_button(
                    IconName::Trash,
                    "Remove the scene",
                    move || kids::remove_scene(index.get_untracked()),
                )),
        )
        .child(scene_input(index, SceneField::Title, "Title"))
        .child(scene_input(index, SceneField::Narration, "Narration"))
        .child(scene_input(index, SceneField::VisualPrompt, "Shows"))
        .child(scene_duration(index))
        .child(
            view()
                .flex_row()
                .gap_2()
                .items_center()
                .child(choice(
                    move || {
                        let value = kids::kids().with(|state| {
                            kids::scene_field(state, index.get(), SceneField::RenderMode)
                        });
                        crate::store::kids::RENDER_MODES
                            .iter()
                            .find(|(code, _)| *code == value)
                            .map(|(_, label)| SharedString::from(*label))
                    },
                    crate::store::kids::RENDER_MODES
                        .iter()
                        .map(|(_, label)| (SharedString::from(*label), SharedString::from(*label)))
                        .collect(),
                    "Renders as",
                    "Renders as",
                    move |picked: &SharedString| {
                        if let Some((code, _)) = crate::store::kids::RENDER_MODES
                            .iter()
                            .find(|(_, label)| *label == picked.as_str())
                        {
                            let code = (*code).to_owned();
                            kids::edit_scene(index.get_untracked(), SceneField::RenderMode, code);
                        }
                    },
                ))
                .child(choice(
                    move || {
                        let value = kids::kids().with(|state| {
                            kids::scene_field(state, index.get(), SceneField::Motion)
                        });
                        crate::store::kids::MOTIONS
                            .iter()
                            .find(|(code, _)| *code == value)
                            .map(|(_, label)| SharedString::from(*label))
                    },
                    crate::store::kids::MOTIONS
                        .iter()
                        .map(|(_, label)| (SharedString::from(*label), SharedString::from(*label)))
                        .collect(),
                    "Motion",
                    "Motion",
                    move |picked: &SharedString| {
                        if let Some((code, _)) = crate::store::kids::MOTIONS
                            .iter()
                            .find(|(_, label)| *label == picked.as_str())
                        {
                            let code = (*code).to_owned();
                            kids::edit_scene(index.get_untracked(), SceneField::Motion, code);
                        }
                    },
                )),
        )
}

/// How long a scene lasts, in seconds (`1..=60`).
fn scene_duration(index: ReadSignal<usize>) -> impl IntoElement {
    view()
        .flex_col()
        .gap_1()
        .items_start()
        .child(
            text("Seconds")
                .text_xs()
                .text_color(move || theme().muted_foreground),
        )
        .child(
            input()
                .multiline(false)
                .value(move || {
                    kids::kids().with(|state| {
                        state
                            .view()
                            .and_then(|view| view.scenes.get(index.get()).cloned())
                            .map_or_else(String::new, |scene| {
                                if scene.duration_secs > 0.0 {
                                    format!("{:.1}", scene.duration_secs)
                                } else {
                                    String::new()
                                }
                            })
                    })
                })
                .on_change(move |text: &str| {
                    if let Ok(secs) = text.trim().parse::<f64>() {
                        kids::edit_scene_duration(index.get_untracked(), secs);
                    }
                })
                .placeholder("Seconds")
                .label("Seconds")
                .h_8()
                .px_2()
                .text_xs()
                .w(px(90.0))
                .rounded(move || theme().radius)
                .border_1()
                .border_color(move || theme().input)
                .bg(move || theme().background)
                .text_color(move || theme().foreground)
                .focus(|s| s.border_color(move || theme().ring)),
        )
}

/// A text of a scene, bound both ways.
fn scene_input(
    index: ReadSignal<usize>,
    field: SceneField,
    label: &'static str,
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
            input()
                .multiline(false)
                .value(move || {
                    kids::kids().with(|state| kids::scene_field(state, index.get(), field))
                })
                .on_change(move |text: &str| {
                    kids::edit_scene(index.get_untracked(), field, text.to_owned());
                })
                .placeholder(label)
                .label(label)
                .h_8()
                .px_2()
                .text_xs()
                .rounded(move || theme().radius)
                .border_1()
                .border_color(move || theme().input)
                .bg(move || theme().background)
                .text_color(move || theme().foreground)
                .focus(|s| s.border_color(move || theme().ring))
                .w_full(),
        )
}

fn meta_line(view: &StoryboardView) -> String {
    let mut parts = Vec::new();
    if !view.category.is_empty() {
        parts.push(view.category.clone());
    }
    if !view.language.is_empty() {
        parts.push(view.language.clone());
    }
    if !view.target_age.is_empty() {
        parts.push(format!("ages {}", view.target_age));
    }
    parts.join(" · ")
}

fn episode() -> impl IntoElement {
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
                    text("Episode")
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                )
                .child(when(
                    move || kids::kids().with(|state| state.latest.is_some()),
                    || secondary_button("Save", kids::save_latest),
                )),
        )
        .child(dynamic(move || {
            let Some(episode) = kids::kids().with(|state| state.latest.clone()) else {
                return text("Nothing yet: write a storyboard and render it.")
                    .text_sm()
                    .text_color(move || theme().muted_foreground)
                    .into_element();
            };
            view()
                .flex_col()
                .gap_2()
                .child(
                    video(episode.url())
                        .controls(true)
                        .w_full()
                        .max_w(px(760.0))
                        .aspect_ratio(16.0 / 9.0)
                        .rounded(move || theme().radius)
                        .bg(move || theme().muted),
                )
                .child(
                    text(episode.title)
                        .text_sm()
                        .number_of_lines(2)
                        .text_color(move || theme().foreground),
                )
                .into_element()
        }))
}
