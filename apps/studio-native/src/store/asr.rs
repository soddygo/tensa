//! Transcription: an audio file picked or a recording made here, sent to the
//! transcriber as it was said (and, asked twice at once, as written), with
//! the words' times; the microphone through [`crate::audio::recorder`].

use std::{cell::RefCell, rc::Rc};

use nsh_core::{file_dialog::FileFilter, prelude::*};

use crate::{
    api::speech::{DualTranscript, Transcript},
    audio::recorder::Recorder,
};

/// An audio file to transcribe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickedAudio {
    /// Its name, as the server sees it.
    pub name: String,
    /// Its bytes.
    pub bytes: Vec<u8>,
}

/// The Transcribe page.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AsrState {
    /// The language heard (`en`, `zh`), empty for the model's guess.
    pub language: String,
    /// Whether to transcribe twice at once: as said and as written.
    pub dual: bool,
    /// Whether the microphone records.
    pub recording: bool,
    /// How loud the microphone is while it records, 0..1.
    pub level: f32,
    /// How long the recording has run, in milliseconds.
    pub elapsed_ms: u64,
    /// The last recording's loudness over time, for a waveform.
    pub waveform: Vec<f32>,
    /// The audio to transcribe, once picked or recorded.
    pub audio: Option<PickedAudio>,
    /// Whether a transcription runs.
    pub busy: bool,
    /// Why the last one failed.
    pub error: Option<String>,
    /// The words as said, with their times.
    pub transcript: Option<Transcript>,
    /// The words as said and as written, when asked twice.
    pub dual_result: Option<DualTranscript>,
}

/// The Transcribe page's state.
#[must_use]
pub fn asr() -> Signal<AsrState> {
    global()
}

/// The microphone while it records.
#[derive(Debug, Default)]
struct Microphone(Rc<RefCell<Option<Recorder>>>);

/// Picks an audio file to transcribe.
pub fn pick_audio() {
    drop(spawn(async move {
        let filter = FileFilter::new("Audio", ["wav", "mp3", "m4a", "flac", "ogg"]);
        let picked = pick_paths(nsh_core::file_dialog::OpenDialog::files().filter(filter)).await;
        let Some(path) = picked
            .unwrap_or_else(|error| {
                log::warn!("pick audio: {error}");
                None
            })
            .and_then(|paths| paths.into_iter().next())
        else {
            return;
        };
        let name = path.file_name().map_or_else(
            || "audio.wav".to_owned(),
            |name| name.to_string_lossy().into_owned(),
        );
        let bytes = read(path).await;
        asr().update(|state| {
            state.audio = Some(PickedAudio { name, bytes });
            state.transcript = None;
            state.dual_result = None;
            state.error = None;
        });
    }));
}

/// Starts recording the microphone; the meter follows it.
pub fn start_recording() {
    if asr().with(|state| state.recording) {
        return;
    }
    drop(spawn(async move {
        let opened = super::off_thread(Recorder::start).await;
        match opened {
            Ok(recorder) => {
                global::<Microphone>().with(|microphone| microphone.0.replace(Some(recorder)));
                asr().update(|state| {
                    state.recording = true;
                    state.level = 0.0;
                    state.elapsed_ms = 0;
                    state.waveform.clear();
                    state.error = None;
                });
                loop {
                    timer(std::time::Duration::from_millis(50)).await;
                    let live = global::<Microphone>().with(|microphone| {
                        microphone
                            .0
                            .borrow()
                            .as_ref()
                            .map(|recorder| (recorder.level(), recorder.elapsed()))
                    });
                    let Some((level, elapsed)) = live else {
                        break;
                    };
                    asr().update(|state| {
                        state.level = level;
                        state.elapsed_ms = u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX);
                        state.waveform.push(level);
                        if state.waveform.len() > 240 {
                            state.waveform.remove(0);
                        }
                    });
                }
                asr().update(|state| state.recording = false);
            }
            Err(error) => asr().update(|state| state.error = Some(error)),
        }
    }));
}

/// Stops the recording and transcribes it.
pub fn stop_recording() {
    let Some(recorder) = global::<Microphone>().with(|microphone| microphone.0.borrow_mut().take())
    else {
        asr().update(|state| state.recording = false);
        return;
    };
    drop(spawn(async move {
        let stopped = super::off_thread(move || recorder.stop()).await;
        match stopped {
            Ok(recording) => {
                let name = format!(
                    "tensa-studio-recording-{}.wav",
                    crate::api::dto::make_id("")
                );
                let bytes = recording.wav();
                asr().update(|state| {
                    state.waveform = recording.levels(96);
                    state.audio = Some(PickedAudio { name, bytes });
                });
                transcribe();
            }
            Err(error) => asr().update(|state| {
                state.recording = false;
                state.error = Some(error);
            }),
        }
    }));
}

/// Transcribes the audio at hand: as said, and as written too when asked.
pub fn transcribe() {
    let Some((audio, language, dual)) = asr().with(|state| {
        if state.busy {
            return None;
        }
        state.audio.as_ref().map(|audio| {
            (
                audio.clone(),
                (!state.language.trim().is_empty()).then(|| state.language.trim().to_owned()),
                state.dual,
            )
        })
    }) else {
        return;
    };
    asr().update(|state| {
        state.busy = true;
        state.error = None;
        state.transcript = None;
        state.dual_result = None;
    });
    drop(spawn(async move {
        let transcript = api_transcribe(&audio, language.as_deref(), dual).await;
        asr().update(|state| state.busy = false);
        match transcript {
            Ok(Outcome::Single(transcript)) => {
                asr().update(|state| state.transcript = Some(transcript));
            }
            Ok(Outcome::Dual(dual_result)) => {
                asr().update(|state| state.dual_result = Some(dual_result));
            }
            Err(error) => asr().update(|state| state.error = Some(error.to_string())),
        }
    }));
}

enum Outcome {
    Single(Transcript),
    Dual(DualTranscript),
}

async fn api_transcribe(
    audio: &PickedAudio,
    language: Option<&str>,
    dual: bool,
) -> crate::api::client::ApiResult<Outcome> {
    if dual {
        crate::api::speech::transcribe_dual(&audio.name, &audio.bytes, language)
            .await
            .map(Outcome::Dual)
    } else {
        crate::api::speech::transcribe(&audio.name, &audio.bytes, language)
            .await
            .map(Outcome::Single)
    }
}

async fn read(path: std::path::PathBuf) -> Vec<u8> {
    tokio::fs::read(path).await.unwrap_or_default()
}
