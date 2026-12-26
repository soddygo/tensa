//! What a browser does for the web Studio by itself and the client has to do
//! on its own: every text of a page can be selected and copied, as a page's
//! can. The page's root is the selection area, so every text on it is in
//! one; the brand alone says `select-none`, as the web's does, which the
//! harness has no reader for (the platform's text view takes a selection
//! only from a text that is selectable).

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use nsh_testing::Headless;

/// Reads every text showing once on the page and asserts it is in a
/// selectable view (it is one, or a view around it is); gives how many were
/// read.
fn assert_page_selectable(app: &Headless, page: &str) -> usize {
    let screen = app.screen();
    let mut read = 0;
    for text in screen.texts() {
        // None: none or several match, or the text is not a selector's words.
        let Ok(selectable) = screen.in_selectable_view(&format!("text:{text}")) else {
            continue;
        };
        assert!(selectable, "{page}: `{text}` is not in a selectable view");
        read += 1;
    }
    read
}

#[test]
fn every_text_of_the_chat_page_can_be_selected() {
    let app = start(vec![]);
    let read = assert_page_selectable(&app, "Chat");
    assert!(read >= 10, "read {read} texts of the chat page");
}

#[test]
fn every_text_of_a_page_opened_later_can_be_selected_too() {
    let mut app = start(vec![]);
    app.press("role:button[Train]").unwrap();
    app.wait_for("text:Fine-Tune Studio").unwrap();
    let read = assert_page_selectable(&app, "Train");
    assert!(read >= 10, "read {read} texts of the Train page");
}
