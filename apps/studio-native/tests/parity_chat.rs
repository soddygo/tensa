//! The Chat page against the web Studio's: a draft stays with its
//! conversation, a fork branches from the reply it was pressed under and is
//! saved at once, a pinned state sends only the history after it, Stop takes
//! an empty placeholder away, the pickers wait while a reply streams, the
//! Anthropic request carries the key twice, the Studio's own models stand in
//! when the server names none, and every protocol's tool call shows as a
//! card. The scaffolding is shared through `tests/common`.

#![allow(clippy::unwrap_used)]

mod common;

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
    time::Duration,
};

use common::*;
use nsh_core::element::EngineContext;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::{Headless, StubNetwork, StubResponse};
use tensa_studio_native::api::{
    Streams,
    sse::{EventItem, EventRx, EventSource, SseError, SseEvent, StreamRequest},
};

const MESSAGES: &str = "/v1/messages";
const PROMPT: &str = "text:How can I help you today?";
const START: &str = r#"{"type":"message_start","message":{"usage":{"input_tokens":12,"cache_read_input_tokens":0}}}"#;

/// A `200` response whose body is `body`.
fn ok(body: &str) -> StubResponse {
    let mut response = StubResponse::default();
    response.status = 200;
    response.body = body.as_bytes().to_vec();
    response
}

/// The routes of a server that keeps conversations: none yet, every save
/// answered, and a fork that answers one new state.
fn persistent_routes() -> Vec<(&'static str, StubResponse)> {
    vec![
        (
            "GET http://127.0.0.1:8420/v1/conversations",
            ok(r#"{"persistent":true,"conversations":[]}"#),
        ),
        ("PUT http://127.0.0.1:8420/v1/conversations/*", ok("{}")),
        (
            "POST http://127.0.0.1:8420/v1/state/fork",
            ok(r#"{"forkedStateIds":["state-branched"]}"#),
        ),
    ]
}

/// The users the server has, for the switch that leaves the chat.
fn users_route() -> (&'static str, StubResponse) {
    (
        "GET http://127.0.0.1:8420/v1/users",
        ok(
            r##"{"users":[{"id":"default","name":"Default","avatarColor":"#d97757","conversationCount":0},{"id":"u-molly","name":"Molly","avatarColor":"#2d7a56","conversationCount":0}]}"##,
        ),
    )
}

/// The open streams' senders, by URL suffix.
type Live = Arc<Mutex<Vec<(String, UnboundedSender<EventItem>)>>>;

/// An event of a script, as the stream's item.
fn item(event: &str, data: &str) -> SseEvent {
    SseEvent {
        event: (!event.is_empty()).then(|| event.to_owned()),
        data: data.to_owned(),
        id: None,
    }
}

/// Opens the streams whose URL ends with a scripted suffix with the next
/// script, as the shared one does, keeps every request it was asked for,
/// headers and all, and keeps the open streams so a test can feed them more.
#[derive(Clone, Default)]
struct Recording {
    scripts: Arc<Mutex<Scripts>>,
    requests: Arc<Mutex<Vec<StreamRequest>>>,
    /// The open streams' senders, by URL suffix.
    live: Live,
}

impl EventSource for Recording {
    fn open(&self, request: StreamRequest) -> EventRx {
        // The engine reads a bounded channel; a plain thread hands it what
        // the script and the test send on the unbounded one.
        let (tx, rx) = tokio::sync::mpsc::channel::<EventItem>(256);
        let (bridge, mut bridge_rx) = tokio::sync::mpsc::unbounded_channel::<EventItem>();
        self.requests.lock().unwrap().push(request.clone());
        let mut scripts = self.scripts.lock().unwrap();
        let matched = scripts
            .iter_mut()
            .find(|(suffix, _)| request.url.ends_with(suffix))
            .map(|(suffix, queue)| ((*suffix).to_owned(), queue.pop_front()));
        if let Some((suffix, _)) = &matched {
            self.live.lock().unwrap().push((suffix.clone(), bridge));
        }
        std::thread::spawn(move || {
            while let Some(item) = bridge_rx.blocking_recv() {
                if tx.blocking_send(item).is_err() {
                    break;
                }
            }
        });
        if let Some((_, Some(script))) = matched {
            feed_handle(&self.live, &request.url, &script);
        }
        // The stream stays open until the app lets go of it.
        rx
    }
}

/// Sends `lines` to the open streams whose URL ends with `path`.
fn feed_handle(live: &Live, path: &str, lines: &[Line]) {
    for (suffix, tx) in live.lock().unwrap().iter() {
        if suffix.ends_with(path) || path.ends_with(suffix.as_str()) {
            for (event, data) in lines {
                let _ = tx.send(Ok(item(event, data)));
            }
        }
    }
}

use tokio::sync::mpsc::UnboundedSender;

thread_local! {
    /// What the app started last asked its streams for.
    static RECORDINGS: std::cell::RefCell<Option<Recording>> = const { std::cell::RefCell::new(None) };
    /// The network of the app started last, to read what it asked for.
    static NETWORK: std::cell::RefCell<Option<Arc<StubNetwork>>> = const { std::cell::RefCell::new(None) };
}

/// `METHOD URL` for every request the app started last made, in order.
fn requests(app: &mut Headless) -> Vec<String> {
    app.wait(Duration::from_millis(50)).unwrap();
    NETWORK.with(|slot| {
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
fn last_body(app: &mut Headless, path: &str) -> Option<String> {
    app.wait(Duration::from_millis(50)).unwrap();
    NETWORK.with(|slot| {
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
        let made = requests(app);
        if made.iter().any(|request| matches(request)) {
            return made;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "{what} never went out: {made:?}"
        );
    }
}

/// Sends `lines` to the open streams whose URL ends with `path`, as the
/// server would mid-stream.
fn feed(path: &str, lines: &[Line]) {
    RECORDINGS.with(|slot| {
        if let Some(recording) = slot.borrow().as_ref() {
            feed_handle(&recording.live, path, lines);
        }
    });
}

/// The requests the app made to `path`, in order.
fn stream_requests(path: &str) -> Vec<StreamRequest> {
    RECORDINGS.with(|slot| {
        slot.borrow().as_ref().map_or_else(Vec::new, |recording| {
            recording
                .requests
                .lock()
                .unwrap()
                .iter()
                .filter(|request| request.url.ends_with(path))
                .cloned()
                .collect()
        })
    })
}

fn body_of(request: &StreamRequest) -> serde_json::Value {
    serde_json::from_str(request.body.as_deref().unwrap()).unwrap()
}

/// The app with its message streams scripted and the stream requests
/// recorded: every protocol's stream gets the same scripts.
fn start(messages: Vec<Vec<Line>>) -> Headless {
    start_with(messages, Vec::new())
}

/// `start` with more routes answered.
fn start_with(messages: Vec<Vec<Line>>, routes: Vec<(&str, StubResponse)>) -> Headless {
    start_paths(
        vec![
            ("/v1/messages", messages.clone()),
            ("/v1/chat/completions", messages.clone()),
            ("/v1/responses", messages),
        ],
        routes,
    )
}

/// The app with each protocol's stream scripted by its own URL suffix.
fn start_paths(
    paths: Vec<(&'static str, Vec<Vec<Line>>)>,
    routes: Vec<(&str, StubResponse)>,
) -> Headless {
    start_on_clock(paths, routes, None)
}

/// `start_paths` on a manual clock, for the timers a test moves itself.
fn start_on_clock(
    paths: Vec<(&'static str, Vec<Vec<Line>>)>,
    routes: Vec<(&str, StubResponse)>,
    clock: Option<nsh_core::time::Clock>,
) -> Headless {
    let mut status = StubResponse::default();
    status.status = 200;
    status.body = STATUS.as_bytes().to_vec();
    let mut models = StubResponse::default();
    models.status = 200;
    models.body = format!(r#"{{"models":[{MODEL}]}}"#).into_bytes();
    let routes: Vec<(String, StubResponse)> = routes
        .into_iter()
        .map(|(route, response)| (route.to_owned(), response))
        .chain([
            (
                "GET http://127.0.0.1:8420/v1/runtime/status".to_owned(),
                status,
            ),
            (
                "GET http://127.0.0.1:8420/v1/runtime/models".to_owned(),
                models,
            ),
        ])
        .collect();
    let network = Arc::new(StubNetwork::new(routes));
    NETWORK.with(|slot| *slot.borrow_mut() = Some(Arc::clone(&network)));
    let recording = Recording {
        scripts: Arc::new(Mutex::new(
            vec![(
                "/v1/runtime/events",
                // The snapshot alone: no model-load notice floats over the page.
                VecDeque::from([runtime_events()[0..1].to_vec()]),
            )]
            .into_iter()
            .chain(
                paths
                    .into_iter()
                    .map(|(suffix, scripts)| (suffix, VecDeque::from(scripts))),
            )
            .collect(),
        )),
        requests: Arc::new(Mutex::new(Vec::new())),
        live: Arc::new(Mutex::new(Vec::new())),
    };
    RECORDINGS.with(|slot| *slot.borrow_mut() = Some(recording.clone()));
    let mut app = Headless::start(EngineConfig {
        viewport: nsh_engine::Size::new(nsh_engine::Points(1200.0), nsh_engine::Points(800.0)),
        network: Some(network),
        context: EngineContext::default().with(Streams(Arc::new(recording))),
        clock: clock.unwrap_or_else(nsh_core::time::Clock::system),
        ..EngineConfig::new(Root::of::<tensa_studio_native::App>())
    })
    .unwrap();
    app.wait_for(PROMPT).unwrap();
    app
}

/// A server started without a chat model: it has none of the chat routes,
/// so each chat stream is refused with a 405, as its page is; the other
/// streams stay open and silent.
struct NoChatRoutes;

impl EventSource for NoChatRoutes {
    fn open(&self, request: StreamRequest) -> EventRx {
        let (tx, rx) = tokio::sync::mpsc::channel::<EventItem>(16);
        let chat = ["/v1/messages", "/v1/chat/completions", "/v1/responses"]
            .iter()
            .any(|suffix| request.url.ends_with(suffix));
        if chat {
            let _ = tx.try_send(Err(SseError::Http {
                status: 405,
                body: String::new(),
            }));
        }
        std::mem::forget(tx);
        rx
    }
}

/// The app on a server that has no chat routes.
fn start_without_chat_routes() -> Headless {
    let mut status = StubResponse::default();
    status.status = 200;
    status.body = STATUS.as_bytes().to_vec();
    let mut models = StubResponse::default();
    models.status = 200;
    models.body = format!(r#"{{"models":[{MODEL}]}}"#).into_bytes();
    let routes: Vec<(String, StubResponse)> = [
        (
            "GET http://127.0.0.1:8420/v1/runtime/status".to_owned(),
            status,
        ),
        (
            "GET http://127.0.0.1:8420/v1/runtime/models".to_owned(),
            models,
        ),
    ]
    .to_vec();
    let mut app = Headless::start(EngineConfig {
        viewport: nsh_engine::Size::new(nsh_engine::Points(1200.0), nsh_engine::Points(800.0)),
        network: Some(Arc::new(StubNetwork::new(routes))),
        context: EngineContext::default().with(Streams(Arc::new(NoChatRoutes))),
        ..EngineConfig::new(Root::of::<tensa_studio_native::App>())
    })
    .unwrap();
    app.wait_for(PROMPT).unwrap();
    app
}

#[test]
fn a_server_without_the_chat_routes_says_so_and_how_to_give_it_one() {
    let mut app = start_without_chat_routes();
    app.type_text(PROMPT, "Hi").unwrap();
    app.press("role:button[Send message]").unwrap();
    app.wait_until("the refusal explained", WAIT, |screen| {
        shows_containing_screen(
            screen,
            "HTTP 405: the server has no chat endpoint, as it runs without a chat model.",
        )
    })
    .unwrap();
    assert!(
        shows_containing_screen(
            app.screen(),
            "Pull one (`tensa pull oq4e-mtp`) and restart `tensa serve`."
        ),
        "the way out is said"
    );
}

/// A reply that ends with `stop` and saves state `state`, saying `text`.
fn reply_saving_state(text: &str, state: &str) -> Vec<Line> {
    let mut lines = reply_lines(text, false);
    lines.extend([
        (
            "message_delta",
            leak(format!(
                r#"{{"type":"message_delta","delta":{{"stop_reason":"end_turn"}},"usage":{{"output_tokens":7}},"state_id":"{state}"}}"#
            )),
        ),
        ("message_stop", r#"{"type":"message_stop"}"#),
    ]);
    lines
}

/// A reply that ran out of tokens and is continued by a prefill segment
/// (the flows' `truncated_then_continued`), with usage on both segments.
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

fn text_delta(text: &str) -> Line {
    (
        "content_block_delta",
        leak(format!(
            r#"{{"type":"content_block_delta","index":0,"delta":{{"type":"text_delta","text":"{text}"}}}}"#
        )),
    )
}

/// What the composer holds: an input holding a draft, else nothing (its
/// placeholder then names it).
fn draft(app: &Headless) -> String {
    let screen = app.screen();
    screen
        .input_text("text:/^(Draft for .*|Unsent words)$/")
        .unwrap()
        .unwrap_or_default()
        .to_owned()
}

/// Whether the composer holds exactly `text`.
fn draft_is(screen: &nsh_testing::Screen, text: &str) -> bool {
    if text.is_empty() {
        return screen.input_text(PROMPT).ok().flatten() == Some("");
    }
    screen
        .input_text(&format!("text:{text}"))
        .ok()
        .flatten()
        .is_some_and(|held| held == text)
}

/// Whether a text on screen contains `needle` (a text node may hold a
/// whole line, as the stats line does).
fn has(screen: &nsh_testing::Screen, needle: &str) -> bool {
    screen.texts().iter().any(|text| text.contains(needle))
}

/// Waits until the composer offers Send again.
fn wait_for_send(app: &mut Headless) {
    app.wait_until("Send again", WAIT, |screen| {
        screen.matches("role:button[Send message]").unwrap()
    })
    .unwrap();
}

/// A PNG of one pixel, so a thumbnail of it can be drawn: `iVBORw0KGgo…`.
const PIXEL: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
    0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0xDA, 0x63, 0x64, 0x60, 0xF8, 0x5F,
    0x0F, 0x00, 0x02, 0x87, 0x01, 0x80, 0xEB, 0x47, 0xBA, 0x92, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

/// The one pixel's image as a paste brings it: `name`, said to be of `mime`.
fn pasted_image(name: &str, mime: &str) -> nsh_core::PasteEvent {
    let mut paste = nsh_core::PasteEvent::new("");
    paste.files = vec![nsh_core::PastedFile::new(name, mime, PIXEL.to_vec())];
    paste
}

#[test]
fn an_attached_image_goes_with_the_message_in_each_protocol() {
    // Anthropic: a block of the image's bytes, before the text.
    let mut app = start(vec![reply_lines("Seen", true)]);
    assert!(app.screen().enabled("role:button[Attach image]").unwrap());
    app.paste(PROMPT, &pasted_image("shot.png", "image/png"))
        .unwrap();
    app.wait_for("role:button[Remove image 1]").unwrap();
    app.type_text(PROMPT, "What is this?").unwrap();
    app.press("role:button[Send message]").unwrap();
    app.wait_until("the reply", WAIT, |screen| has(screen, "Seen"))
        .unwrap();
    let request = stream_requests(MESSAGES).pop().unwrap();
    assert_eq!(
        body_of(&request)["messages"][0]["content"],
        serde_json::json!([
            { "type": "image", "source": { "type": "base64", "media_type": "image/png", "data": "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==" } },
            { "type": "text", "text": "What is this?" },
        ])
    );
    // The image went with the message: the composer holds none of it.
    wait_for_send(&mut app);
    assert_eq!(
        app.screen().count("role:button[Remove image 1]").unwrap(),
        0
    );

    // OpenAI Chat: the image by its data URL, then the text; an image
    // alone is a message, with nothing typed.
    let chat = vec![
        (
            "",
            r#"{"choices":[{"delta":{"content":"Seen"},"finish_reason":null}]}"#,
        ),
        ("", "[DONE]"),
    ];
    let mut app = start(vec![chat]);
    app.press("role:button[OpenAI Chat]").unwrap();
    app.paste(PROMPT, &pasted_image("shot.jpg", "image/jpeg"))
        .unwrap();
    app.wait_for("role:button[Remove image 1]").unwrap();
    app.press("role:button[Send message]").unwrap();
    app.wait_until("the reply", WAIT, |screen| has(screen, "Seen"))
        .unwrap();
    let request = stream_requests("/v1/chat/completions").pop().unwrap();
    assert_eq!(
        body_of(&request)["messages"][0]["content"],
        serde_json::json!([
            { "type": "image_url", "image_url": { "url": "data:image/jpeg;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==" } },
        ])
    );
    // A message of images alone is a bubble, showing them at the web's size
    // (`max-w-[220px]`), and the composer is empty again.
    assert!(
        app.screen().matches("label:Attachment 1").unwrap(),
        "{:?}",
        app.screen().texts()
    );
    assert_eq!(
        app.screen().count("role:button[Remove image 1]").unwrap(),
        0
    );

    // Responses: the image as an `input_image`, then the text.
    let responses = vec![
        (
            "response.output_text.delta",
            r#"{"type":"response.output_text.delta","delta":"Seen"}"#,
        ),
        (
            "response.completed",
            r#"{"type":"response.completed","response":{"id":"r1","status":"completed","usage":{"input_tokens":4,"output_tokens":6}}}"#,
        ),
    ];
    let mut app = start(vec![responses]);
    app.press("role:button[Responses]").unwrap();
    app.paste(PROMPT, &pasted_image("shot.webp", "image/webp"))
        .unwrap();
    app.wait_for("role:button[Remove image 1]").unwrap();
    app.type_text(PROMPT, "And this?").unwrap();
    app.press("role:button[Send message]").unwrap();
    app.wait_until("the reply", WAIT, |screen| has(screen, "Seen"))
        .unwrap();
    let request = stream_requests("/v1/responses").pop().unwrap();
    assert_eq!(
        body_of(&request)["input"][0]["content"],
        serde_json::json!([
            { "type": "input_image", "image_url": "data:image/webp;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==" },
            { "type": "input_text", "text": "And this?" },
        ])
    );
}

#[test]
fn attached_images_are_kept_to_four_and_one_too_large_is_said() {
    let mut app = start(vec![]);
    // Five pasted at once: four attach, as the web Studio's composer keeps.
    let mut five = nsh_core::PasteEvent::new("");
    five.files = (0..5)
        .map(|index| nsh_core::PastedFile::new(format!("{index}.png"), "image/png", vec![1; 4]))
        .collect();
    app.paste(PROMPT, &five).unwrap();
    app.wait_for("role:button[Remove image 4]").unwrap();
    assert_eq!(
        app.screen().count("role:button[Remove image 5]").unwrap(),
        0
    );
    assert!(
        !app.screen().enabled("role:button[Attach image]").unwrap(),
        "the way to attach is inert at four"
    );
    // One dropped makes room again; the rest keep their order.
    app.press("role:button[Remove image 2]").unwrap();
    app.wait_for_gone("role:button[Remove image 4]", WAIT)
        .unwrap();
    assert_eq!(
        app.screen().count("role:button[Remove image 3]").unwrap(),
        1
    );
    assert!(app.screen().enabled("role:button[Attach image]").unwrap());

    // One too large to attach is said, and left out.
    let mut too_large = nsh_core::PasteEvent::new("");
    too_large.too_large = vec![nsh_core::PastedFile::too_large(
        "big.png",
        "image/png",
        17 * 1024 * 1024,
    )];
    app.paste(PROMPT, &too_large).unwrap();
    app.wait_for("text:Each attached image must be <= 16 MiB.")
        .unwrap();
    assert_eq!(
        app.screen().count("role:button[Remove image 4]").unwrap(),
        0
    );

    // What is no image attaches nothing.
    let mut text_file = nsh_core::PasteEvent::new("");
    text_file.files = vec![nsh_core::PastedFile::new(
        "notes.txt",
        "text/plain",
        b"hi".to_vec(),
    )];
    app.paste(PROMPT, &text_file).unwrap();
    app.wait(Duration::from_millis(100)).unwrap();
    assert_eq!(
        app.screen().count("role:button[Remove image 4]").unwrap(),
        0
    );

    // Dropped one by one, the row of thumbnails goes, and the way to attach
    // stays.
    app.press("role:button[Remove image 1]").unwrap();
    app.wait_for_gone("role:button[Remove image 3]", WAIT)
        .unwrap();
    app.press("role:button[Remove image 1]").unwrap();
    app.press("role:button[Remove image 1]").unwrap();
    app.wait_for_gone("role:button[Remove image 1]", WAIT)
        .unwrap();
    assert!(app.screen().enabled("role:button[Attach image]").unwrap());
}

#[test]
fn a_draft_stays_with_its_conversation_and_goes_with_its_message() {
    let mut app = start(vec![
        reply_lines("First reply", true),
        reply_lines("Answer for B", true),
    ]);
    // The first conversation says something, so New chat makes another.
    app.type_text(PROMPT, "First").unwrap();
    app.press("role:button[Send message]").unwrap();
    wait_for_send(&mut app);
    app.type_text("text:How can I help you today?", "Draft for A")
        .unwrap();
    assert_eq!(draft(&app), "Draft for A");
    app.press("role:button[New chat] >> nth=0").unwrap();
    app.wait_until("the new conversation's empty composer", WAIT, |screen| {
        screen.matches(PROMPT).unwrap()
    })
    .unwrap();
    assert_eq!(draft(&app), "", "a new conversation starts empty");
    app.type_text(PROMPT, "Draft for B").unwrap();
    // Back in the first: its own draft, not the other's.
    app.press("role:button[First]").unwrap();
    app.wait_until("back in the first", WAIT, |screen| {
        has(screen, "First reply")
    })
    .unwrap();
    app.wait_until("the first conversation's draft", WAIT, |screen| {
        draft_is(screen, "Draft for A")
    })
    .unwrap();
    app.press("role:button[New conversation]").unwrap();
    app.wait_until("the second conversation's draft", WAIT, |screen| {
        draft_is(screen, "Draft for B")
    })
    .unwrap();
    // Sent, the draft goes with the message and the composer is empty again.
    app.press("role:button[Send message]").unwrap();
    app.wait_until("the reply", WAIT, |screen| has(screen, "Answer for B"))
        .unwrap();
    wait_for_send(&mut app);
    assert_eq!(draft(&app), "", "the draft went with the send");
    app.press("role:button[First]").unwrap();
    app.wait_until("the other draft stays", WAIT, |screen| {
        draft_is(screen, "Draft for A")
    })
    .unwrap();
}

#[test]
fn switching_users_ends_the_streams_and_clears_the_drafts() {
    let mut routes = persistent_routes();
    routes.push(users_route());
    let mut app = start_with(vec![reply_lines("Never finished", false)], routes);
    app.type_text(PROMPT, "A draft to leave behind").unwrap();
    app.press("role:button[Send message]").unwrap();
    app.type_text("text:How can I help you today?", "Unsent words")
        .unwrap();
    assert_eq!(draft(&app), "Unsent words");
    app.wait_until("streaming", WAIT, |screen| {
        screen.matches("role:button[Stop generation]").unwrap()
    })
    .unwrap();
    app.press("role:button[Default]").unwrap();
    app.wait_for("text:Molly").unwrap();
    app.press("text:Molly").unwrap();
    // Molly's chat: no stream, an empty composer, and the server's (empty) list.
    app.wait_until("Molly's conversations", WAIT, |screen| {
        !has(screen, "Never finished") && screen.matches("role:button[Send message]").unwrap()
    })
    .unwrap();
    app.wait_until("an empty composer", WAIT, |screen| draft_is(screen, ""))
        .unwrap();
    assert_eq!(
        app.screen().count("role:button[Stop generation]").unwrap(),
        0
    );
    assert!(!has(app.screen(), "Stopped"), "no placeholder is stamped");
}

#[test]
fn a_fork_branches_from_the_reply_it_was_pressed_under_and_is_saved_at_once() {
    let mut app = start_with(
        vec![
            reply_saving_state("First answer", "state-1"),
            reply_saving_state("Second answer", "state-2"),
        ],
        persistent_routes(),
    );
    app.type_text(PROMPT, "One").unwrap();
    app.press("role:button[Send message]").unwrap();
    app.wait_until("the first reply", WAIT, |screen| {
        has(screen, "First answer")
    })
    .unwrap();
    wait_for_send(&mut app);
    app.type_text(PROMPT, "Two").unwrap();
    app.press("role:button[Send message]").unwrap();
    app.wait_until("the second reply", WAIT, |screen| {
        has(screen, "Second answer")
    })
    .unwrap();
    app.wait_until("two forks offered", WAIT, |screen| {
        screen
            .count("label:Zero-prefill fork into a new branch")
            .unwrap()
            == 2
    })
    .unwrap();
    // The first reply's fork: a branch of the first turn only.
    app.press("label:Zero-prefill fork into a new branch >> nth=0")
        .unwrap();
    wait_for_request(&mut app, "the fork", |request| {
        request.contains("/v1/state/fork")
    });
    app.wait_until("the branch", WAIT, |screen| {
        screen.count("role:button[Branch: One]").unwrap() == 1
    })
    .unwrap();
    // The branch shows the first turn alone, and is listed above its source.
    assert!(has(app.screen(), "First answer"));
    assert!(!has(app.screen(), "Second answer"), "sliced to the reply");
    let texts = app.screen().texts();
    let title_row = texts
        .iter()
        .position(|text| *text == "Branch: One")
        .unwrap();
    let source_row = texts.iter().position(|text| *text == "One").unwrap();
    assert!(
        title_row < source_row,
        "the branch is listed above its source"
    );
    // Saved at once, with the forked state and the slice it encodes.
    let deadline = std::time::Instant::now() + WAIT;
    let body = loop {
        if let Some(body) = last_body(&mut app, "/v1/conversations/") {
            let json: serde_json::Value = serde_json::from_str(&body).unwrap();
            if json["title"] == "Branch: One" {
                break json;
            }
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the branch was never saved"
        );
    };
    assert_eq!(body["activeStateId"], "state-branched");
    assert_eq!(body["stateEncodedMessageCount"], 2);
    assert_eq!(body["messages"].as_array().unwrap().len(), 2);
    let fork_body = last_body(&mut app, "/v1/state/fork").unwrap();
    assert!(fork_body.contains("state-1"), "{fork_body}");
}

#[test]
fn a_pinned_state_sends_only_the_history_after_it_and_no_system_prompt() {
    let mut app = start(vec![
        reply_saving_state("First answer", "state-1"),
        reply_lines("Second answer", true),
    ]);
    // A system prompt of the conversation's own.
    app.press("role:button[Toggle parameters drawer]").unwrap();
    app.wait_for("label:System Prompt").unwrap();
    app.type_text("label:System Prompt", "Be brief.").unwrap();
    app.press("role:button[Close parameters]").unwrap();
    app.wait_until("the drawer closed", WAIT, |screen| {
        !screen.matches("text:Parameters").unwrap()
    })
    .unwrap();
    app.type_text(PROMPT, "One").unwrap();
    app.press("role:button[Send message]").unwrap();
    app.wait_until("pinned", WAIT, |screen| has(screen, "State pinned"))
        .unwrap();
    wait_for_send(&mut app);
    app.type_text(PROMPT, "Two").unwrap();
    app.press("role:button[Send message]").unwrap();
    app.wait_until("the second reply", WAIT, |screen| {
        has(screen, "Second answer")
    })
    .unwrap();
    let second = stream_requests(MESSAGES).pop().unwrap();
    let body = body_of(&second);
    assert_eq!(body["state_id"], "state-1");
    let messages = body["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 1, "only the new turn: {messages:?}");
    assert_eq!(messages[0]["content"], "Two");
    // The state holds the system prompt already: it does not go again.
    assert!(body.get("system").is_none(), "{body}");
    // The first request carried the whole (one-message) history and the prompt.
    let first = body_of(&stream_requests(MESSAGES)[0]);
    assert_eq!(first["messages"].as_array().unwrap().len(), 1);
    assert!(first["state_id"].is_null());
    assert_eq!(first["system"], "Be brief.");
}

#[test]
fn another_protocol_drops_the_pinned_state() {
    let response = |text: &str, id: &str| {
        vec![
            (
                "response.output_text.delta",
                leak(format!(
                    r#"{{"type":"response.output_text.delta","delta":"{text}"}}"#
                )),
            ),
            (
                "response.completed",
                leak(format!(
                    r#"{{"type":"response.completed","response":{{"id":"{id}","status":"completed","usage":{{"input_tokens":4,"output_tokens":6}}}}}}"#
                )),
            ),
        ]
    };
    let mut app = start_paths(
        vec![
            (
                "/v1/messages",
                vec![reply_saving_state("First answer", "state-1")],
            ),
            (
                "/v1/responses",
                vec![
                    response("Second answer", "r1"),
                    response("Third answer", "r2"),
                ],
            ),
        ],
        Vec::new(),
    );
    app.type_text(PROMPT, "One").unwrap();
    app.press("role:button[Send message]").unwrap();
    app.wait_until("pinned", WAIT, |screen| has(screen, "State pinned"))
        .unwrap();
    wait_for_send(&mut app);
    app.press("role:button[Responses]").unwrap();
    app.wait_until("unpinned", WAIT, |screen| !has(screen, "State pinned"))
        .unwrap();
    app.type_text(PROMPT, "Two").unwrap();
    app.press("role:button[Send message]").unwrap();
    app.wait_until("the second reply", WAIT, |screen| {
        has(screen, "Second answer")
    })
    .unwrap();
    let request = stream_requests("/v1/responses").pop().unwrap();
    let body = body_of(&request);
    assert_eq!(
        body["input"].as_array().unwrap().len(),
        3,
        "the full history"
    );
    assert!(body["previous_response_id"].is_null());
    // No state was saved, but the response is a handle of its own under this
    // protocol (the web's `stateId ?? responseId`): the next turn continues it.
    app.wait_until("pinned by the response", WAIT, |screen| {
        has(screen, "State pinned")
    })
    .unwrap();
    app.type_text(PROMPT, "Three").unwrap();
    app.press("role:button[Send message]").unwrap();
    app.wait_until("the third reply", WAIT, |screen| {
        has(screen, "Third answer")
    })
    .unwrap();
    let request = stream_requests("/v1/responses").pop().unwrap();
    let body = body_of(&request);
    assert_eq!(body["previous_response_id"], "r1");
    assert_eq!(
        body["input"].as_array().unwrap().len(),
        1,
        "only the new turn: {body}"
    );
}

#[test]
fn a_conversation_loaded_from_the_server_keeps_no_saved_state() {
    let conversations = ok(
        r#"{"persistent":true,"conversations":[{"id":"c1","userId":"default","title":"Kept","model":"qwen4-instant","apiMode":"anthropic","messages":[{"id":"m1","role":"user","content":"One","createdAt":1},{"id":"m2","role":"assistant","content":"First answer","createdAt":2}],"activeStateId":"state-old","stateEncodedMessageCount":1,"updatedAt":2}]}"#,
    );
    let mut app = start_with(
        vec![reply_lines("Second answer", true)],
        vec![("GET http://127.0.0.1:8420/v1/conversations", conversations)],
    );
    app.wait_for("text:First answer").unwrap();
    // The state a former session saved is not this one's (the web Studio
    // forgets it as it loads).
    assert!(!has(app.screen(), "State pinned"));
    app.type_text(PROMPT, "Two").unwrap();
    app.press("role:button[Send message]").unwrap();
    app.wait_until("the reply", WAIT, |screen| has(screen, "Second answer"))
        .unwrap();
    let body = body_of(&stream_requests(MESSAGES).pop().unwrap());
    assert!(body["state_id"].is_null(), "{body}");
    assert_eq!(
        body["messages"].as_array().unwrap().len(),
        3,
        "the whole history goes: {body}"
    );
}

#[test]
fn stop_takes_an_empty_placeholder_away_and_the_turn_can_be_asked_again() {
    // A stream that starts and says nothing.
    let silent = vec![("message_start", START)];
    let mut app = start(vec![silent, reply_lines("The answer", true)]);
    app.type_text(PROMPT, "Hello?").unwrap();
    app.press("role:button[Send message]").unwrap();
    app.wait_until("the caret", WAIT, |screen| {
        screen.matches("label:Waiting for the reply").unwrap()
    })
    .unwrap();
    app.press("role:button[Stop generation]").unwrap();
    wait_for_send(&mut app);
    assert!(!has(app.screen(), "Stopped"));
    assert_eq!(
        app.screen().count("label:Waiting for the reply").unwrap(),
        0
    );
    // The turn ends with the user's message, as the web's does: it offers
    // no Retry under a user's message, and the next one asked carries it.
    assert_eq!(app.screen().count("label:Retry").unwrap(), 0);
    app.type_text(PROMPT, "Anyone?").unwrap();
    app.press("role:button[Send message]").unwrap();
    app.wait_until("the answer", WAIT, |screen| has(screen, "The answer"))
        .unwrap();
    wait_for_send(&mut app);
    let bodies: Vec<serde_json::Value> = stream_requests(MESSAGES).iter().map(body_of).collect();
    assert_eq!(bodies.len(), 2);
    let asked = bodies[1]["messages"].as_array().unwrap();
    assert_eq!(asked.len(), 2, "{asked:?}");
    assert_eq!(asked[0]["content"], "Hello?");
    assert_eq!(asked[1]["content"], "Anyone?");
}

#[test]
fn the_pickers_wait_while_the_conversation_generates() {
    let mut app = start(vec![reply_lines("Done", false), reply_lines("Done", true)]);
    app.type_text(PROMPT, "Hi").unwrap();
    app.press("role:button[Send message]").unwrap();
    app.wait_until("streaming", WAIT, |screen| {
        screen.matches("role:button[Stop generation]").unwrap()
    })
    .unwrap();
    assert!(
        !app.screen().enabled("label:Select model alias").unwrap(),
        "the model picker waits"
    );
    assert!(
        !app.screen().enabled("role:button[Responses]").unwrap(),
        "the protocol switcher waits"
    );
    app.press("role:button[Stop generation]").unwrap();
    wait_for_send(&mut app);
    assert!(app.screen().enabled("label:Select model alias").unwrap());
    assert!(app.screen().enabled("role:button[Responses]").unwrap());
}

#[test]
fn the_state_chip_waits_only_while_its_own_conversation_generates() {
    let mut app = start(vec![
        reply_saving_state("Pinned answer", "state-1"),
        reply_lines("Background", false),
    ]);
    app.type_text(PROMPT, "Pin me").unwrap();
    app.press("role:button[Send message]").unwrap();
    app.wait_until("pinned", WAIT, |screen| has(screen, "State pinned"))
        .unwrap();
    wait_for_send(&mut app);
    // A reply streams in another conversation; the chip here stays usable.
    app.press("role:button[New chat] >> nth=0").unwrap();
    app.wait_until("the new conversation", WAIT, |screen| {
        !has(screen, "State pinned")
    })
    .unwrap();
    app.type_text(PROMPT, "Background").unwrap();
    app.press("role:button[Send message]").unwrap();
    app.wait_until("streaming", WAIT, |screen| {
        screen.matches("role:button[Stop generation]").unwrap()
    })
    .unwrap();
    // Back in the pinned conversation, whose row is now the second one.
    app.press("role:button[Pin me]").unwrap();
    app.wait_until("back in the pinned conversation", WAIT, |screen| {
        has(screen, "State pinned")
    })
    .unwrap();
    assert!(
        app.screen().enabled("label:State pinned").unwrap(),
        "another conversation's stream does not pin the chip"
    );
    app.press("role:button[State pinned]").unwrap();
    app.wait_until("unpinned", WAIT, |screen| !has(screen, "State pinned"))
        .unwrap();
}

#[test]
fn an_anthropic_request_carries_the_key_under_both_names() {
    let mut app = start(vec![reply_lines("Keyed", true)]);
    app.press("role:button[Toggle parameters drawer]").unwrap();
    app.wait_for("label:API Key (optional, session only)")
        .unwrap();
    // The key applies as it is typed, as the web's drawer's fields do.
    app.type_text("label:API Key (optional, session only)", "sk-test")
        .unwrap();
    app.press("role:button[Close parameters]").unwrap();
    app.wait_until("the drawer closed", WAIT, |screen| {
        !screen.matches("text:Parameters").unwrap()
    })
    .unwrap();
    app.type_text(PROMPT, "Hi").unwrap();
    app.press("role:button[Send message]").unwrap();
    app.wait_until("the reply", WAIT, |screen| has(screen, "Keyed"))
        .unwrap();
    let request = stream_requests(MESSAGES).pop().unwrap();
    let header = |name: &str| {
        request
            .headers
            .iter()
            .find(|(header, _)| header.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    };
    assert_eq!(header("x-api-key"), Some("sk-test"));
    assert_eq!(header("Authorization"), Some("Bearer sk-test"));
    assert_eq!(header("anthropic-version"), Some("2023-06-01"));
}

#[test]
fn the_studios_own_models_stand_in_when_the_server_names_none() {
    let routes = vec![("GET http://127.0.0.1:8420/v1/models", ok(r#"{"data":[]}"#))];
    let mut app = start_with(vec![], routes);
    app.press("label:Select model alias").unwrap();
    app.wait_for("text:qwen4-reasoner").unwrap();
    assert!(has(app.screen(), "qwen4-instant"));
    assert!(has(app.screen(), "qwen4-35b-a3b"));
}

#[test]
fn a_tool_call_shows_as_a_card_under_the_reply_in_each_protocol() {
    // Anthropic: the block starts, its JSON arrives in pieces, the block stops.
    let anthropic = vec![
        ("message_start", START),
        (
            "content_block_start",
            r#"{"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":"toolu_1","name":"get_weather"}}"#,
        ),
        (
            "content_block_delta",
            r#"{"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"{\"city\":"}}"#,
        ),
        (
            "content_block_delta",
            r#"{"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":" \"Paris\"}"}}"#,
        ),
        (
            "content_block_stop",
            r#"{"type":"content_block_stop","index":0}"#,
        ),
        (
            "message_delta",
            r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":7}}"#,
        ),
        ("message_stop", r#"{"type":"message_stop"}"#),
    ];
    let mut app = start(vec![anthropic]);
    app.type_text(PROMPT, "Weather?").unwrap();
    app.press("role:button[Send message]").unwrap();
    app.wait_until("the tool card", WAIT, |screen| {
        has(screen, "get_weather") && has(screen, r#"{"city": "Paris"}"#)
    })
    .unwrap();
    wait_for_send(&mut app);
    // The card is kept with the conversation: the next request replays it.
    app.type_text(PROMPT, "And tomorrow?").unwrap();
    app.press("role:button[Send message]").unwrap();
    let bodies: Vec<serde_json::Value> = stream_requests(MESSAGES).iter().map(body_of).collect();
    assert_eq!(bodies.len(), 2, "{bodies:?}");
    let replayed = &bodies[1]["messages"][1]["content"];
    assert_eq!(replayed[0]["type"], "tool_use");
    assert_eq!(replayed[0]["input"]["city"], "Paris");

    // OpenAI Chat: the call is named in one chunk, its arguments in more.
    let chat = vec![
        (
            "",
            r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_1","function":{"name":"search","arguments":""}}]},"finish_reason":null}]}"#,
        ),
        (
            "",
            r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"{\"q\":"}}]},"finish_reason":null}]}"#,
        ),
        (
            "",
            r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":" \"rust\"}"}}]},"finish_reason":"tool_calls"}]}"#,
        ),
        ("", "[DONE]"),
    ];
    let mut app = start(vec![chat]);
    app.press("role:button[OpenAI Chat]").unwrap();
    app.type_text(PROMPT, "Search?").unwrap();
    app.press("role:button[Send message]").unwrap();
    app.wait_until("the tool card", WAIT, |screen| {
        has(screen, "search") && has(screen, r#"{"q": "rust"}"#)
    })
    .unwrap();
    wait_for_send(&mut app);

    // Responses: the finished output item is the call.
    let responses = vec![
        (
            "response.output_item.done",
            r#"{"type":"response.output_item.done","item":{"type":"function_call","call_id":"fc_7","name":"lookup","arguments":"{\"k\":1}"}}"#,
        ),
        (
            "response.completed",
            r#"{"type":"response.completed","response":{"id":"r1","status":"completed","usage":{"input_tokens":4,"output_tokens":6}}}"#,
        ),
    ];
    let mut app = start(vec![responses]);
    app.press("role:button[Responses]").unwrap();
    app.type_text(PROMPT, "Look up?").unwrap();
    app.press("role:button[Send message]").unwrap();
    app.wait_until("the tool card", WAIT, |screen| {
        has(screen, "lookup") && has(screen, r#"{"k":1}"#)
    })
    .unwrap();
}

#[test]
fn the_stats_line_shows_the_prompt_its_cached_share_and_the_reply() {
    let mut lines = reply_lines("Priced", true);
    lines[0] = (
        "message_start",
        r#"{"type":"message_start","message":{"usage":{"input_tokens":12,"cache_read_input_tokens":3}}}"#,
    );
    let mut app = start(vec![lines]);
    app.type_text(PROMPT, "Hi").unwrap();
    app.press("role:button[Send message]").unwrap();
    app.wait_until("the stats", WAIT, |screen| {
        has(screen, "12 in (25% cached) / 7 out")
    })
    .unwrap();
    assert!(has(app.screen(), "TTFT ·"));
}

#[test]
fn a_continued_reply_counts_what_both_segments_made() {
    let mut app = start(truncated_then_continued());
    app.type_text(PROMPT, "Go on").unwrap();
    app.press("role:button[Send message]").unwrap();
    app.wait_until("the stats", WAIT, |screen| has(screen, "/ 12 out"))
        .unwrap();
    // The prompt is the first segment's; the second's cached share is not
    // counted twice.
    assert!(has(app.screen(), "12 in / 12 out"), "the first prompt");
}

/// An `OpenAI` Chat reply that ran out of tokens, its `usage` chunk after
/// the chunk that said so, and its continuation: the `usage` chunk says
/// nothing of why the reply ended, so the cut is still seen and mended.
#[test]
fn an_openai_reply_cut_short_is_continued_though_its_usage_chunk_follows() {
    let first = vec![
        (
            "",
            r#"{"choices":[{"delta":{"content":"Part one,"},"finish_reason":null}]}"#,
        ),
        ("", r#"{"choices":[{"delta":{},"finish_reason":"length"}]}"#),
        (
            "",
            r#"{"choices":[],"usage":{"prompt_tokens":10,"completion_tokens":5}}"#,
        ),
        ("", "[DONE]"),
    ];
    let second = vec![
        (
            "",
            r#"{"choices":[{"delta":{"content":" part two."},"finish_reason":null}]}"#,
        ),
        ("", r#"{"choices":[{"delta":{},"finish_reason":"stop"}]}"#),
        (
            "",
            r#"{"choices":[],"usage":{"prompt_tokens":14,"completion_tokens":3,"prompt_tokens_details":{"cached_tokens":2}}}"#,
        ),
        ("", "[DONE]"),
    ];
    let mut app = start(vec![first, second]);
    app.press("role:button[OpenAI Chat]").unwrap();
    app.type_text(PROMPT, "Go on").unwrap();
    app.press("role:button[Send message]").unwrap();
    app.wait_until("both parts", WAIT, |screen| {
        has(screen, "Part one,") && has(screen, "part two.")
    })
    .unwrap();
    wait_for_send(&mut app);
    // Two requests, and what both segments used: the first prompt, the
    // replies added up.
    assert_eq!(stream_requests("/v1/chat/completions").len(), 2);
    app.wait_until("the stats", WAIT, |screen| has(screen, "10 in / 8 out"))
        .unwrap();
}

#[test]
fn the_thinking_block_stays_open_once_the_reply_ends() {
    // The reasoning arrives first, while the reply streams; the text and the
    // end follow.
    let reasoning = vec![
        ("message_start", START),
        (
            "content_block_delta",
            r#"{"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"Let me think."}}"#,
        ),
    ];
    let mut app = start(vec![reasoning]);
    app.type_text(PROMPT, "Hi").unwrap();
    app.press("role:button[Send message]").unwrap();
    app.wait_until("the reasoning", WAIT, |screen| has(screen, "Let me think."))
        .unwrap();
    feed(
        MESSAGES,
        &[
            text_delta("Hello from the stream"),
            (
                "message_delta",
                r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":7}}"#,
            ),
            ("message_stop", r#"{"type":"message_stop"}"#),
        ],
    );
    wait_for_send(&mut app);
    assert!(
        has(app.screen(), "Let me think."),
        "the reasoning stays shown until the reader closes it"
    );
    app.press("role:button[Toggle the thinking process]")
        .unwrap();
    app.wait_until("closed", WAIT, |screen| !has(screen, "Let me think."))
        .unwrap();
}

#[test]
fn a_hidden_sidebar_can_be_shown_again_from_the_header() {
    let mut app = start(vec![]);
    app.press("role:button[Hide sidebar]").unwrap();
    app.wait_for("role:button[Show sidebar]").unwrap();
    assert!(app.screen().matches("role:button[New chat]").unwrap());
    app.press("role:button[Show sidebar]").unwrap();
    app.wait_until("the sidebar is back", WAIT, |screen| {
        screen.matches("role:button[Hide sidebar]").unwrap()
            && !screen.matches("role:button[Show sidebar]").unwrap()
    })
    .unwrap();
}

#[test]
fn new_chat_on_an_empty_conversation_adds_nothing() {
    let mut app = start(vec![]);
    app.press("role:button[New chat] >> nth=0").unwrap();
    app.wait_for("role:button[New conversation]").unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    assert_eq!(
        app.screen().count("role:button[New conversation]").unwrap(),
        1,
        "the empty conversation is reused"
    );
}

#[test]
fn the_view_follows_the_reply_only_from_near_its_end() {
    let mut app = start(vec![vec![
        ("message_start", START),
        text_delta(&"word ".repeat(1500)),
    ]]);
    app.type_text(PROMPT, "Long").unwrap();
    app.press("role:button[Send message]").unwrap();
    app.wait_until("the long text", WAIT, |screen| {
        has(screen, "word word word")
    })
    .unwrap();
    // The reader scrolls up to the top: the view is left where it is.
    app.scroll("text:/word word word/", nsh_engine::Points(-5000.0))
        .unwrap();
    feed(MESSAGES, &[text_delta(&"more ".repeat(20))]);
    app.wait_until("more text", WAIT, |screen| has(screen, "more more"))
        .unwrap();
    // At the top still, with the whole reply below: scrolling down by more
    // than the new text's height is possible (at the end it would not be).
    app.scroll("text:/word word word/", nsh_engine::Points(300.0))
        .unwrap();
}

#[test]
fn the_model_list_is_read_again_every_ten_seconds() {
    let mut app = start_on_clock(
        vec![],
        Vec::new(),
        Some(nsh_core::time::Clock::manual(std::time::SystemTime::now())),
    );
    let before = requests(&mut app)
        .iter()
        .filter(|request| request.contains("/v1/models"))
        .count();
    assert!(before >= 1, "read once at start");
    app.fast_forward(Duration::from_secs(11)).unwrap();
    let deadline = std::time::Instant::now() + WAIT;
    loop {
        let after = requests(&mut app)
            .iter()
            .filter(|request| request.contains("/v1/models"))
            .count();
        if after > before {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the models were not read again"
        );
    }
}

#[test]
fn the_penalties_wait_under_anthropic_and_the_schema_says_when_it_is_not_json() {
    let mut app = start(vec![]);
    app.press("role:button[Toggle parameters drawer]").unwrap();
    // Under Anthropic the penalties are the OpenAI protocols', and inert.
    app.wait_for("text:Presence (OpenAI)").unwrap();
    app.wait_for("text:Frequency (OpenAI)").unwrap();
    assert!(
        !app.screen().enabled("label:Presence").unwrap(),
        "Anthropic has no penalties"
    );
    assert!(
        !app.screen().enabled("label:Frequency").unwrap(),
        "Anthropic has no penalties"
    );
    app.press("label:JSON Schema (llguidance)").unwrap();
    app.wait_for("label:JSON schema").unwrap();
    assert!(!has(app.screen(), "Invalid JSON syntax in schema"));
    app.clear("label:JSON schema").unwrap();
    app.type_text("label:JSON schema", "{\"type\":").unwrap();
    app.wait_until("the schema is refused", WAIT, |screen| {
        has(screen, "Invalid JSON syntax in schema")
    })
    .unwrap();
    app.clear("label:JSON schema").unwrap();
    app.type_text("label:JSON schema", "{}").unwrap();
    app.wait_until("the schema is accepted", WAIT, |screen| {
        !has(screen, "Invalid JSON syntax in schema")
    })
    .unwrap();
}

/// A starter sends its own prompt, and what was typed stays as the draft:
/// the web Studio's `handleSend(item.prompt)` leaves `input` and the
/// conversation's draft alone.
#[test]
fn a_starter_sends_its_prompt_and_leaves_what_is_typed() {
    let mut app = start(vec![reply_lines("A buffer, in safe Rust.", true)]);
    app.type_text(PROMPT, "my own draft").unwrap();
    app.press("role:button[Write safe Rust]").unwrap();
    wait_for_send(&mut app);
    let request = stream_requests(MESSAGES).pop().unwrap();
    let body = body_of(&request).to_string();
    assert!(body.contains("lock-free SPSC ring buffer"), "{body}");
    assert!(!body.contains("my own draft"), "{body}");
    assert!(draft_is(app.screen(), "my own draft"));
}

/// Deleting the last conversation leaves a fresh one at hand, as the web
/// Studio's does; the save in flight lands before the delete, and nothing
/// saves the deleted one again.
#[test]
fn deleting_the_last_conversation_leaves_a_fresh_one_and_saves_nothing_after() {
    let mut app = start_with(vec![reply_lines("Hello.", true)], persistent_routes());
    app.type_text(PROMPT, "Hi").unwrap();
    app.press("role:button[Send message]").unwrap();
    wait_for_send(&mut app);
    wait_for_request(&mut app, "the save", |request| {
        request.starts_with("PUT ") && request.contains("/v1/conversations/")
    });
    app.on_dialog(|_| nsh_testing::DialogAnswer::Press("Delete".to_owned()));
    app.press("label:Delete conversation >> nth=0").unwrap();
    let all = wait_for_request(&mut app, "the delete", |request| {
        request.starts_with("DELETE ")
    });
    let delete = all
        .iter()
        .position(|request| request.starts_with("DELETE "))
        .unwrap();
    let save = all
        .iter()
        .rposition(|request| request.starts_with("PUT "))
        .unwrap();
    assert!(
        save < delete,
        "the save lands before the delete: {} then {}",
        all[save],
        all[delete]
    );
    // A fresh conversation at hand, with the starter page.
    app.wait_for("text:New conversation").unwrap();
    app.wait_for("role:button[Write safe Rust]").unwrap();
    // Nothing saves the deleted one behind its delete.
    app.wait(Duration::from_millis(300)).unwrap();
    let after = requests(&mut app);
    assert!(
        !after[delete..]
            .iter()
            .any(|request| request.starts_with("PUT ") && request.contains("/v1/conversations/")),
        "{after:?}"
    );
}
