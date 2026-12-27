//! The web Studio's `F5-TTS` workbench: the voice profiles, the form that
//! saves one and the text to say on the left; the clips it made on the
//! right, from a 1024 window on, and under the rest below it.

use std::rc::Rc;

use nsh_base::{button, text_view::Inline};
use nsh_core::prelude::*;

use crate::{
    api::{self, f5tts::F5Voice, speech::TtsEngine},
    audio::playback::Clip,
    pages::speech::{length_ms, output_controls},
    store::{
        f5tts::{self, F5State, IDLE_SUMMARY, SAMPLE_PROMPTS},
        speech,
    },
    ui::{
        area::{AreaStyle, area},
        controls::{self, CheckLabel},
        icons::{IconName, Tint, icon},
        palette,
        parts::{MONO, time_ago, waveform},
        playback::{audio_controls_known, fraction_of, seek_to},
        web::{self, Dress, Fill, Look, Room, Shape},
    },
};

/// The rail's width with the hairline it draws beside it: the web's
/// breakpoints follow the window, and the page's root is the window less
/// both.
const RAIL: f32 = 69.0;
/// The web's `sm`, `lg` and `xl`: windows 640, 1024 and 1280 wide.
const SM: f32 = 640.0 - RAIL;
const LG: f32 = 1024.0 - RAIL;
const XL: f32 = 1280.0 - RAIL;
/// The history column's width from a 1024 window (`lg:w-80`) and from a
/// 1280 one (`xl:w-96`).
const ASIDE_LG: f32 = 320.0;
const ASIDE_XL: f32 = 384.0;

/// The workbench.
pub fn workbench() -> impl IntoElement {
    let width = signal(0.0_f32);
    let lg = from(width, LG);
    let xl = from(width, XL);
    view()
        .flex_1()
        .min_h_0()
        .min_w_0()
        .on_layout(move |bounds: &Bounds<Points>| width.set(bounds.size.width.0))
        // The history stands beside the rest from a 1024 window on, and
        // under it below: made again as that changes, and only then.
        .child(dynamic(move || {
            let beside = lg.get();
            let aside_width = if xl.get() { ASIDE_XL } else { ASIDE_LG };
            let layout = if beside {
                view().flex_row()
            } else {
                view().flex_col()
            };
            layout
                .flex_1()
                .min_h_0()
                .min_w_0()
                .child(left(width))
                .child(aside(aside_width, beside))
                .into_element()
        }))
}

/// Whether the window is `at` points wide, as the page's root is laid out
/// under the rail.
fn from(width: Signal<f32>, at: f32) -> Memo<bool> {
    computed(move || width.get() >= at)
}

/// The left column: what scrolls, with the cards `space-y-5` apart.
fn left(width: Signal<f32>) -> impl IntoElement {
    scroll().flex_1().min_w_0().child(
        view()
            .flex_col()
            .gap(px(20.0))
            .p_5()
            .child(when(|| TtsEngine::F5Tts.listed_id().is_none(), banner))
            .child(when(
                || f5tts::f5().with(|state| state.error.is_some()),
                error_box,
            ))
            .child(voices_card(width))
            .child(text_card(width)),
    )
}

/// The web's notice when the server lists no `F5-TTS` model: amber words on
/// an amber wash, the models' names in code.
fn banner() -> impl IntoElement {
    view()
        .px_4()
        .py_3()
        .rounded(px(12.0))
        .border_1()
        .border_color(palette::warn_wash().opacity(0.3))
        .bg(palette::warn_wash().opacity(0.1))
        .child(
            web::sentence()
                .inlines(banner_words())
                .size(12.0)
                .tone(Tint::from(palette::warn_words())),
        )
}

/// The banner's words, the models' names in code.
fn banner_words() -> Vec<Inline> {
    [
        Inline::text("F5-TTS model is not detected on this daemon. Cache "),
        web::code("SWivid/F5-TTS"),
        Inline::text(" ("),
        web::code("model_1250000.safetensors"),
        Inline::text(" + "),
        web::code("vocab.txt"),
        Inline::text(") and "),
        web::code("charactr/vocos-mel-24khz"),
        Inline::text(", or pass "),
        web::code("--f5tts-model-dir"),
        Inline::text(" to "),
        web::code("tensa serve"),
        Inline::text("."),
    ]
    .into()
}

/// The web's error, within the workbench: red words on a red wash, with a
/// close beside them; what the page last failed at.
fn error_box() -> impl IntoElement {
    view()
        .flex_row()
        .items_start()
        .justify_between()
        .gap_3()
        .px_4()
        .py_3()
        .rounded(px(12.0))
        .border_1()
        .border_color(palette::danger().opacity(0.3))
        .bg(palette::danger().opacity(0.1))
        .child(
            text(move || {
                SharedString::from(
                    f5tts::f5().with(|state| state.error.clone().unwrap_or_default()),
                )
            })
            .text_xs()
            .line_height(px(16.0))
            .text_color(palette::danger_words())
            .flex_1()
            .min_w_0(),
        )
        .child(
            button()
                .on_press(f5tts::clear_error)
                .accessibility_label("Dismiss")
                .opacity(0.7)
                .child(
                    icon()
                        .name(IconName::XClose)
                        .size(14.0)
                        .tint(move || Tint::from(palette::danger_words())),
                ),
        )
}

/// The history at the right: its name and a refresh, then the clips.
fn aside(width: f32, beside: bool) -> impl IntoElement {
    let column = view().flex_col().flex_shrink_0().bg(palette::veil());
    let column = if beside {
        column
            .w(px(width))
            .border_l_1()
            .border_l_color(palette::border_page())
    } else {
        column
            .w_full()
            .border_t_1()
            .border_t_color(palette::border_page())
    };
    column
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .px_4()
                .py_3()
                .border_b_1()
                .border_b_color(palette::border_page())
                .child(
                    text(move || {
                        format!(
                            "F5-TTS History ({})",
                            f5tts::f5().with(|state| state.history.len())
                        )
                    })
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette::text()),
                )
                .child(glyph_square(
                    IconName::Refresh,
                    "Refresh the history",
                    palette::text_muted(),
                    f5tts::reload_history,
                    22.0,
                    14.0,
                )),
        )
        .child(
            scroll().flex_1().child(
                view()
                    .p_3()
                    .child(when(
                        || f5tts::f5().with(|state| state.history.is_empty()),
                        || {
                            text("No F5-TTS clips generated yet.")
                                .text_xs()
                                .line_height(px(16.0))
                                .text_center()
                                .py_8()
                                .w_full()
                                .text_color(palette::text_muted())
                        },
                    ))
                    .child(view().flex_col().gap_2().child(each(
                        || {
                            f5tts::f5().with(|state| {
                                state
                                    .history
                                    .iter()
                                    .map(|entry| entry.id.clone())
                                    .collect::<Vec<_>>()
                            })
                        },
                        Clone::clone,
                        |id, _| history_card(id),
                    ))),
            ),
        )
}

/// One clip of the history: what it says, the voice it was made in and how
/// long ago, and the way to hear it or drop it.
fn history_card(id: ReadSignal<String>) -> impl IntoElement {
    let entry = move || {
        f5tts::f5().with(|state| {
            state
                .history
                .iter()
                .find(|entry| entry.id == id.get())
                .cloned()
        })
    };
    view()
        .flex_col()
        .p_3()
        .rounded(px(12.0))
        .border_1()
        .border_color(palette::border_page())
        .bg(palette::card())
        .child(
            text(move || entry().map_or_default(|entry| entry.title))
                .text_xs()
                .line_height(px(16.0))
                .number_of_lines(2)
                .text_color(palette::text()),
        )
        .child(
            view()
                .mt_2()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    text(move || {
                        entry().map_or_default(|entry| {
                            format!(
                                "{} · {}",
                                f5tts::history_words(&entry),
                                time_ago(entry.created_at_unix_s)
                            )
                        })
                    })
                    .text_size(px(10.0))
                    .line_height(px(15.0))
                    .text_color(palette::text_muted())
                    .min_w_0(),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .child(glyph_square(
                            IconName::Play,
                            "Load into player",
                            palette::text_muted(),
                            move || {
                                if let Some(entry) = entry() {
                                    f5tts::load_into_player(&entry);
                                }
                            },
                            20.0,
                            12.0,
                        ))
                        .child(glyph_square(
                            IconName::Trash,
                            "Delete clip",
                            palette::danger_glyph(),
                            move || {
                                if let Some(entry) = entry() {
                                    f5tts::delete_clip(&entry);
                                }
                            },
                            20.0,
                            12.0,
                        )),
                ),
        )
}

/// A square of one glyph with no border, as the web's `rounded p-1` round
/// one: `edge` on a side, the glyph `glyph` points in `tint`.
fn glyph_square(
    name: IconName,
    label: &'static str,
    tint: AdaptiveColor,
    on_press: impl Fn() + 'static,
    edge: f32,
    glyph: f32,
) -> impl IntoElement {
    button()
        .on_press(on_press)
        .accessibility_label(label)
        .size(px(edge))
        .items_center()
        .justify_center()
        .rounded(px(4.0))
        .active(|style| style.bg(palette::track()))
        .child(icon().name(name).size(glyph).tint(move || Tint::from(tint)))
}

// --- The voices ------------------------------------------------------------------

/// Voice Profiles & `LoRA` Adapters: the card's head (its name, how many are
/// saved, the refresh and the form's toggle), the profiles as cards with
/// the one-shot reference's first, and under them the preview, the form and
/// the one-shot reference's box as the page asks for them.
fn voices_card(width: Signal<f32>) -> impl IntoElement {
    web::card()
        .flex_col()
        .gap(px(12.0))
        .child(voices_head())
        .child(voices_grid(width))
        .child(when(
            || f5tts::f5().with(|state| state.preview.is_some()),
            preview_row,
        ))
        .child(when(
            || f5tts::f5().with(|state| state.form_open),
            move || form(width),
        ))
        .child(when(
            || f5tts::f5().with(|state| state.voice.is_none()),
            one_shot_box,
        ))
}

/// The card's head: the chip glyph, its name and how many profiles are
/// saved; at the right the refresh, and the form's toggle in the brand's
/// fill (saying `Close Form` while it is open).
fn voices_head() -> impl IntoElement {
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
                        .name(IconName::Cpu)
                        .size(16.0)
                        .tint(move || Tint::from(palette::accent())),
                )
                .child(card_title("Voice Profiles & LoRA Adapters"))
                .child(pill(
                    move || {
                        format!(
                            "{} saved",
                            speech::voices().with(|voices| voices.f5tts_voices.len())
                        )
                    },
                    FontWeight::MEDIUM,
                )),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(web::shaped_button_sized(
                    Shape::CompactText,
                    Look::Quiet,
                    "Refresh",
                    Some(IconName::Refresh),
                    12.0,
                    || false,
                    speech::reload_voices,
                ))
                .child(web::shaped_button_as(
                    Shape::HeadAction,
                    Look::FillMedium,
                    move || {
                        SharedString::from(if f5tts::f5().with(|state| state.form_open) {
                            "Close Form"
                        } else {
                            "Add Voice / Import LoRA"
                        })
                    },
                    "Add Voice / Import LoRA",
                    || Some(IconName::Plus),
                    || false,
                    || false,
                    f5tts::toggle_form,
                )),
        )
}

/// The web's `text-sm font-semibold` card title: 14 points on 20.
fn card_title(name: &'static str) -> impl IntoElement {
    text(name)
        .text_size(px(14.0))
        .line_height(px(20.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(palette::text())
}

/// The web's count pill on a card: `rounded-full bg-[#F5F3EC] px-2 py-0.5
/// text-[11px]`, its words `weight`.
fn pill(words: impl Fn() -> String + 'static, weight: FontWeight) -> impl IntoElement {
    view()
        .rounded_full()
        .bg(palette::pill())
        .px_2()
        .py_0p5()
        .child(
            text(words)
                .text_size(px(11.0))
                .line_height(px(16.5))
                .font_weight(weight)
                .text_color(palette::text_muted()),
        )
}

/// An item of a grid: how many columns it spans, and what stands in it.
type Item = Rc<dyn Fn() -> AnyElement>;

/// The web's grid: `items` as many to a row as `columns` lets, `gap` apart
/// (an item too wide for what is left of a row starts the next); an item is
/// as wide as its columns and the gaps inside them, and the row's items
/// stand as tall as the tallest.
fn grid(
    items: Vec<(usize, Item)>,
    columns: impl Fn() -> usize + Copy + 'static,
    gap: f32,
) -> impl IntoElement {
    let items = Rc::new(items);
    let width = signal(0.0_f32);
    view()
        .w_full()
        .flex_col()
        .gap(px(gap))
        .on_layout(move |bounds: &Bounds<Points>| width.set(bounds.size.width.0))
        .child(dynamic(move || {
            let columns = columns().max(1);
            let mut rows: Vec<Vec<(usize, Item)>> = Vec::new();
            let mut row: Vec<(usize, Item)> = Vec::new();
            let mut used = 0;
            for (span, item) in items
                .iter()
                .map(|(span, item)| ((*span).min(columns), Rc::clone(item)))
            {
                if used + span > columns && !row.is_empty() {
                    rows.push(std::mem::take(&mut row));
                    used = 0;
                }
                used += span;
                row.push((span, item));
            }
            rows.push(row);
            view()
                .flex_col()
                .gap(px(gap))
                .children(rows.into_iter().map(|row| {
                    view()
                        .flex_row()
                        .items_stretch()
                        .gap(px(gap))
                        .children(row.into_iter().map(move |(span, item)| {
                            view()
                                .flex_col()
                                .min_w_0()
                                .w(move || px(column_share(width.get(), gap, columns, span)))
                                .child(item())
                        }))
                }))
                .into_element()
        }))
}

/// How wide an item spanning `span` of `columns` is across `width`, `gap`
/// between the columns: its share, and the gaps inside them.
#[allow(clippy::cast_precision_loss)] // a grid's column count is a small number
fn column_share(width: f32, gap: f32, columns: usize, span: usize) -> f32 {
    let columns = columns.max(1) as f32;
    let span = span.max(1) as f32;
    (width - gap * (columns - 1.0)).max(0.0) * span / columns + gap * (span - 1.0)
}

/// The profiles as cards, the one-shot reference's first: one across, two
/// from a 640 window and three from a 1280 one (`grid-cols-1 sm:grid-cols-2
/// xl:grid-cols-3`).
fn voices_grid(width: Signal<f32>) -> impl IntoElement {
    let xl = from(width, XL);
    let sm = from(width, SM);
    let columns = move || {
        if xl.get() {
            3
        } else if sm.get() {
            2
        } else {
            1
        }
    };
    dynamic(move || {
        let listed = speech::voices().with(|voices| voices.f5tts_voices.clone());
        let chosen = f5tts::f5().with(|state| state.voice.clone());
        let one_shot = chosen.is_none();
        let mut items: Vec<(usize, Item)> = vec![(1, Rc::new(move || one_shot_card(one_shot)))];
        items.extend(listed.into_iter().map(|voice| {
            let on = chosen.as_deref() == Some(voice.name.as_str());
            let card: Item = Rc::new(move || voice_card(&voice, on));
            (1, card)
        }));
        grid(items, columns, 8.0)
    })
}

/// The One-Shot Zero-Shot card: pressed, the one-shot reference speaks in
/// place of a profile; lit while it is the one chosen.
fn one_shot_card(on: bool) -> AnyElement {
    button()
        .on_press(|| f5tts::pick_voice(None))
        .accessibility_label("One-Shot Zero-Shot")
        .flex_col()
        .items_start()
        .min_w_0()
        // As a grid's item: as tall as the tallest of its row.
        .h_full()
        .rounded(px(12.0))
        .border_1()
        .border_color(move || {
            if on {
                palette::accent()
            } else {
                palette::border()
            }
        })
        .style_when(
            move || on,
            |style| style.bg(palette::accent().opacity(0.12)),
        )
        .hover(|style| style.border_color(palette::accent().opacity(0.5)))
        .p_3()
        .child(
            text("One-Shot Zero-Shot")
                .text_xs()
                .line_height(px(16.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette::text()),
        )
        .child(
            text("Upload a temporary reference WAV + transcript without saving")
                .mt_0p5()
                .text_size(px(11.0))
                .line_height(px(16.5))
                .text_color(palette::text_muted()),
        )
        .into_element()
}

/// A saved profile as the web's card: its name with its badges, what its
/// reference says, and under them how long the reference is, the way to
/// hear it and the way to drop it; lit while it is the one chosen.
fn voice_card(voice: &F5Voice, on: bool) -> AnyElement {
    view()
        .flex_col()
        .justify_between()
        .min_w_0()
        // As a grid's item: as tall as the tallest of its row.
        .h_full()
        .rounded(px(12.0))
        .border_1()
        .border_color(move || {
            if on {
                palette::accent()
            } else {
                palette::border()
            }
        })
        .hover(|style| style.border_color(palette::accent().opacity(0.5)))
        .style_when(
            move || on,
            |style| style.bg(palette::accent().opacity(0.12)),
        )
        .p_3()
        .child(voice_speaker(voice))
        .child(voice_footer(voice))
        .into_element()
}

/// What names the profile and what its reference says: pressed, the
/// profile is chosen, with its defaults.
fn voice_speaker(voice: &F5Voice) -> impl IntoElement {
    let name = Rc::new(voice.name.clone());
    button()
        .on_press(move || f5tts::pick_voice(Some(name.as_str())))
        .accessibility_label(format!("Voice {}", voice.name))
        .w_full()
        .flex_col()
        .items_start()
        .child(voice_name_row(voice))
        .child(
            text(voice.ref_text.clone())
                .mt_1()
                .text_size(px(11.0))
                .line_height(px(16.5))
                .number_of_lines(2)
                .text_color(palette::text_muted()),
        )
}

/// The name as far as it fits, and its badges at the right: a few-step
/// adapter's, its `LoRA` rank, or that it is zero-shot.
fn voice_name_row(voice: &F5Voice) -> impl IntoElement {
    // The badge's steps, caught before the view: the web shows it of a
    // few-step adapter alone.
    let few_step = voice.default_steps.filter(|_| voice.is_few_step());
    view()
        .w_full()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_2()
        .child(
            text(voice.name.clone())
                .text_xs()
                .line_height(px(16.0))
                .font_weight(FontWeight::SEMIBOLD)
                .number_of_lines(1)
                .text_color(palette::text())
                .flex_1()
                .min_w_0(),
        )
        .child(
            view()
                .flex_row()
                .flex_shrink_0()
                .items_center()
                .gap_1()
                .child(when(
                    move || few_step.is_some(),
                    move || few_step_badge(few_step.unwrap_or_default()),
                ))
                .child(if voice.has_lora {
                    lora_badge(voice.lora_rank)
                } else {
                    zero_shot_badge()
                }),
        )
}

/// A form field's label: 11 points, medium, muted.
fn form_label(name: &'static str) -> impl IntoElement {
    text(name)
        .text_size(px(11.0))
        .line_height(px(16.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(palette::text_muted())
}

/// `6-step` with a lightning bolt: a few-step adapter's badge, amber.
fn few_step_badge(steps: usize) -> View {
    badge(
        format!("{steps}-step"),
        palette::warn_wash().opacity(0.15),
        palette::warn(),
        Some((IconName::Zap, 10.0)),
        true,
    )
}

/// `LoRA r16`: the adapter's badge, emerald.
fn lora_badge(rank: usize) -> View {
    badge(
        format!("LoRA r{rank}"),
        palette::emerald().opacity(0.15),
        palette::ok(),
        None,
        true,
    )
}

/// `Zero-Shot`: no adapter's badge, on the pill's ground.
fn zero_shot_badge() -> View {
    badge(
        "Zero-Shot".to_owned(),
        palette::pill(),
        palette::text_muted(),
        None,
        false,
    )
}

/// How long the reference is and how large the adapter, with the way to
/// hear the reference and the way to drop the profile.
fn voice_footer(voice: &F5Voice) -> impl IntoElement {
    let name = Rc::new(voice.name.clone());
    let preview = Rc::clone(&name);
    let delete = Rc::clone(&name);
    let adapter = if voice.has_lora {
        format!(" · {}", api::dto::format_bytes(voice.lora_size_bytes))
    } else {
        String::new()
    };
    view()
        .mt_2()
        .flex_row()
        .items_center()
        .justify_between()
        .child(
            text(format!("{:.1}s ref{adapter}", voice.ref_duration_secs))
                .text_size(px(10.0))
                .line_height(px(15.0))
                .text_color(palette::text_muted()),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_1()
                .child(glyph_square(
                    IconName::Play,
                    "Preview reference audio",
                    palette::text_muted(),
                    move || f5tts::preview_voice(preview.as_str()),
                    20.0,
                    12.0,
                ))
                .child(glyph_square(
                    IconName::Trash,
                    "Delete voice profile",
                    palette::danger_glyph(),
                    move || f5tts::delete_voice(delete.as_str()),
                    20.0,
                    12.0,
                )),
        )
}

/// The web's badge of a profile: `rounded-md px-1.5 py-0.5 text-[10px]`, in
/// the monospace face at medium weight when it is a figure, with a glyph
/// before its words when it has one.
fn badge(
    words: String,
    fill: AdaptiveColor,
    tone: AdaptiveColor,
    glyph: Option<(IconName, f32)>,
    figure: bool,
) -> View {
    view()
        .flex_row()
        .items_center()
        .gap_0p5()
        .rounded(px(6.0))
        .bg(fill)
        .px_1p5()
        .py_0p5()
        .children(
            glyph.map(|(name, size)| icon().name(name).size(size).tint(move || Tint::from(tone))),
        )
        .child(
            text(words)
                .text_size(px(10.0))
                .line_height(px(15.0))
                .when(figure, |text| {
                    text.font_family(MONO).font_weight(FontWeight::MEDIUM)
                })
                .text_color(tone),
        )
}

/// Ref preview: the previewed profile's reference clip, playing as the
/// web's `<audio controls autoPlay>` does, with the way to close the row;
/// made again as the profile previewed changes.
fn preview_row() -> AnyElement {
    dynamic(|| {
        let Some(clip) = f5tts::preview_clip() else {
            return view().into_element();
        };
        view()
            .flex_row()
            .items_center()
            .gap_3()
            .px_3()
            .py_2()
            .rounded(px(12.0))
            .border_1()
            .border_color(palette::border())
            .bg(palette::inner())
            .child(
                text("Ref preview:")
                    .text_size(px(11.0))
                    .line_height(px(16.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(palette::text_muted()),
            )
            // The web's: `<audio controls autoPlay class="h-7 flex-1">`.
            .child(audio_controls_known(clip, || None, 28.0))
            .child(
                button()
                    .on_press(f5tts::close_preview)
                    .accessibility_label("Close the preview")
                    .child(
                        icon()
                            .name(IconName::XClose)
                            .size(14.0)
                            .tint(move || Tint::from(palette::text_muted())),
                    ),
            )
            .into_element()
    })
}

/// The one-shot reference's box, while no profile is chosen: the way to a
/// reference clip, what was taken, and what it says.
fn one_shot_box() -> impl IntoElement {
    view()
        .flex_col()
        .gap_2p5()
        .p_3()
        .rounded(px(12.0))
        .border_1()
        .border_dashed()
        .border_color(palette::border())
        .bg(palette::inner())
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(web::shaped_button(
                    Shape::InlineAction,
                    Look::Plain,
                    "Upload One-Shot Reference WAV",
                    Some(IconName::Upload),
                    || false,
                    f5tts::pick_reference,
                ))
                .child(when(
                    move || f5tts::f5().with(|state| state.reference.is_some()),
                    move || {
                        taken_tick(move || {
                            f5tts::f5().with(|state| {
                                state
                                    .reference
                                    .as_ref()
                                    .map_or_else(String::new, |taken| taken.label.clone())
                            })
                        })
                    },
                )),
        )
        .child(web::field_in(
            f5tts::f5,
            "Exact transcript of the uploaded reference WAV...",
            Dress::new(Room::RegularWide, Fill::White),
            |state| state.reference_text.clone(),
            |state, value| state.reference_text = value,
        ))
}

/// What the web says of a clip taken: a tick, and its label in emerald.
fn taken_tick(label: impl Fn() -> String + 'static) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_1()
        .child(
            icon()
                .name(IconName::Check)
                .size(12.0)
                .tint(move || Tint::from(palette::ok())),
        )
        .child(
            text(label)
                .text_size(px(11.0))
                .line_height(px(16.5))
                .text_color(palette::ok())
                .number_of_lines(1),
        )
}

/// The form that saves a profile: its name and what it is, its reference
/// clip (a file or the microphone) and what the clip says, an optional
/// `LoRA` adapter with its rank and alpha, and the way to save or cancel.
fn form(width: Signal<f32>) -> impl IntoElement {
    let sm = from(width, SM);
    view()
        .flex_col()
        .gap(px(12.0))
        .p_4()
        .rounded(px(12.0))
        .border_1()
        .border_color(palette::accent().opacity(0.3))
        .bg(palette::inner())
        .child(
            text("Save F5-TTS Voice Profile (Reference Audio + Optional LoRA .safetensors)")
                .text_xs()
                .line_height(px(16.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette::text()),
        )
        .child(form_names(sm))
        .child(form_reference_row())
        .child(form_transcript())
        .child(form_lora(sm))
        .child(form_actions())
}

/// The profile's name and what it is, two across from a 640 window
/// (`grid-cols-1 gap-3 sm:grid-cols-2`).
fn form_names(sm: Memo<bool>) -> impl IntoElement {
    let columns = move || usize::from(sm.get()) + 1;
    grid(
        vec![
            (
                1,
                Rc::new(|| {
                    field(
                        form_label_coded("Voice ID (", "[A-Za-z0-9_-]", ")"),
                        "e.g. speaker_main",
                        |state| state.new_name.clone(),
                        |state, value| state.new_name = value,
                    )
                }) as Item,
            ),
            (
                1,
                Rc::new(|| {
                    field(
                        form_label("Description (optional)"),
                        "e.g. Bilingual LoRA r16",
                        |state| state.new_description.clone(),
                        |state, value| state.new_description = value,
                    )
                }) as Item,
            ),
        ],
        columns,
        12.0,
    )
}

/// The reference clip: a file to upload, the microphone, and what was taken.
fn form_reference_row() -> impl IntoElement {
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(web::shaped_button(
            Shape::InlineAction,
            Look::Plain,
            "Upload Reference Audio",
            Some(IconName::Upload),
            || false,
            f5tts::pick_form_reference,
        ))
        .child(web::mic_recorder_snug(
            move || f5tts::f5().with(|state| state.mic),
            "Record Reference",
            "Stop Recording",
            f5tts::toggle_recording,
        ))
        .child(when(
            move || f5tts::f5().with(|state| state.new_reference.is_some()),
            move || {
                taken_tick(move || {
                    f5tts::f5().with(|state| {
                        state
                            .new_reference
                            .as_ref()
                            .map_or_else(String::new, |taken| taken.label.clone())
                    })
                })
            },
        ))
}

/// What the reference clip says, word for word. A bare `<textarea>` stands
/// on a line of the form's text in the browser, which leaves 6 under it.
fn form_transcript() -> impl IntoElement {
    view()
        .flex_col()
        .child(form_label(
            "Exact Reference Transcript (required by F5-TTS prompt conditioning)",
        ))
        .child(
            area(
                f5tts::f5,
                "Verbatim text spoken in the reference WAV...",
                AreaStyle::CARD_SNUG,
                2,
                |state| state.new_reference_text.clone(),
                |state, value| state.new_reference_text = value,
            )
            .mt_1()
            .mb(px(6.0)),
        )
}

/// The adapter: the way to attach one, and its rank and alpha; the first
/// takes two of four columns from a 640 window (`sm:grid-cols-4
/// items-end`), and the three stand with their fields' bottoms level.
fn form_lora(sm: Memo<bool>) -> impl IntoElement {
    grid(
        vec![
            (
                2,
                Rc::new(|| {
                    view()
                        .flex_col()
                        .justify_end()
                        .child(form_label_coded(
                            "Optional LoRA Adapter (",
                            ".safetensors",
                            ")",
                        ))
                        .child(
                            view()
                                .mt_1()
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .child(web::shaped_button(
                                    Shape::InlineAction,
                                    Look::Plain,
                                    "Attach LoRA",
                                    Some(IconName::Upload),
                                    || false,
                                    f5tts::pick_lora,
                                ))
                                .child(when(
                                    move || f5tts::f5().with(|state| state.new_lora.is_some()),
                                    move || {
                                        taken_tick(move || {
                                            f5tts::f5().with(|state| {
                                                state
                                                    .new_lora
                                                    .as_ref()
                                                    .map_or_else(String::new, |taken| {
                                                        taken.label.clone()
                                                    })
                                            })
                                        })
                                    },
                                )),
                        )
                        .into_element()
                }) as Item,
            ),
            (
                1,
                Rc::new(|| {
                    number_field(
                        "LoRA Rank",
                        |state| state.new_lora_rank.clone(),
                        |state, value| state.new_lora_rank = value,
                    )
                }) as Item,
            ),
            (
                1,
                Rc::new(|| {
                    number_field(
                        "LoRA Alpha",
                        |state| state.new_lora_alpha.clone(),
                        |state, value| state.new_lora_alpha = value,
                    )
                }) as Item,
            ),
        ],
        move || if sm.get() { 4 } else { 1 },
        12.0,
    )
}

/// Cancel, and Save Voice Profile (turning while it saves).
fn form_actions() -> impl IntoElement {
    view()
        .flex_row()
        .justify_end()
        .items_center()
        .gap_2()
        .child(web::shaped_button(
            Shape::InlineAction,
            Look::Quiet,
            "Cancel",
            None,
            || false,
            f5tts::toggle_form,
        ))
        .child(web::shaped_button_sized_as(
            Shape::FormAction,
            Look::FillMedium,
            "Save Voice Profile",
            "Save Voice Profile",
            move || {
                f5tts::f5()
                    .with(|state| state.saving)
                    .then_some(IconName::LoaderCircle)
            },
            14.0,
            move || f5tts::f5().with(|state| state.saving),
            move || f5tts::f5().with(|state| state.saving),
            || {
                let _ = f5tts::save_voice();
            },
        ))
}

/// A form field's label with a name in code: `Voice ID ([A-Za-z0-9_-])`.
fn form_label_coded(
    before: &'static str,
    name: &'static str,
    after: &'static str,
) -> impl IntoElement {
    web::sentence()
        .inlines(vec![
            Inline::text(before),
            web::code(name),
            Inline::text(after),
        ])
        .size(11.0)
        .tone(Tint::from(palette::text_muted()))
        .weight(Some(FontWeight::MEDIUM))
}

/// A form field of one line: its label, then the web's white field under it
/// (`mt-1 w-full rounded-lg border bg-white px-3 py-1.5 text-xs`).
fn field(
    label: impl IntoElement,
    placeholder: &'static str,
    get: impl Fn(&F5State) -> String + Copy + 'static,
    set: impl Fn(&mut F5State, String) + Copy + 'static,
) -> AnyElement {
    view()
        .flex_col()
        .child(label)
        .child(
            web::field_in(
                f5tts::f5,
                placeholder,
                Dress::new(Room::RegularWide, Fill::White),
                get,
                set,
            )
            .mt_1(),
        )
        .into_element()
}

/// A form field of a number: as [`field`], with the web's room of its number
/// inputs (`px-2.5 py-1.5`).
fn number_field(
    label: &'static str,
    get: impl Fn(&F5State) -> String + Copy + 'static,
    set: impl Fn(&mut F5State, String) + Copy + 'static,
) -> AnyElement {
    view()
        .flex_col()
        .child(form_label(label))
        .child(
            web::field_in(
                f5tts::f5,
                "",
                Dress::new(Room::Regular, Fill::White),
                get,
                set,
            )
            .mt_1(),
        )
        .into_element()
}

// --- The text --------------------------------------------------------------------

/// Text to Speech: the card's head (which profile is active, the sample
/// prompts), the text, the synthesis knobs and switches, what the last one
/// cost with the way to stop or start one, and the player under them once
/// there is a clip.
fn text_card(width: Signal<f32>) -> impl IntoElement {
    web::card()
        .flex_col()
        .gap(px(16.0))
        .child(text_head())
        // A bare `<textarea>` stands on a line of the card's text in the
        // browser, which leaves 6 under it.
        .child(
            area(
                speech::speech,
                "Enter Chinese, English, or mixed bilingual text...",
                AreaStyle::PROSE_PLAIN,
                4,
                |state| state.draft().text.clone(),
                |state, value| state.draft_mut().text = value,
            )
            .mb(px(6.0)),
        )
        .child(knobs(width))
        .child(switches())
        .child(footer())
        .child(when(
            || f5tts::f5().with(|state| state.latest.is_some()),
            player,
        ))
}

/// The card's head: the glyph and its name with the active profile's pill
/// at the left; the sample prompts at the right.
fn text_head() -> impl IntoElement {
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
                        .name(IconName::AudioLines)
                        .size(16.0)
                        .tint(move || Tint::from(palette::accent())),
                )
                .child(card_title("Text to Speech"))
                .child(when(|| active_profile().is_some(), active_pill)),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_1p5()
                .children(SAMPLE_PROMPTS.into_iter().map(|(label, sample)| {
                    web::shaped_button(
                        Shape::CompactTall,
                        Look::Quiet,
                        label,
                        None,
                        || false,
                        move || f5tts::fill_text(sample),
                    )
                })),
        )
}

/// The profile that speaks, when one does.
fn active_profile() -> Option<F5Voice> {
    let chosen = f5tts::f5().with(|state| state.voice.clone())?;
    speech::voices().with(|voices| {
        voices
            .f5tts_voices
            .iter()
            .find(|voice| voice.name == chosen)
            .cloned()
    })
}

/// The web's pill of the profile chosen, `Active: name (LoRA r16)`: the
/// name in strong; made again as the profile chosen changes.
fn active_pill() -> AnyElement {
    dynamic(|| {
        let Some(profile) = active_profile() else {
            return view().into_element();
        };
        let after = if profile.has_lora {
            format!(" (LoRA r{})", profile.lora_rank)
        } else {
            " (Zero-Shot)".to_owned()
        };
        view()
            .rounded(px(6.0))
            .bg(palette::pill())
            .px_2()
            .py_0p5()
            .child(
                web::sentence()
                    .inlines(vec![
                        Inline::text("Active: "),
                        web::strong(profile.name),
                        Inline::text(after),
                    ])
                    .size(11.0)
                    .tone(Tint::from(palette::text_muted())),
            )
            .into_element()
    })
}

/// The synthesis knobs, six across from a 1024 window, three from a 640 one
/// and two under (`grid-cols-2 gap-3 sm:grid-cols-3 lg:grid-cols-6`): the
/// steps, the guidance, the rate, the tail that skips the guidance, the
/// `TeaCache` threshold, and the sway beside the seed.
fn knobs(width: Signal<f32>) -> impl IntoElement {
    let lg = from(width, LG);
    let sm = from(width, SM);
    grid(
        vec![
            (
                1,
                Rc::new(|| {
                    knob_slider("Steps", 4.0, 32.0, 1.0, steps_shown, f5tts::set_steps)
                        .into_element()
                }) as Item,
            ),
            (
                1,
                Rc::new(|| {
                    knob_slider("CFG", 0.0, 4.0, 0.1, cfg_shown, f5tts::set_cfg).into_element()
                }) as Item,
            ),
            (
                1,
                Rc::new(|| {
                    knob_slider("Speed", 0.7, 1.4, 0.05, speed_shown, f5tts::set_speed)
                        .into_element()
                }) as Item,
            ),
            (
                1,
                Rc::new(|| {
                    knob_slider("Tail CFG-Skip", 0.0, 8.0, 1.0, tail_shown, set_tail).into_element()
                }) as Item,
            ),
            (
                1,
                Rc::new(|| {
                    knob_slider("TeaCache", 0.0, 0.25, 0.01, tea_shown, f5tts::set_tea_cache)
                        .into_element()
                }) as Item,
            ),
            (1, Rc::new(|| sway_and_seed().into_element()) as Item),
        ],
        move || {
            if lg.get() {
                6
            } else if sm.get() {
                3
            } else {
                2
            }
        },
        12.0,
    )
}

/// A knob as the web draws it: its name and value as one label (`Steps
/// (6)`), `shown` as it words the value, over a bare range from `min` to
/// `max` by `step`.
fn knob_slider(
    name: &'static str,
    min: f64,
    max: f64,
    step: f64,
    shown: fn(f64) -> String,
    set: fn(f64),
) -> impl IntoElement {
    view()
        .flex_col()
        .child(
            text(move || format!("{name} ({})", shown(knob_value(name))))
                .text_size(px(11.0))
                .line_height(px(16.5))
                .text_color(palette::text_muted()),
        )
        .child(view().mt_1().child(controls::track_slider(
            name,
            move || knob_value(name),
            min,
            max,
            step,
            set,
            || false,
        )))
}

/// The knobs' values, as the page keeps them.
fn knob_value(name: &str) -> f64 {
    let state = f5tts::f5().with(|state| {
        (
            state.steps,
            f64::from(state.cfg),
            state.cfg_skip_tail,
            f64::from(state.tea_cache),
        )
    });
    let speed = f64::from(speech::speech().with(|speech| speech.draft().speed));
    match name {
        "Steps" => count(state.0),
        "CFG" => state.1,
        "Speed" => speed,
        "Tail CFG-Skip" => count(state.2),
        _ => state.3,
    }
}

/// A knob's count as the slider takes it.
fn count(value: usize) -> f64 {
    f64::from(u32::try_from(value).unwrap_or(u32::MAX))
}

fn steps_shown(value: f64) -> String {
    format!("{value:.0}")
}

fn cfg_shown(value: f64) -> String {
    format!("{value:.1}")
}

fn speed_shown(value: f64) -> String {
    format!("{value:.2}x")
}

fn tail_shown(value: f64) -> String {
    format!("{value:.0}")
}

fn tea_shown(value: f64) -> String {
    if value > 0.0 {
        format!("{value:.2}")
    } else {
        "Off".to_owned()
    }
}

fn set_tail(value: f64) {
    f5tts::set_cfg_skip_tail(value);
}

/// Sway / Seed: the sway in a narrow number field beside the seed, both in
/// the monospace face on the page's cream.
fn sway_and_seed() -> impl IntoElement {
    view()
        .flex_col()
        .child(
            text("Sway / Seed")
                .text_size(px(11.0))
                .line_height(px(16.5))
                .text_color(palette::text_muted()),
        )
        .child(
            view()
                .mt_1()
                .flex_row()
                .items_center()
                .gap_1p5()
                .child(
                    web::field_in(
                        f5tts::f5,
                        "",
                        Dress::new(Room::Narrow, Fill::Cream).mono(),
                        |state| state.sway.clone(),
                        |state, value| state.sway = value,
                    )
                    .w(px(64.0))
                    .flex_shrink_0(),
                )
                .child(
                    web::field_in(
                        speech::speech,
                        "",
                        Dress::new(Room::Short, Fill::Cream).mono(),
                        |state| state.draft().seed.clone(),
                        |state, value| state.draft_mut().seed = value,
                    )
                    // The web's `min-w-0 flex-1`: what the sway field leaves.
                    .flex_1()
                    .min_w_0(),
                ),
        )
}

/// The switches: the stream playback (with the web's radio), the chunking
/// and the `EPSS` schedule, 16 apart.
fn switches() -> impl IntoElement {
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_4()
        .child(controls::check_row_glyph(
            CheckLabel::Plain,
            "Stream Playback (low TTFA)",
            IconName::Radio,
            || f5tts::f5().with(|state| state.stream),
            f5tts::set_stream,
        ))
        .child(controls::check_row_as(
            CheckLabel::Plain,
            "Auto-Chunk Sentences",
            || f5tts::f5().with(|state| state.auto_chunk),
            f5tts::set_auto_chunk,
        ))
        .child(controls::check_row_as(
            CheckLabel::Plain,
            "EPSS Schedule",
            || f5tts::f5().with(|state| state.use_epss),
            f5tts::set_use_epss,
        ))
}

/// What the last synthesis cost, and the way to stop the one running or
/// start one.
fn footer() -> impl IntoElement {
    let busy = move || f5tts::f5().with(|state| state.busy);
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_3()
        .pt_1()
        .child(
            text(move || {
                SharedString::from(
                    f5tts::f5()
                        .with(|state| state.summary.clone())
                        .unwrap_or_else(|| IDLE_SUMMARY.to_owned()),
                )
            })
            .text_size(px(11.0))
            .line_height(px(16.5))
            .text_color(palette::text_muted()),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(when(busy, || {
                    web::shaped_button(
                        Shape::Danger,
                        Look::Danger,
                        "Stop",
                        Some(IconName::Square),
                        || false,
                        f5tts::stop,
                    )
                }))
                .child(web::shaped_button_as(
                    Shape::WideAction,
                    Look::Fill,
                    move || {
                        SharedString::from(if busy() {
                            "Synthesizing…"
                        } else {
                            "Generate Speech"
                        })
                    },
                    "Generate Speech",
                    move || (!busy()).then_some(IconName::Wand),
                    busy,
                    || !f5tts::can_generate(),
                    || {
                        let _ = f5tts::generate();
                    },
                )),
        )
}

/// The clip made last: its waveform and the row of the player under it,
/// with the web's `WAV` download (`f5tts-{voice}.wav`).
fn player() -> impl IntoElement {
    let clip = move || f5tts::f5().with(|state| state.latest.clone());
    let has_clip = move || clip().is_some();
    let clip_id = move || clip().map_or_else(String::new, |clip| clip.id);
    let played = move || {
        clip().map_or_else(
            || Clip::again("", ""),
            |clip| Clip::new(&clip.id, clip.url(), &clip.title),
        )
    };
    view()
        .pt_2()
        .flex_col()
        .gap_2()
        .child(view().w_full().child(waveform(
            76.0,
            move || f5tts::f5().with(|state| state.peaks.clone()),
            move || fraction_of(&clip_id()),
            move |fraction: f32| {
                if has_clip() {
                    seek_to(&played(), fraction);
                }
            },
        )))
        .child(
            view().pt_1().child(output_controls(
                has_clip,
                played,
                move || clip().and_then(|clip| clip.duration_ms).map(length_ms),
                Some(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(web::shaped_button_sized(
                            Shape::CompactTall,
                            Look::Plain,
                            "WAV",
                            Some(IconName::Download),
                            14.0,
                            || false,
                            f5tts::save_latest,
                        ))
                        .into_element(),
                ),
            )),
        )
}
