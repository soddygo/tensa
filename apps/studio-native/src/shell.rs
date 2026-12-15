//! The shell: the rail of tabs on the left, the telemetry bar on top, and the
//! selected page between them (the web Studio's `StudioShell`). A page, once
//! opened, stays mounted and is only hidden, so a reply streaming in it is
//! not cut by switching away.

use nsh_base::{button, theme};
use nsh_core::prelude::*;

use crate::{
    api::dto::{ModelState, format_bytes},
    pages::{chat::chat_page, runtime::runtime_page},
    store::{self, Tab},
    ui::{
        controls::ghost_icon_button,
        icons::{IconName, Tint, icon},
        parts::{Tone, pill},
    },
};

/// The whole surface under the window's title bar.
pub fn shell() -> impl IntoElement {
    view()
        .flex_row()
        .flex_1()
        .child(rail())
        .child(view().flex_1().flex_col().child(header()).child(pages()))
}

fn rail() -> impl IntoElement {
    view()
        .w(px(68.0))
        .flex_col()
        .items_center()
        .py_3()
        .gap_2()
        .bg(move || theme().secondary)
        .border_r_1()
        .border_r_color(move || theme().border)
        .child(logo())
        .child(
            view()
                .flex_1()
                .flex_col()
                .items_center()
                .gap_1()
                .children(Tab::ALL.into_iter().map(rail_item)),
        )
        .child(ghost_icon_button(
            IconName::Moon,
            "Toggle light or dark theme",
            store::toggle_appearance,
        ))
}

fn logo() -> impl IntoElement {
    view()
        .size(px(40.0))
        .items_center()
        .justify_center()
        .rounded(px(12.0))
        .bg(move || theme().primary)
        .child(
            text("T")
                .text_size(px(20.0))
                .font_weight(FontWeight::BOLD)
                .text_color(move || theme().primary_foreground),
        )
}

fn rail_item(tab: Tab) -> impl IntoElement {
    let selected = move || store::tab().with(|current| *current == tab);
    let foreground = move || {
        if selected() {
            theme().primary
        } else {
            theme().muted_foreground
        }
    };
    button()
        .disabled(move || !tab.available())
        .disabled_style(|s| s.opacity(0.35))
        .on_press(move || store::select(tab))
        .w(px(52.0))
        .flex_col()
        .items_center()
        .justify_center()
        .py_2()
        .gap_1()
        .rounded(move || theme().radius)
        .active(|s| s.opacity(0.7))
        .style_when(selected, |s| s.bg(theme().primary.opacity(0.15)))
        .accessibility_label(tab.label())
        .child(
            icon()
                .name(icon_for(tab))
                .size(18.0)
                .tint(move || Tint::from(foreground())),
        )
        .child(text(tab.label()).text_xs().text_color(foreground))
}

fn icon_for(tab: Tab) -> IconName {
    match tab {
        Tab::Chat => IconName::Chat,
        Tab::Speech => IconName::AudioLines,
        Tab::Transcribe => IconName::Mic,
        Tab::Music => IconName::Music,
        Tab::Video => IconName::Film,
        Tab::Svg => IconName::Shapes,
        Tab::Kids => IconName::Sparkles,
        Tab::Runtime => IconName::Cpu,
    }
}

fn header() -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .h(px(44.0))
        .px_4()
        .gap_3()
        .border_b_1()
        .border_b_color(move || theme().border)
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_3()
                .min_w_0()
                .child(brand())
                .child(device_pill())
                .child(memory_pill())
                .child(model_pills()),
        )
        .child(stream_pill())
}

fn brand() -> impl IntoElement {
    view()
        .flex_row()
        .items_baseline()
        .gap_1()
        .child(
            text("Tensa")
                .text_size(px(13.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || theme().foreground),
        )
        .child(
            text("Studio")
                .text_xs()
                .text_color(move || theme().muted_foreground),
        )
}

fn device_pill() -> impl IntoElement {
    view().flex_row().items_center().gap_2().child(
        text(move || {
            store::runtime().with(|state| {
                state.status.as_ref().map_or_else(
                    || "no server".to_owned(),
                    |status| status.device_name.clone(),
                )
            })
        })
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(move || theme().foreground),
    )
}

fn memory_pill() -> impl IntoElement {
    pill(
        move || {
            store::runtime().with(|state| {
                state.status.as_ref().map_or_else(String::new, |status| {
                    format!(
                        "{} / {}",
                        format_bytes(status.device_allocated_bytes),
                        format_bytes(status.memory_budget_bytes)
                    )
                })
            })
        },
        || Tone::Neutral,
    )
}

fn model_pills() -> impl IntoElement {
    view().flex_row().items_center().gap_1().child(each(
        || {
            store::runtime().with(|state| {
                store::resident_models(state)
                    .into_iter()
                    .map(|model| (model.descriptor.id.clone(), model.state))
                    .collect::<Vec<_>>()
            })
        },
        |(id, _)| id.clone(),
        |model, _| {
            let tone = move || match model.with(|(_, state)| *state) {
                ModelState::Ready => Tone::Accent,
                _ => Tone::Neutral,
            };
            pill(
                move || model.with(|(id, state)| format!("{id} · {}", state.label())),
                tone,
            )
        },
    ))
}

fn stream_pill() -> impl IntoElement {
    pill(
        move || {
            store::runtime()
                .with(|state| state.stream.label())
                .to_owned()
        },
        move || match store::runtime().with(|state| state.stream) {
            store::StreamState::Live => Tone::Accent,
            store::StreamState::Failed => Tone::Danger,
            store::StreamState::Connecting | store::StreamState::Reconnecting => Tone::Neutral,
        },
    )
}

fn pages() -> impl IntoElement {
    view()
        .flex_1()
        .flex_col()
        .min_h_0()
        .child(when(
            move || store::mounted().with(|mounted| mounted.has(Tab::Chat)),
            || page(Tab::Chat, chat_page()),
        ))
        .child(when(
            move || store::mounted().with(|mounted| mounted.has(Tab::Runtime)),
            || page(Tab::Runtime, runtime_page()),
        ))
}

fn page(tab: Tab, content: impl IntoElement) -> impl IntoElement {
    view()
        .flex_1()
        .flex_col()
        .min_h_0()
        .style_when(
            move || store::tab().with(|current| *current != tab),
            Styled::hidden,
        )
        .child(content)
}
