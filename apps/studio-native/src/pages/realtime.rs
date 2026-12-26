//! The Realtime page: a full-duplex voice call with the Fish Realtime1-Mini
//! agent over the server's websocket, the models behind it, a one-shot test
//! of the thinker on a recorded clip, and the events as they happen.

use std::rc::Rc;

use nsh_base::button;
use nsh_core::prelude::*;

use crate::{
    api::dto::{ModelSnapshot, ModelState},
    store::realtime::{self, CallState},
    ui::{
        area::{AreaStyle, area},
        icons::{IconName, Tint, icon},
        palette,
        parts::MONO,
        web,
    },
};

/// Sky at five hundred (`border-sky-500/25`, `bg-sky-500/10`).
fn sky_500() -> AdaptiveColor {
    AdaptiveColor::rgb(0x000E_A5E9, 0x000E_A5E9)
}

/// The ink at a share of itself, as the page draws its faint cards and
/// pills with it: black by day, white at night (`border-black/10`,
/// `dark:border-white/10`).
fn ink(light: f32, dark: f32) -> AdaptiveColor {
    AdaptiveColor {
        light: Hsla::black().opacity(light),
        dark: Hsla::white().opacity(dark),
    }
}

/// The page's card: a hairline of the ink over a wash of it (`rounded-2xl
/// border border-black/10 bg-black/[0.02] dark:border-white/10
/// dark:bg-white/[0.03]`), its corners `corner` points — 12 for a model's
/// tile, 16 for a card.
fn faint_card(corner: f32) -> View {
    view()
        .rounded(px(corner))
        .border_1()
        .border_color(ink(0.1, 0.1))
        .bg(ink(0.02, 0.03))
}

/// The microphone's level, as the web's bar: 144 by 10, a tenth of the ink
/// for its track, emerald up to the last peak.
fn level_bar(level: impl Fn() -> f32 + 'static) -> impl IntoElement {
    const WIDTH: f32 = 144.0;
    view()
        .w(px(WIDTH))
        .h(px(10.0))
        .rounded(px(5.0))
        .overflow_hidden()
        .bg(ink(0.1, 0.1))
        .child(
            view()
                .h_full()
                .rounded(px(5.0))
                .bg(palette::emerald())
                .w(move || px(WIDTH * level().clamp(0.0, 1.0))),
        )
}

/// Red, as `text-red-700` / `text-red-300`.
fn red() -> AdaptiveColor {
    AdaptiveColor::rgb(0x00b9_1c1c, 0x00fc_a5a5)
}

/// The Hang Up button's red, as the web's `bg-red-600` / `hover:bg-red-700`.
fn hang_up_red() -> AdaptiveColor {
    AdaptiveColor::rgb(0x00dc_2626, 0x00dc_2626)
}

/// The Hang Up button pressed, as the web's `hover:bg-red-700`.
fn hang_up_red_pressed() -> AdaptiveColor {
    AdaptiveColor::rgb(0x00b9_1c1c, 0x00b9_1c1c)
}

/// The page.
pub fn realtime_page() -> impl IntoElement {
    realtime::load();
    view().flex_1().min_h_0().child(
        // The web's: `px-6 py-6` on the scroller, the column `mx-auto
        // max-w-5xl` inside it, as wide as the room leaves.
        scroll().flex_1().child(
            view()
                .w_full()
                .px_6()
                .py_6()
                .flex_col()
                .items_center()
                .child(
                    view()
                        .w_full()
                        .max_w(px(1024.0))
                        .flex_col()
                        .gap_6()
                        .child(header())
                        .child(model_cards())
                        .child(call_card())
                        .child(reasoning_card())
                        .child(timeline()),
                ),
        ),
    )
}

/// The title, the models it runs on, and where the call is: the web's head,
/// `items-center justify-between gap-4 border-b pb-4`.
fn header() -> impl IntoElement {
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_4()
        .pb_4()
        .border_b_1()
        .border_b_color(palette::border())
        .child(
            view()
                .flex_col()
                .items_start()
                // The web's: the title on a 28-point line beside the mark,
                // `mt-1` under the row its line on a 20-point one, from the
                // mark's own edge.
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_2p5()
                        .child(
                            icon()
                                .name(IconName::Radio)
                                .size(20.0)
                                .tint(move || Tint::from(palette::accent())),
                        )
                        .child(web::heading(
                            text("Realtime Voice (Full-Duplex)")
                                .text_size(px(20.0))
                                .line_height(px(28.0))
                                .letter_spacing(px(-0.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(palette::text()),
                        )),
                )
                .child(
                    text(
                        "Fish Realtime1-Mini ATD (320 ms) + Thinker (35B-A3B Speech-In) + VoxCPM2 \
                         Streaming TTS",
                    )
                    .mt_1()
                    .text_sm()
                    .line_height(px(20.0))
                    .text_color(move || palette::text().opacity(0.65)),
                ),
        )
        // The web's pill says where the call is in the ink at three fifths,
        // whatever state it names.
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .px_3()
                .py_1()
                .rounded(px(999.0))
                .border_1()
                .border_color(ink(0.1, 0.1))
                .bg(ink(0.05, 0.1))
                .child(
                    icon()
                        .name(IconName::Activity)
                        .size(14.0)
                        .tint(move || Tint::from(ink(0.6, 0.6))),
                )
                .child(
                    text(move || call_state().label())
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || ink(0.6, 0.6)),
                ),
        )
}

/// Where the call is, read fresh.
fn call_state() -> CallState {
    realtime::realtime().with(|state| state.call)
}

/// The three models a call needs, as the runtime last described them. They
/// sit side by side and stack on a narrow window (the web's
/// `grid-cols-1 sm:grid-cols-3`).
fn model_cards() -> impl IntoElement {
    view().flex_row().flex_wrap().gap_3().children(
        [
            ("Turn Detection (ATD)", "fish-atd", "fish-atd"),
            ("Speech Brain (Thinker)", "fish-thinker", "fish-thinker"),
            ("Streaming Voice (Talker)", "voxcpm", "voxcpm2"),
        ]
        .into_iter()
        .map(|(label, family, fallback)| model_card(label, family, fallback)),
    )
}

/// One model: its name (the web's stand-in while none is listed) and whether
/// it is ready.
fn model_card(
    label: &'static str,
    family: &'static str,
    fallback: &'static str,
) -> impl IntoElement {
    let model = move || realtime::model_of(family);
    faint_card(12.0)
        .flex_col()
        .gap_1()
        .items_start()
        .flex_1()
        .min_w(px(220.0))
        .p_3p5()
        .child(
            text(label)
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || palette::text().opacity(0.6)),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_2()
                .w_full()
                .child(
                    text(move || {
                        model().map_or_else(|| fallback.to_owned(), |model| model.descriptor.id)
                    })
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .number_of_lines(1)
                    .text_color(palette::text()),
                )
                .child(state_pill(model)),
        )
}

/// The model's state as a pill: green when ready, red when not configured.
fn state_pill(model: impl Fn() -> Option<ModelSnapshot> + 'static) -> impl IntoElement {
    let model = Rc::new(model);
    let text_model = model.clone();
    let bg_model = model.clone();
    let tint_model = model;
    view()
        .px_2()
        .py_0p5()
        .rounded(px(999.0))
        // Ready in the success's green at a seventh; a state of its own in
        // the ink; none in the danger's red (`bg-black/8`, `bg-red-500/15`).
        .bg(move || match bg_model().map(|model| model.state) {
            Some(ModelState::Ready) => palette::emerald().opacity(0.15),
            Some(_) => ink(0.08, 0.1),
            None => palette::danger_deep().opacity(0.15),
        })
        .child(
            text(move || match text_model() {
                Some(model) => model.state.label().to_owned(),
                None => "not configured".to_owned(),
            })
            .text_size(px(11.0))
            .font_weight(FontWeight::MEDIUM)
            .text_color(move || match tint_model().map(|model| model.state) {
                Some(ModelState::Ready) => palette::emerald(),
                Some(_) => ink(0.7, 0.7),
                None => red(),
            }),
        )
}

/// The call itself: start it or hang up, cut the reply, how loud the
/// microphone is, what the assistant is told, and what it is saying.
fn call_card() -> impl IntoElement {
    faint_card(16.0)
        .flex_col()
        .items_start()
        .p_5()
        .child(
            view()
                .w_full()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_4()
                .child(when(
                    move || {
                        realtime::realtime().with(|state| state.call) == CallState::Disconnected
                    },
                    || {
                        call_button(
                            "Start Full-Duplex Call",
                            IconName::Phone,
                            palette::accent(),
                            palette::accent_deep(),
                            realtime::start_call,
                        )
                    },
                ))
                .child(when(
                    move || {
                        realtime::realtime().with(|state| state.call) != CallState::Disconnected
                    },
                    call_in_progress,
                ))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_2p5()
                        .child(
                            icon()
                                .name(IconName::Mic)
                                .size(16.0)
                                .tint(move || Tint::from(palette::text().opacity(0.6))),
                        )
                        .child(level_bar(move || {
                            realtime::realtime().with(|state| state.mic_level)
                        })),
                ),
        )
        // The web's: `mt-4`, the name above, the field `mt-1.5` under it on
        // a line of the card's text, which leaves 6 under it.
        .child(
            view()
                .w_full()
                .flex_col()
                .gap_1p5()
                .mt_4()
                .child(web::form_label("System Instructions", || {
                    palette::text().opacity(0.65)
                }))
                .child(
                    area(
                        realtime::realtime,
                        "System Instructions",
                        AreaStyle::INSTRUCTIONS,
                        2,
                        |state| state.instructions.clone(),
                        |state, value| state.instructions = value,
                    )
                    .mb(px(6.0)),
                ),
        )
        .child(when(
            move || !realtime::realtime().with(|state| state.live_transcript.is_empty()),
            || {
                // The web's: amber at five hundred by a quarter for its
                // line and a tenth for its wash, `mt-4`.
                view()
                    .flex_row()
                    .items_start()
                    .gap_2p5()
                    .w_full()
                    .mt_4()
                    .p_3()
                    .rounded(px(12.0))
                    .border_1()
                    .border_color(move || palette::warn_wash().opacity(0.25))
                    .bg(move || palette::warn_wash().opacity(0.1))
                    .child(
                        icon()
                            .name(IconName::Volume)
                            .size(16.0)
                            // `text-amber-600`, `amber-400` at night.
                            .tint(move || Tint::from(AdaptiveColor::rgb(0x00D9_7706, 0x00FB_BF24))),
                    )
                    .child(
                        text(move || {
                            realtime::realtime().with(|state| state.live_transcript.clone())
                        })
                        .text_sm()
                        .text_color(palette::text),
                    )
            },
        ))
}

/// What a call in progress offers: hang up (red, as the web's) or cut the
/// reply short.
fn call_in_progress() -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(call_button(
            "Hang Up",
            IconName::PhoneOff,
            hang_up_red(),
            hang_up_red_pressed(),
            realtime::stop_call,
        ))
        .child(web::shaped_button(
            web::Shape::Big,
            web::Look::Plain,
            "Interrupt",
            Some(IconName::Square),
            || false,
            realtime::interrupt,
        ))
}

/// The call button: a full fill (the brand's, or red to hang up), 40 tall
/// with its glyph.
fn call_button(
    label: &'static str,
    glyph: IconName,
    fill: AdaptiveColor,
    pressed: AdaptiveColor,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .on_press(on_press)
        .accessibility_label(label)
        .flex_row()
        .items_center()
        .gap_2()
        .h(px(40.0))
        .px_4()
        .rounded(px(12.0))
        .bg(move || fill)
        .active(move |style| style.bg(pressed))
        .child(
            icon()
                .name(glyph)
                .size(16.0)
                .tint(move || Tint::from(palette::on_accent())),
        )
        .child(
            text(label)
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .text_color(palette::on_accent()),
        )
}

/// The web's picker over its hidden file input: `inline-flex items-center
/// gap-2 rounded-xl border border-black/15 px-3.5 py-2 text-xs
/// font-medium`, 34 tall.
fn upload_button(
    label: &'static str,
    busy: impl Fn() -> bool + 'static,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .on_press(on_press)
        // The web's file input behind its label: inert while the thinker
        // runs, and looking the same as ever.
        .disabled(busy)
        .accessibility_label(label)
        .flex_row()
        .items_center()
        .gap_2()
        .h(px(34.0))
        .px_3p5()
        .rounded(px(12.0))
        .border_1()
        .border_color(ink(0.15, 0.15))
        .hover(|style| style.bg(ink(0.05, 0.1)))
        .child(
            icon()
                .name(IconName::Upload)
                .size(14.0)
                .tint(move || Tint::from(palette::text())),
        )
        .child(
            text(label)
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(palette::text()),
        )
}

/// The one-shot test: a WAV goes to the thinker, which answers with its
/// thinking and any tool calls.
fn reasoning_card() -> impl IntoElement {
    faint_card(16.0)
        .flex_col()
        .gap_3()
        .p_5()
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_3()
                .child(
                    view()
                        .flex_col()
                        .gap_0p5()
                        .items_start()
                        .child(
                            text("Direct Speech-In Reasoning Test (WAV → Thinker)")
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(palette::text),
                        )
                        .child(
                            text(
                                "Upload a WAV clip to test direct audio understanding, <think> \
                                 trace, and tool calls without ASR.",
                            )
                            .text_xs()
                            .text_color(move || palette::text().opacity(0.6)),
                        ),
                )
                // As the web's picker: a bordered button with the upload
                // mark, saying the thinker runs while it does (and inert).
                .child(when(
                    move || !realtime::realtime().with(|state| state.chat_busy),
                    || upload_button("Upload WAV", || false, realtime::pick_wav),
                ))
                .child(when(
                    move || realtime::realtime().with(|state| state.chat_busy),
                    || upload_button("Running Thinker...", || true, || {}),
                )),
        )
        // As the web's: the field's words are its placeholder alone, and
        // the WAV picked runs the thinker at once (no file shown, no second
        // button). Its box is `px-3 py-2 text-xs rounded-xl` on the card's
        // white at four fifths.
        .child(
            web::small_field(
                realtime::realtime,
                "Optional trailing instruction (e.g. Answer in one sentence)",
                false,
                |state| state.chat_prompt.clone(),
                |state, value| state.chat_prompt = value,
            )
            .h(px(34.0))
            .px_3()
            .rounded(px(12.0))
            .border_color(ink(0.1, 0.1))
            .bg(palette::veiled()),
        )
        .child(when(
            move || realtime::realtime().with(|state| state.chat_error.is_some()),
            || {
                // The web's: red at five hundred by a third for its line
                // and a tenth for its wash, its words in the danger's.
                view()
                    .p_3()
                    .rounded(px(12.0))
                    .border_1()
                    .border_color(move || palette::danger_deep().opacity(0.3))
                    .bg(move || palette::danger_deep().opacity(0.1))
                    .child(
                        text(move || {
                            realtime::realtime()
                                .with(|state| state.chat_error.clone().unwrap_or_default())
                        })
                        .text_xs()
                        .text_color(red),
                    )
            },
        ))
        .child(when(
            move || realtime::realtime().with(|state| state.chat_result.is_some()),
            chat_result,
        ))
}

/// The thinker's answer: its thinking, its words, and the tools it called.
fn chat_result() -> impl IntoElement {
    let result =
        move || realtime::realtime().with(|state| state.chat_result.clone().unwrap_or_default());
    view()
        .flex_col()
        .gap_2()
        .items_start()
        .child(when(
            move || !result().reasoning_content.is_empty(),
            move || thinking_box(result),
        ))
        .child(answer_box(result))
        .child(when(
            move || !result().tool_calls.is_empty(),
            move || tool_calls_box(result),
        ))
}

/// The thinking before the answer.
fn thinking_box(
    result: impl Fn() -> crate::api::realtime::AudioChatResult + 'static,
) -> impl IntoElement {
    // The web's: the ink's hairline over a wash of it, the whole at four
    // fifths, its name at seven tenths.
    faint_card(12.0)
        .flex_col()
        .gap_1()
        .items_start()
        .p_3()
        .border_color(ink(0.1, 0.1))
        .bg(ink(0.03, 0.04))
        .opacity(0.8)
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_1p5()
                .opacity(0.875)
                .child(
                    icon()
                        .name(IconName::Sparkles)
                        .size(14.0)
                        .tint(move || Tint::from(palette::text())),
                )
                .child(
                    text("Thinking")
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette::text()),
                ),
        )
        .child(
            text(move || result().reasoning_content)
                .text_xs()
                .text_color(palette::text()),
        )
}

/// The answer, and the model and token count behind it.
fn answer_box(
    result: impl Fn() -> crate::api::realtime::AudioChatResult + 'static,
) -> impl IntoElement {
    let result = Rc::new(result);
    let words = result.clone();
    let meta = result;
    // The web's: emerald at five hundred by a quarter for its line and a
    // tenth for its wash.
    view()
        .flex_col()
        .gap_1()
        .items_start()
        .p_3()
        .rounded(px(12.0))
        .border_1()
        .border_color(move || palette::emerald().opacity(0.25))
        .bg(move || palette::emerald().opacity(0.1))
        .child(
            text(move || words().content)
                .text_sm()
                .text_color(palette::text()),
        )
        .child(
            text(move || {
                let result = meta();
                format!("{} · {} tokens", result.model, result.generated_tokens)
            })
            .text_size(px(11.0))
            .text_color(move || palette::text().opacity(0.6)),
        )
}

/// The tool calls, as JSON.
fn tool_calls_box(
    result: impl Fn() -> crate::api::realtime::AudioChatResult + 'static,
) -> impl IntoElement {
    view()
        .flex_col()
        .gap_1()
        .items_start()
        .p_3()
        .rounded(px(12.0))
        .border_1()
        .border_color(move || sky_500().opacity(0.25))
        .bg(move || sky_500().opacity(0.1))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_1p5()
                .child(
                    icon()
                        .name(IconName::Sliders)
                        .size(14.0)
                        .tint(move || Tint::from(palette::text())),
                )
                .child(
                    text("Tool Calls")
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette::text()),
                ),
        )
        .child(
            text(move || serde_json::to_string_pretty(&result().tool_calls).unwrap_or_default())
                .text_xs()
                .font_family(MONO)
                .text_color(palette::text()),
        )
}

/// The events as they happen, newest first.
fn timeline() -> impl IntoElement {
    // The web's: the title, its line `mt-2` under it, and the rows `mt-3`
    // under that, 8 apart.
    faint_card(16.0)
        .flex_col()
        .gap_2()
        .p_5()
        .child(
            text("Duplex Event Timeline")
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette::text()),
        )
        .child(when(
            move || realtime::realtime().with(|state| state.timeline.is_empty()),
            || {
                text(
                    "Start a call to see live ATD turn events, eager drafts, barge-ins, and heard \
                     transcripts.",
                )
                .text_xs()
                .text_color(move || palette::text().opacity(0.55))
            },
        ))
        .child(view().flex_col().gap_2().mt_1().child(each(
            || {
                realtime::realtime().with(|state| {
                    state
                        .timeline
                        .iter()
                        .map(|item| item.id)
                        .collect::<Vec<_>>()
                })
            },
            Clone::clone,
            |id, _| timeline_row(id),
        )))
}

/// One event: its label, its detail, and when.
fn timeline_row(id: ReadSignal<u64>) -> impl IntoElement {
    let item = move || {
        realtime::realtime().with(|state| {
            state
                .timeline
                .iter()
                .find(|item| item.id == id.get())
                .cloned()
        })
    };
    // The web's row: `rounded-lg border border-black/5 bg-white/60`, the
    // label in the page's words, what happened at three quarters, the time
    // at a little under half.
    view()
        .flex_row()
        .items_start()
        .justify_between()
        .gap_3()
        .px_3()
        .py_2()
        .rounded(px(8.0))
        .border_1()
        .border_color(ink(0.05, 0.05))
        .bg(AdaptiveColor {
            light: Hsla::white().opacity(0.6),
            dark: Hsla::black().opacity(0.2),
        })
        .child(
            view()
                .flex_row()
                .items_baseline()
                .gap_2()
                .flex_1()
                .min_w_0()
                .child(
                    text(move || item().map_or_default(|item| item.label))
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .flex_shrink_0()
                        .text_color(palette::text()),
                )
                // What happened, wrapped in the room the label and the time
                // leave, as the web's does: a failure's reason is long.
                .child(
                    view().flex_1().min_w_0().child(
                        text(move || item().map_or_default(|item| item.detail))
                            .text_xs()
                            .text_color(move || palette::text().opacity(0.75)),
                    ),
                ),
        )
        .child(
            text(move || item().map_or_default(|item| item.at.clone()))
                .text_size(px(11.0))
                .font_family(MONO)
                .flex_shrink_0()
                .text_color(move || palette::text().opacity(0.45)),
        )
}
