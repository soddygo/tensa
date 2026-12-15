//! Music: the presets to start from, the words and the length of a song, the
//! job that makes it, the library of songs kept, and playing either.

use nsh_core::prelude::*;

use crate::{
    api::{
        self,
        dto::{JobRecord, JobState},
        media::{self, MusicMode, MusicPreset, MusicRequest, SavedSong, music_audio_url},
        speech::artifact_url,
    },
    audio::playback,
    store::media as runner,
};

/// A song the server made and kept as an artifact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MadeSong {
    /// The artifact's id.
    pub artifact_id: String,
    /// What it is (the prompt, or the preset's name).
    pub title: String,
}

impl MadeSong {
    /// The URL the player takes.
    #[must_use]
    pub fn url(&self) -> String {
        artifact_url(&self.artifact_id)
    }
}

/// The Music page.
#[derive(Debug, Clone, PartialEq)]
pub struct MusicState {
    /// What the song is about.
    pub prompt: String,
    /// The preset category shown, `None` for all.
    pub category: Option<String>,
    /// What the library is searched for.
    pub query: String,
    /// The preset chosen, by id.
    pub preset: Option<String>,
    /// The words, when singing.
    pub lyrics: String,
    /// Whether the song has words.
    pub with_lyrics: bool,
    /// How long the song is, in seconds.
    pub duration_secs: u16,
    /// Its tempo, as typed.
    pub bpm: String,
    /// A seed, as typed.
    pub seed: String,
    /// How the work is scheduled.
    pub mode: MusicMode,
    /// Whether the language model writes ABC notation too.
    pub use_abc: bool,
    /// The job making the song, while one is.
    pub job: Option<JobRecord>,
    /// Why the last attempt failed.
    pub error: Option<String>,
    /// The song made last.
    pub latest: Option<MadeSong>,
    /// The name the latest is kept under.
    pub title: String,
    /// Whether a song is being kept.
    pub saving: bool,
}

impl Default for MusicState {
    fn default() -> Self {
        Self {
            prompt: String::new(),
            category: None,
            query: String::new(),
            preset: None,
            lyrics: String::new(),
            with_lyrics: false,
            duration_secs: 30,
            bpm: String::new(),
            seed: String::new(),
            mode: MusicMode::Streamed,
            use_abc: false,
            job: None,
            error: None,
            latest: None,
            title: String::new(),
            saving: false,
        }
    }
}

impl MusicState {
    /// Whether a song is being made.
    #[must_use]
    pub fn busy(&self) -> bool {
        self.job
            .as_ref()
            .is_some_and(|job| !job.state.is_terminal())
    }
}

/// The Music page's state.
#[must_use]
pub fn music() -> Signal<MusicState> {
    global()
}

/// What the server offers to start from.
#[must_use]
pub fn presets() -> Signal<Vec<MusicPreset>> {
    global()
}

/// The songs the server keeps.
#[must_use]
pub fn library() -> Signal<Vec<SavedSong>> {
    global()
}

/// Changes the state with `change`.
pub fn update(change: impl FnOnce(&mut MusicState) + 'static) {
    music().update(|state| change(state));
}

/// Reads the presets and the library, when the page opens.
pub fn load() {
    runner::root_spawn(async move {
        load_presets().await;
        load_library().await;
    });
}

/// Reads the presets the server offers.
pub async fn load_presets() {
    match media::music_presets().await {
        Ok(list) => presets().set(list),
        Err(error) => log::debug!("music presets: {error}"),
    }
}

/// Reads the songs the server keeps.
pub async fn load_library() {
    match media::music_library().await {
        Ok(songs) => library().set(songs),
        Err(error) => log::debug!("music library: {error}"),
    }
}

/// Picks a preset to start from: its length and tempo come with it.
pub fn pick_preset(id: &str) {
    let id = id.to_owned();
    update(move |state| {
        if state.preset.as_deref() == Some(id.as_str()) {
            state.preset = None;
            return;
        }
        let preset = presets()
            .get_untracked()
            .into_iter()
            .find(|preset| preset.id == id);
        state.preset = Some(id);
        if let Some(preset) = preset {
            if preset.default_duration_secs > 0 {
                state.duration_secs = preset.default_duration_secs;
            }
            if preset.default_bpm > 0 {
                state.bpm = preset.default_bpm.to_string();
            }
            if state.prompt.trim().is_empty() {
                state.prompt.clone_from(&preset.caption);
            }
        }
    });
}

/// Picks a seed out of the clock, as the web Studio's die does.
pub fn randomize_seed() {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.subsec_nanos());
    update(move |state| state.seed = (nanos % 1_000_000).to_string());
}

/// Starts a song; the job says how it goes. `false` when there is nothing to
/// make it from, or one is being made already.
#[must_use]
pub fn generate() -> bool {
    let request = music().with(|state| {
        if state.busy() {
            return None;
        }
        let prompt = state.prompt.trim();
        if prompt.is_empty() && state.preset.is_none() {
            return None;
        }
        Some(MusicRequest {
            prompt: (!prompt.is_empty()).then(|| prompt.to_owned()),
            preset: state.preset.clone(),
            lyrics: if state.with_lyrics && !state.lyrics.trim().is_empty() {
                state.lyrics.trim().to_owned()
            } else {
                "[Instrumental]".to_owned()
            },
            duration_secs: state.duration_secs.clamp(4, 240),
            bpm: state
                .bpm
                .trim()
                .parse::<u16>()
                .ok()
                .filter(|bpm| (20..=300).contains(bpm)),
            seed: state.seed.trim().parse::<u64>().ok(),
            mode: state.mode,
            use_abc: state.use_abc,
        })
    });
    let Some(request) = request else {
        return false;
    };
    let title: String = music().with(|state| {
        let prompt = state.prompt.trim();
        if prompt.is_empty() {
            state.preset.as_ref().map_or_else(
                || "Untitled track".to_owned(),
                |id| {
                    presets()
                        .get_untracked()
                        .into_iter()
                        .find(|preset| &preset.id == id)
                        .map_or_else(|| id.clone(), |preset| preset.label)
                },
            )
        } else {
            prompt.chars().take(40).collect()
        }
    });
    let typed_title = title.clone();
    update(move |state| {
        state.error = None;
        state.job = None;
        state.title = typed_title;
    });
    runner::root_spawn(async move {
        match media::create_music(&request).await {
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

/// Takes a job's record into the page: the song plays the moment it is done.
fn handle_job(title: &str, job: JobRecord) {
    let mut made: Option<String> = None;
    if job.state == JobState::Completed
        && let Some(artifact_id) = job.artifact_id.clone()
    {
        let fresh = music().with(|state| {
            state
                .latest
                .as_ref()
                .is_none_or(|latest| latest.artifact_id != artifact_id)
        });
        if fresh {
            let name = music().with(|state| {
                let typed = state.title.trim();
                if typed.is_empty() {
                    title.to_owned()
                } else {
                    typed.to_owned()
                }
            });
            let listed = artifact_id.clone();
            update(move |state| {
                state.latest = Some(MadeSong {
                    artifact_id: listed,
                    title: name,
                });
                state.error = None;
            });
            made = Some(artifact_id);
        }
    }
    let error = job.error.clone();
    if job.state == JobState::Failed || job.state == JobState::Cancelled {
        update(move |state| state.error = error);
    }
    let done = job.state.is_terminal();
    update(move |state| state.job = Some(job));
    if let Some(artifact_id) = made {
        playback::play(&artifact_id, &artifact_url(&artifact_id), None);
    }
    if done {
        runner::root_spawn(async move { load_library().await });
    }
}

/// Cancels the song being made.
pub fn cancel() {
    let job_id = music().with(|state| {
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

/// Plays or stops the latest song.
pub fn toggle_latest() {
    let Some(song) = music().with(|state| state.latest.clone()) else {
        return;
    };
    playback::toggle(&song.artifact_id, &song.url());
}

/// Plays or stops a song of the library.
pub fn toggle_song(id: &str) {
    playback::toggle(id, &music_audio_url(id));
}

/// Keeps the latest song in the library under the name typed.
pub fn save_latest() {
    let Some(artifact_id) =
        music().with(|state| state.latest.as_ref().map(|song| song.artifact_id.clone()))
    else {
        return;
    };
    let title = music().with(|state| state.title.trim().to_owned());
    if title.is_empty() {
        update(|state| state.error = Some("Give the song a name to keep it under.".to_owned()));
        return;
    }
    let preset = music().with(|state| state.preset.clone());
    update(|state| {
        state.saving = true;
        state.error = None;
    });
    runner::root_spawn(async move {
        match media::save_music(&artifact_id, &title, preset.as_deref()).await {
            Ok(()) => {
                update(|state| state.saving = false);
                load_library().await;
            }
            Err(error) => update(move |state| {
                state.saving = false;
                state.error = Some(error.to_string());
            }),
        }
    });
}

/// Deletes a song from the library.
pub fn delete_song(id: &str) {
    let id = id.to_owned();
    runner::root_spawn(async move {
        match media::delete_music(&id).await {
            Ok(()) => load_library().await,
            Err(error) => update(move |state| state.error = Some(error.to_string())),
        }
    });
}

/// The categories the presets are grouped in, in their order of first
/// appearance.
#[must_use]
pub fn categories(list: &[MusicPreset]) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    for preset in list {
        if !preset.category.is_empty() && !seen.contains(&preset.category) {
            seen.push(preset.category.clone());
        }
    }
    seen
}

/// The presets the category filter lets through.
#[must_use]
pub fn visible_presets(list: &[MusicPreset], category: Option<&str>) -> Vec<MusicPreset> {
    list.iter()
        .filter(|preset| category.is_none_or(|category| preset.category == category))
        .cloned()
        .collect()
}

/// The songs the library's search lets through: `query` inside the title or
/// the caption, any case.
#[must_use]
pub fn visible_songs<'a>(songs: &'a [SavedSong], query: &str) -> Vec<&'a SavedSong> {
    let needle = query.trim().to_ascii_lowercase();
    songs
        .iter()
        .filter(|song| {
            needle.is_empty()
                || song.title.to_ascii_lowercase().contains(&needle)
                || song.caption.to_ascii_lowercase().contains(&needle)
        })
        .collect()
}

/// Copies the `tensa music` command that makes the song as the form says.
pub fn copy_command() {
    use std::fmt::Write as _;
    let command = music().with(|state| {
        let mut command = String::from("tensa music");
        let prompt = state.prompt.trim();
        if !prompt.is_empty() {
            let _ = write!(command, " \"{}\"", prompt.replace('"', "\\\""));
        }
        if let Some(preset) = &state.preset {
            let _ = write!(command, " --preset {preset}");
        }
        if state.with_lyrics && !state.lyrics.trim().is_empty() {
            let _ = write!(
                command,
                " --lyrics \"{}\"",
                state.lyrics.trim().replace('"', "\\\"")
            );
        }
        let _ = write!(command, " --duration {}", state.duration_secs);
        if let Ok(bpm) = state.bpm.trim().parse::<u16>() {
            let _ = write!(command, " --bpm {bpm}");
        }
        if let Ok(seed) = state.seed.trim().parse::<u64>() {
            let _ = write!(command, " --seed {seed}");
        }
        command.push_str(" -o song.wav");
        command
    });
    runner::root_spawn(async move {
        let _ = set_clipboard_text(command).await;
    });
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn test_should_tell_a_running_job_from_a_finished_one() {
        let running = MusicState {
            job: Some(JobRecord {
                id: "j-1".to_owned(),
                capability: "music".to_owned(),
                model_id: "ace-music".to_owned(),
                state: JobState::Running,
                progress: 0.5,
                stage: "sampling".to_owned(),
                artifact_id: None,
                error: None,
                created_at_unix_s: None,
            }),
            ..MusicState::default()
        };
        assert!(running.busy());
        let finished = MusicState {
            job: running.job.clone().map(|job| JobRecord {
                state: JobState::Completed,
                artifact_id: Some("art-1".to_owned()),
                ..job
            }),
            ..MusicState::default()
        };
        assert!(!finished.busy());
    }
}
