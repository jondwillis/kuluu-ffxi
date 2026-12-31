//! Group-zero party roster that event member selectors read.
//!
//! The roster follows the original client's group packet handlers, recorded in
//! docs/event-group-member-selector-observations.json. GROUP_TBL defines
//! membership. GROUP_LIST updates an existing record and supplies its member
//! number. A map session owns one roster, so zoning and disconnect drop it.

use std::collections::HashMap;

use ffxi_event::vm::scene::{GroupMember, GroupRoster};
use ffxi_event::vm::{MogVisitMembers, MOG_VISIT_SLOTS};

/// GROUP_TBL and GROUP_LIST Kind values that address group zero.
pub(crate) const GROUP_ZERO_KINDS: [u8; 2] = [0, 5];

/// One GROUP_TBL entry, reduced to the fields that the roster keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct GroupTableEntry {
    pub identity: u32,
    pub table_position: u16,
    pub party_no: u8,
    pub zone: u16,
}

/// One GROUP_LIST record, reduced to the fields that the roster keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct GroupListRecord {
    pub kind: u8,
    pub identity: u32,
    pub table_position: u16,
    pub member_number: u8,
    pub party_no: u8,
}

/// What GROUP_LIST and GROUP_ATTR say about a member beyond its roster record.
#[derive(Debug, Default)]
pub(crate) struct MemberDetails(HashMap<u32, MemberDetail>);

#[derive(Debug, Default)]
struct MemberDetail {
    name: String,
    open_mog: bool,
}

impl MemberDetails {
    /// Record a member's Mog House state, and its name when the packet has one.
    pub(crate) fn note(&mut self, identity: u32, name: Option<&str>, open_mog: bool) {
        let detail = self.0.entry(identity).or_default();
        if let Some(name) = name {
            detail.name = name.to_string();
        }
        detail.open_mog = open_mog;
    }

    /// The member names by alliance display slot.
    pub(crate) fn names(&self, roster: &GroupRoster) -> Vec<String> {
        display_slots(roster)
            .map(|identity| {
                identity
                    .and_then(|id| self.0.get(&id))
                    .map(|detail| detail.name.clone())
                    .unwrap_or_default()
            })
            .collect()
    }

    /// The member numbers and names, in display order. A record without a number
    /// waits for its GROUP_LIST.
    pub(crate) fn numbered_names(&self, roster: &GroupRoster) -> Vec<(u8, String)> {
        roster
            .members
            .iter()
            .filter(|member| member.member_number != 0)
            .filter_map(|member| {
                let detail = self.0.get(&member.identity)?;
                Some((member.member_number, detail.name.clone()))
            })
            .collect()
    }

    /// The members with an open Mog House, by alliance display slot.
    pub(crate) fn open_mog_houses(&self, roster: &GroupRoster) -> MogVisitMembers {
        let mut open = [None; MOG_VISIT_SLOTS];
        for (slot, identity) in open.iter_mut().zip(display_slots(roster)) {
            *slot = identity.filter(|id| self.0.get(id).is_some_and(|detail| detail.open_mog));
        }
        open
    }
}

/// The roster in display order: slot 0 is the local player, left empty, then every other member.
fn display_slots(roster: &GroupRoster) -> impl Iterator<Item = Option<u32>> + '_ {
    std::iter::once(None).chain(
        roster
            .members
            .iter()
            .filter(|member| member.identity != roster.local_identity)
            .map(|member| Some(member.identity)),
    )
}

/// Apply a GROUP_TBL. Listed members keep their display position and member
/// number. New members append with member number zero. Unlisted records drop.
/// Returns true when the roster changed.
pub(crate) fn apply_table(roster: &mut GroupRoster, kind: u8, entries: &[GroupTableEntry]) -> bool {
    if !GROUP_ZERO_KINDS.contains(&kind) {
        return false;
    }
    let before = roster.clone();
    roster.members.retain(|member| {
        entries
            .iter()
            .any(|entry| entry.identity == member.identity)
    });
    for entry in entries.iter().filter(|entry| entry.identity != 0) {
        let index = roster
            .members
            .iter()
            .position(|member| member.identity == entry.identity)
            .unwrap_or_else(|| {
                // The local player's record always leads the display order.
                let index = if entry.identity == roster.local_identity {
                    0
                } else {
                    roster.members.len()
                };
                roster.members.insert(index, empty_record(entry.identity));
                index
            });
        let member = &mut roster.members[index];
        member.table_position = entry.table_position;
        member.party_no = entry.party_no;
        member.zone = entry.zone;
    }
    *roster != before
}

/// Apply a GROUP_LIST. The local player's record is always present and first.
/// Another member's record must already exist. Returns true when the roster changed.
pub(crate) fn apply_list(roster: &mut GroupRoster, record: GroupListRecord) -> bool {
    if !GROUP_ZERO_KINDS.contains(&record.kind) || record.identity == 0 {
        return false;
    }
    let before = roster.clone();
    let local = record.identity == roster.local_identity;
    let index = match roster
        .members
        .iter()
        .position(|member| member.identity == record.identity)
    {
        Some(index) => index,
        None if local => {
            roster.members.insert(0, empty_record(record.identity));
            0
        }
        None => return false,
    };
    let member = &mut roster.members[index];
    member.member_number = record.member_number;
    member.table_position = record.table_position;
    member.party_no = record.party_no;
    if local {
        roster.local_party_no = record.party_no;
    }
    *roster != before
}

fn empty_record(identity: u32) -> GroupMember {
    GroupMember {
        identity,
        table_position: 0,
        member_number: 0,
        party_no: 0,
        zone: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOCAL: u32 = 0x0001_0001;
    const MATE: u32 = 0x0001_0002;
    const ZONE: u16 = 238;

    fn entry(identity: u32, table_position: u16, party_no: u8) -> GroupTableEntry {
        GroupTableEntry {
            identity,
            table_position,
            party_no,
            zone: ZONE,
        }
    }

    fn list(identity: u32, member_number: u8, party_no: u8) -> GroupListRecord {
        GroupListRecord {
            kind: 0,
            identity,
            table_position: 0x40,
            member_number,
            party_no,
        }
    }

    fn roster() -> GroupRoster {
        GroupRoster {
            local_identity: LOCAL,
            ..Default::default()
        }
    }

    #[test]
    fn table_members_start_without_a_member_number_until_a_list_arrives() {
        let mut group = roster();
        assert!(apply_table(
            &mut group,
            0,
            &[entry(LOCAL, 1, 0), entry(MATE, 2, 0)]
        ));
        assert_eq!(group.members[1].member_number, 0);
        assert!(apply_list(&mut group, list(MATE, 1, 0)));
        assert_eq!(group.members[1].member_number, 1);
        assert_eq!(group.members[1].table_position, 0x40);
        assert_eq!(group.members[1].zone, ZONE);
    }

    #[test]
    fn a_list_for_an_unknown_member_is_ignored_but_the_local_record_is_created_first() {
        let mut group = roster();
        assert!(apply_table(&mut group, 0, &[entry(MATE, 2, 0)]));
        assert!(!apply_list(&mut group, list(MATE + 1, 2, 0)));
        assert!(apply_table(
            &mut group,
            0,
            &[entry(MATE, 2, 0), entry(LOCAL, 1, 0)]
        ));
        assert_eq!(group.members[0].identity, LOCAL);
        apply_table(&mut group, 0, &[entry(MATE, 2, 0)]);
        assert!(apply_list(&mut group, list(LOCAL, 0, 1)));
        assert_eq!(group.members[0].identity, LOCAL);
        assert_eq!(group.local_party_no, 1);
    }

    #[test]
    fn a_table_keeps_display_order_and_drops_unlisted_records() {
        let mut group = roster();
        apply_table(&mut group, 5, &[entry(LOCAL, 1, 0), entry(MATE, 2, 0)]);
        apply_list(&mut group, list(MATE, 1, 0));
        apply_table(&mut group, 0, &[entry(MATE + 1, 3, 1), entry(MATE, 2, 0)]);
        let identities: Vec<_> = group.members.iter().map(|m| m.identity).collect();
        assert_eq!(identities, [MATE, MATE + 1]);
        assert_eq!(group.members[0].member_number, 1);
        assert!(apply_table(&mut group, 0, &[]));
        assert!(group.members.is_empty());
    }

    #[test]
    fn open_mog_houses_and_names_follow_the_display_slots_without_the_player() {
        let mut group = roster();
        apply_table(&mut group, 0, &[entry(LOCAL, 1, 0), entry(MATE, 2, 0)]);
        let mut details = MemberDetails::default();
        details.note(LOCAL, Some("Me"), true);
        details.note(MATE, Some("Mate"), true);
        assert_eq!(details.names(&group), ["", "Mate"]);
        let open = details.open_mog_houses(&group);
        assert_eq!(&open[..3], [None, Some(MATE), None]);
        details.note(MATE, None, false);
        assert_eq!(details.open_mog_houses(&group), [None; MOG_VISIT_SLOTS]);
        assert_eq!(details.names(&group), ["", "Mate"]);
    }

    #[test]
    fn numbered_names_follow_the_member_numbers_and_include_the_player() {
        let mut group = roster();
        let members = [entry(LOCAL, 1, 0), entry(MATE, 2, 0), entry(MATE + 1, 3, 0)];
        apply_table(&mut group, 0, &members);
        apply_list(&mut group, list(LOCAL, 2, 0));
        apply_list(&mut group, list(MATE, 1, 0));
        let mut details = MemberDetails::default();
        details.note(LOCAL, Some("Me"), false);
        details.note(MATE, Some("Mate"), false);
        details.note(MATE + 1, Some("Late"), false);
        let expected = [(2, "Me".to_string()), (1, "Mate".to_string())];
        assert_eq!(details.numbered_names(&group), expected);
    }

    #[test]
    fn other_group_kinds_do_not_touch_group_zero() {
        let mut group = roster();
        assert!(!apply_table(&mut group, 1, &[entry(MATE, 2, 0)]));
        assert!(!apply_list(
            &mut group,
            GroupListRecord {
                kind: 1,
                ..list(LOCAL, 0, 0)
            }
        ));
        assert_eq!(group, roster());
    }
}
