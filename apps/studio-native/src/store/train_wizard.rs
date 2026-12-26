//! The Quick Train wizard's state: the data it is given, the model it
//! trains, the job it follows and what becomes of the adapter. The web
//! Studio's component keeps all of this in its own hooks, reads its jobs
//! every three seconds while it is shown and follows the active job's
//! events; so does this, in one signal written through the functions below.
//! What goes wrong, and what goes well enough to say, go to the page's own
//! error and notice, as the web's `onError` and `onNotice` do.

use std::{cell::RefCell, path::Path, rc::Rc, time::Duration};

use nsh_core::{file_dialog::FileFilter, prelude::*};
use serde_json::{Value, json};

use crate::{
    api::{
        self, encode_path,
        sse::{SseEvent, StreamRequest},
        train::{
            BeforeAfterSample, CleanDatasetRequest, CompareJobRequest, CompareJobResponse,
            DatasetPreviewResponse, DatasetSource, MergeAdapterRequest, MergeAdapterResponse,
            MountJobAdapterRequest, MountedChatMessage, MountedChatRequest, PreviewDatasetRequest,
            PushHubReport, PushTrainArtifactRequest, StartTrainJobRequest, SynthDatasetRequest,
            TrainJobEvent, TrainJobInfo, TrainPresetInfo, TrainRunDetailsResponse, chat_mounted,
            clean_dataset, compare_job, delete_job, jobs as read_jobs, merge_adapter,
            mount_adapter, presets, preview_dataset, push_artifact, run_details, start_job,
            synth_dataset, unmount_adapter,
        },
    },
    store::{
        Pause, Tab, ask_for_file, spawn_app, spawn_app_task, stream_headers,
        train::{self, TrainView},
        url,
    },
};

/// How long a stream must hold to count as sound, so that the next one is
/// opened soon after it goes rather than after a long pause.
const HEALTHY_STREAM: Duration = Duration::from_secs(10);

/// How often the jobs are read while the wizard is shown, as the web
/// Studio's interval has it.
const POLL_EVERY: Duration = Duration::from_secs(3);

/// How long the inline data may settle before it is looked at: the web
/// Studio's debounce.
const PREVIEW_AFTER: Duration = Duration::from_millis(450);

/// How long "Copied" stays said.
const COPIED_FOR: Duration = Duration::from_millis(1800);

/// The most points of the curve kept, the oldest leaving first.
const CURVE_POINTS: usize = 240;

/// The most inline data the server takes, in bytes. A file larger than it is
/// not read into the field: the server would refuse it, and a field that
/// size would be slow to edit.
const MAX_INLINE_DATA_BYTES: u64 = 8 * 1024 * 1024;

/// How many tokens a comparison's answers may run to.
const COMPARE_TOKENS: usize = 96;

/// How many tokens a turn of the live chat may write.
const CHAT_TOKENS: usize = 160;

/// How adventurous the live chat is.
const CHAT_TEMPERATURE: f64 = 0.2;

/// The dataset the Hugging Face field opens on.
pub const HF_DEFAULT: &str = "hf:tatsu-lab/alpaca";

/// The web Studio's two public datasets to try, with their names.
pub const HF_EXAMPLES: [(&str, &str); 2] = [
    ("hf:tatsu-lab/alpaca", "Alpaca (52k instructions)"),
    ("hf:databricks/databricks-dolly-15k", "Dolly 15k (Q&A)"),
];

/// Where the wizard's training data comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DataMode {
    /// Pasted into the wizard, or read from a file.
    #[default]
    Inline,
    /// Written by a model from an idea.
    Synth,
    /// A Hugging Face dataset, named `hf:owner/repo`.
    Hf,
    /// A local Parquet or tokenized file.
    Path,
}

impl DataMode {
    /// The modes with the words the web Studio's switch gives them.
    pub const CHOICES: [(Self, &'static str); 4] = [
        (Self::Inline, "Paste / Upload"),
        (Self::Synth, "AI Generate"),
        (Self::Hf, "HuggingFace (hf:)"),
        (Self::Path, "Local Parquet / File"),
    ];
}

/// The format inline data is read as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InlineFormat {
    /// Comma-separated, with a header.
    Csv,
    /// One JSON object a line.
    Jsonl,
    /// Tab-separated, with a header.
    Tsv,
    /// Markdown documents.
    Md,
    /// Plain text.
    Txt,
}

impl InlineFormat {
    /// The formats with the select's words for them and the wire's.
    pub const CHOICES: [(Self, &'static str, &'static str); 5] = [
        (Self::Csv, "CSV", "csv"),
        (Self::Jsonl, "JSONL (OpenAI / ShareGPT / Alpaca)", "jsonl"),
        (Self::Tsv, "TSV", "tsv"),
        (Self::Md, "Markdown", "md"),
        (Self::Txt, "Plain Text", "txt"),
    ];

    /// The wire's word for the format.
    #[must_use]
    pub fn wire(self) -> &'static str {
        Self::CHOICES
            .iter()
            .find(|(format, _, _)| *format == self)
            .map_or("jsonl", |(_, _, wire)| *wire)
    }

    /// The format the wire names, when it names one.
    #[must_use]
    pub fn from_wire(wire: &str) -> Option<Self> {
        Self::CHOICES
            .iter()
            .find(|(_, _, known)| *known == wire)
            .map(|(format, _, _)| *format)
    }

    /// A file's format from its name; JSONL when the name says none of them,
    /// as the web Studio's upload reads it.
    #[must_use]
    pub fn of_file(name: &str) -> Self {
        let lower = name.to_ascii_lowercase();
        Self::CHOICES
            .iter()
            .find(|(_, _, wire)| lower.ends_with(&format!(".{wire}")))
            .map_or(Self::Jsonl, |(format, _, _)| *format)
    }
}

/// A dataset the wizard offers to fill its field with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sample {
    /// Ten support tickets to classify into JSON.
    Sft,
    /// Ten prompts with a crisp answer and a long-winded one.
    Dpo,
    /// Ten sums with their answers, for a rule to score.
    Grpo,
}

impl Sample {
    /// The samples with the words the web Studio's buttons give them.
    pub const CHOICES: [(Self, &'static str); 3] = [
        (Self::Sft, "SFT Sample (JSON)"),
        (Self::Dpo, "DPO Sample (Style)"),
        (Self::Grpo, "GRPO Sample (Rule RL)"),
    ];

    /// What the web Studio's button that fills in the sample says.
    #[must_use]
    pub fn label(self) -> &'static str {
        Self::CHOICES
            .iter()
            .find(|(sample, _)| *sample == self)
            .map_or("", |(_, label)| *label)
    }

    /// The sample's text, the format it is in, and the rule it scores with
    /// when it has one.
    #[must_use]
    pub fn data(self) -> (String, InlineFormat, Option<&'static str>) {
        match self {
            Self::Sft => (SAMPLE_CSV.to_owned(), InlineFormat::Csv, None),
            Self::Dpo => (lines(&dpo_rows()), InlineFormat::Jsonl, None),
            Self::Grpo => (lines(&grpo_rows()), InlineFormat::Jsonl, Some("exact")),
        }
    }
}

/// The quantization of the base model while it trains.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Quant {
    /// The server chooses.
    #[default]
    Auto,
    /// A quarter of the memory: the least a single GPU needs.
    Q4,
    /// Nearly the full precision, at half the memory.
    Q8,
    /// The full precision.
    Bf16,
}

impl Quant {
    /// The choices with the select's words for them.
    pub const CHOICES: [(Self, &'static str); 4] = [
        (Self::Auto, "Auto (Recommended)"),
        (Self::Q4, "Q4 · Low VRAM"),
        (Self::Q8, "Q8 · Balanced"),
        (Self::Bf16, "BF16 · Full Precision"),
    ];

    /// The wire's word for it; nothing for the server to choose.
    #[must_use]
    pub fn wire(self) -> Option<&'static str> {
        match self {
            Self::Auto => None,
            Self::Q4 => Some("q4"),
            Self::Q8 => Some("q8"),
            Self::Bf16 => Some("bf16"),
        }
    }

    /// The one the select names, when it names one.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Self::CHOICES
            .iter()
            .find(|(quant, _)| quant.key() == key)
            .map(|(quant, _)| *quant)
    }

    /// What the select calls it.
    #[must_use]
    pub fn key(self) -> &'static str {
        self.wire().unwrap_or("auto")
    }
}

/// Which of the model's layers the adapter trains.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Targets {
    /// Every projection: the best quality.
    #[default]
    All,
    /// The attention projections only: faster.
    Attn,
    /// The MLP's only: where domain facts live.
    Mlp,
}

impl Targets {
    /// The choices with the select's words for them.
    pub const CHOICES: [(Self, &'static str); 3] = [
        (Self::All, "All Layers (Best Quality)"),
        (Self::Attn, "Attention Only (Faster)"),
        (Self::Mlp, "MLP Only (Domain Facts)"),
    ];

    /// The wire's word for them; nothing when all are trained, which is the
    /// server's own choice.
    #[must_use]
    pub fn wire(self) -> Option<&'static str> {
        match self {
            Self::All => None,
            Self::Attn => Some("attn"),
            Self::Mlp => Some("mlp"),
        }
    }

    /// The one the select names, when it names one.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Self::CHOICES
            .iter()
            .find(|(targets, _)| targets.key() == key)
            .map(|(targets, _)| *targets)
    }

    /// What the select calls it.
    #[must_use]
    pub fn key(self) -> &'static str {
        self.wire().unwrap_or("all")
    }
}

/// The noise put on the embeddings, with the select's words for it.
pub const NEFTUNE_CHOICES: [(f64, &str); 3] = [
    (0.0, "Off (0.0)"),
    (5.0, "Standard (5.0 · Small Data)"),
    (10.0, "Strong (10.0)"),
];

/// One point of the job's curve.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LossPoint {
    /// The step it was measured at.
    pub step: u64,
    /// The training NLL there, when a step reported it.
    pub train_nll: Option<f64>,
    /// The held-out NLL there, when the step was scored.
    pub val_nll: Option<f64>,
}

/// One turn of the live chat with the mounted adapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatTurn {
    /// Who said it: `user` or `assistant`.
    pub role: &'static str,
    /// What was said.
    pub content: String,
    /// How long the reply took, in milliseconds, when it was one.
    pub latency_ms: Option<u64>,
    /// Whether the adapter answered, when it was a reply.
    pub using_adapter: Option<bool>,
}

/// What was put on the clipboard last, for its button to say so.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Copied {
    /// The run's `train.yaml`.
    Yaml,
    /// The command that repeats the run.
    Cli,
}

/// How a finished job's diagnosis reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// The held-out error fell well: the model generalizes.
    Good,
    /// It fell little, or not at all: the data may be too small or noisy.
    Warn,
    /// Nothing was held out, so only the training error is known.
    Info,
}

/// What a finished job's measures say in plain words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnosis {
    /// How it reads.
    pub tone: Tone,
    /// The first line.
    pub headline: String,
    /// What to make of it.
    pub detail: String,
}

/// The web Studio's sample of support tickets to classify.
const SAMPLE_CSV: &str = r#"question,answer
"Classify: My invoice #4021 was double charged.","{""category"":""billing"",""priority"":""high""}"
"Classify: How do I reset my API token?","{""category"":""account"",""priority"":""normal""}"
"Classify: Package arrived damaged in transit.","{""category"":""shipping"",""priority"":""high""}"
"Classify: Can I upgrade from Pro to Team?","{""category"":""billing"",""priority"":""normal""}"
"Classify: Login returns 500 on Safari.","{""category"":""bug"",""priority"":""high""}"
"Classify: Where can I download my VAT receipt?","{""category"":""billing"",""priority"":""low""}"
"Classify: Feature request: dark mode export.","{""category"":""feature"",""priority"":""low""}"
"Classify: Webhook delivery timed out twice.","{""category"":""bug"",""priority"":""high""}"
"Classify: Need to update my credit card expiration.","{""category"":""billing"",""priority"":""normal""}"
"Classify: Exported CSV has broken UTF-8 headers.","{""category"":""bug"",""priority"":""high""}"
"#;

/// The web Studio's sample of preference pairs: a prompt, the answer to
/// prefer and one to move away from.
const DPO_ROWS: [(&str, &str, &str); 10] = [
    (
        "Summarize in one crisp sentence: How does LoRA reduce fine-tuning GPU memory?",
        "LoRA freezes the base model weights and trains tiny low-rank adapter matrices, cutting \
         memory by 4x or more.",
        "Well, that is a very interesting question! There are many things to consider when \
         talking about LoRA and deep learning models in general, so let me begin with a long \
         history of neural networks...",
    ),
    (
        "Summarize in one crisp sentence: Why use Q4 quantization for single-GPU training?",
        "Q4 compresses frozen base weights to 4 bits per parameter so larger models fit \
         comfortably on one GPU.",
        "Sure! Here is a comprehensive 10-point essay exploring every aspect of numerical \
         representations...",
    ),
    (
        "Summarize in one crisp sentence: What is early stopping?",
        "Early stopping halts training once held-out validation error stops improving and \
         restores the best weights.",
        "Early stopping is a concept you might encounter in machine learning courses and \
         textbooks...",
    ),
    (
        "Summarize in one crisp sentence: Why split out a validation set?",
        "A held-out validation split measures real generalization on unseen data instead of \
         memorization.",
        "Let me walk you through the philosophical foundations of statistics before answering...",
    ),
    (
        "Summarize in one crisp sentence: What does DPO optimize?",
        "DPO directly increases the likelihood of preferred answers over rejected ones without \
         training a separate reward model.",
        "Preference optimization is a broad field with many papers, let us list twenty of them...",
    ),
    (
        "Summarize in one crisp sentence: What is NEFTune?",
        "NEFTune adds tiny uniform noise to token embeddings during training to reduce \
         overfitting on small datasets.",
        "Great question! Noise in neural networks has been studied since the 1980s...",
    ),
    (
        "Summarize in one crisp sentence: What does mmap token caching do?",
        "Memory-mapped token caches stream pre-tokenized IDs directly from disk so sweeps start \
         instantly with near-zero RAM.",
        "Operating systems have virtual memory subsystems that date back decades...",
    ),
    (
        "Summarize in one crisp sentence: Why run a train/eval leakage check?",
        "Leakage checks catch prompts duplicated across train and eval sets so validation scores \
         stay trustworthy.",
        "Data hygiene is super important for all organizations, here are some general tips...",
    ),
    (
        "Summarize in one crisp sentence: When should you merge a LoRA adapter?",
        "Merge LoRA weights into the base checkpoint when you want a standalone model with zero \
         adapter runtime overhead.",
        "There are pros and cons to every deployment topology, let us write a long comparison...",
    ),
    (
        "Summarize in one crisp sentence: What is GRPO?",
        "GRPO scores multiple candidate rollouts with an automatic verifier and reinforces \
         higher-scoring answers.",
        "Reinforcement learning has a fascinating history starting from dynamic programming...",
    ),
];

/// The web Studio's sample of sums for a rule to score: a prompt and its
/// answer.
const GRPO_ROWS: [(&str, &str); 10] = [
    ("Compute 12 + 7. Reply with only the integer.", "19"),
    ("Compute 9 * 6. Reply with only the integer.", "54"),
    ("Compute 45 - 18. Reply with only the integer.", "27"),
    ("Compute 84 / 7. Reply with only the integer.", "12"),
    ("Compute 15 + 28. Reply with only the integer.", "43"),
    ("Compute 8 * 9. Reply with only the integer.", "72"),
    ("Compute 100 - 37. Reply with only the integer.", "63"),
    ("Compute 64 / 8. Reply with only the integer.", "8"),
    ("Compute 23 + 19. Reply with only the integer.", "42"),
    ("Compute 11 * 7. Reply with only the integer.", "77"),
];

/// Rows of JSON, one a line, as the web Studio's `JSON.stringify` writes
/// each of them.
fn lines(rows: &[Value]) -> String {
    rows.iter()
        .map(Value::to_string)
        .collect::<Vec<_>>()
        .join("\n")
}

/// The DPO sample's rows.
fn dpo_rows() -> Vec<Value> {
    DPO_ROWS
        .iter()
        .map(|(prompt, chosen, rejected)| {
            json!({"prompt": prompt, "chosen": chosen, "rejected": rejected})
        })
        .collect()
}

/// The GRPO sample's rows.
fn grpo_rows() -> Vec<Value> {
    GRPO_ROWS
        .iter()
        .map(|(prompt, answer)| json!({"prompt": prompt, "answer": answer}))
        .collect()
}

/// The Quick Train wizard's state, step by step as the web Studio's
/// component keeps it.
#[allow(clippy::struct_excessive_bools)] // a form of switches, and flags for work under way
#[derive(Debug, Clone, PartialEq)]
pub struct WizardState {
    // --- Step 1: the data ---
    /// Where the data comes from.
    pub data_mode: DataMode,
    /// The format the inline data is read as.
    pub inline_format: InlineFormat,
    /// The data itself, pasted, read from a file or written by a model.
    pub inline_data: String,
    /// A dataset's path or `hf:` name, for the modes that read one.
    pub data_path: String,
    /// What the generated examples should teach.
    pub synth_idea: String,
    /// How many examples to write, as typed.
    pub synth_count: String,
    /// An API to write them with; the server's own when empty.
    pub synth_api_base: String,
    /// That API's key.
    pub synth_api_key: String,
    /// Whether the examples are being written.
    pub synth_busy: bool,
    /// The verifier that scores a reinforcement run's answers.
    pub reward_rule: String,
    /// What the server last found in the data.
    pub preview: Option<DatasetPreviewResponse>,
    /// Whether the data is being looked at.
    pub preview_busy: bool,
    /// A held-out set to check the data against.
    pub eval_leakage_path: String,
    /// Whether the data is being cleaned.
    pub clean_busy: bool,
    /// The system prompt every example is given.
    pub system_prompt: String,

    // --- Step 2: the model and the output ---
    /// The base models the server offers.
    pub presets: Vec<TrainPresetInfo>,
    /// Whether the server has a token to publish with.
    pub hf_token_configured: bool,
    /// Whether the model is typed rather than chosen from the presets.
    pub use_custom_model: bool,
    /// The base model: a preset's id, a directory, or a repository.
    pub model: String,
    /// Where the adapter is written.
    pub out_dir: String,
    /// Whether the tuning controls are shown.
    pub show_overrides: bool,
    /// The base's quantization.
    pub quant: Quant,
    /// The passes, as typed; empty for the server to choose.
    pub epochs_override: String,
    /// The rank, as typed; empty for the server to choose.
    pub rank_override: String,
    /// Which layers the adapter trains.
    pub targets: Targets,
    /// The noise put on the embeddings.
    pub neftune_alpha: f64,
    /// An adapter to continue from.
    pub init_adapter_path: String,
    /// Whether the plain-English guide is open.
    pub show_glossary: bool,

    // --- Step 3: the jobs ---
    /// The jobs the server remembers, newest first.
    pub jobs: Vec<TrainJobInfo>,
    /// The job chosen to follow; the newest one until another is started.
    pub active_job_id: Option<String>,
    /// The active job's curve, as its events and saved metrics drew it.
    pub loss_points: Vec<LossPoint>,
    /// The Before/After samples the job sent as it trained.
    pub live_comparisons: Vec<BeforeAfterSample>,
    /// Whether a job is being started.
    pub submitting: bool,

    // --- Step 4: the adapter ---
    /// The prompt both weights are asked.
    pub test_prompt: String,
    /// Whether they are being asked.
    pub comparing: bool,
    /// What they answered.
    pub live_compare: Option<CompareJobResponse>,
    /// Whether the adapter is being mounted.
    pub mounting: bool,
    /// Whether an adapter is mounted.
    pub mounted_live: bool,
    /// Its name, as the server mounted it.
    pub mounted_name: Option<String>,
    /// What to call the adapter when it is mounted.
    pub adapter_name: String,
    /// The turns said to the mounted adapter.
    pub chat_history: Vec<ChatTurn>,
    /// What is being said.
    pub chat_input: String,
    /// Whether the adapter answers, or the base model alone.
    pub chat_use_adapter: bool,
    /// Whether a reply is being written.
    pub chat_busy: bool,
    /// Where the standalone model is written.
    pub merge_out_dir: String,
    /// Whether it is being written.
    pub merging: bool,
    /// What the last merge wrote.
    pub merge_report: Option<MergeAdapterResponse>,
    /// The repository to publish to.
    pub hf_repo_id: String,
    /// Whether it is private.
    pub hf_private: bool,
    /// A write token, when the server has none.
    pub hf_token_input: String,
    /// Whether it is being published.
    pub pushing: bool,
    /// What the last push published.
    pub push_report: Option<PushHubReport>,
    /// What was put on the clipboard last, for its button to say so.
    pub copied: Option<Copied>,

    /// Whether the presets were read: they are read once.
    presets_loaded: bool,
    /// Which look at the inline data is the latest: one older, waking from
    /// its wait, looks at nothing.
    preview_ticket: u64,
    /// Which copy is the latest, so that an older one's "Copied" goes when
    /// it says.
    copy_ticket: u64,
}

impl Default for WizardState {
    fn default() -> Self {
        Self {
            data_mode: DataMode::Inline,
            inline_format: InlineFormat::Csv,
            inline_data: SAMPLE_CSV.to_owned(),
            data_path: HF_DEFAULT.to_owned(),
            synth_idea: "Classify customer support messages into strict JSON {category, priority}"
                .to_owned(),
            synth_count: "20".to_owned(),
            synth_api_base: String::new(),
            synth_api_key: String::new(),
            synth_busy: false,
            reward_rule: "exact".to_owned(),
            preview: None,
            preview_busy: false,
            eval_leakage_path: String::new(),
            clean_busy: false,
            system_prompt: String::new(),

            presets: Vec::new(),
            hf_token_configured: false,
            use_custom_model: false,
            model: "qwen3-1.7b".to_owned(),
            out_dir: "./peft_quick_out".to_owned(),
            show_overrides: false,
            quant: Quant::Auto,
            epochs_override: String::new(),
            rank_override: String::new(),
            targets: Targets::All,
            neftune_alpha: 0.0,
            init_adapter_path: String::new(),
            show_glossary: false,

            jobs: Vec::new(),
            active_job_id: None,
            loss_points: Vec::new(),
            live_comparisons: Vec::new(),
            submitting: false,

            test_prompt: "Classify: My credit card was billed twice for April.".to_owned(),
            comparing: false,
            live_compare: None,
            mounting: false,
            mounted_live: false,
            mounted_name: None,
            adapter_name: "quick-ft".to_owned(),
            chat_history: Vec::new(),
            chat_input: String::new(),
            chat_use_adapter: true,
            chat_busy: false,
            merge_out_dir: "./merged_standalone".to_owned(),
            merging: false,
            merge_report: None,
            hf_repo_id: String::new(),
            hf_private: true,
            hf_token_input: String::new(),
            pushing: false,
            push_report: None,
            copied: None,

            presets_loaded: false,
            preview_ticket: 0,
            copy_ticket: 0,
        }
    }
}

impl WizardState {
    /// The job the wizard follows: the one chosen, else the newest of the
    /// list, as the web Studio's `activeJob`.
    #[must_use]
    pub fn active(&self) -> Option<&TrainJobInfo> {
        let chosen = self
            .active_job_id
            .as_ref()
            .and_then(|id| self.jobs.iter().find(|job| &job.job_id == id));
        chosen.or_else(|| self.jobs.first())
    }

    /// Whether a job can start on the state as it is, as the web Studio's
    /// button is enabled: a model, somewhere to write, and data.
    #[must_use]
    pub fn can_start(&self) -> bool {
        let has_data = if self.data_mode == DataMode::Inline {
            !self.inline_data.trim().is_empty()
        } else {
            !self.data_path.trim().is_empty()
        };
        !self.submitting
            && !self.model.trim().is_empty()
            && !self.out_dir.trim().is_empty()
            && has_data
    }
}

/// The wizard's two long tasks by handle: the one that reads its jobs, and
/// the one that follows the active job's events, with the job it follows.
/// Kept by handle so that another job followed cancels the one before it.
#[derive(Default)]
struct Tasks(Rc<RefCell<Held>>);

/// What [`Tasks`] holds.
#[derive(Default)]
struct Held {
    poller: Option<Spawned<()>>,
    follower: Option<(String, Spawned<()>)>,
}

fn tasks() -> Signal<Tasks> {
    global()
}

/// The Quick Train wizard's state.
#[must_use]
pub fn wizard() -> Signal<WizardState> {
    global()
}

/// Changes the wizard's state in place.
pub fn update(change: impl FnOnce(&mut WizardState) + 'static) {
    wizard().update(change);
}

/// Opens the wizard: its presets are read once, its jobs now and every
/// three seconds while it is shown (as the web Studio's component does
/// while it is mounted), and the data in its field is looked at.
pub fn load() {
    if !wizard().with(|state| state.presets_loaded) {
        spawn_app(load_presets());
    }
    // The data in the field is looked at as the wizard opens, as the web
    // Studio's debounced effect does on mounting.
    if wizard()
        .with(|state| state.data_mode == DataMode::Inline && !state.inline_data.trim().is_empty())
    {
        preview_soon();
    }
    let polling = tasks().with(|tasks| tasks.0.borrow().poller.is_some());
    if !polling {
        let task = spawn_app_task(poll());
        tasks().with(|tasks| tasks.0.borrow_mut().poller = Some(task));
    }
    spawn_app(refresh_jobs());
}

/// Whether the wizard is on screen: its tab shown, in its view.
fn shown() -> bool {
    crate::store::tab().with(|tab| *tab == Tab::Train)
        && train::train().with(|state| state.view == TrainView::Guided)
}

/// Reads the jobs every three seconds while the wizard is shown.
async fn poll() {
    loop {
        timer(POLL_EVERY).await;
        if shown() {
            refresh_jobs().await;
        }
    }
}

/// Reads the presets once; a server still starting up answers nothing worth
/// saying, and the next opening of the wizard reads again.
async fn load_presets() {
    let Ok(answer) = presets().await else {
        return;
    };
    wizard().update(move |state| {
        state.presets = answer.presets;
        state.hf_token_configured = answer.hf_token_configured;
        state.presets_loaded = true;
        // The first model already on this device, else the recommended one,
        // else the first, as the web Studio's choice on opening.
        let chosen = state
            .presets
            .iter()
            .find(|preset| preset.cached)
            .or_else(|| state.presets.iter().find(|preset| preset.recommended))
            .or_else(|| state.presets.first())
            .map(|preset| preset.id.clone());
        if let Some(id) = chosen {
            state.model = id;
        }
    });
}

/// Reads the jobs again and follows the one active. A list that cannot be
/// read is left as it was: the web Studio's own read makes no error of it.
async fn refresh_jobs() {
    let Ok(jobs) = read_jobs().await else {
        return;
    };
    wizard().update(move |state| {
        state.jobs = jobs;
        if state.active_job_id.is_none() {
            state.active_job_id = state.jobs.first().map(|job| job.job_id.clone());
        }
    });
    follow_active();
}

/// Follows the job that is active when it is not the one followed: the
/// job before is let go, and the new one's saved curve is read, its events
/// heard while it runs. Each job is followed once; the jobs read every
/// three seconds do not follow a finished one again.
fn follow_active() {
    let active = wizard().with(|state| {
        state
            .active()
            .map(|job| (job.job_id.clone(), job.running()))
    });
    let followed =
        tasks().with(|tasks| tasks.0.borrow().follower.as_ref().map(|(id, _)| id.clone()));
    let same = match (&followed, &active) {
        (Some(followed), Some((id, _))) => followed == id,
        (None, None) => true,
        _ => false,
    };
    if same {
        return;
    }
    let before = tasks().with(|tasks| tasks.0.borrow_mut().follower.take());
    if let Some((_, task)) = before {
        task.cancel();
    }
    let Some((job_id, _)) = active else {
        return;
    };
    let task = spawn_app_task(follow(job_id.clone()));
    tasks().with(|tasks| tasks.0.borrow_mut().follower = Some((job_id, task)));
}

/// Whether `job_id` is the job active, and still running.
fn running_active(job_id: &str) -> bool {
    wizard().with(|state| {
        state
            .active()
            .is_some_and(|job| job.job_id == job_id && job.running())
    })
}

/// Reads a job's saved curve, then hears its events until it ends. A stream
/// that goes before the job does is opened again after a pause, unless the
/// jobs read meanwhile say another job is the one to follow.
async fn follow(job_id: String) {
    // One too new to have written its metrics has no curve yet, which is no
    // error.
    if let Ok(details) = run_details(&job_id).await {
        apply_details(&details);
    }
    if !running_active(&job_id) {
        return;
    }
    let mut pause = Pause::default();
    loop {
        let opened = std::time::Instant::now();
        let request = StreamRequest::get(
            url(&format!("/v1/train/jobs/{}/events", encode_path(&job_id))),
            stream_headers(),
        );
        let mut events = api::event_source().open(request);
        let mut ended = false;
        while let Some(item) = events.recv().await {
            match item {
                Ok(event) => {
                    if apply_event(&event) {
                        ended = true;
                        break;
                    }
                }
                Err(error) => {
                    log::debug!("train job {job_id} events: {error}");
                    break;
                }
            }
        }
        // The job ended, or the stream went before it did: the jobs are read
        // again, which follows the job active then.
        refresh_jobs().await;
        if ended || !running_active(&job_id) {
            return;
        }
        // A stream that held for a while was sound: the next is tried soon,
        // as the web Studio's `EventSource` retries, not after a long wait.
        if opened.elapsed() >= HEALTHY_STREAM {
            pause = Pause::default();
        }
        timer(pause.next()).await;
    }
}

/// Draws what a job's saved metrics and report hold, as the web Studio's
/// effect does when it comes to a job.
fn apply_details(details: &TrainRunDetailsResponse) {
    let points = loss_points_of(details);
    let samples = details
        .report
        .as_ref()
        .map_or_else(Vec::new, |report| report.comparisons.clone());
    wizard().update(move |state| {
        if !points.is_empty() {
            state.loss_points = points;
        }
        if !samples.is_empty() {
            state.live_comparisons = samples;
        }
    });
}

/// Puts one of a job's events on the curve; whether the job ended.
fn apply_event(event: &SseEvent) -> bool {
    match serde_json::from_str::<TrainJobEvent>(&event.data) {
        Ok(TrainJobEvent::Step { step, train_nll }) => wizard().update(|state| {
            push_point(
                state,
                LossPoint {
                    step,
                    train_nll: Some(train_nll),
                    val_nll: None,
                },
            );
        }),
        Ok(TrainJobEvent::Eval {
            step,
            epoch,
            val_nll,
        }) => wizard().update(|state| {
            // A score says its step when it knows it; else it is put at the
            // last step drawn, or at its pass when none is.
            let step = step.filter(|step| *step > 0).unwrap_or_else(|| {
                state.loss_points.last().map_or_else(
                    || u64::try_from(epoch.unwrap_or(1)).unwrap_or(1),
                    |point| point.step,
                )
            });
            push_point(
                state,
                LossPoint {
                    step,
                    train_nll: None,
                    val_nll: Some(val_nll),
                },
            );
        }),
        Ok(TrainJobEvent::Comparison { samples }) => wizard().update(move |state| {
            state.live_comparisons = samples;
        }),
        Ok(TrainJobEvent::Completed) => return true,
        Ok(TrainJobEvent::Other) | Err(_) => {}
    }
    false
}

/// Adds `point` to the curve's end, the oldest leaving when it is full.
fn push_point(state: &mut WizardState, point: LossPoint) {
    state.loss_points.push(point);
    if state.loss_points.len() > CURVE_POINTS {
        let extra = state.loss_points.len() - CURVE_POINTS;
        state.loss_points.drain(..extra);
    }
}

// --- Step 1: the data --------------------------------------------------------

/// Shows where the data comes from: the look at the data there was goes,
/// and a mode that reads a path opens on the web Studio's path for it.
pub fn set_data_mode(mode: DataMode) {
    wizard().update(move |state| {
        state.data_mode = mode;
        state.preview = None;
        let path = state.data_path.as_str();
        if mode == DataMode::Hf && !path.starts_with("hf:") {
            HF_DEFAULT.clone_into(&mut state.data_path);
        } else if mode == DataMode::Path && path.starts_with("hf:") {
            "./train.parquet".clone_into(&mut state.data_path);
        }
    });
    preview_soon();
}

/// Reads the inline data as `format`, and looks at it again.
pub fn set_inline_format(format: InlineFormat) {
    wizard().update(move |state| state.inline_format = format);
    preview_soon();
}

/// Names the dataset to read.
pub fn use_dataset(id: &str) {
    let id = id.to_owned();
    wizard().update(move |state| state.data_path = id);
}

/// Puts `text` in the data field; it is looked at once it settles.
pub fn set_inline_data(text: String) {
    wizard().update(move |state| state.inline_data = text);
    preview_soon();
}

/// Names the held-out set to check the data against, and looks at the data
/// again.
pub fn set_eval_leakage_path(path: String) {
    wizard().update(move |state| state.eval_leakage_path = path);
    preview_soon();
}

/// Looks at the data now: the web Studio's `Inspect` and `Check Leakage`.
pub fn preview() {
    wizard().update(|state| state.preview_busy = true);
    spawn_app(run_preview());
}

/// Looks at the inline data once it settles, as the web Studio's debounced
/// effect does: a change that comes before then is the one looked at.
fn preview_soon() {
    let ticket = wizard().with(|state| state.preview_ticket.wrapping_add(1));
    wizard().update(move |state| state.preview_ticket = ticket);
    spawn_app(async move {
        timer(PREVIEW_AFTER).await;
        let due = wizard().with(|state| {
            state.preview_ticket == ticket
                && state.data_mode == DataMode::Inline
                && !state.inline_data.trim().is_empty()
        });
        if due {
            run_preview().await;
        }
    });
}

async fn run_preview() {
    let request = wizard().with(preview_request);
    let answered = preview_dataset(&request).await;
    let failed = match answered {
        Ok(preview) => {
            wizard().update(move |state| {
                state.preview_busy = false;
                state.preview = Some(preview);
            });
            None
        }
        Err(error) => {
            wizard().update(|state| {
                state.preview_busy = false;
                state.preview = None;
            });
            Some(error.to_string())
        }
    };
    train::set_error(failed);
}

/// What a look at the data asks for: the inline data with its format, or
/// the dataset at its path; and the held-out set, when one is named.
fn preview_request(state: &WizardState) -> PreviewDatasetRequest {
    let source = if state.data_mode == DataMode::Inline {
        DatasetSource::inline(&state.inline_data, state.inline_format.wire())
    } else {
        DatasetSource::at(state.data_path.trim())
    };
    PreviewDatasetRequest {
        source,
        eval_data_path: trimmed(&state.eval_leakage_path),
    }
}

/// Cleans the inline data of its repeats and unreadable rows, and puts what
/// is left in the field as JSONL.
pub fn clean_inline() {
    train::set_error(None);
    train::set_notice(None);
    let request = wizard().with(|state| CleanDatasetRequest {
        source: DatasetSource::inline(&state.inline_data, state.inline_format.wire()),
    });
    wizard().update(|state| state.clean_busy = true);
    spawn_app(async move {
        let answered = clean_dataset(&request).await;
        wizard().update(|state| state.clean_busy = false);
        match answered {
            Ok(cleaned) => {
                let notice = format!(
                    "Cleaned dataset: kept {}/{} rows (removed {} duplicates + {} malformed)",
                    cleaned.kept_rows,
                    cleaned.input_rows,
                    cleaned.removed_duplicates,
                    cleaned.removed_malformed
                );
                wizard().update(move |state| {
                    state.inline_format = InlineFormat::Jsonl;
                    state.inline_data = cleaned.cleaned_jsonl;
                });
                train::set_notice(Some(notice));
                preview_soon();
            }
            Err(error) => train::set_error(Some(error.to_string())),
        }
    });
}

/// Asks for a dataset file and puts its text in the data field.
pub fn pick_file() {
    spawn_app(async move {
        let Some(path) = ask_for_file(
            "train dataset",
            FileFilter::new("Datasets", ["jsonl", "csv", "tsv", "md", "txt"]),
        )
        .await
        else {
            return;
        };
        let name = path.file_name().map_or_else(
            || "dataset".to_owned(),
            |name| name.to_string_lossy().into_owned(),
        );
        let Some((size, text)) = read_dataset(&path, &name).await else {
            return;
        };
        load_file(&name, size, text);
    });
}

/// The dataset at `path` as text, with its size in bytes; none when it
/// cannot be read, or is larger than the server takes.
async fn read_dataset(path: &Path, name: &str) -> Option<(u64, String)> {
    let bytes = tokio::fs::read(path).await.ok()?;
    let size = u64::try_from(bytes.len()).ok()?;
    if size > MAX_INLINE_DATA_BYTES {
        train::set_error(Some(format!(
            "{name} is too large: the server takes up to {} MiB of inline data",
            MAX_INLINE_DATA_BYTES / 1024 / 1024
        )));
        return None;
    }
    Some((size, String::from_utf8_lossy(&bytes).into_owned()))
}

/// Puts a file's text in the data field, as the web Studio's upload does:
/// inline, in the format its name says, and looked at once it settles.
pub fn load_file(name: &str, size: u64, text: String) {
    wizard().update(move |state| {
        state.data_mode = DataMode::Inline;
        state.inline_data = text;
        state.inline_format = InlineFormat::of_file(name);
    });
    #[allow(clippy::cast_precision_loss, reason = "a file's size in bytes, as KiB")]
    let kib = size as f64 / 1024.0;
    train::set_notice(Some(format!("Loaded {name} ({kib:.1} KiB)")));
    preview_soon();
}

/// Fills the data field with a sample, and looks at it.
pub fn use_sample(sample: Sample) {
    let (data, format, reward) = sample.data();
    wizard().update(move |state| {
        state.inline_format = format;
        state.inline_data = data;
        if let Some(rule) = reward {
            rule.clone_into(&mut state.reward_rule);
        }
    });
    preview_soon();
}

/// Has a model write examples from the idea, and puts them in the data
/// field.
pub fn synth() {
    let Some(request) = wizard().with(|state| {
        let idea = state.synth_idea.trim().to_owned();
        if idea.is_empty() {
            return None;
        }
        Some(SynthDatasetRequest {
            idea,
            count: Some(synth_count(state)),
            api_base: trimmed(&state.synth_api_base),
            api_key: trimmed(&state.synth_api_key),
        })
    }) else {
        return;
    };
    train::set_error(None);
    train::set_notice(None);
    wizard().update(|state| state.synth_busy = true);
    spawn_app(async move {
        let answered = synth_dataset(&request).await;
        wizard().update(|state| state.synth_busy = false);
        match answered {
            Ok(written) => {
                let notice = format!(
                    "Generated {} deduplicated examples — review below and start training!",
                    written.count
                );
                wizard().update(move |state| {
                    state.inline_format = InlineFormat::Jsonl;
                    state.inline_data = written.jsonl;
                    state.data_mode = DataMode::Inline;
                });
                train::set_notice(Some(notice));
                preview_soon();
            }
            Err(error) => train::set_error(Some(error.to_string())),
        }
    });
}

/// How many examples to write: the number typed, or the web Studio's twenty
/// when it is not one.
fn synth_count(state: &WizardState) -> usize {
    number(&state.synth_count).unwrap_or(20)
}

// --- Step 2: the model, and the job ------------------------------------------

/// Switches between the presets' cards and a model typed by hand.
pub fn toggle_custom_model() {
    wizard().update(|state| state.use_custom_model = !state.use_custom_model);
}

/// Shows or hides the tuning controls.
pub fn toggle_overrides() {
    wizard().update(|state| state.show_overrides = !state.show_overrides);
}

/// Shows or hides the plain-English guide.
pub fn toggle_glossary() {
    wizard().update(|state| state.show_glossary = !state.show_glossary);
}

/// Starts a job on the data and the model, and follows it.
pub fn start() {
    let request = wizard().with(start_request);
    wizard().update(|state| {
        // What the job before left on screen goes: the curve, the samples,
        // the answers and the reports. The new job's are what will show.
        state.loss_points.clear();
        state.live_comparisons.clear();
        state.live_compare = None;
        state.push_report = None;
        state.merge_report = None;
        state.mounted_live = false;
        state.submitting = true;
    });
    train::set_error(None);
    train::set_notice(None);
    spawn_app(async move {
        let answered = start_job(&request).await;
        wizard().update(|state| state.submitting = false);
        match answered {
            Ok(created) => {
                let notice = format!("Fine-tuning launched ({})", created.rationale);
                wizard().update(move |state| {
                    state.active_job_id = Some(created.job_id.clone());
                    state.jobs.retain(|job| job.job_id != created.job_id);
                    state.jobs.insert(0, created);
                });
                follow_active();
                train::set_notice(Some(notice));
            }
            Err(error) => train::set_error(Some(error.to_string())),
        }
    });
}

/// What starting a job asks for: the model, the output, the data as the
/// mode has it, and only the controls that were set.
#[must_use]
pub fn start_request(state: &WizardState) -> StartTrainJobRequest {
    let inline = matches!(state.data_mode, DataMode::Inline | DataMode::Synth);
    let reward = state
        .preview
        .as_ref()
        .filter(|preview| preview.detected_kind == "grpo")
        .and_then(|_| trimmed(&state.reward_rule));
    StartTrainJobRequest {
        model: state.model.trim().to_owned(),
        out_dir: state.out_dir.trim().to_owned(),
        data_path: (!inline)
            .then(|| state.data_path.trim().to_owned())
            .filter(|path| !path.is_empty()),
        inline_data: inline.then(|| state.inline_data.clone()),
        inline_format: inline.then(|| state.inline_format.wire().to_owned()),
        eval_data_path: trimmed(&state.eval_leakage_path),
        reward,
        quant: state.quant.wire().map(str::to_owned),
        rank: number(&state.rank_override),
        epochs: number(&state.epochs_override),
        targets: state.targets.wire().map(str::to_owned),
        neftune_alpha: (state.neftune_alpha > 0.0).then_some(state.neftune_alpha),
        init_adapter: trimmed(&state.init_adapter_path),
        system_prompt: trimmed(&state.system_prompt),
    }
}

/// Stops a job that is running, or forgets one that is finished; the jobs
/// are read again.
pub fn cancel_or_delete(job_id: &str) {
    let job_id = job_id.to_owned();
    spawn_app(async move {
        if let Err(error) = delete_job(&job_id).await {
            train::set_error(Some(error.to_string()));
            return;
        }
        refresh_jobs().await;
    });
}

/// `text` without the air around it; none when nothing is left.
fn trimmed(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// A whole number typed in a control's field; none when it is not one, as
/// the web Studio's `Number` leaves the server nothing to override with.
fn number(words: &str) -> Option<usize> {
    words.trim().parse().ok()
}

// --- Step 4: the adapter -----------------------------------------------------

/// Asks the base and the fine-tuned model the test prompt, and shows what
/// each answered.
pub fn compare() {
    let Some((job_id, request)) = wizard().with(|state| {
        let prompt = state.test_prompt.trim().to_owned();
        if prompt.is_empty() {
            return None;
        }
        let job_id = state.active().map(|job| job.job_id.clone())?;
        Some((
            job_id,
            CompareJobRequest {
                prompt,
                max_new_tokens: Some(COMPARE_TOKENS),
                system_prompt: trimmed(&state.system_prompt),
            },
        ))
    }) else {
        return;
    };
    train::set_error(None);
    wizard().update(|state| state.comparing = true);
    spawn_app(async move {
        let answered = compare_job(&job_id, &request).await;
        wizard().update(|state| state.comparing = false);
        match answered {
            Ok(result) => wizard().update(move |state| state.live_compare = Some(result)),
            Err(error) => train::set_error(Some(error.to_string())),
        }
    });
}

/// Mounts the finished job's adapter for live chat, under the name typed
/// (the web Studio's `quick-ft` when none is).
pub fn mount() {
    let Some(job_id) = wizard().with(|state| state.active().map(|job| job.job_id.clone())) else {
        return;
    };
    let name = wizard().with(|state| {
        let name = state.adapter_name.trim().to_owned();
        if name.is_empty() {
            "quick-ft".to_owned()
        } else {
            name
        }
    });
    train::set_error(None);
    train::set_notice(None);
    wizard().update(|state| state.mounting = true);
    spawn_app(async move {
        let answered = mount_adapter(&job_id, &MountJobAdapterRequest { name }).await;
        wizard().update(|state| state.mounting = false);
        match answered {
            Ok(mounted) => {
                let notice = format!(
                    "Mounted \"{}\" live on GPU — chat directly below (zero server restart)!",
                    mounted.name
                );
                wizard().update(move |state| {
                    state.mounted_live = true;
                    state.mounted_name = Some(mounted.name);
                    state.chat_history.clear();
                });
                train::set_notice(Some(notice));
            }
            Err(error) => train::set_error(Some(error.to_string())),
        }
    });
}

/// Lets the mounted adapter go, and the GPU's memory with it.
pub fn unmount() {
    train::set_error(None);
    spawn_app(async move {
        match unmount_adapter().await {
            Ok(()) => {
                wizard().update(|state| {
                    state.mounted_live = false;
                    state.mounted_name = None;
                    state.chat_history.clear();
                });
                train::set_notice(Some(
                    "Unmounted live adapter and released GPU memory.".to_owned(),
                ));
            }
            Err(error) => train::set_error(Some(error.to_string())),
        }
    });
}

/// Whether the adapter answers the chat, or the base model alone.
pub fn set_chat_use_adapter(use_adapter: bool) {
    wizard().update(move |state| state.chat_use_adapter = use_adapter);
}

/// Forgets the chat with the mounted adapter.
pub fn clear_chat() {
    wizard().update(|state| state.chat_history.clear());
}

/// Says what is in the chat to the mounted adapter, and shows its reply
/// under it.
pub fn send_chat() {
    let (text, busy) = wizard().with(|state| (state.chat_input.trim().to_owned(), state.chat_busy));
    if text.is_empty() || busy {
        return;
    }
    train::set_error(None);
    wizard().update(|state| {
        state.chat_history.push(ChatTurn {
            role: "user",
            content: text,
            latency_ms: None,
            using_adapter: None,
        });
        state.chat_input.clear();
        state.chat_busy = true;
    });
    let request = wizard().with(chat_request);
    spawn_app(async move {
        let answered = chat_mounted(&request).await;
        wizard().update(|state| state.chat_busy = false);
        match answered {
            Ok(reply) => wizard().update(move |state| {
                state.chat_history.push(ChatTurn {
                    role: "assistant",
                    content: reply.reply,
                    latency_ms: Some(reply.latency_ms),
                    using_adapter: Some(reply.using_adapter),
                });
            }),
            Err(error) => train::set_error(Some(error.to_string())),
        }
    });
}

/// What one turn of the chat asks for: the conversation so far, the
/// weights that answer, and the system prompt when one is typed.
fn chat_request(state: &WizardState) -> MountedChatRequest {
    MountedChatRequest {
        messages: state
            .chat_history
            .iter()
            .map(|turn| MountedChatMessage {
                role: turn.role.to_owned(),
                content: turn.content.clone(),
            })
            .collect(),
        use_adapter: state.chat_use_adapter,
        max_new_tokens: Some(CHAT_TOKENS),
        temperature: Some(CHAT_TEMPERATURE),
        system_prompt: trimmed(&state.system_prompt),
    }
}

/// Fuses the finished job's adapter into a standalone model, where the
/// field says.
pub fn merge() {
    let Some(request) = wizard().with(|state| {
        let out_dir = trimmed(&state.merge_out_dir)?;
        let job = state.active()?;
        Some(MergeAdapterRequest {
            model: job.model.clone(),
            adapter_dir: job.out_dir.clone(),
            out_dir,
        })
    }) else {
        return;
    };
    train::set_error(None);
    train::set_notice(None);
    wizard().update(|state| state.merging = true);
    spawn_app(async move {
        let answered = merge_adapter(&request).await;
        wizard().update(|state| state.merging = false);
        match answered {
            Ok(report) => {
                let notice = format!(
                    "Merged standalone HuggingFace model ({} projections) -> {}",
                    report.fused_projections, report.out_dir
                );
                wizard().update(move |state| state.merge_report = Some(report));
                train::set_notice(Some(notice));
            }
            Err(error) => train::set_error(Some(error.to_string())),
        }
    });
}

/// Publishes the finished job's adapter to the Hugging Face Hub, privately
/// or not, with the server's token or the one typed.
pub fn push() {
    let Some(out_dir) = wizard().with(|state| state.active().map(|job| job.out_dir.clone())) else {
        return;
    };
    let Some(repo_id) = wizard().with(|state| trimmed(&state.hf_repo_id)) else {
        train::set_error(Some(
            "Enter a HuggingFace repository ID like your-name/my-adapter".to_owned(),
        ));
        return;
    };
    let request = wizard().with(|state| PushTrainArtifactRequest {
        path: out_dir,
        repo_id,
        is_dataset: false,
        private: state.hf_private,
        token: trimmed(&state.hf_token_input),
    });
    train::set_error(None);
    train::set_notice(None);
    wizard().update(|state| state.pushing = true);
    spawn_app(async move {
        let answered = push_artifact(&request).await;
        wizard().update(|state| state.pushing = false);
        match answered {
            Ok(report) => {
                let notice = format!(
                    "Published {} files to {}",
                    report.regular_files.saturating_add(report.lfs_files),
                    report.repo_url
                );
                wizard().update(move |state| state.push_report = Some(report));
                train::set_notice(Some(notice));
            }
            Err(error) => train::set_error(Some(error.to_string())),
        }
    });
}

/// Puts the run's `train.yaml` on the clipboard, and says so for a moment.
pub fn copy_yaml() {
    let text = wizard().with(|state| {
        state
            .active()
            .map_or_else(String::new, |job| repro_yaml(state, job))
    });
    copy(Copied::Yaml, text);
}

/// Puts the command that repeats the run on the clipboard.
pub fn copy_cli() {
    let text = wizard().with(|state| {
        state
            .active()
            .map_or_else(String::new, |job| cli_command(state, job))
    });
    copy(Copied::Cli, text);
}

/// Puts `text` on the clipboard and has `what`'s button say so until a
/// later copy, or a moment.
fn copy(what: Copied, text: String) {
    spawn_app(async move {
        if matches!(set_clipboard_text(text).await, ClipboardWrite::Failed) {
            log::warn!("clipboard: the system refused the write");
        }
        let ticket = wizard().with(|state| state.copy_ticket.wrapping_add(1));
        wizard().update(move |state| {
            state.copy_ticket = ticket;
            state.copied = Some(what);
        });
        timer(COPIED_FOR).await;
        wizard().update(move |state| {
            if state.copy_ticket == ticket {
                state.copied = None;
            }
        });
    });
}

// --- What the job's measures say ---------------------------------------------

/// The curve a job's saved metrics draw: each step's training NLL, and the
/// held-out NLL where a step was scored.
#[must_use]
pub fn loss_points_of(details: &TrainRunDetailsResponse) -> Vec<LossPoint> {
    details
        .metrics
        .iter()
        .filter_map(|row| {
            let nll = row.nll.filter(|nll| nll.is_finite())?;
            let scored = row.phase == "eval";
            Some(LossPoint {
                step: row.step,
                train_nll: (!scored).then_some(nll),
                val_nll: scored.then_some(nll),
            })
        })
        .collect()
}

/// What a finished job says in plain words: how far the held-out error
/// fell when it was measured, else how far the training error did. A job
/// that is not finished, or wrote no report, says nothing.
#[must_use]
pub fn diagnosis(job: &TrainJobInfo) -> Option<Diagnosis> {
    if !job.completed() {
        return None;
    }
    let report = job.report.as_ref()?;
    if let (Some(before), Some(best)) = (report.initial_val_nll, report.best_val_nll)
        && before > 0.0
    {
        let fell = (before - best) / before * 100.0;
        if fell >= 15.0 {
            return Some(Diagnosis {
                tone: Tone::Good,
                headline: format!(
                    "Unseen validation error dropped {fell:.0}% ({before:.2} → {best:.2})"
                ),
                detail: if report.early_stopped {
                    "Tensa stopped early and automatically restored the best checkpoint before \
                     overfitting could start. Ready to test below."
                } else {
                    "The fine-tuned model generalizes well on held-out examples and is ready to \
                     test or deploy."
                }
                .to_owned(),
            });
        }
        if fell > 0.0 {
            return Some(Diagnosis {
                tone: Tone::Warn,
                headline: format!(
                    "Modest validation improvement ({fell:.0}%: {before:.2} → {best:.2})"
                ),
                detail: "Try testing below — if outputs still miss your target style, add 20–50 \
                         more diverse examples or raise Epochs by 1–2."
                    .to_owned(),
            });
        }
        return Some(Diagnosis {
            tone: Tone::Warn,
            headline: "Validation error did not decrease significantly".to_owned(),
            detail: "Your dataset may be very small or noisy. Check that prompt/answer pairs are \
                     consistent and add more examples."
                .to_owned(),
        });
    }
    let fell = if report.initial_train_nll > 0.0 {
        (report.initial_train_nll - report.final_train_nll) / report.initial_train_nll * 100.0
    } else {
        0.0
    };
    Some(Diagnosis {
        tone: Tone::Info,
        headline: format!(
            "Training error dropped {:.0}% ({:.2} → {:.2})",
            fell.max(0.0),
            report.initial_train_nll,
            report.final_train_nll
        ),
        detail: "Dataset had fewer than 5 examples so no held-out validation split was reserved. \
                 Add 10+ examples for automatic overfitting protection."
            .to_owned(),
    })
}

/// A duration as the web Studio words it: whole seconds under a minute,
/// then minutes and seconds; a dash when there is none.
#[must_use]
pub fn format_duration(secs: Option<f64>) -> String {
    let Some(secs) = secs.filter(|secs| secs.is_finite() && *secs >= 0.0) else {
        return "—".to_owned();
    };
    if secs < 60.0 {
        return format!("{}s", secs.round());
    }
    // Rounded as a whole, so that a pass never reads "1m 60s".
    let whole = secs.round();
    format!("{}m {}s", (whole / 60.0).floor(), whole % 60.0)
}

/// How perplexed the model is at an NLL: `e` to the loss, stopped at ten,
/// as the web Studio has it.
#[must_use]
pub fn perplexity(nll: f64) -> String {
    format!("PPL {:.1}", nll.min(10.0).exp())
}

/// Which step of the guide the job is at: a finished job is at the fourth,
/// one training at the third, and anything else at the first.
#[must_use]
pub fn active_step(job: Option<&TrainJobInfo>) -> u8 {
    match job {
        Some(job) if job.completed() => 4,
        Some(job) if job.running() => 3,
        _ => 1,
    }
}

// --- Repeating a run ---------------------------------------------------------

/// Where a run's data is said to be: what the wizard uploaded, saved by the
/// job, or the dataset's path.
fn data_arg(state: &WizardState, job: &TrainJobInfo) -> String {
    if matches!(state.data_mode, DataMode::Inline | DataMode::Synth) {
        format!(
            "{}/uploaded_data.{}",
            job.out_dir,
            state.inline_format.wire()
        )
    } else {
        state.data_path.trim().to_owned()
    }
}

/// The mode a run repeats in: what the last look at the data found, else
/// supervised.
fn detected_mode(state: &WizardState) -> &str {
    let kind = state
        .preview
        .as_ref()
        .map_or("sft", |preview| preview.detected_kind.as_str());
    if matches!(kind, "dpo" | "grpo") {
        kind
    } else {
        "sft"
    }
}

/// `text` as JSON writes a string.
fn quoted(text: &str) -> String {
    Value::String(text.to_owned()).to_string()
}

/// The run as the `train.yaml` that repeats it, ready for a sweep: the web
/// Studio's lines, in its order.
#[must_use]
pub fn repro_yaml(state: &WizardState, job: &TrainJobInfo) -> String {
    let mut lines = vec![
        "# Generated by Tensa Studio".to_owned(),
        format!("mode: {}", detected_mode(state)),
        format!("model: {}", state.model.trim()),
        format!("data: {}", data_arg(state, job)),
    ];
    if let Some(path) = trimmed(&state.eval_leakage_path) {
        lines.push(format!("eval_data: {path}"));
    }
    lines.extend([
        format!("out: {}", job.out_dir),
        format!("quant: {}", job.quant),
        format!("rank: {}", job.rank),
        format!("epochs: {}", job.epochs),
        format!("targets: {}", state.targets.wire().unwrap_or("all")),
    ]);
    if state.neftune_alpha > 0.0 {
        lines.push(format!("neftune_alpha: {}", state.neftune_alpha));
    }
    if let Some(path) = trimmed(&state.init_adapter_path) {
        lines.push(format!("init_adapter: {path}"));
    }
    if let Some(prompt) = trimmed(&state.system_prompt) {
        lines.push(format!("system: {}", quoted(&prompt)));
    }
    if detected_mode(state) == "grpo"
        && let Some(rule) = trimmed(&state.reward_rule)
    {
        lines.push(format!("reward: {}", quoted(&rule)));
    }
    lines.extend([
        "early_stop_patience: 2".to_owned(),
        "# sweep:".to_owned(),
        "#   rank: [8, 16]".to_owned(),
        "#   lr: [0.0001, 0.0003]".to_owned(),
    ]);
    lines.join("\n")
}

/// The command that repeats the run from the CLI.
#[must_use]
pub fn cli_command(state: &WizardState, job: &TrainJobInfo) -> String {
    let mut parts = vec![
        "tensa train auto".to_owned(),
        format!("--model {}", state.model.trim()),
        format!("--data {}", data_arg(state, job)),
    ];
    if let Some(path) = trimmed(&state.eval_leakage_path) {
        parts.push(format!("--eval-data {path}"));
    }
    parts.extend([
        format!("--out {}", job.out_dir),
        format!("--rank {}", job.rank),
        format!("--epochs {}", job.epochs),
    ]);
    if let Some(targets) = state.targets.wire() {
        parts.push(format!("--targets {targets}"));
    }
    if state.neftune_alpha > 0.0 {
        parts.push(format!("--neftune {}", state.neftune_alpha));
    }
    if let Some(path) = trimmed(&state.init_adapter_path) {
        parts.push(format!("--init-adapter {path}"));
    }
    if let Some(prompt) = trimmed(&state.system_prompt) {
        parts.push(format!("--system {}", quoted(&prompt)));
    }
    if detected_mode(state) == "grpo"
        && let Some(rule) = trimmed(&state.reward_rule)
    {
        parts.push(format!("--reward {}", quoted(&rule)));
    }
    parts.join(" ")
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::{
        DataMode, InlineFormat, LossPoint, Quant, Sample, Targets, Tone, WizardState, active_step,
        cli_command, diagnosis, format_duration, loss_points_of, perplexity, repro_yaml,
        start_request,
    };
    use crate::api::train::{
        DatasetPreviewResponse, RunMetricRow, SftJobReport, TrainJobInfo, TrainRunDetailsResponse,
    };

    /// A job as the server words it, with `report` when it has one.
    fn job(status: &str, report: Option<SftJobReport>) -> TrainJobInfo {
        TrainJobInfo {
            job_id: "j1".to_owned(),
            status: status.to_owned(),
            phase: "completed".to_owned(),
            phase_detail: None,
            model: "qwen3-1.7b".to_owned(),
            out_dir: "./peft_quick_out".to_owned(),
            quant: "q4".to_owned(),
            rank: 16,
            epochs: 2,
            current_epoch: 2,
            step: 12,
            total_steps: 12,
            progress: 1.0,
            train_nll: Some(1.5),
            val_nll: Some(1.4),
            best_val_nll: Some(1.4),
            tokens_per_sec: Some(300.0),
            elapsed_secs: Some(42.0),
            eta_secs: None,
            rationale: "auto".to_owned(),
            created_at_unix_s: 0,
            report,
            error: None,
        }
    }

    /// A saved metric row.
    fn row(step: u64, phase: &str, nll: Option<f64>) -> RunMetricRow {
        RunMetricRow {
            step,
            epoch: 1,
            phase: phase.to_owned(),
            nll,
            lr: None,
            grad_norm: None,
            reward_mean: None,
            reward_margin: None,
        }
    }

    /// A report that held examples out and improved on them.
    fn held_out_report(before: f64, best: f64) -> SftJobReport {
        SftJobReport {
            initial_train_nll: 2.5,
            final_train_nll: 1.5,
            initial_val_nll: Some(before),
            best_val_nll: Some(best),
            ..SftJobReport::default()
        }
    }

    #[test]
    fn test_should_draw_a_jobs_curve_from_its_saved_metrics() {
        let details = TrainRunDetailsResponse {
            run_id: "j1".to_owned(),
            out_dir: String::new(),
            metrics: vec![
                row(1, "train", Some(2.5)),
                row(2, "train", Some(2.0)),
                row(2, "eval", Some(2.1)),
                // A step without its measure draws nothing.
                row(3, "train", None),
            ],
            report: None,
        };
        assert_eq!(
            loss_points_of(&details),
            vec![
                LossPoint {
                    step: 1,
                    train_nll: Some(2.5),
                    val_nll: None
                },
                LossPoint {
                    step: 2,
                    train_nll: Some(2.0),
                    val_nll: None
                },
                LossPoint {
                    step: 2,
                    train_nll: None,
                    val_nll: Some(2.1)
                },
            ]
        );
    }

    #[test]
    fn test_should_diagnose_a_finished_job_by_how_far_the_held_out_error_fell() {
        let good = diagnosis(&job("completed", Some(held_out_report(2.0, 1.4)))).unwrap();
        assert_eq!(good.tone, Tone::Good);
        assert_eq!(
            good.headline,
            "Unseen validation error dropped 30% (2.00 → 1.40)"
        );
        assert_eq!(
            good.detail,
            "The fine-tuned model generalizes well on held-out examples and is ready to test or \
             deploy."
        );

        let mut stopped = held_out_report(2.0, 1.4);
        stopped.early_stopped = true;
        assert_eq!(
            diagnosis(&job("completed", Some(stopped))).unwrap().detail,
            "Tensa stopped early and automatically restored the best checkpoint before \
             overfitting could start. Ready to test below."
        );

        let modest = diagnosis(&job("completed", Some(held_out_report(2.0, 1.9)))).unwrap();
        assert_eq!(modest.tone, Tone::Warn);
        assert_eq!(
            modest.headline,
            "Modest validation improvement (5%: 2.00 → 1.90)"
        );

        let worse = diagnosis(&job("completed", Some(held_out_report(2.0, 2.1)))).unwrap();
        assert_eq!(worse.tone, Tone::Warn);
        assert_eq!(
            worse.headline,
            "Validation error did not decrease significantly"
        );

        // Nothing was held out: the training error says what it can.
        let trained = SftJobReport {
            initial_train_nll: 2.5,
            final_train_nll: 1.5,
            ..SftJobReport::default()
        };
        let info = diagnosis(&job("completed", Some(trained))).unwrap();
        assert_eq!(info.tone, Tone::Info);
        assert_eq!(info.headline, "Training error dropped 40% (2.50 → 1.50)");

        assert_eq!(
            diagnosis(&job("running", Some(held_out_report(2.0, 1.4)))),
            None
        );
        assert_eq!(diagnosis(&job("completed", None)), None);
    }

    #[test]
    fn test_should_word_a_duration_as_the_web_studio_does() {
        assert_eq!(format_duration(None), "—");
        assert_eq!(format_duration(Some(f64::NAN)), "—");
        assert_eq!(format_duration(Some(-1.0)), "—");
        assert_eq!(format_duration(Some(12.4)), "12s");
        assert_eq!(format_duration(Some(59.6)), "60s");
        assert_eq!(format_duration(Some(75.2)), "1m 15s");
        assert_eq!(format_duration(Some(3600.0)), "60m 0s");
    }

    #[test]
    fn test_should_stop_perplexity_at_ten() {
        assert_eq!(perplexity(3.0), "PPL 20.1");
        assert_eq!(perplexity(50.0), "PPL 22026.5");
    }

    #[test]
    fn test_should_keep_the_step_of_the_guide_the_job_is_at() {
        assert_eq!(active_step(None), 1);
        assert_eq!(active_step(Some(&job("running", None))), 3);
        assert_eq!(active_step(Some(&job("completed", None))), 4);
        assert_eq!(active_step(Some(&job("failed", None))), 1);
        assert_eq!(active_step(Some(&job("cancelled", None))), 1);
    }

    #[test]
    fn test_should_open_on_the_webs_own_first_state() {
        let mut state = WizardState::default();
        assert_eq!(state.data_mode, DataMode::Inline);
        assert_eq!(state.inline_format, InlineFormat::Csv);
        assert_eq!(state.model, "qwen3-1.7b");
        assert_eq!(state.out_dir, "./peft_quick_out");
        assert!(state.can_start());

        // No data, or nowhere to write: no job.
        let data = state.inline_data.clone();
        state.inline_data.clear();
        assert!(!state.can_start());
        state.inline_data = data;
        state.out_dir.clear();
        assert!(!state.can_start());
        state.out_dir = "./peft_quick_out".to_owned();

        // A dataset read from a path is data too: the one the mode opens on
        // counts, an emptied one does not.
        state.data_mode = DataMode::Hf;
        assert!(state.can_start());
        state.data_path.clear();
        assert!(!state.can_start());
    }

    #[test]
    fn test_should_start_a_job_with_only_the_controls_that_were_set() {
        let mut state = WizardState::default();
        let request = start_request(&state);
        assert_eq!(request.model, "qwen3-1.7b");
        assert_eq!(request.out_dir, "./peft_quick_out");
        assert_eq!(request.inline_format.as_deref(), Some("csv"));
        assert!(request.inline_data.as_deref().is_some());
        for unset in [
            &request.data_path,
            &request.eval_data_path,
            &request.reward,
            &request.quant,
            &request.targets,
            &request.init_adapter,
            &request.system_prompt,
        ] {
            assert!(unset.is_none(), "{unset:?}");
        }
        for unset in [&request.rank, &request.epochs] {
            assert!(unset.is_none(), "{unset:?}");
        }
        assert_eq!(request.neftune_alpha, None);

        // What was set is sent, trimmed; a number that is not one is left
        // to the server.
        state.quant = Quant::Q8;
        state.rank_override = " 32 ".to_owned();
        state.epochs_override = "three".to_owned();
        state.targets = Targets::Attn;
        state.neftune_alpha = 5.0;
        state.init_adapter_path = "./prev ".to_owned();
        state.system_prompt = " strict json ".to_owned();
        state.eval_leakage_path = "./eval.jsonl".to_owned();
        state.reward_rule = " exact ".to_owned();
        let request = start_request(&state);
        assert_eq!(request.quant.as_deref(), Some("q8"));
        assert_eq!(request.rank, Some(32));
        assert_eq!(request.epochs, None);
        assert_eq!(request.targets.as_deref(), Some("attn"));
        assert_eq!(request.neftune_alpha, Some(5.0));
        assert_eq!(request.init_adapter.as_deref(), Some("./prev"));
        assert_eq!(request.system_prompt.as_deref(), Some("strict json"));
        assert_eq!(request.eval_data_path.as_deref(), Some("./eval.jsonl"));
        // Not a reinforcement dataset: no rule.
        assert_eq!(request.reward, None);

        state.preview = Some(DatasetPreviewResponse {
            detected_kind: "grpo".to_owned(),
            ..DatasetPreviewResponse::default()
        });
        assert_eq!(start_request(&state).reward.as_deref(), Some("exact"));

        // Data at a path goes as the path, with nothing inline.
        state.data_mode = DataMode::Path;
        state.data_path = " ./train.parquet ".to_owned();
        let request = start_request(&state);
        assert_eq!(request.data_path.as_deref(), Some("./train.parquet"));
        assert_eq!(request.inline_data, None);
        assert_eq!(request.inline_format, None);
    }

    #[test]
    fn test_should_repeat_a_run_as_yaml_and_as_a_command() {
        let state = WizardState {
            model: " qwen3-1.7b ".to_owned(),
            system_prompt: "strict JSON".to_owned(),
            neftune_alpha: 5.0,
            targets: Targets::Mlp,
            eval_leakage_path: "./eval.jsonl".to_owned(),
            ..WizardState::default()
        };
        let job = job("completed", None);
        assert_eq!(
            repro_yaml(&state, &job),
            [
                "# Generated by Tensa Studio",
                "mode: sft",
                "model: qwen3-1.7b",
                "data: ./peft_quick_out/uploaded_data.csv",
                "eval_data: ./eval.jsonl",
                "out: ./peft_quick_out",
                "quant: q4",
                "rank: 16",
                "epochs: 2",
                "targets: mlp",
                "neftune_alpha: 5",
                "system: \"strict JSON\"",
                "early_stop_patience: 2",
                "# sweep:",
                "#   rank: [8, 16]",
                "#   lr: [0.0001, 0.0003]",
            ]
            .join("\n")
        );
        assert_eq!(
            cli_command(&state, &job),
            "tensa train auto --model qwen3-1.7b --data ./peft_quick_out/uploaded_data.csv \
             --eval-data ./eval.jsonl --out ./peft_quick_out --rank 16 --epochs 2 --targets mlp \
             --neftune 5 --system \"strict JSON\""
        );

        // With nothing set beyond the defaults, only the run's own lines.
        let bare = repro_yaml(&WizardState::default(), &job);
        assert!(!bare.contains("neftune_alpha"));
        assert!(!bare.contains("eval_data"));
        assert!(!bare.contains("system:"));
        assert!(bare.contains("targets: all"));
    }

    #[test]
    fn test_should_read_a_files_format_from_its_name() {
        assert_eq!(InlineFormat::of_file("Tickets.CSV"), InlineFormat::Csv);
        assert_eq!(InlineFormat::of_file("a.tsv"), InlineFormat::Tsv);
        assert_eq!(InlineFormat::of_file("notes.md"), InlineFormat::Md);
        assert_eq!(InlineFormat::of_file("x.txt"), InlineFormat::Txt);
        assert_eq!(InlineFormat::of_file("pairs.jsonl"), InlineFormat::Jsonl);
        // A name that says none of them is read as JSONL, as the web's.
        assert_eq!(InlineFormat::of_file("data.parquet"), InlineFormat::Jsonl);
        for (format, _, wire) in InlineFormat::CHOICES {
            assert_eq!(format.wire(), wire);
            assert_eq!(InlineFormat::from_wire(wire), Some(format));
        }
        assert_eq!(InlineFormat::from_wire("xml"), None);
    }

    #[test]
    fn test_should_fill_the_field_with_the_samples_in_the_webs_own_words() {
        let (data, format, reward) = Sample::Dpo.data();
        assert_eq!(format, InlineFormat::Jsonl);
        assert_eq!(reward, None);
        let mut lines = data.lines();
        assert_eq!(
            lines.next(),
            Some(
                r#"{"prompt":"Summarize in one crisp sentence: How does LoRA reduce fine-tuning GPU memory?","chosen":"LoRA freezes the base model weights and trains tiny low-rank adapter matrices, cutting memory by 4x or more.","rejected":"Well, that is a very interesting question! There are many things to consider when talking about LoRA and deep learning models in general, so let me begin with a long history of neural networks..."}"#
            )
        );
        assert_eq!(lines.count(), 9);

        let (data, format, reward) = Sample::Grpo.data();
        assert_eq!(format, InlineFormat::Jsonl);
        assert_eq!(reward, Some("exact"));
        assert!(data.starts_with(
            r#"{"prompt":"Compute 12 + 7. Reply with only the integer.","answer":"19"}"#
        ));

        let (data, format, reward) = Sample::Sft.data();
        assert_eq!(format, InlineFormat::Csv);
        assert_eq!(reward, None);
        assert_eq!(data.lines().count(), 11);
    }
}
