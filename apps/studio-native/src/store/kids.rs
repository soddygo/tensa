//! Kids' episodes: a storyboard the model writes from a topic, and the
//! episode rendered from it.

use nsh_core::prelude::*;
use serde::Deserialize;

use crate::{
    api::{
        self,
        dto::{JobRecord, JobState},
        media::{self, KidsRenderRequest},
        speech::artifact_url,
    },
    store::media as runner,
};

/// The preset storyboards the Studio starts from (`assets/kids-presets.json`),
/// one per category.
const PRESETS_JSON: &str = include_str!("../../assets/kids-presets.json");

/// The preset storyboard of `category`, when there is one.
#[must_use]
pub fn preset(category: &str) -> Option<serde_json::Value> {
    let mut presets: serde_json::Value = serde_json::from_str(PRESETS_JSON).ok()?;
    presets.get_mut(category).map(serde_json::Value::take)
}

/// Loads the preset storyboard of `category` as the one to render or edit.
pub fn load_preset(category: &str) {
    let Some(storyboard) = preset(category) else {
        return;
    };
    let category = category.to_owned();
    update(move |state| {
        state.storyboard = Some(storyboard.clone());
        state.category.clone_from(&category);
        state.latest = None;
        state.job = None;
        state.error = None;
    });
}

/// The categories a storyboard may be of.
pub const CATEGORIES: [(&str, &str); 3] = [
    ("bedtimeStory", "Bedtime Story"),
    ("pictureBook", "2D Picture Book"),
    ("nurseryRhyme", "Nursery Rhyme"),
];

/// One scene of a storyboard, as the page shows it.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SceneView {
    /// Its title.
    pub title: String,
    /// What is said over it.
    pub narration: String,
    /// How long it is, in seconds.
    pub duration_secs: f64,
}

/// The storyboard, as the page shows it.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StoryboardView {
    /// The episode's title.
    pub title: String,
    /// What kind of story it is.
    pub category: String,
    /// Its language.
    pub language: String,
    /// The ages it is for.
    pub target_age: String,
    /// Its scenes.
    pub scenes: Vec<SceneView>,
}

impl StoryboardView {
    /// Reads the storyboard out of the model's JSON, leniently: a missing
    /// field is empty.
    #[must_use]
    pub fn of(value: &serde_json::Value) -> Self {
        serde_json::from_value(value.clone()).unwrap_or_default()
    }
}

/// An episode the server rendered and kept as an artifact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MadeEpisode {
    /// The artifact's id.
    pub artifact_id: String,
    /// The episode's title.
    pub title: String,
}

impl MadeEpisode {
    /// The URL the player takes.
    #[must_use]
    pub fn url(&self) -> String {
        artifact_url(&self.artifact_id)
    }
}

/// The Kids page.
#[derive(Debug, Clone, PartialEq)]
pub struct KidsState {
    /// What the episode is about.
    pub topic: String,
    /// What kind of story it is (`bedtimeStory`, `pictureBook`, `nurseryRhyme`).
    pub category: String,
    /// Its language.
    pub language: String,
    /// The ages it is for.
    pub age: String,
    /// Whether to render without the remote models.
    pub offline: bool,
    /// Whether the narration is burned into the picture.
    pub burn_subtitles: bool,
    /// Whether the storyboard is being written.
    pub writing: bool,
    /// The storyboard, once the model wrote it.
    pub storyboard: Option<serde_json::Value>,
    /// The job rendering the episode, while one is.
    pub job: Option<JobRecord>,
    /// Why the last attempt failed.
    pub error: Option<String>,
    /// The episode rendered last.
    pub latest: Option<MadeEpisode>,
}

impl Default for KidsState {
    fn default() -> Self {
        Self {
            topic: String::new(),
            category: "bedtimeStory".to_owned(),
            language: "en".to_owned(),
            age: "2-5".to_owned(),
            offline: true,
            burn_subtitles: true,
            writing: false,
            storyboard: None,
            job: None,
            error: None,
            latest: None,
        }
    }
}

impl KidsState {
    /// Whether the episode is being rendered.
    #[must_use]
    pub fn busy(&self) -> bool {
        self.job
            .as_ref()
            .is_some_and(|job| !job.state.is_terminal())
    }

    /// The storyboard as the page shows it.
    #[must_use]
    pub fn view(&self) -> Option<StoryboardView> {
        self.storyboard.as_ref().map(StoryboardView::of)
    }
}

/// The Kids page's state.
#[must_use]
pub fn kids() -> Signal<KidsState> {
    global()
}

/// Changes the state with `change`.
pub fn update(change: impl FnOnce(&mut KidsState) + 'static) {
    kids().update(|state| change(state));
}

/// Asks the model for a storyboard about the topic typed; `false` when the
/// topic is blank or a storyboard is being written.
#[must_use]
pub fn write_storyboard() -> bool {
    let prepared = kids().with(|state| {
        if state.writing || state.busy() {
            return None;
        }
        let topic = state.topic.trim();
        if topic.is_empty() {
            return None;
        }
        Some((
            topic.to_owned(),
            state.category.clone(),
            state.language.clone(),
            state.age.clone(),
        ))
    });
    let Some((topic, category, language, age)) = prepared else {
        return false;
    };
    update(|state| {
        state.writing = true;
        state.error = None;
    });
    runner::root_spawn(async move {
        let schema = match media::kids_schema().await {
            Ok(schema) => schema,
            Err(error) => {
                update(move |state| {
                    state.writing = false;
                    state.error = Some(error.to_string());
                });
                return;
            }
        };
        match media::write_storyboard(&topic, &category, &language, &age, &schema).await {
            Ok(storyboard) => update(move |state| {
                state.writing = false;
                state.storyboard = Some(storyboard);
                state.latest = None;
                state.job = None;
            }),
            Err(error) => update(move |state| {
                state.writing = false;
                state.error = Some(error.to_string());
            }),
        }
    });
    true
}

/// Starts rendering the episode from the storyboard at hand; `false` when
/// there is none, or one renders already.
#[must_use]
pub fn render() -> bool {
    let prepared = kids().with(|state| {
        if state.busy() {
            return None;
        }
        let storyboard = state.storyboard.clone()?;
        Some(KidsRenderRequest {
            storyboard,
            width: 1280,
            height: 720,
            fps: 24.0,
            burn_subtitles: state.burn_subtitles,
            offline: state.offline,
            server_url: Some(crate::store::config().with(|config| config.base_url.clone())),
        })
    });
    let Some(request) = prepared else {
        return false;
    };
    let title = kids().with(|state| {
        state
            .view()
            .map_or_else(|| "Episode".to_owned(), |view| view.title)
    });
    update(|state| {
        state.error = None;
        state.job = None;
    });
    runner::root_spawn(async move {
        match media::create_kids_render(&request).await {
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
        let fresh = kids().with(|state| {
            state
                .latest
                .as_ref()
                .is_none_or(|latest| latest.artifact_id != artifact_id)
        });
        if fresh {
            let title = title.to_owned();
            update(move |state| {
                state.latest = Some(MadeEpisode { artifact_id, title });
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

/// Saves the latest episode where the user chooses.
pub fn save_latest() {
    let Some(episode) = kids().with(|state| state.latest.clone()) else {
        return;
    };
    let file_name = format!("{}.mp4", runner::sanitize(&episode.title));
    runner::save_artifact(&episode.artifact_id, &file_name, "MP4", "mp4", |error| {
        update(move |state| state.error = Some(error));
    });
}

/// Cancels the episode being rendered.
pub fn cancel() {
    let job_id = kids().with(|state| {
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

    #[test]
    fn test_should_read_a_storyboard_leniently() {
        let value = serde_json::json!({
            "title": "Little Bear",
            "category": "bedtimeStory",
            "language": "en",
            "targetAge": "2-5",
            "scenes": [
                { "sceneId": "scene_01", "title": "Moonrise", "narration": "Goodnight.", "durationSecs": 4.0 },
                { "sceneId": "scene_02", "title": "Stars" }
            ]
        });
        let view = StoryboardView::of(&value);
        assert_eq!(view.title, "Little Bear");
        assert_eq!(view.target_age, "2-5");
        assert_eq!(view.scenes.len(), 2);
        assert_eq!(view.scenes[0].narration, "Goodnight.");
        assert_eq!(view.scenes[1].narration, "");
        assert_eq!(view.scenes[1].duration_secs, 0.0);
    }

    #[test]
    fn test_should_start_a_storyboard_for_bedtime() {
        let state = KidsState::default();
        assert_eq!(state.category, "bedtimeStory");
        assert_eq!(state.age, "2-5");
        assert!(state.offline);
        assert!(state.burn_subtitles);
        assert!(state.view().is_none());
    }
}

/// One field of a scene that is edited in place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SceneField {
    /// Its title.
    Title,
    /// What is said over it.
    Narration,
    /// What it shows, in words.
    VisualPrompt,
    /// How it renders.
    RenderMode,
    /// Its camera motion.
    Motion,
}

impl SceneField {
    /// The key it has in the storyboard's JSON.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            SceneField::Title => "title",
            SceneField::Narration => "narration",
            SceneField::VisualPrompt => "visualPrompt",
            SceneField::RenderMode => "renderMode",
            SceneField::Motion => "motion",
        }
    }
}

/// How a scene may render, as `(value, label)`.
pub const RENDER_MODES: [(&str, &str); 4] = [
    ("kenBurns", "2.5D Ken Burns"),
    ("ltxI2vLoop", "LTX I2V Loop"),
    ("ltxI2v", "LTX I2V"),
    ("ltxT2v", "LTX T2V"),
];

/// The camera motions a scene may have, as `(value, label)`.
pub const MOTIONS: [(&str, &str); 5] = [
    ("zoomIn", "Zoom In"),
    ("zoomOut", "Zoom Out"),
    ("panLeft", "Pan Left"),
    ("panRight", "Pan Right"),
    ("static", "Static"),
];

/// A scene's field, as the storyboard holds it (empty when it has none).
#[must_use]
pub fn scene_field(state: &KidsState, index: usize, field: SceneField) -> String {
    state
        .storyboard
        .as_ref()
        .and_then(|value| value.get("scenes"))
        .and_then(|scenes| scenes.get(index))
        .and_then(|scene| scene.get(field.key()))
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// Sets a scene's field in the storyboard.
pub fn edit_scene(index: usize, field: SceneField, value: String) {
    let key = field.key();
    update(move |state| {
        let scene = state
            .storyboard
            .as_mut()
            .and_then(|value| value.get_mut("scenes"))
            .and_then(serde_json::Value::as_array_mut)
            .and_then(|scenes| scenes.get_mut(index))
            .and_then(serde_json::Value::as_object_mut);
        if let Some(scene) = scene {
            scene.insert(key.to_owned(), serde_json::Value::String(value));
        }
    });
}

/// Adds a scene after the last: what the web Studio's Add Scene makes.
pub fn add_scene() {
    update(|state| {
        let Some(scenes) = state
            .storyboard
            .as_mut()
            .and_then(|value| value.get_mut("scenes"))
            .and_then(serde_json::Value::as_array_mut)
        else {
            return;
        };
        let count = scenes.len();
        scenes.push(serde_json::json!({
            "sceneId": format!("scene_{:02}", count + 1),
            "title": format!("Scene {}", count + 1),
            "visualPrompt": "warm watercolor picture book scene",
            "durationSecs": 4,
            "motion": "zoomIn",
            "renderMode": "kenBurns",
            "narration": "",
            "dialogues": [],
        }));
    });
}

/// Removes the scene at `index`: the last scene is never removed.
pub fn remove_scene(index: usize) {
    update(move |state| {
        let Some(scenes) = state
            .storyboard
            .as_mut()
            .and_then(|value| value.get_mut("scenes"))
            .and_then(serde_json::Value::as_array_mut)
        else {
            return;
        };
        if scenes.len() > 1 && index < scenes.len() {
            scenes.remove(index);
        }
    });
}

/// Sets a scene's length in seconds (`1..=60`).
pub fn edit_scene_duration(index: usize, secs: f64) {
    let secs = secs.clamp(1.0, 60.0);
    update(move |state| {
        let scene = state
            .storyboard
            .as_mut()
            .and_then(|value| value.get_mut("scenes"))
            .and_then(serde_json::Value::as_array_mut)
            .and_then(|scenes| scenes.get_mut(index))
            .and_then(serde_json::Value::as_object_mut);
        if let Some(scene) = scene {
            scene.insert("durationSecs".to_owned(), serde_json::json!(secs));
        }
    });
}
