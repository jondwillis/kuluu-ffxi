//! The order of the party list, which the party window rows and the `<pN>` slots follow.

use ffxi_proto::decode::GroupTblEntry;

use super::*;

const OWN: u32 = 42;
const LEADER: u32 = 7;
const THIRD: u32 = 99;
const HERE: u16 = 230;
const AWAY: u16 = 100;

fn entry(unique_no: u32, act_index: u16, zone_no: u16) -> GroupTblEntry {
    GroupTblEntry {
        unique_no,
        act_index,
        party_no: 0,
        is_party_leader: unique_no == LEADER,
        is_alliance_leader: false,
        zone_no,
    }
}

fn session() -> SessionState {
    SessionState {
        char_id: Some(OWN),
        zone_id: Some(HERE),
        ..Default::default()
    }
}

fn table(s: &mut SessionState, members: Vec<GroupTblEntry>) {
    s.apply_event(&AgentEvent::PartyTableReset { members });
}

fn others(s: &SessionState) -> Vec<u32> {
    let ids = s.party.iter().map(|m| m.id);
    ids.filter(|&id| id != OWN).collect()
}

/// The away member has the lowest target index and still stands after the leader.
#[test]
fn a_non_leader_lists_an_away_member_in_the_table_order() {
    let mut s = session();
    table(
        &mut s,
        vec![
            entry(LEADER, 1025, HERE),
            entry(OWN, 1024, HERE),
            entry(THIRD, 0, AWAY),
        ],
    );
    assert_eq!(others(&s), [LEADER, THIRD]);
}

#[test]
fn a_member_who_zones_out_and_back_keeps_the_place() {
    let mut s = session();
    let roster = |zone| {
        vec![
            entry(LEADER, 1025, zone),
            entry(OWN, 1024, HERE),
            entry(THIRD, 1026, HERE),
        ]
    };
    for zone in [HERE, AWAY, HERE] {
        table(&mut s, roster(zone));
        assert_eq!(others(&s), [LEADER, THIRD], "zone {zone}");
    }
}

/// The table lists the returning member first, and the list still puts it last.
#[test]
fn a_member_who_leaves_and_rejoins_goes_last() {
    let mut s = session();
    let all = vec![
        entry(LEADER, 1025, HERE),
        entry(OWN, 1024, HERE),
        entry(THIRD, 1026, HERE),
    ];
    table(&mut s, all.clone());
    table(&mut s, all[1..].to_vec());
    assert_eq!(others(&s), [THIRD]);
    table(&mut s, all);
    assert_eq!(others(&s), [THIRD, LEADER]);
}

/// Vitals can arrive before the first table. They seat no other member.
#[test]
fn vitals_ahead_of_the_table_do_not_change_the_order() {
    let mut s = session();
    let vitals = |id| {
        let mut member = tests::party_member(id, "", 500);
        member.name = None;
        AgentEvent::PartyMemberUpdated { member }
    };
    assert!(!s.apply_event(&vitals(THIRD)));
    assert!(s.party.is_empty());
    assert!(s.apply_event(&vitals(OWN)));
    table(
        &mut s,
        vec![
            entry(LEADER, 1025, HERE),
            entry(OWN, 1024, HERE),
            entry(THIRD, 1026, HERE),
        ],
    );
    assert_eq!(others(&s), [LEADER, THIRD]);
    assert!(s.apply_event(&vitals(THIRD)));
}
