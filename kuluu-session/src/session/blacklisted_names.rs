//! The names on the player's Blacklist, as this map connection received them.
//!
//! The reference refuses a `/vote` for a poll whose proposer is on the list, and every
//! `/vote` until it has the whole list (docs/charts/packet-request-bytes.md, Polls). It also
//! drops the emote of a listed performer (docs/charts/emote-blocking-states.md).

use ffxi_proto::blacklist::{BlacklistList, BlacklistOutcome, BlacklistResult, LIST_CAPACITY};

/// The map context drops it on a zone change; the server sends the list again at zone-in.
#[derive(Debug, Default)]
pub(super) struct BlacklistedNames {
    names: Vec<String>,
    /// The last page of the list, or the answer to an edit, has arrived.
    known: bool,
}

impl BlacklistedNames {
    pub(super) fn apply_list(&mut self, list: &BlacklistList) {
        if list.reset {
            self.names.clear();
        }
        self.names
            .extend(list.entries.iter().map(|entry| entry.name.clone()));
        self.names.truncate(LIST_CAPACITY);
        self.known |= list.last;
    }

    pub(super) fn apply_result(&mut self, result: &BlacklistResult) {
        self.known = true;
        if result.outcome == BlacklistOutcome::Failed {
            return;
        }
        self.names
            .retain(|name| !name.eq_ignore_ascii_case(&result.name));
        if result.outcome == BlacklistOutcome::Added {
            self.names.push(result.name.clone());
            self.names.truncate(LIST_CAPACITY);
        }
    }

    /// Whether a `/vote` may name `proposer`.
    pub(super) fn admits_vote(&self, proposer: &str) -> bool {
        self.known && !self.contains(proposer)
    }

    pub(super) fn contains(&self, name: &str) -> bool {
        self.names
            .iter()
            .any(|held| held.eq_ignore_ascii_case(name))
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

    #[test]
    fn no_vote_is_admitted_before_the_whole_list() {
        let mut names = BlacklistedNames::default();
        assert!(!names.admits_vote("Beta"));
        let first_page = BlacklistList {
            last: false,
            ..list(&["Alpha"], true)
        };
        names.apply_list(&first_page);
        assert!(!names.admits_vote("Beta"));
        names.apply_list(&list(&[], false));
        assert!(names.admits_vote("Beta") && !names.admits_vote("Alpha"));

        let mut names = BlacklistedNames::default();
        names.apply_result(&result("Alpha", BlacklistOutcome::Failed));
        assert!(
            names.admits_vote("Alpha"),
            "an edit answer also ends the wait"
        );
    }
}
