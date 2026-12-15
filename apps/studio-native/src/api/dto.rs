//! The JSON shapes of the `tensa serve` API this client reads, named as the
//! web Studio's `types.ts` and `runtimeApi.ts` name them. Fields the server
//! may leave out are `Option` or default, so a newer server never breaks a
//! reader; nothing here trusts a value it is handed.

use serde::Deserialize;

/// `GET /v1/runtime/status`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeStatus {
    /// The device's name.
    pub device_name: String,
    /// The backend's name (`metal`, `cuda`).
    pub backend: String,
    /// The Metal tier, on Apple Silicon.
    #[serde(default)]
    pub metal_tier: Option<String>,
    /// What the device recommends for a working set, in bytes.
    #[serde(default)]
    pub recommended_max_working_set_bytes: u64,
    /// The memory budget the runtime keeps to, in bytes.
    #[serde(default)]
    pub memory_budget_bytes: u64,
    /// What the device has allocated, in bytes.
    #[serde(default)]
    pub device_allocated_bytes: u64,
    /// What the loaded models weigh, in bytes.
    #[serde(default)]
    pub tracked_model_bytes: u64,
    /// How many models are resident.
    #[serde(default)]
    pub loaded_models: u32,
    /// How many models are registered.
    #[serde(default)]
    pub registered_models: u32,
}

/// A model as the runtime registered it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelDescriptor {
    /// The id a load or unload names.
    pub id: String,
    /// The family (`qwen4`, `voxcpm`, ...).
    pub family: String,
    /// What the model can do (`chat`, `tts`, `asr`, `music`, `video`, `svg`).
    #[serde(default)]
    pub capabilities: Vec<String>,
    /// The model's size once loaded, in bytes.
    #[serde(default)]
    pub estimated_bytes: u64,
    /// The directory the weights load from.
    #[serde(default)]
    pub source_path: Option<String>,
    /// How long it stays resident idle, in seconds.
    #[serde(default)]
    pub default_keep_alive_s: Option<u64>,
}

/// Where a model is in its lifecycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ModelState {
    /// Not in GPU memory.
    Unloaded,
    /// Loading.
    Loading,
    /// Resident and serving.
    Ready,
    /// Being evicted.
    Unloading,
}

impl ModelState {
    /// The word the UI shows for the state.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Unloaded => "unloaded",
            Self::Loading => "loading",
            Self::Ready => "ready",
            Self::Unloading => "unloading",
        }
    }
}

/// One entry of `GET /v1/runtime/models`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelSnapshot {
    /// The model.
    pub descriptor: ModelDescriptor,
    /// Where it is.
    pub state: ModelState,
    /// What it holds on the device, in bytes.
    #[serde(default)]
    pub allocated_bytes: u64,
    /// How many leases keep it resident.
    #[serde(default)]
    pub active_leases: u32,
    /// Whether it is pinned in memory.
    #[serde(default)]
    pub pinned: bool,
    /// Its idle TTL, in seconds.
    #[serde(default)]
    pub keep_alive_s: Option<u64>,
    /// How long it has been idle, in seconds.
    #[serde(default)]
    pub idle_seconds: Option<f64>,
    /// When it was loaded, in Unix seconds.
    #[serde(default)]
    pub loaded_at_unix_s: Option<u64>,
    /// How many times it was loaded.
    #[serde(default)]
    pub load_count: Option<u64>,
    /// When the current load began, in Unix milliseconds.
    #[serde(default)]
    pub loading_started_at_unix_ms: Option<u64>,
}

/// `GET /v1/runtime/models`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct RuntimeModelsResponse {
    /// The registered models.
    #[serde(default)]
    pub models: Vec<ModelSnapshot>,
}

/// What `GET /v1/runtime/events` says as each model changes state.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum RuntimeEventPayload {
    /// A model started loading.
    ModelLoading {
        /// The model.
        model_id: String,
        /// Its size, in bytes.
        estimated_bytes: u64,
        /// Whether it is the first load since the server started.
        first_load: Option<bool>,
        /// When the load began, in Unix milliseconds.
        started_at_unix_ms: Option<u64>,
    },
    /// A model became resident.
    ModelLoaded {
        /// The model.
        model_id: String,
        /// What it holds, in bytes.
        allocated_bytes: u64,
        /// What the device holds now, in bytes.
        device_allocated_bytes: u64,
        /// Whether it was the first load since the server started.
        first_load: Option<bool>,
        /// How long the load took, in milliseconds.
        elapsed_ms: Option<u64>,
    },
    /// A model left GPU memory.
    ModelUnloaded {
        /// The model.
        model_id: String,
        /// Why it left (`ttl`, `evicted`, `explicit`).
        reason: String,
        /// What the device holds now, in bytes.
        device_allocated_bytes: u64,
    },
    /// A load failed.
    ModelLoadFailed {
        /// The model.
        model_id: String,
        /// Why.
        reason: String,
        /// Whether it was the first load since the server started.
        first_load: Option<bool>,
        /// How long the attempt took, in milliseconds.
        elapsed_ms: Option<u64>,
    },
}

/// The `snapshot` event of `/v1/runtime/events`: the state before the events
/// that follow it.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeSnapshot {
    /// The runtime's status.
    #[serde(default)]
    pub status: Option<RuntimeStatus>,
    /// The registered models.
    #[serde(default)]
    pub models: Option<Vec<ModelSnapshot>>,
}

/// Formats a byte count as the web Studio does (`12.4 GiB`).
#[must_use]
#[allow(clippy::cast_precision_loss)] // a byte count as a float of GiB: the mantissa is enough
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_should_read_runtime_events_with_their_camel_case_fields() {
        let json = r#"{"type":"modelLoaded","modelId":"qwen4-35b-a3b","allocatedBytes":100,"deviceAllocatedBytes":200,"elapsedMs":12}"#;
        let event: RuntimeEventPayload = serde_json::from_str(json).unwrap();
        assert_eq!(
            event,
            RuntimeEventPayload::ModelLoaded {
                model_id: "qwen4-35b-a3b".to_owned(),
                allocated_bytes: 100,
                device_allocated_bytes: 200,
                first_load: None,
                elapsed_ms: Some(12),
            }
        );
    }

    #[test]
    fn test_should_format_bytes_in_binary_units() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(1023), "1023 B");
        assert_eq!(format_bytes(1024), "1.0 KiB");
        assert_eq!(format_bytes(12_884_901_888), "12.0 GiB");
    }
}
