//! Opcode 0xB3: the Fish Ranking queries and the ranking list window.
//!
//! Contract: docs/event-vm-query-opcodes-observations-implement-9e1d-w9-20261215.json,
//! `families.ranking` (reference 4cb22de, game 30261102_0). A request case
//! sends c2s 0x04B and yields; the next poll case holds until the s2c 0x04D
//! fragments have filled the descriptor. Case 2 opens the ranking list window
//! and case 8 closes it; case 9 reports whether the window is active.

use super::scene::SceneAction;
use super::{EventVm, Park, StepResult, OP_RANKING};

/// Width of a request case and of case 9: case byte plus one work operand.
const REQUEST_WIDTH: usize = 4;
/// Width of the short poll case.
const POLL_WIDTH: usize = 14;
/// Width of the long poll case.
const LONG_POLL_WIDTH: usize = 18;
/// Width of the open, close and default cases.
const SHORT_WIDTH: usize = 2;

/// Size of one ranking entry in the 0x04D row buffer.
pub const RANKING_ENTRY_LEN: usize = 36;

/// One c2s 0x04B Fish Ranking request. Wire offsets follow the 24-byte
/// request template: kind at +4, result at +5, selector at +6, argument at +7.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RankingRequest {
    /// Wire offset +0x04: 1, 10, 11, 12 or 13, from the request case.
    pub kind: u8,
    /// Wire offset +0x06: the page selector, 2 for every request case.
    pub selector: u8,
    /// Wire offset +0x07: the work operand at instruction +2, or 0 outside 1..=7.
    pub argument: u8,
}

/// One 36-byte Fish Ranking entry: a descriptor's own entry or a row.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RankingEntry {
    pub name: [u8; 16],
    pub main_job: u8,
    pub sub_job: u8,
    pub main_level: u8,
    pub sub_level: u8,
    pub race: u8,
    pub padding: u8,
    pub allegiance: u8,
    pub fish_rank: u8,
    pub score: u32,
    pub submit_time: u32,
    pub contest_rank: u8,
    pub result_count: u8,
    pub share: u8,
    pub dataset_b: u8,
}

impl RankingEntry {
    /// Decode one entry in the server's 36-byte layout.
    pub fn from_bytes(bytes: &[u8; RANKING_ENTRY_LEN]) -> Self {
        let mut name = [0u8; 16];
        name.copy_from_slice(&bytes[..16]);
        Self {
            name,
            main_job: bytes[16],
            sub_job: bytes[17],
            main_level: bytes[18],
            sub_level: bytes[19],
            race: bytes[20],
            padding: bytes[21],
            allegiance: bytes[22],
            fish_rank: bytes[23],
            score: u32::from_le_bytes(bytes[24..28].try_into().unwrap()),
            submit_time: u32::from_le_bytes(bytes[28..32].try_into().unwrap()),
            contest_rank: bytes[32],
            result_count: bytes[33],
            share: bytes[34],
            dataset_b: bytes[35],
        }
    }
}

/// One completed s2c 0x04D Fish Ranking reply.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RankingReply {
    /// The reply result byte, sign-extended.
    pub status: i8,
    /// The total number of ranked entries.
    pub total_entries: u32,
    /// The requester's own entry.
    pub own: RankingEntry,
    /// The leaderboard rows from the row buffer.
    pub rows: Vec<RankingEntry>,
}

/// What the ranking list window shows: the title selector and the rows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RankingView {
    /// The descriptor argument when the selector is 2 and the argument is in
    /// 1..=7; otherwise 0.
    pub title: u8,
    pub rows: Vec<RankingEntry>,
}

/// The ranking descriptor and window flags shared by the event's tasks.
#[derive(Debug, Clone)]
pub(super) struct RankingState {
    pub(super) kind: u8,
    pub(super) status: i8,
    pub(super) selector: u8,
    pub(super) argument: u8,
    pub(super) total_entries: u32,
    pub(super) own: RankingEntry,
    pub(super) rows: Vec<RankingEntry>,
    /// A request is in flight; request cases send nothing while it is set.
    pub(super) pending: bool,
    /// The ranking window is allocated for the client session.
    pub(super) window_exists: bool,
    /// The ranking window is open and visible.
    pub(super) window_active: bool,
    pub(super) window_title: u8,
}

impl Default for RankingState {
    fn default() -> Self {
        Self {
            kind: 0,
            status: 0,
            selector: 0,
            argument: 0,
            total_entries: 0,
            own: RankingEntry::default(),
            rows: Vec::new(),
            pending: false,
            window_exists: true,
            window_active: false,
            window_title: 0,
        }
    }
}

impl EventVm {
    /// Run one 0xB3 case. Yielding cases return their result; advancing cases
    /// return `None` so the step loop runs the next instruction.
    pub(super) fn step_ranking(&mut self) -> Option<StepResult> {
        let case = self.byte_at(1);
        match case {
            0 | 3 | 4 | 6 | 7 => Some(self.step_ranking_request(case)),
            1 => Some(self.step_ranking_poll(false)),
            5 => Some(self.step_ranking_poll(true)),
            2 => {
                self.step_ranking_open();
                self.yield_after_ranking()
            }
            8 => {
                self.step_ranking_close();
                self.yield_after_ranking()
            }
            9 => {
                let active = {
                    let signals = self.event_signals.lock().unwrap();
                    signals.ranking.window_exists && signals.ranking.window_active
                };
                self.setworkofs(2, i32::from(active), 0);
                self.exec_pointer += REQUEST_WIDTH;
                self.yield_after_ranking()
            }
            _ => {
                self.exec_pointer += SHORT_WIDTH;
                self.yield_after_ranking()
            }
        }
    }

    /// The window cases advance and then yield, so a script that polls the
    /// window in a loop runs one pass per frame.
    fn yield_after_ranking(&mut self) -> Option<StepResult> {
        self.update_yielded = true;
        Some(StepResult::Waiting)
    }

    /// Close the active ranking window on the player's cancel input and remove
    /// its view; the script runs on. Returns false when no window is active
    /// (docs/fish-ranking-window-observations-implement-1462-w83-20261223.json).
    pub(super) fn dismiss_ranking_window(&mut self) -> bool {
        {
            let mut signals = self.event_signals.lock().unwrap();
            let ranking = &mut signals.ranking;
            if !(ranking.window_exists && ranking.window_active) {
                return false;
            }
            ranking.window_active = false;
            ranking.window_title = 0;
        }
        self.scene_actions.push(SceneAction::RankingView(None));
        true
    }

    fn step_ranking_request(&mut self, case: u8) -> StepResult {
        let kind = match case {
            0 => 1,
            3 => 10,
            4 => 11,
            6 => 12,
            7 => 13,
            _ => unreachable!("only the request cases call this"),
        };
        let raw = self.getworkofs(2, 0);
        let argument = if (1..=7).contains(&raw) { raw as u8 } else { 0 };
        let mut signals = self.event_signals.lock().unwrap();
        if !signals.ranking.pending {
            let ranking = &mut signals.ranking;
            ranking.kind = kind;
            ranking.status = 0;
            ranking.selector = 2;
            ranking.argument = argument;
            ranking.total_entries = 0;
            ranking.own = RankingEntry::default();
            ranking.rows.clear();
            ranking.pending = true;
            drop(signals);
            self.scene_actions
                .push(SceneAction::RankingRequest(RankingRequest {
                    kind,
                    selector: 2,
                    argument,
                }));
        }
        self.exec_pointer += REQUEST_WIDTH;
        self.update_yielded = true;
        StepResult::Waiting
    }

    fn step_ranking_poll(&mut self, with_score: bool) -> StepResult {
        let ready = {
            let signals = self.event_signals.lock().unwrap();
            let ranking = &signals.ranking;
            if with_score {
                ranking.kind != 0 && ranking.status != 0
            } else {
                ranking.status != 0
            }
        };
        if !ready {
            self.update_yielded = true;
            return StepResult::Waiting;
        }
        let (status, total_entries, contest_rank, helper, dataset_b, share, score, submit_time) = {
            let signals = self.event_signals.lock().unwrap();
            let ranking = &signals.ranking;
            let helper = if ranking.argument == 5 {
                ranking.own.main_job
            } else {
                0
            };
            (
                ranking.status,
                ranking.total_entries as u16,
                ranking.own.contest_rank,
                helper,
                ranking.own.dataset_b,
                ranking.own.share,
                ranking.own.score,
                ranking.own.submit_time,
            )
        };
        self.setworkofs(2, i32::from(status), 0);
        self.setworkofs(4, i32::from(total_entries), 0);
        self.setworkofs(6, i32::from(contest_rank), 0);
        self.setworkofs(8, i32::from(helper), 0);
        self.setworkofs(10, i32::from(dataset_b), 0);
        self.setworkofs(12, i32::from(share), 0);
        if with_score {
            self.setworkofs(14, score as i32, 0);
            self.setworkofs(16, submit_time as i32, 0);
            self.exec_pointer += LONG_POLL_WIDTH;
        } else {
            self.exec_pointer += POLL_WIDTH;
        }
        self.update_yielded = true;
        StepResult::Waiting
    }

    fn step_ranking_open(&mut self) {
        let view = {
            let mut signals = self.event_signals.lock().unwrap();
            let ranking = &mut signals.ranking;
            let title = if ranking.selector == 2 && (1..=7).contains(&ranking.argument) {
                ranking.argument
            } else {
                0
            };
            if !ranking.window_exists {
                None
            } else {
                ranking.window_active = true;
                ranking.window_title = title;
                Some(RankingView {
                    title,
                    rows: ranking.rows.clone(),
                })
            }
        };
        if let Some(view) = view {
            self.scene_actions
                .push(SceneAction::RankingView(Some(view)));
        }
        self.exec_pointer += SHORT_WIDTH;
    }

    fn step_ranking_close(&mut self) {
        let closed = {
            let mut signals = self.event_signals.lock().unwrap();
            let ranking = &mut signals.ranking;
            if !ranking.window_exists {
                false
            } else {
                ranking.window_active = false;
                ranking.window_title = 0;
                true
            }
        };
        if closed {
            self.scene_actions.push(SceneAction::RankingView(None));
        }
        self.exec_pointer += SHORT_WIDTH;
    }

    /// True while this VM sits on a 0xB3 poll whose descriptor is not ready.
    /// The host treats it as a server wait. Its fetch lands a failed reply
    /// when none arrives, as the reference's transfer object does.
    pub(super) fn ranking_reply_held(&self) -> bool {
        if self.current_opcode() != OP_RANKING {
            return false;
        }
        let signals = self.event_signals.lock().unwrap();
        let ranking = &signals.ranking;
        match self.byte_at(1) {
            1 => ranking.status == 0,
            5 => ranking.kind == 0 || ranking.status == 0,
            _ => false,
        }
    }

    /// The park of a VM held on a 0xB3 poll, if this one is.
    pub(super) fn ranking_park(&self) -> Option<Park> {
        self.ranking_reply_held().then_some(Park::ServerAck)
    }

    /// Land a completed s2c 0x04D ranking reply in the shared descriptor and
    /// release the pending request. Every task of the event reads the result.
    pub fn apply_ranking_reply(&mut self, reply: &RankingReply) {
        let mut signals = self.event_signals.lock().unwrap();
        let ranking = &mut signals.ranking;
        ranking.status = reply.status;
        ranking.total_entries = reply.total_entries;
        ranking.own = reply.own;
        ranking.rows = reply.rows.clone();
        ranking.pending = false;
    }
}

#[cfg(test)]
mod tests {
    use ffxi_dat::event_dat::EventBlock;

    use super::super::OP_END;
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

    #[test]
    fn request_cases_send_kind_and_bounded_argument_and_yield_once() {
        for (case, kind) in [(0u8, 1u8), (3, 10), (4, 11), (6, 12), (7, 13)] {
            for (raw, expected) in [(0u16, 0u8), (1, 1), (4, 4), (7, 7), (8, 0), (300, 0)] {
                let mut data = vec![OP_RANKING, case];
                data.extend(operands(&[2]));
                data.push(OP_END);
                let mut e = vm(data);
                e.actor_state.lock().unwrap().work_local[2] = u32::from(raw);
                assert_eq!(e.step(), StepResult::Waiting, "case {case} arg {raw}");
                assert_eq!(e.exec_pointer(), 4, "case {case} advances 4");
                assert_eq!(
                    e.take_scene_actions(),
                    [SceneAction::RankingRequest(RankingRequest {
                        kind,
                        selector: 2,
                        argument: expected,
                    })],
                    "case {case} arg {raw}"
                );
            }
        }
    }

    #[test]
    fn no_request_sends_while_a_transfer_is_pending() {
        let mut data = Vec::new();
        for _ in 0..3 {
            data.extend([OP_RANKING, 0]);
            data.extend(operands(&[2]));
        }
        data.push(OP_END);
        let mut e = vm(data);
        e.actor_state.lock().unwrap().work_local[2] = 4;
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.take_scene_actions().len(), 1);
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.exec_pointer(), 8, "the second request advances");
        assert!(e.take_scene_actions().is_empty());
        e.apply_ranking_reply(&RankingReply {
            status: 1,
            ..RankingReply::default()
        });
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.exec_pointer(), 12);
        assert_eq!(e.take_scene_actions().len(), 1, "pending cleared");
    }

    #[test]
    fn short_poll_holds_until_the_reply_and_writes_six_fields() {
        let mut data = vec![OP_RANKING, 1];
        data.extend(operands(&[20, 21, 22, 23, 24, 25]));
        data.push(OP_END);
        let mut e = vm(data);
        let own = RankingEntry {
            main_job: 17,
            contest_rank: 42,
            share: 7,
            dataset_b: 9,
            score: 0x1234_5678,
            submit_time: 0x0102_0304,
            ..Default::default()
        };
        for _ in 0..3 {
            assert_eq!(e.step(), StepResult::Waiting);
            assert_eq!(e.exec_pointer(), 0, "status 0 holds");
            assert_eq!(e.park(), Park::ServerAck);
        }
        e.apply_ranking_reply(&RankingReply {
            status: -1,
            total_entries: 0x1_0005,
            own,
            rows: vec![],
        });
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.exec_pointer(), 14);
        let local = e.actor_state.lock().unwrap().work_local;
        assert_eq!(local[20] as i32, -1, "status sign extends");
        assert_eq!(local[21], 5, "total entries is a u16");
        assert_eq!(local[22], 42);
        assert_eq!(local[23], 0, "mjob is withheld for argument other than 5");
        assert_eq!(local[24], 9);
        assert_eq!(local[25], 7);
    }

    #[test]
    fn long_poll_waits_for_kind_and_status_then_writes_score_and_time() {
        let mut data = vec![OP_RANKING, 5];
        data.extend(operands(&[30, 31, 32, 33, 34, 35, 36, 37]));
        data.push(OP_END);
        let mut e = vm(data);
        let own = RankingEntry {
            main_job: 3,
            contest_rank: 8,
            share: 2,
            dataset_b: 4,
            score: 80,
            submit_time: 1234,
            ..Default::default()
        };
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.exec_pointer(), 0, "kind 0 holds");
        assert_eq!(e.park(), Park::ServerAck);
        // A reply without a request leaves the kind zero.
        e.apply_ranking_reply(&RankingReply {
            status: 1,
            total_entries: 2,
            own,
            rows: vec![],
        });
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.exec_pointer(), 0, "kind 0 still holds");

        let mut data = vec![OP_RANKING, 4];
        data.extend(operands(&[2]));
        data.extend([OP_RANKING, 5]);
        data.extend(operands(&[30, 31, 32, 33, 34, 35, 36, 37]));
        data.push(OP_END);
        let mut e = vm(data);
        e.actor_state.lock().unwrap().work_local[2] = 5;
        assert_eq!(e.step(), StepResult::Waiting);
        let _ = e.take_scene_actions();
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.exec_pointer(), 4, "status 0 holds");
        e.apply_ranking_reply(&RankingReply {
            status: 1,
            total_entries: 2,
            own,
            rows: vec![],
        });
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.exec_pointer(), 22);
        let local = e.actor_state.lock().unwrap().work_local;
        assert_eq!(local[30], 1);
        assert_eq!(local[31], 2);
        assert_eq!(local[32], 8);
        assert_eq!(local[33], 3, "argument 5 exposes the mjob");
        assert_eq!(local[34], 4);
        assert_eq!(local[35], 2);
        assert_eq!(local[36], 80);
        assert_eq!(local[37], 1234);
    }

    #[test]
    fn open_close_and_active_cases_drive_the_ranking_view() {
        let own = RankingEntry {
            contest_rank: 12,
            ..Default::default()
        };
        let row = RankingEntry {
            contest_rank: 1,
            score: 500,
            ..Default::default()
        };
        let mut data = vec![OP_RANKING, 0];
        data.extend(operands(&[2]));
        data.extend([OP_RANKING, 2, OP_RANKING, 9]);
        data.extend(operands(&[40]));
        data.extend([OP_RANKING, 8, OP_RANKING, 9]);
        data.extend(operands(&[41]));
        data.push(OP_END);
        let mut e = vm(data);
        e.actor_state.lock().unwrap().work_local[2] = 4;
        assert_eq!(e.step(), StepResult::Waiting);
        let _ = e.take_scene_actions();
        e.apply_ranking_reply(&RankingReply {
            status: 1,
            total_entries: 1,
            own,
            rows: vec![row],
        });
        // Case 1 is not run here; apply the reply and let the poll-less script
        // continue through open, active, close and active.
        for case in ["open", "active", "close", "active"] {
            assert_eq!(e.step(), StepResult::Waiting, "{case} yields");
        }
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(
            e.take_scene_actions(),
            [
                SceneAction::RankingView(Some(RankingView {
                    title: 4,
                    rows: vec![row],
                })),
                SceneAction::RankingView(None),
            ]
        );
        assert_eq!(e.actor_state.lock().unwrap().work_local[40], 1);
        assert_eq!(e.actor_state.lock().unwrap().work_local[41], 0);
    }

    #[test]
    fn title_is_zero_outside_selector_two_or_argument_range() {
        for (raw, expected) in [(0u16, 0u8), (1, 1), (7, 7), (8, 0)] {
            let mut data = vec![OP_RANKING, 0];
            data.extend(operands(&[2]));
            data.extend([OP_RANKING, 2, OP_END]);
            let mut e = vm(data);
            e.actor_state.lock().unwrap().work_local[2] = u32::from(raw);
            assert_eq!(e.step(), StepResult::Waiting);
            let _ = e.take_scene_actions();
            assert_eq!(e.step(), StepResult::Waiting);
            let actions = e.take_scene_actions();
            let Some(SceneAction::RankingView(Some(view))) = actions.first() else {
                panic!("no view for argument {raw}");
            };
            assert_eq!(view.title, expected, "argument {raw}");
        }
        // A reply does not change the selector, so a non-2 selector titles 0.
        let mut e = vm(vec![OP_RANKING, 2, OP_END]);
        {
            let mut signals = e.event_signals.lock().unwrap();
            signals.ranking.selector = 1;
            signals.ranking.argument = 3;
        }
        assert_eq!(e.step(), StepResult::Waiting);
        assert!(matches!(
            e.take_scene_actions().as_slice(),
            [SceneAction::RankingView(Some(RankingView { title: 0, .. }))]
        ));
    }

    #[test]
    fn unknown_cases_advance_two_without_side_effects() {
        for case in 10..=255u8 {
            let mut e = vm(vec![OP_RANKING, case, OP_END]);
            assert_eq!(e.step(), StepResult::Waiting, "case {case}");
            assert_eq!(e.exec_pointer(), 2, "case {case}");
            assert!(e.take_scene_actions().is_empty());
        }
    }

    #[test]
    fn a_reply_fills_the_descriptor_and_releases_the_pending_request() {
        let mut e = vm(vec![OP_END]);
        let own = RankingEntry {
            main_job: 6,
            contest_rank: 33,
            score: 80,
            submit_time: 77,
            ..Default::default()
        };
        e.apply_ranking_reply(&RankingReply {
            status: 1,
            total_entries: 99,
            own,
            rows: vec![own],
        });
        let signals = e.event_signals.lock().unwrap();
        assert_eq!(signals.ranking.status, 1);
        assert_eq!(signals.ranking.total_entries, 99);
        assert_eq!(signals.ranking.own, own);
        assert_eq!(signals.ranking.rows, vec![own]);
        assert!(!signals.ranking.pending);
    }

    #[test]
    fn cancel_input_closes_the_active_window_and_keeps_the_event() {
        let mut data = vec![OP_RANKING, 2, OP_RANKING, 9];
        data.extend(operands(&[40]));
        data.push(OP_END);
        let mut e = vm(data);
        e.event_signals.lock().unwrap().ranking.window_exists = true;
        assert_eq!(e.step(), StepResult::Waiting);
        let _ = e.take_scene_actions();
        e.press_cancel_input();
        assert!(!e.cancel_input_pending(), "the window takes the press");
        assert_eq!(e.take_scene_actions(), [SceneAction::RankingView(None)]);
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.actor_state.lock().unwrap().work_local[40], 0);
    }

    /// A ranking poll with no window open is not a
    /// [server reply hold](EventVm::held_for_server_reply).
    #[test]
    fn cancel_input_is_still_latched_on_an_unanswered_poll() {
        let mut data = vec![OP_RANKING, 0];
        data.extend(operands(&[2]));
        data.extend([OP_RANKING, 1]);
        data.extend(operands(&[3, 4, 5, 6, 7, 8]));
        data.push(OP_END);
        let mut e = vm(data);
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.park(), Park::ServerAck);
        assert!(!e.held_for_server_reply());
        e.press_cancel_input();
        assert!(e.cancel_input_pending());
    }
}
