//! The server's API as this app uses it: request/response calls through NSH's
//! `fetch`, streams of server-sent events, and the one source streams are
//! opened through.

pub mod anthropic;
pub mod client;
pub mod decide;
pub mod download;
pub mod dto;
pub mod f5tts;
pub mod media;
pub mod multipart;
pub mod openai;
pub mod realtime;
pub mod responses;
pub mod sandbox;
pub mod speech;
pub mod sse;
pub mod sse_reqwest;
pub mod stream;
pub mod train;

use std::{fmt::Write as _, sync::Arc};

use nsh_core::element::engine_context;

use self::sse::SharedEventSource;

/// The source this engine opens streams through, given by its host
/// (`EngineConfig::context`): a test scripts one. Without one, the app's HTTP
/// stack serves.
#[derive(Clone)]
pub struct Streams(pub SharedEventSource);

impl std::fmt::Debug for Streams {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Streams(..)")
    }
}

/// An attached image as the chat APIs take it: its media type (`image/png`)
/// and its base64 bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImagePart {
    /// The image's MIME type, in lowercase.
    pub media_type: String,
    /// Its bytes, in base64.
    pub data: String,
}

/// Reads an attached image's `data:image/…;base64,…` URL when it is of a
/// kind every chat API takes (PNG, JPEG, WebP or GIF), as the web Studio
/// reads one before it sends it.
#[must_use]
pub fn image_part(uri: &str) -> Option<ImagePart> {
    let (media_type, data) = uri.trim().strip_prefix("data:")?.split_once(";base64,")?;
    let media_type = media_type.to_ascii_lowercase();
    matches!(
        media_type.as_str(),
        "image/png" | "image/jpeg" | "image/webp" | "image/gif"
    )
    .then(|| ImagePart {
        media_type,
        data: data.to_owned(),
    })
}

/// The source to open a stream through: the engine's, else reqwest's.
#[must_use]
pub fn event_source() -> SharedEventSource {
    engine_context::<Streams>().map_or_else(
        || Arc::new(sse_reqwest::ReqwestSource::default()) as SharedEventSource,
        |streams| streams.0.clone(),
    )
}

/// A path segment that keeps its characters, as a URL wants them.
#[must_use]
pub fn encode_path(part: &str) -> String {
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

    use super::image_part;

    #[test]
    fn test_should_read_an_attached_image_of_a_kind_every_api_takes() {
        let png = image_part("data:image/png;base64,iVBORw0KGgo=").unwrap();
        assert_eq!(
            (png.media_type.as_str(), png.data.as_str()),
            ("image/png", "iVBORw0KGgo=")
        );
        // The type is read in any case, the URL with air around it.
        assert_eq!(
            image_part("  data:IMAGE/GIF;base64,R0lG  ")
                .unwrap()
                .media_type,
            "image/gif"
        );
        assert!(image_part("data:image/bmp;base64,Qk0=").is_none());
        assert!(image_part("data:text/plain;base64,aGk=").is_none());
        assert!(image_part("data:image/png,raw").is_none());
        assert!(image_part("https://example.com/a.png").is_none());
    }
}
