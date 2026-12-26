//! The Runtime page's and the Decide page's parity with the web Studio: the
//! error banner of a failed load and its going after a good action, Unload
//! held back while a lease holds the model, the TTL field sending only what
//! was typed, the actual size of a ready model, a job's error, the work dot
//! on the rail, and the deciders listed by family. The scaffolding is shared
//! through `tests/common`.

#![allow(clippy::unwrap_used)]

mod common;

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};

use common::*;
use nsh_testing::{Headless, StubResponse, StubRoute};
use tensa_studio_native::api::sse::{EventRx, EventSource, SseEvent, StreamRequest};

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

/// A model as the server lists it, in `state`, with `leases` and, when
/// `keep_alive` is some, that TTL; ready ones hold `allocated` bytes.
fn model(id: &str, state: &str, leases: u32, keep_alive: Option<u32>, allocated: u64) -> String {
    let keep_alive = keep_alive.map_or_else(String::new, |secs| format!(r#","keepAliveS":{secs}"#));
    format!(
        r#"{{"descriptor":{{"id":"{id}","family":"qwen4","capabilities":["chat"],"estimatedBytes":100}},"state":"{state}","allocatedBytes":{allocated},"activeLeases":{leases},"pinned":false{keep_alive}}}"#
    )
}

/// A decider of the decider's family, without the `decide` capability.
fn family_decider(id: &str) -> String {
    format!(
        r#"{{"descriptor":{{"id":"{id}","family":"strands-decider","capabilities":["chat"],"estimatedBytes":100}},"state":"unloaded","allocatedBytes":0,"activeLeases":0,"pinned":false}}"#
    )
}

/// `start` with the models and the jobs the server lists: the snapshot the
/// events open with is the models, and nothing else is streamed.
fn start_runtime(
    models: &[String],
    routes: Vec<(&str, StubResponse)>,
    jobs: Option<&str>,
) -> Headless {
    let listed = format!(r#"{{"models":[{}]}}"#, models.join(","));
    let snapshot = leak(format!(
        r#"{{"status":{STATUS},"models":[{}]}}"#,
        models.join(",")
    ));
    // A test that wants the list read again to differ (a load still running)
    // gives its own answer for the read.
    let mut all: Vec<(String, StubResponse)> = Vec::new();
    if !routes
        .iter()
        .any(|(route, _)| *route == "GET http://127.0.0.1:8420/v1/runtime/models")
    {
        all.push((
            "GET http://127.0.0.1:8420/v1/runtime/models".to_owned(),
            ok(&listed),
        ));
    }
    all.extend(
        routes
            .into_iter()
            .map(|(route, response)| (route.to_owned(), response)),
    );
    if let Some(jobs) = jobs {
        all.push((
            "GET http://127.0.0.1:8420/v1/jobs".to_owned(),
            ok(&format!(r#"{{"jobs":[{jobs}]}}"#)),
        ));
    }
    let routes: Vec<(&str, StubResponse)> = all
        .into_iter()
        .map(|(route, response)| (leak(route), response))
        .collect();
    let scripts = vec![(
        "/v1/runtime/events",
        VecDeque::from([vec![("snapshot", snapshot)]]),
    )];
    start_full(vec![], routes, scripts)
}

/// A job as the server lists it.
fn job(id: &str, state: &str, error: Option<&str>) -> String {
    let error = error.map_or_else(
        || r#""error":null"#.to_owned(),
        |error| format!(r#""error":"{error}""#),
    );
    format!(
        r#"{{"id":"{id}","capability":"music","modelId":"ace-music","state":"{state}","progress":0.5,"stage":"loading model",{error}}}"#
    )
}

/// Whether a text on screen contains `needle`.
fn shows(app: &Headless, needle: &str) -> bool {
    shows_containing(app, needle)
}

/// A cold load can outlast the request that asked for it (the desktop's
/// HTTP gives up after 60 s): the load goes on at the server, and the list
/// read again says so, so no error is shown for a load that is running.
#[test]
fn a_load_still_running_after_its_request_failed_is_no_error() {
    let loading = format!(
        r#"{{"models":[{}]}}"#,
        model("qwen4-35b-a3b", "loading", 0, None, 0)
    );
    let routes = vec![
        (
            "POST http://127.0.0.1:8420/v1/runtime/models/load",
            failing(504, "gateway timeout"),
        ),
        ("GET http://127.0.0.1:8420/v1/runtime/models", ok(&loading)),
    ];
    let mut app = start_runtime(
        &[model("qwen4-35b-a3b", "unloaded", 0, None, 0)],
        routes,
        None,
    );
    app.press("role:button[Runtime]").unwrap();
    app.wait_for("role:button[Load]").unwrap();
    app.press("role:button[Load]").unwrap();
    app.wait_until("the model loading", WAIT, |screen| {
        shows_containing_screen(screen, "LOADING") || shows_containing_screen(screen, "loading")
    })
    .unwrap();
    assert!(
        !shows(&app, "gateway timeout"),
        "a load still going on is no failure"
    );
}

#[test]
fn a_failed_load_shows_its_error_and_the_next_action_takes_it_away() {
    let routes = vec![
        (
            "POST http://127.0.0.1:8420/v1/runtime/models/load",
            failing(500, "the device is busy"),
        ),
        (
            "POST http://127.0.0.1:8420/v1/runtime/models/unload",
            ok(""),
        ),
    ];
    let mut app = start_runtime(
        &[model("qwen4-35b-a3b", "unloaded", 0, None, 0)],
        routes,
        None,
    );
    app.press("role:button[Runtime]").unwrap();
    app.wait_for("role:button[Load]").unwrap();
    assert!(!shows(&app, "the device is busy"));
    // With no work in flight, the rail shows no dot.
    assert!(
        !app.screen()
            .layout_nodes()
            .iter()
            .any(|node| node.test_id.as_deref() == Some("runtime-job-dot"))
    );
    app.press("role:button[Load]").unwrap();
    app.wait_until("the error banner", WAIT, |screen| {
        shows_containing_screen(screen, "the device is busy")
    })
    .unwrap();
    // The next action that works takes the banner away.
    app.press("role:button[Unload All Idle]").unwrap();
    wait_for_request(&mut app, "the unload", |request| {
        request.ends_with("/v1/runtime/models/unload")
    });
    app.wait_until("the banner gone", WAIT, |screen| {
        !shows_containing_screen(screen, "the device is busy")
    })
    .unwrap();
}

#[test]
fn unload_is_disabled_while_a_lease_holds_the_model() {
    let models = [
        model("leased", "ready", 2, None, 1024),
        model("free", "ready", 0, None, 1024),
    ];
    let mut app = start_runtime(&models, vec![], None);
    app.press("role:button[Runtime]").unwrap();
    app.wait_until("the models listed", WAIT, |screen| {
        screen.count("role:button[Unload]").unwrap() == 2
    })
    .unwrap();
    // The leased one cannot go; the free one can.
    assert!(
        !app.screen()
            .enabled("role:button[Unload] >> nth=0")
            .unwrap()
    );
    assert!(
        app.screen()
            .enabled("role:button[Unload] >> nth=1")
            .unwrap()
    );
    // A ready model shows Pin and Unload, not Load.
    assert_eq!(app.screen().count("role:button[Load]").unwrap(), 0);
    assert_eq!(app.screen().count("role:button[Pin]").unwrap(), 2);
}

#[test]
fn the_ttl_field_shows_the_servers_ttl_and_sends_only_what_was_typed() {
    let models = [
        model("with-ttl", "unloaded", 0, Some(300), 0),
        model("no-ttl", "unloaded", 0, None, 0),
    ];
    let mut app = start_runtime(
        &models,
        vec![("POST http://127.0.0.1:8420/v1/runtime/models/load", ok(""))],
        None,
    );
    app.press("role:button[Runtime]").unwrap();
    app.wait_for("label:TTL in seconds >> nth=1").unwrap();
    // The field shows the TTL the server gave the model, else nothing.
    assert!(app.screen().matches("text:300").unwrap());
    // Untouched, nothing is sent: the server's default stands.
    app.press("role:button[Load] >> nth=1").unwrap();
    let body = wait_for_body(&mut app, "no-ttl");
    assert!(!body.contains("keepAliveS"), "{body}");
    // Typed, the field's text is what goes out, as whole seconds.
    app.type_text("label:TTL in seconds >> nth=0", "42")
        .unwrap();
    app.press("role:button[Load] >> nth=0").unwrap();
    let body = wait_for_body(&mut app, "with-ttl");
    assert!(body.contains(r#""keepAliveS":30042"#), "{body}");
}

/// Waits for the body of the load of `model_id`, after the ones already made.
fn wait_for_body(app: &mut Headless, model_id: &str) -> String {
    let deadline = std::time::Instant::now() + WAIT;
    loop {
        if let Some(body) = last_request_body(app, "/v1/runtime/models/load")
            && body.contains(model_id)
        {
            return body;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "no load of {model_id} went out"
        );
        app.wait(std::time::Duration::from_millis(20)).unwrap();
    }
}

#[test]
fn a_ready_model_shows_what_it_really_holds() {
    let models = [
        model("ready-one", "ready", 1, None, 1024 * 1024),
        model("idle-one", "unloaded", 0, None, 0),
    ];
    let mut app = start_runtime(&models, vec![], None);
    app.press("role:button[Runtime]").unwrap();
    // Each thing the server says is a span of its own, as the web's row has
    // them.
    app.wait_until("the actual size", WAIT, |screen| {
        shows_containing_screen(screen, "· est: 1 KiB (actual 1.0 MiB)")
            && screen.shows("· leases: 1")
    })
    .unwrap();
    assert_eq!(app.screen().count("text:READY").unwrap(), 1);
    // A model not ready shows no actual size: its estimate alone, then its
    // leases.
    let texts = app.screen().texts();
    assert_eq!(
        texts.iter().filter(|text| **text == "· est: 1 KiB").count(),
        1
    );
    assert_eq!(
        texts.iter().filter(|text| **text == "· leases: 0").count(),
        1
    );
    assert_eq!(
        texts.iter().filter(|text| text.contains("actual")).count(),
        1
    );
}

#[test]
fn a_failed_job_shows_its_error_and_the_figures_count_the_jobs() {
    let jobs = [
        job("job-running", "running", None),
        job("job-failed", "failed", Some("the GPU fell over")),
    ]
    .join(",");
    let mut app = start_runtime(
        &[model("qwen4-35b-a3b", "unloaded", 0, None, 0)],
        vec![],
        Some(&jobs),
    );
    // The work in flight shows on the rail's Runtime item.
    app.wait_until("the work dot", WAIT, |screen| {
        screen
            .layout_nodes()
            .iter()
            .any(|node| node.test_id.as_deref() == Some("runtime-job-dot"))
    })
    .unwrap();
    app.press("role:button[Runtime]").unwrap();
    app.wait_until("the job's error", WAIT, |screen| {
        shows_containing_screen(screen, "the GPU fell over")
    })
    .unwrap();
    // The section counts every job; the figure, the ones with a worker.
    app.wait_until("the jobs counted", WAIT, |screen| {
        shows_containing_screen(screen, "ASYNC JOBS (2)")
    })
    .unwrap();
    // The web's figure is a number with its word after it, a span each.
    assert!(shows(&app, "1"));
    assert!(shows_containing(&app, "1 active"));
    assert!(shows_containing(&app, " · 0 GPU states"));
    assert!(shows(&app, "Total tracked jobs: 2"));
    // The web's header says nothing of the jobs: the rail's dot alone.
    assert!(!shows(&app, "jobs running"));
}

#[test]
fn the_decide_page_lists_a_decider_of_its_family_without_the_capability() {
    let models = [
        family_decider("strands-decider-e2b"),
        model("qwen4-35b-a3b", "unloaded", 0, None, 0),
    ];
    let mut app = start_runtime(&models, vec![], None);
    app.press("role:button[Decide]").unwrap();
    app.wait_for("text:Strands Decider v2").unwrap();
    // The choice names the decider with its state; the chat model is not one.
    app.wait_until("the decider listed", WAIT, |screen| {
        shows_containing_screen(screen, "strands-decider-e2b (unloaded)")
    })
    .unwrap();
    assert!(!shows(&app, "qwen4-35b-a3b ("));
}

/// Another server than the scaffolding's.
const SECOND: &str = "http://127.0.0.1:8499";

/// What it says of its device.
const SECOND_STATUS: &str = r#"{"deviceName":"Second Device","backend":"metal","recommendedMaxWorkingSetBytes":100,"memoryBudgetBytes":100,"deviceAllocatedBytes":0,"trackedModelBytes":0,"loadedModels":0,"registeredModels":1}"#;

/// A source that answers every stream with the snapshot of the server it was
/// asked of, and notes each URL it was asked for.
#[derive(Clone, Default)]
struct ByServer {
    opened: Arc<Mutex<Vec<String>>>,
}

impl EventSource for ByServer {
    fn open(&self, request: StreamRequest) -> EventRx {
        let (tx, rx) = tokio::sync::mpsc::channel(256);
        self.opened.lock().unwrap().push(request.url.clone());
        let status = if request.url.starts_with(SECOND) {
            SECOND_STATUS
        } else {
            STATUS
        };
        let _ = tx.try_send(Ok(SseEvent {
            event: Some("snapshot".to_owned()),
            data: format!(r#"{{"status":{status},"models":[{MODEL}]}}"#),
            id: None,
        }));
        // The stream stays open until the app lets go of it.
        std::mem::forget(tx);
        rx
    }
}

#[test]
fn the_events_stream_follows_the_server_named_in_the_drawer() {
    // A stream is the server's it was opened on, and the account is the
    // server's it was read of. The drawer's Server field is the client's
    // own, so the web has nothing to show here: a server switched to has a
    // stream of its own at once, its users are shown, and what the former's
    // put in place gives way — though the drawer closed as it applied.
    let molly =
        r##"{"users":[{"id":"molly","name":"Molly","avatarColor":"#2d7a56"}],"persistent":true}"##;
    let default = r##"{"users":[{"id":"default","name":"Default","avatarColor":"#d97757"}],"persistent":true}"##;
    let listed = format!(r#"{{"models":[{MODEL}]}}"#);
    let answers = [
        ("GET http://127.0.0.1:8420/v1/runtime/status", ok(STATUS)),
        ("GET http://127.0.0.1:8420/v1/runtime/models", ok(&listed)),
        ("GET http://127.0.0.1:8420/v1/models", ok(r#"{"data":[]}"#)),
        ("GET http://127.0.0.1:8420/v1/users", ok(molly)),
        (
            "GET http://127.0.0.1:8499/v1/runtime/status",
            ok(SECOND_STATUS),
        ),
        ("GET http://127.0.0.1:8499/v1/runtime/models", ok(&listed)),
        ("GET http://127.0.0.1:8499/v1/models", ok(r#"{"data":[]}"#)),
        ("GET http://127.0.0.1:8499/v1/users", ok(default)),
    ];
    let routes: Vec<(&str, StubRoute)> = answers
        .into_iter()
        .map(|(route, answer)| (route, StubRoute::Response(answer)))
        .collect();
    let by_server = ByServer::default();
    let mut app = common::start_streamed(routes, Arc::new(by_server.clone()));
    app.wait_for("text:M5 Pro").unwrap();
    app.wait_for("role:button[Molly]").unwrap();
    app.press("role:button[Toggle parameters drawer]").unwrap();
    app.wait_for("label:Server").unwrap();
    app.clear("label:Server").unwrap();
    app.type_text("label:Server", SECOND).unwrap();
    app.press("role:button[Close parameters]").unwrap();
    app.wait_until("the second server's device", WAIT, |screen| {
        screen.shows("Second Device")
    })
    .unwrap();
    app.wait_for("role:button[Default]").unwrap();
    let opened = by_server.opened.lock().unwrap().clone();
    assert!(
        opened
            .iter()
            .any(|url| url.starts_with(SECOND) && url.ends_with("/v1/runtime/events")),
        "no stream was opened on the second server: {opened:?}"
    );
}
