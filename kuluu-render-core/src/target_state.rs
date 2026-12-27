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
}

impl CursorIgnores {
    pub fn passes_over(self, entity: &SceneEntity, snapshot: &SceneSnapshot) -> bool {
        self.other_pets
            && matches!(entity.kind, EntityKind::Pet)
            && !entity.char_flags.trust
            && snapshot.self_pet_targid != Some(entity.act_index)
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

#[derive(Resource, Default)]
pub struct Target {
    pub id: Option<u32>,
}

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
        let on = CursorIgnores { other_pets: true };
        assert_eq!(on.filter(&snapshot).len(), 1);
        assert_eq!(on.filter(&snapshot)[0].act_index, OWN_PET);
        assert_eq!(CursorIgnores::default().filter(&snapshot).len(), 2);
    }
}
