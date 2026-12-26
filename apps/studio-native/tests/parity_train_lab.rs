//! The Advanced API Lab against the web Studio's: the sessions it shows and
//! what their stream says, a session started from its form, a step run by
//! hand and the adapter exported, a sample from the base and the tuned
//! weights, and a session closed. The requests are answered by a stub; the
//! page reads them as the server's camelCase JSON, and a session's events as
//! its stream names them.

#![allow(clippy::unwrap_used)]

mod common;

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Instant,
};

use common::*;
use nsh_testing::{Headless, StubResponse, StubRoute};
use serde_json::json;

/// The server the app talks to in tests.
const SERVER: &str = "http://127.0.0.1:8420";

/// A session as the server words it, at `step`.
fn session(id: &str, step: u64) -> String {
    json!({
        "sessionId": id,
        "modelPath": "/hub/models--Qwen--Qwen3-0.6B",
        "modelType": "qwen3",
        "device": "mps",
        "numLayers": 28,
        "hiddenSize": 1024,
        "vocabSize": 151_936,
        "trainableParams": 9_175_040,
        "baseMemoryBytes": 513_802_240_u64,
        "trainerMemoryBytes": 230_686_720_u64,
        "step": step,
        "accumulatedMicroBatches": 0,
        "snapshots": [],
        "createdAtUnixS": 1_800_000_000,
    })
    .to_string()
}

/// The events of session `s1`'s stream, in the order the server sends them.
fn events() -> Script {
    vec![
        (
            "session_created",
            r#"{"sessionId":"s1","kind":"session_created","step":0,"timestampMs":1000,"data":{"modelType":"qwen3"}}"#,
        ),
        (
            "forward_backward",
            r#"{"sessionId":"s1","kind":"forward_backward","step":3,"timestampMs":2000,"data":{"meanNll":1.25,"totalLoss":12.5,"supervisedTokens":10}}"#,
        ),
        (
            "optim_step",
            r#"{"sessionId":"s1","kind":"optim_step","step":4,"timestampMs":3000,"data":{"gradNorm":0.5,"lr":0.0003,"gradScale":1.0}}"#,
        ),
        // A kind the page only lists, and a frame that is no event.
        (
            "snapshot",
            r#"{"sessionId":"s1","kind":"snapshot","step":4,"timestampMs":4000,"data":{"name":"best"}}"#,
        ),
        ("optim_step", "not json"),
    ]
}

/// What a backward pass and an optimizer step answered.
const FORWARD_BACKWARD: &str = r#"{"results":[],"totalLoss":12.5,"meanNll":1.234,"supervisedTokens":10,"accumulatedMicroBatches":1,"replayed":false}"#;
const OPTIM_STEP: &str =
    r#"{"step":4,"lr":0.0003,"gradNorm":0.4567,"gradScale":1.0,"replayed":false}"#;

/// A `200` whose body is `body`.
fn ok(body: &str) -> StubResponse {
    let mut response = StubResponse::default();
    response.status = 200;
    response.body = body.as_bytes().to_vec();
    response
}

/// `METHOD` on the server's `/v1/train` `path`.
fn route(method: &str, path: &str) -> String {
    format!("{method} {SERVER}/v1/train{path}")
}

/// The routes every lab test needs: the page's lists, with `sessions` open
/// and no run recorded, and the wizard's jobs (read on the way to the lab).
fn reading_routes(sessions: &str) -> Vec<(String, StubRoute)> {
    [
        ok(&format!(r#"{{"sessions":[{sessions}],"maxSessions":2}}"#)),
        ok(r#"{"runs":[]}"#),
        ok(r#"{"jobs":[]}"#),
    ]
    .into_iter()
    .zip([
        route("GET", "/sessions"),
        route("GET", "/runs?limit=50"),
        route("GET", "/jobs"),
    ])
    .map(|(response, path)| (path, StubRoute::Response(response)))
    .collect()
}

/// The app on routes built as the test goes, and the streams scripted.
fn start_lab(routes: &[(String, StubRoute)], scripts: Scripts) -> Headless {
    let routes = routes
        .iter()
        .map(|(route, answered)| (route.as_str(), answered.clone()))
        .collect();
    start_handled(routes, scripts)
}

/// Opens the Train tab on its lab.
fn open_lab(app: &mut Headless) {
    app.press("role:button[Train]").unwrap();
    app.wait_for("text:Fine-Tune Studio").unwrap();
    app.press("role:button[Advanced API Lab]").unwrap();
    app.wait_for("text:Interactive Training Sessions").unwrap();
}

/// Whether a text on screen contains `needle`.
fn shows(app: &Headless, needle: &str) -> bool {
    shows_containing(app, needle)
}

/// Asserts each of `texts` is on screen, naming the one that is not.
fn expect(app: &Headless, texts: &[&str]) {
    for text in texts {
        assert!(shows(app, text), "missing {text:?}");
    }
}

/// Waits until some text on screen contains `needle`.
fn wait_shows(app: &mut Headless, needle: &str) {
    app.wait_until(needle, WAIT, |screen| {
        screen.texts().iter().any(|text| text.contains(needle))
    })
    .unwrap();
}

/// Waits until the last request made with `method` to `path` carries
/// `part` in its body, and gives the body.
fn wait_body(app: &mut Headless, method: &str, path: &str, part: &str) -> String {
    let deadline = Instant::now() + WAIT;
    loop {
        if let Some(body) = last_request_body_to(app, method, path)
            && body.contains(part)
        {
            return body;
        }
        assert!(
            Instant::now() < deadline,
            "no body with {part:?} went to {path}"
        );
    }
}

#[test]
fn the_lab_shows_the_open_sessions_and_what_their_stream_says() {
    let routes = reading_routes(&session("s1", 3));
    let mut app = start_lab(
        &routes,
        vec![("/v1/train/sessions/s1/events", vec![events()].into())],
    );
    open_lab(&mut app);
    expect(
        &app,
        &[
            "Advanced API Lab",
            "/v1/train/sessions/*",
            "ACTIVE SESSIONS",
            "1",
            " / 2",
            "SELECTED STEP",
            "RECORDED CLI RUNS",
            "LATEST LOSS / GRAD NORM",
            "Start Session",
            "8-bit AdamW (3.94x smaller optimizer state)",
            "Model Directory or Preset",
            "Base Quantization",
            "LoRA Rank / LoRA+",
            "Live SSE Telemetry",
            "NLL Loss",
            "Grad Norm",
            "Interactive Fine-Tune Step & PEFT Export",
            "Run 1 Step (Fwd+Bwd+Optim)",
            "Export PEFT",
            "Base vs Current LoRA A/B Comparison",
            "Compare A/B",
            "Click Compare A/B to sample.",
        ],
    );
    // The session's card, as the web Studio words it.
    expect(
        &app,
        &[
            "s1 · qwen3 (28L)",
            "step 3 · base 490.0 MiB + trainer 220.0 MiB · 9.18M LoRA",
        ],
    );
    // The stream's events: the newest first, each with its step and its
    // measures; the measures on the curve and in the lab's figures.
    wait_shows(&mut app, "Mean NLL Loss");
    expect(
        &app,
        &[
            "forward_backward",
            "step=3 {\"meanNll\":1.25,\"totalLoss\":12.5,\"supervisedTokens\":10}",
            "optim_step",
            "step=4 {\"gradNorm\":0.5,\"lr\":0.0003,\"gradScale\":1.0}",
            "snapshot",
            "1.2500",
            "0.500",
            // The curve shows the measure chosen: the loss alone so far.
            "min 1.2500 · max 1.2500 · latest",
        ],
    );
    // The other measure draws its own curve, in its own title.
    app.press("role:button[Grad Norm]").unwrap();
    app.wait_for("text:Global L2 Grad Norm").unwrap();
    wait_shows(&mut app, "min 0.5000 · max 0.5000 · latest");
    assert!(!app.screen().shows("Waiting for SSE events…"));
}

#[test]
fn a_session_is_started_from_the_form_and_followed() {
    let started = Arc::new(AtomicBool::new(false));
    let listed = {
        let started = Arc::clone(&started);
        handled(move || {
            ok(&if started.load(Ordering::SeqCst) {
                format!(r#"{{"sessions":[{}],"maxSessions":2}}"#, session("s2", 0))
            } else {
                r#"{"sessions":[],"maxSessions":2}"#.to_owned()
            })
        })
    };
    let launching = {
        let started = Arc::clone(&started);
        handled(move || {
            started.store(true, Ordering::SeqCst);
            ok(&session("s2", 0))
        })
    };
    let mut routes = reading_routes("");
    routes[0] = (route("GET", "/sessions"), listed);
    routes.push((route("POST", "/sessions"), launching));
    let mut app = start_lab(&routes, Vec::new());
    open_lab(&mut app);
    wait_shows(
        &mut app,
        "No active GPU training sessions. Start one above or connect via",
    );
    // The form as it opens: the web Studio's own values.
    app.press("role:button[Start Session]").unwrap();
    let body = wait_body(&mut app, "POST", "/v1/train/sessions", r#""optim8bit""#);
    assert_eq!(
        body,
        r#"{"model":"deepseek-r1-1.5b","quant":"q4","rank":16,"loraPlus":4.0,"optim8bit":true}"#
    );
    wait_shows(&mut app, "Session s2 ready on mps");
    wait_shows(&mut app, "s2 · qwen3 (28L)");
    // With a number that is not one, the web Studio's own is sent.
    app.clear("label:deepseek-r1-1.5b or /path/to/model")
        .unwrap();
    app.type_text("label:deepseek-r1-1.5b or /path/to/model", "qwen3-1.7b")
        .unwrap();
    app.clear("label:16").unwrap();
    app.type_text("label:16", "eight").unwrap();
    app.clear("label:4.0").unwrap();
    app.press("role:button[Start Session]").unwrap();
    wait_body(
        &mut app,
        "POST",
        "/v1/train/sessions",
        r#""rank":16,"loraPlus":1.0"#,
    );
    let body = last_request_body_to(&mut app, "POST", "/v1/train/sessions").unwrap();
    assert!(body.starts_with(r#"{"model":"qwen3-1.7b""#), "{body}");
}

#[test]
fn a_step_is_run_by_hand_and_the_adapter_exported() {
    let mut routes = reading_routes(&session("s1", 3));
    for (path, answer) in [
        ("/sessions/s1/forward_backward", FORWARD_BACKWARD),
        ("/sessions/s1/optim_step", OPTIM_STEP),
        (
            "/sessions/s1/export",
            r#"{"outDir":"./peft_studio_export","step":4,"trainableParams":9175040}"#,
        ),
    ] {
        routes.push((
            format!("POST {SERVER}/v1/train{path}"),
            StubRoute::Response(ok(answer)),
        ));
    }
    let mut app = start_lab(&routes, Vec::new());
    open_lab(&mut app);
    // A learning rate that is not a positive number is refused here, in the
    // web Studio's words, before anything is asked of the server.
    app.clear("label:3e-4").unwrap();
    app.type_text("label:3e-4", "0").unwrap();
    app.press("role:button[Run 1 Step (Fwd+Bwd+Optim)]")
        .unwrap();
    wait_shows(
        &mut app,
        "Learning rate must be a positive number (e.g. 3e-4)",
    );
    assert!(
        !network_requests(&mut app)
            .iter()
            .any(|request| request.contains("/forward_backward")),
        "a step was asked for"
    );
    // A step is a backward pass over the pair, then the optimizer's.
    app.clear("label:3e-4").unwrap();
    app.type_text("label:3e-4", "3e-4").unwrap();
    app.press("role:button[Run 1 Step (Fwd+Bwd+Optim)]")
        .unwrap();
    let body = wait_body(&mut app, "POST", "/forward_backward", r#""zeroGrad""#);
    assert_eq!(
        body,
        r#"{"examples":[{"prompt":"What is the capital of France?","completion":" The capital of France is Paris."}],"loss":{"type":"cross_entropy"},"zeroGrad":true}"#
    );
    wait_body(&mut app, "POST", "/optim_step", r#""lr":0.0003"#);
    wait_shows(
        &mut app,
        "Step 4 complete: mean_nll=1.2340, grad_norm=0.457",
    );
    // The adapter, written where the field says.
    app.press("role:button[Export PEFT]").unwrap();
    let body = wait_body(&mut app, "POST", "/export", "peft_studio_export");
    assert_eq!(body, r#"{"outDir":"./peft_studio_export"}"#);
    wait_shows(
        &mut app,
        "Exported standard HuggingFace PEFT adapter to ./peft_studio_export",
    );
}

#[test]
fn the_base_and_the_tuned_weights_are_sampled_side_by_side() {
    let calls = Arc::new(AtomicUsize::new(0));
    let sampled = {
        let calls = Arc::clone(&calls);
        handled(move || {
            let (weights, text, logprobs): (&str, &str, [f64; 2]) =
                if calls.fetch_add(1, Ordering::SeqCst) == 0 {
                    ("base", " The capital of France is London.", [-1.5, -0.5])
                } else {
                    (
                        "current",
                        " The capital of France is Paris.",
                        [-0.25, -0.75],
                    )
                };
            ok(&json!({
                "weights": weights,
                "completions": [{
                    "promptIndex": 0,
                    "promptIds": [10, 11],
                    "completionIds": [20, 21],
                    "samplingLogprobs": logprobs,
                    "entropies": [1.0, 3.0],
                    "finishedEos": false,
                    "text": text,
                }],
            })
            .to_string())
        })
    };
    let mut routes = reading_routes(&session("s1", 3));
    routes.push((route("POST", "/sessions/s1/sample"), sampled));
    let mut app = start_lab(&routes, Vec::new());
    open_lab(&mut app);
    wait_shows(&mut app, "s1 · qwen3 (28L)");
    app.press("role:button[Compare A/B]").unwrap();
    // The base weights first, greedily, then the tuned ones.
    let deadline = Instant::now() + WAIT;
    let bodies = loop {
        let bodies = request_bodies_to(&mut app, "POST", "/sample");
        if bodies.len() == 2 {
            break bodies;
        }
        assert!(
            Instant::now() < deadline,
            "two samples never went out: {bodies:?}"
        );
    };
    assert_eq!(
        bodies,
        [
            r#"{"prompts":[{"prompt":"What is the capital of France?"}],"n":1,"maxNewTokens":48,"temperature":0.0,"weights":"base","decode":true}"#,
            r#"{"prompts":[{"prompt":"What is the capital of France?"}],"n":1,"maxNewTokens":48,"temperature":0.0,"weights":"current","decode":true}"#,
        ]
    );
    wait_shows(&mut app, "CURRENT LoRA (STEP 3)");
    expect(
        &app,
        &[
            "BASE MODEL (LoRA OFF)",
            " The capital of France is London.",
            "avg lp -1.000 · H 2.00",
            " The capital of France is Paris.",
            "avg lp -0.500 · H 2.00",
        ],
    );
}

#[test]
fn a_closed_session_is_let_go_and_the_lab_says_so() {
    let closed = Arc::new(AtomicBool::new(false));
    let listed = {
        let closed = Arc::clone(&closed);
        handled(move || {
            ok(&if closed.load(Ordering::SeqCst) {
                r#"{"sessions":[],"maxSessions":2}"#.to_owned()
            } else {
                format!(r#"{{"sessions":[{}],"maxSessions":2}}"#, session("s1", 3))
            })
        })
    };
    let closing = {
        let closed = Arc::clone(&closed);
        handled(move || {
            closed.store(true, Ordering::SeqCst);
            ok(r#"{"sessionId":"s1","closed":true}"#)
        })
    };
    let mut routes = reading_routes("");
    routes[0] = (route("GET", "/sessions"), listed);
    routes.push((route("DELETE", "/sessions/s1"), closing));
    let mut app = start_lab(&routes, Vec::new());
    open_lab(&mut app);
    wait_shows(&mut app, "s1 · qwen3 (28L)");
    app.press("role:button[Close session and release GPU memory]")
        .unwrap();
    wait_shows(&mut app, "Closed session s1 and released GPU memory.");
    wait_shows(
        &mut app,
        "No active GPU training sessions. Start one above or connect via",
    );
    // Nothing selected: the step is a dash until a session is opened.
    assert!(app.screen().shows("—"));
}
