//! The Fine-Tune Studio: the quick wizard that trains an adapter and the
//! lab that steps one by hand (each in its own file), the runs the server
//! recorded with their saved curves and Before/After samples, and the local
//! run history. What the wizard, the lab and the CLI leave behind is read
//! here.

use std::{f32::consts::TAU, rc::Rc};

use nsh_base::{button, checkbox, theme};
use nsh_core::{
    ScrollbarSetting,
    canvas::{LineCap, LineJoin},
    prelude::*,
};

use crate::{
    api::train::{BeforeAfterSample, TrainRunRecord},
    pages::{train_lab::advanced_lab, train_wizard::quick_train_wizard},
    store::train,
    ui::{
        controls::tick_square,
        icons::{IconName, Tint, icon},
        palette,
        parts::{MONO, SERIF},
        web,
    },
};

/// The Fine-Tune Studio, as the web Studio's Train tab lays it out.
pub fn train_page() -> impl IntoElement {
    // The lists are read once, as the page is first mounted: the web Studio
    // mounts a tab's page the first time its tab is chosen and keeps it, so
    // coming back to it reads nothing again (its Refresh does), and what it
    // was told — an error, a notice — stays on it. The read's own writes
    // are not tracked, or the effect would read again.
    effect(move || untracked(train::load));
    scroll().flex_1().child(
        view()
            .w_full()
            .min_h_0()
            .flex_col()
            .gap_5()
            .p_5()
            .bg(move || AdaptiveColor::rgb(0x00FA_F9F5, 0x0014_1413))
            .child(header())
            .child(error_banner())
            .child(notice_banner())
            .child(
                view()
                    .flex_col()
                    .gap_5()
                    .child(guided())
                    .child(advanced_lab())
                    .child(history_card()),
            ),
    )
}

/// The page's title, its two views, and the way to read the lists again.
fn header() -> impl IntoElement {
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
                .child(
                    view()
                        .size(px(36.0))
                        .items_center()
                        .justify_center()
                        .rounded(px(12.0))
                        .bg(palette::accent().opacity(0.15))
                        .child(
                            icon()
                                .name(IconName::Flame)
                                .size(20.0)
                                .tint(move || Tint::from(palette::accent())),
                        ),
                )
                .child(
                    view()
                        .flex_col()
                        .child(web::heading(
                            text("Fine-Tune Studio")
                                .text_size(px(20.0))
                                .line_height(px(28.0))
                                .font_family(SERIF)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(move || theme().foreground),
                        ))
                        .child(
                            text(
                                "Guided 4-step fine-tuning from CSV, Parquet, or HuggingFace \
                                 datasets to side-by-side testing and one-click publishing",
                            )
                            .text_xs()
                            .text_color(palette::text_muted()),
                        ),
                ),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(view_switch())
                .child(web::shaped_button_as(
                    web::Shape::Panel,
                    web::Look::Plain,
                    "Refresh",
                    "Refresh",
                    || Some(IconName::Refresh),
                    move || train::train().with(|state| state.loading),
                    move || train::train().with(|state| state.loading),
                    train::refresh,
                )),
        )
}

/// The web Studio's Guided Fine-Tuning / Advanced API Lab switch.
fn view_switch() -> impl IntoElement {
    let segment = |label, view| {
        button()
            .on_press(move || train::set_view(view))
            .accessibility_label(label)
            .px_3()
            .py_1()
            .rounded(px(8.0))
            .style_when(
                move || train::train().with(|state| state.view == view),
                |style| style.bg(palette::accent()),
            )
            .child(
                text(label)
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(move || {
                        if train::train().with(|state| state.view == view) {
                            palette::on_accent()
                        } else {
                            palette::text_muted()
                        }
                    }),
            )
    };
    view()
        .flex_row()
        .items_center()
        .p_0p5()
        .rounded(px(12.0))
        .border_1()
        .border_color(palette::border())
        .bg(palette::track())
        .child(segment("Guided Fine-Tuning", train::TrainView::Guided))
        .child(segment("Advanced API Lab", train::TrainView::Lab))
}

/// Why the last read failed, when one did.
fn error_banner() -> impl IntoElement {
    when(
        move || train::train().with(|state| state.error.is_some()),
        || {
            view()
                .rounded(px(12.0))
                .border_1()
                .border_color(palette::danger().opacity(0.3))
                .bg(palette::danger().opacity(0.1))
                .px_4()
                .py_2p5()
                .child(
                    text(move || {
                        train::train().with(|state| state.error.clone().unwrap_or_default())
                    })
                    .text_xs()
                    .text_color(palette::danger()),
                )
        },
    )
}

/// What went well enough to say, until the next thing is asked for: the
/// web's green banner with its tick.
fn notice_banner() -> impl IntoElement {
    when(
        move || train::train().with(|state| state.notice.is_some()),
        || {
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .rounded(px(12.0))
                .border_1()
                .border_color(palette::emerald().opacity(0.3))
                .bg(palette::emerald().opacity(0.1))
                .px_4()
                .py_2p5()
                .child(
                    view().flex_shrink_0().child(
                        icon()
                            .name(IconName::CheckCircle)
                            .size(16.0)
                            .tint(move || Tint::from(palette::ok())),
                    ),
                )
                .child(
                    text(move || {
                        SharedString::from(
                            train::train().with(|state| state.notice.clone().unwrap_or_default()),
                        )
                    })
                    .text_xs()
                    .text_color(AdaptiveColor::rgb(0x0006_5F46, 0x00A7_F3D0)),
                )
        },
    )
}

/// The guided view: the four-step wizard, and under it the experiments the
/// server recorded, compared and replayed, when there are any.
fn guided() -> impl IntoElement {
    when(
        move || train::train().with(|state| state.view == train::TrainView::Guided),
        || {
            view()
                .w_full()
                .min_w_0()
                .flex_col()
                .gap_5()
                .child(quick_train_wizard())
                .child(when(
                    move || !train::train().with(|state| state.runs.is_empty()),
                    comparison_card,
                ))
        },
    )
}

/// Recent Experiments Comparison: a row per run, two to four checked for
/// their curves overlaid, and a pressed row replayed below.
fn comparison_card() -> impl IntoElement {
    web::card().child(
        view()
            .flex_col()
            .gap_3()
            .child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(
                                icon()
                                    .name(IconName::History)
                                    .size(16.0)
                                    .tint(move || Tint::from(palette::accent())),
                            )
                            .child(
                                text(move || {
                                    SharedString::from(format!(
                                        "Recent Experiments Comparison ({})",
                                        train::train().with(|state| state.runs.len())
                                    ))
                                })
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(move || theme().foreground),
                            ),
                    )
                    .child(
                        text(
                            "Check 2–4 runs to overlay curves · click a row to replay \
                             Before/After samples",
                        )
                        .text_size(px(11.0))
                        .text_color(palette::text_muted()),
                    ),
            )
            .child(runs_table())
            .child(overlay())
            .child(replay()),
    )
}

/// The comparison's columns, as the web Studio's table names them.
const COLUMNS: [(&str, f32); 10] = [
    ("Cmp", 36.0),
    ("Model", 170.0),
    ("Mode", 60.0),
    ("Config", 90.0),
    ("Val NLL", 76.0),
    ("Train NLL", 76.0),
    ("Time", 64.0),
    ("Status", 86.0),
    ("Output", 200.0),
    ("Started", 150.0),
];

/// The runs, in a table that scrolls sideways rather than squeezing its
/// words: the web's `overflow-x-auto` around the same ten columns.
fn runs_table() -> impl IntoElement {
    let width = COLUMNS.iter().map(|(_, width)| width).sum::<f32>() + 40.0;
    scroll()
        .horizontal()
        .scrollbar(ScrollbarSetting::Hidden)
        .child(
            view()
                .min_w(px(width))
                .flex_col()
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .border_b_1()
                        .border_color(palette::border_soft())
                        .children(COLUMNS.into_iter().map(|(label, width)| {
                            text(label.to_ascii_uppercase())
                                .w(px(width))
                                .pr_3()
                                .py_2()
                                .text_size(px(11.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(palette::text_muted())
                        })),
                )
                .child(each(
                    move || {
                        train::train()
                            .with(|state| state.runs.iter().take(12).cloned().collect::<Vec<_>>())
                    },
                    |run| run.run_id.clone(),
                    |run, _| run_row(run),
                )),
        )
}

/// One run: its comparison box, then a press on the rest replays it. The
/// box is not inside the press, as the web's cell stops the row's click.
fn run_row(run: ReadSignal<TrainRunRecord>) -> impl IntoElement {
    let run = run.get_untracked();
    let selected_id = run.run_id.clone();
    let compare_id = run.run_id.clone();
    let press_id = run.run_id.clone();
    let label_id = run.run_id.clone();
    let summary = train::run_summary(&run);
    let checked = Rc::new(move || train::train().with(|state| state.compare.contains(&compare_id)));
    let square = Rc::clone(&checked);
    let change_id = run.run_id.clone();
    view()
        .flex_row()
        .items_center()
        .w_full()
        .rounded(px(6.0))
        .style_when(
            move || {
                train::train().with(|state| {
                    state
                        .selected
                        .as_ref()
                        .is_some_and(|d| d.run_id == selected_id)
                })
            },
            |style| style.bg(AdaptiveColor::rgb(0x00FF_F8F5, 0x0024_1B17)),
        )
        .active(|style| style.bg(palette::border_soft().opacity(0.25)))
        .child(
            view().w(px(COLUMNS[0].1)).pr_2().py_2().child(
                checkbox()
                    .checked(move || checked())
                    .on_change(move |_: &bool| train::toggle_compare(&change_id))
                    .accessibility_label(format!("Compare {label_id}"))
                    .indicator_style(|style| style.size(px(16.0)).items_center().justify_center())
                    .indicator(tick_square(move || square())),
            ),
        )
        .child(
            button()
                .on_press(move || train::select_run(&press_id))
                .accessibility_label(format!("Replay {}", run.run_id))
                .flex_1()
                .flex_row()
                .items_center()
                .py_2()
                .child(cell(run.model.clone(), 170.0, MONO, palette::text()))
                .child(cell(
                    run.mode.to_ascii_uppercase(),
                    60.0,
                    MONO,
                    palette::text(),
                ))
                .child(cell(
                    format!("{} · r={}", run.quant, run.rank),
                    90.0,
                    MONO,
                    palette::text_muted(),
                ))
                .child(cell(
                    summary
                        .best_val_nll
                        .map_or_else(|| "—".to_owned(), |v| format!("{v:.4}")),
                    76.0,
                    MONO,
                    palette::ok(),
                ))
                .child(cell(
                    summary
                        .final_train_nll
                        .map_or_else(|| "—".to_owned(), |v| format!("{v:.4}")),
                    76.0,
                    MONO,
                    palette::accent(),
                ))
                .child(cell(
                    summary
                        .elapsed_secs
                        .map_or_else(|| "—".to_owned(), |v| format!("{v:.1}s")),
                    64.0,
                    MONO,
                    palette::text_muted(),
                ))
                .child(view().w(px(86.0)).pr_3().child(status_badge(&run.status)))
                .child(cell(
                    run.out_dir.clone(),
                    200.0,
                    MONO,
                    palette::text_muted(),
                ))
                .child(cell(
                    train::format_unix(run.started_at),
                    150.0,
                    MONO,
                    palette::text_muted(),
                )),
        )
}

/// One table cell, in the monospace face.
fn cell(words: String, width: f32, family: &'static str, tone: AdaptiveColor) -> impl IntoElement {
    text(words)
        .w(px(width))
        .pr_3()
        .text_size(px(11.0))
        .font_family(family)
        .text_color(tone)
        .number_of_lines(1)
}

/// A run's state: green when it succeeded, red when it failed, the brand's
/// tint while it is under way.
fn status_badge(status: &str) -> impl IntoElement {
    let tone = if status == "succeeded" {
        palette::ok()
    } else if status == "failed" {
        palette::danger()
    } else {
        palette::accent()
    };
    view()
        .rounded(px(999.0))
        .px_2()
        .py_0p5()
        .bg(tone.opacity(0.15))
        .child(
            text(status.to_owned())
                .text_size(px(10.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(tone),
        )
}

/// The curves of two to four checked runs, overlaid in the web Studio's
/// four colors, with the range under the legend.
fn overlay() -> impl IntoElement {
    when(
        move || train::train().with(|state| state.compare.len() >= 2),
        || {
            dynamic(move || {
                let series = train::train().with(|state| {
                    state
                        .compare
                        .iter()
                        .enumerate()
                        .filter_map(|(index, id)| {
                            let run = state.runs.iter().find(|run| &run.run_id == id)?;
                            let details = state.details.iter().find(|(key, _)| key == id)?;
                            let points = details
                                .1
                                .metrics
                                .iter()
                                .filter_map(|row| row.nll.map(|nll| (row.step, nll)))
                                .collect();
                            Some(OverlaySeries {
                                label: format!("{} (r={} {})", run.model, run.rank, run.quant),
                                color: OVERLAY_COLORS[index % OVERLAY_COLORS.len()],
                                points,
                            })
                        })
                        .collect::<Vec<_>>()
                });
                view()
                    .flex_col()
                    .gap_2()
                    .mt_2()
                    .pt_3()
                    .border_t_1()
                    .border_color(palette::border_soft())
                    .child(
                        view()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                text(move || {
                                    SharedString::from(format!(
                                        "Multi-Run Loss Curve Overlay ({} runs)",
                                        train::train().with(|state| state.compare.len())
                                    ))
                                })
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(move || theme().foreground),
                            )
                            .child(
                                button().on_press(train::clear_compare).child(
                                    text("Clear Comparison")
                                        .text_size(px(11.0))
                                        .text_color(palette::text_muted()),
                                ),
                            ),
                    )
                    .child(overlay_chart(series))
            })
        },
    )
}

/// The overlay's four colors, as the web Studio's.
const OVERLAY_COLORS: [AdaptiveColor; 4] = [
    AdaptiveColor::rgb(0x00D9_7757, 0x00D9_7757),
    AdaptiveColor::rgb(0x0010_B981, 0x0010_B981),
    AdaptiveColor::rgb(0x003B_82F6, 0x003B_82F6),
    AdaptiveColor::rgb(0x008B_5CF6, 0x008B_5CF6),
];

/// One run in the overlay.
#[derive(Debug, Clone, PartialEq)]
struct OverlaySeries {
    /// The model, rank and quantization in the legend.
    label: String,
    /// The line's color.
    color: AdaptiveColor,
    /// The saved steps' NLL.
    points: Vec<(u64, f64)>,
}

/// The overlay itself: a legend and a 170-point canvas with a line per run.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "saved step numbers and losses, drawn as canvas points"
)]
fn overlay_chart(series: Vec<OverlaySeries>) -> impl IntoElement {
    let all = series
        .iter()
        .flat_map(|series| series.points.iter().map(|point| point.1))
        .collect::<Vec<_>>();
    let empty = all.is_empty();
    let (min, max) = range(&all);
    let max_step = series
        .iter()
        .flat_map(|series| series.points.iter().map(|point| point.0))
        .max()
        .unwrap_or(1)
        .max(1) as f32;
    chart_card()
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .mb_2()
                .child(
                    view().flex_row().flex_wrap().gap_3().children(
                        series
                            .iter()
                            .filter(|series| !series.points.is_empty())
                            .map(|series| {
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap_1p5()
                                    .child(view().size(px(10.0)).rounded(px(5.0)).bg(series.color))
                                    .child(
                                        text(series.label.clone())
                                            .text_size(px(11.0))
                                            .font_family(MONO)
                                            .text_color(palette::text()),
                                    )
                            }),
                    ),
                )
                .child(
                    text(format!("range {min:.3} – {max:.3} (lower is better)"))
                        .text_size(px(11.0))
                        .font_family(MONO)
                        .text_color(palette::text_muted()),
                ),
        )
        .child(when(empty, || {
            view().h(px(176.0)).items_center().justify_center().child(
                text("No saved NLL metrics for the checked runs.")
                    .text_xs()
                    .text_color(palette::text_muted()),
            )
        }))
        .child(when(!empty, move || {
            let series = series.clone();
            let width = signal(0.0_f32);
            view()
                .w_full()
                .h(px(176.0))
                .on_layout(move |bounds: &Bounds<Points>| width.set(bounds.size.width.0))
                .child(
                    canvas(move || {
                        let width = width.get().max(1.0);
                        let height = 170.0_f32;
                        let (pad_x, pad_y) = (24.0, 16.0);
                        let span = (max - min).max(1e-4);
                        let painter = Painter::new();
                        series
                            .iter()
                            .filter(|series| !series.points.is_empty())
                            .fold(painter, |painter, series| {
                                let mut painter = painter
                                    .stroke_color(color(series.color))
                                    .line_width(2.2)
                                    .line_cap(LineCap::Round)
                                    .line_join(LineJoin::Round);
                                for (index, (step, nll)) in series.points.iter().enumerate() {
                                    #[allow(clippy::cast_precision_loss)]
                                    let x =
                                        pad_x + (*step as f32 / max_step) * (width - pad_x * 2.0);
                                    #[allow(clippy::cast_precision_loss)]
                                    let y = height
                                        - pad_y
                                        - ((*nll as f32 - min) / span) * (height - pad_y * 2.0);
                                    painter = if index == 0 {
                                        painter.begin_path().move_to(x, y)
                                    } else {
                                        painter.line_to(x, y)
                                    };
                                }
                                painter.stroke()
                            })
                    })
                    .size_full(),
                )
        }))
}

/// The pressed run's saved curve and the samples it kept.
fn replay() -> impl IntoElement {
    when(
        move || train::train().with(|state| state.selected.is_some()),
        || {
            dynamic(move || {
                let details =
                    train::train().with(|state| state.selected.clone().unwrap_or_default());
                let points = details
                    .metrics
                    .iter()
                    .filter_map(|row| row.nll.map(|nll| (row.step, nll)))
                    .collect::<Vec<_>>();
                let comparisons = details.report.unwrap_or_default().comparisons;
                let has_samples = !comparisons.is_empty();
                view()
                    .flex_col()
                    .gap_3()
                    .mt_2()
                    .pt_3()
                    .border_t_1()
                    .border_color(palette::border_soft())
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        text("Historical Replay ·")
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(move || theme().foreground),
                                    )
                                    .child(
                                        text(details.run_id.clone())
                                            .text_xs()
                                            .font_family(MONO)
                                            .font_weight(FontWeight::NORMAL)
                                            .text_color(palette::text_muted()),
                                    ),
                            )
                            .child(
                                button().on_press(train::close_details).child(
                                    text("Close")
                                        .text_size(px(11.0))
                                        .text_color(palette::text_muted()),
                                ),
                            ),
                    )
                    .child(nll_chart(
                        points,
                        "Saved Training / Eval Error (NLL)",
                        palette::accent(),
                    ))
                    .child(when(has_samples, move || {
                        let comparisons = comparisons.clone();
                        view()
                            .flex_col()
                            .gap_2()
                            .pt_1()
                            .child(
                                text("Saved Before vs After Held-Out Samples")
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(move || theme().foreground),
                            )
                            .child(
                                view()
                                    .flex_row()
                                    .flex_wrap()
                                    .gap_3()
                                    .children(comparisons.into_iter().map(saved_sample)),
                            )
                    }))
            })
        },
    )
}

/// One saved Before/After pair: the prompt, then the base and tuned answers.
fn saved_sample(sample: BeforeAfterSample) -> impl IntoElement {
    web::inner_box()
        .p_3()
        .flex_col()
        .gap_1p5()
        .min_w(px(220.0))
        .flex_1()
        .child(
            text(format!("Q: {}", sample.prompt))
                .text_size(px(11.0))
                .font_family(MONO)
                .text_color(move || theme().foreground)
                .number_of_lines(1),
        )
        .child(answer_box("Base", sample.base_output, false))
        .child(answer_box("Fine-Tuned", sample.tuned_output, true))
}

/// One side of a saved comparison.
fn answer_box(label: &'static str, answer: String, tuned: bool) -> impl IntoElement {
    let tone = if tuned {
        palette::ok()
    } else {
        palette::text_muted()
    };
    view()
        .flex_col()
        .gap_0p5()
        .rounded(px(8.0))
        .border_1()
        .border_color(if tuned {
            palette::ok().opacity(0.3)
        } else {
            palette::border_soft()
        })
        .bg(if tuned {
            palette::ok().opacity(0.05)
        } else {
            palette::card()
        })
        .p_2()
        .child(
            text(label.to_ascii_uppercase())
                .text_size(px(10.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(tone),
        )
        .child(
            text(if answer.is_empty() {
                "(empty)".to_owned()
            } else {
                answer
            })
            .text_size(px(11.0))
            .font_family(MONO)
            .text_color(if tuned {
                palette::text()
            } else {
                palette::text_muted()
            }),
        )
}

/// The web Studio's metric chart: two faint grid lines, a curve in `stroke`
/// and a dot at every point, with the range and the latest above it, or the
/// place it will fill.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "saved step numbers and losses, drawn as canvas points"
)]
pub(crate) fn nll_chart(
    points: Vec<(u64, f64)>,
    label: &str,
    stroke: AdaptiveColor,
) -> impl IntoElement {
    let label = label.to_owned();
    let empty = points.is_empty();
    let (min, max) = range(&points.iter().map(|point| point.1).collect::<Vec<_>>());
    let latest = points.last().map_or(0.0, |point| point.1);
    let waiting = format!(
        "Run a training step or connect an active session to stream live {label} telemetry."
    );
    // Empty, it is the waiting itself in its dashed frame, with no card
    // round it and no figures above it; the card comes with the curve.
    when(empty, move || {
        view()
            .h(px(160.0))
            .w_full()
            .items_center()
            .justify_center()
            .rounded(px(12.0))
            .border_1()
            .border_dashed()
            .border_color(palette::border())
            .bg(AdaptiveColor::rgb(0x0000_0000, 0x00FF_FFFF).opacity(0.015))
            .child(
                text(waiting.clone())
                    .text_xs()
                    .text_color(palette::text_muted()),
            )
    })
    .otherwise(move || {
        chart_card()
            .child(chart_header(&label, min, max, latest, stroke))
            .child(nll_canvas(points.clone(), min, max, stroke))
    })
}

/// The range and latest above a chart, as the web Studio's, the latest in
/// the curve's color.
fn chart_header(
    label: &str,
    min: f32,
    max: f32,
    latest: f64,
    stroke: AdaptiveColor,
) -> impl IntoElement {
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_2()
        .mb_1p5()
        .child(
            text(label.to_owned())
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || theme().foreground),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_1()
                .child(
                    text(format!("min {min:.4} · max {max:.4} · latest"))
                        .text_size(px(11.0))
                        .font_family(MONO)
                        .text_color(palette::text_muted()),
                )
                .child(
                    text(format!("{latest:.4}"))
                        .text_size(px(11.0))
                        .font_family(MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(stroke),
                ),
        )
}

/// The curve itself: two faint grid lines, a polyline in `stroke` and a dot
/// at every point.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "saved step numbers and losses, drawn as canvas points"
)]
fn nll_canvas(
    points: Vec<(u64, f64)>,
    min: f32,
    max: f32,
    stroke: AdaptiveColor,
) -> impl IntoElement {
    let width = signal(0.0_f32);
    view()
        .w_full()
        .h(px(160.0))
        .on_layout(move |bounds: &Bounds<Points>| width.set(bounds.size.width.0))
        .child(
            canvas(move || {
                let width = width.get().max(1.0);
                let height = 160.0_f32;
                let (pad_x, pad_y) = (36.0, 18.0);
                let span = (max - min).max(1e-4);
                let coords = points
                    .iter()
                    .enumerate()
                    .map(|(index, (_, nll))| {
                        let x = if points.len() == 1 {
                            pad_x + (width - pad_x * 2.0) / 2.0
                        } else {
                            pad_x
                                + (index as f32 / (points.len() - 1) as f32) * (width - pad_x * 2.0)
                        };
                        let y = pad_y + (1.0 - (*nll as f32 - min) / span) * (height - pad_y * 2.0);
                        (x, y)
                    })
                    .collect::<Vec<_>>();
                let grid = color(palette::text()).opacity(0.1);
                let painter = Painter::new()
                    .stroke_color(grid)
                    .line_width(1.0)
                    .line_dash(&[px(4.0), px(4.0)]);
                let painter = line(painter, pad_x, pad_y, width - pad_x, pad_y);
                let painter = line(
                    painter,
                    pad_x,
                    height - pad_y,
                    width - pad_x,
                    height - pad_y,
                );
                let tone = color(stroke);
                let mut painter = painter
                    .stroke_color(tone)
                    .line_width(2.4)
                    .line_cap(LineCap::Round)
                    .line_join(LineJoin::Round)
                    .line_dash(&[]);
                for (index, (x, y)) in coords.iter().enumerate() {
                    painter = if index == 0 {
                        painter.begin_path().move_to(*x, *y)
                    } else {
                        painter.line_to(*x, *y)
                    };
                }
                let painter = painter.stroke().fill_color(tone);
                coords.iter().fold(painter, |painter, (x, y)| {
                    painter.begin_path().arc(*x, *y, 3.2, 0.0, TAU).fill()
                })
            })
            .size_full(),
        )
}

/// The card a chart sits in, as the web Studio's.
fn chart_card() -> View {
    view()
        .w_full()
        .rounded(px(12.0))
        .border_1()
        .border_color(palette::border())
        .bg(palette::card())
        .p_3()
}

/// A line on a chart's painter.
fn line(mut painter: Painter, x1: f32, y1: f32, x2: f32, y2: f32) -> Painter {
    painter = painter.begin_path().move_to(x1, y1).line_to(x2, y2);
    painter.stroke()
}

/// The least and greatest of `values`, zero when there are none.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "measured losses, drawn as canvas points"
)]
fn range(values: &[f64]) -> (f32, f32) {
    if values.is_empty() {
        return (0.0, 0.0);
    }
    values
        .iter()
        .fold((f32::MAX, f32::MIN), |(min, max), value| {
            (min.min(*value as f32), max.max(*value as f32))
        })
}

/// Local Training Run History (SQLite): every run the CLI left, or the
/// command that fills the table when there are none.
fn history_card() -> impl IntoElement {
    web::card().child(
        view()
            .flex_col()
            .gap_3()
            .child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(
                                icon()
                                    .name(IconName::History)
                                    .size(16.0)
                                    .tint(move || Tint::from(palette::accent())),
                            )
                            .child(
                                text("Local Training Run History (SQLite)")
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(move || theme().foreground),
                            ),
                    )
                    .child(
                        text("GET /v1/train/runs · tensa train runs")
                            .text_size(px(11.0))
                            .font_family(MONO)
                            .text_color(palette::text_muted()),
                    ),
            )
            .child(when(
                move || train::train().with(|state| state.runs.is_empty()),
                || {
                    view()
                        .flex_row()
                        .flex_wrap()
                        .gap_1()
                        .child(
                            text("No CLI training runs recorded yet. Run ")
                                .text_xs()
                                .text_color(palette::text_muted()),
                        )
                        .child(web::text_mono(
                            "tensa train sft --model deepseek-r1-1.5b --data sft.jsonl --out \
                             ./peft_sft",
                            11.0,
                            palette::text_muted,
                        ))
                        .child(
                            text(" to populate this table automatically.")
                                .text_xs()
                                .text_color(palette::text_muted()),
                        )
                },
            ))
            .child(when(
                move || !train::train().with(|state| state.runs.is_empty()),
                history_table,
            )),
    )
}

/// The history's seven columns, scrolling sideways on a narrow page.
fn history_table() -> impl IntoElement {
    scroll()
        .horizontal()
        .scrollbar(ScrollbarSetting::Hidden)
        .child(
            view()
                .min_w(px(900.0))
                .flex_col()
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .border_b_1()
                        .border_color(palette::border_soft())
                        .children(
                            [
                                "Run ID",
                                "Mode",
                                "Status",
                                "Model",
                                "Quant / Rank",
                                "Metrics",
                                "Started",
                            ]
                            .into_iter()
                            .map(|label| {
                                text(label.to_ascii_uppercase())
                                    .w(px(column_width(label)))
                                    .pr_3()
                                    .py_2()
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(palette::text_muted())
                            }),
                        ),
                )
                .child(each(
                    move || train::train().with(|state| state.runs.clone()),
                    |run| run.run_id.clone(),
                    |run, _| history_row(run),
                )),
        )
}

/// One run in the local history.
fn history_row(run: ReadSignal<TrainRunRecord>) -> impl IntoElement {
    let run = run.get_untracked();
    view()
        .flex_row()
        .items_center()
        .w_full()
        .border_b_1()
        .border_color(palette::border_soft())
        .child(cell(run.run_id.clone(), 150.0, MONO, palette::text()))
        .child(
            view()
                .w(px(70.0))
                .pr_3()
                .py_2()
                .child(mode_badge(&run.mode)),
        )
        .child(view().w(px(90.0)).pr_3().child(status_badge(&run.status)))
        .child(cell(run.model.clone(), 200.0, MONO, palette::text()))
        .child(cell(
            format!("{} / r={}", run.quant, run.rank),
            110.0,
            MONO,
            palette::text_muted(),
        ))
        .child(cell(
            run.metrics_json.clone(),
            260.0,
            MONO,
            palette::text_muted(),
        ))
        .child(cell(
            train::format_unix(run.started_at),
            150.0,
            MONO,
            palette::text_muted(),
        ))
}

/// A column's share of the history table.
fn column_width(label: &str) -> f32 {
    match label {
        "Mode" => 70.0,
        "Status" => 90.0,
        "Model" => 200.0,
        "Quant / Rank" => 110.0,
        "Metrics" => 260.0,
        _ => 150.0,
    }
}

/// The mode in the local history, as the web Studio's tinted monospace pill.
fn mode_badge(mode: &str) -> impl IntoElement {
    view()
        .rounded(px(6.0))
        .px_2()
        .py_0p5()
        .bg(palette::accent().opacity(0.12))
        .child(
            text(mode.to_owned())
                .text_size(px(11.0))
                .font_family(MONO)
                .font_weight(FontWeight::MEDIUM)
                .text_color(palette::accent()),
        )
}
