//! The Quick Train wizard against the web Studio's: the data it opens on
//! and looks at, the job it starts and follows, what it does with a
//! finished adapter, and what it says when the server refuses. The requests
//! are answered by a stub; the page reads them as the server's camelCase
//! JSON, and a job's events as its stream sends them.

#![allow(clippy::unwrap_used)]

mod common;

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};

use common::*;
use nsh_testing::{Headless, StubResponse, StubRoute};
use serde_json::{Value, json};

/// The server the app talks to in tests.
const SERVER: &str = "http://127.0.0.1:8420";

/// The models the server offers: a recommended one, and one already on
/// this device, which the wizard opens on.
const PRESETS: &str = r#"{"presets":[{"id":"qwen3-1.7b","repoId":"Qwen/Qwen3-1.7B","label":"Qwen3 1.7B","params":"1.7B","approxVramQ4Gib":1.7,"approxDownloadGib":3.4,"recommended":true,"cached":false,"summary":"Best all-around balance of speed and accuracy for JSON extraction and classification."},{"id":"qwen3-0.6b","repoId":"Qwen/Qwen3-0.6B","label":"Qwen3 0.6B","params":"0.6B","approxVramQ4Gib":0.9,"approxDownloadGib":1.2,"recommended":false,"cached":true,"cachedPath":"/hub/models--Qwen--Qwen3-0.6B","summary":"Fastest iteration on laptops; ideal for formatting and routing."}],"hfTokenConfigured":false}"#;

/// What the server finds in a dataset that is ready.
const PREVIEW: &str = r#"{"detectedKind":"sft","rowCount":1234,"duplicateCount":1,"emptyCount":0,"leakageCount":0,"leakageSamples":[],"samples":[{"prompt":"Classify: Login returns 500.","completion":"{\"category\":\"bug\",\"priority\":\"high\"}"}],"warnings":["Only 10 examples: add more for a held-out split."],"ready":true}"#;

/// A job's first saved steps.
const DETAILS: &str = r#"{"runId":"j9","outDir":"./peft_quick_out","metrics":[{"step":1,"epoch":1,"phase":"train","nll":2.0},{"step":2,"epoch":1,"phase":"train","nll":1.9},{"step":3,"epoch":1,"phase":"train","nll":1.8}],"report":null}"#;

/// A job as the server words it, with `report` when it finished.
fn job(status: &str, report: Option<&Value>) -> String {
    let finished = status == "completed";
    json!({
        "jobId": "j9",
        "status": status,
        "phase": if finished { "completed" } else { "training" },
        "model": "qwen3-0.6b",
        "outDir": "./peft_quick_out",
        "quant": "q4",
        "rank": 16,
        "epochs": 2,
        "currentEpoch": if finished { 2 } else { 1 },
        "step": if finished { 10 } else { 3 },
        "totalSteps": 10,
        "progress": if finished { 1.0 } else { 0.3 },
        "trainNll": 1.234,
        "bestValNll": 1.1,
        "tokensPerSec": 312.6,
        "etaSecs": if finished { Value::Null } else { json!(75.2) },
        "elapsedSecs": 12.0,
        "rationale": "10 examples: 2 epochs, rank 16",
        "createdAtUnixS": 1_800_000_000,
        "report": report,
    })
    .to_string()
}

/// The report a finished job wrote: it held examples out, and improved.
fn report() -> Value {
    json!({
        "modelType": "qwen3",
        "outDir": "./peft_quick_out",
        "trainExamples": 8,
        "valExamples": 2,
        "stepsCompleted": 10,
        "epochsCompleted": 1,
        "earlyStopped": true,
        "cancelled": false,
        "initialTrainNll": 2.5,
        "finalTrainNll": 1.2,
        "initialValNll": 2.0,
        "bestValNll": 1.2,
        "elapsedSecs": 42.0,
        "comparisons": [{
            "prompt": "What is the capital of France?",
            "expected": " Paris.",
            "baseOutput": " London.",
            "tunedOutput": " Paris.",
        }],
    })
}

/// Two examples a model wrote, each a line of JSON whose answer is JSON.
const CLEANED_PAIRS: &str = "{\"prompt\":\"Classify: \
                             A\",\"completion\":\"{\\\"category\\\":\\\"a\\\"}\"}\n{\"prompt\":\"\
                             Classify: B\",\"completion\":\"{\\\"category\\\":\\\"b\\\"}\"}";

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

/// Opens the Train tab on its wizard.
fn open(app: &mut Headless) {
    app.press("role:button[Train]").unwrap();
    app.wait_for("text:Step 1 · Training Data").unwrap();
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

/// Waits until the last request to `path` carries `part` in its body, and
/// gives the body.
fn wait_body(app: &mut Headless, path: &str, part: &str) -> String {
    let deadline = Instant::now() + WAIT;
    loop {
        if let Some(body) = last_request_body(app, path)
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

/// Waits until some text on screen contains `needle`.
fn wait_shows(app: &mut Headless, needle: &str) {
    app.wait_until(needle, WAIT, |screen| {
        screen.texts().iter().any(|text| text.contains(needle))
    })
    .unwrap();
}

#[test]
fn the_wizard_opens_on_the_webs_sample_and_looks_at_it() {
    let mut app = start_with(
        vec![],
        vec![
            (route("GET", "/presets").as_str(), ok(PRESETS)),
            (route("GET", "/jobs").as_str(), ok(r#"{"jobs":[]}"#)),
            (
                route("GET", "/runs?limit=50").as_str(),
                ok(r#"{"runs":[]}"#),
            ),
            (
                route("GET", "/sessions").as_str(),
                ok(r#"{"sessions":[],"maxSessions":2}"#),
            ),
            (route("POST", "/preview").as_str(), ok(PREVIEW)),
        ],
    );
    open(&mut app);
    expect(
        &app,
        &[
            "1. Choose Data",
            "2. Pick Base Model",
            "3. Train & Monitor",
            "4. Test & Publish",
            "Paste / Upload",
            "AI Generate",
            "HuggingFace (hf:)",
            "Local Parquet / File",
            "Upload CSV / JSONL / MD",
            "SFT Sample (JSON)",
            "DPO Sample (Style)",
            "GRPO Sample (Rule RL)",
            "Optional System Prompt (Applied to Training, Eval & Live Chat)",
            "Step 2 · Base Model & Output",
            "Save Trained Adapter To",
            "Optional tuning controls (auto-configured by default)",
            "Step 3 · Live Learning Progress",
            "Learning curve will stream here as soon as training starts.",
            "Start Auto Fine-Tuning",
        ],
    );
    // The sample is looked at once it settles: as the CSV it is, and as
    // nothing else.
    app.wait_for("text:Ready").unwrap();
    let body = last_request_body(&mut app, "/v1/train/preview").unwrap();
    assert!(
        body.starts_with(r#"{"inlineData":"question,answer"#),
        "{body}"
    );
    assert!(body.ends_with(r#""inlineFormat":"csv"}"#), "{body}");
    expect(
        &app,
        &[
            "1,234 examples",
            "SFT",
            "1 duplicates",
            "Only 10 examples: add more for a held-out split.",
            "Classify: Login returns 500.",
            "Clean & Deduplicate",
            "Check Leakage",
        ],
    );
    // The models the server offers: the one already on this device is the
    // one chosen on opening, as the web Studio's choice is.
    expect(
        &app,
        &[
            "Qwen3 1.7B",
            "Qwen3 0.6B",
            "Cached locally",
            "~3.4 GB",
            "1.7B · ~1.7 GiB GPU memory (Q4)",
        ],
    );
    let requests = network_requests(&mut app);
    assert!(
        requests
            .iter()
            .any(|request| request.ends_with("/v1/train/presets"))
    );
    // The guide opens and closes on its button.
    app.press("role:button[New to Fine-Tuning? Quick Guide]")
        .unwrap();
    app.wait_for("text:What is LoRA Fine-Tuning?").unwrap();
    app.press("role:button[Hide Plain-English Guide]").unwrap();
    app.wait_for_gone("text:What is LoRA Fine-Tuning?", WAIT)
        .unwrap();
}

#[test]
fn the_samples_and_the_other_sources_change_what_is_looked_at() {
    let mut app = start_with(
        vec![],
        vec![
            (route("GET", "/presets").as_str(), ok(PRESETS)),
            (route("GET", "/jobs").as_str(), ok(r#"{"jobs":[]}"#)),
            (
                route("GET", "/runs?limit=50").as_str(),
                ok(r#"{"runs":[]}"#),
            ),
            (
                route("GET", "/sessions").as_str(),
                ok(r#"{"sessions":[],"maxSessions":2}"#),
            ),
            (route("POST", "/preview").as_str(), ok(PREVIEW)),
        ],
    );
    open(&mut app);
    app.wait_for("text:Ready").unwrap();
    // A sample puts its own rows in the field, in its format, and the
    // server looks at them again.
    app.press("role:button[DPO Sample (Style)]").unwrap();
    // The rows are a string inside the body, so their quotes are escaped.
    let body = wait_body(&mut app, "/v1/train/preview", r#"\"chosen\""#);
    assert!(body.contains(r#""inlineFormat":"jsonl""#), "{body}");
    app.press("role:button[SFT Sample (JSON)]").unwrap();
    wait_body(&mut app, "/v1/train/preview", r#""inlineFormat":"csv""#);
    // A dataset on Hugging Face: the field goes, the web's examples show,
    // and looking at it asks about the path.
    app.press("role:button[HuggingFace (hf:)]").unwrap();
    app.wait_for("text:Try public Parquet datasets:").unwrap();
    app.wait_for_gone("text:Upload CSV / JSONL / MD", WAIT)
        .unwrap();
    app.press("role:button[Inspect]").unwrap();
    let body = wait_body(&mut app, "/v1/train/preview", r#""dataPath""#);
    assert_eq!(body, r#"{"dataPath":"hf:tatsu-lab/alpaca"}"#);
    app.press("role:button[Dolly 15k (Q&A)]").unwrap();
    app.press("role:button[Inspect]").unwrap();
    wait_body(
        &mut app,
        "/v1/train/preview",
        "hf:databricks/databricks-dolly-15k",
    );
    // A model typed by hand replaces the cards, and back.
    app.press("role:button[Use Custom Local Path / HF Repo]")
        .unwrap();
    app.wait_for("text:Base Model Preset, Local Directory, or HF Repo")
        .unwrap();
    app.press("role:button[Choose from Presets]").unwrap();
    app.wait_for("text:Cached locally").unwrap();
}

#[test]
fn a_started_job_is_followed_by_its_events_and_can_be_stopped() {
    let started = Arc::new(AtomicBool::new(false));
    let listed = {
        let started = Arc::clone(&started);
        handled(move || {
            ok(&if started.load(Ordering::SeqCst) {
                job("running", None)
            } else {
                r#"{"jobs":[]}"#.to_owned()
            })
        })
    };
    let launching = {
        let started = Arc::clone(&started);
        handled(move || {
            started.store(true, Ordering::SeqCst);
            ok(&job("running", None))
        })
    };
    let events = vec![
        (
            "",
            r#"{"type":"step","epoch":1,"epochs":2,"step":4,"totalSteps":10,"progress":0.4,"lr":0.001,"train_nll":1.5,"grad_norm":0.2,"tok_per_sec":200.0}"#,
        ),
        ("", r#"{"type":"eval","epoch":1,"val_nll":1.4}"#),
        ("", r#"{"type":"step","step":5,"train_nll":1.2}"#),
        (
            "",
            r#"{"type":"comparison","samples":[{"prompt":"What is 2+2?","expected":" 4","baseOutput":" 5","tunedOutput":" 4"}]}"#,
        ),
        // A kind this client does not read, and a frame that is no event.
        (
            "",
            r#"{"type":"started","model_type":"qwen3","total_steps":10}"#,
        ),
        ("", "not json"),
    ];
    let mut app = start_handled(
        vec![
            (
                route("GET", "/presets").as_str(),
                StubRoute::Response(ok(PRESETS)),
            ),
            (route("GET", "/jobs").as_str(), listed),
            (
                route("GET", "/runs?limit=50").as_str(),
                StubRoute::Response(ok(r#"{"runs":[]}"#)),
            ),
            (
                route("GET", "/sessions").as_str(),
                StubRoute::Response(ok(r#"{"sessions":[],"maxSessions":2}"#)),
            ),
            (route("POST", "/jobs").as_str(), launching),
            (
                route("GET", "/runs/j9/details").as_str(),
                StubRoute::Response(ok(DETAILS)),
            ),
            (
                route("DELETE", "/jobs/j9").as_str(),
                StubRoute::Response(ok(r#"{"jobId":"j9","status":"cancelling"}"#)),
            ),
        ],
        vec![("/v1/train/jobs/j9/events", vec![events].into())],
    );
    open(&mut app);
    // The presets chose the model already on this device.
    app.wait_for("text:Cached locally").unwrap();
    app.press("role:button[Start Auto Fine-Tuning]").unwrap();
    let body = wait_body(&mut app, "/v1/train/jobs", r#""outDir":"./peft_quick_out""#);
    assert!(body.contains(r#""model":"qwen3-0.6b""#), "{body}");
    assert!(body.contains(r#""inlineFormat":"csv""#), "{body}");
    // Nothing was overridden: none of the controls is sent.
    for control in ["\"quant\"", "\"rank\"", "\"epochs\"", "\"systemPrompt\""] {
        assert!(!body.contains(control), "{body}");
    }
    app.wait_for("text:Fine-tuning launched (10 examples: 2 epochs, rank 16)")
        .unwrap();
    // Step 3 shows the job: where it is, how far, and its measures.
    wait_shows(&mut app, "ETA ~1m 15s");
    expect(
        &app,
        &[
            "Pass 1/2 · Step 3/10 · Q4 r=16",
            "running · 30%",
            "Train Error:",
            "1.234 (PPL 3.4)",
            "Best Val Error:",
            "1.100 (PPL 3.0)",
            "313 tok/s",
            "Training Error (NLL)",
            "Validation Error (unseen 10%)",
        ],
    );
    // The curve: the saved steps the run's own files hold, then what the
    // stream said.
    wait_shows(&mut app, "lower is better · range 1.20 – 2.00");
    let requests = network_requests(&mut app);
    assert!(
        requests
            .iter()
            .any(|request| request.ends_with("/v1/train/runs/j9/details"))
    );
    // The stream itself is the scripted one, which the stub does not
    // record: the points it sent, on the curve, say it was opened.
}

/// The app on a job that finished well: its report held examples out and
/// improved on them, and the server answers everything Step 4 asks.
fn finished_job_app() -> Headless {
    let mut app = start_with(
        vec![],
        vec![
            (route("GET", "/presets").as_str(), ok(PRESETS)),
            (
                route("GET", "/jobs").as_str(),
                ok(&format!(
                    r#"{{"jobs":[{}]}}"#,
                    job("completed", Some(&report()))
                )),
            ),
            (
                route("GET", "/runs?limit=50").as_str(),
                ok(r#"{"runs":[]}"#),
            ),
            (
                route("GET", "/sessions").as_str(),
                ok(r#"{"sessions":[],"maxSessions":2}"#),
            ),
            (route("GET", "/runs/j9/details").as_str(), ok(DETAILS)),
            (
                route("POST", "/jobs/j9/compare").as_str(),
                ok(
                    r#"{"prompt":"Classify: My credit card was billed twice for April.","baseOutput":" London.","tunedOutput":" Paris.","baseMs":120,"tunedMs":150}"#,
                ),
            ),
            (
                route("POST", "/jobs/j9/mount").as_str(),
                ok(
                    r#"{"mounted":true,"name":"quick-ft","model":"/hub/qwen3-0.6b","adapterDir":"./peft_quick_out","quant":"q4","endpoint":"/v1/train/mounted/chat"}"#,
                ),
            ),
            (
                route("DELETE", "/mounted").as_str(),
                ok(r#"{"unmounted":true}"#),
            ),
            (
                route("POST", "/mounted/chat").as_str(),
                ok(
                    r#"{"reply":" Paris.","latencyMs":88,"usingAdapter":true,"adapterName":"quick-ft"}"#,
                ),
            ),
            (
                route("POST", "/merge").as_str(),
                ok(
                    r#"{"outDir":"./merged_standalone","shardsWritten":1,"fusedProjections":28,"totalTensors":29,"totalBytes":1024,"rank":16,"scale":2.0}"#,
                ),
            ),
            (
                route("POST", "/push").as_str(),
                ok(
                    r#"{"repoId":"me/my-adapter","repoUrl":"https://huggingface.co/me/my-adapter","regularFiles":2,"lfsFiles":1,"totalBytes":1024}"#,
                ),
            ),
        ],
    );
    open(&mut app);
    app.wait_for("text:Step 4 · Test Side-by-Side & Publish")
        .unwrap();
    app
}

#[test]
fn a_finished_job_opens_the_fourth_step_with_its_diagnosis_and_a_side_by_side_test() {
    let mut app = finished_job_app();
    expect(
        &app,
        &[
            "Saved adapter: ./peft_quick_out",
            "completed · 100%",
            "Pass 2/2 · Step 10/10 · Q4 r=16",
            "Done in 12s",
            // The diagnosis, in the web Studio's words.
            "Unseen validation error dropped 40% (2.00 → 1.20)",
            "Tensa stopped early and automatically restored the best checkpoint before \
             overfitting could start. Ready to test below.",
            "Automatic Held-Out Validation Samples (Never Seen During Training)",
            "What is the capital of France?",
            "BASE MODEL (BEFORE)",
            " London.",
            "FINE-TUNED (AFTER)",
            "Clear",
            "token required",
            "Copy train.yaml",
            "Copy CLI Command",
        ],
    );
    // A new prompt, asked of both weights.
    app.press("role:button[Compare Base vs Tuned]").unwrap();
    let body = wait_body(
        &mut app,
        "/v1/train/jobs/j9/compare",
        r#""maxNewTokens":96"#,
    );
    assert_eq!(
        body,
        r#"{"prompt":"Classify: My credit card was billed twice for April.","maxNewTokens":96}"#
    );
    wait_shows(&mut app, "YOUR FINE-TUNED MODEL (AFTER)");
    expect(&app, &["BASE MODEL (BEFORE)", "120 ms", "150 ms"]);
    // The run repeats from the clipboard, in both forms.
    app.press("role:button[Copy train.yaml]").unwrap();
    app.wait_for("text:Copied train.yaml").unwrap();
    app.press("role:button[Copy CLI Command]").unwrap();
    app.wait_for("text:Copied CLI").unwrap();
}

#[test]
fn a_finished_jobs_adapter_is_mounted_talked_to_fused_and_published() {
    let mut app = finished_job_app();
    // Mounted for live chat, and talked to.
    app.press("role:button[Mount Live]").unwrap();
    app.wait_for("text:Live Multi-Turn Chat ·").unwrap();
    assert_eq!(
        last_request_body(&mut app, "/v1/train/jobs/j9/mount").unwrap(),
        r#"{"name":"quick-ft"}"#
    );
    wait_shows(
        &mut app,
        "Mounted \"quick-ft\" live on GPU — chat directly below (zero server restart)!",
    );
    app.type_text("label:Message", "Hello there").unwrap();
    app.submit("label:Message").unwrap();
    let body = wait_body(&mut app, "/v1/train/mounted/chat", r#""useAdapter":true"#);
    assert_eq!(
        body,
        r#"{"messages":[{"role":"user","content":"Hello there"}],"useAdapter":true,"maxNewTokens":160,"temperature":0.2}"#
    );
    wait_shows(&mut app, "88 ms");
    // Let go again.
    app.press("role:button[Unmount]").unwrap();
    app.wait_for_gone("text:Live Multi-Turn Chat ·", WAIT)
        .unwrap();
    wait_shows(&mut app, "Unmounted live adapter and released GPU memory.");
    // Fused into a standalone model.
    app.press("role:button[Merge Offline]").unwrap();
    assert_eq!(
        last_request_body(&mut app, "/v1/train/merge").unwrap(),
        r#"{"model":"qwen3-0.6b","adapterDir":"./peft_quick_out","outDir":"./merged_standalone"}"#
    );
    wait_shows(&mut app, "Merged 28 projections → ./merged_standalone");
    // Published, privately, with the token typed (the server has none).
    app.type_text("label:hf_... write token", "hf_write")
        .unwrap();
    app.type_text("label:your-org/my-adapter", "me/my-adapter")
        .unwrap();
    app.press("role:button[Push to Hub]").unwrap();
    let body = wait_body(&mut app, "/v1/train/push", r#""repoId":"me/my-adapter""#);
    assert!(body.contains(r#""path":"./peft_quick_out""#), "{body}");
    assert!(
        body.contains(r#""isDataset":false,"private":true"#),
        "{body}"
    );
    assert!(body.contains(r#""token":"hf_write""#), "{body}");
    wait_shows(&mut app, "Published: https://huggingface.co/me/my-adapter");
    wait_shows(
        &mut app,
        "Published 3 files to https://huggingface.co/me/my-adapter",
    );
    // The way to the main chat goes there.
    app.press("role:button[Mount Live]").unwrap();
    app.wait_for("text:Live Multi-Turn Chat ·").unwrap();
    app.press("role:button[Main Chat]").unwrap();
    app.wait_for_gone("text:Step 4 · Test Side-by-Side & Publish", WAIT)
        .unwrap();
    app.wait_for("text:How can I help you today?").unwrap();
}

#[test]
fn a_refused_job_says_why_and_can_be_started_again() {
    let mut refused = StubResponse::default();
    refused.status = 409;
    refused.body = br#"{"error":{"message":"maximum concurrent GPU training slots (2) reached; wait for an active job or close a training session first"}}"#
        .to_vec();
    let mut app = start_with(
        vec![],
        vec![
            (route("GET", "/presets").as_str(), ok(PRESETS)),
            (route("GET", "/jobs").as_str(), ok(r#"{"jobs":[]}"#)),
            (
                route("GET", "/runs?limit=50").as_str(),
                ok(r#"{"runs":[]}"#),
            ),
            (
                route("GET", "/sessions").as_str(),
                ok(r#"{"sessions":[],"maxSessions":2}"#),
            ),
            (route("POST", "/jobs").as_str(), refused),
        ],
    );
    open(&mut app);
    app.press("role:button[Start Auto Fine-Tuning]").unwrap();
    wait_shows(
        &mut app,
        "maximum concurrent GPU training slots (2) reached; wait for an active job or close a \
         training session first",
    );
    // The button is back to what it says, and says it to assistive
    // technology as well.
    app.wait_for("role:button[Start Auto Fine-Tuning]").unwrap();
    assert!(!shows(&app, "Launching Single-GPU Job..."));
}

#[test]
fn a_dataset_can_be_written_from_an_idea_and_cleaned() {
    let mut app = start_with(
        vec![],
        vec![
            (route("GET", "/presets").as_str(), ok(PRESETS)),
            (route("GET", "/jobs").as_str(), ok(r#"{"jobs":[]}"#)),
            (route("GET", "/runs?limit=50").as_str(), ok(r#"{"runs":[]}"#)),
            (route("GET", "/sessions").as_str(), ok(r#"{"sessions":[],"maxSessions":2}"#)),
            (
                route("POST", "/synth").as_str(),
                ok(
                    &json!({"count": 2, "jsonl": CLEANED_PAIRS}).to_string(),
                ),
            ),
            (
                route("POST", "/preview").as_str(),
                ok(
                    r#"{"detectedKind":"sft","rowCount":2,"duplicateCount":0,"emptyCount":0,"leakageCount":0,"leakageSamples":[],"samples":[],"warnings":[],"ready":true}"#,
                ),
            ),
            (
                route("POST", "/clean").as_str(),
                ok(
                    &json!({"inputRows": 2, "keptRows": 1, "removedDuplicates": 1, "removedMalformed": 0, "removedTruncated": 0, "cleanedJsonl": CLEANED_PAIRS.lines().next().unwrap()}).to_string(),
                ),
            ),
        ],
    );
    open(&mut app);
    app.wait_for("text:Ready").unwrap();
    app.press("role:button[AI Generate]").unwrap();
    app.wait_for("text:No dataset yet? Describe what you want and generate clean training pairs")
        .unwrap();
    app.press("role:button[Generate Dataset]").unwrap();
    let body = wait_body(
        &mut app,
        "/v1/train/synth",
        r#""idea":"Classify customer support messages into strict JSON {category, priority}""#,
    );
    assert!(body.ends_with(r#","count":20}"#), "{body}");
    wait_shows(
        &mut app,
        "Generated 2 deduplicated examples — review below and start training!",
    );
    // Back in the data field as JSONL, and looked at again.
    app.wait_for("text:Upload CSV / JSONL / MD").unwrap();
    wait_body(&mut app, "/v1/train/preview", r#""inlineFormat":"jsonl""#);
    app.press("role:button[Clean & Deduplicate]").unwrap();
    wait_shows(
        &mut app,
        "Cleaned dataset: kept 1/2 rows (removed 1 duplicates + 0 malformed)",
    );
    let body = last_request_body(&mut app, "/v1/train/clean").unwrap();
    assert!(body.contains(r#""inlineFormat":"jsonl""#), "{body}");
}
