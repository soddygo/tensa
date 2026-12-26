//! Native Tensa Studio, written in Rust: `nsh.json` `"root"` names [`App`].
//! It talks to a `tensa serve` over HTTP and server-sent events and shows
//! what the web Studio shows; see `clade:DES-459`.

pub mod api;
pub mod audio;
mod pages;
mod shell;
pub mod store;
mod ui;

use nsh_base::theme;
use nsh_core::{LineHeight, element::desktop::window as app_window, prelude::*};

use crate::audio::playback;

/// The app's UI set (`nsh.json` `"rust"`).
#[native_module("tensa-studio/native")]
fn native(registry: &mut Registry) {
    registry.register::<App>();
}

/// The application's root: the shell on the theme's background, the runner
/// that streams replies, and the server's users, conversations, settings,
/// jobs and runtime events kept current for as long as the app runs.
#[component]
pub fn App() -> impl IntoElement {
    // The handles are not kept: the tasks end with the root, which is what we want.
    drop(store::start_replies());
    drop(store::media::start());
    // The player's signals and tasks belong to the root, not to the first page
    // or task that uses them.
    let _ = playback::view();
    drop(playback::start_player());
    playback::start_media_controls();
    store::start_appearance();
    store::start_background();
    let content = || {
        view()
            .flex_1()
            .bg(move || theme().background)
            .text_color(move || theme().foreground)
            // The web Studio's root line: one and a half of a text's size
            // (the preflight's `line-height: 1.5`), which every text takes
            // unless its class names its own (`text-xs`: 16).
            .line_height(LineHeight::Multiple(1.5))
            // As a browser page's: every text in the window can be selected
            // and copied, a selection runs from one text to the next, and a
            // right click on it opens the system's edit menu. What must stay
            // out of a selection says so, as the web's `select-none` does.
            .selectable(true)
            .select_text()
            .child(shell::shell())
    };
    app_window().id("main").content(content)
}
