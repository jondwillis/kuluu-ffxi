//! The Config > Effects relation filter for battle particle effects.
//!
//! The reference admits an effect only after it checks the displayed 4 x 4
//! source and target categories of Config > Effects (original-binary survey
//! of 2026-11-20: bits 1 to 16 of the Effects word, read at the effect
//! admission routine). [`EffectFilter`] is that semantic contract.
//! The host writes it from the Config rows; with no writer it removes nothing,
//! the same as every row OFF.
//!
//! Row sense: the page help reads "Remove onscreen battle effects to improve
//! frame rate", so an ON row removes the effects of its relation. A paired
//! live trial of that sense is still open on the Bead.
//!
//! "All effects during battle" scopes the relation rows to battle: paired
//! reference trials of 2026-11-28 drew every effect out of battle with the
//! row ON, even with a relation row ON, and removed the self result effect
//! with the row OFF. With the row ON Kuluu removes effects only while the
//! player's server status is engaged (1) or dead (3). Whether being fought without engaging counts as battle
//! is unobserved.
//!
//! Casting effects (`ca??` routines) are never removed: the reference keeps
//! the cast sparkles with the row ON and drops only the result effect.
//!
//! "Screen shaking" (bit 17) is the one row that is not a relation. When it is
//! ON, [`EffectFilter::screen_shaking_suppressed`] tells the particle 0x5F
//! element to skip, so it requests neither the camera shake nor the
//! controller vibration. The row hides no other effect.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use kuluu_snapshot::{EntityKind, PartyMember};

use crate::components::WorldEntity;
use crate::entity_table::EntityTable;
use crate::snapshot::SceneState;

/// One side of a Config > Effects relation, in the page's row order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EffectParty {
    You,
    Monster,
    Party,
    NonPartyPc,
}

impl EffectParty {
    pub const ALL: [Self; 4] = [Self::You, Self::Monster, Self::Party, Self::NonPartyPc];

    const fn index(self) -> u16 {
        self as u16
    }

    /// The category of one actor, as seen from `self_id`'s party. Pets, NPCs
    /// and other kinds have no row, so their effects are never removed.
    pub fn of(
        id: u32,
        kind: EntityKind,
        self_id: Option<u32>,
        party: &[PartyMember],
    ) -> Option<Self> {
        if self_id == Some(id) {
            return Some(Self::You);
        }
        match kind {
            EntityKind::Mob => Some(Self::Monster),
            EntityKind::Pc => {
                let own = self_id.and_then(|me| party.iter().find(|m| m.id == me));
                let member = party.iter().find(|m| m.id == id);
                Some(match (own, member) {
                    (Some(own), Some(member)) if own.party_no == member.party_no => Self::Party,
                    _ => Self::NonPartyPc,
                })
            }
            _ => None,
        }
    }
}

/// The Effects relations the player removed. Bit `source * 4 + target`.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct EffectFilter {
    relations: u16,
    battle_only: bool,
    screen_shaking_suppressed: bool,
}

impl EffectFilter {
    pub const fn from_relations(relations: u16) -> Self {
        Self {
            relations,
            battle_only: false,
            screen_shaking_suppressed: false,
        }
    }

    /// Records the Screen shaking row (bit 17). ON suppresses the particle 0x5F camera shake
    /// and its vibration.
    pub const fn screen_shaking_suppressed(mut self, suppressed: bool) -> Self {
        self.screen_shaking_suppressed = suppressed;
        self
    }

    /// Whether the Screen shaking row is ON.
    pub const fn is_screen_shaking_suppressed(&self) -> bool {
        self.screen_shaking_suppressed
    }

    /// Applies the relations only while the player is engaged, as the
    /// "All effects during battle" row does when it is ON.
    pub const fn battle_only(mut self, battle_only: bool) -> Self {
        self.battle_only = battle_only;
        self
    }

    pub fn removes(&self, source: EffectParty, target: EffectParty) -> bool {
        self.relations & (1 << (source.index() * 4 + target.index())) != 0
    }
}

/// Server status byte of a dead player (reference readback).
const STATUS_DEAD: u8 = 3;

/// Whether the player's own server status counts as battle for the
/// "All effects during battle" scope: engaged (1) or dead (3). The snapshot
/// byte is the only engage signal for the local player, because the server
/// sends no target update for it, and the session clears it on zone change.
pub const fn battle_status(self_server_status: u8) -> bool {
    self_server_status == ffxi_proto::decode::animation::ATTACK || self_server_status == STATUS_DEAD
}

/// Whether `routine` belongs to the hit-reaction chain: the `chit` spark that the damage
/// routine links onto the attacker and the `hi??` reactions on the victim. With only
/// Party -> monster ON the reference removed these sparks both for a party member hitting a
/// monster and for a monster hitting a party member (D-T5 in
/// docs/chat-filters-damage-matrix-paired-observations-20261202.json), so one relation bit
/// removes both directions.
fn is_hit_chain(routine: [u8; 4]) -> bool {
    routine == *b"chit" || routine.starts_with(b"hi")
}

/// What the effect scheduler reads to admit an effect.
#[derive(SystemParam)]
pub struct EffectGate<'w, 's> {
    filter: Option<Res<'w, EffectFilter>>,
    table: Option<Res<'w, EntityTable>>,
    state: Option<Res<'w, SceneState>>,
    actors: Query<'w, 's, &'static WorldEntity>,
}

impl EffectGate<'_, '_> {
    /// Whether the filter removes an effect cast by `source` on `target`. An
    /// effect with no target counts as aimed at its source. `routine` is the
    /// emitting routine's FourCC; casting routines are never removed.
    pub fn removes(&self, source: Entity, target: Option<Entity>, routine: [u8; 4]) -> bool {
        let Some(filter) = self.filter.as_deref().filter(|f| f.relations != 0) else {
            return false;
        };
        if routine.starts_with(b"ca") {
            return false;
        }
        let (Some(table), Some(state)) = (self.table.as_deref(), self.state.as_deref()) else {
            return false;
        };
        if filter.battle_only && !battle_status(state.snapshot.self_server_status) {
            return false;
        }
        let party_of = |entity: Entity| {
            let actor = self.actors.get(entity).ok()?;
            EffectParty::of(actor.id, actor.kind, table.self_id(), &state.snapshot.party)
        };
        let Some(source_party) = party_of(source) else {
            return false;
        };
        let target_party = target.map_or(Some(source_party), party_of);
        target_party.is_some_and(|target_party| {
            filter.removes(source_party, target_party)
                || (is_hit_chain(routine) && filter.removes(target_party, source_party))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    fn member(id: u32, party_no: u8) -> PartyMember {
        PartyMember {
            id,
            act_index: 0,
            name: None,
            hp: 0,
            mp: 0,
            tp: 0,
            hp_pct: 0,
            mp_pct: 0,
            zone_no: 0,
            main_job: 0,
            main_job_lv: 0,
            sub_job: 0,
            sub_job_lv: 0,
            is_party_leader: false,
            is_alliance_leader: false,
            party_no,
            in_mog_house: false,
        }
    }

    #[test]
    fn categories_follow_the_roster() {
        let party = [member(1, 0), member(2, 0), member(3, 1)];
        let of = |id, kind| EffectParty::of(id, kind, Some(1), &party);
        assert_eq!(of(1, EntityKind::Pc), Some(EffectParty::You));
        assert_eq!(of(2, EntityKind::Pc), Some(EffectParty::Party));
        assert_eq!(of(3, EntityKind::Pc), Some(EffectParty::NonPartyPc));
        assert_eq!(of(9, EntityKind::Pc), Some(EffectParty::NonPartyPc));
        assert_eq!(of(7, EntityKind::Mob), Some(EffectParty::Monster));
        assert_eq!(of(8, EntityKind::Npc), None);
        assert_eq!(of(8, EntityKind::Pet), None);
    }

    #[test]
    fn solo_player_has_no_party_mates() {
        assert_eq!(
            EffectParty::of(5, EntityKind::Pc, Some(1), &[]),
            Some(EffectParty::NonPartyPc)
        );
    }

    #[test]
    fn one_relation_bit_removes_one_pair() {
        use EffectParty::*;
        let filter = EffectFilter::from_relations(1 << (Monster.index() * 4 + You.index()));
        for source in EffectParty::ALL {
            for target in EffectParty::ALL {
                assert_eq!(
                    filter.removes(source, target),
                    (source, target) == (Monster, You)
                );
            }
        }
        assert!(!EffectFilter::default().removes(You, Monster));
    }

    #[test]
    fn gate_removes_by_roster_and_keeps_targetless_self_effects() {
        let mut world = World::new();
        world.insert_resource(EffectFilter::from_relations(
            1 << (EffectParty::Monster.index() * 4 + EffectParty::You.index()),
        ));
        let mut table = EntityTable::default();
        table.set_self_id(Some(1));
        world.insert_resource(table);
        world.insert_resource(SceneState::default());
        let spawn = |world: &mut World, id, kind| {
            world
                .spawn(WorldEntity {
                    id,
                    act_index: 0,
                    kind,
                })
                .id()
        };
        let me = spawn(&mut world, 1, EntityKind::Pc);
        let mob = spawn(&mut world, 7, EntityKind::Mob);
        let other = spawn(&mut world, 9, EntityKind::Pc);
        let removed = world
            .run_system_once(move |gate: EffectGate| {
                (
                    gate.removes(mob, Some(me), *b"sp01"),
                    gate.removes(mob, Some(other), *b"sp01"),
                    gate.removes(me, Some(mob), *b"sp01"),
                    gate.removes(mob, None, *b"sp01"),
                    gate.removes(mob, Some(me), *b"cast"),
                )
            })
            .unwrap();
        assert_eq!(removed, (true, false, false, false, false));
    }

    #[test]
    fn hit_chain_effects_are_removed_in_both_directions_of_one_relation() {
        let mut world = World::new();
        world.insert_resource(EffectFilter::from_relations(
            1 << (EffectParty::Party.index() * 4 + EffectParty::Monster.index()),
        ));
        let mut table = EntityTable::default();
        table.set_self_id(Some(1));
        world.insert_resource(table);
        let mut scene = SceneState::default();
        scene.snapshot.party = vec![member(1, 0), member(9, 0)];
        world.insert_resource(scene);
        let spawn = |world: &mut World, id, kind| {
            world
                .spawn(WorldEntity {
                    id,
                    act_index: 0,
                    kind,
                })
                .id()
        };
        let mob = spawn(&mut world, 7, EntityKind::Mob);
        let partner = spawn(&mut world, 9, EntityKind::Pc);
        let removed = world
            .run_system_once(move |gate: EffectGate| {
                (
                    gate.removes(partner, Some(mob), *b"chit"),
                    gate.removes(mob, Some(partner), *b"chit"),
                    gate.removes(partner, Some(mob), *b"hi29"),
                    gate.removes(mob, Some(partner), *b"hi29"),
                    gate.removes(mob, Some(partner), *b"sp01"),
                )
            })
            .unwrap();
        assert_eq!(removed, (true, true, true, true, false));
    }

    #[test]
    fn battle_only_removes_just_while_self_status_is_engaged_or_dead() {
        let mut world = World::new();
        world.insert_resource(
            EffectFilter::from_relations(
                1 << (EffectParty::Monster.index() * 4 + EffectParty::You.index()),
            )
            .battle_only(true),
        );
        let mut table = EntityTable::default();
        table.set_self_id(Some(1));
        world.insert_resource(table);
        world.insert_resource(SceneState::default());
        let me = world
            .spawn(WorldEntity {
                id: 1,
                act_index: 0,
                kind: EntityKind::Pc,
            })
            .id();
        let mob = world
            .spawn(WorldEntity {
                id: 7,
                act_index: 0,
                kind: EntityKind::Mob,
            })
            .id();
        let check = move |gate: EffectGate| gate.removes(mob, Some(me), *b"sp01");
        let mut results = Vec::new();
        for status in [0u8, 1, 3, 33] {
            world
                .resource_mut::<SceneState>()
                .snapshot
                .self_server_status = status;
            results.push(world.run_system_once(check).unwrap());
        }
        assert_eq!(results, [false, true, true, false]);
    }
}
