//! The reference client's `<pN>` and `<aNN>` party and alliance slot order,
//! shared by chat text tokens and slash-command targets.
//!
//! The server numbers alliance parties by the alliance's global index, but
//! paired `/echo` observations of 2026-12-20 show the reference printing the
//! player's own party as `<p0>`..`<p5>` with the player first, then the other
//! parties as `<a10>`..`<a15>` and `<a20>`..`<a25>` in ascending server party
//! order. The tokens read the party window rows (`f_102042a0`, game 30261102_0),
//! where the first other party in the list comes first; a fresh server table
//! lists the parties in ascending order. Both token text and slash targets read
//! this one order. The own party also follows the order Party > Rearrange gave
//! its list (docs/parity-scorecard/party.json). FFXiMain.dll
//! carries the token list in .data as 8-byte records (char* name, u32 packed
//! kind and slot index); the slot index runs straight through all eighteen
//! without restarting per party (KNOWN_CLIENTS retail-2026-09, RVA 0x00357860).

use kuluu_snapshot::PartyMember;

/// Members in one party. An alliance is three parties of this many
/// (vendor/server/src/map/packets/s2c/0x0dd_group_list.cpp).
pub const PARTY_SLOTS: usize = 6;

/// Parties in an alliance.
pub const ALLIANCE_PARTIES: usize = 3;

/// The eighteen slots: `<p0>`..`<p5>`, `<a10>`..`<a15>`, then
/// `<a20>`..`<a25>`.
pub const SLOT_COUNT: usize = PARTY_SLOTS * ALLIANCE_PARTIES;

/// One slot's occupant.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SlotOccupant<'a> {
    /// A party row from the snapshot.
    Member(&'a PartyMember),
    /// The player alone, with no party row in the snapshot.
    SelfPlayer,
}

/// The occupants of the eighteen slots, in slot order. `<p0>`..`<p5>`
/// are the player's own party with the player first, then in the order of
/// `row_order` (`PartyRowOrder`; a member outside it follows in list order).
/// The other alliance parties follow in the order their first members stand in
/// `party`, members in list order. Empty slots are `None`.
pub fn slot_occupants<'a>(
    party: &'a [PartyMember],
    self_char_id: Option<u32>,
    row_order: &[u32],
) -> [Option<SlotOccupant<'a>>; SLOT_COUNT] {
    let mut slots = [None; SLOT_COUNT];
    let own_party_no = party
        .iter()
        .find(|m| Some(m.id) == self_char_id)
        .map_or(0, |m| m.party_no);
    let mut own: Vec<&PartyMember> = party
        .iter()
        .filter(|m| m.party_no == own_party_no)
        .collect();
    own.sort_by_key(|m| {
        let row = row_order.iter().position(|&id| id == m.id);
        (Some(m.id) != self_char_id, row.unwrap_or(usize::MAX))
    });
    if own.is_empty() {
        slots[0] = Some(SlotOccupant::SelfPlayer);
    } else {
        for (slot, member) in own.into_iter().take(PARTY_SLOTS).enumerate() {
            slots[slot] = Some(SlotOccupant::Member(member));
        }
    }
    let mut other_party_nos: Vec<u8> = Vec::new();
    for no in party.iter().map(|m| m.party_no) {
        if no != own_party_no && !other_party_nos.contains(&no) {
            other_party_nos.push(no);
        }
    }
    for (party_index, party_no) in other_party_nos
        .iter()
        .take(ALLIANCE_PARTIES - 1)
        .enumerate()
    {
        let base = PARTY_SLOTS * (party_index + 1);
        for (index, member) in party
            .iter()
            .filter(|m| m.party_no == *party_no)
            .take(PARTY_SLOTS)
            .enumerate()
        {
            slots[base + index] = Some(SlotOccupant::Member(member));
        }
    }
    slots
}

/// The slot index of a lowercased `<pN>` or `<aNN>` token, with or without
/// its angle brackets.
pub fn token_slot(token: &str) -> Option<usize> {
    let token = token.strip_prefix('<').unwrap_or(token);
    let token = token.strip_suffix('>').unwrap_or(token);
    if let Some(slot) = token.strip_prefix('p') {
        let slot = slot
            .parse::<usize>()
            .ok()
            .filter(|slot| *slot < PARTY_SLOTS)?;
        return Some(slot);
    }
    let slot = token.strip_prefix('a')?;
    if slot.len() != 2 {
        return None;
    }
    let party: usize = slot[..1].parse().ok()?;
    let index: usize = slot[1..].parse().ok()?;
    if !(1..ALLIANCE_PARTIES).contains(&party) || index >= PARTY_SLOTS {
        return None;
    }
    Some(party * PARTY_SLOTS + index)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn member(id: u32, party_no: u8) -> PartyMember {
        PartyMember {
            name: Some(format!("M{id}")),
            ..crate::view_native::slash_commands::tests::party_member(id, id as u16, party_no)
        }
    }

    fn ids(slots: &[Option<SlotOccupant<'_>>]) -> Vec<Option<u32>> {
        slots
            .iter()
            .map(|slot| match slot {
                Some(SlotOccupant::Member(member)) => Some(member.id),
                Some(SlotOccupant::SelfPlayer) => Some(0),
                None => None,
            })
            .collect()
    }

    #[test]
    fn the_own_party_follows_the_rearranged_order() {
        let party = [member(1, 0), member(2, 0), member(3, 0), member(4, 0)];
        let got = ids(&slot_occupants(&party, Some(1), &[1, 3, 2]));
        assert_eq!(&got[0..5], &[Some(1), Some(3), Some(2), Some(4), None]);
    }

    #[test]
    fn own_party_is_first_and_alliance_parties_follow_in_list_order() {
        let party = [
            member(1, 0),
            member(2, 0),
            member(5, 1),
            member(4, 1),
            member(6, 2),
        ];
        let slots = slot_occupants(&party, Some(4), &[]);
        let got = ids(&slots);
        assert_eq!(&got[0..6], &[Some(4), Some(5), None, None, None, None]);
        assert_eq!(&got[6..12], &[Some(1), Some(2), None, None, None, None]);
        assert_eq!(&got[12..18], &[Some(6), None, None, None, None, None]);
    }

    #[test]
    fn solo_player_occupies_p0() {
        let slots = slot_occupants(&[], Some(4), &[]);
        let got = ids(&slots);
        assert_eq!(got[0], Some(0));
        assert!(got[1..].iter().all(Option::is_none));
    }

    #[test]
    fn token_slots_match_the_slot_order() {
        assert_eq!(token_slot("p0"), Some(0));
        assert_eq!(token_slot("<p0>"), Some(0));
        assert_eq!(token_slot("<a10>"), Some(6));
        assert_eq!(token_slot("p5"), Some(5));
        assert_eq!(token_slot("a10"), Some(6));
        assert_eq!(token_slot("a15"), Some(11));
        assert_eq!(token_slot("a20"), Some(12));
        assert_eq!(token_slot("a25"), Some(17));
        assert_eq!(token_slot("p6"), None);
        assert_eq!(token_slot("a30"), None);
        assert_eq!(token_slot("a1"), None);
        assert_eq!(token_slot("st"), None);
    }
}
