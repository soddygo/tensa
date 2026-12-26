//! The Quick Train wizard: the web Studio's `QuickTrainWizard`, from the
//! data it is given to the adapter it publishes. A guide bar names its four
//! steps; the first two stand on the left, the third on the right with the
//! job's curve, and the fourth opens under them once a job has finished.

use std::{f32::consts::TAU, rc::Rc};

use nsh_base::{button, checkbox, theme, tooltip};
use nsh_core::{
    canvas::{LineCap, LineJoin},
    element::{AnyElement, Input, SubmitBehavior},
    prelude::*,
};

use crate::{
    api::train::{
        BeforeAfterSample, CompareJobResponse, DatasetPreviewResponse, PreviewSampleRow,
        TrainJobInfo, TrainPresetInfo,
    },
    store::{
        Tab, select,
        train_wizard::{
            self as wizard, ChatTurn, Copied, DataMode, HF_EXAMPLES, InlineFormat, NEFTUNE_CHOICES,
            Quant, Sample, Targets, Tone, WizardState, diagnosis,
        },
    },
    ui::{
        area::{AreaStyle, area, area_bound},
        controls::{tick_square, typed_input},
        icons::{IconName, Tint, icon, spinning},
        palette,
        parts::MONO,
        web::{self, Look, Shape},
    },
};

/// The least each of the wizard's two columns is wide before the right one
/// goes under the left (the web Studio's `xl` breakpoint).
const COLUMN: f32 = 460.0;

/// The guide's four steps, with the words the web Studio gives them.
const STEPS: [(u8, &str); 4] = [
    (1, "1. Choose Data"),
    (2, "2. Pick Base Model"),
    (3, "3. Train & Monitor"),
    (4, "4. Test & Publish"),
];

/// The plain-English guide's four cards.
const GLOSSARY: [(&str, &str); 4] = [
    (
        "What is LoRA Fine-Tuning?",
        "Instead of retraining billions of weights, Tensa freezes the base model and trains a \
         tiny adapter (~10–40 MB) that teaches your exact output format, rules, or tone.",
    ),
    (
        "Error Score (NLL) — Lower is Better",
        "Measures how surprised the model is by your expected answer. Tensa holds back 10% of \
         your data as an unseen quiz (green line) so you know it is truly learning, not \
         memorizing.",
    ),
    (
        "Q4 / Q8 / BF16 & Rank r",
        "Q4 shrinks GPU memory ~4× with almost identical accuracy. Rank r sets adapter capacity: \
         8 for style/JSON, 16 for general tasks, 32 for rich domain knowledge. Auto handles both \
         safely.",
    ),
    (
        "Zero-Config Safety Nets",
        "Tensa automatically splits validation data, snapshots the best weights in RAM, stops \
         early if validation stops improving, and halves batch size automatically on GPU memory \
         spikes.",
    ),
];

/// The Quick Train wizard, as the web Studio's lays it out.
pub fn quick_train_wizard() -> impl IntoElement {
    wizard::load();
    view()
        .w_full()
        .min_w_0()
        .flex_col()
        .gap_5()
        .child(guide_bar())
        .child(when(
            move || wizard::wizard().with(|state| state.show_glossary),
            glossary,
        ))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_start()
                .gap_4()
                .child(
                    view().flex_1().min_w(px(COLUMN)).child(
                        web::card()
                            .flex_col()
                            .gap_4()
                            .child(step_data())
                            .child(step_model()),
                    ),
                )
                .child(
                    view()
                        .flex_1()
                        .min_w(px(COLUMN))
                        .child(web::card().flex_col().gap_3().child(step_progress())),
                ),
        )
        .child(when(
            move || {
                wizard::wizard().with(|state| state.active().is_some_and(TrainJobInfo::completed))
            },
            step_publish,
        ))
}

/// Which step of the guide the job is at.
fn at_step() -> u8 {
    wizard::wizard().with(|state| wizard::active_step(state.active()))
}

/// The guide bar: its four steps, and the way to the plain-English guide.
fn guide_bar() -> impl IntoElement {
    web::card()
        .px_4()
        .py_3()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_3()
        .child(steps())
        .child(web::tinted_button_as(
            Shape::CompactTextPanel,
            Look::Plain,
            move || {
                SharedString::from(if wizard::wizard().with(|state| state.show_glossary) {
                    "Hide Plain-English Guide"
                } else {
                    "New to Fine-Tuning? Quick Guide"
                })
            },
            move || {
                SharedString::from(if wizard::wizard().with(|state| state.show_glossary) {
                    "Hide Plain-English Guide"
                } else {
                    "New to Fine-Tuning? Quick Guide"
                })
            },
            || Some(IconName::BookOpen),
            palette::accent(),
            || false,
            || false,
            wizard::toggle_glossary,
        ))
}

/// The steps of the guide, an arrow between each two.
fn steps() -> impl IntoElement {
    let mut parts = Vec::with_capacity(STEPS.len() * 2 - 1);
    for (index, &(number, label)) in STEPS.iter().enumerate() {
        parts.push(step_pill(number, label).into_element());
        if index + 1 < STEPS.len() {
            parts.push(
                icon()
                    .name(IconName::ArrowRight)
                    .size(12.0)
                    .tint(move || Tint::from(arrow_tone()))
                    .into_element(),
            );
        }
    }
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .children(parts)
}

/// One step of the guide: the brand's fill while the job is at it, the
/// success's wash once the job is past it, and faint until then.
fn step_pill(number: u8, label: &'static str) -> impl IntoElement {
    let passed = Rc::new(move || at_step() > number);
    let active = Rc::new(move || at_step() == number);
    let fill_active = Rc::clone(&active);
    let fill_passed = Rc::clone(&passed);
    let words_active = Rc::clone(&active);
    let words_passed = Rc::clone(&passed);
    view()
        .flex_row()
        .items_center()
        .gap_1p5()
        .rounded(px(999.0))
        .px_2p5()
        .py_1()
        .style_when(move || fill_active(), |style| style.bg(palette::accent()))
        .style_when(
            move || fill_passed(),
            |style| style.bg(palette::emerald().opacity(0.15)),
        )
        .style_when(
            move || at_step() < number,
            |style| style.bg(AdaptiveColor::rgb(0x0000_0000, 0x00FF_FFFF).opacity(0.05)),
        )
        .child(when(
            move || passed(),
            || {
                icon()
                    .name(IconName::CheckCircle)
                    .size(12.0)
                    .tint(move || Tint::from(palette::ok()))
            },
        ))
        .child(
            text(label)
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || {
                    if words_active() {
                        palette::on_accent()
                    } else if words_passed() {
                        palette::ok()
                    } else {
                        palette::text_muted()
                    }
                }),
        )
}

/// The plain-English guide: four cards on the brand's wash.
fn glossary() -> impl IntoElement {
    view()
        .flex_row()
        .flex_wrap()
        .gap_3()
        .rounded(px(16.0))
        .border_1()
        .border_color(palette::accent().opacity(0.25))
        .bg(accent_paper())
        .p_4()
        .children(GLOSSARY.into_iter().map(|(title, body)| {
            view()
                .flex_1()
                .min_w(px(220.0))
                .flex_col()
                .gap_1()
                .child(
                    text(title)
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                )
                .child(
                    text(body)
                        .text_xs()
                        .text_color(AdaptiveColor::rgb(0x005C_5B55, 0x00C5_C3BB)),
                )
        }))
}

// --- Shared pieces -----------------------------------------------------------

/// A step's title: its glyph in the step's color when it has one, then its
/// name.
fn step_title(
    glyph: Option<IconName>,
    words: &'static str,
    tone: AdaptiveColor,
) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .children(glyph.map(|glyph| icon().name(glyph).size(16.0).tint(move || Tint::from(tone))))
        .child(
            text(words)
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || theme().foreground),
        )
}

/// A figure in the monospace face: `size` points in `tone`, following the
/// page.
fn mono(words: impl IntoReactive<SharedString> + 'static, size: f32, tone: AdaptiveColor) -> Text {
    web::text_mono(words, size, move || tone)
}

/// A small rounded badge: `words` over `fill`, in `tone`.
fn pill(
    words: impl IntoReactive<SharedString> + 'static,
    size: f32,
    is_mono: bool,
    fill: AdaptiveColor,
    tone: AdaptiveColor,
) -> impl IntoElement {
    view().rounded(px(999.0)).px_2().py_0p5().bg(fill).child(
        text(words)
            .text_size(px(size))
            .font_weight(FontWeight::MEDIUM)
            .when(is_mono, |words| words.font_family(MONO))
            .text_color(tone),
    )
}

/// The web Studio's help: a question mark whose explanation shows while
/// the pointer rests on it (on the web a press opens it), `title` in the
/// warm orange over `body`.
fn help_tip(title: &'static str, body: &'static str) -> impl IntoElement {
    button()
        .accessibility_label(SharedString::from(format!("Explain {title}")))
        .ml_1()
        .flex_shrink_0()
        .size(px(14.0))
        .items_center()
        .justify_center()
        .tooltip(
            tooltip().child(
                view()
                    .w(px(256.0))
                    .flex_col()
                    .gap_0p5()
                    .p_2p5()
                    .rounded(px(12.0))
                    .border_1()
                    .border_color(AdaptiveColor::rgb(0x0000_0000, 0x00FF_FFFF).opacity(0.12))
                    .bg(AdaptiveColor::rgb(0x0014_1413, 0x0026_2522))
                    .shadow_lg()
                    .child(
                        text(title)
                            .text_size(px(11.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(AdaptiveColor::rgb(0x00F6_B99E, 0x00F6_B99E)),
                    )
                    .child(
                        text(body)
                            .text_size(px(11.0))
                            .text_color(AdaptiveColor::rgb(0x00F4_F3EE, 0x00F4_F3EE)),
                    ),
            ),
        )
        .child(
            icon()
                .name(IconName::HelpCircle)
                .size(14.0)
                .tint(move || Tint::from(help_tone())),
        )
}

/// A label over a field, as the wizard words them: 12 points, medium.
fn field_label(words: &'static str) -> impl IntoElement {
    text(words)
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .text_color(palette::text_muted())
}

/// A field under its label.
fn labeled(label: &'static str, field: impl IntoElement) -> impl IntoElement {
    view()
        .flex_col()
        .gap_1()
        .child(field_label(label))
        .child(field)
}

/// A denser field of the wizard's rows: the web's `rounded-lg px-2 py-1
/// font-mono text-[11px]` on white, showing `get` and telling `change`
/// what is typed.
fn dense_field(
    placeholder: &'static str,
    masked: bool,
    get: impl Fn(&WizardState) -> String + Copy + 'static,
    change: impl Fn(String) + 'static,
) -> Input {
    typed_input()
        .masked(masked)
        .multiline(false)
        .value(move || wizard::wizard().with(get))
        .on_change(move |text: &str| change(text.to_owned()))
        .placeholder(placeholder)
        .label(placeholder)
        .h(px(26.0))
        .px_2()
        .text_size(px(11.0))
        .font_family(MONO)
        .rounded(px(8.0))
        .border_1()
        .border_color(palette::border())
        .bg(palette::card())
        .text_color(palette::text())
        .focus(|style| style.border_color(palette::accent()))
        .w_full()
}

/// A count as `toLocaleString` writes it in English: a comma every three
/// digits.
fn thousands(count: usize) -> String {
    let digits = count.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

// --- Step 1: the data --------------------------------------------------------

/// Step 1: where the data comes from, the data, the system prompt, and
/// what the server found in it.
fn step_data() -> impl IntoElement {
    view()
        .flex_col()
        .gap_2p5()
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .child(step_title(
                    Some(IconName::Database),
                    "Step 1 · Training Data",
                    palette::accent(),
                ))
                .child(mode_switch()),
        )
        .child(when(
            move || wizard::wizard().with(|state| state.data_mode) == DataMode::Inline,
            inline_source,
        ))
        .child(when(
            move || wizard::wizard().with(|state| state.data_mode) == DataMode::Synth,
            synth_source,
        ))
        .child(when(
            move || {
                wizard::wizard()
                    .with(|state| matches!(state.data_mode, DataMode::Hf | DataMode::Path))
            },
            path_source,
        ))
        .child(system_prompt_field())
        .child(when(
            move || wizard::wizard().with(|state| state.preview.is_some()),
            data_health,
        ))
}

/// The switch between the four sources of data: the one chosen in the
/// brand's fill.
fn mode_switch() -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .p_0p5()
        .rounded(px(12.0))
        .border_1()
        .border_color(palette::border())
        .bg(palette::inner())
        .children(DataMode::CHOICES.into_iter().map(|(mode, label)| {
            let chosen = move || wizard::wizard().with(|state| state.data_mode == mode);
            let fill = Rc::new(chosen);
            let words = Rc::clone(&fill);
            button()
                .on_press(move || wizard::set_data_mode(mode))
                .accessibility_label(label)
                .px_2p5()
                .py_1()
                .rounded(px(8.0))
                .style_when(move || fill(), |style| style.bg(palette::accent()))
                .child(
                    text(label)
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || {
                            if words() {
                                palette::on_accent()
                            } else {
                                palette::text_muted()
                            }
                        }),
                )
        }))
}

/// The web's upload button (`inline-flex items-center gap-1.5 rounded-xl
/// border px-2.5 py-1 text-xs font-medium`), its label wrapping where the
/// row squeezes it, as the browser's does.
fn upload_button() -> impl IntoElement {
    button()
        .on_press(wizard::pick_file)
        .accessibility_label("Upload CSV / JSONL / MD")
        .min_w_0()
        .flex_shrink_1()
        .flex_row()
        .items_center()
        .gap_1p5()
        .px_2p5()
        .py_1()
        .rounded(px(12.0))
        .border_1()
        .border_color(palette::border())
        .bg(palette::inner())
        .hover(|style| style.bg(palette::track()))
        .child(
            icon()
                .name(IconName::Upload)
                .size(14.0)
                .tint(move || Tint::from(palette::text())),
        )
        .child(
            text("Upload CSV / JSONL / MD")
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .min_w_0()
                .flex_shrink_1()
                .text_color(palette::text()),
        )
}

/// A sample's button: the first in the brand's tint, the others plain.
fn sample_chip(sample: Sample) -> impl IntoElement {
    let label = sample.label();
    let first = sample == Sample::Sft;
    button()
        .on_press(move || wizard::use_sample(sample))
        .accessibility_label(label)
        .min_w_0()
        .flex_shrink_1()
        .rounded(px(8.0))
        .px_2()
        .py_0p5()
        .border_1()
        .border_color(if first {
            palette::accent().opacity(0.25)
        } else {
            palette::border()
        })
        .bg(if first {
            palette::accent().opacity(0.08)
        } else {
            palette::inner()
        })
        .hover(move |style| {
            if first {
                style.bg(palette::accent().opacity(0.15))
            } else {
                style.border_color(palette::accent())
            }
        })
        .child(
            text(label)
                .text_size(px(11.0))
                .font_weight(FontWeight::MEDIUM)
                .min_w_0()
                .flex_shrink_1()
                .text_color(if first { palette::accent() } else { body() }),
        )
}

/// The data pasted or read from a file: the samples to fill it with, its
/// format, and the field.
fn inline_source() -> impl IntoElement {
    view()
        .flex_col()
        .gap_2()
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    // The web's group: four buttons in one row, wider than
                    // the column, so each gives up the same share of itself
                    // and its label wraps to two lines; wider than the
                    // column even so, it takes the row alone and the format
                    // select stands under it.
                    view()
                        .flex_shrink_1()
                        .min_w_0()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(upload_button())
                        .child(sample_chip(Sample::Sft))
                        .child(sample_chip(Sample::Dpo))
                        .child(sample_chip(Sample::Grpo)),
                )
                // `rounded-lg border px-2 py-1 text-xs`: the browser stands
                // it 27 tall.
                .child(web::choice_in(
                    move || {
                        Some(SharedString::from(
                            wizard::wizard().with(|state| state.inline_format).wire(),
                        ))
                    },
                    InlineFormat::CHOICES
                        .iter()
                        .map(|(_, title, wire)| {
                            (SharedString::from(*wire), SharedString::from(*title))
                        })
                        .collect(),
                    "CSV",
                    "Data format",
                    |wire| {
                        if let Some(format) = InlineFormat::from_wire(wire) {
                            wizard::set_inline_format(format);
                        }
                    },
                    web::Dress::new(web::Room::Short, web::Fill::Cream),
                )),
        )
        // A bare `<textarea>` stands on a line of the block's own text,
        // which leaves 6 under it.
        .child(view().mb(px(6.0)).child(inline_data_area()))
}

/// The data itself: five lines of monospace, looked at again as it changes.
fn inline_data_area() -> Input {
    area_bound(
        "Training data",
        AreaStyle::CREAM_MONO,
        5,
        move || wizard::wizard().with(|state| state.inline_data.clone()),
        wizard::set_inline_data,
    )
}

/// The panel that has a model write the data from an idea.
fn synth_source() -> impl IntoElement {
    let busy = move || wizard::wizard().with(|state| state.synth_busy);
    view()
        .flex_col()
        .gap_2()
        .rounded(px(12.0))
        .border_1()
        .border_color(palette::accent().opacity(0.25))
        .bg(accent_paper())
        .p_3()
        .child(
            text("No dataset yet? Describe what you want and generate clean training pairs")
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || theme().foreground),
        )
        .child(area(
            wizard::wizard,
            "Describe the task, tone, or output JSON format...",
            AreaStyle::CARD,
            2,
            |state| state.synth_idea.clone(),
            |state, value| state.synth_idea = value,
        ))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .child(
                            text("Examples:")
                                .text_size(px(11.0))
                                .text_color(palette::text_muted()),
                        )
                        .child(view().w(px(64.0)).child(dense_field(
                            "20",
                            false,
                            |state| state.synth_count.clone(),
                            |value| wizard::update(|state| state.synth_count = value),
                        ))),
                )
                .child(view().flex_1().min_w(px(180.0)).child(dense_field(
                    "API Base (default: OpenAI or local :8420/v1)",
                    false,
                    |state| state.synth_api_base.clone(),
                    |value| wizard::update(|state| state.synth_api_base = value),
                )))
                .child(view().w(px(128.0)).child(dense_field(
                    "Optional API key",
                    true,
                    |state| state.synth_api_key.clone(),
                    |value| wizard::update(|state| state.synth_api_key = value),
                )))
                .child(web::shaped_button_as(
                    Shape::Panel,
                    Look::Fill,
                    move || {
                        SharedString::from(if busy() {
                            "Generating..."
                        } else {
                            "Generate Dataset"
                        })
                    },
                    move || {
                        SharedString::from(if busy() {
                            "Generating..."
                        } else {
                            "Generate Dataset"
                        })
                    },
                    || Some(IconName::Sparkles),
                    busy,
                    move || {
                        busy() || wizard::wizard().with(|state| state.synth_idea.trim().is_empty())
                    },
                    wizard::synth,
                )),
        )
}

/// The dataset at a path, on Hugging Face or on this device.
fn path_source() -> impl IntoElement {
    let from_hf = move || wizard::wizard().with(|state| state.data_mode) == DataMode::Hf;
    let busy = move || wizard::wizard().with(|state| state.preview_busy);
    view()
        .flex_col()
        .gap_2()
        .child(
            view()
                .flex_row()
                .gap_2()
                .child(view().flex_1().child(web::small_field(
                    wizard::wizard,
                    "Dataset",
                    true,
                    |state| state.data_path.clone(),
                    |state, value| state.data_path = value,
                )))
                .child(web::tinted_button_as(
                    Shape::Panel,
                    Look::Plain,
                    "Inspect",
                    "Inspect",
                    move || (!busy()).then_some(IconName::CheckCircle),
                    green(),
                    busy,
                    move || {
                        busy() || wizard::wizard().with(|state| state.data_path.trim().is_empty())
                    },
                    wizard::preview,
                )),
        )
        .child(when(from_hf, || {
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_1p5()
                .child(
                    text("Try public Parquet datasets:")
                        .text_size(px(11.0))
                        .text_color(faint()),
                )
                .children(HF_EXAMPLES.into_iter().map(|(id, label)| {
                    button()
                        .on_press(move || wizard::use_dataset(id))
                        .accessibility_label(label)
                        .rounded(px(8.0))
                        .px_2()
                        .py_0p5()
                        .border_1()
                        .border_color(palette::border())
                        .bg(palette::inner())
                        .hover(|style| style.border_color(palette::accent()))
                        .child(
                            text(label)
                                .text_size(px(11.0))
                                .font_family(MONO)
                                .text_color(body()),
                        )
                }))
        }))
}

/// The system prompt every example is given.
fn system_prompt_field() -> impl IntoElement {
    view()
        .flex_col()
        .gap_1()
        .child(
            view()
                .flex_row()
                .items_center()
                .child(field_label(
                    "Optional System Prompt (Applied to Training, Eval & Live Chat)",
                ))
                .child(help_tip(
                    "Consistent System Prompt (--system)",
                    "Prepended automatically to every training example, evaluation sample, and \
                     live chat turn so train and serve formatting stay identical. Persisted \
                     inside the adapter manifest.",
                )),
        )
        .child(web::small_field(
            wizard::wizard,
            "e.g. You are a strict JSON ticket classifier.",
            false,
            |state| state.system_prompt.clone(),
            |state, value| state.system_prompt = value,
        ))
}

/// What the server found in the data: whether a job can start on it, what
/// is the matter with it, and the held-out set to check it against.
fn data_health() -> impl IntoElement {
    let busy = move || wizard::wizard().with(|state| state.preview_busy);
    view()
        .flex_col()
        .gap_2()
        .rounded(px(12.0))
        .border_1()
        .border_color(palette::border_soft())
        .bg(palette::inner())
        .p_2p5()
        .child(health_facts())
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .pt_0p5()
                .child(view().flex_1().min_w(px(200.0)).child(dense_field(
                    "Optional: held-out eval set path or hf:... (used for leakage check & \
                     validation curve)",
                    false,
                    |state| state.eval_leakage_path.clone(),
                    wizard::set_eval_leakage_path,
                )))
                .child(web::shaped_button(
                    Shape::Compact,
                    Look::Plain,
                    "Check Leakage",
                    None,
                    move || {
                        busy()
                            || wizard::wizard()
                                .with(|state| state.eval_leakage_path.trim().is_empty())
                    },
                    wizard::preview,
                )),
        )
        .child(health_findings())
}

/// The data's first row: whether it is ready, how many examples of what
/// kind, and what is the matter with it; for pasted data, the way to clean
/// it.
fn health_facts() -> impl IntoElement {
    let inline = move || wizard::wizard().with(|state| state.data_mode) == DataMode::Inline;
    dynamic(move || {
        let Some(found) = wizard::wizard().with(|state| state.preview.clone()) else {
            return view().into_element();
        };
        view()
            .flex_row()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .children(data_facts(&found)),
            )
            .child(when(inline, clean_button))
            .into_element()
    })
}

/// What the data is: ready for a job or needing attention, how many
/// examples of what kind, and what is the matter with it.
fn data_facts(found: &DatasetPreviewResponse) -> Vec<AnyElement> {
    let ready = found.ready;
    let mut facts = vec![
        pill(
            if ready { "Ready" } else { "Needs attention" },
            11.0,
            false,
            if ready {
                palette::emerald().opacity(0.15)
            } else {
                palette::danger().opacity(0.15)
            },
            if ready {
                palette::ok()
            } else {
                palette::danger()
            },
        )
        .into_element(),
        text(format!("{} examples", thousands(found.row_count)))
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(move || theme().foreground)
            .into_element(),
        view()
            .rounded(px(4.0))
            .bg(AdaptiveColor::rgb(0x0000_0000, 0x00FF_FFFF).opacity(0.05))
            .px_1p5()
            .py_0p5()
            .child(mono(
                found.detected_kind.to_ascii_uppercase(),
                10.0,
                palette::text_muted(),
            ))
            .into_element(),
    ];
    if found.duplicate_count > 0 {
        facts.push(
            text(format!("{} duplicates", found.duplicate_count))
                .text_size(px(11.0))
                .text_color(amber())
                .into_element(),
        );
    }
    if found.leakage_count > 0 {
        facts.push(
            pill(
                format!("{} eval leakage", found.leakage_count),
                11.0,
                false,
                palette::danger().opacity(0.15),
                palette::danger(),
            )
            .into_element(),
        );
    }
    facts
}

/// The way to clean pasted data of its repeats and unreadable rows: its
/// loader turns while the server cleans.
fn clean_button() -> impl IntoElement {
    // `inline-flex items-center gap-1 rounded-lg border px-2 py-0.5
    // text-[11px] font-medium`.
    web::shaped_button_as(
        Shape::Snug,
        Look::Plain,
        "Clean & Deduplicate",
        "Clean & Deduplicate",
        || None,
        move || wizard::wizard().with(|state| state.clean_busy),
        move || {
            wizard::wizard().with(|state| state.clean_busy || state.inline_data.trim().is_empty())
        },
        wizard::clean_inline,
    )
}

/// What the server found the matter with the data, and the first examples
/// as it read them.
fn health_findings() -> impl IntoElement {
    dynamic(move || {
        let Some(found) = wizard::wizard().with(|state| state.preview.clone()) else {
            return view().into_element();
        };
        let mut column = view().flex_col().gap_2();
        if !found.leakage_samples.is_empty() {
            column = column.child(leakage_box(&found.leakage_samples));
        }
        for warning in &found.warnings {
            column = column.child(warning_line(warning));
        }
        if found.detected_kind == "grpo" {
            column = column.child(reward_rule());
        }
        if !found.samples.is_empty() {
            column = column.child(
                view()
                    .flex_col()
                    .gap_1()
                    .border_t_1()
                    .border_color(palette::border_soft())
                    .pt_1p5()
                    .children(found.samples.iter().take(2).map(sample_line)),
            );
        }
        column.into_element()
    })
}

/// The held-out prompts that are also in the training data.
fn leakage_box(samples: &[String]) -> impl IntoElement {
    view()
        .flex_col()
        .gap_0p5()
        .rounded(px(8.0))
        .border_1()
        .border_color(palette::danger().opacity(0.25))
        .bg(palette::danger().opacity(0.08))
        .p_2()
        .child(
            text("Overlapping eval prompts detected:")
                .text_size(px(11.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette::danger()),
        )
        .children(samples.iter().map(|sample| {
            text(format!("• {sample}"))
                .text_size(px(11.0))
                .font_family(MONO)
                .text_color(palette::danger())
                .number_of_lines(1)
        }))
}

/// A warning in the server's words, its mark beside it.
fn warning_line(warning: &str) -> impl IntoElement {
    view()
        .flex_row()
        .items_start()
        .gap_1p5()
        .child(
            view().flex_shrink_0().child(
                icon()
                    .name(IconName::TriangleAlert)
                    .size(14.0)
                    .tint(move || Tint::from(amber())),
            ),
        )
        .child(
            text(warning.to_owned())
                .text_size(px(11.0))
                .text_color(amber()),
        )
}

/// The rule that scores a reinforcement run's answers.
fn reward_rule() -> impl IntoElement {
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .border_t_1()
        .border_color(palette::border_soft())
        .pt_2()
        .child(
            text("GRPO Auto-Verifier Rule:")
                .text_size(px(11.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || theme().foreground),
        )
        .child(view().flex_1().min_w(px(200.0)).child(dense_field(
            "exact | contains | json | json-keys:k1,k2 | regex:...",
            false,
            |state| state.reward_rule.clone(),
            |value| wizard::update(|state| state.reward_rule = value),
        )))
}

/// One example as the server read it: the prompt, an arrow, the answer,
/// each on the short line the web gives 11 points under a `text-xs`.
fn sample_line(sample: &PreviewSampleRow) -> impl IntoElement {
    view()
        .flex_row()
        .overflow_hidden()
        .child(
            sample_word(SharedString::from("Q: "))
                .text_color(palette::accent())
                .flex_none(),
        )
        .child(
            view().min_w_0().child(
                sample_word(SharedString::from(sample.prompt.clone()))
                    .text_color(body_soft())
                    .number_of_lines(1),
            ),
        )
        .child(
            sample_word(SharedString::from(" → "))
                .text_color(green())
                .flex_none(),
        )
        .child(
            view().min_w_0().child(
                sample_word(SharedString::from(sample.completion.clone()))
                    .text_color(body_soft())
                    .number_of_lines(1),
            ),
        )
}

/// A piece of an example: 11 points of the monospace face on the 14.67
/// line a `text-xs` leaves it.
fn sample_word(words: SharedString) -> Text {
    text(words)
        .text_size(px(11.0))
        .line_height(px(44.0 / 3.0))
        .font_family(MONO)
}

// --- Step 2: the model, and the job -----------------------------------------

/// Step 2: the base model and where the adapter goes, the controls the
/// server would otherwise set, and the way to start.
fn step_model() -> impl IntoElement {
    view()
        .flex_col()
        .gap_2p5()
        .border_t_1()
        .border_color(palette::border_soft())
        .pt_3()
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .child(step_title(
                    Some(IconName::Sparkles),
                    "Step 2 · Base Model & Output",
                    palette::accent(),
                ))
                .child(custom_model_toggle()),
        )
        .child(when(
            move || {
                wizard::wizard().with(|state| !state.use_custom_model && !state.presets.is_empty())
            },
            || {
                view().flex_row().flex_wrap().gap_2().child(each(
                    move || wizard::wizard().with(|state| state.presets.clone()),
                    |preset: &TrainPresetInfo| preset.id.clone(),
                    |preset, _| view().flex_1().min_w(px(200.0)).child(preset_card(preset)),
                ))
            },
        ))
        .child(when(
            move || {
                wizard::wizard().with(|state| state.use_custom_model || state.presets.is_empty())
            },
            || {
                labeled(
                    "Base Model Preset, Local Directory, or HF Repo",
                    web::small_field(
                        wizard::wizard,
                        "qwen3-1.7b or /path/to/checkpoint",
                        true,
                        |state| state.model.clone(),
                        |state, value| state.model = value,
                    ),
                )
            },
        ))
        .child(labeled(
            "Save Trained Adapter To",
            web::small_field(
                wizard::wizard,
                "./peft_quick_out",
                true,
                |state| state.out_dir.clone(),
                |state, value| state.out_dir = value,
            ),
        ))
        .child(overrides_toggle())
        .child(when(
            move || wizard::wizard().with(|state| state.show_overrides),
            overrides_grid,
        ))
        .child(launch_button())
}

/// The words of the toggle to a model typed by hand, as the page has it.
fn custom_model_words() -> &'static str {
    if wizard::wizard().with(|state| state.use_custom_model) {
        "Choose from Presets"
    } else {
        "Use Custom Local Path / HF Repo"
    }
}

/// The way from the presets' cards to a model typed by hand, and back.
fn custom_model_toggle() -> impl IntoElement {
    button()
        .on_press(wizard::toggle_custom_model)
        .accessibility_label(move || SharedString::from(custom_model_words()))
        .child(
            text(move || SharedString::from(custom_model_words()))
                .text_size(px(11.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(palette::accent()),
        )
}

/// One of the base models: its name and its state, what it is good for, and
/// what it needs. The one chosen is washed in the brand's color.
fn preset_card(preset: ReadSignal<TrainPresetInfo>) -> impl IntoElement {
    let preset = preset.get_untracked();
    let id = preset.id.clone();
    let cached_path = preset.cached_path.clone();
    let pressed = id.clone();
    let chosen = Rc::new(move || {
        wizard::wizard().with(|state| {
            state.model == id
                || cached_path
                    .as_ref()
                    .is_some_and(|path| *path == state.model)
        })
    });
    let fill = Rc::clone(&chosen);
    let line = Rc::clone(&chosen);
    let state_fill = if preset.cached {
        palette::emerald().opacity(0.15)
    } else if preset.recommended {
        palette::accent().opacity(0.15)
    } else {
        AdaptiveColor::rgb(0x0000_0000, 0x00FF_FFFF).opacity(0.05)
    };
    let state_tone = if preset.cached {
        palette::ok()
    } else if preset.recommended {
        palette::accent()
    } else {
        palette::text_muted()
    };
    // The server sends its sizes as single-precision numbers, which the
    // web Studio prints with all their digits (`~3.4000000953674316 GB`);
    // here they are the sizes they are.
    let state = if preset.cached {
        "Cached locally".to_owned()
    } else {
        format!("~{} GB", preset.approx_download_gib)
    };
    button()
        .on_press(move || {
            let id = pressed.clone();
            wizard::update(move |state| state.model = id);
        })
        .accessibility_label(preset.label.clone())
        .flex_col()
        .gap_1()
        .items_start()
        .rounded(px(12.0))
        .p_2p5()
        .border_1()
        .border_color(move || {
            if line() {
                palette::accent()
            } else {
                palette::border()
            }
        })
        .style_when(move || fill(), |style| style.bg(chosen_paper()))
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_1()
                .w_full()
                .child(
                    text(preset.label.clone())
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                )
                .child(pill(state, 10.0, false, state_fill, state_tone)),
        )
        .child(
            text(preset.summary.clone())
                .text_size(px(11.0))
                .text_color(palette::text_muted())
                .number_of_lines(2),
        )
        .child(mono(
            format!(
                "{} · ~{} GiB GPU memory (Q4)",
                preset.params, preset.approx_vram_q4_gib
            ),
            10.0,
            help_tone(),
        ))
}

/// The words of the toggle to the tuning controls, as the page has it.
fn overrides_words() -> &'static str {
    if wizard::wizard().with(|state| state.show_overrides) {
        "Hide optional tuning controls"
    } else {
        "Optional tuning controls (auto-configured by default)"
    }
}

/// The way to the tuning controls the server would otherwise set.
fn overrides_toggle() -> impl IntoElement {
    button()
        .on_press(wizard::toggle_overrides)
        .accessibility_label(move || SharedString::from(overrides_words()))
        .flex_row()
        .items_center()
        .gap_1p5()
        .self_start()
        .child(
            icon()
                .name(IconName::Sliders)
                .size(14.0)
                .tint(move || Tint::from(palette::text_muted())),
        )
        .child(
            text(move || SharedString::from(overrides_words()))
                .text_xs()
                .text_color(palette::text_muted()),
        )
}

/// A web Studio's select's items from `(what each is called, its words)`.
fn choice_list(
    choices: impl IntoIterator<Item = (&'static str, &'static str)>,
) -> Vec<(SharedString, SharedString)> {
    choices
        .into_iter()
        .map(|(key, title)| (SharedString::from(key), SharedString::from(title)))
        .collect()
}

/// The tuning controls, each with its explanation: the quantization, the
/// rank, the passes, the layers, the noise and an adapter to continue from.
fn overrides_grid() -> impl IntoElement {
    view()
        .flex_row()
        .flex_wrap()
        .gap_2p5()
        .rounded(px(12.0))
        .border_1()
        .border_color(palette::border_soft())
        .bg(palette::inner())
        .p_3()
        .child(quant_control())
        .child(rank_control())
        .child(passes_control())
        .child(layers_control())
        .child(noise_control())
        .child(continue_control())
}

/// What a select shows as chosen: the key the wizard's state has.
fn chosen(
    read: impl Fn(&WizardState) -> &'static str + Copy + 'static,
) -> impl Fn() -> Option<SharedString> + 'static {
    move || Some(SharedString::from(wizard::wizard().with(read)))
}

/// What a select's choice does: `set` the wizard's state from the key
/// chosen, when the key is one.
fn picking<T: Copy + 'static>(
    from_key: fn(&str) -> Option<T>,
    set: fn(&mut WizardState, T),
) -> impl Fn(&SharedString) + 'static {
    move |key| {
        if let Some(value) = from_key(key) {
            wizard::update(move |state| set(state, value));
        }
    }
}

/// Sets the quantization.
fn set_quant(state: &mut WizardState, quant: Quant) {
    state.quant = quant;
}

/// Sets the layers.
fn set_targets(state: &mut WizardState, targets: Targets) {
    state.targets = targets;
}

/// The base model's quantization.
fn quant_control() -> impl IntoElement {
    control(
        "Memory Mode",
        "Base Quantization (Q4 / Q8 / BF16)",
        "Compresses the frozen base model to save GPU memory. Q4 uses ~4× less VRAM with nearly \
         identical fine-tuning quality — best default for single GPUs.",
        web::small_choice(
            chosen(|state| state.quant.key()),
            choice_list(
                Quant::CHOICES
                    .iter()
                    .map(|(quant, title)| (quant.key(), *title)),
            ),
            "Auto (Recommended)",
            "Memory Mode",
            picking(Quant::from_key, set_quant),
        )
        .into_element(),
    )
}

/// The adapter's rank.
fn rank_control() -> impl IntoElement {
    control(
        "Adapter Size (r)",
        "LoRA Rank r",
        "How many trainable parameters the adapter has. Use 8 for simple tone/JSON formatting, 16 \
         for general tasks, 32 for complex domain knowledge.",
        dense_field(
            "Auto (8–32)",
            false,
            |state| state.rank_override.clone(),
            |value| wizard::update(|state| state.rank_override = value),
        )
        .into_element(),
    )
}

/// The passes over the data.
fn passes_control() -> impl IntoElement {
    control(
        "Passes (Epochs)",
        "Training Epochs",
        "How many full passes the model reads your dataset. Too many causes memorization; Tensa \
         automatically stops early if validation stops improving.",
        dense_field(
            "Auto (2–5)",
            false,
            |state| state.epochs_override.clone(),
            |value| wizard::update(|state| state.epochs_override = value),
        )
        .into_element(),
    )
}

/// Which layers the adapter trains.
fn layers_control() -> impl IntoElement {
    control(
        "Adapted Layers",
        "LoRA Target Modules",
        "All (7 projections) gives maximum quality. Attention-only uses fewer trainable params \
         for fast style tuning; MLP-only targets factual/domain capacity.",
        web::small_choice(
            chosen(|state| state.targets.key()),
            choice_list(
                Targets::CHOICES
                    .iter()
                    .map(|(targets, key)| (targets.key(), *key)),
            ),
            "All Layers (Best Quality)",
            "Adapted Layers",
            picking(Targets::from_key, set_targets),
        )
        .into_element(),
    )
}

/// The noise put on the embeddings.
fn noise_control() -> impl IntoElement {
    control(
        "NEFTune Noise",
        "NEFTune Embedding Regularization",
        "Adds tiny uniform noise to token embeddings during training (alpha=5 is standard). Helps \
         small datasets generalize without memorizing exact phrasings, at zero extra VRAM.",
        web::small_choice(
            chosen(|state| leak(state.neftune_alpha)),
            choice_list(
                NEFTUNE_CHOICES
                    .iter()
                    .map(|(alpha, title)| (leak(*alpha), *title)),
            ),
            "Off (0.0)",
            "NEFTune Noise",
            |key| {
                let alpha = key.parse::<f64>().unwrap_or(0.0);
                wizard::update(move |state| state.neftune_alpha = alpha);
            },
        )
        .into_element(),
    )
}

/// An adapter to continue from.
fn continue_control() -> impl IntoElement {
    control(
        "Continue From Adapter",
        "Multi-Stage Training (--init-adapter)",
        "Optional path to an existing PEFT adapter directory to warm-start from (e.g. run DPO or \
         GRPO on top of an SFT adapter without merging base weights first).",
        dense_field(
            "./prev_peft_adapter",
            false,
            |state| state.init_adapter_path.clone(),
            |value| wizard::update(|state| state.init_adapter_path = value),
        )
        .into_element(),
    )
}

/// A noise's key in the select, which is its number: kept for the list's
/// life, as a select's items outlive the call that made them.
fn leak(number: f64) -> &'static str {
    Box::leak(number.to_string().into_boxed_str())
}

/// One tuning control: its name with its explanation, over its field.
fn control(
    name: &'static str,
    title: &'static str,
    body: &'static str,
    field: AnyElement,
) -> impl IntoElement {
    view()
        .flex_1()
        .min_w(px(150.0))
        .flex_col()
        .gap_1()
        .child(
            view()
                .flex_row()
                .items_center()
                .child(
                    text(name)
                        .text_size(px(11.0))
                        .text_color(palette::text_muted()),
                )
                .child(help_tip(title, body)),
        )
        .child(field)
}

/// The words of the wizard's one action, as the page has them.
fn launch_words() -> &'static str {
    if wizard::wizard().with(|state| state.submitting) {
        "Launching Single-GPU Job..."
    } else {
        "Start Auto Fine-Tuning"
    }
}

/// The wizard's one action, the whole width: it starts a job on the data
/// and the model.
fn launch_button() -> impl IntoElement {
    web::launch_button(
        move || SharedString::from(launch_words()),
        move || SharedString::from(launch_words()),
        || IconName::Play,
        move || wizard::wizard().with(|state| state.submitting),
        move || !wizard::wizard().with(WizardState::can_start),
        wizard::start,
    )
}

// --- Step 3: the job ---------------------------------------------------------

/// The job the wizard follows, as the page has it now.
fn active() -> Option<TrainJobInfo> {
    wizard::wizard().with(|state| state.active().cloned())
}

/// Whether the job is training now.
fn running() -> bool {
    active().is_some_and(|job| job.running())
}

/// Step 3: the job under way, how far it is and what its measures say;
/// what they mean in plain words; and its curve.
fn step_progress() -> impl IntoElement {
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
                        .flex_col()
                        // The web's heading is an inline-flex in a block of
                        // its own text, on a line 24 tall: 3 over it, and
                        // 1 between it and the line under.
                        .gap(px(1.0))
                        .child(
                            view()
                                .mt(px(3.0))
                                .flex_row()
                                .items_center()
                                .child(step_title(
                                    None,
                                    "Step 3 · Live Learning Progress",
                                    palette::accent(),
                                ))
                                .child(help_tip(
                                    "How to read this chart",
                                    "Orange = error on training examples. Green dashed = error on \
                                     10% held-out examples the model never trained on. Both going \
                                     down means real learning; if green goes up while orange goes \
                                     down, Tensa restores the best checkpoint automatically.",
                                )),
                        )
                        .child(
                            text(
                                "Automatic 90/10 validation split · zero-VRAM best snapshot · \
                                 automatic early stop",
                            )
                            .text_size(px(11.0))
                            .text_color(palette::text_muted()),
                        ),
                )
                .child(when(move || active().is_some(), status_pill)),
        )
        .child(when(move || active().is_some(), job_panel))
        .child(when(
            move || active().is_some_and(|job| diagnosis(&job).is_some()),
            diagnosis_card,
        ))
        .child(loss_chart())
}

/// The job's state and how far along it is: the success's green when it
/// finished, the danger's red when it failed, the brand's color the rest of
/// the time.
fn status_pill() -> impl IntoElement {
    let words = move || {
        active().map_or_else(String::new, |job| {
            format!("{} · {:.0}%", job.status, job.progress * 100.0)
        })
    };
    let done = move || active().is_some_and(|job| job.completed());
    let failed = move || active().is_some_and(|job| job.status == "failed");
    view()
        .rounded(px(999.0))
        .px_2p5()
        .py_0p5()
        .style_when(done, |style| style.bg(palette::emerald().opacity(0.15)))
        .style_when(failed, |style| style.bg(palette::danger().opacity(0.15)))
        .style_when(
            move || active().is_some_and(|job| !job.completed() && job.status != "failed"),
            |style| style.bg(palette::accent().opacity(0.15)),
        )
        .child(
            text(move || SharedString::from(words()))
                .text_size(px(11.0))
                .font_family(MONO)
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || {
                    if done() {
                        palette::ok()
                    } else if failed() {
                        palette::danger()
                    } else {
                        palette::accent()
                    }
                }),
        )
}

/// The job's panel: which pass and step it is on, the way to stop it or
/// clear it, how far along, and its measures.
fn job_panel() -> impl IntoElement {
    view()
        .flex_col()
        .gap_2()
        .rounded(px(12.0))
        .border_1()
        .border_color(palette::border_soft())
        .bg(palette::inner())
        .p_3()
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    text(move || {
                        SharedString::from(active().map_or_else(String::new, |job| {
                            let total = if job.total_steps == 0 {
                                "…".to_owned()
                            } else {
                                job.total_steps.to_string()
                            };
                            format!(
                                "Pass {}/{} · Step {}/{} · {} r={}",
                                job.current_epoch,
                                job.epochs,
                                job.step,
                                total,
                                job.quant.to_uppercase(),
                                job.rank
                            )
                        }))
                    })
                    .text_size(px(11.0))
                    .font_family(MONO)
                    .text_color(palette::text_muted()),
                )
                .child(stop_button()),
        )
        .child(web::fraction_bar(8.0, move || {
            #[allow(
                clippy::cast_possible_truncation,
                reason = "a share of a bar, never large"
            )]
            let share = (active().map_or(0.0, |job| job.progress) * 100.0).clamp(2.0, 100.0) as f32;
            share / 100.0
        }))
        .child(metrics_row())
        .child(when(
            move || active().is_some_and(|job| job.running() && job.phase_detail.is_some()),
            phase_detail,
        ))
        .child(when(
            move || active().is_some_and(|job| job.error.is_some()),
            job_error,
        ))
}

/// `Stop` while the job trains, `Clear` once it is over: the web Studio's
/// bordered small button.
fn stop_button() -> impl IntoElement {
    let words = move || if running() { "Stop" } else { "Clear" };
    button()
        .on_press(move || {
            if let Some(job_id) = active().map(|job| job.job_id) {
                wizard::cancel_or_delete(&job_id);
            }
        })
        .accessibility_label(move || SharedString::from(words()))
        .flex_row()
        .items_center()
        .gap_1()
        .rounded(px(8.0))
        .px_2()
        .py_0p5()
        .border_1()
        .border_color(palette::border())
        .hover(|style| style.border_color(palette::danger()))
        .child(when(running, || {
            view().flex_shrink_0().child(
                icon()
                    .name(IconName::Square)
                    .size(12.0)
                    .tint(move || Tint::from(palette::text_muted())),
            )
        }))
        .child(when(
            move || !running(),
            || {
                view().flex_shrink_0().child(
                    icon()
                        .name(IconName::Trash)
                        .size(12.0)
                        .tint(move || Tint::from(palette::text_muted())),
                )
            },
        ))
        .child(
            text(move || SharedString::from(words()))
                .text_size(px(11.0))
                .text_color(palette::text_muted()),
        )
}

/// The job's measures in a row: the training error, the best held-out
/// error, how fast it trains, and how long is left or how long it took.
fn metrics_row() -> impl IntoElement {
    let tokens = move || {
        active()
            .and_then(|job| job.tokens_per_sec)
            .filter(|tokens| *tokens > 0.0)
    };
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_4()
        .child(measure(
            "Train Error: ",
            |job| job.train_nll,
            palette::accent(),
        ))
        .child(measure("Best Val Error: ", |job| job.best_val_nll, green()))
        .child(when(
            move || tokens().is_some(),
            move || {
                mono(
                    move || {
                        SharedString::from(format!("{} tok/s", tokens().map_or(0.0, f64::round)))
                    },
                    11.0,
                    body(),
                )
            },
        ))
        .child(when(
            move || running() && active().is_some_and(|job| job.eta_secs.is_some()),
            || {
                mono(
                    move || {
                        SharedString::from(format!(
                            "ETA ~{}",
                            wizard::format_duration(active().and_then(|job| job.eta_secs))
                        ))
                    },
                    11.0,
                    body(),
                )
            },
        ))
        .child(when(
            move || !running() && active().is_some_and(|job| job.elapsed_secs.is_some()),
            || {
                mono(
                    move || {
                        SharedString::from(format!(
                            "Done in {}",
                            wizard::format_duration(active().and_then(|job| job.elapsed_secs))
                        ))
                    },
                    11.0,
                    body(),
                )
            },
        ))
}

/// One measure of the job: its name, and its value with the perplexity it
/// means, or a dash.
#[allow(
    clippy::significant_drop_tightening,
    reason = "a short row of a measure"
)]
fn measure(
    name: &'static str,
    read: impl Fn(&TrainJobInfo) -> Option<f64> + Copy + 'static,
    tone: AdaptiveColor,
) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_1()
        .child(mono(name, 11.0, body()))
        .child(
            text(move || {
                SharedString::from(active().and_then(|job| read(&job)).map_or_else(
                    || "—".to_owned(),
                    |nll| format!("{nll:.3} ({})", wizard::perplexity(nll)),
                ))
            })
            .text_size(px(11.0))
            .font_family(MONO)
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(tone),
        )
}

/// What the job is doing in the server's words, its loader turning beside
/// them.
fn phase_detail() -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_1p5()
        .rounded(px(8.0))
        .bg(palette::accent().opacity(0.1))
        .px_2p5()
        .py_1p5()
        .child(spinning(IconName::LoaderCircle, 14.0, phase_tone()))
        .child(
            text(move || {
                SharedString::from(
                    active()
                        .and_then(|job| job.phase_detail)
                        .unwrap_or_default(),
                )
            })
            .text_size(px(11.0))
            .text_color(phase_tone()),
        )
}

/// Why the job failed, when it did.
fn job_error() -> impl IntoElement {
    view()
        .rounded(px(8.0))
        .bg(palette::danger().opacity(0.1))
        .px_2p5()
        .py_1p5()
        .child(
            text(move || {
                SharedString::from(active().and_then(|job| job.error).unwrap_or_default())
            })
            .text_size(px(11.0))
            .text_color(palette::danger()),
        )
}

/// What a finished job's measures say in plain words: green when the model
/// generalizes, amber when it asks for care, the card's own colors when
/// only the training error is known.
fn diagnosis_card() -> impl IntoElement {
    let found = move || active().and_then(|job| diagnosis(&job));
    let good = move || found().is_some_and(|found| found.tone == Tone::Good);
    let warn = move || found().is_some_and(|found| found.tone == Tone::Warn);
    let info = move || found().is_some_and(|found| found.tone == Tone::Info);
    view()
        .flex_col()
        .rounded(px(12.0))
        .border_1()
        .p_3()
        .style_when(good, |style| {
            style
                .border_color(palette::emerald().opacity(0.3))
                .bg(palette::emerald().opacity(0.08))
        })
        .style_when(warn, |style| {
            style
                .border_color(palette::warn_line().opacity(0.3))
                .bg(amber().opacity(0.08))
        })
        .style_when(info, |style| {
            style.border_color(palette::border()).bg(palette::inner())
        })
        .child(
            text(move || {
                SharedString::from(found().map_or_else(String::new, |found| found.headline))
            })
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(move || {
                found().map_or(palette::text(), |found| match found.tone {
                    Tone::Good => green_deep(),
                    Tone::Warn => amber_deep(),
                    Tone::Info => palette::text(),
                })
            }),
        )
        .child(
            text(move || {
                SharedString::from(found().map_or_else(String::new, |found| found.detail))
            })
            .text_size(px(11.0))
            .text_color(move || {
                found()
                    .map_or(palette::text(), |found| match found.tone {
                        Tone::Good => green_deep(),
                        Tone::Warn => amber_deep(),
                        Tone::Info => palette::text(),
                    })
                    .opacity(0.9)
            })
            .mt_0p5(),
        )
}

/// The job's curve while it has one: what the two lines are and the range
/// they span; until then, the place they will fill.
fn loss_chart() -> impl IntoElement {
    let has_points = move || wizard::wizard().with(|state| !state.loss_points.is_empty());
    let bare = move || !has_points();
    view()
        .w_full()
        .rounded(px(12.0))
        .border_1()
        .border_color(palette::border_soft())
        .bg(palette::inner())
        .p_3()
        .child(when(bare, || {
            view()
                .h(px(152.0))
                .w_full()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_1()
                .px_4()
                .rounded(px(12.0))
                .border_1()
                .border_dashed()
                .border_color(palette::border())
                .child(
                    text("Learning curve will stream here as soon as training starts.")
                        .text_xs()
                        .text_color(faint()),
                )
                .child(
                    text(
                        "Lower error = better predictions. Tensa automatically tracks held-out \
                         accuracy to prevent memorization.",
                    )
                    // Under the box's `text-xs`, 11 points take a line of
                    // four thirds.
                    .text_size(px(11.0))
                    .line_height(px(44.0 / 3.0))
                    .text_color(faint())
                    .opacity(0.8),
                )
        }))
        .child(when(has_points, curve_legend))
        .child(when(has_points, curve_canvas))
}

/// The curve's legend and the range it spans.
fn curve_legend() -> impl IntoElement {
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_2()
        .mb_2()
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_3()
                .child(legend_item("Training Error (NLL)", palette::accent()))
                .child(legend_item(
                    "Validation Error (unseen 10%)",
                    palette::emerald(),
                )),
        )
        .child(mono(
            move || {
                SharedString::from(wizard::wizard().with(|state| {
                    let values = state
                        .loss_points
                        .iter()
                        .flat_map(|point| point.train_nll.into_iter().chain(point.val_nll))
                        .collect::<Vec<_>>();
                    let (least, most) = bounds(&values);
                    format!("lower is better · range {least:.2} – {most:.2}")
                }))
            },
            11.0,
            palette::text_muted(),
        ))
}

/// A line's dot and its name.
fn legend_item(name: &'static str, tone: AdaptiveColor) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_1p5()
        .child(view().size(px(8.0)).rounded(px(4.0)).bg(tone))
        .child(
            text(name)
                .text_size(px(11.0))
                .text_color(palette::text_muted()),
        )
}

/// The least and the greatest of a curve's losses.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "losses, drawn on the curve"
)]
fn bounds(values: &[f64]) -> (f32, f32) {
    values
        .iter()
        .fold((f32::MAX, f32::MIN), |(least, most), value| {
            let value = *value as f32;
            (least.min(value), most.max(value))
        })
}

/// The curve itself: the training error in the brand's color, the held-out
/// error dashed in green with a dot at every score, each by its step.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "step numbers and losses, drawn as canvas points"
)]
fn curve_canvas() -> impl IntoElement {
    const HEIGHT: f32 = 160.0;
    const PAD: f32 = 14.0;
    let width = signal(0.0_f32);
    view()
        .w_full()
        .h(px(HEIGHT))
        .on_layout(move |bounds: &Bounds<Points>| width.set(bounds.size.width.0))
        .child(
            canvas(move || {
                let width = width.get().max(1.0);
                let (points, last_step) = wizard::wizard().with(|state| {
                    let last = state
                        .loss_points
                        .iter()
                        .map(|point| point.step)
                        .max()
                        .unwrap_or(1)
                        .max(1);
                    (state.loss_points.clone(), last as f32)
                });
                let values = points
                    .iter()
                    .flat_map(|point| point.train_nll.into_iter().chain(point.val_nll))
                    .collect::<Vec<_>>();
                let (least, most) = bounds(&values);
                let span = (most - least).max(1e-4);
                let to_x = |step: u64| PAD + (step as f32 / last_step) * (width - PAD * 2.0);
                let to_y = |value: f64| {
                    HEIGHT - PAD - ((value as f32 - least) / span) * (HEIGHT - PAD * 2.0)
                };
                let trained = points
                    .iter()
                    .filter_map(|point| point.train_nll.map(|nll| (to_x(point.step), to_y(nll))));
                let scored = points
                    .iter()
                    .filter_map(|point| point.val_nll.map(|nll| (to_x(point.step), to_y(nll))));
                let painter = stroke(Painter::new(), trained, palette::accent(), &[]);
                let painter = stroke(
                    painter,
                    scored.clone(),
                    palette::emerald(),
                    &[px(5.0), px(3.0)],
                );
                // A dot at every score, in the validation line's green.
                scored.fold(
                    painter.fill_color(color(palette::emerald())),
                    |painter, (x, y)| painter.begin_path().arc(x, y, 3.2, 0.0, TAU).fill(),
                )
            })
            .size_full(),
        )
}

/// A line through `points` on `painter`, in `tone`: round at its ends and
/// joins, dashed where `dash` says.
fn stroke(
    painter: Painter,
    points: impl Iterator<Item = (f32, f32)>,
    tone: AdaptiveColor,
    dash: &[Points],
) -> Painter {
    let mut points = points.peekable();
    let Some((first, y)) = points.next() else {
        return painter;
    };
    let painter = points.fold(
        painter
            .stroke_color(color(tone))
            .line_width(2.2)
            .line_cap(LineCap::Round)
            .line_join(LineJoin::Round)
            .line_dash(dash)
            .begin_path()
            .move_to(first, y),
        |painter, (x, y)| painter.line_to(x, y),
    );
    painter.stroke()
}

// --- Step 4: the adapter -----------------------------------------------------

/// The Before/After samples a finished job left: its report's when it wrote
/// one, else those it sent as it trained.
fn comparisons() -> Vec<BeforeAfterSample> {
    wizard::wizard().with(|state| {
        state
            .active()
            .and_then(|job| job.report.as_ref())
            .map_or_else(
                || state.live_comparisons.clone(),
                |report| report.comparisons.clone(),
            )
    })
}

/// The words of an action while it works and when it is idle.
fn working_words(busy: bool, working: &'static str, idle: &'static str) -> &'static str {
    if busy { working } else { idle }
}

/// Step 4: a new prompt asked of both weights, the adapter mounted, merged
/// or published, a chat with it once it is mounted, the way to repeat the
/// run, and the samples it held out.
fn step_publish() -> impl IntoElement {
    view()
        .flex_col()
        .gap_4()
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .child(step_title(
                    Some(IconName::MessageSquare),
                    "Step 4 · Test Side-by-Side & Publish",
                    green(),
                ))
                .child(mono(
                    move || {
                        SharedString::from(format!(
                            "Saved adapter: {}",
                            active().map_or_else(String::new, |job| job.out_dir)
                        ))
                    },
                    11.0,
                    palette::text_muted(),
                )),
        )
        .child(side_by_side())
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_3()
                .child(deploy_card())
                .child(merge_card())
                .child(publish_card()),
        )
        .child(when(
            move || wizard::wizard().with(|state| state.mounted_live),
            live_chat,
        ))
        .child(reproduce_bar())
        .child(when(move || !comparisons().is_empty(), held_out_samples))
}

/// A new prompt asked of the base and of the fine-tuned model, and what
/// each answered.
fn side_by_side() -> impl IntoElement {
    let busy = move || wizard::wizard().with(|state| state.comparing);
    let words = move || working_words(busy(), "Generating...", "Compare Base vs Tuned");
    view()
        .flex_col()
        .gap_2p5()
        .rounded(px(12.0))
        .border_1()
        .border_color(palette::border_soft())
        .bg(palette::inner())
        .p_3()
        .child(
            text("Try a brand-new prompt right now (Base Model vs Your Fine-Tuned Model)")
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || theme().foreground),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(view().flex_1().min_w(px(240.0)).child(web::small_field(
                    wizard::wizard,
                    "Type any new prompt to compare Base vs Fine-Tuned...",
                    false,
                    |state| state.test_prompt.clone(),
                    |state, value| state.test_prompt = value,
                )))
                .child(web::shaped_button_as(
                    Shape::Panel,
                    Look::InkFill,
                    move || SharedString::from(words()),
                    move || SharedString::from(words()),
                    || Some(IconName::Sparkles),
                    busy,
                    move || {
                        busy() || wizard::wizard().with(|state| state.test_prompt.trim().is_empty())
                    },
                    wizard::compare,
                )),
        )
        .child(when(
            move || wizard::wizard().with(|state| state.live_compare.is_some()),
            live_answers,
        ))
}

/// What each weight answered, and how long it took.
fn live_answers() -> impl IntoElement {
    view()
        .flex_row()
        .flex_wrap()
        .gap_3()
        .pt_1()
        .child(view().flex_1().min_w(px(240.0)).child(answer_card(
            "Base Model (Before)",
            |result| result.base_ms,
            |result| result.base_output.clone(),
            false,
        )))
        .child(view().flex_1().min_w(px(240.0)).child(answer_card(
            "Your Fine-Tuned Model (After)",
            |result| result.tuned_ms,
            |result| result.tuned_output.clone(),
            true,
        )))
}

/// One weight's answer under its name and its time.
fn answer_card(
    name: &'static str,
    millis: impl Fn(&CompareJobResponse) -> u64 + Copy + 'static,
    output: impl Fn(&CompareJobResponse) -> String + Copy + 'static,
    tuned: bool,
) -> impl IntoElement {
    let tone = if tuned { palette::ok() } else { faint() };
    view()
        .flex_col()
        .gap_1()
        .rounded(px(12.0))
        .p_3()
        .border_1()
        .border_color(if tuned {
            palette::emerald().opacity(0.35)
        } else {
            palette::border_soft()
        })
        .bg(if tuned {
            palette::emerald().opacity(0.05)
        } else {
            palette::card()
        })
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_2()
                .mb_1()
                .child(
                    text(name.to_ascii_uppercase())
                        .text_size(px(11.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(tone),
                )
                .child(mono(
                    move || {
                        SharedString::from(format!(
                            "{} ms",
                            wizard::wizard()
                                .with(|state| { state.live_compare.as_ref().map_or(0, millis) })
                        ))
                    },
                    11.0,
                    tone,
                )),
        )
        .child(
            text(move || {
                SharedString::from(wizard::wizard().with(|state| {
                    state
                        .live_compare
                        .as_ref()
                        .map_or_else(String::new, |result| shown(output(result)))
                }))
            })
            .text_xs()
            .font_family(MONO)
            .text_color(if tuned { palette::text() } else { body_soft() }),
        )
}

/// An answer as it is shown: `(empty)` when there is none.
fn shown(output: String) -> String {
    if output.is_empty() {
        "(empty)".to_owned()
    } else {
        output
    }
}

/// The card that mounts the adapter for live chat, and the ways to let it
/// go or to talk to it once it is.
fn deploy_card() -> impl IntoElement {
    let busy = move || wizard::wizard().with(|state| state.mounting);
    let mounted = move || wizard::wizard().with(|state| state.mounted_live);
    let words = move || {
        if busy() {
            "Mounting..."
        } else if mounted() {
            "Remount Live"
        } else {
            "Mount Live"
        }
    };
    inner_card()
        .child(
            view()
                .flex_col()
                .child(
                    text("Deploy Locally to Live Inference")
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                )
                .child(note_with_path(
                    "Hot-mount this LoRA adapter into",
                    "/v1/lm/chat/completions",
                    "with zero restart.",
                )),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(view().w(px(144.0)).child(dense_field(
                    "adapter-name",
                    false,
                    |state| state.adapter_name.clone(),
                    |value| wizard::update(|state| state.adapter_name = value),
                )))
                .child(web::shaped_button_as(
                    Shape::InlineAction,
                    Look::OkFill,
                    move || SharedString::from(words()),
                    move || SharedString::from(words()),
                    || Some(IconName::Rocket),
                    busy,
                    busy,
                    wizard::mount,
                ))
                .child(when(mounted, unmount_button))
                .child(when(mounted, || {
                    web::shaped_button_as(
                        Shape::InlineAction,
                        Look::OkTint,
                        "Main Chat",
                        "Main Chat",
                        || Some(IconName::ArrowRight),
                        || false,
                        || false,
                        || select(Tab::Chat),
                    )
                })),
        )
}

/// A card within Step 4: the cream under a soft border, with room between
/// what it says and what it does.
fn inner_card() -> View {
    view()
        .flex_1()
        .min_w(px(220.0))
        .flex_col()
        .justify_between()
        .gap_2p5()
        .rounded(px(12.0))
        .border_1()
        .border_color(palette::border_soft())
        .bg(palette::inner())
        .p_3()
}

/// What a card says under its name.
fn card_note(words: &'static str) -> impl IntoElement {
    text(words)
        .text_size(px(11.0))
        .text_color(palette::text_muted())
        .mt_0p5()
}

/// What a card says under its name when a path sits in the middle of it,
/// as the web's `<code>` does.
fn note_with_path(
    before: &'static str,
    path: &'static str,
    after: &'static str,
) -> impl IntoElement {
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_1()
        .mt_0p5()
        .child(
            text(before)
                .text_size(px(11.0))
                .text_color(palette::text_muted()),
        )
        .child(
            text(path)
                .text_size(px(11.0))
                .font_family(MONO)
                .text_color(palette::text_muted()),
        )
        .child(
            text(after)
                .text_size(px(11.0))
                .text_color(palette::text_muted()),
        )
}

/// The way to let the mounted adapter go.
fn unmount_button() -> impl IntoElement {
    button()
        .on_press(wizard::unmount)
        .accessibility_label("Unmount")
        .rounded(px(8.0))
        .px_2p5()
        .py_1p5()
        .border_1()
        .border_color(palette::border())
        .hover(|style| style.bg(AdaptiveColor::rgb(0x0000_0000, 0x00FF_FFFF).opacity(0.05)))
        .child(text("Unmount").text_xs().text_color(palette::text_muted()))
}

/// The card that fuses the adapter into a standalone model.
fn merge_card() -> impl IntoElement {
    let busy = move || wizard::wizard().with(|state| state.merging);
    let words = move || working_words(busy(), "Merging...", "Merge Offline");
    inner_card()
        .child(
            view()
                .flex_col()
                .child(
                    text("Export Standalone Model (Merge)")
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                )
                .child(card_note(
                    "Fuse LoRA weights offline into a standalone HF checkpoint (0 GPU VRAM).",
                )),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(view().flex_1().min_w(px(140.0)).child(dense_field(
                    "./merged_standalone",
                    false,
                    |state| state.merge_out_dir.clone(),
                    |value| wizard::update(|state| state.merge_out_dir = value),
                )))
                .child(web::shaped_button_as(
                    Shape::InlineAction,
                    Look::InkFill,
                    move || SharedString::from(words()),
                    move || SharedString::from(words()),
                    || None,
                    busy,
                    move || {
                        busy()
                            || wizard::wizard().with(|state| state.merge_out_dir.trim().is_empty())
                    },
                    wizard::merge,
                )),
        )
        .child(when(
            move || wizard::wizard().with(|state| state.merge_report.is_some()),
            || {
                mono(
                    move || {
                        SharedString::from(wizard::wizard().with(|state| {
                            state
                                .merge_report
                                .as_ref()
                                .map_or_else(String::new, |report| {
                                    format!(
                                        "Merged {} projections → {}",
                                        report.fused_projections, report.out_dir
                                    )
                                })
                        }))
                    },
                    11.0,
                    palette::ok(),
                )
            },
        ))
}

/// The card that publishes the adapter to the Hugging Face Hub.
fn publish_card() -> impl IntoElement {
    let busy = move || wizard::wizard().with(|state| state.pushing);
    let token_ready = move || wizard::wizard().with(|state| state.hf_token_configured);
    let words = move || working_words(busy(), "Pushing...", "Push to Hub");
    let private = move || wizard::wizard().with(|state| state.hf_private);
    let square = Rc::new(private);
    let tick = Rc::clone(&square);
    inner_card()
        .child(
            view()
                .flex_col()
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            text("Publish to HuggingFace Hub")
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(move || theme().foreground),
                        )
                        .child(mono(
                            move || {
                                SharedString::from(if token_ready() {
                                    "HF_TOKEN ready"
                                } else {
                                    "token required"
                                })
                            },
                            10.0,
                            palette::text_muted(),
                        )),
                )
                .child(card_note(
                    "Creates the repo if needed and uploads weights via Git-LFS (zero Python).",
                )),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(view().flex_1().min_w(px(160.0)).child(dense_field(
                    "your-org/my-adapter",
                    false,
                    |state| state.hf_repo_id.clone(),
                    |value| wizard::update(|state| state.hf_repo_id = value),
                )))
                .child(when(
                    move || !token_ready(),
                    || {
                        view().w(px(144.0)).child(dense_field(
                            "hf_... write token",
                            true,
                            |state| state.hf_token_input.clone(),
                            |value| wizard::update(|state| state.hf_token_input = value),
                        ))
                    },
                ))
                .child(
                    checkbox()
                        .checked(move || square())
                        .on_change(move |on: &bool| {
                            let on = *on;
                            wizard::update(move |state| state.hf_private = on);
                        })
                        .accessibility_label("Private")
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .indicator_style(|style| {
                            style.size(px(16.0)).items_center().justify_center()
                        })
                        .indicator(tick_square(move || tick()))
                        .child(
                            text("Private")
                                .text_size(px(11.0))
                                .text_color(palette::text_muted()),
                        ),
                )
                .child(web::shaped_button_as(
                    Shape::InlineAction,
                    Look::OkFill,
                    move || SharedString::from(words()),
                    move || SharedString::from(words()),
                    || Some(IconName::CloudUpload),
                    busy,
                    move || {
                        busy() || wizard::wizard().with(|state| state.hf_repo_id.trim().is_empty())
                    },
                    wizard::push,
                )),
        )
        .child(when(
            move || wizard::wizard().with(|state| state.push_report.is_some()),
            published_link,
        ))
}

/// Where the push published to: a press opens it, as the web's link does.
fn published_link() -> impl IntoElement {
    let url = move || {
        wizard::wizard().with(|state| {
            state
                .push_report
                .as_ref()
                .map_or_else(String::new, |report| report.repo_url.clone())
        })
    };
    button()
        .on_press(move || drop(open_url(url())))
        .accessibility_label(move || SharedString::from(format!("Published: {}", url())))
        .flex_row()
        .items_center()
        .gap_1()
        .self_start()
        .hover(|style| style.bg(palette::accent().opacity(0.08)))
        .child(
            text(move || SharedString::from(format!("Published: {}", url())))
                .text_size(px(11.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(palette::ok()),
        )
        .child(
            icon()
                .name(IconName::ExternalLink)
                .size(12.0)
                .tint(move || Tint::from(palette::ok())),
        )
}

/// The chat with the mounted adapter: the weights that answer, the turns
/// said so far, the system prompt, and the way to say more.
fn live_chat() -> impl IntoElement {
    let busy = move || wizard::wizard().with(|state| state.chat_busy);
    let words = move || working_words(busy(), "Replying...", "Send");
    view()
        .flex_col()
        .gap_2p5()
        .rounded(px(12.0))
        .border_1()
        .border_color(palette::emerald().opacity(0.3))
        .bg(palette::emerald().opacity(0.04))
        .p_3()
        .child(chat_header())
        .child(when(
            move || wizard::wizard().with(|state| !state.chat_history.is_empty()),
            chat_history,
        ))
        .child(web::small_field(
            wizard::wizard,
            "Optional system prompt (auto-loaded from adapter if left blank)...",
            false,
            |state| state.system_prompt.clone(),
            |state, value| state.system_prompt = value,
        ))
        .child(
            view()
                .flex_row()
                .gap_2()
                .child(view().flex_1().child(chat_input()))
                .child(web::shaped_button_as(
                    Shape::Panel,
                    Look::OkFill,
                    move || SharedString::from(words()),
                    move || SharedString::from(words()),
                    || None,
                    busy,
                    move || {
                        busy() || wizard::wizard().with(|state| state.chat_input.trim().is_empty())
                    },
                    wizard::send_chat,
                )),
        )
}

/// The chat's head: the adapter's name, which weights answer, and the way
/// to forget what was said.
fn chat_header() -> impl IntoElement {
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
                        .name(IconName::MessageSquare)
                        .size(16.0)
                        .tint(move || Tint::from(green())),
                )
                .child(
                    text("Live Multi-Turn Chat ·")
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                )
                .child(mono(
                    move || {
                        SharedString::from(wizard::wizard().with(|state| {
                            state
                                .mounted_name
                                .clone()
                                .unwrap_or_else(|| state.adapter_name.clone())
                        }))
                    },
                    12.0,
                    palette::ok(),
                )),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .p_0p5()
                        .rounded(px(8.0))
                        .border_1()
                        .border_color(palette::border())
                        .bg(palette::card())
                        .child(weight_button("Fine-Tuned Adapter", true))
                        .child(weight_button("Base Model", false)),
                )
                .child(when(
                    move || wizard::wizard().with(|state| !state.chat_history.is_empty()),
                    || {
                        button()
                            .on_press(wizard::clear_chat)
                            .accessibility_label("Clear")
                            .child(text("Clear").text_size(px(11.0)).text_color(faint()))
                    },
                )),
        )
}

/// Which weights answer the chat: the adapter in the success's green when
/// it is chosen, the base model in the page's ink when it is.
fn weight_button(label: &'static str, adapter: bool) -> impl IntoElement {
    let chosen = move || wizard::wizard().with(|state| state.chat_use_adapter) == adapter;
    button()
        .on_press(move || wizard::set_chat_use_adapter(adapter))
        .accessibility_label(label)
        .px_2()
        .py_0p5()
        .rounded(px(6.0))
        .style_when(
            move || adapter && chosen(),
            |style| style.bg(palette::ok_fill()),
        )
        .style_when(
            move || !adapter && chosen(),
            |style| style.bg(palette::text()),
        )
        .child(
            text(label)
                .text_size(px(11.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || {
                    if !chosen() {
                        palette::text_muted()
                    } else if adapter {
                        palette::on_accent()
                    } else {
                        palette::on_ink()
                    }
                }),
        )
}

/// The turns said so far, in a list that scrolls past its height.
fn chat_history() -> impl IntoElement {
    scroll().max_h(px(240.0)).child(
        view()
            .flex_col()
            .gap_2()
            .p_2p5()
            .rounded(px(8.0))
            .border_1()
            .border_color(palette::border_soft())
            .bg(palette::card())
            .child(each(
                move || {
                    wizard::wizard().with(|state| {
                        state
                            .chat_history
                            .iter()
                            .cloned()
                            .enumerate()
                            .collect::<Vec<_>>()
                    })
                },
                |(index, _)| *index,
                |turn, _| turn_card(turn),
            )),
    )
}

/// One turn of the chat: who said it and how long it took, then what.
fn turn_card(turn: ReadSignal<(usize, ChatTurn)>) -> impl IntoElement {
    let (_, turn) = turn.get_untracked();
    let mine = turn.role == "user";
    let speaker = if mine {
        "You".to_owned()
    } else if turn.using_adapter == Some(true) {
        format!(
            "Fine-Tuned ({})",
            wizard::wizard().with(|state| {
                state
                    .mounted_name
                    .clone()
                    .unwrap_or_else(|| state.adapter_name.clone())
            })
        )
    } else {
        "Base Model".to_owned()
    };
    view()
        .flex_col()
        .gap_0p5()
        .rounded(px(8.0))
        .px_2p5()
        .py_1p5()
        .style_when(mine, |style| style.bg(palette::inner()))
        .style_when(!mine, |style| {
            style
                .border_1()
                .border_color(palette::emerald().opacity(0.2))
                .bg(palette::emerald().opacity(0.05))
        })
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    text(speaker.to_ascii_uppercase())
                        .text_size(px(10.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(faint()),
                )
                .children(
                    turn.latency_ms
                        .map(|millis| mono(format!("{millis} ms"), 10.0, faint())),
                ),
        )
        .child(
            text(shown(turn.content))
                .text_xs()
                .font_family(MONO)
                .text_color(palette::text()),
        )
}

/// Where a turn is typed: Return sends it.
fn chat_input() -> Input {
    typed_input()
        .multiline(false)
        .submit_behavior(SubmitBehavior::Submit)
        .on_submit(move |_: &str| wizard::send_chat())
        .value(move || wizard::wizard().with(|state| state.chat_input.clone()))
        .on_change(move |text: &str| {
            let value = text.to_owned();
            wizard::update(|state| state.chat_input = value);
        })
        .placeholder("Chat multi-turn with your mounted model (Enter to send)...")
        .label("Message")
        .h(px(32.0))
        .px_3()
        .text_xs()
        .rounded(px(12.0))
        .border_1()
        .border_color(palette::border())
        .bg(palette::card())
        .text_color(palette::text())
        .focus(|style| style.border_color(palette::ok_fill()))
        .w_full()
}

/// The run as the web Studio offers to repeat it: a `train.yaml` for a
/// sweep, or the CLI's command, each a copy away.
fn reproduce_bar() -> impl IntoElement {
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_2()
        .rounded(px(12.0))
        .border_1()
        .border_color(palette::border_soft())
        .bg(palette::inner())
        .px_3()
        .py_2()
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_1()
                .child(
                    text("Reproduce in Git or Scale Up:")
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                )
                .child(
                    text("Export this run as a version-controlled")
                        .text_xs()
                        .text_color(body()),
                )
                .child(code("train.yaml"))
                .child(text("(ready for").text_xs().text_color(body()))
                .child(code("tensa train sweep"))
                .child(
                    text(") or copy the CLI command.")
                        .text_xs()
                        .text_color(body()),
                ),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(copy_button(
                    Copied::Yaml,
                    "Copy train.yaml",
                    "Copied train.yaml",
                ))
                .child(copy_button(Copied::Cli, "Copy CLI Command", "Copied CLI")),
        )
}

/// A word of code in a sentence.
fn code(words: &'static str) -> impl IntoElement {
    text(words).text_xs().font_family(MONO).text_color(body())
}

/// One of the two copy buttons: its tick while what it copied is on the
/// clipboard.
fn copy_button(what: Copied, idle: &'static str, done: &'static str) -> impl IntoElement {
    let copied = Rc::new(move || wizard::wizard().with(|state| state.copied == Some(what)));
    let pressed = match what {
        Copied::Yaml => wizard::copy_yaml as fn(),
        Copied::Cli => wizard::copy_cli,
    };
    let glyph = Rc::clone(&copied);
    let tint = Rc::clone(&copied);
    let name = Rc::clone(&copied);
    button()
        .on_press(pressed)
        .accessibility_label(move || SharedString::from(if name() { done } else { idle }))
        .flex_row()
        .items_center()
        .gap_1p5()
        .rounded(px(8.0))
        .px_2p5()
        .py_1()
        .border_1()
        .border_color(palette::border())
        .bg(palette::card())
        .hover(|style| style.bg(AdaptiveColor::rgb(0x0000_0000, 0x00FF_FFFF).opacity(0.05)))
        .child(
            icon()
                .name(move || {
                    if glyph() {
                        IconName::Check
                    } else {
                        IconName::Copy
                    }
                })
                .size(14.0)
                .tint(move || {
                    Tint::from(if tint() {
                        palette::ok()
                    } else {
                        palette::text()
                    })
                }),
        )
        .child(
            text(move || SharedString::from(if copied() { done } else { idle }))
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || theme().foreground),
        )
}

/// The samples the job held out and never trained on: each as its prompt,
/// what was expected, and what each weight answered.
fn held_out_samples() -> impl IntoElement {
    view()
        .flex_col()
        .gap_2()
        .border_t_1()
        .border_color(palette::border_soft())
        .pt_3()
        .child(
            text("Automatic Held-Out Validation Samples (Never Seen During Training)")
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || theme().foreground),
        )
        .child(view().flex_row().flex_wrap().gap_3().child(each(
            move || comparisons().into_iter().enumerate().collect::<Vec<_>>(),
            |(index, _)| *index,
            |sample, _| held_out_sample(sample),
        )))
}

/// One held-out sample.
fn held_out_sample(sample: ReadSignal<(usize, BeforeAfterSample)>) -> impl IntoElement {
    let (_, sample) = sample.get_untracked();
    view()
        .flex_1()
        .min_w(px(220.0))
        .flex_col()
        .gap_2()
        .rounded(px(12.0))
        .border_1()
        .border_color(palette::border_soft())
        .bg(palette::inner())
        .p_3()
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_1()
                .child(
                    text("Prompt:")
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || theme().foreground),
                )
                .child(mono(sample.prompt, 12.0, palette::text())),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_1()
                .child(
                    text("Expected:")
                        .text_size(px(11.0))
                        .text_color(palette::text_muted()),
                )
                .child(mono(sample.expected, 11.0, palette::text_muted())),
        )
        .child(output_box("Base Model (Before)", sample.base_output, false))
        .child(output_box("Fine-Tuned (After)", sample.tuned_output, true))
}

/// One weight's answer to a held-out prompt.
fn output_box(name: &'static str, output: String, tuned: bool) -> impl IntoElement {
    view()
        .flex_col()
        .gap_0p5()
        .rounded(px(8.0))
        .p_2()
        .border_1()
        .border_color(if tuned {
            palette::emerald().opacity(0.3)
        } else {
            palette::border_soft()
        })
        .bg(if tuned {
            palette::emerald().opacity(0.05)
        } else {
            palette::card()
        })
        .child(
            text(name.to_ascii_uppercase())
                .text_size(px(10.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if tuned { palette::ok() } else { faint() }),
        )
        .child(
            text(shown(output))
                .text_size(px(11.0))
                .font_family(MONO)
                .text_color(if tuned {
                    palette::text()
                } else {
                    palette::text_muted()
                })
                .mt_0p5(),
        )
}

// --- The wizard's own colors -------------------------------------------------

/// `#4A4945`, `#C5C3BB` at night: the job's figures and a chip's words.
fn body() -> AdaptiveColor {
    AdaptiveColor::rgb(0x004A_4945, 0x00C5_C3BB)
}

/// `#5C5B55`, `#B5B3AB` at night: a sample's line.
fn body_soft() -> AdaptiveColor {
    AdaptiveColor::rgb(0x005C_5B55, 0x00B5_B3AB)
}

/// `#7D7B74`: the small caps over an answer.
fn faint() -> AdaptiveColor {
    AdaptiveColor::rgb(0x007D_7B74, 0x007D_7B74)
}

/// `#B0AEA6`: the arrow between the guide's steps.
fn arrow_tone() -> AdaptiveColor {
    AdaptiveColor::rgb(0x00B0_AEA6, 0x00B0_AEA6)
}

/// `#8A8880`: a help mark, and a card's fine print.
fn help_tone() -> AdaptiveColor {
    AdaptiveColor::rgb(0x008A_8880, 0x008A_8880)
}

/// Tailwind's `emerald-600`, `emerald-400` at night: the success's green
/// where it is written.
fn green() -> AdaptiveColor {
    AdaptiveColor::rgb(0x0005_9669, 0x0034_D399)
}

/// Tailwind's `emerald-900`, `emerald-200` at night: a diagnosis that reads
/// well.
fn green_deep() -> AdaptiveColor {
    AdaptiveColor::rgb(0x0006_4E3B, 0x00A7_F3D0)
}

/// Tailwind's `amber-600`, `amber-400` at night: a warning's figures.
fn amber() -> AdaptiveColor {
    AdaptiveColor::rgb(0x00D9_7706, 0x00FB_BF24)
}

/// Tailwind's `amber-900`, `amber-200` at night: a diagnosis that asks for
/// care.
fn amber_deep() -> AdaptiveColor {
    AdaptiveColor::rgb(0x0078_350F, 0x00FD_E68A)
}

/// `#9A4B31`, `#F6B99E` at night: the phase the job is in.
fn phase_tone() -> AdaptiveColor {
    AdaptiveColor::rgb(0x009A_4B31, 0x00F6_B99E)
}

/// `#FFF9F6`, `#231B17` at night: a panel washed in the brand's color.
fn accent_paper() -> AdaptiveColor {
    AdaptiveColor::rgb(0x00FF_F9F6, 0x0023_1B17)
}

/// `#FFF8F5`, `#241B17` at night: the preset that is chosen.
fn chosen_paper() -> AdaptiveColor {
    AdaptiveColor::rgb(0x00FF_F8F5, 0x0024_1B17)
}
