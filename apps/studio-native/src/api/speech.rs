//! Speech and hearing: `/v1/audio/speech` (`VoxCPM` and `IndexTTS`) and
//! `/v1/audio/transcriptions` with `/v1/audio/transcribe/dual` (Cohere
//! Transcribe), plus the history of what they made.

use base64::Engine;
use futures_util::StreamExt;
use nsh_core::prelude::{HttpRequest, HttpResponse, background, fetch};
use serde::{Deserialize, Serialize};

use super::{
    client::{self, ApiError, ApiResult},
    encode_path,
    multipart::{Multipart, audio_content_type},
};
use crate::store;

/// The TTS engines the server serves, by model id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TtsEngine {
    /// `VoxCPM2`: fast, a voice from a preset or a reference clip.
    #[default]
    VoxCpm,
    /// `IndexTTS` 2.5: expressive, a voice from a reference clip.
    IndexTts,
}

impl TtsEngine {
    /// Every engine, as the settings list them.
    pub const ALL: [TtsEngine; 2] = [TtsEngine::VoxCpm, TtsEngine::IndexTts];

    /// The model id a request names.
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            TtsEngine::VoxCpm => "voxcpm2-8bit",
            TtsEngine::IndexTts => "indextts-2.5",
        }
    }

    /// The word the settings show.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            TtsEngine::VoxCpm => "VoxCPM2",
            TtsEngine::IndexTts => "IndexTTS 2.5",
        }
    }
}

/// The body of `POST /v1/audio/speech`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeechRequest {
    /// The engine's model id.
    pub model: String,
    /// What to say.
    pub input: String,
    /// The voice (a saved clone's name, or an `.itts_voice` profile).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice: Option<String>,
    /// A built-in `VoxCPM` voice-design preset's id.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    /// How to say it, in words (`warm radio host`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instruct: Option<String>,
    /// The speaking rate.
    pub speed: f32,
    /// Pitch shift in semitones (`-6.0..=+6.0`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pitch_semitones: Option<f32>,
    /// Whether the pitch is kept when the rate is not 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preserve_pitch: Option<bool>,
    /// The CFM guidance scale (`0.5..=6.0`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cfg_value: Option<f32>,
    /// The CFM ODE steps (`1..=50`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inference_timesteps: Option<usize>,
    /// The sampling temperature.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f32>,
    /// Streaming chunk patches (`1..=8`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stream_chunk_patches: Option<usize>,
    /// The most audio patches per chunk.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<usize>,
    /// The weighted length of a chunk.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chunk_max_units: Option<usize>,
    /// Whether punctuation splits the text into chunks.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_chunk: Option<bool>,
    /// Whether CFG-Zero* projection scaling is on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub use_cfg_zero_star: Option<bool>,
    /// Whether silence is trimmed from a reference clip.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trim_silence_vad: Option<bool>,
    /// A reference clip to clone the voice from, as base64.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ref_audio_base64: Option<String>,
    /// The language (`en`, `zh`), for `IndexTTS`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// The emotion vector (`happy:0.6,calm:0.2`), for `IndexTTS`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub emo: Option<String>,
    /// The 8-class emotion vector (`happy, angry, sad, afraid, disgusted,
    /// melancholic, surprised, calm`), for `IndexTTS`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub emo_vector: Option<[f32; 8]>,
    /// A clip whose emotion the voice copies, for `IndexTTS`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub emo_audio_base64: Option<String>,
    /// How strongly the emotion vector applies (`0.0..=2.0`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub emo_alpha: Option<f32>,
    /// The top-k of the language model, for `IndexTTS`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub top_k: Option<u32>,
    /// The pause between paragraphs, in milliseconds, for `IndexTTS`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paragraph_pause_ms: Option<u32>,
    /// The sample rate (`22050` or `48000`), for `IndexTTS`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sample_rate: Option<u32>,
    /// Whether the voice carries over between sentences, for `IndexTTS`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub continuity: Option<bool>,
    /// Whether the language model samples greedily, for `IndexTTS`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub greedy: Option<bool>,
    /// A seed for a reproducible clip.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seed: Option<u64>,
    /// Whether the server keeps the clip as an artifact (what plays it later).
    pub save_artifact: bool,
}

/// A built-in `VoxCPM` voice-design preset (`GET /v1/audio/voices`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoicePreset {
    /// Its id, as a request names it.
    pub id: String,
    /// The name shown.
    pub label: String,
    /// Its group.
    #[serde(default)]
    pub category: String,
    /// How it sounds, in words.
    #[serde(default)]
    pub instruct: String,
    /// What it is good at saying.
    #[serde(default)]
    pub sample_text: String,
}

/// A cloned voice the server keeps.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedVoice {
    /// Its name, as a request names it.
    pub name: String,
    /// What it is.
    #[serde(default)]
    pub description: Option<String>,
    /// How it sounds, in words.
    #[serde(default)]
    pub instruct: Option<String>,
    /// Whether the server has a reference clip for it.
    #[serde(default)]
    pub has_ref_audio: bool,
    /// How long its reference clip is.
    #[serde(default)]
    pub duration_secs: Option<f64>,
}

/// An `IndexTTS` voice the server serves.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexTtsVoice {
    /// Its id, as a request names it.
    pub id: String,
    /// How long its reference clip is.
    #[serde(default)]
    pub duration_secs: Option<f64>,
}

/// The voices the server has: built-in presets, saved clones and `IndexTTS`
/// voices (`GET /v1/audio/voices`).
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Voices {
    /// The built-in `VoxCPM` voice-design presets.
    pub presets: Vec<VoicePreset>,
    /// The cloned voices saved on the server.
    pub voices: Vec<SavedVoice>,
    /// The `IndexTTS` voices.
    pub indextts_voices: Vec<IndexTtsVoice>,
}

/// How a transcription writes: every word as said, or without the fillers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TranscriptStyle {
    /// Every word, fillers and all.
    #[default]
    Verbatim,
    /// Without the fillers and false starts.
    Clean,
}

impl TranscriptStyle {
    /// Every style, in the order the choice shows them.
    pub const ALL: [TranscriptStyle; 2] = [TranscriptStyle::Verbatim, TranscriptStyle::Clean];

    /// The word the choice shows.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            TranscriptStyle::Verbatim => "Verbatim",
            TranscriptStyle::Clean => "Clean",
        }
    }

    /// What the request names it by.
    #[must_use]
    pub fn mode(self) -> &'static str {
        match self {
            TranscriptStyle::Verbatim => "verbatim",
            TranscriptStyle::Clean => "clean",
        }
    }
}

/// What `/v1/audio/speech` answered: the audio, and what the server kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Synthesized {
    /// The audio bytes (`audio/wav` unless asked otherwise).
    pub bytes: Vec<u8>,
    /// The artifact the server saved the clip as, when it did.
    pub artifact_id: Option<String>,
    /// The sample rate, from the headers.
    pub sample_rate: Option<u32>,
    /// How long the audio is, from the headers.
    pub duration_ms: Option<u64>,
    /// How long the synthesis took, from the headers.
    pub elapsed_ms: Option<u64>,
}

/// A word and when it was said.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WordTimestamp {
    /// The word.
    pub text: String,
    /// When it began, in seconds.
    pub start: f64,
    /// When it ended, in seconds.
    pub end: f64,
}

/// What a transcription cost (`snake_case` as the server writes it, camelCase
/// as some clients read it).
#[derive(Debug, Clone, Copy, PartialEq, Default, Deserialize)]
#[serde(default)]
pub struct TranscriptMetrics {
    /// How long the audio is.
    #[serde(alias = "audioDurationS")]
    pub audio_duration_s: Option<f64>,
    /// The encoder's time.
    #[serde(alias = "encoderMs")]
    pub encoder_ms: Option<f64>,
    /// The decoder's time.
    #[serde(alias = "decoderMs")]
    pub decoder_ms: Option<f64>,
    /// The alignment's time.
    #[serde(alias = "alignMs")]
    pub align_ms: Option<f64>,
    /// Everything's time.
    #[serde(alias = "totalMs")]
    pub total_ms: Option<f64>,
    /// The audio's length over the time taken (over 1: faster than real time).
    #[serde(alias = "realtimeFactor")]
    pub realtime_factor: Option<f64>,
}

/// `POST /v1/audio/transcriptions` as `verbose_json`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Transcript {
    /// What was said.
    pub text: String,
    /// The language heard.
    #[serde(default)]
    pub language: Option<String>,
    /// How long the audio is, in seconds.
    #[serde(default)]
    pub duration: Option<f64>,
    /// The words with their times.
    #[serde(default)]
    pub words: Vec<WordTimestamp>,
    /// What it cost.
    #[serde(default)]
    pub metrics: Option<TranscriptMetrics>,
}

/// A filler (`um`, `uh`) the dual transcription left out of the clean text.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FillerSpan {
    /// The filler.
    pub text: String,
    /// When it began, in seconds.
    #[serde(default)]
    pub start: Option<f64>,
    /// When it ended, in seconds.
    #[serde(default)]
    pub end: Option<f64>,
}

/// `POST /v1/audio/transcribe/dual`: the words as said, and as written.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(default)]
pub struct DualTranscript {
    /// Every word and filler as said.
    pub verbatim: String,
    /// The text without the fillers.
    pub clean: String,
    /// The words with their times.
    pub words: Vec<WordTimestamp>,
    /// The fillers, with their times.
    pub fillers: Vec<FillerSpan>,
    /// The word-by-word comparison of the two texts.
    pub diff: Vec<DiffSegment>,
    /// Why the two texts may not line up, when they may not.
    pub alignment_warning: Option<String>,
    /// What it cost.
    pub metrics: Option<TranscriptMetrics>,
}

/// One piece of the comparison between the said and the written text.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct DiffSegment {
    /// What became of it: `keep`, `removed` or `inserted`.
    #[serde(default)]
    pub kind: String,
    /// The text.
    #[serde(default)]
    pub text: String,
}

/// `POST /v1/audio/align`: the reference text placed on the audio.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(default)]
pub struct AlignResult {
    /// The reference text.
    pub text: String,
    /// The words with their times.
    pub words: Vec<WordTimestamp>,
    /// The words that could not be placed.
    pub unaligned_words: Vec<String>,
    /// Why the alignment may not be trusted, when it may not.
    pub alignment_warning: Option<String>,
    /// What it cost.
    pub metrics: Option<TranscriptMetrics>,
}

/// One entry of `GET /v1/history`: something a model made and the server kept.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    /// The artifact's id.
    pub id: String,
    /// What made it (`tts`, `music`, `video`, `svg`).
    #[serde(default)]
    pub capability: String,
    /// The model.
    #[serde(default)]
    pub model_id: String,
    /// The file's type.
    #[serde(default)]
    pub mime_type: String,
    /// The file's extension.
    #[serde(default)]
    pub extension: String,
    /// The file's size.
    #[serde(default)]
    pub size_bytes: u64,
    /// Its title (the prompt's start).
    #[serde(default)]
    pub title: String,
    /// When it was made, in Unix seconds.
    #[serde(default)]
    pub created_at_unix_s: u64,
    /// What the model wrote down about it (a video's size, seed and stages).
    #[serde(default)]
    pub metadata: serde_json::Value,
}

#[derive(Debug, Deserialize)]
struct HistoryResponse {
    #[serde(default)]
    items: Vec<HistoryEntry>,
}

/// The URL an artifact is served at; the audio players take it.
#[must_use]
pub fn artifact_url(id: &str) -> String {
    store::url(&format!("/v1/artifacts/{}", encode_path(id)))
}

/// Says `request` with the engine it names.
///
/// # Errors
///
/// [`ApiError::Network`] when the server cannot be reached, [`ApiError::Http`]
/// when it refuses (the model is not available), [`ApiError::Decode`] never,
/// as the audio is bytes.
pub async fn synthesize(request: &SpeechRequest) -> ApiResult<Synthesized> {
    let body = serde_json::to_vec(request).map_err(|error| ApiError::Encode(error.to_string()))?;
    let response = send(client::request("POST", "/v1/audio/speech").body(body)).await?;
    let header = |name: &str| response.header(name);
    let number = |name: &str| header(name).and_then(|value| value.parse::<u64>().ok());
    Ok(Synthesized {
        artifact_id: header("x-tensa-artifact-id").map(str::to_owned),
        sample_rate: header("x-audio-sample-rate").and_then(|value| value.parse::<u32>().ok()),
        duration_ms: number("x-tensa-duration-ms"),
        elapsed_ms: number("x-tensa-elapsed-ms"),
        bytes: response.body,
    })
}

/// The voices the server has: built-in presets, saved clones and `IndexTTS`
/// voices.
///
/// # Errors
///
/// As [`synthesize`].
pub async fn voices() -> ApiResult<Voices> {
    decode(&send(client::request("GET", "/v1/audio/voices")).await?)
}

/// Transcribes an audio file (`verbose_json`, with word times) in `style`.
///
/// # Errors
///
/// As [`synthesize`], and [`ApiError::Decode`] when the answer is not a
/// transcription.
pub async fn transcribe(
    file_name: &str,
    bytes: &[u8],
    language: Option<&str>,
    style: TranscriptStyle,
) -> ApiResult<Transcript> {
    let mut form = Multipart::new()
        .file("file", file_name, audio_content_type(file_name), bytes)
        .field("timestamps", "true")
        .field("response_format", "verbose_json")
        .field("mode", style.mode());
    if let Some(language) = language.filter(|language| !language.is_empty()) {
        form = form.field("language", language);
    }
    decode(&send(formed("/v1/audio/transcriptions", form)).await?)
}

/// Places a reference script on an audio file (`POST /v1/audio/align`): the
/// words' times without decoding.
///
/// # Errors
///
/// As [`transcribe`].
pub async fn align(
    file_name: &str,
    bytes: &[u8],
    script: &str,
    language: Option<&str>,
) -> ApiResult<AlignResult> {
    let mut form = Multipart::new()
        .file("file", file_name, audio_content_type(file_name), bytes)
        .field("text", script);
    if let Some(language) = language.filter(|language| !language.is_empty()) {
        form = form.field("language", language);
    }
    let response = send(formed("/v1/audio/align", form)).await?;
    let text = response.text();
    serde_json::from_str::<AlignResult>(&text)
        .or_else(|_| {
            serde_json::from_str::<serde_json::Value>(&text)?
                .get("result")
                .cloned()
                .ok_or(serde_json::Error::io(std::io::Error::other("no result")))
                .and_then(serde_json::from_value)
        })
        .map_err(|error| ApiError::Decode(error.to_string()))
}

/// Transcribes an audio file twice at once: as said and as written.
///
/// # Errors
///
/// As [`transcribe`].
pub async fn transcribe_dual(
    file_name: &str,
    bytes: &[u8],
    language: Option<&str>,
) -> ApiResult<DualTranscript> {
    let mut form = Multipart::new()
        .file("file", file_name, audio_content_type(file_name), bytes)
        .field("timestamps", "true");
    if let Some(language) = language.filter(|language| !language.is_empty()) {
        form = form.field("language", language);
    }
    let response = send(formed("/v1/audio/transcribe/dual", form)).await?;
    // The server names the result under `result` in its history entry; the
    // answer itself is the result, with a `kind`.
    let text = response.text();
    serde_json::from_str::<DualTranscript>(&text)
        .or_else(|_| {
            serde_json::from_str::<serde_json::Value>(&text)?
                .get("result")
                .cloned()
                .ok_or(serde_json::Error::io(std::io::Error::other("no result")))
                .and_then(serde_json::from_value)
        })
        .map_err(|error| ApiError::Decode(error.to_string()))
}

/// What the server kept of a capability's work, newest first.
///
/// # Errors
///
/// As [`synthesize`].
pub async fn history(capability: &str, limit: usize) -> ApiResult<Vec<HistoryEntry>> {
    let path = format!(
        "/v1/history?capability={}&limit={limit}",
        encode_path(capability)
    );
    decode::<HistoryResponse>(&send(client::request("GET", &path)).await?)
        .map(|response| response.items)
}

/// An artifact's bytes, to save them somewhere.
///
/// # Errors
///
/// As [`synthesize`].
pub async fn artifact(id: &str) -> ApiResult<Vec<u8>> {
    let path = format!("/v1/artifacts/{}", encode_path(id));
    Ok(send(client::request("GET", &path)).await?.body)
}

/// `GET /v1/artifacts/{id}/meta`: what the server wrote down with one artifact.
///
/// # Errors
///
/// As [`health`].
pub async fn artifact_meta(id: &str) -> ApiResult<HistoryEntry> {
    client::get(&format!("/v1/artifacts/{}/meta", encode_path(id))).await
}

/// Deletes an artifact (and its history entry).
///
/// # Errors
///
/// As [`synthesize`]; a `404` counts as done.
pub async fn delete_artifact(id: &str) -> ApiResult<()> {
    let request = HttpRequest::new("DELETE", artifact_url(id));
    let request = store::auth_headers()
        .into_iter()
        .fold(request, |request, (name, value)| {
            request.header(name, value)
        });
    match fetch(request).await.map_err(ApiError::Network) {
        Ok(response) if response.ok() || response.status() == 404 => Ok(()),
        Ok(response) => Err(ApiError::Http {
            status: response.status(),
            body: response.text().chars().take(500).collect(),
        }),
        Err(error) => Err(error),
    }
}

fn formed(path: &str, form: Multipart) -> HttpRequest {
    let (content_type, body) = form.finish();
    let mut request = HttpRequest::post(store::url(path), body);
    for (name, value) in store::auth_headers() {
        if !name.eq_ignore_ascii_case("content-type") {
            request = request.header(name, value);
        }
    }
    request.header("Content-Type", content_type)
}

async fn send(request: HttpRequest) -> ApiResult<nsh_core::prelude::HttpResponse> {
    let response = fetch(request).await.map_err(ApiError::Network)?;
    if response.ok() {
        return Ok(response);
    }
    let body: String = response.text().chars().take(500).collect();
    Err(ApiError::Http {
        status: response.status(),
        body,
    })
}

fn decode<T: serde::de::DeserializeOwned>(response: &HttpResponse) -> ApiResult<T> {
    serde_json::from_slice(&response.body).map_err(|error| ApiError::Decode(error.to_string()))
}

/// `bytes` as the base64 the speech request takes a reference clip in.
#[must_use]
pub fn base64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn test_should_write_the_speech_request_without_what_is_absent() {
        let request = SpeechRequest {
            model: "voxcpm2-8bit".to_owned(),
            input: "Hi".to_owned(),
            voice: None,
            preset: Some("warm-host".to_owned()),
            instruct: Some("warm".to_owned()),
            speed: 1.0,
            pitch_semitones: Some(-2.0),
            preserve_pitch: Some(true),
            cfg_value: Some(2.0),
            inference_timesteps: Some(15),
            temperature: None,
            stream_chunk_patches: None,
            max_tokens: None,
            chunk_max_units: None,
            auto_chunk: Some(true),
            use_cfg_zero_star: Some(true),
            trim_silence_vad: Some(true),
            ref_audio_base64: None,
            language: None,
            emo: None,
            emo_vector: None,
            emo_audio_base64: None,
            emo_alpha: None,
            top_k: None,
            paragraph_pause_ms: None,
            sample_rate: None,
            continuity: None,
            greedy: None,
            seed: None,
            save_artifact: true,
        };
        let json = serde_json::to_string(&request).unwrap();
        assert!(json.contains("\"instruct\":\"warm\""));
        assert!(json.contains("\"preset\":\"warm-host\""));
        assert!(json.contains("\"pitchSemitones\":-2.0"));
        assert!(json.contains("\"inferenceTimesteps\":15"));
        assert!(json.contains("\"cfgValue\":2.0"));
        assert!(!json.contains("voice"));
        assert!(!json.contains("refAudioBase64"));
        assert!(!json.contains("temperature"));
        assert!(json.contains("\"saveArtifact\":true"));
    }

    #[test]
    fn test_should_read_the_serve_metrics_and_the_voice_lists() {
        let metrics: TranscriptMetrics = serde_json::from_str(
            r#"{"audio_duration_s":3.4,"encoder_ms":20.0,"align_ms":5.0,"total_ms":38.2,"realtime_factor":89.0}"#,
        )
        .unwrap();
        assert_eq!(metrics.audio_duration_s, Some(3.4));
        assert_eq!(metrics.align_ms, Some(5.0));
        let camel: TranscriptMetrics =
            serde_json::from_str(r#"{"audioDurationS":1.5,"totalMs":10.0}"#).unwrap();
        assert_eq!(camel.audio_duration_s, Some(1.5));
        assert_eq!(camel.total_ms, Some(10.0));
        let dual: DualTranscript = serde_json::from_str(
            r#"{"verbatim":"um hi","clean":"hi","alignment_warning":"bad","metrics":{"total_ms":4.0}}"#,
        )
        .unwrap();
        assert_eq!(dual.alignment_warning.as_deref(), Some("bad"));
        assert_eq!(dual.metrics.and_then(|m| m.total_ms), Some(4.0));
        let voices: Voices = serde_json::from_str(
            r#"{"presets":[{"id":"p","label":"Preset","instruct":"warm"}],"voices":[{"name":"mine","hasRefAudio":true}],"indexttsVoices":[{"id":"v1","durationSecs":2.0}]}"#,
        )
        .unwrap();
        assert_eq!(voices.presets.len(), 1);
        assert_eq!(voices.voices[0].name, "mine");
        assert_eq!(voices.indextts_voices[0].id, "v1");
    }

    #[test]
    fn test_should_read_a_dual_transcript_with_or_without_its_wrapper() {
        let plain = r#"{"verbatim":"um hi","clean":"hi","words":[],"fillers":[{"text":"um","start":0.0,"end":0.3}]}"#;
        let direct: DualTranscript = serde_json::from_str(plain).unwrap();
        assert_eq!(direct.clean, "hi");
        assert_eq!(direct.fillers.len(), 1);
        let wrapped = r#"{"kind":"dual","result":{"verbatim":"um hi","clean":"hi"}}"#;
        let value: serde_json::Value = serde_json::from_str(wrapped).unwrap();
        let result: DualTranscript = serde_json::from_value(value["result"].clone()).unwrap();
        assert_eq!(result.verbatim, "um hi");
    }
}

/// One thing a streaming synthesis sends: its headers before the audio, then
/// the audio as it is made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StreamItem {
    /// The headers of the answer: the sample rate and what the server kept.
    Started {
        /// The sample rate of the PCM that follows.
        sample_rate: u32,
        /// The artifact the server kept the clip as, when it did.
        artifact_id: Option<String>,
        /// How long the audio is, when the header says.
        duration_ms: Option<u64>,
        /// How long the synthesis took, when the header says.
        elapsed_ms: Option<u64>,
    },
    /// A piece of the clip: mono signed 16-bit little-endian PCM.
    Chunk(Vec<u8>),
    /// A sentence of a streaming `IndexTTS` synthesis: which of how many,
    /// and what it says.
    Utterance {
        /// Which sentence (from 1).
        index: usize,
        /// How many there are.
        total: usize,
        /// What it says.
        text: String,
    },
    /// Why the synthesis failed.
    Failed(String),
}

/// Says `request` with `stream: true`: the answer's headers, then the raw PCM
/// as it is made (`audio/pcm` at the sample rate the headers name).
///
/// The stream is read off the engine thread (on the runtime's tokio, as
/// [`super::sse_reqwest`] reads events); dropping the receiver ends the
/// request with it.
#[must_use]
pub fn stream_speech(request: &SpeechRequest) -> tokio::sync::mpsc::Receiver<StreamItem> {
    let (tx, rx) = tokio::sync::mpsc::channel(64);
    let body = match serde_json::to_vec(request) {
        Ok(body) => body,
        Err(error) => {
            let _ = tx.try_send(StreamItem::Failed(error.to_string()));
            return rx;
        }
    };
    let url = store::url("/v1/audio/speech");
    let headers = store::auth_headers();
    background(async move {
        let client = match reqwest::Client::builder()
            .connect_timeout(std::time::Duration::from_secs(10))
            .build()
        {
            Ok(client) => client,
            Err(error) => {
                let _ = tx.send(StreamItem::Failed(error.to_string())).await;
                return;
            }
        };
        let mut builder = client.post(&url);
        for (name, value) in &headers {
            builder = builder.header(name, value);
        }
        let response = match builder.body(body).send().await {
            Ok(response) => response,
            Err(error) => {
                let _ = tx.send(StreamItem::Failed(error.to_string())).await;
                return;
            }
        };
        let status = response.status();
        if !status.is_success() {
            let text = response.text().await.unwrap_or_default();
            let text: String = text.chars().take(500).collect();
            let _ = tx
                .send(StreamItem::Failed(format!(
                    "HTTP {}: {text}",
                    status.as_u16()
                )))
                .await;
            return;
        }
        let header = |name: &str| {
            response
                .headers()
                .get(name)
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned)
        };
        let number = |name: &str| header(name).and_then(|value| value.parse::<u64>().ok());
        let sample_rate = header("x-audio-sample-rate")
            .and_then(|value| value.parse::<u32>().ok())
            .unwrap_or(48_000);
        if tx
            .send(StreamItem::Started {
                sample_rate,
                artifact_id: header("x-tensa-artifact-id"),
                duration_ms: number("x-tensa-duration-ms"),
                elapsed_ms: number("x-tensa-elapsed-ms"),
            })
            .await
            .is_err()
        {
            return;
        }
        let mut chunks = response.bytes_stream();
        while let Some(chunk) = chunks.next().await {
            match chunk {
                Ok(bytes) => {
                    if tx.send(StreamItem::Chunk(bytes.to_vec())).await.is_err() {
                        return;
                    }
                }
                Err(error) => {
                    let _ = tx.send(StreamItem::Failed(error.to_string())).await;
                    return;
                }
            }
        }
    });
    rx
}

/// Saves a voice cloned from a reference clip (`POST /v1/audio/voices`).
///
/// # Errors
///
/// As [`synthesize`], and [`ApiError::Decode`] when the server refuses the
/// name or the clip.
pub async fn save_voice(
    name: &str,
    description: Option<&str>,
    instruct: Option<&str>,
    ref_audio_base64: &str,
    prompt_text: Option<&str>,
) -> ApiResult<()> {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct SaveVoice<'a> {
        name: &'a str,
        #[serde(skip_serializing_if = "Option::is_none")]
        description: Option<&'a str>,
        #[serde(skip_serializing_if = "Option::is_none")]
        instruct: Option<&'a str>,
        ref_audio_base64: &'a str,
        /// The same clip as a prompt for continuation, with what it says
        /// ("Ultimate Cloning"): passed when `prompt_text` is.
        #[serde(skip_serializing_if = "Option::is_none")]
        prompt_audio_base64: Option<&'a str>,
        #[serde(skip_serializing_if = "Option::is_none")]
        prompt_text: Option<&'a str>,
        trim_silence_vad: bool,
    }
    let prompt_text = prompt_text.filter(|value| !value.trim().is_empty());
    let body = client::json(&SaveVoice {
        name,
        description: description.filter(|value| !value.trim().is_empty()),
        instruct: instruct.filter(|value| !value.trim().is_empty()),
        ref_audio_base64,
        prompt_audio_base64: prompt_text.map(|_| ref_audio_base64),
        prompt_text,
        trim_silence_vad: true,
    })?;
    client::send_ok("POST", "/v1/audio/voices", &body).await
}

/// Deletes a saved voice (`DELETE /v1/audio/voices/{name}`).
///
/// # Errors
///
/// As [`synthesize`]; a `404` counts as done.
pub async fn delete_voice(name: &str) -> ApiResult<()> {
    let path = format!("/v1/audio/voices/{}", encode_path(name));
    let request = client::request("DELETE", &path);
    match fetch(request).await.map_err(ApiError::Network) {
        Ok(response) if response.ok() || response.status() == 404 => Ok(()),
        Ok(response) => Err(ApiError::Http {
            status: response.status(),
            body: response.text().chars().take(500).collect(),
        }),
        Err(error) => Err(error),
    }
}

/// Previews how a long text splits into chunks (`POST /v1/audio/chunk-preview`).
///
/// # Errors
///
/// As [`synthesize`].
pub async fn chunk_preview(text: &str, chunk_max_units: Option<usize>) -> ApiResult<Vec<String>> {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Preview<'a> {
        text: &'a str,
        #[serde(skip_serializing_if = "Option::is_none")]
        chunk_max_units: Option<usize>,
    }
    #[derive(Deserialize)]
    struct Chunks {
        #[serde(default)]
        chunks: Vec<String>,
    }
    let body = client::json(&Preview {
        text,
        chunk_max_units,
    })?;
    client::write::<Chunks>("POST", "/v1/audio/chunk-preview", &body)
        .await
        .map(|chunks| chunks.chunks)
}

// --- The voice-recording studio (LoRA dataset) --------------------------------

/// A dataset the recording studio keeps (`GET /v1/audio/datasets`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DatasetSummary {
    /// Its name.
    pub name: String,
    /// What it is for.
    #[serde(default)]
    pub description: Option<String>,
    /// How many clips it holds.
    #[serde(default)]
    pub total_clips: usize,
    /// How many of them are recorded.
    #[serde(default)]
    pub recorded_clips: usize,
    /// How long the recorded clips are, in seconds.
    #[serde(default)]
    pub recorded_duration_secs: f64,
}

/// What a recorded clip measured.
#[derive(Debug, Clone, Copy, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ClipAudioMetrics {
    /// How long the recording is.
    pub duration_secs: f64,
    /// Its sample rate.
    pub sample_rate: u32,
    /// Its loudest point, in dBFS.
    pub peak_dbfs: f32,
    /// Its average loudness, in dBFS.
    pub rms_dbfs: f32,
}

/// One clip of a dataset: what to say, and whether it is recorded.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DatasetClip {
    /// Its id.
    pub id: String,
    /// The delivery it is said in (`natural`, `podcast`, `energetic`, `calm`).
    pub style: String,
    /// What it says.
    pub text: String,
    /// Whether its audio is recorded.
    pub recorded: bool,
    /// What the audio measured, once recorded.
    pub metrics: Option<ClipAudioMetrics>,
}

/// A dataset with its clips (`GET /v1/audio/datasets/{name}`).
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DatasetRecord {
    /// Its name.
    pub name: String,
    /// What it is for.
    pub description: Option<String>,
    /// Its clips, in order.
    pub clips: Vec<DatasetClip>,
}

/// What exporting a dataset gave (`POST /v1/audio/datasets/{name}/export`).
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DatasetExport {
    /// Where the exported files went.
    pub export_dir: String,
    /// How many clips were exported.
    pub total_exported: usize,
    /// How many went to the training list.
    pub train_clips: usize,
    /// How many went to the validation list.
    pub val_clips: usize,
}

#[derive(Debug, Deserialize)]
struct DatasetsResponse {
    #[serde(default)]
    datasets: Vec<DatasetSummary>,
}

/// The datasets the recording studio keeps.
///
/// # Errors
///
/// As [`synthesize`].
pub async fn datasets() -> ApiResult<Vec<DatasetSummary>> {
    decode::<DatasetsResponse>(&send(client::request("GET", "/v1/audio/datasets")).await?)
        .map(|response| response.datasets)
}

/// Creates a dataset named `name` with the default prompt clips seeded.
///
/// # Errors
///
/// As [`synthesize`], and [`ApiError::Decode`] when the server refuses the name.
pub async fn create_dataset(name: &str, description: Option<&str>) -> ApiResult<()> {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Create<'a> {
        name: &'a str,
        #[serde(skip_serializing_if = "Option::is_none")]
        description: Option<&'a str>,
        seed_default_prompts: bool,
    }
    let body = client::json(&Create {
        name,
        description: description.filter(|value| !value.trim().is_empty()),
        seed_default_prompts: true,
    })?;
    client::write::<serde_json::Value>("POST", "/v1/audio/datasets", &body)
        .await
        .map(|_| ())
}

/// Deletes a dataset.
///
/// # Errors
///
/// As [`synthesize`]; a `404` counts as done.
pub async fn delete_dataset(name: &str) -> ApiResult<()> {
    let path = format!("/v1/audio/datasets/{}", encode_path(name));
    let request = client::request("DELETE", &path);
    match fetch(request).await.map_err(ApiError::Network) {
        Ok(response) if response.ok() || response.status() == 404 => Ok(()),
        Ok(response) => Err(ApiError::Http {
            status: response.status(),
            body: response.text().chars().take(500).collect(),
        }),
        Err(error) => Err(error),
    }
}

/// A dataset with its clips.
///
/// # Errors
///
/// As [`synthesize`].
pub async fn dataset(name: &str) -> ApiResult<DatasetRecord> {
    let path = format!("/v1/audio/datasets/{}", encode_path(name));
    decode(&send(client::request("GET", &path)).await?)
}

/// Adds prompt clips to a dataset: `text` in the delivery `style`.
///
/// # Errors
///
/// As [`synthesize`].
pub async fn add_dataset_clips(name: &str, style: &str, text: &str) -> ApiResult<()> {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Add<'a> {
        style: &'a str,
        text: &'a str,
        auto_split: bool,
    }
    let body = client::json(&Add {
        style,
        text,
        auto_split: true,
    })?;
    let path = format!("/v1/audio/datasets/{}/clips", encode_path(name));
    client::send_ok("POST", &path, &body).await
}

/// Saves a recording as a clip's audio, as base64 WAV.
///
/// # Errors
///
/// As [`synthesize`].
pub async fn save_clip_audio(name: &str, clip_id: &str, wav_base64: &str) -> ApiResult<()> {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Save<'a> {
        audio_wav_base64: &'a str,
    }
    let body = client::json(&Save {
        audio_wav_base64: wav_base64,
    })?;
    let path = format!(
        "/v1/audio/datasets/{}/clips/{}/audio",
        encode_path(name),
        encode_path(clip_id)
    );
    client::write::<serde_json::Value>("POST", &path, &body)
        .await
        .map(|_| ())
}

/// Deletes a clip from a dataset.
///
/// # Errors
///
/// As [`synthesize`].
pub async fn delete_dataset_clip(name: &str, clip_id: &str) -> ApiResult<()> {
    let path = format!(
        "/v1/audio/datasets/{}/clips/{}",
        encode_path(name),
        encode_path(clip_id)
    );
    client::send_ok("DELETE", &path, "").await
}

/// Exports a dataset for training: the clip files and their lists.
///
/// # Errors
///
/// As [`synthesize`], and [`ApiError::Decode`] when the export is refused.
pub async fn export_dataset(name: &str) -> ApiResult<DatasetExport> {
    let path = format!("/v1/audio/datasets/{}/export", encode_path(name));
    client::write::<DatasetExport>("POST", &path, "").await
}

/// Asks the model to annotate `input` as a director's script (emotions,
/// pacing) for `IndexTTS` (`POST /v1/audio/annotate`).
///
/// # Errors
///
/// As [`synthesize`], and [`ApiError::Decode`] when the model writes nothing.
pub async fn annotate(input: &str, api_key: Option<&str>) -> ApiResult<String> {
    #[derive(Serialize)]
    struct Request<'a> {
        input: &'a str,
    }
    #[derive(Deserialize)]
    struct Script {
        #[serde(default)]
        script: Option<String>,
    }
    let body = client::json(&Request { input })?;
    let mut request = client::request("POST", "/v1/audio/annotate").body(body);
    if let Some(key) = api_key.filter(|key| !key.trim().is_empty()) {
        request = request.header("x-deepseek-api-key", key.trim());
    }
    let response = client::send(request).await?;
    let script: Script = client::decode(&response)?;
    script
        .script
        .ok_or_else(|| ApiError::Decode("the model wrote no script".to_owned()))
}

/// Plays (or stops) a saved voice's reference clip (`/v1/audio/voices/{name}/audio/ref`).
pub fn preview_voice(name: &str) {
    let url = store::url(&format!("/v1/audio/voices/{}/audio/ref", encode_path(name)));
    crate::audio::playback::toggle(&format!("voice-ref-{name}"), &url);
}

/// Says `request` with the server's `IndexTTS` streaming endpoint
/// (`POST /v1/audio/indextts/stream`): NDJSON lines of sentences — each with
/// its PCM as base64 — then a `done` with the clip the server kept.
///
/// The stream is read off the engine thread, as [`stream_speech`] reads its
/// chunks; dropping the receiver ends the request with it.
#[must_use]
pub fn stream_indextts(request: &SpeechRequest) -> tokio::sync::mpsc::Receiver<StreamItem> {
    let (tx, rx) = tokio::sync::mpsc::channel(64);
    let body = match serde_json::to_vec(request) {
        Ok(body) => body,
        Err(error) => {
            let _ = tx.try_send(StreamItem::Failed(error.to_string()));
            return rx;
        }
    };
    let url = store::url("/v1/audio/indextts/stream");
    let headers = store::auth_headers();
    background(async move {
        let client = match reqwest::Client::builder()
            .connect_timeout(std::time::Duration::from_secs(10))
            .build()
        {
            Ok(client) => client,
            Err(error) => {
                let _ = tx.send(StreamItem::Failed(error.to_string())).await;
                return;
            }
        };
        let mut builder = client.post(&url);
        for (name, value) in &headers {
            builder = builder.header(name, value);
        }
        let response = match builder.body(body).send().await {
            Ok(response) => response,
            Err(error) => {
                let _ = tx.send(StreamItem::Failed(error.to_string())).await;
                return;
            }
        };
        let status = response.status();
        if !status.is_success() {
            let text = response.text().await.unwrap_or_default();
            let text: String = text.chars().take(500).collect();
            let _ = tx
                .send(StreamItem::Failed(format!(
                    "HTTP {}: {text}",
                    status.as_u16()
                )))
                .await;
            return;
        }
        let mut pending: Vec<u8> = Vec::new();
        let mut chunks = response.bytes_stream();
        let mut started = false;
        while let Some(chunk) = chunks.next().await {
            let bytes = match chunk {
                Ok(bytes) => bytes,
                Err(error) => {
                    let _ = tx.send(StreamItem::Failed(error.to_string())).await;
                    return;
                }
            };
            pending.extend_from_slice(&bytes);
            while let Some(at) = pending.iter().position(|byte| *byte == b'\n') {
                let line: Vec<u8> = pending.drain(..=at).collect();
                let line = String::from_utf8_lossy(&line);
                if !handle_indextts_line(line.trim(), &tx, &mut started).await {
                    return;
                }
            }
        }
    });
    rx
}

/// Handles one NDJSON line of the `IndexTTS` stream; `false` ends the read
/// (the receiver is gone, or the line said the synthesis failed).
async fn handle_indextts_line(
    line: &str,
    tx: &tokio::sync::mpsc::Sender<StreamItem>,
    started: &mut bool,
) -> bool {
    if line.is_empty() {
        return true;
    }
    let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
        return true;
    };
    let text_of = |key: &str| {
        value
            .get(key)
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    match value.get("event").and_then(serde_json::Value::as_str) {
        Some("chunk") => {
            let sample_rate = value
                .get("sampleRate")
                .and_then(serde_json::Value::as_u64)
                .and_then(|rate| u32::try_from(rate).ok())
                .unwrap_or(22_050);
            let pcm = base64::engine::general_purpose::STANDARD
                .decode(text_of("pcmBase64"))
                .unwrap_or_default();
            if !*started {
                *started = true;
                if tx
                    .send(StreamItem::Started {
                        sample_rate,
                        artifact_id: None,
                        duration_ms: None,
                        elapsed_ms: None,
                    })
                    .await
                    .is_err()
                {
                    return false;
                }
            }
            let index = value
                .get("utteranceIndex")
                .and_then(serde_json::Value::as_u64)
                .and_then(|index| usize::try_from(index).ok())
                .unwrap_or(0);
            let total = value
                .get("totalUtterances")
                .and_then(serde_json::Value::as_u64)
                .and_then(|total| usize::try_from(total).ok())
                .unwrap_or(0);
            let sentence = text_of("text");
            if tx
                .send(StreamItem::Utterance {
                    index,
                    total,
                    text: sentence,
                })
                .await
                .is_err()
            {
                return false;
            }
            tx.send(StreamItem::Chunk(pcm)).await.is_ok()
        }
        Some("error") => {
            let _ = tx.send(StreamItem::Failed(text_of("error"))).await;
            false
        }
        _ => true,
    }
}
