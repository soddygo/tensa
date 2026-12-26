//! The browser's menus on what a reply shows, which the web Studio has by
//! itself: a link's Open Link and Copy Link, an image's Copy Image and Save
//! Image As… on an attached image in a chat and on the Decide page.

#![allow(clippy::unwrap_used)]

mod common;

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use common::*;
use nsh_core::{
    Command, PasteEvent, PastedFile,
    platform::{Idiom, Os},
};
use nsh_testing::Headless;

const PROMPT: &str = "text:How can I help you today?";

/// A one-pixel PNG.
const PIXEL: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
    0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0xDA, 0x63, 0x64, 0x60, 0xF8, 0x5F,
    0x0F, 0x00, 0x02, 0x87, 0x01, 0x80, 0xEB, 0x47, 0xBA, 0x92, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

/// A path of this run's own under the temporary directory, ending in `extension`.
fn fresh_path(extension: &str) -> std::path::PathBuf {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!("tensa-studio-menu-{unique}.{extension}"))
}

/// Opens the surface as a desktop with a mouse, as the client runs: a
/// right click needs one.
fn as_desktop(app: &mut Headless) {
    app.set_environment("a desktop with a mouse", |environment| {
        environment.os = Os::MacOs;
        environment.idiom = Idiom::Desktop;
    })
    .unwrap();
}

/// The labels of the menu that is open, in order; none when none is.
fn labels(app: &Headless) -> Vec<String> {
    app.menu().map_or_else(Vec::new, |entries| {
        entries.into_iter().map(|entry| entry.label).collect()
    })
}

/// The `data:` URI of the image the app put on the clipboard, if it did.
fn copied_image(app: &Headless) -> Option<String> {
    app.screen()
        .commands()
        .iter()
        .find_map(|(_, command)| match command {
            Command::SetClipboardImage(uri) => Some(uri.clone()),
            _ => None,
        })
}

/// Whether what `selector` names was told to show its menu, and which it showed.
fn menu_on(app: &mut Headless, selector: &str) -> Vec<String> {
    app.right_click(selector).unwrap();
    labels(app)
}

#[test]
fn a_link_in_a_reply_opens_and_copies_from_the_browsers_menu() {
    let mut app = start(vec![reply_lines(
        "[the docs](https://example.com/docs)",
        true,
    )]);
    as_desktop(&mut app);
    app.type_text(PROMPT, "Where is it?").unwrap();
    app.press("role:button[Send message]").unwrap();
    app.wait_until("the reply", WAIT, |screen| screen.shows("the docs"))
        .unwrap();
    assert_eq!(
        menu_on(&mut app, "text:the docs >> nth=1"),
        ["Open Link", "Copy Link"]
    );
    app.choose_menu_item("Copy Link").unwrap();
    assert_eq!(app.screen().clipboard(), Some("https://example.com/docs"));
}

#[test]
fn an_attached_image_in_a_chat_copies_and_saves_from_the_browsers_menu() {
    let mut app = start(vec![reply_lines("Seen", true)]);
    as_desktop(&mut app);
    let mut paste = PasteEvent::new("");
    paste.files = vec![PastedFile::new("shot.png", "image/png", PIXEL.to_vec())];
    app.paste(PROMPT, &paste).unwrap();
    app.type_text(PROMPT, "What is this?").unwrap();
    app.press("role:button[Send message]").unwrap();
    app.wait_until("the reply", WAIT, |screen| screen.shows("Seen"))
        .unwrap();

    // The image's own menu, not the text's.
    assert_eq!(
        menu_on(&mut app, "label:Attachment 1"),
        ["Copy Image", "Save Image As…"]
    );

    // Saved where the dialog says, as the bytes that were attached.
    let saved = fresh_path("png");
    app.on_save_dialog(Some(saved.clone())).unwrap();
    app.choose_menu_item("Save Image As…").unwrap();
    let deadline = Instant::now() + WAIT;
    while !saved.exists() && Instant::now() < deadline {
        app.wait(Duration::from_millis(20)).unwrap();
    }
    assert_eq!(std::fs::read(&saved).unwrap(), PIXEL);
    std::fs::remove_file(&saved).unwrap();

    // Copied as the image it is.
    assert!(copied_image(&app).is_none());
    assert_eq!(
        menu_on(&mut app, "label:Attachment 1"),
        ["Copy Image", "Save Image As…"]
    );
    app.choose_menu_item("Copy Image").unwrap();
    let copied = copied_image(&app).unwrap();
    assert!(
        copied.starts_with("data:image/png;base64,"),
        "the clipboard holds the image: {copied}"
    );
}

/// The Decide page's fixture, under the temporary directory.
const SHOT: &str = "tensa-studio-menu-shot.png";

#[test]
fn an_image_on_the_decide_page_copies_from_the_browsers_menu() {
    let shot = std::env::temp_dir().join(SHOT);
    std::fs::write(&shot, PIXEL).unwrap();
    let mut app = start(vec![]);
    app.on_open_dialog(vec![shot]).unwrap();
    app.press("role:button[Decide]").unwrap();
    app.wait_for("text:Strands Decider v2").unwrap();
    app.press("role:button[Attach Image]").unwrap();
    // The page names the image by its file, as the web's chip does.
    app.wait_for(&format!("role:button[Remove {SHOT}]"))
        .unwrap();
    std::fs::remove_file(std::env::temp_dir().join(SHOT)).unwrap();
    as_desktop(&mut app);
    assert_eq!(
        menu_on(&mut app, &format!("label:{SHOT}")),
        ["Copy Image", "Save Image As…"]
    );
    app.choose_menu_item("Copy Image").unwrap();
    let copied = copied_image(&app).unwrap();
    assert!(
        copied.starts_with("data:image/png;base64,"),
        "the clipboard holds the image: {copied}"
    );
}
