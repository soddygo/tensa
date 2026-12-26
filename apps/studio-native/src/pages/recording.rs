//! The recording studio: datasets of clips to say, recorded here with the
//! microphone, exported for training the voice (`LoRA`).

use std::rc::Rc;

use nsh_base::{button, theme};
use nsh_core::{keymap::When, prelude::*};

use crate::{
    audio::playback::Clip,
    store::recording::{self, STYLES, StatusFilter},
    ui::{
        controls::{check_row, ghost_row_button},
        icons::{IconName, Tint, icon},
        palette,
        parts::capitalized,
        playback::audio_controls,
        web::{self, chip},
    },
};

/// The studio, as the web Studio lays it out: the datasets in a toolbar
/// over the one open, its clips in a column at the left and the booth at
/// their right, or the empty studio's word and its way to a first dataset.
pub fn recording_studio() -> impl IntoElement {
    // The web Studio's booth shortcuts, while this page is open: Space
    // records and stops, the arrows move, R replays.
    on_key_with(
        "space",
        KeyOptions {
            when: When::NotEditing,
            ..Default::default()
        },
        |_| booth_toggle_recording(),
    );
    on_key_with(
        "left",
        KeyOptions {
            when: When::NotEditing,
            ..Default::default()
        },
        |_| recording::navigate_clip(-1),
    );
    on_key_with(
        "right",
        KeyOptions {
            when: When::NotEditing,
            ..Default::default()
        },
        |_| recording::navigate_clip(1),
    );
    on_key_with(
        "r",
        KeyOptions {
            when: When::NotEditing,
            ..Default::default()
        },
        |_| recording::replay_clip(),
    );
    recording::load();
    view()
        .flex_1()
        .flex_col()
        .min_h_0()
        .child(toolbar())
        .child(when(
            move || recording::recording().with(|state| state.new_open),
            new_dataset_form,
        ))
        .child(export_note())
        .child(when(
            move || recording::recording().with(|state| state.active_name().is_none()),
            no_dataset,
        ))
        .child(when(
            move || recording::recording().with(|state| state.active_name().is_some()),
            open_dataset,
        ))
}

/// The toolbar over the studio (the web's): the datasets to open, the way
/// to a new one and to drop the open one, and the export at its right.
fn toolbar() -> impl IntoElement {
    // The select is rebuilt only when the list of datasets changes (a name
    // or its figures), not as the page's state moves (a recording's meter,
    // a typed name).
    let listed = move || {
        vec![recording::recording().with(|state| {
            state
                .datasets
                .iter()
                .map(|dataset| format!("{} {}", dataset.name, dataset.figures()))
                .collect::<Vec<_>>()
                .join("\n")
        })]
    };
    view()
        .flex_shrink_0()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_2()
        .px_5()
        .py_2p5()
        .border_b_1()
        .border_b_color(palette::border_page())
        .bg(palette::card())
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(each(listed, Clone::clone, |_, _| dataset_choice()))
                .child(web::card_button(
                    web::Look::Plain,
                    "New Dataset",
                    Some(IconName::Plus),
                    || false,
                    || recording::show_new_form(None),
                ))
                .child(when(
                    move || recording::recording().with(|state| state.active_name().is_some()),
                    delete_button,
                )),
        )
        .child(when(
            move || recording::recording().with(|state| state.active_name().is_some()),
            || {
                web::card_button(
                    web::Look::Fill,
                    "Export 16 kHz LoRA Dataset",
                    Some(IconName::Download),
                    || false,
                    recording::export,
                )
            },
        ))
}

/// The web's `select` of the datasets: each named as it words an option,
/// `My Voice (3/70 · 12s)`; `No datasets yet` with none. Picking one opens
/// it.
fn dataset_choice() -> impl IntoElement {
    let items = recording::recording().with(|state| {
        state
            .datasets
            .iter()
            .map(|dataset| {
                (
                    SharedString::from(dataset.name.clone()),
                    SharedString::from(format!("{} ({})", dataset.title(), dataset.figures())),
                )
            })
            .collect::<Vec<_>>()
    });
    // The web's: the browser's select, its words `font-medium` (`px-2.5
    // py-1.5 text-xs`), as wide as its widest option.
    web::choice_in(
        move || {
            recording::recording().with(|state| {
                state
                    .active_name()
                    .map(|name| SharedString::from(name.to_owned()))
            })
        },
        items,
        "No datasets yet",
        "Dataset",
        |picked: &SharedString| recording::open(picked),
        web::Dress::new(web::Room::Regular, web::Fill::Cream).medium(),
    )
}

/// The red word that drops the open dataset (the web's `Delete`).
fn delete_button() -> impl IntoElement {
    button()
        .on_press(|| {
            let name = recording::recording().with(|state| state.active_name().map(str::to_owned));
            if let Some(name) = name {
                recording::delete_dataset(&name);
            }
        })
        .accessibility_label("Delete the dataset")
        .h(px(32.0))
        .flex_row()
        .items_center()
        .gap_1()
        .rounded(px(8.0))
        .border_1()
        .border_color(palette::danger().opacity(0.3))
        .px_2p5()
        .active(|s| s.bg(palette::danger().opacity(0.1)))
        .child(
            icon()
                .name(IconName::Trash)
                .size(14.0)
                .tint(move || Tint::from(palette::danger())),
        )
        .child(
            text("Delete")
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(palette::danger()),
        )
}

/// The web's row for a new dataset, under the toolbar while it is open: the
/// name (focused as it appears, where "Create First Dataset" puts the
/// caret), whether the curated prompts are seeded, and the way to create it.
fn new_dataset_form() -> impl IntoElement {
    view()
        .flex_shrink_0()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_3()
        .px_5()
        .py_3()
        .border_b_1()
        .border_b_color(palette::border_page())
        .bg(palette::aside())
        .child(
            view().w(px(256.0)).child(
                web::small_field(
                    recording::recording,
                    "Dataset name (e.g. my-podcast-voice)…",
                    false,
                    |state| state.new_name.clone(),
                    |state, value| state.new_name = value,
                )
                .auto_focus(true),
            ),
        )
        // The web's checkbox: whether the 70 curated prompts are seeded.
        .child(check_row(
            "Pre-fill 70 curated bilingual prompts (Natural / Podcast / Energetic / Calm)",
            move || recording::recording().with(|state| state.new_seed),
            move |on| recording::update(move |state| state.new_seed = on),
        ))
        .child(web::card_button(
            web::Look::Fill,
            "Create",
            None,
            || !recording::can_create(),
            || {
                let _ = recording::create();
            },
        ))
}

/// The open dataset: its clips in a 400-point column at the left (the
/// web's aside: the filters, the list, the way to add clips at its foot)
/// and the booth in the rest.
fn open_dataset() -> impl IntoElement {
    view()
        .flex_1()
        .min_h_0()
        .flex_row()
        .child(clip_column())
        .child(booth())
}

/// The web's left column: the chip rows over the list, the list (every clip
/// the filters leave), and `Add Custom Script` at its foot.
fn clip_column() -> impl IntoElement {
    view()
        .w(px(400.0))
        .flex_shrink_0()
        .flex_col()
        .min_h_0()
        .border_r_1()
        .border_r_color(palette::border_page())
        .bg(palette::aside())
        .child(
            view()
                .p_3()
                .border_b_1()
                .border_b_color(palette::border_soft())
                .child(clip_filters()),
        )
        .child(
            scroll()
                .flex_1()
                .min_h_0()
                .p_3()
                .child(view().flex_col().gap_1p5().child(each(
                    move || {
                        recording::recording().with(|state| {
                            state
                                .filtered_clips()
                                .into_iter()
                                .map(|clip| clip.id.clone())
                                .collect::<Vec<_>>()
                        })
                    },
                    Clone::clone,
                    |id, index| clip_row(id, index.get_untracked()),
                ))),
        )
        .child(add_clip_row())
}

/// The web Studio's empty studio: what it is for, and the way to a first
/// dataset (the name field in the row it opens, its caret set).
fn no_dataset() -> impl IntoElement {
    view()
        .flex_1()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_3()
        .p_8()
        .child(
            icon()
                .name(IconName::Layers)
                .size(40.0)
                .tint(move || Tint::from(palette::accent().opacity(0.6))),
        )
        .child(
            text("VoxCPM2 LoRA Recording Studio")
                .text_size(px(20.0))
                .line_height(px(28.0))
                .font_family(crate::ui::parts::SERIF)
                .text_color(move || theme().foreground),
        )
        .child(
            text(
                "Create a recording dataset with 70 curated multi-style prompts, record with live \
                 VU metering & automated audio quality inspection, and export 16 kHz JSONL \
                 directly for LoRA fine-tuning.",
            )
            .text_xs()
            .text_center()
            .max_w(px(420.0))
            .text_color(move || theme().muted_foreground),
        )
        .child(web::accent_button(
            "Create First Dataset",
            Some(IconName::Plus),
            || recording::show_new_form(Some(true)),
            || false,
        ))
}

/// The web Studio's teleprompter booth, at the clips' right: the clip
/// shown with its delivery's tip, the recorder, the saved take with its
/// quality, and the ways on; in a column that scrolls when the window is
/// short.
fn booth() -> impl IntoElement {
    scroll().flex_1().min_w_0().min_h_0().child(
        view()
            .w_full()
            .flex_col()
            .gap_5()
            .p_6()
            // The cards follow the clip shown, and the dataset whose
            // take it is; a meter's tick while recording does not make
            // them again.
            .child(each(
                move || vec![shown_clip()],
                Clone::clone,
                |key, _| booth_cards(key),
            )),
    )
}

/// The booth's clip and its dataset, as one key: two empty names without one.
fn shown_clip() -> (String, String) {
    recording::recording().with(|state| match (state.active_name(), state.booth_clip()) {
        (Some(dataset), Some(clip)) => (dataset.to_owned(), clip.id.clone()),
        _ => (String::new(), String::new()),
    })
}

/// The booth's cards for `key` (its dataset and clip): the prompt card and
/// the recorder, which holds the take's card while there is one. The take
/// is read again as it changes (a new take, a cleared one).
fn booth_cards(key: ReadSignal<(String, String)>) -> impl IntoElement {
    let (dataset, clip_id) = key.get_untracked();
    if clip_id.is_empty() {
        return text("Select a prompt on the left to start recording.")
            .text_xs()
            .text_center()
            .py_12()
            .text_color(move || theme().muted_foreground)
            .into_element();
    }
    let id = Rc::new(clip_id);
    let clip = clip_of(Rc::clone(&id));
    let Some(first) = clip() else {
        return view().into_element();
    };
    let tip = recording::style_tip(&first.style);
    let recorded = {
        let clip = Rc::clone(&clip);
        move || clip().is_some_and(|clip| clip.recorded)
    };
    view()
        .w_full()
        .flex_col()
        .gap_5()
        .child(
            view()
                .w_full()
                .flex_col()
                .gap_3()
                .p_6()
                .rounded(px(16.0))
                .border_1()
                .border_color(move || theme().border)
                .bg(move || theme().card)
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(style_badge(&first.style))
                        .child(
                            text("Shortcuts: Space = Rec/Stop · ←/→ = Prev/Next · R = Replay")
                                .text_size(px(11.0))
                                .font_family(crate::ui::parts::MONO)
                                .text_color(palette::text_muted()),
                        ),
                )
                .child(
                    text(first.text.clone())
                        .text_size(px(24.0))
                        .line_height(px(36.0))
                        .font_family(crate::ui::parts::SERIF)
                        .text_color(move || theme().foreground),
                )
                .child(
                    text(format!("Tip: {tip}"))
                        .text_xs()
                        .text_color(move || theme().muted_foreground),
                ),
        )
        .child(
            view()
                .w_full()
                .flex_col()
                .gap_4()
                .p_5()
                .rounded(px(16.0))
                .border_1()
                .border_color(move || theme().border)
                .bg(move || theme().card)
                // The web's recorder: the record button, its word and
                // bar, the clip badge once one clipped.
                .child(web::mic_recorder(
                    move || recording::recording().with(|state| state.meter),
                    "Record Clip (Space)",
                    "Stop & Inspect (Space)",
                    booth_toggle_recording,
                ))
                .child(when(recorded, {
                    let url = recording::take_url(&dataset, &id);
                    move || take_card(Rc::clone(&id), url.clone())
                }))
                .child(booth_ways()),
        )
        .into_element()
}

/// The clip of the open dataset with `id`, read again as its take changes.
fn clip_of(id: Rc<String>) -> Rc<dyn Fn() -> Option<crate::api::speech::DatasetClip>> {
    Rc::new(move || {
        recording::recording().with(|state| {
            state
                .active
                .as_ref()
                .and_then(|dataset| dataset.clips.iter().find(|clip| clip.id == id.as_str()))
                .cloned()
        })
    })
}

/// Space: recording, or stopping and saving.
fn booth_toggle_recording() {
    if recording::recording().with(recording::RecordingState::recording) {
        recording::stop_recording();
    } else if let Some(clip) =
        recording::recording().with(|state| state.booth_clip().map(|clip| clip.id.clone()))
    {
        recording::start_recording(&clip);
    }
}

/// The web's pill over the prompt: its delivery, capitalized.
fn style_badge(style: &str) -> impl IntoElement {
    let style = capitalized(style);
    view()
        .px_3()
        .py_0p5()
        .rounded(px(999.0))
        .bg(palette::accent().opacity(0.15))
        .child(
            text(style)
                .text_xs()
                .font_family(crate::ui::parts::MONO)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette::accent_deep()),
        )
}

/// A saved take: its quality and what it measured, the player, and a way to
/// clear it; read again as the take changes (a new take, a cleared one).
fn take_card(id: Rc<String>, url: String) -> impl IntoElement {
    let clip = clip_of(Rc::clone(&id));
    // What the system's media controls call the take: the words read.
    let read = clip().map_or_else(String::new, |clip| clip.text);
    let good: Rc<dyn Fn() -> bool> = Rc::new({
        let clip = Rc::clone(&clip);
        move || {
            clip().is_some_and(|clip| {
                clip.metrics
                    .is_some_and(|metrics| metrics.quality == "good")
            })
        }
    });
    let quality = {
        let clip = Rc::clone(&clip);
        move || {
            clip().map_or_else(String::new, |clip| {
                clip.metrics
                    .filter(|metrics| !metrics.quality.is_empty())
                    .map_or_else(|| "recorded".to_owned(), |metrics| metrics.quality)
            })
        }
    };
    let measured = {
        let clip = Rc::clone(&clip);
        move || {
            clip().and_then(|clip| clip.metrics).map(|metrics| {
                format!(
                    "{:.2}s · {} Hz · Peak {:.1} dBFS · RMS {:.1} dBFS",
                    metrics.duration_secs, metrics.sample_rate, metrics.peak_dbfs, metrics.rms_dbfs
                )
            })
        }
    };
    let good_fill = Rc::clone(&good);
    let good_text = Rc::clone(&good);
    view()
        .flex_col()
        .gap_2p5()
        .p_3p5()
        .rounded(px(12.0))
        .border_1()
        .border_color(palette::border_soft())
        .bg(palette::inner())
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    view()
                        .px_2p5()
                        .py_0p5()
                        .rounded(px(999.0))
                        .bg(move || {
                            if good_fill() {
                                palette::ok().opacity(0.15)
                            } else {
                                amber().opacity(0.15)
                            }
                        })
                        .child(
                            text(move || format!("Quality: {}", quality()))
                                .text_size(px(11.0))
                                .font_family(crate::ui::parts::MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(move || {
                                    if good_text() {
                                        palette::ok()
                                    } else {
                                        amber_text()
                                    }
                                }),
                        ),
                )
                // The measures beside the quality, once the take has any.
                .child(
                    text(move || measured().unwrap_or_default())
                        .text_size(px(11.0))
                        .font_family(crate::ui::parts::MONO)
                        .text_color(palette::text_muted()),
                ),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                // The web's `<audio controls>`: play, seek, and the time.
                .child(audio_controls(Clip::new(format!("take-{id}"), url, read)))
                .child(web::card_button(
                    web::Look::Danger,
                    "Clear Take",
                    None,
                    || false,
                    move || recording::clear_take(&id),
                )),
        )
}

/// Amber as the web Studio's `amber-500` on a wash of itself (a take not
/// graded good).
fn amber() -> AdaptiveColor {
    AdaptiveColor::rgb(0x00F5_9E0B, 0x00FB_BF24)
}

/// Amber as the web Studio's `amber-700` / `amber-300` words.
fn amber_text() -> AdaptiveColor {
    AdaptiveColor::rgb(0x00B4_5309, 0x00FB_BF24)
}

/// The ways on, and whether a saved take replays and moves the booth by
/// itself.
fn booth_ways() -> impl IntoElement {
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_3()
        .pt_3()
        .border_t_1()
        .border_t_color(palette::border_soft())
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(web::card_button(
                    web::Look::Plain,
                    "← Prev",
                    None,
                    || false,
                    || recording::navigate_clip(-1),
                ))
                .child(web::card_button(
                    web::Look::Tint,
                    "Next Unrecorded",
                    None,
                    || false,
                    recording::jump_next_unrecorded,
                ))
                .child(web::card_button(
                    web::Look::Plain,
                    "Next →",
                    None,
                    || false,
                    || recording::navigate_clip(1),
                )),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_4()
                .child(check_row(
                    "Auto-replay",
                    move || recording::recording().with(|state| state.auto_replay),
                    |_| recording::toggle_auto_replay(),
                ))
                .child(check_row(
                    "Auto-advance",
                    move || recording::recording().with(|state| state.auto_advance),
                    |_| recording::toggle_auto_advance(),
                )),
        )
}

/// A clip of the list, the `index`-th shown: its number, its delivery, its
/// take's quality, its text, and a way to drop it.
fn clip_row(id: ReadSignal<String>, index: usize) -> impl IntoElement {
    let clip = move || {
        recording::recording().with(|state| {
            state.active.as_ref().and_then(|dataset| {
                dataset
                    .clips
                    .iter()
                    .find(|clip| clip.id == id.get())
                    .cloned()
            })
        })
    };
    // The row shows the clip; the booth records it. Chosen, the row is tinted.
    let shown = move || {
        recording::recording()
            .with(|state| state.booth_clip().is_some_and(|shown| shown.id == id.get()))
    };
    let number = index + 1;
    view()
        .flex_row()
        .items_start()
        .gap_2()
        .px_2p5()
        .py_2()
        .rounded(px(12.0))
        .border_1()
        .border_color(move || {
            if shown() {
                palette::accent()
            } else {
                palette::border()
            }
        })
        .style_when(shown, |style| style.bg(palette::accent().opacity(0.12)))
        .child(
            button()
                .on_press(move || recording::select_clip(&id.get_untracked()))
                .accessibility_label(move || {
                    SharedString::from(clip().map_or_default(|clip| clip.text))
                })
                .flex_1()
                .min_w_0()
                .flex_col()
                .items_start()
                .gap_1()
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_1p5()
                        .child(
                            text(format!("#{number}"))
                                .text_size(px(10.0))
                                .font_family(crate::ui::parts::MONO)
                                .text_color(palette::text_muted()),
                        )
                        .child(when(
                            move || clip().is_some(),
                            move || {
                                let style = capitalized(&clip().map_or_default(|clip| clip.style));
                                view()
                                    .px_1p5()
                                    .py_0p5()
                                    .rounded(px(4.0))
                                    .bg(palette::track())
                                    .child(
                                        text(style)
                                            .text_size(px(10.0))
                                            .text_color(palette::text_body()),
                                    )
                            },
                        ))
                        .child(when(
                            move || clip().is_some(),
                            move || quality_badge(clip).into_element(),
                        )),
                )
                .child(
                    text(move || clip().map_or_default(|clip| clip.text))
                        .text_size(px(11.0))
                        .number_of_lines(2)
                        .text_color(move || theme().foreground),
                ),
        )
        .child(ghost_row_button(
            IconName::Trash,
            "Delete the clip",
            move || {
                recording::delete_clip(&id.get_untracked());
            },
        ))
}

/// The web's chip rows over the clip list: the styles, then the statuses.
fn clip_filters() -> impl IntoElement {
    let chosen = |id: &'static str| recording::recording().with(|state| state.style_filter == id);
    let status_chosen =
        |it: StatusFilter| recording::recording().with(|state| state.status_filter == it);
    view()
        .flex_col()
        .gap_1()
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_1()
                .children(recording::STYLE_FILTERS.iter().map(|(id, label)| {
                    let id = *id;
                    chip(
                        label,
                        move || chosen(id),
                        move || recording::filter_style(id),
                    )
                })),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_1()
                .children(status_chips(status_chosen)),
        )
}

/// The status chips: each pressed shows the takes of its filter.
fn status_chips(
    status_chosen: impl Fn(StatusFilter) -> bool + Copy + 'static,
) -> impl Iterator<Item = impl IntoElement> {
    StatusFilter::ALL.into_iter().map(move |it| {
        let press = move || recording::filter_status(it);
        chip(it.label(), move || status_chosen(it), press)
    })
}

/// The web's badge for a clip: its take's quality, green when `good` and
/// amber otherwise (`recorded` when the server graded it nothing), and
/// `pending` grey without a take. It reads the clip as it is now, so a take
/// recorded, recorded again or cleared shows at once.
fn quality_badge(
    clip: impl Fn() -> Option<crate::api::speech::DatasetClip> + Copy + 'static,
) -> impl IntoElement {
    let recorded = move || clip().is_some_and(|clip| clip.recorded);
    let good = move || {
        clip().is_some_and(|clip| {
            clip.recorded
                && clip
                    .metrics
                    .is_some_and(|metrics| metrics.quality == "good")
        })
    };
    let word = move || {
        clip().map_or_else(String::new, |clip| {
            if clip.recorded {
                let graded = clip
                    .metrics
                    .map_or_else(String::new, |metrics| metrics.quality);
                if graded.is_empty() {
                    "recorded".to_owned()
                } else {
                    graded
                }
            } else {
                "pending".to_owned()
            }
        })
    };
    view()
        .px_1p5()
        .py_0p5()
        .rounded(px(4.0))
        .bg(move || {
            if recorded() {
                if good() {
                    palette::ok().opacity(0.15)
                } else {
                    amber().opacity(0.15)
                }
            } else {
                palette::card()
            }
        })
        .child(
            text(word)
                .text_size(px(10.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || {
                    if recorded() {
                        if good() { palette::ok() } else { amber_text() }
                    } else {
                        palette::text_muted()
                    }
                }),
        )
}

/// What exporting gave, once it did, with the web's Copy Path beside it.
fn export_note() -> impl IntoElement {
    when(
        move || recording::recording().with(|state| state.exported.is_some()),
        || {
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .px_3()
                .py_2()
                .border_b_1()
                .border_b_color(palette::ok().opacity(0.3))
                .bg(palette::ok().opacity(0.1))
                .child(
                    text(move || {
                        recording::recording().with(|state| {
                            state.exported.as_ref().map_or_else(String::new, |export| {
                                format!(
                                    "Exported {} clips ({} train / {} val · {:.1}s) to {}",
                                    export.total_exported,
                                    export.train_clips,
                                    export.val_clips,
                                    export.total_duration_secs,
                                    export.export_dir
                                )
                            })
                        })
                    })
                    .text_xs()
                    .text_color(move || theme().foreground),
                )
                // The web's Copy Path: the export's folder, to the clipboard.
                .child(web::compact_button(
                    web::Look::Plain,
                    "Copy Path",
                    None,
                    || false,
                    recording::copy_export_dir,
                ))
        },
    )
}

/// The web's "Add Custom Script": the text of the next clips in its
/// delivery, and the button that adds them.
fn add_clip_row() -> impl IntoElement {
    let style = STYLES
        .iter()
        .map(|(value, label)| (SharedString::from(*value), SharedString::from(*label)))
        .collect::<Vec<_>>();
    view()
        .flex_col()
        .gap_2()
        .flex_shrink_0()
        .p_3()
        .border_t_1()
        .border_t_color(palette::border_soft())
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    text("Add Custom Script")
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || theme().foreground),
                )
                .child(web::small_choice(
                    move || {
                        let chosen = recording::recording().with(|state| state.style.clone());
                        Some(SharedString::from(chosen))
                    },
                    style,
                    "",
                    "Delivery",
                    |picked: &SharedString| recording::pick_style(picked),
                )),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_1p5()
                // The web's is a one-line field: lines pasted into it come
                // out as one, and the server splits the text.
                .child(view().flex_1().min_w_0().child(web::small_field(
                    recording::recording,
                    "Paste lines (auto-splits by punctuation)…",
                    false,
                    |state| state.new_text.clone(),
                    |state, value| state.new_text = value,
                )))
                .child(web::card_button(
                    web::Look::Fill,
                    "Add",
                    None,
                    move || {
                        recording::recording().with(|state| {
                            state.active_name().is_none() || state.new_text.trim().is_empty()
                        })
                    },
                    || {
                        let _ = recording::add_clips();
                    },
                )),
        )
}
