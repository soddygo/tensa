//! Transcription: an audio file picked or a recording made here, read as said,
//! as written, or a reference script placed on its words; the words' times;
//! the server's history of them; the microphone through
//! [`crate::audio::recorder`].

use std::{cell::RefCell, rc::Rc};

use nsh_core::{file_dialog::FileFilter, prelude::*};

use crate::{
    api::{
        self,
        speech::{AlignResult, DualTranscript, HistoryEntry, Transcript, TranscriptStyle},
    },
    audio::recorder::Recorder,
    store::media as runner,
};

/// An audio file to transcribe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickedAudio {
    /// Its name, as the server sees it.
    pub name: String,
    /// Its bytes.
    pub bytes: Vec<u8>,
}

/// How the audio is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AsrMode {
    /// As said, and in the same pass as written too.
    #[default]
    Dual,
    /// Written one way: verbatim or clean, as the style says.
    Transcribe,
    /// A reference script placed on the audio's words (no decoding).
    Align,
}

impl AsrMode {
    /// Every mode, in the order the choice shows them.
    pub const ALL: [AsrMode; 3] = [AsrMode::Dual, AsrMode::Transcribe, AsrMode::Align];

    /// The word the choice shows.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            AsrMode::Dual => "As said and as written",
            AsrMode::Transcribe => "One way",
            AsrMode::Align => "Place a script",
        }
    }
}

/// The Transcribe page.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AsrState {
    /// The language heard (`en`, `zh`), empty for the model's guess.
    pub language: String,
    /// How the audio is read.
    pub mode: AsrMode,
    /// How a single transcription writes.
    pub style: TranscriptStyle,
    /// The reference script to place on the audio, for [`AsrMode::Align`].
    pub script: String,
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
    /// The words as said or written, with their times.
    pub transcript: Option<Transcript>,
    /// The words as said and as written, when asked twice.
    pub dual_result: Option<DualTranscript>,
    /// The script's words and their times, when placing a script.
    pub align_result: Option<AlignResult>,
    /// The server's history of transcriptions.
    pub history: Vec<HistoryEntry>,
    /// Whether the current result's text was copied just now.
    pub copied: bool,
}

impl AsrState {
    /// The text a copy takes: what was written (the clean text of a dual run,
    /// the transcript, or the script placed).
    #[must_use]
    pub fn result_text(&self) -> Option<String> {
        if let Some(dual) = &self.dual_result {
            return Some(dual.clean.clone());
        }
        if let Some(transcript) = &self.transcript {
            return Some(transcript.text.clone());
        }
        self.align_result.as_ref().map(|align| align.text.clone())
    }

    /// Whether a result is shown.
    #[must_use]
    pub fn has_result(&self) -> bool {
        self.dual_result.is_some() || self.transcript.is_some() || self.align_result.is_some()
    }
}

/// The Transcribe page's state.
#[must_use]
pub fn asr() -> Signal<AsrState> {
    global()
}

/// The microphone while it records.
#[derive(Debug, Default)]
struct Microphone(Rc<RefCell<Option<Recorder>>>);

/// Plays the audio at hand from `seconds` (`0`: the start), through the same
/// player as the clips; a word press seeks to it.
pub fn play_from(seconds: f64) {
    let Some(audio) = asr().with(|state| state.audio.clone()) else {
        return;
    };
    runner::root_spawn(async move {
        let path = temp_audio_path(&audio).await;
        let Some(path) = path else {
            asr().update(|state| {
                state.error = Some("The audio could not be kept to play.".to_owned());
            });
            return;
        };
        let url = format!("file://{}", path.display());
        crate::audio::playback::play("asr-audio", &url, Some(seconds * 1000.0));
    });
}

/// The audio as a temporary file (written once per audio), the player's input.
async fn temp_audio_path(audio: &PickedAudio) -> Option<std::path::PathBuf> {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    audio.name.hash(&mut hasher);
    audio.bytes.len().hash(&mut hasher);
    let extension = std::path::Path::new(&audio.name)
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("wav")
        .to_ascii_lowercase();
    let path = std::env::temp_dir().join(format!("tensa-asr-{:016x}.{extension}", hasher.finish()));
    if tokio::fs::try_exists(&path).await.unwrap_or(false) {
        return Some(path);
    }
    tokio::fs::write(&path, &audio.bytes).await.ok()?;
    Some(path)
}

/// Reads the server's history of transcriptions.
pub async fn load_history() {
    match api::speech::history("asr", 40).await {
        Ok(items) => asr().update(|state| state.history = items),
        Err(error) => log::debug!("asr history: {error}"),
    }
}

/// Opens on the page: reads the history.
pub fn load() {
    runner::root_spawn(async move { load_history().await });
}

/// Picks an audio file to transcribe.
pub fn pick_audio() {
    runner::root_spawn(async move {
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
        take_audio(path).await;
    });
}

/// Takes the audio file at `path` as the one to transcribe: picked in the
/// file dialog, or dropped on the page.
pub fn drop_audio(path: std::path::PathBuf) {
    runner::root_spawn(async move { take_audio(path).await });
}

async fn take_audio(path: std::path::PathBuf) {
    let name = path.file_name().map_or_else(
        || "audio.wav".to_owned(),
        |name| name.to_string_lossy().into_owned(),
    );
    let bytes = read(path).await;
    asr().update(|state| {
        state.audio = Some(PickedAudio { name, bytes });
        clear_results(state);
    });
}

fn clear_results(state: &mut AsrState) {
    state.transcript = None;
    state.dual_result = None;
    state.align_result = None;
    state.copied = false;
    state.error = None;
}

/// Starts recording the microphone; the meter follows it.
pub fn start_recording() {
    if asr().with(|state| state.recording) {
        return;
    }
    runner::root_spawn(async move {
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
    });
}

/// Stops the recording and transcribes it.
pub fn stop_recording() {
    let Some(recorder) = global::<Microphone>().with(|microphone| microphone.0.borrow_mut().take())
    else {
        asr().update(|state| state.recording = false);
        return;
    };
    runner::root_spawn(async move {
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
                let _ = transcribe();
            }
            Err(error) => asr().update(|state| {
                state.recording = false;
                state.error = Some(error);
            }),
        }
    });
}

/// Transcribes the audio at hand in the mode chosen. `false` when there is
/// nothing to transcribe, a transcription runs already, or placing a script
/// has none.
#[must_use]
pub fn transcribe() -> bool {
    let prepared = asr().with(|state| {
        if state.busy {
            return None;
        }
        if state.mode == AsrMode::Align && state.script.trim().is_empty() {
            return None;
        }
        state.audio.as_ref().map(|audio| {
            (
                audio.clone(),
                (!state.language.trim().is_empty()).then(|| state.language.trim().to_owned()),
                state.mode,
                state.style,
                state.script.trim().to_owned(),
            )
        })
    });
    let Some((audio, language, mode, style, script)) = prepared else {
        return false;
    };
    asr().update(|state| {
        state.busy = true;
        clear_results(state);
    });
    runner::root_spawn(async move {
        let outcome = match mode {
            AsrMode::Dual => {
                api::speech::transcribe_dual(&audio.name, &audio.bytes, language.as_deref())
                    .await
                    .map(Outcome::Dual)
            }
            AsrMode::Transcribe => {
                api::speech::transcribe(&audio.name, &audio.bytes, language.as_deref(), style)
                    .await
                    .map(Outcome::Single)
            }
            AsrMode::Align => {
                api::speech::align(&audio.name, &audio.bytes, &script, language.as_deref())
                    .await
                    .map(Outcome::Align)
            }
        };
        asr().update(|state| state.busy = false);
        match outcome {
            Ok(Outcome::Single(transcript)) => {
                asr().update(|state| state.transcript = Some(transcript));
                load_history().await;
            }
            Ok(Outcome::Dual(dual_result)) => {
                asr().update(|state| state.dual_result = Some(dual_result));
                load_history().await;
            }
            Ok(Outcome::Align(align_result)) => {
                asr().update(|state| state.align_result = Some(align_result));
                load_history().await;
            }
            Err(error) => asr().update(|state| state.error = Some(error.to_string())),
        }
    });
    true
}

enum Outcome {
    Single(Transcript),
    Dual(DualTranscript),
    Align(AlignResult),
}

/// Loads a history entry's result back into the page.
pub fn load_history_item(id: &str) {
    let id = id.to_owned();
    runner::root_spawn(async move {
        match api::speech::artifact(&id).await {
            Ok(bytes) => match parse_history_payload(&bytes) {
                Some(outcome) => asr().update(|state| {
                    clear_results(state);
                    match outcome {
                        Outcome::Single(transcript) => {
                            state.mode = AsrMode::Transcribe;
                            state.transcript = Some(transcript);
                        }
                        Outcome::Dual(dual) => {
                            state.mode = AsrMode::Dual;
                            state.dual_result = Some(dual);
                        }
                        Outcome::Align(align) => {
                            state.mode = AsrMode::Align;
                            state.align_result = Some(align);
                        }
                    }
                }),
                None => asr().update(|state| {
                    state.error = Some("The history entry holds no transcription.".to_owned());
                }),
            },
            Err(error) => asr().update(|state| state.error = Some(error.to_string())),
        }
    });
}

/// Reads a history artifact: `{"kind":"dual","result": …}`, `{"kind":"align",
/// "result": …}`, or the transcription itself.
fn parse_history_payload(bytes: &[u8]) -> Option<Outcome> {
    let value: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let kind = value.get("kind").and_then(serde_json::Value::as_str);
    let result = value.get("result").cloned();
    match kind {
        Some("dual") => result
            .and_then(|result| serde_json::from_value::<DualTranscript>(result).ok())
            .map(Outcome::Dual),
        Some("align") => result
            .and_then(|result| serde_json::from_value::<AlignResult>(result).ok())
            .map(Outcome::Align),
        _ => serde_json::from_value::<Transcript>(value)
            .ok()
            .map(Outcome::Single),
    }
}

/// Deletes a history entry on the server, and from the list.
pub fn delete_history_item(id: &str) {
    let id = id.to_owned();
    runner::root_spawn(async move {
        match api::speech::delete_artifact(&id).await {
            Ok(()) => load_history().await,
            Err(error) => asr().update(|state| state.error = Some(error.to_string())),
        }
    });
}

/// Copies the result's text to the clipboard.
pub fn copy_result() {
    let Some(text) = asr().with(AsrState::result_text) else {
        return;
    };
    runner::root_spawn(async move {
        let _ = set_clipboard_text(text).await;
        asr().update(|state| state.copied = true);
    });
}

async fn read(path: std::path::PathBuf) -> Vec<u8> {
    tokio::fs::read(path).await.unwrap_or_default()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn test_should_read_each_kind_of_history_payload() {
        let dual =
            parse_history_payload(br#"{"kind":"dual","result":{"verbatim":"um hi","clean":"hi"}}"#);
        assert!(matches!(dual, Some(Outcome::Dual(result)) if result.clean == "hi"));
        let align = parse_history_payload(
            br#"{"kind":"align","result":{"text":"hi","words":[{"text":"hi","start":0.0,"end":0.2}]}}"#,
        );
        assert!(matches!(align, Some(Outcome::Align(result)) if result.words.len() == 1));
        let single =
            parse_history_payload(br#"{"kind":"transcribe","text":"hi there","words":[]}"#);
        assert!(matches!(single, Some(Outcome::Single(result)) if result.text == "hi there"));
        assert!(parse_history_payload(b"not json").is_none());
    }

    #[test]
    fn test_should_name_the_text_a_copy_takes() {
        let state = AsrState {
            dual_result: Some(DualTranscript {
                verbatim: "um hi".to_owned(),
                clean: "hi".to_owned(),
                ..DualTranscript::default()
            }),
            ..AsrState::default()
        };
        assert_eq!(state.result_text().as_deref(), Some("hi"));
        assert!(state.has_result());
        let state = AsrState {
            align_result: Some(AlignResult {
                text: "placed".to_owned(),
                ..AlignResult::default()
            }),
            ..AsrState::default()
        };
        assert_eq!(state.result_text().as_deref(), Some("placed"));
        assert!(AsrState::default().result_text().is_none());
    }
}
