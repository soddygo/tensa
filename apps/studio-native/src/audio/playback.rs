//! Playing a clip: one at a time, through NSH's `AudioPlayer`, with its state
//! and progress on signals the pages draw. Pausing stops the player; playing
//! again starts the clip over (or from where it was), as the server streams
//! the artifact and the player keeps nothing. The clip at hand is told to the
//! system's media controls ([`start_media_controls`]), as a browser tells
//! them of a page's `<audio>` by itself.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::{Duration, Instant},
};

use nsh_core::{
    audio::{AudioEvent, PlayerSettings},
    media_session::{MediaMetadata, MediaSessionAction, MediaSessionPlaybackState},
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
    /// Paused where it was; it plays on from there.
    Paused,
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
            PlaybackState::Paused => "paused",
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
    /// What the system's media controls call the clip.
    pub title: Signal<String>,
    /// Why it failed, when it did.
    pub error: Signal<Option<String>>,
}

/// What a page plays: the clip's id on its page, where it is, and what the
/// system's media controls call it.
#[derive(Debug, Clone)]
pub struct Clip {
    /// The clip's id on its page.
    id: String,
    /// Where it is: a file, or an address the player fetches first.
    url: String,
    /// What the system's media controls call it; none for the clip at hand
    /// again.
    title: String,
}

impl Clip {
    /// A clip the system's media controls call `title`.
    pub fn new(id: impl Into<String>, url: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            url: url.into(),
            title: title.into(),
        }
    }

    /// The clip at hand again (a seek, a replay), under the name it already
    /// has; one not played before is called by the Studio's own name, as a
    /// browser names a tab by its page.
    pub fn again(id: impl Into<String>, url: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            url: url.into(),
            title: String::new(),
        }
    }

    /// The clip's id on its page.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Where it is.
    #[must_use]
    pub fn url(&self) -> &str {
        &self.url
    }
}

/// What the system's media controls call a clip that is given no name.
const STUDIO: &str = "Tensa Studio";

/// What the system's media controls call `clip`: its own name; for the clip
/// at hand again, the name it has; for a first clip with none, the Studio's.
fn title_of(clip: &Clip) -> String {
    if !clip.title.is_empty() {
        return clip.title.clone();
    }
    let view = view();
    let (current, name) = (view.id.get_untracked(), view.title.get_untracked());
    kept_name(&clip.id, current.as_deref(), &name)
}

/// The name of the clip `id`, given none of its own: the `name` of the clip
/// at hand when that is it, else the Studio's own.
fn kept_name(id: &str, current: Option<&str>, name: &str) -> String {
    if current == Some(id) {
        name.to_owned()
    } else {
        STUDIO.to_owned()
    }
}

#[derive(Default)]
struct View(Rc<RefCell<Option<PlaybackView>>>);

#[derive(Default)]
struct NowPlaying(Rc<RefCell<Option<Spawned<()>>>>);

/// The remote load at hand, by a number every new load and every stop
/// raises: a fetch that comes back to find another number was asked for
/// its clip after a stop or another press, and plays nothing.
#[derive(Default)]
struct LoadTicket(Rc<Cell<u64>>);

fn bump_ticket() -> u64 {
    global::<LoadTicket>().with(|ticket| {
        let next = ticket.0.get().wrapping_add(1);
        ticket.0.set(next);
        next
    })
}

fn ticket_now() -> u64 {
    global::<LoadTicket>().with(|ticket| ticket.0.get())
}

/// A player the root's runner watches, as [`play`] hands it over.
struct Started {
    player: AudioPlayer,
    view: PlaybackView,
    id: String,
    control: mpsc::UnboundedReceiver<Control>,
}

/// How often the hand walks on between the player's reports: a frame.
const FRAME: Duration = Duration::from_millis(16);

/// What [`pause`] and [`resume`] tell the watching task to do with its player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Control {
    /// Pause it where it is.
    Pause,
    /// Play on from where it is.
    Resume,
}

/// The player at hand: the way to reach the task that holds it, to pause
/// and resume it.
#[derive(Debug)]
struct AtHand {
    control: mpsc::UnboundedSender<Control>,
}

#[derive(Default)]
struct Current(Rc<RefCell<Option<AtHand>>>);

/// Where [`play`] hands a started player to the runner [`start_player`]
/// started.
#[derive(Default)]
struct Players(Rc<RefCell<Option<mpsc::UnboundedSender<Started>>>>);

/// A clip being fetched, not at hand yet.
struct Fetch {
    /// The load it belongs to.
    ticket: u64,
    /// Whether it is to stand paused once it is at hand.
    hold: Rc<Cell<bool>>,
}

/// The fetch asked for last, while it is on its way.
#[derive(Default)]
struct Fetching(Rc<RefCell<Option<Fetch>>>);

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
            title: signal(String::new()),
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

/// Loads `clip` and leaves it paused at `from_ms`, as the web's waveform does
/// of a press on audio that was not playing: the playhead moves, nothing
/// sounds.
pub fn load_paused(clip: &Clip, from_ms: Option<f64>) {
    start(clip, from_ms, true);
}

/// Plays `clip`, from `from_ms` when given; what played before stops.
pub fn play(clip: &Clip, from_ms: Option<f64>) {
    start(clip, from_ms, false);
}

/// Plays `clip` from `from_ms` (its start when none), or with `hold` only
/// loads it and leaves it paused there; what played before stops.
fn start(clip: &Clip, from_ms: Option<f64>, hold: bool) {
    stop();
    let title = title_of(clip);
    let Clip { id, url, .. } = clip;
    let (id, url) = (id.clone(), url.clone());
    // A remote clip is fetched to a file first: the platform player needs a
    // server that answers byte ranges, and the tensa server sends the whole
    // body to every artifact request. A file plays as it is.
    if url.starts_with("http://") || url.starts_with("https://") {
        let loading = view();
        loading.id.set(Some(id.clone()));
        loading.title.set(title.clone());
        loading.state.set(PlaybackState::Loading);
        loading.error.set(None);
        loading.position_ms.set(0.0);
        loading.duration_ms.set(None);
        let (id, title) = (id.clone(), title);
        let ticket = bump_ticket();
        // A pause or a play asked meanwhile is kept for when it is at hand.
        let hold = Rc::new(Cell::new(hold));
        global::<Fetching>().with(|fetching| {
            *fetching.0.borrow_mut() = Some(Fetch {
                ticket,
                hold: Rc::clone(&hold),
            });
        });
        crate::store::media::root_spawn(async move {
            // Stopped, or another clip asked for, while this one loaded.
            let still_asked = || ticket == ticket_now();
            let fetched = crate::api::download::cached(&url).await;
            // This load is over: a later one's flag is not this one's to clear.
            global::<Fetching>().with(|fetching| {
                let mut fetching = fetching.0.borrow_mut();
                if fetching
                    .as_ref()
                    .is_some_and(|fetch| fetch.ticket == ticket)
                {
                    *fetching = None;
                }
            });
            match fetched {
                Ok(path) if still_asked() => {
                    let file = Clip::new(&id, format!("file://{}", path.display()), &title);
                    start(&file, from_ms, hold.get());
                }
                Ok(_) => {}
                Err(error) => {
                    log::warn!("audio {id}: {error}");
                    if still_asked() {
                        loading.state.set(PlaybackState::Failed);
                        loading.error.set(Some(error.to_string()));
                    }
                }
            }
        });
        return;
    }
    let view = view();
    let player = audio_player(&url, PlayerSettings::default());
    if let Some(from_ms) = from_ms.filter(|ms| *ms > 0.0) {
        player.seek(Duration::from_secs_f64(from_ms / 1000.0));
    }
    player.play();
    view.id.set(Some(id.clone()));
    view.title.set(title);
    view.state.set(PlaybackState::Loading);
    view.error.set(None);
    view.position_ms.set(0.0);
    view.duration_ms.set(None);
    let (control_tx, control_rx) = mpsc::unbounded_channel::<Control>();
    let mut started = Some(Started {
        player,
        view,
        id: id.clone(),
        control: control_rx,
    });
    global::<Current>().with(|current| {
        current.0.replace(Some(AtHand {
            control: control_tx,
        }))
    });
    // Asked to stand rather than play: paused as soon as it is at hand.
    if hold {
        pause();
    }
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

/// Follows a player's events into the view, and does what [`pause`],
/// [`resume`] and a pending seek ask of it, until it ends or fails.
async fn watch(started: Started) {
    let Started {
        mut player,
        view,
        id,
        mut control,
    } = started;
    // Where the player said it was, and when: between its reports (the
    // platform's every `PROGRESS_INTERVAL`, a quarter second) the hand
    // walks on by the clock, as the web's player follows `currentTime` frame
    // by frame; each report sets it right.
    let mut reported: Option<(Instant, f64)> = None;
    loop {
        tokio::select! {
            event = player.next() => {
                if !follow(&player, &view, &id, event) {
                    break;
                }
                reported = (view.state.get_untracked() == PlaybackState::Playing)
                    .then(|| (Instant::now(), view.position_ms.get_untracked()));
            }
            () = timer(FRAME), if reported.is_some() => {
                if let Some((at, position)) = reported
                    && view.state.get_untracked() == PlaybackState::Playing
                {
                    let walked = position + at.elapsed().as_secs_f64() * 1000.0;
                    // Not past the end: the report of the end says where
                    // the hand rests.
                    if view.duration_ms.get_untracked().is_none_or(|end| walked <= end) {
                        view.position_ms.set(walked);
                    }
                }
            }
            Some(asked) = control.recv() => match asked {
                Control::Pause => {
                    player.pause();
                    reported = None;
                }
                Control::Resume => player.play(),
            },
        }
    }
    // Nothing is at hand any more: a pause or resume finds nothing to ask.
    global::<Current>().with(|current| current.0.borrow_mut().take());
}

/// Puts `event` of the player `id` into `view`, and jumps to where a seek
/// asked once the length is known; `false` once nothing more comes of the
/// player (it ended or failed).
fn follow(player: &AudioPlayer, view: &PlaybackView, id: &str, event: Option<AudioEvent>) -> bool {
    match event {
        Some(AudioEvent::Loaded { duration, .. }) => {
            view.duration_ms.set(Some(duration.as_secs_f64() * 1000.0));
            jump_if_asked(player, view, id);
            true
        }
        Some(AudioEvent::Load { duration }) => {
            view.duration_ms
                .set(duration.map(|duration| duration.as_secs_f64() * 1000.0));
            jump_if_asked(player, view, id);
            true
        }
        Some(AudioEvent::Progress {
            position,
            duration: Some(duration),
        }) => {
            view.position_ms.set(position.as_secs_f64() * 1000.0);
            view.duration_ms.set(Some(duration.as_secs_f64() * 1000.0));
            true
        }
        Some(AudioEvent::Progress {
            position,
            duration: None,
        }) => {
            view.position_ms.set(position.as_secs_f64() * 1000.0);
            true
        }
        Some(AudioEvent::Playing) => {
            view.state.set(PlaybackState::Playing);
            true
        }
        Some(AudioEvent::Paused) => {
            // Where it was, kept: a resume plays on from there.
            view.state.set(PlaybackState::Paused);
            true
        }
        Some(AudioEvent::Ended) => {
            view.state.set(PlaybackState::Ended);
            // At the end, not back at the start: the bar stays full.
            view.position_ms
                .set(view.duration_ms.get_untracked().unwrap_or(0.0));
            false
        }
        Some(AudioEvent::Failed { error, message }) => {
            log::warn!("audio {id}: {error:?}: {message}");
            view.state.set(PlaybackState::Failed);
            view.error.set(Some(message));
            false
        }
        None => false,
        // Buffering, or an event a newer runtime adds, this one does not know.
        Some(AudioEvent::Buffer { .. } | _) => true,
    }
}

/// Jumps to where [`crate::ui::playback::seek_to`] asked of the clip `id`
/// before its length was known, once that is.
fn jump_if_asked(player: &AudioPlayer, view: &PlaybackView, id: &str) {
    let duration_ms = view.duration_ms.get_untracked().unwrap_or(0.0);
    if duration_ms <= 0.0 {
        return;
    }
    if let Some(from_ms) = crate::ui::playback::take_pending_seek(id, duration_ms) {
        player.seek(Duration::from_secs_f64(from_ms / 1000.0));
    }
}

/// Plays `clip`, pauses it when it is the one playing, and plays on from
/// where a pause left it; a clip that ended starts over.
pub fn toggle(clip: &Clip) {
    if !is_current(&clip.id) {
        play(clip, None);
        return;
    }
    match view().state.get_untracked() {
        // Loading counts as playing, as the pages draw it: a press pauses. A
        // clip still being fetched goes on being fetched, and stands paused
        // once it is at hand.
        PlaybackState::Playing | PlaybackState::Loading => pause(),
        PlaybackState::Paused => resume(),
        PlaybackState::Idle | PlaybackState::Ended | PlaybackState::Failed => {
            stop();
            play(clip, None);
        }
    }
}

/// Calls the clip at hand `title`, as the system's media controls show it;
/// nothing when another clip is, or none.
pub fn rename(id: &str, title: &str) {
    if is_current(id) {
        view().title.set(title.to_owned());
    }
}

/// Whether `id` is the clip at hand (playing, loading or paused).
#[must_use]
pub fn is_current(id: &str) -> bool {
    view().id.with(|current| current.as_deref() == Some(id))
}

/// Pauses the clip playing, keeping where it is: [`resume`] plays on from
/// there. A clip still being fetched goes on being fetched, and stands
/// paused once it is at hand, as an element a browser is still buffering
/// does. Nothing when nothing plays.
pub fn pause() {
    let asked = global::<Current>().with(|current| {
        current
            .0
            .borrow()
            .as_ref()
            .map(|at_hand| at_hand.control.send(Control::Pause).is_ok())
    });
    if asked == Some(false) {
        // A player that went: nothing is at hand to stand.
        stop();
        return;
    }
    if asked.is_none()
        && let Some(hold) = fetching()
    {
        hold.set(true);
        view().state.set(PlaybackState::Paused);
    }
}

/// The clip being fetched, if the load asked for last is still on its way:
/// whether it is to stand paused once it is at hand.
fn fetching() -> Option<Rc<Cell<bool>>> {
    global::<Fetching>().with(|fetching| {
        fetching
            .0
            .borrow()
            .as_ref()
            .filter(|fetch| fetch.ticket == ticket_now())
            .map(|fetch| Rc::clone(&fetch.hold))
    })
}

/// Plays on from where [`pause`] left the clip at hand; a clip still being
/// fetched, paused on the way, plays once it is at hand. Nothing when nothing
/// is paused.
pub fn resume() {
    let asked = global::<Current>().with(|current| {
        current
            .0
            .borrow()
            .as_ref()
            .map(|at_hand| at_hand.control.send(Control::Resume).is_ok())
    });
    if asked == Some(false) {
        stop();
        return;
    }
    if asked.is_none()
        && let Some(hold) = fetching()
    {
        hold.set(false);
        view().state.set(PlaybackState::Loading);
    }
}

/// Stops what plays or is paused: the player is freed and its place lost.
pub fn stop() {
    bump_ticket();
    global::<Fetching>().with(|fetching| fetching.0.borrow_mut().take());
    global::<Current>().with(|current| current.0.borrow_mut().take());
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

/// Tells the system's media controls of the clip at hand, for as long as the
/// root lives: Now Playing, a headset's key, the keyboard's play, pause and
/// stop (NSH's `MediaSession`), as a browser tells them of a page's `<audio>`
/// by itself. A clip loading, playing or paused is named and said to play or
/// to stand, and the system's play, pause and stop reach the player. With
/// nothing at hand the controls are let go, so an idle Studio never holds the
/// keys from the player before it.
pub fn start_media_controls() {
    let view = view();
    effect(move || {
        let (id, state, title) = (view.id.get(), view.state.get(), view.title.get());
        let shown = published(id.as_deref(), state, &title);
        set_media_metadata(shown.as_ref().map(|shown| shown.metadata.clone()));
        set_media_playback_state(
            shown
                .as_ref()
                .map_or(MediaSessionPlaybackState::None, |shown| shown.playback),
        );
        // The handlers are this run's: let go with it, before the next.
        if shown.is_some() {
            set_media_action_handler(MediaSessionAction::Play, resume);
            set_media_action_handler(MediaSessionAction::Pause, pause);
            set_media_action_handler(MediaSessionAction::Stop, stop);
        }
    });
}

/// What the media controls are told of the player.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Shown {
    /// The clip, by the name the controls give it.
    metadata: MediaMetadata,
    /// How playback stands for them: a clip loading counts as playing, as
    /// the pages draw it.
    playback: MediaSessionPlaybackState,
}

/// What the media controls are told of the clip `id` in `state`, called
/// `title`: nothing with nothing at hand (idle, ended or failed).
fn published(id: Option<&str>, state: PlaybackState, title: &str) -> Option<Shown> {
    if id.is_none()
        || !matches!(
            state,
            PlaybackState::Loading | PlaybackState::Playing | PlaybackState::Paused
        )
    {
        return None;
    }
    let playback = if state == PlaybackState::Paused {
        MediaSessionPlaybackState::Paused
    } else {
        MediaSessionPlaybackState::Playing
    };
    Some(Shown {
        metadata: MediaMetadata::new(title.to_owned()),
        playback,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(id: Option<&str>, state: PlaybackState, title: &str) -> Option<Shown> {
        published(id, state, title)
    }

    fn standing(playback: MediaSessionPlaybackState) -> Shown {
        Shown {
            metadata: MediaMetadata::new("Song"),
            playback,
        }
    }

    #[test]
    fn test_should_tell_the_media_controls_of_a_clip_loading_playing_or_paused() {
        assert_eq!(
            shown(Some("clip"), PlaybackState::Loading, "Song"),
            Some(standing(MediaSessionPlaybackState::Playing))
        );
        assert_eq!(
            shown(Some("clip"), PlaybackState::Playing, "Song"),
            Some(standing(MediaSessionPlaybackState::Playing))
        );
        assert_eq!(
            shown(Some("clip"), PlaybackState::Paused, "Song"),
            Some(standing(MediaSessionPlaybackState::Paused))
        );
    }

    #[test]
    fn test_should_let_the_media_controls_go_with_nothing_at_hand() {
        for state in [
            PlaybackState::Idle,
            PlaybackState::Ended,
            PlaybackState::Failed,
        ] {
            assert_eq!(shown(Some("clip"), state, "Song"), None, "{state:?}");
        }
        assert_eq!(
            shown(None, PlaybackState::Playing, "Song"),
            None,
            "a clip that went"
        );
    }

    #[test]
    fn test_should_name_a_clip_again_as_it_was_named() {
        // The clip at hand again keeps its name; another takes the Studio's.
        assert_eq!(kept_name("clip", Some("clip"), "Song"), "Song");
        assert_eq!(kept_name("another", Some("clip"), "Song"), STUDIO);
        assert_eq!(kept_name("clip", None, ""), STUDIO);
    }

    #[test]
    fn test_should_give_a_clip_its_own_name_and_none_to_one_played_again() {
        let named = Clip::new("clip", "http://server/clip.wav", "Song");
        let again = Clip::again("clip", "http://server/clip.wav");
        assert_ne!(named.title, "");
        assert_eq!(again.title, "");
        assert_eq!(
            (named.id(), named.url()),
            ("clip", "http://server/clip.wav")
        );
    }
}
