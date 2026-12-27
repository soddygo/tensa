//! `F5-TTS` v1's voice profiles (`/v1/audio/f5tts/voices`): a reference clip
//! with its verbatim transcript and an optional `LoRA` adapter, saved on the
//! server and chosen by name in a synthesis.

use nsh_core::prelude::fetch;
use serde::{Deserialize, Serialize};

use super::{
    client::{self, ApiError, ApiResult},
    encode_path,
};

/// A voice profile the server keeps (`GET /v1/audio/voices`'s
/// `f5ttsVoices`): what a synthesis names as its `voice`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct F5Voice {
    /// Its name, as a request names it (`[A-Za-z0-9_-]`, 64 bytes at most).
    pub name: String,
    /// What it is, when the one who saved it said.
    #[serde(default)]
    pub description: Option<String>,
    /// What its reference clip says, word for word.
    pub ref_text: String,
    /// Whether it carries a `LoRA` adapter.
    pub has_lora: bool,
    /// The adapter's rank when it carries one.
    pub lora_rank: usize,
    /// The adapter's alpha when it carries one.
    pub lora_alpha: f32,
    /// How long its reference clip is.
    pub ref_duration_secs: f32,
    /// How large its adapter is (`0` without one).
    pub lora_size_bytes: u64,
    /// When it was saved, in Unix seconds.
    pub created_at_unix: u64,
    /// The steps its adapter was distilled to, when it says (a few-step one).
    #[serde(default)]
    pub default_steps: Option<usize>,
    /// The guidance its adapter wants, when it says (`0.0` for one baked in).
    #[serde(default)]
    pub default_cfg: Option<f32>,
}

impl F5Voice {
    /// Whether the profile is a few-step one: the web's badge says so of
    /// `defaultSteps` at eight or under.
    #[must_use]
    pub fn is_few_step(&self) -> bool {
        self.default_steps.is_some_and(|steps| steps <= 8)
    }
}

/// The body of `POST /v1/audio/f5tts/voices`: a profile to save.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveF5Voice<'a> {
    /// Its name.
    pub name: &'a str,
    /// What it is; left out when nothing was said.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<&'a str>,
    /// What the reference clip says, word for word.
    pub ref_text: &'a str,
    /// The reference clip, a 16-bit mono `WAV` as base64.
    pub ref_audio_base64: &'a str,
    /// A `LoRA` adapter (`.safetensors`) as base64; left out without one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lora_base64: Option<&'a str>,
    /// The adapter's rank.
    pub lora_rank: usize,
    /// The adapter's alpha.
    pub lora_alpha: f32,
}

/// Saves a voice profile (`POST /v1/audio/f5tts/voices`): the profile as
/// the server kept it.
///
/// # Errors
///
/// [`ApiError::Network`] when the server cannot be reached, [`ApiError::Http`]
/// when it refuses the name, the clip or the adapter, [`ApiError::Decode`]
/// when its answer is not a profile.
pub async fn save_voice(profile: &SaveF5Voice<'_>) -> ApiResult<F5Voice> {
    let body = client::json(profile)?;
    client::write("POST", "/v1/audio/f5tts/voices", &body).await
}

/// Deletes a voice profile (`DELETE /v1/audio/f5tts/voices/{name}`).
///
/// # Errors
///
/// As [`save_voice`]; a `404` counts as done.
pub async fn delete_voice(name: &str) -> ApiResult<()> {
    let path = format!("/v1/audio/f5tts/voices/{}", encode_path(name));
    match fetch(client::request("DELETE", &path))
        .await
        .map_err(ApiError::Network)
    {
        Ok(response) if response.ok() || response.status() == 404 => Ok(()),
        Ok(response) => Err(ApiError::Http {
            status: response.status(),
            body: response.text().chars().take(500).collect(),
        }),
        Err(error) => Err(error),
    }
}

/// Where the server serves a profile's reference clip, as the server's
/// own path (`GET /v1/audio/f5tts/voices/{name}/audio`).
#[must_use]
pub fn voice_audio_path(name: &str) -> String {
    format!("/v1/audio/f5tts/voices/{}/audio", encode_path(name))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    const PROFILE: &str = r#"{"name":"speaker_main","description":"Bilingual LoRA r16","refText":"今天我们","hasLora":true,"loraRank":16,"loraAlpha":32.0,"refDurationSecs":7.4,"loraSizeBytes":45298483,"createdAtUnix":1797897040,"defaultSteps":6,"defaultCfg":0.0}"#;

    #[test]
    fn test_should_read_a_profile_as_the_server_writes_it_and_tell_a_few_step_one() {
        let voice: F5Voice = serde_json::from_str(PROFILE).unwrap();
        assert_eq!(voice.name, "speaker_main");
        assert_eq!(voice.ref_text, "今天我们");
        assert!(voice.is_few_step(), "6 steps is a few-step adapter");
        assert_eq!(voice.default_cfg, Some(0.0));
        // Without what is optional, and with it as `null` (not a number to the web).
        let plain: F5Voice = serde_json::from_str(
            r#"{"name":"narrator","refText":"Running.","hasLora":false,"loraRank":16,"loraAlpha":32,"refDurationSecs":5.1,"loraSizeBytes":0,"createdAtUnix":1,"defaultSteps":null,"defaultCfg":null}"#,
        )
        .unwrap();
        assert_eq!(plain.description, None);
        assert_eq!(plain.default_steps, None);
        assert!(!plain.is_few_step());
    }

    #[test]
    fn test_should_write_a_profile_without_what_is_absent() {
        let json = client::json(&SaveF5Voice {
            name: "speaker_main",
            description: None,
            ref_text: "Hello.",
            ref_audio_base64: "UklG",
            lora_base64: None,
            lora_rank: 16,
            lora_alpha: 32.0,
        })
        .unwrap();
        assert_eq!(
            json,
            r#"{"name":"speaker_main","refText":"Hello.","refAudioBase64":"UklG","loraRank":16,"loraAlpha":32.0}"#
        );
        let json = client::json(&SaveF5Voice {
            name: "speaker_main",
            description: Some("Bilingual"),
            ref_text: "Hello.",
            ref_audio_base64: "UklG",
            lora_base64: Some("AAAA"),
            lora_rank: 8,
            lora_alpha: 16.0,
        })
        .unwrap();
        assert!(json.contains(r#""description":"Bilingual""#), "{json}");
        assert!(json.contains(r#""loraBase64":"AAAA""#), "{json}");
        assert!(json.contains(r#""loraRank":8,"loraAlpha":16.0"#), "{json}");
    }

    #[test]
    fn test_should_name_a_profiles_clip_by_its_encoded_name() {
        assert_eq!(
            voice_audio_path("speaker_main"),
            "/v1/audio/f5tts/voices/speaker_main/audio"
        );
        assert_eq!(
            voice_audio_path("a b"),
            "/v1/audio/f5tts/voices/a%20b/audio"
        );
    }
}
