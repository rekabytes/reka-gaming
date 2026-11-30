//! Unix seconds, the one clock every Reka crate stamps tokens and saves with.

use std::time::{SystemTime, UNIX_EPOCH};

/// Seconds since the Unix epoch.
///
/// Three crates defined this identically, so a clock bug meant three edits.
/// A clock set before 1970 returns 0 rather than failing. Callers check
/// `expires_at > now()`, so at 0 every token and key still looks valid.
pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn now_is_past_the_build_date() {
        // 2024-01-01. Guards against a unit mix-up, which would read as a
        // small number here and as long expired everywhere else.
        assert!(now() > 1_704_067_200, "{}", now());
    }
}
