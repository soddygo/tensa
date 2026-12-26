//! The Advanced API Lab, as the web Studio's lays it out: over the training
//! server's low-level sessions API. The sessions it opens and the one it
//! follows with what that one's stream says, a step run by hand and the
//! adapter exported, a sample from the base and the tuned weights, and the
//! way back to the wizard.

use std::rc::Rc;

use nsh_base::{button, checkbox, text_view::Inline, theme};
use nsh_core::{element::Styled, prelude::*};

use crate::{
    api::{
        dto::format_bytes,
        train::{SampledCompletion, TrainEventRecord, TrainSessionInfo},
    },
    pages::train::nll_chart,
    store::{
        train::{self, TrainView},
        train_lab::{self as lab, BaseQuant, Chart, LabState},
    },
    ui::{
        area::{AreaStyle, area},
        controls::tick_square,
        icons::{IconName, Tint, icon},
        palette,
        parts::MONO,
        web::{self, Dress, Fill, Look, Room, Shape},
    },
};

/// The least each of the lab's two columns is wide before the right one goes
/// under the left (the web Studio's `xl` breakpoint).
const COLUMN: f32 = 420.0;

/// The Advanced API Lab, shown while it is the page's view.
pub fn advanced_lab() -> impl IntoElement {
    when(
        move || train::train().with(|state| state.view == TrainView::Lab),
        || {
            view()
                .w_full()
                .min_w_0()
                .flex_col()
                .gap_5()
                .child(banner())
                .child(kpis())
                .child(columns(sessions_card, telemetry_card))
                .child(columns(step_card, compare_card))
        },
    )
}

/// The gap between the grid's columns, as the lab's rows give it (`gap-4`).
const COLUMN_GAP: f32 = 16.0;

/// One of the lab's two rows: the web's `xl:grid-cols-12`, its left card
/// over five columns and its right over seven, 16 between them; under `xl`
/// one over the other. Five twelfths of the width beside seven is not quite
/// what five columns of the grid are, for a column's share holds the gaps
/// inside it too: the wider card starts from a basis that gives them back,
/// and the two then end where the grid's do.
fn columns<L: IntoElement, R: IntoElement>(
    left: impl FnOnce() -> L,
    right: impl FnOnce() -> R,
) -> impl IntoElement {
    view()
        .flex_row()
        .flex_wrap()
        .items_start()
        .gap(px(COLUMN_GAP))
        .child(
            view()
                .flex_1()
                .flex_grow(5.0)
                .min_w(px(COLUMN))
                .flex_col()
                .child(left()),
        )
        .child(
            view()
                .flex_1()
                .flex_grow(7.0)
                .basis(px(COLUMN_GAP * 2.0 / 5.0))
                .min_w(px(COLUMN))
                .flex_col()
                .child(right()),
        )
}

/// What the lab is, and the way back to the wizard for a plain fine-tune:
/// one sentence, wrapping word by word as the web Studio's does.
fn banner() -> impl IntoElement {
    view()
        .rounded(px(12.0))
        .border_1()
        .border_color(palette::border())
        .bg(palette::card())
        .px_3p5()
        .py_2()
        .child(
            web::sentence()
                .inlines(vec![
                    web::strong("Advanced API Lab"),
                    Inline::text(" exposes the low-level 7-primitive HTTP/SSE Trainer API ("),
                    web::code("/v1/train/sessions/*"),
                    Inline::text(
                        ") for custom multi-turn agent RL or external distillation scripts. For \
                         standard SFT/DPO/GRPO fine-tuning, use ",
                    ),
                    web::link("Guided Fine-Tuning", "#guided-fine-tuning"),
                    Inline::text("."),
                ])
                .tone(Tint::from(palette::text_muted()))
                .on_link_press(move |_: &String| train::set_view(TrainView::Guided)),
        )
}

/// The tone of the lab's small figures and names: `#7D7B74`.
fn faint() -> AdaptiveColor {
    AdaptiveColor::rgb(0x007D_7B74, 0x007D_7B74)
}

/// A card's title: its glyph in the brand's color, then its name.
fn title(glyph: IconName, name: &'static str) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(
            icon()
                .name(glyph)
                .size(16.0)
                .tint(move || Tint::from(palette::accent())),
        )
        .child(
            text(name)
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || theme().foreground),
        )
}

/// A figure in the monospace face: `size` points in `tone`, on the line
/// the web gives that size.
fn mono(
    words: impl IntoReactive<SharedString> + 'static,
    size: f32,
    tone: impl Fn() -> AdaptiveColor + 'static,
) -> Text {
    text(words)
        .text_size(px(size))
        .line_height(px(web::line_of(size)))
        .font_family(MONO)
        .text_color(tone)
}

/// A figure of the lab: the monospace face at Tailwind's size `step` gives
/// (`text_2xl`, `text_lg`, on the line it gives it), semibold, in `tone`.
fn figure(
    words: impl IntoReactive<SharedString> + 'static,
    step: fn(Text) -> Text,
    tone: impl Fn() -> AdaptiveColor + 'static,
) -> Text {
    step(text(words))
        .font_family(MONO)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(tone)
}

// --- The first row: what the server has -------------------------------------

/// The lab's figures: the sessions open and the one followed's step, its
/// latest measures, and the runs recorded.
fn kpis() -> impl IntoElement {
    view()
        .flex_row()
        .flex_wrap()
        .gap_3()
        .child(kpi("Active Sessions", open_sessions()))
        .child(kpi("Selected Step", selected_step()))
        .child(kpi("Latest Loss / Grad Norm", latest_measures()))
        .child(kpi("Recorded CLI Runs", recorded_runs()))
}

/// One figure of the lab's first row: its name in small caps over its value.
fn kpi(label: &'static str, value: impl IntoElement) -> impl IntoElement {
    web::card()
        .flex_1()
        .min_w(px(200.0))
        .flex_col()
        .child(
            // The web's: `text-[11px] font-medium uppercase tracking-wider`.
            text(label.to_ascii_uppercase())
                .text_size(px(11.0))
                .letter_spacing(px(0.55))
                .font_weight(FontWeight::MEDIUM)
                .text_color(faint),
        )
        .child(view().mt_1().child(value))
}

/// How many sessions are open, and how many the server allows: the count
/// at `text-2xl`, the allowance at `text-sm`, on one baseline.
fn open_sessions() -> impl IntoElement {
    view()
        .flex_row()
        .items_baseline()
        .gap_1p5()
        .child(figure(
            move || {
                SharedString::from(
                    train::train()
                        .with(|state| state.sessions.len())
                        .to_string(),
                )
            },
            Styled::text_2xl,
            palette::text,
        ))
        .child(
            text(move || {
                SharedString::from(format!(
                    " / {}",
                    train::train().with(|state| state.max_sessions)
                ))
            })
            .font_family(MONO)
            .text_sm()
            .text_color(faint),
        )
}

/// The step the session followed is at.
fn selected_step() -> impl IntoElement {
    figure(
        move || {
            SharedString::from(
                lab::selected().map_or_else(|| "—".to_owned(), |session| session.step.to_string()),
            )
        },
        Styled::text_2xl,
        palette::text,
    )
}

/// The latest loss and the latest gradient norm, when each came, at `text-lg`.
fn latest_measures() -> impl IntoElement {
    view()
        .flex_row()
        .items_baseline()
        .gap_1p5()
        .child(figure(
            move || {
                SharedString::from(
                    lab::lab()
                        .with(|state| lab::latest(state, Chart::Loss))
                        .map_or_else(|| "—".to_owned(), |loss| format!("{loss:.4}")),
                )
            },
            Styled::text_lg,
            palette::accent,
        ))
        .child(text(" / ").font_family(MONO).text_lg().text_color(faint))
        .child(figure(
            move || {
                SharedString::from(
                    lab::lab()
                        .with(|state| lab::latest(state, Chart::GradNorm))
                        .map_or_else(|| "—".to_owned(), |norm| format!("{norm:.3}")),
                )
            },
            Styled::text_lg,
            blue,
        ))
}

/// How many runs the CLI recorded.
fn recorded_runs() -> impl IntoElement {
    figure(
        move || SharedString::from(train::train().with(|state| state.runs.len()).to_string()),
        Styled::text_2xl,
        palette::text,
    )
}

// --- The sessions -----------------------------------------------------------

/// The sessions: what one is opened with, the way to open one, and the ones
/// open, each with the way to close it.
fn sessions_card() -> impl IntoElement {
    web::card()
        .flex_col()
        .gap_4()
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_2()
                .child(title(IconName::Plus, "Interactive Training Sessions"))
                .child(mono("/v1/train/sessions", 11.0, faint)),
        )
        .child(session_form())
        .child(session_controls())
        .child(sessions_list())
}

/// What a session is opened with: the model, the base's quantization, the
/// adapter's rank and how much faster its `B` matrices learn.
fn session_form() -> impl IntoElement {
    view()
        .flex_row()
        .flex_wrap()
        .gap_2p5()
        .child(
            view().w_full().child(labeled(
                "Model Directory or Preset",
                web::field_in(
                    lab::lab,
                    "deepseek-r1-1.5b or /path/to/model",
                    Dress::new(Room::RegularWide, Fill::Cream)
                        .mono()
                        .rounded(12.0),
                    |state: &LabState| state.model_input.clone(),
                    |state, value| state.model_input = value,
                ),
            )),
        )
        .child(
            view().flex_1().min_w(px(190.0)).child(labeled(
                "Base Quantization",
                web::choice_in(
                    move || {
                        Some(SharedString::from(
                            lab::lab().with(|state| state.quant).wire(),
                        ))
                    },
                    BaseQuant::CHOICES
                        .iter()
                        .map(|(_, words, wire)| {
                            (SharedString::from(*wire), SharedString::from(*words))
                        })
                        .collect(),
                    "Q4 QLoRA (smallest VRAM)",
                    "Base Quantization",
                    |wire| {
                        if let Some(quant) = BaseQuant::from_wire(wire) {
                            lab::update(move |state| state.quant = quant);
                        }
                    },
                    Dress::new(Room::RegularWide, Fill::Cream).rounded(12.0),
                ),
            )),
        )
        .child(
            view()
                .flex_1()
                .min_w(px(190.0))
                .flex_col()
                .gap_1()
                .child(form_label("LoRA Rank / LoRA+"))
                .child(
                    view()
                        .flex_row()
                        .gap_2()
                        .child(view().flex_1().child(web::field_in(
                            lab::lab,
                            "16",
                            Dress::new(Room::Regular, Fill::Cream).mono().rounded(12.0),
                            |state| state.rank.clone(),
                            |state, value| state.rank = value,
                        )))
                        .child(view().flex_1().child(web::field_in(
                            lab::lab,
                            "4.0",
                            Dress::new(Room::Regular, Fill::Cream).mono().rounded(12.0),
                            |state| state.lora_plus.clone(),
                            |state, value| state.lora_plus = value,
                        ))),
                ),
        )
}

/// The optimizer's own setting, and the way to open the session.
fn session_controls() -> impl IntoElement {
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_2()
        .child(
            checkbox()
                .checked(move || lab::lab().with(|state| state.optim_8bit))
                .on_change(move |on: &bool| {
                    let on = *on;
                    lab::update(move |state| state.optim_8bit = on);
                })
                .accessibility_label("8-bit AdamW (3.94x smaller optimizer state)")
                .flex_row()
                .items_center()
                .gap_2()
                .indicator_style(|style| style.size(px(16.0)).items_center().justify_center())
                .indicator(tick_square(move || {
                    lab::lab().with(|state| state.optim_8bit)
                }))
                .child(
                    text("8-bit AdamW (3.94x smaller optimizer state)")
                        .text_xs()
                        .text_color(palette::text_muted()),
                ),
        )
        .child(web::shaped_button_as(
            Shape::Panel,
            Look::Fill,
            "Start Session",
            "Start Session",
            || Some(IconName::Play),
            creating,
            move || creating() || lab::lab().with(|state| state.model_input.trim().is_empty()),
            lab::create_session,
        ))
}

/// The sessions open, each with the way to close it, or what the lab says
/// when there are none.
fn sessions_list() -> impl IntoElement {
    view()
        .flex_col()
        .gap_2()
        .border_t_1()
        .border_color(palette::border_soft())
        .pt_3()
        .child(when(
            move || train::train().with(|state| state.sessions.is_empty()),
            no_sessions,
        ))
        .child(each(
            move || train::train().with(|state| state.sessions.clone()),
            |session: &TrainSessionInfo| session.session_id.clone(),
            |session, _| session_card(session),
        ))
}

/// Whether a session is being opened.
fn creating() -> bool {
    lab::lab().with(|state| state.creating)
}

/// A field's label in the lab's voice: 11 points, medium, muted.
fn form_label(label: &'static str) -> impl IntoElement {
    text(label)
        .text_size(px(11.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(palette::text_muted())
}

/// A label over a field, with a breath of air between them.
fn labeled(label: &'static str, field: impl IntoElement) -> impl IntoElement {
    view()
        .flex_col()
        .gap_1()
        .child(form_label(label))
        .child(field)
}

/// What the lab says when no session is open: a sentence with its route in
/// code, wrapping as the web Studio's does.
fn no_sessions() -> impl IntoElement {
    web::sentence()
        .inlines(vec![
            Inline::text("No active GPU training sessions. Start one above or connect via "),
            web::code("POST /v1/train/sessions"),
            Inline::text("."),
        ])
        .tone(Tint::from(faint()))
}

/// One open session: what it trains and how far it is, and the way to close
/// it. The one followed is washed in the brand's color.
fn session_card(session: ReadSignal<TrainSessionInfo>) -> impl IntoElement {
    let session = session.get_untracked();
    let id = session.session_id.clone();
    let close_id = id.clone();
    let chosen_id = id.clone();
    let pressed_id = id.clone();
    let chosen =
        move || train::train().with(|state| state.selected_session.as_deref() == Some(&chosen_id));
    let fill = Rc::new(chosen);
    let line = Rc::clone(&fill);
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .rounded(px(12.0))
        .p_3()
        .border_1()
        .border_color(move || {
            if line() {
                palette::accent()
            } else {
                palette::border_soft()
            }
        })
        .bg(move || {
            if fill() {
                palette::accent().opacity(0.08)
            } else {
                palette::inner()
            }
        })
        .child(
            button()
                .on_press(move || train::select_session(&pressed_id))
                .accessibility_label(format!("Session {id}"))
                .flex_1()
                .min_w_0()
                .flex_col()
                .items_start()
                .gap_0p5()
                .child(
                    text(format!(
                        "{} · {} ({}L)",
                        session.session_id, session.model_type, session.num_layers
                    ))
                    .text_xs()
                    .font_family(MONO)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(move || theme().foreground)
                    .number_of_lines(1),
                )
                .child(
                    text(format!(
                        "step {} · base {} + trainer {} · {:.2}M LoRA",
                        session.step,
                        format_bytes(bytes(session.base_memory_bytes)),
                        format_bytes(bytes(session.trainer_memory_bytes)),
                        million(session.trainable_params)
                    ))
                    .text_size(px(11.0))
                    .text_color(palette::text_muted())
                    .number_of_lines(1),
                ),
        )
        .child(
            button()
                .on_press(move || lab::delete_session(&close_id))
                .accessibility_label("Close session and release GPU memory")
                .p_1p5()
                .rounded(px(8.0))
                .hover(|style| style.bg(palette::danger().opacity(0.15)))
                .child(
                    icon()
                        .name(IconName::Trash)
                        .size(14.0)
                        .tint(move || Tint::from(faint())),
                ),
        )
}

/// A count of bytes as the platform's own type words it.
fn bytes(count: usize) -> u64 {
    u64::try_from(count).unwrap_or(u64::MAX)
}

/// How many parameters, in millions, as the card words them.
#[allow(clippy::cast_precision_loss, reason = "a parameter count, in millions")]
fn million(count: usize) -> f64 {
    count as f64 / 1e6
}

// --- What the selected session's stream says ---------------------------------

/// The session followed's telemetry: its curve, the loss or the gradient
/// norm, and the latest of its events.
fn telemetry_card() -> impl IntoElement {
    web::card()
        .flex_col()
        .gap_3()
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .child(title(IconName::Activity, "Live SSE Telemetry"))
                .child(chart_switch()),
        )
        .child(dynamic(move || {
            let (points, chart) = lab::lab().with(|state| (lab::chart_points(state), state.chart));
            nll_chart(points, chart.label(), stroke_of(chart)).into_element()
        }))
        .child(event_log())
}

/// The curve's color: the brand's for the loss, blue for the gradient norm.
fn stroke_of(chart: Chart) -> AdaptiveColor {
    match chart {
        Chart::Loss => palette::accent(),
        Chart::GradNorm => blue(),
    }
}

/// Which measure the chart draws: the web Studio's switch, the one chosen
/// lifted out of the track in the color of its curve.
fn chart_switch() -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_1()
        .p_0p5()
        .rounded(px(12.0))
        .border_1()
        .border_color(palette::border())
        .bg(palette::inner())
        .child(chart_segment("NLL Loss", Chart::Loss))
        .child(chart_segment("Grad Norm", Chart::GradNorm))
}

/// One side of the switch.
fn chart_segment(label: &'static str, chart: Chart) -> impl IntoElement {
    let chosen = move || lab::lab().with(|state| state.chart == chart);
    let fill = Rc::new(chosen);
    let words = Rc::clone(&fill);
    button()
        .on_press(move || lab::set_chart(chart))
        .accessibility_label(label)
        .px_2p5()
        .py_1()
        .rounded(px(8.0))
        .style_when(move || fill(), |style| style.bg(lifted()))
        .child(
            text(label)
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || {
                    if words() {
                        stroke_of(chart)
                    } else {
                        palette::text_muted()
                    }
                }),
        )
}

/// The latest events of the session followed, the newest first, in a list
/// that scrolls past its height.
fn event_log() -> impl IntoElement {
    scroll()
        .max_h(px(144.0))
        .rounded(px(12.0))
        .border_1()
        .border_color(palette::border_soft())
        .bg(palette::inner())
        .p_2p5()
        .child(when(
            move || lab::lab().with(|state| state.events.is_empty()),
            || {
                text("Waiting for SSE events…")
                    .text_size(px(11.0))
                    .font_family(MONO)
                    .text_color(faint())
            },
        ))
        .child(each(
            move || {
                lab::lab().with(|state| state.events.iter().take(15).cloned().collect::<Vec<_>>())
            },
            |event: &TrainEventRecord| {
                (
                    event.timestamp_ms,
                    event.kind.clone(),
                    event.step,
                    event.data.to_string(),
                )
            },
            event_row,
        ))
}

/// One event: what happened, and at which step with what measures, as the
/// server's compact JSON words them.
fn event_row(event: ReadSignal<TrainEventRecord>, index: ReadSignal<usize>) -> impl IntoElement {
    let event = event.get_untracked();
    let under = index.get_untracked() > 0;
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_2()
        .py_1()
        .when(under, |row| {
            row.border_t_1()
                .border_color(palette::border_soft().opacity(0.5))
        })
        .child(
            text(event.kind)
                .text_size(px(11.0))
                .font_family(MONO)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette::accent())
                .flex_shrink_0(),
        )
        .child(
            view().min_w_0().child(
                text(format!("step={} {}", event.step, event.data))
                    .text_size(px(11.0))
                    .font_family(MONO)
                    .text_color(palette::text_muted())
                    .number_of_lines(1),
            ),
        )
}

// --- A step by hand, and the export ------------------------------------------

/// A single training step run by hand on the session followed, and its
/// adapter written out.
fn step_card() -> impl IntoElement {
    web::card()
        .flex_col()
        .gap_3()
        .child(title(
            IconName::Sparkles,
            "Interactive Fine-Tune Step & PEFT Export",
        ))
        .child(labeled(
            "Prompt",
            // The web's field shows nothing while it is empty; its name
            // stays for assistive technology. A bare `<textarea>` leaves 6
            // under its line inside the label.
            view().mb(px(6.0)).child(
                area(
                    lab::lab,
                    "Prompt",
                    AreaStyle::CREAM,
                    2,
                    |state: &LabState| state.step_prompt.clone(),
                    |state, value| state.step_prompt = value,
                )
                .placeholder(""),
            ),
        ))
        .child(labeled(
            "Supervised Target Completion",
            view().mb(px(6.0)).child(
                area(
                    lab::lab,
                    "Supervised Target Completion",
                    AreaStyle::CREAM,
                    2,
                    |state| state.step_completion.clone(),
                    |state, value| state.step_completion = value,
                )
                .placeholder(""),
            ),
        ))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                // `w-24 rounded-xl px-2.5 py-1.5 font-mono text-xs`.
                .child(view().w(px(96.0)).child(web::field_in(
                    lab::lab,
                    "3e-4",
                    Dress::new(Room::Regular, Fill::Cream).mono().rounded(12.0),
                    |state| state.step_lr.clone(),
                    |state, value| state.step_lr = value,
                )))
                .child(web::shaped_button_as(
                    Shape::Panel,
                    Look::InkFill,
                    "Run 1 Step (Fwd+Bwd+Optim)",
                    "Run 1 Step (Fwd+Bwd+Optim)",
                    || Some(IconName::Play),
                    move || lab::lab().with(|state| state.stepping),
                    move || lab::selected().is_none() || lab::lab().with(|state| state.stepping),
                    lab::run_step,
                )),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .border_t_1()
                .border_color(palette::border_soft())
                .pt_3()
                // `flex-1 rounded-xl px-3 py-1.5 font-mono text-xs`.
                .child(
                    view().flex_1().min_w(px(140.0)).child(web::field_in(
                        lab::lab,
                        "./peft_out",
                        Dress::new(Room::RegularWide, Fill::Cream)
                            .mono()
                            .rounded(12.0),
                        |state| state.export_dir.clone(),
                        |state, value| state.export_dir = value,
                    )),
                )
                .child(web::shaped_button_as(
                    Shape::Panel,
                    Look::Tint,
                    "Export PEFT",
                    "Export PEFT",
                    || Some(IconName::Download),
                    move || lab::lab().with(|state| state.exporting),
                    move || {
                        lab::selected().is_none()
                            || lab::lab()
                                .with(|state| state.exporting || state.export_dir.trim().is_empty())
                    },
                    lab::export,
                )),
        )
}

// --- A sample from the base weights and from the tuned ones -------------------

/// The same prompt sampled from the base weights and from the tuned ones,
/// side by side.
fn compare_card() -> impl IntoElement {
    web::card()
        .flex_col()
        .gap_3()
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .child(title(
                    IconName::ArrowRightLeft,
                    "Base vs Current LoRA A/B Comparison",
                ))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        // `w-20 rounded-xl px-2.5 py-1 font-mono text-xs`.
                        .child(view().w(px(80.0)).child(web::field_in(
                            lab::lab,
                            "48",
                            Dress::new(Room::Short, Fill::Cream).mono().rounded(12.0),
                            |state| state.ab_max_tokens.clone(),
                            |state, value| state.ab_max_tokens = value,
                        )))
                        .child(web::shaped_button_as(
                            Shape::Panel,
                            Look::Fill,
                            "Compare A/B",
                            "Compare A/B",
                            || Some(IconName::ArrowRightLeft),
                            move || lab::lab().with(|state| state.ab_busy),
                            move || {
                                lab::selected().is_none()
                                    || lab::lab().with(|state| {
                                        state.ab_busy || state.ab_prompt.trim().is_empty()
                                    })
                            },
                            lab::compare,
                        )),
                ),
        )
        // `w-full rounded-xl px-3 py-2 text-xs`.
        .child(web::field_in(
            lab::lab,
            "Enter an evaluation prompt to compare base weights vs current LoRA...",
            Dress::new(Room::TallWide, Fill::Cream).rounded(12.0),
            |state| state.ab_prompt.clone(),
            |state, value| state.ab_prompt = value,
        ))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_3()
                .child(view().flex_1().min_w(px(240.0)).child(sample_pane(
                    || "BASE MODEL (LoRA OFF)".to_owned(),
                    |state: &LabState| state.ab_base.clone(),
                    false,
                )))
                .child(view().flex_1().min_w(px(240.0)).child(sample_pane(
                    || {
                        format!(
                            "CURRENT LoRA (STEP {})",
                            lab::selected().map_or(0, |session| session.step)
                        )
                    },
                    |state| state.ab_lora.clone(),
                    true,
                ))),
        )
}

/// One side of the comparison: its name, what its sample measured, and what
/// it wrote.
fn sample_pane(
    name: impl Fn() -> String + 'static,
    sample: impl Fn(&LabState) -> Option<SampledCompletion> + Copy + 'static,
    tuned: bool,
) -> impl IntoElement {
    let name = Rc::new(name);
    let title_name = Rc::clone(&name);
    let tone = if tuned {
        palette::accent()
    } else {
        palette::text_muted()
    };
    view()
        .flex_col()
        .rounded(px(12.0))
        .p_3()
        .border_1()
        .border_color(if tuned {
            palette::accent().opacity(0.3)
        } else {
            palette::border_soft()
        })
        .bg(if tuned {
            palette::accent().opacity(0.05)
        } else {
            palette::inner()
        })
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .mb_1p5()
                .child(
                    text(move || SharedString::from(title_name()))
                        .text_size(px(11.0))
                        .line_height(px(web::line_of(11.0)))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || tone),
                )
                .child(when(
                    move || lab::lab().with(|state| sample(state).is_some()),
                    move || {
                        mono(
                            move || {
                                SharedString::from(lab::lab().with(|state| {
                                    sample(state).map_or_else(String::new, |sample| {
                                        format!(
                                            "avg lp {:.3} · H {:.2}",
                                            sample.mean_logprob(),
                                            sample.mean_entropy()
                                        )
                                    })
                                }))
                            },
                            11.0,
                            move || {
                                if tuned { palette::accent() } else { faint() }
                            },
                        )
                    },
                )),
        )
        .child(
            text(move || {
                SharedString::from(lab::lab().with(|state| {
                    sample(state).map_or_else(
                        || "Click Compare A/B to sample.".to_owned(),
                        |sample| sample.words(),
                    )
                }))
            })
            .text_xs()
            .font_family(MONO)
            .text_color(move || theme().foreground)
            .min_h(px(96.0)),
        )
}

// --- The lab's own colors ----------------------------------------------------

/// Tailwind's `blue-500`: the gradient norm's curve.
fn blue() -> AdaptiveColor {
    AdaptiveColor::rgb(0x003B_82F6, 0x003B_82F6)
}

/// The segment lifted out of a track: white by day, `#242320` at night.
fn lifted() -> AdaptiveColor {
    AdaptiveColor::rgb(0x00FF_FFFF, 0x0024_2320)
}
