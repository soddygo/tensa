//! The SVG page: the image and the tracing's knobs on the left, the stage
//! with its toolbar on the right, as the web Studio lays it out.

use nsh_base::{button, theme};
use nsh_core::{ClipInset, element::ImageSrc, keymap::When, prelude::*};

use crate::{
    api::{dto::format_bytes, speech::HistoryEntry},
    store::svg::{self, Canvas, ShownStats, SvgState, SvgView},
    ui::{
        controls::{self, CheckLabel, check_row_as},
        icons::{IconName, Tint, icon, spinning},
        palette,
        parts::{MONO, SERIF},
        web,
        web::{Segment, text_mono},
    },
};

/// The page.
pub fn svg_page() -> impl IntoElement {
    svg::load();
    // An image pasted anywhere on the page is the source, as the web's
    // page reads the clipboard; a paste of anything else goes on to the
    // field that has the keyboard, and a page without one hears nothing.
    on_key_with(
        "mod+v",
        KeyOptions {
            when: When::Always,
            pass_through: true,
            ..Default::default()
        },
        |_| svg::paste_image(),
    );
    view()
        .flex_1()
        .min_h_0()
        .flex_row()
        .on_file_drop(|event: &FileDropEvent| {
            svg::set_drag_over(false);
            if let Some(path) = event
                .uris
                .first()
                .and_then(|uri| nsh_core::access::file_url_path(uri))
            {
                svg::drop_image(path);
            }
        })
        .on_file_drag_enter(|_: &nsh_core::element::FileDragEvent| svg::set_drag_over(true))
        .on_file_drag_leave(|| svg::set_drag_over(false))
        .child(sidebar())
        .child(stage())
}

/// The column's head, as the web's first block: the serif title over what it
/// does, the model's badge at the right, between them centered.
fn column_head() -> impl IntoElement {
    view()
        .w_full()
        .flex_row()
        .items_center()
        .justify_between()
        .child(
            view()
                .flex_col()
                .items_start()
                .child(web::heading(
                    text("Unlimited-SVG")
                        .text_size(px(18.0))
                        .line_height(px(28.0))
                        .font_family(SERIF)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette::text()),
                ))
                .child(
                    text("Live streaming raster-to-vector tracing")
                        .text_size(px(11.0))
                        .text_color(palette::text_muted()),
                ),
        )
        .child(web::accent_badge(move || SharedString::from(tier())))
}

/// The backend's name, as the web's badge shows it: the Metal tier when the
/// server names one, else its backend, else `GPU`.
fn tier() -> String {
    crate::store::runtime().with(|state| {
        state.status.as_ref().map_or_else(
            || "GPU".to_owned(),
            // As the server names it (`metal3`), as the web's badge shows it.
            |status| {
                status
                    .metal_tier
                    .clone()
                    .unwrap_or_else(|| status.backend.clone())
            },
        )
    })
}

// --- The sidebar ---------------------------------------------------------------

/// The sidebar, as the web's: one column that scrolls, its blocks 16 apart
/// on 16 of room.
fn sidebar() -> impl IntoElement {
    view()
        .w(px(320.0))
        .flex_col()
        .min_h_0()
        .flex_shrink_0()
        .bg(palette::aside())
        .border_r_1()
        .border_r_color(palette::border_page())
        .child(
            scroll().flex_1().child(
                view()
                    .w_full()
                    .flex_col()
                    .gap_4()
                    .p_4()
                    .child(column_head())
                    .child(drop_zone())
                    .child(quick_samples())
                    .child(parameters())
                    .child(when(
                        move || svg::svg().with(|state| state.error.is_some()),
                        || {
                            // The web's: `rounded-xl border border-red-500/30
                            // bg-red-500/10 px-3 py-2 text-xs`.
                            view()
                                .px_3()
                                .py_2()
                                .rounded(px(12.0))
                                .border_1()
                                .border_color(palette::danger().opacity(0.3))
                                .bg(palette::danger().opacity(0.1))
                                .child(
                                    text(move || {
                                        svg::svg()
                                            .with(|state| state.error.clone().unwrap_or_default())
                                    })
                                    .text_xs()
                                    .text_color(move || theme().destructive),
                                )
                        },
                    ))
                    .child(when(
                        move || svg::svg().with(|state| state.streaming),
                        || {
                            web::big_button_as(
                                web::Look::DangerFill,
                                move || {
                                    svg::svg().with(|state| {
                                        SharedString::from(stop_label(
                                            state.tokens,
                                            state.tokens_per_sec,
                                        ))
                                    })
                                },
                                "Stop the trace",
                                || IconName::Square,
                                || false,
                                svg::cancel,
                                || false,
                            )
                        },
                    ))
                    .child(when(
                        move || !svg::svg().with(|state| state.streaming),
                        || {
                            web::big_accent_button(
                                "Trace to Vector SVG",
                                "Trace to Vector SVG",
                                || IconName::Shapes,
                                || false,
                                || {
                                    let _ = svg::vectorize();
                                },
                                // The web's is disabled until an image is picked.
                                || svg::svg().with(|state| state.source.is_none()),
                            )
                        },
                    ))
                    .child(history()),
            ),
        )
}

/// `Stop (12t · 40.0 tok/s)`: the Stop button's live counts, as the web's.
fn stop_label(tokens: u64, tokens_per_sec: f64) -> String {
    format!("Stop ({tokens}t · {tokens_per_sec:.1} tok/s)")
}

/// The image to trace: dropped on the page, or picked here; its thumbnail
/// once one is picked, lit while a file is dragged over the page. The web's
/// `rounded-2xl border-2 border-dashed p-3.5 text-center`.
fn drop_zone() -> impl IntoElement {
    let source = move || svg::svg().with(|state| state.source.clone());
    let over = move || svg::svg().with(|state| state.drag_over);
    button()
        .on_press(svg::pick_image)
        .accessibility_label("Choose an image")
        .w_full()
        .flex_col()
        .items_center()
        .px(px(14.0))
        .py(px(14.0))
        .rounded(px(16.0))
        .bg(move || {
            if over() {
                theme().primary.opacity(0.1)
            } else {
                theme().card
            }
        })
        .border_2()
        .border_dashed()
        .border_color(move || {
            if over() {
                theme().primary
            } else {
                theme().input
            }
        })
        .active(|s| s.bg(move || theme().accent))
        .child(when(
            move || source().is_some(),
            move || {
                // The web's `space-y-2`: the picture (128 at most), its name,
                // and how to change it.
                let preview = move || source().map_or_else(String::new, |image| image.preview);
                view()
                    .flex_col()
                    .items_center()
                    .gap_2()
                    .child(
                        image(move || SharedString::from(preview()))
                            .w_full()
                            .max_h(px(128.0))
                            .object_fit(ResizeMode::Contain)
                            .rounded(px(8.0)),
                    )
                    .child(
                        text(move || source().map_or_else(String::new, |image| image.name))
                            .text_size(px(11.0))
                            .font_family(MONO)
                            .number_of_lines(1)
                            .text_color(palette::text_body),
                    )
                    .child(
                        text("Click, drop, or press ⌘V to replace")
                            .text_size(px(10.0))
                            .text_color(palette::text_subtle),
                    )
            },
        ))
        .child(when(
            move || source().is_none(),
            move || {
                // The web's `py-2` around them: the glyph 24 with 6 under it.
                view()
                    .w_full()
                    .flex_col()
                    .items_center()
                    .py_2()
                    .child(
                        icon()
                            .name(IconName::Upload)
                            .size(24.0)
                            .mb_1p5()
                            .tint(move || Tint::from(theme().primary)),
                    )
                    .child(
                        text("Drop image, click, or paste (⌘V)")
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .number_of_lines(1)
                            .text_color(move || theme().foreground),
                    )
                    .child(
                        text("PNG, JPG, WebP · up to 32 MiB")
                            .mt_0p5()
                            .text_size(px(10.0))
                            .text_color(palette::text_subtle),
                    )
            },
        ))
}

/// The four samples as thumbnails, four across: each its picture over the
/// first word of its name (the web's `h-12` picture and its 9-point line);
/// one press makes one the source.
fn quick_samples() -> impl IntoElement {
    view()
        .flex_col()
        .gap_1p5()
        .items_start()
        .w_full()
        .child(
            text("Quick Samples")
                .text_size(px(11.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(palette::text_body),
        )
        .child(
            view()
                .flex_row()
                .gap_1p5()
                .w_full()
                .children(
                    svg::SAMPLES
                        .iter()
                        .enumerate()
                        .map(|(index, (label, file, _, _))| {
                            let file = *file;
                            let word = label.split(' ').next().unwrap_or(label);
                            button()
                                .on_press(move || svg::load_sample(file))
                                .accessibility_label(format!("Trace the sample {label}"))
                                .flex_1()
                                .min_w_0()
                                .flex_col()
                                .items_start()
                                .rounded(px(8.0))
                                .overflow_hidden()
                                .border_1()
                                .border_color(move || theme().border)
                                .bg(move || theme().card)
                                .active(|s| s.opacity(0.7))
                                .child(dynamic(move || {
                                    let file = svg::svg().with(|state| {
                                        state.thumbs.get(index).map(|thumb| thumb.file)
                                    });
                                    match file {
                                        Some(file) => image(move || {
                                            crate::store::url(&format!(
                                                "/samples/{}",
                                                crate::api::encode_path(file)
                                            ))
                                        })
                                        .w_full()
                                        .h(px(48.0))
                                        .object_fit(ResizeMode::Cover)
                                        .into_element(),
                                        None => view()
                                            .w_full()
                                            .h(px(48.0))
                                            .items_center()
                                            .justify_center()
                                            .bg(move || theme().muted)
                                            .child(
                                                icon().name(IconName::Shapes).size(18.0).tint(
                                                    move || Tint::from(theme().muted_foreground),
                                                ),
                                            )
                                            .into_element(),
                                    }
                                }))
                                // The web's `truncate px-1 py-0.5 text-[9px]`.
                                .child(
                                    text(word)
                                        .text_size(px(9.0))
                                        .font_weight(FontWeight::MEDIUM)
                                        .px(px(4.0))
                                        .py(px(2.0))
                                        .number_of_lines(1)
                                        .text_color(palette::text_caption()),
                                )
                        }),
                ),
        )
}

/// The tracing's knobs, as the web Studio's card: the temperature with its
/// presets, the most tokens, the top-p and the seed, and the early stop
/// (`space-y-3 rounded-2xl p-3.5`).
fn parameters() -> impl IntoElement {
    view()
        .flex_col()
        .gap_3()
        .w_full()
        .p(px(14.0))
        .rounded(px(16.0))
        .bg(palette::card())
        .border_1()
        .border_color(palette::border())
        .child(temperature_block())
        .child(max_tokens_block())
        .child(top_p_and_seed())
        .child(check_row_as(
            CheckLabel::Body,
            "Early stop on </svg>",
            move || svg::svg().with(|state| state.stop_on_svg_close),
            |next| svg::update(move |state| state.stop_on_svg_close = next),
        ))
}

/// A knob's name with its value at the right, in mono: the web's `text-xs`
/// row, the name medium in the body color and the figure in the foreground's.
fn knob_label(name: &'static str, value: impl Fn() -> String + 'static) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .child(
            text(name)
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(palette::text_body),
        )
        .child(
            text(value)
                .text_xs()
                .font_family(MONO)
                .text_color(palette::text()),
        )
}

/// A bare range under its name, between its block's other children: 2
/// under the name's line, and the block's own gap over the next.
fn ranged(slider: impl IntoElement) -> impl IntoElement {
    view().mt(px(2.0)).w_full().child(slider)
}

/// A bare range that ends its block: the browser's line under it is the
/// block's own text's, which leaves 6 under the range.
fn ranged_last(slider: impl IntoElement) -> impl IntoElement {
    view()
        .w_full()
        .h(px(24.0))
        .child(view().mt(px(2.0)).w_full().child(slider))
}

/// The temperature: its slider, and the web Studio's three presets.
fn temperature_block() -> impl IntoElement {
    view()
        .flex_col()
        .gap_1p5()
        .child(knob_label("Temperature", move || {
            format!(
                "{:.2}",
                svg::svg()
                    .with(|state| state.temperature.parse::<f32>())
                    .unwrap_or(0.0)
            )
        }))
        .child(ranged(knob_slider(
            "Temperature",
            move || {
                svg::svg()
                    .with(|state| state.temperature.parse::<f64>())
                    .unwrap_or(0.0)
            },
            0.0,
            1.0,
            0.05,
            |value| svg::update(move |state| state.temperature = format!("{value:.2}")),
        )))
        // Three columns of a row, as wide as the row lets them; each says its
        // name and its figure on two lines, as the web's do in theirs.
        .child(
            view().flex_row().gap_1().children(
                [("Diagram", "0.0"), ("Balanced", "0.2"), ("Scene", "0.6")]
                    .into_iter()
                    .map(|(name, value)| preset_chip(name, value)),
            ),
        )
}

/// One of the temperature presets: pressed, it is the temperature.
fn preset_chip(name: &'static str, value: &'static str) -> impl IntoElement {
    // Chosen while the temperature is the preset's figure to within a
    // hundredth, as the web's chips compare them.
    let on = move || {
        svg::svg().with(|state| {
            state
                .temperature
                .trim()
                .parse::<f32>()
                .is_ok_and(|temperature| {
                    (temperature - value.trim().parse::<f32>().unwrap_or(f32::MAX)).abs() < 0.01
                })
        })
    };
    let style_on = on;
    let words = move || {
        if on() {
            // The web's chosen preset reads `#C66545` by day, `#E89174` at
            // night, on a wash of the brand's orange.
            palette::accent_deep()
        } else {
            palette::text_muted()
        }
    };
    let figure = format!("({value})");
    button()
        .on_press(move || {
            svg::update(move |state| value.clone_into(&mut state.temperature));
        })
        .accessibility_label(format!("{name} {figure}"))
        .flex_1()
        .min_w_0()
        .flex_col()
        .items_start()
        .px_1p5()
        .py_1()
        .rounded(px(8.0))
        .border_1()
        .border_color(move || {
            if style_on() {
                theme().primary
            } else {
                theme().border
            }
        })
        .style_when(on, |style| style.bg(theme().primary.opacity(0.12)))
        .child(
            text(name)
                .text_size(px(10.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(words),
        )
        .child(
            text(figure)
                .text_size(px(10.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(words),
        )
}

/// The most tokens the trace may write.
fn max_tokens_block() -> impl IntoElement {
    view()
        .flex_col()
        .gap_1()
        .child(knob_label("Max Tokens", move || {
            thousands(
                svg::svg()
                    .with(|state| state.max_tokens.parse::<u64>())
                    .unwrap_or(0),
            )
        }))
        .child(ranged_last(knob_slider(
            "Max tokens",
            move || {
                svg::svg()
                    .with(|state| state.max_tokens.parse::<f64>())
                    .unwrap_or(0.0)
            },
            1024.0,
            16384.0,
            1024.0,
            |value| {
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a token count
                let tokens = value.round() as usize;
                svg::update(move |state| state.max_tokens = tokens.to_string());
            },
        )))
}

/// A knob's name over its control, as the web's two-column labels word
/// them: `text-[11px]` in the label tone, then 4, then the browser's line
/// under a bare range or a number field — 27 tall, the range 2 under its
/// top and the field 1, the label 47.5 in all.
fn knob_column(
    name: impl Fn() -> SharedString + 'static,
    control: impl IntoElement,
    drop: f32,
) -> impl IntoElement {
    view()
        .flex_1()
        .min_w_0()
        .flex_col()
        .items_start()
        .child(
            text(name)
                .text_size(px(11.0))
                .text_color(palette::text_muted),
        )
        .child(
            view()
                .mt_1()
                .w_full()
                .h(px(27.0))
                .child(view().mt(px(drop)).w_full().child(control)),
        )
}

/// The top-p, and the seed beside it (blank for a random one): the web's
/// `grid grid-cols-2 gap-2`.
fn top_p_and_seed() -> impl IntoElement {
    view()
        .flex_row()
        .items_start()
        .gap_2()
        .child(knob_column(
            move || {
                SharedString::from(format!(
                    "Top-P ({:.2})",
                    svg::svg()
                        .with(|state| state.top_p.parse::<f32>())
                        .unwrap_or(0.95)
                ))
            },
            knob_slider(
                "Top-p",
                move || {
                    svg::svg()
                        .with(|state| state.top_p.parse::<f64>())
                        .unwrap_or(0.95)
                },
                0.1,
                1.0,
                0.05,
                |value| svg::update(move |state| state.top_p = format!("{value:.2}")),
            ),
            2.0,
        ))
        .child(knob_column(
            || SharedString::from("Seed (optional)"),
            web::field_in(
                svg::svg,
                "Random",
                web::Dress::new(web::Room::Short, web::Fill::Cream).mono(),
                |state| state.seed.clone(),
                |state, value| state.seed = value,
            ),
            1.0,
        ))
}

/// The traces the server kept: one press shows one.
fn history() -> impl IntoElement {
    view()
        .flex_col()
        .gap_2()
        .w_full()
        .border_t_1()
        .border_t_color(palette::border_page())
        .pt_3()
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    text(move || {
                        format!("History ({})", svg::svg().with(|state| state.history.len()))
                    })
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette::text_body),
                )
                // The web's refresh: `rounded p-1` around a 14-point glyph.
                .child(
                    button()
                        .on_press(svg::refresh_history)
                        .accessibility_label("Refresh the history")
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
            move || svg::svg().with(|state| state.history.is_empty()),
            || {
                text("No traced SVGs yet.")
                    .text_size(px(11.0))
                    .text_color(palette::text_subtle)
            },
        ))
        .child(view().flex_col().gap_1p5().child(each(
            || {
                svg::svg().with(|state| {
                    state
                        .history
                        .iter()
                        .map(|entry| entry.id.clone())
                        .collect::<Vec<_>>()
                })
            },
            Clone::clone,
            |id, _| history_row(id),
        )))
}

fn history_row(id: ReadSignal<String>) -> impl IntoElement {
    let entry = move || {
        svg::svg().with(|state| {
            state
                .history
                .iter()
                .find(|entry| entry.id == id.get())
                .cloned()
        })
    };
    view()
        .flex_row()
        .items_center()
        .gap_1()
        .child(trace_row_button(id, entry))
        .child(when(entry().is_some(), move || {
            button()
                .on_press(move || svg::delete_entry(&id.get_untracked()))
                .accessibility_label("Delete the trace")
                .p_1()
                .rounded(px(4.0))
                .active(|s| s.bg(palette::danger().opacity(0.15)))
                .child(
                    icon()
                        .name(IconName::Trash)
                        .size(14.0)
                        .tint(move || Tint::from(palette::text_subtle())),
                )
        }))
}

/// The row's pressable part: the trace's title and size, pressed to show it.
fn trace_row_button(
    id: ReadSignal<String>,
    entry: impl Fn() -> Option<HistoryEntry> + Copy + 'static,
) -> impl IntoElement {
    let active =
        move || svg::svg().with(|state| state.active_history.as_deref() == Some(id.get().as_str()));
    button()
        .on_press(move || svg::show_history(&id.get_untracked()))
        .accessibility_label("Show the trace")
        .w_full()
        .min_w_0()
        .flex_col()
        .items_start()
        .gap_0p5()
        .px_2p5()
        .py_2()
        .rounded(px(12.0))
        .border_1()
        .border_color(move || {
            if active() {
                theme().primary
            } else {
                theme().border
            }
        })
        .bg(move || {
            if active() {
                theme().primary.opacity(0.1)
            } else {
                theme().card
            }
        })
        .active(|s| s.bg(move || theme().accent))
        .child(
            text(move || entry().map_or_else(String::new, |entry: HistoryEntry| entry.title))
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .number_of_lines(1)
                .text_color(move || theme().foreground),
        )
        .child(
            text(move || {
                entry().map_or_else(String::new, |entry: HistoryEntry| {
                    let tps = entry
                        .metadata
                        .get("metrics")
                        .and_then(|metrics| {
                            metrics
                                .get("decodeTps")
                                .or_else(|| metrics.get("decode_tps"))
                        })
                        .and_then(serde_json::Value::as_f64)
                        .map_or_else(String::new, |tps| format!(" · {tps:.1} tok/s"));
                    format!("{}{tps}", format_bytes(entry.size_bytes))
                })
            })
            .text_size(px(10.0))
            .font_family(MONO)
            .text_color(palette::text_subtle),
        )
}

/// `16,384`: a count with its thousands separated.
fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// Copy SVG, saying `Copied` with a tick for a moment once it copied, as the
/// web's button does; inert until there is markup to copy.
fn copy_button() -> impl IntoElement {
    let copied = move || svg::svg().with(|state| state.copied);
    button()
        .on_press(svg::copy)
        .disabled(|| svg::svg().with(|state| svg::display_markup(state).is_none()))
        .accessibility_label(move || {
            SharedString::from(if copied() { "Copied" } else { "Copy SVG" })
        })
        .h(px(24.0))
        .flex_row()
        .items_center()
        .gap_1()
        .rounded(px(8.0))
        .border_1()
        .border_color(palette::border)
        .px_2p5()
        .active(|s| s.bg(palette::track()))
        .disabled_style(|s| s.opacity(0.4))
        .child(
            icon()
                .name(move || {
                    if copied() {
                        IconName::Check
                    } else {
                        IconName::Copy
                    }
                })
                .size(12.0)
                .tint(move || {
                    Tint::from(if copied() {
                        palette::ok()
                    } else {
                        palette::text_body()
                    })
                }),
        )
        .child(
            text(move || SharedString::from(if copied() { "Copied" } else { "Copy SVG" }))
                .text_size(px(11.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(palette::text),
        )
}

// --- The stage -----------------------------------------------------------------

/// The stage: the toolbar over the drawing, and the status under it, as the
/// web's column: nothing between them, and the drawing's ground edge to
/// edge.
fn stage() -> impl IntoElement {
    view()
        .flex_1()
        .flex_col()
        .min_h_0()
        .child(toolbar())
        .child(canvas())
        .child(status_bar())
}

fn toolbar() -> impl IntoElement {
    // The web's: `h-11 ... px-4`, 44 tall, its two groups at the two ends.
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_2()
        .flex_wrap()
        // A wrapping row stands its one line at its top unless told where.
        .content_center()
        .flex_shrink_0()
        .min_h(px(44.0))
        .px_4()
        .border_b_1()
        .border_b_color(palette::border_page())
        .bg(palette::card().opacity(0.9))
        .child(web::segmented_as(
            web::SegmentSize::Small,
            vec![
                Segment::new("Split Compare", SvgView::SplitCompare).icon(IconName::PanelLeft),
                Segment::new("Vector Only", SvgView::VectorOnly).icon(IconName::Layers),
                Segment::new("SVG Source", SvgView::Source).icon(IconName::Terminal),
            ],
            move || svg::svg().with(|state| state.view),
            |view| svg::update(move |state| state.view = view),
        ))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                // The background and the zoom are a drawing's: the source view
                // has neither, as the web's.
                .child(when(
                    move || svg::svg().with(|state| state.view) != SvgView::Source,
                    move || {
                        view()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(web::segmented_as(
                                web::SegmentSize::Tiny,
                                vec![
                                    Segment::new("Checker", Canvas::Checker),
                                    Segment::new("Light", Canvas::Light),
                                    Segment::new("Dark", Canvas::Dark),
                                ],
                                move || svg::svg().with(|state| state.canvas),
                                |canvas| svg::update(move |state| state.canvas = canvas),
                            ))
                            .child(
                                // The web's: `gap-1 rounded-lg border bg-white
                                // px-1.5 py-0.5 font-mono text-[11px]`, the
                                // reading 40 wide.
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap_1()
                                    .rounded(px(8.0))
                                    .border_1()
                                    .border_color(palette::border())
                                    .px(px(6.0))
                                    .py_0p5()
                                    .bg(move || theme().card)
                                    .child(zoom_button(IconName::ZoomOut, "Smaller", svg::zoom_out))
                                    .child(
                                        text_mono(
                                            move || {
                                                let zoom = svg::svg().with(|state| state.zoom);
                                                #[allow(
                                                    clippy::cast_possible_truncation,
                                                    clippy::cast_sign_loss
                                                )]
                                                // a percentage of a small number
                                                let percent = (zoom * 100.0).round() as u32;
                                                SharedString::from(format!("{percent}%"))
                                            },
                                            11.0,
                                            palette::text,
                                        )
                                        .w(px(40.0))
                                        .text_center(),
                                    )
                                    .child(zoom_button(IconName::ZoomIn, "Larger", svg::zoom_in)),
                            )
                    },
                ))
                // Both work on the markup on the stage — the result's, or the
                // partial one while the trace streams — so both wait for it.
                .child(copy_button())
                .child(web::compact_button(
                    web::Look::Fill,
                    "Export .svg",
                    Some(IconName::Download),
                    || svg::svg().with(|state| svg::display_markup(state).is_none()),
                    svg::save,
                )),
        )
}

/// One of the zoom box's two buttons, as the web's: `rounded p-0.5` around a
/// 14-point glyph, 18 on a side.
fn zoom_button(name: IconName, label: &'static str, on_press: fn()) -> impl IntoElement {
    button()
        .on_press(on_press)
        .accessibility_label(label)
        .p_0p5()
        .rounded(px(4.0))
        .active(|s| s.bg(move || theme().accent))
        .child(
            icon()
                .name(name)
                .size(14.0)
                .tint(move || Tint::from(theme().foreground)),
        )
}

/// The drawing on its ground, as the view asks: the markup once there is
/// some — the result's, or the partial one drawn live while the trace
/// streams — over the image it was made from; the image alone before that;
/// and, before either, what the page does and the samples to start from.
/// The stage itself has no edge of its own, as the web's: the drawing's
/// card brings its own.
fn canvas() -> impl IntoElement {
    let ground = canvas_ground();
    // What the stage shows, as one value: the view, the source's preview, the
    // markup, the text as it was written (the source view's), and the zoom.
    // Only its change rebuilds the stage — and the split line is not in it,
    // so moving the line keeps the stage it moves in, and a drag on its
    // slider is not cut short.
    let shown = computed(move || {
        svg::svg().with(|state| {
            (
                state.view,
                state.source.as_ref().map(|image| image.preview.clone()),
                svg::display_markup(state),
                (!state.text.is_empty()).then(|| state.text.clone()),
                state.zoom,
            )
        })
    });
    view()
        .flex_1()
        .min_h_0()
        .bg(ground)
        .child(scroll().flex_1().child(dynamic(move || {
            let (mode, preview, markup, text, zoom) = shown.get();
            if mode == SvgView::Source {
                // The model's own text, else the result; neither, the web's
                // placeholder.
                return source_view(text.or(markup).unwrap_or_default()).into_element();
            }
            if let Some(markup) = markup.as_deref() {
                // With a source to split with, the image goes under it.
                if mode == SvgView::SplitCompare
                    && let Some(preview) = preview.as_deref()
                {
                    return compare_view(Some(markup), preview, zoom).into_element();
                }
                return drawing_view(markup, zoom).into_element();
            }
            // An image and nothing drawn of it yet: under the line in the
            // split view, dimmed alone, as the web's stage shows it. Before
            // either, what the page does and the samples to start from.
            match preview.as_deref() {
                Some(preview) if mode == SvgView::SplitCompare => {
                    compare_view(None, preview, zoom).into_element()
                }
                Some(preview) => source_image(preview, zoom).into_element(),
                None => hero().into_element(),
            }
        })))
}

/// What the stage is drawn on, as the toolbar's background chooses.
fn canvas_ground() -> impl Fn() -> AdaptiveColor {
    move || match svg::svg().with(|state| state.canvas) {
        Canvas::Checker => theme().muted,
        Canvas::Light => theme().card,
        Canvas::Dark => theme().foreground,
    }
}

/// How wide and high the drawing is shown, at `zoom`.
const DRAWING: (f32, f32) = (720.0, 480.0);

/// The image under the drawing, divided where the slider says: the original
/// on the left of a line, the vector on its right (the web's Split Compare).
fn compare_view(markup: Option<&str>, preview: &str, zoom: f32) -> impl IntoElement {
    let width = DRAWING.0 * zoom;
    let height = DRAWING.1 * zoom;
    // Where the line falls: as a share of the box, and in points.
    let share = move || svg::svg().with(|state| state.split) / 100.0;
    let at = move || width * share();
    // The vector, over the image and kept to the right of the line; none
    // before there is one to draw.
    let overlay = markup.map(|markup| {
        view()
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .size_full()
            .clip_path(move || ClipInset::new().left(percentage(share())))
            .child(
                svg(ImageSrc::svg_markup(markup))
                    .test_id("svg-drawing")
                    .size_full(),
            )
    });
    view()
        .w_full()
        .flex_col()
        .items_center()
        .gap_3()
        .p_4()
        .child(
            view()
                .relative()
                .w(px(width))
                .h(px(height))
                .max_w(relative(1.0))
                .rounded(px(16.0))
                .border_1()
                .border_color(move || theme().border)
                .bg(canvas_ground())
                .overflow_hidden()
                .child(
                    image(preview.to_owned())
                        .size_full()
                        .object_fit(ResizeMode::Contain),
                )
                // The vector over it, kept to the right of the line, once
                // there is one to draw.
                .children(overlay)
                .child(stage_badge("Original", false))
                .child(dynamic(move || {
                    let streaming = svg::svg().with(|state| state.streaming);
                    stage_badge(
                        if streaming {
                            "Drawing Vector…"
                        } else {
                            "Vector SVG"
                        },
                        true,
                    )
                    .into_element()
                }))
                // The line itself.
                .child(
                    view()
                        .absolute()
                        .top(px(0.0))
                        .bottom(px(0.0))
                        .left(move || px(at() - 1.0))
                        .w(px(2.0))
                        .bg(palette::accent()),
                ),
        )
        .child(split_slider())
}

/// The image alone, before anything is drawn of it: in the drawing's box,
/// dimmed as the web's shows it.
fn source_image(preview: &str, zoom: f32) -> impl IntoElement {
    view().w_full().items_center().p_4().opacity(0.65).child(
        image(preview.to_owned())
            .w(px(DRAWING.0 * zoom))
            .h(px(DRAWING.1 * zoom))
            .max_w(relative(1.0))
            .object_fit(ResizeMode::Contain)
            .rounded(px(16.0))
            .border_1()
            .border_color(move || theme().border)
            .bg(canvas_ground()),
    )
}

/// A label at the top of the stage: on the left, or on the right in the
/// brand's color.
fn stage_badge(label: &'static str, accent: bool) -> impl IntoElement {
    view()
        .absolute()
        .top(px(12.0))
        .when(!accent, |badge| badge.left(px(12.0)))
        .when(accent, |badge| badge.right(px(12.0)))
        .px_2p5()
        .py_0p5()
        .rounded_full()
        .bg(move || {
            if accent {
                palette::accent()
            } else {
                AdaptiveColor::rgb(0x0000_0000, 0x0000_0000).opacity(0.65)
            }
        })
        .child(
            text(label)
                .text_size(px(10.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(palette::on_accent),
        )
}

/// The slider's position, 0 to 100, as the share the stage keeps.
#[allow(
    clippy::cast_possible_truncation,
    reason = "a position from 0 to 100 needs no more than a single"
)]
fn share_of(position: f64) -> f32 {
    position as f32
}

/// The slider that moves the split compare's line.
fn split_slider() -> impl IntoElement {
    view()
        .w_full()
        .max_w(px(448.0))
        .flex_row()
        .items_center()
        .gap_3()
        .px_4()
        .py_1p5()
        .rounded_full()
        .border_1()
        .border_color(move || theme().border)
        .bg(move || theme().card)
        .child(
            text("Original")
                .text_size(px(11.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || theme().muted_foreground),
        )
        // What the labels leave.
        .child(view().flex_1().min_w_0().child(knob_slider(
            "Split position",
            move || f64::from(svg::svg().with(|state| state.split)),
            0.0,
            100.0,
            1.0,
            move |next| svg::set_split(share_of(next)),
        )))
        // As wide as its longest reading, so the slider keeps its place
        // under the pointer as the number changes.
        .child(
            text(move || {
                let split = svg::svg().with(|state| state.split);
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                // a share of a hundred, kept to 0..=100 as it is set
                let rounded = split.round() as u32;
                format!("Vector ({rounded}%)")
            })
            .w(px(76.0))
            .text_right()
            .text_size(px(11.0))
            .font_weight(FontWeight::MEDIUM)
            .text_color(palette::accent),
        )
}

/// The model's text as it was written, or the web's placeholder before any:
/// selectable, as the web's `<pre>` shows it.
fn source_view(markup: String) -> impl IntoElement {
    let markup = if markup.is_empty() {
        "<!-- SVG source will stream live here -->".to_owned()
    } else {
        markup
    };
    view()
        .w_full()
        .p_5()
        .bg(AdaptiveColor::rgb(0x0016_1614, 0x0016_1614))
        .child(web::verbatim(markup))
}
/// The drawing, centered.
fn drawing_view(markup: &str, zoom: f32) -> impl IntoElement {
    view()
        .test_id("svg-drawing")
        .w_full()
        .items_center()
        .justify_center()
        .p_4()
        .child(
            svg(ImageSrc::svg_markup(markup))
                .w(px(DRAWING.0 * zoom))
                .h(px(DRAWING.1 * zoom)),
        )
}

/// Before anything is traced: what the page does, and the samples to try, as
/// the web's empty stage: the whole of the stage, 32 around, and its parts
/// centered in what is left.
fn hero() -> impl IntoElement {
    view()
        .w_full()
        .min_h(relative(1.0))
        .flex_col()
        .items_center()
        .justify_center()
        .p_8()
        .text_center()
        .child(
            view()
                .size(px(48.0))
                .mb_3()
                .items_center()
                .justify_center()
                .rounded(px(16.0))
                .bg(move || theme().primary.opacity(0.15))
                .child(
                    icon()
                        .name(IconName::Image)
                        .size(24.0)
                        .tint(move || Tint::from(theme().primary)),
                ),
        )
        .child(
            text("Turn Any Image into Clean, Editable SVG")
                .text_size(px(24.0))
                .line_height(px(32.0))
                .font_family(SERIF)
                .text_color(move || theme().foreground),
        )
        .child(
            text(
                "Drop an image, paste from clipboard (⌘V), or pick a built-in sample below to \
                 watch vector paths draw live with interactive Split Compare.",
            )
            .mt_1p5()
            .max_w(px(512.0))
            .text_xs()
            .text_center()
            .text_color(move || theme().muted_foreground),
        )
        .child(
            view().flex_row().gap_3().mt_6().children(
                svg::SAMPLES
                    .iter()
                    .enumerate()
                    .map(|(index, (label, file, kind, _))| sample_card(index, label, file, kind)),
            ),
        )
}

/// What the trace is doing, under the stage, with what it wrote and what it
/// took, and the markup's elements and most common tags at the right.
fn status_bar() -> impl IntoElement {
    // The web's footer: forty points at least, that keeps its height as the
    // window shrinks, over a border.
    view()
        .flex_shrink_0()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_2()
        .content_center()
        .min_h(px(40.0))
        .px_4()
        .py_1p5()
        .border_t_1()
        .border_t_color(palette::border_page())
        .bg(palette::card().opacity(0.85))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2p5()
                .child(status_phase()),
        )
        .child(stat_chips())
}

/// What the clip traced holds, as the chips the web Studio shows in the
/// bar: its bytes and elements, then a chip per tag; read again as the clip
/// shown changes.
fn stat_chips() -> impl IntoElement {
    let stats = move || svg::svg().with(shown_stats);
    let head = move || {
        stats().map(|stats| {
            let bytes = f64::from(u32::try_from(stats.svg_bytes).unwrap_or(u32::MAX)) / 1024.0;
            format!("{bytes:.1} KB · {} els", stats.element_count)
        })
    };
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_1()
        .child(when(
            move || head().is_some(),
            move || stat_chip(move || SharedString::from(head().unwrap_or_default()), true),
        ))
        .child(each(
            move || stats().map_or_else(Vec::new, |stats| stats.tags),
            |(tag, count)| format!("{tag} {count}"),
            |row, _| {
                let (tag, count) = row.get_untracked();
                stat_chip(format!("<{tag}>×{count}"), false)
            },
        ))
}

/// What the trace is doing and what it took: the dot, the phase, and the
/// counts and times (the server's once it is done, the stream's as it goes).
fn status_phase() -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_2p5()
        .child(when(
            move || svg::svg().with(|state| state.streaming),
            move || spinning(IconName::LoaderCircle, 14.0, palette::accent()),
        ))
        .child(when(
            move || !svg::svg().with(|state| state.streaming),
            move || view().size(px(8.0)).rounded(px(4.0)).bg(palette::ok()),
        ))
        .child(
            text(move || svg::svg().with(|state| state.phase.clone()))
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || theme().foreground),
        )
        .child(
            text(move || {
                let state = svg::svg().get();
                let metrics = state.result.as_ref().and_then(|result| result.metrics);
                let mut parts = Vec::new();
                // What the server counted once it is done, else what
                // the stream reports as it goes.
                let tokens = metrics
                    .and_then(|metrics| metrics.output_tokens)
                    .unwrap_or(state.tokens);
                let tps = metrics
                    .and_then(|metrics| metrics.decode_tps)
                    .unwrap_or(state.tokens_per_sec);
                if tokens > 0 {
                    parts.push(format!("{tokens} tok"));
                }
                if tps > 0.0 {
                    parts.push(format!("{tps:.1} tok/s"));
                }
                if let Some(total) = metrics.and_then(|metrics| metrics.total_ms)
                    && total > 0.0
                {
                    parts.push(format!("total {:.2}s", total / 1000.0));
                }
                parts.join(" · ")
            })
            .text_xs()
            .font_family(MONO)
            .text_color(move || theme().muted_foreground),
        )
}

/// What the footer shows of the markup on the stage: what the server
/// counted when it did, else what the markup says.
fn shown_stats(state: &SvgState) -> Option<ShownStats> {
    let markup = svg::display_markup(state)?;
    svg::resolve_stats(state, &markup).or_else(|| Some(svg::client_svg_stats(&markup)))
}

/// A stat chip: `12.3 KB · 40 els` filled, `<path>×12` outlined.
fn stat_chip(content: impl IntoReactive<SharedString> + 'static, filled: bool) -> impl IntoElement {
    view()
        .px_2()
        .py_0p5()
        .rounded(px(6.0))
        .bg(move || if filled { theme().muted } else { theme().card })
        .border_1()
        .border_color(move || {
            if filled {
                theme().muted
            } else {
                theme().border
            }
        })
        .child(
            text(content)
                .text_size(px(10.0))
                .font_family(MONO)
                .text_color(move || {
                    if filled {
                        theme().foreground
                    } else {
                        theme().muted_foreground
                    }
                }),
        )
}

/// A sample as the web Studio's empty stage offers it: its picture, square
/// and edge to edge, then its name and its kind; pressed, it is the source.
fn sample_card(
    index: usize,
    label: &'static str,
    file: &'static str,
    kind: &'static str,
) -> impl IntoElement {
    // A quarter of the web's `max-w-3xl` row less its gaps.
    const CARD: f32 = 183.0;
    button()
        .on_press(move || svg::load_sample(file))
        .accessibility_label(format!("Trace the sample {label}"))
        .flex_col()
        .w(px(CARD))
        .rounded(px(16.0))
        .overflow_hidden()
        .border_1()
        .border_color(move || theme().border)
        .bg(move || theme().card)
        .active(|s| s.opacity(0.8))
        .child(dynamic(move || {
            let file = svg::svg().with(|state| state.thumbs.get(index).map(|thumb| thumb.file));
            match file {
                Some(file) => image(move || {
                    crate::store::url(&format!("/samples/{}", crate::api::encode_path(file)))
                })
                .w_full()
                .h(px(CARD))
                .object_fit(ResizeMode::Cover)
                .into_element(),
                None => view()
                    .w_full()
                    .h(px(CARD))
                    .items_center()
                    .justify_center()
                    .bg(move || theme().muted)
                    .child(
                        icon()
                            .name(IconName::Shapes)
                            .size(20.0)
                            .tint(move || Tint::from(theme().muted_foreground)),
                    )
                    .into_element(),
            }
        }))
        .child(
            view()
                .flex_col()
                .items_start()
                .p_2p5()
                .child(
                    text(label)
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                )
                .child(
                    text(kind)
                        .text_size(px(10.0))
                        .text_color(palette::text_subtle()),
                ),
        )
}

/// A knob's slider: the browser's range on the line it is given, taking the
/// row's width.
fn knob_slider(
    label: &'static str,
    value: impl Fn() -> f64 + 'static,
    min: f64,
    max: f64,
    step: f64,
    set: impl Fn(f64) + 'static,
) -> impl IntoElement {
    controls::track_slider(label, value, min, max, step, set, || false)
}
