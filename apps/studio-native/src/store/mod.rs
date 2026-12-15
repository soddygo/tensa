//! The app's state: what `main` handed it, the server it talks to, the
//! shell's tab, the users, the settings, the runtime as the server reports
//! it, and the conversations. Plain functions over a few globals (one per
//! surface, so every test has its own); nothing outside writes a signal these
//! functions do not write. What the server keeps is the truth: the app reads
//! it when a user is chosen and writes it back after each change.

pub mod asr;
pub mod kids;
pub mod media;
pub mod music;
pub mod recording;
pub mod speech;
pub mod svg;
pub mod video;

/// Runs `f` on the runtime's blocking threads and gives its answer; a task
/// that ended without one is an error.
pub(crate) async fn off_thread<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    blocking(f)
        .await
        .unwrap_or_else(|joined| Err(format!("the task ended: {joined}")))
}

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    fmt,
    rc::Rc,
    sync::OnceLock,
    time::{Duration, Instant},
};

use nsh_core::{prelude::*, storage::Storage};
use tokio::sync::mpsc;

use crate::api::{
    self,
    dto::{
        ApiMode, ChatMessage, ChatSettings, Conversation, Health, JobRecord, ModelAliasInfo,
        ModelSnapshot, ModelState, Role, RuntimeEventPayload, RuntimeSnapshot, StateHandle,
        StudioUser,
    },
    sse::{SharedEventSource, SseEvent, StreamRequest},
    stream::{self, RequestOptions, StreamEvent, is_truncated},
};

/// The server a `tensa serve` with no arguments listens on.
pub const DEFAULT_SERVER: &str = "http://127.0.0.1:8420";

/// The storage key of the user the app last showed.
const ACTIVE_USER_KEY: &str = "tensa_studio_active_user";

/// How many replies a single send may stitch on when each runs out of tokens.
const MAX_AUTO_CONTINUES: usize = 3;

/// What `main` parsed from the command line, read when the engine starts.
#[derive(Debug, Clone)]
pub struct Launch {
    /// The server's base URL.
    pub server: String,
    /// The key every call sends, when the server wants one.
    pub api_key: String,
}

static LAUNCH: OnceLock<Launch> = OnceLock::new();

/// Records what `main` parsed (once per process); `false` if it was set
/// already.
pub fn set_launch(launch: Launch) -> bool {
    LAUNCH.set(launch).is_ok()
}

/// The server the app talks to, and as whom.
#[derive(Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ServerConfig {
    /// The server's base URL.
    pub base_url: String,
    /// The key sent as `Authorization: Bearer`, when the server wants one.
    pub api_key: String,
    /// The user whose conversations the app shows (`X-Tensa-User`).
    pub user_id: String,
}

impl fmt::Debug for ServerConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ServerConfig")
            .field("base_url", &self.base_url)
            .field(
                "api_key",
                &if self.api_key.is_empty() {
                    "none"
                } else {
                    "<redacted>"
                },
            )
            .field("user_id", &self.user_id)
            .finish()
    }
}

impl Default for ServerConfig {
    fn default() -> Self {
        let from_env = || {
            std::env::var("TENSA_SERVER_URL")
                .ok()
                .filter(|value| !value.trim().is_empty())
        };
        Self {
            // `--server` when `main` parsed it; else the environment, for a host
            // that runs the root without `main` (`nsh run`, `nsh test`); else the
            // server on this machine.
            base_url: LAUNCH
                .get()
                .map(|launch| launch.server.clone())
                .or_else(from_env)
                .unwrap_or_else(|| DEFAULT_SERVER.to_owned())
                .trim_end_matches('/')
                .to_owned(),
            api_key: LAUNCH
                .get()
                .map_or_else(String::new, |launch| launch.api_key.clone()),
            user_id: Storage::get_item(ACTIVE_USER_KEY)
                .filter(|id| !id.trim().is_empty())
                .unwrap_or_else(|| "default".to_owned()),
        }
    }
}

/// The server configuration.
#[must_use]
pub fn config() -> Signal<ServerConfig> {
    global()
}

/// `path` (starting with `/`) on the server.
#[must_use]
pub fn url(path: &str) -> String {
    config().with(|config| format!("{}{path}", config.base_url.trim_end_matches('/')))
}

/// The headers every call sends, as the web Studio's `authHeaders` does.
#[must_use]
pub fn auth_headers() -> Vec<(String, String)> {
    config().with(|config| {
        let mut headers = vec![("Content-Type".to_owned(), "application/json".to_owned())];
        let key = config.api_key.trim();
        if !key.is_empty() {
            headers.push(("Authorization".to_owned(), format!("Bearer {key}")));
        }
        let user = config.user_id.trim();
        if !user.is_empty() {
            headers.push(("X-Tensa-User".to_owned(), user.to_owned()));
        }
        headers
    })
}

/// Sets the server's base URL and key (the settings panel).
pub fn set_server(base_url: &str, api_key: &str) {
    let base_url = base_url.trim_end_matches('/');
    config().update(|config| {
        config.base_url.clear();
        config.base_url.push_str(base_url);
        config.api_key.clear();
        config.api_key.push_str(api_key);
    });
}

// --- The shell ---------------------------------------------------------------

/// A tab of the left rail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    /// The conversation.
    #[default]
    Chat,
    /// Speech synthesis.
    Speech,
    /// Transcription.
    Transcribe,
    /// Music.
    Music,
    /// Video.
    Video,
    /// Image to SVG.
    Svg,
    /// Kids content.
    Kids,
    /// Models and memory.
    Runtime,
}

impl Tab {
    /// Every tab, in the rail's order.
    pub const ALL: [Tab; 8] = [
        Tab::Chat,
        Tab::Speech,
        Tab::Transcribe,
        Tab::Music,
        Tab::Video,
        Tab::Svg,
        Tab::Kids,
        Tab::Runtime,
    ];

    /// The word under the icon.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Tab::Chat => "Chat",
            Tab::Speech => "Speech",
            Tab::Transcribe => "ASR",
            Tab::Music => "Music",
            Tab::Video => "Video",
            Tab::Svg => "SVG",
            Tab::Kids => "Kids",
            Tab::Runtime => "Runtime",
        }
    }

    /// Whether the tab has a page yet.
    #[must_use]
    pub fn available(self) -> bool {
        matches!(
            self,
            Tab::Chat
                | Tab::Speech
                | Tab::Transcribe
                | Tab::Music
                | Tab::Video
                | Tab::Svg
                | Tab::Kids
                | Tab::Runtime
        )
    }
}

/// The selected tab.
#[must_use]
pub fn tab() -> Signal<Tab> {
    global()
}

/// The tabs whose page was opened once and stays mounted, so a stream in it
/// is not cut by switching away (the web Studio's `mountedTabs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mounted(u8);

impl Default for Mounted {
    fn default() -> Self {
        Self(1 << Tab::Chat as u8)
    }
}

impl Mounted {
    /// Whether `tab`'s page is mounted.
    #[must_use]
    pub fn has(self, tab: Tab) -> bool {
        self.0 & (1 << tab as u8) != 0
    }

    /// `self`, with `tab`'s page mounted.
    #[must_use]
    pub fn mount(self, tab: Tab) -> Self {
        Self(self.0 | (1 << tab as u8))
    }
}

/// The mounted tabs.
#[must_use]
pub fn mounted() -> Signal<Mounted> {
    global()
}

/// Selects `next`: its page is mounted if it was not, and shown.
pub fn select(next: Tab) {
    if !next.available() {
        return;
    }
    tab().set(next);
    mounted().update(|mounted| *mounted = mounted.mount(next));
}

/// The appearance the app asks for.
#[must_use]
pub fn appearance() -> Signal<Appearance> {
    global()
}

/// Switches between light and dark.
pub fn toggle_appearance() {
    let next = if appearance().with(|current| *current == Appearance::Dark) {
        Appearance::Light
    } else {
        Appearance::Dark
    };
    appearance().set(next);
    set_color_scheme(next);
}

// --- Users -------------------------------------------------------------------

/// The Studio's user profiles, as the server lists them.
#[must_use]
pub fn users() -> Signal<Vec<StudioUser>> {
    global()
}

/// The user the app shows conversations for.
#[must_use]
pub fn active_user() -> Option<StudioUser> {
    let id = config().with(|config| config.user_id.clone());
    users().with(|users| users.iter().find(|user| user.id == id).cloned())
}

/// Reads the users from the server.
pub async fn load_users() {
    match api::client::users().await {
        Ok(list) => users().set(list),
        Err(error) => log::warn!("users: {error}"),
    }
}

/// Shows `user`'s conversations and settings; remembered for the next launch.
pub fn select_user(user: &StudioUser) {
    config().update(|config| config.user_id.clone_from(&user.id));
    if let Err(error) = Storage::set_item(ACTIVE_USER_KEY, user.id.clone()) {
        log::warn!("storage: {error}");
    }
    spawn(async move {
        load_conversations().await;
        load_settings().await;
    });
}

/// Makes a user profile and shows it; `false` when the name is blank. The
/// avatar takes the next of the Studio's colors.
#[must_use]
pub fn create_user(name: &str) -> bool {
    let name = name.trim();
    if name.is_empty() {
        return false;
    }
    let color = AVATAR_PALETTE[users().with(Vec::len) % AVATAR_PALETTE.len()];
    let request = api::dto::CreateUserRequest {
        name: name.to_owned(),
        avatar_color: color.to_owned(),
    };
    spawn(async move {
        match api::client::create_user(&request).await {
            Ok(user) => {
                load_users().await;
                select_user(&user);
            }
            Err(error) => raise_notice(format!("Could not create the user: {error}")),
        }
    });
    true
}

/// Renames a user.
pub fn rename_user(id: &str, name: &str) {
    let name = name.trim();
    if name.is_empty() {
        return;
    }
    let request = api::dto::UpdateUserRequest {
        name: Some(name.to_owned()),
        avatar_color: None,
    };
    let id = id.to_owned();
    spawn(async move {
        match api::client::update_user(&id, &request).await {
            Ok(_) => load_users().await,
            Err(error) => raise_notice(format!("Could not rename the user: {error}")),
        }
    });
}

/// Deletes a user; another one is shown. The default profile cannot go.
pub fn delete_user(id: &str) {
    if id == "default" {
        return;
    }
    let id = id.to_owned();
    spawn(async move {
        if let Err(error) = api::client::delete_user(&id).await {
            raise_notice(format!("Could not delete the user: {error}"));
            return;
        }
        load_users().await;
        if config().with(|config| config.user_id == id) {
            let fallback = users().with(|users| {
                users
                    .iter()
                    .find(|user| user.id == "default")
                    .or_else(|| users.first())
                    .cloned()
            });
            if let Some(fallback) = fallback {
                select_user(&fallback);
            }
        }
    });
}

/// The Studio's avatar colors, as the web Studio lists them.
const AVATAR_PALETTE: &[&str] = &[
    "#d97757", "#2d7a56", "#3b82f6", "#8b5cf6", "#ec4899", "#d97706", "#0891b2", "#dc2626",
];

// --- Settings ----------------------------------------------------------------

/// The active user's settings (the key stays on this device).
#[must_use]
pub fn settings() -> Signal<ChatSettings> {
    global()
}

/// The model aliases the server serves.
#[must_use]
pub fn models() -> Signal<Vec<ModelAliasInfo>> {
    global()
}

/// Reads the settings of the active user, keeping the key this device has.
pub async fn load_settings() {
    match api::client::settings().await {
        Ok(Some(saved)) => settings().set(saved),
        Ok(None) => {}
        Err(error) => log::warn!("settings: {error}"),
    }
}

/// Reads the model aliases.
pub async fn load_models() {
    match api::client::models().await {
        Ok(list) if !list.is_empty() => models().set(list),
        Ok(_) => {}
        Err(error) => log::warn!("models: {error}"),
    }
}

/// Changes the settings with `change` and saves them (the key aside) a
/// moment later, so typing does not send a request per keystroke.
pub fn update_settings(change: impl FnOnce(&mut ChatSettings) + 'static) {
    settings().update(|settings| change(settings));
    drop(set_timeout(Duration::from_millis(300), || {
        spawn(async move {
            let to_save = settings().with(Clone::clone);
            if let Err(error) = api::client::save_settings(&to_save).await {
                raise_notice(format!("Could not save the settings: {error}"));
            }
        });
    }));
}

/// A message the UI shows until the next one, as the web Studio's banners.
#[must_use]
pub fn notice() -> Signal<Option<String>> {
    global()
}

fn raise_notice(message: String) {
    log::warn!("{message}");
    global::<Option<String>>().set(Some(message));
}

// --- The runtime -------------------------------------------------------------

/// How the runtime event stream is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StreamState {
    /// Nothing heard yet.
    #[default]
    Connecting,
    /// Receiving events.
    Live,
    /// The stream ended; waiting to open it again.
    Reconnecting,
    /// The server could not be reached.
    Failed,
}

impl StreamState {
    /// The word the header shows.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            StreamState::Connecting => "connecting",
            StreamState::Live => "live",
            StreamState::Reconnecting => "reconnecting",
            StreamState::Failed => "offline",
        }
    }
}

/// The runtime, as `/v1/runtime/*` reports it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RuntimeState {
    /// The device and its memory, once known.
    pub status: Option<api::dto::RuntimeStatus>,
    /// The registered models.
    pub models: Vec<ModelSnapshot>,
    /// The event stream.
    pub stream: StreamState,
    /// The last error heard, if any.
    pub last_error: Option<String>,
}

/// The runtime state.
#[must_use]
pub fn runtime() -> Signal<RuntimeState> {
    global()
}

/// The jobs the server is running or ran, newest first.
#[must_use]
pub fn jobs() -> Signal<Vec<JobRecord>> {
    global()
}

/// How many jobs are still running.
#[must_use]
pub fn active_job_count(list: &[JobRecord]) -> usize {
    list.iter().filter(|job| !job.state.is_terminal()).count()
}

/// The server itself and what it keeps.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ServerInfo {
    /// `/health`, once answered.
    pub health: Option<Health>,
    /// How many saved states the server keeps, once read.
    pub state_count: Option<usize>,
    /// The saved states themselves, once read.
    pub states: Vec<StateHandle>,
}

impl ServerInfo {
    /// The saved states, newest first.
    #[must_use]
    pub fn saved_states(&self) -> &[StateHandle] {
        &self.states
    }
}

/// The server info.
#[must_use]
pub fn info() -> Signal<ServerInfo> {
    global()
}

/// The models that are resident or becoming so, in the models' order.
#[must_use]
pub fn resident_models(state: &RuntimeState) -> Vec<&ModelSnapshot> {
    state
        .models
        .iter()
        .filter(|model| {
            matches!(
                model.state,
                ModelState::Loading | ModelState::Ready | ModelState::Unloading
            )
        })
        .collect()
}

/// Applies the `snapshot` event (or a fresh read of the two endpoints).
pub fn apply_snapshot(snapshot: RuntimeSnapshot) {
    runtime().update(|state| {
        if let Some(status) = snapshot.status {
            state.status = Some(status);
        }
        if let Some(models) = snapshot.models {
            state.models = models;
        }
    });
}

/// Applies one `runtime` event to the models and the device's memory.
pub fn apply_runtime_event(payload: &RuntimeEventPayload) {
    runtime().update(|state| match payload {
        RuntimeEventPayload::ModelLoading {
            model_id,
            started_at_unix_ms,
            ..
        } => edit_model(state, model_id, |model| {
            model.state = ModelState::Loading;
            model.loading_started_at_unix_ms = *started_at_unix_ms;
        }),
        RuntimeEventPayload::ModelLoaded {
            model_id,
            allocated_bytes,
            device_allocated_bytes,
            ..
        } => {
            edit_model(state, model_id, |model| {
                model.state = ModelState::Ready;
                model.allocated_bytes = *allocated_bytes;
                model.loading_started_at_unix_ms = None;
                model.load_count = Some(model.load_count.unwrap_or(0) + 1);
            });
            set_device_allocated(state, *device_allocated_bytes);
        }
        RuntimeEventPayload::ModelUnloaded {
            model_id,
            device_allocated_bytes,
            ..
        } => {
            edit_model(state, model_id, |model| {
                model.state = ModelState::Unloaded;
                model.allocated_bytes = 0;
                model.loading_started_at_unix_ms = None;
                model.pinned = false;
            });
            set_device_allocated(state, *device_allocated_bytes);
        }
        RuntimeEventPayload::ModelLoadFailed {
            model_id, reason, ..
        } => {
            edit_model(state, model_id, |model| {
                model.state = ModelState::Unloaded;
                model.loading_started_at_unix_ms = None;
            });
            state.last_error = Some(format!("{model_id}: {reason}"));
        }
    });
}

fn edit_model(state: &mut RuntimeState, id: &str, edit: impl FnOnce(&mut ModelSnapshot)) {
    if let Some(model) = state
        .models
        .iter_mut()
        .find(|model| model.descriptor.id == id)
    {
        edit(model);
    }
}

fn set_device_allocated(state: &mut RuntimeState, bytes: u64) {
    if let Some(status) = state.status.as_mut() {
        status.device_allocated_bytes = bytes;
    }
}

/// Asks the runtime to load `model_id` (`pin`: never evicted while idle). The
/// runtime's events say how it goes.
pub fn load_model(model_id: &str, pin: bool) {
    let request = api::dto::LoadModelRequest {
        model_id: model_id.to_owned(),
        pin,
    };
    runtime().update(|state| {
        edit_model(state, model_id, |model| model.pinned = pin);
        state.last_error = None;
    });
    spawn(async move {
        if let Err(error) = api::client::load_model(&request).await {
            runtime().update(|state| state.last_error = Some(error.to_string()));
        }
    });
}

/// Asks the runtime to unload `model_id`, or every model with `None`.
pub fn unload_model(model_id: Option<&str>) {
    let request = api::dto::UnloadModelRequest {
        model_id: model_id.map(str::to_owned),
        all: model_id.is_none(),
    };
    runtime().update(|state| state.last_error = None);
    spawn(async move {
        if let Err(error) = api::client::unload_model(&request).await {
            runtime().update(|state| state.last_error = Some(error.to_string()));
        }
    });
}

/// Frees a saved state on the server, and reads the states again.
pub fn delete_state(state_id: &str) {
    let state_id = state_id.to_owned();
    spawn(async move {
        match api::client::delete_state(&state_id).await {
            Ok(()) => match api::client::states().await {
                Ok(states) => info().update(|info| {
                    info.state_count = Some(states.len());
                    info.states = states;
                }),
                Err(error) => log::debug!("states: {error}"),
            },
            Err(error) => raise_notice(format!("Could not free the state: {error}")),
        }
    });
}

/// Cancels a job.
pub fn cancel_job(job_id: &str) {
    let job_id = job_id.to_owned();
    spawn(async move {
        if let Err(error) = api::client::cancel_job(&job_id).await {
            raise_notice(format!("Could not cancel the job: {error}"));
        }
    });
}

/// Keeps the runtime, the jobs and the server info current for as long as
/// the root lives: the runtime's snapshot and event stream (reopened with a
/// pause that grows), the jobs every 5 s, the info every 10 s.
pub fn start_background() {
    drop(spawn(async move {
        load_models().await;
        load_users().await;
        let users = users().with(Clone::clone);
        let remembered = config().with(|config| config.user_id.clone());
        // A user remembered from a former server that no longer exists falls back to the first.
        if !users.iter().any(|user| user.id == remembered)
            && let Some(first) = users.first().cloned()
        {
            select_user(&first);
            return;
        }
        load_conversations().await;
        load_settings().await;
    }));
    drop(watch_runtime());
    drop(watch_jobs());
    drop(watch_info());
}

fn watch_runtime() -> Spawned<()> {
    spawn(async move {
        refresh_snapshot().await;
        let source = api::event_source();
        let mut pause = Pause::default();
        loop {
            let request = StreamRequest::get(url("/v1/runtime/events"), stream_headers());
            let mut events = source.open(request);
            runtime().update(|state| state.stream = StreamState::Live);
            while let Some(item) = events.recv().await {
                match item {
                    Ok(event) => handle_runtime_event(&event),
                    Err(error) => {
                        log::warn!("runtime events: {error}");
                        runtime().update(|state| {
                            state.stream = StreamState::Reconnecting;
                            state.last_error = Some(error.to_string());
                        });
                    }
                }
            }
            runtime().update(|state| state.stream = StreamState::Reconnecting);
            timer(pause.next()).await;
        }
    })
}

async fn refresh_snapshot() {
    let result = match api::client::runtime_status().await {
        Err(error) => Err(error),
        Ok(status) => match api::client::runtime_models().await {
            Err(error) => Err(error),
            Ok(models) => Ok(RuntimeSnapshot {
                status: Some(status),
                models: Some(models),
            }),
        },
    };
    match result {
        Ok(snapshot) => apply_snapshot(snapshot),
        Err(error) => runtime().update(|state| {
            state.stream = StreamState::Failed;
            state.last_error = Some(error.to_string());
        }),
    }
}

pub(crate) fn stream_headers() -> Vec<(String, String)> {
    let mut headers = auth_headers();
    headers.push(("Accept".to_owned(), "text/event-stream".to_owned()));
    headers
}

fn handle_runtime_event(event: &SseEvent) {
    match event.event.as_deref() {
        Some("snapshot") => match serde_json::from_str::<RuntimeSnapshot>(&event.data) {
            Ok(snapshot) => apply_snapshot(snapshot),
            Err(error) => log::warn!("runtime snapshot: {error}"),
        },
        Some("runtime") => match serde_json::from_str::<RuntimeEventPayload>(&event.data) {
            Ok(payload) => apply_runtime_event(&payload),
            Err(error) => log::warn!("runtime event: {error}"),
        },
        other => log::debug!("ignored runtime event {other:?}"),
    }
}

fn watch_jobs() -> Spawned<()> {
    spawn(async move {
        loop {
            match api::client::jobs().await {
                Ok(list) => jobs().set(list),
                Err(error) => log::debug!("jobs: {error}"),
            }
            timer(Duration::from_secs(5)).await;
        }
    })
}

fn watch_info() -> Spawned<()> {
    spawn(async move {
        loop {
            let health = api::client::health().await.ok();
            let states = api::client::states().await.ok();
            info().update(|info| {
                if health.is_some() {
                    info.health = health;
                }
                if let Some(states) = states {
                    info.state_count = Some(states.len());
                    info.states = states;
                }
            });
            timer(Duration::from_secs(10)).await;
        }
    })
}

/// How long to wait before opening the stream again: 1 s, 2 s, 5 s, then
/// 30 s.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Pause {
    delay: Duration,
}

impl Default for Pause {
    fn default() -> Self {
        Self {
            delay: Duration::from_secs(1),
        }
    }
}

impl Pause {
    pub(crate) fn next(&mut self) -> Duration {
        let delay = self.delay;
        self.delay = match delay.as_secs() {
            1 => Duration::from_secs(2),
            2 => Duration::from_secs(5),
            _ => Duration::from_secs(30),
        };
        delay
    }
}

// --- Conversations -----------------------------------------------------------

/// The conversations and what is streaming in them.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatState {
    /// The user's conversations, newest first.
    pub conversations: Vec<Conversation>,
    /// The one shown.
    pub active: Option<String>,
    /// The conversations a reply streams into.
    pub streaming: Vec<String>,
    /// Whether the server keeps conversations (so they are saved to it).
    pub persistent: bool,
    /// The last error of a load, if any.
    pub error: Option<String>,
}

impl Default for ChatState {
    fn default() -> Self {
        Self {
            conversations: Vec::new(),
            active: None,
            streaming: Vec::new(),
            persistent: true,
            error: None,
        }
    }
}

/// The conversations.
#[must_use]
pub fn chat() -> Signal<ChatState> {
    global()
}

/// The conversation shown.
#[must_use]
pub fn active_conversation(state: &ChatState) -> Option<&Conversation> {
    state
        .active
        .as_deref()
        .and_then(|id| state.conversations.iter().find(|c| c.id == id))
}

/// Counts the loads of a user's data, so a late answer for a user who was
/// left meanwhile is dropped.
#[derive(Debug, Default)]
struct UserLoads(Rc<Cell<u64>>);

fn begin_user_load() -> u64 {
    global::<UserLoads>().with(|loads| {
        loads.0.set(loads.0.get() + 1);
        loads.0.get()
    })
}

fn is_current_user_load(ticket: u64) -> bool {
    global::<UserLoads>().with(|loads| loads.0.get() == ticket)
}

/// Reads the active user's conversations from the server and shows the first,
/// or the one shown before.
pub async fn load_conversations() {
    let ticket = begin_user_load();
    let last_shown = chat().with(|chat| chat.active.clone());
    match api::client::conversations().await {
        Ok(response) => {
            if !is_current_user_load(ticket) {
                return;
            }
            let fresh = empty_conversation();
            chat().update(|chat| {
                chat.persistent = response.persistent;
                chat.error = None;
                chat.conversations = response.conversations;
                if chat.conversations.is_empty() {
                    // An empty conversation at hand, as the web Studio starts with one.
                    chat.conversations.push(fresh);
                }
                chat.active = chat
                    .conversations
                    .iter()
                    .find(|conversation| Some(&conversation.id) == last_shown.as_ref())
                    .or_else(|| chat.conversations.first())
                    .map(|conversation| conversation.id.clone());
            });
        }
        Err(error) => {
            if !is_current_user_load(ticket) {
                return;
            }
            let fresh = empty_conversation();
            chat().update(|chat| {
                chat.persistent = false;
                chat.error = Some(error.to_string());
                if chat.conversations.is_empty() {
                    chat.active = Some(fresh.id.clone());
                    chat.conversations.push(fresh);
                }
            });
        }
    }
}

/// The model and protocol a new conversation starts with: those of the one
/// shown, else the first alias the server serves.
fn new_conversation_defaults() -> (String, ApiMode) {
    chat().with(|chat| {
        active_conversation(chat).map_or_else(
            || {
                let model = models().with(|models| {
                    models
                        .first()
                        .map_or_else(|| "qwen4-instant".to_owned(), |model| model.id.clone())
                });
                (model, ApiMode::Anthropic)
            },
            |conversation| (conversation.model.clone(), conversation.api_mode),
        )
    })
}

/// A new, empty conversation for the active user on the default model.
#[must_use]
pub fn empty_conversation() -> Conversation {
    let user_id = config().with(|config| config.user_id.clone());
    let (model, api_mode) = new_conversation_defaults();
    Conversation::new(&user_id, &model, api_mode)
}

/// Starts a new conversation and shows it.
pub fn new_conversation() {
    let user_id = config().with(|config| config.user_id.clone());
    let (model, api_mode) = new_conversation_defaults();
    let conversation = Conversation::new(&user_id, &model, api_mode);
    let id = conversation.id.clone();
    chat().update(|chat| {
        chat.conversations.insert(0, conversation);
        chat.active = Some(id);
    });
}

/// Shows a conversation.
pub fn select_conversation(id: &str) {
    chat().update(|chat| chat.active = Some(id.to_owned()));
}

/// Renames a conversation.
pub fn rename_conversation(id: &str, title: &str) {
    let title = title.trim();
    if title.is_empty() {
        return;
    }
    chat().update(|chat| {
        edit_conversation(chat, id, |conversation| {
            conversation.title = title.chars().take(64).collect();
            conversation.updated_at = api::dto::unix_millis().cast_signed();
        });
    });
    save_conversation(id);
}

/// Deletes a conversation (its reply stopped first), on the server too.
pub fn delete_conversation(id: &str) {
    stop(Some(id));
    let removed = chat().with(|chat| {
        chat.conversations
            .iter()
            .find(|conversation| conversation.id == id)
            .cloned()
    });
    chat().update(|chat| {
        chat.conversations
            .retain(|conversation| conversation.id != id);
        if chat.active.as_deref() == Some(id) {
            chat.active = chat
                .conversations
                .first()
                .map(|conversation| conversation.id.clone());
        }
    });
    if let Some(conversation) = removed
        && !conversation.messages.is_empty()
    {
        let id = id.to_owned();
        spawn(async move {
            if let Err(error) = api::client::delete_conversation(&id).await {
                raise_notice(format!("Could not delete the conversation: {error}"));
            }
        });
    }
}

/// Changes the model alias or the protocol a conversation uses.
pub fn set_conversation_mode(id: &str, model: Option<String>, api_mode: Option<ApiMode>) {
    chat().update(|chat| {
        edit_conversation(chat, id, |conversation| {
            if let Some(model) = model {
                conversation.model = model;
            }
            if let Some(api_mode) = api_mode {
                conversation.api_mode = api_mode;
            }
        });
    });
    save_conversation(id);
}

/// Forks a conversation from its last saved state: a copy whose next reply
/// continues that state, with the messages it encodes.
pub fn fork_conversation(id: &str) {
    let Some(source) = chat().with(|chat| {
        chat.conversations
            .iter()
            .find(|conversation| conversation.id == id)
            .cloned()
    }) else {
        return;
    };
    let Some((state_id, encoded)) = source
        .messages
        .iter()
        .enumerate()
        .filter_map(|(index, message)| {
            message
                .stats
                .as_ref()
                .and_then(|stats| stats.state_id.clone())
                .map(|state_id| (state_id, index + 1))
        })
        .next_back()
    else {
        raise_notice(
            "This conversation has no saved state to fork from: turn on \"Save a state per \
             reply\" in the settings and send a message."
                .to_owned(),
        );
        return;
    };
    let user_id = source.user_id.clone();
    spawn(async move {
        match api::client::fork_state(&state_id).await {
            Ok(forked) => {
                let mut forked_conversation = source.clone();
                forked_conversation.id = api::dto::make_id("conv");
                forked_conversation.user_id = user_id;
                forked_conversation.title = format!("{} (fork)", source.title);
                forked_conversation.messages.truncate(encoded);
                forked_conversation.active_state_id = Some(forked);
                forked_conversation.state_encoded_message_count = Some(encoded);
                forked_conversation.updated_at = api::dto::unix_millis().cast_signed();
                let new_id = forked_conversation.id.clone();
                chat().update(|chat| {
                    let at = chat
                        .conversations
                        .iter()
                        .position(|conversation| conversation.id == source.id)
                        .map_or(0, |at| at + 1);
                    chat.conversations.insert(at, forked_conversation);
                    chat.active = Some(new_id);
                });
            }
            Err(error) => raise_notice(format!("Could not fork: {error}")),
        }
    });
}

/// Sends `text` as the user's next message in the conversation shown and
/// streams the reply into it. `false` when nothing was sent: the text is
/// blank, no conversation is shown, or a reply streams there already.
#[must_use]
pub fn send(text: &str) -> bool {
    let Some(conversation_id) = chat().with(|chat| chat.active.clone()) else {
        return false;
    };
    send_in(&conversation_id, text)
}

/// Sends `text` into `conversation_id`; as [`send`].
#[must_use]
pub fn send_in(conversation_id: &str, text: &str) -> bool {
    let text = text.trim();
    if text.is_empty() {
        return false;
    }
    // What the conversation holds before the message, read without changing it.
    let prepared = chat().with(|chat| {
        if chat.streaming.iter().any(|id| id == conversation_id) {
            return None;
        }
        let conversation = chat
            .conversations
            .iter()
            .find(|conversation| conversation.id == conversation_id)?;
        let fresh = conversation.history().is_empty();
        let user = ChatMessage::new(api::dto::make_id("msg"), Role::User, text);
        let reply = ChatMessage::new(api::dto::make_id("msg"), Role::Assistant, "");
        let mut history = conversation.history();
        history.push(user.clone());
        Some((history, user, reply, fresh))
    });
    let Some((history, user, reply, fresh)) = prepared else {
        return false;
    };
    chat().update(|chat| {
        edit_conversation(chat, conversation_id, |conversation| {
            conversation.messages.push(user);
            conversation.messages.push(reply.clone());
            if fresh {
                conversation.title = text.chars().take(42).collect();
            }
            conversation.updated_at = api::dto::unix_millis().cast_signed();
        });
    });
    let (mode, options) = chat().with(|chat| {
        let settings = settings().get_untracked();
        chat.conversations
            .iter()
            .find(|conversation| conversation.id == conversation_id)
            .map_or((ApiMode::Anthropic, None), |conversation| {
                (
                    conversation.api_mode,
                    Some(RequestOptions::new(conversation, &settings, false)),
                )
            })
    });
    let Some(options) = options else {
        return false;
    };
    start_reply(conversation_id, &reply.id, &history, mode, &options)
}

/// Retries the last reply of `conversation_id`: drops the trailing reply (and
/// the state it was built on) and asks again from the messages that remain.
/// `false` when there is nothing to retry or a reply streams already.
#[must_use]
pub fn retry_last(conversation_id: &str) -> bool {
    let prepared = chat().with(|chat| {
        if chat.streaming.iter().any(|id| id == conversation_id) {
            return None;
        }
        let conversation = chat
            .conversations
            .iter()
            .find(|conversation| conversation.id == conversation_id)?;
        if !conversation
            .messages
            .last()
            .is_some_and(|message| message.role == Role::Assistant)
        {
            return None;
        }
        let reply = ChatMessage::new(api::dto::make_id("msg"), Role::Assistant, "");
        Some((reply, conversation.api_mode))
    });
    let Some((reply, mode)) = prepared else {
        return false;
    };
    let history = chat().with(|chat| {
        chat.conversations
            .iter()
            .find(|conversation| conversation.id == conversation_id)
            .map_or_else(Vec::new, |conversation| {
                let mut messages = conversation.messages.clone();
                messages.pop();
                messages
                    .into_iter()
                    .filter(|message| message.error.is_none())
                    .filter(|message| {
                        message.role == Role::User
                            || !message.content.is_empty()
                            || !message.reasoning.is_empty()
                    })
                    .collect::<Vec<_>>()
            })
    });
    if history.is_empty() {
        return false;
    }
    chat().update(|chat| {
        edit_conversation(chat, conversation_id, |conversation| {
            conversation.messages.pop();
            conversation.messages.push(reply.clone());
            conversation.active_state_id = None;
            conversation.state_encoded_message_count = None;
            conversation.updated_at = api::dto::unix_millis().cast_signed();
        });
    });
    let options = chat().with(|chat| {
        let settings = settings().get_untracked();
        chat.conversations
            .iter()
            .find(|conversation| conversation.id == conversation_id)
            .map(|conversation| RequestOptions::new(conversation, &settings, false))
    });
    let Some(options) = options else {
        return false;
    };
    start_reply(conversation_id, &reply.id, &history, mode, &options)
}

/// Streams a reply into `conversation_id` from `history`, as the messages it
/// is made of and the state its last reply was built on say.
fn start_reply(
    conversation_id: &str,
    reply_id: &str,
    history: &[ChatMessage],
    mode: ApiMode,
    options: &RequestOptions,
) -> bool {
    let request = stream::build_request(
        mode,
        &url(stream::path(mode)),
        auth_headers(),
        history,
        options,
    );
    chat().update(|chat| chat.streaming.push(conversation_id.to_owned()));
    let handed_over = global::<Replies>().with(|replies| {
        replies.0.borrow().as_ref().is_some_and(|tx| {
            tx.send(Job {
                source: api::event_source(),
                conversation_id: conversation_id.to_owned(),
                reply_id: reply_id.to_owned(),
                mode,
                request,
            })
            .is_ok()
        })
    });
    if !handed_over {
        fail(
            conversation_id,
            reply_id,
            "No reply runner: the root did not start one.".to_owned(),
        );
        return false;
    }
    true
}

/// Stops the reply streaming into `conversation_id`, or into the one shown;
/// its connection ends with the task.
pub fn stop(conversation_id: Option<&str>) {
    let target = conversation_id
        .map(str::to_owned)
        .or_else(|| chat().with(|chat| chat.active.clone()));
    let Some(target) = target else {
        return;
    };
    let was_streaming = chat().with(|chat| chat.streaming.contains(&target));
    if !was_streaming {
        return;
    }
    if let Some(task) = chat_tasks().with(|tasks| tasks.0.borrow_mut().remove(&target)) {
        task.cancel();
    }
    chat().update(|chat| {
        chat.streaming.retain(|id| id != &target);
        edit_conversation(chat, &target, |conversation| {
            if let Some(reply) = conversation.messages.last_mut()
                && reply.role == Role::Assistant
                && reply.content.is_empty()
                && reply.reasoning.is_empty()
                && reply.error.is_none()
            {
                reply.error = Some("Stopped".to_owned());
            }
            conversation.updated_at = api::dto::unix_millis().cast_signed();
        });
    });
    save_conversation(&target);
}

/// Saves a conversation to the server (the key aside), and the users' counts
/// with it.
fn save_conversation(id: &str) {
    let Some(conversation) = chat().with(|chat| {
        chat.conversations
            .iter()
            .find(|conversation| conversation.id == id)
            .cloned()
    }) else {
        return;
    };
    if !chat().with(|chat| chat.persistent) {
        return;
    }
    spawn(async move {
        if let Err(error) = api::client::save_conversation(&conversation).await {
            raise_notice(format!("Could not save the conversation: {error}"));
        } else {
            load_users().await;
        }
    });
}

fn edit_conversation(chat: &mut ChatState, id: &str, edit: impl FnOnce(&mut Conversation)) {
    if let Some(conversation) = chat
        .conversations
        .iter_mut()
        .find(|conversation| conversation.id == id)
    {
        edit(conversation);
    }
}

fn edit_message(conversation_id: &str, reply_id: &str, edit: impl FnOnce(&mut ChatMessage)) {
    chat().update(|chat| {
        edit_conversation(chat, conversation_id, |conversation| {
            if let Some(reply) = conversation
                .messages
                .iter_mut()
                .find(|message| message.id == reply_id)
            {
                edit(reply);
            }
        });
    });
}

fn fail(conversation_id: &str, reply_id: &str, message: String) {
    edit_message(conversation_id, reply_id, |reply| {
        reply.error.replace(message);
    });
    finish(conversation_id);
}

fn finish(conversation_id: &str) {
    chat().update(|chat| {
        chat.streaming.retain(|id| id != conversation_id);
        edit_conversation(chat, conversation_id, |conversation| {
            conversation.updated_at = api::dto::unix_millis().cast_signed();
        });
    });
    chat_tasks().with(|tasks| tasks.0.borrow_mut().remove(conversation_id));
    save_conversation(conversation_id);
}

/// A reply to stream, as [`send_in`] hands it to the runner [`start_replies`]
/// started.
struct Job {
    source: SharedEventSource,
    conversation_id: String,
    reply_id: String,
    mode: ApiMode,
    request: StreamRequest,
}

/// Where [`send_in`] hands a reply to the runner, once the root started it.
#[derive(Default)]
struct Replies(Rc<RefCell<Option<mpsc::UnboundedSender<Job>>>>);

/// The task streaming each conversation's reply, to cancel it.
#[derive(Default)]
struct ChatTasks(Rc<RefCell<HashMap<String, Spawned<()>>>>);

impl fmt::Debug for ChatTasks {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ChatTasks(..)")
    }
}

fn chat_tasks() -> Signal<ChatTasks> {
    global()
}

/// Streams the replies the user sends, for as long as the root lives. A
/// reply's task belongs to the root, not to the button that sent it: the
/// composer swaps Send for Stop the moment a reply starts, which disposes
/// the branch the button is in, and a task owned by that branch would be
/// cancelled with it. The task ends with the owner that started it.
#[must_use]
pub fn start_replies() -> Spawned<()> {
    let (tx, mut rx) = mpsc::unbounded_channel::<Job>();
    global::<Replies>().with(|replies| replies.0.replace(Some(tx)));
    spawn(async move {
        while let Some(job) = rx.recv().await {
            let conversation_id = job.conversation_id.clone();
            let task = spawn(async move { run_reply(job).await });
            chat_tasks().with(|tasks| {
                tasks.0.borrow_mut().insert(conversation_id, task);
            });
        }
    })
}

/// What one segment of a reply measured, to stitch the stats of several.
#[derive(Debug, Default)]
struct SegmentStats {
    first_token: Option<Instant>,
    thinking_started: Option<Instant>,
    thinking_ended: Option<Instant>,
    input_tokens: u64,
    cached_tokens: u64,
    output_tokens: u64,
    stop_reason: Option<String>,
    state_id: Option<String>,
    response_id: Option<String>,
}

/// Streams a reply, stitching up to [`MAX_AUTO_CONTINUES`] continuations when
/// each runs out of tokens (the web Studio's Assistant Prefill), then saves
/// the conversation.
async fn run_reply(job: Job) {
    let Job {
        source,
        conversation_id,
        reply_id,
        mode,
        mut request,
    } = job;
    let total_start = Instant::now();
    let mut totals = SegmentStats::default();
    let mut first_ttft: Option<Duration> = None;
    let mut thinking_total = Duration::ZERO;
    for segment in 0..=MAX_AUTO_CONTINUES {
        // A failed reply says why itself; the conversation is saved with it.
        let Ok(stats) = stream_segment(&source, request, mode, &conversation_id, &reply_id).await
        else {
            return;
        };
        if first_ttft.is_none() {
            first_ttft = stats
                .first_token
                .map(|first| first.duration_since(total_start));
        }
        if let (Some(from), Some(to)) = (stats.thinking_started, stats.thinking_ended) {
            thinking_total += to.duration_since(from);
        }
        totals.input_tokens = stats.input_tokens;
        totals.cached_tokens = stats.cached_tokens;
        totals.output_tokens += stats.output_tokens;
        totals.stop_reason.clone_from(&stats.stop_reason);
        if stats.state_id.is_some() {
            totals.state_id.clone_from(&stats.state_id);
        }
        if stats.response_id.is_some() {
            totals.response_id.clone_from(&stats.response_id);
        }
        if !is_truncated(stats.stop_reason.as_deref()) {
            break;
        }
        if segment == MAX_AUTO_CONTINUES {
            break;
        }
        // Continue the reply: the history with the partial reply goes again,
        // as a prefill continuation.
        let conversation = current_conversation(&conversation_id);
        let continued = RequestOptions::new(&conversation, &settings().get_untracked(), true);
        request = stream::build_request(
            mode,
            &url(stream::path(mode)),
            auth_headers(),
            &conversation.history(),
            &continued,
        );
    }
    let total = total_start.elapsed();
    let first = first_ttft.unwrap_or(total);
    let decode = total.saturating_sub(first).as_secs_f64().max(1e-4);
    let completion = totals.output_tokens;
    #[allow(clippy::cast_precision_loss)] // token counts as a rate
    let tok_per_sec = if completion > 1 {
        f64::from(u32::try_from(completion - 1).unwrap_or(u32::MAX)) / decode
    } else {
        f64::from(u32::try_from(completion).unwrap_or(u32::MAX)) / total.as_secs_f64().max(1e-4)
    };
    edit_message(&conversation_id, &reply_id, |reply| {
        reply.stats = Some(api::dto::MessageStats {
            ttft_ms: first.as_secs_f64() * 1000.0,
            tok_per_sec,
            prompt_tokens: totals.input_tokens,
            cached_tokens: totals.cached_tokens,
            completion_tokens: completion,
            thinking_duration_ms: (thinking_total > Duration::ZERO)
                .then_some(thinking_total.as_secs_f64() * 1000.0),
            finish_reason: totals.stop_reason.clone(),
            state_id: totals.state_id.clone(),
            response_id: totals.response_id.clone(),
        });
    });
    if let Some(state_id) = totals.state_id.as_deref() {
        let encoded = chat().with(|chat| {
            chat.conversations
                .iter()
                .find(|conversation| conversation.id == conversation_id)
                .map_or(0, |conversation| conversation.messages.len())
        });
        chat().update(|chat| {
            edit_conversation(chat, &conversation_id, |conversation| {
                conversation.active_state_id = Some(state_id.to_owned());
                conversation.state_encoded_message_count = Some(encoded);
            });
        });
    }
    finish(&conversation_id);
}

/// The conversation a reply streams into, for its options.
fn current_conversation(conversation_id: &str) -> Conversation {
    chat()
        .with(|chat| {
            chat.conversations
                .iter()
                .find(|conversation| conversation.id == conversation_id)
                .cloned()
        })
        .unwrap_or_else(|| Conversation::new("default", "qwen4-instant", ApiMode::Anthropic))
}

/// Reads one segment's stream into the reply; what it measured, or `Err`
/// once the reply was marked failed.
async fn stream_segment(
    source: &SharedEventSource,
    request: StreamRequest,
    mode: ApiMode,
    conversation_id: &str,
    reply_id: &str,
) -> Result<SegmentStats, ()> {
    let mut stats = SegmentStats::default();
    let mut events = source.open(request);
    while let Some(item) = events.recv().await {
        match item {
            Ok(event) => {
                for event in stream::reduce(mode, &event) {
                    match event {
                        StreamEvent::Started {
                            input_tokens,
                            cached_tokens,
                        } => {
                            stats.input_tokens = input_tokens;
                            stats.cached_tokens = cached_tokens;
                        }
                        StreamEvent::Thinking(text) => {
                            stats.first_token.get_or_insert_with(Instant::now);
                            stats.thinking_started.get_or_insert_with(Instant::now);
                            edit_message(conversation_id, reply_id, |reply| {
                                reply.reasoning.push_str(&text);
                            });
                        }
                        StreamEvent::Text(text) => {
                            stats.first_token.get_or_insert_with(Instant::now);
                            if stats.thinking_started.is_some() {
                                stats.thinking_ended.get_or_insert_with(Instant::now);
                            }
                            edit_message(conversation_id, reply_id, |reply| {
                                reply.content.push_str(&text);
                            });
                        }
                        StreamEvent::Finished {
                            output_tokens,
                            stop_reason,
                            state_id,
                            response_id,
                        } => {
                            if output_tokens > 0 {
                                stats.output_tokens = output_tokens;
                            }
                            stats.stop_reason = stop_reason;
                            stats.state_id = state_id;
                            stats.response_id = response_id;
                        }
                        StreamEvent::Failed(message) => {
                            fail(conversation_id, reply_id, message);
                            return Err(());
                        }
                        StreamEvent::Done => return Ok(stats),
                    }
                }
            }
            Err(error) => {
                fail(conversation_id, reply_id, error.to_string());
                return Err(());
            }
        }
    }
    if stats.stop_reason.is_some() {
        // A stream that closed after its finish, without a terminal event.
        return Ok(stats);
    }
    fail(
        conversation_id,
        reply_id,
        "Stream terminated unexpectedly before message completion".to_owned(),
    );
    Err(())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn test_should_mount_a_tab_once_and_keep_the_first_mounted() {
        let mounted = Mounted::default().mount(Tab::Runtime).mount(Tab::Runtime);
        assert!(mounted.has(Tab::Chat));
        assert!(mounted.has(Tab::Runtime));
        assert!(!mounted.has(Tab::Svg));
        assert!(Tab::ALL.into_iter().all(Tab::available));
    }

    #[test]
    fn test_should_grow_the_pause_between_reconnects_up_to_thirty_seconds() {
        let mut pause = Pause::default();
        assert_eq!(pause.next(), Duration::from_secs(1));
        assert_eq!(pause.next(), Duration::from_secs(2));
        assert_eq!(pause.next(), Duration::from_secs(5));
        assert_eq!(pause.next(), Duration::from_secs(30));
        assert_eq!(pause.next(), Duration::from_secs(30));
    }

    #[test]
    fn test_should_redact_the_api_key_in_debug_output() {
        let config = ServerConfig {
            base_url: "http://127.0.0.1:8420".to_owned(),
            api_key: "secret".to_owned(),
            user_id: "default".to_owned(),
        };
        let shown = format!("{config:?}");
        assert!(!shown.contains("secret"));
        assert!(shown.contains("<redacted>"));
    }

    #[test]
    fn test_should_count_the_jobs_still_running() {
        let job = |state| JobRecord {
            id: "j".to_owned(),
            capability: "music".to_owned(),
            model_id: "m".to_owned(),
            state,
            progress: 0.0,
            stage: String::new(),
            artifact_id: None,
            error: None,
            created_at_unix_s: None,
        };
        let jobs = vec![
            job(api::dto::JobState::Running),
            job(api::dto::JobState::Completed),
            job(api::dto::JobState::Queued),
            job(api::dto::JobState::Failed),
        ];
        assert_eq!(active_job_count(&jobs), 2);
    }
}
