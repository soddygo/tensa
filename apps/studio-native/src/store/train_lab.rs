//! The Advanced API Lab's state: the sessions it opens and the one it
//! follows, what that session's stream says, a step run by hand, the adapter
//! exported, and a sample from the base and the tuned weights. Its errors
//! and notices go to the page's own, as the wizard's do.

use std::{cell::RefCell, rc::Rc, time::Duration};

use nsh_core::prelude::*;

use crate::{
    api::{
        self, encode_path,
        sse::{SseEvent, StreamRequest},
        train::{
            CreateSessionRequest, ForwardBackwardRequest, OptimStepResult, SampleRequest,
            SampledCompletion, TrainEventRecord, TrainSessionInfo,
            create_session as request_session, delete_session as remove_session, export_session,
            forward_backward, optim_step, sample,
        },
    },
    store::{
        Pause, spawn_app, spawn_app_task, stream_headers,
        train::{self, refresh_now},
        url,
    },
};

/// How long a stream must hold to count as sound, so that the next one is
/// opened soon after it goes rather than after a long pause.
const HEALTHY_STREAM: Duration = Duration::from_secs(10);

/// The most events of a session's stream kept, and the most points of its
/// curve.
const EVENTS_KEPT: usize = 80;
const POINTS_KEPT: usize = 200;

/// The base's quantization, as the lab's select words it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BaseQuant {
    /// A quarter of the memory: the least a single GPU needs.
    #[default]
    Q4,
    /// Nearly the full precision, at half the memory.
    Q8,
    /// The full precision.
    Bf16,
}

impl BaseQuant {
    /// The choices with the select's words for them and the wire's.
    pub const CHOICES: [(Self, &'static str, &'static str); 3] = [
        (Self::Q4, "Q4 QLoRA (smallest VRAM)", "q4"),
        (Self::Q8, "Q8 QLoRA", "q8"),
        (Self::Bf16, "BF16 Full Base", "bf16"),
    ];

    /// The wire's word for it.
    #[must_use]
    pub fn wire(self) -> &'static str {
        self.choice().2
    }

    /// The one the wire names, when it names one.
    #[must_use]
    pub fn from_wire(wire: &str) -> Option<Self> {
        Self::CHOICES
            .iter()
            .find(|(_, _, known)| *known == wire)
            .map(|(quant, _, _)| *quant)
    }

    fn choice(self) -> &'static (Self, &'static str, &'static str) {
        Self::CHOICES
            .iter()
            .find(|(quant, _, _)| *quant == self)
            .unwrap_or(&Self::CHOICES[0])
    }
}

/// Which of a session's measures its chart draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Chart {
    /// The error a backward pass found.
    #[default]
    Loss,
    /// The gradient's norm an optimizer step clipped.
    GradNorm,
}

impl Chart {
    /// What the chart draws, as its title says.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Loss => "Mean NLL Loss",
            Self::GradNorm => "Global L2 Grad Norm",
        }
    }

    /// The event whose measure the chart draws.
    const fn kind(self) -> &'static str {
        match self {
            Self::Loss => "forward_backward",
            Self::GradNorm => "optim_step",
        }
    }

    /// The measure's name in that event's data, as the server words it.
    const fn measure(self) -> &'static str {
        match self {
            Self::Loss => "meanNll",
            Self::GradNorm => "gradNorm",
        }
    }

    /// The point the event's `value` draws at `step`.
    const fn point(self, step: u64, value: f64) -> MetricPoint {
        match self {
            Self::Loss => MetricPoint {
                step,
                loss: Some(value),
                grad_norm: None,
            },
            Self::GradNorm => MetricPoint {
                step,
                loss: None,
                grad_norm: Some(value),
            },
        }
    }
}

/// One measure of a session at a step: the error a backward pass found, or
/// the gradient's norm an optimizer step clipped.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MetricPoint {
    /// The step the session was at.
    pub step: u64,
    /// The mean NLL of a backward pass, when it was one.
    pub loss: Option<f64>,
    /// The gradient's L2 norm of an optimizer step, when it was one.
    pub grad_norm: Option<f64>,
}

/// The Advanced API Lab's state.
#[allow(clippy::struct_excessive_bools)] // a form of switches, and flags for work under way
#[derive(Debug, Clone, PartialEq)]
pub struct LabState {
    // --- What a session is opened with ---
    /// A model directory, or a preset the server knows.
    pub model_input: String,
    /// The base's quantization.
    pub quant: BaseQuant,
    /// The adapter's rank, as typed.
    pub rank: String,
    /// How much faster the adapter's `B` matrices learn than its `A`, as
    /// typed.
    pub lora_plus: String,
    /// Whether the optimizer keeps its state in eight bits.
    pub optim_8bit: bool,
    /// Whether a session is being opened.
    pub creating: bool,

    // --- What the selected session's stream says ---
    /// Its events, the newest first.
    pub events: Vec<TrainEventRecord>,
    /// Its measures, each at its step.
    pub metrics: Vec<MetricPoint>,
    /// Which measure the chart draws.
    pub chart: Chart,

    // --- A step run by hand, and the export ---
    /// What the model is given.
    pub step_prompt: String,
    /// What it is taught to answer.
    pub step_completion: String,
    /// The learning rate, as typed.
    pub step_lr: String,
    /// Whether the step is running.
    pub stepping: bool,
    /// Where the adapter is written.
    pub export_dir: String,
    /// Whether it is being written.
    pub exporting: bool,

    // --- A sample from the base weights and from the tuned ones ---
    /// The prompt both are given.
    pub ab_prompt: String,
    /// The most tokens each may write, as typed.
    pub ab_max_tokens: String,
    /// Whether they are being sampled.
    pub ab_busy: bool,
    /// What the base weights wrote.
    pub ab_base: Option<SampledCompletion>,
    /// What the tuned weights wrote.
    pub ab_lora: Option<SampledCompletion>,
}

/// The Advanced API Lab's state.
#[must_use]
pub fn lab() -> Signal<LabState> {
    global()
}

/// Changes the lab's state in place.
pub fn update(change: impl FnOnce(&mut LabState) + 'static) {
    lab().update(change);
}

impl Default for LabState {
    fn default() -> Self {
        Self {
            model_input: "deepseek-r1-1.5b".to_owned(),
            quant: BaseQuant::Q4,
            rank: "16".to_owned(),
            lora_plus: "4.0".to_owned(),
            optim_8bit: true,
            creating: false,

            events: Vec::new(),
            metrics: Vec::new(),
            chart: Chart::Loss,

            step_prompt: "What is the capital of France?".to_owned(),
            step_completion: " The capital of France is Paris.".to_owned(),
            step_lr: "3e-4".to_owned(),
            stepping: false,
            export_dir: "./peft_studio_export".to_owned(),
            exporting: false,

            ab_prompt: "What is the capital of France?".to_owned(),
            ab_max_tokens: "48".to_owned(),
            ab_busy: false,
            ab_base: None,
            ab_lora: None,
        }
    }
}

/// The session the lab follows, as the page has it now.
#[must_use]
pub fn selected() -> Option<TrainSessionInfo> {
    train::train().with(|state| {
        state
            .sessions
            .iter()
            .find(|session| Some(&session.session_id) == state.selected_session.as_ref())
            .cloned()
    })
}

/// Opens a session on the model and the settings, follows it, and has the
/// server's models read again.
pub fn create_session() {
    let Some(request) = lab().with(create_request) else {
        return;
    };
    train::set_error(None);
    train::set_notice(None);
    lab().update(|state| state.creating = true);
    spawn_app(async move {
        let answered = request_session(&request).await;
        lab().update(|state| state.creating = false);
        match answered {
            Ok(created) => {
                let notice = format!("Session {} ready on {}", created.session_id, created.device);
                lab().update(|state| {
                    state.metrics.clear();
                    state.events.clear();
                });
                train::select_session(&created.session_id);
                refresh_now().await;
                crate::store::refresh_runtime();
                train::set_notice(Some(notice));
            }
            Err(error) => train::set_error(Some(error.to_string())),
        }
    });
}

/// What opening a session asks for; none when no model is named. A number
/// that is not one, or is zero, is the web Studio's own for the field.
#[must_use]
pub fn create_request(state: &LabState) -> Option<CreateSessionRequest> {
    let model = state.model_input.trim().to_owned();
    if model.is_empty() {
        return None;
    }
    Some(CreateSessionRequest {
        model,
        quant: state.quant.wire().to_owned(),
        rank: whole(&state.rank).unwrap_or(16),
        lora_plus: decimal(&state.lora_plus).unwrap_or(1.0),
        optim_8bit: state.optim_8bit,
    })
}

/// Closes session `id` and releases its GPU memory, and has the server's
/// models read again.
pub fn delete_session(id: &str) {
    let id = id.to_owned();
    train::set_error(None);
    spawn_app(async move {
        match remove_session(&id).await {
            Ok(()) => {
                train::set_notice(Some(format!(
                    "Closed session {id} and released GPU memory."
                )));
                refresh_now().await;
                crate::store::refresh_runtime();
            }
            Err(error) => train::set_error(Some(error.to_string())),
        }
    });
}

/// Runs one step by hand on the session followed: a backward pass over the
/// pair typed, then an optimizer step at the learning rate typed.
pub fn run_step() {
    let Some(session_id) = selected().map(|session| session.session_id) else {
        return;
    };
    train::set_error(None);
    train::set_notice(None);
    lab().update(|state| state.stepping = true);
    spawn_app(async move {
        let stepped = step(&session_id).await;
        lab().update(|state| state.stepping = false);
        match stepped {
            Ok((mean_nll, step)) => {
                let notice = format!(
                    "Step {} complete: mean_nll={mean_nll:.4}, grad_norm={:.3}",
                    step.step, step.grad_norm
                );
                train::set_notice(Some(notice));
                refresh_now().await;
            }
            Err(error) => train::set_error(Some(error)),
        }
    });
}

/// The step itself: the mean NLL the backward pass found and what the
/// optimizer's did.
async fn step(session_id: &str) -> Result<(f64, OptimStepResult), String> {
    let (lr_text, prompt, completion) = lab().with(|state| {
        (
            state.step_lr.clone(),
            state.step_prompt.clone(),
            state.step_completion.clone(),
        )
    });
    let lr = learning_rate(&lr_text)?;
    let backward = forward_backward(
        session_id,
        &ForwardBackwardRequest::one(&prompt, &completion),
    )
    .await
    .map_err(|error| error.to_string())?;
    let step = optim_step(session_id, lr)
        .await
        .map_err(|error| error.to_string())?;
    Ok((backward.mean_nll, step))
}

/// The learning rate as typed.
///
/// # Errors
///
/// When it is not a positive number, with the web Studio's reason.
pub fn learning_rate(words: &str) -> Result<f64, String> {
    words
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|lr| lr.is_finite() && *lr > 0.0)
        .ok_or_else(|| "Learning rate must be a positive number (e.g. 3e-4)".to_owned())
}

/// Writes the session's adapter, as a Hugging Face PEFT directory, where the
/// field says.
pub fn export() {
    let Some(session_id) = selected().map(|session| session.session_id) else {
        return;
    };
    let Some(out_dir) = lab().with(|state| trimmed(&state.export_dir)) else {
        return;
    };
    train::set_error(None);
    train::set_notice(None);
    lab().update(|state| state.exporting = true);
    spawn_app(async move {
        let written = export_session(&session_id, &out_dir).await;
        lab().update(|state| state.exporting = false);
        match written {
            Ok(()) => train::set_notice(Some(format!(
                "Exported standard HuggingFace PEFT adapter to {out_dir}"
            ))),
            Err(error) => train::set_error(Some(error.to_string())),
        }
    });
}

/// Samples the prompt from the base weights and from the tuned ones, each
/// greedily, and shows what each wrote.
pub fn compare() {
    let Some(session_id) = selected().map(|session| session.session_id) else {
        return;
    };
    let (prompt, max_new_tokens) = lab().with(|state| {
        (
            state.ab_prompt.clone(),
            whole(&state.ab_max_tokens).unwrap_or(48),
        )
    });
    train::set_error(None);
    lab().update(|state| state.ab_busy = true);
    spawn_app(async move {
        // The tuned weights are sampled once the base's have answered.
        let answered = match sample(
            &session_id,
            &SampleRequest::one(&prompt, max_new_tokens, "base"),
        )
        .await
        {
            Ok(base) => sample(
                &session_id,
                &SampleRequest::one(&prompt, max_new_tokens, "current"),
            )
            .await
            .map(|lora| (base, lora)),
            Err(error) => Err(error),
        };
        lab().update(|state| state.ab_busy = false);
        match answered {
            Ok((base, lora)) => lab().update(move |state| {
                state.ab_base = base.completions.into_iter().next();
                state.ab_lora = lora.completions.into_iter().next();
            }),
            Err(error) => train::set_error(Some(error.to_string())),
        }
    });
}

/// Shows which of the session's measures the chart draws.
pub fn set_chart(chart: Chart) {
    lab().update(move |state| state.chart = chart);
}

/// The curve the chart draws: the points of the measure it shows, in the
/// order they came.
#[must_use]
pub fn chart_points(state: &LabState) -> Vec<(u64, f64)> {
    state
        .metrics
        .iter()
        .filter_map(|point| match state.chart {
            Chart::Loss => point.loss,
            Chart::GradNorm => point.grad_norm,
        })
        .filter(|value| value.is_finite())
        .enumerate()
        .map(|(index, value)| (index_to_step(state, index), value))
        .collect()
}

/// The step of the `index`th point of the measure shown.
fn index_to_step(state: &LabState, index: usize) -> u64 {
    state
        .metrics
        .iter()
        .filter(|point| match state.chart {
            Chart::Loss => point.loss.is_some(),
            Chart::GradNorm => point.grad_norm.is_some(),
        })
        .nth(index)
        .map_or(0, |point| point.step)
}

/// The latest measure of the kind the chart shows, when one came.
#[must_use]
pub fn latest(state: &LabState, chart: Chart) -> Option<f64> {
    let point = state.metrics.iter().rev().find(|point| match chart {
        Chart::Loss => point.loss.is_some(),
        Chart::GradNorm => point.grad_norm.is_some(),
    })?;
    match chart {
        Chart::Loss => point.loss,
        Chart::GradNorm => point.grad_norm,
    }
}

/// A whole number typed in a field; none when it is not one.
fn whole(words: &str) -> Option<usize> {
    words.trim().parse().ok()
}

/// A decimal number typed in a field; none when it is not one, or is zero,
/// as the web Studio's `Number(...) || default` reads it.
fn decimal(words: &str) -> Option<f64> {
    words
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|number| number.is_finite() && *number != 0.0)
}

/// `text` without the air around it; none when nothing is left.
fn trimmed(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

// --- What the selected session's stream says --------------------------------

/// The task following a session's events, and the session it follows.
type Following = Option<(String, Spawned<()>)>;

/// The lab's one long task by handle: the one following the selected
/// session's events, with the session it follows. Kept by handle so that
/// following another session lets this one go.
#[derive(Default)]
struct Tasks(Rc<RefCell<Following>>);

fn tasks() -> Signal<Tasks> {
    global()
}

/// Follows the session that is selected when it is not the one followed:
/// the session before is let go, and the new one's events are heard until
/// it closes. Called as the lists are read, so that a session closed
/// elsewhere, or a new one chosen, is followed or let go.
pub fn follow_selected() {
    let selected = train::train().with(|state| state.selected_session.clone());
    let followed = tasks().with(|tasks| tasks.0.borrow().as_ref().map(|(id, _)| id.clone()));
    if selected == followed {
        return;
    }
    let before = tasks().with(|tasks| tasks.0.borrow_mut().take());
    if let Some((_, task)) = before {
        task.cancel();
    }
    let Some(session_id) = selected else {
        return;
    };
    let task = spawn_app_task(follow(session_id.clone()));
    tasks().with(|tasks| *tasks.0.borrow_mut() = Some((session_id, task)));
}

/// Whether `session_id` is the session selected now.
fn still_selected(session_id: &str) -> bool {
    train::train().with(|state| state.selected_session.as_deref() == Some(session_id))
}

/// Hears a session's events until it closes. A stream that goes before
/// that is opened again after a pause, unless the lists read meanwhile say
/// another session is the one to follow.
async fn follow(session_id: String) {
    let mut pause = Pause::default();
    loop {
        let opened = std::time::Instant::now();
        let request = StreamRequest::get(
            url(&format!(
                "/v1/train/sessions/{}/events",
                encode_path(&session_id)
            )),
            stream_headers(),
        );
        let mut events = api::event_source().open(request);
        let mut closed = false;
        let mut refused = false;
        while let Some(item) = events.recv().await {
            match item {
                Ok(event) => {
                    if apply_event(&event) {
                        closed = true;
                        break;
                    }
                }
                Err(error) => {
                    log::debug!("train session {session_id} events: {error}");
                    refused = true;
                    break;
                }
            }
        }
        if refused {
            // A session the server no longer has refuses its stream: the
            // lists say whether another is the one to follow.
            refresh_now().await;
        }
        if closed || !still_selected(&session_id) {
            return;
        }
        // A stream that held for a while was sound: the next is tried soon,
        // as the web Studio's `EventSource` retries, not after a long wait.
        if opened.elapsed() >= HEALTHY_STREAM {
            pause = Pause::default();
        }
        timer(pause.next()).await;
    }
}

/// Puts one of a session's events on the page: the newest of its events, and
/// the measure it carries on its curve; whether the session closed.
fn apply_event(event: &SseEvent) -> bool {
    let Ok(record) = serde_json::from_str::<TrainEventRecord>(&event.data) else {
        return false;
    };
    let closed = record.kind == "session_closed";
    let point = [Chart::Loss, Chart::GradNorm]
        .into_iter()
        .find_map(|chart| {
            (record.kind == chart.kind())
                .then(|| chart.measure())
                .and_then(|measure| record.measure(measure))
                .map(|value| chart.point(record.step, value))
        });
    lab().update(move |state| {
        state.events.insert(0, record);
        state.events.truncate(EVENTS_KEPT);
        if let Some(point) = point {
            state.metrics.push(point);
            if state.metrics.len() > POINTS_KEPT {
                let extra = state.metrics.len() - POINTS_KEPT;
                state.metrics.drain(..extra);
            }
        }
    });
    if closed || point.is_some_and(|point| point.grad_norm.is_some()) {
        spawn_app(refresh_now());
    }
    closed
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::{BaseQuant, Chart, LabState, chart_points, create_request, latest, learning_rate};
    use crate::api::train::TrainEventRecord;

    /// A curve's points: the loss at steps 1 and 2, the gradient's norm at step 2.
    fn measured() -> LabState {
        LabState {
            metrics: vec![
                point(1, Some(2.5), None),
                point(2, None, Some(0.75)),
                point(2, Some(1.5), None),
            ],
            ..LabState::default()
        }
    }

    fn point(step: u64, loss: Option<f64>, grad_norm: Option<f64>) -> super::MetricPoint {
        super::MetricPoint {
            step,
            loss,
            grad_norm,
        }
    }

    #[test]
    fn test_should_draw_the_measure_chosen_and_nothing_else() {
        let mut state = measured();
        assert_eq!(chart_points(&state), vec![(1, 2.5), (2, 1.5)]);
        assert_eq!(latest(&state, Chart::Loss), Some(1.5));
        assert_eq!(latest(&state, Chart::GradNorm), Some(0.75));
        state.chart = Chart::GradNorm;
        assert_eq!(chart_points(&state), vec![(2, 0.75)]);
        // Nothing measured yet draws nothing, and says so.
        let bare = LabState::default();
        assert_eq!(chart_points(&bare), Vec::new());
        assert_eq!(latest(&bare, Chart::Loss), None);
    }

    #[test]
    fn test_should_read_a_number_as_the_web_studio_does() {
        assert_eq!(learning_rate("3e-4"), Ok(0.0003));
        assert_eq!(learning_rate(" 0.5 "), Ok(0.5));
        for refused in ["0", "-1", "abc", "", "inf", "NaN"] {
            assert_eq!(
                learning_rate(refused),
                Err("Learning rate must be a positive number (e.g. 3e-4)".to_owned()),
                "{refused}"
            );
        }
    }

    #[test]
    fn test_should_open_a_session_with_the_webs_own_numbers() {
        let request = create_request(&LabState::default()).unwrap();
        assert_eq!(request.model, "deepseek-r1-1.5b");
        assert_eq!(request.quant, "q4");
        assert_eq!(request.rank, 16);
        assert_eq!(request.lora_plus, 4.0);
        assert!(request.optim_8bit);

        // A number that is not one, or is zero, is the web Studio's own.
        let state = LabState {
            model_input: " /hub/qwen3 ".to_owned(),
            quant: BaseQuant::Bf16,
            rank: "eight".to_owned(),
            lora_plus: "0".to_owned(),
            ..LabState::default()
        };
        let request = create_request(&state).unwrap();
        assert_eq!(request.model, "/hub/qwen3");
        assert_eq!(request.quant, "bf16");
        assert_eq!(request.rank, 16);
        assert_eq!(request.lora_plus, 1.0);

        let blank = LabState {
            model_input: "   ".to_owned(),
            ..LabState::default()
        };
        assert!(create_request(&blank).is_none());
        for (quant, words, wire) in BaseQuant::CHOICES {
            assert_eq!(quant.wire(), wire);
            assert_eq!(BaseQuant::from_wire(wire), Some(quant));
            assert!(words.contains("QLoRA") || words.contains("Full Base"));
        }
        assert_eq!(BaseQuant::from_wire("fp8"), None);
    }

    #[test]
    fn test_should_read_an_events_measure_where_the_server_puts_it() {
        let backward: TrainEventRecord = serde_json::from_str(
            r#"{"sessionId":"s1","kind":"forward_backward","step":3,"timestampMs":2000,"data":{"meanNll":1.25,"totalLoss":12.5}}"#,
        )
        .unwrap();
        assert_eq!(backward.measure("meanNll"), Some(1.25));
        assert_eq!(backward.measure("gradNorm"), None);
        let bare: TrainEventRecord = serde_json::from_str(r#"{"kind":"session_closed"}"#).unwrap();
        assert_eq!(bare.step, 0);
        assert_eq!(bare.measure("meanNll"), None);
    }
}
