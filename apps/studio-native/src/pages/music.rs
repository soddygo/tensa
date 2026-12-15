//! The Music page: what to make and how, on the left; the song made last and
//! the library, to play and keep, on the right.

use nsh_base::theme;
use nsh_core::prelude::*;

use crate::{
    api::media::MusicMode,
    store::music::{self, MusicState},
    ui::{
        controls::{
            choice_field, ghost_icon_button, ghost_row_button, primary_button, secondary_button,
            toggle_field,
        },
        form::{bound_area, bound_field},
        icons::IconName,
        parts::{Tone, clock, job_progress, pill, time_ago},
        playback::{play_button, progress_of},
    },
};

/// The page.
pub fn music_page() -> impl IntoElement {
    music::load();
    view()
        .flex_1()
        .flex_row()
        .min_h_0()
        .gap_4()
        .p_5()
        .child(form())
        .child(
            view()
                .flex_1()
                .flex_col()
                .gap_4()
                .min_h_0()
                .child(latest())
                .child(library()),
        )
}

// --- The form ----------------------------------------------------------------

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
            text("Make music")
                .text_lg()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || theme().foreground),
        )
        .child(category_choice())
        .child(preset_choice())
        .child(bound_field(
            music::music,
            "What it is about",
            |state| state.prompt.clone(),
            |state, value| state.prompt = value,
        ))
        .child(toggle_field(
            "With lyrics",
            || music::music().with(|state| state.with_lyrics),
            |on| music::update(move |state| state.with_lyrics = on),
        ))
        .child(when(
            move || music::music().with(|state| state.with_lyrics),
            || {
                bound_area(
                    music::music,
                    "Lyrics",
                    90.0,
                    |state| state.lyrics.clone(),
                    |state, value| state.lyrics = value,
                )
            },
        ))
        .child(settings_row())
        .child(mode_choice())
        .child(toggle_field(
            "Write ABC notation",
            || music::music().with(|state| state.use_abc),
            |on| music::update(move |state| state.use_abc = on),
        ))
        .child(when(
            move || music::music().with(|state| state.error.is_some()),
            || {
                text(move || music::music().with(|state| state.error.clone().unwrap_or_default()))
                    .text_xs()
                    .text_color(move || theme().destructive)
            },
        ))
        .child(job_progress(
            move || music::music().with(|state| state.job.clone()),
            300.0,
        ))
        .child(
            when(
                move || music::music().with(MusicState::busy),
                || secondary_button("Cancel", music::cancel).into_element(),
            )
            .otherwise(|| {
                primary_button("Generate", || {
                    let _ = music::generate();
                })
                .into_element()
            }),
        )
        .child(secondary_button(
            "Copy the tensa command",
            music::copy_command,
        ))
}

/// The preset to start from, among the server's (rebuilt when they arrive).
/// Seconds, tempo and seed, side by side.
fn settings_row() -> impl IntoElement {
    view()
        .flex_row()
        .gap_3()
        .items_start()
        .child(view().flex_1().child(bound_field(
            music::music,
            "Seconds",
            |state| state.duration_secs.to_string(),
            |state, value| {
                if let Ok(seconds) = value.trim().parse::<u16>()
                    && (4..=240).contains(&seconds)
                {
                    state.duration_secs = seconds;
                }
            },
        )))
        .child(view().flex_1().child(bound_field(
            music::music,
            "BPM",
            |state| state.bpm.clone(),
            |state, value| state.bpm = value,
        )))
        .child(view().flex_1().child(bound_field(
            music::music,
            "Seed",
            |state| state.seed.clone(),
            |state, value| state.seed = value,
        )))
        .child(view().pt(px(20.0)).child(ghost_icon_button(
            IconName::Refresh,
            "Pick another seed",
            music::randomize_seed,
        )))
}

/// The preset to start from, among those of the category chosen.
fn preset_choice() -> impl IntoElement {
    dynamic(move || {
        let all = music::presets().get();
        let category = music::music().get().category;
        let items: Vec<(SharedString, SharedString)> =
            music::visible_presets(&all, category.as_deref())
                .into_iter()
                .map(|preset| {
                    (
                        SharedString::from(preset.id),
                        SharedString::from(preset.label),
                    )
                })
                .collect();
        choice_field(
            "Preset",
            move || {
                music::music().with(|state| {
                    state.preset.as_ref().map(|id| {
                        SharedString::from(
                            music::presets()
                                .get_untracked()
                                .into_iter()
                                .find(|preset| &preset.id == id)
                                .map_or_else(|| id.clone(), |preset| preset.label),
                        )
                    })
                })
            },
            items,
            "none: describe the song",
            |picked: &SharedString| music::pick_preset(picked.as_str()),
        )
        .into_element()
    })
}

/// The category the presets are filtered to.
fn category_choice() -> impl IntoElement {
    dynamic(move || {
        let categories = music::categories(&music::presets().get());
        let Some(_) = categories.first() else {
            return view().into_element();
        };
        let mut items = vec![(
            SharedString::from("all"),
            SharedString::from("All categories"),
        )];
        items.extend(categories.iter().map(|name| {
            (
                SharedString::from(name.clone()),
                SharedString::from(name.clone()),
            )
        }));
        choice_field(
            "Category",
            move || {
                music::music().with(|state| {
                    Some(SharedString::from(
                        state
                            .category
                            .clone()
                            .unwrap_or_else(|| "All categories".to_owned()),
                    ))
                })
            },
            items,
            "All categories",
            |picked: &SharedString| {
                let next = (picked.as_str() != "all").then(|| picked.to_string());
                music::update(move |state| state.category = next);
            },
        )
        .into_element()
    })
}

fn mode_choice() -> impl IntoElement {
    choice_field(
        "Mode",
        move || {
            Some(SharedString::from(
                music::music().with(|state| state.mode.label()),
            ))
        },
        MusicMode::ALL
            .iter()
            .map(|mode| {
                (
                    SharedString::from(mode.label()),
                    SharedString::from(mode.label()),
                )
            })
            .collect(),
        "Mode",
        |picked: &SharedString| {
            if let Some(mode) = MusicMode::ALL
                .into_iter()
                .find(|mode| mode.label() == picked.as_str())
            {
                music::update(move |state| state.mode = mode);
            }
        },
    )
}

// --- The latest song and the library ------------------------------------------

fn latest() -> impl IntoElement {
    view()
        .flex_col()
        .gap_3()
        .p_4()
        .rounded(move || theme().radius)
        .bg(move || theme().card)
        .border_1()
        .border_color(move || theme().border)
        .child(
            text("Latest")
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || theme().foreground),
        )
        .child(dynamic(move || {
            let Some(song) = music::music().with(|state| state.latest.clone()) else {
                return text("Nothing yet: describe a song and generate.")
                    .text_sm()
                    .text_color(move || theme().muted_foreground)
                    .into_element();
            };
            view()
                .flex_col()
                .gap_3()
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_3()
                        .child(play_button(song.artifact_id.clone(), song.url()))
                        .child(
                            view()
                                .flex_col()
                                .gap_1()
                                .items_start()
                                .flex_1()
                                .child(
                                    text(song.title.clone())
                                        .text_sm()
                                        .number_of_lines(2)
                                        .text_color(move || theme().foreground),
                                )
                                .child(progress_of(&song.artifact_id, 220.0)),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .items_end()
                        .gap_2()
                        .child(view().flex_1().child(bound_field(
                            music::music,
                            "Name",
                            |state| state.title.clone(),
                            |state, value| state.title = value,
                        )))
                        .child(secondary_button("Save to library", music::save_latest)),
                )
                .into_element()
        }))
}

fn library() -> impl IntoElement {
    view()
        .flex_col()
        .gap_2()
        .flex_1()
        .min_h_0()
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_3()
                .child(
                    text("Library")
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                )
                .child(view().w(px(260.0)).child(bound_field(
                    music::music,
                    "Search",
                    |state| state.query.clone(),
                    |state, value| state.query = value,
                ))),
        )
        .child(
            scroll()
                .flex_1()
                .child(view().flex_col().gap_1().child(each(
                    || {
                        let query = music::music().with(|state| state.query.clone());
                        music::library().with(|songs| {
                            music::visible_songs(songs, &query)
                                .into_iter()
                                .map(|song| song.id.clone())
                                .collect::<Vec<_>>()
                        })
                    },
                    Clone::clone,
                    |id, _| song_row(id),
                ))),
        )
}

fn song_row(id: ReadSignal<String>) -> impl IntoElement {
    let song = move || {
        music::library().with(|songs| songs.iter().find(|song| song.id == id.get()).cloned())
    };
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(dynamic(move || {
            let Some(song) = song() else {
                return view().into_element();
            };
            play_button(song.id.clone(), song.url()).into_element()
        }))
        .child(
            text(move || song().map_or_default(|song| song.title))
                .text_sm()
                .number_of_lines(1)
                .flex_1()
                .text_color(move || theme().foreground),
        )
        .child(dynamic(move || {
            song().map_or_else(
                || pill(String::new(), || Tone::Neutral).into_element(),
                |song| {
                    pill(clock(duration_ms(song.duration_secs)), || Tone::Neutral).into_element()
                },
            )
        }))
        .child(
            text(move || song().map_or_default(|song| time_ago(song.created_at_unix)))
                .text_xs()
                .text_color(move || theme().muted_foreground),
        )
        .child(ghost_row_button(
            IconName::Trash,
            "Delete the song",
            move || {
                music::delete_song(&id.get_untracked());
            },
        ))
}

/// A song's length in milliseconds, from the seconds the server reports.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // seconds to whole milliseconds: non-negative, far below u64::MAX
fn duration_ms(seconds: f32) -> u64 {
    (seconds.max(0.0) * 1000.0) as u64
}
