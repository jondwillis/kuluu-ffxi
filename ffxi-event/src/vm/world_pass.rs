//! Opcodes 0x87 and 0x88: the World Pass requests that World Pass dealers run.
//!
//! Contract: docs/event-vm-query-opcodes-observations-implement-9e1d-w9-20261215.json,
//! `families.world_pass` (reference 4cb22de, game 30261102_0). A sending case
//! asks the server with c2s 0x01B and sets the World Pass pending flag. Case 1
//! holds until the s2c 0x059 reply clears that flag; the reply has already
//! written the values into Work_Zone 0x1002..0x1006 and event string slot 0.
//!
//! The reference yields without advancing when its packet allocator refuses a
//! send (per-id rate limit). Kuluu's scene action path has no refusal, so every
//! sending case advances.

use super::{EventVm, Park, StepResult, EVENT_PARAM_WORK_BASE, OP_FRIENDPASS_87, OP_FRIENDPASS_88};

/// The poll case: it holds while a request waits for its reply.
const WORLD_PASS_POLL: u8 = 1;

/// Work_Zone index of 0x1002, the reply type.
const REPLY_TYPE_SLOT: usize = EVENT_PARAM_WORK_BASE;
/// Work_Zone index of 0x1003, the uses left.
const USES_LEFT_SLOT: usize = EVENT_PARAM_WORK_BASE + 1;
/// Work_Zone index of 0x1004, the hours left.
const HOURS_LEFT_SLOT: usize = EVENT_PARAM_WORK_BASE + 2;
/// Work_Zone index of 0x1005, the pass price.
const PRICE_SLOT: usize = EVENT_PARAM_WORK_BASE + 3;
/// Work_Zone index of 0x1006, the second reply byte.
const REPLY_TAIL_SLOT: usize = EVENT_PARAM_WORK_BASE + 4;

/// One c2s 0x01B World Pass request. The handler writes only the mode word;
/// the rest of the 28-byte packet is left as allocated.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WorldPassRequest {
    /// Wire offset +0x04: 0 or 2 for 0x87, 1 or 3 for 0x88.
    pub mode: u16,
}

/// One s2c 0x059 World Pass reply
/// (vendor/server/src/map/packets/s2c/0x059_friendpass.h). Offsets are wire
/// offsets.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WorldPassReply {
    /// +0x04: uses left, written to Work_Zone 0x1003.
    pub left_num: u32,
    /// +0x08: hours left, written to Work_Zone 0x1004.
    pub left_hours: u32,
    /// +0x0C: the pass price, written to Work_Zone 0x1005.
    pub pass_pop: u32,
    /// +0x10..+0x1F: the pass code, written to event string slot 0.
    pub code: [u8; 16],
    /// +0x20: the reply type, written to Work_Zone 0x1002 as a signed byte.
    pub reply_type: i8,
    /// +0x21: written to Work_Zone 0x1006 as a signed byte.
    pub unknown21: i8,
}

impl EventVm {
    /// Run one 0x87 or 0x88 case. Every case yields once. An unknown case
    /// stops the VM: the reference spins on it, so authored data cannot hold
    /// one.
    pub(super) fn step_world_pass(&mut self, opcode: u8) -> StepResult {
        let case = self.byte_at(1);
        if case == WORLD_PASS_POLL {
            if !self.world_pass_pending() {
                self.exec_pointer += 2;
            }
            self.update_yielded = true;
            return StepResult::Waiting;
        }
        let mode = match (opcode, case) {
            (OP_FRIENDPASS_87, 0) => 0,
            (OP_FRIENDPASS_87, 2) => 2,
            (OP_FRIENDPASS_88, 0) => 1,
            (OP_FRIENDPASS_88, 2) => 3,
            _ => return StepResult::Unimplemented(opcode),
        };
        self.scene_actions
            .push(super::scene::SceneAction::WorldPassRequest(
                WorldPassRequest { mode },
            ));
        self.event_signals.lock().unwrap().world_pass_pending = true;
        self.exec_pointer += 2;
        self.update_yielded = true;
        StepResult::Waiting
    }

    fn world_pass_pending(&self) -> bool {
        self.event_signals.lock().unwrap().world_pass_pending
    }

    /// True while this VM sits on a 0x87/0x88 poll and the reply has not
    /// landed. The host treats it as a server wait, so its liveness check
    /// cancels a lost reply. The reference waits without a limit.
    pub(super) fn world_pass_reply_held(&self) -> bool {
        matches!(self.current_opcode(), OP_FRIENDPASS_87 | OP_FRIENDPASS_88)
            && self.byte_at(1) == WORLD_PASS_POLL
            && self.world_pass_pending()
    }

    /// The park of a VM held on a 0x87/0x88 poll, if this one is.
    pub(super) fn world_pass_park(&self) -> Option<Park> {
        self.world_pass_reply_held().then_some(Park::ServerAck)
    }

    /// Land an s2c 0x059 reply and clear the World Pass pending flag. Work_Zone
    /// and the event string table are shared by every VM of the event. The
    /// reply writes only the event string table, never the pending-string
    /// table 0xB4 case 1 reads
    /// (docs/packet-audit-pending-str-tables-implement-5f9d-w58-20261228.json).
    pub fn apply_world_pass_reply(&mut self, reply: &WorldPassReply) {
        {
            let mut store = self.work_zone.lock().unwrap();
            store[REPLY_TYPE_SLOT] = i32::from(reply.reply_type) as u32;
            store[USES_LEFT_SLOT] = reply.left_num;
            store[HOURS_LEFT_SLOT] = reply.left_hours;
            store[PRICE_SLOT] = reply.pass_pop;
            store[REPLY_TAIL_SLOT] = i32::from(reply.unknown21) as u32;
        }
        self.event_strings_mut(|slots| {
            slots[0] = reply.code;
            // The reference zeroes the byte past the 16-byte slot, which is
            // the first byte of the next slot.
            slots[1][0] = 0;
        });
        self.event_signals.lock().unwrap().world_pass_pending = false;
    }
}

#[cfg(test)]
mod tests {
    use ffxi_dat::event_dat::EventBlock;

    use super::super::scene::SceneAction;
    use super::super::{OP_END, WORK_ZONE_BASE};
    use super::*;

    fn vm(event_data: Vec<u8>) -> EventVm {
        let block = EventBlock {
            actor: ffxi_dat::event_dat::ZONE_PLAYER_ACTOR,
            event_ids: vec![7],
            event_offsets: vec![0],
            references: vec![],
            event_data,
        };
        EventVm::start_at(&block, 0, 5, vec![])
    }

    #[test]
    fn send_cases_pick_the_mode_and_the_poll_holds_until_the_reply() {
        for (op, case, mode) in [
            (OP_FRIENDPASS_87, 0, 0),
            (OP_FRIENDPASS_87, 2, 2),
            (OP_FRIENDPASS_88, 0, 1),
            (OP_FRIENDPASS_88, 2, 3),
        ] {
            let mut e = vm(vec![op, case, op, WORLD_PASS_POLL, OP_END]);
            assert_eq!(e.step(), StepResult::Waiting);
            assert_eq!(e.exec_pointer(), 2, "{op:#x}/{case}");
            assert_eq!(
                e.take_scene_actions(),
                [SceneAction::WorldPassRequest(WorldPassRequest { mode })]
            );
            for _ in 0..3 {
                assert_eq!(e.step(), StepResult::Waiting);
                assert_eq!(e.exec_pointer(), 2, "the poll holds while pending");
                assert_eq!(e.park(), Park::ServerAck);
            }
            let mut code = [0u8; 16];
            code[..10].copy_from_slice(b"4082293717");
            e.apply_world_pass_reply(&WorldPassReply {
                left_num: 1,
                left_hours: 167,
                pass_pop: 1000,
                code,
                reply_type: 6,
                unknown21: 1,
            });
            assert_eq!(e.work_zone(2), 6);
            assert_eq!(e.work_zone(3), 1);
            assert_eq!(e.work_zone(4), 167);
            assert_eq!(e.work_zone(5), 1000);
            assert_eq!(e.work_zone(6), 1);
            assert_eq!(e.event_strings()[0], code);
            assert_eq!(e.step(), StepResult::Waiting);
            assert_eq!(
                e.exec_pointer(),
                4,
                "the poll advances once the reply lands"
            );
            assert_eq!(e.step(), StepResult::Done);
        }
    }

    #[test]
    fn a_negative_reply_byte_sign_extends_into_work_zone() {
        let mut e = vm(vec![OP_END]);
        e.apply_world_pass_reply(&WorldPassReply {
            reply_type: -1,
            unknown21: -2,
            ..WorldPassReply::default()
        });
        let zone = |slot: u32| e.work_zone((slot - WORK_ZONE_BASE) as usize);
        assert_eq!(zone(0x1002), -1);
        assert_eq!(zone(0x1006), -2);
    }

    #[test]
    fn unknown_cases_stop_without_sending() {
        for op in [OP_FRIENDPASS_87, OP_FRIENDPASS_88] {
            for case in 3..=255 {
                let mut e = vm(vec![op, case, OP_END]);
                assert_eq!(e.step(), StepResult::Unimplemented(op), "{op:#x}/{case}");
                assert_eq!(e.exec_pointer(), 0);
                assert!(e.take_scene_actions().is_empty());
            }
        }
    }

    fn ambleon_event_710() -> Option<EventVm> {
        let root = ffxi_dat::archive::open_test_install()?;
        let loc = root
            .resolve(ffxi_dat::event_locate::event_dat_file_id(232))
            .ok()?;
        let bytes = std::fs::read(loc.path_under(&root)).ok()?;
        let dat = ffxi_dat::event_dat::EventDat::parse(&bytes).ok()?;
        let src = dat.block_for_actor(17_727_573)?;
        EventVm::start(src, 710, 5, vec![])
    }

    fn next_message(e: &mut EventVm) -> u32 {
        let result = e.step();
        let messages = e.take_message_publications();
        if messages.len() != 1 {
            panic!(
                "result {result:?} pointer {} op {:#x} messages {}",
                e.exec_pointer(),
                e.current_opcode(),
                messages.len()
            );
        }
        let id = messages[0].message_id;
        e.dismiss_message();
        id
    }

    fn next_choice(e: &mut EventVm) -> u32 {
        let StepResult::AwaitChoice(choice) = e.step() else {
            panic!("expected a choice, got {:?}", e.exec_pointer());
        };
        choice.message_id
    }

    /// Zone 232 event 710 with an outstanding pass: Ambleon sends the Gold
    /// World Pass request (mode 2), then prints the reply values and ends.
    #[test]
    fn installed_ambleon_world_pass_outstanding_pass_prints_the_reply_and_ends() {
        let Some(mut e) = ambleon_event_710() else {
            return;
        };
        assert_eq!(next_message(&mut e), 6741, "Gold World Pass introduction");
        assert_eq!(next_choice(&mut e), 6742, "How may we help you?");
        e.select_choice(Some(2));
        assert_eq!(e.step(), StepResult::Waiting, "the taken choice yields");
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(
            e.take_scene_actions(),
            [SceneAction::WorldPassRequest(WorldPassRequest { mode: 2 })]
        );
        assert_eq!(e.exec_pointer(), 62, "the 0x87 poll at offset 62");
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.park(), Park::ServerAck);
        let mut code = [0u8; 16];
        code[..10].copy_from_slice(b"3000001103");
        e.apply_world_pass_reply(&WorldPassReply {
            left_num: 0,
            left_hours: 143,
            pass_pop: 1000,
            code,
            reply_type: 1,
            unknown21: 1,
        });
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.exec_pointer(), 64, "the poll yields after it advances");
        assert_eq!(next_message(&mut e), 6743, "outstanding pass lines");
        assert_eq!(e.params()[..5], [1, 0, 143, 1000, 1]);
        assert_eq!(&e.event_strings()[0][..10], b"3000001103");
        assert_eq!(e.step(), StepResult::Waiting, "EXECEND");
        assert_eq!(e.step(), StepResult::Done);
        assert!(e.take_scene_actions().is_empty());
    }

    /// Zone 232 event 710 with no pass: the reply quotes the price, the
    /// Yes/No menu accepts No, and Yes sends mode 3 and prints the issued pass.
    #[test]
    fn installed_ambleon_world_pass_quote_no_then_yes_issues_a_pass() {
        let Some(mut e) = ambleon_event_710() else {
            return;
        };
        assert_eq!(next_message(&mut e), 6741);
        assert_eq!(next_choice(&mut e), 6742);
        e.select_choice(Some(2));
        assert_eq!(e.step(), StepResult::Waiting, "the taken choice yields");
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(
            e.take_scene_actions(),
            [SceneAction::WorldPassRequest(WorldPassRequest { mode: 2 })]
        );
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.park(), Park::ServerAck);
        e.apply_world_pass_reply(&WorldPassReply {
            left_num: 0,
            left_hours: 0,
            pass_pop: 1000,
            code: [0; 16],
            reply_type: 3,
            unknown21: 1,
        });
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.exec_pointer(), 64, "the poll yields after it advances");
        assert_eq!(next_message(&mut e), 6740, "price quote");
        assert_eq!(e.params()[3], 1000);
        assert_eq!(next_choice(&mut e), 6744, "Purchase a Gold World Pass?");
        e.select_choice(Some(1));
        assert_eq!(e.step(), StepResult::Waiting, "the taken choice yields");
        assert_eq!(e.step(), StepResult::Waiting, "No ends the event");
        assert_eq!(e.step(), StepResult::Done);
        assert!(e.take_scene_actions().is_empty());

        let Some(mut e) = ambleon_event_710() else {
            return;
        };
        assert_eq!(next_message(&mut e), 6741);
        assert_eq!(next_choice(&mut e), 6742);
        e.select_choice(Some(2));
        assert_eq!(e.step(), StepResult::Waiting, "the taken choice yields");
        assert_eq!(e.step(), StepResult::Waiting);
        let _ = e.take_scene_actions();
        assert_eq!(e.step(), StepResult::Waiting);
        e.apply_world_pass_reply(&WorldPassReply {
            left_num: 0,
            left_hours: 0,
            pass_pop: 1000,
            code: [0; 16],
            reply_type: 3,
            unknown21: 1,
        });
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(next_message(&mut e), 6740);
        assert_eq!(next_choice(&mut e), 6744);
        e.select_choice(Some(0));
        assert_eq!(e.step(), StepResult::Waiting, "the taken choice yields");
        assert_eq!(e.step(), StepResult::Waiting, "Yes sends the purchase");
        assert_eq!(
            e.take_scene_actions(),
            [SceneAction::WorldPassRequest(WorldPassRequest { mode: 3 })]
        );
        assert_eq!(e.exec_pointer(), 1729, "the 0x88 poll at offset 1729");
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.park(), Park::ServerAck);
        let mut code = [0u8; 16];
        code[..10].copy_from_slice(b"4082293717");
        e.apply_world_pass_reply(&WorldPassReply {
            left_num: 1,
            left_hours: 167,
            pass_pop: 1000,
            code,
            reply_type: 6,
            unknown21: 1,
        });
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.exec_pointer(), 1731, "the poll yields after it advances");
        assert_eq!(next_message(&mut e), 6743, "issued pass lines");
        assert_eq!(e.params()[..5], [6, 1, 167, 1000, 1]);
        assert_eq!(&e.event_strings()[0][..10], b"4082293717");
        assert_eq!(e.step(), StepResult::Waiting, "EXECEND");
        assert_eq!(e.step(), StepResult::Done);
    }
}
