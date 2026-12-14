//! Party and alliance member selectors for event actor lookups.
//!
//! The host owns the group packets. This module owns the event-side contract:
//! which roster record each reserved member selector names, and when that
//! record yields no identity. See docs/event-group-member-selector-observations.json.

/// One group-zero roster record, in party-list display order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GroupMember {
    /// Full entity identity. Zero marks an empty record.
    pub identity: u32,
    /// Entity table position that the roster records for this member.
    pub table_position: u16,
    /// Server member number from the group-list packet. Zero until one arrives.
    pub member_number: u8,
    /// Party of the alliance, the two low group attribute bits.
    pub party_no: u8,
    /// Zone recorded by the group-table packet.
    pub zone: u16,
}

/// Group-zero roster records and the local player's own party bits.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GroupRoster {
    /// Records in display order. The local player's record is excluded from enumeration.
    pub members: Vec<GroupMember>,
    pub local_identity: u32,
    /// Party bits from the local player's last group-list record. Zero before one arrives.
    pub local_party_no: u8,
}

/// A member selector and the roster query that it names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum MemberSelector {
    /// `…C1`–`…D1`: the first record whose member number equals the value.
    Mapped(u8),
    /// `…F1`–`…F5`: the n-th own-party record, counting the local player as zero.
    Enumerated(u8),
}

impl MemberSelector {
    pub(super) fn from_lookup(lookup: u32) -> Option<Self> {
        Some(match lookup {
            0x7FFF_FFC1..=0x7FFF_FFC5 => Self::Mapped((lookup - 0x7FFF_FFC0) as u8),
            0x7FFF_FFC6..=0x7FFF_FFCB => Self::Mapped((lookup - 0x7FFF_FFBC) as u8),
            0x7FFF_FFCC..=0x7FFF_FFD1 => Self::Mapped((lookup - 0x7FFF_FFB8) as u8),
            0x7FFF_FFF1..=0x7FFF_FFF5 => Self::Enumerated((lookup - 0x7FFF_FFF0) as u8),
            _ => return None,
        })
    }
}

impl GroupRoster {
    /// The roster record a member selector names, before entity-table validation.
    /// The enumerated ordinal counts own-party members in every zone, but only
    /// a member in `current_zone` resolves.
    pub(super) fn select(
        &self,
        selector: MemberSelector,
        current_zone: u16,
    ) -> Option<GroupMember> {
        match selector {
            MemberSelector::Mapped(number) => self
                .members
                .iter()
                .find(|member| member.identity != 0 && member.member_number == number)
                .copied(),
            MemberSelector::Enumerated(ordinal) => self
                .members
                .iter()
                .filter(|member| {
                    member.identity != 0
                        && member.identity != self.local_identity
                        && member.party_no == self.local_party_no
                })
                .nth(usize::from(ordinal) - 1)
                .filter(|member| member.zone == current_zone)
                .copied(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::ZONE;

    const LOCAL: u32 = 0x0001_0001;

    fn member(identity: u32, member_number: u8, party_no: u8, zone: u16) -> GroupMember {
        GroupMember {
            identity,
            table_position: (identity & 0x3FF) as u16,
            member_number,
            party_no,
            zone,
        }
    }

    fn roster(members: Vec<GroupMember>) -> GroupRoster {
        GroupRoster {
            members,
            local_identity: LOCAL,
            local_party_no: 0,
        }
    }

    #[test]
    fn selector_ranges_name_member_numbers_and_ordinals() {
        let mapped: Vec<_> = (0x7FFF_FFC1..=0x7FFF_FFD1)
            .map(|lookup| MemberSelector::from_lookup(lookup).unwrap())
            .collect();
        let numbers: Vec<_> = [1..=5, 10..=15, 20..=25]
            .into_iter()
            .flatten()
            .map(MemberSelector::Mapped)
            .collect();
        assert_eq!(mapped, numbers);
        for ordinal in 1..=5 {
            assert_eq!(
                MemberSelector::from_lookup(0x7FFF_FFF0 + u32::from(ordinal)),
                Some(MemberSelector::Enumerated(ordinal))
            );
        }
        for lookup in [
            0x7FFF_FFC0,
            0x7FFF_FFD2,
            0x7FFF_FFF0,
            0x7FFF_FFF6,
            0x7FFF_FFF8,
        ] {
            assert_eq!(MemberSelector::from_lookup(lookup), None, "{lookup:08x}");
        }
    }

    #[test]
    fn mapped_lookup_takes_the_first_nonempty_record_with_the_number() {
        let empty = GroupMember {
            identity: 0,
            ..member(0, 2, 0, ZONE)
        };
        let first = member(0x0001_0002, 2, 1, ZONE + 1);
        let second = member(0x0001_0003, 2, 0, ZONE);
        let group = roster(vec![member(LOCAL, 0, 0, ZONE), empty, first, second]);
        assert_eq!(group.select(MemberSelector::Mapped(2), ZONE), Some(first));
        assert_eq!(group.select(MemberSelector::Mapped(3), ZONE), None);
    }

    #[test]
    fn enumerated_ordinals_count_own_party_members_in_any_zone() {
        let away = member(0x0001_0002, 1, 0, ZONE + 1);
        let other_party = member(0x0001_0003, 10, 1, ZONE);
        let here = member(0x0001_0004, 2, 0, ZONE);
        let group = roster(vec![member(LOCAL, 0, 0, ZONE), away, other_party, here]);
        assert_eq!(group.select(MemberSelector::Enumerated(1), ZONE), None);
        assert_eq!(
            group.select(MemberSelector::Enumerated(2), ZONE),
            Some(here)
        );
        assert_eq!(group.select(MemberSelector::Enumerated(3), ZONE), None);
    }

    #[test]
    fn enumeration_uses_the_local_party_bits() {
        let party_one = member(0x0001_0003, 10, 1, ZONE);
        let mut group = roster(vec![member(LOCAL, 0, 1, ZONE), party_one]);
        assert_eq!(group.select(MemberSelector::Enumerated(1), ZONE), None);
        group.local_party_no = 1;
        assert_eq!(
            group.select(MemberSelector::Enumerated(1), ZONE),
            Some(party_one)
        );
    }
}
