//! The names on the player's Blacklist, as this map connection received them.
//!
//! The reference refuses a `/vote` for a poll whose proposer is on the list
//! (docs/charts/packet-request-bytes.md, Send interval).

use ffxi_proto::blacklist::{BlacklistList, BlacklistOutcome, BlacklistResult, LIST_CAPACITY};

/// The map context drops it on a zone change; the server sends the list again at zone-in.
#[derive(Debug, Default)]
pub(super) struct BlacklistedNames(Vec<String>);

impl BlacklistedNames {
    pub(super) fn apply_list(&mut self, list: &BlacklistList) {
        if list.reset {
            self.0.clear();
        }
        self.0
            .extend(list.entries.iter().map(|entry| entry.name.clone()));
        self.0.truncate(LIST_CAPACITY);
    }

    pub(super) fn apply_result(&mut self, result: &BlacklistResult) {
        if result.outcome == BlacklistOutcome::Failed {
            return;
        }
        self.0
            .retain(|name| !name.eq_ignore_ascii_case(&result.name));
        if result.outcome == BlacklistOutcome::Added {
            self.0.push(result.name.clone());
            self.0.truncate(LIST_CAPACITY);
        }
    }

    pub(super) fn contains(&self, name: &str) -> bool {
        self.0.iter().any(|held| held.eq_ignore_ascii_case(name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffxi_proto::blacklist::BlacklistEntry;

    fn list(names: &[&str], reset: bool) -> BlacklistList {
        BlacklistList {
            entries: names
                .iter()
                .map(|name| BlacklistEntry {
                    id: 1,
                    name: (*name).to_owned(),
                })
                .collect(),
            reset,
            last: true,
        }
    }

    fn result(name: &str, outcome: BlacklistOutcome) -> BlacklistResult {
        BlacklistResult {
            account_id: 1,
            name: name.to_owned(),
            outcome,
        }
    }

    #[test]
    fn the_list_follows_the_server() {
        let mut names = BlacklistedNames::default();
        assert!(!names.contains("Alpha"));
        names.apply_list(&list(&["Alpha"], true));
        names.apply_list(&list(&["Beta"], false));
        assert!(names.contains("alpha") && names.contains("Beta"));
        names.apply_result(&result("Beta", BlacklistOutcome::Deleted));
        names.apply_result(&result("Gamma", BlacklistOutcome::Added));
        names.apply_result(&result("Delta", BlacklistOutcome::Failed));
        assert!(!names.contains("Beta") && names.contains("Gamma"));
        assert!(!names.contains("Delta"));
        names.apply_list(&list(&[], true));
        assert!(!names.contains("Alpha"));
    }
}
