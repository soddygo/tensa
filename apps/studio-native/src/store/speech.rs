//! Speech synthesis: what to say and how, the voices the server has, the clips
//! made (the server's history of them, and the latest), and playing them. The
//! `VoxCPM` and `IndexTTS` workbenches' state is here; `F5-TTS`'s workbench
//! keeps its own in [`super::f5tts`], and only its draft of what to say here.

use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};

use nsh_core::{file_dialog::FileFilter, prelude::*};

use crate::{
    api::{
        self,
        speech::{
            HistoryEntry, SpeechRequest, StreamItem, TtsEngine, Voices, artifact_url, base64,
        },
    },
    audio::{decode::to_wav, output::PcmPlayer, playback},
    store::{Microphone, ask_for_file, ask_where_to_save, media as runner, mic::MicMeter},
};

/// A tab of the Speech page, as the web Studio's sub-navigation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Stage {
    /// Text to Speech.
    #[default]
    Speak,
    /// Voice Cloning.
    Clone,
    /// `LoRA` Recording Studio.
    Record,
}

/// The Speech page's tab.
#[must_use]
pub fn stage() -> Signal<Stage> {
    global()
}

/// Sets one of the 8 emotion sliders (`0..=1`).
pub fn set_emotion(index: usize, value: f32) {
    update(move |state| {
        if let Some(slot) = state.emo_vector.get_mut(index) {
            *slot = value.clamp(0.0, 1.0);
        }
    });
}

/// Puts every emotion slider back to zero, and the alpha back to 1, as the
/// web Studio's Reset does.
pub fn reset_emotions() {
    update(|state| {
        state.emo_vector = [0.0; 8];
        "1.00".clone_into(&mut state.emo_alpha);
    });
}

/// What an engine is asked to say, and how it samples: each engine keeps
/// its own, as the web Studio's workbenches do, so switching drops no draft.
#[derive(Debug, Clone, PartialEq)]
pub struct EngineDraft {
    /// What to say.
    pub text: String,
    /// The sampling temperature, as typed (`F5-TTS` has none: empty, and
    /// never read under it).
    pub temperature: String,
    /// The speaking rate.
    pub speed: f32,
    /// A seed for a reproducible clip, as typed.
    pub seed: String,
}

impl Default for EngineDraft {
    /// `VoxCPM`'s: the web Studio's second sample, its temperature, and the
    /// rate and seed both workbenches open on.
    fn default() -> Self {
        Self {
            text: SAMPLE_TEXTS[1].1.to_owned(),
            temperature: "1.0".to_owned(),
            speed: 1.0,
            seed: String::new(),
        }
    }
}

impl EngineDraft {
    /// `IndexTTS`'s: the web Studio's director script sample, its
    /// temperature, and the rate and seed both workbenches open on.
    #[must_use]
    pub fn indextts() -> Self {
        Self {
            text: INDEX_SAMPLE.to_owned(),
            temperature: "0.8".to_owned(),
            ..Self::default()
        }
    }

    /// `F5-TTS`'s: the web Studio's first sample prompt for it, the rate
    /// both workbenches open on, and the seed its field opens on (`42`).
    #[must_use]
    pub fn f5tts() -> Self {
        Self {
            text: super::f5tts::SAMPLE_PROMPTS[0].1.to_owned(),
            temperature: String::new(),
            speed: 1.0,
            seed: "42".to_owned(),
        }
    }
}

/// Two sample texts to start from, as the web Studio offers.
pub const SAMPLE_TEXTS: [(&str, &str); 2] = [
    (
        "Tech Podcast",
        "Welcome back to Tensa Local Audio. Today we are running VoxCPM2 completely locally on \
         GPU with real-time 48 kHz streaming synthesis and zero cloud latency.",
    ),
    (
        "中英混读示例",
        "大家好，欢迎来到 Tensa Studio 本地语音工作台。今天我们直接在本地 GPU 上运行 \
         VoxCPM2，实现 48 kHz 高清流式语音合成与零样本声音克隆。",
    ),
];

/// The web Studio's `IndexTTS` workbench opens on this director script.
pub const INDEX_SAMPLE: &str = concat!(
    "[[emo=平静:0.45]][[speed=0.95]]夜色渐深，窗外的雨声细密而温柔。",
    "\n\n",
    "[[emo=高兴:0.55]][[pause=600]]欢迎使用 IndexTTS-2.5 情感与导演脚本语音工作台。"
);

/// What the web Studio's clone wizard says to record, used when asked.
pub const CLONE_SAMPLE_PROMPT: &str =
    "Hello everyone, this is my natural voice recorded quietly for voice cloning. \
     大家好，这是我在安静环境下录制的一段自然人声，用于生成清晰稳定的克隆音色。";

/// Fills the text with one of [`SAMPLE_TEXTS`].
pub fn fill_text(sample: &'static str) {
    update(move |state| sample.clone_into(&mut state.draft_mut().text));
}

/// Fills the high-fidelity prompt with the web Studio's sample.
pub fn fill_sample_prompt() {
    update(move |state| CLONE_SAMPLE_PROMPT.clone_into(&mut state.prompt_text));
}

/// The tone presets the Studio offers, as `(id, label, instruction)`.
pub const TONE_PRESETS: [(&str, &str, &str); 11] = [
    ("", "Natural Default", ""),
    (
        "tech-pod",
        "Tech Podcast",
        "calm conversational tech podcast host, clear articulation",
    ),
    (
        "studio-host",
        "Studio Host",
        "warm confident studio host, natural pacing",
    ),
    (
        "news",
        "News Anchor",
        "crisp authoritative news anchor, steady rhythm",
    ),
    (
        "bedtime",
        "Gentle Story",
        "soft gentle bedtime storyteller, unhurried warm tone",
    ),
    (
        "energetic",
        "Energetic",
        "upbeat enthusiastic creator, expressive dynamic energy",
    ),
    (
        "whisper",
        "Soft Whisper",
        "close intimate soft whisper, calm and delicate",
    ),
    (
        "bilingual",
        "Bilingual Tech",
        "clear bilingual technical lecturer, crisp English and Chinese",
    ),
    (
        "assistant",
        "Polite Helper",
        "friendly helpful assistant, polite and concise",
    ),
    (
        "intimate",
        "Warm Friendly",
        "warm natural friend chatting over coffee",
    ),
    ("__custom__", "Custom…", ""),
];

/// A clip: what the server kept, or what this device wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clip {
    /// Its id (the artifact's, or the temporary file's).
    pub id: String,
    /// What it says, as a title.
    pub title: String,
    /// How long it is, when known.
    pub duration_ms: Option<u64>,
    /// When it was made, in Unix seconds.
    pub created_at: u64,
    /// How many bytes the file is, when the server kept it.
    pub size_bytes: u64,
    /// The engine that made it, as the server's history notes it
    /// (`indextts`, `voxcpm2`), when it notes one.
    pub engine: Option<String>,
    /// The model that made it, by id.
    pub model_id: String,
    /// Where it lives.
    pub source: ClipSource,
}

/// Where a clip lives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipSource {
    /// The server's artifact, by id.
    Artifact(String),
    /// A file this device wrote.
    File(std::path::PathBuf),
}

impl Clip {
    /// The URL the player takes.
    #[must_use]
    pub fn url(&self) -> String {
        match &self.source {
            ClipSource::Artifact(artifact_id) => artifact_url(artifact_id),
            ClipSource::File(path) => format!("file://{}", path.display()),
        }
    }

    /// The artifact's id, when the server kept the clip.
    #[must_use]
    pub fn artifact_id(&self) -> Option<&str> {
        match &self.source {
            ClipSource::Artifact(artifact_id) => Some(artifact_id),
            ClipSource::File(_) => None,
        }
    }

    /// A clip this device wrote, made by `model`.
    #[must_use]
    pub fn local(
        title: String,
        duration_ms: Option<u64>,
        model: &str,
        path: std::path::PathBuf,
    ) -> Self {
        Self {
            id: api::dto::make_id("clip"),
            title,
            duration_ms,
            created_at: api::dto::unix_millis() / 1000,
            size_bytes: 0,
            engine: Some(engine_of(model)),
            model_id: model.to_owned(),
            source: ClipSource::File(path),
        }
    }

    /// Whether the clip is the server's to delete.
    #[must_use]
    pub fn is_kept_by_server(&self) -> bool {
        matches!(self.source, ClipSource::Artifact(_))
    }

    /// Whether `IndexTTS` made it, as the history tells the engines apart.
    #[must_use]
    pub fn is_index_tts(&self) -> bool {
        clip_belongs(self, TtsEngine::IndexTts)
    }
}

/// The engine a model id names, as the server's history notes it.
#[must_use]
pub fn engine_of(model_id: &str) -> String {
    let id = model_id.to_ascii_lowercase();
    if id.contains("indextts") {
        "indextts".to_owned()
    } else if id.contains("f5") {
        "f5tts".to_owned()
    } else {
        "voxcpm2".to_owned()
    }
}

impl From<HistoryEntry> for Clip {
    fn from(entry: HistoryEntry) -> Self {
        Self {
            id: entry.id.clone(),
            title: entry.title,
            duration_ms: None,
            created_at: entry.created_at_unix_s,
            size_bytes: entry.size_bytes,
            engine: entry
                .metadata
                .get("engine")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned),
            model_id: entry.model_id,
            source: ClipSource::Artifact(entry.id),
        }
    }
}

/// How many of the server's clips a page of history shows, as the web Studio
/// does: 12 for `IndexTTS`, 15 for `VoxCPM`, every one read for `F5-TTS`.
#[must_use]
pub fn history_shown(engine: TtsEngine) -> usize {
    match engine {
        TtsEngine::IndexTts => 12,
        TtsEngine::VoxCpm => 15,
        TtsEngine::F5Tts => HISTORY_FETCHED,
    }
}

/// Whether `clip` is listed under `engine`, as the web Studio filters the
/// history: `IndexTTS` lists what its engine or model made; `VoxCPM` what
/// carries no engine note or its own; `F5-TTS` what its engine or a model
/// with `f5` in its id made.
#[must_use]
pub fn clip_belongs(clip: &Clip, engine: TtsEngine) -> bool {
    let by_index = clip.engine.as_deref() == Some("indextts")
        || clip.model_id.to_ascii_lowercase().contains("indextts");
    match engine {
        TtsEngine::IndexTts => by_index,
        TtsEngine::VoxCpm => clip
            .engine
            .as_deref()
            .is_none_or(|engine| engine == "voxcpm2"),
        TtsEngine::F5Tts => is_f5_clip(clip.engine.as_deref(), &clip.model_id),
    }
}

/// Whether a clip the history tells of is `F5-TTS`'s, as its workbench
/// filters them: its engine notes `f5tts`, or its model's id says `f5`.
#[must_use]
pub fn is_f5_clip(engine: Option<&str>, model_id: &str) -> bool {
    engine == Some("f5tts") || model_id.to_ascii_lowercase().contains("f5")
}

/// The clips the history has under `engine`, newest first: what its title
/// counts.
#[must_use]
pub fn clips_for(engine: TtsEngine) -> Vec<Clip> {
    speech().with(|state| {
        state
            .clips
            .iter()
            .filter(|clip| clip_belongs(clip, engine))
            .cloned()
            .collect()
    })
}

/// The clips the history lists under `engine`, as many as the web Studio
/// shows.
#[must_use]
pub fn history_for(engine: TtsEngine) -> Vec<Clip> {
    let mut clips = clips_for(engine);
    clips.truncate(history_shown(engine));
    clips
}

/// What the history is called under `engine`, and what it says when it is
/// empty, as the web Studio's does.
#[must_use]
pub fn history_words(engine: TtsEngine) -> (&'static str, &'static str) {
    match engine {
        TtsEngine::IndexTts => ("Recent IndexTTS Clips", "No IndexTTS clips yet."),
        TtsEngine::VoxCpm => ("Recent History", "No generated clips yet."),
        TtsEngine::F5Tts => ("F5-TTS History", "No F5-TTS clips generated yet."),
    }
}

/// A reference clip to clone a voice from.
#[derive(Debug, Clone, PartialEq)]
pub struct ReferenceAudio {
    /// The file's name.
    pub name: String,
    /// Its bytes, as base64 for the request.
    pub base64: String,
    /// How long the decoded clip is.
    pub duration_secs: Option<f64>,
    /// Where the clip's WAV is written for the player (`file://…`); `None`
    /// when it could not be written, and the clip then only speaks in
    /// requests.
    pub url: Option<String>,
}

impl ReferenceAudio {
    /// The clip of a decoded `wav`: encoded for the request, and written
    /// where the player reads it as the web's `<audio controls>` does its
    /// blob.
    async fn kept(name: String, wav: &[u8], duration_secs: Option<f64>) -> Self {
        let path =
            std::env::temp_dir().join(format!("tensa-studio-{}.wav", api::dto::make_id("ref")));
        let written = write_bytes(path.clone(), wav.to_vec()).await;
        if let Err(error) = &written {
            log::warn!("reference clip {}: {error}", path.display());
        }
        Self {
            name,
            base64: base64(wav),
            duration_secs,
            url: written.ok().map(|()| format!("file://{}", path.display())),
        }
    }

    /// How the web Studio names a picked clip: `name (X.Xs)` when its length
    /// is known, else the name.
    #[must_use]
    pub fn label(&self) -> String {
        self.duration_secs.map_or_else(
            || self.name.clone(),
            |secs| format!("{} ({secs:.1}s)", self.name),
        )
    }
}

/// Which voice says it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum VoiceChoice {
    /// The engine's own voice, shaped by the instruction.
    #[default]
    Default,
    /// A built-in `VoxCPM` voice-design preset, by id.
    Preset(String),
    /// A cloned voice saved on the server, or an `IndexTTS` voice, by name.
    Saved(String),
}

impl VoiceChoice {
    /// The voice as a choice shows it.
    #[must_use]
    pub fn value(&self) -> String {
        match self {
            VoiceChoice::Default => "default".to_owned(),
            VoiceChoice::Preset(id) => format!("preset:{id}"),
            VoiceChoice::Saved(name) => format!("voice:{name}"),
        }
    }

    /// Reads back what [`VoiceChoice::value`] wrote.
    #[must_use]
    pub fn of(value: &str) -> Self {
        if let Some(id) = value.strip_prefix("preset:") {
            VoiceChoice::Preset(id.to_owned())
        } else if let Some(name) = value.strip_prefix("voice:") {
            VoiceChoice::Saved(name.to_owned())
        } else {
            VoiceChoice::Default
        }
    }
}

/// The instruction a request sends, as the web Studio's `effectiveInstruct`:
/// under a preset voice, the preset's own instruction merged with the tone's
/// (`base, tone`) when they differ; else the tone's, or the preset's when the
/// tone is silent.
#[must_use]
pub fn merged_instruct(preset: Option<&str>, tone: &str) -> String {
    let base = preset.map_or("", str::trim);
    if base.is_empty() || base == tone {
        tone.to_owned()
    } else if tone.is_empty() {
        base.to_owned()
    } else {
        format!("{base}, {tone}")
    }
}

/// How a reference clip is cloned, as the web Studio offers it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CloneMode {
    /// From its timbre alone, so style instructions apply and switching is
    /// fast.
    #[default]
    Fast,
    /// From the clip and the exact words it says: the continuation clone.
    HighFidelity,
}

impl CloneMode {
    /// Both, in the order the choice shows them.
    pub const ALL: [CloneMode; 2] = [CloneMode::Fast, CloneMode::HighFidelity];

    /// The name the choice shows.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            CloneMode::Fast => "Fast Clone (Recommended)",
            CloneMode::HighFidelity => "High-Fidelity Transcript Clone",
        }
    }

    /// What it does, under the name.
    #[must_use]
    pub fn summary(self) -> &'static str {
        match self {
            CloneMode::Fast => {
                "Timbre reference only — supports style instructions & fast switching."
            }
            CloneMode::HighFidelity => {
                "Ultimate continuation cloning using reference audio + exact spoken transcript."
            }
        }
    }
}

/// The Speech page.
#[allow(clippy::struct_excessive_bools)] // a form of switches: the switches themselves
#[derive(Debug, Clone, PartialEq)]
pub struct SpeechState {
    /// The engine.
    pub engine: TtsEngine,
    /// Which `VoxCPM` voice says it (the web's `VoxCPM` workbench's own
    /// choice; `IndexTTS` has [`Self::index_voice`]).
    pub voice: VoiceChoice,
    /// The `.itts_voice` profile `IndexTTS` speaks in, once the server lists
    /// one (the web's `voiceId`).
    pub index_voice: Option<String>,
    /// The tone chip chosen (an id of [`TONE_PRESETS`]).
    pub tone: String,
    /// The custom instruction, when the `Custom…` chip is chosen.
    pub custom_instruct: String,
    /// The pitch shift, in semitones.
    pub pitch: f32,
    /// Whether the pitch is kept when the rate is not 1.
    pub preserve_pitch: bool,
    /// The language (`en`, `zh`), for `IndexTTS`.
    pub language: String,
    /// The `DeepSeek` API key for annotating a script, when the server has none.
    pub deepseek_key: String,
    /// Whether the script is being annotated.
    pub annotating: bool,
    /// Whether a cloned voice is being saved, as the web Studio's
    /// `cloneSaving`: the button turns and cannot be pressed again.
    pub saving_voice: bool,
    /// Each engine's script and temperature, by [`TtsEngine`]: the one
    /// shown is [`Self::draft`].
    pub drafts: [EngineDraft; 3],
    /// The script as it was before the last annotation, to put back.
    pub text_before_annotate: Option<String>,
    /// Whether the `IndexTTS` inline control cheatsheet is open.
    pub cheatsheet_open: bool,
    /// Whether `IndexTTS`'s advanced sampling card is open (the web's
    /// `details`, shut until opened).
    pub index_advanced_open: bool,
    /// A clip to clone a `VoxCPM` voice from (the clone wizard's; never
    /// sent with a synthesis).
    pub ref_audio: Option<ReferenceAudio>,
    /// The reference `WAV` `IndexTTS` speaks in instead of a profile (the
    /// web's zero-shot override).
    pub index_ref_audio: Option<ReferenceAudio>,
    /// A clip whose emotion the voice copies (`IndexTTS`).
    pub emo_audio: Option<ReferenceAudio>,
    /// The CFM guidance scale, as typed.
    pub cfg: String,
    /// The CFM ODE steps, as typed.
    pub steps: String,
    /// The most audio patches per chunk, as typed.
    pub max_tokens: String,
    /// The weighted length of a chunk, as typed.
    pub chunk_units: String,
    /// The streaming chunk patches, as typed.
    pub stream_patches: String,
    /// Whether punctuation splits the text into chunks.
    pub auto_chunk: bool,
    /// Whether silence is trimmed from a reference clip.
    pub trim_vad: bool,
    /// Whether CFG-Zero* projection scaling is on.
    pub cfg_zero_star: bool,
    /// The 8-class emotion sliders, for `IndexTTS`: happy, angry, sad,
    /// afraid, disgusted, melancholic, surprised, calm.
    pub emo_vector: [f32; 8],
    /// How strongly the emotion vector applies.
    pub emo_alpha: String,
    /// The language model's top-k, for `IndexTTS`.
    pub top_k: String,
    /// The pause between paragraphs, in milliseconds, for `IndexTTS`.
    pub paragraph_pause_ms: String,
    /// Whether the voice carries over between sentences, for `IndexTTS`.
    pub continuity: bool,
    /// Whether the language model samples greedily, for `IndexTTS`.
    pub greedy: bool,
    /// Whether `IndexTTS` renders at 48 kHz instead of 22.05 kHz.
    pub hifi: bool,
    /// Whether the advanced fields show.
    pub advanced: bool,
    /// Whether a synthesis streams its audio while it is made.
    pub stream: bool,
    /// Whether a stream is being read right now.
    pub streaming: bool,
    /// Whether the live audition sounds right now (the web's `auditionActive`):
    /// from the first piece of audio until muted, stopped or ended.
    pub auditioning: bool,
    /// How far a synthesis is, in the web Studio's words (`Connecting to
    /// IndexTTS stream…`, `Completed`, `Failed`, `Cancelled`).
    pub status: Option<String>,
    /// The summary line of the clip made last: voice, language, speed, rate,
    /// audio and total time, first segment.
    pub summary: Option<String>,
    /// The sentence a streaming `IndexTTS` synthesis is on, while one runs.
    pub sentence: Option<String>,
    /// The name a cloned voice is saved under, as typed.
    pub save_name: String,
    /// What the reference clip says, for a high-fidelity voice (the clip is
    /// then also its prompt).
    pub prompt_text: String,
    /// How the reference clip is cloned.
    pub clone_mode: CloneMode,
    /// The microphone recording a reference clip.
    pub clone_meter: MicMeter,
    /// How a `VoxCPM` synthesis went, in the web Studio's words (`Streaming
    /// 48 kHz PCM…`, `Playing live · TTFA 320ms`, `Stream complete · 1.20s`,
    /// `WAV ready`, `Stopped`, `Failed`).
    pub note: Option<String>,
    /// What the `VoxCPM` clip made last cost, as the web's pills say it.
    pub telemetry: Option<api::speech::VoxTelemetry>,
    /// Whether the chunks of the text were previewed, and how they split.
    pub chunks: Vec<String>,
    /// Whether a synthesis runs.
    pub busy: bool,
    /// Why the last one failed.
    pub error: Option<String>,
    /// The clips the server kept, newest first, every engine's.
    pub clips: Vec<Clip>,
    /// The one made last.
    pub latest: Option<Clip>,
    /// The latest clip's waveform bars, once its WAV is read.
    pub peaks: Vec<f32>,
    /// Whether the equivalent command was just copied.
    pub copied_cli: bool,
}

impl SpeechState {
    /// The draft of the engine shown.
    #[must_use]
    pub fn draft(&self) -> &EngineDraft {
        &self.drafts[self.engine.index()]
    }

    /// The draft of the engine shown, to change.
    pub fn draft_mut(&mut self) -> &mut EngineDraft {
        &mut self.drafts[self.engine.index()]
    }

    /// The instruction the tone chip stands for: the custom one when
    /// `Custom…` is chosen, else the preset's own.
    #[must_use]
    pub fn active_tone_instruct(&self) -> String {
        if self.tone == "__custom__" {
            return self.custom_instruct.trim().to_owned();
        }
        TONE_PRESETS
            .iter()
            .find(|(id, _, _)| *id == self.tone)
            .map_or_else(String::new, |(_, _, text)| (*text).to_owned())
    }

    /// Whether the script can be annotated: it says something, holds no inline
    /// control, and no annotation runs.
    #[must_use]
    pub fn can_annotate(&self) -> bool {
        !self.annotating
            && !self.draft().text.trim().is_empty()
            && !self.draft().text.contains("[[")
    }

    /// Whether the script is verse (it has a blank line), as the web tells
    /// the annotator with `poetry`.
    #[must_use]
    pub fn is_poetry(&self) -> bool {
        self.draft().text.contains("\n\n")
    }

    /// Whether a voice can be saved: a reference clip and a name.
    #[must_use]
    pub fn can_save_voice(&self) -> bool {
        !self.saving_voice && self.ref_audio.is_some() && !self.save_name.trim().is_empty()
    }
}

impl Default for SpeechState {
    fn default() -> Self {
        Self {
            engine: TtsEngine::default(),
            voice: VoiceChoice::Default,
            index_voice: None,
            tone: String::new(),
            custom_instruct: String::new(),
            pitch: 0.0,
            preserve_pitch: true,
            // The web Studio's IndexTTS workbench opens on Mandarin.
            language: "zh".to_owned(),
            deepseek_key: String::new(),
            annotating: false,
            saving_voice: false,
            text_before_annotate: None,
            cheatsheet_open: false,
            index_advanced_open: false,
            drafts: [
                EngineDraft::default(),
                EngineDraft::indextts(),
                EngineDraft::f5tts(),
            ],
            ref_audio: None,
            index_ref_audio: None,
            emo_audio: None,
            cfg: "2.0".to_owned(),
            steps: "15".to_owned(),
            // The web Studio's defaults, always sent.
            max_tokens: "2000".to_owned(),
            chunk_units: "180".to_owned(),
            stream_patches: "2".to_owned(),
            auto_chunk: true,
            trim_vad: true,
            cfg_zero_star: true,
            emo_vector: [0.0; 8],
            emo_alpha: "1.0".to_owned(),
            top_k: "3".to_owned(),
            paragraph_pause_ms: "600".to_owned(),
            continuity: false,
            greedy: false,
            hifi: false,
            advanced: false,
            stream: true,
            streaming: false,
            auditioning: false,
            status: None,
            summary: None,
            sentence: None,
            save_name: String::new(),
            prompt_text: String::new(),
            clone_mode: CloneMode::default(),
            clone_meter: MicMeter::default(),
            note: None,
            telemetry: None,
            chunks: Vec::new(),
            busy: false,
            error: None,
            clips: Vec::new(),
            latest: None,
            peaks: Vec::new(),
            copied_cli: false,
        }
    }
}

/// The Speech page's state.
#[must_use]
pub fn speech() -> Signal<SpeechState> {
    global()
}

/// Changes the state with `change`.
pub fn update(change: impl FnOnce(&mut SpeechState) + 'static) {
    speech().update(|state| change(state));
}

/// The voices the server has.
#[must_use]
pub fn voices() -> Signal<Voices> {
    global()
}

/// Opens on the page: reads the voices and the clips.
pub fn load() {
    runner::root_spawn(async move {
        load_voices().await;
        load_clips().await;
    });
}

/// Plays or stops a saved voice's reference clip.
pub fn preview_voice(name: &str) {
    api::speech::preview_voice(name);
}

/// Reads the voices again (the Refresh button).
pub fn reload_voices() {
    runner::root_spawn(async move { load_voices().await });
}

/// Reads the voices the server has.
pub async fn load_voices() {
    match api::speech::voices().await {
        Ok(list) => voices().set(list),
        Err(error) => log::debug!("speech voices: {error}"),
    }
}

/// A tone preset's label.
#[must_use]
pub fn tone_label(tone: &str) -> &'static str {
    TONE_PRESETS
        .iter()
        .find(|(id, _, _)| *id == tone)
        .map_or("Custom…", |(_, label, _)| *label)
}

/// Picks a tone preset chip.
pub fn pick_tone(id: &str) {
    let id = id.to_owned();
    update(move |state| state.tone = id);
}

/// The instruction a request sends: the tone's, merged with the preset
/// voice's own when one is chosen (the web Studio's `effectiveInstruct`).
#[must_use]
pub fn effective_instruct() -> String {
    speech().with(|state| {
        let preset = match &state.voice {
            VoiceChoice::Preset(id) => voices().with(|voices| {
                voices
                    .presets
                    .iter()
                    .find(|preset| preset.id == *id)
                    .map(|preset| preset.instruct.clone())
            }),
            VoiceChoice::Default | VoiceChoice::Saved(_) => None,
        };
        let tone = state.active_tone_instruct();
        merged_instruct(preset.as_deref(), &tone)
    })
}

/// Chooses the first registered `IndexTTS` voice while `IndexTTS` speaks in
/// none the server lists (none chosen yet, or the one chosen gone), as the
/// web's list does.
pub fn set_default_index_voice() {
    let listed = voices().with(|voices| {
        voices
            .indextts_voices
            .iter()
            .map(|voice| voice.id.clone())
            .collect::<Vec<_>>()
    });
    let Some(first) = listed.first().cloned() else {
        return;
    };
    let chosen = speech().with(|state| {
        state.engine == TtsEngine::IndexTts
            && state
                .index_voice
                .as_ref()
                .is_none_or(|id| !listed.contains(id))
    });
    if chosen {
        update(move |state| state.index_voice = Some(first));
    }
}

/// Shows the workbench of `engine`: `IndexTTS` has one view only, as the
/// web's has, so its stage is the speech's; what the other engine last
/// failed at goes with its view (the web keeps an error per workbench).
pub fn select_engine(engine: TtsEngine) {
    update(move |state| {
        state.engine = engine;
        state.error = None;
    });
    if engine == TtsEngine::IndexTts {
        stage().set(Stage::Speak);
    }
}

/// Chooses the `.itts_voice` profile `IndexTTS` speaks in.
pub fn pick_index_voice(id: &str) {
    let id = id.to_owned();
    update(move |state| state.index_voice = Some(id));
}

/// Picks a voice: a preset's id, a cloned voice's name, or the default.
pub fn pick_voice(value: &str) {
    let voice = VoiceChoice::of(value);
    update(move |state| state.voice = voice);
}

/// Reads a clip's waveform from its WAV: an artifact from the server, a file
/// from this device.
pub async fn load_peaks(clip: &Clip) {
    let Some(peaks) = peaks_of(clip).await else {
        return;
    };
    let id = clip.id.clone();
    speech().update(move |state| {
        if state.latest.as_ref().is_some_and(|latest| latest.id == id) {
            state.peaks = peaks;
        }
    });
}

/// A clip's waveform bars, read from its WAV: an artifact from the server,
/// a file from this device; `None` when there is nothing to read.
pub(crate) async fn peaks_of(clip: &Clip) -> Option<Vec<f32>> {
    let bytes = match &clip.source {
        ClipSource::Artifact(id) => api::speech::artifact(id).await.ok(),
        ClipSource::File(path) => tokio::fs::read(path).await.ok(),
    };
    bytes
        .as_deref()
        .and_then(|bytes| crate::audio::wav::read_wav(bytes).ok())
        .map(|wav| crate::audio::wav::peaks(&wav.samples, 180))
}

/// The `voxcpm speak` command that says the same thing as the form, as the
/// web Studio mirrors it.
#[must_use]
pub fn cli_command() -> String {
    use std::fmt::Write as _;
    speech().with(|state| {
        let text: String = state.draft().text.trim().chars().take(80).collect();
        let mut command = format!(
            "voxcpm speak {}",
            serde_json::to_string(&if text.is_empty() {
                "Hello".to_owned()
            } else {
                text
            })
            .unwrap_or_else(|_| "\"Hello\"".to_owned())
        );
        match &state.voice {
            VoiceChoice::Saved(name) => {
                let _ = write!(command, " --voice {name}");
            }
            VoiceChoice::Preset(id) => {
                let _ = write!(command, " --preset {id}");
            }
            VoiceChoice::Default => {}
        }
        let instruct = effective_instruct();
        if !instruct.is_empty() {
            let _ = write!(
                command,
                " --instruct {}",
                serde_json::to_string(&instruct).unwrap_or_default()
            );
        }
        if (state.draft().speed - 1.0).abs() > 0.001 {
            let _ = write!(command, " --speed {}", state.draft().speed);
        }
        if !state.preserve_pitch {
            command.push_str(" --no-preserve-pitch");
        }
        if state.pitch.abs() > 0.001 {
            let _ = write!(command, " --pitch {}", state.pitch);
        }
        if let Ok(steps) = state.steps.trim().parse::<u32>()
            && steps != 10
        {
            let _ = write!(command, " --steps {steps}");
        }
        if let Ok(cfg) = state.cfg.trim().parse::<f64>()
            && (cfg - 2.0).abs() > f64::EPSILON
        {
            let _ = write!(
                command,
                " --cfg {}",
                if cfg.fract().abs() < f64::EPSILON {
                    format!("{cfg:.0}")
                } else {
                    format!("{cfg:.1}")
                }
            );
        }
        if !state.draft().seed.trim().is_empty() {
            let _ = write!(command, " --seed {}", state.draft().seed.trim());
        }
        command
    })
}

/// Copies the equivalent command, and says so for a moment.
pub fn copy_cli() {
    let command = cli_command();
    speech().update(|state| state.copied_cli = true);
    crate::store::media::root_spawn(async move {
        set_clipboard_text(command).await;
    });
    drop(set_timeout(std::time::Duration::from_millis(1600), || {
        speech().update(|state| state.copied_cli = false);
    }));
}

/// How many of the server's clips are read, as the web Studio reads.
const HISTORY_FETCHED: usize = 30;

/// Reads the clips the server kept.
pub async fn load_clips() {
    match api::speech::history("tts", HISTORY_FETCHED).await {
        Ok(entries) => {
            speech().update(|state| state.clips = entries.into_iter().map(Clip::from).collect());
        }
        Err(error) => log::debug!("speech history: {error}"),
    }
}

/// Deletes a clip of the history (the web Studio's trash): the server's
/// artifact goes, and the list is read again; a file this device wrote is
/// only forgotten.
pub fn delete_clip(clip: &Clip) {
    match &clip.source {
        ClipSource::Artifact(id) => {
            let id = id.to_owned();
            runner::root_spawn(async move {
                match api::speech::delete_artifact(&id).await {
                    Ok(()) => load_clips().await,
                    Err(error) => {
                        speech().update(move |state| state.error = Some(error.to_string()));
                    }
                }
            });
        }
        ClipSource::File(_) => {
            let id = clip.id.clone();
            update(move |state| state.clips.retain(|clip| clip.id != id));
        }
    }
}

/// Asks the model to annotate the text as a director's script for `IndexTTS`
/// (emotions, pacing), and puts what it wrote in place of the text. Refused
/// while the script is empty, holds an inline control, or an annotation runs.
pub fn annotate() {
    let prepared = speech().with(|state| {
        if !state.can_annotate() {
            return None;
        }
        Some((
            state.draft().text.trim().to_owned(),
            (!state.deepseek_key.trim().is_empty()).then(|| state.deepseek_key.trim().to_owned()),
            state.is_poetry(),
        ))
    });
    let Some((text, key, poetry)) = prepared else {
        return;
    };
    update(|state| {
        state.annotating = true;
        state.error = None;
    });
    runner::root_spawn(async move {
        let outcome = api::speech::annotate(&text, poetry, key.as_deref()).await;
        update(|state| state.annotating = false);
        match outcome {
            Ok(script) => update(move |state| {
                state.text_before_annotate = Some(state.draft().text.clone());
                state.draft_mut().text = script;
            }),
            Err(error) => {
                let message = api::speech::annotate_error(&error);
                update(move |state| state.error = Some(message));
            }
        }
    });
}

/// Puts the script back as it was before the last annotation.
pub fn restore_before_annotate() {
    update(|state| {
        if let Some(text) = state.text_before_annotate.take() {
            state.draft_mut().text = text;
        }
    });
}

/// The web Studio's `IndexTTS` inline control snippets: the chip's label and
/// what it puts at the end of the script.
pub const DIRECTOR_SNIPPETS: [(&str, &str); 8] = [
    ("+ [[emo=平静:0.5]]", "[[emo=平静:0.5]]"),
    (
        "+ [[emo=低落:0.45,平静:0.25]]",
        "[[emo=低落:0.45,平静:0.25]]",
    ),
    ("+ [[emo=高兴:0.6]]", "[[emo=高兴:0.6]]"),
    ("+ [[temp=0.72]]", "[[temp=0.72]]"),
    ("+ [[speed=0.9]]", "[[speed=0.9]]"),
    ("+ [[pause=600]]", "[[pause=600]]"),
    ("+ [[reset]]", "[[reset]]"),
    ("+ <字|pin4>", "<荇|xing4>"),
];

/// The `IndexTTS` languages, as the web Studio lists them: the code and its name.
pub const INDEX_LANGUAGES: [(&str, &str); 7] = [
    ("zh", "普通话 (zh)"),
    ("en", "English (en)"),
    ("zh/en", "中英混合 (zh/en)"),
    ("yue", "粤语 (yue)"),
    ("ja", "日本語 (ja)"),
    ("es", "Español (es)"),
    ("ar", "العربية (ar)"),
];

/// The inline control reference: the syntax and what it does.
pub const DIRECTOR_REFERENCE: [(&str, &str); 8] = [
    ("[[emo=低落:0.45,平静:0.25]]", "8-class emotion blend"),
    ("[[temp=0.72]]", "vocal inflection temperature"),
    ("[[speed=0.9]]", "speaking rate scale"),
    ("[[pause=600]]", "pause before utterance (ms)"),
    ("[[voice=tyr]]", "switch .itts_voice mid-script"),
    ("[[lang=zh]]", "switch language mid-script"),
    ("[[reset]]", "reset overrides to defaults"),
    ("<荇|xing4>", "explicit pinyin pronunciation"),
];

/// Opens or shuts the advanced sampling card.
pub fn toggle_index_advanced() {
    update(|state| state.index_advanced_open = !state.index_advanced_open);
}

/// Opens or shuts the inline control cheatsheet.
pub fn toggle_cheatsheet() {
    update(move |state| state.cheatsheet_open = !state.cheatsheet_open);
}

/// Which clip a pick fills.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipKind {
    /// The clip a `VoxCPM` voice is cloned from.
    Reference,
    /// The reference `WAV` `IndexTTS` speaks in.
    IndexReference,
    /// The clip whose emotion the voice copies.
    Emotion,
}

/// Picks the clip a `VoxCPM` voice is cloned from.
pub fn pick_reference_audio() {
    pick_audio(ClipKind::Reference);
}

/// Picks the reference `WAV` `IndexTTS` speaks in.
pub fn pick_index_reference_audio() {
    pick_audio(ClipKind::IndexReference);
}

/// Picks the clip whose emotion `IndexTTS` copies.
pub fn pick_emo_audio() {
    pick_audio(ClipKind::Emotion);
}

/// Picks an audio clip for `kind`.
pub fn pick_audio(kind: ClipKind) {
    runner::root_spawn(async move {
        let Some(path) = ask_for_file(
            "audio clip",
            FileFilter::new("Audio", ["wav", "mp3", "m4a", "flac", "ogg"]),
        )
        .await
        else {
            return;
        };
        take_audio(kind, path).await;
    });
}

/// Takes the file at `path` as `kind`'s clip: as the web Studio's browser
/// does, it is decoded to mono 16-bit WAV at its own rate, whatever its
/// format, and that WAV is what the request carries. A file that cannot be
/// read sets the page's error and leaves the clip as it was.
async fn take_audio(kind: ClipKind, path: std::path::PathBuf) {
    let name = path.file_name().map_or_else(
        || "clip".to_owned(),
        |name| name.to_string_lossy().into_owned(),
    );
    let bytes = read_bytes(path.clone()).await;
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_owned);
    // Off the engine thread: a file decodes packet by packet.
    let decoded = super::off_thread(move || {
        to_wav(&bytes, extension.as_deref()).map_err(|error| error.to_string())
    })
    .await;
    let clip = match decoded {
        Ok(decoded) => {
            ReferenceAudio::kept(
                name.clone(),
                &decoded.wav,
                Some(decoded.duration.as_secs_f64()),
            )
            .await
        }
        Err(error) => {
            log::warn!("audio clip {name}: {error}");
            let message = format!("{name} could not be used: {error}");
            update(move |state| state.error = Some(message));
            return;
        }
    };
    if kind == ClipKind::Reference {
        stop_reference_preview();
    }
    speech().update(move |state| {
        // The clip is the page's: a file before it that could not be read
        // is no longer its news.
        state.error = None;
        match kind {
            ClipKind::Reference => state.ref_audio = Some(clip),
            ClipKind::IndexReference => state.index_ref_audio = Some(clip),
            ClipKind::Emotion => state.emo_audio = Some(clip),
        }
    });
}

/// Drops the reference clip.
pub fn drop_reference_audio() {
    stop_reference_preview();
    update(|state| state.ref_audio = None);
}

/// Drops the reference `WAV` `IndexTTS` spoke in.
pub fn drop_index_reference_audio() {
    update(|state| state.index_ref_audio = None);
}

/// Drops the emotion clip.
pub fn drop_emo_audio() {
    update(|state| state.emo_audio = None);
}

fn number<T: std::str::FromStr>(value: &str) -> Option<T> {
    value.trim().parse::<T>().ok()
}

/// The most audio patches per chunk, as the web Studio sends it: what was
/// typed, else its 2000, within its field's 10 to 8192.
fn max_patches(value: &str) -> usize {
    let patches = value
        .trim()
        .parse::<i64>()
        .unwrap_or(i64::try_from(DEFAULT_MAX_PATCHES).unwrap_or(i64::MAX));
    usize::try_from(patches)
        .unwrap_or(MIN_MAX_PATCHES)
        .clamp(MIN_MAX_PATCHES, MAX_MAX_PATCHES)
}

/// A seed field as the web Studio sends it: the whole number typed, or
/// nothing when the field is blank (the server draws one).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TypedSeed {
    /// Blank.
    Drawn,
    /// The whole number typed.
    Fixed(u64),
}

impl TypedSeed {
    /// What the request says of it: the number, or nothing for a drawn one.
    fn value(self) -> Option<u64> {
        match self {
            TypedSeed::Drawn => None,
            TypedSeed::Fixed(seed) => Some(seed),
        }
    }
}

/// Reads the seed field: `None` when it says anything but a whole number,
/// which makes no request.
fn typed_seed(value: &str) -> Option<TypedSeed> {
    let value = value.trim();
    if value.is_empty() {
        return Some(TypedSeed::Drawn);
    }
    value.parse::<u64>().ok().map(TypedSeed::Fixed)
}

/// Whether the page's state can be asked to speak: nothing runs, the text
/// says something, and a seed typed is a whole number.
fn askable(state: &SpeechState) -> bool {
    !state.busy
        && !state.draft().text.trim().is_empty()
        && typed_seed(&state.draft().seed).is_some()
}

/// Whether a press would speak: see `askable`.
#[must_use]
pub fn can_generate() -> bool {
    speech().with(askable)
}

/// The web Studio's `Max Patches` field: its own value, and its least and
/// most.
const DEFAULT_MAX_PATCHES: usize = 2000;
const MIN_MAX_PATCHES: usize = 10;
const MAX_MAX_PATCHES: usize = 8192;

/// Whether the synthesis in flight was asked to stop.
static STOPPED: AtomicBool = AtomicBool::new(false);

/// Whether the live audition is silenced until the stream ends (the web
/// Studio's Mute Preview).
static MUTED: AtomicBool = AtomicBool::new(false);

/// The speaker playing the live audition, while one runs.
static LIVE_PLAYER: Mutex<Option<Arc<PcmPlayer>>> = Mutex::new(None);

/// The speaker playing the live audition, when one does.
fn live_player() -> Option<Arc<PcmPlayer>> {
    LIVE_PLAYER.lock().ok().and_then(|slot| slot.clone())
}

/// Puts `player` as the live audition's speaker (`None` clears it).
fn set_live_player(player: Option<Arc<PcmPlayer>>) {
    if let Ok(mut slot) = LIVE_PLAYER.lock() {
        *slot = player;
    }
}

/// Silences the live audition: what is queued is dropped and what follows
/// is not played, while the synthesis goes on and the clip is kept whole
/// (the web Studio's Mute Preview).
pub fn mute_preview() {
    MUTED.store(true, Ordering::Relaxed);
    if let Some(player) = live_player() {
        player.clear();
    }
    update(|state| state.auditioning = false);
}

/// Whether the live audition was muted.
#[must_use]
pub fn preview_muted() -> bool {
    MUTED.load(Ordering::Relaxed)
}

/// Stops the synthesis in flight: the stream ends at its next piece, the
/// speaker is emptied, and the page is free again (the web Studio's Stop).
pub fn stop() {
    STOPPED.store(true, Ordering::Relaxed);
    playback::stop();
    if let Some(player) = live_player() {
        player.clear();
    }
    speech().update(|state| {
        state.busy = false;
        state.streaming = false;
        state.auditioning = false;
        state.sentence = None;
        // Each engine's workbench says it in its own way.
        if state.engine == TtsEngine::IndexTts {
            state.status = Some("Cancelled".to_owned());
        } else {
            state.note = Some("Stopped".to_owned());
        }
    });
}

/// Whether the synthesis was stopped, and the flag is cleared for the next.
fn take_stopped() -> bool {
    STOPPED.swap(false, Ordering::Relaxed)
}

/// Whether the text is ready but `IndexTTS` has neither a registered voice
/// nor a reference clip to speak in: said before the server has to.
fn index_tts_without_a_voice() -> bool {
    let without = speech().with(|state| {
        state.engine == TtsEngine::IndexTts
            && state.index_voice.is_none()
            && state.index_ref_audio.is_none()
            && !state.busy
            && !state.draft().text.trim().is_empty()
    });
    if without {
        // The server's own refusal, said before it has to.
        update(|state| {
            state.error = Some(
                "IndexTTS-2.5 requires a saved `.itts_voice` profile (`voice`) or \
                 `ref_audio_base64` reference WAV"
                    .to_owned(),
            );
        });
    }
    without
}

/// What a synthesis says about itself while it runs: what its clip is
/// called, and what its summary line names.
#[derive(Debug, Clone, PartialEq)]
pub struct StreamMeta {
    /// The clip's title (the text's start).
    pub title: String,
    /// The engine speaking.
    pub engine: TtsEngine,
    /// The model id the clip is recorded under.
    pub model: String,
    /// The voice the summary names (`voiceId`, else `ref-wav`).
    pub voice: String,
    /// The language, for `IndexTTS`.
    pub language: Option<String>,
    /// The speaking rate.
    pub speed: f32,
}

/// The summary line under the web Studio's waveform: `voice · lang ·
/// speed× · Hz · audio Ns · total Ns · first segment Ns`, each time as the
/// web's `toFixed(2)` words it, and the first segment only when it is known.
#[must_use]
pub fn summary_line(
    voice: &str,
    language: Option<&str>,
    speed: f32,
    sample_rate: Option<u32>,
    duration_ms: Option<u64>,
    elapsed_ms: Option<u64>,
    first_segment_ms: Option<u64>,
) -> String {
    format!(
        "{voice} · {} · {speed:.1}× · {} Hz · audio {:.2}s · total {:.2}s{}",
        language.unwrap_or(""),
        sample_rate.unwrap_or(22_050),
        millis_as_secs(duration_ms.unwrap_or(0)),
        millis_as_secs(elapsed_ms.unwrap_or(0)),
        first_segment_ms.map_or_else(String::new, |ms| {
            format!(" · first segment {:.2}s", millis_as_secs(ms))
        }),
    )
}

/// A count of milliseconds as seconds.
#[allow(clippy::cast_precision_loss)] // a count of milliseconds fits a double exactly
fn millis_as_secs(ms: u64) -> f64 {
    (ms as f64) / 1000.0
}

/// How long ago `started` was, in seconds.
fn millis_as_secs_of(started: Instant) -> f64 {
    millis_as_secs(u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX))
}

/// The request the page's state makes, and what its stream says about
/// itself: `None` when a synthesis runs already or there is nothing to say.
/// With a reference clip, `IndexTTS` speaks in it, not in a profile: the web
/// Studio sends no voice then.
fn request_of(state: &SpeechState) -> Option<(SpeechRequest, StreamMeta)> {
    if !askable(state) {
        return None;
    }
    let seed = typed_seed(&state.draft().seed)?.value();
    match state.engine {
        TtsEngine::VoxCpm => Some(voxcpm_request(state, seed)),
        TtsEngine::IndexTts => Some(index_tts_request(state, seed)),
        // `F5-TTS`'s workbench makes its own request ([`super::f5tts`]).
        TtsEngine::F5Tts => None,
    }
}

/// `VoxCPM`'s request, field for field as its workbench sends it: the voice
/// or the preset, the tone, the pacing and the advanced knobs. The clone
/// wizard's reference clip is never sent: a named voice speaks, as chosen.
fn voxcpm_request(state: &SpeechState, seed: Option<u64>) -> (SpeechRequest, StreamMeta) {
    let tone = state.active_tone_instruct();
    let voice = match &state.voice {
        VoiceChoice::Saved(name) => Some(name.clone()),
        VoiceChoice::Default | VoiceChoice::Preset(_) => None,
    };
    let request = SpeechRequest {
        // The listed model's id, as the web's workbench sends it; none when
        // the server lists none, and the server then chooses.
        model: state.engine.listed_id(),
        input: state.draft().text.trim().to_owned(),
        voice,
        preset: match &state.voice {
            VoiceChoice::Preset(id) => Some(id.clone()),
            VoiceChoice::Default | VoiceChoice::Saved(_) => None,
        },
        instruct: (!tone.is_empty()).then_some(tone),
        speed: state.draft().speed,
        pitch_semitones: Some(state.pitch),
        preserve_pitch: Some(state.preserve_pitch),
        cfg_value: number::<f32>(&state.cfg),
        inference_timesteps: number::<usize>(&state.steps),
        temperature: number::<f32>(&state.draft().temperature),
        stream_chunk_patches: number::<usize>(&state.stream_patches),
        max_tokens: Some(max_patches(&state.max_tokens)),
        chunk_max_units: number::<usize>(&state.chunk_units),
        auto_chunk: Some(state.auto_chunk),
        use_cfg_zero_star: Some(state.cfg_zero_star),
        trim_silence_vad: Some(state.trim_vad),
        ref_audio_base64: None,
        emo_audio_base64: None,
        language: None,
        emo_vector: None,
        emo_alpha: None,
        top_k: None,
        paragraph_pause_ms: None,
        sample_rate: None,
        continuity: None,
        greedy: None,
        seed,
        stream: Some(state.stream),
        response_format: Some("wav".to_owned()),
        save_artifact: None,
        ref_text: None,
        sway: None,
        use_epss: None,
        cfg_skip_tail: None,
        tea_cache_thresh: None,
    };
    let meta = StreamMeta {
        voice: match &state.voice {
            VoiceChoice::Saved(name) => name.clone(),
            VoiceChoice::Preset(id) => id.clone(),
            VoiceChoice::Default => "default".to_owned(),
        },
        title: request.input.chars().take(60).collect(),
        engine: state.engine,
        // The clip's own record of its engine: the listed id, or the usual.
        model: state.engine.id(),
        language: None,
        speed: state.draft().speed,
    };
    (request, meta)
}

/// `IndexTTS`'s request, the seventeen fields its workbench sends and no
/// other: the profile, or the reference `WAV` in its place; the emotion, the
/// language, the pacing and the sampling.
fn index_tts_request(state: &SpeechState, seed: Option<u64>) -> (SpeechRequest, StreamMeta) {
    let voice = state.index_voice.clone();
    let request = SpeechRequest {
        // As the web's workbench: the listed model, else `indextts-2.5`.
        model: Some(state.engine.id()),
        input: state.draft().text.trim().to_owned(),
        // With a reference clip, `IndexTTS` speaks in it, not in a profile:
        // the web Studio sends no voice then.
        voice: if state.index_ref_audio.is_some() {
            None
        } else {
            voice.clone()
        },
        preset: None,
        instruct: None,
        speed: state.draft().speed,
        pitch_semitones: None,
        preserve_pitch: None,
        cfg_value: None,
        inference_timesteps: None,
        temperature: number::<f32>(&state.draft().temperature),
        stream_chunk_patches: None,
        max_tokens: None,
        chunk_max_units: None,
        auto_chunk: None,
        use_cfg_zero_star: None,
        trim_silence_vad: None,
        ref_audio_base64: state
            .index_ref_audio
            .as_ref()
            .map(|audio| audio.base64.clone()),
        emo_audio_base64: state.emo_audio.as_ref().map(|audio| audio.base64.clone()),
        language: Some(state.language.clone()),
        emo_vector: state
            .emo_vector
            .iter()
            .any(|value| *value > 0.001)
            .then_some(state.emo_vector),
        emo_alpha: Some(number::<f32>(&state.emo_alpha).unwrap_or(1.0)),
        // As the web's field reads: a blank or a 0 is its own 3.
        top_k: Some(
            number::<u32>(&state.top_k)
                .filter(|top_k| *top_k > 0)
                .unwrap_or(3),
        ),
        paragraph_pause_ms: Some(number::<u32>(&state.paragraph_pause_ms).unwrap_or(600)),
        sample_rate: Some(if state.hifi { 48_000 } else { 22_050 }),
        continuity: Some(state.continuity),
        greedy: Some(state.greedy),
        seed,
        stream: None,
        response_format: None,
        save_artifact: Some(true),
        ref_text: None,
        sway: None,
        use_epss: None,
        cfg_skip_tail: None,
        tea_cache_thresh: None,
    };
    let meta = StreamMeta {
        // The summary names the profile chosen, or `ref-wav` when none is.
        voice: voice.unwrap_or_else(|| "ref-wav".to_owned()),
        title: request.input.chars().take(60).collect(),
        engine: state.engine,
        model: request
            .model
            .clone()
            .unwrap_or_else(|| state.engine.default_id().to_owned()),
        language: Some(state.language.clone()),
        speed: state.draft().speed,
    };
    (request, meta)
}

/// Says the text with the engine and the voice chosen, plays the clip, and
/// adds it to the list: the live stream when the toggle says so. `false`
/// when there is nothing to say, a synthesis runs already, or `IndexTTS`
/// has no voice to speak in.
#[must_use]
pub fn generate() -> bool {
    generate_with(None)
}

/// `VoxCPM`'s ⌘+Enter on its text (the web Studio's own shortcut): whether
/// this page takes it. `IndexTTS`'s and `F5-TTS`'s workbenches bind no key.
#[must_use]
pub fn takes_shortcut() -> bool {
    speech().with(|state| state.engine == TtsEngine::VoxCpm) && stage().get() == Stage::Speak
}

/// Says the text as the live stream, whatever the toggle says: ⌘+Enter on
/// the `VoxCPM` text and its Speak Now, as the web Studio's do.
#[must_use]
pub fn generate_live() -> bool {
    generate_with(Some(true))
}

/// Says the text and keeps it as a WAV, not streamed: `VoxCPM`'s Generate &
/// Save WAV, whatever the toggle says.
#[must_use]
pub fn generate_saved() -> bool {
    generate_with(Some(false))
}

/// Says the text; `stream` forces the live stream or the saved WAV over the
/// toggle.
fn generate_with(stream: Option<bool>) -> bool {
    if index_tts_without_a_voice() {
        return false;
    }
    let prepared = speech().with(request_of);
    let Some((mut request, meta)) = prepared else {
        return false;
    };
    let live = stream.unwrap_or_else(|| speech().with(|state| state.stream));
    // `VoxCPM` says whether it streams in its body; `IndexTTS` by its endpoint.
    if meta.engine == TtsEngine::VoxCpm {
        request.stream = Some(live);
    }
    speech().update(|state| {
        state.busy = true;
        state.error = None;
        state.status = None;
        state.summary = None;
        state.note = None;
        state.telemetry = None;
    });
    if live {
        stream_generate(&request, &meta);
        return true;
    }
    let index_tts = meta.engine == TtsEngine::IndexTts;
    STOPPED.store(false, Ordering::Relaxed);
    speech().update(move |state| {
        if index_tts {
            state.status = Some("Synthesizing WAV…".to_owned());
        } else {
            state.note = Some("Synthesizing WAV…".to_owned());
        }
    });
    let title = meta.title.clone();
    runner::root_spawn(async move {
        let outcome = api::speech::synthesize(&request).await;
        if take_stopped() {
            return;
        }
        speech().update(|state| state.busy = false);
        match outcome {
            Ok(synthesized) => {
                // The server has just run a model: its state is read again,
                // as the web Studio does after any model's activity.
                crate::store::refresh_runtime();
                let clip = clip_of(&title, &synthesized, &meta.model).await;
                let vox_telemetry = synthesized.vox_telemetry;
                let summary = index_tts.then(|| {
                    summary_line(
                        &meta.voice,
                        meta.language.as_deref(),
                        meta.speed,
                        synthesized.sample_rate,
                        synthesized.duration_ms,
                        synthesized.elapsed_ms,
                        None,
                    )
                });
                let listed = clip.clone();
                speech().update(move |state| {
                    state.clips.insert(0, listed.clone());
                    state.latest = Some(listed);
                    state.peaks.clear();
                    if index_tts {
                        state.status = Some("Completed".to_owned());
                        state.summary = summary;
                    } else {
                        state.note = Some("WAV ready".to_owned());
                        state.telemetry = Some(vox_telemetry)
                            .filter(|telemetry| *telemetry != api::speech::VoxTelemetry::default());
                    }
                });
                load_peaks(&clip).await;
                load_clips().await;
            }
            Err(error) => speech().update(move |state| {
                state.error = Some(error.to_string());
                set_failed(state, index_tts);
            }),
        }
    });
    true
}

/// Says `request` with `stream: true`: the PCM plays on the speaker as it
/// arrives, and what arrived becomes the latest clip, a WAV this device keeps.
fn stream_generate(request: &SpeechRequest, meta: &StreamMeta) {
    let index_tts = meta.engine == TtsEngine::IndexTts;
    STOPPED.store(false, Ordering::Relaxed);
    MUTED.store(false, Ordering::Relaxed);
    speech().update(|state| {
        state.busy = true;
        state.streaming = true;
        state.auditioning = false;
        state.sentence = None;
        state.error = None;
        if index_tts {
            state.status = Some("Connecting to IndexTTS stream…".to_owned());
        } else {
            state.note = Some("Streaming 48 kHz PCM…".to_owned());
            state.telemetry = None;
        }
    });
    // The stream is opened from a task, not from the press that asked for it:
    // the request goes out through `tokio::spawn`, which only a task (polled
    // in the runtime's context) may call — from a handler it panics with
    // "there is no reactor running".
    let request = request.clone();
    let meta = meta.clone();
    runner::root_spawn(async move {
        let (reader, items) = if index_tts {
            api::speech::stream_indextts(&request)
        } else {
            api::speech::stream_speech(&request)
        };
        // The reader runs as the audition's sibling: dropping the receiver
        // (on Stop) ends the request with it.
        runner::root_spawn(reader);
        audition(items, &meta);
    });
}

/// What an `IndexTTS` stream's `done` said, once it came.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Done {
    /// The rate the audio was made at.
    pub sample_rate: Option<u32>,
    /// How long the audio is.
    pub duration_ms: Option<u64>,
    /// How long the synthesis took, all told.
    pub elapsed_ms: Option<u64>,
    /// How long the first segment took to arrive.
    pub first_segment_ms: Option<u64>,
}

impl From<StreamItem> for Done {
    fn from(item: StreamItem) -> Self {
        let StreamItem::Done {
            sample_rate,
            duration_ms,
            elapsed_ms,
            first_segment_ms,
            ..
        } = item
        else {
            return Self::default();
        };
        Self {
            sample_rate,
            duration_ms,
            elapsed_ms,
            first_segment_ms,
        }
    }
}

/// Plays a synthesis's stream as the live audition: each piece of PCM sounds
/// as it arrives (unless muted), the status follows it, and what arrived
/// becomes the latest clip, a WAV this device keeps. The `done` of an
/// `IndexTTS` stream writes the summary line.
#[allow(
    clippy::needless_pass_by_value,
    reason = "the receiver is owned by the task that reads it to its end"
)]
pub fn audition(mut items: tokio::sync::mpsc::Receiver<StreamItem>, meta: &StreamMeta) {
    let index_tts = meta.engine == TtsEngine::IndexTts;
    let meta = meta.clone();
    runner::root_spawn(async move {
        let started = Instant::now();
        let mut first_chunk_ms: Option<u64> = None;
        let mut bytes: Vec<u8> = Vec::new();
        let mut sample_rate = 48_000_u32;
        let mut failure: Option<String> = None;
        let mut done: Option<Done> = None;
        while let Some(item) = items.recv().await {
            if STOPPED.load(Ordering::Relaxed) {
                // Stopped: drop what was queued and end the stream.
                drop(items);
                if let Some(player) = live_player() {
                    player.clear();
                }
                break;
            }
            match item {
                StreamItem::Started {
                    sample_rate: rate, ..
                } => {
                    // The answer's head came: the server is running a model,
                    // and its state is read again, as the web Studio does.
                    crate::store::refresh_runtime();
                    sample_rate = rate;
                    let (player, failure) = match PcmPlayer::start(rate) {
                        Ok(player) => (Some(Arc::new(player)), None),
                        Err(error) => (None, Some(error)),
                    };
                    let sounding = player.is_some();
                    set_live_player(player);
                    speech().update(move |state| {
                        state.auditioning = sounding;
                        // A speaker that could not be opened is said, not
                        // suffered in silence under "auditioning live…".
                        if let Some(error) = failure {
                            state.error =
                                Some(format!("The clip could not be played live: {error}"));
                        }
                    });
                }
                StreamItem::Chunk(chunk) => {
                    bytes.extend_from_slice(&chunk);
                    if !index_tts && first_chunk_ms.is_none() {
                        first_chunk_ms = Some(note_first_piece(started));
                    }
                    if !MUTED.load(Ordering::Relaxed)
                        && let Some(player) = live_player()
                    {
                        player.push(&chunk);
                    }
                }
                StreamItem::Utterance { index, total, .. } => {
                    speech().update(move |state| {
                        state.status = Some(format!(
                            "Synthesizing segment {index} / {total} · auditioning live…"
                        ));
                    });
                }
                item @ StreamItem::Done { .. } => done = Some(Done::from(item)),
                StreamItem::Failed(message) => failure = Some(message),
            }
        }
        // Letting go of the speaker ends the stream once what was queued
        // played out.
        set_live_player(None);
        let stopped = take_stopped();
        speech().update(|state| {
            state.busy = false;
            state.streaming = false;
            state.auditioning = false;
            state.sentence = None;
        });
        if stopped {
            return;
        }
        if let Some(message) = failure {
            speech().update(move |state| {
                state.error = Some(message);
                set_failed(state, index_tts);
            });
            return;
        }
        crate::store::refresh_runtime();
        if !index_tts {
            note_stream_end(started, first_chunk_ms, &bytes, sample_rate);
        }
        let clip = keep_streamed_clip(&bytes, sample_rate, &meta).await;
        if let Some(clip) = clip.as_ref() {
            load_peaks(clip).await;
        }
        if index_tts {
            write_summary(&meta, done, clip.as_ref());
        }
        load_clips().await;
    });
}

/// How long the first piece of a stream took to arrive, in milliseconds, as
/// the web Studio notes it while the stream plays.
fn note_first_piece(started: Instant) -> u64 {
    let ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    speech().update(move |state| {
        state.note = Some(format!("Playing live · TTFA {ms}ms"));
    });
    ms
}

/// The web Studio's measures of a stream once it ended: how long its first
/// piece took, how long the audio is, and the realtime factor (0 when nothing
/// arrived, as the web's); its note says how long the audio is.
#[allow(
    clippy::cast_precision_loss,
    reason = "a stream's byte count fits a double exactly"
)]
fn note_stream_end(started: Instant, first_chunk_ms: Option<u64>, bytes: &[u8], sample_rate: u32) {
    let secs = bytes.len() as f64 / (2.0 * f64::from(sample_rate));
    let rtf = if secs > 0.0 {
        millis_as_secs_of(started) / secs
    } else {
        0.0
    };
    let telemetry = api::speech::VoxTelemetry {
        ttfa_ms: first_chunk_ms,
        rtf: Some(format!("{rtf:.2}×")),
        duration_secs: Some(format!("{secs:.2}s")),
        peak: None,
    };
    speech().update(move |state| {
        state.telemetry = Some(telemetry);
        state.note = Some(format!("Stream complete · {secs:.2}s"));
    });
}

/// The summary line of an `IndexTTS` stream, written by its `done` as the
/// web Studio's is; a clip without a `done` is summarised by what was kept.
fn write_summary(meta: &StreamMeta, done: Option<Done>, clip: Option<&Clip>) {
    let summary = done.map(|done| {
        summary_line(
            &meta.voice,
            meta.language.as_deref(),
            meta.speed,
            done.sample_rate,
            done.duration_ms
                .or_else(|| clip.and_then(|clip| clip.duration_ms)),
            done.elapsed_ms,
            done.first_segment_ms,
        )
    });
    speech().update(move |state| {
        state.status = Some("Completed".to_owned());
        state.summary = summary;
    });
}

/// Marks a synthesis failed: the `IndexTTS` status says so, the `VoxCPM`
/// note does.
fn set_failed(state: &mut SpeechState, index_tts: bool) {
    if index_tts {
        state.status = Some("Failed".to_owned());
    } else {
        state.note = Some("Failed".to_owned());
    }
}

/// Keeps what a stream played as a WAV this device holds, and makes it the
/// latest clip; `None` when nothing arrived or the file could not be written
/// (which is then the page's error).
async fn keep_streamed_clip(bytes: &[u8], sample_rate: u32, meta: &StreamMeta) -> Option<Clip> {
    let clip = keep_stream(&meta.title, &meta.model, bytes, sample_rate).await;
    match clip {
        Ok(clip) => {
            let listed = clip.clone();
            speech().update(move |state| {
                state.clips.insert(0, listed.clone());
                state.latest = Some(listed);
                state.peaks.clear();
            });
            Some(clip)
        }
        Err(error) => {
            speech().update(move |state| state.error = Some(error));
            None
        }
    }
}

/// What a stream played, written as a WAV this device holds: the clip, with
/// how long it is; `Err` when nothing arrived or the file could not be
/// written (a clip whose file is missing would fail when pressed).
pub(crate) async fn keep_stream(
    title: &str,
    model: &str,
    bytes: &[u8],
    sample_rate: u32,
) -> Result<Clip, String> {
    if bytes.is_empty() {
        return Err("nothing arrived".to_owned());
    }
    let samples: Vec<f32> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| f32::from(i16::from_le_bytes(*pair)) / 32_768.0)
        .collect();
    let recording = crate::audio::recorder::Recording {
        samples,
        sample_rate,
        channels: 1,
    };
    let duration_ms = recording.duration().as_millis().try_into().ok();
    let path = std::env::temp_dir().join(format!("tensa-studio-{}.wav", api::dto::make_id("clip")));
    write_bytes(path.clone(), recording.wav()).await?;
    Ok(Clip::local(title.to_owned(), duration_ms, model, path))
}

/// Saves the reference clip as a voice under the name typed, slugified as the
/// web Studio does, with the name as its description; `false` when there is
/// no clip or no name. Once saved, the voice is chosen and the page returns
/// to Text to Speech.
#[must_use]
pub fn save_voice() -> bool {
    if speech().with(|state| state.saving_voice) {
        return false;
    }
    let prepared = speech().with(|state| {
        let display = state.save_name.trim();
        if display.is_empty() {
            return None;
        }
        let audio = state.ref_audio.as_ref()?;
        Some((
            display.to_owned(),
            audio.base64.clone(),
            state.clone_mode,
            (!state.prompt_text.trim().is_empty()).then(|| state.prompt_text.trim().to_owned()),
        ))
    });
    let Some((display, base64, mode, transcript)) = prepared else {
        speech().update(|state| {
            state.error =
                Some("Pick a reference clip and type a name to save the voice.".to_owned());
        });
        return false;
    };
    // The transcript is what makes a high-fidelity clone one.
    let prompt_text = match (mode, transcript) {
        (CloneMode::HighFidelity, None) => {
            speech().update(|state| {
                state.error = Some(
                    "High-fidelity transcript cloning requires the verbatim transcript.".to_owned(),
                );
            });
            return false;
        }
        (CloneMode::HighFidelity, transcript) => transcript,
        (CloneMode::Fast, _) => None,
    };
    let slug = slugify_voice_name(&display);
    // The error of an attempt before, if any, goes with this one.
    update(|state| {
        state.error = None;
        state.saving_voice = true;
    });
    runner::root_spawn(async move {
        match api::speech::save_voice(&slug, Some(&display), None, &base64, prompt_text.as_deref())
            .await
        {
            Ok(()) => {
                speech().update(move |state| {
                    state.saving_voice = false;
                    state.save_name.clear();
                    // The clip and what it says stay, as the web's do, for
                    // the next voice off them.
                    state.voice = VoiceChoice::Saved(slug.clone());
                });
                stage().set(Stage::Speak);
                load_voices().await;
            }
            Err(error) => speech().update(move |state| {
                state.saving_voice = false;
                state.error = Some(error.to_string());
            }),
        }
    });
    true
}

/// Picks how the reference clip is cloned.
pub fn pick_clone_mode(mode: CloneMode) {
    update(move |state| state.clone_mode = mode);
}

/// Starts recording the reference clip from the microphone; the meter follows
/// it.
pub fn start_clone_recording() {
    if speech().with(|state| state.clone_meter.recording) {
        return;
    }
    runner::root_spawn(async move {
        match Microphone::open().await {
            Ok(recorder) => {
                Microphone::hold(recorder);
                speech().update(|state| {
                    state.clone_meter = MicMeter::started();
                    state.error = None;
                });
                super::mic::follow(|noted| {
                    speech().update(move |state| state.clone_meter = noted);
                })
                .await;
                speech().update(|state| state.clone_meter.recording = false);
            }
            Err(error) => speech().update(move |state| state.error = Some(error)),
        }
    });
}

/// Stops recording and takes what was said as the reference clip.
pub fn stop_clone_recording() {
    let Some(recorder) = Microphone::take() else {
        speech().update(|state| state.clone_meter.recording = false);
        return;
    };
    runner::root_spawn(async move {
        match super::off_thread(move || recorder.stop()).await {
            Ok(recording) if recording.duration().is_zero() => speech().update(|state| {
                state.error = Some("No audio captured from microphone.".to_owned());
            }),
            Ok(recording) => {
                stop_reference_preview();
                let name = format!("tensa-studio-recording-{}.wav", api::dto::make_id(""));
                let clip = ReferenceAudio::kept(
                    name,
                    &recording.wav(),
                    Some(recording.duration().as_secs_f64()),
                )
                .await;
                speech().update(move |state| state.ref_audio = Some(clip));
            }
            Err(error) => speech().update(move |state| state.error = Some(error)),
        }
    });
}

/// Whether the clip made last can be cloned from: under `VoxCPM`, whose
/// workbench offers it, and a clip `VoxCPM` made (the web's Clone This Voice).
#[must_use]
pub fn can_clone_latest() -> bool {
    speech().with(|state| {
        state.engine == TtsEngine::VoxCpm
            && state
                .latest
                .as_ref()
                .is_some_and(|clip| clip_belongs(clip, TtsEngine::VoxCpm))
    })
}

/// Puts the clip made last forward as the reference clip and opens the
/// cloning wizard on it (the web's Clone This Voice).
pub fn clone_latest() {
    if !can_clone_latest() {
        return;
    }
    let Some(clip) = speech().with(|state| state.latest.clone()) else {
        return;
    };
    runner::root_spawn(async move {
        let bytes = match &clip.source {
            ClipSource::Artifact(id) => api::speech::artifact(id).await.ok(),
            ClipSource::File(path) => tokio::fs::read(path).await.ok(),
        };
        let Some(bytes) = bytes else {
            speech().update(|state| {
                state.error = Some("The clip made last could not be read.".to_owned());
            });
            return;
        };
        let decoded = super::off_thread(move || {
            to_wav(&bytes, Some("wav")).map_err(|error| error.to_string())
        })
        .await;
        match decoded {
            Ok(decoded) => {
                stop_reference_preview();
                let clip =
                    ReferenceAudio::kept("voxcpm2-speech.wav".to_owned(), &decoded.wav, None).await;
                speech().update(move |state| state.ref_audio = Some(clip));
                stage().set(Stage::Clone);
            }
            Err(error) => speech().update(move |state| {
                state.error = Some(format!("The clip made last could not be used: {error}"));
            }),
        }
    });
}

/// The reference clip at hand, as the player knows it while it plays.
pub const REFERENCE_ID: &str = "clone-reference";

/// Ends the reference clip's preview, when it plays: the clip at hand is
/// going, or another takes its place.
fn stop_reference_preview() {
    if crate::audio::playback::is_current(REFERENCE_ID) {
        crate::audio::playback::stop();
    }
}

/// Plays the reference clip at hand, or pauses it while it plays: the web's
/// player under the ready note. Nothing while the clip has no file to play.
pub fn toggle_reference_preview() {
    let Some(url) = reference_url() else {
        return;
    };
    crate::audio::playback::toggle(&playback::Clip::new(REFERENCE_ID, &url, "Reference clip"));
}

/// Where the reference clip at hand is written for the player, when it is.
#[must_use]
pub fn reference_url() -> Option<String> {
    speech().with(|state| state.ref_audio.as_ref().and_then(|clip| clip.url.clone()))
}

/// Chooses a saved voice to speak in and returns to Text to Speech (the
/// web's Use).
pub fn use_saved_voice(name: &str) {
    let name = name.to_owned();
    update(move |state| state.voice = VoiceChoice::Saved(name));
    stage().set(Stage::Speak);
}

/// `display` as a voice's slug name, as the web Studio makes it: lower-case,
/// runs of other characters as `-`, trimmed and cut to 32; a name too short
/// to say anything (`voice-xxxxx` of the clock) when nothing is left.
#[must_use]
pub fn slugify_voice_name(display: &str) -> String {
    let mut slug = String::with_capacity(32);
    let mut dash = false;
    for character in display.to_lowercase().chars() {
        if character.is_ascii_lowercase() || character.is_ascii_digit() {
            if dash {
                if !slug.is_empty() {
                    slug.push('-');
                }
                dash = false;
            }
            if slug.chars().count() < 32 {
                slug.push(character);
            }
        } else {
            dash = true;
        }
    }
    if slug.chars().count() >= 2 {
        return slug;
    }
    format!("voice-{}", base36(api::dto::unix_millis()))
}

/// `n` in base 36, its last five digits.
fn base36(mut n: u64) -> String {
    const DIGITS: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut out = [b'0'; 5];
    for slot in out.iter_mut().rev() {
        *slot = DIGITS[usize::try_from(n % 36).unwrap_or(0)];
        n /= 36;
    }
    String::from_utf8(out.to_vec()).unwrap_or_default()
}

/// A seed for the dice: a number under a million, from the clock and a
/// counter (nothing security-sensitive rides on it).
#[must_use]
pub fn roll_seed() -> String {
    crate::store::chance::below(1_000_000).to_string()
}

/// Deletes a saved cloned voice; the default voice is chosen again if it was
/// the one chosen.
pub fn delete_voice(name: &str) {
    let name = name.to_owned();
    runner::root_spawn(async move {
        match api::speech::delete_voice(&name).await {
            Ok(()) => {
                speech().update(move |state| {
                    if state.voice == VoiceChoice::Saved(name.clone()) {
                        state.voice = VoiceChoice::Default;
                    }
                });
                load_voices().await;
            }
            Err(error) => speech().update(move |state| state.error = Some(error.to_string())),
        }
    });
}

/// Previews how the text at hand splits into chunks.
pub fn preview_chunks() {
    // Whatever the text is, as the web's button posts it.
    let (text, units) = speech().with(|state| {
        (
            state.draft().text.trim().to_owned(),
            state.chunk_units.trim().parse::<usize>().ok(),
        )
    });
    runner::root_spawn(async move {
        match api::speech::chunk_preview(&text, units).await {
            Ok(chunks) => speech().update(|state| state.chunks = chunks),
            Err(error) => speech().update(|state| state.error = Some(error.to_string())),
        }
    });
}

/// The clip a synthesis made: the server's artifact when it kept one, else a
/// file this device wrote.
pub(crate) async fn clip_of(
    title: &str,
    synthesized: &api::speech::Synthesized,
    model: &str,
) -> Clip {
    if let Some(artifact_id) = synthesized.artifact_id.as_deref() {
        return Clip {
            id: artifact_id.to_owned(),
            title: title.to_owned(),
            duration_ms: synthesized.duration_ms,
            created_at: api::dto::unix_millis() / 1000,
            size_bytes: u64::try_from(synthesized.bytes.len()).unwrap_or(0),
            engine: Some(engine_of(model)),
            model_id: model.to_owned(),
            source: ClipSource::Artifact(artifact_id.to_owned()),
        };
    }
    let name = format!("tensa-studio-{}.wav", api::dto::make_id("clip"));
    let path = std::env::temp_dir().join(&name);
    let written = write_bytes(path.clone(), synthesized.bytes.clone()).await;
    if let Err(error) = written {
        log::warn!("could not keep the clip: {error}");
    }
    Clip::local(title.to_owned(), synthesized.duration_ms, model, path)
}

/// Plays or stops a clip.
pub fn toggle(clip: &Clip) {
    playback::toggle(&playback::Clip::new(&clip.id, clip.url(), &clip.title));
}

/// Saves the latest clip where the user chooses.
pub fn save_latest() {
    let Some(clip) = speech().with(|state| state.latest.clone()) else {
        return;
    };
    save_clip(&clip);
}

/// Saves a clip where the user chooses.
pub fn save_clip(clip: &Clip) {
    let clip = clip.clone();
    let file_name = download_name(&clip);
    runner::root_spawn(async move {
        if let Err(error) = save_clip_as(&clip, file_name).await {
            speech().update(move |state| state.error = Some(error));
        }
    });
}

/// Asks where to save `clip` as `file_name` and writes it there; `Err` says
/// why it could not be read or written, and `Ok` is also nothing saved (the
/// dialog was left).
pub(crate) async fn save_clip_as(clip: &Clip, file_name: String) -> Result<(), String> {
    let Some(path) = ask_where_to_save(
        "save clip",
        file_dialog()
            .file_name(file_name)
            .filter(FileFilter::new("WAV", ["wav"]))
            .title("Save the clip"),
    )
    .await
    else {
        return Ok(());
    };
    let bytes = if let Some(artifact_id) = clip.artifact_id() {
        api::speech::artifact(artifact_id)
            .await
            .map_err(|error| error.to_string())?
    } else {
        let ClipSource::File(path) = &clip.source else {
            return Ok(());
        };
        read_bytes(path.clone()).await
    };
    write_bytes(path, bytes).await
}

/// The file name a clip saves under, as the web Studio's downloads are
/// named: the clip made last by its engine (`voxcpm2-speech.wav`,
/// `indextts-speech.wav`), a kept one by its id's start (`voxcpm-1a2b3c4d.wav`).
#[must_use]
pub fn download_name(clip: &Clip) -> String {
    let index = clip_belongs(clip, TtsEngine::IndexTts);
    let latest = speech().with(|state| {
        state
            .latest
            .as_ref()
            .is_some_and(|latest| latest.id == clip.id)
    });
    if latest {
        return if index {
            "indextts-speech.wav"
        } else {
            "voxcpm2-speech.wav"
        }
        .to_owned();
    }
    let id: String = clip.id.chars().take(8).collect();
    format!("{}-{id}.wav", if index { "indextts" } else { "voxcpm" })
}

/// A file's bytes, empty when it could not be read.
pub(crate) async fn read_bytes(path: std::path::PathBuf) -> Vec<u8> {
    tokio::fs::read(path).await.unwrap_or_default()
}

async fn write_bytes(path: std::path::PathBuf, bytes: Vec<u8>) -> Result<(), String> {
    tokio::fs::write(path, bytes)
        .await
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn entry(id: &str, model: &str, engine: Option<&str>, size: u64) -> HistoryEntry {
        HistoryEntry {
            id: id.to_owned(),
            capability: "tts".to_owned(),
            model_id: model.to_owned(),
            mime_type: "audio/wav".to_owned(),
            extension: "wav".to_owned(),
            size_bytes: size,
            title: "Hello".to_owned(),
            created_at_unix_s: 5,
            metadata: serde_json::json!({ "engine": engine }),
        }
    }

    #[test]
    fn test_should_take_the_stop_once_and_then_let_the_next_run() {
        assert!(!take_stopped());
        STOPPED.store(true, Ordering::Relaxed);
        // The run in flight takes the flag; the next one starts clean.
        assert!(take_stopped());
        assert!(!take_stopped());
    }

    #[test]
    fn test_should_make_a_clip_of_a_history_entry() {
        let clip: Clip = entry("art-1", "voxcpm2-8bit", Some("voxcpm2"), 10).into();
        assert_eq!(clip.artifact_id(), Some("art-1"));
        assert_eq!(clip.source, ClipSource::Artifact("art-1".to_owned()));
        assert_eq!(clip.size_bytes, 10);
        assert_eq!(clip.engine.as_deref(), Some("voxcpm2"));
    }

    #[test]
    fn test_should_list_each_engines_clips_as_the_web_studio_filters_them() {
        let index = Clip::from(entry("a", "indextts-2.5", Some("indextts"), 1));
        let index_untagged = Clip::from(entry("b", "IndexTTS-2.5", None, 1));
        let vox = Clip::from(entry("c", "voxcpm2-8bit", Some("voxcpm2"), 1));
        let untagged = Clip::from(entry("d", "voxcpm2-8bit", None, 1));
        assert!(clip_belongs(&index, TtsEngine::IndexTts));
        assert!(clip_belongs(&index_untagged, TtsEngine::IndexTts));
        assert!(!clip_belongs(&vox, TtsEngine::IndexTts));
        assert!(clip_belongs(&vox, TtsEngine::VoxCpm));
        assert!(clip_belongs(&untagged, TtsEngine::VoxCpm));
        assert!(!clip_belongs(&index, TtsEngine::VoxCpm));
        assert_eq!(history_shown(TtsEngine::IndexTts), 12);
        assert_eq!(history_shown(TtsEngine::VoxCpm), 15);
        // `F5-TTS`: what its engine made, or a model with `f5` in its id;
        // the other engines' clips are not its, and its are not theirs.
        let f5 = Clip::from(entry("e", "f5-tts", Some("f5tts"), 1));
        let f5_untagged = Clip::from(entry("f", "my-f5tts", None, 1));
        assert!(clip_belongs(&f5, TtsEngine::F5Tts));
        assert!(clip_belongs(&f5_untagged, TtsEngine::F5Tts));
        assert!(!clip_belongs(&f5, TtsEngine::VoxCpm));
        assert!(!clip_belongs(&f5, TtsEngine::IndexTts));
        assert!(!clip_belongs(&vox, TtsEngine::F5Tts));
        assert_eq!(history_shown(TtsEngine::F5Tts), HISTORY_FETCHED);
        assert_eq!(engine_of("f5-tts"), "f5tts");
    }

    #[test]
    fn test_should_write_and_read_a_voice_choice_back() {
        assert_eq!(VoiceChoice::Default.value(), "default");
        assert_eq!(VoiceChoice::Preset("p1".to_owned()).value(), "preset:p1");
        assert_eq!(VoiceChoice::Saved("mine".to_owned()).value(), "voice:mine");
        assert_eq!(
            VoiceChoice::of("preset:p1"),
            VoiceChoice::Preset("p1".to_owned())
        );
        assert_eq!(
            VoiceChoice::of("voice:mine"),
            VoiceChoice::Saved("mine".to_owned())
        );
        assert_eq!(VoiceChoice::of("default"), VoiceChoice::Default);
        assert_eq!(VoiceChoice::of("anything else"), VoiceChoice::Default);
    }

    #[test]
    fn test_should_name_the_tone_presets() {
        assert_eq!(tone_label(""), "Natural Default");
        assert_eq!(tone_label("news"), "News Anchor");
        assert_eq!(tone_label("missing"), "Custom…");
    }

    #[test]
    fn test_should_merge_the_tone_with_the_preset_voice_as_the_web_does() {
        assert_eq!(merged_instruct(None, "warm"), "warm");
        assert_eq!(merged_instruct(None, ""), "");
        assert_eq!(merged_instruct(Some("calm narrator"), ""), "calm narrator");
        assert_eq!(
            merged_instruct(Some("calm narrator"), "warm"),
            "calm narrator, warm"
        );
        assert_eq!(merged_instruct(Some(" warm "), "warm"), "warm");
    }

    #[test]
    fn test_should_open_as_the_web_studio_does() {
        let state = SpeechState::default();
        assert_eq!(state.language, "zh");
        assert!(state.stream, "Stream & Audition Live is on");
        assert_eq!(state.max_tokens, "2000");
        assert_eq!(state.chunk_units, "180");
        assert_eq!(state.stream_patches, "2");
        assert_eq!(state.active_tone_instruct(), "");
        let custom = SpeechState {
            tone: "__custom__".to_owned(),
            custom_instruct: "  warm radio host ".to_owned(),
            ..SpeechState::default()
        };
        assert_eq!(custom.active_tone_instruct(), "warm radio host");
    }

    /// The page's state saying `script` under `VoxCPM`.
    fn saying(script: &str) -> SpeechState {
        SpeechState {
            drafts: [
                EngineDraft {
                    text: script.to_owned(),
                    ..EngineDraft::default()
                },
                EngineDraft::indextts(),
                EngineDraft::f5tts(),
            ],
            ..SpeechState::default()
        }
    }

    #[test]
    fn test_should_guard_the_annotation_and_tell_verse() {
        let plain = SpeechState::default();
        assert!(plain.can_annotate());
        assert!(!plain.is_poetry());
        // `IndexTTS`'s own opening script holds controls: not annotated again.
        assert!(!saying(INDEX_SAMPLE).can_annotate());
        assert!(!saying("  ").can_annotate());
        assert!(
            !saying("Hi [[emo=高兴:0.6]]").can_annotate(),
            "a script with a control is not annotated again"
        );
        assert!(saying("a\n\nb").is_poetry());
    }

    #[test]
    fn test_should_slugify_a_voice_name_as_the_web_studio_does() {
        assert_eq!(slugify_voice_name("Tyr Podcast Voice"), "tyr-podcast-voice");
        assert_eq!(
            slugify_voice_name("  --My--Great__Voice!!  "),
            "my-great-voice"
        );
        assert_eq!(slugify_voice_name("a".repeat(40).as_str()), "a".repeat(32));
        let short = slugify_voice_name("中");
        assert!(short.starts_with("voice-") && short.len() == 11, "{short}");
    }

    #[test]
    fn test_should_word_the_summary_line_as_the_web_studio_does() {
        assert_eq!(
            summary_line(
                "warm",
                Some("zh"),
                1.0,
                Some(22_050),
                Some(1500),
                Some(2875),
                None
            ),
            "warm · zh · 1.0× · 22050 Hz · audio 1.50s · total 2.88s"
        );
        assert_eq!(
            summary_line(
                "ref-wav",
                Some("zh"),
                1.5,
                Some(48_000),
                Some(1234),
                Some(500),
                Some(457)
            ),
            "ref-wav · zh · 1.5× · 48000 Hz · audio 1.23s · total 0.50s · first segment 0.46s"
        );
        assert_eq!(
            summary_line("v", None, 1.0, None, None, None, None),
            "v ·  · 1.0× · 22050 Hz · audio 0.00s · total 0.00s"
        );
    }

    #[test]
    fn test_should_name_a_reference_clip_with_its_length() {
        let named = ReferenceAudio {
            name: "a.wav".to_owned(),
            base64: String::new(),
            duration_secs: Some(1.46),
            url: None,
        };
        assert_eq!(named.label(), "a.wav (1.5s)");
        let plain = ReferenceAudio {
            duration_secs: None,
            ..named
        };
        assert_eq!(plain.label(), "a.wav");
    }

    #[test]
    fn test_should_roll_a_seed_under_a_million() {
        let seed = roll_seed().parse::<u64>().unwrap();
        assert!(seed < 1_000_000);
    }

    #[test]
    fn test_should_send_the_max_patches_as_the_web_field_does() {
        // What was typed, else its own 2000, within its 10 to 8192.
        assert_eq!(max_patches("512"), 512);
        assert_eq!(max_patches(""), DEFAULT_MAX_PATCHES);
        assert_eq!(max_patches("abc"), DEFAULT_MAX_PATCHES);
        assert_eq!(max_patches("-4"), MIN_MAX_PATCHES);
        assert_eq!(max_patches("99999"), MAX_MAX_PATCHES);
        // Not a number to the web either (`Number("99_999")` is NaN).
        assert_eq!(max_patches("99_999"), DEFAULT_MAX_PATCHES);
    }

    #[test]
    fn test_should_speak_for_a_blank_or_whole_seed_and_not_for_anything_else() {
        let mut state = SpeechState::default();
        assert!(askable(&state));
        assert_eq!(typed_seed("").map(TypedSeed::value), Some(None));
        assert_eq!(typed_seed(" 42 ").map(TypedSeed::value), Some(Some(42)));
        state.draft_mut().seed = "42".to_owned();
        assert!(askable(&state));
        // Not whole numbers: no request, and the page's button is inert.
        for typed in ["1.5", "-1", "1e6", "twelve"] {
            state.draft_mut().seed = typed.to_owned();
            assert_eq!(typed_seed(typed), None, "{typed}");
            assert!(!askable(&state), "{typed}");
        }
        state.draft_mut().seed.clear();
        // Nothing to say, or a synthesis running: the same.
        state.draft_mut().text.clear();
        assert!(!askable(&state));
        state.draft_mut().text = "Hello".to_owned();
        state.busy = true;
        assert!(!askable(&state));
    }

    #[test]
    fn test_should_keep_each_engines_script_and_temperature_apart() {
        let mut state = SpeechState::default();
        assert_eq!(state.draft().text, SAMPLE_TEXTS[1].1);
        assert_eq!(state.draft().temperature, "1.0");
        // What is written under one engine stays there under the other.
        state.draft_mut().text = "Hello there".to_owned();
        state.engine = TtsEngine::IndexTts;
        assert_eq!(state.draft().text, INDEX_SAMPLE);
        assert_eq!(state.draft().temperature, "0.8");
        // Two paragraphs, a blank line between, as the web's sample.
        assert!(
            INDEX_SAMPLE.contains("。\n\n[[emo=高兴:0.55]]"),
            "{INDEX_SAMPLE}"
        );
        assert!(!INDEX_SAMPLE.contains('\\'), "{INDEX_SAMPLE}");
        state.engine = TtsEngine::VoxCpm;
        assert_eq!(state.draft().text, "Hello there");
        assert_eq!(
            history_words(TtsEngine::VoxCpm),
            ("Recent History", "No generated clips yet.")
        );
        assert_eq!(
            history_words(TtsEngine::IndexTts),
            ("Recent IndexTTS Clips", "No IndexTTS clips yet.")
        );
    }
}
