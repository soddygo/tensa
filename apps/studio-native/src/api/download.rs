//! Fetching a URL to a local file, once: the platform players (`AVPlayer` and
//! its kin) ask for byte ranges when streaming a remote source, and the tensa
//! server answers every artifact request with the whole body, which macOS's
//! player then fails to load ("Operation Stopped"). A clip is downloaded to
//! the temporary directory and played as a file from there.

use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
};

use nsh_core::prelude::HttpRequest;

use super::client::{self, ApiError, ApiResult};
use crate::store;

/// The temporary file `url` is kept in, the first time fetched; its type
/// (the extension the player reads) comes from the response's.
///
/// # Errors
///
/// As [`client::health`]: no response, an error status, or a file that cannot
/// be written.
pub async fn cached(url: &str) -> ApiResult<PathBuf> {
    let dir = std::env::temp_dir();
    let key = format!("tensa-clip-{:016x}", hash(url));
    if let Some(found) = existing(&dir, &key).await {
        return Ok(found);
    }
    let request = HttpRequest::new("GET", url);
    let request = store::auth_headers()
        .into_iter()
        .fold(request, |request, (name, value)| {
            request.header(name, value)
        });
    let response = client::send(request).await?;
    let extension = extension_for(response.header("content-type"));
    let path = dir.join(format!("{key}.{extension}"));
    tokio::fs::write(&path, &response.body)
        .await
        .map_err(|error| ApiError::Network(format!("could not keep the clip: {error}")))?;
    Ok(path)
}

fn hash(url: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    url.hash(&mut hasher);
    hasher.finish()
}

/// The cached file for `key`, whatever extension the first fetch gave it.
async fn existing(dir: &Path, key: &str) -> Option<PathBuf> {
    let prefix = format!("{key}.");
    let mut entries = tokio::fs::read_dir(dir).await.ok()?;
    while let Ok(Some(entry)) = entries.next_entry().await {
        let name = entry.file_name();
        if name.to_string_lossy().starts_with(&prefix) {
            return Some(entry.path());
        }
    }
    None
}

fn extension_for(content_type: Option<&str>) -> &'static str {
    let kind = content_type.unwrap_or_default().to_ascii_lowercase();
    if kind.contains("wav") {
        "wav"
    } else if kind.contains("mpeg") || kind.contains("mp3") {
        "mp3"
    } else if kind.contains("mp4") {
        "mp4"
    } else if kind.contains("m4a") || kind.contains("aac") {
        "m4a"
    } else if kind.contains("svg") {
        "svg"
    } else {
        "bin"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_should_read_the_extension_of_a_clip() {
        assert_eq!(extension_for(Some("audio/wav")), "wav");
        assert_eq!(extension_for(Some("video/mp4")), "mp4");
        assert_eq!(extension_for(Some("audio/mpeg")), "mp3");
        assert_eq!(extension_for(None), "bin");
        assert_eq!(extension_for(Some("image/svg+xml")), "svg");
    }

    #[test]
    fn test_should_name_a_clip_file_from_its_url() {
        let a = hash("http://127.0.0.1:8420/v1/artifacts/abc");
        let b = hash("http://127.0.0.1:8420/v1/artifacts/abc");
        let c = hash("http://127.0.0.1:8420/v1/artifacts/xyz");
        assert_eq!(a, b);
        assert_ne!(a, c);
    }
}
