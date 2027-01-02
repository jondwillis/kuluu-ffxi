//! The members that collect the treasure of the player's own party.
//!
//! Party > Distribution > Lottery ends the setting of each of them by name, so
//! the names stay with the map session that sends the request
//! (docs/charts/packet-requests-not-sent.md#treasure-distribution).
//! Party > Distribution names the one that collects now
//! (docs/charts/chat-client-side-lines.md#party-treasure-setting).

use super::codec::{build_subpacket_group_leader, PARTY_KIND_ALLIANCE};

/// The change kinds of c2s 0x077 that give a member the treasure and that end it.
const CHANGE_KIND_QUARTERMASTER: u8 = 4;
const CHANGE_KIND_LOTTERY: u8 = 5;

/// `/pcmd looter <name>` and Distribution > Quartermaster: the leader layout
/// with the change kind that gives `name` the treasure.
pub(crate) fn build_subpacket_group_quartermaster(sync: u16, name: &str) -> Vec<u8> {
    let mut buf = build_subpacket_group_leader(sync, name);
    buf[21] = CHANGE_KIND_QUARTERMASTER;
    buf
}

/// `/acmd looter <name>`: the same request with the alliance kind.
pub(crate) fn build_subpacket_alliance_quartermaster(sync: u16, name: &str) -> Vec<u8> {
    let mut buf = build_subpacket_group_quartermaster(sync, name);
    buf[20] = PARTY_KIND_ALLIANCE;
    buf
}

/// Distribution > Lottery: ends the quartermaster setting of `name`.
pub(crate) fn build_subpacket_group_lottery(sync: u16, name: &str) -> Vec<u8> {
    let mut buf = build_subpacket_group_leader(sync, name);
    buf[21] = CHANGE_KIND_LOTTERY;
    buf
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Member {
    id: u32,
    party_no: u8,
    name: Option<String>,
    collects: bool,
    collects_for_alliance: bool,
}

/// One map session owns one of these, so zoning drops it with the party list.
#[derive(Debug, Default)]
pub(super) struct PartyLoot {
    members: Vec<Member>,
    /// The last [`Self::take_change`] answer; `None` before the first.
    reported: Option<Option<String>>,
}

impl PartyLoot {
    /// Apply a GROUP_TBL: listed members take its flags and keep their name,
    /// unlisted ones drop.
    pub(super) fn table(
        &mut self,
        listed: impl IntoIterator<Item = (u32, u8)>,
        quartermasters: &[u32],
        alliance_quartermasters: &[u32],
    ) {
        let known = std::mem::take(&mut self.members);
        self.members = listed
            .into_iter()
            .map(|(id, party_no)| Member {
                id,
                party_no,
                name: known
                    .iter()
                    .find(|member| member.id == id)
                    .and_then(|member| member.name.clone()),
                collects: quartermasters.contains(&id),
                collects_for_alliance: alliance_quartermasters.contains(&id),
            })
            .collect();
    }

    /// Apply a GROUP_LIST or a GROUP_LIST2.
    pub(super) fn list(
        &mut self,
        id: u32,
        party_no: u8,
        name: Option<&str>,
        collects: bool,
        collects_for_alliance: bool,
    ) {
        let index = match self.members.iter().position(|member| member.id == id) {
            Some(index) => index,
            None => {
                self.members.push(Member {
                    id,
                    party_no,
                    name: None,
                    collects,
                    collects_for_alliance,
                });
                self.members.len() - 1
            }
        };
        let member = &mut self.members[index];
        member.party_no = party_no;
        member.collects = collects;
        member.collects_for_alliance = collects_for_alliance;
        if let Some(name) = name {
            member.name = Some(name.to_owned());
        }
    }

    /// The quartermasters of the party that holds `own_id`, in list order.
    pub(super) fn quartermasters(&self, own_id: u32) -> Vec<String> {
        let Some(own) = self.members.iter().find(|member| member.id == own_id) else {
            return Vec::new();
        };
        self.members
            .iter()
            .filter(|member| member.collects && member.party_no == own.party_no)
            .filter_map(|member| member.name.clone())
            .collect()
    }

    /// The member whose name the treasure setting line shows: the own party's
    /// quartermaster while the own party is party 0, else the alliance's.
    fn setting_name(&self, own_id: u32) -> Option<String> {
        let own = self.members.iter().find(|member| member.id == own_id)?;
        let of_party = (own.party_no == 0)
            .then(|| {
                self.members
                    .iter()
                    .find(|member| member.party_no == 0 && member.collects)
            })
            .flatten();
        of_party
            .or_else(|| {
                self.members
                    .iter()
                    .find(|member| member.collects_for_alliance)
            })?
            .name
            .clone()
    }

    /// The setting name when it differs from the last answer. The first call
    /// always answers, so a new map session replaces what the last one left.
    pub(super) fn take_change(&mut self, own_id: u32) -> Option<Option<String>> {
        let now = self.setting_name(own_id);
        if self.reported.as_ref() == Some(&now) {
            return None;
        }
        self.reported = Some(now.clone());
        Some(now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn treasure_requests_set_the_change_kind_after_the_name() {
        for (packet, tail) in [
            (
                build_subpacket_group_quartermaster(1, "surveytwo"),
                [0, 4, 0, 0],
            ),
            (
                build_subpacket_alliance_quartermaster(1, "surveytwo"),
                [5, 4, 0, 0],
            ),
            (build_subpacket_group_lottery(1, "surveytwo"), [0, 5, 0, 0]),
        ] {
            assert_eq!(packet[..4], [0x77, 0x0c, 1, 0]);
            assert_eq!(&packet[4..20], b"Surveytwo\0\0\0\0\0\0\0");
            assert_eq!(packet[20..], tail);
        }
    }

    #[test]
    fn only_the_own_party_quartermaster_is_named() {
        let mut loot = PartyLoot::default();
        assert!(loot.quartermasters(1).is_empty());
        loot.table([(1, 0), (2, 0), (3, 1)], &[2, 3], &[]);
        assert!(loot.quartermasters(1).is_empty(), "no name arrived yet");
        loot.list(1, 0, Some("One"), false, false);
        loot.list(2, 0, Some("Two"), true, false);
        loot.list(3, 1, Some("Three"), true, false);
        assert_eq!(loot.quartermasters(1), ["Two"]);
        assert_eq!(loot.quartermasters(3), ["Three"]);
    }

    #[test]
    fn a_new_table_moves_the_setting_and_keeps_the_names() {
        let mut loot = PartyLoot::default();
        loot.list(1, 0, Some("One"), false, false);
        loot.list(2, 0, Some("Two"), true, false);
        loot.table([(1, 0), (2, 0)], &[1], &[]);
        assert_eq!(loot.quartermasters(1), ["One"]);
        loot.table([(1, 0)], &[], &[]);
        assert!(loot.quartermasters(1).is_empty());
        loot.table([(1, 0), (2, 0)], &[2], &[]);
        assert!(
            loot.quartermasters(1).is_empty(),
            "a member who left has no name"
        );
    }

    #[test]
    fn the_setting_names_the_party_quartermaster_then_the_alliance_one() {
        let mut loot = PartyLoot::default();
        loot.list(1, 0, Some("One"), false, false);
        assert_eq!(loot.take_change(1), Some(None), "the first call answers");
        assert_eq!(loot.take_change(1), None);
        loot.list(2, 0, Some("Two"), true, false);
        loot.list(3, 1, Some("Three"), true, true);
        assert_eq!(loot.take_change(1), Some(Some("Two".into())));
        assert_eq!(
            loot.take_change(3),
            Some(Some("Three".into())),
            "a party of another number uses the alliance setting"
        );
        loot.list(2, 0, Some("Two"), false, false);
        assert_eq!(loot.take_change(1), None, "Three still collects");
        loot.table([(1, 0), (2, 0)], &[], &[]);
        assert_eq!(loot.take_change(1), Some(None));
    }
}
