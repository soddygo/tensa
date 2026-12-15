//! The Runtime page: the device and its memory, the registered models with
//! where each is in its lifecycle and what to do about it, the jobs, and the
//! server itself, as `/health` and `/v1/runtime/*` report them.

use nsh_base::{button, theme};
use nsh_core::prelude::*;

use crate::{
    api::dto::{JobState, ModelState, StateHandle, format_bytes},
    store::{self, active_job_count, info, jobs, runtime},
    ui::{
        controls::ghost_row_button,
        icons::IconName,
        parts::{Tone, bar, pill},
    },
};

/// The page.
pub fn runtime_page() -> impl IntoElement {
    view().flex_1().min_h_0().child(
        scroll().flex_1().child(
            view()
                .flex_col()
                .gap_4()
                .p_5()
                .child(
                    text("Runtime")
                        .text_lg()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                )
                .child(status_card())
                .child(models_section())
                .child(states_section())
                .child(jobs_section()),
        ),
    )
}

fn status_card() -> impl IntoElement {
    let device = move || {
        runtime().with(|state| {
            state
                .status
                .as_ref()
                .map(|status| (status.device_name.clone(), status.backend.clone()))
        })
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
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(
                    text(move || {
                        device().map_or_else(
                            || "Not connected".to_owned(),
                            |(device, backend)| format!("{device} · {backend}"),
                        )
                    })
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(move || theme().foreground),
                )
                .child(info_pills()),
        )
        .child(memory_row())
        .child(when(
            move || runtime().with(|state| state.last_error.is_some()),
            || {
                text(move || runtime().with(|state| state.last_error.clone().unwrap_or_default()))
                    .text_xs()
                    .text_color(move || theme().destructive)
            },
        ))
}

/// What the server says of itself: its version, and how many states it keeps.
fn info_pills() -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(when(
            move || info().with(|info| info.health.is_some()),
            move || {
                pill(
                    move || {
                        info().with(|info| {
                            info.health.as_ref().map_or_else(String::new, |health| {
                                format!("tensa {}", health.version)
                            })
                        })
                    },
                    || Tone::Neutral,
                )
            },
        ))
        .child(when(
            move || info().with(|info| info.state_count.is_some()),
            move || {
                pill(
                    move || {
                        info()
                            .with(|info| format!("{} saved states", info.state_count.unwrap_or(0)))
                    },
                    || Tone::Neutral,
                )
            },
        ))
}

/// The device's memory against its budget, and how many models are resident.
fn memory_row() -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_3()
        .child(bar(240.0, move || {
            runtime().with(|state| {
                state.status.as_ref().map_or(0.0, |status| {
                    if status.memory_budget_bytes == 0 {
                        0.0
                    } else {
                        #[allow(clippy::cast_precision_loss)] // bytes as a fraction
                        {
                            status.device_allocated_bytes as f32 / status.memory_budget_bytes as f32
                        }
                    }
                })
            })
        }))
        .child(
            text(move || {
                runtime().with(|state| {
                    state.status.as_ref().map_or_else(String::new, |status| {
                        format!(
                            "{} of {} on the device · {} of {} models resident",
                            format_bytes(status.device_allocated_bytes),
                            format_bytes(status.memory_budget_bytes),
                            state
                                .models
                                .iter()
                                .filter(|model| model.state == ModelState::Ready)
                                .count(),
                            state.models.len()
                        )
                    })
                })
            })
            .text_sm()
            .text_color(move || theme().muted_foreground),
        )
}

fn models_section() -> impl IntoElement {
    view()
        .flex_col()
        .gap_2()
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    text("Models")
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                )
                .child(when(
                    move || {
                        runtime().with(|state| {
                            state
                                .models
                                .iter()
                                .any(|model| model.state != ModelState::Unloaded)
                        })
                    },
                    || secondary_button("Unload all", || store::unload_model(None)),
                )),
        )
        .child(each(
            || {
                runtime().with(|state| {
                    state
                        .models
                        .iter()
                        .map(|model| model.descriptor.id.clone())
                        .collect::<Vec<_>>()
                })
            },
            Clone::clone,
            |id, _| model_row(id),
        ))
        .child(when(
            move || runtime().with(|state| state.models.is_empty()),
            || {
                text("No models registered: is `tensa serve` running?")
                    .text_sm()
                    .text_color(move || theme().muted_foreground)
            },
        ))
}

fn model_row(id: ReadSignal<String>) -> impl IntoElement {
    let model = computed(move || {
        runtime().with(|state| {
            state
                .models
                .iter()
                .find(|model| model.descriptor.id == id.get())
                .cloned()
        })
    });
    let state = move || model.with(|model| model.as_ref().map(|model| model.state));
    let tone = move || match state() {
        Some(ModelState::Ready) => Tone::Accent,
        _ => Tone::Neutral,
    };
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_3()
        .py_2()
        .px_3()
        .rounded(move || theme().radius)
        .bg(move || theme().card)
        .border_1()
        .border_color(move || theme().border)
        .child(
            view()
                .flex_col()
                .gap_1()
                .items_start()
                .flex_1()
                .child(
                    text(move || id.get())
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || theme().foreground),
                )
                .child(
                    text(move || {
                        model.with(|model| {
                            model.as_ref().map_or_else(String::new, |model| {
                                let capabilities = model.descriptor.capabilities.join(", ");
                                let loaded = format_bytes(model.allocated_bytes);
                                let size = format_bytes(model.descriptor.estimated_bytes);
                                let pins = if model.pinned { " · pinned" } else { "" };
                                format!("{capabilities} · {loaded} of {size}{pins}")
                            })
                        })
                    })
                    .text_xs()
                    .text_color(move || theme().muted_foreground),
                ),
        )
        .child(pill(
            move || {
                model.with(|model| {
                    model
                        .as_ref()
                        .map_or_else(String::new, |model| model.state.label().to_owned())
                })
            },
            tone,
        ))
        .child(when(
            move || matches!(state(), Some(ModelState::Unloaded)),
            move || {
                view()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(primary_button("Load", move || {
                        store::load_model(&id.get_untracked(), false);
                    }))
                    .child(secondary_button("Load and pin", move || {
                        store::load_model(&id.get_untracked(), true);
                    }))
            },
        ))
        .child(when(
            move || matches!(state(), Some(ModelState::Ready | ModelState::Loading)),
            move || {
                secondary_button("Unload", move || {
                    store::unload_model(Some(&id.get_untracked()));
                })
            },
        ))
}

/// The saved states the server keeps in its pool, each freeable.
fn states_section() -> impl IntoElement {
    view()
        .flex_col()
        .gap_2()
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    text("Saved states")
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                )
                .child(
                    text(move || format!("{} kept", info().with(|info| info.states.len())))
                        .text_xs()
                        .text_color(move || theme().muted_foreground),
                ),
        )
        .child(when(
            move || info().with(|info| info.states.is_empty()),
            || {
                text("No saved states: a reply with \"Save a state per reply\" on keeps one.")
                    .text_xs()
                    .text_color(move || theme().muted_foreground)
            },
        ))
        .child(view().flex_col().gap_1().child(each(
            || {
                info().with(|info| {
                    info.states
                        .iter()
                        .map(|state| state.state_id.clone())
                        .collect::<Vec<_>>()
                })
            },
            Clone::clone,
            |id, _| state_row(id),
        )))
}

fn state_row(id: ReadSignal<String>) -> impl IntoElement {
    let handle = move || {
        info().with(|info| {
            info.states
                .iter()
                .find(|state| state.state_id == id.get())
                .cloned()
        })
    };
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .px_2()
        .py_1p5()
        .rounded(move || theme().radius)
        .border_1()
        .border_color(move || theme().border)
        .child(
            text(move || id.get())
                .text_xs()
                .text_color(move || theme().foreground),
        )
        .child(
            text(move || {
                handle().map_or_else(String::new, |state: StateHandle| {
                    format!("{} tok", state.tokens)
                })
            })
            .text_xs()
            .text_color(move || theme().muted_foreground),
        )
        .child(
            text(move || {
                handle().map_or_else(String::new, |state| format!("{} s old", state.age_secs))
            })
            .text_xs()
            .text_color(move || theme().muted_foreground),
        )
        .child(view().flex_1())
        .child(ghost_row_button(
            IconName::Trash,
            "Free the state",
            move || {
                store::delete_state(&id.get_untracked());
            },
        ))
}

fn jobs_section() -> impl IntoElement {
    view()
        .flex_col()
        .gap_2()
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    text("Jobs")
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                )
                .child(
                    text(move || {
                        let active = jobs().with(|jobs| active_job_count(jobs));
                        if active == 0 {
                            String::new()
                        } else {
                            format!("{active} running · refreshed every 5 s")
                        }
                    })
                    .text_xs()
                    .text_color(move || theme().muted_foreground),
                ),
        )
        .child(each(
            || jobs().with(|jobs| jobs.iter().map(|job| job.id.clone()).collect::<Vec<_>>()),
            Clone::clone,
            |id, _| job_row(id),
        ))
        .child(when(
            move || jobs().with(Vec::is_empty),
            || {
                text("No generation jobs yet.")
                    .text_sm()
                    .text_color(move || theme().muted_foreground)
            },
        ))
}

fn job_row(id: ReadSignal<String>) -> impl IntoElement {
    let job =
        computed(move || jobs().with(|jobs| jobs.iter().find(|job| job.id == id.get()).cloned()));
    let tone = move || match job.with(|job| job.as_ref().map(|job| job.state)) {
        Some(JobState::Completed) => Tone::Accent,
        Some(JobState::Failed) => Tone::Danger,
        _ => Tone::Neutral,
    };
    view()
        .flex_row()
        .items_center()
        .gap_3()
        .py_2()
        .px_3()
        .rounded(move || theme().radius)
        .bg(move || theme().card)
        .border_1()
        .border_color(move || theme().border)
        .child(
            view()
                .flex_col()
                .gap_1()
                .items_start()
                .flex_1()
                .child(
                    text(move || {
                        job.with(|job| {
                            job.as_ref().map_or_default(|job| {
                                format!("{} · {}", job.capability, job.model_id)
                            })
                        })
                    })
                    .text_sm()
                    .text_color(move || theme().foreground),
                )
                .child(
                    text(move || {
                        job.with(|job| {
                            job.as_ref()
                                .and_then(|job| {
                                    job.error.clone().or_else(|| Some(job.stage.clone()))
                                })
                                .unwrap_or_default()
                        })
                    })
                    .text_xs()
                    .text_color(move || theme().muted_foreground),
                ),
        )
        .child(bar(120.0, move || {
            #[allow(clippy::cast_possible_truncation)] // a 0..1 progress as f32
            {
                job.with(|job| job.as_ref().map_or(0.0, |job| job.progress)) as f32
            }
        }))
        .child(pill(
            move || {
                job.with(|job| {
                    job.as_ref()
                        .map_or_else(String::new, |job| job.state.label().to_owned())
                })
            },
            tone,
        ))
        .child(when(
            move || job.with(|job| job.as_ref().is_some_and(|job| !job.state.is_terminal())),
            move || secondary_button("Cancel", move || store::cancel_job(&id.get_untracked())),
        ))
}

/// A button of the surface's fill and a border: the page's secondary action.
fn secondary_button(label: &'static str, on_press: impl Fn() + 'static) -> impl IntoElement {
    button()
        .on_press(on_press)
        .px_3()
        .py_1p5()
        .rounded(move || theme().radius)
        .border_1()
        .border_color(move || theme().border)
        .active(|s| s.opacity(0.6))
        .accessibility_label(label)
        .child(text(label).text_xs().text_color(move || theme().foreground))
}

/// A button of the brand's fill: the page's primary action.
fn primary_button(label: &'static str, on_press: impl Fn() + 'static) -> impl IntoElement {
    button()
        .on_press(on_press)
        .px_3()
        .py_1p5()
        .rounded(move || theme().radius)
        .bg(move || theme().primary)
        .active(|s| s.opacity(0.6))
        .accessibility_label(label)
        .child(
            text(label)
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || theme().primary_foreground),
        )
}
