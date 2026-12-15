//! Small pieces the pages and the header share: pills, bars and dots.

use std::rc::Rc;

use nsh_base::theme;
use nsh_core::prelude::*;

use crate::api::dto::JobRecord;

/// What a pill says about its subject.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// Nothing to warn about.
    Neutral,
    /// The brand's color: resident, live.
    Accent,
    /// Something went wrong.
    Danger,
}

impl Tone {
    fn colors(self) -> (AdaptiveColor, AdaptiveColor) {
        let theme = theme();
        match self {
            Tone::Neutral => (theme.muted, theme.muted_foreground),
            Tone::Accent => (theme.primary.opacity(0.15), theme.primary),
            Tone::Danger => (theme.destructive.opacity(0.15), theme.destructive),
        }
    }
}

/// A small rounded label (`device · 12.4 GiB / 64 GiB`, `qwen4 · ready`), in
/// the look of `tone`, which may follow the state it names.
pub fn pill(
    content: impl IntoReactive<SharedString>,
    tone: impl Fn() -> Tone + 'static,
) -> impl IntoElement {
    let tone = Rc::new(tone);
    let fill_tone = tone.clone();
    view()
        .px_2()
        .py_1()
        .rounded(px(6.0))
        .bg(move || fill_tone().colors().0)
        .child(
            text(content)
                .text_xs()
                .text_color(move || tone().colors().1),
        )
}

/// A bar `width` points wide showing `fraction` of a whole (GPU memory
/// against its budget).
pub fn bar(width: f32, fraction: impl Fn() -> f32 + 'static) -> impl IntoElement {
    view()
        .w(px(width))
        .h(px(6.0))
        .rounded(px(3.0))
        .bg(move || theme().muted)
        .child(
            view()
                .h_full()
                .rounded(px(3.0))
                .bg(move || theme().primary)
                .w(move || px(width * fraction().clamp(0.0, 1.0))),
        )
}

/// A meter of `levels` (0..1 each) drawn as bars across `width`, the newest
/// at the right: a recording's loudness over time.
#[allow(clippy::cast_precision_loss)] // bar counts as pixels
pub fn meter(
    width: Points,
    height: Points,
    levels: impl Fn() -> Vec<f32> + 'static,
) -> impl IntoElement {
    view()
        .w(width)
        .h(height)
        .rounded(px(6.0))
        .bg(move || theme().muted)
        .overflow_hidden()
        .child(
            canvas(move || {
                let levels = levels();
                let count = levels.len().max(1);
                let total = width.0;
                let bar_w = (total / count as f32).max(1.0);
                let gap = (bar_w * 0.3).min(1.5);
                let painter = Painter::new()
                    .fill_color(color(theme().primary))
                    .stroke_color(color(theme().primary));
                levels
                    .iter()
                    .enumerate()
                    .fold(painter, |painter, (index, level)| {
                        let bar_h = (*level * height.0 * 0.9).max(1.5);
                        let x = index as f32 * bar_w;
                        let y = (height.0 - bar_h) / 2.0;
                        painter
                            .begin_path()
                            .round_rect(
                                Bounds::new(point(px(x), px(y)), size(px(bar_w - gap), px(bar_h))),
                                px(1.0),
                            )
                            .fill()
                    })
            })
            .size_full(),
        )
}

/// How a job is going: what it is doing, in words and a bar `width` points
/// wide; nothing while there is no job.
pub fn job_progress(job: impl Fn() -> Option<JobRecord> + 'static, width: f32) -> impl IntoElement {
    let job = Rc::new(job);
    let shown = job.clone();
    let label = job.clone();
    let shown_again = job.clone();
    let bar_job = job;
    view()
        .flex_col()
        .gap_1()
        .items_start()
        .w_full()
        .child(when(
            move || shown().is_some(),
            move || {
                let label = label.clone();
                text(move || {
                    label().map_or_default(|job| {
                        let percent = (job.progress.clamp(0.0, 1.0) * 100.0).round();
                        if job.stage.is_empty() {
                            format!("{} · {percent:.0}%", job.state.label())
                        } else {
                            format!("{} · {} · {percent:.0}%", job.state.label(), job.stage)
                        }
                    })
                })
                .text_xs()
                .text_color(move || theme().muted_foreground)
            },
        ))
        .child(when(
            move || shown_again().is_some(),
            move || {
                let bar_job = bar_job.clone();
                bar(width, move || {
                    #[allow(clippy::cast_possible_truncation)] // a 0..1 fraction
                    {
                        bar_job().map_or(0.0, |job| job.progress.clamp(0.0, 1.0)) as f32
                    }
                })
            },
        ))
}

/// `m:ss` of a duration in milliseconds.
#[must_use]
pub fn clock(millis: u64) -> String {
    let seconds = millis / 1000;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// How long ago `unix_seconds` was, in words (`3m ago`).
#[must_use]
pub fn time_ago(unix_seconds: u64) -> String {
    crate::api::dto::format_time_ago(
        (unix_seconds * 1000).cast_signed(),
        crate::api::dto::unix_millis().cast_signed(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_should_clock_a_duration() {
        assert_eq!(clock(0), "0:00");
        assert_eq!(clock(61_500), "1:01");
        assert_eq!(clock(600_000), "10:00");
    }
}
