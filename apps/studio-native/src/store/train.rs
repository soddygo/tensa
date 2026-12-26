//! The Fine-Tune Studio's state: the runs the server recorded, the ones
//! compared or replayed, the sessions open now and the one selected, and the
//! view the page is in. The lab's own state is beside it, in
//! [`super::train_lab`].

use nsh_core::prelude::*;
use serde_json::Value;

use super::spawn_app;
use crate::api::train::{
    TrainRunDetailsResponse, TrainRunRecord, TrainSessionInfo, run_details, runs, sessions,
};

/// Which of the Fine-Tune Studio's two views is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TrainView {
    /// The guided workbench and the experiments comparison.
    #[default]
    Guided,
    /// The low-level trainer and the local run history.
    Lab,
}

/// The measures a run's summary JSON carries, as the web Studio reads them.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RunSummary {
    /// The best held-out NLL.
    pub best_val_nll: Option<f64>,
    /// The last training NLL.
    pub final_train_nll: Option<f64>,
    /// How long the run took, in seconds.
    pub elapsed_secs: Option<f64>,
}

/// The Fine-Tune Studio's state.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TrainState {
    /// The runs the server recorded, newest first.
    pub runs: Vec<TrainRunRecord>,
    /// The interactive sessions open now.
    pub sessions: Vec<TrainSessionInfo>,
    /// The session the lab follows: the first of them until another is
    /// chosen or started.
    pub selected_session: Option<String>,
    /// How many sessions the server allows.
    pub max_sessions: u32,
    /// Whether the lists are being read.
    pub loading: bool,
    /// Why the last thing asked for failed, when one did: a read of the
    /// lists, or anything the wizard did (the web Studio's one `error`).
    pub error: Option<String>,
    /// What went well enough to say, until the next thing is asked for.
    pub notice: Option<String>,
    /// The run whose curve and samples are replayed, when one was pressed.
    pub selected: Option<TrainRunDetailsResponse>,
    /// The run whose details are being read, when one is.
    pub loading_run: Option<String>,
    /// The runs checked for the overlay, in the order they were checked.
    pub compare: Vec<String>,
    /// The details read for the overlay, by run id.
    pub details: Vec<(String, TrainRunDetailsResponse)>,
    /// The view shown.
    pub view: TrainView,
}

/// The Fine-Tune Studio's state.
#[must_use]
pub fn train() -> Signal<TrainState> {
    global()
}

/// Reads the runs and sessions, unless a read is under way already.
pub fn load() {
    refresh();
}

/// Says why something failed, or takes it back with `None`; the wizard's
/// actions speak here, as its reads do.
pub fn set_error(error: Option<String>) {
    train().update(move |state| state.error = error);
}

/// Says what went well, or takes it back with `None`.
pub fn set_notice(notice: Option<String>) {
    train().update(move |state| state.notice = notice);
}

/// Reads the runs and sessions again, as the web Studio's Refresh does: the
/// error and the notice of what was asked before go first. A read under
/// way already is left to finish.
pub fn refresh() {
    if train().with(|state| state.loading) {
        return;
    }
    train().update(|state| {
        state.loading = true;
        state.error = None;
        state.notice = None;
    });
    spawn_app(read_lists());
}

/// Reads the runs and the sessions and puts what they hold in place of what
/// was there, then follows the session selected: what the Refresh does
/// once its flags are set, and what the lab does once it has changed
/// something. Unlike [`refresh`], a read under way already is no reason to
/// skip it.
pub async fn refresh_now() {
    train().update(|state| state.loading = true);
    read_lists().await;
}

async fn read_lists() {
    let (runs, sessions) = tokio::join!(runs(50), sessions());
    train().update(move |state| {
        state.loading = false;
        match runs {
            Ok(runs) => state.runs = runs,
            Err(error) => state.error = Some(error.to_string()),
        }
        match sessions {
            Ok(sessions) => {
                state.sessions = sessions.sessions;
                state.max_sessions = sessions.max_sessions;
                // The session selected stays selected while it is still
                // open; else the first open one is, when there is one.
                if !state
                    .sessions
                    .iter()
                    .any(|session| Some(&session.session_id) == state.selected_session.as_ref())
                {
                    state.selected_session = state
                        .sessions
                        .first()
                        .map(|session| session.session_id.clone());
                }
            }
            Err(error) => {
                if state.error.is_none() {
                    state.error = Some(error.to_string());
                }
            }
        }
    });
    super::train_lab::follow_selected();
}

/// Selects `id`: the session the lab follows.
pub fn select_session(id: &str) {
    let id = id.to_owned();
    train().update(move |state| state.selected_session = Some(id));
    super::train_lab::follow_selected();
}

/// Shows `view`.
pub fn set_view(view: TrainView) {
    train().update(|state| state.view = view);
}

/// Presses a run: its saved curve and Before/After samples are replayed.
pub fn select_run(run_id: &str) {
    let run_id = run_id.to_owned();
    train().update(|state| state.loading_run = Some(run_id.clone()));
    spawn(async move {
        match run_details(&run_id).await {
            Ok(details) => train().update(move |state| {
                state.loading_run = None;
                cache_details(state, details.clone());
                state.selected = Some(details);
            }),
            Err(error) => train().update(move |state| {
                state.loading_run = None;
                state.error = Some(error.to_string());
            }),
        }
    });
}

/// Closes the replayed run.
pub fn close_details() {
    train().update(|state| state.selected = None);
}

/// Checks or unchecks a run for the overlay. As the web Studio's, at most
/// four are checked: the newest check replaces the oldest.
pub fn toggle_compare(run_id: &str) {
    let run_id = run_id.to_owned();
    let (checked, read) = train().with(|state| {
        (
            state.compare.contains(&run_id),
            !state.compare.contains(&run_id) && !state.details.iter().any(|(id, _)| id == &run_id),
        )
    });
    let compare_id = run_id.clone();
    train().update(move |state| {
        if checked {
            state.compare.retain(|id| id != &compare_id);
        } else {
            if state.compare.len() >= 4 {
                state.compare.remove(0);
            }
            state.compare.push(compare_id.clone());
        }
    });
    if read {
        let run_id = run_id.clone();
        spawn(async move {
            if let Ok(details) = run_details(&run_id).await {
                train().update(move |state| cache_details(state, details));
            }
        });
    }
}

/// Empties the overlay.
pub fn clear_compare() {
    train().update(|state| state.compare.clear());
}

/// Keeps `details` under its run's id, replacing what was there.
fn cache_details(state: &mut TrainState, details: TrainRunDetailsResponse) {
    let id = details.run_id.clone();
    if let Some((_, kept)) = state.details.iter_mut().find(|(run_id, _)| run_id == &id) {
        *kept = details;
    } else {
        state.details.push((id, details));
    }
}

/// The measures of `run`'s summary JSON, as the web Studio reads them:
/// `camelCase` or `snake_case`, and nothing when the JSON is no object.
#[must_use]
pub fn run_summary(run: &TrainRunRecord) -> RunSummary {
    let Ok(value) = serde_json::from_str::<Value>(&run.metrics_json) else {
        return RunSummary::default();
    };
    let number = |keys: &[&str]| {
        keys.iter()
            .find_map(|key| value.get(*key).and_then(Value::as_f64))
            .filter(|number| number.is_finite())
    };
    RunSummary {
        best_val_nll: number(&["bestValNll", "best_val_nll"]),
        final_train_nll: number(&["finalTrainNll", "final_train_nll", "final_loss"]),
        elapsed_secs: number(&["elapsedSecs", "elapsed_secs"]),
    }
}

/// A Unix time as the page's `toLocaleString` words it, in this device's
/// locale and time zone; an absent time as the web's dash.
#[must_use]
pub fn format_unix(seconds: i64) -> String {
    if seconds == 0 {
        return "—".to_owned();
    }
    jiff::Timestamp::from_second(seconds).map_or_else(
        |_| "—".to_owned(),
        |at| {
            at.to_zoned_datetime(jiff::tz::TimeZone::system())
                .strftime("%Y-%m-%d %H:%M:%S")
                .to_string()
        },
    )
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::{RunSummary, TrainRunRecord, format_unix, run_summary};

    fn run(metrics: &str) -> TrainRunRecord {
        TrainRunRecord {
            run_id: "r1".to_owned(),
            mode: "sft".to_owned(),
            target: "model".to_owned(),
            model: "Qwen3-1.7B".to_owned(),
            quant: "q4".to_owned(),
            rank: 16,
            status: "succeeded".to_owned(),
            out_dir: "./peft_sft".to_owned(),
            metrics_json: metrics.to_owned(),
            started_at: 0,
            finished_at: None,
        }
    }

    #[test]
    fn test_should_read_a_runs_measures_in_either_spelling() {
        let camel = run_summary(&run(
            r#"{"bestValNll":1.25,"finalTrainNll":1.5,"elapsedSecs":12.5}"#,
        ));
        assert_eq!(camel.best_val_nll, Some(1.25));
        assert_eq!(camel.final_train_nll, Some(1.5));
        assert_eq!(camel.elapsed_secs, Some(12.5));
        let snake = run_summary(&run(
            r#"{"best_val_nll":1.25,"final_loss":1.5,"elapsed_secs":12.5}"#,
        ));
        assert_eq!(camel, snake);
        assert_eq!(run_summary(&run("not json")), RunSummary::default());
        assert_eq!(
            run_summary(&run(r#"{"bestValNll":"1.25"}"#)).best_val_nll,
            None
        );
    }

    #[test]
    fn test_should_word_an_absent_time_as_the_web_studios_dash() {
        assert_eq!(format_unix(0), "—");
        assert!(format_unix(1_800_000_000).contains('-')); // a local date, not the epoch
    }
}
