//! Opcode 0x8C: the guild recipe query that image-support and guild NPCs run.
//!
//! Contract: docs/event-vm-query-opcodes-observations-implement-9e1d-w9-20261215.json,
//! `families.recipe` (reference 4cb22de, game 30261102_0). A sending case asks the
//! server with c2s 0x058 and sets the recipe pending flag. Case 1 holds until the
//! s2c 0x031 reply clears that flag; the reply has already written the recipe into
//! Work_Zone and the parameter extension.

use super::{EventVm, Park, StepResult, EVENT_PARAM_WORK_BASE, PARAM_EXT_STORE, PARAM_EXT_WRITTEN};

/// The poll case: it holds while a request waits for its reply.
const RECIPE_POLL: u8 = 1;

/// Work_Zone index of 0x1040, the first recipe detail slot.
const DETAIL_HEAD: usize = 0x40;
/// Work_Zone index of 0x1045, the first material item slot.
const DETAIL_ITEMS: usize = 0x45;
/// Work_Zone index of 0x104D, the first material count slot.
const DETAIL_COUNTS: usize = 0x4D;
/// Work_Zone index of 0x1055, the key item slot.
const DETAIL_KEY_ITEM: usize = 0x55;
/// Material slots in a detail reply.
const DETAIL_SLOTS: usize = 8;
/// Recipe list rows that land in the event parameters (0x1002..0x1009).
const LIST_PARAM_ROWS: usize = 8;
/// Parameter-extension slot (0x1708) that takes the next-page item.
const LIST_NEXT_EXT_SLOT: usize = 8;

/// One c2s 0x058 recipe request. The fields follow the wire order after the
/// sub-header (vendor/server/src/map/packets/c2s/0x058_recipe.h).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RecipeRequest {
    /// Wire offset +0x04.
    pub skill: u16,
    /// Wire offset +0x06.
    pub level: u16,
    /// Wire offset +0x08.
    pub param0: u16,
    /// Wire offset +0x0A: the request mode, equal to the sending case.
    pub mode: u16,
    /// Wire offset +0x0C.
    pub param1: u16,
    /// Wire offset +0x0E.
    pub param2: u16,
    /// Wire offset +0x10.
    pub param3: u16,
    /// Wire offset +0x12.
    pub param4: u16,
}

/// One s2c 0x031 recipe reply as words. Offsets are wire offsets
/// (vendor/server/src/map/packets/s2c/0x031_recipe.h).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RecipeReply {
    /// +0x04..+0x0F: product, three skills, crystal and key item in a detail
    /// reply; unused in a list reply.
    pub head: [u16; 6],
    /// +0x10..+0x2F: eight items then eight counts in a detail reply; sixteen
    /// recipe items in a list reply.
    pub body: [u16; 16],
    /// +0x30: the reply mode.
    pub mode: u16,
    /// +0x32: the next-page item of a list reply.
    pub next: u16,
}

impl EventVm {
    /// Run one 0x8C case. Every case yields once. An unknown case stops the VM:
    /// the reference spins on it, so authored data cannot hold one.
    pub(super) fn step_recipe(&mut self) -> StepResult {
        let case = self.byte_at(1);
        let w = |vm: &Self, ofs: usize| vm.getworkofs(ofs, 0) as u16;
        let request = match case {
            0 => RecipeRequest {
                skill: w(self, 2),
                level: w(self, 4),
                param0: w(self, 6),
                ..RecipeRequest::default()
            },
            RECIPE_POLL => {
                if !self.recipe_pending() {
                    self.exec_pointer += 2;
                }
                self.update_yielded = true;
                return StepResult::Waiting;
            }
            2 => RecipeRequest {
                skill: w(self, 2),
                level: w(self, 4),
                param4: w(self, 6),
                param1: w(self, 8),
                param2: w(self, 10),
                ..RecipeRequest::default()
            },
            3 | 4 => RecipeRequest {
                skill: w(self, 2),
                level: w(self, 4),
                param4: w(self, 6),
                param3: w(self, 8),
                ..RecipeRequest::default()
            },
            5 => RecipeRequest {
                param1: w(self, 2),
                skill: w(self, 4),
                level: w(self, 6),
                param4: w(self, 8),
                param3: w(self, 10),
                param0: w(self, 12),
                ..RecipeRequest::default()
            },
            _ => return StepResult::Unimplemented(super::OP_RECIPE),
        };
        let width = crate::opcode_meta::sub_size(super::OP_RECIPE, case)
            .expect("every sending 0x8C case has a width") as usize;
        self.scene_actions
            .push(super::scene::SceneAction::RecipeRequest(RecipeRequest {
                mode: u16::from(case),
                ..request
            }));
        // Case 5 sends the campaign material list; no poll follows it.
        if case != 5 {
            self.event_signals.lock().unwrap().recipe_pending = true;
        }
        self.exec_pointer += width;
        self.update_yielded = true;
        StepResult::Waiting
    }

    fn recipe_pending(&self) -> bool {
        self.event_signals.lock().unwrap().recipe_pending
    }

    /// True while this VM sits on the 0x8C poll and the reply has not landed.
    /// The host treats it as a server wait, so its liveness check cancels a
    /// lost reply. The reference waits without a limit.
    pub(super) fn recipe_reply_held(&self) -> bool {
        self.current_opcode() == super::OP_RECIPE
            && self.byte_at(1) == RECIPE_POLL
            && self.recipe_pending()
    }

    /// The park of a VM held on the 0x8C poll, if this one is.
    pub(super) fn recipe_park(&self) -> Option<Park> {
        self.recipe_reply_held().then_some(Park::ServerAck)
    }

    /// Land an s2c 0x031 reply and clear the recipe pending flag. Every mode
    /// clears it; modes other than 1 to 4 write nothing. Work_Zone and the
    /// parameter extension are shared by every VM of the event.
    pub fn apply_recipe_reply(&mut self, reply: &RecipeReply) {
        {
            let mut store = self.work_zone.lock().unwrap();
            match reply.mode {
                1 | 3 | 4 => {
                    for (slot, value) in reply.head[..5].iter().enumerate() {
                        store[DETAIL_HEAD + slot] = u32::from(*value);
                    }
                    let (items, counts) = if reply.mode == 4 {
                        expand_materials(&reply.body)
                    } else {
                        let (items, counts) = reply.body.split_at(DETAIL_SLOTS);
                        (
                            items.try_into().expect("eight items"),
                            counts.try_into().expect("eight counts"),
                        )
                    };
                    for slot in 0..DETAIL_SLOTS {
                        store[DETAIL_ITEMS + slot] = u32::from(items[slot]);
                        store[DETAIL_COUNTS + slot] = u32::from(counts[slot]);
                    }
                    store[DETAIL_KEY_ITEM] = u32::from(reply.head[5]);
                }
                2 => {
                    let (params, extension) = reply.body.split_at(LIST_PARAM_ROWS);
                    for (slot, value) in params.iter().enumerate() {
                        store[EVENT_PARAM_WORK_BASE + slot] = u32::from(*value);
                    }
                    for (slot, value) in extension.iter().enumerate() {
                        store[PARAM_EXT_STORE + slot] = u32::from(*value);
                    }
                    store[PARAM_EXT_STORE + LIST_NEXT_EXT_SLOT] = u32::from(reply.next);
                    store[PARAM_EXT_WRITTEN] = 1;
                }
                _ => {}
            }
        }
        self.event_signals.lock().unwrap().recipe_pending = false;
    }
}

/// Mode 4 sends (item, count) pairs. Each item fills `count` material slots
/// with a count of 1 each, in pair order, until the eight slots are full.
fn expand_materials(body: &[u16; 16]) -> ([u16; DETAIL_SLOTS], [u16; DETAIL_SLOTS]) {
    let mut items = [0; DETAIL_SLOTS];
    let mut counts = [0; DETAIL_SLOTS];
    let mut slot = 0;
    for pair in 0..DETAIL_SLOTS {
        let (item, count) = (body[pair], body[DETAIL_SLOTS + pair]);
        for _ in 0..count {
            if slot == DETAIL_SLOTS {
                return (items, counts);
            }
            items[slot] = item;
            counts[slot] = 1;
            slot += 1;
        }
    }
    (items, counts)
}

#[cfg(test)]
mod tests {
    use ffxi_dat::event_dat::EventBlock;

    use super::super::scene::SceneAction;
    use super::super::{OP_END, OP_RECIPE, WORK_ZONE_BASE};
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

    fn operands(local: &[u16]) -> Vec<u8> {
        local.iter().flat_map(|w| w.to_le_bytes()).collect()
    }

    /// Ramua's list request (zone 231 event 625 offset 209): case 2 reads work
    /// 3, 5, 4, 6, 7 into skill, level, +0x12, +0x0C and +0x0E.
    #[test]
    fn list_request_sends_operands_and_the_poll_holds_until_the_reply() {
        let mut data = vec![OP_RECIPE, 2];
        data.extend(operands(&[3, 5, 4, 6, 7]));
        data.extend([OP_RECIPE, 1, OP_END]);
        let mut e = vm(data);
        for (slot, value) in [(3, 1), (5, 80), (4, 1), (6, 0), (7, 16)] {
            e.actor_state.lock().unwrap().work_local[slot] = value;
        }
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.exec_pointer(), 12);
        assert_eq!(
            e.take_scene_actions(),
            [SceneAction::RecipeRequest(RecipeRequest {
                skill: 1,
                level: 80,
                mode: 2,
                param4: 1,
                param1: 0,
                param2: 16,
                ..RecipeRequest::default()
            })]
        );
        for _ in 0..3 {
            assert_eq!(e.step(), StepResult::Waiting);
            assert_eq!(e.exec_pointer(), 12, "the poll holds while pending");
            assert_eq!(e.park(), Park::ServerAck);
        }
        let mut body = [0; 16];
        body[0] = 3653;
        body[1] = 17345;
        body[8] = 0x1111;
        e.apply_recipe_reply(&RecipeReply {
            body,
            mode: 2,
            next: 0x2222,
            ..RecipeReply::default()
        });
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.exec_pointer(), 14);
        assert_eq!(e.work_zone(2), 3653);
        assert_eq!(e.work_zone(3), 17345);
        assert_eq!(e.work_zone(9), 0);
        let params = e.params();
        assert_eq!(params[8], 0x1111, "the extension starts at parameter 8");
        assert_eq!(params[16], 0x2222, "0x1708 takes the next-page item");
    }

    #[test]
    fn detail_reply_fills_the_recipe_slots() {
        let mut e = vm(vec![OP_END]);
        let mut body = [0; 16];
        body[..3].copy_from_slice(&[3553, 3554, 3555]);
        body[8..11].copy_from_slice(&[1, 1, 1]);
        e.apply_recipe_reply(&RecipeReply {
            head: [3653, 0, 0, 0, 4099, 7],
            body,
            mode: 3,
            next: 0,
        });
        let zone = |vm: &EventVm, work: u32| vm.work_zone((work - WORK_ZONE_BASE) as usize);
        assert_eq!(zone(&e, 0x1040), 3653);
        assert_eq!(zone(&e, 0x1044), 4099);
        assert_eq!(zone(&e, 0x1045), 3553);
        assert_eq!(zone(&e, 0x1047), 3555);
        assert_eq!(zone(&e, 0x104D), 1);
        assert_eq!(zone(&e, 0x1050), 0);
        assert_eq!(zone(&e, 0x1055), 7);
    }

    #[test]
    fn mode_four_expands_each_item_by_its_count() {
        let mut body = [0; 16];
        body[..2].copy_from_slice(&[10, 20]);
        body[8..10].copy_from_slice(&[2, 3]);
        assert_eq!(
            expand_materials(&body),
            ([10, 10, 20, 20, 20, 0, 0, 0], [1, 1, 1, 1, 1, 0, 0, 0])
        );
        body[8] = 9;
        assert_eq!(expand_materials(&body).0, [10; 8], "eight slots at most");
    }

    #[test]
    fn campaign_list_send_sets_no_pending_and_unknown_cases_stop() {
        let mut data = vec![OP_RECIPE, 5];
        data.extend(operands(&[0; 6]));
        data.extend([OP_RECIPE, 1, OP_END]);
        let mut e = vm(data);
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.exec_pointer(), 14);
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.exec_pointer(), 16, "no request is pending");

        let mut e = vm(vec![OP_RECIPE, 6, OP_END]);
        assert_eq!(e.step(), StepResult::Unimplemented(OP_RECIPE));
        assert_eq!(e.exec_pointer(), 0);
        assert!(e.take_scene_actions().is_empty());
    }
}
