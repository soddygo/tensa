//! The Video page against the web Studio's: what a job says of itself
//! reaches the stage, a gallery line says what the server noted, Generate
//! stays put and inert while it has nothing to show or a clip renders, and a
//! cancelled clip is no error. A `Wan 2.2` model, once chosen, is asked in
//! its own words, as the web's page asks it. The scaffolding is shared
//! through `tests/common`.

#![allow(clippy::unwrap_used)]

mod common;

use std::{collections::VecDeque, time::Duration};

use common::*;
use nsh_testing::{Headless, StubResponse};

const CREATE: &str = "POST http://127.0.0.1:8420/v1/videos/generations";
const HISTORY: &str = "GET http://127.0.0.1:8420/v1/history?capability=video&limit=40";
/// The prompt box, by what it holds to begin with (the first preset).
const PROMPT: &str = "text:Slow dolly shot through a rain-slicked Tokyo alley at night, warm \
                      paper lanterns and cyan neon reflections rippling on wet asphalt, gentle \
                      steady rainfall and distant city murmur.";

/// A `200` response whose body is `body`.
fn ok(body: &str) -> StubResponse {
    let mut response = StubResponse::default();
    response.status = 200;
    response.body = body.as_bytes().to_vec();
    response
}

/// A job event: `state`, `progress`, the artifact by `artifact`, and whatever
/// else the record carries in `extra` (a stage, an error, its metadata).
fn job_event(state: &str, progress: &str, artifact: Option<&str>, extra: &str) -> Line {
    let artifact = artifact.map_or_else(
        || r#""artifactId":null"#.to_owned(),
        |artifact| format!(r#""artifactId":"{artifact}""#),
    );
    (
        "job",
        leak(format!(
            r#"{{"id":"job-media","capability":"video","modelId":"ltx","state":"{state}","progress":{progress},{artifact}{extra}}}"#
        )),
    )
}

/// A job the server answers a clip with.
fn created() -> StubResponse {
    ok(
        r#"{"id":"job-media","capability":"video","modelId":"ltx","state":"running","progress":0.05,"stage":"queued"}"#,
    )
}

/// A model the runtime lists with the `video` capability: `LTX-2.5`.
const LTX: &str = r#"{"descriptor":{"id":"ltx-2.5","family":"ltx","capabilities":["video"],"estimatedBytes":100},"state":"unloaded","allocatedBytes":0,"activeLeases":0,"pinned":false}"#;
/// The same for `Wan 2.2`'s `I2V-A14B` model.
const WAN_FP8: &str = r#"{"descriptor":{"id":"wan-2.2-fp8","family":"wan","capabilities":["video"],"estimatedBytes":100},"state":"unloaded","allocatedBytes":0,"activeLeases":0,"pinned":false}"#;
/// The same for `Wan 2.2`'s `TI2V-5B` model.
const WAN_5B: &str = r#"{"descriptor":{"id":"wan-2.2-5b","family":"wan","capabilities":["video"],"estimatedBytes":100},"state":"unloaded","allocatedBytes":0,"activeLeases":0,"pinned":false}"#;

/// The prompt box's first preset, as it goes out.
const FIRST_PROMPT: &str = "Slow dolly shot through a rain-slicked Tokyo alley at night, warm \
                            paper lanterns and cyan neon reflections rippling on wet asphalt, \
                            gentle steady rainfall and distant city murmur.";

/// The app on the Video page, answering the clips the server kept with
/// `history` and the job's event stream with `events`.
fn video_app(history: &str, events: Vec<Line>) -> Headless {
    let mut app = start_full(
        vec![],
        vec![(CREATE, created()), (HISTORY, ok(history))],
        vec![("/v1/jobs/job-media/events", VecDeque::from([events]))],
    );
    app.press("role:button[Video]").unwrap();
    app.wait_for("text:Video Studio").unwrap();
    app
}

/// The same while the server lists `models` with the `video` capability,
/// after its chat model.
fn video_app_with(models: &str, history: &str, events: Vec<Line>) -> Headless {
    let listed = leak(format!(r#"{{"models":[{MODEL},{models}]}}"#));
    let snapshot = leak(format!(
        r#"{{"status":{STATUS},"models":[{MODEL},{models}]}}"#
    ));
    let mut app = start_full(
        vec![],
        vec![
            (CREATE, created()),
            (HISTORY, ok(history)),
            ("GET http://127.0.0.1:8420/v1/runtime/models", ok(listed)),
        ],
        vec![
            (
                "/v1/runtime/events",
                VecDeque::from([vec![("snapshot", snapshot)]]),
            ),
            ("/v1/jobs/job-media/events", VecDeque::from([events])),
        ],
    );
    app.press("role:button[Video]").unwrap();
    app.wait_for("role:combobox[Video Model]").unwrap();
    app
}

/// Picks `option` from the choice named `label`.
fn pick(app: &mut Headless, label: &str, option: &str) {
    app.press(&format!("role:combobox[{label}]")).unwrap();
    app.wait_for(&format!("role:option[{option}]")).unwrap();
    app.press(&format!("role:option[{option}]")).unwrap();
}

/// What the last clip asked for.
fn asked(app: &mut Headless) -> serde_json::Value {
    wait_for_request(app, "the video request", |request| {
        request.contains("/v1/videos/generations")
    });
    serde_json::from_str(&last_request_body(app, "/v1/videos/generations").unwrap()).unwrap()
}

#[test]
fn a_jobs_stage_key_lights_its_stage_and_shows_its_time_and_gpu() {
    let mut app = video_app(
        r#"{"items":[]}"#,
        vec![job_event(
            "running",
            "0.4",
            None,
            r#","stage":"running","error":null,"metadata":{"stageKey":"stage_b_dit","message":"Sampling 12 / 30","elapsedSecs":12.3,"gpuAllocatedMib":5120}"#,
        )],
    );
    app.press("role:button[Generate Video]").unwrap();
    // The metadata's stage key, not the stage field, places the job: the
    // three tiles are named as the web's, with no mark on the ones done.
    app.wait_for("text:Stage A · Gemma 4 12B").unwrap();
    app.wait_until("Stage B on", WAIT, |screen| {
        screen.shows("Stage B · 22B DiT")
    })
    .unwrap();
    app.wait_for("text:Stage C · VAE & MP4").unwrap();
    // The server's message, with its elapsed time and GPU memory beside it.
    app.wait_for("text:Sampling 12 / 30").unwrap();
    app.wait_for("text:40% · 12.3s · GPU 5.00 GiB").unwrap();
    // Generate stays where it was, saying it is generating, with Cancel beside.
    app.wait_for("role:button[Generating…]").unwrap();
    app.wait_for("role:button[Cancel the render]").unwrap();
    assert!(app.screen().shows("Cancel"));
    assert_eq!(
        app.screen().count("role:button[Generate Video]").unwrap(),
        0
    );
}

#[test]
fn a_gallery_line_says_the_size_the_frames_and_the_time_of_its_clip() {
    let history = r#"{"items":[
        {"id":"art-sized","capability":"video","modelId":"ltx-2.5","mimeType":"video/mp4","extension":"mp4","sizeBytes":2000000,"title":"Slow dolly shot…","createdAtUnixS":1797330000,"metadata":{"prompt":"Slow dolly shot through the alley","width":768,"height":512,"numFrames":97,"frameRate":24.0,"seed":77,"generationSecs":31.4}},
        {"id":"art-bare","capability":"video","modelId":"ltx-2.5","mimeType":"video/mp4","extension":"mp4","sizeBytes":100,"title":"Bare","createdAtUnixS":1797330001,"metadata":{"numFrames":25,"prompt":"A bare clip"}}
    ]}"#;
    let mut app = video_app(history, vec![]);
    app.wait_until("the gallery", WAIT, |screen| screen.shows("Gallery (2)"))
        .unwrap();
    // As the web's rows lead: the size, the frames, the time it took; MP4
    // while the size is unknown, and no time the server did not note.
    app.wait_for("text:768×512 · 97f · 31.4s").unwrap();
    app.wait_for("text:MP4 · 25f").unwrap();
    assert_eq!(app.screen().count("text:▷ MP4").unwrap(), 0);
}

#[test]
#[allow(
    clippy::disallowed_methods,
    reason = "a test looks for the file the clip was kept in, from its own thread"
)]
fn the_clip_shown_is_fetched_to_a_file_for_the_player() {
    // The server answers no byte ranges, which the platform's player asks
    // for: the clip is had once, and kept as a file to play.
    let history = r#"{"items":[{"id":"art-play","capability":"video","modelId":"ltx-2.5","mimeType":"video/mp4","extension":"mp4","sizeBytes":12,"title":"Play","createdAtUnixS":1797330000,"metadata":{"prompt":"A clip","numFrames":25}}]}"#;
    let bytes = b"\0\0\0\x18ftypmp42";
    let mut clip = StubResponse::default();
    clip.status = 200;
    clip.headers = vec![("content-type".to_owned(), "video/mp4".to_owned())];
    clip.body = bytes.to_vec();
    let mut app = start_full(
        vec![],
        vec![
            (CREATE, created()),
            (HISTORY, ok(history)),
            ("GET http://127.0.0.1:8420/v1/artifacts/art-play", clip),
        ],
        vec![("/v1/jobs/job-media/events", VecDeque::from([vec![]]))],
    );
    app.press("role:button[Video]").unwrap();
    app.wait_for("text:Video Studio").unwrap();
    app.wait_until("the clip kept as a file", WAIT, |_| {
        std::fs::read_dir(std::env::temp_dir()).is_ok_and(|entries| {
            entries.flatten().any(|entry| {
                let path = entry.path();
                path.extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("mp4"))
                    && std::fs::read(&path).is_ok_and(|kept| kept == bytes)
            })
        })
    })
    .unwrap();
}

#[test]
fn a_blank_prompt_keeps_generate_inert() {
    let mut app = video_app(r#"{"items":[]}"#, vec![]);
    app.clear(PROMPT).unwrap();
    app.wait(Duration::from_millis(100)).unwrap();
    // The button is disabled, and so does nothing: the driver refuses to
    // press it, and nothing goes out.
    assert!(
        app.press("role:button[Generate Video]")
            .unwrap_err()
            .contains("is disabled")
    );
    app.wait(Duration::from_millis(600)).unwrap();
    let requests = network_requests(&mut app);
    assert!(
        !requests
            .iter()
            .any(|request| request.contains("/v1/videos/generations")),
        "a request went out: {requests:?}"
    );
}

#[test]
fn a_blank_or_invalid_seed_is_sent_as_zero() {
    let mut app = video_app(
        r#"{"items":[]}"#,
        vec![job_event("running", "0.1", None, r#","stage":"queued""#)],
    );
    app.clear("label:Seed").unwrap();
    app.type_text("label:Seed", "abc").unwrap();
    app.press("role:button[Generate Video]").unwrap();
    wait_for_request(&mut app, "the video request", |request| {
        request.contains("/v1/videos/generations")
    });
    let body: serde_json::Value =
        serde_json::from_str(&last_request_body(&mut app, "/v1/videos/generations").unwrap())
            .unwrap();
    assert_eq!(body["seed"], 0);
}

#[test]
fn a_cancelled_clip_is_no_error() {
    let mut app = video_app(
        r#"{"items":[]}"#,
        vec![
            job_event("running", "0.3", None, r#","stage":"stage_a_gemma""#),
            job_event(
                "cancelled",
                "0.3",
                None,
                r#","stage":"cancelled","error":"cancelled by user""#,
            ),
        ],
    );
    app.press("role:button[Generate Video]").unwrap();
    // The job ended: the progress card goes and Generate is back.
    app.wait_until("the job ended", WAIT, |screen| {
        screen.matches("role:button[Generate Video]").unwrap() && !screen.shows("Stage B · 22B DiT")
    })
    .unwrap();
    // A cancelled clip says nothing of it, even when the record carries why.
    assert!(!app.screen().shows("cancelled by user"));
}

#[test]
fn a_failed_clip_says_why() {
    let mut app = video_app(
        r#"{"items":[]}"#,
        vec![job_event(
            "failed",
            "0.6",
            None,
            r#","stage":"stage_b_dit","error":"out of memory""#,
        )],
    );
    app.press("role:button[Generate Video]").unwrap();
    app.wait_for("text:out of memory").unwrap();
}

#[test]
fn a_wan_model_shows_its_own_studio_and_each_of_its_models_its_own_defaults() {
    let mut app = video_app_with(
        &format!("{LTX},{WAN_FP8},{WAN_5B}"),
        r#"{"items":[]}"#,
        vec![],
    );
    // The page is `LTX-2.5`'s while `LTX-2.5` is the first model listed, and
    // the chooser words each as the web's does.
    app.wait_for("text:ltx-2.5 (unloaded)").unwrap();
    pick(&mut app, "Video Model", "wan-2.2-5b (unloaded)");
    app.wait_for("text:Wan 2.2 Video Studio").unwrap();
    app.wait_for("text:Apache 2.0 TI2V-5B · 48ch 16× 3D VAE")
        .unwrap();
    // Wan's knobs, and none of `LTX-2.5`'s.
    for knob in [
        "Resolution",
        "Frames (4k+1)",
        "Steps",
        "CFG Guidance",
        "Frame Rate",
        "Flow Shift",
    ] {
        app.wait_for(&format!("text:{knob}")).unwrap();
    }
    assert_eq!(
        app.screen().count("role:button[Quality Balanced]").unwrap(),
        0
    );
    assert_eq!(
        app.screen().count("role:combobox[Text Context]").unwrap(),
        0
    );
    // The `5B` is served with the standard steps and guidance at 24 fps.
    app.wait_for("text:768×512 · 65f (2.7s) · 20 steps · T2V")
        .unwrap();
    // The `A14B` with its distilled LoRA's few steps and no guidance at 16.
    pick(&mut app, "Video Model", "wan-2.2-fp8 (unloaded)");
    app.wait_for("text:Apache 2.0 A14B MoE FP8 · Native Ada/Metal I2V & T2V")
        .unwrap();
    app.wait_for("text:768×512 · 65f (4.1s) · 8 steps · T2V")
        .unwrap();
    // Back to `LTX-2.5`: its presets and its line, as they were.
    pick(&mut app, "Video Model", "ltx-2.5 (unloaded)");
    app.wait_for("text:Video Studio").unwrap();
    app.wait_for("text:768×512 · 49f (2.0s) · 2-step S2 · ctx 256")
        .unwrap();
    assert_eq!(app.screen().count("text:CFG Guidance").unwrap(), 0);
}

#[test]
fn the_wan_request_carries_the_web_contract() {
    let mut app = video_app_with(
        &format!("{LTX},{WAN_FP8}"),
        r#"{"items":[]}"#,
        vec![job_event("running", "0.1", None, r#","stage":"queued""#)],
    );
    pick(&mut app, "Video Model", "wan-2.2-fp8 (unloaded)");
    pick(&mut app, "Resolution", "832×480 (16:9 480p)");
    pick(&mut app, "Frames (4k+1)", "49f (~3.1s)");
    pick(&mut app, "Steps", "30 (High Quality)");
    pick(&mut app, "Frame Rate", "24 fps (Cinema)");
    app.clear("label:CFG Guidance").unwrap();
    app.type_text("label:CFG Guidance", "3.5").unwrap();
    app.press("role:button[Generate Video]").unwrap();
    // The model chosen and Wan's keys; none of `LTX-2.5`'s, and no negative
    // prompt while none was written.
    assert_eq!(
        asked(&mut app),
        serde_json::json!({
            "model": "wan-2.2-fp8",
            "prompt": FIRST_PROMPT,
            "width": 832,
            "height": 480,
            "numFrames": 49,
            "frameRate": 24.0,
            "steps": 30,
            "guidanceScale": 3.5,
            "shift": 5.0,
            "seed": 42,
        })
    );
}

#[test]
fn a_negative_prompt_goes_out_once_it_is_written_and_the_floors_hold() {
    let mut app = video_app_with(
        &format!("{LTX},{WAN_5B}"),
        r#"{"items":[]}"#,
        vec![job_event("running", "0.1", None, r#","stage":"queued""#)],
    );
    pick(&mut app, "Video Model", "wan-2.2-5b (unloaded)");
    app.press("role:button[Show the negative prompt]").unwrap();
    app.type_text(
        "label:Leave blank to use Wan 2.2 default negative prompt...",
        " blurry, low quality ",
    )
    .unwrap();
    // What is typed under the web's floors is raised to them.
    app.clear("label:CFG Guidance").unwrap();
    app.type_text("label:CFG Guidance", "0.5").unwrap();
    app.clear("label:Flow Shift").unwrap();
    app.type_text("label:Flow Shift", "0.1").unwrap();
    app.press("role:button[Generate Video]").unwrap();
    let body = asked(&mut app);
    assert_eq!(body["negativePrompt"], "blurry, low quality");
    assert_eq!(body["guidanceScale"], 1.0);
    assert_eq!(body["shift"], 0.5);
    // The `5B`'s own steps and frame rate came with choosing it.
    assert_eq!(body["steps"], 20);
    assert_eq!(body["frameRate"], 24.0);
    assert_eq!(body["model"], "wan-2.2-5b");
}

#[test]
fn a_clip_names_its_model_once_the_server_lists_one() {
    let mut app = video_app_with(&format!("{WAN_5B},{LTX}"), r#"{"items":[]}"#, vec![]);
    // `Wan 2.2` listed first opens as Wan's page.
    app.wait_for("text:Wan 2.2 Video Studio").unwrap();
    pick(&mut app, "Video Model", "ltx-2.5 (unloaded)");
    app.press("role:button[Generate Video]").unwrap();
    let body = asked(&mut app);
    assert_eq!(body["model"], "ltx-2.5");
    assert_eq!(body["quality"], "balanced");
    for wan_key in ["width", "steps", "guidanceScale", "shift"] {
        assert!(
            body.get(wan_key).is_none(),
            "{wan_key} sent by an LTX clip: {body}"
        );
    }
}

#[test]
fn a_wan_render_names_its_stages() {
    let mut app = video_app_with(
        &format!("{LTX},{WAN_FP8},{WAN_5B}"),
        r#"{"items":[]}"#,
        vec![job_event(
            "running",
            "0.4",
            None,
            r#","stage":"running","error":null,"metadata":{"stageKey":"stage_b_dit","message":"Denoising 5 / 20"}"#,
        )],
    );
    app.wait_for("text:Tensa Cinema Stage").unwrap();
    pick(&mut app, "Video Model", "wan-2.2-5b (unloaded)");
    app.wait_for("text:Wan 2.2 Cinema Stage").unwrap();
    app.press("role:button[Generate Video]").unwrap();
    // The server's Wan stage key places the job on Wan's Stage B.
    app.wait_for("text:Stage A · UMT5-XXL FP8").unwrap();
    app.wait_for("text:Stage B · Wan 5B DiT").unwrap();
    assert_eq!(app.screen().count("text:Stage B · 22B DiT").unwrap(), 0);
    // The `A14B` names its own second stage, as the web's strip does.
    pick(&mut app, "Video Model", "wan-2.2-fp8 (unloaded)");
    app.wait_for("text:Stage B · Wan A14B MoE").unwrap();
}

#[test]
fn a_kept_wan_clip_says_what_made_it_and_puts_it_back_into_the_form() {
    let history = r#"{"items":[{"id":"art-wan","capability":"video","modelId":"wan-2.2-fp8","mimeType":"video/mp4","extension":"mp4","sizeBytes":3000000,"title":"A paper lantern…","createdAtUnixS":1797330000,"metadata":{"modelFamily":"wan","variant":"I2vA14b","prompt":"A paper lantern swaying in the rain","width":832,"height":480,"numFrames":49,"frameRate":16.0,"steps":30,"guidanceScale":3.5,"seed":77,"enableAudio":false,"hasFirstFrame":true,"generationSecs":12.5}}]}"#;
    let mut app = video_app_with(
        &format!("{LTX},{WAN_FP8}"),
        history,
        vec![
            job_event("running", "0.1", None, r#","stage":"queued""#),
            job_event(
                "completed",
                "1.0",
                Some("art-new"),
                r#","stage":"completed""#,
            ),
        ],
    );
    app.wait_until("the gallery", WAIT, |screen| screen.shows("Gallery (1)"))
        .unwrap();
    // As the web's row leads, then what the server noted of it; a Wan clip
    // has no sound to speak of, so it says none.
    assert!(app.screen().shows("832×480 · 49f · 12.5s"));
    // As the web's, the line of chips leads with the model that made it.
    for chip in [
        "wan-2.2-fp8",
        "832×480",
        "49f @ 16fps",
        "30 steps",
        "I2V",
        "seed 77",
        "12.5s",
    ] {
        assert!(shows_containing(&app, chip), "{chip} is not shown");
    }
    assert!(!shows_containing(&app, "Silent"));
    assert!(!shows_containing(&app, "48kHz Stereo"));
    // Reuse Seed puts the clip's size, frames, steps and guidance into Wan's
    // form; its frame rate stays the page's, as the web's leaves it.
    pick(&mut app, "Video Model", "wan-2.2-fp8 (unloaded)");
    app.wait_for("text:768×512 · 65f (4.1s) · 8 steps · T2V")
        .unwrap();
    app.press("role:button[Reuse Seed]").unwrap();
    app.wait_for("text:832×480 · 49f (3.1s) · 30 steps · T2V")
        .unwrap();
    // What was put back is what goes out, the guidance with it.
    app.press("role:button[Generate Video]").unwrap();
    assert_eq!(
        asked(&mut app),
        serde_json::json!({
            "model": "wan-2.2-fp8",
            "prompt": "A paper lantern swaying in the rain",
            "width": 832,
            "height": 480,
            "numFrames": 49,
            "frameRate": 16.0,
            "steps": 30,
            "guidanceScale": 3.5,
            "shift": 5.0,
            "seed": 77,
        })
    );
    // The clip just made is listed at once from what was asked of it, under
    // the model the job names (`ltx` in its event) and without the mark of a
    // first frame, until the server's own line arrives.
    app.wait_until("the clip listed", WAIT, |screen| {
        screen.shows("Gallery (2)")
    })
    .unwrap();
    assert!(app.screen().shows("832×480 · 49f"));
    assert!(shows_containing(&app, "ltx · just now"));
    assert!(!shows_containing(&app, "ltx · I2V ·"));
}

#[test]
fn a_choice_reports_the_option_it_holds() {
    // A choice hands the select one of its items' values, which the select
    // maps to the item's title: the chosen item is the combobox's accessible
    // value, not the placeholder a mismatched value would leave.
    let mut app = video_app_with(
        &format!("{LTX},{WAN_FP8},{WAN_5B}"),
        r#"{"items":[]}"#,
        vec![],
    );
    let value_of = |app: &Headless, label: &str| -> Option<String> {
        app.screen()
            .accessibility(Some(&format!("role:combobox[{label}]")))
            .unwrap()
            .and_then(|node| node.value)
    };
    app.wait_for("text:Video Studio").unwrap();
    assert_eq!(
        value_of(&app, "Text Context").as_deref(),
        Some("256 tokens")
    );
    pick(&mut app, "Video Model", "wan-2.2-5b (unloaded)");
    app.wait_for("text:Wan 2.2 Video Studio").unwrap();
    assert_eq!(
        value_of(&app, "Video Model").as_deref(),
        Some("wan-2.2-5b (unloaded)")
    );
    assert_eq!(
        value_of(&app, "Resolution").as_deref(),
        Some("768×512 (3:2 Fast)")
    );
    assert_eq!(
        value_of(&app, "Frames (4k+1)").as_deref(),
        Some("65f (~4.1s)")
    );
    assert_eq!(value_of(&app, "Steps").as_deref(), Some("20 (Standard)"));
    assert_eq!(
        value_of(&app, "Frame Rate").as_deref(),
        Some("24 fps (Cinema)")
    );
}

#[test]
fn a_wan_model_listed_first_brings_its_own_defaults_before_any_pick() {
    // The `5B` listed first, never picked: its standard steps, guidance and
    // rate, not the page's `A14B` LoRA numbers (the web Studio's opening).
    let mut app = video_app_with(
        &format!("{WAN_5B},{WAN_FP8},{LTX}"),
        r#"{"items":[]}"#,
        vec![job_event("running", "0.1", None, r#","stage":"queued""#)],
    );
    app.wait_for("text:Wan 2.2 Video Studio").unwrap();
    app.wait_for("text:768×512 · 65f (2.7s) · 20 steps · T2V")
        .unwrap();
    app.wait_for("text:20 (Standard)").unwrap();
    app.wait_for("text:24 fps (Cinema)").unwrap();
    app.press("role:button[Generate Video]").unwrap();
    let body = asked(&mut app);
    assert_eq!(body["model"], "wan-2.2-5b");
    assert_eq!(body["steps"], 20);
    assert_eq!(body["guidanceScale"], 5.0);
    assert_eq!(body["frameRate"], 24.0);
}

#[test]
fn a_picked_wan_model_brings_its_own_defaults_again() {
    let mut app = video_app_with(
        &format!("{LTX},{WAN_FP8},{WAN_5B}"),
        r#"{"items":[]}"#,
        vec![job_event("running", "0.1", None, r#","stage":"queued""#)],
    );
    pick(&mut app, "Video Model", "wan-2.2-5b (unloaded)");
    app.wait_for("text:768×512 · 65f (2.7s) · 20 steps · T2V")
        .unwrap();
    // What the page was given of its own is brought back to the chosen
    // model's own numbers, as the web Studio's chooser does.
    app.clear("label:CFG Guidance").unwrap();
    app.type_text("label:CFG Guidance", "3.5").unwrap();
    pick(&mut app, "Video Model", "wan-2.2-fp8 (unloaded)");
    app.wait_for("text:768×512 · 65f (4.1s) · 8 steps · T2V")
        .unwrap();
    app.wait_for("text:16 fps (Wan 2.2)").unwrap();
    app.press("role:button[Generate Video]").unwrap();
    let body = asked(&mut app);
    assert_eq!(body["model"], "wan-2.2-fp8");
    assert_eq!(body["steps"], 8);
    assert_eq!(body["guidanceScale"], 1.0);
    assert_eq!(body["frameRate"], 16.0);
}
