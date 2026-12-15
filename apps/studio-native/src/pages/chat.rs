//! The Chat page: the list of conversations, the one shown with its reply
//! streaming in as Markdown, the composer, and the settings. Return sends;
//! Shift+Return adds a line.

use std::{rc::Rc, time::Duration};

use nsh_base::{
    MarkdownOptions, TextViewCodeAction, alert_dialog, button, dialog, text_view, theme,
};
use nsh_core::{
    element::{ImageSrc, SubmitBehavior, input},
    prelude::*,
};

use crate::{
    api::dto::{self, ApiMode, ChatMessage, Role},
    store::{self, active_conversation, chat},
    ui::{
        controls::{
            choice, choice_field, field, ghost_icon_button, ghost_row_button, icon_button,
            primary_button, secondary_button, toggle_field,
        },
        icons::IconName,
    },
};

/// The page.
pub fn chat_page() -> impl IntoElement {
    let settings_open = signal(false);
    let rename_target = signal(None::<String>);
    let sidebar_open = signal(true);
    view()
        .flex_row()
        .flex_1()
        .min_h_0()
        .child(when(sidebar_open, move || sidebar(rename_target)))
        .child(
            view()
                .flex_1()
                .flex_col()
                .min_h_0()
                .child(when(
                    move || chat().with(|chat| chat.active.is_none()),
                    no_conversation,
                ))
                .child(when(
                    move || chat().with(|chat| chat.active.is_some()),
                    move || conversation(settings_open, rename_target, sidebar_open),
                )),
        )
        .child(when(settings_open, move || settings_dialog(settings_open)))
        .child(each(
            move || rename_target.with(|target| target.clone().into_iter().collect::<Vec<_>>()),
            Clone::clone,
            move |target, _| rename_dialog(target, rename_target),
        ))
}

// --- The sidebar -------------------------------------------------------------

fn sidebar(rename_target: Signal<Option<String>>) -> impl IntoElement {
    view()
        .w(px(236.0))
        .flex_col()
        .gap_2()
        .p_2()
        .bg(move || theme().secondary)
        .border_r_1()
        .border_r_color(move || theme().border)
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .px_1()
                .child(
                    text("Conversations")
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().muted_foreground),
                )
                .child(ghost_icon_button(
                    IconName::Plus,
                    "New conversation",
                    store::new_conversation,
                )),
        )
        .child(
            scroll()
                .flex_1()
                .child(view().flex_col().gap_1().child(each(
                    || {
                        chat().with(|chat| {
                            chat.conversations
                                .iter()
                                .map(|conversation| conversation.id.clone())
                                .collect::<Vec<_>>()
                        })
                    },
                    Clone::clone,
                    move |id, _| conversation_row(id, rename_target),
                ))),
        )
        .child(when(
            move || chat().with(|chat| !chat.persistent && chat.error.is_some()),
            || {
                view().p_2().child(
                    text(
                        "The server could not be asked for conversations; they stay in this \
                         window.",
                    )
                    .text_xs()
                    .text_color(move || theme().destructive),
                )
            },
        ))
}

fn conversation_row(
    id: ReadSignal<String>,
    rename_target: Signal<Option<String>>,
) -> impl IntoElement {
    let conversation = computed(move || {
        chat().with(|chat| {
            chat.conversations
                .iter()
                .find(|conversation| conversation.id == id.get())
                .cloned()
        })
    });
    let selected = move || chat().with(|chat| chat.active.as_deref() == Some(id.get().as_str()));
    let streaming = move || {
        chat().with(|chat| {
            chat.streaming
                .iter()
                .any(|streaming| *streaming == id.get())
        })
    };
    let title = move || {
        conversation.with(|conversation| {
            conversation
                .as_ref()
                .map_or_default(|conversation| conversation.title.clone())
        })
    };
    let time_ago = move || {
        conversation.with(|conversation| {
            conversation.as_ref().map_or_default(|conversation| {
                dto::format_time_ago(conversation.updated_at, dto::unix_millis().cast_signed())
            })
        })
    };
    view()
        .flex_row()
        .items_center()
        .gap_1()
        .child(
            button()
                .on_press(move || store::select_conversation(&id.get_untracked()))
                .flex_1()
                .px_2()
                .py_2()
                .rounded(move || theme().radius)
                .active(|s| s.opacity(0.7))
                .style_when(selected, |s| s.bg(theme().accent))
                .accessibility_label(move || SharedString::from(title()))
                .child(
                    view()
                        .flex_col()
                        .gap_0p5()
                        .items_start()
                        .child(
                            text(title)
                                .text_sm()
                                .number_of_lines(1)
                                .text_color(move || theme().foreground),
                        )
                        .child(
                            text(move || {
                                if streaming() {
                                    "streaming…".to_owned()
                                } else {
                                    time_ago()
                                }
                            })
                            .text_xs()
                            .text_color(move || {
                                if streaming() {
                                    theme().primary
                                } else {
                                    theme().muted_foreground
                                }
                            }),
                        ),
                ),
        )
        .child(ghost_row_button(
            IconName::Trash,
            "Delete conversation",
            move || confirm_delete(&id.get_untracked(), rename_target),
        ))
}

/// Asks first; a deleted conversation cannot be brought back.
fn confirm_delete(id: &str, rename_target: Signal<Option<String>>) {
    let id = id.to_owned();
    drop(spawn(async move {
        let answer = alert_dialog()
            .title("Delete this conversation?")
            .description("Its messages are removed from the server as well.")
            .cancel("cancel", "Cancel")
            .destructive("delete", "Delete")
            .show()
            .await;
        if matches!(answer, Ok(answer) if answer.action.as_deref() == Some("delete")) {
            rename_target.set(None);
            store::delete_conversation(&id);
        }
    }));
}

fn rename_dialog(
    target: ReadSignal<String>,
    rename_target: Signal<Option<String>>,
) -> impl IntoElement {
    let title = target.with(|target| {
        chat().with(|chat| {
            chat.conversations
                .iter()
                .find(|conversation| conversation.id == *target)
                .map_or_else(String::new, |conversation| conversation.title.clone())
        })
    });
    let draft = signal(title);
    dialog()
        .presentation(ModalPresentation::FormSheet)
        .on_cancel(move || rename_target.set(None))
        .w(px(420.0))
        .p_6()
        .gap_4()
        .rounded(move || theme().radius)
        .bg(move || theme().background)
        .child(
            text("Rename conversation")
                .text_lg()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || theme().foreground),
        )
        .child(field("Title", draft))
        .child(
            view()
                .flex_row()
                .gap_2()
                .justify_end()
                .child(secondary_button("Cancel", move || rename_target.set(None)))
                .child(primary_button("Save", move || {
                    let id = target.get_untracked();
                    store::rename_conversation(&id, &draft.get_untracked());
                    rename_target.set(None);
                })),
        )
}

// --- The conversation --------------------------------------------------------

fn conversation(
    settings_open: Signal<bool>,
    rename_target: Signal<Option<String>>,
    sidebar_open: Signal<bool>,
) -> impl IntoElement {
    let draft = signal(String::new());
    let scroller = element_ref();
    let active = computed(move || chat().with(|chat| active_conversation(chat).cloned()));
    // The newest text stays in view while a reply streams.
    effect(move || {
        let _ = active.with(|conversation| {
            conversation
                .as_ref()
                .map(|conversation| (conversation.messages.len(), conversation.updated_at))
        });
        let _ = chat().with(|chat| chat.streaming.len());
        scroller.scroll_to_end(false);
    });
    view()
        .flex_1()
        .flex_col()
        .min_h_0()
        .child(header_row(
            active,
            settings_open,
            rename_target,
            sidebar_open,
        ))
        .child(
            scroll().element_ref(&scroller).flex_1().child(
                view()
                    .flex_col()
                    .gap_3()
                    .p_4()
                    .child(when(
                        move || {
                            active.with(|conversation| {
                                conversation
                                    .as_ref()
                                    .is_none_or(|conversation| conversation.messages.is_empty())
                            })
                        },
                        empty_conversation,
                    ))
                    .child(each(
                        move || {
                            active.with(|conversation| {
                                conversation.as_ref().map_or_default(|conversation| {
                                    conversation
                                        .messages
                                        .iter()
                                        .map(|message| message.id.clone())
                                        .collect::<Vec<String>>()
                                })
                            })
                        },
                        Clone::clone,
                        move |id, _| message_row(active, id),
                    )),
            ),
        )
        .child(composer(draft, active))
}

fn no_conversation() -> impl IntoElement {
    view()
        .flex_1()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_3()
        .child(
            text("No conversation open")
                .text_lg()
                .text_color(move || theme().muted_foreground),
        )
        .child(primary_button("New conversation", store::new_conversation))
}

/// What to start with: a label and the prompt it sends (the web Studio's
/// starters).
const STARTER_PROMPTS: [(&str, &str); 4] = [
    (
        "Write safe Rust",
        "Write a lock-free SPSC ring buffer in safe Rust with clear doc comments and a unit test.",
    ),
    (
        "Step-by-step reasoning",
        "A snail climbs 3m up a 10m well each day and slides down 2m each night. On which day \
         does it reach the top? Explain clearly.",
    ),
    (
        "Architecture analysis",
        "Compare DeltaNet linear attention vs sparse QSA attention for 128K context inference on \
         Apple Silicon unified memory.",
    ),
    (
        "Protocol comparison",
        "Compare Anthropic Messages API, OpenAI Chat Completions, and OpenAI Responses API in a \
         concise Markdown table.",
    ),
];

fn empty_conversation() -> impl IntoElement {
    view()
        .flex_col()
        .gap_4()
        .items_center()
        .py_12()
        .child(
            text("Message the model. Return sends; Shift+Return adds a line.")
                .text_sm()
                .text_color(move || theme().muted_foreground),
        )
        .child(
            view()
                .flex_col()
                .gap_2()
                .w(px(640.0))
                .children(STARTER_PROMPTS.map(|(label, prompt)| {
                    button()
                        .on_press(move || {
                            let _ = store::send(prompt);
                        })
                        .accessibility_label(label)
                        .flex_col()
                        .items_start()
                        .gap_1()
                        .w_full()
                        .px_3()
                        .py_2()
                        .rounded(px(12.0))
                        .border_1()
                        .border_color(move || theme().border)
                        .bg(move || theme().card)
                        .hover(|s| s.border_color(move || theme().primary))
                        .child(
                            text(label)
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(move || theme().foreground),
                        )
                        .child(
                            text(prompt)
                                .text_xs()
                                .number_of_lines(2)
                                .text_color(move || theme().muted_foreground),
                        )
                })),
        )
}

fn header_row(
    active: Memo<Option<dto::Conversation>>,
    settings_open: Signal<bool>,
    rename_target: Signal<Option<String>>,
    sidebar_open: Signal<bool>,
) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .h(px(48.0))
        .px_4()
        .border_b_1()
        .border_b_color(move || theme().border)
        .child(ghost_icon_button(
            IconName::Chat,
            "Toggle the sidebar",
            move || {
                sidebar_open.update(|open| *open = !*open);
            },
        ))
        .child(
            view()
                .flex_1()
                .flex_row()
                .items_center()
                .gap_1()
                .child(title(active))
                .child(rename_button(active, rename_target)),
        )
        .child(model_choice(active))
        .child(mode_choice(active))
        .child(fork_button(active))
        .child(ghost_icon_button(
            IconName::Sliders,
            "Settings",
            move || settings_open.set(true),
        ))
}

fn title(active: Memo<Option<dto::Conversation>>) -> impl IntoElement {
    text(move || {
        active.with(|conversation| {
            conversation
                .as_ref()
                .map_or_default(|conversation| conversation.title.clone())
        })
    })
    .text_sm()
    .font_weight(FontWeight::SEMIBOLD)
    .number_of_lines(1)
    .text_color(move || theme().foreground)
}

fn rename_button(
    active: Memo<Option<dto::Conversation>>,
    rename_target: Signal<Option<String>>,
) -> impl IntoElement {
    ghost_icon_button(IconName::Pencil, "Rename conversation", move || {
        rename_target.set(Some(active.with(|conversation| {
            conversation
                .as_ref()
                .map_or_default(|conversation| conversation.id.clone())
        })));
    })
}

/// The conversation's model alias, among the server's.
fn model_choice(active: Memo<Option<dto::Conversation>>) -> impl IntoElement {
    choice(
        move || {
            active.with(|conversation| {
                conversation
                    .as_ref()
                    .map(|conversation| SharedString::from(conversation.model.clone()))
            })
        },
        store::models().with(|models| {
            models
                .iter()
                .map(|model| (model.id.clone().into(), model.id.clone().into()))
                .collect::<Vec<_>>()
        }),
        "Model",
        "Model",
        move |picked: &SharedString| {
            let id = active.with(|conversation| {
                conversation
                    .as_ref()
                    .map_or_default(|conversation| conversation.id.clone())
            });
            store::set_conversation_mode(&id, Some(picked.to_string()), None);
        },
    )
}

/// The conversation's protocol, among the server's three.
fn mode_choice(active: Memo<Option<dto::Conversation>>) -> impl IntoElement {
    choice(
        move || {
            active.with(|conversation| {
                conversation
                    .as_ref()
                    .map(|conversation| SharedString::from(conversation.api_mode.label()))
            })
        },
        ApiMode::ALL
            .iter()
            .map(|mode| {
                (
                    mode.label().to_owned().into(),
                    mode.label().to_owned().into(),
                )
            })
            .collect(),
        "Protocol",
        "Protocol",
        move |picked: &SharedString| {
            let next = ApiMode::ALL
                .into_iter()
                .find(|mode| mode.label() == picked.as_str());
            let id = active.with(|conversation| {
                conversation
                    .as_ref()
                    .map_or_default(|conversation| conversation.id.clone())
            });
            if let Some(next) = next {
                store::set_conversation_mode(&id, None, Some(next));
            }
        },
    )
}

/// Forks the conversation from its last saved state, when it has one.
fn fork_button(active: Memo<Option<dto::Conversation>>) -> impl IntoElement {
    let can_fork = move || {
        active.with(|conversation| {
            conversation.as_ref().is_some_and(|conversation| {
                conversation.messages.iter().any(|message| {
                    message
                        .stats
                        .as_ref()
                        .is_some_and(|stats| stats.state_id.is_some())
                })
            })
        })
    };
    button()
        .on_press(move || {
            let id = active.with(|conversation| {
                conversation
                    .as_ref()
                    .map_or_default(|conversation| conversation.id.clone())
            });
            store::fork_conversation(&id);
        })
        .disabled(move || !can_fork())
        .disabled_style(|s| s.opacity(0.35))
        .accessibility_label("Fork from the last saved state")
        .px_2()
        .child(
            text("Fork")
                .text_sm()
                .text_color(move || theme().muted_foreground),
        )
}

fn message_row(
    conversation: Memo<Option<dto::Conversation>>,
    id: ReadSignal<String>,
) -> impl IntoElement {
    let message = computed(move || {
        conversation.with(|conversation| {
            conversation.as_ref().and_then(|conversation| {
                conversation
                    .messages
                    .iter()
                    .find(|message| message.id == id.get())
                    .cloned()
            })
        })
    });
    let streaming = move || {
        conversation.with(|conversation| {
            conversation.as_ref().is_some_and(|conversation| {
                chat().with(|chat| {
                    chat.streaming
                        .iter()
                        .any(|streaming| streaming == &conversation.id)
                }) && conversation
                    .messages
                    .last()
                    .is_some_and(|last| last.id == id.get())
            })
        })
    };
    let is_user = move || {
        message.with(|message| {
            message
                .as_ref()
                .is_some_and(|message| message.role == Role::User)
        })
    };
    view()
        .flex_col()
        .gap_1()
        .items_start()
        .style_when(is_user, Styled::items_end)
        .child(when(
            move || {
                message.with(|message| {
                    message
                        .as_ref()
                        .is_some_and(|message| !message.reasoning.is_empty())
                })
            },
            move || reasoning(message, streaming),
        ))
        .child(when(
            move || {
                message.with(|message| {
                    message
                        .as_ref()
                        .is_some_and(|message| !message.content.is_empty())
                })
            },
            move || {
                if is_user() {
                    user_bubble(message).into_element()
                } else {
                    reply(message, streaming).into_element()
                }
            },
        ))
        .child(when(
            move || {
                message.with(|message| {
                    message.as_ref().is_some_and(|message| {
                        message.role == Role::Assistant
                            && !streaming()
                            && artifact_of(&message.content).is_some()
                    })
                })
            },
            move || artifact_preview(message),
        ))
        .child(when(
            move || {
                message.with(|message| {
                    message
                        .as_ref()
                        .is_some_and(|message| message.error.is_some())
                })
            },
            move || error_note(message),
        ))
        .child(when(
            move || {
                message.with(|message| {
                    message
                        .as_ref()
                        .is_some_and(|message| message.role == Role::Assistant && !streaming())
                })
            },
            move || actions(message, streaming),
        ))
}

/// What a reply's code holds that the app can show: a page or a drawing.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Artifact {
    /// HTML, shown in a web view.
    Html(String),
    /// SVG markup, drawn as the Studio's icon engine draws it.
    Svg(String),
}

impl Artifact {
    /// The word its button names it by.
    fn label(&self) -> &'static str {
        match self {
            Artifact::Html(_) => "HTML",
            Artifact::Svg(_) => "SVG",
        }
    }
}

/// The first complete fenced `html` or `svg` block of `content`, when the
/// reply has one.
fn artifact_of(content: &str) -> Option<Artifact> {
    let mut lines = content.lines();
    while let Some(line) = lines.next() {
        let Some(info) = line.strip_prefix("```") else {
            continue;
        };
        let language = info.trim().to_ascii_lowercase();
        let mut body = String::new();
        let mut closed = false;
        for inner in lines.by_ref() {
            if inner.trim() == "```" {
                closed = true;
                break;
            }
            body.push_str(inner);
            body.push('\n');
        }
        if !closed {
            return None;
        }
        match language.as_str() {
            "html" | "htm" => return Some(Artifact::Html(body)),
            "svg" => return Some(Artifact::Svg(body)),
            _ => {}
        }
    }
    None
}

/// The preview of the page or drawing a reply wrote, shown on request: the
/// web Studio opens an iframe; here a web view for HTML and the SVG engine
/// for drawings.
fn artifact_preview(message: Memo<Option<ChatMessage>>) -> impl IntoElement {
    let open = signal(false);
    let artifact = computed(move || {
        message.with(|message| {
            message
                .as_ref()
                .and_then(|message| artifact_of(&message.content))
        })
    });
    view()
        .flex_col()
        .items_start()
        .gap_2()
        .max_w(px(760.0))
        .child(
            button()
                .on_press(move || open.update(|value| *value = !*value))
                .px_3()
                .py_1p5()
                .rounded(px(10.0))
                .bg(move || theme().muted)
                .accessibility_label("Toggle the artifact preview")
                .child(
                    text(move || {
                        let what = artifact.with(|artifact| {
                            artifact
                                .as_ref()
                                .map_or_else(String::new, |a| a.label().to_owned())
                        });
                        if open.get() {
                            format!("Hide the {what} preview")
                        } else {
                            format!("Preview the {what}")
                        }
                    })
                    .text_xs()
                    .text_color(move || theme().muted_foreground),
                ),
        )
        .child(when(open, move || {
            dynamic(move || match artifact.get() {
                Some(Artifact::Html(html)) => view()
                    .w_full()
                    .rounded(move || theme().radius)
                    .overflow_hidden()
                    .border_1()
                    .border_color(move || theme().border)
                    .child(web_view_html(html, None).w_full().h(px(360.0)))
                    .into_element(),
                Some(Artifact::Svg(markup)) => view()
                    .w_full()
                    .rounded(move || theme().radius)
                    .border_1()
                    .border_color(move || theme().border)
                    .p_3()
                    .bg(move || theme().card)
                    .child(svg(ImageSrc::svg_markup(&markup)).w_full().h(px(360.0)))
                    .into_element(),
                None => view().into_element(),
            })
        }))
}

fn user_bubble(message: Memo<Option<ChatMessage>>) -> impl IntoElement {
    view()
        .px_3()
        .py_2()
        .rounded(px(14.0))
        .bg(move || theme().primary.opacity(0.15))
        .child(
            text(move || {
                message.with(|message| {
                    message
                        .as_ref()
                        .map_or_default(|message| message.content.clone())
                })
            })
            .text_size(px(15.0))
            .line_height(px(22.0))
            .text_color(move || theme().foreground),
        )
}

/// The reply's Markdown, read as streaming while the reply arrives: only the
/// block being written is made again.
fn reply(
    message: Memo<Option<ChatMessage>>,
    streaming: impl Fn() -> bool + 'static,
) -> impl IntoElement {
    text_view()
        .markdown(move || {
            message.with(|message| {
                message
                    .as_ref()
                    .map(|message| SharedString::from(message.content.clone()))
            })
        })
        .options(move || MarkdownOptions {
            streaming: streaming(),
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
        .max_w(px(760.0))
}

fn reasoning(
    message: Memo<Option<ChatMessage>>,
    streaming: impl Fn() -> bool + 'static,
) -> impl IntoElement {
    let open = signal(true);
    view()
        .flex_col()
        .items_start()
        .gap_1()
        .max_w(px(760.0))
        .child(
            button()
                .on_press(move || open.update(|open| *open = !*open))
                .px_3()
                .py_1p5()
                .rounded(px(10.0))
                .bg(move || theme().muted)
                .accessibility_label("Toggle the thinking process")
                .child(
                    text(move || {
                        let thinking = if streaming() {
                            "Thinking…"
                        } else {
                            "Thought"
                        };
                        let duration = message.with(|message| {
                            message
                                .as_ref()
                                .and_then(|message| message.stats.as_ref())
                                .and_then(|stats| stats.thinking_duration_ms)
                                .map_or_else(String::new, |ms| format!(" for {:.1}s", ms / 1000.0))
                        });
                        format!("{thinking}{duration}")
                    })
                    .text_xs()
                    .text_color(move || theme().muted_foreground),
                ),
        )
        .child(when(open, move || {
            view()
                .px_3()
                .py_2()
                .rounded(px(10.0))
                .bg(move || theme().muted)
                .child(
                    text(move || {
                        message.with(|message| {
                            message
                                .as_ref()
                                .map_or_default(|message| message.reasoning.clone())
                        })
                    })
                    .text_xs()
                    .line_height(px(17.0))
                    .text_color(move || theme().muted_foreground),
                )
        }))
}

fn error_note(message: Memo<Option<ChatMessage>>) -> impl IntoElement {
    view()
        .px_3()
        .py_2()
        .rounded(px(10.0))
        .bg(move || theme().destructive.opacity(0.1))
        .child(
            text(move || {
                message.with(|message| {
                    message
                        .as_ref()
                        .and_then(|message| message.error.clone())
                        .unwrap_or_default()
                })
            })
            .text_xs()
            .text_color(move || theme().destructive),
        )
}

/// Under a finished reply: copy it, and what it cost.
fn actions(
    message: Memo<Option<ChatMessage>>,
    streaming: impl Fn() -> bool + 'static,
) -> impl IntoElement {
    let copied = signal(false);
    let streaming = Rc::new(streaming);
    let is_last = move || {
        let id = message.with(|message| message.as_ref().map(|message| message.id.clone()));
        chat().with(|chat| {
            active_conversation(chat)
                .and_then(|conversation| conversation.messages.last())
                .is_some_and(|last| Some(&last.id) == id.as_ref())
        })
    };
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(ghost_row_button(IconName::Copy, "Copy reply", move || {
            let text = message.with(|message| {
                message
                    .as_ref()
                    .map_or_default(|message| message.content.clone())
            });
            copied.set(true);
            drop(set_timeout(Duration::from_millis(1500), move || {
                copied.set(false);
            }));
            drop(spawn(async move {
                set_clipboard_text(text).await;
            }));
        }))
        .child(when(copied, || {
            text("Copied")
                .text_xs()
                .text_color(move || theme().muted_foreground)
        }))
        .child({
            let streaming = streaming.clone();
            when(
                move || is_last() && !streaming(),
                move || {
                    ghost_row_button(IconName::Refresh, "Retry the reply", move || {
                        let conversation_id = chat().with(|chat| chat.active.clone());
                        if let Some(conversation_id) = conversation_id {
                            let _ = store::retry_last(&conversation_id);
                        }
                    })
                },
            )
        })
        .child(when(
            move || !streaming(),
            move || {
                text(move || {
                    message.with(|message| {
                        message
                            .as_ref()
                            .and_then(|message| message.stats.as_ref())
                            .map_or_default(stats_line)
                    })
                })
                .text_xs()
                .text_color(move || theme().muted_foreground)
            },
        ))
}

/// `42 tok/s · 1.2 s to first token · 96 tokens · end_turn`.
#[must_use]
pub fn stats_line(stats: &dto::MessageStats) -> String {
    let mut parts = vec![
        format!("{:.0} tok/s", stats.tok_per_sec),
        format!("{:.1} s to first token", stats.ttft_ms / 1000.0),
        format!("{} tokens", stats.completion_tokens),
    ];
    if let Some(reason) = &stats.finish_reason {
        parts.push(reason.clone());
    }
    parts.join(" · ")
}

fn composer(draft: Signal<String>, active: Memo<Option<dto::Conversation>>) -> impl IntoElement {
    let streaming = move || {
        active.with(|conversation| {
            conversation.as_ref().is_some_and(|conversation| {
                chat().with(|chat| {
                    chat.streaming
                        .iter()
                        .any(|streaming| streaming == &conversation.id)
                })
            })
        })
    };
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
                icon_button(IconName::Square, "Stop", || store::stop(None), || false)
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

// --- The settings ------------------------------------------------------------

/// What the settings dialog edits, applied on Save.
#[derive(Clone, Copy)]
struct SettingsDraft {
    max_tokens: Signal<String>,
    temperature: Signal<String>,
    top_p: Signal<String>,
    presence_penalty: Signal<String>,
    frequency_penalty: Signal<String>,
    effort: Signal<Option<SharedString>>,
    system_prompt: Signal<String>,
    save_state: Signal<bool>,
    json_schema: Signal<bool>,
    json_schema_text: Signal<String>,
    server: Signal<String>,
    api_key: Signal<String>,
    error: Signal<Option<String>>,
}

impl SettingsDraft {
    /// The settings and the server as they are.
    fn new() -> Self {
        let settings = store::settings().get_untracked();
        let config = store::config().get_untracked();
        Self {
            max_tokens: signal(settings.max_tokens.to_string()),
            temperature: signal(settings.temperature.to_string()),
            top_p: signal(settings.top_p.to_string()),
            presence_penalty: signal(settings.presence_penalty.to_string()),
            frequency_penalty: signal(settings.frequency_penalty.to_string()),
            effort: signal(Some(SharedString::from(settings.reasoning_effort.label()))),
            system_prompt: signal(settings.system_prompt),
            save_state: signal(settings.save_state),
            json_schema: signal(settings.json_schema_enabled),
            json_schema_text: signal(settings.json_schema_text),
            server: signal(config.base_url),
            api_key: signal(config.api_key),
            error: signal(None),
        }
    }

    /// Puts every parameter back to its default, keeping the server and the
    /// key, as the web Studio's reset does.
    fn reset(&self) {
        let defaults = dto::ChatSettings::default();
        self.max_tokens.set(defaults.max_tokens.to_string());
        self.temperature.set(defaults.temperature.to_string());
        self.top_p.set(defaults.top_p.to_string());
        self.presence_penalty
            .set(defaults.presence_penalty.to_string());
        self.frequency_penalty
            .set(defaults.frequency_penalty.to_string());
        self.effort
            .set(Some(SharedString::from(defaults.reasoning_effort.label())));
        self.system_prompt.set(defaults.system_prompt);
        self.save_state.set(defaults.save_state);
        self.json_schema.set(defaults.json_schema_enabled);
        self.json_schema_text.set(defaults.json_schema_text);
        self.error.set(None);
    }

    /// Applies the draft; a number that is not one keeps the dialog open and
    /// says so.
    fn save(&self) -> Result<(), String> {
        let parsed = (
            self.max_tokens.get_untracked().trim().parse::<u32>(),
            self.temperature.get_untracked().trim().parse::<f64>(),
            self.top_p.get_untracked().trim().parse::<f64>(),
            self.presence_penalty.get_untracked().trim().parse::<f64>(),
            self.frequency_penalty.get_untracked().trim().parse::<f64>(),
        );
        let (
            Ok(max_tokens),
            Ok(temperature),
            Ok(top_p),
            Ok(presence_penalty),
            Ok(frequency_penalty),
        ) = parsed
        else {
            return Err(
                "Max tokens is a whole number; the temperature, top p and the penalties are \
                 numbers."
                    .to_owned(),
            );
        };
        let json_schema = self.json_schema.get_untracked();
        let json_schema_text = self.json_schema_text.get_untracked();
        if json_schema
            && !json_schema_text.trim().is_empty()
            && serde_json::from_str::<serde_json::Value>(&json_schema_text).is_err()
        {
            return Err("The JSON schema is not valid JSON.".to_owned());
        }
        let effort = self
            .effort
            .get_untracked()
            .and_then(|picked| {
                dto::ReasoningEffort::ALL
                    .into_iter()
                    .find(|effort| effort.label() == picked.as_str())
            })
            .unwrap_or_default();
        let system_prompt = self.system_prompt.get_untracked();
        let save_state = self.save_state.get_untracked();
        store::update_settings(move |settings| {
            settings.max_tokens = max_tokens;
            settings.temperature = temperature;
            settings.top_p = top_p;
            settings.presence_penalty = presence_penalty;
            settings.frequency_penalty = frequency_penalty;
            settings.reasoning_effort = effort;
            settings.system_prompt = system_prompt;
            settings.save_state = save_state;
            settings.json_schema_enabled = json_schema;
            settings.json_schema_text = json_schema_text;
        });
        store::set_server(&self.server.get_untracked(), &self.api_key.get_untracked());
        Ok(())
    }

    /// The form's fields.
    fn form(&self) -> impl IntoElement {
        let effort = self.effort;
        let system_prompt = self.system_prompt;
        let save_state = self.save_state;
        let server = self.server;
        let api_key = self.api_key;
        let max_tokens = self.max_tokens;
        let temperature = self.temperature;
        let top_p = self.top_p;
        let presence_penalty = self.presence_penalty;
        let frequency_penalty = self.frequency_penalty;
        let json_schema = self.json_schema;
        let json_schema_text = self.json_schema_text;
        view()
            .flex_col()
            .gap_3()
            .child(
                view()
                    .flex_row()
                    .gap_3()
                    .items_start()
                    .child(
                        view()
                            .flex_1()
                            .child(field("Max tokens", max_tokens))
                            .child(token_presets(max_tokens)),
                    )
                    .child(view().flex_1().child(field("Temperature", temperature)))
                    .child(view().flex_1().child(field("Top p", top_p))),
            )
            .child(choice_field(
                "Reasoning effort",
                move || effort.get(),
                dto::ReasoningEffort::ALL
                    .iter()
                    .map(|effort| {
                        (
                            effort.label().to_owned().into(),
                            effort.label().to_owned().into(),
                        )
                    })
                    .collect(),
                "Reasoning",
                move |picked: &SharedString| effort.set(Some(picked.clone())),
            ))
            .child(
                view()
                    .flex_row()
                    .gap_3()
                    .items_start()
                    .child(
                        view()
                            .flex_1()
                            .child(field("Presence penalty", presence_penalty)),
                    )
                    .child(
                        view()
                            .flex_1()
                            .child(field("Frequency penalty", frequency_penalty)),
                    ),
            )
            .child(field("System prompt", system_prompt))
            .child(toggle_field(
                "Ask for a JSON schema (the reply follows it)",
                move || json_schema.get(),
                move |next| json_schema.set(next),
            ))
            .child(when(
                move || json_schema.get(),
                move || {
                    view()
                        .flex_col()
                        .gap_1()
                        .child(schema_presets(json_schema_text))
                        .child(field("JSON schema", json_schema_text))
                },
            ))
            .child(toggle_field(
                "Save a state per reply (lets a conversation fork)",
                move || save_state.get(),
                move |next| save_state.set(next),
            ))
            .child(field("Server", server))
            .child(field("API key (stays on this device)", api_key))
    }
}

/// The 8K, 32K, 64K and 128K buttons under Max tokens.
fn token_presets(max_tokens: Signal<String>) -> impl IntoElement {
    view().flex_row().gap_1().mt_1().children(
        [
            (8_192, "8K"),
            (32_768, "32K"),
            (65_536, "64K"),
            (131_072, "128K"),
        ]
        .into_iter()
        .map(move |(value, label)| {
            let current =
                move || max_tokens.with(|text| text.trim().parse::<u32>().ok() == Some(value));
            button()
                .on_press(move || max_tokens.set(value.to_string()))
                .accessibility_label(format!("Set max tokens to {label}"))
                .px_2()
                .py_1()
                .rounded(px(8.0))
                .style_when(current, |style| style.bg(theme().primary.opacity(0.15)))
                .active(|s| s.bg(move || theme().accent))
                .child(
                    text(label)
                        .text_xs()
                        .text_color(move || theme().muted_foreground),
                )
        }),
    )
}

/// The two schema presets the web Studio offers.
fn schema_presets(json_schema_text: Signal<String>) -> impl IntoElement {
    view()
        .flex_row()
        .gap_1()
        .children(dto::SCHEMA_PRESETS.into_iter().map(|(label, schema)| {
            button()
                .on_press(move || json_schema_text.set(schema.to_owned()))
                .accessibility_label(format!("Use the {label} schema"))
                .px_2()
                .py_1()
                .rounded(px(8.0))
                .bg(move || theme().accent)
                .active(|s| s.bg(move || theme().muted))
                .child(
                    text(label)
                        .text_xs()
                        .text_color(move || theme().muted_foreground),
                )
        }))
}

fn settings_dialog(open: Signal<bool>) -> impl IntoElement {
    let draft = SettingsDraft::new();
    let error = draft.error;
    dialog()
        .presentation(ModalPresentation::FormSheet)
        .on_cancel(move || open.set(false))
        .w(px(520.0))
        .max_h(px(720.0))
        .p_6()
        .gap_4()
        .rounded(move || theme().radius)
        .bg(move || theme().background)
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    text("Settings")
                        .text_lg()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                )
                .child(ghost_icon_button(
                    IconName::Refresh,
                    "Reset the parameters to defaults",
                    move || draft.reset(),
                )),
        )
        .child(scroll().flex_col().child(draft.form()))
        .child(when(
            move || error.with(Option::is_some),
            move || {
                text(move || error.get().unwrap_or_default())
                    .text_xs()
                    .text_color(move || theme().destructive)
            },
        ))
        .child(
            view()
                .flex_row()
                .gap_2()
                .justify_end()
                .child(secondary_button("Cancel", move || open.set(false)))
                .child(primary_button("Save", move || match draft.save() {
                    Ok(()) => open.set(false),
                    Err(message) => error.set(Some(message)),
                })),
        )
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn test_should_find_the_first_previewable_block_of_a_reply() {
        let html = "Here it is:\n\n```html\n<h1>Hi</h1>\n```\n\nAnd more.";
        assert_eq!(
            artifact_of(html),
            Some(Artifact::Html("<h1>Hi</h1>\n".to_owned()))
        );
        let svg = "```svg\n<svg><circle r=\"1\"/></svg>\n```";
        assert_eq!(
            artifact_of(svg),
            Some(Artifact::Svg("<svg><circle r=\"1\"/></svg>\n".to_owned()))
        );
        let rust = "```rust\nfn main() {}\n```";
        assert_eq!(artifact_of(rust), None);
        // An unclosed block is still being written: nothing to show yet.
        let unclosed = "```html\n<div>";
        assert_eq!(artifact_of(unclosed), None);
        assert_eq!(artifact_of("plain words, no code"), None);
    }

    #[test]
    fn test_should_describe_what_a_reply_cost() {
        let stats: dto::MessageStats = serde_json::from_str(
            r#"{"ttftMs":1200.0,"tokPerSec":42.4,"promptTokens":10,"cachedTokens":0,"completionTokens":96,"finishReason":"end_turn"}"#,
        )
        .unwrap();
        assert_eq!(
            stats_line(&stats),
            "42 tok/s · 1.2 s to first token · 96 tokens · end_turn"
        );
    }
}
