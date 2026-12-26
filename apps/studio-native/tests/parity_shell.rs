//! The shell's parity with the web Studio's `StudioShell`: the theme kept
//! in storage, the users' menu (the default user's delete hidden, any user
//! renamable from its row, the users read again when it opens, an action's
//! error shown in the menu until the next switch), the resident model's
//! pill in the header, and the work dot on the Runtime item of the rail.
//! The scaffolding is shared through `tests/common`.

#![allow(clippy::unwrap_used)]

mod common;

use std::{collections::VecDeque, time::Duration};

use common::*;
use nsh_testing::{Headless, StubResponse};

/// Longer than the web's glow after a model became ready (2.6 seconds) and
/// the two ticks past it that its clock moves.
const READY_GLOW_WAIT: Duration = Duration::from_millis(4500);

/// A `200` response whose body is `body`.
fn ok(body: &str) -> StubResponse {
    let mut response = StubResponse::default();
    response.status = 200;
    response.body = body.as_bytes().to_vec();
    response
}

/// An error response of `status` whose body is `body`.
fn failing(status: u16, body: &str) -> StubResponse {
    let mut response = StubResponse::default();
    response.status = status;
    response.body = body.as_bytes().to_vec();
    response
}

/// The users the server has: its own profile, and Molly with three chats.
fn users_route() -> (&'static str, StubResponse) {
    (
        "GET http://127.0.0.1:8420/v1/users",
        ok(
            r##"{"users":[{"id":"default","name":"Default","avatarColor":"#d97757","conversationCount":0},{"id":"u-molly","name":"Molly","avatarColor":"#2d7a56","conversationCount":3}]}"##,
        ),
    )
}

/// Whether `request` is a read of the users.
fn is_users_read(request: &str) -> bool {
    request.starts_with("GET ") && request.ends_with("/v1/users")
}

/// Opens the users' menu and waits for it.
fn open_users_menu(app: &mut Headless) {
    // The web's trigger: the avatar with the active user's name and a
    // chevron, so it is named after whoever is shown.
    let shown = app.screen().texts();
    let named = shown
        .iter()
        .find(|text| **text == "Molly")
        .unwrap_or(&"Default");
    app.press(&format!("role:button[{named}]")).unwrap();
    app.wait_until("the users menu", WAIT, |screen| {
        screen.shows("Studio Users")
    })
    .unwrap();
}

/// The color of the brand's word in the header, as the theme paints it.
fn brand_color(app: &Headless) -> nsh_core::Color {
    app.screen().span_style("text:STUDIO").unwrap().color
}

#[test]
fn the_theme_toggle_flips_the_scheme_shown() {
    let mut app = start(vec![]);
    let light = brand_color(&app);
    // One press: the other scheme's colors.
    app.press("role:button[Switch to dark theme]").unwrap();
    app.wait_until("the dark theme", WAIT, |screen| {
        screen
            .span_style("text:STUDIO")
            .is_ok_and(|style| style.color != light)
    })
    .unwrap();
    let dark = brand_color(&app);
    // Named for where it goes now, as the web's title is: the press after
    // is back to the first.
    app.press("role:button[Switch to light theme]").unwrap();
    app.wait_until("the light theme again", WAIT, |screen| {
        screen
            .span_style("text:STUDIO")
            .is_ok_and(|style| style.color == light)
    })
    .unwrap();
    assert_ne!(dark, light);
}

#[test]
fn the_default_users_delete_is_hidden_and_any_user_can_be_renamed() {
    let mut app = start_with(
        vec![],
        vec![
            users_route(),
            (
                "PATCH http://127.0.0.1:8420/v1/users/u-molly",
                ok(
                    r##"{"user":{"id":"u-molly","name":"Molly II","avatarColor":"#2d7a56","conversationCount":3}}"##,
                ),
            ),
        ],
    );
    wait_for_request(&mut app, "the users", is_users_read);
    open_users_menu(&mut app);
    app.wait_for("text:Molly").unwrap();
    // Each row names its user and its chats; only the one that can go
    // offers to delete it, and both offer to rename.
    app.wait_until("Molly's count", WAIT, |screen| {
        shows_containing_screen(screen, "3 chats · u-molly")
    })
    .unwrap();
    assert!(shows_containing(&app, "0 chats · default"));
    assert_eq!(
        app.screen()
            .count("role:button[Delete user and their chats]")
            .unwrap(),
        1
    );
    assert_eq!(
        app.screen().count("role:button[Rename Default]").unwrap(),
        1
    );
    assert_eq!(app.screen().count("role:button[Rename Molly]").unwrap(), 1);
    // Molly, not the user shown, is renamed from her row: the dialog opens
    // on her name.
    app.press("role:button[Rename Molly]").unwrap();
    app.wait_for("text:Rename user").unwrap();
    assert!(app.screen().matches("text:Molly").unwrap());
    app.type_text("label:Name", " II").unwrap();
    app.press("role:button[Save]").unwrap();
    let requests = wait_for_request(&mut app, "the rename", |request| {
        request.starts_with("PATCH ") && request.ends_with("/v1/users/u-molly")
    });
    assert!(
        !requests
            .iter()
            .any(|request| request.ends_with("/v1/users/default")),
        "the default user was not touched: {requests:?}"
    );
    let body = last_request_body(&mut app, "/v1/users/u-molly").expect("the rename went out");
    assert!(body.contains(r#""name":"Molly II""#), "{body}");
    // The users are read again after the rename.
    let requests = network_requests(&mut app);
    let rename = requests
        .iter()
        .position(|request| request.ends_with("/v1/users/u-molly"))
        .expect("the rename went out");
    assert!(
        requests[rename..]
            .iter()
            .any(|request| is_users_read(request)),
        "the users were not read again: {requests:?}"
    );
}

#[test]
fn the_users_menu_reads_the_users_again_when_it_opens() {
    let mut app = start_with(vec![], vec![users_route()]);
    // The app reads the users once as it starts.
    wait_for_request(&mut app, "the users at start", is_users_read);
    open_users_menu(&mut app);
    let requests = wait_for_request(&mut app, "the users read again", is_users_read);
    let reads = requests.iter().filter(|r| is_users_read(r)).count();
    assert!(
        reads >= 2,
        "opening the menu did not read the users: {requests:?}"
    );
}

#[test]
fn a_user_actions_error_shows_in_the_menu_until_the_next_switch() {
    let mut app = start_with(
        vec![],
        vec![
            users_route(),
            (
                "PATCH http://127.0.0.1:8420/v1/users/u-molly",
                failing(500, "the name is taken"),
            ),
        ],
    );
    wait_for_request(&mut app, "the users", is_users_read);
    open_users_menu(&mut app);
    app.wait_for("text:Molly").unwrap();
    // The rename fails: the menu says why.
    app.press("role:button[Rename Molly]").unwrap();
    app.wait_for("text:Rename user").unwrap();
    app.type_text("label:Name", " II").unwrap();
    app.press("role:button[Save]").unwrap();
    wait_for_request(&mut app, "the rename", |request| {
        request.starts_with("PATCH ") && request.ends_with("/v1/users/u-molly")
    });
    // The global banner says it too; put it away so the menu is what is read.
    app.wait_for("role:button[Dismiss]").unwrap();
    app.press("role:button[Dismiss]").unwrap();
    app.wait_until("the banner gone", WAIT, |screen| {
        !screen.matches("role:button[Dismiss]").unwrap()
    })
    .unwrap();
    open_users_menu(&mut app);
    app.wait_until("the error in the menu", WAIT, |screen| {
        shows_containing_screen(screen, "Could not rename the user")
    })
    .unwrap();
    assert!(
        shows_containing(&app, "the name is taken"),
        "the server's reason is shown"
    );
    // Switching to Molly clears it; the menu no longer says it.
    app.press("role:button[Switch to Molly]").unwrap();
    wait_for_request(&mut app, "Molly's conversations", |request| {
        request.starts_with("GET ") && request.ends_with("/v1/conversations")
    });
    open_users_menu(&mut app);
    app.wait_until("the menu without the error", WAIT, |screen| {
        !shows_containing_screen(screen, "Could not rename the user")
    })
    .unwrap();
}

#[test]
fn the_new_user_dialog_offers_the_eight_colors_and_sends_the_one_chosen() {
    let mut app = start_with(
        vec![],
        vec![
            users_route(),
            (
                "POST http://127.0.0.1:8420/v1/users",
                ok(
                    r##"{"user":{"id":"u-alice","name":"Alice","avatarColor":"#3b82f6","conversationCount":0}}"##,
                ),
            ),
        ],
    );
    wait_for_request(&mut app, "the users", is_users_read);
    open_users_menu(&mut app);
    app.press("text:New user…").unwrap();
    app.wait_for("text:Add New User").unwrap();
    // A blank name cannot be added, as the web's form has it.
    assert!(!app.screen().enabled("role:button[Add]").unwrap());
    // One swatch per color of the web Studio's palette, each named by it.
    for color in tensa_studio_native::store::AVATAR_PALETTE {
        app.wait_for(&format!("role:button[Select color {color}]"))
            .unwrap();
    }
    app.press("role:button[Select color #3b82f6]").unwrap();
    app.type_text("label:Name", "Alice").unwrap();
    app.wait_until("named, so it can be added", WAIT, |screen| {
        screen.enabled("role:button[Add]").unwrap()
    })
    .unwrap();
    app.press("role:button[Add]").unwrap();
    wait_for_request(&mut app, "the user made", |request| {
        request.starts_with("POST ") && request.ends_with("/v1/users")
    });
    let body = last_request_body_to(&mut app, "POST", "/v1/users").expect("the user was made");
    assert!(body.contains(r#""name":"Alice""#), "{body}");
    assert!(body.contains(r##""avatarColor":"#3b82f6""##), "{body}");
    // The dialog goes once the request is taken.
    app.wait_until("the dialog gone", WAIT, |screen| {
        !screen.shows("Add New User")
    })
    .unwrap();
}

/// The avatars are whoever is active: the sidebar's and the menu's both
/// change with a switch, as the web Studio's header does.
#[test]
fn the_avatars_follow_the_active_user() {
    let mut app = start_with(vec![], vec![users_route()]);
    wait_for_request(&mut app, "the users", is_users_read);
    app.wait_until("Default's avatars", WAIT, |screen| {
        screen.count("text:D").unwrap() == 2 && screen.count("text:M").unwrap() == 0
    })
    .unwrap();
    open_users_menu(&mut app);
    app.press("role:button[Switch to Molly]").unwrap();
    app.wait_until("Molly's avatars", WAIT, |screen| {
        screen.count("text:M").unwrap() >= 2 && screen.count("text:D").unwrap() == 0
    })
    .unwrap();
}

/// Each page's title is a heading of the first level to assistive
/// technology, as the web Studio's `<h1>` is, so a screen reader lists the
/// pages and jumps by them.
#[test]
fn every_page_names_its_title_as_a_heading() {
    let mut app = start(Vec::new());
    for (rail, title) in [
        ("Realtime", "Realtime Voice (Full-Duplex)"),
        ("Decide", "Strands Decider v2"),
        ("Speech", "Speech Studio"),
        ("Transcribe", "Cohere Transcribe 2"),
        ("Music", "ACE-Music Studio"),
        ("Video", "Video Studio"),
        ("SVG", "Unlimited-SVG"),
        ("Runtime", "Runtime Control Plane"),
    ] {
        app.press(&format!("role:button[{rail}]")).unwrap();
        app.wait_for(&format!("text:{title}")).unwrap();
        // The role NSH names a heading by (`role="header"`), which macOS
        // shows VoiceOver as a heading.
        let heading = format!("role:header[{title}]");
        assert_eq!(app.screen().count(&heading).unwrap(), 1, "{rail}");
        assert_eq!(
            app.screen().accessibility_level(&heading).unwrap(),
            Some(1),
            "{rail}"
        );
    }
}

#[test]
fn a_resident_models_pill_is_whole_before_the_user_switcher() {
    show_logs();
    let mut app = start(vec![]);
    app.wait_for("role:button[Unload qwen4-35b-a3b]").unwrap();
    let screen = app.screen();
    let unload = screen
        .layout("role:button[Unload qwen4-35b-a3b]")
        .unwrap()
        .expect("the pill's way to unload is on screen");
    let user = screen
        .layout("role:button[Default]")
        .unwrap()
        .expect("the user's switcher is on screen");
    // The pill's room and edge after its button (10 and 1), the bar's gap,
    // the switcher: the scroll view the pills are in is as wide as they are.
    assert!(
        !unload.clipped,
        "a view around the pill cuts its way to unload"
    );
    let pill_right = unload.bounds.right().0 + 11.0;
    assert!(
        (user.bounds.left().0 - pill_right - 10.0).abs() < 1.5,
        "the pill ends at {pill_right}, the switcher starts at {}",
        user.bounds.left().0
    );
    // The switcher ends at the bar's right edge: the window, less the point
    // the JavaScript sandbox takes, less the bar's own 16.
    let bar_right = 1200.0 - 1.0 - 16.0;
    assert!(
        (user.bounds.right().0 - bar_right).abs() < 1.0,
        "the switcher ends at {}, the bar at {bar_right}",
        user.bounds.right().0
    );
    // The way to unload is the web's 16 on a side.
    assert!((unload.bounds.size.width.0 - 16.0).abs() < 0.01);
    assert!((unload.bounds.size.height.0 - 16.0).abs() < 0.01);
    // The model's name in the web's green by day: `text-emerald-800` for
    // the moment after it became ready, `text-emerald-700` after.
    let ink = screen
        .span_style("text:qwen4-35b-a3b >> nth=0")
        .unwrap()
        .color
        .0;
    assert!(
        matches!(ink, 0x0478_57FF | 0x065F_46FF),
        "the model's name is #{ink:08X}"
    );
}

#[test]
fn a_ready_models_pill_stops_glowing_after_a_moment() {
    show_logs();
    // The engine's clock is the test's to move: the system's does not run
    // the app's timers here.
    let mut app = start_on_clock(
        vec![],
        Vec::new(),
        Vec::new(),
        nsh_core::time::Clock::manual(std::time::SystemTime::now()),
    );
    app.wait_for("role:button[Unload qwen4-35b-a3b]").unwrap();
    let glowing = |screen: &nsh_testing::Screen| {
        screen
            .span_style("text:qwen4-35b-a3b >> nth=0")
            .is_ok_and(|style| style.color.0 == 0x065F_46FF)
    };
    let ready = |screen: &nsh_testing::Screen| {
        screen
            .span_style("text:qwen4-35b-a3b >> nth=0")
            .is_ok_and(|style| style.color.0 == 0x0478_57FF)
    };
    // The model became ready as the app opened: the pill glows, in the
    // web's `text-emerald-800` by day.
    app.wait_until("the pill glowing", WAIT, glowing).unwrap();
    // The web's glow is a moment, 2.6 seconds of the system's time, which
    // the pill reads off the notice clock; that clock ticks by the engine's
    // timers. So both are given the moment, a quarter of a second at a
    // time: the system's by waiting, the engine's by `run_for`.
    let moment = Duration::from_millis(250);
    let mut given = Duration::ZERO;
    while given < READY_GLOW_WAIT && !ready(app.screen()) {
        std::thread::sleep(moment);
        app.run_for(moment).unwrap();
        given += moment;
    }
    let screen = app.screen();
    assert!(
        ready(screen) && !glowing(screen),
        "after {given:?} the model's name is still {}",
        if glowing(screen) {
            "the glow's green"
        } else {
            "not the web's `text-emerald-700`"
        }
    );
}

#[test]
fn a_loading_pills_seconds_count_by_the_clock_the_shell_starts() {
    show_logs();
    // A model three seconds into its first load as the app opens.
    let started = tensa_studio_native::api::dto::unix_millis().saturating_sub(3000);
    let events = vec![(
        "runtime",
        leak(format!(
            r#"{{"type":"modelLoading","modelId":"qwen4-35b-a3b","estimatedBytes":100,"firstLoad":true,"startedAtUnixMs":{started}}}"#
        )),
    )];
    let scripts: Scripts = vec![("/v1/runtime/events", VecDeque::from([events]))];
    let mut app = start_on_clock(
        vec![],
        Vec::new(),
        scripts,
        nsh_core::time::Clock::manual(std::time::SystemTime::now()),
    );
    // The pill counts from the moment the server gave the load: three
    // seconds when the clock first moves (the engine's timers run on it).
    app.wait_until("the pill counting three seconds", WAIT, |screen| {
        screen
            .texts()
            .iter()
            .any(|text| text.contains("首次启动 3s"))
    })
    .unwrap();
    // A second on: the system's time, which the count is in, by waiting;
    // the engine's, which runs the clock's ticker, by `run_for`.
    let moment = Duration::from_millis(250);
    let limit = Duration::from_millis(1500);
    let mut given = Duration::ZERO;
    while given < limit
        && !app
            .screen()
            .texts()
            .iter()
            .any(|text| text.contains("首次启动 4s"))
    {
        std::thread::sleep(moment);
        app.run_for(moment).unwrap();
        given += moment;
    }
    let texts = app.screen().texts();
    assert!(
        texts.iter().any(|text| text.contains("首次启动 4s")),
        "after {given:?}: {texts:?}"
    );
}
