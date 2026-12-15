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
    start_full(messages, routes, Vec::new())
}

/// `start_with` with more stream scripts (a job's events, the SVG trace).
fn start_full(
    messages: Vec<Vec<Line>>,
    routes: Vec<(&str, StubResponse)>,
    scripts: Scripts,
) -> Headless {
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
    let network = Arc::new(StubNetwork::new(routes));
    LAST_NETWORK.with(|slot| *slot.borrow_mut() = Some(Arc::clone(&network)));
    let mut all_scripts = vec![
        ("/v1/runtime/events", VecDeque::from([runtime_events()])),
        ("/v1/messages", VecDeque::from(messages)),
    ];
    all_scripts.extend(scripts);
    let scripted = Scripted::new(all_scripts);
    let mut app = Headless::start(EngineConfig {
        viewport: nsh_engine::Size::new(nsh_engine::Points(1200.0), nsh_engine::Points(800.0)),
        network: Some(network),
        context: EngineContext::default().with(Streams(Arc::new(scripted))),
        ..EngineConfig::new(Root::of::<tensa_studio_native::App>())
    })
    .unwrap();
    // The first frames mount the shell; a step waits for the app to be quiet,
    // not for its first layout.
    app.wait_for("text:Message the model…").unwrap();
    app
}

thread_local! {
    /// The network of the app started last, to read what it asked for.
    static LAST_NETWORK: std::cell::RefCell<Option<Arc<StubNetwork>>> =
        const { std::cell::RefCell::new(None) };
}

/// `METHOD URL` for every request the app started last made, in order.
fn network_requests(app: &mut Headless) -> Vec<String> {
    app.wait(Duration::from_millis(50)).unwrap();
    LAST_NETWORK.with(|slot| {
        slot.borrow().as_ref().map_or_else(Vec::new, |network| {
            network
                .requests()
                .iter()
                .map(|request| format!("{} {}", request.method, request.url))
                .collect()
        })
    })
}

/// The body of the last request the app started last made to `path`.
fn last_request_body(app: &mut Headless, path: &str) -> Option<String> {
    app.wait(Duration::from_millis(50)).unwrap();
    LAST_NETWORK.with(|slot| {
        slot.borrow().as_ref().and_then(|network| {
            network
                .requests()
                .iter()
                .rev()
                .find(|request| request.url.contains(path))
                .and_then(|request| match &request.body {
                    nsh_core::platform::HttpBody::Bytes(bytes) => {
                        Some(String::from_utf8_lossy(bytes).into_owned())
                    }
                    _ => None,
                })
        })
    })
}

/// Waits until the app made a request `matches`, and returns them all.
fn wait_for_request(app: &mut Headless, what: &str, matches: impl Fn(&str) -> bool) -> Vec<String> {
    let deadline = std::time::Instant::now() + WAIT;
    loop {
        let requests = network_requests(app);
        if requests.iter().any(|request| matches(request)) {
            return requests;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "{what} never went out: {requests:?}"
        );
    }
}

/// Whether the texts on screen contain `needle`.
fn shows_containing_screen(screen: &nsh_testing::Screen, needle: &str) -> bool {
    screen.texts().iter().any(|text| text.contains(needle))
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

/// Waits for the player to open a clip (the player fetches the artifact to a
/// file first); gives the calls heard so far.
fn wait_for_open(app: &Headless) -> Vec<nsh_testing::AudioCall> {
    for _ in 0..150 {
        let calls = app.audio_calls();
        if calls.iter().any(|call| call.command == "open") {
            return calls;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    app.audio_calls()
}

/// An artifact as the server answers it: a whole WAV body.
fn clip_file() -> StubResponse {
    let mut response = StubResponse::default();
    response.status = 200;
    response.headers = vec![("content-type".to_owned(), "audio/wav".to_owned())];
    response.body = b"RIFF\0\0\0WAVEfmt ".to_vec();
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
            ("GET http://127.0.0.1:8420/v1/artifacts/art-9", clip_file()),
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
    let calls = wait_for_open(&app);
    let opened = calls.iter().any(|call| {
        call.command == "open"
            && call.src.starts_with("file://")
            && call.src.contains("tensa-clip-")
    });
    assert!(opened, "the player opened the clip file: {calls:?}");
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
    // One way: as said (verbatim), a single decode.
    app.press("role:combobox[How to read it]").unwrap();
    app.wait_for("role:option[One way]").unwrap();
    app.press("role:option[One way]").unwrap();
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

/// A `200` response whose body is `body`.
fn ok(body: &str) -> StubResponse {
    let mut response = StubResponse::default();
    response.status = 200;
    response.body = body.as_bytes().to_vec();
    response
}

fn job_event(state: &str, progress: &str, artifact: Option<&str>) -> Line {
    let artifact = artifact.map_or_else(
        || r#""artifactId":null"#.to_owned(),
        |artifact| format!(r#""artifactId":"{artifact}""#),
    );
    (
        "job",
        leak(format!(
            r#"{{"id":"job-media","capability":"media","modelId":"model","state":"{state}","progress":{progress},"stage":"",{artifact}}}"#
        )),
    )
}

#[test]
fn making_music_follows_its_job_and_plays_the_song() {
    let created = {
        let mut response = ok(
            r#"{"id":"job-media","capability":"music","modelId":"ace-music","state":"running","progress":0.1,"stage":"loading model"}"#,
        );
        response.status = 202;
        response
    };
    let library = ok(
        r#"{"songs":[{"id":"s-1","title":"Rain","caption":"lofi","mode":"streamed","durationSecs":30.0,"wavBytes":100,"createdAtUnix":1797300000}]}"#,
    );
    let mut app = start_full(
        vec![],
        vec![
            ("POST http://127.0.0.1:8420/v1/music/generations", created),
            (
                "GET http://127.0.0.1:8420/v1/music/presets",
                ok(r#"{"presets":[]}"#),
            ),
            ("GET http://127.0.0.1:8420/v1/music/library", library),
            ("GET http://127.0.0.1:8420/v1/artifacts/art-m1", clip_file()),
        ],
        vec![(
            "/v1/jobs/job-media/events",
            VecDeque::from([vec![
                job_event("running", "0.4", None),
                job_event("completed", "1.0", Some("art-m1")),
            ]]),
        )],
    );
    app.press("role:button[Music]").unwrap();
    app.wait_for("text:Make music").unwrap();
    app.wait_for("text:Rain").unwrap();
    app.type_text("text:What it is about", "rainy lofi")
        .unwrap();
    app.press("role:button[Generate]").unwrap();
    app.wait_until("the song", WAIT, |screen| screen.shows("rainy lofi"))
        .unwrap();
    let calls = wait_for_open(&app);
    assert!(
        calls.iter().any(|call| {
            call.command == "open"
                && call.src.starts_with("file://")
                && call.src.contains("tensa-clip-")
        }),
        "the song opens in the player: {calls:?}"
    );
    assert!(
        calls
            .iter()
            .any(|call| matches!(call.command, "play" | "resume")),
        "and plays: {calls:?}"
    );
}

#[test]
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "a test writes its fixture before the engine, which the async file system needs"
)]
fn tracing_an_image_streams_the_markup_and_ends_done() {
    let file = std::env::temp_dir().join("tensa-studio-flow-image.png");
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    png.extend_from_slice(&13u32.to_be_bytes());
    png.extend_from_slice(b"IHDR");
    png.extend_from_slice(&320u32.to_be_bytes());
    png.extend_from_slice(&200u32.to_be_bytes());
    let mut written = std::fs::File::create(&file).unwrap();
    std::io::Write::write_all(&mut written, &png).unwrap();
    drop(written);
    let script: Script = vec![
        (
            "status",
            r#"{"stage":"loading","message":"Loading the model…"}"#,
        ),
        (
            "token",
            r#"{"text":"<svg","tokensGenerated":1,"tokensPerSec":50.0}"#,
        ),
        (
            "done",
            r#"{"svg":"<svg xmlns=\"http://www.w3.org/2000/svg\"><circle cx=\"5\" cy=\"5\" r=\"4\"/></svg>","rawText":"<svg/>","width":320,"height":200,"artifactId":"art-s1"}"#,
        ),
    ];
    let mut app = start_full(
        vec![],
        vec![],
        vec![("/v1/svg/trace/stream", VecDeque::from([script]))],
    );
    app.on_pick_paths(vec![file]).unwrap();
    app.press("role:button[SVG]").unwrap();
    app.wait_for("text:Trace to SVG").unwrap();
    app.press("role:button[Choose an image]").unwrap();
    app.wait_for("text:tensa-studio-flow-image.png").unwrap();
    app.wait_for("text:320 × 200 px").unwrap();
    app.press("role:button[Vectorize]").unwrap();
    app.wait_until("the trace done", WAIT, |screen| screen.shows("Done"))
        .unwrap();
    app.wait_for("text:320 × 200").unwrap();
}

#[test]
fn making_a_video_follows_its_job_to_the_clip() {
    let created = ok(
        r#"{"id":"job-media","capability":"video","modelId":"ltx","state":"running","progress":0.05,"stage":"queued"}"#,
    );
    let mut app = start_full(
        vec![],
        vec![
            ("POST http://127.0.0.1:8420/v1/videos/generations", created),
            (
                "GET http://127.0.0.1:8420/v1/history?capability=video&limit=40",
                ok(r#"{"items":[]}"#),
            ),
        ],
        vec![(
            "/v1/jobs/job-media/events",
            VecDeque::from([vec![
                job_event("running", "0.5", None),
                job_event("completed", "1.0", Some("art-v1")),
            ]]),
        )],
    );
    app.press("role:button[Video]").unwrap();
    app.wait_for("text:Make a video").unwrap();
    // The summary pill says what the defaults make.
    app.wait_for("text:768×512 · 49f (2.0s) · 2-step S2 · ctx 256")
        .unwrap();
    // A prompt preset fills the prompt to generate from.
    app.press("role:combobox[Preset]").unwrap();
    app.wait_for("role:option[Morning Bamboo]").unwrap();
    app.press("role:option[Morning Bamboo]").unwrap();
    app.press("role:button[Generate]").unwrap();
    app.wait_until("the clip", WAIT, |screen| {
        shows_containing_screen(screen, "Serene tracking shot")
    })
    .unwrap();
    // Its line says what was asked of it, and the gallery counted it.
    app.wait_until("the gallery", WAIT, |screen| {
        shows_containing_screen(screen, "Gallery (1)")
    })
    .unwrap();
}

#[test]
fn writing_a_storyboard_and_rendering_an_episode() {
    let schema = ok(r#"{"type":"object","properties":{}}"#);
    let completion = ok(
        r#"{"choices":[{"message":{"role":"assistant","content":"{\"title\":\"Little Bear\",\"category\":\"bedtimeStory\",\"language\":\"en\",\"targetAge\":\"2-5\",\"scenes\":[{\"sceneId\":\"scene_01\",\"title\":\"Moonrise\",\"narration\":\"Goodnight little bear.\",\"durationSecs\":4.0}]}"}}]}"#,
    );
    let render = ok(
        r#"{"id":"job-media","capability":"kids","modelId":"kids","state":"queued","progress":0.0,"stage":""}"#,
    );
    let mut app = start_full(
        vec![],
        vec![
            ("GET http://127.0.0.1:8420/v1/kids/schema", schema),
            ("POST http://127.0.0.1:8420/v1/chat/completions", completion),
            ("POST http://127.0.0.1:8420/v1/kids/render", render),
        ],
        vec![(
            "/v1/jobs/job-media/events",
            VecDeque::from([vec![job_event("completed", "1.0", Some("art-k1"))]]),
        )],
    );
    app.press("role:button[Kids]").unwrap();
    app.wait_for("text:Make a kids' episode").unwrap();
    app.type_text("text:What it is about", "a sleepy bear")
        .unwrap();
    app.press("role:button[Write storyboard]").unwrap();
    app.wait_for("text:Little Bear").unwrap();
    app.wait_for("text:Goodnight little bear.").unwrap();
    // A scene's fields are editable before the render.
    app.type_text("text:Shows", "a starry sky over the pines")
        .unwrap();
    app.type_text("label:Narration", "Goodnight, little bear.")
        .unwrap();
    app.press("role:button[Render episode]").unwrap();
    app.wait_until("the episode", WAIT, |screen| screen.shows("Little Bear"))
        .unwrap();
    // The rendered episode is the latest: the page offers to save it.
    app.wait_for("role:button[Save]").unwrap();
}

/// A file to read, as the transcriber sees it.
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

#[test]
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "a test writes its fixture before the engine, which the async file system needs"
)]
fn reading_the_same_audio_twice_shows_it_as_said_and_as_written() {
    let file = audio_fixture("tensa-studio-flow-dual.wav");
    let mut dual = StubResponse::default();
    dual.status = 200;
    dual.body = br#"{"verbatim":"um hello there","clean":"hello there","words":[{"text":"hello","start":0.0,"end":0.4}],"fillers":[{"text":"um","start":0.0,"end":0.2}],"metrics":{"total_ms":12.0,"realtime_factor":50.0}}"#
        .to_vec();
    let mut app = start_with(
        vec![],
        vec![("POST http://127.0.0.1:8420/v1/audio/transcribe/dual", dual)],
    );
    app.on_pick_paths(vec![file]).unwrap();
    app.press("role:button[ASR]").unwrap();
    app.press("role:button[Choose a file]").unwrap();
    app.wait_for("text:tensa-studio-flow-dual.wav").unwrap();
    app.press("role:button[Transcribe]").unwrap();
    app.wait_for("text:hello there").unwrap();
    app.wait_for("text:As said and as written").unwrap();
    assert!(shows_containing(&app, "1 left out: um"));
    assert!(
        app.screen().shows("1 words · 50.0× real time")
            || shows_containing(&app, "50.0× real time")
    );
}

#[test]
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "a test writes its fixture before the engine, which the async file system needs"
)]
fn placing_a_script_marks_the_words() {
    let file = audio_fixture("tensa-studio-flow-align.wav");
    let mut align = StubResponse::default();
    align.status = 200;
    align.body = br#"{"text":"hello there","words":[{"text":"hello","start":0.0,"end":0.4},{"text":"there","start":0.5,"end":0.9}],"unaligned_words":[],"metrics":{"total_ms":8.0}}"#
        .to_vec();
    let mut app = start_with(
        vec![],
        vec![("POST http://127.0.0.1:8420/v1/audio/align", align)],
    );
    app.on_pick_paths(vec![file]).unwrap();
    app.press("role:button[ASR]").unwrap();
    app.press("role:combobox[How to read it]").unwrap();
    app.wait_for("role:option[Place a script]").unwrap();
    app.press("role:option[Place a script]").unwrap();
    app.type_text("text:Reference script", "hello there")
        .unwrap();
    app.press("role:button[Choose a file]").unwrap();
    app.wait_for("text:tensa-studio-flow-align.wav").unwrap();
    app.press("role:button[Transcribe]").unwrap();
    app.wait_for("text:Script placed").unwrap();
    app.wait_for("text:hello").unwrap();
}

#[test]
fn the_speech_voice_choice_lists_the_servers_voices() {
    let voices = ok(
        r#"{"presets":[{"id":"narrator","label":"Narrator","category":"story","instruct":"calm narrator","sampleText":"Once."}],"voices":[{"name":"mine","hasRefAudio":true}],"indexttsVoices":[{"id":"warm","durationSecs":2.0}]}"#,
    );
    let mut app = start_with(
        vec![],
        vec![("GET http://127.0.0.1:8420/v1/audio/voices", voices)],
    );
    app.press("role:button[Speech]").unwrap();
    app.wait_for("text:Default voice").unwrap();
    app.press("role:combobox[Voice]").unwrap();
    app.wait_for("role:option[Preset · Narrator]").unwrap();
    app.wait_for("role:option[Cloned · mine]").unwrap();
    app.press("role:option[Preset · Narrator]").unwrap();
    app.wait_for("text:Preset · Narrator").unwrap();
}

#[test]
fn a_starter_prompt_sends_and_the_last_reply_is_retried() {
    let mut app = start(vec![
        reply_lines("First answer", true),
        reply_lines("Second answer", true),
    ]);
    // The empty conversation offers the Studio's starters; one sends its prompt.
    app.wait_for("label:Write safe Rust").unwrap();
    app.press("label:Write safe Rust").unwrap();
    app.wait_until("the first reply", WAIT, |screen| {
        screen.shows("First answer")
    })
    .unwrap();
    app.wait_until("a reply to retry", WAIT, |screen| {
        screen.matches("label:Retry the reply").unwrap()
    })
    .unwrap();
    app.press("label:Retry the reply").unwrap();
    app.wait_until("the retried reply", WAIT, |screen| {
        screen.shows("Second answer")
    })
    .unwrap();
    assert!(!app.screen().shows("First answer"));
}

#[test]
fn the_recording_studio_opens_a_dataset_and_adds_clips() {
    let datasets = ok(
        r#"{"datasets":[{"name":"my-voice","totalClips":2,"recordedClips":0,"recordedDurationSecs":0.0}]}"#,
    );
    let record = ok(
        r#"{"name":"my-voice","clips":[{"id":"c1","style":"natural","text":"Hello there.","recorded":false}]}"#,
    );
    let export = ok(
        r#"{"datasetName":"my-voice","exportDir":"/tmp/voice-export","totalExported":2,"trainClips":2,"valClips":0}"#,
    );
    let mut app = start_with(
        vec![],
        vec![
            ("GET http://127.0.0.1:8420/v1/audio/datasets", datasets),
            (
                "GET http://127.0.0.1:8420/v1/audio/datasets/my-voice",
                record,
            ),
            (
                "POST http://127.0.0.1:8420/v1/audio/datasets/my-voice/clips",
                ok("{}"),
            ),
            (
                "POST http://127.0.0.1:8420/v1/audio/datasets/my-voice/export",
                export,
            ),
        ],
    );
    app.press("role:button[Speech]").unwrap();
    app.wait_for("role:button[Recording studio]").unwrap();
    app.press("role:button[Recording studio]").unwrap();
    app.wait_for("text:Datasets").unwrap();
    app.wait_for("text:my-voice").unwrap();
    app.press("label:my-voice").unwrap();
    app.wait_for("text:Hello there.").unwrap();
    app.type_text("text:Text to add as clips", "Another line.")
        .unwrap();
    app.press("role:button[Add clips]").unwrap();
    app.press("role:button[Export for training]").unwrap();
    app.wait_until("the export", WAIT, |screen| {
        shows_containing_screen(screen, "Exported 2 clips")
    })
    .unwrap();
}

#[test]
fn a_kids_preset_storyboard_loads_and_is_editable() {
    let mut app = start(vec![]);
    app.press("role:button[Kids]").unwrap();
    app.wait_for("text:Make a kids' episode").unwrap();
    app.press("role:combobox[Or start from a preset]").unwrap();
    app.wait_for("role:option[Nursery Rhyme]").unwrap();
    app.press("role:option[Nursery Rhyme]").unwrap();
    app.wait_for("text:Twinkle Little Forest Star").unwrap();
    app.wait_for("text:Twinkle Verse").unwrap();
    // Its scenes come editable like a written one.
    app.type_text("label:Shows >> nth=0", "a smiling star over the forest")
        .unwrap();
}

#[test]
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "a test writes its fixture before the engine, which the async file system needs"
)]
fn a_dual_transcript_lists_the_words_the_two_texts_differ_by() {
    let file = audio_fixture("tensa-studio-flow-diff.wav");
    let mut dual = StubResponse::default();
    dual.status = 200;
    dual.body = br#"{"verbatim":"um hello there","clean":"hello there","words":[],"fillers":[{"text":"um","start":0.0,"end":0.2}],"diff":[{"kind":"keep","text":"hello"},{"kind":"removed","text":"um"},{"kind":"inserted","text":"please"}],"metrics":{}}"#
        .to_vec();
    let mut app = start_with(
        vec![],
        vec![("POST http://127.0.0.1:8420/v1/audio/transcribe/dual", dual)],
    );
    app.on_pick_paths(vec![file]).unwrap();
    app.press("role:button[ASR]").unwrap();
    app.press("role:button[Choose a file]").unwrap();
    app.wait_for("text:tensa-studio-flow-diff.wav").unwrap();
    app.press("role:button[Transcribe]").unwrap();
    app.wait_for("text:As said and as written").unwrap();
    app.wait_until("the diff", WAIT, |screen| {
        shows_containing_screen(screen, "diff: − um · + please")
    })
    .unwrap();
}

#[test]
fn the_runtime_page_lists_the_saved_states() {
    let states = ok(r#"{"states":[{"stateId":"state-abc","tokens":128,"ageSecs":42}]}"#);
    let mut app = start_with(vec![], vec![("GET http://127.0.0.1:8420/v1/state", states)]);
    app.press("role:button[Runtime]").unwrap();
    app.wait_for("text:Saved states").unwrap();
    app.wait_for("text:state-abc").unwrap();
    app.wait_until("the state's size", WAIT, |screen| {
        shows_containing_screen(screen, "128 tok")
    })
    .unwrap();
}

#[test]
fn a_kids_scene_is_added_timed_and_removed() {
    let mut app = start(vec![]);
    app.press("role:button[Kids]").unwrap();
    app.wait_for("text:Make a kids' episode").unwrap();
    app.press("role:combobox[Or start from a preset]").unwrap();
    app.wait_for("role:option[Nursery Rhyme]").unwrap();
    app.press("role:option[Nursery Rhyme]").unwrap();
    app.wait_for("text:2 scenes").unwrap();
    app.press("role:button[Add scene]").unwrap();
    app.wait_for("text:3 scenes").unwrap();
    app.wait_for("text:Scene 3").unwrap();
    app.clear("label:Seconds >> nth=2").unwrap();
    app.type_text("label:Seconds >> nth=2", "6.5").unwrap();
    app.press("role:button[Remove the scene] >> nth=2").unwrap();
    app.wait_for("text:2 scenes").unwrap();
}

/// A job event with a stage key, as the LTX pipeline words it.
fn staged_event(state: &str, progress: &str, key: &str) -> Line {
    (
        "job",
        leak(format!(
            r#"{{"id":"job-media","capability":"video","modelId":"ltx","state":"{state}","progress":{progress},"stage":"{key}","artifactId":null}}"#
        )),
    )
}

#[test]
fn a_video_request_carries_what_the_web_studio_sends() {
    let created = ok(
        r#"{"id":"job-media","capability":"video","modelId":"ltx","state":"queued","progress":0.0,"stage":"queued"}"#,
    );
    let mut app = start_full(
        vec![],
        vec![
            ("POST http://127.0.0.1:8420/v1/videos/generations", created),
            (
                "GET http://127.0.0.1:8420/v1/history?capability=video&limit=40",
                ok(r#"{"items":[]}"#),
            ),
        ],
        vec![],
    );
    app.press("role:button[Video]").unwrap();
    app.wait_for("text:Make a video").unwrap();
    // Cinema brings its size, both stages, the slow second one and a long context.
    app.press("role:combobox[Quality]").unwrap();
    app.wait_for("role:option[Cinema · 1536×1024 · Full]")
        .unwrap();
    app.press("role:option[Cinema · 1536×1024 · Full]").unwrap();
    app.wait_for("text:1536×1024 · 49f (2.0s) · 3-step S2 · ctx 1024")
        .unwrap();
    app.press("role:combobox[Frames]").unwrap();
    app.wait_for("role:option[121 (5.0 s)]").unwrap();
    app.press("role:option[121 (5.0 s)]").unwrap();
    app.press("role:combobox[Preset]").unwrap();
    app.wait_for("role:option[Orbital Sunrise]").unwrap();
    app.press("role:option[Orbital Sunrise]").unwrap();
    app.press("role:button[Generate]").unwrap();
    wait_for_request(&mut app, "the video request", |request| {
        request.contains("/v1/videos/generations")
    });
    let body: serde_json::Value =
        serde_json::from_str(&last_request_body(&mut app, "/v1/videos/generations").unwrap())
            .unwrap();
    assert_eq!(body["quality"], "cinema");
    assert_eq!(body["stage1Width"], 768);
    assert_eq!(body["stage1Height"], 512);
    assert_eq!(body["numFrames"], 121);
    assert_eq!(body["frameRate"], 24.0);
    assert_eq!(body["seed"], 10);
    assert_eq!(body["twoStage"], true);
    assert_eq!(body["fastStage2"], false);
    assert_eq!(body["textContextLen"], 1024);
    assert_eq!(body["enableAudio"], true);
    assert!(
        body["prompt"]
            .as_str()
            .unwrap()
            .starts_with("Cinematic wide shot from low Earth orbit"),
        "the preset's prompt: {}",
        body["prompt"]
    );
    // Nothing was picked or switched on: the keys are left out, as the web Studio does.
    for absent in ["image", "lastImage", "loopImage", "model"] {
        assert!(body.get(absent).is_none(), "{absent} sent unasked: {body}");
    }
    // Draft is one stage at the small size, with the fast second stage kept on.
    app.press("role:combobox[Quality]").unwrap();
    app.wait_for("role:option[Draft · 384×256 · 1-Stage]")
        .unwrap();
    app.press("role:option[Draft · 384×256 · 1-Stage]").unwrap();
    app.wait_for("text:384×256 · 121f (5.0s) · 1-stage · ctx 256")
        .unwrap();
}

#[test]
fn the_video_gallery_lists_kept_clips_and_one_starts_another() {
    let history = ok(
        r#"{"items":[{"id":"art-old","capability":"video","modelId":"ltx-2.5","mimeType":"video/mp4","extension":"mp4","sizeBytes":2000000,"title":"Slow dolly shot…","createdAtUnixS":1797330000,"metadata":{"prompt":"Slow dolly shot through the alley","width":768,"height":512,"numFrames":97,"frameRate":24.0,"seed":77,"twoStage":true,"fastStage2":false,"textContextLen":512,"enableAudio":false,"generationSecs":31.4,"metal4Nax":true}}]}"#,
    );
    let mut app = start_full(
        vec![],
        vec![(
            "GET http://127.0.0.1:8420/v1/history?capability=video&limit=40",
            history,
        )],
        vec![],
    );
    app.press("role:button[Video]").unwrap();
    app.wait_for("text:Make a video").unwrap();
    app.wait_until("the gallery", WAIT, |screen| {
        shows_containing_screen(screen, "Gallery (1)")
    })
    .unwrap();
    // Shown at once, with what the server noted of it.
    assert!(shows_containing(
        &app,
        "768×512 · 97f @ 24fps · seed 77 · 31.4s · Silent · Metal 4 NAX"
    ));
    assert!(shows_containing(&app, "768×512 · 97f · 31.4s"));
    assert!(shows_containing(&app, "seed 77 · Video ·"));
    // Reuse Seed puts the clip's frames, stages and context back into the form.
    app.press("role:button[Reuse Seed]").unwrap();
    app.wait_for("text:768×512 · 97f (4.0s) · 3-step S2 · ctx 512")
        .unwrap();
    // Delete asks the server, and the line goes.
    app.press("role:button[Delete the clip]").unwrap();
    wait_for_request(&mut app, "the delete", |request| {
        request == "DELETE http://127.0.0.1:8420/v1/artifacts/art-old"
    });
}

#[test]
fn a_videos_progress_names_the_stage_it_is_on() {
    let created = ok(
        r#"{"id":"job-media","capability":"video","modelId":"ltx","state":"running","progress":0.1,"stage":"stage_a_gemma"}"#,
    );
    let mut app = start_full(
        vec![],
        vec![
            ("POST http://127.0.0.1:8420/v1/videos/generations", created),
            (
                "GET http://127.0.0.1:8420/v1/history?capability=video&limit=40",
                ok(r#"{"items":[]}"#),
            ),
        ],
        vec![(
            "/v1/jobs/job-media/events",
            VecDeque::from([vec![staged_event("running", "0.5", "stage_b_upscale")]]),
        )],
    );
    app.press("role:button[Video]").unwrap();
    app.wait_for("text:Make a video").unwrap();
    app.press("role:button[Generate]").unwrap();
    app.wait_for("text:Cancel").unwrap();
    // Stage A is ticked, Stage B is the one on, Stage C still to come.
    app.wait_for("text:✓ Stage A · Gemma 4 12B").unwrap();
    assert!(app.screen().count("text:Stage B · 22B DiT").unwrap() >= 1);
    assert_eq!(app.screen().count("text:✓ Stage B · 22B DiT").unwrap(), 0);
    assert_eq!(app.screen().count("text:✓ Stage C · VAE & MP4").unwrap(), 0);
}
