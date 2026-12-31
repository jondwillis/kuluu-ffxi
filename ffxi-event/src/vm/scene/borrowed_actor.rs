//! Event opcode 0x7A cases 2 and 3: a script acts as another actor, and then as itself again.
//!
//! Static reading of game build 30261102_0
//! (docs/charts/npc-event-opcodes-stepped-over.md, "The borrowed actor of 0x7A cases 2 and 3"):
//! the script object keeps its own identity beside an acting one, and every opcode handler reads
//! the acting one. The request records, the program counter and the return stack are fields of the
//! script object, so they stay with the owner. The object lasts for the event, so a borrow lasts
//! from one request to the next until case 3 or the event end.

use std::sync::Arc;

use super::{ActorLookup, EventVm, SharedActorState, ZONE_PLAYER_ACTOR};
use crate::vm::StepResult;

pub(super) const BORROW_SUB: u8 = 2;
pub(super) const RETURN_SUB: u8 = 3;
const BORROW_TARGET_OFS: usize = 2;

impl EventVm {
    /// Both cases yield. A borrow whose target is not loaded, or has no event data, does not
    /// advance and tries again in the next update. The reference sets no limit on the tries.
    pub(super) fn borrow_opcode(&mut self, op: u8) -> StepResult {
        self.update_yielded = true;
        let acting = if self.byte_at(1) == RETURN_SUB {
            None
        } else {
            let target = ActorLookup(self.eventgetcode2(BORROW_TARGET_OFS));
            let Some(actor) = self
                .reqset_actor(target)
                .filter(|&actor| self.can_borrow(actor))
            else {
                return StepResult::Waiting;
            };
            Some(actor)
        };
        let scene = self.scene.as_ref().unwrap();
        let owner = scene.task.actor;
        if let Some(scheduler) = scene.scheduler.get() {
            if let Some(queue) = scheduler.lock().unwrap().actors.get_mut(&owner) {
                queue.acting = acting;
            }
        }
        self.advance(op);
        self.follow_acting_actor();
        StepResult::Waiting
    }

    /// The local player always has event data. Another actor has it through its event block.
    fn can_borrow(&self, actor: u32) -> bool {
        let scene = self.scene.as_ref().unwrap();
        actor == ZONE_PLAYER_ACTOR
            || actor == scene.task.actor
            || (scene.dat.block_for_actor(actor).is_some()
                && self.actor_has_current_publication(actor))
    }

    /// Takes the identity and the work values that the owner's script now acts with. Another
    /// request of the same owner can have changed them.
    pub(in crate::vm) fn follow_acting_actor(&mut self) {
        let Some(scene) = &self.scene else { return };
        let Some(scheduler) = scene.scheduler.get() else {
            return;
        };
        let owner = scene.task.actor;
        let before = scene.actor;
        let (acting, state) = {
            let mut scheduler = scheduler.lock().unwrap();
            let acting = scheduler
                .actors
                .get(&owner)
                .and_then(|queue| queue.acting)
                .unwrap_or(owner);
            if acting == before {
                return;
            }
            let state = match &self.shared_player {
                _ if acting == owner => Arc::clone(&scene.owner_state),
                Some(player) if acting == ZONE_PLAYER_ACTOR => Arc::clone(player),
                _ => scheduler.context(acting),
            };
            (acting, state)
        };
        // Cues that wait for the host still belong to the actor that made them.
        let before = ActorLookup(before);
        self.cues = std::mem::take(&mut self.cues)
            .into_iter()
            .map(|cue| cue.resolve_event_actor(before))
            .collect();
        self.delayed_casts = std::mem::take(&mut self.delayed_casts)
            .into_iter()
            .map(|(remaining, cue)| (remaining, cue.resolve_event_actor(before)))
            .collect();
        self.actor_state = state;
        self.scene.as_mut().unwrap().actor = acting;
    }

    /// The state that holds the return stack of 0x1A and 0x1B: the owner's, also in a borrow.
    pub(in crate::vm) fn return_stack(&self) -> &SharedActorState {
        self.scene
            .as_ref()
            .map_or(&self.actor_state, |scene| &scene.owner_state)
    }
}

#[cfg(test)]
#[path = "borrowed_actor_tests.rs"]
mod tests;
