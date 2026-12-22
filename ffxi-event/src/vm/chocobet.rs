//! The Chocobet counter windows: 0xB4 cases 0x0F/0x10 open and close the odds
//! board, 0x11/0x12 the entrant card. An open sends c2s 0x09B for its data.
//!
//! See docs/chocobet-research-20261202.md "Event 212" and Bead
//! kuluu-next-f6s0.27.8.1 for the operand meanings.

use super::scene::SceneAction;
use super::EventVm;

const SELECTOR_OFS: usize = 2;
const BETTING_SECONDS_OFS: usize = 4;

pub(super) const TOTEBOARD_OPEN: u8 = 0x0F;
pub(super) const TOTEBOARD_CLOSE: u8 = 0x10;
pub(super) const RACECARD_OPEN: u8 = 0x11;
pub(super) const RACECARD_CLOSE: u8 = 0x12;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChocobetKind {
    Toteboard,
    Racecard,
}

impl ChocobetKind {
    /// The c2s 0x09B `Kind` word.
    pub fn request_kind(self) -> u32 {
        match self {
            Self::Toteboard => 1,
            Self::Racecard => 2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChocobetWindow {
    pub kind: ChocobetKind,
    /// The board or race selector, c2s 0x09B `Param`.
    pub selector: i32,
    /// Seconds until betting closes, as the event passed them.
    pub betting_seconds: i32,
}

impl EventVm {
    pub(super) fn step_chocobet_window(&mut self, sub: u8) {
        let window = match sub {
            TOTEBOARD_OPEN | RACECARD_OPEN => Some(ChocobetWindow {
                kind: if sub == TOTEBOARD_OPEN {
                    ChocobetKind::Toteboard
                } else {
                    ChocobetKind::Racecard
                },
                selector: self.getworkofs(SELECTOR_OFS, 0),
                betting_seconds: self.getworkofs(BETTING_SECONDS_OFS, 0),
            }),
            _ => None,
        };
        self.scene_actions.push(SceneAction::ChocobetWindow(window));
    }
}

#[cfg(test)]
mod tests {
    use ffxi_dat::event_dat::{EventBlock, ZONE_PLAYER_ACTOR};

    use super::super::OP_END;
    use super::*;
    use crate::opcode_meta::OP_WINDOW;

    fn operand(index: u16) -> [u8; 2] {
        (0x8000 | index).to_le_bytes()
    }

    #[test]
    fn open_cases_publish_the_window_and_close_cases_drop_it() {
        for (open, close, kind) in [
            (TOTEBOARD_OPEN, TOTEBOARD_CLOSE, ChocobetKind::Toteboard),
            (RACECARD_OPEN, RACECARD_CLOSE, ChocobetKind::Racecard),
        ] {
            let mut event_data = vec![OP_WINDOW, open];
            event_data.extend_from_slice(&operand(0));
            event_data.extend_from_slice(&operand(1));
            event_data.extend_from_slice(&[OP_WINDOW, close, 0, 0, 0, 0, OP_END]);
            let block = EventBlock {
                actor: ZONE_PLAYER_ACTOR,
                event_ids: vec![7],
                event_offsets: vec![0],
                references: vec![3, 600],
                event_data,
            };
            let mut vm = EventVm::start_at(&block, 0, 5, vec![]);
            vm.step();
            assert_eq!(
                vm.take_scene_actions(),
                [
                    SceneAction::ChocobetWindow(Some(ChocobetWindow {
                        kind,
                        selector: 3,
                        betting_seconds: 600,
                    })),
                    SceneAction::ChocobetWindow(None),
                ]
            );
        }
    }
}
