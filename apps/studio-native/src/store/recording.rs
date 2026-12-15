//! The voice recording studio (LoRA): datasets of clips to say, recorded here
//! with the microphone, and exported for training the voice.

use std::{cell::RefCell, rc::Rc};

use nsh_core::prelude::*;

use crate::{
    api::speech::{self, base64},
    audio::recorder::Recorder,
    store::media as runner,
};

/// The deliveries a clip is said in, as `(value, label)`.
pub const STYLES: [(&str, &str); 4] = [
    ("natural", "Natural"),
    ("podcast", "Podcast"),
    ("energetic", "Energetic"),
    ("calm", "Calm"),
];

/// A word on what each delivery sounds like, as the web Studio's tip says.
pub const STYLE_TIPS: [(&str, &str); 4] = [
    (
        "natural",
        "Speak naturally at your everyday conversational pace and volume.",
    ),
    (
        "podcast",
        "Relaxed, clear tech-podcast delivery with natural emphasis on key terms.",
    ),
    (
        "energetic",
        "Upbeat, expressive demo narration with slightly brighter energy.",
    ),
    (
        "calm",
        "Unhurried, gentle storytelling tone with soft phrasing.",
    ),
];

/// The tip for `style`, and the natural one when it has none of its own.
#[must_use]
pub fn style_tip(style: &str) -> &'static str {
    STYLE_TIPS
        .iter()
        .find(|(value, _)| *value == style)
        .map_or(STYLE_TIPS[0].1, |(_, tip)| *tip)
}

/// The voice recording studio.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RecordingState {
    /// The datasets, by name.
    pub datasets: Vec<speech::DatasetSummary>,
    /// The dataset shown, with its clips.
    pub active: Option<speech::DatasetRecord>,
    /// The name typed for a new dataset.
    pub new_name: String,
    /// The text typed for new clips.
    pub new_text: String,
    /// The delivery new clips are said in (an id from [`STYLES`]).
    pub style: String,
    /// Why the last attempt failed.
    pub error: Option<String>,
    /// The clip the microphone is recording, when one is.
    pub recording_clip: Option<String>,
    /// Whether the microphone records.
    pub recording: bool,
    /// How loud the microphone is while it records, 0..1.
    pub level: f32,
    /// How long the recording has run, in milliseconds.
    pub elapsed_ms: u64,
    /// What exporting the dataset gave, once done.
    pub exported: Option<speech::DatasetExport>,
}

impl RecordingState {
    /// The active dataset's name, when one is shown.
    #[must_use]
    pub fn active_name(&self) -> Option<&str> {
        self.active.as_ref().map(|dataset| dataset.name.as_str())
    }
}

/// The recording studio's state.
#[must_use]
pub fn recording() -> Signal<RecordingState> {
    global()
}

/// Changes the state with `change`.
pub fn update(change: impl FnOnce(&mut RecordingState) + 'static) {
    recording().update(|state| change(state));
}

/// Opens the studio: reads the datasets.
pub fn load() {
    runner::root_spawn(async move { load_datasets().await });
}

/// Reads the datasets.
pub async fn load_datasets() {
    match speech::datasets().await {
        Ok(datasets) => update(move |state| state.datasets = datasets),
        Err(error) => update(move |state| state.error = Some(error.to_string())),
    }
}

/// Reads the active dataset again (its clips).
async fn reload_active() {
    let Some(name) = recording().with(|state| state.active_name().map(str::to_owned)) else {
        return;
    };
    match speech::dataset(&name).await {
        Ok(dataset) => update(move |state| state.active = Some(dataset)),
        Err(error) => update(move |state| state.error = Some(error.to_string())),
    }
}

/// Creates a dataset under the name typed and opens it.
#[must_use]
pub fn create() -> bool {
    let name = recording().with(|state| state.new_name.trim().to_owned());
    if name.is_empty() {
        return false;
    }
    runner::root_spawn(async move {
        match speech::create_dataset(&name, None).await {
            Ok(()) => {
                update(|state| {
                    state.new_name.clear();
                    state.error = None;
                });
                load_datasets().await;
                open(&name);
            }
            Err(error) => update(move |state| state.error = Some(error.to_string())),
        }
    });
    true
}

/// Opens a dataset: reads its clips.
pub fn open(name: &str) {
    let name = name.to_owned();
    runner::root_spawn(async move {
        match speech::dataset(&name).await {
            Ok(dataset) => update(move |state| {
                state.active = Some(dataset);
                state.exported = None;
                state.error = None;
            }),
            Err(error) => update(move |state| state.error = Some(error.to_string())),
        }
    });
}

/// Deletes a dataset (its clips go with it).
pub fn delete_dataset(name: &str) {
    let name = name.to_owned();
    runner::root_spawn(async move {
        match speech::delete_dataset(&name).await {
            Ok(()) => {
                update(move |state| {
                    if state.active_name() == Some(name.as_str()) {
                        state.active = None;
                    }
                });
                load_datasets().await;
            }
            Err(error) => update(move |state| state.error = Some(error.to_string())),
        }
    });
}

/// Adds clips for the text typed, in the delivery chosen, to the active
/// dataset.
#[must_use]
pub fn add_clips() -> bool {
    let prepared = recording().with(|state| {
        let name = state.active_name()?.to_owned();
        let text = state.new_text.trim().to_owned();
        if text.is_empty() {
            return None;
        }
        Some((name, state.style.clone(), text))
    });
    let Some((name, style, text)) = prepared else {
        return false;
    };
    runner::root_spawn(async move {
        match speech::add_dataset_clips(&name, &style, &text).await {
            Ok(()) => {
                update(|state| {
                    state.new_text.clear();
                    state.error = None;
                });
                reload_active().await;
                load_datasets().await;
            }
            Err(error) => update(move |state| state.error = Some(error.to_string())),
        }
    });
    true
}

/// Deletes a clip of the active dataset.
pub fn delete_clip(clip_id: &str) {
    let Some(name) = recording().with(|state| state.active_name().map(str::to_owned)) else {
        return;
    };
    let clip_id = clip_id.to_owned();
    runner::root_spawn(async move {
        match speech::delete_dataset_clip(&name, &clip_id).await {
            Ok(()) => {
                reload_active().await;
                load_datasets().await;
            }
            Err(error) => update(move |state| state.error = Some(error.to_string())),
        }
    });
}

/// The microphone while a clip is recorded.
#[derive(Debug, Default)]
struct Microphone(Rc<RefCell<Option<Recorder>>>);

/// Records the microphone for the clip `clip_id`; the level follows it.
pub fn start_recording(clip_id: &str) {
    if recording().with(|state| state.recording) {
        return;
    }
    let clip_id = clip_id.to_owned();
    runner::root_spawn(async move {
        let opened = super::off_thread(Recorder::start).await;
        match opened {
            Ok(recorder) => {
                global::<Microphone>().with(|microphone| microphone.0.replace(Some(recorder)));
                update(move |state| {
                    state.recording = true;
                    state.recording_clip = Some(clip_id);
                    state.elapsed_ms = 0;
                    state.level = 0.0;
                    state.error = None;
                });
                loop {
                    timer(std::time::Duration::from_millis(50)).await;
                    let live = global::<Microphone>().with(|microphone| {
                        microphone
                            .0
                            .borrow()
                            .as_ref()
                            .map(|recorder| (recorder.level(), recorder.elapsed()))
                    });
                    let Some((level, elapsed)) = live else {
                        break;
                    };
                    update(move |state| {
                        state.level = level;
                        state.elapsed_ms = u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX);
                    });
                }
                update(|state| state.recording = false);
            }
            Err(error) => update(move |state| state.error = Some(error)),
        }
    });
}

/// Stops the recording and saves it as the clip's audio.
pub fn stop_recording() {
    let Some(recorder) = global::<Microphone>().with(|microphone| microphone.0.borrow_mut().take())
    else {
        update(|state| state.recording = false);
        return;
    };
    let clip_id = recording().with(|state| state.recording_clip.clone());
    runner::root_spawn(async move {
        let stopped = super::off_thread(move || recorder.stop()).await;
        update(|state| {
            state.recording = false;
            state.recording_clip = None;
        });
        let clip = match stopped {
            Ok(clip) => clip,
            Err(error) => {
                update(move |state| state.error = Some(error));
                return;
            }
        };
        let Some(clip_id) = clip_id else {
            return;
        };
        let Some(name) = recording().with(|state| state.active_name().map(str::to_owned)) else {
            return;
        };
        let wav = base64(&clip.wav());
        match speech::save_clip_audio(&name, &clip_id, &wav).await {
            Ok(()) => {
                reload_active().await;
                load_datasets().await;
            }
            Err(error) => update(move |state| state.error = Some(error.to_string())),
        }
    });
}

/// Exports the active dataset for training.
pub fn export() {
    let Some(name) = recording().with(|state| state.active_name().map(str::to_owned)) else {
        return;
    };
    runner::root_spawn(async move {
        match speech::export_dataset(&name).await {
            Ok(summary) => update(move |state| state.exported = Some(summary)),
            Err(error) => update(move |state| state.error = Some(error.to_string())),
        }
    });
}
