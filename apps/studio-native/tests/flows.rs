//! The app's flows, with the steps a user takes: a message streams its reply
//! into the page, Stop keeps what arrived, and the runtime's events reach the
//! header and the Runtime page. The network is a stub and the streams are
//! scripts, as the real server is not part of this test.

#![allow(clippy::unwrap_used)]

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
    time::Duration,
};

use nsh_core::element::EngineContext;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::{Headless, StubNetwork, StubResponse};
use tensa_studio_native::api::{
    Streams,
    sse::{EventRx, EventSource, SseEvent, StreamRequest},
};

/// How long a step waits for what a task produces.
const WAIT: Duration = Duration::from_secs(5);

/// An event of a script: the `event:` name (empty for a data-only event) and
/// its `data:`.
type Line = (&'static str, &'static str);
/// What one stream says, in order.
type Script = Vec<Line>;
/// The scripts for a stream, in the order it is opened.
type ScriptQueue = VecDeque<Script>;
/// The scripts, by the suffix of the stream's URL.
type Scripts = Vec<(&'static str, ScriptQueue)>;

/// Opens every stream whose URL ends with a scripted suffix with the next
/// script queued for it (a reply that is continued opens the stream twice),
/// sends the script's events, and keeps the stream open: a script ends with a
/// `message_stop` when the reply is complete; otherwise it goes on.
#[derive(Clone, Default)]
struct Scripted {
    scripts: Arc<Mutex<Scripts>>,
}

impl Scripted {
    fn new(scripts: Scripts) -> Self {
        Self {
            scripts: Arc::new(Mutex::new(scripts)),
        }
    }
}

impl EventSource for Scripted {
    fn open(&self, request: StreamRequest) -> EventRx {
        let (tx, rx) = tokio::sync::mpsc::channel(256);
        let mut scripts = self.scripts.lock().unwrap();
        if let Some((_, queue)) = scripts
            .iter_mut()
            .find(|(suffix, _)| request.url.ends_with(suffix))
            && let Some(script) = queue.pop_front()
        {
            for (event, data) in script {
                let _ = tx.try_send(Ok(SseEvent {
                    event: (!event.is_empty()).then(|| (*event).to_owned()),
                    data: (*data).to_owned(),
                    id: None,
                }));
            }
        }
        // The stream stays open until the app lets go of it.
        std::mem::forget(tx);
        rx
    }
}

const STATUS: &str = r#"{"deviceName":"M5 Pro","backend":"metal","recommendedMaxWorkingSetBytes":100,"memoryBudgetBytes":100,"deviceAllocatedBytes":0,"trackedModelBytes":0,"loadedModels":0,"registeredModels":1}"#;
const MODEL: &str = r#"{"descriptor":{"id":"qwen4-35b-a3b","family":"qwen4","capabilities":["chat"],"estimatedBytes":100},"state":"unloaded","allocatedBytes":0,"activeLeases":0,"pinned":false}"#;

/// A `'static` string for a script line.
fn leak(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

fn runtime_events() -> Vec<Line> {
    vec![
        (
            "snapshot",
            leak(format!(r#"{{"status":{STATUS},"models":[{MODEL}]}}"#)),
        ),
        (
            "runtime",
            r#"{"type":"modelLoaded","modelId":"qwen4-35b-a3b","allocatedBytes":100,"deviceAllocatedBytes":100,"elapsedMs":12}"#,
        ),
    ]
}

/// A reply that thinks, says `text`, and stops when `complete` (else the
/// stream goes on, as a long generation does).
fn reply_lines(text: &str, complete: bool) -> Vec<Line> {
    let mut lines = vec![
        (
            "message_start",
            r#"{"type":"message_start","message":{"usage":{"input_tokens":12,"cache_read_input_tokens":0}}}"#,
        ),
        (
            "content_block_delta",
            r#"{"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"Let me think."}}"#,
        ),
        (
            "content_block_delta",
            leak(format!(
                r#"{{"type":"content_block_delta","index":1,"delta":{{"type":"text_delta","text":"{text}"}}}}"#
            )),
        ),
    ];
    if complete {
        lines.extend([
            (
                "message_delta",
                r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":7}}"#,
            ),
            ("message_stop", r#"{"type":"message_stop"}"#),
        ]);
    }
    lines
}

fn start(messages: Vec<Vec<Line>>) -> Headless {
    start_with(messages, Vec::new())
}

/// `start` with more routes answered.
fn start_with(messages: Vec<Vec<Line>>, routes: Vec<(&str, StubResponse)>) -> Headless {
    let mut status = StubResponse::default();
    status.status = 200;
    status.body = STATUS.as_bytes().to_vec();
    let mut models = StubResponse::default();
    models.status = 200;
    models.body = format!(r#"{{"models":[{MODEL}]}}"#).into_bytes();
    let mut routes: Vec<(String, StubResponse)> = routes
        .into_iter()
        .map(|(route, response)| (route.to_owned(), response))
        .collect();
    routes.extend([
        (
            "GET http://127.0.0.1:8420/v1/runtime/status".to_owned(),
            status,
        ),
        (
            "GET http://127.0.0.1:8420/v1/runtime/models".to_owned(),
            models,
        ),
    ]);
    let network = StubNetwork::new(routes);
    let scripted = Scripted::new(vec![
        ("/v1/runtime/events", VecDeque::from([runtime_events()])),
        ("/v1/messages", VecDeque::from(messages)),
    ]);
    let mut app = Headless::start(EngineConfig {
        viewport: nsh_engine::Size::new(nsh_engine::Points(1200.0), nsh_engine::Points(800.0)),
        network: Some(Arc::new(network)),
        context: EngineContext::default().with(Streams(Arc::new(scripted))),
        ..EngineConfig::new(Root::of::<tensa_studio_native::App>())
    })
    .unwrap();
    // The first frames mount the shell; a step waits for the app to be quiet,
    // not for its first layout.
    app.wait_for("text:Message the model…").unwrap();
    app
}

/// Whether a text on screen contains `needle` (a text node may hold several
/// lines, as the reasoning's does).
fn shows_containing(app: &Headless, needle: &str) -> bool {
    app.screen()
        .texts()
        .iter()
        .any(|text| text.contains(needle))
}

#[test]
fn return_sends_a_message_and_the_reply_streams_in_as_markdown() {
    let mut app = start(vec![reply_lines("Hello from the stream", true)]);
    app.type_text("text:Message the model…", "Hi").unwrap();
    app.submit("text:Hi").unwrap();
    app.wait_until("the reply", WAIT, |screen| {
        screen.shows("Hello from the stream")
    })
    .unwrap();
    assert!(shows_containing(&app, "Let me think."));
    assert!(app.screen().shows("Hi"));
    // The reply is complete: the composer offers Send again.
    app.wait_until("Send again", WAIT, |screen| {
        screen.matches("role:button[Send]").unwrap()
    })
    .unwrap();
    assert_eq!(app.screen().count("role:button[Stop]").unwrap(), 0);
}

#[test]
fn stop_keeps_what_arrived_and_frees_the_composer() {
    let mut app = start(vec![reply_lines("Partial reply", false)]);
    app.type_text("text:Message the model…", "Hi").unwrap();
    app.press("role:button[Send]").unwrap();
    app.wait_until("the partial reply", WAIT, |screen| {
        screen.shows("Partial reply")
    })
    .unwrap();
    assert!(app.screen().matches("role:button[Stop]").unwrap());
    app.press("role:button[Stop]").unwrap();
    app.wait_until("Send again", WAIT, |screen| {
        screen.matches("role:button[Send]").unwrap()
    })
    .unwrap();
    assert!(app.screen().shows("Partial reply"));
    assert_eq!(app.screen().count("role:button[Stop]").unwrap(), 0);
}

/// A reply that ran out of tokens and is continued by a prefill segment.
fn truncated_then_continued() -> Vec<Vec<Line>> {
    let mut first = reply_lines("Part one,", false);
    first.push((
        "message_delta",
        r#"{"type":"message_delta","delta":{"stop_reason":"max_tokens"},"usage":{"output_tokens":8}}"#,
    ));
    first.push(("message_stop", r#"{"type":"message_stop"}"#));
    let second = vec![
        (
            "message_start",
            r#"{"type":"message_start","message":{"usage":{"input_tokens":20,"cache_read_input_tokens":8}}}"#,
        ),
        (
            "content_block_delta",
            r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":" part two."}}"#,
        ),
        (
            "message_delta",
            r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":4}}"#,
        ),
        ("message_stop", r#"{"type":"message_stop"}"#),
    ];
    vec![first, second]
}

#[test]
fn a_reply_that_runs_out_of_tokens_is_continued_until_it_ends() {
    let mut app = start(truncated_then_continued());
    app.type_text("text:Message the model…", "Go on").unwrap();
    app.press("role:button[Send]").unwrap();
    app.wait_until("the continued reply", WAIT, |screen| {
        screen.shows("Part one, part two.")
    })
    .unwrap();
    app.wait_until("Send again", WAIT, |screen| {
        screen.matches("role:button[Send]").unwrap()
    })
    .unwrap();
    assert!(app.screen().shows("Go on"));
    // The conversation is saved once the reply is complete.
    app.wait_until("saved", WAIT, |screen| {
        screen.shows("New conversation") || screen.shows("Go on")
    })
    .unwrap();
}

#[test]
fn a_conversation_is_renamed_through_its_pencil_and_deleted_through_its_trash() {
    let mut app = start(vec![]);
    app.press("role:button[New conversation] >> nth=0").unwrap();
    app.wait_for("label:Rename conversation").unwrap();
    app.press("label:Rename conversation").unwrap();
    app.wait_for("label:Title").unwrap();
    app.clear("label:Title").unwrap();
    app.type_text("label:Title", "Borrow checker notes")
        .unwrap();
    app.press("role:button[Save]").unwrap();
    app.wait_for("text:Borrow checker notes").unwrap();
    app.wait_until("the dialog closed", WAIT, |screen| {
        !screen.matches("label:Title").unwrap()
    })
    .unwrap();
    // Two conversations now: the one at hand and the new one, both listed.
    app.wait_until("the renamed one is listed", WAIT, |screen| {
        screen.count("role:button[Borrow checker notes]").unwrap() == 1
            && screen.count("role:button[New conversation]").unwrap() >= 1
    })
    .unwrap();
    app.on_dialog(|_| nsh_testing::DialogAnswer::Press("Delete".to_owned()));
    app.press("label:Delete conversation >> nth=0").unwrap();
    app.wait_until("one conversation fewer", WAIT, |screen| {
        screen.count("label:Delete conversation").unwrap() == 1
    })
    .unwrap();
    assert!(!app.screen().shows("Borrow checker notes"));
}

#[test]
fn the_settings_dialog_saves_and_closes() {
    let mut app = start(vec![]);
    app.press("label:Settings").unwrap();
    app.wait_for("label:Max tokens").unwrap();
    app.type_text("label:Max tokens", "2048").unwrap();
    app.press("role:button[Save]").unwrap();
    app.wait_until("the dialog closed", WAIT, |screen| {
        !screen.matches("label:Max tokens").unwrap()
    })
    .unwrap();
    assert_eq!(app.screen().count("Dismiss").unwrap(), 0, "no error banner");
}

/// A WAV the stand-in answers (a header and a few bytes; nothing plays it
/// headless).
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

#[test]
fn generating_speech_plays_the_clip_and_lists_it() {
    let history = {
        let mut response = StubResponse::default();
        response.status = 200;
        response.body = br#"{"items":[{"id":"art-old","capability":"tts","modelId":"voxcpm2-8bit","mimeType":"audio/wav","extension":"wav","sizeBytes":10,"title":"Earlier clip","createdAtUnixS":5}]}"#
            .to_vec();
        response
    };
    let mut app = start_with(
        vec![],
        vec![
            (
                "POST http://127.0.0.1:8420/v1/audio/speech",
                wav_response("art-9"),
            ),
            (
                "GET http://127.0.0.1:8420/v1/history?capability=tts&limit=50",
                history,
            ),
        ],
    );
    app.press("role:button[Speech]").unwrap();
    app.wait_for("text:Text").unwrap();
    app.type_text("text:Text", "Welcome to the studio").unwrap();
    app.press("role:button[Generate]").unwrap();
    app.wait_for("text:Welcome to the studio").unwrap();
    app.wait_until("the clip plays", WAIT, |_| true).unwrap();
    let calls = app.audio_calls();
    let opened = calls
        .iter()
        .any(|call| call.command == "open" && call.src.ends_with("/v1/artifacts/art-9"));
    assert!(opened, "the player opened the artifact: {calls:?}");
    assert!(
        calls
            .iter()
            .any(|call| matches!(call.command, "play" | "resume")),
        "and plays it: {calls:?}"
    );
    app.wait_for("text:Earlier clip").unwrap();
    // The latest clip is listed too, with what it says.
    assert!(app.screen().count("text:Welcome to the studio").unwrap() >= 2);
}

#[test]
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "a test writes its fixture before the engine, which the async file system needs"
)]
fn transcribing_a_picked_file_shows_what_was_said() {
    let file = std::env::temp_dir().join("tensa-studio-flow-clip.wav");
    std::io::Write::write_all(&mut std::fs::File::create(&file).unwrap(), b"RIFFfake").unwrap();
    let mut transcript = StubResponse::default();
    transcript.status = 200;
    transcript.body = br#"{"text":"hello there","language":"en","duration":1.2,"words":[{"text":"hello","start":0.0,"end":0.5},{"text":"there","start":0.6,"end":1.1}],"metrics":{"realtimeFactor":40.5}}"#
        .to_vec();
    let mut app = start_with(
        vec![],
        vec![(
            "POST http://127.0.0.1:8420/v1/audio/transcriptions",
            transcript,
        )],
    );
    app.on_pick_paths(vec![file]).unwrap();
    app.press("role:button[ASR]").unwrap();
    app.press("role:button[Choose a file]").unwrap();
    app.wait_for("text:tensa-studio-flow-clip.wav").unwrap();
    app.press("role:button[Transcribe]").unwrap();
    app.wait_for("text:hello there").unwrap();
    assert!(
        app.screen()
            .shows("2 words · 1.2 s of audio · 40.5× real time")
    );
    app.wait_for("text:there").unwrap();
}

#[test]
fn the_runtimes_events_reach_the_header_and_the_runtime_page() {
    let mut app = start(vec![]);
    app.wait_until("the model pill", WAIT, |screen| {
        screen.shows("qwen4-35b-a3b · ready")
    })
    .unwrap();
    assert!(app.screen().shows("M5 Pro"));
    app.press("role:button[Runtime]").unwrap();
    app.wait_until("the runtime page", WAIT, |screen| {
        screen.shows("chat · 1 KiB of 1 KiB")
    })
    .unwrap();
    assert!(app.screen().shows("ready"));
    // Back on the chat, the page it kept is still there.
    app.press("role:button[Chat]").unwrap();
    app.wait_until("the composer", WAIT, |screen| {
        screen.matches("text:Message the model…").unwrap()
    })
    .unwrap();
}
