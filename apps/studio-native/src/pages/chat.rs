//! The Chat page: the conversation, a reply streaming in as Markdown, and the
//! composer. Return sends; Shift+Return adds a line.

use nsh_base::{MarkdownOptions, TextViewCodeAction, text_view, theme};
use nsh_core::{
    element::{SubmitBehavior, input},
    prelude::*,
};

use crate::{
    api::anthropic::Role,
    store::{self, ChatItem, chat},
    ui::{controls::icon_button, icons::IconName},
};

/// The page.
pub fn chat_page() -> impl IntoElement {
    let draft = signal(String::new());
    let scroller = element_ref();
    // The newest text stays in view while a reply streams.
    effect(move || {
        let _ = chat().with(|chat| {
            chat.items
                .last()
                .map(|item| (item.content.len(), item.reasoning.len()))
        });
        scroller.scroll_to_end(false);
    });
    view()
        .flex_1()
        .flex_col()
        .min_h_0()
        .child(
            scroll().element_ref(&scroller).flex_1().child(
                view()
                    .flex_col()
                    .gap_3()
                    .p_4()
                    .child(when(
                        move || chat().with(|chat| chat.items.is_empty()),
                        empty_state,
                    ))
                    .child(each(
                        move || {
                            chat().with(|chat| {
                                chat.items.iter().map(|item| item.id).collect::<Vec<_>>()
                            })
                        },
                        |id| *id,
                        |id, _| message_row(id),
                    )),
            ),
        )
        .child(composer(draft))
}

fn empty_state() -> impl IntoElement {
    view()
        .flex_1()
        .items_center()
        .justify_center()
        .py_16()
        .child(
            text("Message the model. Return sends; Shift+Return adds a line.")
                .text_sm()
                .text_color(move || theme().muted_foreground),
        )
}

fn message_row(id: ReadSignal<u64>) -> impl IntoElement {
    let item = computed(move || {
        chat().with(|chat| chat.items.iter().find(|item| item.id == id.get()).cloned())
    });
    let is_user = move || item.with(|item| is_user(item.as_ref()));
    view()
        .flex_col()
        .gap_1()
        .items_start()
        .style_when(is_user, Styled::items_end)
        .child(when(
            move || item.with(|item| item.as_ref().is_some_and(|item| !item.reasoning.is_empty())),
            move || reasoning(item),
        ))
        .child(when(
            move || item.with(|item| item.as_ref().is_some_and(|item| !item.content.is_empty())),
            move || body(item),
        ))
        .child(when(
            move || item.with(|item| item.as_ref().is_some_and(|item| item.error.is_some())),
            move || error_note(item),
        ))
}

fn is_user(item: Option<&ChatItem>) -> bool {
    item.is_some_and(|item| item.role == Role::User)
}

fn body(item: Memo<Option<ChatItem>>) -> impl IntoElement {
    let is_user = move || item.with(|item| is_user(item.as_ref()));
    when(is_user, move || user_bubble(item)).otherwise(move || reply(item))
}

fn user_bubble(item: Memo<Option<ChatItem>>) -> impl IntoElement {
    view()
        .px_3()
        .py_2()
        .rounded(px(14.0))
        .bg(move || theme().primary.opacity(0.15))
        .child(
            text(move || {
                item.with(|item| item.as_ref().map_or_default(|item| item.content.clone()))
            })
            .text_size(px(15.0))
            .line_height(px(22.0))
            .text_color(move || theme().foreground),
        )
}

/// The reply's Markdown, read as streaming while the reply arrives: only the
/// block being written is made again.
fn reply(item: Memo<Option<ChatItem>>) -> impl IntoElement {
    text_view()
        .markdown(move || {
            item.with(|item| {
                item.as_ref()
                    .map(|item| SharedString::from(item.content.clone()))
            })
        })
        .options(move || MarkdownOptions {
            streaming: item.with(|item| {
                item.as_ref()
                    .is_some_and(|item| chat().with(|chat| chat.streaming == Some(item.id)))
            }),
            ..MarkdownOptions::default()
        })
        .selectable(true)
        .code_block_actions(vec![
            TextViewCodeAction::new("copy").with_label("Copy code"),
        ])
        .gap_3()
        .text_size(px(15.0))
        .line_height(px(22.0))
        .text_color(move || theme().foreground)
}

fn reasoning(item: Memo<Option<ChatItem>>) -> impl IntoElement {
    view()
        .px_3()
        .py_2()
        .rounded(px(10.0))
        .bg(move || theme().muted)
        .child(
            text(move || {
                item.with(|item| {
                    let reasoning = item.as_ref().map_or("", |item| item.reasoning.as_str());
                    let thinking = if chat().with(|chat| chat.streaming.is_some()) {
                        "Thinking…"
                    } else {
                        "Thought"
                    };
                    format!("{thinking}\n{reasoning}")
                })
            })
            .text_xs()
            .line_height(px(17.0))
            .text_color(move || theme().muted_foreground),
        )
}

fn error_note(item: Memo<Option<ChatItem>>) -> impl IntoElement {
    view()
        .px_3()
        .py_2()
        .rounded(px(10.0))
        .bg(move || theme().destructive.opacity(0.1))
        .child(
            text(move || {
                item.with(|item| {
                    item.as_ref()
                        .and_then(|item| item.error.clone())
                        .unwrap_or_default()
                })
            })
            .text_xs()
            .text_color(move || theme().destructive),
        )
}

fn composer(draft: Signal<String>) -> impl IntoElement {
    let streaming = move || chat().with(|chat| chat.streaming.is_some());
    view()
        .flex_row()
        .items_end()
        .gap_2()
        .p_3()
        .border_t_1()
        .border_t_color(move || theme().border)
        .bg(move || theme().background)
        .child(
            input()
                .multiline(true)
                .submit_behavior(SubmitBehavior::Submit)
                .value(move || draft.get())
                .on_change(move |text: &str| draft.set(text.to_owned()))
                .on_submit(move |_: &str| submit(draft))
                .placeholder("Message the model…")
                .flex_1()
                .min_h(px(44.0))
                .px_3()
                .py_2()
                .rounded(move || theme().radius)
                .border_1()
                .border_color(move || theme().input)
                .bg(move || theme().card)
                .text_size(px(14.0))
                .text_color(move || theme().foreground),
        )
        .child(
            when(streaming, || {
                icon_button(IconName::Square, "Stop", store::stop, || false)
            })
            .otherwise(move || {
                icon_button(
                    IconName::ArrowUp,
                    "Send",
                    move || submit(draft),
                    move || draft.with(|draft| draft.trim().is_empty()),
                )
            }),
        )
}

fn submit(draft: Signal<String>) {
    if store::send(&draft.get_untracked()) {
        draft.set(String::new());
    }
}
