//! Music, video, SVG tracing and children's episodes: the endpoints that make
//! sound and pictures, their jobs (followed through `/v1/jobs/{id}/events`),
//! and the storyboard a kids' episode starts from.

use serde::{Deserialize, Serialize};

use super::{
    client::{self, ApiError, ApiResult},
    dto::JobRecord,
    encode_path,
    sse::{SseEvent, StreamRequest},
};
use crate::store;

// --- Music -------------------------------------------------------------------

/// A music preset the server offers (`GET /v1/music/presets`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MusicPreset {
    /// Its id (`lofi-chill`).
    pub id: String,
    /// The name shown.
    pub label: String,
    /// Its group.
    #[serde(default)]
    pub category: String,
    /// What it sounds like, in words: the caption the server uses for it.
    #[serde(default)]
    pub caption: String,
    /// How long it usually is, in seconds.
    #[serde(default)]
    pub default_duration_secs: u16,
    /// Its tempo.
    #[serde(default)]
    pub default_bpm: u16,
    /// Whether it has no singing.
    #[serde(default)]
    pub instrumental: bool,
}

/// How the server schedules a song's work.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MusicMode {
    /// Streams windows as the language model writes them: the first sound soonest.
    #[default]
    Streamed,
    /// Writes the whole song first, for its coherence.
    WholeSong,
    /// Unloads the language model before the rest, for a smaller machine.
    Staged,
}

impl MusicMode {
    /// Every mode, in the order the choice shows them.
    pub const ALL: [MusicMode; 3] = [MusicMode::Streamed, MusicMode::WholeSong, MusicMode::Staged];

    /// The word the choice shows.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            MusicMode::Streamed => "Streamed (Recommended)",
            MusicMode::WholeSong => "Whole-Song (Global Coherence)",
            MusicMode::Staged => "Staged (Low Memory)",
        }
    }
}

/// The body of `POST /v1/music/generations`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MusicRequest {
    /// What the song is about.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    /// A preset to start from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    /// The words sung, or `[Instrumental]`.
    pub lyrics: String,
    /// How long the song is.
    pub duration_secs: u16,
    /// Its tempo, when set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bpm: Option<u16>,
    /// A seed for the same song again.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seed: Option<u64>,
    /// How the work is scheduled.
    pub mode: MusicMode,
    /// Whether the language model writes ABC notation too.
    pub use_abc: bool,
}

/// A song kept in the server's library (`GET /v1/music/library`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedSong {
    /// Its id.
    pub id: String,
    /// The name it was saved under.
    #[serde(default)]
    pub title: String,
    /// What it is, in words.
    #[serde(default)]
    pub caption: String,
    /// The mode it was made in.
    #[serde(default)]
    pub mode: String,
    /// The preset it came from, when one was used.
    #[serde(default)]
    pub preset: Option<String>,
    /// How long it is, in seconds.
    #[serde(default)]
    pub duration_secs: f32,
    /// The WAV's size.
    #[serde(default)]
    pub wav_bytes: u64,
    /// When it was saved, in Unix seconds.
    #[serde(default)]
    pub created_at_unix: u64,
}

impl SavedSong {
    /// The URL the song plays from.
    #[must_use]
    pub fn url(&self) -> String {
        music_audio_url(&self.id)
    }
}

#[derive(Debug, Deserialize)]
struct PresetsResponse {
    #[serde(default)]
    presets: Vec<MusicPreset>,
}

#[derive(Debug, Deserialize)]
struct LibraryResponse {
    #[serde(default)]
    songs: Vec<SavedSong>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SaveSongRequest<'a> {
    artifact_id: &'a str,
    title: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    preset: Option<&'a str>,
}

/// `GET /v1/music/presets`: what the server offers to start from.
///
/// # Errors
///
/// As [`client::health`].
pub async fn music_presets() -> ApiResult<Vec<MusicPreset>> {
    client::get::<PresetsResponse>("/v1/music/presets")
        .await
        .map(|response| response.presets)
}

/// `GET /v1/music/library`: the songs the server keeps.
///
/// # Errors
///
/// As [`client::health`].
pub async fn music_library() -> ApiResult<Vec<SavedSong>> {
    client::get::<LibraryResponse>("/v1/music/library")
        .await
        .map(|response| response.songs)
}

/// `POST /v1/music/generations`: starts a song; the job says how it goes.
///
/// # Errors
///
/// As [`client::health`], and [`ApiError::Encode`] when the request cannot be
/// written.
pub async fn create_music(request: &MusicRequest) -> ApiResult<JobRecord> {
    let body = client::json(request)?;
    client::write("POST", "/v1/music/generations", &body).await
}

/// `POST /v1/music/library`: keeps the artifact `artifact_id` under `title`.
///
/// # Errors
///
/// As [`create_music`].
pub async fn save_music(artifact_id: &str, title: &str, preset: Option<&str>) -> ApiResult<()> {
    let body = client::json(&SaveSongRequest {
        artifact_id,
        title,
        preset,
    })?;
    client::send_ok("POST", "/v1/music/library", &body).await
}

/// `DELETE /v1/music/library/{id}`.
///
/// # Errors
///
/// As [`client::health`].
pub async fn delete_music(id: &str) -> ApiResult<()> {
    client::send_ok(
        "DELETE",
        &format!("/v1/music/library/{}", encode_path(id)),
        "",
    )
    .await
}

/// The URL a saved song plays from.
#[must_use]
pub fn music_audio_url(id: &str) -> String {
    store::url(&format!("/v1/music/library/{}/audio.wav", encode_path(id)))
}

// --- Video -------------------------------------------------------------------

/// The quality presets `POST /v1/videos/generations` takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum VideoQuality {
    /// Small and quick: 384×256, one stage.
    Draft,
    /// 768×512, two stages.
    #[default]
    Balanced,
    /// 1536×1024, the full render.
    Cinema,
}

impl VideoQuality {
    /// Every quality, in the order the choice shows them.
    pub const ALL: [VideoQuality; 3] = [
        VideoQuality::Draft,
        VideoQuality::Balanced,
        VideoQuality::Cinema,
    ];

    /// The name the choice shows.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            VideoQuality::Draft => "Draft",
            VideoQuality::Balanced => "Balanced",
            VideoQuality::Cinema => "Cinema",
        }
    }

    /// What it renders.
    #[must_use]
    pub fn summary(self) -> &'static str {
        match self {
            VideoQuality::Draft => "384×256 · 1-Stage",
            VideoQuality::Balanced => "768×512 · 2-Step",
            VideoQuality::Cinema => "1536×1024 · Full",
        }
    }
}

/// The body of `POST /v1/videos/generations`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoRequest {
    /// What the video shows, in words.
    pub prompt: String,
    /// How big and how many steps.
    pub quality: VideoQuality,
    /// The first stage's width, overriding the quality preset.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stage1_width: Option<usize>,
    /// The first stage's height, overriding the quality preset.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stage1_height: Option<usize>,
    /// How many frames.
    pub num_frames: usize,
    /// Frames per second.
    pub frame_rate: f32,
    /// A seed for the same video again.
    pub seed: u64,
    /// Whether the second stage runs separately, when the quality allows it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub two_stage: Option<bool>,
    /// Whether the second stage uses fewer steps (the web Studio's default).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fast_stage2: Option<bool>,
    /// How many characters of the prompt the model reads.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_context_len: Option<usize>,
    /// Whether the clip carries sound.
    pub enable_audio: bool,
    /// The first frame to start from (image-to-video), as a data URL.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    /// The last frame to end at, as a data URL.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_image: Option<String>,
    /// Anchors both ends to `image`, for a seamless loop.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loop_image: Option<bool>,
}

/// `POST /v1/videos/generations`: starts a video; the job says how it goes.
///
/// # Errors
///
/// As [`client::health`], and [`ApiError::Encode`] when the request cannot be
/// written.
pub async fn create_video(request: &VideoRequest) -> ApiResult<JobRecord> {
    let body = client::json(request)?;
    client::write("POST", "/v1/videos/generations", &body).await
}

// --- SVG ---------------------------------------------------------------------

/// The body of `POST /v1/svg/trace/stream`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SvgTraceRequest {
    /// The image to trace, as base64 or a data URL.
    pub image_base64: String,
    /// Its file name, when it has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filename: Option<String>,
    /// How freely the model writes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f32>,
    /// The most tokens it may write.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<usize>,
    /// The nucleus sampling cut.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub top_p: Option<f32>,
    /// Whether to stop at the closing tag.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stop_on_svg_close: Option<bool>,
    /// A seed for the same trace again.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seed: Option<u64>,
}

/// What the SVG trace stream says as it goes.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum SvgTraceEvent {
    /// A stage of the work (`Loading …`, `Tracing …`).
    Status {
        /// What it is doing.
        message: String,
    },
    /// The model saw the image: what the vision pass took.
    Vision {
        /// How long the image was prepared.
        preprocess_ms: f64,
        /// How long the vision pass took.
        vision_ms: f64,
        /// How long the prompt was read.
        prefill_ms: f64,
    },
    /// A piece of the markup written.
    Token {
        /// The text written now.
        text: String,
        /// How many tokens are written so far.
        tokens_generated: u64,
        /// How fast they came.
        tokens_per_sec: f64,
    },
    /// The trace is done.
    Done(SvgResult),
    /// The trace failed.
    Failed(String),
    /// Something this runtime does not know.
    #[default]
    Other,
}

/// What tracing an image gave.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SvgResult {
    /// The artifact the server kept the SVG as, when it did.
    #[serde(default)]
    pub artifact_id: Option<String>,
    /// The SVG markup.
    #[serde(default)]
    pub svg: String,
    /// What the model wrote, markup and all.
    #[serde(default)]
    pub raw_text: String,
    /// The source image's width.
    #[serde(default)]
    pub width: Option<u32>,
    /// The source image's height.
    #[serde(default)]
    pub height: Option<u32>,
}

/// The stream request that traces `request`.
///
/// # Errors
///
/// [`ApiError::Encode`] when the request cannot be written.
pub fn svg_trace_request(request: &SvgTraceRequest) -> ApiResult<StreamRequest> {
    let body =
        serde_json::to_string(request).map_err(|error| ApiError::Encode(error.to_string()))?;
    let mut headers = store::auth_headers();
    headers.push(("Accept".to_owned(), "text/event-stream".to_owned()));
    Ok(StreamRequest::post(
        store::url("/v1/svg/trace/stream"),
        headers,
        body,
    ))
}

/// Reads one event of the SVG trace stream.
#[must_use]
pub fn svg_trace_event(event: &SseEvent) -> SvgTraceEvent {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&event.data) else {
        return SvgTraceEvent::Other;
    };
    let string = |key: &str| value.get(key).and_then(serde_json::Value::as_str);
    let number = |key: &str| value.get(key).and_then(serde_json::Value::as_f64);
    match event.event.as_deref() {
        Some("status") => SvgTraceEvent::Status {
            message: string("message").unwrap_or_default().to_owned(),
        },
        Some("vision_complete") => SvgTraceEvent::Vision {
            preprocess_ms: number("preprocessMs").unwrap_or(0.0),
            vision_ms: number("visionMs").unwrap_or(0.0),
            prefill_ms: number("prefillMs").unwrap_or(0.0),
        },
        Some("token") => SvgTraceEvent::Token {
            text: string("text").unwrap_or_default().to_owned(),
            tokens_generated: {
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                // a token count: whole and never negative
                {
                    number("tokensGenerated").unwrap_or(0.0).max(0.0) as u64
                }
            },
            tokens_per_sec: number("tokensPerSec").unwrap_or(0.0),
        },
        Some("done") => match serde_json::from_value::<SvgResult>(value) {
            Ok(result) => SvgTraceEvent::Done(result),
            Err(error) => SvgTraceEvent::Failed(error.to_string()),
        },
        Some("error") => {
            SvgTraceEvent::Failed(string("error").unwrap_or("the trace failed").to_owned())
        }
        _ => SvgTraceEvent::Other,
    }
}

// --- Kids --------------------------------------------------------------------

/// The body of `POST /v1/kids/render`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KidsRenderRequest {
    /// The storyboard, as the model wrote it.
    pub storyboard: serde_json::Value,
    /// The video's width.
    pub width: usize,
    /// The video's height.
    pub height: usize,
    /// Frames per second.
    pub fps: f32,
    /// Whether the narration is burned into the picture.
    pub burn_subtitles: bool,
    /// Whether the episode renders offline (no remote models).
    pub offline: bool,
    /// Where the render finds the server's models, when it uses them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server_url: Option<String>,
}

/// `GET /v1/kids/schema`: the JSON schema a storyboard follows.
///
/// # Errors
///
/// As [`client::health`].
pub async fn kids_schema() -> ApiResult<serde_json::Value> {
    client::get("/v1/kids/schema").await
}

/// `POST /v1/kids/render`: starts an episode; the job says how it goes.
///
/// # Errors
///
/// As [`client::health`], and [`ApiError::Encode`] when the request cannot be
/// written.
pub async fn create_kids_render(request: &KidsRenderRequest) -> ApiResult<JobRecord> {
    let body = client::json(request)?;
    client::write("POST", "/v1/kids/render", &body).await
}

/// The system prompt the Studio's storyboard writer uses.
const STORYBOARD_WRITER: &str = "You are an award-winning preschool children's animation writer. \
                                 Output a warm, gentle, 100% original storyboard for ages 2-6.";

#[derive(Debug, Serialize)]
struct ChatCompletionRequest<'a> {
    model: &'a str,
    temperature: f32,
    messages: Vec<ChatCompletionMessage<'a>>,
    response_format: ResponseFormat<'a>,
}

#[derive(Debug, Serialize)]
struct ChatCompletionMessage<'a> {
    role: &'a str,
    content: &'a str,
}

#[derive(Debug, Serialize)]
struct ResponseFormat<'a> {
    #[serde(rename = "type")]
    kind: &'a str,
    json_schema: JsonSchema<'a>,
}

#[derive(Debug, Serialize)]
struct JsonSchema<'a> {
    name: &'a str,
    strict: bool,
    schema: &'a serde_json::Value,
}

#[derive(Debug, Deserialize)]
struct ChatCompletionResponse {
    #[serde(default)]
    choices: Vec<ChatCompletionChoice>,
}

#[derive(Debug, Deserialize)]
struct ChatCompletionChoice {
    message: ChatCompletionAnswer,
}

#[derive(Debug, Deserialize)]
struct ChatCompletionAnswer {
    #[serde(default)]
    content: Option<String>,
}

/// Asks the model for a storyboard of 4 scenes about `topic` that follows
/// `schema`: the storyboard, parsed.
///
/// # Errors
///
/// As [`client::health`], and [`ApiError::Decode`] when the model's answer is
/// not the storyboard asked for.
pub async fn write_storyboard(
    topic: &str,
    category: &str,
    language: &str,
    age: &str,
    schema: &serde_json::Value,
) -> ApiResult<serde_json::Value> {
    let instruction = format!(
        "Create a {category} storyboard in '{language}' for ages {age} about: '{topic}' with 4 \
         scenes."
    );
    let body = client::json(&ChatCompletionRequest {
        model: "qwen4-35b-a3b",
        temperature: 0.7,
        messages: vec![
            ChatCompletionMessage {
                role: "system",
                content: STORYBOARD_WRITER,
            },
            ChatCompletionMessage {
                role: "user",
                content: &instruction,
            },
        ],
        response_format: ResponseFormat {
            kind: "json_schema",
            json_schema: JsonSchema {
                name: "episode_storyboard",
                strict: true,
                schema,
            },
        },
    })?;
    let response = client::send(client::request("POST", "/v1/chat/completions").body(body)).await?;
    let completion: ChatCompletionResponse = client::decode(&response)?;
    let content = completion
        .choices
        .first()
        .and_then(|choice| choice.message.content.as_deref())
        .ok_or_else(|| ApiError::Decode("the model wrote no storyboard".to_owned()))?;
    serde_json::from_str(content).map_err(|error| ApiError::Decode(error.to_string()))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn event(name: &str, data: &str) -> SseEvent {
        SseEvent {
            event: Some(name.to_owned()),
            data: data.to_owned(),
            id: None,
        }
    }

    #[test]
    fn test_should_write_a_music_request_without_what_is_absent() {
        let request = MusicRequest {
            prompt: Some("rainy lofi".to_owned()),
            preset: None,
            lyrics: "[Instrumental]".to_owned(),
            duration_secs: 10,
            bpm: None,
            seed: None,
            mode: MusicMode::WholeSong,
            use_abc: false,
        };
        let json = serde_json::to_string(&request).unwrap();
        assert!(json.contains("\"prompt\":\"rainy lofi\""));
        assert!(json.contains("\"durationSecs\":10"));
        assert!(json.contains("\"mode\":\"whole-song\""));
        assert!(!json.contains("preset"));
        assert!(!json.contains("bpm"));
    }

    #[test]
    fn test_should_read_the_svg_trace_events() {
        match svg_trace_event(&event(
            "status",
            r#"{"stage":"loading","message":"Loading model…"}"#,
        )) {
            SvgTraceEvent::Status { message } => assert_eq!(message, "Loading model…"),
            other => panic!("wanted a status, got {other:?}"),
        }
        match svg_trace_event(&event(
            "token",
            r#"{"text":"<svg>","tokensGenerated":3,"tokensPerSec":42.5}"#,
        )) {
            SvgTraceEvent::Token {
                text,
                tokens_generated,
                tokens_per_sec,
            } => {
                assert_eq!(text, "<svg>");
                assert_eq!(tokens_generated, 3);
                assert!((tokens_per_sec - 42.5).abs() < 1e-6);
            }
            other => panic!("wanted a token, got {other:?}"),
        }
        match svg_trace_event(&event(
            "vision_complete",
            r#"{"visionMs":120.0,"prefillMs":4.0}"#,
        )) {
            SvgTraceEvent::Vision {
                vision_ms,
                prefill_ms,
                ..
            } => {
                assert!((vision_ms - 120.0).abs() < 1e-6);
                assert!((prefill_ms - 4.0).abs() < 1e-6);
            }
            other => panic!("wanted the vision's timings, got {other:?}"),
        }
        match svg_trace_event(&event(
            "done",
            r#"{"artifactId":"art-s","svg":"<svg/>","width":10,"height":8}"#,
        )) {
            SvgTraceEvent::Done(result) => {
                assert_eq!(result.artifact_id.as_deref(), Some("art-s"));
                assert_eq!(result.svg, "<svg/>");
                assert_eq!(result.height, Some(8));
            }
            other => panic!("wanted a result, got {other:?}"),
        }
        match svg_trace_event(&event("error", r#"{"error":"model is not an engine"}"#)) {
            SvgTraceEvent::Failed(message) => assert_eq!(message, "model is not an engine"),
            other => panic!("wanted a failure, got {other:?}"),
        }
        assert_eq!(svg_trace_event(&event("other", "{}")), SvgTraceEvent::Other);
    }

    #[test]
    fn test_should_read_a_saved_song() {
        let song: SavedSong = serde_json::from_str(
            r#"{"id":"s-1","title":"Rain","caption":"lofi","mode":"streamed","durationSecs":30.0,"wavBytes":100,"createdAtUnix":5}"#,
        )
        .unwrap();
        assert_eq!(song.id, "s-1");
        assert_eq!(song.duration_secs, 30.0);
        assert_eq!(song.preset, None);
    }
}
