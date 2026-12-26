//! The Fine-Tune Studio against the web Studio's Train tab: the recorded
//! experiments, the curves compared or replayed, and the local run history.
//! The requests are answered by a stub; the page reads them as the server's
//! camelCase JSON.

#![allow(clippy::unwrap_used)]

mod common;

use std::time::Duration;

use common::{shows_containing_screen, *};
use nsh_testing::{Headless, StubResponse};
use serde_json::{Value, json};

/// A `200` whose body is `body`.
fn ok(body: &str) -> StubResponse {
    let mut response = StubResponse::default();
    response.status = 200;
    response.body = body.as_bytes().to_vec();
    response
}

/// One run as the server records it.
fn run(id: &str, model: &str, status: &str) -> Value {
    json!({
        "runId": id,
        "mode": "sft",
        "target": "model",
        "model": model,
        "quant": "q4",
        "rank": 16,
        "status": status,
        "outDir": "./peft_sft",
        "metricsJson": "{\"bestValNll\":1.2345,\"finalTrainNll\":0.5432,\"elapsedSecs\":12.5}",
        "startedAt": 1_800_000_000,
    })
}

/// The runs the page reads on opening.
fn runs() -> String {
    json!({"runs": [
        run("r1", "Qwen3-1.7B", "succeeded"),
        run("r2", "Qwen3-0.6B", "failed"),
        run("r3", "Qwen2.5-1.5B", "running"),
        run("r4", "Qwen3-4B", "succeeded"),
        run("r5", "Qwen3-8B", "succeeded"),
    ]})
    .to_string()
}

/// A run's saved curve and Before/After samples.
fn details(id: &str) -> String {
    json!({
        "runId": id,
        "outDir": "./peft_sft",
        "metrics": [
            {"step": 1, "epoch": 1, "phase": "train", "nll": 2.5, "gradNorm": 1.2},
            {"step": 2, "epoch": 1, "phase": "train", "nll": 1.8, "gradNorm": 0.9},
            {"step": 2, "epoch": 1, "phase": "eval", "nll": 1.9},
            {"step": 3, "epoch": 1, "phase": "train", "nll": 1.2, "gradNorm": 0.4},
        ],
        "report": {
            "comparisons": [{
                "prompt": "What is the capital of France?",
                "expected": " Paris.",
                "baseOutput": " London.",
                "tunedOutput": " Paris.",
            }],
        },
    })
    .to_string()
}

/// The routes of a server with four recorded runs and one open session.
fn routes() -> Vec<(&'static str, StubResponse)> {
    vec![
        (
            "GET http://127.0.0.1:8420/v1/train/runs?limit=50",
            ok(&runs()),
        ),
        (
            "GET http://127.0.0.1:8420/v1/train/sessions",
            ok(r#"{"sessions":[{"sessionId":"s1"}],"maxSessions":2}"#),
        ),
        (
            "GET http://127.0.0.1:8420/v1/train/runs/r1/details",
            ok(&details("r1")),
        ),
        (
            "GET http://127.0.0.1:8420/v1/train/runs/r2/details",
            ok(&details("r2")),
        ),
        (
            "GET http://127.0.0.1:8420/v1/train/runs/r3/details",
            ok(&details("r3")),
        ),
        (
            "GET http://127.0.0.1:8420/v1/train/runs/r4/details",
            ok(&details("r4")),
        ),
        (
            "GET http://127.0.0.1:8420/v1/train/runs/r5/details",
            ok(&details("r5")),
        ),
    ]
}

/// Opens the Train tab.
fn open(app: &mut Headless) {
    app.press("role:button[Train]").unwrap();
    app.wait_for("text:Fine-Tune Studio").unwrap();
}

#[test]
fn the_recorded_experiments_show_their_measures_and_replay_the_pressed_run() {
    let mut app = common::start_full(vec![], routes(), vec![]);
    open(&mut app);
    app.wait_for("text:Recent Experiments Comparison (5)")
        .unwrap();
    // The table reads the summary as the web Studio does, in either
    // spelling, and words the state in its own colors.
    for text in [
        "Qwen3-1.7B",
        "SFT",
        "q4 · r=16",
        "1.2345",
        "0.5432",
        "12.5s",
        "succeeded",
        "failed",
        "running",
        "./peft_sft",
    ] {
        assert!(
            shows_containing_screen(app.screen(), text),
            "missing {text}: {:?}",
            app.screen().texts()
        );
    }
    // A row is a press, not a nested button around its comparison box.
    app.press("role:button[Replay r1]").unwrap();
    app.wait_for("text:Historical Replay ·").unwrap();
    app.wait_for("text:Saved Training / Eval Error (NLL)")
        .unwrap();
    app.wait_for("text:Saved Before vs After Held-Out Samples")
        .unwrap();
    for text in [
        "Q: What is the capital of France?",
        "BASE",
        "FINE-TUNED",
        " Paris.",
    ] {
        assert!(
            shows_containing_screen(app.screen(), text),
            "missing {text}: {:?}",
            app.screen().texts()
        );
    }
    // The details were read from the run's own endpoint.
    assert!(
        network_requests(&mut app)
            .iter()
            .any(|request| request.ends_with("/v1/train/runs/r1/details"))
    );
    // Close puts the replay away, not the table.
    app.press("role:button[Close]").unwrap();
    app.wait_for_gone("text:Historical Replay ·", WAIT).unwrap();
    assert!(app.screen().shows("Recent Experiments Comparison (5)"));
}

#[test]
fn two_to_four_runs_can_be_compared_and_the_overlay_reads_their_curves() {
    let mut app = common::start_full(vec![], routes(), vec![]);
    open(&mut app);
    app.wait_for("text:Recent Experiments Comparison (5)")
        .unwrap();
    app.press("role:checkbox[Compare r1]").unwrap();
    app.press("role:checkbox[Compare r2]").unwrap();
    app.wait_for("text:Multi-Run Loss Curve Overlay (2 runs)")
        .unwrap();
    // The legend names the model, rank and quantization; the range is the
    // web Studio's words (lower is better).
    for text in [
        "Qwen3-1.7B (r=16 q4)",
        "Qwen3-0.6B (r=16 q4)",
        "lower is better",
    ] {
        assert!(
            shows_containing_screen(app.screen(), text),
            "missing {text}: {:?}",
            app.screen().texts()
        );
    }
    app.press("role:checkbox[Compare r3]").unwrap();
    app.press("role:checkbox[Compare r4]").unwrap();
    app.wait_for("text:Multi-Run Loss Curve Overlay (4 runs)")
        .unwrap();
    // A fifth check replaces the oldest: four stand compared, as the web's.
    app.press("role:checkbox[Compare r5]").unwrap();
    app.wait_for("text:Multi-Run Loss Curve Overlay (4 runs)")
        .unwrap();
    assert!(shows_containing_screen(app.screen(), "Qwen3-8B (r=16 q4)"));
    assert!(!shows_containing_screen(
        app.screen(),
        "Qwen3-1.7B (r=16 q4)"
    ));
    // Clear Comparison empties the overlay.
    app.press("role:button[Clear Comparison]").unwrap();
    app.wait_for_gone("text:Multi-Run Loss Curve Overlay (4 runs)", WAIT)
        .unwrap();
}

#[test]
fn the_lab_shows_the_session_count_and_the_local_run_history() {
    let mut app = common::start_full(vec![], routes(), vec![]);
    open(&mut app);
    app.wait_for("text:Recent Experiments Comparison (5)")
        .unwrap();
    app.press("role:button[Advanced API Lab]").unwrap();
    app.wait_for("text:ACTIVE SESSIONS").unwrap();
    // The count and the most the server allows are two figures in the web's.
    for text in [
        "1",
        " / 2",
        "RECORDED CLI RUNS",
        "Local Training Run History (SQLite)",
    ] {
        assert!(
            shows_containing_screen(app.screen(), text),
            "missing {text}: {:?}",
            app.screen().texts()
        );
    }
    // The history is every run, not only the comparison's first twelve.
    assert!(app.screen().shows("Qwen3-4B"));
    assert!(app.screen().shows("GET /v1/train/runs · tensa train runs"));
    // Back to the guided view: the comparison is still there.
    // The header's switch, not the banner's way back.
    app.press("role:button[Guided Fine-Tuning] >> nth=0")
        .unwrap();
    app.wait_for("text:Recent Experiments Comparison (5)")
        .unwrap();
}

#[test]
fn an_empty_history_says_the_command_that_fills_it() {
    let mut routes = routes();
    routes.retain(|(route, _)| !route.contains("/v1/train/runs?"));
    routes.push((
        "GET http://127.0.0.1:8420/v1/train/runs?limit=50",
        ok(r#"{"runs":[]}"#),
    ));
    let mut app = common::start_full(vec![], routes, vec![]);
    open(&mut app);
    app.press("role:button[Advanced API Lab]").unwrap();
    app.wait_for("text:No CLI training runs recorded yet. Run")
        .unwrap();
    assert!(
        app.screen()
            .shows("tensa train sft --model deepseek-r1-1.5b --data sft.jsonl --out ./peft_sft")
    );
}

/// The routes with the history refused, as a server that has lost it
/// answers.
fn history_refused() -> Vec<(&'static str, StubResponse)> {
    let mut routes = routes();
    routes.retain(|(route, _)| !route.contains("/v1/train/runs?"));
    let mut refused = StubResponse::default();
    refused.status = 500;
    refused.body = br#"{"error":{"message":"training history is unavailable"}}"#.to_vec();
    routes.push(("GET http://127.0.0.1:8420/v1/train/runs?limit=50", refused));
    // The wizard on the page reads its own three and looks at its sample;
    // answered, so that only the history's refusal is said.
    routes.push((
        "GET http://127.0.0.1:8420/v1/train/presets",
        ok(r#"{"presets":[]}"#),
    ));
    routes.push((
        "GET http://127.0.0.1:8420/v1/train/jobs",
        ok(r#"{"jobs":[]}"#),
    ));
    routes.push((
        "POST http://127.0.0.1:8420/v1/train/preview",
        ok(
            r#"{"detectedKind":"sft","rowCount":5,"duplicateCount":0,"emptyCount":0,"leakageCount":0,"leakageSamples":[],"samples":[],"warnings":[]}"#,
        ),
    ));
    routes
}

/// How many times the history was asked for.
fn history_reads(app: &mut Headless) -> usize {
    network_requests(app)
        .iter()
        .filter(|request| request.contains("/v1/train/runs?"))
        .count()
}

#[test]
fn a_failed_read_says_why_and_refresh_reads_the_lists_again() {
    let mut app = common::start_full(vec![], history_refused(), vec![]);
    open(&mut app);
    app.wait_until("the read error", WAIT, |screen| {
        shows_containing_screen(screen, "training history is unavailable")
    })
    .unwrap();
    let before = history_reads(&mut app);
    app.press("role:button[Refresh]").unwrap();
    let deadline = std::time::Instant::now() + WAIT;
    loop {
        let after = history_reads(&mut app);
        if after > before {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "Refresh did not read again"
        );
        app.wait(Duration::from_millis(50)).unwrap();
    }
}

#[test]
fn coming_back_to_the_tab_keeps_what_the_page_was_told() {
    // The web mounts a tab's page the first time its tab is chosen and
    // keeps it: what it was told stays on it, and nothing is read again
    // until Refresh.
    let mut app = common::start_full(vec![], history_refused(), vec![]);
    open(&mut app);
    // The wizard on the page looks at its sample once it settles; let that
    // answer land first, as a thing done well clears the page's banner.
    wait_for_request(&mut app, "the sample looked at", |request| {
        request.contains("/v1/train/preview")
    });
    app.wait(Duration::from_millis(400)).unwrap();
    app.press("role:button[Refresh]").unwrap();
    app.wait_until("the read error", WAIT, |screen| {
        shows_containing_screen(screen, "training history is unavailable")
    })
    .unwrap();
    let before = history_reads(&mut app);
    app.press("role:button[Chat]").unwrap();
    app.press("role:button[Train]").unwrap();
    app.wait(Duration::from_millis(600)).unwrap();
    assert!(
        shows_containing(&app, "training history is unavailable"),
        "the error is still on the page"
    );
    assert_eq!(
        history_reads(&mut app),
        before,
        "coming back to the tab reads nothing again"
    );
}
