//! Speech and hearing: `/v1/audio/speech` (`VoxCPM` and `IndexTTS`) and
//! `/v1/audio/transcriptions` with `/v1/audio/transcribe/dual` (Cohere
//! Transcribe), plus the history of what they made.

use std::fmt::Write as _;

use base64::Engine;
use nsh_core::prelude::{HttpRequest, HttpResponse, fetch};
use serde::{Deserialize, Serialize};

use super::{
    client::{ApiError, ApiResult},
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
    /// The voice (a preset's name, or a `.itts_voice` profile).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice: Option<String>,
    /// How to say it, in words (`warm radio host`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instruct: Option<String>,
    /// The speaking rate.
    pub speed: f32,
    /// A reference clip to clone the voice from, as base64 (`IndexTTS`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ref_audio_base64: Option<String>,
    /// The language (`en`, `zh`), for `IndexTTS`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// A seed for a reproducible clip.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seed: Option<u64>,
    /// Whether the server keeps the clip as an artifact (what plays it later).
    pub save_artifact: bool,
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

/// What a transcription cost.
#[derive(Debug, Clone, Copy, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TranscriptMetrics {
    /// How long the audio is.
    pub audio_duration_s: Option<f64>,
    /// The encoder's time.
    pub encoder_ms: Option<f64>,
    /// The decoder's time.
    pub decoder_ms: Option<f64>,
    /// Everything's time.
    pub total_ms: Option<f64>,
    /// The audio's length over the time taken (over 1: faster than real time).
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
#[serde(rename_all = "camelCase", default)]
pub struct DualTranscript {
    /// Every word and filler as said.
    pub verbatim: String,
    /// The text without the fillers.
    pub clean: String,
    /// The words with their times.
    pub words: Vec<WordTimestamp>,
    /// The fillers, with their times.
    pub fillers: Vec<FillerSpan>,
    /// Why the two texts may not line up, when they may not.
    pub alignment_warning: Option<String>,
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
    let response = send(HttpRequest::post(store::url("/v1/audio/speech"), body)).await?;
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

/// Transcribes an audio file as said (`verbose_json`, with word times).
///
/// # Errors
///
/// As [`synthesize`], and [`ApiError::Decode`] when the answer is not a
/// transcription.
pub async fn transcribe(
    file_name: &str,
    bytes: &[u8],
    language: Option<&str>,
) -> ApiResult<Transcript> {
    let mut form = Multipart::new()
        .file("file", file_name, audio_content_type(file_name), bytes)
        .field("timestamps", "true")
        .field("response_format", "verbose_json");
    if let Some(language) = language.filter(|language| !language.is_empty()) {
        form = form.field("language", language);
    }
    decode(&send(formed("/v1/audio/transcriptions", form)).await?)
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
    let url = store::url(&format!(
        "/v1/history?capability={}&limit={limit}",
        encode_path(capability)
    ));
    decode::<HistoryResponse>(&send(HttpRequest::get(url)).await?).map(|response| response.items)
}

/// An artifact's bytes, to save them somewhere.
///
/// # Errors
///
/// As [`synthesize`].
pub async fn artifact(id: &str) -> ApiResult<Vec<u8>> {
    Ok(send(HttpRequest::get(artifact_url(id))).await?.body)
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

/// A path segment that keeps its characters, as a URL wants them.
fn encode_path(part: &str) -> String {
    let mut out = String::with_capacity(part.len());
    for byte in part.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(char::from(byte));
            }
            _ => {
                let _ = write!(out, "%{byte:02X}");
            }
        }
    }
    out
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
            instruct: Some("warm".to_owned()),
            speed: 1.0,
            ref_audio_base64: None,
            language: None,
            seed: None,
            save_artifact: true,
        };
        let json = serde_json::to_string(&request).unwrap();
        assert!(json.contains("\"instruct\":\"warm\""));
        assert!(!json.contains("voice"));
        assert!(!json.contains("refAudioBase64"));
        assert!(json.contains("\"saveArtifact\":true"));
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

    #[test]
    fn test_should_encode_an_artifact_id_for_a_url() {
        assert_eq!(encode_path("art-12_ab.png"), "art-12_ab.png");
        assert_eq!(encode_path("a b/c"), "a%20b%2Fc");
    }
}
