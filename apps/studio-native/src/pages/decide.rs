//! The Decide page: Strands Decider v2, as the web Studio's page — the shared
//! state and the questions on the left, the decider's answer on the right.

use nsh_base::button;
use nsh_core::prelude::*;

use crate::{
    api::{
        decide::{DecisionAnswer, QuestionKind},
        dto::ModelState,
    },
    store::{decide, decide::DraftQuestion},
    ui::{
        area::{AreaStyle, area},
        icons::{IconName, Tint, icon},
        palette,
        parts::{MONO, image_menu},
        web::{self, text_mono},
    },
};

/// The page.
pub fn decide_page() -> impl IntoElement {
    // The web's: the head a bar of its own over the scroller (`px-6 py-4
    // border-b`), the questions in the scroller (`gap-5 p-6`).
    view()
        .flex_1()
        .min_h_0()
        .flex_col()
        .child(
            view()
                .px_6()
                .py_4()
                .border_b_1()
                .border_b_color(palette::border())
                .child(decide_head()),
        )
        .child(
            scroll().flex_1().child(
                view().flex_col().p_6().child(
                    view()
                        .flex_row()
                        .items_start()
                        .gap_5()
                        // The web's `grid-cols-12`: seven parts and five of what
                        // is left after the gap.
                        .child(
                            view()
                                .flex_1()
                                .flex_grow(7.0)
                                .min_w_0()
                                .flex_col()
                                .gap_4()
                                .child(state_card())
                                .child(questions_card()),
                        )
                        .child(
                            view()
                                .flex_1()
                                .flex_grow(5.0)
                                .min_w_0()
                                .flex_col()
                                .gap_4()
                                .child(answer_card()),
                        ),
                ),
            ),
        )
}

/// The page's head: the decider's name and what it does beside its mark,
/// the decider chosen, and the run.
fn decide_head() -> impl IntoElement {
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
                .gap_2p5()
                .child(web::head_icon(IconName::Scale, 36.0, 20.0, 0.12))
                .child(
                    view()
                        .flex_col()
                        .items_start()
                        // The web's: `text-base` on a 24-point line, and its
                        // line under it on a 16-point one.
                        .child(web::heading(
                            text("Strands Decider v2")
                                .text_size(px(16.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(palette::text()),
                        ))
                        .child(
                            text(
                                "Single-pass Gemma 4 System-1 routing, guardrails & calibrated \
                                 scoring (shared prefix KV)",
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
                .child(when(move || !decide::deciders().is_empty(), decide_choice))
                // The web's: `gap-1.5 rounded-xl bg-[#D97757] px-4 py-2 text-xs
                // font-semibold`, its glyph 14.
                .child(web::shaped_button_as(
                    web::Shape::Standard,
                    web::Look::Fill,
                    move || {
                        SharedString::from(decide::decide().with(|state| {
                            if state.running {
                                "Evaluating…".to_owned()
                            } else {
                                let count = state.questions.len();
                                format!("Run {count} Question{}", if count == 1 { "" } else { "s" })
                            }
                        }))
                    },
                    "Run Questions",
                    || Some(IconName::Play),
                    || false,
                    || !decide::can_run(),
                    || {
                        let _ = decide::run();
                    },
                )),
        )
}

/// The deciders the server lists, as a choice naming each with its state
/// (`strands-decider-e2b (unloaded)`); made again as the list changes.
fn decide_choice() -> impl IntoElement {
    dynamic(move || {
        let items: Vec<(SharedString, SharedString)> = decide::deciders()
            .into_iter()
            .map(|(id, state)| {
                let title = SharedString::from(decider_title(&id, state));
                (SharedString::from(id), title)
            })
            .collect();
        // The web's: the browser's select on the card's white, as wide as
        // its widest option.
        web::choice_in(
            move || Some(SharedString::from(decide::active_model())),
            items,
            crate::api::decide::DEFAULT_MODEL,
            "Decider",
            |picked: &SharedString| decide::set_model(picked),
            web::Dress::new(web::Room::Regular, web::Fill::White).medium(),
        )
        .into_element()
    })
}

/// How a decider is named in the choice: its id and where it is, as the
/// web Studio writes it (`strands-decider-e2b (unloaded)`).
fn decider_title(id: &str, state: ModelState) -> String {
    format!("{id} ({})", state.label())
}

/// The share an option's probability takes, as a percentage cut at 100
/// (the web Studio's `Math.min(100, prob * 100)`).
fn percent_of(probability: f64) -> f64 {
    (probability * 100.0).min(100.0)
}

/// The shared state: its text and the images attached to it.
fn state_card() -> impl IntoElement {
    view()
        .flex_col()
        .gap_2()
        .items_start()
        .p_4()
        .rounded(px(16.0))
        .border_1()
        .border_color(palette::border())
        .bg(palette::card())
        .child(
            view()
                .w_full()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_2()
                // The web's legend: `text-xs font-semibold uppercase
                // tracking-wider`.
                .child(
                    text("SHARED STATE (TEXT, JSON & IMAGES)")
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .letter_spacing(px(0.6))
                        .text_color(palette::text_muted()),
                )
                .child(web::shaped_button(
                    web::Shape::CompactTall,
                    web::Look::Plain,
                    "Attach Image",
                    Some(IconName::ImagePlus),
                    || false,
                    decide::pick_images,
                )),
        )
        .child(when(
            move || !decide::decide().with(|state| state.images.is_empty()),
            image_chips,
        ))
        // A bare `<textarea>` stands on a line of the card's text in the
        // browser, which leaves 6 under it; the client's card does the same.
        .child(
            area(
                decide::decide,
                "Paste ticket, user message, agent trace, or JSON state…",
                AreaStyle::STATE,
                5,
                |state| state.state_text.clone(),
                |state, value| state.state_text = value,
            )
            .mb(px(6.0)),
        )
}

/// The attached images as the web's thumbnails, each with a way to drop it
/// at its corner.
fn image_chips() -> impl IntoElement {
    view().flex_row().flex_wrap().gap_2().child(each(
        move || {
            decide::decide().with(|state| {
                state
                    .images
                    .iter()
                    .map(|image| (image.id.clone(), image.name.clone(), image.data_url.clone()))
                    .collect::<Vec<_>>()
            })
        },
        |attached| attached.0.clone(),
        |attached, _| {
            let (id, name, data_url) = (
                attached.get_untracked().0,
                attached.get_untracked().1,
                attached.get_untracked().2,
            );
            view()
                .relative()
                .overflow_hidden()
                .rounded(px(12.0))
                .border_1()
                .border_color(palette::border())
                .child(
                    image(data_url)
                        .label(name.clone())
                        .w(px(80.0))
                        .h(px(64.0))
                        .object_fit(ResizeMode::Cover)
                        // The browser's menu on an image, as on a page's.
                        .on_context_menu(image_menu(
                            move || attached.get_untracked().2,
                            move || attached.get_untracked().1,
                        )),
                )
                .child(
                    button()
                        .on_press(move || decide::remove_image(&id))
                        .accessibility_label(move || SharedString::from(format!("Remove {name}")))
                        .absolute()
                        .top(px(4.0))
                        .right(px(4.0))
                        .size(px(16.0))
                        .items_center()
                        .justify_center()
                        .rounded(px(8.0))
                        .bg(AdaptiveColor::rgb(0x0000_0000, 0x0000_0000).opacity(0.7))
                        .child(
                            icon()
                                .name(IconName::XClose)
                                .size(12.0)
                                .tint(move || Tint::from(palette::on_accent())),
                        ),
                )
        },
    ))
}

/// The questions, each drafted, with a way to add a kind.
fn questions_card() -> impl IntoElement {
    view()
        .flex_col()
        .gap_3()
        .items_start()
        .p_4()
        .rounded(px(16.0))
        .border_1()
        .border_color(palette::border())
        .bg(palette::card())
        .child(
            view()
                .w_full()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                // The web's legend: `text-xs font-semibold uppercase
                // tracking-wider`.
                .child(
                    text(move || {
                        SharedString::from(format!(
                            "QUESTIONS ({})",
                            decide::decide().with(|state| state.questions.len())
                        ))
                    })
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .letter_spacing(px(0.6))
                    .text_color(palette::text_muted()),
                )
                .child(view().flex_row().items_center().gap_1p5().children(
                    QuestionKind::ALL.into_iter().map(|kind| {
                        web::shaped_button_as(
                            web::Shape::CompactTall,
                            web::Look::Plain,
                            // The web's: a plus and the kind's own word.
                            kind.word(),
                            add_label(kind),
                            move || Some(IconName::Plus),
                            || false,
                            || false,
                            move || decide::add_question(kind),
                        )
                    }),
                )),
        )
        .child(view().flex_col().gap_3().w_full().child(each(
            move || decide::decide().with(|state| state.questions.clone()),
            |question: &DraftQuestion| question.id.clone(),
            |question, _| question_card(question),
        )))
}

/// What assistive technology calls the web's adder of a kind of question.
fn add_label(kind: QuestionKind) -> &'static str {
    match kind {
        QuestionKind::Choice => "Add choice",
        QuestionKind::Noul => "Add noul",
        QuestionKind::Score => "Add score",
    }
}

/// One question: its name, kind and removal; what it asks; its options.
fn question_card(question: ReadSignal<DraftQuestion>) -> impl IntoElement {
    view()
        .w_full()
        .flex_col()
        .gap_2()
        .p_3()
        .rounded(px(12.0))
        .border_1()
        .border_color(palette::border())
        .bg(palette::inner())
        .child(question_head(question))
        .child(question_fields(question))
}

/// A question's head: its name, its kind and a way to drop it.
fn question_head(question: ReadSignal<DraftQuestion>) -> impl IntoElement {
    let id = move || question.with(|question| question.id.clone());
    let kind = move || question.with(|question| question.kind);
    view()
        .flex_row()
        .items_center()
        .gap_2()
        // The web's: `w-36 rounded-lg bg-white px-2 py-1 font-mono text-xs`.
        .child(view().w(px(144.0)).child(web::field_in(
            decide::decide,
            "name",
            web::Dress::new(web::Room::Short, web::Fill::White).mono(),
            move |state| {
                state
                    .questions
                    .iter()
                    .find(|q| q.id == id())
                    .map_or_else(String::new, |question| question.name.clone())
            },
            move |state, value| {
                let id = id();
                if let Some(question) = state.questions.iter_mut().find(|q| q.id == id) {
                    question.name = value;
                }
            },
        )))
        // The web's: the browser's select, `rounded-lg bg-white px-2 py-1
        // text-xs`.
        .child(web::choice_in(
            move || Some(SharedString::from(kind().word())),
            vec![
                (SharedString::from("choice"), SharedString::from("choice")),
                (
                    SharedString::from("noul"),
                    SharedString::from("noul (yes/no)"),
                ),
                (SharedString::from("score"), SharedString::from("score")),
            ],
            "choice",
            "Question kind",
            move |picked: &SharedString| {
                let kind = match picked.as_str() {
                    "noul" => QuestionKind::Noul,
                    "score" => QuestionKind::Score,
                    _ => QuestionKind::Choice,
                };
                decide::set_question_kind(&id(), kind);
            },
            web::Dress::new(web::Room::Short, web::Fill::White),
        ))
        .child(view().flex_1())
        // The web's: `rounded-lg p-1` around a 14-point glyph.
        .child(
            button()
                .on_press(move || decide::remove_question(&id()))
                .accessibility_label("Remove question")
                .p_1()
                .rounded(px(8.0))
                .child(
                    icon()
                        .name(IconName::Trash)
                        .size(14.0)
                        .tint(move || Tint::from(palette::text_muted())),
                ),
        )
}

/// What a question asks, and the options a choice or a score offers.
fn question_fields(question: ReadSignal<DraftQuestion>) -> impl IntoElement {
    let id = move || question.with(|question| question.id.clone());
    let kind = move || question.with(|question| question.kind);
    view()
        .flex_col()
        .gap_2()
        // The web's: `rounded-lg bg-white px-2.5 py-1.5 text-xs`.
        .child(web::field_in(
            decide::decide,
            "Question instructions…",
            web::Dress::new(web::Room::Regular, web::Fill::White),
            move |state| {
                state
                    .questions
                    .iter()
                    .find(|q| q.id == id())
                    .map_or_else(String::new, |question| question.instructions.clone())
            },
            move |state, value| {
                let id = id();
                if let Some(question) = state.questions.iter_mut().find(|q| q.id == id) {
                    question.instructions = value;
                }
            },
        ))
        .child(when(
            move || kind() != QuestionKind::Noul,
            move || {
                area(
                    decide::decide,
                    kind().placeholder(),
                    AreaStyle::OPTIONS,
                    3,
                    move |state| {
                        state
                            .questions
                            .iter()
                            .find(|q| q.id == id())
                            .map_or_else(String::new, |question| question.options.clone())
                    },
                    move |state, value| {
                        let id = id();
                        if let Some(question) = state.questions.iter_mut().find(|q| q.id == id) {
                            question.options = value;
                        }
                    },
                )
                // The browser's 6 under a bare textarea, as above.
                .mb(px(6.0))
            },
        ))
}

/// The decider's answer, or why it failed, or what to do.
fn answer_card() -> impl IntoElement {
    view()
        .flex_col()
        .gap_4()
        .child(when(
            move || decide::decide().with(|state| state.error.is_some()),
            move || {
                view()
                    .p_4()
                    .rounded(px(16.0))
                    .border_1()
                    .border_color(palette::danger().opacity(0.4))
                    .bg(palette::danger().opacity(0.1))
                    .child(
                        text(move || {
                            decide::decide().with(|state| state.error.clone().unwrap_or_default())
                        })
                        .text_xs()
                        .text_color(palette::danger()),
                    )
            },
        ))
        // Made again only as the answer changes, not as the page's state
        // moves (a question typed).
        .child({
            let answer = computed(move || decide::decide().with(|state| state.result.clone()));
            dynamic(move || match answer.get() {
                Some(result) => result_card(result).into_element(),
                None => empty_answer().into_element(),
            })
        })
}

/// The answer: the decider, what it cost, and each question's answer with
/// every option's share.
fn result_card(result: crate::api::decide::DecideResponse) -> impl IntoElement {
    let model = result.model.clone();
    let latency = result.usage.latency_ms;
    let tokens = (result.usage.state_tokens, result.usage.question_tokens);
    // The web's "KV hit" pill: the state's prefix came from the server's cache.
    let cache_hit = result.usage.state_cache_hit;
    view()
        .flex_col()
        .gap_4()
        .p_4()
        .rounded(px(16.0))
        .border_1()
        .border_color(palette::border())
        .bg(palette::card())
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .pb_3()
                .border_b_1()
                .border_b_color(palette::border())
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            icon()
                                .name(IconName::Gauge)
                                .size(14.0)
                                .tint(move || Tint::from(palette::text())),
                        )
                        .child(
                            text(model)
                                .text_xs()
                                .font_family(MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(palette::text()),
                        ),
                )
                .child(text_mono(
                    move || {
                        SharedString::from(format!(
                            "{latency:.1} ms · {}+{} toks",
                            tokens.0, tokens.1
                        ))
                    },
                    11.0,
                    palette::text_muted,
                ))
                .child(when(
                    move || cache_hit,
                    || {
                        view()
                            .px_2()
                            .py_0p5()
                            .rounded(px(999.0))
                            .bg(palette::ok().opacity(0.12))
                            .label(
                                "Reused cached state prefix KV (skipped state prefill & Vision \
                                 Tower)",
                            )
                            .child(
                                text_mono(|| SharedString::from("KV hit"), 10.0, palette::ok)
                                    .font_weight(FontWeight::SEMIBOLD),
                            )
                    },
                )),
        )
        // As the web's: the answers in the server's order.
        .child(view().flex_col().gap_4().child(each(
            move || result.answers(),
            |answer: &(String, DecisionAnswer)| answer.0.clone(),
            |answer, _| answer_row(answer),
        )))
}

/// One question's answer: its name and the badge that sums it up, then the
/// shares.
fn answer_row(answer: ReadSignal<(String, DecisionAnswer)>) -> impl IntoElement {
    view()
        .flex_col()
        .gap_2()
        .child(answer_head(answer))
        .child(answer_bars(answer))
}

/// The answer's head: the question's name and the web's badge, the one line
/// it sums the answer up in (`P(true) = 87.3%`, `zeta · conf 91.0%`).
fn answer_head(answer: ReadSignal<(String, DecisionAnswer)>) -> impl IntoElement {
    let name = move || answer.with(|answer| answer.0.clone());
    let summary = move || answer.with(|answer| answer.1.summary());
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_2()
        .child(
            text(name)
                .text_xs()
                .font_family(MONO)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette::text()),
        )
        .child(
            view()
                .px_2()
                .py_0p5()
                .rounded(px(999.0))
                .bg(palette::accent().opacity(0.12))
                .child(
                    text_mono(summary, 10.0, palette::accent_deep)
                        .font_weight(FontWeight::SEMIBOLD),
                ),
        )
}

/// The shares: a yes/no's one bar, or every option's bar with its name.
fn answer_bars(answer: ReadSignal<(String, DecisionAnswer)>) -> impl IntoElement {
    let yes = move || {
        answer.with(|answer| match &answer.1 {
            DecisionAnswer::Noul { noul } => Some(*noul),
            _ => None,
        })
    };
    let rows = move || answer.with(|answer| answer.1.probabilities());
    view()
        .flex_col()
        .gap_2()
        .child(when(
            move || yes().is_some(),
            move || {
                view().child(web::fraction_bar(10.0, move || {
                    #[allow(clippy::cast_possible_truncation)] // a probability
                    {
                        yes().unwrap_or(0.0) as f32
                    }
                }))
            },
        ))
        .child(when(
            move || !rows().is_empty(),
            move || {
                view().flex_col().gap_1p5().child(each(
                    rows,
                    |row: &(String, f64, Option<String>)| row.0.clone(),
                    |row, _| probability_row(row),
                ))
            },
        ))
}

/// One option's share: its name, the percentage and a bar.
fn probability_row(row: ReadSignal<(String, f64, Option<String>)>) -> impl IntoElement {
    let label = move || {
        row.with(|(option, _, legend)| {
            legend
                .clone()
                .map_or_else(|| option.clone(), |legend| format!("[{option}] {legend}"))
        })
    };
    let percent = move || percent_of(row.with(|(_, probability, _)| *probability));
    view()
        .flex_col()
        .gap_0p5()
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    text(label)
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .number_of_lines(1)
                        .text_color(palette::text()),
                )
                .child(text_mono(
                    move || SharedString::from(format!("{:.1}%", percent())),
                    11.0,
                    palette::text_muted,
                )),
        )
        .child(web::fraction_bar(8.0, move || {
            #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)] // a percentage
            {
                percent() as f32 / 100.0
            }
        }))
}

/// Before the first run: what the button does.
fn empty_answer() -> impl IntoElement {
    view()
        .h(px(224.0))
        .flex_col()
        .items_center()
        .justify_center()
        .gap_1()
        .p_6()
        .rounded(px(16.0))
        .border_1()
        .border_dashed()
        .border_color(palette::border())
        .items_center()
        .text_center()
        // The web's empty state: the scales, faint, over its two lines.
        .child(
            icon()
                .name(IconName::Scale)
                .size(24.0)
                .mb_2()
                .tint(move || Tint::from(palette::text_subtle())),
        )
        .child(
            text("Click “Run Questions” to evaluate via POST /v1/decide")
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_center()
                .text_color(palette::text()),
        )
        .child(
            text("All questions share a single bidirectional state KV pass on Metal 4 NAX / CUDA.")
                .text_xs()
                .text_center()
                .text_color(palette::text_subtle()),
        )
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn test_should_name_a_decider_with_its_state() {
        assert_eq!(
            decider_title("strands-decider-e2b", ModelState::Unloaded),
            "strands-decider-e2b (unloaded)"
        );
        assert_eq!(
            decider_title("gemma-decide", ModelState::Ready),
            "gemma-decide (ready)"
        );
    }

    #[test]
    fn test_should_cut_an_options_share_at_one_hundred_percent() {
        assert!((percent_of(0.913) - 91.3).abs() < 1e-9);
        assert_eq!(percent_of(1.2), 100.0);
        assert_eq!(percent_of(0.0), 0.0);
    }
}
