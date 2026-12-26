//! Pet and master ownership. Every write to `self_pet_targid`, `own_pet` and `entity_masters`
//! is in this module; the packet handlers only publish typed receipts.

use super::*;

impl SessionState {
    /// The event folder compares this across one event. A change needs a full
    /// snapshot, because an entity delta cannot express an ownership eviction.
    pub(crate) fn pet_ownership_receipt(&self) -> (Option<u16>, usize) {
        (self.self_pet_targid, self.entity_masters.len())
    }

    pub(super) fn apply_pet_ownership(&mut self, event: &AgentEvent) -> bool {
        match event {
            AgentEvent::EntityPetSet {
                owner_act_index,
                pet_act_index,
            } => {
                let previous = self.entity_masters.len();
                self.entity_masters.retain(|pet, master| {
                    master != owner_act_index || Some(*pet) == *pet_act_index
                });
                let removed = self.entity_masters.len() != previous;
                let inserted = pet_act_index.is_some_and(|pet| {
                    self.entity_masters.insert(pet, *owner_act_index) != Some(*owner_act_index)
                });
                removed || inserted
            }
            AgentEvent::EntityMasterSet {
                act_index,
                master_act_index,
            } => match master_act_index {
                Some(master) => self.entity_masters.insert(*act_index, *master) != Some(*master),
                None => {
                    // Range exit keeps the 0x068 pet state; an explicit
                    // master-zero for the own pet ends it.
                    let own_pet_released = self
                        .own_pet
                        .as_ref()
                        .is_some_and(|pet| pet.act_index == *act_index);
                    if own_pet_released {
                        self.own_pet = None;
                    }
                    self.clear_entity_master(*act_index) || own_pet_released
                }
            },
            AgentEvent::OwnPetSynced { targid, pet } => {
                let mut pet = pet.clone();
                // A sync without a name slot keeps the name of the same pet.
                if let (Some(next), Some(prev)) = (pet.as_mut(), self.own_pet.as_ref()) {
                    if next.name.is_none() && next.act_index == prev.act_index {
                        next.name.clone_from(&prev.name);
                    }
                }
                let targid = pet.as_ref().map(|p| p.act_index).or(*targid);
                let changed = self.self_pet_targid != targid || self.own_pet != pet;
                self.self_pet_targid = targid;
                self.own_pet = pet;
                changed
            }
            _ => false,
        }
    }

    /// An entity left the scene, as a pet or as a master. The 0x068 pet state
    /// stays, so the gauge outlives a pet that is only out of update range.
    pub(super) fn forget_pet_ownership_of(&mut self, act_index: u16) {
        self.clear_entity_master(act_index);
        self.entity_masters.retain(|_, master| *master != act_index);
    }

    /// Ends all ownership at a zone change or a lost session.
    pub(super) fn clear_pet_ownership(&mut self) -> bool {
        let changed = self.self_pet_targid.is_some()
            || self.own_pet.is_some()
            || !self.entity_masters.is_empty();
        self.self_pet_targid = None;
        self.own_pet = None;
        self.entity_masters.clear();
        changed
    }

    fn clear_entity_master(&mut self, act_index: u16) -> bool {
        let mapped = self.entity_masters.remove(&act_index).is_some();
        let own_pet = self.self_pet_targid == Some(act_index);
        if own_pet {
            self.self_pet_targid = None;
        }
        mapped || own_pet
    }
}
