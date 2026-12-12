//! Diagnostics for features Kuluu has not built.
//!
//! The player sees no text for these: the reference text is unknown, so the
//! baseline shows no action. The feature name goes to the log once.

use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};

static SEEN: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();

/// Record that the player reached `feature`. Returns true on the first call
/// for that name, when the log line is written.
pub fn note(feature: &str) -> bool {
    let seen = SEEN.get_or_init(Default::default);
    let first = seen
        .lock()
        .map(|mut set| set.insert(feature.to_string()))
        .unwrap_or(false);
    if first {
        tracing::info!(feature, "unimplemented feature reached");
    }
    first
}

#[cfg(test)]
mod tests {
    use super::note;

    #[test]
    fn names_each_feature_once() {
        assert!(note("unit-test-feature"));
        assert!(!note("unit-test-feature"));
    }
}
