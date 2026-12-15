//! The Kids page: a topic and what kind of story, on the left; the storyboard
//! the model wrote and the episode rendered from it, on the right.

use nsh_base::theme;
use nsh_core::prelude::*;

use crate::{
    store::kids::{self, CATEGORIES, KidsState, StoryboardView},
    ui::{
        controls::{choice_field, primary_button, secondary_button, toggle_field},
        form::bound_field,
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
            view()
                .flex_1()
                .flex_col()
                .gap_4()
                .min_h_0()
                .child(storyboard())
                .child(episode()),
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
    dynamic(move || {
        let Some(shown) = kids::kids().with(KidsState::view) else {
            return text("No storyboard yet: give it a topic and write one.")
                .text_sm()
                .text_color(move || theme().muted_foreground)
                .into_element();
        };
        view()
            .flex_col()
            .gap_2()
            .p_4()
            .rounded(move || theme().radius)
            .bg(move || theme().card)
            .border_1()
            .border_color(move || theme().border)
            .child(
                text(shown.title.clone())
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(move || theme().foreground),
            )
            .child(
                text(meta_line(&shown))
                    .text_xs()
                    .text_color(move || theme().muted_foreground),
            )
            .child(
                view()
                    .flex_col()
                    .gap_2()
                    .children(shown.scenes.iter().enumerate().map(|(index, scene)| {
                        let heading = if scene.duration_secs > 0.0 {
                            format!(
                                "{}. {} · {:.0} s",
                                index + 1,
                                scene.title,
                                scene.duration_secs
                            )
                        } else {
                            format!("{}. {}", index + 1, scene.title)
                        };
                        view()
                            .flex_col()
                            .gap_1()
                            .items_start()
                            .child(
                                text(heading)
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(move || theme().foreground),
                            )
                            .child(
                                text(scene.narration.clone())
                                    .text_xs()
                                    .text_color(move || theme().muted_foreground),
                            )
                    })),
            )
            .into_element()
    })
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
