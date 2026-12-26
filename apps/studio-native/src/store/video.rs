//! Video: the words and the quality of a clip, a first (or last) frame to
//! steer it, the job that renders it, and the clips the server kept, to
//! play, save and start another from. `LTX-2.5` and `Wan 2.2` are each asked
//! in their own words, as the web Studio's page asks them.

use nsh_core::{file_dialog::FileFilter, prelude::*};
use serde::Deserialize;

use crate::{
    api::{
        self,
        dto::{JOB_FAILED_MESSAGE, JobRecord, JobState, ModelState, unix_millis},
        media::{self, LtxVideo, VideoEngine, VideoQuality, VideoRequest, WanVideo},
        speech::{HistoryEntry, artifact_url, base64},
    },
    store::{ask_for_file, media as runner},
    ui::parts::time_ago,
};

/// The frame counts the Studio offers: a clip of `frames` at 24 fps.
pub const FRAME_PRESETS: [(usize, &str); 5] = [
    (17, "17 (0.7s)"),
    (25, "25 (1.0s)"),
    (49, "49 (2.0s)"),
    (97, "97 (4.0s)"),
    (121, "121 (5.0s)"),
];

/// The Stage-1 sizes the Studio offers, as `(label, width, height)`.
pub const SIZE_PRESETS: [(&str, usize, usize); 4] = [
    ("256×384 (Fast HD)", 384, 256),
    ("512×768 (Cinema)", 768, 512),
    ("768×512 (Portrait)", 512, 768),
    ("512×512 (Square)", 512, 512),
];

/// How much of the prompt the text encoder reads, in tokens.
pub const CTX_PRESETS: [usize; 3] = [256, 512, 1024];

/// The sizes `Wan 2.2` clips are made at, as `(label, width, height)`: on
/// the grid of both its models.
pub const WAN_SIZE_PRESETS: [(&str, usize, usize); 5] = [
    ("768×512 (3:2 Fast)", 768, 512),
    ("832×480 (16:9 480p)", 832, 480),
    ("480×832 (9:16 Vertical)", 480, 832),
    ("1280×704 (16:9 720p)", 1280, 704),
    ("512×512 (Square)", 512, 512),
];

/// The frame counts `Wan 2.2` clips are offered at, `4 * k + 1` each.
pub const WAN_FRAME_PRESETS: [(usize, &str); 6] = [
    (17, "17f (~1.1s)"),
    (33, "33f (~2.1s)"),
    (49, "49f (~3.1s)"),
    (65, "65f (~4.1s)"),
    (81, "81f (~5.1s)"),
    (97, "97f (~6.1s)"),
];

/// The denoising step counts `Wan 2.2` is offered at.
pub const WAN_STEP_PRESETS: [(usize, &str); 5] = [
    (4, "4 (Ultra-fast LoRA)"),
    (6, "6 (Fast LoRA)"),
    (8, "8 (Balanced LoRA)"),
    (20, "20 (Standard)"),
    (30, "30 (High Quality)"),
];

/// `Wan 2.2`'s frame rates: its own `16`, and the cinema's `24`.
pub const WAN_RATE_PRESETS: [(usize, &str); 2] =
    [(16, "16 fps (Wan 2.2)"), (24, "24 fps (Cinema)")];

/// The three stages a render goes through on `LTX-2.5`, as the progress
/// strip names them.
pub const STAGES: [&str; 3] = [
    "Stage A · Gemma 4 12B",
    "Stage B · 22B DiT",
    "Stage C · VAE & MP4",
];

/// The three stages a `Wan 2.2` render goes through on its `I2V-A14B` `MoE`
/// model.
pub const WAN_STAGES_A14B: [&str; 3] = [
    "Stage A · UMT5-XXL FP8",
    "Stage B · Wan A14B MoE",
    "Stage C · 3D VAE & MP4",
];

/// The three stages a `Wan 2.2` render goes through on its `TI2V-5B` model.
pub const WAN_STAGES_5B: [&str; 3] = [
    "Stage A · UMT5-XXL FP8",
    "Stage B · Wan 5B DiT",
    "Stage C · 3D VAE & MP4",
];

/// The prompts the Studio offers to start a clip from, as `(label, prompt)`.
pub const PROMPT_PRESETS: [(&str, &str); 5] = [
    (
        "Neon Rain Alley",
        "Slow dolly shot through a rain-slicked Tokyo alley at night, warm paper lanterns and \
         cyan neon reflections rippling on wet asphalt, gentle steady rainfall and distant city \
         murmur.",
    ),
    (
        "Macro Espresso",
        "Cinematic macro close-up of rich golden espresso pouring into a warmed ceramic cup, \
         thick tiger-striped crema swirling in slow motion, soft morning window light, crisp \
         pouring sound.",
    ),
    (
        "Stormy Lighthouse",
        "Dramatic aerial push-in toward a solitary stone lighthouse perched on jagged coastal \
         cliffs as towering ocean waves crash in mist, rotating warm beacon beam cutting through \
         twilight fog, roaring surf.",
    ),
    (
        "Morning Bamboo",
        "Serene tracking shot gliding through a sunlit Kyoto bamboo forest at dawn, golden shafts \
         of light filtering through swaying green stalks, rustling leaves and gentle wooden wind \
         chimes.",
    ),
    (
        "Orbital Sunrise",
        "Cinematic wide shot from low Earth orbit looking over the curved horizon as a brilliant \
         blue-gold sunrise illuminates thin cloud bands and glowing city lights below, subtle \
         deep ambient hum.",
    ),
];

/// A frame picked on this device, as the request takes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickedFrame {
    /// The file's name.
    pub name: String,
    /// `data:<type>;base64,…`.
    pub data_url: String,
}

/// What the server wrote down with a clip, as the web Studio reads it back.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct VideoMeta {
    /// The family of the model that made it (`ltx`, `wan`).
    pub model_family: Option<String>,
    /// What it shows.
    pub prompt: Option<String>,
    /// Its width, once made.
    pub width: Option<usize>,
    /// Its height, once made.
    pub height: Option<usize>,
    /// How many frames it has.
    pub num_frames: Option<usize>,
    /// Its frame rate.
    pub frame_rate: Option<f32>,
    /// How many denoising steps made it (`Wan 2.2`).
    pub steps: Option<usize>,
    /// The guidance they ran with (`Wan 2.2`).
    pub guidance_scale: Option<f32>,
    /// Its seed.
    pub seed: Option<u64>,
    /// Whether its second stage ran.
    pub two_stage: Option<bool>,
    /// Whether its second stage was the fast one.
    pub fast_stage2: Option<bool>,
    /// How much of the prompt was read.
    pub text_context_len: Option<usize>,
    /// Whether it carries sound.
    pub enable_audio: Option<bool>,
    /// Whether it started from a first frame.
    pub has_first_frame: Option<bool>,
    /// How long it took, in seconds.
    pub generation_secs: Option<f64>,
    /// The device that made it.
    pub device_name: Option<String>,
    /// Whether Metal 4 NAX was used.
    pub metal4_nax: Option<bool>,
}

impl VideoMeta {
    /// The metadata as written, with what is missing left out.
    fn of(metadata: &serde_json::Value) -> Self {
        serde_json::from_value(metadata.clone()).unwrap_or_default()
    }

    /// Whether `Wan 2.2` made the clip, as the server noted of it.
    #[must_use]
    pub fn is_wan(&self) -> bool {
        self.model_family.as_deref() == Some("wan")
    }

    /// `{width}×{height}`, once the clip was made at a size.
    #[must_use]
    pub fn size(&self) -> Option<String> {
        self.width
            .zip(self.height)
            .map(|(width, height)| format!("{width}×{height}"))
    }

    /// `{frames}f · {secs}s`: how long the clip is and how long it took, each
    /// part only once the server noted it.
    #[must_use]
    pub fn length(&self) -> String {
        let mut parts = Vec::new();
        if let Some(frames) = self.num_frames {
            parts.push(format!("{frames}f"));
        }
        if let Some(secs) = self.generation_secs {
            parts.push(format!("{secs:.1}s"));
        }
        parts.join(" · ")
    }

    /// The frame rate the clip plays at: the server's, else the Studio's 24.
    #[must_use]
    pub fn rate(&self) -> f32 {
        self.frame_rate.unwrap_or(24.0)
    }
}

/// A clip the server rendered and kept, with what it noted of it.
#[derive(Debug, Clone, PartialEq)]
pub struct VideoEntry {
    /// The history line.
    pub entry: HistoryEntry,
    /// What the server wrote down with it.
    pub meta: VideoMeta,
    /// Written from what was asked before the server listed it: replaced by
    /// the server's own line, kept while the server has none.
    pub provisional: bool,
}

impl VideoEntry {
    /// The entry, with its metadata read.
    #[must_use]
    pub fn new(entry: HistoryEntry) -> Self {
        Self {
            meta: VideoMeta::of(&entry.metadata),
            entry,
            provisional: false,
        }
    }

    /// A clip the server just made, known from what was asked of it until
    /// the server lists it.
    #[must_use]
    pub fn pending(entry: HistoryEntry) -> Self {
        Self {
            provisional: true,
            ..Self::new(entry)
        }
    }

    /// The artifact's id.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.entry.id
    }

    /// The URL the player takes.
    #[must_use]
    pub fn url(&self) -> String {
        artifact_url(&self.entry.id)
    }

    /// What it shows: its prompt, else its title.
    #[must_use]
    pub fn shows(&self) -> &str {
        self.meta.prompt.as_deref().unwrap_or(&self.entry.title)
    }

    /// The file name it is saved under (the web Studio's): its family's
    /// name, then the start of its id.
    #[must_use]
    pub fn file_name(&self) -> String {
        let start = self.entry.id.get(..8).unwrap_or(&self.entry.id);
        let family = if self.meta.is_wan() { "wan" } else { "ltx" };
        format!("{family}-{start}.mp4")
    }

    /// How long ago it was made.
    #[must_use]
    pub fn age(&self) -> String {
        time_ago(self.entry.created_at_unix_s)
    }

    /// The line a gallery row leads with: `{size} · {frames}f · {secs}s`,
    /// `MP4` while the size is unknown, as the web Studio's.
    #[must_use]
    pub fn headline(&self) -> String {
        let mut parts = vec![self.meta.size().unwrap_or_else(|| "MP4".to_owned())];
        let length = self.meta.length();
        if !length.is_empty() {
            parts.push(length);
        }
        parts.join(" · ")
    }
}

/// What a `Wan 2.2` model is served with until the page is given numbers of
/// its own: the distilled `A14B` `LoRA` wants few steps and no guidance at
/// 16 fps; the `5B` runs its standard steps and guidance at 24.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WanDefaults {
    /// Its denoising steps.
    pub steps: usize,
    /// Its classifier-free guidance.
    pub guidance: f32,
    /// Its frame rate, in Hz.
    pub frame_rate: usize,
}

impl WanDefaults {
    /// The `A14B`'s distilled-`LoRA` numbers: few steps and no guidance at
    /// 16 fps.
    pub const A14B: Self = Self {
        steps: 8,
        guidance: 1.0,
        frame_rate: 16,
    };

    /// The `5B`'s numbers: its standard steps and guidance at 24 fps.
    pub const TI2V_5B: Self = Self {
        steps: 20,
        guidance: 5.0,
        frame_rate: 24,
    };

    /// The defaults of `model`: the `5B`'s, or the `A14B`'s for any other
    /// model, and for none listed.
    #[must_use]
    pub fn of(model: Option<&VideoModel>) -> Self {
        match model {
            Some(model) if model.is_wan() && model.is_5b() => Self::TI2V_5B,
            _ => Self::A14B,
        }
    }

    /// The frame rate in Hz.
    #[must_use]
    pub fn fps(self) -> f32 {
        #[allow(clippy::cast_precision_loss)] // 16 or 24 Hz
        {
            self.frame_rate as f32
        }
    }
}

/// What a `Wan 2.2` clip is asked with, beyond the words, the seed and a
/// first frame.
#[derive(Debug, Clone, PartialEq)]
pub struct WanSettings {
    /// Its width in pixels, as set.
    pub width: String,
    /// Its height in pixels, as set.
    pub height: String,
    /// How many frames, as set.
    pub num_frames: String,
    /// Frames per second, as set: the model's own while none is.
    pub frame_rate: Option<String>,
    /// Denoising steps, as set: the model's own while none are.
    pub steps: Option<String>,
    /// Classifier-free guidance, as set: the model's own while none is.
    pub guidance: Option<String>,
    /// `FlowMatch` timestep shift, as typed.
    pub shift: String,
    /// What to keep out of the clip, as typed.
    pub negative_prompt: String,
    /// Whether the negative prompt's field shows.
    pub show_negative: bool,
}

impl Default for WanSettings {
    fn default() -> Self {
        Self {
            width: "768".to_owned(),
            height: "512".to_owned(),
            num_frames: "65".to_owned(),
            frame_rate: None,
            steps: None,
            guidance: None,
            shift: "5.0".to_owned(),
            negative_prompt: String::new(),
            show_negative: false,
        }
    }
}

impl WanSettings {
    /// The size chosen, as `(width, height)`: `768` or `512` for a dimension
    /// that is not a whole number.
    #[must_use]
    pub fn size(&self) -> (usize, usize) {
        (whole_or(&self.width, 768), whole_or(&self.height, 512))
    }

    /// The frames a clip is made of, as typed (65 when not a whole number).
    #[must_use]
    pub fn frames(&self) -> usize {
        whole_or(&self.num_frames, 65)
    }

    /// The clip's frame rate, as typed: the model's own while none was
    /// typed, and `defaults` when it is not a positive number either.
    #[must_use]
    pub fn fps(&self, defaults: WanDefaults) -> f32 {
        self.frame_rate.as_deref().map_or_else(
            || defaults.fps(),
            |typed| positive_or(typed, defaults.fps()),
        )
    }

    /// The frame rate as its choice shows it: what was chosen, else the
    /// model's own.
    #[must_use]
    pub fn rate_text(&self, defaults: WanDefaults) -> String {
        self.frame_rate
            .clone()
            .unwrap_or_else(|| defaults.frame_rate.to_string())
    }

    /// The denoising steps, as typed: the model's own while none was typed,
    /// and `defaults` when it is not a whole number either.
    #[must_use]
    pub fn steps(&self, defaults: WanDefaults) -> usize {
        self.steps
            .as_deref()
            .map_or(defaults.steps, |typed| whole_or(typed, defaults.steps))
    }

    /// The denoising steps as their choice shows them: what was chosen, else
    /// the model's own.
    #[must_use]
    pub fn steps_text(&self, defaults: WanDefaults) -> String {
        self.steps
            .clone()
            .unwrap_or_else(|| defaults.steps.to_string())
    }

    /// Classifier-free guidance, as typed: the model's own while none was
    /// typed; at least `1.0` otherwise, as the web Studio's field keeps it
    /// (`1.0` when it is not a number).
    #[must_use]
    pub fn guidance(&self, defaults: WanDefaults) -> f32 {
        self.guidance
            .as_deref()
            .map_or(defaults.guidance, |typed| decimal_or(typed, 1.0).max(1.0))
    }

    /// The guidance as its field shows it: what was typed, else the model's
    /// own.
    #[must_use]
    pub fn guidance_text(&self, defaults: WanDefaults) -> String {
        self.guidance
            .clone()
            .unwrap_or_else(|| format!("{:.1}", defaults.guidance))
    }

    /// `FlowMatch` timestep shift, as typed: at least `0.5`, as the web
    /// Studio's field keeps it, and `5.0` when it is zero or not a number.
    #[must_use]
    pub fn shift(&self) -> f32 {
        match decimal(&self.shift) {
            Some(value) if value != 0.0 => value.max(0.5),
            _ => 5.0,
        }
    }

    /// What to keep out of the clip, once it says something.
    #[must_use]
    pub fn negative_prompt(&self) -> Option<String> {
        let trimmed = self.negative_prompt.trim();
        (!trimmed.is_empty()).then(|| trimmed.to_owned())
    }

    /// What the server is asked for, as the web Studio's page sends it.
    #[must_use]
    pub fn video(&self, defaults: WanDefaults) -> WanVideo {
        let (width, height) = self.size();
        WanVideo {
            width,
            height,
            num_frames: self.frames(),
            frame_rate: self.fps(defaults),
            steps: self.steps(defaults),
            guidance_scale: self.guidance(defaults),
            shift: self.shift(),
            negative_prompt: self.negative_prompt(),
        }
    }

    /// `{width}×{height} · {frames}f ({secs}s) · {steps} steps · {I2V | T2V}`:
    /// what the clip will be, as the web's Final Output box says of it.
    #[must_use]
    pub fn summary(&self, first_frame: bool, defaults: WanDefaults) -> String {
        let (width, height) = self.size();
        let frames = self.frames();
        #[allow(clippy::cast_precision_loss)] // a short clip's frames
        let seconds = frames as f32 / self.fps(defaults);
        format!(
            "{width}×{height} · {frames}f ({seconds:.1}s) · {} steps · {}",
            self.steps(defaults),
            if first_frame { "I2V" } else { "T2V" }
        )
    }
}

/// The Video page.
#[allow(clippy::struct_excessive_bools)] // a form of switches: the switches themselves
#[derive(Debug, Clone, PartialEq)]
pub struct VideoState {
    /// What the clip shows, in words.
    pub prompt: String,
    /// How big and how many steps.
    pub quality: VideoQuality,
    /// The Stage-1 size chosen (its index into [`SIZE_PRESETS`]).
    pub size: usize,
    /// How many frames, as typed.
    pub num_frames: String,
    /// Frames per second, as typed.
    pub frame_rate: String,
    /// A seed, as typed.
    pub seed: String,
    /// Whether the second stage runs separately.
    pub two_stage: bool,
    /// Whether the second stage uses fewer steps.
    pub fast_stage2: bool,
    /// How many tokens of the prompt the model reads, as typed.
    pub text_context_len: String,
    /// Whether the clip carries sound.
    pub enable_audio: bool,
    /// The first frame to start from (image-to-video).
    pub first_frame: Option<PickedFrame>,
    /// The last frame to end at.
    pub last_frame: Option<PickedFrame>,
    /// Anchors both ends to the first frame, for a seamless loop.
    pub loop_image: bool,
    /// The job rendering the clip, while one is.
    pub job: Option<JobRecord>,
    /// Why the last attempt failed.
    pub error: Option<String>,
    /// The clips the server kept, newest first.
    pub history: Vec<VideoEntry>,
    /// The clip shown, by artifact id: the newest when none was chosen.
    pub selected: Option<String>,
    /// The file the clip shown plays from, once fetched: the platform's
    /// player cannot stream it from the server, which answers no byte ranges.
    pub fetched: Option<(String, String)>,
    /// The model a clip is asked of, by id: the first the server lists while
    /// none was chosen.
    pub model: String,
    /// What a `Wan 2.2` clip is asked with.
    pub wan: WanSettings,
}

impl Default for VideoState {
    fn default() -> Self {
        Self {
            prompt: PROMPT_PRESETS[0].1.to_owned(),
            quality: VideoQuality::default(),
            size: 0,
            num_frames: "49".to_owned(),
            frame_rate: "24".to_owned(),
            seed: "42".to_owned(),
            two_stage: true,
            fast_stage2: true,
            text_context_len: "256".to_owned(),
            enable_audio: true,
            first_frame: None,
            last_frame: None,
            loop_image: false,
            job: None,
            error: None,
            history: Vec::new(),
            selected: None,
            fetched: None,
            model: String::new(),
            wan: WanSettings::default(),
        }
    }
}

impl VideoState {
    /// Whether a clip is being rendered.
    #[must_use]
    pub fn busy(&self) -> bool {
        self.job
            .as_ref()
            .is_some_and(|job| !job.state.is_terminal())
    }

    /// The Stage-1 size chosen, as `(width, height)`.
    #[must_use]
    pub fn stage1_size(&self) -> (usize, usize) {
        SIZE_PRESETS
            .get(self.size)
            .map_or((384, 256), |(_, width, height)| (*width, *height))
    }

    /// The frame size the clip ends at: twice each way with the second stage.
    #[must_use]
    pub fn final_size(&self) -> (usize, usize) {
        let (width, height) = self.stage1_size();
        if self.two_stage {
            (width * 2, height * 2)
        } else {
            (width, height)
        }
    }

    /// The frames a clip is made of, as typed (49 when not a whole number).
    #[must_use]
    pub fn frames(&self) -> usize {
        whole_or(&self.num_frames, 49)
    }

    /// The clip's frame rate, as typed (24 when not a number or not positive).
    #[must_use]
    pub fn fps(&self) -> f32 {
        positive_or(&self.frame_rate, 24.0)
    }

    /// The clip's seed, as typed: 0 when blank or not a whole number of 0 or
    /// more, as the web Studio's field makes of what is typed into it.
    #[must_use]
    pub fn seed(&self) -> u64 {
        parse_seed(&self.seed).unwrap_or(0)
    }

    /// The clip shown: the one chosen, else the newest.
    #[must_use]
    pub fn shown(&self) -> Option<&VideoEntry> {
        self.selected
            .as_deref()
            .and_then(|id| self.history.iter().find(|entry| entry.id() == id))
            .or_else(|| self.history.first())
    }

    /// Where the clip shown plays from, with its id: the file it was fetched
    /// to, else the server's artifact.
    #[must_use]
    pub fn play_source(&self) -> Option<(String, String)> {
        let clip = self.shown()?;
        let id = clip.id().to_owned();
        let url = match &self.fetched {
            Some((fetched, file)) if *fetched == id => file.clone(),
            _ => clip.url(),
        };
        Some((id, url))
    }

    /// The summary under the knobs: the final size, the frames and their
    /// duration, the stages and the context, as the web Studio's pill.
    #[must_use]
    pub fn summary(&self) -> String {
        let (width, height) = self.final_size();
        let frames = self.frames();
        let stage = if !self.two_stage {
            "1-stage"
        } else if self.fast_stage2 {
            "2-step S2"
        } else {
            "3-step S2"
        };
        #[allow(clippy::cast_precision_loss)] // a frame count of a short clip
        let seconds = frames as f32 / self.fps();
        format!(
            "{width}×{height} · {frames}f ({seconds:.1}s) · {stage} · ctx {}",
            self.text_context_len.trim()
        )
    }

    /// What `LTX-2.5` is asked for, as the web Studio's page sends it.
    #[must_use]
    pub fn ltx_video(&self) -> LtxVideo {
        let (stage1_width, stage1_height) = self.stage1_size();
        LtxVideo {
            quality: self.quality,
            stage1_width: Some(stage1_width),
            stage1_height: Some(stage1_height),
            num_frames: self.frames(),
            frame_rate: self.fps(),
            two_stage: Some(self.two_stage),
            fast_stage2: Some(self.fast_stage2),
            text_context_len: self.text_context_len.trim().parse().ok(),
            enable_audio: self.enable_audio,
            last_image: self.last_frame.as_ref().map(|frame| frame.data_url.clone()),
            loop_image: self.loop_image.then_some(true),
        }
    }
}

/// A whole number as typed, else `fallback`.
fn whole_or(typed: &str, fallback: usize) -> usize {
    typed.trim().parse().unwrap_or(fallback)
}

/// A finite decimal number as typed, when it is one.
fn decimal(typed: &str) -> Option<f32> {
    typed
        .trim()
        .parse::<f32>()
        .ok()
        .filter(|number: &f32| number.is_finite())
}

/// A finite decimal number as typed, else `fallback`.
fn decimal_or(typed: &str, fallback: f32) -> f32 {
    decimal(typed).unwrap_or(fallback)
}

/// A finite, positive decimal number as typed, else `fallback`.
fn positive_or(typed: &str, fallback: f32) -> f32 {
    decimal(typed)
        .filter(|rate: &f32| *rate > 0.0)
        .unwrap_or(fallback)
}

/// The seed a field holds, when it is a whole number of 0 or more.
#[must_use]
pub fn parse_seed(typed: &str) -> Option<u64> {
    typed.trim().parse().ok()
}

/// The Video page's state.
#[must_use]
pub fn video() -> Signal<VideoState> {
    global()
}

/// Changes the state with `change`.
pub fn update(change: impl FnOnce(&mut VideoState) + 'static) {
    video().update(|state| change(state));
}

/// Reads the clips the server kept, when the page opens.
pub fn load() {
    runner::root_spawn(load_history());
}

/// Picks a quality: its Stage-1 size, stages and context come with it, as
/// the web Studio's presets do.
pub fn pick_quality(quality: VideoQuality) {
    update(move |state| {
        state.quality = quality;
        let (size, two_stage, fast_stage2, context) = match quality {
            VideoQuality::Draft => (0, false, true, 256),
            VideoQuality::Balanced => (0, true, true, 256),
            VideoQuality::Cinema => (1, true, false, 1024),
        };
        state.size = size;
        state.two_stage = two_stage;
        state.fast_stage2 = fast_stage2;
        state.text_context_len = context.to_string();
    });
}

/// Rolls another seed, as the web Studio's die does: any number below a
/// million.
pub fn randomize_seed() {
    update(move |state| state.seed = super::chance::below(1_000_000).to_string());
}

/// Which of the three stages a job is on (`0..=2`) — the asked model's, as
/// [`stages`] names them — `3` once it is done, from the stage key the
/// server words it with.
#[must_use]
pub fn stage_phase(job: &JobRecord) -> usize {
    let stage = job.stage_key().to_ascii_lowercase();
    if job.state == JobState::Completed || stage.contains("done") || stage == "completed" {
        return 3;
    }
    if ["stage_c", "decode", "mux", "vae"]
        .iter()
        .any(|key| stage.contains(key))
    {
        return 2;
    }
    if ["stage_b", "dit", "denois", "upscale"]
        .iter()
        .any(|key| stage.contains(key))
    {
        return 1;
    }
    0
}

/// Picks the first frame of the clip, or of its loop.
pub fn pick_first_frame() {
    pick_frame(true);
}

/// Picks the last frame of the clip.
pub fn pick_last_frame() {
    pick_frame(false);
}

/// The most a first or last frame may hold, as the web Studio allows.
const FRAME_LIMIT_BYTES: u64 = 12 * 1024 * 1024;

fn pick_frame(first: bool) {
    runner::root_spawn(async move {
        // As the web's input takes: PNG, JPEG and WebP.
        let Some(path) = ask_for_file(
            "video frame",
            FileFilter::new("Images", ["png", "jpg", "jpeg", "webp"]),
        )
        .await
        else {
            return;
        };
        // As the web Studio's: a frame over 12 MiB is refused before it is
        // read, and one that cannot be read is said, not sent empty.
        let size = tokio::fs::metadata(&path)
            .await
            .map_or(0, |meta| meta.len());
        let frame_word = if first { "First" } else { "Last" };
        if size > FRAME_LIMIT_BYTES {
            update(move |state| {
                state.error = Some(format!("{frame_word}-frame image must be <= 12 MiB."));
            });
            return;
        }
        let Ok(bytes) = tokio::fs::read(&path).await else {
            update(|state| state.error = Some("Failed to read selected image file.".to_owned()));
            return;
        };
        let name = path.file_name().map_or_else(
            || "frame".to_owned(),
            |name| name.to_string_lossy().into_owned(),
        );
        let mime = image_mime(&name);
        let frame = PickedFrame {
            data_url: format!("data:{mime};base64,{}", base64(&bytes)),
            name,
        };
        update(move |state| {
            if first {
                state.first_frame = Some(frame);
            } else {
                state.last_frame = Some(frame);
            }
            // As the web's: a frame that was read takes the error away.
            state.error = None;
        });
    });
}

fn image_mime(name: &str) -> &'static str {
    let extension = std::path::Path::new(name)
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default();
    if extension.eq_ignore_ascii_case("png") {
        "image/png"
    } else if extension.eq_ignore_ascii_case("webp") {
        "image/webp"
    } else {
        "image/jpeg"
    }
}

/// A model the server lists with the `video` capability, as the web Studio's
/// chooser shows them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoModel {
    /// The id a request names (`ltx-2.5`, `wan-2.2-fp8`, `wan-2.2-5b`).
    pub id: String,
    /// Its family (`ltx`, `wan`).
    pub family: String,
    /// Where it is.
    pub state: ModelState,
}

impl VideoModel {
    /// Whether it is a `Wan 2.2` model: by its family, else by its id, as
    /// the web Studio tells them.
    #[must_use]
    pub fn is_wan(&self) -> bool {
        self.family == "wan" || is_wan_id(&self.id)
    }

    /// Whether it is the `TI2V-5B` model, by its id.
    #[must_use]
    pub fn is_5b(&self) -> bool {
        is_5b_id(&self.id)
    }

    /// How the chooser words it: `{id} ({state})`.
    #[must_use]
    pub fn option(&self) -> String {
        format!("{} ({})", self.id, self.state.label())
    }
}

/// Whether an id says `Wan`: it starts with `wan`.
fn is_wan_id(id: &str) -> bool {
    id.to_ascii_lowercase().starts_with("wan")
}

/// Whether an id says the `5B` model: it says `5b`.
fn is_5b_id(id: &str) -> bool {
    id.to_ascii_lowercase().contains("5b")
}

/// The models the server lists with the `video` capability, in its order.
#[must_use]
pub fn models() -> Vec<VideoModel> {
    crate::store::runtime().with(|runtime| {
        runtime
            .models
            .iter()
            .filter(|model| {
                model
                    .descriptor
                    .capabilities
                    .iter()
                    .any(|capability| capability == "video")
            })
            .map(|model| VideoModel {
                id: model.descriptor.id.clone(),
                family: model.descriptor.family.clone(),
                state: model.state,
            })
            .collect()
    })
}

/// The model a clip is asked of: the one chosen, else the first the server
/// lists; `None` while it lists none (the server then chooses, and the page
/// is `LTX-2.5`'s, as the web Studio's is).
#[must_use]
pub fn active_model() -> Option<VideoModel> {
    let chosen = video().with(|state| state.model.clone());
    let models = models();
    models
        .iter()
        .find(|model| model.id == chosen)
        .or_else(|| models.first())
        .cloned()
}

/// Picks the model a clip is asked of. A `Wan 2.2` model is asked with the
/// steps, the guidance and the frame rate of its own: numbers the page was
/// given are put back to them, as the web Studio's chooser does.
pub fn pick_model(id: &str) {
    let wan = models()
        .iter()
        .find(|model| model.id == id)
        .is_some_and(VideoModel::is_wan)
        || is_wan_id(id);
    let id = id.to_owned();
    update(move |state| {
        if wan {
            state.wan.steps = None;
            state.wan.guidance = None;
            state.wan.frame_rate = None;
        }
        state.model.clone_from(&id);
    });
}

/// The stages the strip names for a render of `model`: `Wan 2.2`'s (its
/// `5B` model's, or the `A14B`'s), else `LTX-2.5`'s.
#[must_use]
pub fn stages(model: Option<&VideoModel>) -> [&'static str; 3] {
    match model {
        Some(model) if model.is_wan() => {
            if model.is_5b() {
                WAN_STAGES_5B
            } else {
                WAN_STAGES_A14B
            }
        }
        _ => STAGES,
    }
}

/// The line under the knobs (the web's Final Output): `Wan 2.2`'s while a
/// Wan model is the one asked of, else `LTX-2.5`'s.
#[must_use]
pub fn summary() -> String {
    summary_of(&video().get(), active_model().as_ref())
}

/// [`summary`] of a state, with `model` the one asked of.
#[must_use]
pub fn summary_of(state: &VideoState, model: Option<&VideoModel>) -> String {
    match model {
        Some(model) if model.is_wan() => state
            .wan
            .summary(state.first_frame.is_some(), WanDefaults::of(Some(model))),
        _ => state.summary(),
    }
}

/// What the page asks for, as the web Studio's Generate sends it: `None`
/// while a clip is being rendered or the prompt says nothing.
#[must_use]
pub fn request_of(state: &VideoState, model: Option<&VideoModel>) -> Option<VideoRequest> {
    if state.busy() {
        return None;
    }
    let prompt = state.prompt.trim();
    if prompt.is_empty() {
        return None;
    }
    let engine = match model {
        Some(model) if model.is_wan() => {
            VideoEngine::Wan(state.wan.video(WanDefaults::of(Some(model))))
        }
        _ => VideoEngine::Ltx(state.ltx_video()),
    };
    Some(VideoRequest {
        model: model.map(|model| model.id.clone()),
        prompt: prompt.to_owned(),
        seed: state.seed(),
        image: state
            .first_frame
            .as_ref()
            .map(|frame| frame.data_url.clone()),
        engine,
    })
}

/// What a clip just asked for, for its line in the gallery until the
/// server's own entry arrives.
fn asked(request: &VideoRequest) -> serde_json::Value {
    match &request.engine {
        VideoEngine::Ltx(ltx) => serde_json::json!({
            "prompt": request.prompt,
            "numFrames": ltx.num_frames,
            "frameRate": ltx.frame_rate,
            "seed": request.seed,
            "twoStage": ltx.two_stage,
            "fastStage2": ltx.fast_stage2,
            "textContextLen": ltx.text_context_len,
            "enableAudio": ltx.enable_audio,
        }),
        VideoEngine::Wan(wan) => serde_json::json!({
            "modelFamily": "wan",
            "prompt": request.prompt,
            "width": wan.width,
            "height": wan.height,
            "numFrames": wan.num_frames,
            "frameRate": wan.frame_rate,
            "seed": request.seed,
            "steps": wan.steps,
            "guidanceScale": wan.guidance_scale,
            "enableAudio": false,
            "hasFirstFrame": request.image.is_some(),
        }),
    }
}

/// The size the clip asked for ends at, for its line until the server lists it.
fn final_size(request: &VideoRequest) -> (usize, usize) {
    match &request.engine {
        VideoEngine::Ltx(ltx) => {
            let (width, height) = (
                ltx.stage1_width.unwrap_or(384),
                ltx.stage1_height.unwrap_or(256),
            );
            if ltx.two_stage == Some(true) {
                (width * 2, height * 2)
            } else {
                (width, height)
            }
        }
        VideoEngine::Wan(wan) => (wan.width, wan.height),
    }
}

/// Starts rendering a clip with the model chosen; the job says how it goes.
/// `false` when there is nothing to show, or a clip is being rendered
/// already.
#[must_use]
pub fn generate() -> bool {
    let model = active_model();
    let Some(request) = video().with(|state| request_of(state, model.as_ref())) else {
        return false;
    };
    let (width, height) = final_size(&request);
    // What the clip will have been, for its line in the gallery until the
    // server's own entry arrives.
    let made = VideoEntry::pending(HistoryEntry {
        id: String::new(),
        capability: "video".to_owned(),
        model_id: String::new(),
        mime_type: "video/mp4".to_owned(),
        extension: "mp4".to_owned(),
        size_bytes: 0,
        title: request.prompt.chars().take(40).collect(),
        created_at_unix_s: unix_millis() / 1000,
        metadata: asked(&request),
    });
    update(|state| {
        state.error = None;
        state.job = None;
    });
    runner::root_spawn(async move {
        match media::create_video(&request).await {
            Ok(job) => {
                let id = job.id.clone();
                update(move |state| state.job = Some(job));
                let made = std::rc::Rc::new(made);
                runner::follow_reporting(
                    &id,
                    move |job| handle_job(&made, width, height, job),
                    move |error| update(move |state| state.error = Some(error)),
                );
            }
            Err(error) => update(move |state| state.error = Some(error.to_string())),
        }
    });
    true
}

fn handle_job(made: &VideoEntry, width: usize, height: usize, job: JobRecord) {
    if job.state == JobState::Completed
        && let Some(artifact_id) = job.artifact_id.clone()
    {
        let fresh =
            video().with(|state| state.history.iter().all(|entry| entry.id() != artifact_id));
        if fresh {
            // Shown at once from what was asked; the server's entry replaces it.
            let chosen = artifact_id.clone();
            let mut entry = made.clone();
            entry.entry.id.clone_from(&chosen);
            entry.entry.model_id.clone_from(&job.model_id);
            entry.meta.width = Some(width);
            entry.meta.height = Some(height);
            update(move |state| {
                state.history.insert(0, entry);
                state.selected = Some(chosen);
                state.error = None;
            });
        } else {
            let chosen = artifact_id.clone();
            update(move |state| {
                state.selected = Some(chosen);
                state.error = None;
            });
        }
        runner::root_spawn(async move {
            // The server's own line, with all it noted, in place of ours.
            if let Ok(entry) = api::speech::artifact_meta(&artifact_id).await {
                let entry = VideoEntry::new(entry);
                update(move |state| {
                    state.history.retain(|kept| kept.id() != entry.id());
                    state.history.insert(0, entry);
                });
            }
            load_history().await;
            update(move |state| state.selected = Some(artifact_id));
        });
    }
    // A clip that failed says why; one that was cancelled says nothing.
    if job.state == JobState::Failed {
        let error = job
            .error
            .clone()
            .unwrap_or_else(|| JOB_FAILED_MESSAGE.to_owned());
        update(move |state| state.error = Some(error));
    }
    update(move |state| state.job = Some(job));
}

/// Reads the clips the server kept, newest first; a chosen clip that is
/// gone is unchosen.
pub async fn load_history() {
    match api::speech::history("video", 40).await {
        Ok(entries) => update(move |state| {
            let mut history: Vec<VideoEntry> = entries.into_iter().map(VideoEntry::new).collect();
            // A clip made just now stays shown until the server lists it.
            let pending: Vec<VideoEntry> = state
                .history
                .drain(..)
                .filter(|entry| entry.provisional)
                .filter(|entry| !history.iter().any(|kept| kept.id() == entry.id()))
                .collect();
            history.extend(pending);
            state.history = history;
            if let Some(id) = &state.selected
                && !state.history.iter().any(|entry| entry.id() == id)
            {
                state.selected = None;
            }
        }),
        Err(error) => log::debug!("video history: {error}"),
    }
    fetch_shown();
}

/// Fetches the clip shown to a file the player can open, once for a clip;
/// until then, and if it cannot be had, the player is given the artifact.
pub fn fetch_shown() {
    let Some((id, url)) =
        video().with(|state| state.shown().map(|clip| (clip.id().to_owned(), clip.url())))
    else {
        return;
    };
    if video().with(|state| {
        state
            .fetched
            .as_ref()
            .is_some_and(|(fetched, _)| *fetched == id)
    }) {
        return;
    }
    runner::root_spawn(async move {
        match api::download::cached(&url).await {
            Ok(path) => update(move |state| {
                state.fetched = Some((id, format!("file://{}", path.display())));
            }),
            Err(error) => log::warn!("video {id}: could not be fetched to play: {error}"),
        }
    });
}

/// Reads the clips again (the gallery's Refresh).
pub fn refresh_history() {
    runner::root_spawn(load_history());
}

/// Shows a clip of the gallery.
pub fn select_entry(id: &str) {
    let id = id.to_owned();
    update(move |state| state.selected = Some(id));
    fetch_shown();
}

/// Deletes a clip of the gallery from the server, and reads them again.
pub fn delete_entry(id: &str) {
    let id = id.to_owned();
    runner::root_spawn(async move {
        match api::speech::delete_artifact(&id).await {
            Ok(()) => {
                update(move |state| {
                    state.history.retain(|entry| entry.id() != id);
                    if state.selected.as_deref() == Some(id.as_str()) {
                        state.selected = None;
                    }
                });
                load_history().await;
            }
            Err(error) => update(move |state| state.error = Some(error.to_string())),
        }
    });
}

/// Puts a clip's prompt, seed and what it was asked with back into the form,
/// to make it again (the web Studio's Reuse Seed): a `Wan 2.2` clip its
/// size, frames, steps and guidance; an `LTX-2.5` one its frames, sound,
/// stages and context.
pub fn reuse_entry(id: &str) {
    let Some(entry) =
        video().with(|state| state.history.iter().find(|entry| entry.id() == id).cloned())
    else {
        return;
    };
    update(move |state| {
        if let Some(prompt) = entry.meta.prompt.clone() {
            state.prompt = prompt;
        } else if !entry.entry.title.is_empty() {
            state.prompt.clone_from(&entry.entry.title);
        }
        if let Some(seed) = entry.meta.seed {
            state.seed = seed.to_string();
        }
        if entry.meta.is_wan() {
            if let Some(frames) = entry.meta.num_frames {
                state.wan.num_frames = frames.to_string();
            }
            if let Some(width) = entry.meta.width {
                state.wan.width = width.to_string();
            }
            if let Some(height) = entry.meta.height {
                state.wan.height = height.to_string();
            }
            if let Some(steps) = entry.meta.steps {
                state.wan.steps = Some(steps.to_string());
            }
            if let Some(guidance) = entry.meta.guidance_scale {
                state.wan.guidance = Some(guidance.to_string());
            }
        } else {
            if let Some(frames) = entry.meta.num_frames {
                state.num_frames = frames.to_string();
            }
            if let Some(audio) = entry.meta.enable_audio {
                state.enable_audio = audio;
            }
            if let Some(two_stage) = entry.meta.two_stage {
                state.two_stage = two_stage;
            }
            if let Some(fast_stage2) = entry.meta.fast_stage2 {
                state.fast_stage2 = fast_stage2;
            }
            if let Some(context) = entry.meta.text_context_len {
                state.text_context_len = context.to_string();
            }
        }
    });
}

/// Saves the clip shown where the user chooses.
pub fn save_shown() {
    let Some(clip) = video().with(|state| state.shown().cloned()) else {
        return;
    };
    runner::save_artifact(clip.id(), &clip.file_name(), "MP4", "mp4", |error| {
        update(move |state| state.error = Some(error));
    });
}

/// Cancels the clip being rendered.
pub fn cancel() {
    let job_id = video().with(|state| {
        state
            .job
            .as_ref()
            .filter(|job| !job.state.is_terminal())
            .map(|job| job.id.clone())
    });
    let Some(job_id) = job_id else {
        return;
    };
    runner::root_spawn(async move {
        if let Err(error) = api::client::cancel_job(&job_id).await {
            update(move |state| state.error = Some(error.to_string()));
        }
    });
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn running_job(stage: &str) -> JobRecord {
        serde_json::from_str(&format!(
            r#"{{"id":"j","capability":"video","modelId":"ltx-2.5","state":"running","progress":0.1,"stage":"{stage}"}}"#
        ))
        .unwrap()
    }

    #[test]
    fn test_should_read_the_type_of_a_picked_frame() {
        assert_eq!(image_mime("frame.PNG"), "image/png");
        assert_eq!(image_mime("still.jpg"), "image/jpeg");
        assert_eq!(image_mime("shot.webp"), "image/webp");
        assert_eq!(image_mime("noext"), "image/jpeg");
    }

    #[test]
    fn test_should_start_a_clip_with_the_defaults_of_the_page() {
        let state = VideoState::default();
        assert_eq!(state.quality, VideoQuality::Balanced);
        assert_eq!(state.num_frames, "49");
        assert_eq!(state.seed, "42");
        assert!(state.two_stage);
        assert!(state.fast_stage2);
        assert!(state.enable_audio);
        // The web Studio opens with the first prompt preset in the box.
        assert_eq!(state.prompt, PROMPT_PRESETS[0].1);
        assert_eq!(
            state.summary(),
            "768×512 · 49f (2.0s) · 2-step S2 · ctx 256"
        );
        assert!(!state.busy());
    }

    #[test]
    fn test_should_summarize_the_final_clip_from_the_stages() {
        let one_stage = VideoState {
            two_stage: false,
            ..VideoState::default()
        };
        assert_eq!(
            one_stage.summary(),
            "384×256 · 49f (2.0s) · 1-stage · ctx 256"
        );
        let mut state = VideoState {
            size: 1,
            fast_stage2: false,
            num_frames: "121".to_owned(),
            text_context_len: "1024".to_owned(),
            ..VideoState::default()
        };
        assert_eq!(
            state.summary(),
            "1536×1024 · 121f (5.0s) · 3-step S2 · ctx 1024"
        );
        state.frame_rate = "nonsense".to_owned();
        assert!(
            state.summary().contains("121f (5.0s)"),
            "24 fps when not a number"
        );
    }

    #[test]
    fn test_should_place_a_job_on_its_stage_from_the_stage_key() {
        assert_eq!(stage_phase(&running_job("loading ltx")), 0);
        assert_eq!(stage_phase(&running_job("stage_a_gemma")), 0);
        assert_eq!(stage_phase(&running_job("stage_b_upscale")), 1);
        assert_eq!(stage_phase(&running_job("stage_c_decode")), 2);
        assert_eq!(stage_phase(&running_job("stage_c_mux")), 2);
        let mut done = running_job("completed");
        done.state = JobState::Completed;
        assert_eq!(stage_phase(&done), 3);
    }

    #[test]
    fn test_should_place_a_job_on_the_stage_its_metadata_names() {
        // The server words the stage in the metadata; the stage field may
        // still say something broader, as the web Studio reads it.
        let job: JobRecord = serde_json::from_str(
            r#"{"id":"j","state":"running","progress":0.4,"stage":"running","metadata":{"stageKey":"stage_b_dit","message":"Sampling","elapsedSecs":3.5,"gpuAllocatedMib":2048}}"#,
        )
        .unwrap();
        assert_eq!(stage_phase(&job), 1);
        assert_eq!(job.stage_key(), "stage_b_dit");
        assert_eq!(job.message(), "Sampling");
        assert_eq!(job.elapsed_secs(), Some(3.5));
        assert_eq!(job.gpu_allocated_mib(), Some(2048.0));
    }

    #[test]
    fn test_should_read_the_seed_as_zero_when_it_is_blank_or_not_a_number() {
        assert_eq!(parse_seed("10"), Some(10));
        assert_eq!(parse_seed(" 42 "), Some(42));
        assert_eq!(parse_seed("0"), Some(0));
        assert_eq!(parse_seed(""), None);
        assert_eq!(parse_seed("   "), None);
        assert_eq!(parse_seed("abc"), None);
        assert_eq!(parse_seed("-3"), None);
        assert_eq!(parse_seed("3.7"), None);
        let state = VideoState {
            seed: String::new(),
            ..VideoState::default()
        };
        assert_eq!(state.seed(), 0);
    }

    #[test]
    fn test_should_lead_a_gallery_row_with_the_size_the_frames_and_the_time() {
        let told = VideoEntry::new(HistoryEntry {
            metadata: serde_json::json!({
                "width": 768,
                "height": 512,
                "numFrames": 49,
                "frameRate": null,
                "generationSecs": 31.4
            }),
            ..serde_json::from_str::<HistoryEntry>(
                r#"{"id":"a","capability":"video","mimeType":"video/mp4","extension":"mp4","sizeBytes":1,"title":"T","createdAtUnixS":1}"#
            )
            .unwrap()
        });
        assert_eq!(told.headline(), "768×512 · 49f · 31.4s");
        // A frame rate the server left out is the Studio's 24.
        assert_eq!(told.meta.rate(), 24.0);
        let bare = VideoEntry::new(HistoryEntry {
            metadata: serde_json::Value::Null,
            ..told.entry.clone()
        });
        assert_eq!(bare.headline(), "MP4");
        let no_size = VideoEntry::new(HistoryEntry {
            metadata: serde_json::json!({"numFrames": 25}),
            ..told.entry.clone()
        });
        assert_eq!(no_size.headline(), "MP4 · 25f");
    }

    #[test]
    fn test_should_read_a_kept_clip_from_its_history_line() {
        let entry = HistoryEntry {
            id: "bc00b32f-017a".to_owned(),
            capability: "video".to_owned(),
            model_id: "ltx-2.5".to_owned(),
            mime_type: "video/mp4".to_owned(),
            extension: "mp4".to_owned(),
            size_bytes: 2_000_000,
            title: "Neon Rain Alley…".to_owned(),
            created_at_unix_s: 1_000,
            metadata: serde_json::json!({
                "prompt": "Slow dolly shot",
                "width": 768,
                "height": 512,
                "numFrames": 49,
                "frameRate": 24.0,
                "seed": 10,
                "twoStage": true,
                "fastStage2": true,
                "textContextLen": 256,
                "enableAudio": false,
                "generationSecs": 31.4,
                "metal4Nax": true
            }),
        };
        let clip = VideoEntry::new(entry);
        assert_eq!(clip.id(), "bc00b32f-017a");
        // `url` reads the server address off the engine, which a unit test
        // has none of; the flows cover it.
        assert_eq!(clip.file_name(), "ltx-bc00b32f.mp4");
        assert_eq!(clip.shows(), "Slow dolly shot");
        assert_eq!(clip.meta.size().as_deref(), Some("768×512"));
        assert_eq!(clip.meta.seed, Some(10));
        assert_eq!(clip.meta.enable_audio, Some(false));
        assert_eq!(clip.meta.metal4_nax, Some(true));
        assert_eq!(clip.age(), time_ago(1_000));
        // A line without metadata is still a clip.
        let bare = VideoEntry::new(HistoryEntry {
            metadata: serde_json::Value::Null,
            ..clip.entry.clone()
        });
        assert_eq!(bare.shows(), "Neon Rain Alley…");
        assert_eq!(bare.meta.size(), None);
    }

    /// A `Wan 2.2` model as the runtime lists it.
    fn wan(id: &str) -> VideoModel {
        VideoModel {
            id: id.to_owned(),
            family: "wan".to_owned(),
            state: ModelState::Unloaded,
        }
    }

    #[test]
    fn test_should_tell_a_wan_model_by_its_family_or_its_id() {
        assert!(wan("moe").is_wan());
        assert!(wan("wan-2.2-5b").is_5b());
        assert!(!wan("wan-2.2-fp8").is_5b());
        // An id that says Wan is Wan whatever its family says, as the web
        // Studio's page reads it; `LTX-2.5` is neither.
        let by_id = VideoModel {
            family: String::new(),
            ..wan("wan-2.2-5b")
        };
        assert!(by_id.is_wan());
        let ltx = VideoModel {
            id: "ltx-2.5".to_owned(),
            family: "ltx".to_owned(),
            ..wan("")
        };
        assert!(!ltx.is_wan());
        assert_eq!(ltx.option(), "ltx-2.5 (unloaded)");
        assert_eq!(wan("wan-2.2-5b").option(), "wan-2.2-5b (unloaded)");
    }

    #[test]
    fn test_should_serve_each_wan_model_with_its_own_steps_guidance_and_rate() {
        // The distilled `A14B` LoRA's few steps and no guidance at 16 fps;
        // the `5B`'s standard steps and guidance at 24.
        let fp8 = wan("wan-2.2-fp8");
        let five = wan("wan-2.2-5b");
        let ltx = VideoModel {
            id: "ltx-2.5".to_owned(),
            family: "ltx".to_owned(),
            ..wan("")
        };
        assert_eq!(WanDefaults::of(Some(&fp8)), WanDefaults::A14B);
        assert_eq!(WanDefaults::of(Some(&five)), WanDefaults::TI2V_5B);
        assert_eq!(
            (WanDefaults::TI2V_5B.steps, WanDefaults::TI2V_5B.guidance),
            (20, 5.0)
        );
        assert_eq!(WanDefaults::TI2V_5B.fps(), 24.0);
        assert_eq!(
            (WanDefaults::A14B.steps, WanDefaults::A14B.guidance),
            (8, 1.0)
        );
        assert_eq!(WanDefaults::A14B.fps(), 16.0);
        // Another model, or none, gets the `A14B`'s.
        assert_eq!(WanDefaults::of(Some(&ltx)), WanDefaults::A14B);
        assert_eq!(WanDefaults::of(None), WanDefaults::A14B);
    }

    #[test]
    fn test_should_start_a_wan_clip_with_the_a14bs_defaults() {
        let settings = WanSettings::default();
        let a14b = WanDefaults::A14B;
        assert_eq!(settings.size(), (768, 512));
        assert_eq!(settings.frames(), 65);
        assert_eq!(settings.fps(a14b), 16.0);
        assert_eq!(settings.steps(a14b), 8);
        assert_eq!(settings.guidance(a14b), 1.0);
        assert_eq!(settings.shift(), 5.0);
        assert_eq!(settings.negative_prompt(), None);
        assert_eq!(
            settings.summary(false, a14b),
            "768×512 · 65f (4.1s) · 8 steps · T2V"
        );
        assert_eq!(
            settings.summary(true, a14b),
            "768×512 · 65f (4.1s) · 8 steps · I2V"
        );
        assert_eq!(
            settings.video(a14b),
            WanVideo {
                width: 768,
                height: 512,
                num_frames: 65,
                frame_rate: 16.0,
                steps: 8,
                guidance_scale: 1.0,
                shift: 5.0,
                negative_prompt: None,
            }
        );
        // Each Wan model's own line while it is the one asked of: the `A14B`
        // LoRA's few steps and no guidance, the `5B`'s standard ones.
        assert_eq!(
            summary_of(&VideoState::default(), Some(&wan("wan-2.2-fp8"))),
            "768×512 · 65f (4.1s) · 8 steps · T2V"
        );
        assert_eq!(
            summary_of(&VideoState::default(), Some(&wan("wan-2.2-5b"))),
            "768×512 · 65f (2.7s) · 20 steps · T2V"
        );
        assert_eq!(
            summary_of(
                &VideoState::default(),
                Some(&VideoModel {
                    id: "ltx-2.5".to_owned(),
                    family: "ltx".to_owned(),
                    ..wan("")
                })
            ),
            VideoState::default().summary()
        );
    }

    #[test]
    fn test_should_follow_the_models_own_numbers_until_the_page_is_given_some() {
        let settings = WanSettings::default();
        let five = WanDefaults::TI2V_5B;
        let a14b = WanDefaults::A14B;
        // Nothing typed: the model asked of decides.
        assert_eq!(
            (
                settings.steps(five),
                settings.guidance(five),
                settings.fps(five)
            ),
            (20, 5.0, 24.0)
        );
        assert_eq!(
            (
                settings.steps_text(five),
                settings.guidance_text(five),
                settings.rate_text(five)
            ),
            ("20".to_owned(), "5.0".to_owned(), "24".to_owned())
        );
        assert_eq!(
            (
                settings.steps_text(a14b),
                settings.guidance_text(a14b),
                settings.rate_text(a14b)
            ),
            ("8".to_owned(), "1.0".to_owned(), "16".to_owned())
        );
        // What the page is given holds, whatever model is asked of.
        let typed = WanSettings {
            steps: Some("30".to_owned()),
            guidance: Some("3.5".to_owned()),
            frame_rate: Some("16".to_owned()),
            ..WanSettings::default()
        };
        assert_eq!(
            (typed.steps(five), typed.guidance(five), typed.fps(five)),
            (30, 3.5, 16.0)
        );
        assert_eq!(
            (typed.steps_text(five), typed.guidance_text(five)),
            ("30".to_owned(), "3.5".to_owned())
        );
        assert_eq!(typed.rate_text(five), "16");
    }

    #[test]
    fn test_should_keep_the_guidance_and_the_shift_above_the_webs_floors() {
        let a14b = WanDefaults::A14B;
        let typed = |guidance: &str, shift: &str| WanSettings {
            guidance: Some(guidance.to_owned()),
            shift: shift.to_owned(),
            ..WanSettings::default()
        };
        // Blank and not-a-number fields are `1.0` and `5.0`, as the web's
        // fields read them.
        assert_eq!(typed("", "").guidance(a14b), 1.0);
        assert_eq!(typed("abc", "abc").shift(), 5.0);
        // What is typed under the floors is raised to them; above, it stands.
        assert_eq!(typed("-2", "0.1").guidance(a14b), 1.0);
        assert_eq!(typed("0.5", "0.1").shift(), 0.5);
        assert_eq!(typed("3.5", "8").guidance(a14b), 3.5);
        assert_eq!(typed("3.5", "8").shift(), 8.0);
        // A zero shift is the page's own, as the web's field reads a zero.
        assert_eq!(typed("3.5", "0").shift(), 5.0);
        // What a kept clip's numbers are put back as reads back as themselves.
        assert_eq!(typed("1", "5").guidance(a14b), 1.0);
        assert_eq!(typed("1", "5").shift(), 5.0);
        // Frames, steps and the rate fall back the same way.
        let odd = WanSettings {
            num_frames: "49".to_owned(),
            steps: Some("30".to_owned()),
            frame_rate: Some("24".to_owned()),
            ..WanSettings::default()
        };
        assert_eq!(
            (odd.frames(), odd.steps(a14b), odd.fps(a14b)),
            (49, 30, 24.0)
        );
        let blank = WanSettings {
            num_frames: String::new(),
            steps: Some("x".to_owned()),
            frame_rate: Some("-1".to_owned()),
            ..WanSettings::default()
        };
        assert_eq!(
            (blank.frames(), blank.steps(a14b), blank.fps(a14b)),
            (65, 8, 16.0)
        );
        // A negative prompt goes out trimmed, and not at all while blank.
        let written = WanSettings {
            negative_prompt: "  blurry, low quality \n".to_owned(),
            ..WanSettings::default()
        };
        assert_eq!(
            written.negative_prompt().as_deref(),
            Some("blurry, low quality")
        );
    }

    #[test]
    fn test_should_ask_a_wan_model_and_ltx_each_in_their_own_words() {
        let five = wan("wan-2.2-5b");
        let request = request_of(&VideoState::default(), Some(&five)).unwrap();
        assert_eq!(request.model.as_deref(), Some("wan-2.2-5b"));
        let VideoEngine::Wan(video) = &request.engine else {
            panic!("wanted a Wan clip: {:?}", request.engine)
        };
        assert_eq!(
            (video.width, video.height, video.num_frames),
            (768, 512, 65)
        );
        assert_eq!(
            (video.steps, video.guidance_scale, video.frame_rate),
            (20, 5.0, 24.0)
        );
        assert_eq!(asked(&request)["modelFamily"], "wan");
        assert_eq!(asked(&request)["steps"], 20);
        assert_eq!(final_size(&request), (768, 512));

        let request = request_of(&VideoState::default(), None).unwrap();
        assert_eq!(request.model, None);
        let VideoEngine::Ltx(video) = &request.engine else {
            panic!("wanted an LTX clip: {:?}", request.engine)
        };
        assert_eq!(video.quality, VideoQuality::Balanced);
        assert_eq!(final_size(&request), (768, 512));
        // The two stages double the Stage-1 size; one leaves it.
        let one_stage = VideoState {
            two_stage: false,
            ..VideoState::default()
        };
        assert_eq!(
            final_size(&request_of(&one_stage, None).unwrap()),
            (384, 256)
        );
        // A first frame to start from goes out with the clip, and the line
        // under the knobs says so.
        let framed = VideoState {
            first_frame: Some(PickedFrame {
                name: "frame.png".to_owned(),
                data_url: "data:image/png;base64,AA==".to_owned(),
            }),
            ..VideoState::default()
        };
        let request = request_of(&framed, Some(&five)).unwrap();
        assert_eq!(request.image.as_deref(), Some("data:image/png;base64,AA=="));
        assert_eq!(asked(&request)["hasFirstFrame"], true);
        assert!(summary_of(&framed, Some(&five)).ends_with(" · I2V"));
        // A blank prompt, or a clip rendering, asks for nothing.
        let blank = VideoState {
            prompt: "  ".to_owned(),
            ..VideoState::default()
        };
        assert!(request_of(&blank, Some(&five)).is_none());
        let busy = VideoState {
            job: Some(running_job("stage_a_umt5")),
            ..VideoState::default()
        };
        assert!(request_of(&busy, None).is_none());
    }

    #[test]
    fn test_should_name_the_stages_of_the_model_chosen() {
        assert_eq!(stages(Some(&wan("wan-2.2-fp8"))), WAN_STAGES_A14B);
        assert_eq!(stages(Some(&wan("wan-2.2-5b"))), WAN_STAGES_5B);
        let ltx = VideoModel {
            id: "ltx-2.5".to_owned(),
            family: "ltx".to_owned(),
            ..wan("")
        };
        assert_eq!(stages(Some(&ltx)), STAGES);
        assert_eq!(stages(None), STAGES);
        // The server's Wan stage keys land on their stages.
        assert_eq!(stage_phase(&running_job("stage_a_umt5")), 0);
        assert_eq!(stage_phase(&running_job("stage_b_dit")), 1);
        assert_eq!(stage_phase(&running_job("stage_c_vae")), 2);
    }

    #[test]
    fn test_should_read_a_wan_clip_from_its_history_line() {
        let entry = HistoryEntry {
            id: "0d9f4c11-52aa".to_owned(),
            model_id: "wan-2.2-5b".to_owned(),
            metadata: serde_json::json!({
                "modelFamily": "wan",
                "prompt": "A paper lantern",
                "width": 832,
                "height": 480,
                "numFrames": 49,
                "frameRate": 16.0,
                "steps": 30,
                "guidanceScale": 3.5,
                "seed": 77,
                "enableAudio": false,
                "hasFirstFrame": true,
                "generationSecs": 12.5
            }),
            ..serde_json::from_str::<HistoryEntry>(
                r#"{"id":"x","capability":"video","mimeType":"video/mp4","extension":"mp4","sizeBytes":1,"title":"T","createdAtUnixS":1}"#,
            )
            .unwrap()
        };
        let clip = VideoEntry::new(entry);
        assert!(clip.meta.is_wan());
        assert_eq!(clip.file_name(), "wan-0d9f4c11.mp4");
        assert_eq!(clip.meta.steps, Some(30));
        assert_eq!(clip.meta.guidance_scale, Some(3.5));
        assert_eq!(clip.meta.has_first_frame, Some(true));
        assert_eq!(clip.headline(), "832×480 · 49f · 12.5s");
        // A line that says no family is `LTX-2.5`'s, as its saved name says.
        let plain = VideoEntry::new(HistoryEntry {
            metadata: serde_json::json!({"numFrames": 25}),
            ..clip.entry.clone()
        });
        assert!(!plain.meta.is_wan());
        assert_eq!(plain.file_name(), "ltx-0d9f4c11.mp4");
    }
}
