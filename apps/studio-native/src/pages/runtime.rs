//! The Runtime page: the device and its memory, and the registered models
//! with where each is in its lifecycle, as `/v1/runtime/*` reports them.

use nsh_base::theme;
use nsh_core::prelude::*;

use crate::{
    api::dto::{ModelState, format_bytes},
    store::runtime,
    ui::parts::{Tone, bar, pill},
};

/// The page.
pub fn runtime_page() -> impl IntoElement {
    view()
        .flex_1()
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
        .child(
            text("Models")
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || theme().foreground),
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

fn status_card() -> impl IntoElement {
    let status = move || {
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
            text(move || {
                status().map_or_else(
                    || "Not connected".to_owned(),
                    |(device, backend)| format!("{device} · {backend}"),
                )
            })
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(move || theme().foreground),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_3()
                .child(bar(240.0, move || {
                    // Byte counts as a fraction of a budget: a float's mantissa is plenty.
                    #[allow(clippy::cast_precision_loss)]
                    let fraction = runtime().with(|state| {
                        state.status.as_ref().map_or(0.0, |status| {
                            if status.memory_budget_bytes == 0 {
                                0.0
                            } else {
                                status.device_allocated_bytes as f32
                                    / status.memory_budget_bytes as f32
                            }
                        })
                    });
                    fraction
                }))
                .child(
                    text(move || {
                        runtime().with(|state| {
                            state.status.as_ref().map_or_else(String::new, |status| {
                                format!(
                                    "{} of {} on the device",
                                    format_bytes(status.device_allocated_bytes),
                                    format_bytes(status.memory_budget_bytes)
                                )
                            })
                        })
                    })
                    .text_sm()
                    .text_color(move || theme().muted_foreground),
                ),
        )
        .child(when(
            move || runtime().with(|state| state.last_error.is_some()),
            || {
                text(move || runtime().with(|state| state.last_error.clone().unwrap_or_default()))
                    .text_xs()
                    .text_color(move || theme().destructive)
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
    let tone = move || match model.with(|model| model.as_ref().map(|model| model.state)) {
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
                .child(
                    text(move || id.get())
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || theme().foreground),
                )
                .child(
                    text(move || {
                        model.with(|model| {
                            model.as_ref().map_or_default(|model| {
                                format!(
                                    "{} · {} on load",
                                    model.descriptor.family,
                                    format_bytes(model.descriptor.estimated_bytes)
                                )
                            })
                        })
                    })
                    .text_xs()
                    .text_color(move || theme().muted_foreground),
                ),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_3()
                .child(
                    text(move || {
                        model.with(|model| {
                            model
                                .as_ref()
                                .map_or_default(|model| format_bytes(model.allocated_bytes))
                        })
                    })
                    .text_xs()
                    .tabular_nums()
                    .text_color(move || theme().muted_foreground),
                )
                .child(pill(
                    move || {
                        model.with(|model| {
                            model
                                .as_ref()
                                .map_or_default(|model| model.state.label().to_owned())
                        })
                    },
                    tone,
                )),
        )
}
