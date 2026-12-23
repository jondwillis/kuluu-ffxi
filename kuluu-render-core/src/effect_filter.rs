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

    const fn bit(self) -> u8 {
        1 << self as u8
    }
}

/// The categories one actor falls in. You and Monster can both hold, as for a
/// charmed own pet; Party and Non-party PC are decided only when neither does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EffectClasses(u8);

impl EffectClasses {
    /// An actor Kuluu cannot find counts as a Non-party PC, as in the reference.
    pub const MISSING: Self = Self(EffectParty::NonPartyPc.bit());

    pub const fn single(party: EffectParty) -> Self {
        Self(party.bit())
    }

    pub const fn contains(self, party: EffectParty) -> bool {
        self.0 & party.bit() != 0
    }

    /// Classifies one actor from `self_id`'s point of view. `master_id` is the
    /// server id of the actor's master when it is a pet or charmed monster.
    /// `own_pet` marks the local player's own pet.
    pub fn of(
        id: u32,
        kind: EntityKind,
        master_id: Option<u32>,
        own_pet: bool,
        self_id: Option<u32>,
        party: &[PartyMember],
    ) -> Self {
        let mut bits = 0;
        if self_id == Some(id) || own_pet || (self_id.is_some() && master_id == self_id) {
            bits |= EffectParty::You.bit();
        }
        if kind == EntityKind::Mob {
            bits |= EffectParty::Monster.bit();
        }
        if bits == 0 {
            let in_own_party = |who: u32| {
                let own = self_id.and_then(|me| party.iter().find(|m| m.id == me));
                let member = party.iter().find(|m| m.id == who);
                matches!((own, member), (Some(own), Some(member)) if own.party_no == member.party_no)
            };
            bits = if in_own_party(id) {
                EffectParty::Party.bit()
            } else {
                EffectParty::NonPartyPc.bit()
            };
        }
        Self(bits)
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

    /// Whether any source class and target class pair has its row ON.
    pub fn removes_classes(&self, source: EffectClasses, target: EffectClasses) -> bool {
        EffectParty::ALL.into_iter().any(|s| {
            source.contains(s)
                && EffectParty::ALL
                    .into_iter()
                    .any(|t| target.contains(t) && self.removes(s, t))
        })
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
    /// effect with no target, or a target that is no actor, counts as a Non-party PC. `routine` is the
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
        let classes_of = |entity: Entity| {
            let actor = self.actors.get(entity).ok()?;
            let snap = &state.snapshot;
            let master_id = snap
                .entity_masters
                .iter()
                .find(|m| m.act_index == actor.act_index)
                .and_then(|m| {
                    self.actors
                        .iter()
                        .find(|a| a.act_index == m.master_act_index)
                        .map(|a| a.id)
                });
            let own_pet =
                actor.kind == EntityKind::Pet && snap.self_pet_targid == Some(actor.act_index);
            Some(EffectClasses::of(
                actor.id,
                actor.kind,
                master_id,
                own_pet,
                table.self_id(),
                &snap.party,
            ))
        };
        // Routines that run on a scene object rather than an actor (ambient and zone
        // effects, whose reference scope is open) stay unfiltered.
        let Some(source_classes) = classes_of(source) else {
            return false;
        };
        let target_classes = target.map_or(EffectClasses::MISSING, |t| {
            classes_of(t).unwrap_or(EffectClasses::MISSING)
        });
        filter.removes_classes(source_classes, target_classes)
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
            is_level_sync: false,
            in_mog_house: false,
        }
    }

    #[test]
    fn categories_follow_the_roster() {
        use EffectParty::*;
        let party = [member(1, 0), member(2, 0), member(3, 1)];
        let of = |id, kind, master| EffectClasses::of(id, kind, master, false, Some(1), &party);
        assert_eq!(of(1, EntityKind::Pc, None), EffectClasses::single(You));
        assert_eq!(of(2, EntityKind::Pc, None), EffectClasses::single(Party));
        assert_eq!(
            of(3, EntityKind::Pc, None),
            EffectClasses::single(NonPartyPc)
        );
        assert_eq!(
            of(9, EntityKind::Pc, None),
            EffectClasses::single(NonPartyPc)
        );
        assert_eq!(of(7, EntityKind::Mob, None), EffectClasses::single(Monster));
        // NPCs without the monster flag and unowned pets are Non-party PCs.
        assert_eq!(
            of(8, EntityKind::Npc, None),
            EffectClasses::single(NonPartyPc)
        );
        assert_eq!(
            of(8, EntityKind::Pet, None),
            EffectClasses::single(NonPartyPc)
        );
        // A partner's pet stays a Non-party PC even when its owner is in the own party
        // (paired trial kuluu-next-vxne.4.5, 2026-12-13: Party rows never removed it).
        assert_eq!(
            of(8, EntityKind::Pet, Some(2)),
            EffectClasses::single(NonPartyPc)
        );
        assert_eq!(
            of(8, EntityKind::Pet, Some(3)),
            EffectClasses::single(NonPartyPc)
        );
        assert_eq!(
            of(8, EntityKind::Pet, Some(9)),
            EffectClasses::single(NonPartyPc)
        );
    }

    #[test]
    fn own_pet_is_you_and_a_charmed_one_is_also_monster() {
        use EffectParty::*;
        let party = [member(1, 0)];
        let pet = EffectClasses::of(8, EntityKind::Pet, Some(1), false, Some(1), &party);
        assert_eq!(pet, EffectClasses::single(You));
        let flagged = EffectClasses::of(8, EntityKind::Mob, Some(1), false, Some(1), &party);
        assert!(flagged.contains(You) && flagged.contains(Monster));
        let by_target = EffectClasses::of(8, EntityKind::Pet, None, true, Some(1), &party);
        assert_eq!(by_target, EffectClasses::single(You));
    }

    #[test]
    fn solo_player_has_no_party_mates() {
        assert_eq!(
            EffectClasses::of(5, EntityKind::Pc, None, false, Some(1), &[]),
            EffectClasses::single(EffectParty::NonPartyPc)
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
    fn gate_classifies_pets_npcs_and_missing_targets() {
        use EffectParty::*;
        let row = |s: EffectParty, t: EffectParty| 1u16 << (s.index() * 4 + t.index());
        let mut world = World::new();
        world.insert_resource(EffectFilter::from_relations(
            row(Party, Party) | row(NonPartyPc, NonPartyPc),
        ));
        let mut table = EntityTable::default();
        table.set_self_id(Some(1));
        world.insert_resource(table);
        let mut scene = SceneState::default();
        scene.snapshot.party = vec![member(1, 0), member(2, 0)];
        scene.snapshot.entity_masters = vec![kuluu_snapshot::EntityMaster {
            act_index: 30,
            master_act_index: 20,
        }];
        world.insert_resource(scene);
        let mut spawn = |id, act_index, kind| {
            world
                .spawn(WorldEntity {
                    id,
                    act_index,
                    kind,
                })
                .id()
        };
        let partner = spawn(2, 20, EntityKind::Pc);
        let pet = spawn(5, 30, EntityKind::Pet);
        let npc = spawn(6, 40, EntityKind::Npc);
        let wild_pet = spawn(7, 50, EntityKind::Pet);
        let removed = world
            .run_system_once(move |gate: EffectGate| {
                (
                    gate.removes(pet, Some(partner), *b"sp01"),
                    gate.removes(npc, Some(npc), *b"sp01"),
                    gate.removes(npc, Some(wild_pet), *b"sp01"),
                    gate.removes(npc, None, *b"sp01"),
                    gate.removes(pet, None, *b"sp01"),
                    gate.removes(npc, Some(partner), *b"sp01"),
                )
            })
            .unwrap();
        assert_eq!(removed, (false, true, true, true, true, false));
    }

    #[test]
    fn hit_chain_is_removed_only_from_attacker_to_victim() {
        // Reference observer with only Party -> monster ON: a party member hitting a monster
        // loses the spark, a monster hitting a party member keeps it (paired trial
        // kuluu-next-vxne.4.7, 2026-12-13).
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
        let mob = world
            .spawn(WorldEntity {
                id: 7,
                act_index: 0,
                kind: EntityKind::Mob,
            })
            .id();
        let partner = world
            .spawn(WorldEntity {
                id: 9,
                act_index: 0,
                kind: EntityKind::Pc,
            })
            .id();
        let removed = world
            .run_system_once(move |gate: EffectGate| {
                (
                    gate.removes(partner, Some(mob), *b"chit"),
                    gate.removes(mob, Some(partner), *b"chit"),
                    gate.removes(mob, Some(partner), *b"hi29"),
                )
            })
            .unwrap();
        assert_eq!(removed, (true, false, false));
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
