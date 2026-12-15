//! Speech synthesis: what to say and how, the clips made (the server's
//! history of them, and the latest), and playing them.

use nsh_core::{
    file_dialog::{FileFilter, SaveDialog},
    prelude::*,
};

use crate::{
    api::{
        self,
        speech::{HistoryEntry, SpeechRequest, TtsEngine, artifact_url, base64},
    },
    audio::playback,
};

/// A clip: what the server kept, or what this device wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clip {
    /// Its id (the artifact's, or the temporary file's).
    pub id: String,
    /// What it says, as a title.
    pub title: String,
    /// How long it is, when known.
    pub duration_ms: Option<u64>,
    /// When it was made, in Unix seconds.
    pub created_at: u64,
    /// Where it lives.
    pub source: ClipSource,
}

/// Where a clip lives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipSource {
    /// The server's artifact, by id.
    Artifact(String),
    /// A file this device wrote.
    File(std::path::PathBuf),
}

impl Clip {
    /// The URL the player takes.
    #[must_use]
    pub fn url(&self) -> String {
        match &self.source {
            ClipSource::Artifact(artifact_id) => artifact_url(artifact_id),
            ClipSource::File(path) => format!("file://{}", path.display()),
        }
    }

    /// The artifact's id, when the server kept the clip.
    #[must_use]
    pub fn artifact_id(&self) -> Option<&str> {
        match &self.source {
            ClipSource::Artifact(artifact_id) => Some(artifact_id),
            ClipSource::File(_) => None,
        }
    }
}

impl From<HistoryEntry> for Clip {
    fn from(entry: HistoryEntry) -> Self {
        Self {
            id: entry.id.clone(),
            title: entry.title,
            duration_ms: None,
            created_at: entry.created_at_unix_s,
            source: ClipSource::Artifact(entry.id),
        }
    }
}

/// A reference clip to clone a voice from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenceAudio {
    /// The file's name.
    pub name: String,
    /// Its bytes, as base64 for the request.
    pub base64: String,
}

/// The Speech page.
#[derive(Debug, Clone, PartialEq)]
pub struct SpeechState {
    /// The engine.
    pub engine: TtsEngine,
    /// The voice: a preset's name, or a `.itts_voice` profile.
    pub voice: String,
    /// How to say it, in words.
    pub instruct: String,
    /// The speaking rate.
    pub speed: f32,
    /// The language (`en`, `zh`), for `IndexTTS`.
    pub language: String,
    /// What to say.
    pub text: String,
    /// A clip to clone the voice from.
    pub ref_audio: Option<ReferenceAudio>,
    /// Whether a synthesis runs.
    pub busy: bool,
    /// Why the last one failed.
    pub error: Option<String>,
    /// The clips, newest first.
    pub clips: Vec<Clip>,
    /// The one made last.
    pub latest: Option<Clip>,
}

impl Default for SpeechState {
    fn default() -> Self {
        Self {
            engine: TtsEngine::default(),
            voice: String::new(),
            instruct: String::new(),
            speed: 1.0,
            language: "en".to_owned(),
            text: String::new(),
            ref_audio: None,
            busy: false,
            error: None,
            clips: Vec::new(),
            latest: None,
        }
    }
}

/// The Speech page's state.
#[must_use]
pub fn speech() -> Signal<SpeechState> {
    global()
}

/// Changes the state with `change`.
pub fn update(change: impl FnOnce(&mut SpeechState) + 'static) {
    speech().update(|state| change(state));
}

/// Reads the clips the server kept.
pub async fn load_clips() {
    match api::speech::history("tts", 50).await {
        Ok(entries) => {
            speech().update(|state| state.clips = entries.into_iter().map(Clip::from).collect());
        }
        Err(error) => log::debug!("speech history: {error}"),
    }
}

/// Picks a reference clip for `IndexTTS`.
pub fn pick_reference_audio() {
    drop(spawn(async move {
        let filter = FileFilter::new("Audio", ["wav", "mp3", "m4a", "flac", "ogg"]);
        let picked = pick_paths(nsh_core::file_dialog::OpenDialog::files().filter(filter)).await;
        let Some(path) = picked
            .unwrap_or_else(|error| {
                log::warn!("reference audio: {error}");
                None
            })
            .and_then(|paths| paths.into_iter().next())
        else {
            return;
        };
        let bytes = read_bytes(path.clone()).await;
        speech().update(|state| {
            state.ref_audio = Some(ReferenceAudio {
                name: path.file_name().map_or_else(
                    || "clip".to_owned(),
                    |name| name.to_string_lossy().into_owned(),
                ),
                base64: base64(&bytes),
            });
        });
    }));
}

/// Says the text with the engine and the voice chosen, plays the clip, and
/// adds it to the list. `false` when there is nothing to say or a synthesis
/// runs already.
#[must_use]
pub fn generate() -> bool {
    let request = speech().with(|state| {
        if state.busy || state.text.trim().is_empty() {
            return None;
        }
        Some(SpeechRequest {
            model: state.engine.id().to_owned(),
            input: state.text.trim().to_owned(),
            voice: (!state.voice.trim().is_empty()).then(|| state.voice.trim().to_owned()),
            instruct: (!state.instruct.trim().is_empty()).then(|| state.instruct.trim().to_owned()),
            speed: state.speed,
            ref_audio_base64: state.ref_audio.as_ref().map(|audio| audio.base64.clone()),
            language: (state.engine == TtsEngine::IndexTts).then(|| state.language.clone()),
            seed: None,
            save_artifact: true,
        })
    });
    let Some(request) = request else {
        return false;
    };
    speech().update(|state| {
        state.busy = true;
        state.error = None;
    });
    let title: String = request.input.chars().take(60).collect();
    drop(spawn(async move {
        let outcome = api::speech::synthesize(&request).await;
        speech().update(|state| state.busy = false);
        match outcome {
            Ok(synthesized) => {
                let clip = clip_of(&title, &synthesized).await;
                playback::play(&clip.id, &clip.url(), None);
                speech().update(|state| {
                    state.clips.insert(0, clip.clone());
                    state.latest = Some(clip);
                });
                load_clips().await;
            }
            Err(error) => speech().update(|state| state.error = Some(error.to_string())),
        }
    }));
    true
}

/// The clip a synthesis made: the server's artifact when it kept one, else a
/// file this device wrote.
async fn clip_of(title: &str, synthesized: &api::speech::Synthesized) -> Clip {
    let created_at = api::dto::unix_millis() / 1000;
    if let Some(artifact_id) = synthesized.artifact_id.as_deref() {
        return Clip {
            id: artifact_id.to_owned(),
            title: title.to_owned(),
            duration_ms: synthesized.duration_ms,
            created_at,
            source: ClipSource::Artifact(artifact_id.to_owned()),
        };
    }
    let name = format!("tensa-studio-{}.wav", api::dto::make_id("clip"));
    let path = std::env::temp_dir().join(&name);
    let written = write_bytes(path.clone(), synthesized.bytes.clone()).await;
    if let Err(error) = written {
        log::warn!("could not keep the clip: {error}");
    }
    Clip {
        id: api::dto::make_id("clip"),
        title: title.to_owned(),
        duration_ms: synthesized.duration_ms,
        created_at,
        source: ClipSource::File(path),
    }
}

/// Plays or stops a clip.
pub fn toggle(clip: &Clip) {
    playback::toggle(&clip.id, &clip.url());
}

/// Saves the latest clip where the user chooses.
pub fn save_latest() {
    let Some(clip) = speech().with(|state| state.latest.clone()) else {
        return;
    };
    let file_name = format!("{}.wav", sanitize(&clip.title));
    drop(spawn(async move {
        let dialog = SaveDialog::new()
            .file_name(file_name)
            .filter(FileFilter::new("WAV", ["wav"]))
            .title("Save the clip");
        let Some(path) = pick_save_path(dialog).await.unwrap_or_else(|error| {
            log::warn!("save clip: {error}");
            None
        }) else {
            return;
        };
        let bytes = if let Some(artifact_id) = clip.artifact_id() {
            match api::speech::artifact(artifact_id).await {
                Ok(bytes) => bytes,
                Err(error) => {
                    speech().update(|state| state.error = Some(error.to_string()));
                    return;
                }
            }
        } else {
            let ClipSource::File(path) = &clip.source else {
                return;
            };
            read_bytes(path.clone()).await
        };
        if let Err(error) = write_bytes(path, bytes).await {
            speech().update(|state| state.error = Some(error));
        }
    }));
}

async fn read_bytes(path: std::path::PathBuf) -> Vec<u8> {
    tokio::fs::read(path).await.unwrap_or_default()
}

async fn write_bytes(path: std::path::PathBuf, bytes: Vec<u8>) -> Result<(), String> {
    tokio::fs::write(path, bytes)
        .await
        .map_err(|error| error.to_string())
}

/// A file name's worth of a title: letters and digits, everything else a
/// dash, runs of dashes one, none at the ends.
#[must_use]
pub fn sanitize(title: &str) -> String {
    let mut name = String::new();
    for c in title.chars().take(40) {
        if c.is_ascii_alphanumeric() {
            name.push(c);
        } else if !name.ends_with('-') {
            name.push('-');
        }
    }
    name.trim_matches('-').to_owned()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn test_should_make_a_clip_of_a_history_entry() {
        let clip: Clip = HistoryEntry {
            id: "art-1".to_owned(),
            capability: "tts".to_owned(),
            model_id: "voxcpm2-8bit".to_owned(),
            mime_type: "audio/wav".to_owned(),
            extension: "wav".to_owned(),
            size_bytes: 10,
            title: "Hello".to_owned(),
            created_at_unix_s: 5,
        }
        .into();
        // The URL is read off the engine (it names the server); the source is
        // what a test can see.
        assert_eq!(clip.artifact_id(), Some("art-1"));
        assert_eq!(clip.source, ClipSource::Artifact("art-1".to_owned()));
    }

    #[test]
    fn test_should_name_a_clip_file_after_its_title() {
        assert_eq!(sanitize("Hello, world! (v2)"), "Hello-world-v2");
        assert_eq!(sanitize("   "), "");
        assert_eq!(sanitize("--already--dashed--"), "already-dashed");
    }
}
