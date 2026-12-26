//! The SVG page's parity with the web Studio: a kept trace loads with its
//! image, name and view; the partial SVG draws while the trace streams;
//! Trace waits for an image; a sample sets the temperature; the request
//! carries the knobs clamped. The network is a stub and the trace is a
//! script, through `tests/common`.

#![allow(clippy::unwrap_used)]

mod common;

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};

use common::*;
use nsh_core::{Checked, Point, Points, element::EngineContext, file_dialog::FileRequest};
use nsh_engine::{EngineConfig, Root};
use nsh_testing::{DragOptions, Headless, StubNetwork, StubResponse};
use tensa_studio_native::api::{
    Streams,
    sse::{EventRx, EventSource, SseError, SseEvent, StreamRequest},
};

/// What the streams' requests carried: each stream's URL and body.
type Bodies = Arc<Mutex<Vec<(String, String)>>>;

/// The test's end of a stream: where its events go.
type Sender = tokio::sync::mpsc::Sender<Result<SseEvent, SseError>>;

/// A stream the test feeds itself, one event at a time: the app's open of
/// its suffix is kept as a sender.
#[derive(Clone)]
struct Held {
    suffix: &'static str,
    senders: Arc<Mutex<Vec<Sender>>>,
}

impl Held {
    fn new(suffix: &'static str) -> Self {
        Self {
            suffix,
            senders: Arc::default(),
        }
    }

    /// Whether the app has opened the stream yet.
    fn opened(&self) -> bool {
        !self.senders.lock().unwrap().is_empty()
    }

    /// Sends one event to the stream.
    fn send(&self, event: &str, data: &str) {
        self.senders.lock().unwrap()[0]
            .try_send(Ok(SseEvent {
                event: (!event.is_empty()).then(|| event.to_owned()),
                data: data.to_owned(),
                id: None,
            }))
            .unwrap();
    }
}

/// The app's streams, scripted as `common` scripts them, and recording what
/// each stream's request carried: a trace goes out as a stream, past the
/// network stub.
#[derive(Clone, Default)]
struct Recording {
    scripts: Arc<Mutex<Scripts>>,
    bodies: Arc<Mutex<Vec<(String, String)>>>,
    held: Option<Held>,
}

impl EventSource for Recording {
    fn open(&self, request: StreamRequest) -> EventRx {
        let (tx, rx) = tokio::sync::mpsc::channel(256);
        self.bodies
            .lock()
            .unwrap()
            .push((request.url.clone(), request.body.unwrap_or_default()));
        if let Some(held) = self.held.as_ref()
            && request.url.ends_with(held.suffix)
        {
            held.senders.lock().unwrap().push(tx);
            return rx;
        }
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
        std::mem::forget(tx);
        rx
    }
}

/// `common::start_full`, with the streams' requests recorded.
fn start_recording(routes: Vec<(&str, StubResponse)>, scripts: Scripts) -> (Headless, Bodies) {
    start_recording_held(routes, scripts, None)
}

/// `start_recording`, with `held`'s stream fed by the test itself.
fn start_recording_held(
    routes: Vec<(&str, StubResponse)>,
    scripts: Scripts,
    held: Option<Held>,
) -> (Headless, Bodies) {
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
    let mut all_scripts = scripts;
    all_scripts.push(("/v1/runtime/events", VecDeque::from([runtime_events()])));
    all_scripts.push(("/v1/messages", VecDeque::new()));
    let recording = Recording {
        scripts: Arc::new(Mutex::new(all_scripts)),
        bodies: Arc::default(),
        held,
    };
    let bodies = Arc::clone(&recording.bodies);
    let mut app = Headless::start(EngineConfig {
        viewport: nsh_engine::Size::new(nsh_engine::Points(1200.0), nsh_engine::Points(800.0)),
        network: Some(Arc::new(StubNetwork::new(routes))),
        context: EngineContext::default().with(Streams(Arc::new(recording))),
        ..EngineConfig::new(Root::of::<tensa_studio_native::App>())
    })
    .unwrap();
    app.wait_for("text:How can I help you today?").unwrap();
    (app, bodies)
}

/// Whether the view segment is the chosen one (the chosen is filled).
fn view_chosen(app: &Headless, segment: &str) -> bool {
    app.screen()
        .view_style(&format!("role:button[{segment}]"))
        .unwrap()
        .is_some_and(|style| style.background_color.is_some())
}

fn ok(body: &str) -> StubResponse {
    let mut response = StubResponse::default();
    response.status = 200;
    response.body = body.as_bytes().to_vec();
    response
}

fn png_bytes() -> Vec<u8> {
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    png.extend_from_slice(&13u32.to_be_bytes());
    png.extend_from_slice(b"IHDR");
    png.extend_from_slice(&320u32.to_be_bytes());
    png.extend_from_slice(&200u32.to_be_bytes());
    png
}

/// A kept trace with its image, counts and timings in its metadata, and
/// its markup served.
fn kept_trace_routes(metadata: &str) -> Vec<(&'static str, StubResponse)> {
    vec![
        (
            "GET http://127.0.0.1:8420/v1/history?capability=svg&limit=50",
            ok(&format!(
                r#"{{"items":[{{"id":"art-cat","capability":"svg","modelId":"unlimited-svg","mimeType":"image/svg+xml","extension":"svg","sizeBytes":1200,"createdAtUnixS":1700000000,"title":"a cat.svg","metadata":{metadata}}}]}}"#
            )),
        ),
        (
            "GET http://127.0.0.1:8420/v1/artifacts/art-cat",
            ok(r#"<svg xmlns="http://www.w3.org/2000/svg"><path d="M0 0"/><rect/></svg>"#),
        ),
    ]
}

/// The history's entry with `metadata`, as the stub answers it.
fn open_with_kept_trace(metadata: &str) -> Headless {
    let mut sample = StubResponse::default();
    sample.status = 200;
    sample.body = png_bytes();
    let mut routes = kept_trace_routes(metadata);
    routes.push((
        "GET http://127.0.0.1:8420/samples/alpine-sunset.jpg",
        sample,
    ));
    let mut app = start_full(vec![], routes, vec![]);
    app.press("role:button[SVG]").unwrap();
    app.wait_for("text:History (1)").unwrap();
    app
}

#[test]
#[allow(
    clippy::disallowed_methods,
    reason = "a test writes its fixture and reads its export on the spot, before and after the \
              engine"
)]
fn history_load_restores_the_source_the_name_and_the_views() {
    use base64::Engine as _;
    let data_url = format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(png_bytes())
    );
    let metadata = format!(
        r#"{{"sourceDataUrl":"{data_url}","stats":{{"elementCount":4,"tagCounts":{{"path":3,"rect":1}}}},"metrics":{{"totalMs":1200.5,"decodeTps":30.0,"outputTokens":42}}}}"#
    );
    let mut app = open_with_kept_trace(&metadata);
    app.press("role:button[Show the trace]").unwrap();
    app.wait_until("the trace loaded", WAIT, |screen| {
        shows_containing_screen(screen, "Loaded from history")
    })
    .unwrap();
    // The entry's image is the source, named by the title, and the split
    // view stays: there is an image to split with.
    app.wait_until("the source restored", WAIT, |screen| {
        shows_containing_screen(screen, "a cat.svg")
    })
    .unwrap();
    assert!(view_chosen(&app, "Split Compare"));
    assert!(!view_chosen(&app, "Vector Only"));
    // The image is under the drawing, divided half way by the slider's
    // line; the row is the active one.
    assert!(shows_containing(&app, "Original"));
    app.wait_for("text:Vector (50%)").unwrap();
    // The slider moves the line: dragged to its end, the vector covers all.
    app.drag(
        "label:Split position",
        Point::new(Points(600.0), Points(0.0)),
        DragOptions::default(),
    )
    .unwrap();
    app.wait_for("text:Vector (100%)").unwrap();
    let active = app
        .screen()
        .view_style("role:button[Show the trace]")
        .unwrap()
        .unwrap()
        .background_color;
    assert!(active.is_some(), "{active:?}");
    // What the server counted and timed shows.
    app.wait_until("the stats", WAIT, |screen| {
        shows_containing_screen(screen, "0.1 KB · 4 els")
            && shows_containing_screen(screen, "<path>×3")
    })
    .unwrap();
    assert!(shows_containing(&app, "42 tok · 30.0 tok/s · total 1.20s"));
    // Export goes by the loaded name, and writes the loaded markup.
    let path = std::env::temp_dir().join("tensa-studio-parity-export.svg");
    let _ = std::fs::remove_file(&path);
    app.on_save_dialog(Some(path.clone())).unwrap();
    app.press("role:button[Export .svg]").unwrap();
    app.wait_until("the file written", WAIT, |_| {
        std::fs::read_to_string(&path).is_ok_and(|written| {
            written == "<svg xmlns=\"http://www.w3.org/2000/svg\"><path d=\"M0 0\"/><rect/></svg>"
        })
    })
    .unwrap();
    app.wait_until("the save dialog named", WAIT, |screen| {
        screen.file_requests().iter().any(|request| {
            matches!(request, FileRequest::SaveDialog(dialog) if dialog.file_name.as_deref() == Some("a cat.svg"))
        })
    })
    .unwrap();
}

#[test]
fn history_without_an_image_shows_the_vector_alone() {
    let mut app = open_with_kept_trace("{}");
    app.press("role:button[Show the trace]").unwrap();
    app.wait_until("the trace loaded", WAIT, |screen| {
        shows_containing_screen(screen, "Loaded from history")
    })
    .unwrap();
    assert!(view_chosen(&app, "Vector Only"));
    assert!(!view_chosen(&app, "Split Compare"));
    assert!(shows_containing(&app, "Drop image, click, or paste"));
    // The chips come from the markup itself.
    app.wait_until("the markup counted", WAIT, |screen| {
        shows_containing_screen(screen, "2 els")
    })
    .unwrap();
}

#[test]
#[allow(
    clippy::disallowed_methods,
    reason = "a test writes its fixture before the engine, which the async file system needs"
)]
fn the_partial_svg_is_drawn_while_the_trace_streams() {
    let held = Held::new("/v1/svg/trace/stream");
    let (mut app, _) = start_recording_held(vec![], vec![], Some(held.clone()));
    let file = std::env::temp_dir().join("tensa-studio-parity-svg.png");
    std::fs::write(&file, png_bytes()).unwrap();
    app.on_open_dialog(vec![file]).unwrap();
    app.press("role:button[SVG]").unwrap();
    app.wait_for("text:Unlimited-SVG").unwrap();
    app.press("role:button[Choose an image]").unwrap();
    app.wait_for("text:tensa-studio-parity-svg.png").unwrap();
    app.press("role:button[Trace to Vector SVG]").unwrap();
    app.wait_until("the stream opened", WAIT, |_| held.opened())
        .unwrap();
    held.send(
        "status",
        r#"{"stage":"loading","message":"Loading the model…"}"#,
    );
    // Before an `<svg>` is written the stage keeps to the image, as the web's
    // does; the source view shows the text as it arrives, and follows it as
    // it grows: nothing but the text changed to rebuild the stage (not the
    // view, nor the trace's being on).
    dismiss_notices(&mut app);
    app.press("role:button[SVG Source]").unwrap();
    held.send(
        "token",
        r#"{"text":"<sv","tokensGenerated":1,"tokensPerSec":50.0}"#,
    );
    app.wait_until("the text so far", WAIT, |screen| screen.shows("<sv"))
        .unwrap();
    held.send(
        "token",
        r#"{"text":"g","tokensGenerated":2,"tokensPerSec":50.0}"#,
    );
    app.wait_until("the text grown", WAIT, |screen| screen.shows("<svg"))
        .unwrap();
    // Once the opening tag is closed, the markup closed up is drawn as a
    // live SVG, and the Stop button counts what arrived. The tokens after
    // it grow the markup the stage is rebuilt from, the same way.
    app.press("role:button[Split Compare]").unwrap();
    held.send(
        "token",
        r#"{"text":" xmlns=\"http://www.w3.org/2000/svg\"><g><path d=\"M0 0\"","tokensGenerated":3,"tokensPerSec":50.0}"#,
    );
    app.wait_until("the first markup drawn", WAIT, |screen| {
        drawn_id(screen).is_some()
    })
    .unwrap();
    held.send(
        "token",
        r#"{"text":"/><rect/></g></svg>","tokensGenerated":5,"tokensPerSec":50.0}"#,
    );
    app.wait_until("the stop counts", WAIT, |screen| {
        screen.shows("Stop (5t · 50.0 tok/s)")
    })
    .unwrap();
    assert!(drawn_id(app.screen()).is_some(), "still drawn");
    assert!(!app.screen().shows("Completed"));
    // Copy works on the progressive markup.
    assert!(app.screen().enabled("role:button[Copy SVG]").unwrap());
    app.press("role:button[Copy SVG]").unwrap();
    app.wait_until("the partial markup copied", WAIT, |screen| {
        screen.clipboard()
            == Some(
                "<svg xmlns=\"http://www.w3.org/2000/svg\"><g><path d=\"M0 0\"/><rect/></g></svg>",
            )
    })
    .unwrap();
    // The vector view is honoured while streaming.
    app.press("role:button[Vector Only]").unwrap();
    assert!(app.screen().shows("Stop (5t · 50.0 tok/s)"));
    assert!(drawn_id(app.screen()).is_some());
}

#[test]
fn the_stage_keeps_to_the_image_until_anything_is_drawn_of_it() {
    let mut sample = StubResponse::default();
    sample.status = 200;
    sample.body = png_bytes();
    let (mut app, _) = start_recording(
        vec![
            (
                "GET http://127.0.0.1:8420/v1/history?capability=svg&limit=50",
                ok(r#"{"items":[]}"#),
            ),
            (
                "GET http://127.0.0.1:8420/samples/alpine-sunset.jpg",
                sample,
            ),
        ],
        vec![("/v1/svg/trace/stream", VecDeque::from([vec![]]))],
    );
    app.press("role:button[SVG]").unwrap();
    app.wait_for("text:Unlimited-SVG").unwrap();
    app.wait_for("text:No traced SVGs yet.").unwrap();
    // The source view, before anything was written: the web's placeholder,
    // shown as it is.
    dismiss_notices(&mut app);
    app.press("role:button[SVG Source]").unwrap();
    app.wait_for("text:<!-- SVG source will stream live here -->")
        .unwrap();
    // Before an image, what the page does.
    app.press("role:button[Split Compare]").unwrap();
    app.wait_for("text:Turn Any Image into Clean, Editable SVG")
        .unwrap();
    // A sample loads the image and no more: the stage is the image under the
    // line, with the slider, and nothing is drawn of it.
    app.press("role:button[Trace the sample Alpine Sunset] >> nth=0")
        .unwrap();
    app.wait_for("text:alpine-sunset.jpg").unwrap();
    app.wait_for("text:Click, drop, or press ⌘V to replace")
        .unwrap();
    app.wait_for("text:Vector (50%)").unwrap();
    assert!(
        app.screen()
            .count("text:Turn Any Image into Clean, Editable SVG")
            .unwrap()
            == 0,
        "the image replaced the empty state"
    );
    assert!(drawn_id(app.screen()).is_none());
    // Vector Only: the image alone, with no line to divide it.
    app.press("role:button[Vector Only]").unwrap();
    assert_eq!(app.screen().count("text:Vector (50%)").unwrap(), 0);
    assert!(drawn_id(app.screen()).is_none());
    // The background and the zoom are a drawing's: both gone in Source view.
    dismiss_notices(&mut app);
    app.press("role:button[SVG Source]").unwrap();
    assert_eq!(app.screen().count("role:button[Checker]").unwrap(), 0);
    assert_eq!(app.screen().count("role:button[Larger]").unwrap(), 0);
}

/// The layout id of the drawing on the stage, while one is drawn.
fn drawn_id(screen: &nsh_testing::Screen) -> Option<u32> {
    screen
        .layout_nodes()
        .iter()
        .find(|node| node.test_id.as_deref() == Some("svg-drawing"))
        .map(|node| node.id)
}

#[test]
fn trace_is_disabled_without_an_image() {
    let (mut app, _) = start_recording(
        vec![(
            "GET http://127.0.0.1:8420/v1/history?capability=svg&limit=50",
            ok(r#"{"items":[]}"#),
        )],
        vec![("/v1/svg/trace/stream", VecDeque::from([Vec::new()]))],
    );
    app.press("role:button[SVG]").unwrap();
    app.wait_for("text:Unlimited-SVG").unwrap();
    assert!(
        !app.screen()
            .enabled("role:button[Trace to Vector SVG]")
            .unwrap()
    );
    let requests = network_requests(&mut app);
    assert!(
        !requests
            .iter()
            .any(|request| request.contains("/v1/svg/trace/stream")),
        "{requests:?}"
    );
}

#[test]
fn a_sample_sets_the_temperature_and_the_request_carries_the_knobs() {
    let mut sample = StubResponse::default();
    sample.status = 200;
    sample.body = png_bytes();
    let (mut app, bodies) = start_recording(
        vec![
            (
                "GET http://127.0.0.1:8420/v1/history?capability=svg&limit=50",
                ok(r#"{"items":[]}"#),
            ),
            (
                "GET http://127.0.0.1:8420/samples/alpine-sunset.jpg",
                sample,
            ),
        ],
        vec![("/v1/svg/trace/stream", VecDeque::from([Vec::new()]))],
    );
    app.press("role:button[SVG]").unwrap();
    app.wait_for("text:Unlimited-SVG").unwrap();
    app.press("role:button[Trace the sample Alpine Sunset] >> nth=0")
        .unwrap();
    app.wait_for("text:alpine-sunset.jpg").unwrap();
    app.wait_until("the sample's temperature", WAIT, |screen| {
        shows_containing_screen(screen, "0.60")
    })
    .unwrap();
    // A negative seed goes out floored at zero, and no knob is left out.
    app.type_text("text:Random", "-5.5").unwrap();
    app.press("role:button[Trace to Vector SVG]").unwrap();
    let trace = |bodies: &Bodies| {
        bodies
            .lock()
            .unwrap()
            .iter()
            .find(|(url, _)| url.ends_with("/v1/svg/trace/stream"))
            .map(|(_, body)| body.clone())
    };
    app.wait_until("the trace went out", WAIT, |_| trace(&bodies).is_some())
        .unwrap();
    let body = trace(&bodies).unwrap();
    let sent: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(sent["filename"], "alpine-sunset.jpg");
    assert_eq!(sent["temperature"], 0.6);
    assert_eq!(sent["maxTokens"], 16_384);
    assert_eq!(sent["topP"], 0.95);
    assert_eq!(sent["seed"], 0);
    assert_eq!(sent["stopOnSvgClose"], true);
    assert!(
        sent["imageBase64"]
            .as_str()
            .unwrap()
            .starts_with("data:image/jpeg;base64,")
    );
}

/// Stop lets the request go, as the web's abort does its stream; a stream
/// that ends without a word leaves the phase and the error as they were.
#[test]
#[allow(
    clippy::disallowed_methods,
    reason = "a test writes its fixture before the engine, which the async file system needs"
)]
fn stop_lets_the_request_go_and_an_early_end_leaves_the_phase() {
    let held = Held::new("/v1/svg/trace/stream");
    let (mut app, _) = start_recording_held(vec![], vec![], Some(held.clone()));
    let file = std::env::temp_dir().join("tensa-studio-parity-svg-stop.png");
    std::fs::write(&file, png_bytes()).unwrap();
    app.on_open_dialog(vec![file]).unwrap();
    app.press("role:button[SVG]").unwrap();
    app.wait_for("text:Unlimited-SVG").unwrap();
    app.press("role:button[Choose an image]").unwrap();
    app.wait_for("text:tensa-studio-parity-svg-stop.png")
        .unwrap();
    app.press("role:button[Trace to Vector SVG]").unwrap();
    app.wait_until("the stream opened", WAIT, |_| held.opened())
        .unwrap();
    held.send("status", r#"{"message":"Decoding SVG"}"#);
    app.wait_for("text:Decoding SVG").unwrap();
    // Stopped: the page says so, and the request is closed — the stream's
    // sender finds no receiver on its end any more.
    app.press("role:button[Stop the trace]").unwrap();
    app.wait_for("text:Stopped").unwrap();
    app.wait_until("the request closed", WAIT, |_| {
        held.senders.lock().unwrap()[0]
            .try_send(Ok(SseEvent {
                event: None,
                data: "{}".to_owned(),
                id: None,
            }))
            .is_err()
    })
    .unwrap();
    // Again: the stream ends without saying how. The web's reader only
    // stops streaming; the phase stays where the stream left it, and no
    // error is said.
    app.press("role:button[Trace to Vector SVG]").unwrap();
    app.wait_until("the second stream opened", WAIT, |_| {
        held.senders.lock().unwrap().len() == 2
    })
    .unwrap();
    held.senders.lock().unwrap().pop();
    app.wait_until("streaming ended", WAIT, |screen| {
        screen.matches("role:button[Trace to Vector SVG]").unwrap()
    })
    .unwrap();
    assert!(
        shows_containing_screen(app.screen(), "Loading model & encoding image…"),
        "the phase stays as the stream left it"
    );
    assert!(
        !shows_containing_screen(app.screen(), "ended without"),
        "no error is said of it"
    );
    assert!(
        !shows_containing_screen(app.screen(), "Ended without an answer"),
        "nor a phase of its own"
    );
}

/// The early stop is a checkbox, as the web's, on until a press turns it
/// off.
#[test]
fn the_early_stop_is_a_checkbox_on_until_pressed() {
    let (mut app, _) = start_recording(
        vec![(
            "GET http://127.0.0.1:8420/v1/history?capability=svg&limit=50",
            ok(r#"{"items":[]}"#),
        )],
        vec![],
    );
    app.press("role:button[SVG]").unwrap();
    app.wait_for("text:Unlimited-SVG").unwrap();
    let early_stop = "role:checkbox[Early stop on </svg>]";
    assert_eq!(app.screen().count(early_stop).unwrap(), 1);
    assert_eq!(
        app.screen()
            .accessibility_state(early_stop)
            .unwrap()
            .checked,
        Some(Checked::True)
    );
    app.press(early_stop).unwrap();
    app.wait_until("the early stop off", WAIT, |screen| {
        screen
            .accessibility_state("role:checkbox[Early stop on </svg>]")
            .is_ok_and(|state| state.checked == Some(Checked::False))
    })
    .unwrap();
}
