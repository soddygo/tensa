//! The app's state: what `main` handed it, the server it talks to, the
//! shell's tab, the runtime as the server reports it, and the chat. Plain
//! functions over a few globals (one per surface, so every test has its own);
//! nothing outside writes a signal these functions do not write.

use std::{cell::RefCell, fmt, rc::Rc, sync::OnceLock, time::Duration};

use nsh_core::prelude::*;
use tokio::sync::mpsc;

use crate::api::{
    self,
    anthropic::{Message, RequestOptions, Role, StreamEvent},
    dto::{ModelSnapshot, ModelState, RuntimeEventPayload, RuntimeSnapshot},
    sse::{SharedEventSource, SseEvent, StreamRequest},
};

/// The server a `tensa serve` with no arguments listens on.
pub const DEFAULT_SERVER: &str = "http://127.0.0.1:8420";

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
            user_id: "default".to_owned(),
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
        matches!(self, Tab::Chat | Tab::Runtime)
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
    pub status: Option<crate::api::dto::RuntimeStatus>,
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

/// Keeps the runtime state current: reads the two endpoints once, then
/// follows `/v1/runtime/events`, opening the stream again with a pause that
/// grows when it ends. The task ends with the owner that started it.
#[must_use]
pub fn watch_runtime() -> Spawned<()> {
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

fn stream_headers() -> Vec<(String, String)> {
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

/// How long to wait before opening the stream again: 1 s, 2 s, 5 s, then
/// 30 s.
#[derive(Debug, Clone, Copy)]
struct Pause {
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
    fn next(&mut self) -> Duration {
        let delay = self.delay;
        self.delay = match delay.as_secs() {
            1 => Duration::from_secs(2),
            2 => Duration::from_secs(5),
            _ => Duration::from_secs(30),
        };
        delay
    }
}

// --- The chat ----------------------------------------------------------------

/// One message of the conversation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatItem {
    /// Its id, unique in the app.
    pub id: u64,
    /// Who said it.
    pub role: Role,
    /// The text.
    pub content: String,
    /// The model's reasoning, when it thought aloud.
    pub reasoning: String,
    /// Why the reply failed, when it did.
    pub error: Option<String>,
}

/// The conversation and its streaming reply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatState {
    /// The messages, oldest first.
    pub items: Vec<ChatItem>,
    /// The reply being streamed, by id.
    pub streaming: Option<u64>,
    /// The id the next message takes.
    pub next_id: u64,
}

impl Default for ChatState {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            streaming: None,
            next_id: 1,
        }
    }
}

/// The conversation.
#[must_use]
pub fn chat() -> Signal<ChatState> {
    global()
}

/// A reply to stream, as [`send`] hands it to the runner [`start_replies`]
/// started.
struct Job {
    source: SharedEventSource,
    request: StreamRequest,
    reply_id: u64,
}

/// Where [`send`] hands a reply to the runner, once the root started it.
#[derive(Default)]
struct Replies(Rc<RefCell<Option<mpsc::UnboundedSender<Job>>>>);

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
            let task = spawn(async move { run_reply(job.source, job.request, job.reply_id).await });
            chat_task().with(|slot| slot.0.replace(Some(task)));
        }
    })
}

/// The task streaming the reply, to cancel it.
#[derive(Default)]
struct ChatTask(Rc<RefCell<Option<Spawned<()>>>>);

impl fmt::Debug for ChatTask {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ChatTask(..)")
    }
}

#[must_use]
fn chat_task() -> Signal<ChatTask> {
    global()
}

/// Sends `text` as the user's next message and streams the reply into the
/// conversation. `false` when nothing was sent: the text is blank, or a
/// reply is still streaming.
#[must_use]
pub fn send(text: &str) -> bool {
    let text = text.trim();
    if text.is_empty() || chat().with(|chat| chat.streaming.is_some()) {
        return false;
    }
    let history = chat().with(|chat| history(chat, text));
    let reply_id = chat().with(|chat| chat.next_id + 1);
    chat().update(|chat| {
        chat.items.push(ChatItem {
            id: chat.next_id,
            role: Role::User,
            content: text.to_owned(),
            reasoning: String::new(),
            error: None,
        });
        chat.items.push(ChatItem {
            id: reply_id,
            role: Role::Assistant,
            content: String::new(),
            reasoning: String::new(),
            error: None,
        });
        chat.next_id = reply_id + 1;
        chat.streaming = Some(reply_id);
    });
    let request = crate::api::anthropic::build_request(
        &url("/v1/messages"),
        auth_headers(),
        &history,
        &RequestOptions::default(),
    );
    let handed_over = global::<Replies>().with(|replies| {
        replies.0.borrow().as_ref().is_some_and(|tx| {
            tx.send(Job {
                source: api::event_source(),
                request,
                reply_id,
            })
            .is_ok()
        })
    });
    if !handed_over {
        // No runner: the root did not start one. The conversation is as it was.
        chat().update(|chat| {
            chat.items.truncate(chat.items.len().saturating_sub(2));
            chat.streaming = None;
        });
    }
    handed_over
}

/// The messages the API takes for `text` following the conversation so far:
/// a failed reply is left out, and so is a reply with neither text nor
/// reasoning.
fn history(chat: &ChatState, text: &str) -> Vec<Message> {
    let mut history: Vec<Message> = chat
        .items
        .iter()
        .filter(|item| item.error.is_none())
        .filter(|item| {
            item.role == Role::User || !item.content.is_empty() || !item.reasoning.is_empty()
        })
        .map(|item| Message {
            role: item.role,
            content: item.content.clone(),
            reasoning: (!item.reasoning.is_empty()).then(|| item.reasoning.clone()),
        })
        .collect();
    history.push(Message {
        role: Role::User,
        content: text.trim().to_owned(),
        reasoning: None,
    });
    history
}

/// Stops the reply being streamed; its connection ends with the task.
pub fn stop() {
    if let Some(task) = chat_task().with(|slot| slot.0.replace(None)) {
        task.cancel();
    }
    chat().update(|chat| {
        if let Some(reply_id) = chat.streaming.take()
            && let Some(item) = chat.items.iter_mut().find(|item| item.id == reply_id)
            && item.content.is_empty()
            && item.reasoning.is_empty()
        {
            item.error = Some("Stopped".to_owned());
        }
    });
}

async fn run_reply(source: SharedEventSource, request: StreamRequest, reply_id: u64) {
    let mut events = source.open(request);
    while let Some(item) = events.recv().await {
        match item {
            Ok(event) => {
                for event in crate::api::anthropic::reduce(&event) {
                    let done = matches!(event, StreamEvent::Done);
                    apply(reply_id, event);
                    if done {
                        // The reply is complete: the composer is free now, not when the
                        // server closes the socket. Dropping `events` ends the request.
                        finish(reply_id);
                        return;
                    }
                }
            }
            Err(error) => {
                fail(reply_id, error.to_string());
                return;
            }
        }
    }
    fail(
        reply_id,
        "Stream terminated unexpectedly before message completion".to_owned(),
    );
}

fn finish(reply_id: u64) {
    chat().update(|chat| {
        if chat.streaming == Some(reply_id) {
            chat.streaming = None;
        }
    });
}

fn apply(reply_id: u64, event: StreamEvent) {
    chat().update(|chat| {
        let Some(item) = chat.items.iter_mut().find(|item| item.id == reply_id) else {
            return;
        };
        match event {
            StreamEvent::Text(text) => item.content.push_str(&text),
            StreamEvent::Thinking(text) => item.reasoning.push_str(&text),
            StreamEvent::Failed(message) => item.error = Some(message),
            StreamEvent::Started { .. } | StreamEvent::Finished { .. } | StreamEvent::Done => {}
        }
    });
}

fn fail(reply_id: u64, message: String) {
    chat().update(|chat| {
        if let Some(item) = chat.items.iter_mut().find(|item| item.id == reply_id) {
            item.error = Some(message);
        }
        chat.streaming = None;
    });
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn item(id: u64, role: Role, content: &str, reasoning: &str, error: Option<&str>) -> ChatItem {
        ChatItem {
            id,
            role,
            content: content.to_owned(),
            reasoning: reasoning.to_owned(),
            error: error.map(str::to_owned),
        }
    }

    #[test]
    fn test_should_mount_a_tab_once_and_keep_the_first_mounted() {
        let mounted = Mounted::default().mount(Tab::Runtime).mount(Tab::Runtime);
        assert!(mounted.has(Tab::Chat));
        assert!(mounted.has(Tab::Runtime));
        assert!(!mounted.has(Tab::Svg));
        assert!(!Tab::Svg.available());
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
    fn test_should_build_the_history_without_failed_or_empty_replies_and_with_the_new_text() {
        let chat = ChatState {
            items: vec![
                item(1, Role::User, "Hi", "", None),
                item(2, Role::Assistant, "", "", Some("boom")),
                item(3, Role::Assistant, "", "", None),
                item(4, Role::Assistant, "Hello", "thinking...", None),
            ],
            streaming: None,
            next_id: 5,
        };
        let history = history(&chat, " And?");
        assert_eq!(
            history,
            vec![
                Message {
                    role: Role::User,
                    content: "Hi".to_owned(),
                    reasoning: None
                },
                Message {
                    role: Role::Assistant,
                    content: "Hello".to_owned(),
                    reasoning: Some("thinking...".to_owned())
                },
                Message {
                    role: Role::User,
                    content: "And?".to_owned(),
                    reasoning: None
                },
            ]
        );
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
}
