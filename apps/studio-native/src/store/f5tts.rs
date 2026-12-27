//! The `F5-TTS` v1 workbench (the web Studio's `F5TtsWorkbench`): the voice
//! profiles the server keeps and the one-shot reference, the form that saves
//! a profile (its reference clip, the clip's transcript and an optional
//! `LoRA` adapter), the synthesis and its live stream, and the clips it made.
//! What to say, the rate and the seed are its draft in [`super::speech`], as
//! the other engines' are.

use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};

use nsh_core::prelude::*;

use crate::{
    api::{
        self,
        f5tts::{F5Voice, SaveF5Voice},
        speech::{HistoryEntry, SpeechRequest, StreamItem, TtsEngine, base64},
    },
    audio::{decode::to_wav, output::PcmPlayer, playback},
    store::{
        Microphone, ask_for_file, media as runner,
        mic::{self, MicMeter},
        speech::{self, Clip, EngineDraft},
    },
};

/// The sample prompts to start from, as the web Studio offers them.
pub const SAMPLE_PROMPTS: [(&str, &str); 3] = [
    (
        "中英混读",
        "今天我们在本地 GPU 上运行 F5-TTS，配合 BF16 NAX 算子融合和 16 步 EPSS \
         采样，实现快于实时的中英双语自然语音合成。",
    ),
    (
        "技术播客",
        "在 2026 年的端侧推理架构里，把权重压缩到 BF16 并配合零转置 RoPE，可以让延迟直接降低 85% \
         以上。",
    ),
    (
        "English Demo",
        "Running F5-TTS locally on Apple Silicon with fused BF16 tensor cores and LoRA voice \
         adapters delivers natural studio-grade speech faster than real time.",
    ),
];

/// What the web's summary line says while nothing was synthesized yet.
pub const IDLE_SUMMARY: &str =
    "BF16 NAX SDPA + GroupedConv1d (~680 MB VRAM) · Streaming Auto-Chunk";

/// The steps the synthesis opens on, and the tail that skips the guidance.
const DEFAULT_STEPS: usize = 16;
const DEFAULT_CFG_SKIP_TAIL: usize = 4;
/// The guidance the synthesis opens on, and the one under which nothing skips.
const DEFAULT_CFG: f32 = 2.0;
const CFG_SKIP_FLOOR: f32 = 0.01;
/// A profile's `LoRA` rank and alpha when the form says nothing usable.
const DEFAULT_LORA_RANK: usize = 16;
const DEFAULT_LORA_ALPHA: f32 = 32.0;
/// The seed the synthesis falls back on, as the web's does.
const DEFAULT_SEED: u64 = 42;
/// How many of the server's clips are read, as the web Studio reads.
const HISTORY_FETCHED: usize = 30;

/// A clip or a file taken for a request: its bytes as base64, and what the
/// page says of it (`tone.wav (1.0s · 32.1 KiB)`, `adapter.safetensors
/// (43.2 MiB)`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Taken {
    /// What the page says of it.
    pub label: String,
    /// Its bytes, as base64.
    pub base64: String,
}

/// The `F5-TTS` workbench.
#[allow(clippy::struct_excessive_bools)] // a form of switches: the switches themselves
#[derive(Debug, Clone, PartialEq)]
pub struct F5State {
    /// The saved profile that speaks, by name; `None` while the one-shot
    /// reference does (the web's empty `selectedVoice`).
    pub voice: Option<String>,
    /// Whether a profile was chosen by itself as the first listed, once, as
    /// the web's does.
    pub auto_chosen: bool,
    /// The one-shot reference clip, and what it says.
    pub reference: Option<Taken>,
    /// What the one-shot reference clip says, as typed.
    pub reference_text: String,
    /// Whether the form saving a profile is open.
    pub form_open: bool,
    /// The name the profile is saved under, as typed.
    pub new_name: String,
    /// What the profile is, as typed.
    pub new_description: String,
    /// The form's reference clip, and what it says.
    pub new_reference: Option<Taken>,
    /// What the form's reference clip says, as typed.
    pub new_reference_text: String,
    /// The form's `LoRA` adapter, when one was attached.
    pub new_lora: Option<Taken>,
    /// The adapter's rank, as typed.
    pub new_lora_rank: String,
    /// The adapter's alpha, as typed.
    pub new_lora_alpha: String,
    /// Whether a profile is being saved: the button turns and cannot be
    /// pressed again.
    pub saving: bool,
    /// The ODE steps.
    pub steps: usize,
    /// The last of the steps that skip the guidance.
    pub cfg_skip_tail: usize,
    /// The guidance scale.
    pub cfg: f32,
    /// The `TeaCache` threshold (`0.0` skips nothing).
    pub tea_cache: f32,
    /// The sway coefficient, as typed.
    pub sway: String,
    /// Whether the answer streams while it is made.
    pub stream: bool,
    /// Whether punctuation splits the text into chunks.
    pub auto_chunk: bool,
    /// Whether the official `EPSS` step schedule is followed.
    pub use_epss: bool,
    /// Whether a synthesis runs.
    pub busy: bool,
    /// What the last synthesis cost, as the web's summary line words it.
    pub summary: Option<String>,
    /// Why the last one failed.
    pub error: Option<String>,
    /// The profile whose reference clip plays, while its preview is open.
    pub preview: Option<String>,
    /// The form's microphone recording a reference clip.
    pub mic: MicMeter,
    /// The clips the server kept under `F5-TTS`, newest first.
    pub history: Vec<HistoryEntry>,
    /// The one made last, or loaded from the history.
    pub latest: Option<Clip>,
    /// The latest clip's waveform bars, once its WAV is read.
    pub peaks: Vec<f32>,
}

impl Default for F5State {
    fn default() -> Self {
        Self {
            voice: None,
            auto_chosen: false,
            reference: None,
            reference_text: String::new(),
            form_open: false,
            new_name: String::new(),
            new_description: String::new(),
            new_reference: None,
            new_reference_text: String::new(),
            new_lora: None,
            new_lora_rank: DEFAULT_LORA_RANK.to_string(),
            new_lora_alpha: DEFAULT_LORA_ALPHA.to_string(),
            saving: false,
            steps: DEFAULT_STEPS,
            cfg_skip_tail: DEFAULT_CFG_SKIP_TAIL,
            cfg: DEFAULT_CFG,
            tea_cache: 0.0,
            sway: "-1".to_owned(),
            stream: true,
            auto_chunk: true,
            use_epss: true,
            busy: false,
            summary: None,
            error: None,
            preview: None,
            mic: MicMeter::default(),
            history: Vec::new(),
            latest: None,
            peaks: Vec::new(),
        }
    }
}

/// The workbench's state.
#[must_use]
pub fn f5() -> Signal<F5State> {
    global()
}

/// Changes the state with `change`.
fn update(change: impl FnOnce(&mut F5State) + 'static) {
    f5().update(|state| change(state));
}

/// Fills the text with one of [`SAMPLE_PROMPTS`].
pub fn fill_text(sample: &'static str) {
    speech::update(move |state| sample.clone_into(&mut state.draft_mut().text));
}

/// Opens the workbench: reads its clips.
pub fn load() {
    runner::root_spawn(load_history());
}

// --- The voices ------------------------------------------------------------------

/// The profiles the server keeps.
fn profiles() -> Vec<F5Voice> {
    speech::voices().with(|voices| voices.f5tts_voices.clone())
}

/// Keeps the chosen profile among the listed ones, as the web's workbench
/// does as its voices change: the first listed is chosen by itself, once,
/// with its defaults; a chosen one that is gone gives way to the first.
pub fn follow_voices() {
    let listed = profiles();
    let (chosen, auto_chosen) = f5().with(|state| (state.voice.clone(), state.auto_chosen));
    if !auto_chosen && let Some(first) = listed.first().cloned() {
        update(move |state| {
            state.voice = Some(first.name.clone());
            state.auto_chosen = true;
            apply_voice_defaults(state, &first);
        });
    } else if let Some(name) = chosen
        && !listed.iter().any(|voice| voice.name == name)
    {
        let first = listed.first().cloned();
        update(move |state| {
            state.voice = first.as_ref().map(|voice| voice.name.clone());
            if let Some(first) = &first {
                apply_voice_defaults(state, first);
            }
        });
    }
}

/// Puts a profile's own steps and guidance in place of the form's, as the
/// web's `applyVoiceDefaults` does: what the profile says when it says it,
/// the usual values otherwise.
fn apply_voice_defaults(state: &mut F5State, voice: &F5Voice) {
    if let Some(steps) = voice.default_steps.filter(|steps| *steps >= 1) {
        state.steps = steps;
        state.cfg_skip_tail = if steps <= 8 { 0 } else { steps / 4 };
    } else {
        state.steps = DEFAULT_STEPS;
        state.cfg_skip_tail = DEFAULT_CFG_SKIP_TAIL;
    }
    match voice.default_cfg.filter(|cfg| *cfg >= 0.0) {
        Some(cfg) => {
            state.cfg = cfg;
            if cfg <= CFG_SKIP_FLOOR {
                state.cfg_skip_tail = 0;
            }
        }
        None => state.cfg = DEFAULT_CFG,
    }
}

/// Chooses the profile `name` to speak in, with its defaults; `None` is the
/// one-shot reference (the web's One-Shot Zero-Shot card).
pub fn pick_voice(name: Option<&str>) {
    let Some(name) = name else {
        update(|state| state.voice = None);
        return;
    };
    // A name the server no longer lists chooses nothing.
    let Some(voice) = profiles().into_iter().find(|voice| voice.name == name) else {
        return;
    };
    update(move |state| {
        state.voice = Some(voice.name.clone());
        apply_voice_defaults(state, &voice);
    });
}

/// Deletes a saved profile; the one-shot reference speaks again if it was
/// the one chosen, and the voices are read again.
pub fn delete_voice(name: &str) {
    let name = name.to_owned();
    runner::root_spawn(async move {
        match api::f5tts::delete_voice(&name).await {
            Ok(()) => {
                update(move |state| {
                    if state.voice.as_deref() == Some(name.as_str()) {
                        state.voice = None;
                    }
                });
                speech::load_voices().await;
            }
            Err(error) => update(move |state| state.error = Some(error.to_string())),
        }
    });
}

/// The profile whose reference clip plays in the preview row.
pub const PREVIEW_ID: &str = "f5-ref-preview";

/// Plays a profile's reference clip from its start, in the preview row (the
/// web's `<audio controls autoPlay>`).
pub fn preview_voice(name: &str) {
    let name = name.to_owned();
    update(move |state| state.preview = Some(name));
    if let Some(clip) = preview_clip() {
        playback::play(&clip, None);
    }
}

/// The preview's clip as the player takes it: the open profile's reference;
/// `None` while no preview is open.
#[must_use]
pub fn preview_clip() -> Option<playback::Clip> {
    let profile = f5().with(|state| state.preview.clone())?;
    Some(playback::Clip::new(
        PREVIEW_ID,
        super::url(&api::f5tts::voice_audio_path(&profile)),
        profile,
    ))
}

/// Closes the preview row, ending its clip.
pub fn close_preview() {
    if playback::is_current(PREVIEW_ID) {
        playback::stop();
    }
    update(|state| state.preview = None);
}

/// Sets the ODE steps, within the web's range (`4..=32`).
pub fn set_steps(value: f64) {
    update(move |state| state.steps = whole(value, 4, 32));
}

/// Sets the last of the steps that skip the guidance (`0..=8`).
pub fn set_cfg_skip_tail(value: f64) {
    update(move |state| state.cfg_skip_tail = whole(value, 0, 8));
}

/// Sets the guidance scale (`0.0..=4.0`).
pub fn set_cfg(value: f64) {
    update(move |state| state.cfg = single(value, 0.0, 4.0));
}

/// Sets the `TeaCache` threshold (`0.0..=0.25`).
pub fn set_tea_cache(value: f64) {
    update(move |state| state.tea_cache = single(value, 0.0, 0.25));
}

/// Sets the speaking rate (`0.7..=1.4`), the draft's as both workbenches
/// keep it.
pub fn set_speed(value: f64) {
    let speed = single(value, 0.7, 1.4);
    speech::update(move |state| state.draft_mut().speed = speed);
}

/// Whether the answer streams while it is made.
pub fn set_stream(on: bool) {
    update(move |state| state.stream = on);
}

/// Whether punctuation splits the text into chunks.
pub fn set_auto_chunk(on: bool) {
    update(move |state| state.auto_chunk = on);
}

/// Whether the official `EPSS` step schedule is followed.
pub fn set_use_epss(on: bool) {
    update(move |state| state.use_epss = on);
}

/// A knob's whole number, within its range.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "a knob's count is a small whole number in a small range, and what is not a number \
              rounds to the range's least"
)]
fn whole(value: f64, min: usize, max: usize) -> usize {
    (value.clamp(min as f64, max as f64).round() as usize).clamp(min, max)
}

/// A knob's number, within its range, as the page keeps it.
#[allow(
    clippy::cast_possible_truncation,
    reason = "a knob's value is kept to the single precision the request carries it in"
)]
fn single(value: f64, min: f64, max: f64) -> f32 {
    value.clamp(min, max) as f32
}

/// Opens or closes the form that saves a profile.
pub fn toggle_form() {
    update(|state| state.form_open = !state.form_open);
}

/// Forgets what the page last failed at (its error's close).
pub fn clear_error() {
    update(|state| state.error = None);
}

// --- The clips taken -------------------------------------------------------------

/// Which place a taken clip goes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    /// The one-shot reference.
    Reference,
    /// The form's reference clip.
    FormReference,
}

/// Asks for the one-shot reference clip.
pub fn pick_reference() {
    pick_audio(Target::Reference);
}

/// Asks for the form's reference clip.
pub fn pick_form_reference() {
    pick_audio(Target::FormReference);
}

/// Asks for an audio clip for `target`, as the web's file input does.
fn pick_audio(target: Target) {
    runner::root_spawn(async move {
        let Some(path) = ask_for_file(
            "audio clip",
            FileFilter::new("Audio", ["wav", "mp3", "m4a", "flac", "ogg"]),
        )
        .await
        else {
            return;
        };
        take_audio(target, path).await;
    });
}

/// Takes the file at `path` as `target`'s clip: decoded to mono 16-bit WAV
/// at its own rate, as the browser does, and named as the web names it
/// (`tone.wav (1.0s · 32.1 KiB)`). A file that cannot be read is the page's
/// error, and leaves what was taken as it was.
async fn take_audio(target: Target, path: PathBuf) {
    let name = file_name(&path);
    let bytes = speech::read_bytes(path.clone()).await;
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_owned);
    let decoded = super::off_thread(move || {
        to_wav(&bytes, extension.as_deref()).map_err(|error| error.to_string())
    })
    .await;
    match decoded {
        Ok(decoded) => {
            let taken = Taken {
                label: format!(
                    "{name} ({}s · {})",
                    tenths(decoded.duration.as_secs_f64()),
                    api::dto::format_bytes(u64::try_from(decoded.wav.len()).unwrap_or(u64::MAX))
                ),
                base64: base64(&decoded.wav),
            };
            update(move |state| {
                state.error = None;
                match target {
                    Target::Reference => state.reference = Some(taken),
                    Target::FormReference => state.new_reference = Some(taken),
                }
            });
        }
        Err(error) => {
            log::warn!("audio clip {name}: {error}");
            update(move |state| state.error = Some(format!("{name} could not be used: {error}")));
        }
    }
}

/// Asks for the form's `LoRA` adapter: a `.safetensors` file, as it is.
pub fn pick_lora() {
    runner::root_spawn(async move {
        let Some(path) = ask_for_file(
            "LoRA adapter",
            FileFilter::new("Safetensors", ["safetensors"]),
        )
        .await
        else {
            return;
        };
        let name = file_name(&path);
        if path
            .extension()
            .is_none_or(|extension| extension != "safetensors")
        {
            update(move |state| {
                state.error = Some(
                    "LoRA file must be a .safetensors adapter trained with tensa-f5-tts."
                        .to_owned(),
                );
            });
            return;
        }
        let bytes = speech::read_bytes(path).await;
        let taken = Taken {
            label: format!(
                "{name} ({})",
                api::dto::format_bytes(u64::try_from(bytes.len()).unwrap_or(u64::MAX))
            ),
            base64: base64(&bytes),
        };
        update(move |state| {
            state.error = None;
            state.new_lora = Some(taken);
        });
    });
}

/// A file's name, as the page says of it.
fn file_name(path: &std::path::Path) -> String {
    path.file_name().map_or_else(
        || "file".to_owned(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// A count of seconds to a tenth, as the web's `toFixed(1)` words it.
fn tenths(secs: f64) -> String {
    format!("{secs:.1}")
}

/// A count of milliseconds as seconds.
fn secs(ms: u64) -> f64 {
    f64::from(u32::try_from(ms).unwrap_or(u32::MAX)) / 1000.0
}

/// Starts recording the form's reference clip from the microphone; the
/// meter follows it.
pub fn start_recording() {
    if f5().with(|state| state.mic.recording) {
        return;
    }
    runner::root_spawn(async move {
        match Microphone::open().await {
            Ok(recorder) => {
                Microphone::hold(recorder);
                update(|state| {
                    state.mic = MicMeter::started();
                    state.error = None;
                });
                mic::follow(|noted| update(move |state| state.mic = noted)).await;
                update(|state| state.mic.recording = false);
            }
            Err(error) => update(move |state| state.error = Some(error)),
        }
    });
}

/// Stops recording and takes what was said as the form's reference clip.
pub fn stop_recording() {
    let Some(recorder) = Microphone::take() else {
        update(|state| state.mic.recording = false);
        return;
    };
    runner::root_spawn(async move {
        match super::off_thread(move || recorder.stop()).await {
            Ok(recording) if recording.duration().is_zero() => {
                update(|state| state.error = Some("No audio captured from microphone.".to_owned()));
            }
            Ok(recording) => {
                let taken = Taken {
                    label: format!(
                        "Mic recording ({}s)",
                        tenths(recording.duration().as_secs_f64())
                    ),
                    base64: base64(&recording.wav()),
                };
                update(move |state| {
                    state.error = None;
                    state.new_reference = Some(taken);
                });
            }
            Err(error) => update(move |state| state.error = Some(error)),
        }
    });
}

/// The microphone recording the form's reference clip: pressed to start,
/// pressed again to stop and take what was said.
pub fn toggle_recording() {
    if f5().with(|state| state.mic.recording) {
        stop_recording();
    } else {
        start_recording();
    }
}

// --- Saving a profile ------------------------------------------------------------

/// What the form says once it says enough to save a profile.
#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    /// The name, trimmed.
    pub name: String,
    /// What it is; `None` when nothing was said.
    pub description: Option<String>,
    /// The reference clip, as base64.
    pub reference: String,
    /// What the reference clip says, trimmed.
    pub reference_text: String,
    /// The `LoRA` adapter as base64, when one was attached.
    pub lora: Option<String>,
    /// The adapter's rank.
    pub rank: usize,
    /// The adapter's alpha.
    pub alpha: f32,
}

impl Profile {
    /// The request that saves it.
    #[must_use]
    pub fn request(&self) -> SaveF5Voice<'_> {
        SaveF5Voice {
            name: &self.name,
            description: self.description.as_deref(),
            ref_text: &self.reference_text,
            ref_audio_base64: &self.reference,
            lora_base64: self.lora.as_deref(),
            lora_rank: self.rank,
            lora_alpha: self.alpha,
        }
    }
}

/// The rank the form sends: what was typed, else its 16 (the web's
/// `Number(value) || 16`).
fn lora_rank(value: &str) -> usize {
    value
        .trim()
        .parse::<usize>()
        .ok()
        .filter(|rank| *rank > 0)
        .unwrap_or(DEFAULT_LORA_RANK)
}

/// The alpha the form sends: what was typed, else its 32.
fn lora_alpha(value: &str) -> f32 {
    value
        .trim()
        .parse::<f32>()
        .ok()
        .filter(|alpha| alpha.is_finite() && *alpha > 0.0)
        .unwrap_or(DEFAULT_LORA_ALPHA)
}

/// The form as a profile, or why it is not one yet, as the web's Save Voice
/// Profile words it: the name first, then the clip, then the transcript.
fn profile_of(state: &F5State) -> Result<Profile, &'static str> {
    let name = state.new_name.trim();
    if name.is_empty() {
        return Err("Voice name is required (ASCII letters, digits, _ or -).");
    }
    let Some(reference) = state.new_reference.as_ref() else {
        return Err("Please upload or record a reference WAV clip (3–12s clean speech).");
    };
    let reference_text = state.new_reference_text.trim();
    if reference_text.is_empty() {
        return Err("Please enter the verbatim transcript of the reference audio.");
    }
    Ok(Profile {
        name: name.to_owned(),
        description: (!state.new_description.trim().is_empty())
            .then(|| state.new_description.trim().to_owned()),
        reference: reference.base64.clone(),
        reference_text: reference_text.to_owned(),
        lora: state.new_lora.as_ref().map(|lora| lora.base64.clone()),
        rank: lora_rank(&state.new_lora_rank),
        alpha: lora_alpha(&state.new_lora_alpha),
    })
}

/// Saves the form as a profile, as the web's Save Voice Profile does; once
/// saved, the profile is chosen, the form closes and its fields clear.
/// `false` when the form says too little or a save runs already (the reason
/// is then the page's error, when there is one).
#[must_use]
pub fn save_voice() -> bool {
    if f5().with(|state| state.saving) {
        return false;
    }
    let profile = match f5().with(profile_of) {
        Ok(profile) => profile,
        Err(refusal) => {
            update(move |state| state.error = Some(refusal.to_owned()));
            return false;
        }
    };
    let name = profile.name.clone();
    update(|state| {
        state.error = None;
        state.saving = true;
    });
    runner::root_spawn(async move {
        match api::f5tts::save_voice(&profile.request()).await {
            Ok(_) => {
                speech::load_voices().await;
                update(move |state| {
                    state.saving = false;
                    state.voice = Some(name);
                    state.form_open = false;
                    state.new_name.clear();
                    state.new_description.clear();
                    state.new_reference_text.clear();
                    state.new_reference = None;
                    state.new_lora = None;
                });
            }
            Err(error) => update(move |state| {
                state.saving = false;
                state.error = Some(error.to_string());
            }),
        }
    });
    true
}

// --- The clips -------------------------------------------------------------------

/// Reads the clips the server kept under `F5-TTS`: what its engine, or a
/// model with `f5` in its id, made, as the web's workbench filters them.
pub async fn load_history() {
    match api::speech::history("tts", HISTORY_FETCHED).await {
        Ok(entries) => {
            let kept: Vec<HistoryEntry> = entries
                .into_iter()
                .filter(|entry| {
                    speech::is_f5_clip(
                        entry
                            .metadata
                            .get("engine")
                            .and_then(serde_json::Value::as_str),
                        &entry.model_id,
                    )
                })
                .collect();
            f5().update(move |state| state.history = kept);
        }
        Err(error) => log::debug!("f5 history: {error}"),
    }
}

/// Reads the clips again (the history's refresh).
pub fn reload_history() {
    runner::root_spawn(load_history());
}

/// The words of a history card's line before the time, as the web's writes
/// them: the voice the clip was made in (else `zero-shot`), and the realtime
/// factor when the clip's record notes one.
#[must_use]
pub fn history_words(entry: &HistoryEntry) -> String {
    let voice = entry
        .metadata
        .get("voice")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("zero-shot");
    entry
        .metadata
        .get("rtf")
        .and_then(serde_json::Value::as_f64)
        .map_or_else(
            || voice.to_owned(),
            |rtf| format!("{voice} · RTF {rtf:.2}x"),
        )
}

/// Deletes a clip of the history (the web's trash): the server's artifact
/// goes, and the list is read again.
pub fn delete_clip(entry: &HistoryEntry) {
    let id = entry.id.clone();
    runner::root_spawn(async move {
        match api::speech::delete_artifact(&id).await {
            Ok(()) => load_history().await,
            Err(error) => update(move |state| state.error = Some(error.to_string())),
        }
    });
}

/// Puts a clip of the history into the player (the web's Load into player):
/// what played there stops, as the web's `<audio>` does on a new source.
pub fn load_into_player(entry: &HistoryEntry) {
    if let Some(latest) = f5().with(|state| state.latest.clone())
        && playback::is_current(&latest.id)
    {
        playback::stop();
    }
    runner::root_spawn(show_clip(Clip::from(entry.clone())));
}

/// Makes `clip` the latest and reads its waveform.
async fn show_clip(clip: Clip) {
    let shown = clip.clone();
    update(move |state| {
        state.latest = Some(shown);
        state.peaks.clear();
    });
    let Some(peaks) = speech::peaks_of(&clip).await else {
        return;
    };
    let id = clip.id;
    update(move |state| {
        if state.latest.as_ref().is_some_and(|latest| latest.id == id) {
            state.peaks = peaks;
        }
    });
}

/// Plays or stops the latest clip.
pub fn toggle(clip: &Clip) {
    playback::toggle(&playback::Clip::new(&clip.id, clip.url(), &clip.title));
}

/// Saves the latest clip where the user chooses.
pub fn save_latest() {
    let Some(clip) = f5().with(|state| state.latest.clone()) else {
        return;
    };
    save_clip(&clip);
}

/// Saves a clip where the user chooses, under the name the web's downloads
/// take: `f5tts-{voice}.wav`, `zeroshot` for the one-shot reference.
pub fn save_clip(clip: &Clip) {
    let clip = clip.clone();
    let file_name = format!(
        "f5tts-{}.wav",
        f5().with(|state| state.voice.clone().unwrap_or_else(|| "zeroshot".to_owned()))
    );
    runner::root_spawn(async move {
        if let Err(error) = speech::save_clip_as(&clip, file_name).await {
            update(move |state| state.error = Some(error));
        }
    });
}

// --- The synthesis ---------------------------------------------------------------

/// The synthesis as the page asks it: the request, and what its summary
/// says of it.
#[derive(Debug, Clone, PartialEq)]
struct Synthesis {
    /// What goes out.
    request: SpeechRequest,
    /// The steps asked, and whether the `EPSS` schedule is followed.
    steps: usize,
    epss: bool,
    /// The model id the clip is recorded under.
    model: String,
    /// The clip's title (the text's start).
    title: String,
}

/// The synthesis the page's state makes in `model`, or why it makes none,
/// as the web's workbench words it: the text first, then a voice to speak in.
fn synthesis_of(
    state: &F5State,
    draft: &EngineDraft,
    model: String,
) -> Result<Synthesis, &'static str> {
    let text = draft.text.trim();
    if text.is_empty() {
        return Err("Please enter text to synthesize.");
    }
    let one_shot = state
        .reference
        .as_ref()
        .filter(|_| !state.reference_text.trim().is_empty());
    let voice = match (&state.voice, one_shot) {
        (Some(name), _) => Some(name.clone()),
        (None, Some(_)) => None,
        (None, None) => {
            return Err(
                "Select a saved F5-TTS voice/LoRA profile, or upload a one-shot reference WAV + \
                 transcript.",
            );
        }
    };
    // A saved profile speaks; else the one-shot reference, with what it says.
    let reference = voice
        .is_none()
        .then_some(state.reference.as_ref())
        .flatten();
    Ok(Synthesis {
        request: SpeechRequest {
            model: Some(model.clone()),
            input: text.to_owned(),
            voice,
            ref_audio_base64: reference.map(|taken| taken.base64.clone()),
            ref_text: reference.map(|_| state.reference_text.trim().to_owned()),
            response_format: Some(if state.stream { "pcm" } else { "wav" }.to_owned()),
            stream: Some(state.stream),
            auto_chunk: Some(state.auto_chunk),
            inference_timesteps: Some(state.steps),
            use_epss: Some(state.use_epss),
            cfg_value: Some(state.cfg),
            // Nothing skips the guidance under a guidance too small to hear.
            cfg_skip_tail: Some(if state.cfg > CFG_SKIP_FLOOR {
                state.cfg_skip_tail
            } else {
                0
            }),
            tea_cache_thresh: Some(state.tea_cache),
            speed: draft.speed,
            // The web's number field: empty is `0` to it, as is any text it
            // cannot hold.
            sway: Some(state.sway.trim().parse().unwrap_or(0.0)),
            seed: Some(seed_of(&draft.seed)),
            preset: None,
            instruct: None,
            pitch_semitones: None,
            preserve_pitch: None,
            temperature: None,
            stream_chunk_patches: None,
            max_tokens: None,
            chunk_max_units: None,
            use_cfg_zero_star: None,
            trim_silence_vad: None,
            language: None,
            emo_vector: None,
            emo_audio_base64: None,
            emo_alpha: None,
            top_k: None,
            paragraph_pause_ms: None,
            sample_rate: None,
            continuity: None,
            greedy: None,
            save_artifact: None,
        },
        steps: state.steps,
        epss: state.use_epss,
        model,
        title: text.chars().take(60).collect(),
    })
}

/// The seed a request sends, as the web's `parseInt` reads the field: the
/// whole number at its start when it is not negative, else `42`.
fn seed_of(value: &str) -> u64 {
    parse_int(value)
        .filter(|seed| *seed >= 0)
        .and_then(|seed| u64::try_from(seed).ok())
        .unwrap_or(DEFAULT_SEED)
}

/// A whole number at the start of `value`, as `parseInt(…, 10)` reads it:
/// the sign, then the digits up to the first other character; `None` when
/// there is none.
fn parse_int(value: &str) -> Option<i64> {
    let value = value.trim_start();
    let (sign, digits) = match value.as_bytes().first() {
        Some(b'-') => (-1_i64, &value[1..]),
        Some(b'+') => (1_i64, &value[1..]),
        _ => (1_i64, value),
    };
    let end = digits
        .bytes()
        .position(|byte| !byte.is_ascii_digit())
        .unwrap_or(digits.len());
    digits[..end]
        .parse::<i64>()
        .ok()
        .map(|number| sign * number)
}

/// Whether a press would synthesize: nothing runs, and the server lists the
/// model.
#[must_use]
pub fn can_generate() -> bool {
    !f5().with(|state| state.busy) && TtsEngine::F5Tts.listed_id().is_some()
}

/// Says the text, streaming it while it is made or keeping it as a WAV, as
/// the page's switch says; `false` when a synthesis runs already or the form
/// says too little (the reason is then the page's error, as the web's).
#[must_use]
pub fn generate() -> bool {
    if f5().with(|state| state.busy) {
        return false;
    }
    let draft = speech::speech().with(|speech| speech.draft().clone());
    let model = TtsEngine::F5Tts.id();
    let synthesis = match f5().with(|state| synthesis_of(state, &draft, model)) {
        Ok(synthesis) => synthesis,
        Err(refusal) => {
            update(move |state| state.error = Some(refusal.to_owned()));
            return false;
        }
    };
    update(|state| {
        state.busy = true;
        state.error = None;
    });
    if synthesis.request.stream == Some(true) {
        stream_generate(synthesis);
    } else {
        runner::root_spawn(save_wav(synthesis));
    }
    true
}

/// Says the synthesis as the live stream: the answer's headers, then the
/// PCM as it is made.
fn stream_generate(synthesis: Synthesis) {
    STOPPED.store(false, Ordering::Relaxed);
    runner::root_spawn(async move {
        let (reader, items) = api::speech::stream_speech(&synthesis.request);
        // The reader runs as the audition's sibling: dropping the receiver
        // (on Stop) ends the request with it.
        runner::root_spawn(reader);
        audition(items, &synthesis).await;
    });
}

/// Whether the synthesis in flight was asked to stop.
static STOPPED: AtomicBool = AtomicBool::new(false);

/// The speaker playing the live stream, while one runs.
static LIVE_PLAYER: Mutex<Option<Arc<PcmPlayer>>> = Mutex::new(None);

/// The speaker playing the live stream, when one does.
fn live_player() -> Option<Arc<PcmPlayer>> {
    LIVE_PLAYER.lock().ok().and_then(|slot| slot.clone())
}

/// Puts `player` as the live stream's speaker (`None` clears it).
fn set_live_player(player: Option<Arc<PcmPlayer>>) {
    if let Ok(mut slot) = LIVE_PLAYER.lock() {
        *slot = player;
    }
}

/// Whether the synthesis was stopped, and the flag is cleared for the next.
fn take_stopped() -> bool {
    STOPPED.swap(false, Ordering::Relaxed)
}

/// Stops the synthesis in flight: the stream ends at its next piece, the
/// speaker is emptied and nothing of it is kept (the web's Stop); the page
/// is free again.
pub fn stop() {
    STOPPED.store(true, Ordering::Relaxed);
    if let Some(player) = live_player() {
        player.clear();
    }
    update(|state| state.busy = false);
}

/// Plays the stream as the live audition and keeps what came: each piece
/// sounds as it arrives (where a speaker is), the first says the time to
/// first audio, and the end writes the summary line; what arrived becomes
/// the latest clip, a WAV this device keeps.
async fn audition(mut items: tokio::sync::mpsc::Receiver<StreamItem>, synthesis: &Synthesis) {
    let started = Instant::now();
    let mut first_chunk_ms: Option<u64> = None;
    let mut bytes: Vec<u8> = Vec::new();
    let mut sample_rate = 24_000_u32;
    let mut failure: Option<String> = None;
    while let Some(item) = items.recv().await {
        if STOPPED.load(Ordering::Relaxed) {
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
                // The answer's head came: the server is running a model, and
                // its state is read again, as the web Studio does.
                crate::store::refresh_runtime();
                sample_rate = rate;
                let (player, failure) = match PcmPlayer::start(rate) {
                    Ok(player) => (Some(Arc::new(player)), None),
                    Err(error) => (None, Some(error)),
                };
                set_live_player(player);
                // A speaker that could not be opened is said, not suffered
                // in silence.
                if let Some(error) = failure {
                    update(move |state| {
                        state.error = Some(format!("The clip could not be played live: {error}"));
                    });
                }
            }
            StreamItem::Chunk(chunk) => {
                if first_chunk_ms.is_none() {
                    let ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
                    first_chunk_ms = Some(ms);
                    let said = playing_live(ms, synthesis.steps);
                    update(move |state| state.summary = Some(said));
                }
                bytes.extend_from_slice(&chunk);
                if let Some(player) = live_player() {
                    player.push(&chunk);
                }
            }
            StreamItem::Failed(message) => failure = Some(message),
            StreamItem::Utterance { .. } | StreamItem::Done { .. } => {}
        }
    }
    // Letting go of the speaker ends the stream once what was queued played
    // out.
    set_live_player(None);
    update(|state| state.busy = false);
    if take_stopped() {
        return;
    }
    if let Some(message) = failure {
        update(move |state| state.error = Some(message));
        return;
    }
    crate::store::refresh_runtime();
    let total_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    #[allow(clippy::cast_precision_loss)] // a stream's byte count fits a double exactly
    let audio_secs = bytes.len() as f64 / (2.0 * f64::from(sample_rate));
    let summary = stream_summary(
        synthesis.steps,
        synthesis.epss,
        first_chunk_ms,
        audio_secs,
        total_ms,
    );
    update(move |state| state.summary = Some(summary));
    // Nothing arrived is no clip and no failure: the web's player then
    // holds an empty WAV.
    if !bytes.is_empty() {
        match speech::keep_stream(&synthesis.title, &synthesis.model, &bytes, sample_rate).await {
            Ok(clip) => show_clip(clip).await,
            Err(error) => update(move |state| state.error = Some(error)),
        }
    }
    load_history().await;
}

/// What the stream says at its first audio: the time it took, and the steps.
#[must_use]
pub fn playing_live(first_chunk_ms: u64, steps: usize) -> String {
    format!(
        "Playing live · TTFA {:.2}s · {steps} steps",
        secs(first_chunk_ms)
    )
}

/// The steps as a summary names them, with their schedule.
fn steps_worded(steps: usize, epss: bool) -> String {
    format!("{steps} steps{}", if epss { " EPSS" } else { "" })
}

/// The summary line of a stream once it ended, as the web Studio writes it:
/// `24 kHz · BF16 NAX Stream · 16 steps EPSS · TTFA 0.32s · 1.80s audio ·
/// 1.45s total · RTF 0.81x`, each time to two places, a part left out when
/// there is nothing to say of it.
#[must_use]
pub fn stream_summary(
    steps: usize,
    epss: bool,
    first_chunk_ms: Option<u64>,
    audio_secs: f64,
    total_ms: u64,
) -> String {
    let total_secs = secs(total_ms);
    let rtf = if audio_secs > 0.0 {
        total_secs / audio_secs
    } else {
        0.0
    };
    let parts = [
        Some("24 kHz · BF16 NAX Stream".to_owned()),
        Some(steps_worded(steps, epss)),
        first_chunk_ms.map(|ms| format!("TTFA {:.2}s", secs(ms))),
        (audio_secs > 0.0).then(|| format!("{audio_secs:.2}s audio")),
        Some(format!("{total_secs:.2}s total")),
        (rtf > 0.0).then(|| format!("RTF {rtf:.2}x")),
    ];
    parts.into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

/// Says the synthesis and keeps the answer as a WAV: the summary is written
/// from the answer's headers, and the clip becomes the latest.
async fn save_wav(synthesis: Synthesis) {
    STOPPED.store(false, Ordering::Relaxed);
    let outcome = api::speech::synthesize(&synthesis.request).await;
    if take_stopped() {
        return;
    }
    update(|state| state.busy = false);
    match outcome {
        Ok(synthesized) => {
            crate::store::refresh_runtime();
            let summary = wav_summary(
                synthesis.steps,
                synthesis.epss,
                synthesized.duration_ms,
                synthesized.elapsed_ms,
                synthesized.rtf.as_deref(),
                synthesized.chunks,
            );
            let clip = speech::clip_of(&synthesis.title, &synthesized, &synthesis.model).await;
            update(move |state| state.summary = Some(summary));
            show_clip(clip).await;
            load_history().await;
        }
        Err(error) => update(move |state| state.error = Some(error.to_string())),
    }
}

/// The summary line of a saved WAV's answer, as the web Studio writes it
/// from its headers: `24 kHz · BF16 NAX · 16 steps EPSS · 2 chunks · 1.50s
/// audio · 2.88s gen · RTF 0.184x`, a part left out when the header is
/// missing or says nothing.
#[must_use]
pub fn wav_summary(
    steps: usize,
    epss: bool,
    duration_ms: Option<u64>,
    elapsed_ms: Option<u64>,
    rtf: Option<&str>,
    chunks: Option<u64>,
) -> String {
    let parts = [
        Some("24 kHz · BF16 NAX".to_owned()),
        Some(steps_worded(steps, epss)),
        chunks
            .filter(|chunks| *chunks > 1)
            .map(|chunks| format!("{chunks} chunks")),
        duration_ms
            .filter(|ms| *ms > 0)
            .map(|ms| format!("{:.2}s audio", secs(ms))),
        elapsed_ms
            .filter(|ms| *ms > 0)
            .map(|ms| format!("{:.2}s gen", secs(ms))),
        rtf.map(|rtf| format!("RTF {rtf}x")),
    ];
    parts.into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    #![allow(clippy::too_many_lines)] // one form, read every way it can be filled

    use super::*;

    fn profile(steps: Option<usize>, cfg: Option<f32>) -> F5Voice {
        F5Voice {
            name: "p".to_owned(),
            description: None,
            ref_text: String::new(),
            has_lora: false,
            lora_rank: 16,
            lora_alpha: 32.0,
            ref_duration_secs: 1.0,
            lora_size_bytes: 0,
            created_at_unix: 0,
            default_steps: steps,
            default_cfg: cfg,
        }
    }

    #[test]
    fn test_should_read_a_seed_as_the_web_studio_does() {
        assert_eq!(seed_of("42"), 42);
        assert_eq!(seed_of(" 7 "), 7);
        assert_eq!(seed_of("12abc"), 12);
        // Blank, negative, or no number at its start: the web's 42.
        assert_eq!(seed_of(""), 42);
        assert_eq!(seed_of("-5"), 42);
        assert_eq!(seed_of("x3"), 42);
    }

    #[test]
    fn test_should_word_the_summaries_as_the_web_studio_does() {
        assert_eq!(
            playing_live(318, 16),
            "Playing live · TTFA 0.32s · 16 steps"
        );
        assert_eq!(
            stream_summary(16, true, Some(318), 1.8, 1450),
            "24 kHz · BF16 NAX Stream · 16 steps EPSS · TTFA 0.32s · 1.80s audio · 1.45s total · \
             RTF 0.81x"
        );
        // Nothing arrived: no audio and no factor to say.
        assert_eq!(
            stream_summary(6, false, None, 0.0, 10),
            "24 kHz · BF16 NAX Stream · 6 steps · 0.01s total"
        );
        assert_eq!(
            wav_summary(16, true, Some(1500), Some(2875), Some("0.184"), Some(2)),
            "24 kHz · BF16 NAX · 16 steps EPSS · 2 chunks · 1.50s audio · 2.88s gen · RTF 0.184x"
        );
        assert_eq!(
            wav_summary(6, false, None, None, None, Some(1)),
            "24 kHz · BF16 NAX · 6 steps"
        );
    }

    #[test]
    fn test_should_take_the_lora_rank_and_alpha_as_the_web_studio_does() {
        assert_eq!(lora_rank("8"), 8);
        assert_eq!(lora_rank("0"), DEFAULT_LORA_RANK);
        assert_eq!(lora_rank(""), DEFAULT_LORA_RANK);
        assert_eq!(lora_alpha("16"), 16.0);
        assert_eq!(lora_alpha("0"), DEFAULT_LORA_ALPHA);
        assert_eq!(lora_alpha("abc"), DEFAULT_LORA_ALPHA);
    }

    #[test]
    fn test_should_word_a_history_line_as_the_web_studio_does() {
        let entry: HistoryEntry = serde_json::from_str(
            r#"{"id":"a","modelId":"f5-tts","mimeType":"audio/wav","extension":"wav","sizeBytes":1,"title":"Hi","metadata":{"engine":"f5tts","voice":"speaker_main","rtf":0.1845},"createdAtUnixS":1}"#,
        )
        .unwrap();
        assert_eq!(history_words(&entry), "speaker_main · RTF 0.18x");
        let entry: HistoryEntry = serde_json::from_str(
            r#"{"id":"a","modelId":"f5-tts","mimeType":"audio/wav","extension":"wav","sizeBytes":1,"title":"Hi","metadata":{"engine":"f5tts","voice":null},"createdAtUnixS":1}"#,
        )
        .unwrap();
        assert_eq!(history_words(&entry), "zero-shot");
    }

    #[test]
    fn test_should_put_a_profiles_defaults_in_place_as_the_web_studio_does() {
        let mut state = F5State::default();
        // A six-step, guidance-free adapter: no tail skipping the guidance.
        apply_voice_defaults(&mut state, &profile(Some(6), Some(0.0)));
        assert_eq!((state.steps, state.cfg, state.cfg_skip_tail), (6, 0.0, 0));
        // A sixteen-step one: the last four skip.
        apply_voice_defaults(&mut state, &profile(Some(16), Some(2.0)));
        assert_eq!((state.steps, state.cfg_skip_tail), (16, 4));
        // One that says nothing: the usual values.
        state.steps = 6;
        apply_voice_defaults(&mut state, &profile(None, None));
        assert_eq!((state.steps, state.cfg, state.cfg_skip_tail), (16, 2.0, 4));
        // A zero is no step count, a negative no guidance.
        apply_voice_defaults(&mut state, &profile(Some(0), Some(-1.0)));
        assert_eq!(state.steps, 16);
        assert_eq!(state.cfg, DEFAULT_CFG);
    }

    #[test]
    fn test_should_refuse_a_form_saying_too_little_in_the_webs_words() {
        let mut state = F5State::default();
        assert_eq!(
            profile_of(&state).unwrap_err(),
            "Voice name is required (ASCII letters, digits, _ or -)."
        );
        state.new_name = " speaker_main ".to_owned();
        assert_eq!(
            profile_of(&state).unwrap_err(),
            "Please upload or record a reference WAV clip (3–12s clean speech)."
        );
        state.new_reference = Some(Taken {
            label: "a.wav (1.0s · 1 KiB)".to_owned(),
            base64: "UklG".to_owned(),
        });
        assert_eq!(
            profile_of(&state).unwrap_err(),
            "Please enter the verbatim transcript of the reference audio."
        );
        state.new_reference_text = " Hello there. ".to_owned();
        state.new_description = "  ".to_owned();
        state.new_lora_rank = "8".to_owned();
        state.new_lora_alpha = "0".to_owned();
        let profile = profile_of(&state).unwrap();
        assert_eq!(profile.name, "speaker_main");
        assert_eq!(profile.reference_text, "Hello there.");
        assert_eq!(profile.description, None);
        assert_eq!(profile.lora, None);
        assert_eq!((profile.rank, profile.alpha), (8, DEFAULT_LORA_ALPHA));
        let body = api::client::json(&profile.request()).unwrap();
        assert_eq!(
            body,
            r#"{"name":"speaker_main","refText":"Hello there.","refAudioBase64":"UklG","loraRank":8,"loraAlpha":32.0}"#
        );
    }

    #[test]
    fn test_should_send_the_synthesis_as_the_web_studio_does() {
        // A saved profile speaks: the fifteen fields the web's workbench
        // sends, and no other.
        let state = F5State {
            voice: Some("speaker_main".to_owned()),
            cfg: 0.0,
            steps: 6,
            cfg_skip_tail: 2,
            ..F5State::default()
        };
        let draft = EngineDraft::f5tts();
        let synthesis = synthesis_of(&state, &draft, "f5-tts".to_owned()).unwrap();
        let body: serde_json::Value =
            serde_json::from_str(&api::client::json(&synthesis.request).unwrap()).unwrap();
        assert_eq!(
            body,
            serde_json::json!({
                "model": "f5-tts",
                "input": SAMPLE_PROMPTS[0].1,
                "voice": "speaker_main",
                "responseFormat": "pcm",
                "stream": true,
                "autoChunk": true,
                "inferenceTimesteps": 6,
                "useEpss": true,
                "cfgValue": 0.0,
                // Nothing skips the guidance under no guidance.
                "cfgSkipTail": 0,
                "teaCacheThresh": 0.0,
                "speed": 1.0,
                "sway": -1.0,
                "seed": 42,
            })
        );
        // The one-shot reference: no voice, the clip and what it says; a
        // WAV, not a stream.
        let state = F5State {
            voice: None,
            stream: false,
            cfg: 2.0,
            use_epss: false,
            sway: " 0.5 ".to_owned(),
            reference: Some(Taken {
                label: "a.wav (1.0s · 1 KiB)".to_owned(),
                base64: "UklG".to_owned(),
            }),
            reference_text: " Hello there. ".to_owned(),
            ..state
        };
        let synthesis = synthesis_of(&state, &draft, "f5-tts".to_owned()).unwrap();
        let body: serde_json::Value =
            serde_json::from_str(&api::client::json(&synthesis.request).unwrap()).unwrap();
        assert_eq!(
            body,
            serde_json::json!({
                "model": "f5-tts",
                "input": SAMPLE_PROMPTS[0].1,
                "refAudioBase64": "UklG",
                "refText": "Hello there.",
                "responseFormat": "wav",
                "stream": false,
                "autoChunk": true,
                "inferenceTimesteps": 6,
                "useEpss": false,
                "cfgValue": 2.0,
                "cfgSkipTail": 2,
                "teaCacheThresh": 0.0,
                "speed": 1.0,
                "sway": 0.5,
                "seed": 42,
            })
        );
        // No voice and no reference that says something: refused, as the web
        // refuses before it sends; an empty text first of all.
        let mute = F5State {
            reference_text: String::new(),
            ..state.clone()
        };
        assert_eq!(
            synthesis_of(&mute, &draft, "f5-tts".to_owned()).unwrap_err(),
            "Select a saved F5-TTS voice/LoRA profile, or upload a one-shot reference WAV + \
             transcript."
        );
        let blank = EngineDraft {
            text: "  ".to_owned(),
            ..draft.clone()
        };
        assert_eq!(
            synthesis_of(&state, &blank, "f5-tts".to_owned()).unwrap_err(),
            "Please enter text to synthesize."
        );
        // A sway field that says nothing is `0` to the web's number field.
        let blank_sway = F5State {
            voice: Some("speaker_main".to_owned()),
            sway: String::new(),
            ..state
        };
        let synthesis = synthesis_of(&blank_sway, &draft, "f5-tts".to_owned()).unwrap();
        assert_eq!(synthesis.request.sway, Some(0.0));
    }
}
