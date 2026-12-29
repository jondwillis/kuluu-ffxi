//! The actor states that hold an opcode in place, and the actor gates that skip its effect.
//!
//! Identified binary 30261102_0 (docs/reference-citation-events-vm2-contracts.json,
//! `actor_state_holds` and `actor_gates`). An opcode whose actor does not resolve still advances
//! by its width. The reference also skips the effect while an actor's model is not ready; this
//! VM does not test that.

use super::{EventVm, ENDSCHEDULOR_TAG_OFS};
use crate::cue::{ActorLookup, EventCue, FourCc, MOUNT_HOLD_KEY, TURN_HOLD_KEY};

/// Where the routine opcodes keep their two actors and the routine key, from the opcode byte.
/// Every one of them needs both actors.
#[derive(Debug, Clone, Copy)]
pub(super) struct RoutineOperands {
    actor: usize,
    partner: usize,
    key: usize,
}

/// 0x2D, 0x50 and 0x53.
pub(super) const ROUTINE_OPERANDS: RoutineOperands = RoutineOperands {
    actor: 1,
    partner: 5,
    key: ENDSCHEDULOR_TAG_OFS,
};

/// 0x52, 0x55 and their twins. The work operand before the actors selects the DAT, which
/// neither the stop cue nor the wait carries.
pub(super) const LOADED_ROUTINE_OPERANDS: RoutineOperands = RoutineOperands {
    actor: 3,
    partner: 7,
    key: 11,
};

impl EventVm {
    /// Whether the actor operand at `ofs` names an actor of the zone. A host that has published
    /// no entity has no table to test, so each actor then resolves.
    pub(super) fn operand_resolves(&self, ofs: usize) -> bool {
        let actor = self.resolve_member_lookup(ActorLookup(self.eventgetcode2(ofs)));
        self.actor_types.is_empty()
            || actor.is_local_player()
            || actor.is_event_entity()
            || actor
                .server_id()
                .is_some_and(|id| self.actor_types.contains_key(&id))
    }

    pub(super) fn routine_actors_resolve(&self, operands: RoutineOperands) -> bool {
        self.operand_resolves(operands.actor) && self.operand_resolves(operands.partner)
    }

    /// 0x50 and 0x52 stop the routine that the key names on the first actor.
    pub(super) fn stop_named_routine(&mut self, operands: RoutineOperands) {
        if self.routine_actors_resolve(operands) {
            self.cues.push(EventCue::ActorStopAction {
                actor: ActorLookup(self.eventgetcode2(operands.actor)),
                key: super::stop_action_key(self.fourcc_at(operands.key)),
            });
        }
    }

    /// Whether 0x53 or 0x55 holds in this update: the first actor still runs the routine.
    pub(super) fn routine_wait_holds(&mut self, operands: RoutineOperands) -> bool {
        let actor = ActorLookup(self.eventgetcode2(operands.actor));
        let key: FourCc = self.fourcc_at(operands.key);
        self.parked_on_action_hold =
            self.routine_actors_resolve(operands) && self.action_running(actor, key);
        self.parked_on_action_hold
    }

    /// Whether 0x7E case 2 holds in this update: the host still loads the mount model of
    /// `actor`. The host arms the hold from the mounting cue. An actor that this event did not
    /// mount never holds. The reference would wait for a mount model there; Kuluu does not, so
    /// that a missing model cannot strand the player.
    pub(super) fn mount_wait_holds(&mut self, actor: ActorLookup) -> bool {
        self.parked_on_action_hold = self.action_running(actor, MOUNT_HOLD_KEY);
        self.parked_on_action_hold
    }

    /// Whether 0x70 or 0x76 holds in this update: `actor` still turns to its event heading. The
    /// host arms the hold from the turn cue. It ends on the renderer's report, which comes at once
    /// for an actor that is not drawn, on the host's deadline, or with the event.
    pub(super) fn turn_wait_holds(&mut self, actor: ActorLookup) -> bool {
        self.parked_on_action_hold =
            self.actor_resolved(actor) && self.action_running(actor, TURN_HOLD_KEY);
        self.parked_on_action_hold
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vm::{
        scene::EventPosition, ModelResidency, StepResult, OP_CHOCOBO, OP_END,
        OP_ENDLOADSCHEDULER_MAIN, OP_ENDLOADSCHED_TWIN_A1, OP_ENDSCHEDULOR, OP_KILL_LAST_ACTION,
        OP_MAPSCHEDULOR, OP_MESSAGE_ACTOR_PAIR, OP_MESSAGE_UNNAMED_ACTOR, OP_SLEEP, OP_TURNWAIT,
        OP_WAITLOADSCHEDULER, OP_WAITLOADSCHED_TWIN_A0, OP_WAITSCHEDULOR,
    };
    use ffxi_dat::event_dat::{EventBlock, EventDat};
    use std::collections::HashMap;
    use std::sync::Arc;

    const NPC: u32 = 0x010E_6102;
    const ABSENT: u32 = 0x010E_6103;
    const KEY: FourCc = *b"abcd";
    const LOOK_AND_TALK: u8 = 0x1E;

    fn block(program: Vec<u8>) -> EventBlock {
        EventBlock {
            actor: NPC,
            event_ids: vec![7],
            event_offsets: vec![0],
            references: vec![0],
            event_data: program,
        }
    }

    fn event(program: Vec<u8>) -> EventVm {
        EventVm::start_at(&block(program), 0, 5, vec![])
    }

    /// `program` as the script of [`NPC`], so the event entity is that actor.
    fn npc_event(program: Vec<u8>) -> EventVm {
        let block = block(program);
        let mut vm = EventVm::start_at(&block, 0, 5, vec![]);
        vm.attach_scene(
            Arc::new(EventDat {
                blocks: vec![block],
            }),
            NPC,
            EventPosition::default(),
        );
        vm
    }

    fn turn_wait() -> EventVm {
        npc_event(vec![OP_TURNWAIT, OP_END])
    }

    #[test]
    fn a_turn_wait_holds_until_the_event_entity_faces_its_heading() {
        let mut vm = turn_wait();
        vm.set_actor_types(&HashMap::from([(NPC, 2)]));
        vm.hold_action_pending(ActorLookup(NPC), TURN_HOLD_KEY);
        for _ in 0..3 {
            assert_eq!(vm.step(), StepResult::Waiting);
            assert_eq!(vm.exec_pointer(), 0);
        }
        vm.release_action_hold(ActorLookup(NPC), TURN_HOLD_KEY);
        vm.step();
        assert_eq!(vm.exec_pointer(), 1);
    }

    #[test]
    fn a_turn_wait_passes_without_a_turn_of_the_event_entity() {
        let mut vm = turn_wait();
        vm.set_actor_types(&HashMap::from([(NPC, 2), (ABSENT, 2)]));
        vm.hold_action_pending(ActorLookup(ABSENT), TURN_HOLD_KEY);
        vm.step();
        assert_eq!(vm.exec_pointer(), 1, "another actor turns");
    }

    #[test]
    fn a_turn_wait_passes_an_event_entity_that_does_not_resolve() {
        let mut vm = turn_wait();
        vm.set_actor_types(&HashMap::from([(ABSENT, 2)]));
        vm.hold_action_pending(ActorLookup(NPC), TURN_HOLD_KEY);
        vm.step();
        assert_eq!(vm.exec_pointer(), 1);
    }

    #[test]
    fn a_cancelled_event_ends_a_turn_wait() {
        let mut vm = turn_wait();
        vm.set_actor_types(&HashMap::from([(NPC, 2)]));
        vm.hold_action_pending(ActorLookup(NPC), TURN_HOLD_KEY);
        assert_eq!(vm.step(), StepResult::Waiting);
        vm.force_cancel();
        assert_eq!(vm.step(), StepResult::Cancelled);
    }

    /// The usual start of an NPC talk: look at the player, sleep, then wait for the turn.
    #[test]
    fn a_talk_holds_after_its_look_at_until_the_turn_is_reported() {
        let mut program = vec![LOOK_AND_TALK];
        program.extend(ActorLookup::LOCAL_PLAYER.0.to_le_bytes());
        program.extend([OP_SLEEP, OP_TURNWAIT, OP_END]);
        let turn_wait_at = program.len() - 2;
        let mut vm = npc_event(program);
        vm.set_actor_types(&HashMap::from([(NPC, 2)]));
        vm.step();
        for cue in vm.take_cues() {
            if let EventCue::ActorLookAt { actor, .. } = cue {
                vm.hold_action_pending(actor, TURN_HOLD_KEY);
            }
        }
        for _ in 0..4 {
            vm.tick(1.0);
            assert_eq!(vm.step(), StepResult::Waiting);
        }
        assert_eq!(vm.exec_pointer(), turn_wait_at);
        vm.release_action_hold(ActorLookup(NPC), TURN_HOLD_KEY);
        vm.step();
        assert_eq!(vm.exec_pointer(), turn_wait_at + 1);
    }

    /// `op` with its two actors and [`KEY`]. `prefix` holds the operands before the actors.
    fn routine_op(op: u8, prefix: &[u8], actor: u32, partner: u32) -> Vec<u8> {
        let mut program = vec![op];
        program.extend(prefix);
        program.extend(actor.to_le_bytes());
        program.extend(partner.to_le_bytes());
        program.extend(KEY);
        program.push(OP_END);
        program
    }

    /// The actor pairs of a gate test, and whether both of them resolve.
    const PAIRS: [(u32, u32, bool); 4] = [
        (NPC, ActorLookup::LOCAL_PLAYER.0, true),
        (ActorLookup::EVENT_ENTITY.0, NPC, true),
        (ABSENT, NPC, false),
        (NPC, ABSENT, false),
    ];

    #[test]
    fn a_routine_start_or_stop_needs_both_actors() {
        const FILE: [u8; 2] = [0x00, 0x80];
        for (op, prefix) in [
            (OP_MAPSCHEDULOR, &FILE[..0]),
            (OP_ENDSCHEDULOR, &FILE[..0]),
            (OP_ENDLOADSCHEDULER_MAIN, &FILE[..]),
            (OP_ENDLOADSCHED_TWIN_A1, &FILE[..]),
        ] {
            for (actor, partner, resolves) in PAIRS {
                let program = routine_op(op, prefix, actor, partner);
                let width = program.len() - 1;
                let mut vm = event(program);
                vm.set_actor_types(&HashMap::from([(NPC, 2)]));
                vm.step();
                assert_eq!(vm.exec_pointer(), width, "op 0x{op:02X}");
                assert_eq!(
                    vm.take_cues().len(),
                    usize::from(resolves),
                    "op 0x{op:02X} {actor:08X} {partner:08X}"
                );
            }
        }
    }

    #[test]
    fn a_routine_wait_holds_only_while_both_actors_resolve() {
        const FILE: [u8; 2] = [0x00, 0x80];
        for (op, prefix) in [
            (OP_WAITSCHEDULOR, &FILE[..0]),
            (OP_WAITLOADSCHEDULER, &FILE[..]),
            (OP_WAITLOADSCHED_TWIN_A0, &FILE[..]),
        ] {
            for (actor, partner, resolves) in PAIRS {
                let program = routine_op(op, prefix, actor, partner);
                let width = program.len() - 1;
                let mut vm = event(program);
                vm.set_actor_types(&HashMap::from([(NPC, 2)]));
                vm.hold_action_pending(ActorLookup(actor), KEY);
                vm.step();
                let expected = if resolves { 0 } else { width };
                assert_eq!(vm.exec_pointer(), expected, "op 0x{op:02X}");
                vm.release_action_hold(ActorLookup(actor), KEY);
                vm.step();
                assert_eq!(vm.exec_pointer(), width, "op 0x{op:02X} released");
            }
        }
    }

    #[test]
    fn a_message_opens_only_when_its_actors_resolve() {
        const MESSAGE: [u8; 2] = [0x00, 0x80];
        for (actor, partner, resolves) in PAIRS {
            let mut pair = vec![OP_MESSAGE_ACTOR_PAIR, 0];
            pair.extend(actor.to_le_bytes());
            pair.extend(partner.to_le_bytes());
            pair.extend(MESSAGE);
            let mut unnamed = vec![OP_MESSAGE_UNNAMED_ACTOR];
            unnamed.extend(actor.to_le_bytes());
            unnamed.extend(MESSAGE);
            for (mut program, opens) in [(pair, resolves), (unnamed, actor != ABSENT)] {
                let (op, width) = (program[0], program.len());
                program.push(OP_END);
                let mut vm = event(program);
                vm.set_actor_types(&HashMap::from([(NPC, 2)]));
                let result = vm.step();
                assert_eq!(vm.exec_pointer(), width, "op 0x{op:02X}");
                assert_eq!(
                    matches!(result, StepResult::AwaitMessage(_)),
                    opens,
                    "op 0x{op:02X} {actor:08X} {partner:08X}"
                );
            }
        }
    }

    const MOUNT_WAIT_CASE: u8 = 2;
    const UNMOUNT_CASE: u8 = 8;
    const IDLE_CASE: u8 = 0;

    fn mount_op(case: u8, actor: u32) -> Vec<u8> {
        let mut program = vec![OP_CHOCOBO, case];
        program.extend(actor.to_le_bytes());
        program
    }

    fn mount_wait(actor: u32) -> (EventVm, usize) {
        let mut program = mount_op(MOUNT_WAIT_CASE, actor);
        let width = program.len();
        program.push(OP_END);
        let mut vm = event(program);
        vm.set_actor_types(&HashMap::from([(NPC, 2)]));
        (vm, width)
    }

    #[test]
    fn a_mount_wait_holds_until_the_mount_model_is_resident() {
        let (mut vm, width) = mount_wait(NPC);
        vm.hold_action_pending(ActorLookup(NPC), MOUNT_HOLD_KEY);
        for _ in 0..3 {
            assert_eq!(vm.step(), StepResult::Waiting);
            assert_eq!(vm.exec_pointer(), 0);
        }
        vm.release_action_hold(ActorLookup(NPC), MOUNT_HOLD_KEY);
        assert_eq!(vm.step(), StepResult::Waiting, "the pass still yields");
        assert_eq!(vm.exec_pointer(), width);
    }

    #[test]
    fn a_mount_wait_passes_an_actor_that_does_not_resolve() {
        let (mut vm, width) = mount_wait(ABSENT);
        vm.hold_action_pending(ActorLookup(ABSENT), MOUNT_HOLD_KEY);
        vm.step();
        assert_eq!(vm.exec_pointer(), width);
    }

    #[test]
    fn a_cancelled_event_ends_a_mount_wait() {
        let (mut vm, _) = mount_wait(NPC);
        vm.hold_action_pending(ActorLookup(NPC), MOUNT_HOLD_KEY);
        assert_eq!(vm.step(), StepResult::Waiting);
        vm.force_cancel();
        assert_eq!(vm.step(), StepResult::Cancelled);
    }

    /// The mount ends its own pass, and names a start that a wait of another
    /// script sees in that pass. An idle write names none.
    #[test]
    fn a_mounting_case_ends_its_pass_and_names_its_start() {
        for (case, starts) in [(UNMOUNT_CASE, false), (IDLE_CASE, false), (1, true)] {
            let mut program = mount_op(case, NPC);
            let width = program.len();
            program.extend(mount_op(MOUNT_WAIT_CASE, NPC));
            program.push(OP_END);
            let mut vm = event(program);
            vm.set_actor_types(&HashMap::from([(NPC, 2)]));
            assert_eq!(vm.step(), StepResult::Waiting, "case {case}");
            assert_eq!(vm.exec_pointer(), width, "case {case}");
            let named = vm
                .pending_action_starts
                .iter()
                .any(|(_, key)| *key == MOUNT_HOLD_KEY);
            assert_eq!(named, starts, "case {case}");
        }
    }

    const STOP_ACTOR_WIDTH: usize = 5;

    fn kill_last_action(actor: u32) -> EventVm {
        let mut program = vec![OP_KILL_LAST_ACTION];
        program.extend(actor.to_le_bytes());
        program.push(OP_END);
        let mut vm = event(program);
        vm.set_actor_types(&HashMap::from([(NPC, 2)]));
        vm
    }

    fn loading(actor: u32) -> ModelResidency {
        ModelResidency::Loading {
            actors: [ActorLookup(actor)].into_iter().collect(),
            every_actor: false,
        }
    }

    #[test]
    fn a_stop_of_the_last_action_waits_for_the_actor_model() {
        let mut vm = kill_last_action(NPC);
        vm.set_model_residency(loading(NPC));
        for _ in 0..3 {
            assert_eq!(vm.step(), StepResult::Waiting);
            assert_eq!(vm.exec_pointer(), 0);
            assert!(vm.take_cues().is_empty());
        }
        vm.set_model_residency(ModelResidency::default());
        vm.step();
        assert_eq!(vm.exec_pointer(), STOP_ACTOR_WIDTH);
        assert_eq!(vm.take_cues().len(), 1);
    }

    #[test]
    fn a_stop_of_the_last_action_passes_an_actor_that_does_not_resolve() {
        let mut vm = kill_last_action(ABSENT);
        vm.set_model_residency(loading(ABSENT));
        vm.step();
        assert_eq!(vm.exec_pointer(), STOP_ACTOR_WIDTH);
        assert!(vm.take_cues().is_empty());
    }

    #[test]
    fn a_host_without_entities_gates_nothing() {
        let mut vm = event(routine_op(OP_ENDSCHEDULOR, &[], ABSENT, ABSENT));
        vm.step();
        assert_eq!(vm.take_cues().len(), 1);
    }
}
