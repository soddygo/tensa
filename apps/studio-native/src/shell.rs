//! The shell: the rail of tabs on the left, the telemetry bar on top with the
//! user, and the selected page between them (the web Studio's `StudioShell`).
//! A page, once opened, stays mounted and is only hidden, so a reply
//! streaming in it is not cut by switching away.

use nsh_base::{button, dialog, menu, menu_item, menu_separator, theme};
use nsh_core::prelude::*;

use crate::{
    api::dto::{ModelState, format_bytes},
    pages::{
        asr::asr_page, chat::chat_page, kids::kids_page, music::music_page, runtime::runtime_page,
        speech::speech_page, svg::svg_page, video::video_page,
    },
    store::{self, Tab, active_job_count, active_user},
    ui::{
        controls::{
            avatar, avatar_tint, field, ghost_icon_button, ghost_row_button, menu_entry,
            menu_heading, primary_button,
        },
        icons::{IconName, Tint, icon},
        parts::{Tone, pill},
    },
};

/// The whole surface under the window's title bar.
pub fn shell() -> impl IntoElement {
    let new_user_open = signal(false);
    let rename_open = signal(false);
    view()
        .flex_row()
        .flex_1()
        .child(rail())
        .child(
            view()
                .flex_1()
                .flex_col()
                .child(header(new_user_open, rename_open))
                .child(notice_banner())
                .child(pages()),
        )
        .child(when(new_user_open, move || new_user_dialog(new_user_open)))
        .child(when(rename_open, move || rename_user_dialog(rename_open)))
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

fn header(new_user_open: Signal<bool>, rename_open: Signal<bool>) -> impl IntoElement {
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
                .child(brand())
                .child(device_label())
                .child(memory_pill())
                .child(model_pills())
                .child(jobs_pill()),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_3()
                .child(stream_pill())
                .child(user_menu(new_user_open, rename_open)),
        )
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

fn device_label() -> impl IntoElement {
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
    .text_color(move || theme().foreground)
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
                    .map(|model| {
                        (
                            model.descriptor.id.clone(),
                            model.state,
                            model.pinned,
                        )
                    })
                    .collect::<Vec<_>>()
            })
        },
        |(id, _, _)| id.clone(),
        |model, _| {
            let tone = move || match model.with(|(_, state, _)| *state) {
                ModelState::Ready => Tone::Accent,
                _ => Tone::Neutral,
            };
            view()
                .flex_row()
                .items_center()
                .gap_1()
                .child(pill(
                    move || {
                        model.with(|(id, state, pinned)| {
                            let pins = if *pinned { " · pin" } else { "" };
                            format!("{id} · {}{pins}", state.label())
                        })
                    },
                    tone,
                ))
                .child(when(
                    move || model.with(|(_, state, _)| *state == ModelState::Ready),
                    move || {
                        let id = model.with(|(id, _, _)| id.clone());
                        ghost_row_button(IconName::Power, "Unload the model", move || {
                            store::unload_model(Some(&id));
                        })
                    },
                ))
        },
    ))
}

fn jobs_pill() -> impl IntoElement {
    when(
        move || store::jobs().with(|jobs| active_job_count(jobs)) > 0,
        move || {
            pill(
                move || {
                    format!(
                        "{} jobs running",
                        store::jobs().with(|jobs| active_job_count(jobs))
                    )
                },
                || Tone::Neutral,
            )
        },
    )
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

fn user_menu(new_user_open: Signal<bool>, rename_open: Signal<bool>) -> impl IntoElement {
    let name = signal(active_user().map_or_else(|| "Studio".to_owned(), |user| user.name));
    let color = active_user().map_or_else(
        || theme().primary,
        |user| AdaptiveColor::from(avatar_tint(&user.avatar_color).light),
    );
    menu()
        .offset(px(4.0))
        .popup_style(|s| {
            s.p_1()
                .rounded_lg()
                .border_1()
                .border_color(move || theme().border)
                .bg(move || theme().popover)
                .shadow_md()
        })
        .trigger(
            button()
                .accessibility_label("Users")
                .px_1p5()
                .py_1()
                .rounded(move || theme().radius)
                .active(|s| s.bg(move || theme().accent))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(avatar(color, name)),
                ),
        )
        .child(menu_heading("Switch user"))
        .child(each(
            || {
                store::users()
                    .with(|users| users.iter().map(|user| user.id.clone()).collect::<Vec<_>>())
            },
            Clone::clone,
            |id, _| {
                let user = move || {
                    store::users()
                        .with(|users| users.iter().find(|user| user.id == id.get()).cloned())
                };
                let dot = move || {
                    user().map_or(AdaptiveColor::TRANSPARENT, |user| {
                        AdaptiveColor::from(avatar_tint(&user.avatar_color).light)
                    })
                };
                menu_item()
                    .on_select(move || {
                        if let Some(user) = user() {
                            store::select_user(&user);
                        }
                    })
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .hover(|s| s.bg(move || theme().accent))
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(view().size(px(10.0)).rounded(px(5.0)).bg(dot))
                            .child(text(move || user().map_or_default(|user| user.name)).text_sm()),
                    )
            },
        ))
        .child(
            menu_separator()
                .h(px(1.0))
                .my_1()
                .bg(move || theme().border),
        )
        .child(menu_entry("New user…", move || new_user_open.set(true)))
        .child(menu_entry("Rename user…", move || rename_open.set(true)))
        .child(menu_entry("Delete user", || {
            if let Some(user) = active_user() {
                store::delete_user(&user.id);
            }
        }))
}

fn new_user_dialog(open: Signal<bool>) -> impl IntoElement {
    let name = signal(String::new());
    let create = move || {
        if store::create_user(&name.get_untracked()) {
            open.set(false);
        }
    };
    dialog()
        .presentation(ModalPresentation::FormSheet)
        .on_cancel(move || open.set(false))
        .w(px(400.0))
        .p_6()
        .gap_4()
        .rounded(move || theme().radius)
        .bg(move || theme().background)
        .child(
            text("New user")
                .text_lg()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || theme().foreground),
        )
        .child(field("Name", name))
        .child(
            view()
                .flex_row()
                .gap_2()
                .justify_end()
                .child(primary_button("Create", create)),
        )
}

fn rename_user_dialog(open: Signal<bool>) -> impl IntoElement {
    let draft = signal(active_user().map_or_else(String::new, |user| user.name));
    dialog()
        .presentation(ModalPresentation::FormSheet)
        .on_cancel(move || open.set(false))
        .w(px(400.0))
        .p_6()
        .gap_4()
        .rounded(move || theme().radius)
        .bg(move || theme().background)
        .child(
            text("Rename user")
                .text_lg()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || theme().foreground),
        )
        .child(field("Name", draft))
        .child(
            view()
                .flex_row()
                .gap_2()
                .justify_end()
                .child(primary_button("Save", move || {
                    if let Some(user) = active_user() {
                        store::rename_user(&user.id, &draft.get_untracked());
                    }
                    open.set(false);
                })),
        )
}

fn notice_banner() -> impl IntoElement {
    when(
        move || store::notice().with(Option::is_some),
        move || {
            let notice = store::notice();
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .px_4()
                .py_2()
                .bg(move || theme().destructive.opacity(0.1))
                .child(
                    text(move || notice.with(|notice| notice.clone().unwrap_or_default()))
                        .text_xs()
                        .flex_1()
                        .text_color(move || theme().destructive),
                )
                .child(ghost_icon_button(IconName::Square, "Dismiss", move || {
                    store::notice().set(None);
                }))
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
            move || store::mounted().with(|mounted| mounted.has(Tab::Speech)),
            || page(Tab::Speech, speech_page()),
        ))
        .child(when(
            move || store::mounted().with(|mounted| mounted.has(Tab::Transcribe)),
            || page(Tab::Transcribe, asr_page()),
        ))
        .child(when(
            move || store::mounted().with(|mounted| mounted.has(Tab::Music)),
            || page(Tab::Music, music_page()),
        ))
        .child(when(
            move || store::mounted().with(|mounted| mounted.has(Tab::Video)),
            || page(Tab::Video, video_page()),
        ))
        .child(when(
            move || store::mounted().with(|mounted| mounted.has(Tab::Svg)),
            || page(Tab::Svg, svg_page()),
        ))
        .child(when(
            move || store::mounted().with(|mounted| mounted.has(Tab::Kids)),
            || page(Tab::Kids, kids_page()),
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
