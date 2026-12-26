//! The Runtime page: the device and its memory, the registered models with
//! where each is in its lifecycle and what to do about it, the jobs, and the
//! server itself, as `/health` and `/v1/runtime/*` report them.

use std::rc::Rc;

use nsh_base::{button, theme};
use nsh_core::prelude::*;

use crate::{
    api::dto::{JobRecord, ModelSnapshot, ModelState, StateHandle, format_bytes},
    store::{self, info, jobs, runtime},
    ui::{
        controls::typed_input,
        icons::{IconName, Tint, icon, spinning},
        palette, parts, web,
        web::{Look, text_mono},
    },
};

/// The page: what the server says of itself in four cards, then its models
/// and, beside them, its jobs and saved states (the web Studio's), with the
/// last error of a load or unload in a red banner over them.
pub fn runtime_page() -> impl IntoElement {
    let wide = signal(false);
    // The web's `xl` breakpoint is the window's own width, 1280: four cards
    // across, each as wide as the web's then (284 with the room's 20 on
    // either side and 12 between them). Measured on the page itself, since
    // a scroller's bar inside it takes of the room.
    view()
        .flex_1()
        .min_h_0()
        .on_layout(move |bounds: &Bounds<Points>| {
            wide.set(bounds.size.width.0 >= 1192.0);
        })
        .child(
            scroll().flex_1().child(
                view()
                    .flex_col()
                    .gap_5()
                    .p_5()
                    .child(runtime_head())
                    .child(error_banner())
                    .child(stat_cards(wide))
                    .child(when(move || wide.get(), runtime_wide).otherwise(runtime_narrow)),
            ),
        )
}

/// The last error of a load, an unload or the events, as the web Studio's
/// red banner; the next action that works takes it away.
fn error_banner() -> impl IntoElement {
    when(
        move || runtime().with(|state| state.last_error.is_some()),
        move || {
            view()
                .px_4()
                .py_2p5()
                .rounded(px(12.0))
                .border_1()
                .border_color(move || theme().destructive.opacity(0.3))
                .bg(move || theme().destructive.opacity(0.1))
                .child(
                    text(move || {
                        SharedString::from(
                            runtime().with(|state| state.last_error.clone().unwrap_or_default()),
                        )
                    })
                    .text_xs()
                    .text_color(move || theme().destructive),
                )
        },
    )
}

/// The page's head: the chip in its tile, the serif title, and what it says.
fn runtime_head() -> impl IntoElement {
    // The web's `flex flex-wrap items-center justify-between gap-3`: on a
    // window too narrow for both, the buttons drop under the title.
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_3()
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_3()
                .child(web::head_icon(IconName::Cpu, 36.0, 20.0, 0.15))
                .child(
                    view()
                        .flex_col()
                        .items_start()
                        .child(web::heading(
                            text("Runtime Control Plane")
                                .text_size(px(20.0))
                                .line_height(px(28.0))
                                .font_family(parts::SERIF)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(palette::text()),
                        ))
                        .child(
                            text(
                                "Shared GPU memory budget, on-demand model pinning & TTL \
                                 eviction, live async jobs, and Qwen4 Hybrid State pool",
                            )
                            .text_xs()
                            .text_color(palette::text_muted()),
                        ),
                ),
        )
        .child(
            view()
                .flex_row()
                .flex_shrink_0()
                .items_center()
                .gap_2()
                .child(web::panel_button(
                    Look::Plain,
                    "Refresh",
                    Some(IconName::Refresh),
                    || false,
                    store::refresh_runtime,
                ))
                .child(web::panel_button(
                    Look::Warn,
                    "Unload All Idle",
                    Some(IconName::Power),
                    store::any_model_busy,
                    || store::unload_model(None),
                )),
        )
}

/// The models beside the jobs and the states, on a wide window: in the
/// web's proportion, 1.35 to 0.95 of the width.
fn runtime_wide() -> impl IntoElement {
    view()
        .flex_row()
        .items_start()
        .gap_5()
        .child(
            view()
                .flex_1()
                .flex_grow(1.35)
                .min_w_0()
                .child(models_section()),
        )
        .child(
            view()
                .flex_1()
                .flex_grow(0.95)
                .min_w_0()
                .flex_col()
                .gap_5()
                .child(jobs_section())
                .child(states_section()),
        )
}

/// The models, then the jobs, then the states, on a narrow one.
fn runtime_narrow() -> impl IntoElement {
    view()
        .flex_col()
        .gap_5()
        .child(models_section())
        .child(jobs_section())
        .child(states_section())
}

/// The room the web Studio's `{" "}` leaves between a figure and what
/// follows it: a space of the figure's own face.
fn space_of(face: &'static str) -> f32 {
    measure_text(&format!("600 18px {face}"), " ").0
}

/// A card of one figure, as the web's: its name (`text-[11px] font-medium
/// text-[#8C8A82]`, a share at its right in mono), `mt-1` and the figure —
/// the web's 18 points — with `rest` after it at 12 in the subtle color, and
/// `mt-0.5` a line under it.
fn stat_card(
    label: &'static str,
    figure: impl Fn() -> SharedString + 'static,
    mono: bool,
    rest: impl Fn() -> SharedString + 'static,
    foot: impl Fn() -> SharedString + 'static,
    trailing: impl Fn() -> Option<SharedString> + 'static,
) -> impl IntoElement {
    let family = if mono { parts::MONO } else { parts::SERIF };
    let trailing = Rc::new(trailing);
    let has_trailing = trailing.clone();
    view()
        .flex_col()
        .items_start()
        .flex_1()
        .min_w_0()
        .p_4()
        .rounded(px(16.0))
        .bg(palette::card())
        .border_1()
        .border_color(palette::border())
        .child(
            view()
                .w_full()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    text(label)
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette::text_subtle()),
                )
                .child(when(
                    move || has_trailing().is_some(),
                    move || {
                        let trailing = trailing.clone();
                        text(move || trailing().unwrap_or_default())
                            .text_size(px(11.0))
                            .font_family(parts::MONO)
                            .text_color(move || theme().accent)
                    },
                )),
        )
        .child(
            view()
                .mt_1()
                .flex_row()
                .items_baseline()
                .gap(px(space_of(family)))
                .child(
                    text(figure)
                        .text_size(px(18.0))
                        .line_height(px(28.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .font_family(family)
                        .number_of_lines(1)
                        .text_color(move || theme().foreground),
                )
                .child(
                    text(rest)
                        .text_xs()
                        .font_family(family)
                        .number_of_lines(1)
                        .text_color(palette::text_subtle()),
                ),
        )
        .child(
            text(foot)
                .mt_0p5()
                .text_size(px(11.0))
                .font_family(parts::MONO)
                .text_color(palette::text_muted()),
        )
}

/// The four figures across the top: the device, its memory, the models in
/// it, and the work in flight.
fn stat_cards(wide: Signal<bool>) -> impl IntoElement {
    when(
        move || wide.get(),
        || {
            view()
                .flex_row()
                .items_start()
                .gap_3()
                .child(device_card())
                .child(memory_card())
                .child(resident_card())
                .child(work_card())
        },
    )
    .otherwise(|| {
        view()
            .flex_col()
            .gap_3()
            .child(
                view()
                    .flex_row()
                    .items_start()
                    .gap_3()
                    .child(device_card())
                    .child(memory_card()),
            )
            .child(
                view()
                    .flex_row()
                    .items_start()
                    .gap_3()
                    .child(resident_card())
                    .child(work_card()),
            )
    })
}

fn device_card() -> impl IntoElement {
    stat_card(
        "GPU Device",
        move || {
            SharedString::from(runtime().with(|state| {
                state.status.as_ref().map_or_else(
                    || "no server".to_owned(),
                    |status| status.device_name.clone(),
                )
            }))
        },
        false,
        || SharedString::from(""),
        move || {
            SharedString::from(runtime().with(|state| {
                // The backend, and the Metal tier on Apple Silicon, as the
                // web's card foot does.
                state.status.as_ref().map_or_else(String::new, |status| {
                    let tier = status
                        .metal_tier
                        .clone()
                        .map_or_else(String::new, |tier| format!(" · {}", tier.to_uppercase()));
                    format!("{}{tier}", status.backend.to_uppercase())
                })
            }))
        },
        || None,
    )
}

fn memory_card() -> impl IntoElement {
    #[allow(clippy::cast_precision_loss)] // byte counts as figures
    let fraction = move || {
        runtime().with(|state| {
            state.status.as_ref().map_or(0.0, |status| {
                if status.memory_budget_bytes == 0 {
                    0.0
                } else {
                    status.device_allocated_bytes as f32 / status.memory_budget_bytes as f32
                }
            })
        })
    };
    let percent = fraction;
    let bar_fraction = fraction;
    view()
        .flex_col()
        .items_start()
        .flex_1()
        .min_w_0()
        .p_4()
        .rounded(px(16.0))
        .bg(palette::card())
        .border_1()
        .border_color(palette::border())
        .child(
            view()
                .w_full()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    text("VRAM / Unified Memory")
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette::text_subtle()),
                )
                .child(text_mono(
                    move || {
                        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                        // a share of the memory, 0..=100
                        let percent = (percent() * 100.0).round().min(100.0) as u32;
                        SharedString::from(format!("{percent}%"))
                    },
                    11.0,
                    palette::accent,
                )),
        )
        .child(
            // `mt-1`: the figure at the web's 18 points, the budget after it
            // at 12 in the subtle color, a space of the figure's face between.
            view()
                .mt_1()
                .flex_row()
                .items_baseline()
                .gap(px(space_of(parts::MONO)))
                .child(
                    text(move || {
                        SharedString::from(runtime().with(|state| {
                            state.status.as_ref().map_or_else(String::new, |status| {
                                format_bytes(status.device_allocated_bytes)
                            })
                        }))
                    })
                    .text_size(px(18.0))
                    .line_height(px(28.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .font_family(parts::MONO)
                    .number_of_lines(1)
                    .text_color(palette::text()),
                )
                .child(
                    text(move || {
                        SharedString::from(runtime().with(|state| {
                            state.status.as_ref().map_or_else(String::new, |status| {
                                format!("/ {}", format_bytes(status.memory_budget_bytes))
                            })
                        }))
                    })
                    .text_xs()
                    .font_family(parts::MONO)
                    .number_of_lines(1)
                    .text_color(palette::text_subtle()),
                ),
        )
        // `mt-2 h-1.5`: the share in use.
        .child(
            view()
                .mt_2()
                .w_full()
                .child(web::fraction_bar(6.0, bar_fraction)),
        )
}

fn resident_card() -> impl IntoElement {
    stat_card(
        "Resident Models",
        move || {
            // As the web's card: the server's own count of the models in
            // memory, over those it has registered.
            SharedString::from(
                runtime()
                    .with(|state| {
                        state
                            .status
                            .as_ref()
                            .map_or(0, |status| status.loaded_models)
                    })
                    .to_string(),
            )
        },
        true,
        move || {
            SharedString::from(runtime().with(|state| {
                let registered = state
                    .status
                    .as_ref()
                    .map_or(0, |status| status.registered_models);
                format!("/ {registered} registered")
            }))
        },
        move || {
            SharedString::from(runtime().with(|state| {
                let tracked = state
                    .status
                    .as_ref()
                    .map_or(0, |status| status.tracked_model_bytes);
                format!("Tracked: {}", format_bytes(tracked))
            }))
        },
        || None,
    )
}

fn work_card() -> impl IntoElement {
    stat_card(
        "Async Jobs & States",
        move || {
            SharedString::from(format!(
                "{} active",
                jobs().with(|jobs| store::working_job_count(jobs))
            ))
        },
        // As the web's card writes it: `{count} active` is the figure.
        true,
        move || {
            // As the web's span writes it, the space the figure's line
            // leaves before the dot inside it.
            SharedString::from(format!(
                " · {} GPU states",
                info().with(|info| info.states.len())
            ))
        },
        move || SharedString::from(format!("Total tracked jobs: {}", jobs().with(Vec::len))),
        || None,
    )
}

fn models_section() -> impl IntoElement {
    view()
        .flex_col()
        .gap_3()
        .p_4()
        .rounded(px(16.0))
        .bg(palette::card())
        .border_1()
        .border_color(palette::border())
        .child(section_title(move || {
            format!(
                "REGISTERED MODELS ({})",
                runtime().with(|state| state.models.len())
            )
        }))
        // The rows, 10 apart, only where there are any: an empty wrapper
        // would still take its gap.
        .child(when(
            move || runtime().with(|state| !state.models.is_empty()),
            move || {
                view().flex_col().gap(px(10.0)).child(each(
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
            },
        ))
        .child(when(
            move || runtime().with(|state| state.models.is_empty()),
            || {
                text("No models registered on this daemon.")
                    .text_xs()
                    .text_center()
                    .py_6()
                    .text_color(palette::text_subtle())
            },
        ))
}
fn model_row(id: ReadSignal<String>) -> impl IntoElement {
    let model = move || {
        runtime().with(|state| {
            state
                .models
                .iter()
                .find(|model| model.descriptor.id == id.get())
                .cloned()
        })
    };
    let state = move || model().map(|model| model.state);
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_3()
        .p(px(14.0))
        .rounded(px(12.0))
        .bg(palette::inner())
        .border_1()
        .border_color(palette::border_soft())
        // `space-y-1` round a 10-point line of four thirds, which the client
        // draws at 14: the room under the name is what the line leaves.
        .child(
            view()
                .flex_col()
                .gap(px(10.0 / 3.0))
                .items_start()
                .flex_1()
                .min_w_0()
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(
                            text(move || id.get())
                                .text_sm()
                                .font_family(parts::MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(palette::text()),
                        )
                        .child(state_pill(state))
                        // The web's own pill for a pinned model, beside its state.
                        .child(when(
                            move || model().is_some_and(|model| model.pinned),
                            pinned_pill,
                        )),
                )
                // What the server says of it, a span a thing, wrapping
                // between them as the web's row does.
                .child(dynamic(move || {
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .children(model_meta(model().as_ref()).into_iter().map(|span| {
                            // Under the row's `text-xs`, a line is four thirds
                            // of the size.
                            text(span)
                                .text_size(px(10.0))
                                .line_height(px(40.0 / 3.0))
                                .font_family(parts::MONO)
                                .text_color(palette::text_muted())
                        }))
                })),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_1p5()
                .child(ttl_field(id))
                .child(model_actions(id, model)),
        )
}

/// What the server says of a model, as the web Studio writes it, a span a
/// thing: the family, what it can do, the estimated size and, once it is
/// ready, what it really holds, then its leases, and its idle time when the
/// server names one.
fn model_meta(model: Option<&ModelSnapshot>) -> Vec<String> {
    use std::fmt::Write as _;
    let Some(model) = model else {
        return Vec::new();
    };
    let capabilities = model.descriptor.capabilities.join(", ");
    let mut size = format!("· est: {}", format_bytes(model.descriptor.estimated_bytes));
    if model.state == ModelState::Ready {
        let _ = write!(size, " (actual {})", format_bytes(model.allocated_bytes));
    }
    vec![
        format!("family: {}", model.descriptor.family),
        format!("· caps: {capabilities}"),
        size,
        format!("· leases: {}", model.active_leases),
    ]
    .into_iter()
    .chain(
        model
            .idle_seconds
            .map(|idle| format!("· idle: {}s", idle.round())),
    )
    .collect()
}

/// `TTL(s)` and the field: how long the model stays once idle. It shows what
/// the user typed, else the TTL the server gave the model (its own, else its
/// default), and sends only what the user typed. The web's is a number
/// field, with a stepper at its right that counts by a second.
fn ttl_field(id: ReadSignal<String>) -> impl IntoElement {
    let model_id = move || id.get_untracked().clone();
    view()
        .flex_row()
        .items_center()
        .gap_1()
        // The web's label is `text-[10px]` in the system's own face.
        .child(
            text("TTL(s)")
                .text_size(px(10.0))
                .line_height(px(40.0 / 3.0))
                .text_color(palette::text_muted()),
        )
        .child(
            view()
                .relative()
                .w(px(64.0))
                // `py-1` round an 11-point line under `text-xs`, and the edge.
                .h(px(24.0 + 2.0 / 3.0))
                .child(
                    typed_input()
                        .multiline(false)
                        .value(move || store::ttl_of(&model_id()))
                        .on_change(move |text: &str| {
                            store::set_ttl(&model_id(), text);
                        })
                        .placeholder("default")
                        .label("TTL in seconds")
                        .h_full()
                        .pl(px(8.0))
                        .pr(px(18.0))
                        .text_size(px(11.0))
                        .font_family(parts::MONO)
                        .rounded(px(8.0))
                        .border_1()
                        .border_color(palette::border())
                        .bg(palette::card())
                        .text_color(palette::text())
                        .w_full(),
                )
                .child(
                    view()
                        .absolute()
                        .right(px(2.0))
                        .top(px(2.0))
                        .flex_col()
                        .items_center()
                        .child(ttl_step(&id, IconName::ChevronUp, "One second more", 1))
                        .child(ttl_step(&id, IconName::ChevronDown, "One second less", -1)),
                ),
        )
}

/// One half of a TTL field's stepper: pressed, the TTL counts by `by` a
/// second, never under zero.
fn ttl_step(
    id: &ReadSignal<String>,
    glyph: IconName,
    name: &'static str,
    by: i64,
) -> impl IntoElement {
    let id = *id;
    button()
        .on_press(move || {
            let shown = store::ttl_of(id.get_untracked().as_str());
            #[allow(clippy::cast_sign_loss)]
            // a count of seconds from the field, 0 when it says nothing
            let now = shown.trim().parse::<i64>().unwrap_or(0);
            let next = if by > 0 {
                now.saturating_add(by)
            } else {
                now.saturating_sub(-by)
            }
            .max(0);
            store::set_ttl(id.get_untracked().as_str(), &next.to_string());
        })
        .accessibility_label(name)
        .w(px(12.0))
        .h(px(10.0))
        .items_center()
        .justify_center()
        .active(|style| style.opacity(0.5))
        .child(
            icon()
                .name(glyph)
                .size(9.0)
                .tint(move || Tint::from(palette::text_muted())),
        )
}

fn model_actions(
    id: ReadSignal<String>,
    model: impl Fn() -> Option<ModelSnapshot> + Copy + 'static,
) -> impl IntoElement {
    let ready = move || matches!(model().map(|model| model.state), Some(ModelState::Ready));
    let busy = move || store::runtime_busy(id.get_untracked().as_str());
    let leased = move || model().is_some_and(|model| model.active_leases > 0);
    let pinned = computed(move || model().is_some_and(|model| model.pinned));
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_1p5()
        // A model loading or unloading shows Load and Pin, both inert, the
        // spinner inside Load while it works.
        .child(when(
            move || !ready(),
            move || {
                view()
                    .flex_row()
                    .items_center()
                    .gap_1p5()
                    .child(web::compact_button_before(
                        Look::Fill,
                        when(busy, move || {
                            spinning(IconName::LoaderCircle, 12.0, palette::on_accent())
                        }),
                        "Load",
                        None,
                        busy,
                        move || store::load_model(id.get_untracked().as_str(), false),
                    ))
                    .child(web::compact_button(
                        Look::Tint,
                        "Pin",
                        Some(IconName::Pin),
                        busy,
                        move || store::load_model(id.get_untracked().as_str(), true),
                    ))
            },
        ))
        .child(when(ready, move || {
            view()
                .flex_row()
                .items_center()
                .gap_1p5()
                .child(web::compact_button_as(
                    Look::Plain,
                    move || SharedString::from(if pinned.get() { "Unpin" } else { "Pin" }),
                    "Pin",
                    Some(IconName::Pin),
                    || false,
                    busy,
                    move || store::load_model(id.get_untracked().as_str(), !pinned.get_untracked()),
                ))
                .child(web::compact_button(
                    Look::Danger,
                    "Unload",
                    Some(IconName::Power),
                    move || busy() || leased(),
                    move || store::unload_model(Some(id.get_untracked().as_str())),
                ))
        }))
}

fn pinned_pill() -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_1()
        .px_2()
        .py_0p5()
        .rounded(px(999.0))
        .bg(palette::accent().opacity(0.15))
        .child(
            icon()
                .name(IconName::Pin)
                .size(10.0)
                .tint(move || Tint::from(palette::accent_deep())),
        )
        .child(
            text("Pinned")
                .text_size(px(10.0))
                .line_height(px(40.0 / 3.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(palette::accent_deep()),
        )
}

fn state_pill(state: impl Fn() -> Option<ModelState> + Copy + 'static) -> impl IntoElement {
    let colors = move || match state() {
        Some(ModelState::Ready) => (palette::ok().opacity(0.15), palette::ok()),
        Some(ModelState::Loading | ModelState::Unloading) => {
            (palette::warn_wash().opacity(0.15), palette::warn())
        }
        _ => (palette::well(), palette::text_body()),
    };
    view()
        .px_2()
        .py_0p5()
        .rounded(px(999.0))
        .bg(move || colors().0)
        .child(
            text_mono(
                move || {
                    SharedString::from(
                        state().map_or_else(String::new, |state| state.label().to_uppercase()),
                    )
                },
                10.0,
                move || colors().1,
            )
            .line_height(px(40.0 / 3.0))
            .font_weight(FontWeight::MEDIUM),
        )
}

/// The saved states the server keeps in its pool, each freeable.
fn states_section() -> impl IntoElement {
    view()
        .flex_col()
        .gap_3()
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
                .child(titled(IconName::Database, move || {
                    format!(
                        "RESIDENT QWEN4 HYBRID STATES ({})",
                        info().with(|info| info.states.len())
                    )
                }))
                .child(
                    button()
                        .on_press(store::refresh_runtime)
                        .accessibility_label("Refresh the states")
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
            move || info().with(|info| info.states.is_empty()),
            || {
                text("No pinned `/v1/state` KV/DeltaNet handles resident.")
                    .text_xs()
                    .text_center()
                    .py_4()
                    .text_color(palette::text_subtle())
            },
        ))
        // The rows, 6 apart, only where there are any.
        .child(when(
            move || info().with(|info| !info.states.is_empty()),
            move || {
                view().flex_col().gap_1p5().child(each(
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
                ))
            },
        ))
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
        .px_3()
        .py_2()
        .rounded(px(12.0))
        .bg(palette::inner())
        .border_1()
        .border_color(palette::border_soft())
        .child(
            view()
                .flex_row()
                .items_baseline()
                .gap_2()
                .flex_1()
                .min_w_0()
                .child(
                    text(move || id.get())
                        .text_size(px(11.0))
                        .font_family(parts::MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .number_of_lines(1)
                        .text_color(palette::text()),
                )
                .child(
                    text(move || {
                        handle().map_or_else(String::new, |state: StateHandle| {
                            format!("{} tok", state.tokens)
                        })
                    })
                    .text_size(px(11.0))
                    .font_family(parts::MONO)
                    .text_color(palette::text_subtle()),
                )
                .child(
                    text(move || {
                        handle()
                            .and_then(|state| state.bytes)
                            .map_or_else(String::new, format_bytes)
                    })
                    .text_size(px(11.0))
                    .font_family(parts::MONO)
                    .text_color(palette::text_subtle()),
                ),
        )
        .child(
            button()
                .on_press(move || store::delete_state(&id.get_untracked()))
                .accessibility_label("Free GPU state")
                .p_1()
                .rounded(px(4.0))
                .active(|s| s.bg(palette::danger().opacity(0.15)))
                .child(
                    icon()
                        .name(IconName::Trash)
                        .size(14.0)
                        .tint(move || Tint::from(palette::danger())),
                ),
        )
}

fn jobs_section() -> impl IntoElement {
    view()
        .flex_col()
        .gap_3()
        .p_4()
        .rounded(px(16.0))
        .bg(palette::card())
        .border_1()
        .border_color(palette::border())
        .child(titled(IconName::Activity, move || {
            format!("ASYNC JOBS ({})", jobs().with(Vec::len))
        }))
        // The rows, 8 apart, only where there are any.
        .child(when(
            move || jobs().with(|jobs| !jobs.is_empty()),
            move || {
                view().flex_col().gap_2().child(each(
                    || {
                        jobs()
                            .with(|jobs| jobs.iter().map(|job| job.id.clone()).collect::<Vec<_>>())
                    },
                    Clone::clone,
                    |id, _| job_row(id),
                ))
            },
        ))
        .child(when(
            move || jobs().with(Vec::is_empty),
            || {
                text("No async multimodal jobs recorded yet.")
                    .text_xs()
                    .text_center()
                    .py_4()
                    .text_color(palette::text_subtle())
            },
        ))
}

/// A card's name, as the web Studio's small caps label.
fn section_title(title: impl Fn() -> String + 'static) -> impl IntoElement {
    // The web's: `text-xs font-semibold tracking-wider uppercase`.
    text(move || SharedString::from(title()))
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .letter_spacing(px(0.6))
        .text_color(palette::text_muted())
}

/// A card's name as [`section_title`], led by its mark in the brand's
/// color (the web Studio's `Async Jobs` and `Resident … States`).
fn titled(glyph: IconName, title: impl Fn() -> String + 'static) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_1p5()
        .child(
            icon()
                .name(glyph)
                .size(14.0)
                .tint(move || Tint::from(palette::accent())),
        )
        .child(section_title(title))
}

/// One job: what it is and where it is, its stage, a bar across the row,
/// and its error in red when it failed, as the web Studio's row.
fn job_row(id: ReadSignal<String>) -> impl IntoElement {
    let job = job_of(id);
    view()
        .flex_col()
        .gap_2()
        .p_3()
        .rounded(px(12.0))
        .bg(palette::inner())
        .border_1()
        .border_color(palette::border_soft())
        .child(job_head(id))
        .child(web::fraction_bar(6.0, move || {
            #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
            // a 0..1 progress
            {
                job.with(|job| job.as_ref().map_or(0.0, |job| job.progress)) as f32
            }
        }))
        .child(when(
            move || job.with(|job| job.as_ref().is_some_and(|job| job.error.is_some())),
            move || {
                text(move || {
                    job.with(|job| {
                        job.as_ref()
                            .and_then(|job| job.error.clone())
                            .unwrap_or_default()
                    })
                })
                .text_size(px(11.0))
                .text_color(palette::danger())
            },
        ))
}

/// The job `id` as the server last reported it.
fn job_of(id: ReadSignal<String>) -> Memo<Option<JobRecord>> {
    computed(move || jobs().with(|jobs| jobs.iter().find(|job| job.id == id.get()).cloned()))
}

/// A job's first line, as the web's row: the capability as an upper-case
/// tag, the model, the state as the server names it, the stage under them,
/// and Cancel while the job goes.
fn job_head(id: ReadSignal<String>) -> impl IntoElement {
    let job = job_of(id);
    let active = move || job.with(|job| job.as_ref().is_some_and(|job| !job.state.is_terminal()));
    view()
        .flex_row()
        .items_start()
        .gap_2()
        .child(
            view()
                .flex_col()
                .gap_1()
                .items_start()
                .flex_1()
                .min_w_0()
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            text(move || {
                                job.with(|job| {
                                    job.as_ref().map_or_else(String::new, |job| {
                                        job.capability.to_uppercase()
                                    })
                                })
                            })
                            .text_size(px(11.0))
                            .font_family(parts::MONO)
                            .px_1p5()
                            .py_0p5()
                            .rounded(px(4.0))
                            .bg(palette::accent().opacity(0.15))
                            .text_color(palette::accent_deep()),
                        )
                        .child(
                            text(move || {
                                job.with(|job| {
                                    job.as_ref().map_or_default(|job| job.model_id.clone())
                                })
                            })
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .number_of_lines(1)
                            .text_color(palette::text()),
                        )
                        .child(
                            text(move || {
                                job.with(|job| {
                                    job.as_ref().map_or_else(String::new, |job| {
                                        job.state.as_str().to_owned()
                                    })
                                })
                            })
                            .text_size(px(11.0))
                            .text_color(palette::text_muted()),
                        ),
                )
                .child(
                    text(move || {
                        job.with(|job| job.as_ref().map_or_default(|job| job.stage.clone()))
                    })
                    .text_size(px(11.0))
                    .number_of_lines(1)
                    .text_color(palette::text_body()),
                ),
        )
        .child(when(active, move || {
            web::compact_button(
                Look::Danger,
                "Cancel",
                Some(IconName::XClose),
                // Inert while the page is busy with this job, as the web's is.
                move || store::runtime_busy(id.get_untracked().as_str()),
                move || store::cancel_job(&id.get_untracked()),
            )
        }))
}
