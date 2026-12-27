//! The selected target and the world-id-to-entity table that targeting reads.

use std::borrow::Cow;
use std::collections::HashMap;

use bevy::prelude::*;
use kuluu_snapshot::{Entity as SceneEntity, EntityKind, SceneSnapshot};

use crate::lock_on::LockOn;

/// The actors the player's options keep the target cursor from taking.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CursorIgnores {
    /// `/ignorepet`: other players' pets. The player's own pet stays.
    pub other_pets: bool,
    /// `/ignoretrust`: alter egos that are in no party or alliance list of the player.
    pub other_alter_egos: bool,
    /// `/hidetrust`: those same alter egos are not drawn ([`CursorIgnores::hidden_ids`]),
    /// so the cursor takes none of them either.
    pub hidden_alter_egos: bool,
}

impl CursorIgnores {
    pub fn passes_over(self, entity: &SceneEntity, snapshot: &SceneSnapshot) -> bool {
        let other_pet = matches!(entity.kind, EntityKind::Pet)
            && !entity.char_flags.trust
            && snapshot.self_pet_targid != Some(entity.act_index);
        self.other_pets && other_pet
            || (self.other_alter_egos || self.hidden_alter_egos)
                && other_alter_ego(entity, snapshot)
    }

    /// The actors `/hidetrust` keeps from being drawn.
    pub fn hidden_ids(self, snapshot: &SceneSnapshot) -> impl Iterator<Item = u32> + '_ {
        snapshot
            .entities
            .iter()
            .filter(move |e| self.hidden_alter_egos && other_alter_ego(e, snapshot))
            .map(|e| e.id)
    }

    /// Whether `/hidetrust` keeps the actor `id` from being drawn.
    pub fn hides(self, id: Option<u32>, snapshot: &SceneSnapshot) -> bool {
        self.hidden_ids(snapshot).any(|hidden| Some(hidden) == id)
    }

    /// The snapshot's actors without the ones the cursor passes over.
    pub fn filter(self, snapshot: &SceneSnapshot) -> Cow<'_, [SceneEntity]> {
        if self == Self::default() {
            return Cow::Borrowed(&snapshot.entities);
        }
        Cow::Owned(
            snapshot
                .entities
                .iter()
                .filter(|entity| !self.passes_over(entity, snapshot))
                .cloned()
                .collect(),
        )
    }
}

/// An alter ego in no party or alliance list of the player.
fn other_alter_ego(entity: &SceneEntity, snapshot: &SceneSnapshot) -> bool {
    entity.char_flags.trust && !snapshot.party.iter().any(|m| m.id == entity.id)
}

#[derive(Resource, Default)]
pub struct Target {
    pub id: Option<u32>,
}

/// Whether an open window hides the Target window and the main-target cursor while the target is
/// held. The window's own plugin writes it; the reference hides both in an NPC shop's lists and
/// shows them again after the shop closes
/// (docs/shared-server-leftovers-paired-observations-survey-b64a-w36-20261227.json).
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct TargetMarksHidden(pub bool);

/// The NPC whose talk released the target. The reference drops the target
/// when a talk starts, and the next confirm with no target selects that NPC
/// again without talking; a later confirm talks.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LastTalkTarget(pub Option<u32>);

impl LastTalkTarget {
    /// Releases the target for a talk to `npc` and remembers it. A reply that
    /// starts no event, such as a gathering point's hint, also leaves no
    /// target.
    pub fn release_for_talk(&mut self, npc: u32, target: &mut Target, lock_on: &mut LockOn) {
        self.0 = Some(npc);
        target.id = None;
        lock_on.target_id = None;
    }

    /// Takes the remembered NPC while it is still in the scene and targetable.
    pub fn take_reselect(&mut self, entities: &[kuluu_snapshot::Entity]) -> Option<u32> {
        let id = self.0.take()?;
        entities
            .iter()
            .any(|e| e.id == id && e.is_targetable())
            .then_some(id)
    }
}

#[derive(Resource, Default)]
pub struct TrackedEntities {
    pub by_id: HashMap<u32, Entity>,
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWN_PET: u16 = 3;

    fn actor(act_index: u16, kind: EntityKind) -> SceneEntity {
        SceneEntity {
            id: u32::from(act_index),
            act_index,
            kind,
            name: None,
            pos: Default::default(),
            heading: 0,
            hp_pct: Some(100),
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

    fn member(id: u32) -> kuluu_snapshot::PartyMember {
        kuluu_snapshot::PartyMember {
            id,
            act_index: 0,
            name: None,
            hp: 1,
            mp: 0,
            tp: 0,
            hp_pct: 100,
            mp_pct: 100,
            zone_no: 0,
            main_job: 1,
            main_job_lv: 1,
            sub_job: 0,
            sub_job_lv: 0,
            is_party_leader: false,
            is_alliance_leader: false,
            party_no: 0,
            is_level_sync: false,
            in_mog_house: false,
        }
    }

    fn pet(act_index: u16) -> SceneEntity {
        actor(act_index, EntityKind::Pet)
    }

    #[test]
    fn ignorepet_passes_over_other_pets_and_keeps_the_own_pet() {
        let snapshot = SceneSnapshot {
            self_pet_targid: Some(OWN_PET),
            entities: vec![pet(OWN_PET), pet(OWN_PET + 1)],
            ..Default::default()
        };
        let on = CursorIgnores {
            other_pets: true,
            ..Default::default()
        };
        assert_eq!(on.filter(&snapshot).len(), 1);
        assert_eq!(on.filter(&snapshot)[0].act_index, OWN_PET);
        assert_eq!(CursorIgnores::default().filter(&snapshot).len(), 2);
    }

    #[test]
    fn ignoretrust_passes_over_alter_egos_outside_the_party() {
        let trust = |act_index| {
            let mut e = actor(act_index, EntityKind::Npc);
            e.char_flags.trust = true;
            e
        };
        let snapshot = SceneSnapshot {
            party: vec![member(7)],
            entities: vec![trust(7), trust(8), actor(9, EntityKind::Npc)],
            ..Default::default()
        };
        let on = CursorIgnores {
            other_alter_egos: true,
            ..Default::default()
        };
        let kept: Vec<u32> = on.filter(&snapshot).iter().map(|e| e.id).collect();
        assert_eq!(kept, [7, 9]);
        assert_eq!(on.hidden_ids(&snapshot).count(), 0);

        let hide = CursorIgnores {
            hidden_alter_egos: true,
            ..Default::default()
        };
        assert_eq!(hide.hidden_ids(&snapshot).collect::<Vec<_>>(), [8]);
        assert_eq!(hide.filter(&snapshot).len(), 2);
        assert!(hide.hides(Some(8), &snapshot));
        assert!(!hide.hides(Some(7), &snapshot) && !hide.hides(None, &snapshot));
    }
}
