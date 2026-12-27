//! The parity flows of the Speech page's `F5-TTS` workbench against the web
//! Studio's `F5TtsWorkbench`: the switch's third segment and the banner
//! without a model, the fifteen fields of a synthesis in a saved voice and
//! the one-shot reference's in its place, the stream's live line and its
//! summary, the saved WAV's summary from the headers, the form that saves a
//! profile and what it refuses, a profile deleted, the history's clip loaded
//! and deleted, Stop, and the sample prompts with the knobs.
//!
//! The synthesis streams are read through a source the test holds: each
//! request's body is kept, and the answer's pieces are sent when the test
//! wants them.

#![allow(clippy::unwrap_used)]
#![allow(clippy::expect_used)]

mod common;

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

use common::{WAIT, shows_containing, shows_containing_screen};
use nsh_core::{Point, Points, element::EngineContext};
use nsh_engine::{EngineConfig, Root, Size};
use nsh_testing::{DragOptions, Headless, StubNetwork, StubResponse};
use tensa_studio_native::{
    api::{
        Streams,
        speech::{BytePiece, ByteRx, ByteSource, ByteStreams},
        sse::{EventRx, EventSource, StreamRequest},
    },
    store::f5tts::SAMPLE_PROMPTS,
};

/// A reply that says `body`.
fn ok(body: &str) -> StubResponse {
    let mut response = StubResponse::default();
    response.status = 200;
    response.body = body.as_bytes().to_vec();
    response
}

/// A reply that says `body` was created.
fn created(body: &str) -> StubResponse {
    let mut response = ok(body);
    response.status = 201;
    response
}

/// The `F5-TTS` model as the server lists it.
const F5_MODEL: &str = r#"{"descriptor":{"id":"f5-tts","family":"f5-tts","capabilities":["tts"],"estimatedBytes":943718400},"state":"unloaded","allocatedBytes":0,"activeLeases":0,"pinned":false,"keepAliveS":300,"loadCount":0}"#;

/// The server's models: the chat model alone, or with `F5-TTS` listed.
fn models(with_f5: bool) -> StubResponse {
    let listed = if with_f5 {
        format!("{},{}", common::MODEL, F5_MODEL)
    } else {
        common::MODEL.to_owned()
    };
    let mut response = StubResponse::default();
    response.status = 200;
    response.body = format!(r#"{{"models":[{listed}]}}"#).into_bytes();
    response
}

/// Two saved profiles — a six-step, guidance-free adapter and a zero-shot
/// one — as the server keeps them, beside the other engines' voices.
const VOICES: &str = r#"{"presets":[{"id":"narrator","label":"Narrator","category":"story","instruct":"calm narrator","sampleText":"Once."}],"voices":[],"indexttsVoices":[{"id":"v1","durationSecs":2.0}],"f5ttsVoices":[{"name":"speaker_main","description":"Bilingual LoRA r16","refText":"今天我们在本地 GPU 上运行 F5-TTS，配合 BF16 NAX 算子融合。","hasLora":true,"loraRank":16,"loraAlpha":32.0,"refDurationSecs":7.4,"loraSizeBytes":45298483,"createdAtUnix":1797897040,"defaultSteps":6,"defaultCfg":0.0},{"name":"narrator_zero","description":null,"refText":"Running F5-TTS locally on Apple Silicon.","hasLora":false,"loraRank":16,"loraAlpha":32.0,"refDurationSecs":5.1,"loraSizeBytes":0,"createdAtUnix":1797897000}]}"#;

/// The same once the form saved `new_voice`.
const VOICES_SAVED: &str = r#"{"presets":[],"voices":[],"indexttsVoices":[],"f5ttsVoices":[{"name":"speaker_main","refText":"今天我们。","hasLora":true,"loraRank":16,"loraAlpha":32.0,"refDurationSecs":7.4,"loraSizeBytes":45298483,"createdAtUnix":1797897040,"defaultSteps":6,"defaultCfg":0.0},{"name":"narrator_zero","refText":"Running.","hasLora":false,"loraRank":16,"loraAlpha":32.0,"refDurationSecs":5.1,"loraSizeBytes":0,"createdAtUnix":1797897000},{"name":"new_voice","refText":"What the reference says.","hasLora":false,"loraRank":16,"loraAlpha":32.0,"refDurationSecs":1.0,"loraSizeBytes":0,"createdAtUnix":1797897100}]}"#;

/// Two clips `F5-TTS` made and one `IndexTTS` did, as the history tells of them.
const HISTORY: &str = r#"{"items":[{"id":"f5-0001","capability":"tts","modelId":"f5-tts","mimeType":"audio/wav","extension":"wav","sizeBytes":240000,"title":"今天我们在本地 GPU 上运行 F5-TTS，配合 BF16 NAX 算子融合。","metadata":{"engine":"f5tts","voice":"speaker_main","rtf":0.1845},"createdAtUnixS":1797897040,"url":"/v1/artifacts/f5-0001"},{"id":"itts-0001","capability":"tts","modelId":"indextts-2.5","mimeType":"audio/wav","extension":"wav","sizeBytes":1000,"title":"An IndexTTS clip that is not F5-TTS's.","metadata":{"engine":"indextts"},"createdAtUnixS":1797897041,"url":"/v1/artifacts/itts-0001"},{"id":"f5-0002","capability":"tts","modelId":"f5-tts","mimeType":"audio/wav","extension":"wav","sizeBytes":180000,"title":"Running F5-TTS locally on Apple Silicon.","metadata":{"engine":"f5tts","rtf":0.2},"createdAtUnixS":1797891000,"url":"/v1/artifacts/f5-0002"}]}"#;

/// A WAV of one second of silence, as a picked reference clip.
fn wav_fixture(name: &str) -> PathBuf {
    let file = std::env::temp_dir().join(name);
    let recording = tensa_studio_native::audio::recorder::Recording {
        samples: vec![0.0; 16_000],
        sample_rate: 16_000,
        channels: 1,
    };
    std::io::Write::write_all(&mut std::fs::File::create(&file).unwrap(), &recording.wav())
        .unwrap();
    file
}

/// A saved WAV's answer: a second of silence at 24 kHz, with what the
/// server's headers say of it.
fn wav_answer() -> StubResponse {
    let recording = tensa_studio_native::audio::recorder::Recording {
        samples: vec![0.0; 24_000],
        sample_rate: 24_000,
        channels: 1,
    };
    let mut response = StubResponse::default();
    response.status = 200;
    response.body = recording.wav();
    response.headers = vec![
        ("x-tensa-duration-ms".to_owned(), "1000".to_owned()),
        ("x-tensa-elapsed-ms".to_owned(), "368".to_owned()),
        ("x-tensa-rtf".to_owned(), "0.184".to_owned()),
        ("x-tensa-chunks".to_owned(), "2".to_owned()),
        ("x-tensa-artifact-id".to_owned(), "f5-0003".to_owned()),
    ];
    response
}

/// The head of a stream's answer: 24 kHz PCM.
fn stream_head() -> BytePiece {
    BytePiece::Head {
        status: 200,
        headers: vec![("x-audio-sample-rate".to_owned(), "24000".to_owned())],
    }
}

/// Where a held stream's pieces go.
type PieceSender = tokio::sync::mpsc::Sender<Result<BytePiece, String>>;

/// A source of synthesis streams the test holds: every request is kept, and
/// the answer's sender is kept open for the test to feed.
#[derive(Clone, Default)]
struct Held {
    requests: Arc<Mutex<Vec<StreamRequest>>>,
    held: Arc<Mutex<Vec<PieceSender>>>,
}

impl Held {
    /// The body of the `n`th request made (from 0).
    fn body(&self, n: usize) -> String {
        self.requests.lock().unwrap()[n]
            .body
            .clone()
            .unwrap_or_default()
    }

    /// Sends `piece` to the `n`th stream.
    fn send(&self, n: usize, piece: BytePiece) {
        self.held.lock().unwrap()[n].try_send(Ok(piece)).unwrap();
    }

    /// Ends every stream.
    fn end(&self) {
        self.held.lock().unwrap().clear();
    }

    /// How many streams are still held open.
    fn open(&self) -> usize {
        self.held.lock().unwrap().len()
    }
}

impl ByteSource for Held {
    fn open(&self, request: StreamRequest) -> ByteRx {
        self.requests.lock().unwrap().push(request);
        let (tx, rx) = tokio::sync::mpsc::channel(64);
        self.held.lock().unwrap().push(tx);
        rx
    }
}

/// No event streams: each ends at once (the runtime's events are not what
/// these flows are about).
struct NoEvents;

impl EventSource for NoEvents {
    fn open(&self, _request: StreamRequest) -> EventRx {
        let (_tx, rx) = tokio::sync::mpsc::channel(16);
        rx
    }
}

/// Starts the app with the `F5-TTS` model listed as `with_f5` says, the
/// voices `voices` and the history above, and `routes` answered on top;
/// `held` serves its synthesis streams.
fn start(
    with_f5: bool,
    voices: &'static str,
    routes: Vec<(&str, StubResponse)>,
    held: Held,
) -> (Headless, Arc<StubNetwork>) {
    let mut status = StubResponse::default();
    status.status = 200;
    status.body = common::STATUS.as_bytes().to_vec();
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
            models(with_f5),
        ),
        (
            "GET http://127.0.0.1:8420/v1/audio/voices".to_owned(),
            ok(voices),
        ),
        (
            "GET http://127.0.0.1:8420/v1/history?capability=tts&limit=30".to_owned(),
            ok(HISTORY),
        ),
    ]);
    let network = Arc::new(StubNetwork::new(routes));
    let mut app = Headless::start(EngineConfig {
        viewport: Size::new(Points(1200.0), Points(800.0)),
        network: Some(Arc::clone(&network) as Arc<StubNetwork>),
        context: EngineContext::default()
            .with(Streams(Arc::new(NoEvents)))
            .with(ByteStreams(Arc::new(held))),
        ..EngineConfig::new(Root::of::<tensa_studio_native::App>())
    })
    .unwrap();
    app.wait_for("text:How can I help you today?").unwrap();
    (app, network)
}

/// Waits until a text on screen contains `needle`.
fn wait_showing(app: &mut Headless, what: &str, needle: &str) {
    app.wait_until(what, WAIT, |screen| shows_containing_screen(screen, needle))
        .unwrap();
}

/// Waits until no text on screen contains `needle`.
fn wait_gone(app: &mut Headless, what: &str, needle: &str) {
    app.wait_until(what, WAIT, |screen| {
        !shows_containing_screen(screen, needle)
    })
    .unwrap();
}

/// Opens the Speech page on `F5-TTS`.
fn open_f5(app: &mut Headless) {
    app.press("role:button[Speech]").unwrap();
    app.wait_for("text:Speech Studio").unwrap();
    app.press("role:button[F5-TTS]").unwrap();
    app.wait_for("text:Voice Profiles & LoRA Adapters").unwrap();
}

/// Replaces the text with `words`.
fn type_text(app: &mut Headless, words: &str) {
    app.clear(TEXT).unwrap();
    app.type_text(TEXT, words).unwrap();
}

/// `METHOD URL` for every request the app made, in order.
fn requests(app: &mut Headless, network: &Arc<StubNetwork>) -> Vec<String> {
    app.wait(std::time::Duration::from_millis(50)).unwrap();
    network
        .requests()
        .iter()
        .map(|request| format!("{} {}", request.method, request.url))
        .collect()
}

/// The body of the last request made with `method` to `path`.
fn last_body(
    app: &mut Headless,
    network: &Arc<StubNetwork>,
    method: &str,
    path: &str,
) -> Option<String> {
    app.wait(std::time::Duration::from_millis(50)).unwrap();
    network
        .requests()
        .iter()
        .rev()
        .find(|request| request.method == method && request.url.contains(path))
        .and_then(|request| match &request.body {
            nsh_core::platform::HttpBody::Bytes(bytes) => {
                Some(String::from_utf8_lossy(bytes).into_owned())
            }
            _ => None,
        })
}

/// Waits until the app made a request with `method` to `path`, and gives its body.
fn body_of(app: &mut Headless, network: &Arc<StubNetwork>, method: &str, path: &str) -> String {
    wait_for_request(app, network, &format!("{method} {path}"), method, path);
    last_body(app, network, method, path).unwrap_or_default()
}

/// Waits until the app made a request with `method` to `path`.
fn wait_for_request(
    app: &mut Headless,
    network: &Arc<StubNetwork>,
    what: &str,
    method: &str,
    path: &str,
) {
    let deadline = std::time::Instant::now() + WAIT;
    loop {
        let all = requests(app, network);
        if all
            .iter()
            .any(|request| request.starts_with(&format!("{method} ")) && request.contains(path))
        {
            return;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "{what} never went out: {all:?}"
        );
    }
}

/// The request the synthesis makes of a saved profile or a one-shot
/// reference, with what the page's switches say.
fn synthesis_request(
    input: &str,
    voice: Option<&str>,
    reference: Option<(&str, &str)>,
) -> serde_json::Value {
    let mut body = serde_json::json!({
        "model": "f5-tts",
        "input": input,
        "autoChunk": true,
        "inferenceTimesteps": 6,
        "useEpss": true,
        "cfgValue": 0.0,
        "cfgSkipTail": 0,
        "teaCacheThresh": 0.0,
        "speed": 1.0,
        "sway": -1.0,
        "seed": 42,
    });
    match (voice, reference) {
        (Some(name), _) => body["voice"] = name.into(),
        (None, Some((clip, transcript))) => {
            body["refAudioBase64"] = clip.into();
            body["refText"] = transcript.into();
        }
        (None, None) => unreachable!("a voice or a reference speaks"),
    }
    body
}

#[test]
fn the_switch_shows_the_fifth_engine_with_its_model_and_the_first_profile_is_chosen_with_its_defaults()
 {
    let (mut app, _network) = start(true, VOICES, vec![], Held::default());
    open_f5(&mut app);
    // The model's id beside the engine's name, as the web's switch shows it.
    app.wait_for("text:(f5-tts)").unwrap();
    app.wait_for("text:2 saved").unwrap();
    // The first listed profile speaks, with the steps and guidance it says.
    wait_showing(
        &mut app,
        "the active profile",
        "Active: speaker_main (LoRA r16)",
    );
    app.wait_for("text:Steps (6)").unwrap();
    app.wait_for("text:CFG (0.0)").unwrap();
    app.wait_for("text:Tail CFG-Skip (0)").unwrap();
    app.wait_for("text:6-step").unwrap();
    app.wait_for("text:Zero-Shot").unwrap();
    app.wait_for("text:7.4s ref · 43.2 MiB").unwrap();
    // The history lists F5-TTS's clips alone: its engine's, or a model with
    // `f5` in its id.
    app.wait_for("text:F5-TTS History (2)").unwrap();
    wait_showing(
        &mut app,
        "the first clip's line",
        "speaker_main · RTF 0.18x · ",
    );
    wait_showing(
        &mut app,
        "the second clip's line",
        "zero-shot · RTF 0.20x · ",
    );
    assert!(
        !shows_containing(&app, "An IndexTTS clip"),
        "the other engine's clip is not listed"
    );
    // With the model listed, no banner.
    assert!(
        !shows_containing(&app, "not detected on this daemon"),
        "the banner is for a daemon without the model"
    );
    // The web's idle line under the switches.
    app.wait_for("text:BF16 NAX SDPA + GroupedConv1d (~680 MB VRAM) · Streaming Auto-Chunk")
        .unwrap();
}

#[test]
fn without_a_model_the_banner_shows_and_generate_stays_inert() {
    let held = Held::default();
    let (mut app, _network) = start(false, VOICES, vec![], held.clone());
    open_f5(&mut app);
    wait_showing(
        &mut app,
        "the banner",
        "F5-TTS model is not detected on this daemon. Cache SWivid/F5-TTS",
    );
    // The web's `disabled={busy || !modelId}`: a press is refused.
    let refused = app.press("role:button[Generate Speech]");
    assert!(refused.is_err(), "the button is disabled: {refused:?}");
    assert_eq!(held.open(), 0, "nothing was streamed");
    assert!(
        !shows_containing(&app, "Please enter text"),
        "a disabled button says nothing"
    );
}

#[test]
fn a_synthesis_in_a_saved_profile_sends_fifteen_fields_and_the_stream_plays_live() {
    let held = Held::default();
    let (mut app, network) = start(true, VOICES, vec![], held.clone());
    open_f5(&mut app);
    type_text(&mut app, "Hello there");
    app.press("role:button[Generate Speech]").unwrap();
    app.wait_until("the stream opened", WAIT, |_| held.open() == 1)
        .unwrap();
    let body: serde_json::Value = serde_json::from_str(&held.body(0)).unwrap();
    let mut expected = synthesis_request("Hello there", Some("speaker_main"), None);
    expected["responseFormat"] = "pcm".into();
    expected["stream"] = true.into();
    assert_eq!(body, expected);
    app.wait_for("text:Synthesizing…").unwrap();
    held.send(0, stream_head());
    // A second of PCM.
    held.send(0, BytePiece::Body(vec![0u8; 48_000]));
    wait_showing(&mut app, "the live line", "Playing live · TTFA");
    wait_showing(&mut app, "the steps in the live line", "· 6 steps");
    held.end();
    wait_showing(
        &mut app,
        "the stream's summary",
        "24 kHz · BF16 NAX Stream · 6 steps EPSS · TTFA",
    );
    wait_showing(&mut app, "the audio's length", "1.00s audio");
    wait_showing(&mut app, "the realtime factor", "RTF ");
    // The page is free again, the clip is the player's, and the history was
    // read again.
    app.wait_for_gone("text:Synthesizing…", WAIT).unwrap();
    app.wait_for("role:button[Play]").unwrap();
    let refreshes = requests(&mut app, &network)
        .iter()
        .filter(|request| request.contains("/v1/history?capability=tts"))
        .count();
    assert!(refreshes >= 2, "the history was refreshed: {refreshes}");
}

#[test]
fn the_one_shot_reference_speaks_in_place_of_a_profile_and_a_wav_is_kept() {
    let held = Held::default();
    let (mut app, network) = start(
        true,
        VOICES,
        vec![("POST http://127.0.0.1:8420/v1/audio/speech", wav_answer())],
        held.clone(),
    );
    open_f5(&mut app);
    // The one-shot card: no profile speaks, and the box to take a reference.
    app.press("role:button[One-Shot Zero-Shot]").unwrap();
    app.wait_for("role:button[Upload One-Shot Reference WAV]")
        .unwrap();
    wait_gone(&mut app, "no active profile", "Active: speaker_main");
    type_text(&mut app, "Hello there");
    app.press("role:button[Generate Speech]").unwrap();
    wait_showing(
        &mut app,
        "the refusal",
        "Select a saved F5-TTS voice/LoRA profile, or upload a one-shot reference WAV + \
         transcript.",
    );
    assert_eq!(held.open(), 0, "nothing went out without a voice");
    // A reference, and what it says.
    let file = wav_fixture("tensa-parity-f5-ref.wav");
    app.on_open_dialog(vec![file]).unwrap();
    app.press("role:button[Upload One-Shot Reference WAV]")
        .unwrap();
    wait_showing(
        &mut app,
        "the reference taken",
        "tensa-parity-f5-ref.wav (1.0s",
    );
    wait_gone(
        &mut app,
        "the refusal gone",
        "Select a saved F5-TTS voice/LoRA profile",
    );
    app.type_text(
        "label:Exact transcript of the uploaded reference WAV...",
        " What the reference says. ",
    )
    .unwrap();
    // A WAV, not a stream.
    app.press("role:checkbox[Stream Playback (low TTFA)]")
        .unwrap();
    app.press("role:button[Generate Speech]").unwrap();
    let body: serde_json::Value =
        serde_json::from_str(&body_of(&mut app, &network, "POST", "/v1/audio/speech")).unwrap();
    let reference = body["refAudioBase64"].as_str().unwrap().to_owned();
    let decoded = tensa_studio_native::api::speech::unbase64(&reference).unwrap();
    assert!(decoded.starts_with(b"RIFF"), "the WAV, decoded, as base64");
    let mut expected = synthesis_request(
        "Hello there",
        None,
        Some((reference.as_str(), "What the reference says.")),
    );
    expected["responseFormat"] = "wav".into();
    expected["stream"] = false.into();
    assert_eq!(body, expected);
    assert_eq!(held.open(), 0, "no stream for a WAV");
    // The summary from the answer's headers, as the web's writes it.
    wait_showing(
        &mut app,
        "the WAV's summary",
        "24 kHz · BF16 NAX · 6 steps EPSS · 2 chunks · 1.00s audio · 0.37s gen · RTF 0.184x",
    );
    app.wait_for("role:button[Play]").unwrap();
    app.wait_for("role:button[WAV]").unwrap();
}

#[test]
fn a_profile_is_saved_from_the_form_its_refusals_first_and_chosen_once_saved() {
    let (mut app, network) = start(
        true,
        VOICES_SAVED,
        vec![(
            "POST http://127.0.0.1:8420/v1/audio/f5tts/voices",
            created(
                r#"{"name":"new_voice","refText":"What the reference says.","hasLora":false,"loraRank":16,"loraAlpha":32.0,"refDurationSecs":1.0,"loraSizeBytes":0,"createdAtUnix":1797897100}"#,
            ),
        )],
        Held::default(),
    );
    open_f5(&mut app);
    app.press("role:button[Add Voice / Import LoRA]").unwrap();
    wait_showing(
        &mut app,
        "the form",
        "Save F5-TTS Voice Profile (Reference Audio + Optional LoRA .safetensors)",
    );
    // The form's refusals, in the web's words and order.
    app.press("role:button[Save Voice Profile]").unwrap();
    app.wait_for("text:Voice name is required (ASCII letters, digits, _ or -).")
        .unwrap();
    app.type_text("label:e.g. speaker_main", " new_voice ")
        .unwrap();
    app.press("role:button[Save Voice Profile]").unwrap();
    app.wait_for("text:Please upload or record a reference WAV clip (3–12s clean speech).")
        .unwrap();
    let file = wav_fixture("tensa-parity-f5-form.wav");
    app.on_open_dialog(vec![file]).unwrap();
    app.press("role:button[Upload Reference Audio]").unwrap();
    wait_showing(
        &mut app,
        "the reference taken",
        "tensa-parity-f5-form.wav (1.0s",
    );
    app.press("role:button[Save Voice Profile]").unwrap();
    app.wait_for("text:Please enter the verbatim transcript of the reference audio.")
        .unwrap();
    app.type_text(
        "label:Verbatim text spoken in the reference WAV...",
        " What the reference says. ",
    )
    .unwrap();
    // An adapter that is not a `.safetensors` is refused before it is read.
    let not_lora = wav_fixture("tensa-parity-f5-not-lora.wav");
    app.on_open_dialog(vec![not_lora]).unwrap();
    app.press("role:button[Attach LoRA]").unwrap();
    app.wait_for("text:LoRA file must be a .safetensors adapter trained with tensa-f5-tts.")
        .unwrap();
    assert!(
        last_body(&mut app, &network, "POST", "/v1/audio/f5tts/voices").is_none(),
        "nothing was saved yet"
    );
    app.press("role:button[Save Voice Profile]").unwrap();
    let body: serde_json::Value = serde_json::from_str(&body_of(
        &mut app,
        &network,
        "POST",
        "/v1/audio/f5tts/voices",
    ))
    .unwrap();
    assert_eq!(body["name"], "new_voice");
    assert_eq!(body["refText"], "What the reference says.");
    assert!(
        body["refAudioBase64"]
            .as_str()
            .is_some_and(|reference| reference.starts_with("UklG")),
        "the clip as base64: {body}"
    );
    // What the form left blank is left out, and the adapter's rank and alpha
    // go as the form's defaults.
    assert_eq!(body["loraRank"], 16);
    assert_eq!(body["loraAlpha"], 32.0);
    assert!(body.get("description").is_none(), "{body}");
    assert!(body.get("loraBase64").is_none(), "{body}");
    assert_eq!(
        body.as_object().map(serde_json::Map::len),
        Some(5),
        "{body}"
    );
    // Saved: the voices are read again, the profile is chosen and the form
    // closes.
    wait_showing(
        &mut app,
        "the new profile chosen",
        "Active: new_voice (Zero-Shot)",
    );
    wait_gone(
        &mut app,
        "the form closed",
        "Save F5-TTS Voice Profile (Reference",
    );
    app.wait_for("text:3 saved").unwrap();
}

#[test]
fn a_profile_is_deleted_and_the_one_shot_reference_speaks_again() {
    let (mut app, network) = start(
        true,
        VOICES,
        vec![(
            "DELETE http://127.0.0.1:8420/v1/audio/f5tts/voices/speaker_main",
            ok(r#"{"deleted":true,"name":"speaker_main"}"#),
        )],
        Held::default(),
    );
    open_f5(&mut app);
    wait_showing(
        &mut app,
        "the active profile",
        "Active: speaker_main (LoRA r16)",
    );
    app.press("role:button[Delete voice profile] >> nth=0")
        .unwrap();
    wait_for_request(
        &mut app,
        &network,
        "the profile's deletion",
        "DELETE",
        "/v1/audio/f5tts/voices/speaker_main",
    );
    // The profile chosen went: the one-shot reference speaks, its box shows.
    wait_gone(&mut app, "no active profile", "Active: speaker_main");
    app.wait_for("role:button[Upload One-Shot Reference WAV]")
        .unwrap();
}

#[test]
fn a_history_clip_loads_into_the_player_and_can_be_deleted_and_a_preview_opens_and_closes() {
    let (mut app, network) = start(
        true,
        VOICES,
        vec![
            (
                "GET http://127.0.0.1:8420/v1/artifacts/f5-0001",
                wav_answer(),
            ),
            ("DELETE http://127.0.0.1:8420/v1/artifacts/f5-0001", ok("")),
        ],
        Held::default(),
    );
    open_f5(&mut app);
    app.wait_for("text:F5-TTS History (2)").unwrap();
    app.press("role:button[Load into player] >> nth=0").unwrap();
    app.wait_for("role:button[Play]").unwrap();
    wait_for_request(
        &mut app,
        &network,
        "the clip's waveform",
        "GET",
        "/v1/artifacts/f5-0001",
    );
    // A profile's reference plays in the preview row, and the row closes.
    app.press("role:button[Preview reference audio] >> nth=0")
        .unwrap();
    app.wait_for("text:Ref preview:").unwrap();
    app.press("role:button[Close the preview]").unwrap();
    app.wait_for_gone("text:Ref preview:", WAIT).unwrap();
    // The trash: the server's artifact goes, and the list is read again.
    app.press("role:button[Delete clip] >> nth=0").unwrap();
    wait_for_request(
        &mut app,
        &network,
        "the clip's deletion",
        "DELETE",
        "/v1/artifacts/f5-0001",
    );
}

#[test]
fn stop_ends_the_stream_and_keeps_nothing_of_it() {
    let held = Held::default();
    let (mut app, _network) = start(true, VOICES, vec![], held.clone());
    open_f5(&mut app);
    type_text(&mut app, "Hello there");
    app.press("role:button[Generate Speech]").unwrap();
    app.wait_until("the stream opened", WAIT, |_| held.open() == 1)
        .unwrap();
    held.send(0, stream_head());
    held.send(0, BytePiece::Body(vec![0u8; 48_000]));
    wait_showing(&mut app, "the live line", "Playing live · TTFA");
    app.press("role:button[Stop]").unwrap();
    app.wait_for_gone("text:Stop", WAIT).unwrap();
    app.wait_for("role:button[Generate Speech]").unwrap();
    // Nothing of the stopped stream is kept: no clip, no summary.
    app.wait(std::time::Duration::from_millis(300)).unwrap();
    assert!(
        !shows_containing(&app, "24 kHz · BF16 NAX Stream"),
        "no summary was written: stopped"
    );
    assert!(
        !shows_containing(&app, "role:button[Play]"),
        "no clip was kept"
    );
}

#[test]
fn the_sample_prompts_fill_the_text_and_the_knobs_say_their_values() {
    let (mut app, _network) = start(true, VOICES, vec![], Held::default());
    open_f5(&mut app);
    // The text opens on the web's first sample.
    wait_input(&mut app, "the first sample", SAMPLE_PROMPTS[0].1);
    app.press("role:button[技术播客]").unwrap();
    wait_input(&mut app, "the second sample", SAMPLE_PROMPTS[1].1);
    // The steps slider runs 4..=32: dragged to its end.
    app.drag(
        "label:Steps",
        Point::new(Points(600.0), Points(0.0)),
        DragOptions::default(),
    )
    .unwrap();
    app.wait_for("text:Steps (32)").unwrap();
    // The switches turn.
    app.press("role:checkbox[EPSS Schedule]").unwrap();
    app.press("role:checkbox[Auto-Chunk Sentences]").unwrap();
    app.press("role:checkbox[Stream Playback (low TTFA)]")
        .unwrap();
    // A profile of no defaults of its own: the usual values return.
    app.press("role:button[Voice narrator_zero]").unwrap();
    app.wait_for("text:Steps (16)").unwrap();
    app.wait_for("text:CFG (2.0)").unwrap();
    app.wait_for("text:Tail CFG-Skip (4)").unwrap();
    wait_showing(
        &mut app,
        "the zero-shot profile chosen",
        "Active: narrator_zero (Zero-Shot)",
    );
}

/// The text's box, as a selector names it.
const TEXT: &str = "label:Enter Chinese, English, or mixed bilingual text...";

/// Waits until the text's box holds `sample`.
fn wait_input(app: &mut Headless, what: &str, sample: &str) {
    app.wait_until(what, WAIT, |screen| {
        screen.input_text(TEXT).ok() == Some(Some(sample))
    })
    .unwrap();
}
