//! The microphone's meter: what the web Studio's `MicRecorder` shows while
//! it records — how loud it is, its last peak, whether it clipped, how long
//! it has run — and the pace the meter follows the chunks at.

use std::time::Duration;

use nsh_core::prelude::timer;

use super::Microphone;

/// How loud a take must get, by its sample peak, to clip, as the web
/// Studio's recorder says (`MicRecorder.tsx`).
pub const CLIP_LEVEL: f32 = crate::audio::recorder::CLIP_LEVEL;

/// How long a step of the meter is. The meter eases toward each chunk's
/// loudness at this pace (the web's bar eases under a CSS transition); a
/// faster tick re-renders the recording booth's controls faster than the
/// macOS host settles their native views, as its test showed.
pub const METER_FRAME: Duration = Duration::from_millis(50);

/// How much of the way to the chunk's loudness the meter goes each step
/// (about the web bar's 75 ms transition).
pub const METER_EASE: f32 = 0.5;

/// How high the meter stands for a chunk of RMS `rms`: the web Studio's
/// `min(1, rms × 3.5)`, so a voice at a normal level shows.
#[must_use]
pub fn meter_level(rms: f32) -> f32 {
    (rms * 3.5).min(1.0)
}

/// The microphone's meter while it records, as the web Studio's recorder
/// reads it.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MicMeter {
    /// Whether the microphone records.
    pub recording: bool,
    /// How loud it is, eased toward each chunk's (the web's `rmsLevel`),
    /// 0..1.
    pub level: f32,
    /// The last chunk's sample peak, 0..1 (the web's `peakLevel`): what
    /// colors the bar.
    pub peak: f32,
    /// Whether a chunk clipped (its peak at [`CLIP_LEVEL`]) since the
    /// recording began: latched, until the next recording starts.
    pub clipping: bool,
    /// How long it has recorded, in milliseconds.
    pub elapsed_ms: u64,
}

impl MicMeter {
    /// The meter as a recording starts: running, and nothing heard yet.
    #[must_use]
    pub fn started() -> Self {
        Self {
            recording: true,
            ..Self::default()
        }
    }

    /// Follows a chunk of the open microphone: `rms` and `peak` its loudness
    /// and its sample peak (both 0..1), `elapsed` how long it has recorded.
    pub fn follow(&mut self, rms: f32, peak: f32, elapsed: Duration) {
        self.level += (meter_level(rms) - self.level) * METER_EASE;
        self.peak = peak;
        self.clipping = self.clipping || peak >= CLIP_LEVEL;
        self.elapsed_ms = u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX);
    }

    /// How wide the bar stands, as the web's: the louder of the eased level
    /// and the peak's `0.65`, at most the whole track.
    #[must_use]
    pub fn width(&self) -> f32 {
        self.level.max(self.peak * 0.65).clamp(0.0, 1.0)
    }

    /// How long it has recorded, to a tenth of a second, as the web's
    /// `toFixed(1)` words it (`1.2`).
    #[must_use]
    pub fn elapsed_secs(&self) -> String {
        format!(
            "{}.{:01}",
            self.elapsed_ms / 1000,
            (self.elapsed_ms % 1000) / 100
        )
    }

    /// The word over the bar: `REC 1.2s` while it records, else the web's
    /// `Ready (16-bit WAV)`.
    #[must_use]
    pub fn status(&self) -> String {
        if self.recording {
            format!("REC {}s", self.elapsed_secs())
        } else {
            "Ready (16-bit WAV)".to_owned()
        }
    }
}

/// Follows the open microphone into `note`, a meter per step, until it
/// closes (its recorder taken away): the one loop every page's recorder runs.
pub async fn follow(mut note: impl FnMut(MicMeter)) {
    let mut meter = MicMeter::started();
    loop {
        timer(METER_FRAME).await;
        let Some((rms, peak, elapsed)) = Microphone::live() else {
            break;
        };
        meter.follow(rms, peak, elapsed);
        note(meter);
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn test_should_latch_a_clip_until_the_next_recording() {
        let mut meter = MicMeter::started();
        assert_eq!(meter.status(), "REC 0.0s");
        meter.follow(0.2, 0.95, Duration::from_millis(1234));
        assert!(meter.clipping, "a peak at the level clips");
        assert_eq!(meter.status(), "REC 1.2s");
        meter.follow(0.1, 0.3, Duration::from_millis(1500));
        assert!(meter.clipping, "and stays clipped once the peak is gone");
        assert_eq!(meter.peak, 0.3, "the bar follows the last peak");
        assert!(
            !MicMeter::started().clipping,
            "a new recording starts clean"
        );
    }

    #[test]
    fn test_should_ease_toward_the_chunk_and_stand_as_the_web_bar_does() {
        let mut meter = MicMeter::started();
        meter.follow(0.4, 0.1, Duration::ZERO);
        let first = meter.level;
        assert!(
            (first - 0.5).abs() < 1e-6,
            "half-way to 0.4 × 3.5 = 1.4, capped at 1"
        );
        assert!(
            (meter.width() - first).abs() < 1e-6,
            "the level when it is the louder"
        );
        meter.follow(0.4, 0.1, Duration::ZERO);
        assert!(meter.level > first, "and closer with each chunk");
        meter.follow(0.0, 0.9, Duration::ZERO);
        assert!(
            (meter.width() - 0.9_f32 * 0.65).abs() < 1e-6,
            "the peak's share when a quiet chunk peaks"
        );
    }
}
