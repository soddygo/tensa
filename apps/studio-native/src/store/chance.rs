//! Chance, as the web Studio's `Math.random` gives it: a die for a seed.

use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

/// A whole number from `0` to `limit - 1`, drawn from the operating system's
/// own randomness; from the clock and a counter when the system would give
/// none, so two presses never show one number.
pub fn below(limit: u64) -> u64 {
    static COUNTS: AtomicU64 = AtomicU64::new(0);
    let mut bytes = [0_u8; 8];
    let drawn = if getrandom::fill(&mut bytes).is_ok() {
        u64::from_be_bytes(bytes)
    } else {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| {
                u64::try_from(elapsed.as_nanos()).unwrap_or(u64::MAX)
            });
        nanos ^ COUNTS.fetch_add(0x9E37_79B9_7F4A_7C15, Ordering::Relaxed)
    };
    drawn % limit.max(1)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn test_should_stay_below_the_limit_and_cover_a_small_range() {
        assert_eq!(below(1), 0);
        assert_eq!(below(0), 0);
        for _ in 0..64 {
            assert!(below(1_000_000) < 1_000_000);
        }
        // A hundred draws of a ten-sided die meet every face.
        let mut faces = [false; 10];
        for _ in 0..100 {
            faces[usize::try_from(below(10)).unwrap()] = true;
        }
        assert!(faces.iter().all(|seen| *seen), "{faces:?}");
    }
}
