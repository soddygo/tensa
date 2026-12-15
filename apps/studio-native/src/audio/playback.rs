//! Playing a clip: one at a time, through NSH's `AudioPlayer`, with its state
//! and progress on signals the pages draw. Pausing stops the player; playing
//! again starts the clip over (or from where it was), as the server streams
//! the artifact and the player keeps nothing.

use std::{cell::RefCell, rc::Rc, time::Duration};

use nsh_core::{
    audio::{AudioEvent, PlayerSettings},
    prelude::*,
};
use tokio::sync::mpsc;

/// Where the player is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlaybackState {
    /// Nothing playing.
    #[default]
    Idle,
    /// Opening the clip.
    Loading,
    /// Playing.
    Playing,
    /// Played to the end.
    Ended,
    /// The clip could not be played.
    Failed,
}

impl PlaybackState {
    /// The word the page shows.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            PlaybackState::Idle | PlaybackState::Ended => "",
            PlaybackState::Loading => "loading…",
            PlaybackState::Playing => "playing",
            PlaybackState::Failed => "failed",
        }
    }
}

/// What the player is doing, for the pages.
#[derive(Debug, Clone, Copy)]
pub struct PlaybackView {
    /// The clip playing, by id.
    pub id: Signal<Option<String>>,
    /// Where it is.
    pub state: Signal<PlaybackState>,
    /// How far in, in milliseconds.
    pub position_ms: Signal<f64>,
    /// How long the clip is, in milliseconds, once known.
    pub duration_ms: Signal<Option<f64>>,
    /// Why it failed, when it did.
    pub error: Signal<Option<String>>,
}

#[derive(Default)]
struct View(Rc<RefCell<Option<PlaybackView>>>);

#[derive(Default)]
struct NowPlaying(Rc<RefCell<Option<Spawned<()>>>>);

/// A player the root's runner watches, as [`play`] hands it over.
struct Started {
    player: AudioPlayer,
    view: PlaybackView,
    id: String,
}

/// Where [`play`] hands a started player to the runner [`start_player`]
/// started.
#[derive(Default)]
struct Players(Rc<RefCell<Option<mpsc::UnboundedSender<Started>>>>);

/// The player's state, made on first use. Its signals belong to whoever
/// calls this first: the root does, so they live as long as the surface and a
/// page disposed and made again can keep reading them.
#[must_use]
pub fn view() -> PlaybackView {
    global::<View>().with(|view| {
        *view.0.borrow_mut().get_or_insert_with(|| PlaybackView {
            id: signal(None),
            state: signal(PlaybackState::Idle),
            position_ms: signal(0.0),
            duration_ms: signal(None),
            error: signal(None),
        })
    })
}

/// Watches the players the pages start, for as long as the root lives. A
/// player's task belongs to the root, not to the task that generated the clip
/// (which ends once the clip is listed, and would take the player with it).
/// The task ends with the owner that started it.
#[must_use]
pub fn start_player() -> Spawned<()> {
    let (tx, mut rx) = mpsc::unbounded_channel::<Started>();
    global::<Players>().with(|players| players.0.replace(Some(tx)));
    spawn(async move {
        while let Some(started) = rx.recv().await {
            let task = spawn(async move { watch(started).await });
            global::<NowPlaying>().with(|now| now.0.borrow_mut().replace(task));
        }
    })
}

/// Plays `url` as the clip `id`, from `from_ms` when given; what played
/// before stops.
pub fn play(id: &str, url: &str, from_ms: Option<f64>) {
    stop();
    // A remote clip is fetched to a file first: the platform player needs a
    // server that answers byte ranges, and the tensa server sends the whole
    // body to every artifact request. A file plays as it is.
    if url.starts_with("http://") || url.starts_with("https://") {
        let loading = view();
        loading.id.set(Some(id.to_owned()));
        loading.state.set(PlaybackState::Loading);
        loading.error.set(None);
        loading.position_ms.set(0.0);
        loading.duration_ms.set(None);
        let id = id.to_owned();
        let url = url.to_owned();
        crate::store::media::root_spawn(async move {
            match crate::api::download::cached(&url).await {
                Ok(path) => play(&id, &format!("file://{}", path.display()), from_ms),
                Err(error) => {
                    log::warn!("audio {id}: {error}");
                    loading.state.set(PlaybackState::Failed);
                    loading.error.set(Some(error.to_string()));
                }
            }
        });
        return;
    }
    let view = view();
    let player = audio_player(url, PlayerSettings::default());
    if let Some(from_ms) = from_ms.filter(|ms| *ms > 0.0) {
        player.seek(Duration::from_secs_f64(from_ms / 1000.0));
    }
    player.play();
    view.id.set(Some(id.to_owned()));
    view.state.set(PlaybackState::Loading);
    view.error.set(None);
    view.position_ms.set(0.0);
    view.duration_ms.set(None);
    let mut started = Some(Started {
        player,
        view,
        id: id.to_owned(),
    });
    let handed_over = global::<Players>().with(|players| {
        let sender = players.0.borrow();
        match (sender.as_ref(), started.take()) {
            (Some(tx), Some(started)) => tx.send(started).is_ok(),
            _ => false,
        }
    });
    if handed_over {
        return;
    }
    // No runner (a test that did not start one): watch the player from here.
    let task = spawn(async move {
        if let Some(started) = started {
            watch(started).await;
        }
    });
    global::<NowPlaying>().with(|now| now.0.borrow_mut().replace(task));
}

/// Follows a player's events into the view.
async fn watch(started: Started) {
    let Started {
        mut player,
        view,
        id,
    } = started;
    loop {
        match player.next().await {
            Some(AudioEvent::Loaded { duration, .. }) => {
                view.duration_ms.set(Some(duration.as_secs_f64() * 1000.0));
            }
            Some(AudioEvent::Load { duration }) => {
                view.duration_ms
                    .set(duration.map(|duration| duration.as_secs_f64() * 1000.0));
            }
            Some(AudioEvent::Progress {
                position,
                duration: Some(duration),
            }) => {
                view.position_ms.set(position.as_secs_f64() * 1000.0);
                view.duration_ms.set(Some(duration.as_secs_f64() * 1000.0));
            }
            Some(AudioEvent::Progress {
                position,
                duration: None,
            }) => {
                view.position_ms.set(position.as_secs_f64() * 1000.0);
            }
            Some(AudioEvent::Playing) => view.state.set(PlaybackState::Playing),
            Some(AudioEvent::Paused) => view.state.set(PlaybackState::Idle),
            Some(AudioEvent::Ended) => {
                view.state.set(PlaybackState::Ended);
                // At the end, not back at the start: the bar stays full.
                view.position_ms
                    .set(view.duration_ms.get_untracked().unwrap_or(0.0));
                break;
            }
            Some(AudioEvent::Failed { error, message }) => {
                log::warn!("audio {id}: {error:?}: {message}");
                view.state.set(PlaybackState::Failed);
                view.error.set(Some(message));
                break;
            }
            None => break,
            // Buffering, or an event a newer runtime adds, this one does not know.
            Some(AudioEvent::Buffer { .. } | _) => {}
        }
    }
}

/// Plays `url` as the clip `id`, or stops it when it is the one playing.
pub fn toggle(id: &str, url: &str) {
    let view = view();
    let playing = view.id.with(|current| current.as_deref() == Some(id));
    if playing {
        let was_playing = view.state.with(|state| *state == PlaybackState::Playing);
        if was_playing {
            stop();
        } else {
            play(id, url, Some(view.position_ms.get_untracked()));
        }
        return;
    }
    play(id, url, None);
}

/// Stops what plays.
pub fn stop() {
    if let Some(task) = global::<NowPlaying>().with(|now| now.0.borrow_mut().take()) {
        task.cancel();
    }
    let view = view();
    view.id.set(None);
    view.state.set(PlaybackState::Idle);
    view.position_ms.set(0.0);
}

/// The state the view shows for `clip`: playing, paused, or nothing.
#[must_use]
pub fn state_of(view: &PlaybackView, clip: &str) -> PlaybackState {
    if view.id.with(|id| id.as_deref() == Some(clip)) {
        view.state.get_untracked()
    } else {
        PlaybackState::Idle
    }
}
