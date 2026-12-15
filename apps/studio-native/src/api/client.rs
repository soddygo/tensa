//! Request/response calls to the server, through NSH's `fetch` (the
//! platform's network stack; a test's `StubNetwork` answers them). Each call
//! is awaited in a task on the engine thread and ends with it.

use nsh_core::prelude::{HttpRequest, fetch};
use serde::de::DeserializeOwned;

use super::dto;
use crate::store;

/// Why a call failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ApiError {
    /// No response: the server is down, or the app may not reach it.
    #[error("network: {0}")]
    Network(String),
    /// The server answered with an error status.
    #[error("HTTP {status}: {body}")]
    Http {
        /// The status code.
        status: u16,
        /// The body, cut to a sane length.
        body: String,
    },
    /// The body is not what the endpoint promises.
    #[error("could not read the response: {0}")]
    Decode(String),
}

/// The result of a call.
pub type ApiResult<T> = Result<T, ApiError>;

async fn get<T: DeserializeOwned>(path: &str) -> ApiResult<T> {
    let mut request = HttpRequest::get(store::url(path));
    for (name, value) in store::auth_headers() {
        request = request.header(name, value);
    }
    let response = fetch(request).await.map_err(ApiError::Network)?;
    if !response.ok() {
        let body: String = response.text().chars().take(500).collect();
        return Err(ApiError::Http {
            status: response.status(),
            body,
        });
    }
    serde_json::from_slice(&response.body).map_err(|error| ApiError::Decode(error.to_string()))
}

/// `GET /v1/runtime/status`.
///
/// # Errors
///
/// [`ApiError::Network`] when the server cannot be reached, [`ApiError::Http`]
/// when it answers an error status, [`ApiError::Decode`] when the body is not
/// a runtime status.
pub async fn runtime_status() -> ApiResult<dto::RuntimeStatus> {
    get("/v1/runtime/status").await
}

/// `GET /v1/runtime/models`.
///
/// # Errors
///
/// As [`runtime_status`].
pub async fn runtime_models() -> ApiResult<Vec<dto::ModelSnapshot>> {
    get::<dto::RuntimeModelsResponse>("/v1/runtime/models")
        .await
        .map(|response| response.models)
}
