//! Which records of the server's party table still have no name.
//!
//! GROUP_TBL (s2c 0x0C8) creates a record without a name, and only GROUP_LIST
//! (s2c 0x0DD) supplies one. While a record has none, the reference asks for the
//! table again with c2s 0x076 on its periodic datagram (observed in
//! kuluu-next-vxne.78, synthetic provider).

use std::collections::HashMap;

/// One map session owns one of these, so zoning drops it with the party list.
#[derive(Debug, Default)]
pub(super) struct PartyNames {
    named: HashMap<u32, bool>,
}

impl PartyNames {
    /// Apply a GROUP_TBL: listed records keep their name, unlisted ones drop.
    pub(super) fn table(&mut self, ids: impl IntoIterator<Item = u32>) {
        self.named = ids
            .into_iter()
            .map(|id| (id, self.named.get(&id).copied().unwrap_or(false)))
            .collect();
    }

    /// Apply a GROUP_LIST. It creates no record except the own one.
    pub(super) fn list(&mut self, id: u32, own: bool, has_name: bool) {
        if !has_name {
            return;
        }
        if own {
            self.named.insert(id, true);
        } else if let Some(named) = self.named.get_mut(&id) {
            *named = true;
        }
    }

    /// Apply a GROUP_LIST2, which creates an absent record with its name.
    pub(super) fn add(&mut self, id: u32, has_name: bool) {
        if has_name {
            self.named.insert(id, true);
        }
    }

    pub(super) fn any_nameless(&self) -> bool {
        self.named.values().any(|named| !named)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_listed_record_is_nameless_until_its_list_entry() {
        let mut names = PartyNames::default();
        assert!(!names.any_nameless());
        names.table([13, 200]);
        assert!(names.any_nameless());
        names.list(13, true, true);
        names.list(200, false, false);
        assert!(names.any_nameless(), "an empty name is ignored");
        names.list(200, false, true);
        assert!(!names.any_nameless());
        names.table([13, 200]);
        assert!(!names.any_nameless(), "a kept record keeps its name");
    }

    #[test]
    fn a_list2_entry_creates_a_named_record() {
        let mut names = PartyNames::default();
        names.table([13]);
        names.add(13, false);
        assert!(names.any_nameless(), "an empty name is ignored");
        names.add(13, true);
        names.add(200, true);
        names.table([13, 200]);
        assert!(!names.any_nameless());
    }

    #[test]
    fn a_list_entry_creates_no_peer_record() {
        let mut names = PartyNames::default();
        names.list(200, false, true);
        names.table([200]);
        assert!(names.any_nameless());
        names.table([]);
        assert!(!names.any_nameless(), "an empty table leaves no record");
    }
}
