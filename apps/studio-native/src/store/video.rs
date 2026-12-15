//! Video: the words and the quality of a clip, a first (or last) frame to
//! steer it, the job that renders it, and the MP4 it gives.

use nsh_core::{
    file_dialog::{FileFilter, OpenDialog},
    prelude::*,
};

use crate::{
    api::{
        self,
        dto::{JobRecord, JobState},
        media::{self, VideoQuality, VideoRequest},
        speech::{artifact_url, base64},
    },
    store::media as runner,
};

/// The frame counts the Studio offers: a clip of `frames` at 24 fps.
pub const FRAME_PRESETS: [(usize, &str); 5] = [
    (17, "17 (0.7 s)"),
    (25, "25 (1.0 s)"),
    (49, "49 (2.0 s)"),
    (97, "97 (4.0 s)"),
    (121, "121 (5.0 s)"),
];

/// The Stage-1 sizes the Studio offers, as `(label, width, height)`.
pub const SIZE_PRESETS: [(&str, usize, usize); 4] = [
    ("256×384 (Fast HD)", 384, 256),
    ("512×768 (Cinema)", 768, 512),
    ("768×512 (Portrait)", 512, 768),
    ("512×512 (Square)", 512, 512),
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
        "Macro shot of espresso pouring into a ceramic cup, crema swirling in golden light, soft \
         steam rising.",
    ),
    (
        "Stormy Lighthouse",
        "Stormy sea at dusk with a lighthouse beam sweeping over crashing waves, dramatic clouds.",
    ),
    (
        "Morning Bamboo",
        "Morning light filtering through a bamboo forest, a gentle breeze moving the leaves.",
    ),
    (
        "Orbital Sunrise",
        "Sunrise over the curve of the Earth seen from low orbit, thin blue atmosphere glowing.",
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

/// A clip the server rendered and kept as an artifact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MadeVideo {
    /// The artifact's id.
    pub artifact_id: String,
    /// What the clip shows (the prompt's start).
    pub title: String,
}

impl MadeVideo {
    /// The URL the player takes.
    #[must_use]
    pub fn url(&self) -> String {
        artifact_url(&self.artifact_id)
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
    /// How many characters of the prompt the model reads, as typed.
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
    /// The clip made last.
    pub latest: Option<MadeVideo>,
}

impl Default for VideoState {
    fn default() -> Self {
        Self {
            prompt: String::new(),
            quality: VideoQuality::default(),
            size: 0,
            num_frames: "49".to_owned(),
            frame_rate: "24".to_owned(),
            seed: "10".to_owned(),
            two_stage: true,
            fast_stage2: true,
            text_context_len: "256".to_owned(),
            enable_audio: true,
            first_frame: None,
            last_frame: None,
            loop_image: false,
            job: None,
            error: None,
            latest: None,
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

/// Picks the first frame of the clip, or of its loop.
pub fn pick_first_frame() {
    pick_frame(true);
}

/// Picks the last frame of the clip.
pub fn pick_last_frame() {
    pick_frame(false);
}

fn pick_frame(first: bool) {
    runner::root_spawn(async move {
        let filter = FileFilter::new("Images", ["png", "jpg", "jpeg", "webp", "bmp"]);
        let picked = pick_paths(OpenDialog::files().filter(filter)).await;
        let Some(path) = picked
            .unwrap_or_else(|error| {
                log::warn!("video frame: {error}");
                None
            })
            .and_then(|paths| paths.into_iter().next())
        else {
            return;
        };
        let bytes = tokio::fs::read(&path).await.unwrap_or_default();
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
    } else if extension.eq_ignore_ascii_case("bmp") {
        "image/bmp"
    } else {
        "image/jpeg"
    }
}

/// Starts rendering a clip; the job says how it goes. `false` when there is
/// nothing to show, or a clip is being rendered already.
#[must_use]
pub fn generate() -> bool {
    let request = video().with(|state| {
        if state.busy() {
            return None;
        }
        let prompt = state.prompt.trim();
        if prompt.is_empty() {
            return None;
        }
        Some(VideoRequest {
            prompt: prompt.to_owned(),
            quality: state.quality,
            stage1_width: SIZE_PRESETS.get(state.size).map(|(_, width, _)| *width),
            stage1_height: SIZE_PRESETS.get(state.size).map(|(_, _, height)| *height),
            num_frames: state.num_frames.trim().parse::<usize>().unwrap_or(49),
            frame_rate: state.frame_rate.trim().parse::<f32>().unwrap_or(24.0),
            seed: state.seed.trim().parse::<u64>().unwrap_or(10),
            two_stage: Some(state.two_stage),
            fast_stage2: Some(state.fast_stage2),
            text_context_len: state.text_context_len.trim().parse::<usize>().ok(),
            enable_audio: state.enable_audio,
            image: state
                .first_frame
                .as_ref()
                .map(|frame| frame.data_url.clone()),
            last_image: state
                .last_frame
                .as_ref()
                .map(|frame| frame.data_url.clone()),
            loop_image: state.loop_image.then_some(true),
        })
    });
    let Some(request) = request else {
        return false;
    };
    let title: String = request.prompt.chars().take(40).collect();
    update(|state| {
        state.error = None;
        state.job = None;
    });
    runner::root_spawn(async move {
        match media::create_video(&request).await {
            Ok(job) => {
                let id = job.id.clone();
                update(move |state| state.job = Some(job));
                runner::follow(&id, move |job| handle_job(&title, job));
            }
            Err(error) => update(move |state| state.error = Some(error.to_string())),
        }
    });
    true
}

fn handle_job(title: &str, job: JobRecord) {
    if job.state == JobState::Completed
        && let Some(artifact_id) = job.artifact_id.clone()
    {
        let fresh = video().with(|state| {
            state
                .latest
                .as_ref()
                .is_none_or(|latest| latest.artifact_id != artifact_id)
        });
        if fresh {
            let title = title.to_owned();
            update(move |state| {
                state.latest = Some(MadeVideo { artifact_id, title });
                state.error = None;
            });
        }
    }
    let error = job.error.clone();
    if job.state == JobState::Failed || job.state == JobState::Cancelled {
        update(move |state| state.error = error);
    }
    update(move |state| state.job = Some(job));
}

/// Saves the latest clip where the user chooses.
pub fn save_latest() {
    let Some(clip) = video().with(|state| state.latest.clone()) else {
        return;
    };
    let file_name = format!("{}.mp4", runner::sanitize(&clip.title));
    runner::save_artifact(&clip.artifact_id, &file_name, "MP4", "mp4", |error| {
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
    use super::*;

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
        assert!(state.two_stage);
        assert!(state.enable_audio);
        assert!(!state.busy());
    }
}
