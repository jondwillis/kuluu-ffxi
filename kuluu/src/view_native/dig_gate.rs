//! Which `/dig` the client sends, refuses or ignores (kuluu-next-yqoc).
//!
//! The reference checked, in order, a Mog House, the player's own state, the
//! floor and the zone against the chocobo index. It printed nothing for the
//! first two, and "You cannot dig here." for the rest. A player in a Conflict
//! match also got nothing, and the list still showed Dig
//! (docs/observation-readings-reference-implement-084c-w468-20261225.json). The
//! Commands list reads only the floor, zone and index part.

use super::slash_commands::in_conflict;

/// What a `/dig` does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DigGate {
    /// Nothing is sent and nothing is printed.
    Silent,
    /// Nothing is sent and the refusal line is printed.
    Refused,
    /// The dig action is sent.
    Send,
}

/// The player's facts the rule reads, besides the Mog House.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DigFacts {
    /// The server status says the player rides a chocobo. An engaged, generic
    /// mounted or walking player does not.
    pub on_chocobo: bool,
    pub chocobo_index: u8,
    /// The floor under the player fails the terrain test.
    pub ground_refused: bool,
    /// The zone is one the reference treats as an \[S\] zone.
    pub s_zone: bool,
    /// The player's allegiance puts them in a Conflict match.
    pub in_conflict: bool,
}

/// The chocobo index that digs on any floor.
const ANY_FLOOR_INDEX: u8 = 3;
/// The chocobo indices that dig in an \[S\] zone.
const S_ZONE_INDICES: std::ops::RangeInclusive<u8> = 2..=4;
/// The chocobo index that never digs.
const NO_DIG_INDEX: u8 = 4;

impl DigFacts {
    pub fn observe(snapshot: &kuluu_snapshot::SceneSnapshot, ground_refused: bool) -> Self {
        Self {
            on_chocobo: snapshot.self_mount.is_some_and(|mount| mount.is_chocobo()),
            chocobo_index: snapshot.self_chocobo_index,
            ground_refused,
            s_zone: snapshot
                .zone_id
                .is_some_and(kuluu_render::fishing_spot::is_dig_refusing_zone),
            in_conflict: snapshot
                .self_char_id
                .and_then(|id| snapshot.entities.iter().find(|e| e.id == id))
                .is_some_and(|me| in_conflict(me.char_flags.allegiance)),
        }
    }

    /// Whether the floor, the zone or the chocobo index forbids digging. The Commands list
    /// drops its Dig row on this alone: neither a Conflict match nor a Mog House changes it
    /// (docs/chocobo-dig-row-static-read-implement-084c-w825-20261227.json).
    pub fn refused_here(self) -> bool {
        let floor = self.ground_refused && self.chocobo_index != ANY_FLOOR_INDEX;
        let zone = self.s_zone && !S_ZONE_INDICES.contains(&self.chocobo_index);
        floor || zone || self.chocobo_index == NO_DIG_INDEX
    }
}

/// What a `/dig` does for `facts`.
pub fn dig_gate(in_mog_house: bool, facts: DigFacts) -> DigGate {
    if in_mog_house || !facts.on_chocobo || facts.in_conflict {
        return DigGate::Silent;
    }
    if facts.refused_here() {
        DigGate::Refused
    } else {
        DigGate::Send
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RIDING: DigFacts = DigFacts {
        on_chocobo: true,
        chocobo_index: 0,
        ground_refused: false,
        s_zone: false,
        in_conflict: false,
    };

    fn own_entity(id: u32) -> kuluu_snapshot::Entity {
        kuluu_snapshot::Entity {
            id,
            act_index: 0,
            kind: kuluu_snapshot::EntityKind::Pc,
            name: None,
            pos: Default::default(),
            heading: 0,
            hp_pct: None,
            bt_target_id: 0,
            name_vis: None,
            face_target: 0,
            position_update: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            look: None,
            animation: 0,
            animationsub: 0,
            mount: None,
            status: 0,
            char_flags: Default::default(),
            monstrosity: false,
            monster_name: None,
            costume: None,
        }
    }

    #[test]
    fn a_conflict_match_is_silent_even_on_refused_ground() {
        for ground_refused in [false, true] {
            let facts = DigFacts {
                in_conflict: true,
                ground_refused,
                ..RIDING
            };
            assert_eq!(dig_gate(false, facts), DigGate::Silent);
            assert_eq!(facts.refused_here(), ground_refused, "the list row");
        }
    }

    #[test]
    fn the_conflict_fact_follows_the_own_allegiance() {
        for (allegiance, want) in [(0, false), (3, true), (5, true)] {
            let mut me = own_entity(7);
            me.char_flags.allegiance = allegiance;
            let snapshot = kuluu_snapshot::SceneSnapshot {
                self_char_id: Some(7),
                entities: vec![me],
                ..Default::default()
            };
            assert_eq!(
                DigFacts::observe(&snapshot, false).in_conflict,
                want,
                "allegiance {allegiance}"
            );
        }
    }

    #[test]
    fn a_mog_house_is_silent() {
        assert_eq!(dig_gate(true, RIDING), DigGate::Silent);
    }

    /// Engaged (status 1), the generic mount (status 85) and foot all lack a
    /// chocobo, and the reference prints nothing for any of them.
    #[test]
    fn anything_but_a_chocobo_is_silent() {
        use kuluu_snapshot::{Mount, SceneSnapshot};
        for (status, mount) in [
            (ffxi_proto::decode::animation::NONE, None),
            (ffxi_proto::decode::animation::ATTACK, None),
            (
                ffxi_proto::decode::animation::MOUNT,
                Some(Mount::Other { mount_id: 2 }),
            ),
        ] {
            let snapshot = SceneSnapshot {
                self_server_status: status,
                self_mount: mount,
                ..Default::default()
            };
            let facts = DigFacts::observe(&snapshot, true);
            assert_eq!(dig_gate(false, facts), DigGate::Silent, "status {status}");
        }
    }

    #[test]
    fn index_3_skips_the_floor_test() {
        for index in 0..8 {
            let facts = DigFacts {
                chocobo_index: index,
                ground_refused: true,
                ..RIDING
            };
            let want = if index == 3 {
                DigGate::Send
            } else {
                DigGate::Refused
            };
            assert_eq!(dig_gate(false, facts), want, "index {index}");
        }
    }

    #[test]
    fn the_s_zones_take_index_2_and_3_and_index_4_never_digs() {
        for (s_zone, index, want) in [
            (true, 0, DigGate::Refused),
            (true, 1, DigGate::Refused),
            (true, 2, DigGate::Send),
            (true, 3, DigGate::Send),
            (true, 4, DigGate::Refused),
            (true, 5, DigGate::Refused),
            (false, 0, DigGate::Send),
            (false, 4, DigGate::Refused),
        ] {
            let facts = DigFacts {
                chocobo_index: index,
                s_zone,
                ..RIDING
            };
            assert_eq!(
                dig_gate(false, facts),
                want,
                "s_zone {s_zone} index {index}"
            );
        }
    }

    #[test]
    fn the_facts_come_from_the_snapshot() {
        let snapshot = kuluu_snapshot::SceneSnapshot {
            zone_id: Some(80),
            self_mount: Some(kuluu_snapshot::Mount::Chocobo {
                colour: Default::default(),
            }),
            self_chocobo_index: 2,
            ..Default::default()
        };
        assert_eq!(
            DigFacts::observe(&snapshot, false),
            DigFacts {
                on_chocobo: true,
                chocobo_index: 2,
                ground_refused: false,
                s_zone: true,
                in_conflict: false,
            }
        );
    }
}
