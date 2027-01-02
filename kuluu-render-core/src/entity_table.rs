//! Single-authority entity table.
//!
//! The ingest system mirrors every snapshot/delta into this resource so
//! consumers read one fact store instead of re-scanning
//! `SceneSnapshot.entities`: `sync_entities_system` iterates
//! [`EntityTable::changed_ids`] only, and `nameplate_billboard` reads live
//! records per frame. `SceneSnapshot.entities` is still populated in parallel
//! until every consumer has moved over.

use std::collections::{HashMap, HashSet};

use bevy::prelude::*;
use kuluu_snapshot::{status_type, Entity, SceneDelta, SceneSnapshot};

/// One wire entity plus change bookkeeping. `dirty` is set on every upsert and
/// cleared when [`EntityTable::changed_ids`] reports the id.
#[derive(Debug, Clone)]
pub struct EntityRecord {
    pub entity: Entity,
    pub dirty: bool,
    /// Whether this spawn has carried a status other than `CUTSCENE_ONLY`.
    revealed: bool,
    /// The last show (`true`) or hide (`false`) cue of the running event for this actor.
    /// It replaces the status rule until the event ends: events show `CUTSCENE_ONLY`
    /// actors and hide normal ones without a status change.
    cutscene_shown: Option<bool>,
    /// Whether a running event draws its own scene map, which leaves a door or
    /// other zone object out; see [`EntityTable::set_event_scene`].
    event_scene: bool,
    /// Set at an event end; see [`EntityRecord::actor_released`].
    released: bool,
    /// An option keeps this record without an actor; see [`EntityTable::set_withheld`].
    withheld: bool,
    /// The optional actor limit left this record without a place; see
    /// [`EntityTable::set_over_actor_limit`].
    over_limit: bool,
}

impl EntityRecord {
    fn new(entity: &Entity) -> Self {
        Self {
            entity: entity.clone(),
            dirty: true,
            revealed: entity.status != status_type::CUTSCENE_ONLY,
            cutscene_shown: None,
            event_scene: false,
            released: false,
            withheld: false,
            over_limit: false,
        }
    }

    fn update(&mut self, entity: &Entity) {
        self.entity = entity.clone();
        self.dirty = true;
        self.revealed |= entity.status != status_type::CUTSCENE_ONLY;
    }

    /// Pass-throughs so consumers read facts through one type: the entity sync
    /// stamps Visibility from `is_invisible`/`name_hidden`, the self-dead check
    /// uses `is_dead`.
    ///
    /// The reference draws nothing for an entity that spawns `CUTSCENE_ONLY`,
    /// whatever its animation or look. A later status reveals it, and a return
    /// to `CUTSCENE_ONLY` leaves it drawn until it despawns. A running event's
    /// show or hide cue replaces that rule; see [`EntityTable::set_cutscene_shown`].
    pub fn is_invisible(&self) -> bool {
        self.withheld || self.hidden_by_server() || !self.is_revealed()
    }

    /// `Flags1.InvisFlag` (bit 29), PCs only — see [`Entity::invis_flag`] on the
    /// record's entity.
    pub fn invis_flag(&self) -> bool {
        self.entity.invis_flag()
    }

    pub fn name_hidden(&self) -> bool {
        self.entity.name_hidden()
    }

    /// Whether a running event shows this spawn or, without an event cue, whether
    /// it has carried a status other than `CUTSCENE_ONLY` and is not an NPC or a
    /// living mob in `DISAPPEAR`.
    ///
    /// The reference draws no NPC in `DISAPPEAR` outside an event that shows it.
    /// The four actors of the Mog House first-talk event spawn in `DISAPPEAR`.
    /// The event shows the second Moogle and the reference draws it; after the
    /// event it is gone, though no status change arrives. The other three are
    /// never shown and never drawn (docs/event-mog-house-first-talk-observations.json).
    ///
    /// A living mob that the server removes with `DISAPPEAR` and no despawn keeps
    /// its entity record in the reference, with no actor and no nameplate
    /// (kuluu-next-w7r7.119).
    ///
    /// A record that the optional actor limit left without a place is not revealed either.
    pub fn is_revealed(&self) -> bool {
        !self.over_limit && self.revealed_by_status_or_event()
    }

    /// [`Entity::is_invisible`], except that an event's show cue draws a
    /// [`Entity::hidden_unless_shown`] actor. The reference hides an event participant only by
    /// the event's own hide bit
    /// (docs/event-scene-map-actor-rule-implement-084c-w723-20261226.json).
    pub fn hidden_by_server(&self) -> bool {
        let shown_over_status = self.cutscene_shown == Some(true)
            && self.entity.hidden_unless_shown()
            && !self.entity.visibility_gated();
        self.entity.is_invisible() && !shown_over_status
    }

    fn revealed_by_status_or_event(&self) -> bool {
        self.cutscene_shown.unwrap_or(
            !self.left_out_by_scene_map()
                && self.revealed
                && !self.is_disappeared_npc_or_living_mob(),
        )
    }

    /// Whether a player option keeps this record without an actor; see
    /// [`EntityTable::set_withheld`].
    pub fn withheld(&self) -> bool {
        self.withheld
    }

    /// Whether the optional actor limit left this record without an actor.
    pub fn over_actor_limit(&self) -> bool {
        self.over_limit
    }

    /// Whether this record owns no actor although its entity is there: an event end, the actor
    /// limit or a player option took it. Its model is built again when this ends.
    pub fn without_actor(&self) -> bool {
        self.actor_released() || self.over_limit || self.withheld
    }

    /// [`Self::is_invisible`] without the actor limit: whether the server, an event or a
    /// player option hides this record.
    pub fn hidden_apart_from_actor_limit(&self) -> bool {
        self.withheld || self.hidden_by_server() || !self.revealed_by_status_or_event()
    }

    /// Whether an event end removed this spawn's model. The reference frees the
    /// actor of each NPC that spawned `CUTSCENE_ONLY` and still has that status
    /// when the event VM ends
    /// (docs/event-cleanup-and-preempted-wait-paired-observations-implement-0e8f-w47-20261224.json).
    /// A later status, a show cue, or the next event start gives it a model again.
    pub fn actor_released(&self) -> bool {
        self.released && !self.revealed && self.cutscene_shown.is_none()
    }

    /// The last show (`true`) or hide (`false`) cue of the running event for
    /// this actor, or `None` when the event has not shown or hidden it.
    pub fn event_shown(&self) -> Option<bool> {
        self.cutscene_shown
    }

    /// Whether the running event keeps this spawn out: by a hide cue, or because
    /// the event's scene map leaves it out without a show cue.
    pub fn event_hidden(&self) -> bool {
        !self.cutscene_shown.unwrap_or(!self.left_out_by_scene_map())
    }

    fn left_out_by_scene_map(&self) -> bool {
        self.event_scene && self.entity.kind == kuluu_snapshot::EntityKind::Other
    }

    /// Whether the reference holds no actor for this `DISAPPEAR` record, so
    /// nothing attached to the actor draws either.
    pub fn disappeared_without_actor(&self) -> bool {
        self.entity.status == status_type::DISAPPEAR && !self.is_revealed()
    }

    /// Dead mobs are left out: their `DISAPPEAR` ends the despawn sequence
    /// ([`kuluu_render_actors::corpse_fade::DespawnPhase::Disappeared`]), which owns their body
    /// and nameplate from then on.
    fn is_disappeared_npc_or_living_mob(&self) -> bool {
        let owned_here = match self.entity.kind {
            kuluu_snapshot::EntityKind::Npc => true,
            kuluu_snapshot::EntityKind::Mob => !self.entity.is_dead(),
            _ => false,
        };
        owned_here && self.entity.status == status_type::DISAPPEAR
    }

    pub fn is_dead(&self) -> bool {
        self.entity.is_dead()
    }
}

/// Every live wire entity keyed by id. `live` keeps insertion order for stable
/// full-table iteration; `removed_since_drain` carries despawns to the next
/// [`Self::changed_ids`] call so removals reach consumers exactly once.
#[derive(Debug, Default, Resource)]
pub struct EntityTable {
    records: HashMap<u32, EntityRecord>,
    live: Vec<u32>,
    self_id: Option<u32>,
    removed_since_drain: HashSet<u32>,
    event_scene: bool,
}

impl EntityTable {
    /// Insert or replace one entity. A re-upsert voids a same-window removal.
    pub fn upsert(&mut self, entity: &Entity) {
        let id = entity.id;
        match self.records.get_mut(&id) {
            Some(rec) => rec.update(entity),
            None => {
                self.live.push(id);
                let mut record = EntityRecord::new(entity);
                record.event_scene = self.event_scene && !self.is_self(id);
                self.records.insert(id, record);
            }
        }
        self.removed_since_drain.remove(&id);
    }

    /// Drop one entity. Returns whether it was live; a no-op removal reports
    /// nothing on the next drain.
    pub fn remove(&mut self, id: u32) -> bool {
        if self.records.remove(&id).is_some() {
            self.live.retain(|x| *x != id);
            self.removed_since_drain.insert(id);
            true
        } else {
            false
        }
    }

    pub fn get(&self, id: u32) -> Option<&EntityRecord> {
        self.records.get(&id)
    }

    /// Records that a running event shows or hides `id`. The cue holds until the
    /// next one or until [`Self::clear_cutscene_shown`] runs.
    ///
    /// Observed in Bastok Mines event 1: the reference draws Hani, a `CUTSCENE_ONLY`
    /// actor, between the event's show and hide cues, and draws neither model nor
    /// name for Nangst, a normal actor, after his hide cue. Whether the reference
    /// keeps a shown actor after an event that never hides it is unobserved.
    pub fn set_cutscene_shown(&mut self, id: u32, shown: bool) {
        if let Some(record) = self.records.get_mut(&id) {
            if record.cutscene_shown != Some(shown) {
                record.cutscene_shown = Some(shown);
                record.dirty = true;
            }
        }
    }

    /// Drops every event show and hide at the end of the event.
    pub fn clear_cutscene_shown(&mut self) {
        for record in self.records.values_mut() {
            if record.cutscene_shown.take().is_some() {
                record.dirty = true;
            }
        }
    }

    /// Removes the model of every NPC that has carried no status but
    /// `CUTSCENE_ONLY`, at an event end, zone change or disconnect. Returns their ids.
    pub fn release_event_actors(&mut self) -> Vec<u32> {
        let mut released = Vec::new();
        for (&id, record) in &mut self.records {
            if record.entity.kind == kuluu_snapshot::EntityKind::Npc && !record.revealed {
                record.released = true;
                record.dirty = true;
                released.push(id);
            }
        }
        released
    }

    /// Gives every released spawn its model again, at an event start.
    pub fn restore_event_actors(&mut self) {
        for record in self.records.values_mut() {
            if std::mem::take(&mut record.released) {
                record.dirty = true;
            }
        }
    }

    /// Keeps exactly the records in `ids` without an actor for a player option. Returns
    /// whether any record changed.
    pub fn set_withheld(&mut self, ids: &HashSet<u32>) -> bool {
        let mut changed = false;
        for (id, record) in &mut self.records {
            let withheld = ids.contains(id);
            if record.withheld != withheld {
                record.withheld = withheld;
                record.dirty = true;
                changed = true;
            }
        }
        changed
    }

    /// Leaves exactly the records in `ids` without an actor for the actor limit. Returns the
    /// ids whose state changed.
    pub fn set_over_actor_limit(&mut self, ids: &HashSet<u32>) -> Vec<u32> {
        let mut changed = Vec::new();
        for (&id, record) in &mut self.records {
            let over = ids.contains(&id);
            if record.over_limit != over {
                record.over_limit = over;
                record.dirty = true;
                changed.push(id);
            }
        }
        changed
    }

    /// Records whether a running event draws its own scene map (opcode 0x34).
    ///
    /// The map load hides no character. The reference draws Jack of Spades, a
    /// participant with status `NORMAL` and no show cue, over the scene map of
    /// Windurst Woods event 367. Nanaa Mihgo stays out there because she spawns
    /// `CUTSCENE_ONLY`. An event that empties its scene map does so with a hide
    /// cue or with the mode bit that withholds non-participants
    /// (docs/event-scene-map-actor-rule-implement-084c-w723-20261226.json).
    ///
    /// Doors, lifts and ships belong to the zone map that the scene map
    /// replaces, so they stay out unless the event shows them. That part is
    /// Kuluu's choice: no trial has observed one over a scene map.
    pub fn set_event_scene(&mut self, active: bool) {
        self.event_scene = active;
        let self_id = self.self_id;
        for (&id, record) in &mut self.records {
            let hidden = active && self_id != Some(id);
            if record.event_scene != hidden {
                record.event_scene = hidden;
                record.dirty = true;
            }
        }
    }

    /// All live records in insertion order.
    pub fn iter(&self) -> impl Iterator<Item = &EntityRecord> + '_ {
        self.live.iter().filter_map(|id| self.records.get(id))
    }

    pub fn len(&self) -> usize {
        self.records.len()
    }

    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    /// Ids upserted or removed since the last call; clears that state.
    /// Upserts report in table insertion order. A same-window
    /// remove-then-upsert reports once, as an upsert (the record exists); an
    /// upsert-then-remove reports once, as a removal (`get` is None for it).
    /// Removal order within one drain is unspecified.
    pub fn changed_ids(&mut self) -> Vec<u32> {
        let mut out: Vec<u32> = Vec::new();
        for &id in &self.live {
            if let Some(rec) = self.records.get_mut(&id) {
                if rec.dirty {
                    rec.dirty = false;
                    out.push(id);
                }
            }
        }
        out.extend(self.removed_since_drain.drain());
        out
    }

    /// Full replace from a snapshot (resync / zone change). Every record is
    /// dirty; ids that were live but are absent from the snapshot become
    /// pending removals. Ids still present void any pending removal of theirs.
    /// An id present before and after is the same spawn, so it keeps its reveal
    /// and its event show.
    pub fn apply_snapshot(&mut self, snap: &SceneSnapshot) {
        let mut records = HashMap::with_capacity(snap.entities.len());
        let mut live = Vec::with_capacity(snap.entities.len());
        for e in &snap.entities {
            let mut record = EntityRecord::new(e);
            record.event_scene = self.event_scene && !self.is_self(e.id);
            if let Some(previous) = self.records.get(&e.id) {
                record.revealed |= previous.revealed;
                record.cutscene_shown = previous.cutscene_shown;
                record.released = previous.released;
                record.over_limit = previous.over_limit;
            }
            records.insert(e.id, record);
            live.push(e.id);
        }
        self.removed_since_drain
            .retain(|id| !records.contains_key(id));
        for id in self.live.iter().copied() {
            if !records.contains_key(&id) {
                self.removed_since_drain.insert(id);
            }
        }
        self.records = records;
        self.live = live;
    }

    /// Apply one delta: upserts first, then removals — the same order as
    /// `snapshot::apply_delta`, so a remove-then-upsert of one id in a single
    /// delta nets to an upsert.
    pub fn apply_delta(&mut self, delta: &SceneDelta) {
        for e in &delta.entities_upserted {
            self.upsert(e);
        }
        for &id in &delta.entities_removed {
            self.remove(id);
        }
    }

    /// Stamped at zone entry; until then `is_self` is false. The char id only
    /// changes on connect/zone entry and full snapshots carry it; `0` is not a
    /// valid character id, so the caller filters it out to keep `is_self`
    /// false for an unstamped slot.
    pub fn set_self_id(&mut self, id: Option<u32>) {
        self.self_id = id;
    }

    pub fn self_id(&self) -> Option<u32> {
        self.self_id
    }

    pub fn is_self(&self, id: u32) -> bool {
        self.self_id.is_some_and(|s| s == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_snapshot::{EntityKind, Vec3};

    fn ent(id: u32, x: f32) -> Entity {
        Entity {
            id,
            act_index: 1,
            kind: EntityKind::Mob,
            name: Some(format!("e{id}")),
            pos: Vec3 { x, y: 0.0, z: 0.0 },
            heading: 0,
            hp_pct: Some(100),
            bt_target_id: 0,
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
            name_vis: None,
        }
    }

    fn snap_of(ids: &[u32]) -> SceneSnapshot {
        SceneSnapshot {
            entities: ids.iter().map(|id| ent(*id, 0.0)).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn upsert_inserts_then_updates_without_duplicating() {
        let mut t = EntityTable::default();
        t.upsert(&ent(1, 0.0));
        t.upsert(&ent(2, 5.0));
        assert_eq!(t.len(), 2);

        t.upsert(&ent(1, 99.0));
        assert_eq!(t.len(), 2, "same id must update in place");
        let rec = t.get(1).expect("id=1 live");
        assert_eq!(rec.entity.pos.x, 99.0);

        let ids: Vec<u32> = t.iter().map(|r| r.entity.id).collect();
        assert_eq!(
            ids,
            vec![1, 2],
            "insertion order is stable for full-table iteration"
        );
    }

    #[test]
    fn changed_ids_reports_upserts_once_and_clears() {
        let mut t = EntityTable::default();
        t.upsert(&ent(1, 0.0));
        t.upsert(&ent(1, 1.0));

        assert_eq!(t.changed_ids(), vec![1], "same window: still one report");
        assert!(t.changed_ids().is_empty(), "drain clears the dirty flags");

        t.upsert(&ent(2, 0.0));
        assert_eq!(t.changed_ids(), vec![2], "only new changes report");
    }

    #[test]
    fn removal_reports_once_and_get_is_none() {
        let mut t = EntityTable::default();
        t.upsert(&ent(1, 0.0));
        assert_eq!(t.changed_ids(), vec![1]);

        assert!(t.remove(1), "live id removes");
        assert!(!t.remove(1), "second remove is a no-op");
        assert!(t.get(1).is_none());
        assert_eq!(t.len(), 0);

        let changed = t.changed_ids();
        assert_eq!(changed, vec![1], "removal reaches the drain exactly once");
        assert!(t.changed_ids().is_empty());
    }

    #[test]
    fn same_window_upsert_then_remove_nets_to_removal() {
        let mut t = EntityTable::default();
        t.upsert(&ent(7, 0.0));
        t.remove(7);

        let changed = t.changed_ids();
        assert_eq!(changed, vec![7]);
        assert!(t.get(7).is_none(), "record must be gone");
    }

    #[test]
    fn same_window_remove_then_upsert_nets_to_upsert() {
        let mut t = EntityTable::default();
        t.upsert(&ent(7, 0.0));
        assert_eq!(t.changed_ids(), vec![7]);
        t.remove(7);
        t.upsert(&ent(7, 42.0));

        let changed = t.changed_ids();
        assert_eq!(changed, vec![7], "reported once, as an upsert");
        assert_eq!(t.get(7).expect("record back").entity.pos.x, 42.0);
    }

    #[test]
    fn apply_snapshot_replaces_and_reports_gone_ids() {
        let mut t = EntityTable::default();
        t.upsert(&ent(1, 0.0));
        t.upsert(&ent(2, 0.0));
        assert_eq!(t.changed_ids(), vec![1, 2]);

        t.apply_snapshot(&snap_of(&[2, 3]));
        let changed = t.changed_ids();
        assert_eq!(
            changed.len(),
            3,
            "all snapshot records are dirty; id=1 was live but is gone"
        );
        for id in [1u32, 2, 3] {
            assert!(changed.contains(&id), "missing {id} from drain");
        }
        assert!(t.get(1).is_none());
        assert!(t.get(2).is_some());
        assert!(t.get(3).is_some());

        t.apply_snapshot(&snap_of(&[2, 3]));
        let changed = t.changed_ids();
        assert_eq!(changed.len(), 2, "full replace marks every record dirty");
        for id in [2u32, 3] {
            assert!(changed.contains(&id));
        }
    }

    #[test]
    fn apply_snapshot_voids_pending_removal_of_returned_id() {
        let mut t = EntityTable::default();
        t.upsert(&ent(1, 0.0));
        assert_eq!(t.changed_ids(), vec![1]);
        t.remove(1);
        t.apply_snapshot(&snap_of(&[1]));
        let changed = t.changed_ids();
        assert_eq!(
            changed,
            vec![1],
            "pending removal drains; the returned id=1 reports as an upsert only"
        );
        assert!(t.get(1).is_some());
    }

    #[test]
    fn apply_delta_mirrors_upserts_and_removals() {
        let mut t = EntityTable::default();
        t.apply_snapshot(&snap_of(&[1, 2]));
        assert_eq!(t.changed_ids().len(), 2);

        t.apply_delta(&SceneDelta {
            entities_upserted: vec![ent(1, 99.0), ent(3, 7.0)],
            entities_removed: vec![2],
            ..Default::default()
        });

        let changed = t.changed_ids();
        assert_eq!(changed.len(), 3);
        for id in [1u32, 2, 3] {
            assert!(changed.contains(&id), "missing {id} from drain");
        }
        assert_eq!(t.get(1).expect("updated").entity.pos.x, 99.0);
        assert!(t.get(2).is_none());
        assert!(t.get(3).is_some());
    }

    #[test]
    fn self_id_gates_is_self() {
        let mut t = EntityTable::default();
        t.upsert(&ent(1, 0.0));
        assert!(!t.is_self(1), "no self stamped yet");

        t.set_self_id(Some(1));
        assert!(t.is_self(1));
        assert!(!t.is_self(2));

        t.set_self_id(None);
        assert!(!t.is_self(1));
    }

    #[test]
    fn cutscene_only_spawn_stays_hidden_until_revealed() {
        let with_status = |id, status| Entity {
            status,
            ..ent(id, 0.0)
        };
        let mut t = EntityTable::default();
        t.upsert(&with_status(1, status_type::CUTSCENE_ONLY));
        assert!(t.get(1).unwrap().is_invisible());

        t.upsert(&with_status(1, status_type::NORMAL));
        assert!(!t.get(1).unwrap().is_invisible());
        t.upsert(&with_status(1, status_type::CUTSCENE_ONLY));
        assert!(
            !t.get(1).unwrap().is_invisible(),
            "a revealed spawn stays drawn"
        );

        t.remove(1);
        t.upsert(&with_status(1, status_type::CUTSCENE_ONLY));
        assert!(t.get(1).unwrap().is_invisible(), "a respawn hides again");

        t.apply_snapshot(&SceneSnapshot {
            entities: vec![with_status(2, status_type::CUTSCENE_ONLY)],
            ..Default::default()
        });
        assert!(t.get(2).unwrap().is_invisible());
    }

    #[test]
    fn a_living_mob_in_disappear_holds_no_actor_and_a_corpse_is_left_to_its_sequence() {
        let mob = |status, hp_pct| Entity {
            status,
            hp_pct,
            ..ent(1, 0.0)
        };
        let mut t = EntityTable::default();
        t.upsert(&mob(status_type::NORMAL, Some(100)));
        assert!(!t.get(1).unwrap().is_invisible());

        t.upsert(&mob(status_type::DISAPPEAR, Some(100)));
        assert!(t.get(1).unwrap().is_invisible());
        assert!(t.get(1).unwrap().disappeared_without_actor());

        t.upsert(&mob(status_type::DISAPPEAR, Some(0)));
        assert!(!t.get(1).unwrap().is_invisible());

        t.upsert(&mob(status_type::NORMAL, Some(100)));
        assert!(!t.get(1).unwrap().is_invisible(), "a respawn draws again");
    }

    /// The second Moogle of the Mog House first-talk event spawns in
    /// `DISAPPEAR`; it is drawn only between the event's show cue and its end.
    #[test]
    fn a_disappeared_npc_is_drawn_only_while_an_event_shows_it() {
        let moogle = Entity {
            kind: kuluu_snapshot::EntityKind::Npc,
            status: status_type::DISAPPEAR,
            ..ent(17_719_441, 0.0)
        };
        let mut t = EntityTable::default();
        t.upsert(&moogle);
        assert!(t.get(moogle.id).unwrap().is_invisible());

        t.set_cutscene_shown(moogle.id, true);
        assert!(!t.get(moogle.id).unwrap().is_invisible());

        t.clear_cutscene_shown();
        assert!(
            t.get(moogle.id).unwrap().is_invisible(),
            "the event end hides it"
        );

        t.upsert(&Entity {
            status: status_type::NORMAL,
            ..moogle.clone()
        });
        assert!(
            !t.get(moogle.id).unwrap().is_invisible(),
            "a normal status draws it"
        );
    }

    #[test]
    fn a_status_four_five_or_seven_actor_is_drawn_only_while_an_event_shows_it() {
        for &status in status_type::HIDDEN_UNLESS_SHOWN {
            let npc = Entity {
                kind: kuluu_snapshot::EntityKind::Npc,
                status,
                ..ent(1, 0.0)
            };
            let mut t = EntityTable::default();
            t.upsert(&npc);
            assert!(t.get(1).unwrap().is_invisible(), "status {status}");

            t.set_cutscene_shown(1, true);
            assert!(!t.get(1).unwrap().is_invisible(), "status {status}");

            t.clear_cutscene_shown();
            assert!(t.get(1).unwrap().is_invisible(), "the event end hides it");
        }
    }

    #[test]
    fn an_event_show_draws_a_cutscene_only_spawn_until_hidden_or_ended() {
        let hidden_spawn = Entity {
            status: status_type::CUTSCENE_ONLY,
            ..ent(1, 0.0)
        };
        let mut t = EntityTable::default();
        t.upsert(&hidden_spawn);
        t.changed_ids();

        t.set_cutscene_shown(1, true);
        assert!(!t.get(1).unwrap().is_invisible());
        assert_eq!(t.changed_ids(), vec![1], "consumers must see the change");
        t.upsert(&hidden_spawn);
        assert!(
            !t.get(1).unwrap().is_invisible(),
            "a server update during the event keeps the show"
        );

        t.apply_snapshot(&SceneSnapshot {
            entities: vec![hidden_spawn.clone()],
            ..Default::default()
        });
        assert!(
            !t.get(1).unwrap().is_invisible(),
            "a full snapshot during the event keeps the show"
        );

        t.set_cutscene_shown(1, false);
        assert!(t.get(1).unwrap().is_invisible());

        t.set_cutscene_shown(1, true);
        t.clear_cutscene_shown();
        assert!(t.get(1).unwrap().is_invisible(), "the event end hides it");

        t.upsert(&ent(2, 0.0));
        t.set_cutscene_shown(2, false);
        assert!(
            t.get(2).unwrap().is_invisible(),
            "a hide cue hides a normal actor"
        );
        t.clear_cutscene_shown();
        assert!(!t.get(2).unwrap().is_invisible());
    }

    #[test]
    fn an_event_end_releases_a_cutscene_only_npc_until_the_next_event() {
        let spawn = |id, status| Entity {
            status,
            kind: kuluu_snapshot::EntityKind::Npc,
            ..ent(id, 0.0)
        };
        let mut t = EntityTable::default();
        t.upsert(&spawn(1, status_type::CUTSCENE_ONLY));
        t.upsert(&spawn(2, status_type::CUTSCENE_ONLY));
        t.upsert(&spawn(2, status_type::NORMAL));
        t.upsert(&spawn(3, status_type::NORMAL));
        t.set_cutscene_shown(1, true);
        t.changed_ids();

        t.clear_cutscene_shown();
        assert_eq!(t.release_event_actors(), vec![1]);
        assert!(t.get(1).unwrap().actor_released());
        assert!(t.get(1).unwrap().is_invisible());
        assert!(
            !t.get(2).unwrap().actor_released(),
            "a changed status keeps it"
        );
        assert!(!t.get(3).unwrap().actor_released());

        t.apply_snapshot(&SceneSnapshot {
            entities: vec![spawn(1, status_type::CUTSCENE_ONLY)],
            ..Default::default()
        });
        assert!(
            t.get(1).unwrap().actor_released(),
            "a full snapshot keeps it"
        );

        t.restore_event_actors();
        assert!(!t.get(1).unwrap().actor_released());

        t.release_event_actors();
        t.set_cutscene_shown(1, true);
        assert!(
            !t.get(1).unwrap().actor_released(),
            "a show cue restores it"
        );
        t.clear_cutscene_shown();
        t.upsert(&spawn(1, status_type::NORMAL));
        assert!(!t.get(1).unwrap().actor_released());

        t.apply_snapshot(&SceneSnapshot::default());
        assert!(t.get(1).is_none(), "a zone change leaves none");
    }

    fn of_kind(id: u32, kind: EntityKind, status: u8) -> Entity {
        Entity {
            kind,
            status,
            ..ent(id, 0.0)
        }
    }

    /// Windurst Woods event 367 loads scene map 239. The reference draws Jack of
    /// Spades over it, but not Nanaa Mihgo or the four walkers its script hides.
    #[test]
    fn an_event_scene_map_keeps_each_character_as_its_status_and_cue_say() {
        const JACK_OF_SPADES: u32 = 0x010F_10AB;
        const NANAA_MIHGO: u32 = 0x010F_100F;
        const DHAHIH: u32 = 0x010F_1081;
        let mut t = EntityTable::default();
        for (id, status) in [
            (JACK_OF_SPADES, status_type::NORMAL),
            (NANAA_MIHGO, status_type::CUTSCENE_ONLY),
            (DHAHIH, status_type::NORMAL),
        ] {
            t.upsert(&of_kind(id, EntityKind::Npc, status));
        }
        t.set_cutscene_shown(DHAHIH, false);

        for scene in [false, true] {
            t.set_event_scene(scene);
            let hidden = |id| t.get(id).unwrap().is_invisible();
            assert!(!hidden(JACK_OF_SPADES), "scene map {scene}");
            assert!(hidden(NANAA_MIHGO), "scene map {scene}");
            assert!(hidden(DHAHIH), "scene map {scene}");
        }
        assert!(!t.get(JACK_OF_SPADES).unwrap().event_hidden());

        t.set_cutscene_shown(NANAA_MIHGO, true);
        assert!(!t.get(NANAA_MIHGO).unwrap().is_invisible());
    }

    /// The Ancestry Moogle script hides the Moogle itself after it loads the meadow.
    #[test]
    fn an_event_scene_map_leaves_out_the_moogle_by_its_hide_cue() {
        let mut t = EntityTable::default();
        t.upsert(&of_kind(2, EntityKind::Npc, status_type::NORMAL));
        t.set_event_scene(true);
        t.set_cutscene_shown(2, false);
        assert!(t.get(2).unwrap().is_invisible());

        t.clear_cutscene_shown();
        t.set_event_scene(false);
        assert!(!t.get(2).unwrap().is_invisible());
    }

    #[test]
    fn an_event_scene_map_hides_zone_objects_but_not_self_or_shown_ones() {
        let object = |id| of_kind(id, EntityKind::Other, status_type::NORMAL);
        let mut t = EntityTable::default();
        t.upsert(&ent(1, 0.0));
        t.upsert(&object(2));
        t.set_self_id(Some(1));
        t.changed_ids();

        t.set_event_scene(true);
        assert!(!t.get(1).unwrap().is_invisible(), "self stays drawn");
        assert!(t.get(2).unwrap().is_invisible());
        assert_eq!(t.changed_ids(), vec![2], "consumers must see the change");

        t.upsert(&object(3));
        assert!(
            t.get(3).unwrap().is_invisible(),
            "a new spawn joins the hide"
        );
        t.apply_snapshot(&SceneSnapshot {
            entities: vec![ent(1, 0.0), object(2), object(3)],
            ..Default::default()
        });
        assert!(
            t.get(2).unwrap().is_invisible(),
            "a full snapshot keeps the hide"
        );
        assert!(!t.get(1).unwrap().is_invisible());

        t.set_cutscene_shown(2, true);
        assert!(!t.get(2).unwrap().is_invisible(), "an event show cue wins");

        t.clear_cutscene_shown();
        t.set_event_scene(false);
        assert!(!t.get(2).unwrap().is_invisible());
        assert!(!t.get(3).unwrap().is_invisible());
    }

    #[test]
    fn a_record_over_the_actor_limit_is_not_drawn_until_it_has_a_place() {
        let mut t = EntityTable::default();
        t.upsert(&ent(1, 0.0));
        t.changed_ids();
        let over = HashSet::from([1]);
        assert_eq!(t.set_over_actor_limit(&over), vec![1]);
        assert!(t.set_over_actor_limit(&over).is_empty());
        assert!(t.get(1).unwrap().is_invisible());
        assert!(!t.get(1).unwrap().hidden_apart_from_actor_limit());
        assert_eq!(t.changed_ids(), vec![1], "consumers must see the change");

        t.apply_snapshot(&snap_of(&[1]));
        assert!(
            t.get(1).unwrap().over_actor_limit(),
            "a full snapshot keeps it"
        );
        assert_eq!(t.set_over_actor_limit(&HashSet::new()), vec![1]);
        assert!(!t.get(1).unwrap().is_invisible());
    }

    #[test]
    fn a_withheld_actor_is_not_drawn_until_it_is_released() {
        let mut t = EntityTable::default();
        t.upsert(&ent(1, 0.0));
        assert!(t.set_withheld(&HashSet::from([1])));
        assert!(t.get(1).unwrap().is_invisible());
        assert!(!t.set_withheld(&HashSet::from([1])));
        assert!(t.set_withheld(&HashSet::new()));
        assert!(!t.get(1).unwrap().is_invisible());
    }
}
