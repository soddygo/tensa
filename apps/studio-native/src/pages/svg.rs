//! The SVG page: an image to trace and how, on the left; the markup as it is
//! written and what it looks like, to copy and save, on the right.

use nsh_base::{button, text_view, theme};
use nsh_core::{element::ImageSrc, prelude::*};

use crate::{
    store::svg,
    ui::{
        controls::{ghost_icon_button, primary_button, secondary_button, toggle_field},
        form::bound_field,
        icons::IconName,
        parts::pill,
    },
};

/// The page.
pub fn svg_page() -> impl IntoElement {
    view()
        .flex_1()
        .flex_row()
        .min_h_0()
        .gap_4()
        .p_5()
        .on_file_drop(|event: &FileDropEvent| {
            if let Some(path) = event
                .uris
                .first()
                .and_then(|uri| nsh_core::access::file_url_path(uri))
            {
                svg::drop_image(path);
            }
        })
        .child(form())
        .child(result())
}

fn form() -> impl IntoElement {
    view()
        .w(px(340.0))
        .flex_col()
        .gap_3()
        .p_4()
        .rounded(move || theme().radius)
        .bg(move || theme().card)
        .border_1()
        .border_color(move || theme().border)
        .child(
            text("Trace to SVG")
                .text_lg()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || theme().foreground),
        )
        .child(image_picker())
        .child(parameters())
        .child(status_line())
        .child(
            when(
                move || svg::svg().with(|state| state.streaming),
                || secondary_button("Cancel", svg::cancel).into_element(),
            )
            .otherwise(|| {
                primary_button("Vectorize", || {
                    let _ = svg::vectorize();
                })
                .into_element()
            }),
        )
}

fn image_picker() -> impl IntoElement {
    view()
        .flex_col()
        .gap_3()
        .w_full()
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(
                    text("Samples")
                        .text_xs()
                        .text_color(move || theme().muted_foreground),
                )
                .children(svg::SAMPLES.iter().map(|(title, file)| {
                    button()
                        .on_press(move || svg::load_sample(file))
                        .accessibility_label(*title)
                        .px_2()
                        .py_1()
                        .rounded(px(8.0))
                        .border_1()
                        .border_color(move || theme().border)
                        .active(|s| s.bg(move || theme().accent))
                        .child(
                            text(*title)
                                .text_xs()
                                .text_color(move || theme().foreground),
                        )
                })),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(secondary_button("Choose an image", svg::pick_image))
                .child(
                    text(move || {
                        svg::svg().with(|state| {
                            state
                                .source
                                .as_ref()
                                .map_or_else(|| "none yet".to_owned(), |source| source.name.clone())
                        })
                    })
                    .text_xs()
                    .number_of_lines(1)
                    .flex_1()
                    .text_color(move || theme().muted_foreground),
                ),
        )
        .child(when(
            move || svg::svg().with(|state| state.source.is_some()),
            || {
                dynamic(move || {
                    let Some(source) = svg::svg().with(|state| state.source.clone()) else {
                        return view().into_element();
                    };
                    let size = source
                        .width
                        .zip(source.height)
                        .map(|(width, height)| format!("{width} × {height}"));
                    view()
                        .flex_col()
                        .gap_1()
                        .items_start()
                        .child(
                            image(source.data_url)
                                .w_full()
                                .h(px(140.0))
                                .object_fit(ResizeMode::Contain)
                                .rounded(move || theme().radius)
                                .bg(move || theme().muted),
                        )
                        .child(
                            text(size.map_or_else(String::new, |size| format!("{size} px")))
                                .text_xs()
                                .text_color(move || theme().muted_foreground),
                        )
                        .into_element()
                })
            },
        ))
}

fn parameters() -> impl IntoElement {
    view()
        .flex_col()
        .gap_3()
        .w_full()
        .child(
            view()
                .flex_row()
                .gap_3()
                .items_start()
                .child(view().flex_1().child(bound_field(
                    svg::svg,
                    "Temperature",
                    |state| state.temperature.clone(),
                    |state, value| state.temperature = value,
                )))
                .child(view().flex_1().child(bound_field(
                    svg::svg,
                    "Top P",
                    |state| state.top_p.clone(),
                    |state, value| state.top_p = value,
                ))),
        )
        .child(
            view()
                .flex_row()
                .gap_3()
                .items_start()
                .child(view().flex_1().child(bound_field(
                    svg::svg,
                    "Max tokens",
                    |state| state.max_tokens.clone(),
                    |state, value| state.max_tokens = value,
                )))
                .child(view().flex_1().child(bound_field(
                    svg::svg,
                    "Seed",
                    |state| state.seed.clone(),
                    |state, value| state.seed = value,
                ))),
        )
        .child(toggle_field(
            "Stop at the closing tag",
            || svg::svg().with(|state| state.stop_on_svg_close),
            |on| svg::update(move |state| state.stop_on_svg_close = on),
        ))
}

fn status_line() -> impl IntoElement {
    view()
        .flex_col()
        .gap_1()
        .items_start()
        .w_full()
        .child(
            text(move || svg::svg().with(|state| state.phase.clone()))
                .text_xs()
                .text_color(move || theme().muted_foreground),
        )
        .child(
            text(move || {
                svg::svg().with(|state| {
                    if state.tokens_per_sec <= 0.0 {
                        String::new()
                    } else {
                        format!(
                            "{} tokens · {:.1} tok/s",
                            state.tokens, state.tokens_per_sec
                        )
                    }
                })
            })
            .text_xs()
            .text_color(move || theme().muted_foreground),
        )
        .child(
            text(move || {
                svg::svg().with(|state| {
                    state.vision.map_or_else(String::new, |vision| {
                        format!(
                            "vision {:.2} s · prefill {:.2} s · preprocess {:.2} s",
                            vision.vision_ms / 1000.0,
                            vision.prefill_ms / 1000.0,
                            vision.preprocess_ms / 1000.0
                        )
                    })
                })
            })
            .text_xs()
            .text_color(move || theme().muted_foreground),
        )
        .child(when(
            move || svg::svg().with(|state| state.error.is_some()),
            || {
                text(move || svg::svg().with(|state| state.error.clone().unwrap_or_default()))
                    .text_xs()
                    .text_color(move || theme().destructive)
            },
        ))
}

fn result() -> impl IntoElement {
    let source = signal(false);
    let compare = signal(false);
    view()
        .flex_1()
        .flex_col()
        .gap_3()
        .min_h_0()
        .p_4()
        .rounded(move || theme().radius)
        .bg(move || theme().card)
        .border_1()
        .border_color(move || theme().border)
        .child(result_header(source, compare))
        .child(result_body(source, compare))
}

fn result_header(source: Signal<bool>, compare: Signal<bool>) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_2()
        .child(
            text("Result")
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || theme().foreground),
        )
        .child(result_actions(source, compare))
}

fn result_actions(source: Signal<bool>, compare: Signal<bool>) -> impl IntoElement {
    let has_result = move || svg::svg().with(|state| state.result.is_some());
    view()
        .flex_row()
        .items_center()
        .gap_1()
        .child(when(
            move || svg::svg().with(|state| state.result.is_some() && state.source.is_some()),
            move || toggle_text(compare, "Drawing only", "Compare", "Compare with the image"),
        ))
        .child(when(has_result, move || {
            toggle_text(source, "Drawing", "Source", "Show the source")
        }))
        .child(when(has_result, size_text))
        .child(when(has_result, zoom_controls))
        .child(when(
            move || svg::svg().with(|state| state.result.is_some()),
            || pill("copied", || crate::ui::parts::Tone::Accent),
        ))
        .child(when(has_result, || {
            ghost_icon_button(IconName::Download, "Save the SVG", svg::save)
        }))
}

/// A small text button that flips `flag`, naming the other side while on.
fn toggle_text(
    flag: Signal<bool>,
    on_label: &'static str,
    off_label: &'static str,
    accessibility: &'static str,
) -> impl IntoElement {
    button()
        .on_press(move || flag.update(|on| *on = !*on))
        .accessibility_label(accessibility)
        .px_2()
        .py_1()
        .rounded(px(8.0))
        .style_when(
            move || flag.get(),
            |style| style.bg(theme().primary.opacity(0.15)),
        )
        .active(|s| s.bg(move || theme().accent))
        .child(
            text(move || if flag.get() { on_label } else { off_label })
                .text_xs()
                .text_color(move || theme().muted_foreground),
        )
}

/// The source image's size, once traced.
fn size_text() -> impl IntoElement {
    text(move || {
        svg::svg().with(|state| {
            state.result.as_ref().map_or_else(String::new, |result| {
                result
                    .width
                    .zip(result.height)
                    .map_or_else(String::new, |(width, height)| format!("{width} × {height}"))
            })
        })
    })
    .text_xs()
    .text_color(move || theme().muted_foreground)
}

/// Smaller, the percentage, larger, and copy.
fn zoom_controls() -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_1()
        .child(ghost_icon_button(
            IconName::Upload,
            "Smaller",
            svg::zoom_out,
        ))
        .child(
            text(move || {
                let zoom = svg::svg().with(|state| state.zoom);
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                // a percentage of a small number
                {
                    format!("{}%", (zoom * 100.0).round() as u32)
                }
            })
            .text_xs()
            .tabular_nums()
            .text_color(move || theme().muted_foreground),
        )
        .child(ghost_icon_button(
            IconName::Download,
            "Larger",
            svg::zoom_in,
        ))
        .child(ghost_icon_button(
            IconName::Copy,
            "Copy the markup",
            svg::copy,
        ))
}

fn result_body(source: Signal<bool>, compare: Signal<bool>) -> impl IntoElement {
    dynamic(move || {
        let state = svg::svg().get();
        if let Some(result) = state.result {
            let markup = if result.svg.is_empty() {
                result.raw_text.clone()
            } else {
                result.svg.clone()
            };
            if compare.get()
                && !source.get()
                && let Some(image_source) = state.source.clone()
            {
                return compare_view(&markup, &image_source, state.zoom).into_element();
            }
            if source.get() {
                return source_view(markup).into_element();
            }
            return drawing_view(&markup, state.zoom).into_element();
        }
        if state.streaming {
            let written = state.text.clone();
            return view()
                .flex_1()
                .min_h_0()
                .child(
                    scroll().flex_1().child(
                        text(written)
                            .text_xs()
                            .text_color(move || theme().muted_foreground),
                    ),
                )
                .into_element();
        }
        text("Nothing yet: choose an image and vectorize it.")
            .text_sm()
            .text_color(move || theme().muted_foreground)
            .into_element()
    })
}

/// The source image beside the drawing.
fn compare_view(
    markup: &str,
    source: &crate::store::svg::SourceImage,
    zoom: f32,
) -> impl IntoElement {
    view()
        .flex_1()
        .min_h_0()
        .flex_row()
        .gap_4()
        .child(
            view()
                .flex_1()
                .flex_col()
                .gap_1()
                .items_center()
                .child(
                    text("Image")
                        .text_xs()
                        .text_color(move || theme().muted_foreground),
                )
                .child(
                    image(source.data_url.clone())
                        .w_full()
                        .h(px(360.0 * zoom))
                        .object_fit(ResizeMode::Contain)
                        .rounded(move || theme().radius)
                        .bg(move || theme().muted),
                ),
        )
        .child(
            view()
                .flex_1()
                .flex_col()
                .gap_1()
                .items_center()
                .child(
                    text("SVG")
                        .text_xs()
                        .text_color(move || theme().muted_foreground),
                )
                .child(
                    scroll().flex_1().child(
                        svg(ImageSrc::svg_markup(markup))
                            .w(px(360.0 * zoom))
                            .h(px(360.0 * zoom)),
                    ),
                ),
        )
}

/// The markup as selectable text.
fn source_view(markup: String) -> impl IntoElement {
    view().flex_1().min_h_0().child(
        scroll().flex_1().child(
            text_view()
                .markdown(move || Some(SharedString::from(markup.clone())))
                .selectable(true)
                .gap_1()
                .text_xs()
                .text_color(move || theme().muted_foreground)
                .w_full(),
        ),
    )
}

/// The drawing, centered in a scroll view.
fn drawing_view(markup: &str, zoom: f32) -> impl IntoElement {
    view().flex_1().min_h_0().child(
        scroll().flex_1().child(
            view().w_full().items_center().justify_center().p_4().child(
                svg(ImageSrc::svg_markup(markup))
                    .w(px(720.0 * zoom))
                    .h(px(480.0 * zoom)),
            ),
        ),
    )
}
