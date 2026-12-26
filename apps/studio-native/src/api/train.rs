//! The training Studio's API, as the web Studio's `trainApi` asks for it:
//! the reading half is the runs the server recorded, their saved metrics
//! and Before/After samples, and the sessions open now; the quick wizard's
//! half is its presets, the datasets it inspects, cleans and generates, the
//! jobs it starts and follows, and the adapter it mounts, merges and
//! publishes; the lab's half is the sessions it opens, steps by hand,
//! samples from and exports.

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

use crate::api::{
    client::{self, ApiResult},
    encode_path,
};

// --- Reading: the runs, their details, the sessions -------------------------

/// One run in the server's SQLite history.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrainRunRecord {
    /// The run's id.
    pub run_id: String,
    /// What was trained (`sft`, `dpo`, `grpo`).
    pub mode: String,
    /// What the run addressed.
    pub target: String,
    /// The base model.
    pub model: String,
    /// The base's quantization.
    pub quant: String,
    /// The adapter's rank.
    pub rank: usize,
    /// `succeeded`, `failed`, or a run still under way.
    pub status: String,
    /// Where the adapter and its reports were written.
    pub out_dir: String,
    /// The run's metrics summary, as JSON text.
    pub metrics_json: String,
    /// When it began, in Unix seconds.
    pub started_at: i64,
    /// When it ended, in Unix seconds, when it has.
    pub finished_at: Option<i64>,
}

/// `GET /v1/train/runs`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrainRunsResponse {
    /// The runs, newest first.
    pub runs: Vec<TrainRunRecord>,
}

/// One row of a run's saved `metrics.jsonl`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunMetricRow {
    /// The optimizer step.
    #[serde(default)]
    pub step: u64,
    /// The epoch.
    #[serde(default)]
    pub epoch: usize,
    /// `train`, `eval`, `dpo` or `grpo`.
    #[serde(default)]
    pub phase: String,
    /// The negative log-likelihood, when the step measured it.
    pub nll: Option<f64>,
    /// The learning rate.
    pub lr: Option<f64>,
    /// The gradient's L2 norm.
    pub grad_norm: Option<f64>,
    /// The mean reward, for a reinforcement run.
    pub reward_mean: Option<f64>,
    /// The chosen-minus-rejected reward margin, for DPO.
    pub reward_margin: Option<f64>,
}

/// A Before/After pair a finished run saved.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BeforeAfterSample {
    /// The prompt both weights were given.
    #[serde(default)]
    pub prompt: String,
    /// The answer the run was taught.
    #[serde(default)]
    pub expected: String,
    /// What the base model answered.
    #[serde(default)]
    pub base_output: String,
    /// What the fine-tuned model answered.
    #[serde(default)]
    pub tuned_output: String,
}

/// A finished run's report, as it wrote it to `eval_report.json`. Every
/// measure is read on its own, as the web Studio reads it: a report an
/// earlier version wrote without one of them still opens.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SftJobReport {
    /// The architecture that was trained.
    #[serde(default)]
    pub model_type: String,
    /// Where the adapter and the report were written.
    #[serde(default)]
    pub out_dir: String,
    /// How many examples were trained on.
    #[serde(default)]
    pub train_examples: usize,
    /// How many examples were held out.
    #[serde(default)]
    pub val_examples: usize,
    /// The optimizer steps the run took.
    #[serde(default)]
    pub steps_completed: u64,
    /// The passes it made over the data.
    #[serde(default)]
    pub epochs_completed: usize,
    /// Whether it stopped before its last pass, the held-out error no longer
    /// improving.
    #[serde(default)]
    pub early_stopped: bool,
    /// Whether it was cancelled.
    #[serde(default)]
    pub cancelled: bool,
    /// The training NLL at its first step.
    #[serde(default)]
    pub initial_train_nll: f64,
    /// The training NLL at its last.
    #[serde(default)]
    pub final_train_nll: f64,
    /// The held-out NLL before any step, when examples were held out.
    #[serde(default)]
    pub initial_val_nll: Option<f64>,
    /// The least held-out NLL the run saw, when examples were held out.
    #[serde(default)]
    pub best_val_nll: Option<f64>,
    /// How long it took, in seconds.
    #[serde(default)]
    pub elapsed_secs: f64,
    /// The held-out prompts, as the base and the tuned weights answered them.
    #[serde(default)]
    pub comparisons: Vec<BeforeAfterSample>,
}

/// A run's saved curve and report, as `GET /v1/train/runs/{id}/details`
/// answers.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrainRunDetailsResponse {
    /// The run replayed.
    pub run_id: String,
    /// Where its files are.
    pub out_dir: String,
    /// Its steps, in the order they were written.
    #[serde(default)]
    pub metrics: Vec<RunMetricRow>,
    /// The report the run saved, when it has one.
    #[serde(default)]
    pub report: Option<SftJobReport>,
}

/// One interactive training session, as the server words it. The reading
/// pages need only its id to count it; the lab reads the rest.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrainSessionInfo {
    /// The session's id.
    pub session_id: String,
    /// Where the model's files are.
    #[serde(default)]
    pub model_path: String,
    /// The architecture: `qwen2`, `qwen3`, `llama` or `mistral`.
    #[serde(default)]
    pub model_type: String,
    /// The device it trains on.
    #[serde(default)]
    pub device: String,
    /// How many layers the model has.
    #[serde(default)]
    pub num_layers: usize,
    /// The hidden dimension.
    #[serde(default)]
    pub hidden_size: usize,
    /// How many tokens the model knows.
    #[serde(default)]
    pub vocab_size: usize,
    /// How many `LoRA` parameters it trains.
    #[serde(default)]
    pub trainable_params: usize,
    /// The GPU memory the base model takes, in bytes.
    #[serde(default)]
    pub base_memory_bytes: usize,
    /// What the trainer takes beside it (the adapter, the optimizer, the
    /// snapshots), in bytes.
    #[serde(default)]
    pub trainer_memory_bytes: usize,
    /// The optimizer steps it has taken.
    #[serde(default)]
    pub step: u64,
    /// The forward/backward passes accumulated since the gradients were
    /// last zeroed.
    #[serde(default)]
    pub accumulated_micro_batches: usize,
    /// The last sequence number it answered, when it keeps them.
    #[serde(default)]
    pub last_seq: Option<u64>,
    /// The snapshots it holds, by name.
    #[serde(default)]
    pub snapshots: Vec<String>,
    /// When it opened, in Unix seconds.
    #[serde(default)]
    pub created_at_unix_s: u64,
}

/// `GET /v1/train/sessions`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrainSessionsResponse {
    /// The sessions open now.
    pub sessions: Vec<TrainSessionInfo>,
    /// How many the server allows at once.
    pub max_sessions: u32,
}

// --- The wizard: presets, datasets, jobs, the adapter -----------------------

/// One of the base models the wizard offers as a card.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrainPresetInfo {
    /// What a job is started with.
    pub id: String,
    /// The repository it is downloaded from.
    pub repo_id: String,
    /// Its name on the card.
    pub label: String,
    /// Its size in parameters, as the card words it.
    pub params: String,
    /// About how much GPU memory it needs at Q4, in GiB.
    pub approx_vram_q4_gib: f32,
    /// About how large the download is, in GiB.
    pub approx_download_gib: f32,
    /// Whether the server recommends it.
    pub recommended: bool,
    /// Whether its weights are already on this device.
    pub cached: bool,
    /// Where they are, when they are.
    pub cached_path: Option<String>,
    /// What it is good for.
    pub summary: String,
}

/// `GET /v1/train/presets`.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrainPresetsResponse {
    /// The models, the recommended one first.
    pub presets: Vec<TrainPresetInfo>,
    /// Whether the server has a Hugging Face token to publish with.
    pub hf_token_configured: bool,
}

/// The dataset a request reads: inline, with its format, or at a path. The
/// server refuses a field it does not know, so what is left out is not sent.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DatasetSource {
    /// The data itself.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inline_data: Option<String>,
    /// Its format (`jsonl`, `csv`, `tsv`, `md`, `txt`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inline_format: Option<String>,
    /// A dataset's path, or `hf:owner/repo`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data_path: Option<String>,
}

impl DatasetSource {
    /// The inline `data` in `format`.
    #[must_use]
    pub fn inline(data: &str, format: &str) -> Self {
        Self {
            inline_data: Some(data.to_owned()),
            inline_format: Some(format.to_owned()),
            data_path: None,
        }
    }

    /// The dataset at `path`.
    #[must_use]
    pub fn at(path: &str) -> Self {
        Self {
            inline_data: None,
            inline_format: None,
            data_path: Some(path.to_owned()),
        }
    }
}

/// The body of `POST /v1/train/preview`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewDatasetRequest {
    /// The dataset to look at.
    #[serde(flatten)]
    pub source: DatasetSource,
    /// A held-out set to check the data against.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub eval_data_path: Option<String>,
}

/// One example of a dataset, as the server read it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewSampleRow {
    /// What the model is given.
    pub prompt: String,
    /// What it is taught to answer.
    pub completion: String,
}

/// What `POST /v1/train/preview` found in a dataset.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DatasetPreviewResponse {
    /// `sft`, `dpo` or `grpo`, as the data reads.
    pub detected_kind: String,
    /// How many examples it read.
    pub row_count: usize,
    /// How many of them repeat another.
    pub duplicate_count: usize,
    /// How many are empty.
    pub empty_count: usize,
    /// How many of the held-out prompts are also in the training data.
    #[serde(default)]
    pub leakage_count: usize,
    /// A few of those prompts.
    #[serde(default)]
    pub leakage_samples: Vec<String>,
    /// The first examples, as the server read them.
    #[serde(default)]
    pub samples: Vec<PreviewSampleRow>,
    /// What is wrong with the data, in the server's words.
    #[serde(default)]
    pub warnings: Vec<String>,
    /// Whether a job can start on it.
    pub ready: bool,
}

/// The body of `POST /v1/train/clean`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanDatasetRequest {
    /// The dataset to clean.
    #[serde(flatten)]
    pub source: DatasetSource,
}

/// What `POST /v1/train/clean` did to a dataset.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanDatasetResponse {
    /// How many rows went in.
    pub input_rows: usize,
    /// How many are left.
    pub kept_rows: usize,
    /// How many repeats went.
    pub removed_duplicates: usize,
    /// How many rows that could not be read went.
    pub removed_malformed: usize,
    /// How many rows too long for the model went.
    pub removed_truncated: usize,
    /// What is left, as JSONL.
    pub cleaned_jsonl: String,
}

/// The body of `POST /v1/train/synth`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SynthDatasetRequest {
    /// What the examples should teach.
    pub idea: String,
    /// How many to write.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<usize>,
    /// An OpenAI-style API to write them with; the server's own when left
    /// out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_base: Option<String>,
    /// That API's key.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_key: Option<String>,
}

/// What `POST /v1/train/synth` wrote.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SynthDatasetResponse {
    /// How many examples it wrote.
    pub count: usize,
    /// Them, as JSONL.
    pub jsonl: String,
}

/// A training job the wizard started, under way or finished.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrainJobInfo {
    /// The job's id.
    pub job_id: String,
    /// `running`, `completed`, `cancelled` or `failed`.
    pub status: String,
    /// What it is doing: `loading_model`, `tokenizing`, `training`, or
    /// done.
    #[serde(default)]
    pub phase: String,
    /// The phase in the server's words, for the progress banner.
    #[serde(default)]
    pub phase_detail: Option<String>,
    /// The base model.
    pub model: String,
    /// Where the adapter is written.
    pub out_dir: String,
    /// The base's quantization.
    pub quant: String,
    /// The adapter's rank.
    pub rank: usize,
    /// The passes planned.
    pub epochs: usize,
    /// The pass under way, counting from one.
    pub current_epoch: usize,
    /// The steps taken.
    pub step: u64,
    /// The steps planned.
    pub total_steps: usize,
    /// How far along, from nothing to the whole.
    pub progress: f64,
    /// The latest training NLL, once a step measured it.
    #[serde(default)]
    pub train_nll: Option<f64>,
    /// The latest held-out NLL, once one was measured.
    #[serde(default)]
    pub val_nll: Option<f64>,
    /// The least held-out NLL seen so far.
    #[serde(default)]
    pub best_val_nll: Option<f64>,
    /// How fast it trains, in tokens a second.
    #[serde(default)]
    pub tokens_per_sec: Option<f64>,
    /// How long it has run, in seconds.
    #[serde(default)]
    pub elapsed_secs: Option<f64>,
    /// About how long is left, in seconds.
    #[serde(default)]
    pub eta_secs: Option<f64>,
    /// Why the server configured the job as it did.
    #[serde(default)]
    pub rationale: String,
    /// When it began, in Unix seconds.
    pub created_at_unix_s: u64,
    /// Its report, once it finished.
    #[serde(default)]
    pub report: Option<SftJobReport>,
    /// Why it failed, when it did.
    #[serde(default)]
    pub error: Option<String>,
}

impl TrainJobInfo {
    /// Whether it is training now.
    #[must_use]
    pub fn running(&self) -> bool {
        self.status == "running"
    }

    /// Whether it ended well.
    #[must_use]
    pub fn completed(&self) -> bool {
        self.status == "completed"
    }
}

/// What a job's event stream says as it trains. The server names each
/// event's kind in its `type`; a kind this client does not read is
/// [`Self::Other`], and a step or a score without its measure is no event.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TrainJobEvent {
    /// One optimizer step is done.
    Step {
        /// Which step.
        step: u64,
        /// The mean NLL across the mini-batch.
        train_nll: f64,
    },
    /// The held-out examples were scored.
    Eval {
        /// The step at which they were, when the event says.
        #[serde(default)]
        step: Option<u64>,
        /// The pass at which they were, when the event says.
        #[serde(default)]
        epoch: Option<usize>,
        /// Their mean NLL.
        val_nll: f64,
    },
    /// The Before/After samples are ready.
    Comparison {
        /// Them.
        samples: Vec<BeforeAfterSample>,
    },
    /// The job ended, well or not.
    Completed,
    /// A kind this client does not read.
    #[serde(other)]
    Other,
}

/// `GET /v1/train/jobs`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
struct TrainJobsResponse {
    /// The jobs, newest first.
    jobs: Vec<TrainJobInfo>,
}

/// The body of `POST /v1/train/jobs`. The server refuses a field it does
/// not know, so what is left out is not sent.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StartTrainJobRequest {
    /// The base model: a preset's id, a directory, or a repository.
    pub model: String,
    /// Where the adapter is written.
    pub out_dir: String,
    /// A dataset's path, or `hf:owner/repo`, when the data is not inline.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data_path: Option<String>,
    /// The data itself, when it is inline.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inline_data: Option<String>,
    /// The inline data's format.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inline_format: Option<String>,
    /// A held-out set that replaces the automatic split.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub eval_data_path: Option<String>,
    /// The quantization, when the server is not to choose.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quant: Option<String>,
    /// The rank, when the server is not to choose.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rank: Option<usize>,
    /// The passes, when the server is not to choose.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub epochs: Option<usize>,
    /// The verifier that scores a reinforcement run's answers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reward: Option<String>,
    /// Which layers the adapter trains, when not all.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub targets: Option<String>,
    /// The noise put on the embeddings, when any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub neftune_alpha: Option<f64>,
    /// An adapter to continue from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub init_adapter: Option<String>,
    /// The system prompt every example is given.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system_prompt: Option<String>,
}

/// The body of `POST /v1/train/jobs/{id}/compare`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompareJobRequest {
    /// The prompt both weights answer.
    pub prompt: String,
    /// How many tokens each may write.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_new_tokens: Option<usize>,
    /// The system prompt both are given.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system_prompt: Option<String>,
}

/// What a comparison answered.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompareJobResponse {
    /// The prompt asked.
    pub prompt: String,
    /// What the base model answered.
    pub base_output: String,
    /// What the fine-tuned model answered.
    pub tuned_output: String,
    /// How long the base took, in milliseconds.
    pub base_ms: u64,
    /// How long the tuned one took.
    pub tuned_ms: u64,
}

/// The body of `POST /v1/train/jobs/{id}/mount`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MountJobAdapterRequest {
    /// What the adapter is called by.
    pub name: String,
}

/// The adapter the server mounted.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MountedAdapterResponse {
    /// Whether it is mounted.
    pub mounted: bool,
    /// Its name.
    pub name: String,
    /// The base model it trains.
    pub model: String,
    /// Where it is.
    pub adapter_dir: String,
    /// The base's quantization.
    pub quant: String,
    /// The endpoint that chats with it.
    pub endpoint: String,
}

/// One turn of a chat with the mounted adapter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MountedChatMessage {
    /// `user`, `assistant` or `system`.
    pub role: String,
    /// What was said.
    pub content: String,
}

/// The body of `POST /v1/train/mounted/chat`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MountedChatRequest {
    /// The conversation so far.
    pub messages: Vec<MountedChatMessage>,
    /// Whether the adapter answers, or the base model alone.
    pub use_adapter: bool,
    /// How many tokens it may write.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_new_tokens: Option<usize>,
    /// How adventurous it is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f64>,
    /// The system prompt, when the adapter's own is not used.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system_prompt: Option<String>,
}

/// A reply from the mounted adapter.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MountedChatResponse {
    /// What it said.
    pub reply: String,
    /// How long it took, in milliseconds.
    pub latency_ms: u64,
    /// Whether the adapter answered.
    pub using_adapter: bool,
    /// Its name.
    pub adapter_name: String,
}

/// The body of `POST /v1/train/merge`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeAdapterRequest {
    /// The base model.
    pub model: String,
    /// The adapter to fuse into it.
    pub adapter_dir: String,
    /// Where the standalone model is written.
    pub out_dir: String,
}

/// What `POST /v1/train/merge` wrote.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeAdapterResponse {
    /// Where the standalone model is.
    pub out_dir: String,
    /// How many files it is in.
    pub shards_written: usize,
    /// How many projections the adapter was fused into.
    pub fused_projections: usize,
    /// How many tensors were written.
    pub total_tensors: usize,
    /// How many bytes they are.
    pub total_bytes: u64,
    /// The adapter's rank.
    pub rank: usize,
    /// How strongly the adapter is applied.
    pub scale: f32,
}

/// The body of `POST /v1/train/push`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PushTrainArtifactRequest {
    /// The directory to publish.
    pub path: String,
    /// The repository to publish it to.
    pub repo_id: String,
    /// Whether it is a dataset; an adapter when not.
    pub is_dataset: bool,
    /// Whether the repository is private.
    pub private: bool,
    /// A write token, when the server has none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
}

/// What `POST /v1/train/push` published.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PushHubReport {
    /// The repository it went to.
    pub repo_id: String,
    /// Where it can be seen.
    pub repo_url: String,
    /// The commit it made, when the Hub says.
    pub commit_url: Option<String>,
    /// How many small files went.
    pub regular_files: usize,
    /// How many large ones.
    pub lfs_files: usize,
    /// How many bytes in all.
    pub total_bytes: u64,
}

/// `POST path` with `body`, and what the server answered.
async fn post<T: DeserializeOwned>(path: &str, body: &impl Serialize) -> ApiResult<T> {
    client::write("POST", path, &client::json(body)?).await
}

/// The runs the server recorded, newest first.
///
/// # Errors
///
/// When the server cannot answer or its JSON cannot be read.
pub async fn runs(limit: usize) -> ApiResult<Vec<TrainRunRecord>> {
    client::get::<TrainRunsResponse>(&format!("/v1/train/runs?limit={limit}"))
        .await
        .map(|response| response.runs)
}

/// A run's saved metrics and Before/After samples.
///
/// # Errors
///
/// When the run is not there, or the server cannot answer.
pub async fn run_details(run_id: &str) -> ApiResult<TrainRunDetailsResponse> {
    client::get(&format!("/v1/train/runs/{}/details", encode_path(run_id))).await
}

/// The interactive training sessions open now.
///
/// # Errors
///
/// When the server cannot answer or its JSON cannot be read.
pub async fn sessions() -> ApiResult<TrainSessionsResponse> {
    client::get("/v1/train/sessions").await
}

/// The base models the wizard offers, and whether the server has a token to
/// publish with.
///
/// # Errors
///
/// When the server cannot answer or its JSON cannot be read.
pub async fn presets() -> ApiResult<TrainPresetsResponse> {
    client::get("/v1/train/presets").await
}

/// What the server finds in a dataset before a job starts on it.
///
/// # Errors
///
/// When the server cannot answer, or the dataset cannot be read.
pub async fn preview_dataset(request: &PreviewDatasetRequest) -> ApiResult<DatasetPreviewResponse> {
    post("/v1/train/preview", request).await
}

/// A dataset without its repeats and unreadable rows.
///
/// # Errors
///
/// When the server cannot answer, or the dataset cannot be read.
pub async fn clean_dataset(request: &CleanDatasetRequest) -> ApiResult<CleanDatasetResponse> {
    post("/v1/train/clean", request).await
}

/// Examples a model writes from an idea.
///
/// # Errors
///
/// When the server cannot answer, or the API asked to write them cannot.
pub async fn synth_dataset(request: &SynthDatasetRequest) -> ApiResult<SynthDatasetResponse> {
    post("/v1/train/synth", request).await
}

/// The training jobs the server remembers, newest first.
///
/// # Errors
///
/// When the server cannot answer or its JSON cannot be read.
pub async fn jobs() -> ApiResult<Vec<TrainJobInfo>> {
    client::get::<TrainJobsResponse>("/v1/train/jobs")
        .await
        .map(|response| response.jobs)
}

/// Starts a training job, and the job as it stands.
///
/// # Errors
///
/// When the server refuses the job (a model it cannot find, a slot it does
/// not have), or cannot answer.
pub async fn start_job(request: &StartTrainJobRequest) -> ApiResult<TrainJobInfo> {
    post("/v1/train/jobs", request).await
}

/// Stops a job that is running, or forgets one that is finished.
///
/// # Errors
///
/// When the job is not there, or the server cannot answer.
pub async fn delete_job(job_id: &str) -> ApiResult<()> {
    client::send_ok("DELETE", &job_path("", job_id), "").await
}

/// The base and the fine-tuned model's answers to one new prompt.
///
/// # Errors
///
/// When the job is not there or has not finished, or the server cannot
/// answer.
pub async fn compare_job(
    job_id: &str,
    request: &CompareJobRequest,
) -> ApiResult<CompareJobResponse> {
    post(&job_path("/compare", job_id), request).await
}

/// Mounts a finished job's adapter for live chat.
///
/// # Errors
///
/// When the job is not there or has not finished, the GPU has no room, or
/// the server cannot answer.
pub async fn mount_adapter(
    job_id: &str,
    request: &MountJobAdapterRequest,
) -> ApiResult<MountedAdapterResponse> {
    post(&job_path("/mount", job_id), request).await
}

/// Lets the mounted adapter go.
///
/// # Errors
///
/// When the server cannot answer.
pub async fn unmount_adapter() -> ApiResult<()> {
    client::send_ok("DELETE", "/v1/train/mounted", "").await
}

/// One turn of chat with the mounted adapter.
///
/// # Errors
///
/// When nothing is mounted, or the server cannot answer.
pub async fn chat_mounted(request: &MountedChatRequest) -> ApiResult<MountedChatResponse> {
    post("/v1/train/mounted/chat", request).await
}

/// Fuses an adapter into a standalone model.
///
/// # Errors
///
/// When the model or the adapter is not there, or the server cannot answer.
pub async fn merge_adapter(request: &MergeAdapterRequest) -> ApiResult<MergeAdapterResponse> {
    post("/v1/train/merge", request).await
}

/// Publishes a directory to the Hugging Face Hub.
///
/// # Errors
///
/// When there is no token to publish with, the Hub refuses, or the server
/// cannot answer.
pub async fn push_artifact(request: &PushTrainArtifactRequest) -> ApiResult<PushHubReport> {
    post("/v1/train/push", request).await
}

/// `/v1/train/jobs/{id}` followed by `suffix`.
fn job_path(suffix: &str, job_id: &str) -> String {
    format!(
        "/v1/train/jobs/{job_id}{suffix}",
        job_id = encode_path(job_id)
    )
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::{DatasetSource, PreviewDatasetRequest, TrainJobEvent};

    #[test]
    fn test_should_send_only_what_a_request_sets() {
        // The server refuses a field it does not know: a preview of inline
        // data names the data and its format, and nothing of a path.
        let preview = PreviewDatasetRequest {
            source: DatasetSource::inline("question,answer\n", "csv"),
            eval_data_path: None,
        };
        assert_eq!(
            serde_json::to_string(&preview).unwrap(),
            r#"{"inlineData":"question,answer\n","inlineFormat":"csv"}"#
        );
        let path = PreviewDatasetRequest {
            source: DatasetSource::at("./train.parquet"),
            eval_data_path: Some("./eval.jsonl".to_owned()),
        };
        assert_eq!(
            serde_json::to_string(&path).unwrap(),
            r#"{"dataPath":"./train.parquet","evalDataPath":"./eval.jsonl"}"#
        );
    }

    #[test]
    fn test_should_ask_a_session_for_a_step_and_a_sample_as_the_web_studio_does() {
        use super::{ForwardBackwardRequest, SampleRequest, SampledCompletion};
        let step = ForwardBackwardRequest::one("Why?", " Because.");
        assert_eq!(
            serde_json::to_string(&step).unwrap(),
            r#"{"examples":[{"prompt":"Why?","completion":" Because."}],"loss":{"type":"cross_entropy"},"zeroGrad":true}"#
        );
        let sample = SampleRequest::one("Why?", 48, "base");
        assert_eq!(
            serde_json::to_string(&sample).unwrap(),
            r#"{"prompts":[{"prompt":"Why?"}],"n":1,"maxNewTokens":48,"temperature":0.0,"weights":"base","decode":true}"#
        );
        // What a sample wrote: its words when it was decoded, else its ids.
        let decoded: SampledCompletion = serde_json::from_str(
            r#"{"promptIndex":0,"completionIds":[20,21],"samplingLogprobs":[-1.5,-0.5],"entropies":[1.0,3.0],"finishedEos":false,"text":" Paris."}"#,
        )
        .unwrap();
        assert_eq!(decoded.words(), " Paris.");
        assert_eq!(decoded.mean_logprob(), -1.0);
        assert_eq!(decoded.mean_entropy(), 2.0);
        let ids: SampledCompletion = serde_json::from_str(r#"{"completionIds":[20,21]}"#).unwrap();
        assert_eq!(ids.words(), "20, 21");
        assert_eq!(ids.mean_logprob(), 0.0);
    }

    #[test]
    fn test_should_read_the_events_of_a_job_and_nothing_else() {
        let step = r#"{"type":"step","epoch":1,"epochs":2,"step":3,"totalSteps":10,"progress":0.3,"lr":0.001,"train_nll":1.25,"grad_norm":0.5,"tok_per_sec":120.0}"#;
        assert_eq!(
            serde_json::from_str::<TrainJobEvent>(step).unwrap(),
            TrainJobEvent::Step {
                step: 3,
                train_nll: 1.25
            }
        );
        // An eval says its score; where it ran is the client's to guess.
        let eval = r#"{"type":"eval","epoch":1,"val_nll":1.1}"#;
        assert_eq!(
            serde_json::from_str::<TrainJobEvent>(eval).unwrap(),
            TrainJobEvent::Eval {
                step: None,
                epoch: Some(1),
                val_nll: 1.1
            }
        );
        assert_eq!(
            serde_json::from_str::<TrainJobEvent>(r#"{"type":"completed"}"#).unwrap(),
            TrainJobEvent::Completed
        );
        assert_eq!(
            serde_json::from_str::<TrainJobEvent>(r#"{"type":"started","total_steps":9}"#).unwrap(),
            TrainJobEvent::Other
        );
        // A step without its measure is no event, as the web Studio's
        // check of the number says.
        assert!(serde_json::from_str::<TrainJobEvent>(r#"{"type":"step","step":3}"#).is_err());
        assert!(serde_json::from_str::<TrainJobEvent>("not json").is_err());
    }
}

// --- The lab: the sessions ---------------------------------------------------

/// The body of `POST /v1/train/sessions`: what a session is opened with.
/// The server refuses a field it does not know, and sets the rest itself.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateSessionRequest {
    /// A model directory, or a preset the server knows.
    pub model: String,
    /// The base's quantization: `q4`, `q8` or `bf16`.
    pub quant: String,
    /// The adapter's rank.
    pub rank: usize,
    /// How much faster the adapter's `B` matrices learn than its `A`.
    pub lora_plus: f64,
    /// Whether the optimizer keeps its state in eight bits.
    pub optim_8bit: bool,
}

/// One sequence to differentiate, as its text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SequenceInput {
    /// What the model is given.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    /// What it is taught to answer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub completion: Option<String>,
}

impl SequenceInput {
    /// The pair of a `prompt` and its `completion`.
    #[must_use]
    pub fn text(prompt: &str, completion: &str) -> Self {
        Self {
            prompt: Some(prompt.to_owned()),
            completion: Some(completion.to_owned()),
        }
    }
}

/// Which loss a backward pass differentiates: the web Studio names it as
/// the server's own enum does, by its `type`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LossSpec {
    /// `cross_entropy` or `linear`.
    #[serde(rename = "type")]
    pub kind: String,
}

/// The body of `POST /v1/train/sessions/{id}/forward_backward`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ForwardBackwardRequest {
    /// The sequences to differentiate (`1..=64`).
    pub examples: Vec<SequenceInput>,
    /// The loss.
    pub loss: LossSpec,
    /// Whether the gradients accumulated before are zeroed first.
    pub zero_grad: bool,
}

impl ForwardBackwardRequest {
    /// One pair of text, with the cross-entropy loss, on gradients zeroed
    /// first: the step the web Studio's lab runs.
    #[must_use]
    pub fn one(prompt: &str, completion: &str) -> Self {
        Self {
            examples: vec![SequenceInput::text(prompt, completion)],
            loss: LossSpec {
                kind: "cross_entropy".to_owned(),
            },
            zero_grad: true,
        }
    }
}

/// What a forward and backward pass measured, as
/// `POST /v1/train/sessions/{id}/forward_backward` answers.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForwardBackwardResult {
    /// The losses of the sequences, summed.
    #[serde(default)]
    pub total_loss: f64,
    /// The mean NLL over every supervised token.
    #[serde(default)]
    pub mean_nll: f64,
    /// How many tokens were supervised.
    #[serde(default)]
    pub supervised_tokens: usize,
    /// The passes accumulated since the gradients were last zeroed.
    #[serde(default)]
    pub accumulated_micro_batches: usize,
    /// Whether the server answered from its cache of an earlier call.
    #[serde(default)]
    pub replayed: bool,
}

/// What an optimizer step did, as `POST /v1/train/sessions/{id}/optim_step`
/// answers.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OptimStepResult {
    /// The step count once it is taken.
    pub step: u64,
    /// The learning rate it applied.
    #[serde(default)]
    pub lr: f32,
    /// The gradient's L2 norm before it was clipped.
    #[serde(default)]
    pub grad_norm: f32,
    /// How far it was clipped, at most one.
    #[serde(default)]
    pub grad_scale: f32,
    /// Whether the server answered from its cache of an earlier call.
    #[serde(default)]
    pub replayed: bool,
}

/// One prompt to sample from, as its text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SamplePrompt {
    /// The prompt's text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
}

/// The body of `POST /v1/train/sessions/{id}/sample`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SampleRequest {
    /// The prompts (`1..=32`).
    pub prompts: Vec<SamplePrompt>,
    /// How many completions each gives.
    pub n: usize,
    /// The most tokens a completion may run to.
    pub max_new_tokens: usize,
    /// How adventurous the sampling is; zero takes the likeliest token.
    pub temperature: f64,
    /// Which weights answer: `base`, `current`, or `snapshot:<name>`.
    pub weights: String,
    /// Whether the completions come decoded as text beside their ids.
    pub decode: bool,
}

impl SampleRequest {
    /// One completion of a prompt, greedily, from `weights`, as the web
    /// Studio's A/B comparison samples.
    #[must_use]
    pub fn one(prompt: &str, max_new_tokens: usize, weights: &str) -> Self {
        Self {
            prompts: vec![SamplePrompt {
                prompt: Some(prompt.to_owned()),
            }],
            n: 1,
            max_new_tokens,
            temperature: 0.0,
            weights: weights.to_owned(),
            decode: true,
        }
    }
}

/// One sampled completion.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SampledCompletion {
    /// Which prompt of the request it answers.
    #[serde(default)]
    pub prompt_index: usize,
    /// The ids the prompt was given as.
    #[serde(default)]
    pub prompt_ids: Vec<u32>,
    /// The ids it wrote.
    #[serde(default)]
    pub completion_ids: Vec<u32>,
    /// Each written token's log-probability.
    #[serde(default)]
    pub sampling_logprobs: Vec<f32>,
    /// Each written token's entropy, in nats.
    #[serde(default)]
    pub entropies: Vec<f32>,
    /// Whether it stopped at a stop token.
    #[serde(default)]
    pub finished_eos: bool,
    /// What it wrote, as text, when the request asked for it decoded.
    #[serde(default)]
    pub text: Option<String>,
}

impl SampledCompletion {
    /// Its words, or its token ids when it was not decoded.
    #[must_use]
    pub fn words(&self) -> String {
        self.text.clone().unwrap_or_else(|| {
            self.completion_ids
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        })
    }

    /// The mean of its tokens' log-probabilities; zero when it wrote none.
    #[must_use]
    pub fn mean_logprob(&self) -> f32 {
        mean(&self.sampling_logprobs)
    }

    /// The mean of its tokens' entropies; zero when it wrote none.
    #[must_use]
    pub fn mean_entropy(&self) -> f32 {
        mean(&self.entropies)
    }
}

/// The mean of `values`, zero when there are none.
#[allow(
    clippy::cast_precision_loss,
    reason = "a count of samples, as a divisor"
)]
fn mean(values: &[f32]) -> f32 {
    values.iter().sum::<f32>() / values.len().max(1) as f32
}

/// What sampling answered, as `POST /v1/train/sessions/{id}/sample` does.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SampleResult {
    /// The weights that answered.
    #[serde(default)]
    pub weights: String,
    /// The completions, in the order of the prompts.
    #[serde(default)]
    pub completions: Vec<SampledCompletion>,
}

/// One event of a session's stream: what happened, at which step, when, and
/// what it measured. The stream names each event's `kind` in its `event:`
/// line, and says the same in the data.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrainEventRecord {
    /// The session it happened in.
    #[serde(default)]
    pub session_id: String,
    /// What happened: `forward_backward`, `optim_step`, `sample`, `snapshot`,
    /// `restore`, `save_state`, `load_state`, `export`, `session_closed`, or
    /// a kind this client does not read.
    #[serde(default)]
    pub kind: String,
    /// The step the session was at.
    #[serde(default)]
    pub step: u64,
    /// When it happened, in Unix milliseconds.
    #[serde(default)]
    pub timestamp_ms: u64,
    /// What it measured, as the server words it.
    #[serde(default)]
    pub data: Value,
}

impl TrainEventRecord {
    /// A measure the event carries, when it carries a number by that name.
    #[must_use]
    pub fn measure(&self, name: &str) -> Option<f64> {
        self.data.get(name).and_then(Value::as_f64)
    }
}

/// Opens a training session on a model, and the session as it stands.
///
/// # Errors
///
/// When the server refuses it (a model it cannot find, a slot it does not
/// have), or cannot answer.
pub async fn create_session(request: &CreateSessionRequest) -> ApiResult<TrainSessionInfo> {
    post("/v1/train/sessions", request).await
}

/// Closes a session and releases its GPU memory.
///
/// # Errors
///
/// When the session is not there, or the server cannot answer.
pub async fn delete_session(session_id: &str) -> ApiResult<()> {
    client::send_ok(
        "DELETE",
        &format!("/v1/train/sessions/{}", encode_path(session_id)),
        "",
    )
    .await
}

/// Runs a forward and a backward pass over the sequences, accumulating
/// their gradients.
///
/// # Errors
///
/// When the session is not there, the sequences cannot be read, or the
/// server cannot answer.
pub async fn forward_backward(
    session_id: &str,
    request: &ForwardBackwardRequest,
) -> ApiResult<ForwardBackwardResult> {
    post(&session_path(session_id, "/forward_backward"), request).await
}

/// Takes one optimizer step at the learning rate.
///
/// # Errors
///
/// When the session is not there, or the server cannot answer.
pub async fn optim_step(session_id: &str, lr: f64) -> ApiResult<OptimStepResult> {
    post(
        &session_path(session_id, "/optim_step"),
        &json!({ "lr": lr }),
    )
    .await
}

/// Samples completions from a session's weights.
///
/// # Errors
///
/// When the session is not there, or the server cannot answer.
pub async fn sample(session_id: &str, request: &SampleRequest) -> ApiResult<SampleResult> {
    post(&session_path(session_id, "/sample"), request).await
}

/// Writes a session's adapter as a Hugging Face PEFT directory.
///
/// # Errors
///
/// When the session is not there, the directory cannot be written, or the
/// server cannot answer.
pub async fn export_session(session_id: &str, out_dir: &str) -> ApiResult<()> {
    post::<Value>(
        &session_path(session_id, "/export"),
        &json!({ "outDir": out_dir }),
    )
    .await
    .map(|_| ())
}

/// `/v1/train/sessions/{id}` followed by `suffix`.
fn session_path(session_id: &str, suffix: &str) -> String {
    format!(
        "/v1/train/sessions/{session_id}{suffix}",
        session_id = encode_path(session_id)
    )
}
