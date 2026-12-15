//! Speech synthesis: what to say and how, the voices the server has, the clips
//! made (the server's history of them, and the latest), and playing them.

use nsh_core::{
    file_dialog::{FileFilter, SaveDialog},
    prelude::*,
};

use crate::{
    api::{
        self,
        speech::{HistoryEntry, SpeechRequest, TtsEngine, Voices, artifact_url, base64},
    },
    audio::playback,
    store::media as runner,
};

/// Sets one of the 8 emotion sliders (`0..=1`).
pub fn set_emotion(index: usize, value: f32) {
    update(move |state| {
        if let Some(slot) = state.emo_vector.get_mut(index) {
            *slot = value.clamp(0.0, 1.0);
        }
    });
}

/// Puts every emotion slider back to zero.
pub fn reset_emotions() {
    update(|state| state.emo_vector = [0.0; 8]);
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

/// What the web Studio's clone wizard says to record, used when asked.
pub const CLONE_SAMPLE_PROMPT: &str =
    "Hello everyone, this is my natural voice recorded quietly for voice cloning. \
     大家好，这是我在安静环境下录制的一段自然人声，用于生成清晰稳定的克隆音色。";

/// Fills the text with one of [`SAMPLE_TEXTS`].
pub fn fill_text(sample: &'static str) {
    update(move |state| sample.clone_into(&mut state.text));
}

/// Fills the high-fidelity prompt with the web Studio's sample.
pub fn fill_sample_prompt() {
    update(|state| CLONE_SAMPLE_PROMPT.clone_into(&mut state.prompt_text));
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
}

impl From<HistoryEntry> for Clip {
    fn from(entry: HistoryEntry) -> Self {
        Self {
            id: entry.id.clone(),
            title: entry.title,
            duration_ms: None,
            created_at: entry.created_at_unix_s,
            source: ClipSource::Artifact(entry.id),
        }
    }
}

/// A reference clip to clone a voice from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenceAudio {
    /// The file's name.
    pub name: String,
    /// Its bytes, as base64 for the request.
    pub base64: String,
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

/// The Speech page.
#[allow(clippy::struct_excessive_bools)] // a form of switches: the switches themselves
#[derive(Debug, Clone, PartialEq)]
pub struct SpeechState {
    /// The engine.
    pub engine: TtsEngine,
    /// Which voice says it.
    pub voice: VoiceChoice,
    /// How to say it, in words.
    pub instruct: String,
    /// The speaking rate.
    pub speed: f32,
    /// The pitch shift, in semitones.
    pub pitch: f32,
    /// Whether the pitch is kept when the rate is not 1.
    pub preserve_pitch: bool,
    /// The language (`en`, `zh`), for `IndexTTS`.
    pub language: String,
    /// The `DeepSeek` API key for annotating a script, when the server has none.
    pub deepseek_key: String,
    /// What to say.
    pub text: String,
    /// A clip to clone the voice from.
    pub ref_audio: Option<ReferenceAudio>,
    /// A clip whose emotion the voice copies (`IndexTTS`).
    pub emo_audio: Option<ReferenceAudio>,
    /// The CFM guidance scale, as typed.
    pub cfg: String,
    /// The CFM ODE steps, as typed.
    pub steps: String,
    /// The sampling temperature, as typed.
    pub temperature: String,
    /// A seed for a reproducible clip, as typed.
    pub seed: String,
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
    /// The emotion vector, for `IndexTTS` (`happy:0.6,calm:0.2`).
    pub emo: String,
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
    /// Whether a stream is being played right now.
    pub streaming: bool,
    /// The sentence a streaming `IndexTTS` synthesis is on, while one runs.
    pub sentence: Option<String>,
    /// The name a cloned voice is saved under, as typed.
    pub save_name: String,
    /// What the reference clip says, for a high-fidelity voice (the clip is
    /// then also its prompt).
    pub prompt_text: String,
    /// Whether the chunks of the text were previewed, and how they split.
    pub chunks: Vec<String>,
    /// Whether a synthesis runs.
    pub busy: bool,
    /// Why the last one failed.
    pub error: Option<String>,
    /// The clips, newest first.
    pub clips: Vec<Clip>,
    /// The one made last.
    pub latest: Option<Clip>,
}

impl Default for SpeechState {
    fn default() -> Self {
        Self {
            engine: TtsEngine::default(),
            voice: VoiceChoice::Default,
            instruct: String::new(),
            speed: 1.0,
            pitch: 0.0,
            preserve_pitch: true,
            language: "en".to_owned(),
            deepseek_key: String::new(),
            text: String::new(),
            ref_audio: None,
            emo_audio: None,
            cfg: "2.0".to_owned(),
            steps: "15".to_owned(),
            temperature: "1.0".to_owned(),
            seed: String::new(),
            max_tokens: String::new(),
            chunk_units: String::new(),
            stream_patches: String::new(),
            auto_chunk: true,
            trim_vad: true,
            cfg_zero_star: true,
            emo: String::new(),
            emo_vector: [0.0; 8],
            emo_alpha: "1.0".to_owned(),
            top_k: "3".to_owned(),
            paragraph_pause_ms: "600".to_owned(),
            continuity: false,
            greedy: false,
            hifi: false,
            advanced: false,
            stream: false,
            streaming: false,
            sentence: None,
            save_name: String::new(),
            prompt_text: String::new(),
            chunks: Vec::new(),
            busy: false,
            error: None,
            clips: Vec::new(),
            latest: None,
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

/// The tone preset an instruction names, when it is one (`__custom__`
/// otherwise).
#[must_use]
pub fn tone_of(instruct: &str) -> &'static str {
    TONE_PRESETS
        .iter()
        .find(|(id, _, text)| *id != "__custom__" && *text == instruct)
        .map_or("__custom__", |(id, _, _)| *id)
}

/// A tone preset's label.
#[must_use]
pub fn tone_label(tone: &str) -> &'static str {
    TONE_PRESETS
        .iter()
        .find(|(id, _, _)| *id == tone)
        .map_or("Custom…", |(_, label, _)| *label)
}

/// Picks a tone preset: its instruction fills the field.
pub fn pick_tone(id: &str) {
    let id = id.to_owned();
    update(move |state| {
        if let Some((_, _, instruct)) = TONE_PRESETS.iter().find(|(tone, _, _)| *tone == id) {
            state.instruct.clear();
            state.instruct.push_str(instruct);
        }
    });
}

/// Picks a voice: a preset's id, a cloned voice's name, or the default.
pub fn pick_voice(value: &str) {
    let voice = VoiceChoice::of(value);
    update(move |state| state.voice = voice);
}

/// Reads the clips the server kept.
pub async fn load_clips() {
    match api::speech::history("tts", 50).await {
        Ok(entries) => {
            speech().update(|state| state.clips = entries.into_iter().map(Clip::from).collect());
        }
        Err(error) => log::debug!("speech history: {error}"),
    }
}

/// Asks the model to annotate the text as a director's script for `IndexTTS`
/// (emotions, pacing), and puts what it wrote in place of the text.
pub fn annotate() {
    let (text, key) = speech().with(|state| {
        (
            state.text.trim().to_owned(),
            (!state.deepseek_key.trim().is_empty()).then(|| state.deepseek_key.trim().to_owned()),
        )
    });
    if text.is_empty() {
        return;
    }
    runner::root_spawn(async move {
        match api::speech::annotate(&text, key.as_deref()).await {
            Ok(script) => update(move |state| state.text = script),
            Err(error) => update(move |state| state.error = Some(error.to_string())),
        }
    });
}

/// Which clip a pick fills.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipKind {
    /// The clip the voice is cloned from.
    Reference,
    /// The clip whose emotion the voice copies.
    Emotion,
}

/// Picks a reference clip for zero-shot cloning.
pub fn pick_reference_audio() {
    pick_audio(ClipKind::Reference);
}

/// Picks the clip whose emotion `IndexTTS` copies.
pub fn pick_emo_audio() {
    pick_audio(ClipKind::Emotion);
}

/// Picks an audio clip for `kind`.
pub fn pick_audio(kind: ClipKind) {
    runner::root_spawn(async move {
        let filter = FileFilter::new("Audio", ["wav", "mp3", "m4a", "flac", "ogg"]);
        let picked = pick_paths(nsh_core::file_dialog::OpenDialog::files().filter(filter)).await;
        let Some(path) = picked
            .unwrap_or_else(|error| {
                log::warn!("audio clip: {error}");
                None
            })
            .and_then(|paths| paths.into_iter().next())
        else {
            return;
        };
        let bytes = read_bytes(path.clone()).await;
        let clip = ReferenceAudio {
            name: path.file_name().map_or_else(
                || "clip".to_owned(),
                |name| name.to_string_lossy().into_owned(),
            ),
            base64: base64(&bytes),
        };
        speech().update(move |state| match kind {
            ClipKind::Reference => state.ref_audio = Some(clip),
            ClipKind::Emotion => state.emo_audio = Some(clip),
        });
    });
}

/// Drops the reference clip.
pub fn drop_reference_audio() {
    update(|state| state.ref_audio = None);
}

/// Drops the emotion clip.
pub fn drop_emo_audio() {
    update(|state| state.emo_audio = None);
}

fn number<T: std::str::FromStr>(value: &str) -> Option<T> {
    value.trim().parse::<T>().ok()
}

/// Says the text with the engine and the voice chosen, plays the clip, and
/// adds it to the list. `false` when there is nothing to say or a synthesis
/// runs already.
#[must_use]
pub fn generate() -> bool {
    let request = speech().with(|state| {
        if state.busy || state.text.trim().is_empty() {
            return None;
        }
        Some(SpeechRequest {
            model: state.engine.id().to_owned(),
            input: state.text.trim().to_owned(),
            voice: match &state.voice {
                VoiceChoice::Saved(name) => Some(name.clone()),
                VoiceChoice::Default | VoiceChoice::Preset(_) => None,
            },
            preset: match &state.voice {
                VoiceChoice::Preset(id) => Some(id.clone()),
                VoiceChoice::Default | VoiceChoice::Saved(_) => None,
            },
            instruct: (!state.instruct.trim().is_empty()).then(|| state.instruct.trim().to_owned()),
            speed: state.speed,
            pitch_semitones: (state.pitch.abs() > f32::EPSILON).then_some(state.pitch),
            preserve_pitch: Some(state.preserve_pitch),
            cfg_value: number::<f32>(&state.cfg),
            inference_timesteps: number::<usize>(&state.steps),
            temperature: number::<f32>(&state.temperature),
            stream_chunk_patches: number::<usize>(&state.stream_patches),
            max_tokens: number::<usize>(&state.max_tokens),
            chunk_max_units: number::<usize>(&state.chunk_units),
            auto_chunk: Some(state.auto_chunk),
            use_cfg_zero_star: Some(state.cfg_zero_star),
            trim_silence_vad: Some(state.trim_vad),
            ref_audio_base64: state.ref_audio.as_ref().map(|audio| audio.base64.clone()),
            emo_audio_base64: state.emo_audio.as_ref().map(|audio| audio.base64.clone()),
            language: (state.engine == TtsEngine::IndexTts).then(|| state.language.clone()),
            emo: (!state.emo.trim().is_empty()).then(|| state.emo.trim().to_owned()),
            emo_vector: state
                .emo_vector
                .iter()
                .any(|value| *value > 0.001)
                .then_some(state.emo_vector),
            emo_alpha: number::<f32>(&state.emo_alpha),
            top_k: number::<u32>(&state.top_k),
            paragraph_pause_ms: number::<u32>(&state.paragraph_pause_ms),
            sample_rate: (state.engine == TtsEngine::IndexTts).then_some(if state.hifi {
                48_000
            } else {
                22_050
            }),
            continuity: Some(state.continuity),
            greedy: Some(state.greedy),
            seed: number::<u64>(&state.seed),
            save_artifact: true,
        })
    });
    let Some(request) = request else {
        return false;
    };
    speech().update(|state| {
        state.busy = true;
        state.error = None;
    });
    let title: String = request.input.chars().take(60).collect();
    if speech().with(|state| state.stream) {
        stream_generate(request, title);
        return true;
    }
    runner::root_spawn(async move {
        let outcome = api::speech::synthesize(&request).await;
        speech().update(|state| state.busy = false);
        match outcome {
            Ok(synthesized) => {
                let clip = clip_of(&title, &synthesized).await;
                playback::play(&clip.id, &clip.url(), None);
                speech().update(|state| {
                    state.clips.insert(0, clip.clone());
                    state.latest = Some(clip);
                });
                load_clips().await;
            }
            Err(error) => speech().update(|state| state.error = Some(error.to_string())),
        }
    });
    true
}

/// Says `request` with `stream: true`: the PCM plays on the speaker as it
/// arrives, and what arrived becomes the latest clip, a WAV this device keeps.
fn stream_generate(request: SpeechRequest, title: String) {
    speech().update(|state| {
        state.busy = true;
        state.streaming = true;
        state.sentence = None;
        state.error = None;
    });
    let index_tts = request.model.contains("indextts");
    runner::root_spawn(async move {
        let mut items = if index_tts {
            api::speech::stream_indextts(&request)
        } else {
            api::speech::stream_speech(&request)
        };
        let mut player: Option<crate::audio::output::PcmPlayer> = None;
        let mut bytes: Vec<u8> = Vec::new();
        let mut sample_rate = 48_000_u32;
        let mut failure: Option<String> = None;
        while let Some(item) = items.recv().await {
            match item {
                api::speech::StreamItem::Started {
                    sample_rate: rate, ..
                } => {
                    sample_rate = rate;
                    match crate::audio::output::PcmPlayer::start(rate) {
                        Ok(opened) => player = Some(opened),
                        Err(error) => log::warn!("stream speaker: {error}"),
                    }
                }
                api::speech::StreamItem::Chunk(chunk) => {
                    bytes.extend_from_slice(&chunk);
                    if let Some(player) = &player {
                        player.push(&chunk);
                    }
                }
                api::speech::StreamItem::Utterance { index, total, text } => {
                    let preview: String = text.chars().take(48).collect();
                    speech().update(move |state| {
                        state.sentence = Some(format!("{index}/{total}: {preview}"));
                    });
                }
                api::speech::StreamItem::Failed(message) => failure = Some(message),
            }
        }
        // Dropping the player ends the stream once what was queued played out.
        drop(player);
        speech().update(|state| {
            state.busy = false;
            state.streaming = false;
            state.sentence = None;
        });
        if let Some(message) = failure {
            speech().update(|state| state.error = Some(message));
            return;
        }
        if !bytes.is_empty() {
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
            let path = std::env::temp_dir()
                .join(format!("tensa-studio-{}.wav", api::dto::make_id("clip")));
            if let Err(error) = write_bytes(path.clone(), recording.wav()).await {
                speech().update(|state| state.error = Some(error));
            }
            let clip = Clip {
                id: api::dto::make_id("clip"),
                title,
                duration_ms,
                created_at: api::dto::unix_millis() / 1000,
                source: ClipSource::File(path),
            };
            speech().update(|state| {
                state.clips.insert(0, clip.clone());
                state.latest = Some(clip);
            });
        }
        load_clips().await;
    });
}

/// Saves the reference clip as a voice under the name typed; `false` when
/// there is no clip or no name.
#[must_use]
pub fn save_voice() -> bool {
    let prepared = speech().with(|state| {
        let name = state.save_name.trim();
        if name.is_empty() {
            return None;
        }
        let audio = state.ref_audio.as_ref()?;
        Some((
            name.to_owned(),
            audio.base64.clone(),
            (!state.instruct.trim().is_empty()).then(|| state.instruct.trim().to_owned()),
            (!state.prompt_text.trim().is_empty()).then(|| state.prompt_text.trim().to_owned()),
        ))
    });
    let Some((name, base64, instruct, prompt_text)) = prepared else {
        speech().update(|state| {
            state.error =
                Some("Pick a reference clip and type a name to save the voice.".to_owned());
        });
        return false;
    };
    runner::root_spawn(async move {
        match api::speech::save_voice(
            &name,
            None,
            instruct.as_deref(),
            &base64,
            prompt_text.as_deref(),
        )
        .await
        {
            Ok(()) => {
                speech().update(|state| {
                    state.save_name.clear();
                    state.prompt_text.clear();
                    state.voice = VoiceChoice::Saved(name.clone());
                });
                load_voices().await;
            }
            Err(error) => speech().update(|state| state.error = Some(error.to_string())),
        }
    });
    true
}

/// Deletes a saved cloned voice; the default voice is chosen again if it was
/// the one chosen.
pub fn delete_voice(name: &str) {
    let name = name.to_owned();
    runner::root_spawn(async move {
        match api::speech::delete_voice(&name).await {
            Ok(()) => {
                speech().update(|state| {
                    if state.voice == VoiceChoice::Saved(name.clone()) {
                        state.voice = VoiceChoice::Default;
                    }
                });
                load_voices().await;
            }
            Err(error) => speech().update(|state| state.error = Some(error.to_string())),
        }
    });
}

/// Previews how the text at hand splits into chunks.
pub fn preview_chunks() {
    let (text, units) = speech().with(|state| {
        (
            state.text.trim().to_owned(),
            state.chunk_units.trim().parse::<usize>().ok(),
        )
    });
    if text.is_empty() {
        return;
    }
    runner::root_spawn(async move {
        match api::speech::chunk_preview(&text, units).await {
            Ok(chunks) => speech().update(|state| state.chunks = chunks),
            Err(error) => speech().update(|state| state.error = Some(error.to_string())),
        }
    });
}

/// The clip a synthesis made: the server's artifact when it kept one, else a
/// file this device wrote.
async fn clip_of(title: &str, synthesized: &api::speech::Synthesized) -> Clip {
    let created_at = api::dto::unix_millis() / 1000;
    if let Some(artifact_id) = synthesized.artifact_id.as_deref() {
        return Clip {
            id: artifact_id.to_owned(),
            title: title.to_owned(),
            duration_ms: synthesized.duration_ms,
            created_at,
            source: ClipSource::Artifact(artifact_id.to_owned()),
        };
    }
    let name = format!("tensa-studio-{}.wav", api::dto::make_id("clip"));
    let path = std::env::temp_dir().join(&name);
    let written = write_bytes(path.clone(), synthesized.bytes.clone()).await;
    if let Err(error) = written {
        log::warn!("could not keep the clip: {error}");
    }
    Clip {
        id: api::dto::make_id("clip"),
        title: title.to_owned(),
        duration_ms: synthesized.duration_ms,
        created_at,
        source: ClipSource::File(path),
    }
}

/// Plays or stops a clip.
pub fn toggle(clip: &Clip) {
    playback::toggle(&clip.id, &clip.url());
}

/// Saves the latest clip where the user chooses.
pub fn save_latest() {
    let Some(clip) = speech().with(|state| state.latest.clone()) else {
        return;
    };
    let file_name = format!("{}.wav", runner::sanitize(&clip.title));
    runner::root_spawn(async move {
        let dialog = SaveDialog::new()
            .file_name(file_name)
            .filter(FileFilter::new("WAV", ["wav"]))
            .title("Save the clip");
        let Some(path) = pick_save_path(dialog).await.unwrap_or_else(|error| {
            log::warn!("save clip: {error}");
            None
        }) else {
            return;
        };
        let bytes = if let Some(artifact_id) = clip.artifact_id() {
            match api::speech::artifact(artifact_id).await {
                Ok(bytes) => bytes,
                Err(error) => {
                    speech().update(|state| state.error = Some(error.to_string()));
                    return;
                }
            }
        } else {
            let ClipSource::File(path) = &clip.source else {
                return;
            };
            read_bytes(path.clone()).await
        };
        if let Err(error) = write_bytes(path, bytes).await {
            speech().update(|state| state.error = Some(error));
        }
    });
}

async fn read_bytes(path: std::path::PathBuf) -> Vec<u8> {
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

    #[test]
    fn test_should_make_a_clip_of_a_history_entry() {
        let clip: Clip = HistoryEntry {
            id: "art-1".to_owned(),
            capability: "tts".to_owned(),
            model_id: "voxcpm2-8bit".to_owned(),
            mime_type: "audio/wav".to_owned(),
            extension: "wav".to_owned(),
            size_bytes: 10,
            title: "Hello".to_owned(),
            created_at_unix_s: 5,
            metadata: serde_json::Value::Null,
        }
        .into();
        // The URL is read off the engine (it names the server); the source is
        // what a test can see.
        assert_eq!(clip.artifact_id(), Some("art-1"));
        assert_eq!(clip.source, ClipSource::Artifact("art-1".to_owned()));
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
}
