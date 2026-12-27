//! The parity flows of the Speech page against the web Studio's `IndexTTS` and
//! `VoxCPM` workbenches: the wire contract of each request, the `done` of the
//! `IndexTTS` stream, Mute Preview, the annotation's `poetry` and guard, the
//! custom tone, the history's filter and delete, the cloning wizard's modes
//! and Clone This Voice, and the `VoxCPM` synthesis's notes and measures.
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
    time::Duration,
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
    store::speech::SAMPLE_TEXTS,
};

/// A reply that says `body`.
fn ok(body: &str) -> StubResponse {
    let mut response = StubResponse::default();
    response.status = 200;
    response.body = body.as_bytes().to_vec();
    response
}

/// The voices the server has: one design preset, one registered `IndexTTS`
/// voice, no clones.
const VOICES: &str = r#"{"presets":[{"id":"narrator","label":"Narrator","category":"story","instruct":"calm narrator","sampleText":"Once."}],"voices":[],"indexttsVoices":[{"id":"warm","durationSecs":2.0}]}"#;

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

/// Starts the app with `routes` answered and `held` serving its synthesis
/// streams; gives the app and the network to read what it asked for.
fn start(routes: Vec<(&str, StubResponse)>, held: Held) -> (Headless, Arc<StubNetwork>) {
    let mut status = StubResponse::default();
    status.status = 200;
    status.body = common::STATUS.as_bytes().to_vec();
    let mut models = StubResponse::default();
    models.status = 200;
    models.body = format!(r#"{{"models":[{}]}}"#, common::MODEL).into_bytes();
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

/// `METHOD URL` for every request the app made, in order.
fn requests(app: &mut Headless, network: &Arc<StubNetwork>) -> Vec<String> {
    app.wait(Duration::from_millis(50)).unwrap();
    network
        .requests()
        .iter()
        .map(|request| format!("{} {}", request.method, request.url))
        .collect()
}

/// The body of the last `POST` to `path` (a GET to the same path may follow).
fn last_body(app: &mut Headless, network: &Arc<StubNetwork>, path: &str) -> Option<String> {
    app.wait(Duration::from_millis(50)).unwrap();
    network
        .requests()
        .iter()
        .rev()
        .find(|request| request.method == "POST" && request.url.contains(path))
        .and_then(|request| match &request.body {
            nsh_core::platform::HttpBody::Bytes(bytes) => {
                Some(String::from_utf8_lossy(bytes).into_owned())
            }
            _ => None,
        })
}

/// Waits until the app made a request `matches`, and returns them all.
fn wait_for(
    app: &mut Headless,
    network: &Arc<StubNetwork>,
    what: &str,
    matches: impl Fn(&str) -> bool,
) -> Vec<String> {
    let deadline = std::time::Instant::now() + WAIT;
    loop {
        let all = requests(app, network);
        if all.iter().any(|request| matches(request)) {
            return all;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "{what} never went out: {all:?}"
        );
    }
}

/// A WAV of one second of silence, as a picked reference clip.
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "a test writes its fixture before the engine, which the async file system needs"
)]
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

/// A second of silence at `sample_rate`, as a saved WAV's answer, with the
/// length the server states for it.
fn wav_response(sample_rate: u32) -> StubResponse {
    let recording = tensa_studio_native::audio::recorder::Recording {
        samples: vec![0.0; sample_rate as usize],
        sample_rate,
        channels: 1,
    };
    let mut response = StubResponse::default();
    response.status = 200;
    response.body = recording.wav();
    response.headers = vec![("x-tensa-duration-ms".to_owned(), "1000".to_owned())];
    response
}

/// Opens the Speech page on `engine` (the `IndexTTS` switch is pressed for it).
fn open_speech(app: &mut Headless, engine: &str) {
    app.press("role:button[Speech]").unwrap();
    app.wait_for("text:Speech Studio").unwrap();
    if engine == "IndexTTS-2.5" {
        app.press("role:button[IndexTTS-2.5]").unwrap();
        app.wait_for("text:01 · Speaker Voice").unwrap();
    } else {
        app.wait_for("text:1. Choose Voice").unwrap();
    }
}

/// Replaces the script with `text`, in the box the engine shown has: the
/// web's workbenches word their placeholders each its own way.
fn type_script(app: &mut Headless, text: &str) {
    let label = if app
        .screen()
        .matches("label:Paste prose, poetry, or dialogue here…")
        .unwrap_or(false)
    {
        "label:Paste prose, poetry, or dialogue here…"
    } else {
        "label:Type text to speak in Chinese, English, or mixed…"
    };
    app.clear(label).unwrap();
    app.type_text(label, text).unwrap();
}

#[test]
fn the_index_tts_stream_request_carries_zh_alpha_two_and_no_voice_with_a_reference() {
    let file = wav_fixture("tensa-parity-ref.wav");
    let held = Held::default();
    let (mut app, network) = start(
        vec![
            ("GET http://127.0.0.1:8420/v1/audio/voices", ok(VOICES)),
            (
                "GET http://127.0.0.1:8420/v1/history?capability=tts&limit=30",
                ok(r#"{"items":[]}"#),
            ),
        ],
        held.clone(),
    );
    open_speech(&mut app, "IndexTTS-2.5");
    // A registered voice is chosen by default; a reference clip replaces it.
    app.on_open_dialog(vec![file]).unwrap();
    app.press("role:button[Zero-shot Ref WAV]").unwrap();
    app.wait_for("text:Using: tensa-parity-ref.wav (1.0s)")
        .unwrap();
    type_script(&mut app, "Hello there");
    // The alpha slider runs to 2.0: dragged to its end.
    app.drag(
        "label:Emotion Alpha",
        Point::new(Points(600.0), Points(0.0)),
        DragOptions::default(),
    )
    .unwrap();
    app.wait_for("text:2.00").unwrap();
    app.press("role:button[Synthesize Speech]").unwrap();
    app.wait_for("text:Connecting to IndexTTS stream…").unwrap();
    app.wait_until("the stream request", WAIT, |_| {
        !held.requests.lock().unwrap().is_empty()
    })
    .unwrap();
    let body = held.body(0);
    assert!(body.contains(r#""language":"zh""#), "{body}");
    assert!(body.contains(r#""emoAlpha":2.0"#), "{body}");
    // The seventeen fields its workbench sends, and no other: no `stream`
    // or `responseFormat` (those are VoxCPM's).
    assert!(body.contains(r#""refAudioBase64":"UklG"#), "{body}");
    assert!(body.contains(r#""saveArtifact":true"#), "{body}");
    assert!(!body.contains("responseFormat"), "{body}");
    assert!(!body.contains("\"stream\""), "{body}");
    assert!(!body.contains("pitchSemitones"), "{body}");
    assert!(!body.contains("instruct"), "{body}");
    // The voice is left out once a reference clip speaks in its place.
    assert!(!body.contains(r#""voice""#), "{body}");
    assert!(body.contains(r#""model":"indextts-2.5""#), "{body}");
    held.end();
    // A stream that ends without a word is no failure of the page's own.
    let _ = network;
}

#[test]
fn a_done_event_writes_the_summary_and_says_completed_and_mute_silences_the_audition() {
    let held = Held::default();
    let (mut app, network) = start(
        vec![
            ("GET http://127.0.0.1:8420/v1/audio/voices", ok(VOICES)),
            (
                "GET http://127.0.0.1:8420/v1/history?capability=tts&limit=30",
                ok(r#"{"items":[]}"#),
            ),
        ],
        held.clone(),
    );
    open_speech(&mut app, "IndexTTS-2.5");
    type_script(&mut app, "Hello there");
    app.press("role:button[Synthesize Speech]").unwrap();
    app.wait_until("the stream opened", WAIT, |_| {
        !held.held.lock().unwrap().is_empty()
    })
    .unwrap();
    held.send(
        0,
        BytePiece::Head {
            status: 200,
            headers: Vec::new(),
        },
    );
    let chunk = |text: &str, index: usize| {
        format!(
            r#"{{"event":"chunk","pcmBase64":"AAAAAA==","sampleRate":22050,"utteranceIndex":{index},"totalUtterances":2,"text":"{text}","elapsedSecs":0.4567}}"#
        )
    };
    held.send(
        0,
        BytePiece::Body(format!("{}\n", chunk("Hello", 1)).into_bytes()),
    );
    app.wait_for("text:Synthesizing segment 1 / 2 · auditioning live…")
        .unwrap();
    // Mute silences the live audition alone: the synthesis goes on. Where
    // no speaker opens (a runner without a sound card) nothing sounds to
    // mute: the page says the clip could not be played live instead, and
    // the stream's end is written either way.
    app.wait_until("the audition or its refusal", WAIT, |screen| {
        screen.matches("role:button[Mute Preview]").unwrap_or(false)
            || shows_containing_screen(screen, "could not be played live")
    })
    .unwrap();
    if app
        .screen()
        .matches("role:button[Mute Preview]")
        .unwrap_or(false)
    {
        app.press("role:button[Mute Preview]").unwrap();
        app.wait_for_gone("role:button[Mute Preview]", WAIT)
            .unwrap();
        assert!(
            tensa_studio_native::store::speech::preview_muted(),
            "the audition is muted"
        );
    }
    app.wait_for("role:button[Stop]").unwrap();
    held.send(
        0,
        BytePiece::Body(format!("{}\n", chunk("there", 2)).into_bytes()),
    );
    held.send(
        0,
        BytePiece::Body(
            br#"{"event":"done","url":"http://127.0.0.1:8420/v1/artifacts/a1","durationMs":1500,"elapsedMs":2875.4,"sampleRate":22050}"#
                .to_vec(),
        ),
    );
    held.end();
    app.wait_for("text:Completed").unwrap();
    app.wait_until("the summary line", WAIT, |screen| {
        shows_containing_screen(
            screen,
            "warm · zh · 1.0× · 22050 Hz · audio 1.50s · total 2.88s · first segment 0.46s",
        )
    })
    .unwrap();
    // The history is read again once the clip is done.
    let refreshes = requests(&mut app, &network)
        .iter()
        .filter(|request| request.contains("/v1/history?capability=tts"))
        .count();
    assert!(refreshes >= 2, "the history was refreshed: {refreshes}");
}

#[test]
fn annotate_sends_poetry_and_is_refused_while_the_script_holds_a_control() {
    let (mut app, network) = start(
        vec![
            ("GET http://127.0.0.1:8420/v1/audio/voices", ok(VOICES)),
            (
                "POST http://127.0.0.1:8420/v1/audio/annotate",
                ok(r#"{"script":"[[emo=平静:0.5]]Line one. [[pause=300]] Line two."}"#),
            ),
        ],
        Held::default(),
    );
    open_speech(&mut app, "IndexTTS-2.5");
    // Verse: a blank line between the lines, told to the annotator.
    type_script(&mut app, "Line one.\n\nLine two.");
    app.press("role:button[AI Reading Annotation · DeepSeek]")
        .unwrap();
    let body = last_body(&mut app, &network, "/v1/audio/annotate").expect("annotated");
    assert!(body.contains(r#""poetry":true"#), "{body}");
    // The box's words are not on screen as text; its byte count is.
    app.wait_for("text:51 / 16,384 B").unwrap();
    app.wait_for("role:button[Restore Original]").unwrap();
    // A script that already holds a control is not annotated again: the
    // button is disabled, and a press on it asks nothing.
    app.wait_until(
        "the control in the script disables annotating",
        WAIT,
        |screen| {
            !screen
                .enabled("role:button[AI Reading Annotation · DeepSeek]")
                .unwrap()
        },
    )
    .unwrap();
    let _ = app.press("role:button[AI Reading Annotation · DeepSeek]");
    app.wait(Duration::from_millis(200)).unwrap();
    let asked = requests(&mut app, &network)
        .iter()
        .filter(|request| request.contains("/v1/audio/annotate"))
        .count();
    assert_eq!(asked, 1, "one annotation, none for the controlled script");
}

#[test]
fn the_voxcpm_request_carries_the_web_contract_and_the_custom_tone() {
    let held = Held::default();
    let mut wav = StubResponse::default();
    wav.status = 200;
    wav.headers = vec![("content-type".to_owned(), "audio/wav".to_owned())];
    wav.body = b"RIFF\0\0\0WAVEfmt ".to_vec();
    let (mut app, network) = start(
        vec![
            ("GET http://127.0.0.1:8420/v1/audio/voices", ok(VOICES)),
            (
                "GET http://127.0.0.1:8420/v1/history?capability=tts&limit=30",
                ok(r#"{"items":[]}"#),
            ),
            ("POST http://127.0.0.1:8420/v1/audio/speech", wav),
        ],
        held.clone(),
    );
    open_speech(&mut app, "VoxCPM2");
    // The Custom… chip shows its instruction, and the chip's text is sent.
    app.press("role:button[Custom…]").unwrap();
    app.type_text(
        "label:Custom voice-design style instruction…",
        "warm radio host",
    )
    .unwrap();
    app.wait_until("the mirror names the custom tone", WAIT, |screen| {
        shows_containing_screen(screen, "--instruct \"warm radio host\"")
    })
    .unwrap();
    // Under a preset voice, the preset's instruction is merged with the tone.
    app.press("role:button[Voice Narrator]").unwrap();
    app.wait_until("the merged instruction", WAIT, |screen| {
        shows_containing_screen(screen, "--instruct \"calm narrator, warm radio host\"")
    })
    .unwrap();
    type_script(&mut app, "Hello there");
    app.press("role:button[Speak Now (Live Stream)]").unwrap();
    app.wait_until("the stream opened", WAIT, |_| {
        !held.requests.lock().unwrap().is_empty()
    })
    .unwrap();
    let body = held.body(0);
    assert!(body.contains(r#""stream":true"#), "{body}");
    assert!(body.contains(r#""responseFormat":"wav""#), "{body}");
    assert!(body.contains(r#""streamChunkPatches":2"#), "{body}");
    assert!(body.contains(r#""chunkMaxUnits":180"#), "{body}");
    assert!(body.contains(r#""maxTokens":2000"#), "{body}");
    // The request sends the tone; the preset's own rides on the preset id.
    assert!(body.contains(r#""instruct":"warm radio host""#), "{body}");
    assert!(body.contains(r#""preset":"narrator""#), "{body}");
    held.end();
    app.wait_for_gone("role:button[Stop]", WAIT).unwrap();
    // Without the live stream, the same contract with `stream` false: that
    // one is a plain request, answered by the network.
    app.press("role:button[Generate & Save WAV]").unwrap();
    wait_for(&mut app, &network, "the saved-WAV request", |request| {
        request.starts_with("POST ") && request.ends_with("/v1/audio/speech")
    });
    let body = last_body(&mut app, &network, "/v1/audio/speech").unwrap();
    assert!(body.contains(r#""stream":false"#), "{body}");
    assert!(body.contains(r#""responseFormat":"wav""#), "{body}");
    assert!(body.contains(r#""instruct":"warm radio host""#), "{body}");
}

#[test]
fn the_history_lists_each_engines_clips_with_a_way_to_drop_one() {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(5, |since| since.as_secs());
    let history = ok(&format!(
        r#"{{"items":[{{"id":"art-i","capability":"tts","modelId":"indextts-2.5","mimeType":"audio/wav","extension":"wav","sizeBytes":10,"title":"Index clip","createdAtUnixS":{now},"metadata":{{"engine":"indextts"}}}},{{"id":"art-v","capability":"tts","modelId":"voxcpm2-8bit","mimeType":"audio/wav","extension":"wav","sizeBytes":10240,"title":"Vox clip","createdAtUnixS":{now},"metadata":{{"engine":"voxcpm2"}}}},{{"id":"art-u","capability":"tts","modelId":"voxcpm2-8bit","mimeType":"audio/wav","extension":"wav","sizeBytes":10,"title":"Untagged clip","createdAtUnixS":{now}}}]}}"#
    ));
    let (mut app, network) = start(
        vec![
            ("GET http://127.0.0.1:8420/v1/audio/voices", ok(VOICES)),
            (
                "GET http://127.0.0.1:8420/v1/history?capability=tts&limit=30",
                history,
            ),
            ("DELETE http://127.0.0.1:8420/v1/artifacts/art-v", ok("{}")),
        ],
        Held::default(),
    );
    open_speech(&mut app, "VoxCPM2");
    app.wait_for("text:Vox clip").unwrap();
    app.wait_for("text:10 KiB · just now").unwrap();
    // The IndexTTS clip is not VoxCPM's to list.
    assert_eq!(app.screen().count("text:Index clip").unwrap(), 0);
    app.press("role:button[Delete the clip] >> nth=0").unwrap();
    wait_for(&mut app, &network, "the clip deleted", |request| {
        request.starts_with("DELETE ") && request.ends_with("/v1/artifacts/art-v")
    });
    // Under IndexTTS, only its own.
    app.press("role:button[IndexTTS-2.5]").unwrap();
    app.wait_for("text:Index clip").unwrap();
    assert_eq!(app.screen().count("text:Untagged clip").unwrap(), 0);
    let _ = network;
}

#[test]
fn saving_a_voice_slugs_its_name_and_returns_to_speech() {
    let file = wav_fixture("tensa-parity-clone.wav");
    let (mut app, network) = start(
        vec![
            // Once saved, the server lists the voice (the stub answers so from the start).
            (
                "GET http://127.0.0.1:8420/v1/audio/voices",
                ok(
                    r#"{"presets":[],"voices":[{"name":"tyr-podcast-voice","description":"Tyr Podcast Voice","hasRefAudio":true}],"indexttsVoices":[]}"#,
                ),
            ),
            ("POST http://127.0.0.1:8420/v1/audio/voices", ok("{}")),
        ],
        Held::default(),
    );
    open_speech(&mut app, "VoxCPM2");
    app.press("role:button[Voice Cloning]").unwrap();
    app.wait_for("text:Clone a Voice in 3 Steps").unwrap();
    // Nothing to save until a clip and a name: the button is disabled.
    assert!(
        !app.screen()
            .enabled("role:button[Save & Use Voice]")
            .unwrap()
    );
    app.on_open_dialog(vec![file]).unwrap();
    app.press("role:button[Upload Audio File]").unwrap();
    // Ready, with how long the clip is.
    app.wait_for("text:Reference audio ready (1.0s)").unwrap();
    app.type_text(
        "label:e.g. Tyr Podcast Voice / 播客音色",
        "Tyr Podcast Voice",
    )
    .unwrap();
    app.wait_until("the voice can be saved", WAIT, |screen| {
        screen.enabled("role:button[Save & Use Voice]").unwrap()
    })
    .unwrap();
    app.press("role:button[Save & Use Voice]").unwrap();
    wait_for(&mut app, &network, "the voice saved", |request| {
        request.starts_with("POST ") && request.ends_with("/v1/audio/voices")
    });
    let body = last_body(&mut app, &network, "/v1/audio/voices").unwrap();
    assert!(body.contains(r#""name":"tyr-podcast-voice""#), "{body}");
    assert!(
        body.contains(r#""description":"Tyr Podcast Voice""#),
        "{body}"
    );
    // The fast clone, the one chosen first: the clip is not also its prompt.
    assert!(body.contains(r#""trimSilenceVad":true"#), "{body}");
    assert!(!body.contains("promptAudioBase64"), "{body}");
    assert!(!body.contains("promptText"), "{body}");
    // Saved: back on Text to Speech, with the voice chosen.
    app.wait_for("text:3. Enter Text & Synthesize").unwrap();
    app.wait_for("role:button[Voice tyr-podcast-voice]")
        .unwrap();
}

#[test]
fn a_high_fidelity_clone_needs_the_transcript_and_sends_the_clip_as_its_prompt() {
    let file = wav_fixture("tensa-parity-hifi.wav");
    let (mut app, network) = start(
        vec![
            (
                "GET http://127.0.0.1:8420/v1/audio/voices",
                ok(r#"{"presets":[],"voices":[],"indexttsVoices":[]}"#),
            ),
            ("POST http://127.0.0.1:8420/v1/audio/voices", ok("{}")),
        ],
        Held::default(),
    );
    open_speech(&mut app, "VoxCPM2");
    app.press("role:button[Voice Cloning]").unwrap();
    app.wait_for("text:Clone a Voice in 3 Steps").unwrap();
    // The transcript is asked for under the high-fidelity mode alone.
    let transcript = "label:Enter the exact words spoken in the reference recording…";
    assert_eq!(app.screen().count(transcript).unwrap(), 0);
    app.press("role:button[High-Fidelity Transcript Clone]")
        .unwrap();
    app.wait_for(transcript).unwrap();
    app.type_text("label:e.g. Tyr Podcast Voice / 播客音色", "Tyr HiFi Voice")
        .unwrap();
    app.on_open_dialog(vec![file]).unwrap();
    app.press("role:button[Upload Audio File]").unwrap();
    // Ready, with how long the clip is.
    app.wait_for("text:Reference audio ready (1.0s)").unwrap();
    // Without the transcript, the voice is refused and nothing is sent.
    app.wait_until("the voice can be saved", WAIT, |screen| {
        screen.enabled("role:button[Save & Use Voice]").unwrap()
    })
    .unwrap();
    app.press("role:button[Save & Use Voice]").unwrap();
    app.wait_for("text:High-fidelity transcript cloning requires the verbatim transcript.")
        .unwrap();
    assert!(
        last_body(&mut app, &network, "/v1/audio/voices").is_none(),
        "nothing was sent without the transcript"
    );
    // The recommended script fills it in.
    app.press("role:button[Fill recommended script]").unwrap();
    app.press("role:button[Save & Use Voice]").unwrap();
    wait_for(&mut app, &network, "the voice saved", |request| {
        request.starts_with("POST ") && request.ends_with("/v1/audio/voices")
    });
    let body = last_body(&mut app, &network, "/v1/audio/voices").unwrap();
    assert!(body.contains(r#""name":"tyr-hifi-voice""#), "{body}");
    assert!(body.contains(r#""promptAudioBase64":"UklGR"#), "{body}");
    assert!(
        body.contains(r#""promptText":"Hello everyone, this is my natural voice"#),
        "{body}"
    );
    // The clip rides twice: as the reference and as the prompt.
    let reference = body
        .split(r#""refAudioBase64":""#)
        .nth(1)
        .and_then(|rest| rest.split('"').next());
    let prompt = body
        .split(r#""promptAudioBase64":""#)
        .nth(1)
        .and_then(|rest| rest.split('"').next());
    assert_eq!(reference, prompt, "{body}");
    app.wait_for("text:3. Enter Text & Synthesize").unwrap();
    // Saved: the refusal of the attempt before does not follow the page.
    app.wait_until("the refusal gone", WAIT, |screen| {
        !shows_containing_screen(screen, "requires the verbatim transcript")
    })
    .unwrap();
}

#[test]
#[allow(
    clippy::disallowed_methods,
    reason = "a test writes its fixture before the engine, which the async file system needs"
)]
fn a_clip_that_could_not_be_read_is_forgotten_once_one_can() {
    let bad = std::env::temp_dir().join("tensa-parity-not-audio.wav");
    std::fs::write(&bad, b"not audio at all").unwrap();
    let file = wav_fixture("tensa-parity-after.wav");
    let (mut app, _network) = start(
        vec![("GET http://127.0.0.1:8420/v1/audio/voices", ok(VOICES))],
        Held::default(),
    );
    open_speech(&mut app, "VoxCPM2");
    app.press("role:button[Voice Cloning]").unwrap();
    app.wait_for("text:Clone a Voice in 3 Steps").unwrap();
    app.on_open_dialog(vec![bad]).unwrap();
    app.press("role:button[Upload Audio File]").unwrap();
    app.wait_until("the file refused", WAIT, |screen| {
        shows_containing_screen(screen, "could not be used")
    })
    .unwrap();
    // A file that can be read replaces the news of the one that could not.
    app.on_open_dialog(vec![file]).unwrap();
    app.press("role:button[Upload Audio File]").unwrap();
    app.wait_for("text:Reference audio ready (1.0s)").unwrap();
    app.wait_until("the refusal gone", WAIT, |screen| {
        !shows_containing_screen(screen, "could not be used")
    })
    .unwrap();
}

#[test]
fn the_shortcut_streams_the_voxcpm_text_whatever_the_toggle_and_leaves_indextts_alone() {
    let held = Held::default();
    let (mut app, network) = start(
        vec![
            ("GET http://127.0.0.1:8420/v1/audio/voices", ok(VOICES)),
            (
                "GET http://127.0.0.1:8420/v1/history?capability=tts&limit=30",
                ok(r#"{"items":[]}"#),
            ),
            (
                "POST http://127.0.0.1:8420/v1/audio/speech",
                wav_response(16_000),
            ),
        ],
        held.clone(),
    );
    open_speech(&mut app, "VoxCPM2");
    type_script(&mut app, "Hello there");
    // A saved WAV is what the buttons chose last; the shortcut streams anyway,
    // as the web Studio's text box does.
    app.press("role:button[Generate & Save WAV]").unwrap();
    wait_for(&mut app, &network, "the saved-WAV request", |request| {
        request.starts_with("POST ") && request.ends_with("/v1/audio/speech")
    });
    app.wait_for("text:WAV ready").unwrap();
    app.press_key("mod+enter").unwrap();
    app.wait_until("the stream opened", WAIT, |_| {
        !held.held.lock().unwrap().is_empty()
    })
    .unwrap();
    let body = held.body(0);
    assert!(body.contains(r#""stream":true"#), "{body}");
    // The stream ends at once, with nothing in it.
    held.send(
        0,
        BytePiece::Head {
            status: 200,
            headers: Vec::new(),
        },
    );
    held.end();
    app.wait_until("the stream completes", WAIT, |screen| {
        shows_containing_screen(screen, "Stream complete · ")
    })
    .unwrap();
    // `IndexTTS` has no such shortcut: nothing runs.
    app.press("role:button[IndexTTS-2.5]").unwrap();
    app.wait_for("text:01 · Speaker Voice").unwrap();
    let before = requests(&mut app, &network).len();
    let streams_before = held.requests.lock().unwrap().len();
    app.press_key("mod+enter").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    assert_eq!(held.requests.lock().unwrap().len(), streams_before);
    let after = requests(&mut app, &network);
    assert!(
        !after[before..]
            .iter()
            .any(|request| request.contains("/v1/audio/")),
        "{after:?}"
    );
}

#[test]
fn clone_this_voice_takes_the_clip_made_last_as_the_reference() {
    let (mut app, _network) = start(
        vec![
            (
                "GET http://127.0.0.1:8420/v1/audio/voices",
                ok(r#"{"presets":[],"voices":[],"indexttsVoices":[]}"#),
            ),
            (
                "GET http://127.0.0.1:8420/v1/history?capability=tts&limit=30",
                ok(r#"{"items":[]}"#),
            ),
            (
                "POST http://127.0.0.1:8420/v1/audio/speech",
                wav_response(16_000),
            ),
        ],
        Held::default(),
    );
    open_speech(&mut app, "VoxCPM2");
    // Nothing was made yet: nothing to clone from.
    assert_eq!(
        app.screen().count("role:button[Clone This Voice]").unwrap(),
        0
    );
    type_script(&mut app, "Hello there");
    app.press("role:button[Generate & Save WAV]").unwrap();
    app.wait_for("role:button[Clone This Voice]").unwrap();
    app.press("role:button[Clone This Voice]").unwrap();
    // The cloning wizard opens on the clip, ready as the reference.
    app.wait_for("text:Clone a Voice in 3 Steps").unwrap();
    app.wait_for("text:Reference audio ready").unwrap();
}

#[test]
fn clone_this_voice_is_offered_for_voxcpm_s_own_clip_alone() {
    let held = Held::default();
    let (mut app, _network) = start(
        vec![
            ("GET http://127.0.0.1:8420/v1/audio/voices", ok(VOICES)),
            (
                "GET http://127.0.0.1:8420/v1/history?capability=tts&limit=30",
                ok(r#"{"items":[]}"#),
            ),
        ],
        held.clone(),
    );
    // `IndexTTS` makes the clip shown last.
    open_speech(&mut app, "IndexTTS-2.5");
    type_script(&mut app, "Hello there");
    app.press("role:button[Synthesize Speech]").unwrap();
    app.wait_until("the stream opened", WAIT, |_| {
        !held.held.lock().unwrap().is_empty()
    })
    .unwrap();
    held.send(
        0,
        BytePiece::Head {
            status: 200,
            headers: Vec::new(),
        },
    );
    held.send(
        0,
        BytePiece::Body(
            br#"{"event":"chunk","pcmBase64":"AAAAAA==","sampleRate":22050,"utteranceIndex":1,"totalUtterances":1,"text":"Hello","elapsedSecs":0.4567}
{"event":"done","url":"http://127.0.0.1:8420/v1/artifacts/a1","durationMs":1500,"elapsedMs":2875.4,"sampleRate":22050}
"#
                .to_vec(),
        ),
    );
    held.end();
    app.wait_for("text:Completed").unwrap();
    // Not under IndexTTS, whose workbench has no such thing...
    assert_eq!(
        app.screen().count("role:button[Clone This Voice]").unwrap(),
        0
    );
    // ...nor under VoxCPM for a clip IndexTTS made, though it is shown.
    app.press("role:button[VoxCPM2]").unwrap();
    app.wait_for("text:1. Choose Voice").unwrap();
    app.wait_for("role:button[Play]").unwrap();
    assert_eq!(
        app.screen().count("role:button[Clone This Voice]").unwrap(),
        0
    );
}

#[test]
fn a_voxcpm_synthesis_shows_its_notes_and_measures_as_the_web_does() {
    let held = Held::default();
    let mut wav = wav_response(16_000);
    wav.headers = vec![
        ("content-type".to_owned(), "audio/wav".to_owned()),
        ("x-voxcpm-ttfa-ms".to_owned(), "320".to_owned()),
        ("x-voxcpm-rtf".to_owned(), "0.123".to_owned()),
        ("x-voxcpm-duration-secs".to_owned(), "1.20".to_owned()),
        ("x-voxcpm-peak-memory-mb".to_owned(), "2048.5".to_owned()),
    ];
    let (mut app, network) = start(
        vec![
            ("GET http://127.0.0.1:8420/v1/audio/voices", ok(VOICES)),
            (
                "GET http://127.0.0.1:8420/v1/history?capability=tts&limit=30",
                ok(r#"{"items":[]}"#),
            ),
            ("POST http://127.0.0.1:8420/v1/audio/speech", wav),
        ],
        held.clone(),
    );
    open_speech(&mut app, "VoxCPM2");
    type_script(&mut app, "Hello there");
    // The saved WAV: the web's note, and the server's own measures.
    app.press("role:button[Generate & Save WAV]").unwrap();
    wait_for(&mut app, &network, "the saved-WAV request", |request| {
        request.starts_with("POST ") && request.ends_with("/v1/audio/speech")
    });
    app.wait_for("text:WAV ready").unwrap();
    // As the web reads the headers: the factor and the length as they came,
    // the peak in GiB to two places.
    app.wait_for("text:TTFA 320ms").unwrap();
    app.wait_for("text:RTF 0.123×").unwrap();
    app.wait_for("text:1.20s").unwrap();
    app.wait_for("text:Peak 2.00 GB").unwrap();
    // The live stream: its own note as it goes, and its own measures.
    app.press("role:button[Speak Now (Live Stream)]").unwrap();
    app.wait_for("text:Streaming 48 kHz PCM…").unwrap();
    // The measures of the clip before are gone: these are the stream's.
    assert_eq!(app.screen().count("text:Peak 2.00 GB").unwrap(), 0);
    app.wait_until("the stream opened", WAIT, |_| {
        !held.held.lock().unwrap().is_empty()
    })
    .unwrap();
    held.send(
        0,
        BytePiece::Head {
            status: 200,
            headers: Vec::new(),
        },
    );
    // A twentieth of a second of silence, at 48 kHz.
    held.send(0, BytePiece::Body(vec![0; 4800]));
    app.wait_until("the first piece plays", WAIT, |screen| {
        shows_containing_screen(screen, "Playing live · TTFA ")
    })
    .unwrap();
    held.end();
    app.wait_until("the stream completes", WAIT, |screen| {
        shows_containing_screen(screen, "Stream complete · 0.05s")
    })
    .unwrap();
    app.wait_for("text:0.05s").unwrap();
    // What the stream kept is a second long, as the server's own header said.
    app.wait_for("text:00:00.00 / 00:00.05").unwrap();
    app.wait_until("the realtime factor", WAIT, |screen| {
        shows_containing_screen(screen, "RTF ")
    })
    .unwrap();
}

#[test]
fn each_engine_keeps_its_own_script_and_temperature() {
    let held = Held::default();
    let (mut app, network) = start(
        vec![
            ("GET http://127.0.0.1:8420/v1/audio/voices", ok(VOICES)),
            (
                "GET http://127.0.0.1:8420/v1/history?capability=tts&limit=30",
                ok(r#"{"items":[]}"#),
            ),
            (
                "POST http://127.0.0.1:8420/v1/audio/speech",
                wav_response(16_000),
            ),
        ],
        held.clone(),
    );
    // Each history is named as the web's is, and says when it is empty.
    open_speech(&mut app, "VoxCPM2");
    app.wait_for("text:Recent History (0)").unwrap();
    app.wait_for("text:No generated clips yet.").unwrap();
    type_script(&mut app, "Hello there");
    // `IndexTTS` opens on the web's own director script, not on `VoxCPM`'s
    // text.
    app.press("role:button[IndexTTS-2.5]").unwrap();
    app.wait_for("text:01 · Speaker Voice").unwrap();
    app.wait_for("text:Recent IndexTTS Clips (0)").unwrap();
    app.wait_for("text:No IndexTTS clips yet.").unwrap();
    type_script(&mut app, "你好");
    app.press("role:button[Synthesize Speech]").unwrap();
    app.wait_until("the stream request", WAIT, |_| {
        !held.requests.lock().unwrap().is_empty()
    })
    .unwrap();
    let body = held.body(0);
    assert!(body.contains(r#""input":"你好""#), "{body}");
    assert!(body.contains(r#""temperature":0.8"#), "{body}");
    held.end();
    app.wait_for_gone("role:button[Stop]", WAIT).unwrap();
    // Back under `VoxCPM`: its own text, and its own temperature.
    app.press("role:button[VoxCPM2]").unwrap();
    app.wait_for("text:1. Choose Voice").unwrap();
    app.press("role:button[Generate & Save WAV]").unwrap();
    wait_for(&mut app, &network, "the saved-WAV request", |request| {
        request.starts_with("POST ") && request.ends_with("/v1/audio/speech")
    });
    let body = last_body(&mut app, &network, "/v1/audio/speech").unwrap();
    assert!(body.contains(r#""input":"Hello there""#), "{body}");
    assert!(body.contains(r#""temperature":1.0"#), "{body}");
}

#[test]
fn a_chip_puts_its_snippet_into_the_script_as_an_edit_of_the_user() {
    let held = Held::default();
    let (mut app, _network) = start(
        vec![
            ("GET http://127.0.0.1:8420/v1/audio/voices", ok(VOICES)),
            (
                "GET http://127.0.0.1:8420/v1/history?capability=tts&limit=30",
                ok(r#"{"items":[]}"#),
            ),
        ],
        held.clone(),
    );
    open_speech(&mut app, "IndexTTS-2.5");
    type_script(&mut app, "夜色渐深");
    app.press("role:button[+ [[pause=600]]]").unwrap();
    // The script says what the chip put in, and the request carries it.
    app.press("role:button[Synthesize Speech]").unwrap();
    app.wait_until("the stream request", WAIT, |_| {
        !held.requests.lock().unwrap().is_empty()
    })
    .unwrap();
    let body = held.body(0);
    assert!(body.contains("夜色渐深[[pause=600]]"), "{body}");
}

#[test]
fn the_voxcpm_buttons_are_inert_while_there_is_nothing_to_say() {
    let mut wav = StubResponse::default();
    wav.status = 200;
    wav.headers = vec![("content-type".to_owned(), "audio/wav".to_owned())];
    wav.body = b"RIFF\0\0\0WAVEfmt ".to_vec();
    let (mut app, network) = start(
        vec![
            ("GET http://127.0.0.1:8420/v1/audio/voices", ok(VOICES)),
            (
                "GET http://127.0.0.1:8420/v1/history?capability=tts&limit=30",
                ok(r#"{"items":[]}"#),
            ),
            ("POST http://127.0.0.1:8420/v1/audio/speech", wav),
        ],
        Held::default(),
    );
    open_speech(&mut app, "VoxCPM2");
    app.clear("label:Type text to speak in Chinese, English, or mixed…")
        .unwrap();
    // Blank, as the web's `disabled={busy || !text.trim()}`.
    for button in ["Speak Now (Live Stream)", "Generate & Save WAV"] {
        let refused = app.press(&format!("role:button[{button}]")).unwrap_err();
        assert!(refused.contains("is disabled"), "{button}: {refused}");
    }
    assert!(
        !requests(&mut app, &network)
            .iter()
            .any(|request| request.ends_with("/v1/audio/speech"))
    );
    type_script(&mut app, "Hello there");
    // A seed that is not a whole number makes the button inert, as nothing
    // could be sent for it; a whole one goes as typed.
    app.press("role:button[Advanced synthesis settings]")
        .unwrap();
    app.type_text("label:Random", "1.5").unwrap();
    let refused = app.press("role:button[Generate & Save WAV]").unwrap_err();
    assert!(refused.contains("is disabled"), "{refused}");
    app.clear("label:Random").unwrap();
    app.type_text("label:Random", "42").unwrap();
    app.press("role:button[Generate & Save WAV]").unwrap();
    wait_for(&mut app, &network, "the saved-WAV request", |request| {
        request.starts_with("POST ") && request.ends_with("/v1/audio/speech")
    });
    let body = last_body(&mut app, &network, "/v1/audio/speech").unwrap();
    assert!(body.contains(r#""seed":42"#), "{body}");
}

#[test]
fn the_chunk_preview_lists_every_segment() {
    let (mut app, _network) = start(
        vec![
            ("GET http://127.0.0.1:8420/v1/audio/voices", ok(VOICES)),
            (
                "GET http://127.0.0.1:8420/v1/history?capability=tts&limit=30",
                ok(r#"{"items":[]}"#),
            ),
            (
                "POST http://127.0.0.1:8420/v1/audio/chunk-preview",
                ok(r#"{"chunks":["The first sentence. ","The second, longer one. ","Last."]}"#),
            ),
        ],
        Held::default(),
    );
    open_speech(&mut app, "VoxCPM2");
    app.press("role:button[Advanced synthesis settings]")
        .unwrap();
    app.press("role:button[Preview Chunks]").unwrap();
    app.wait_for("text:Chunk Preview (3 segments)").unwrap();
    // Each segment, numbered, as the web's list shows them.
    let texts = app.screen().texts();
    let at = |needle: &str| texts.iter().position(|text| *text == needle);
    let before = |first: &str, then: &str| at(first).zip(at(then)).is_some_and(|(a, b)| a < b);
    assert!(before("#1", "The first sentence. "), "{texts:?}");
    assert!(before("#2", "The second, longer one. "), "{texts:?}");
    assert!(before("#3", "Last."), "{texts:?}");
}

/// A sample chip at the head of the text card fills the text with its
/// sample, as the web's does: the count over the field says so.
#[test]
fn a_sample_chip_fills_the_text_with_its_sample() {
    let (mut app, _network) = start(
        vec![
            ("GET http://127.0.0.1:8420/v1/audio/voices", ok(VOICES)),
            (
                "GET http://127.0.0.1:8420/v1/history?capability=tts&limit=30",
                ok(r#"{"items":[]}"#),
            ),
        ],
        Held::default(),
    );
    open_speech(&mut app, "VoxCPM2");
    // The field starts on the web's second sample.
    let (_, second) = SAMPLE_TEXTS[1];
    let count = |sample: &str| format!("{} chars · ⌘+Enter", sample.chars().count());
    assert!(shows_containing(&app, &count(second)));
    // The first sample's chip, the second button of its name: the tone chip
    // of the left column comes first.
    app.press("role:button[Tech Podcast] >> nth=1").unwrap();
    let (_, first) = SAMPLE_TEXTS[0];
    app.wait_until("the first sample's count", WAIT, |screen| {
        shows_containing_screen(screen, &count(first))
    })
    .unwrap();
}
