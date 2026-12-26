//! The system's media controls (NSH's `MediaSession`), as a browser gives a
//! page's `<audio>` them by itself: the clip at hand is named and said to
//! play or to stand, the system's play, pause and stop reach the player, and
//! with nothing at hand the controls are let go. A pause asked while a clip
//! is still being fetched lets it go, as a browser pauses an element that is
//! still buffering.

#![allow(clippy::unwrap_used)]

mod common;

use std::{
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use common::*;
use nsh_core::{
    Command, EventKind, ROOT_ID, media_session::MediaSessionAction, prelude::HttpRequest,
};
use nsh_testing::{AudioCall, Headless, StubReply, StubResponse, StubRoute};

/// A clip the Transcribe page plays: its file's name is what the system's
/// media controls call it.
const PICKED: &str = "tensa-studio-media-controls.wav";

/// A `200` response whose body is `body`.
fn ok(body: &str) -> StubResponse {
    let mut response = StubResponse::default();
    response.status = 200;
    response.body = body.as_bytes().to_vec();
    response
}

/// The WAV the speech route answers, naming `artifact` on it.
fn wav_response(artifact: &str) -> StubResponse {
    let mut response = StubResponse::default();
    response.status = 200;
    response.headers = vec![
        ("content-type".to_owned(), "audio/wav".to_owned()),
        ("x-tensa-artifact-id".to_owned(), artifact.to_owned()),
        ("x-audio-sample-rate".to_owned(), "48000".to_owned()),
        ("x-tensa-duration-ms".to_owned(), "1500".to_owned()),
    ];
    response.body = b"RIFF\\0\\0\\0WAVEfmt ".to_vec();
    response
}

/// An artifact as the server answers it: a whole WAV body.
fn clip_file() -> StubResponse {
    let mut response = StubResponse::default();
    response.status = 200;
    response.headers = vec![("content-type".to_owned(), "audio/wav".to_owned())];
    response.body = b"RIFF\0\0\0WAVEfmt ".to_vec();
    response
}

/// Writes a small audio fixture and gives its path.
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "a test writes its fixture before the engine, which the async file system needs"
)]
fn audio_fixture(name: &str) -> std::path::PathBuf {
    let file = std::env::temp_dir().join(name);
    std::io::Write::write_all(&mut std::fs::File::create(&file).unwrap(), b"RIFFfake").unwrap();
    file
}

/// The Transcribe page with the fixture picked.
fn transcribe_page() -> Headless {
    let file = audio_fixture(PICKED);
    let mut app = start_with(vec![], vec![]);
    app.on_open_dialog(vec![file]).unwrap();
    app.press("role:button[Transcribe]").unwrap();
    app.press("role:button[Choose a file]").unwrap();
    app.wait_until("the file loaded", WAIT, |screen| {
        screen.texts().iter().any(|text| text.starts_with(PICKED))
    })
    .unwrap();
    app
}

/// The surface gives the app the system's media session, as a standalone
/// runner does; the engine then tells the session's commands to the screen.
fn with_media_session(app: &mut Headless) {
    app.set_environment(
        "the surface gives the app the system's media session",
        |environment| environment.media_session = true,
    )
    .unwrap();
}

/// What the app told the media session, in order, as words.
fn told(app: &Headless) -> Vec<String> {
    app.screen()
        .commands()
        .iter()
        .filter_map(|(_, command)| match command {
            Command::MediaSession(command) => Some(format!("{command:?}")),
            _ => None,
        })
        .collect()
}

/// The system's control pressed `action`, as a platform reports it.
fn press(app: &mut Headless, action: MediaSessionAction) {
    app.engine()
        .control()
        .dispatch_event(ROOT_ID, EventKind::MediaSession, action.payload());
    app.settle();
}

/// Whether the speaker was asked `command`.
fn asked(app: &Headless, command: &str) -> bool {
    app.audio_calls()
        .iter()
        .any(|call: &AudioCall| call.command == command)
}

/// Waits until the speaker is asked `command`; whether it was.
fn wait_asked(app: &mut Headless, command: &str) -> bool {
    let deadline = Instant::now() + WAIT;
    loop {
        if asked(app, command) || Instant::now() > deadline {
            return asked(app, command);
        }
        app.wait(Duration::from_millis(20)).unwrap();
    }
}

/// Waits until the app told the media session something holding `words`.
fn wait_told(app: &mut Headless, words: &str) {
    let deadline = Instant::now() + WAIT;
    while !told(app).iter().any(|told| told.contains(words)) {
        assert!(
            Instant::now() <= deadline,
            "the media session was not told `{words}`: {:?}",
            told(app)
        );
        app.wait(Duration::from_millis(20)).unwrap();
    }
}

/// The last state the app told the media session the playback is in.
fn last_state(app: &Headless) -> String {
    let states: Vec<String> = told(app)
        .into_iter()
        .filter(|told| told.starts_with("SetPlaybackState"))
        .collect();
    states.last().cloned().unwrap_or_default()
}

#[test]
fn a_clip_playing_is_named_to_the_media_controls_and_the_system_reaches_the_player() {
    let mut app = transcribe_page();
    with_media_session(&mut app);
    app.press("role:button[Play]").unwrap();
    wait_asked(&mut app, "open");
    // Named by its file, said to play; the three transport keys handled.
    wait_told(
        &mut app,
        &format!("SetMetadata(Some(MediaMetadata {{ title: \"{PICKED}\""),
    );
    wait_told(&mut app, "SetPlaybackState(Playing)");
    wait_told(
        &mut app,
        "SetActions(MediaSessionActions { play: true, pause: true, stop: true })",
    );

    // The system's pause reaches the player, and the controls are told.
    press(&mut app, MediaSessionAction::Pause);
    assert!(wait_asked(&mut app, "pause"), "{:?}", app.audio_calls());
    wait_told(&mut app, "SetPlaybackState(Paused)");

    // Its play plays on from where the pause left the clip.
    press(&mut app, MediaSessionAction::Play);
    assert!(wait_asked(&mut app, "resume"), "{:?}", app.audio_calls());
    wait_told(&mut app, "SetPlaybackState(Playing)");
    assert_eq!(
        app.audio_calls()
            .iter()
            .filter(|call| call.command == "open")
            .count(),
        1,
        "the same player throughout"
    );

    // Its stop ends the clip: nothing at hand, the controls let go.
    press(&mut app, MediaSessionAction::Stop);
    wait_told(&mut app, "SetPlaybackState(None)");
    wait_told(&mut app, "SetMetadata(None)");
    wait_told(
        &mut app,
        "SetActions(MediaSessionActions { play: false, pause: false, stop: false })",
    );
    // A press with nothing at hand asks nothing of the speaker.
    let before = app.audio_calls().len();
    for action in MediaSessionAction::ALL {
        press(&mut app, action);
    }
    app.wait(Duration::from_millis(100)).unwrap();
    assert_eq!(app.audio_calls().len(), before, "{:?}", app.audio_calls());
    assert_eq!(last_state(&app), "SetPlaybackState(None)");
}

#[test]
fn the_end_of_a_clip_lets_the_media_controls_go() {
    let mut app = transcribe_page();
    with_media_session(&mut app);
    app.press("role:button[Play]").unwrap();
    wait_asked(&mut app, "open");
    wait_told(&mut app, "SetPlaybackState(Playing)");
    app.end_audio().unwrap();
    wait_told(&mut app, "SetPlaybackState(None)");
    wait_told(&mut app, "SetMetadata(None)");
}

#[test]
fn with_nothing_at_hand_the_media_controls_are_never_taken() {
    let mut app = start(vec![]);
    with_media_session(&mut app);
    app.wait(Duration::from_millis(100)).unwrap();
    for action in MediaSessionAction::ALL {
        press(&mut app, action);
    }
    assert!(
        !told(&app)
            .iter()
            .any(|told| told.contains("SetMetadata(Some")),
        "{:?}",
        told(&app)
    );
    assert!(app.audio_calls().is_empty(), "{:?}", app.audio_calls());
}

/// A reply the server holds back, to let go when a test says.
type HeldReply = Arc<Mutex<Option<StubReply>>>;

/// What the speaker was asked last.
fn last_asked(app: &Headless) -> Option<String> {
    app.audio_calls().pop().map(|call| call.command.to_owned())
}

/// Waits until the speaker was asked `command` last; whether it was.
fn wait_last_asked(app: &mut Headless, command: &str) -> bool {
    let deadline = Instant::now() + WAIT;
    while last_asked(app).as_deref() != Some(command) && Instant::now() <= deadline {
        app.wait(Duration::from_millis(20)).unwrap();
    }
    last_asked(app).as_deref() == Some(command)
}

/// Waits until the last state told to the media session is `state`
/// (`Playing`, `Paused`, `None`).
fn wait_last_state(app: &mut Headless, state: &str) {
    let expected = format!("SetPlaybackState({state})");
    let deadline = Instant::now() + WAIT;
    while last_state(app) != expected {
        assert!(
            Instant::now() <= deadline,
            "the media session was not last told `{expected}`: {:?}",
            told(app)
        );
        app.wait(Duration::from_millis(20)).unwrap();
    }
}

/// The Speech page with a clip just made whose file the server has not
/// answered yet: the app, and the reply it holds.
fn speech_clip_fetching() -> (Headless, HeldReply) {
    // An artifact of this run's own: the player keeps what it fetched once.
    let artifact = format!(
        "art-held-{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let artifact_route = format!("GET http://127.0.0.1:8420/v1/artifacts/{artifact}");
    let held: HeldReply = Arc::default();
    let held_route = StubRoute::Handler(Arc::new({
        let held = Arc::clone(&held);
        move |_: HttpRequest, reply: StubReply| {
            *held.lock().unwrap_or_else(PoisonError::into_inner) = Some(reply);
        }
    }));
    let history = r#"{"items":[{"id":"art-old","capability":"tts","modelId":"voxcpm2-8bit","mimeType":"audio/wav","extension":"wav","sizeBytes":10,"title":"Earlier clip","createdAtUnixS":5}]}"#;
    let mut app = start_handled(
        vec![
            (
                "POST http://127.0.0.1:8420/v1/audio/speech",
                wav_response(&artifact).into(),
            ),
            (artifact_route.as_str(), held_route),
            (
                "GET http://127.0.0.1:8420/v1/history?capability=tts&limit=30",
                ok(history).into(),
            ),
        ],
        Vec::new(),
    );
    with_media_session(&mut app);
    app.press("role:button[Speech]").unwrap();
    app.wait_for("text:Speech Studio").unwrap();
    app.clear("label:Type text to speak in Chinese, English, or mixed…")
        .unwrap();
    app.type_text(
        "label:Type text to speak in Chinese, English, or mixed…",
        "Welcome to the studio",
    )
    .unwrap();
    app.press("role:button[Generate & Save WAV]").unwrap();
    app.wait_for("text:Earlier clip").unwrap();
    // Play: the clip is named to the controls at once and said to play, and
    // its file is asked for; nothing is at hand while the answer is held.
    app.press("role:button[Play]").unwrap();
    let deadline = Instant::now() + WAIT;
    while held
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .is_none()
    {
        assert!(
            Instant::now() <= deadline,
            "the clip's file was never asked for"
        );
        app.wait(Duration::from_millis(20)).unwrap();
    }
    assert!(!asked(&app, "open"), "{:?}", app.audio_calls());
    wait_told(
        &mut app,
        "SetMetadata(Some(MediaMetadata { title: \"Welcome to the studio\"",
    );
    wait_told(&mut app, "SetPlaybackState(Playing)");
    (app, held)
}

/// The reply the server held, let go: the clip's whole WAV.
fn release(held: &HeldReply) {
    held.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
        .unwrap()
        .send(clip_file());
}

#[test]
fn a_pause_while_a_clip_is_still_fetching_has_it_stand_paused_once_at_hand() {
    let (mut app, held) = speech_clip_fetching();
    // Pause while the file is still on its way: the controls are told it
    // stands, and nothing is at hand yet.
    app.press("role:button[Play]").unwrap();
    wait_last_state(&mut app, "Paused");
    assert!(!asked(&app, "open"), "{:?}", app.audio_calls());

    // At hand, it stands: the player is opened and paused, not played.
    release(&held);
    assert!(wait_asked(&mut app, "open"), "{:?}", app.audio_calls());
    assert!(
        wait_last_asked(&mut app, "pause"),
        "{:?}",
        app.audio_calls()
    );
    wait_last_state(&mut app, "Paused");

    // Play plays it on from there.
    app.press("role:button[Play]").unwrap();
    assert!(
        wait_last_asked(&mut app, "resume"),
        "{:?}",
        app.audio_calls()
    );
    wait_last_state(&mut app, "Playing");
}

#[test]
fn a_play_asked_again_while_a_clip_is_still_fetching_has_it_play() {
    let (mut app, held) = speech_clip_fetching();
    app.press("role:button[Play]").unwrap();
    wait_last_state(&mut app, "Paused");
    app.press("role:button[Play]").unwrap();
    wait_last_state(&mut app, "Playing");

    // At hand, it plays: opened and played, never paused.
    release(&held);
    assert!(wait_asked(&mut app, "open"), "{:?}", app.audio_calls());
    assert!(
        wait_last_asked(&mut app, "resume"),
        "{:?}",
        app.audio_calls()
    );
    assert!(!asked(&app, "pause"), "{:?}", app.audio_calls());
}
