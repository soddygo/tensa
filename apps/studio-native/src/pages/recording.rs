//! The recording studio: datasets of clips to say, recorded here with the
//! microphone, exported for training the voice (`LoRA`).

use nsh_base::{button, theme};
use nsh_core::prelude::*;

use crate::{
    store::recording::{self, STYLES},
    ui::{
        controls::{choice_field, ghost_row_button, primary_button, secondary_button},
        form::{bound_area, bound_field},
        icons::IconName,
        parts::{Tone, meter, pill},
    },
};

/// The studio: the datasets on the left, the one open with its clips on the
/// right.
pub fn recording_studio() -> impl IntoElement {
    recording::load();
    view()
        .flex_1()
        .flex_row()
        .min_h_0()
        .gap_4()
        .child(datasets())
        .child(clips())
}

fn datasets() -> impl IntoElement {
    view()
        .w(px(300.0))
        .flex_col()
        .gap_2()
        .min_h_0()
        .child(
            text("Datasets")
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || theme().foreground),
        )
        .child(
            scroll()
                .flex_1()
                .child(view().flex_col().gap_1().child(each(
                    || {
                        recording::recording().with(|state| {
                            state
                                .datasets
                                .iter()
                                .map(|dataset| dataset.name.clone())
                                .collect::<Vec<_>>()
                        })
                    },
                    Clone::clone,
                    |name, _| dataset_row(name),
                ))),
        )
        .child(
            view()
                .flex_row()
                .items_end()
                .gap_2()
                .child(view().flex_1().child(bound_field(
                    recording::recording,
                    "New dataset",
                    |state| state.new_name.clone(),
                    |state, value| state.new_name = value,
                )))
                .child(secondary_button("Create", || {
                    let _ = recording::create();
                })),
        )
}

fn dataset_row(name: ReadSignal<String>) -> impl IntoElement {
    let summary = move || {
        recording::recording().with(|state| {
            state
                .datasets
                .iter()
                .find(|dataset| dataset.name == name.get())
                .cloned()
        })
    };
    view()
        .flex_row()
        .items_center()
        .gap_1()
        .child(
            button()
                .on_press(move || recording::open(&name.get_untracked()))
                .accessibility_label(move || SharedString::from(name.get()))
                .flex_col()
                .items_start()
                .flex_1()
                .px_2()
                .py_1p5()
                .rounded(move || theme().radius)
                .active(|s| s.bg(move || theme().accent))
                .style_when(
                    move || {
                        recording::recording()
                            .with(|state| state.active_name() == Some(name.get().as_str()))
                    },
                    |style| style.bg(theme().accent),
                )
                .child(
                    text(move || name.get())
                        .text_sm()
                        .number_of_lines(1)
                        .text_color(move || theme().foreground),
                )
                .child(
                    text(move || {
                        summary().map_or_else(String::new, |dataset| {
                            format!(
                                "{} / {} recorded · {:.0} s",
                                dataset.recorded_clips,
                                dataset.total_clips,
                                dataset.recorded_duration_secs
                            )
                        })
                    })
                    .text_xs()
                    .text_color(move || theme().muted_foreground),
                ),
        )
        .child(ghost_row_button(
            IconName::Trash,
            "Delete the dataset",
            move || {
                recording::delete_dataset(&name.get_untracked());
            },
        ))
}

fn clips() -> impl IntoElement {
    view()
        .flex_1()
        .flex_col()
        .gap_3()
        .min_h_0()
        .child(dynamic(move || {
            let Some(dataset) = recording::recording().with(|state| state.active.clone()) else {
                return text("Pick a dataset on the left, or make one.")
                    .text_sm()
                    .text_color(move || theme().muted_foreground)
                    .into_element();
            };
            view()
                .flex_col()
                .gap_3()
                .min_h_0()
                .flex_1()
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            text(dataset.name.clone())
                                .text_lg()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(move || theme().foreground),
                        )
                        .child(secondary_button("Export for training", recording::export)),
                )
                .child(when(
                    move || recording::recording().with(|state| state.exported.is_some()),
                    || {
                        text(move || {
                            recording::recording().with(|state| {
                                state.exported.as_ref().map_or_else(String::new, |export| {
                                    format!(
                                        "Exported {} clips ({} train, {} validation) to {}",
                                        export.total_exported,
                                        export.train_clips,
                                        export.val_clips,
                                        export.export_dir
                                    )
                                })
                            })
                        })
                        .text_xs()
                        .text_color(move || theme().muted_foreground)
                    },
                ))
                .child(when(
                    move || recording::recording().with(|state| state.recording),
                    recording_meter,
                ))
                .child(
                    scroll()
                        .flex_1()
                        .child(view().flex_col().gap_1().child(each(
                            move || {
                                recording::recording().with(|state| {
                                    state.active.as_ref().map_or_else(Vec::new, |dataset| {
                                        dataset.clips.iter().map(|clip| clip.id.clone()).collect()
                                    })
                                })
                            },
                            Clone::clone,
                            |id, _| clip_row(id),
                        ))),
                )
                .child(add_clip_row())
                .into_element()
        }))
        .child(when(
            move || recording::recording().with(|state| state.error.is_some()),
            || {
                text(move || {
                    recording::recording().with(|state| state.error.clone().unwrap_or_default())
                })
                .text_xs()
                .text_color(move || theme().destructive)
            },
        ))
}

/// What the microphone hears while a clip records: the time and the level.
fn recording_meter() -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(
            text(move || {
                recording::recording().with(|state| {
                    format!(
                        "Recording… {}.{} s",
                        state.elapsed_ms / 1000,
                        (state.elapsed_ms % 1000) / 100
                    )
                })
            })
            .text_xs()
            .tabular_nums()
            .text_color(move || theme().destructive),
        )
        .child(meter(px(200.0), px(16.0), move || {
            vec![recording::recording().with(|state| state.level)]
        }))
}

fn clip_row(id: ReadSignal<String>) -> impl IntoElement {
    let clip = move || {
        recording::recording().with(|state| {
            state.active.as_ref().and_then(|dataset| {
                dataset
                    .clips
                    .iter()
                    .find(|clip| clip.id == id.get())
                    .cloned()
            })
        })
    };
    let this_recording = move || {
        recording::recording().with(|state| {
            state.recording && state.recording_clip.as_deref() == Some(id.get().as_str())
        })
    };
    let clip_id = id.get_untracked();
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(
            view()
                .flex_col()
                .gap_1()
                .items_start()
                .flex_1()
                .child(
                    text(move || clip().map_or_default(|clip| clip.text))
                        .text_sm()
                        .number_of_lines(2)
                        .text_color(move || theme().foreground),
                )
                .child(
                    text(move || {
                        clip().map_or_else(String::new, |clip| {
                            let metrics = clip.metrics.map_or_else(String::new, |metrics| {
                                format!(" · {:.1} s", metrics.duration_secs)
                            });
                            format!("{}{metrics}", clip.style)
                        })
                    })
                    .text_xs()
                    .text_color(move || theme().muted_foreground),
                ),
        )
        .child(pill(
            move || {
                clip().map_or_else(String::new, |clip| {
                    if clip.recorded {
                        "recorded".to_owned()
                    } else {
                        "to record".to_owned()
                    }
                })
            },
            move || {
                if clip().is_some_and(|clip| clip.recorded) {
                    Tone::Accent
                } else {
                    Tone::Neutral
                }
            },
        ))
        .child(recorded_play_button(id))
        .child(secondary_button(
            if this_recording() { "Stop" } else { "Record" },
            move || {
                if this_recording() {
                    recording::stop_recording();
                } else {
                    recording::start_recording(&clip_id);
                }
            },
        ))
        .child(ghost_row_button(
            IconName::Trash,
            "Delete the clip",
            move || {
                recording::delete_clip(&id.get_untracked());
            },
        ))
}

/// Plays the recording of a clip, once it has one.
fn recorded_play_button(id: ReadSignal<String>) -> impl IntoElement {
    let recorded = move || {
        recording::recording().with(|state| {
            state
                .active
                .as_ref()
                .and_then(|dataset| dataset.clips.iter().find(|clip| clip.id == id.get()))
                .is_some_and(|clip| clip.recorded)
        })
    };
    when(recorded, move || {
        let url = recording::recording().with(|state| {
            state.active_name().map(|name| {
                crate::store::url(&format!(
                    "/v1/audio/datasets/{}/clips/{}/audio",
                    crate::api::encode_path(name),
                    crate::api::encode_path(&id.get_untracked())
                ))
            })
        });
        let Some(url) = url else {
            return view().into_element();
        };
        crate::ui::playback::play_button(format!("dataset-clip-{}", id.get_untracked()), url)
            .into_element()
    })
}

/// The text of the next clips, its delivery, and the button that adds them.
fn add_clip_row() -> impl IntoElement {
    view()
        .flex_col()
        .gap_2()
        .child(bound_area(
            recording::recording,
            "Text to add as clips",
            70.0,
            |state| state.new_text.clone(),
            |state, value| state.new_text = value,
        ))
        .child(
            view()
                .flex_row()
                .items_end()
                .gap_2()
                .child(
                    view().flex_1().child(choice_field(
                        "Delivery",
                        move || {
                            let style = recording::recording().with(|state| state.style.clone());
                            STYLES
                                .iter()
                                .find(|(value, _)| *value == style)
                                .map(|(_, label)| SharedString::from(*label))
                                .or(Some(SharedString::from("Natural")))
                        },
                        STYLES
                            .iter()
                            .map(|(_, label)| {
                                (SharedString::from(*label), SharedString::from(*label))
                            })
                            .collect(),
                        "Delivery",
                        |picked: &SharedString| {
                            if let Some((value, _)) =
                                STYLES.iter().find(|(_, label)| *label == picked.as_str())
                            {
                                let value = (*value).to_owned();
                                recording::update(move |state| state.style = value);
                            }
                        },
                    )),
                )
                .child(primary_button("Add clips", || {
                    let _ = recording::add_clips();
                })),
        )
        .child(
            text(move || {
                format!(
                    "Tip: {}",
                    recording::style_tip(&recording::recording().with(|state| state.style.clone()))
                )
            })
            .text_xs()
            .text_color(move || theme().muted_foreground),
        )
}
