//! Opcode 0x80 holds a script while the model of the actor it names loads.
//!
//! Reference observation
//! (docs/event36-loadwait-hold-reference-implement-084c-w306-20261225.json): the op yields in
//! place in each update in which the model is not resident. In the update in which it is
//! resident, the op and the opcodes after it run. How long a load takes is the host loader's
//! rule, not the VM's.

use std::collections::BTreeSet;

use super::EventVm;
use crate::cue::ActorLookup;

/// A model load that an event task started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelRequest {
    /// 0xB6 cases 0 to 0x0A, 0x95 or 0x96 gave this actor a new model.
    Look(ActorLookup),
    /// The last pass of a MAPLOAD. Its first pass released every actor's model, and the actors
    /// ask for them again in the next update.
    MapLoadRebuild,
}

/// What the host loader reports for the models of the event's actors in one update.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum ModelResidency {
    /// The host models no loader, so every model is resident and no request is kept.
    #[default]
    AllResident,
    /// The models that are not resident in this update.
    Loading {
        /// The actors of the [`ModelRequest::Look`] requests that still load.
        actors: BTreeSet<ActorLookup>,
        /// A [`ModelRequest::MapLoadRebuild`] still loads.
        every_actor: bool,
    },
}

impl EventVm {
    /// Supply the loader state that this update's 0x80 waits read. Every task of the event
    /// reads the same value.
    pub fn set_model_residency(&mut self, residency: ModelResidency) {
        self.event_signals.lock().unwrap().model_residency = residency;
    }

    /// Drain the model loads that the event's tasks started since the last drain. A host that
    /// supplies [`ModelResidency::Loading`] drains them after each event pass, because an
    /// undrained look request counts as loading.
    pub fn take_model_requests(&mut self) -> Vec<ModelRequest> {
        std::mem::take(&mut self.event_signals.lock().unwrap().model_requests)
    }

    /// 0xB6 cases 0 to 0x0A, 0x95 and 0x96 start a load of the event entity's model.
    pub(super) fn request_look_model(&mut self) {
        let actor = self.model_actor(ActorLookup::EVENT_ENTITY);
        self.request_model(ModelRequest::Look(actor));
    }

    pub(super) fn request_model(&mut self, request: ModelRequest) {
        let mut signals = self.event_signals.lock().unwrap();
        if signals.model_residency != ModelResidency::AllResident
            && !signals.model_requests.contains(&request)
        {
            signals.model_requests.push(request);
        }
    }

    /// Whether a 0x80 that names `target` holds in this update. A look change that a task made
    /// earlier in the same pass holds too, although the host has not seen it. A target that
    /// does not resolve never holds
    /// (docs/reference-citation-events-vm-contracts.json, the 0x80 early exit).
    pub(super) fn actor_model_loading(&self, target: ActorLookup) -> bool {
        let resolved = self.actor_resolved(self.resolve_member_lookup(target));
        let actor = self.model_actor(target);
        let signals = self.event_signals.lock().unwrap();
        let ModelResidency::Loading {
            actors,
            every_actor,
        } = &signals.model_residency
        else {
            return false;
        };
        actors.contains(&actor)
            || signals.model_requests.contains(&ModelRequest::Look(actor))
            || (*every_actor && resolved)
    }

    /// One name for each actor, so a look change on the event entity matches a 0x80 that names
    /// the same actor by its server id.
    fn model_actor(&self, target: ActorLookup) -> ActorLookup {
        let actor = self.resolve_hold_actor(self.resolve_member_lookup(target));
        if actor.is_local_player() {
            ActorLookup::LOCAL_PLAYER
        } else {
            actor
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vm::{Park, StepResult, LOADWAIT_SIZE, OP_END, OP_LOADWAIT};
    use ffxi_dat::event_dat::{EventBlock, ZONE_PLAYER_ACTOR};

    const ACTOR: ActorLookup = ActorLookup(17_846_782);
    const OTHER: ActorLookup = ActorLookup(17_846_783);
    const LOOK_SIZE: usize = 4;

    fn event(program: Vec<u8>) -> EventVm {
        let block = EventBlock {
            actor: ZONE_PLAYER_ACTOR,
            event_ids: vec![7],
            event_offsets: vec![0],
            references: vec![352],
            event_data: program,
        };
        EventVm::start_at(&block, 0, 5, vec![])
    }

    fn load_wait(actor: ActorLookup) -> Vec<u8> {
        let mut program = vec![OP_LOADWAIT];
        program.extend(actor.0.to_le_bytes());
        program.push(OP_END);
        program
    }

    fn loading(actors: &[ActorLookup], every_actor: bool) -> ModelResidency {
        ModelResidency::Loading {
            actors: actors.iter().copied().collect(),
            every_actor,
        }
    }

    #[test]
    fn a_load_wait_on_a_loading_actor_yields_in_place_until_the_model_is_resident() {
        let mut vm = event(load_wait(ACTOR));
        vm.set_model_residency(loading(&[ACTOR], false));
        for _ in 0..3 {
            assert_eq!(vm.step(), StepResult::Waiting);
            assert_eq!(vm.exec_pointer(), 0);
            assert_eq!(vm.park(), Park::Yield);
        }
        vm.set_model_residency(loading(&[], false));
        assert_eq!(vm.step(), StepResult::Done, "the next opcode runs too");
    }

    #[test]
    fn a_load_wait_on_another_actor_costs_no_update() {
        let mut vm = event(load_wait(OTHER));
        vm.set_model_residency(loading(&[ACTOR], false));
        assert_eq!(vm.step(), StepResult::Done);
    }

    #[test]
    fn a_map_load_rebuild_holds_only_actors_that_resolve() {
        let mut vm = event(load_wait(ACTOR));
        vm.set_model_residency(loading(&[], true));
        assert_eq!(vm.step(), StepResult::Done);

        let mut vm = event(load_wait(ACTOR));
        vm.set_actor_types(&[(ACTOR.0, 2)].into());
        vm.set_model_residency(loading(&[], true));
        assert_eq!(vm.step(), StepResult::Waiting);
        assert_eq!(vm.exec_pointer(), 0);
    }

    /// Zone 252 event 189 runs 0x95, then 0x80, then the 0x6E emote: the emote waits for the
    /// rebuilt model.
    #[test]
    fn a_model_rebuild_holds_a_load_wait() {
        for rebuild in [vec![0x95, 0x00, 0x80], vec![0x96]] {
            let size = rebuild.len();
            let mut program = rebuild;
            program.extend(load_wait(ActorLookup::EVENT_ENTITY));
            let mut vm = event(program);
            vm.set_model_residency(loading(&[], false));
            assert_eq!(vm.step(), StepResult::Waiting);
            assert_eq!(vm.exec_pointer(), size);
        }
    }

    /// The look request holds the 0x80 in its own pass, before the host drains it. A host with
    /// no loader keeps no request, so nothing holds.
    #[test]
    fn a_look_change_holds_in_its_own_pass_only_with_a_host_loader() {
        let mut program = vec![0xB6, 0x00, 0x00, 0x80];
        program.extend(load_wait(ActorLookup::EVENT_ENTITY));
        let mut vm = event(program.clone());
        vm.set_model_residency(loading(&[], false));
        assert_eq!(vm.step(), StepResult::Waiting);
        assert_eq!(vm.exec_pointer(), LOOK_SIZE);
        assert_eq!(
            vm.take_model_requests(),
            [ModelRequest::Look(ActorLookup::EVENT_ENTITY)]
        );
        assert_eq!(vm.step(), StepResult::Done);
        assert_eq!(vm.exec_pointer(), LOOK_SIZE + LOADWAIT_SIZE);

        let mut vm = event(program);
        assert_eq!(vm.step(), StepResult::Done);
        assert!(vm.take_model_requests().is_empty());
    }
}
