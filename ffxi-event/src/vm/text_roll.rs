//! The text roll of 0x71 cases 0x50 to 0x55 (docs/charts/npc-event-text-roll.md).

use super::{
    EventCue, EventVm, TextRoll, TEXT_ROLL_CLOSE, TEXT_ROLL_COLOUR, TEXT_ROLL_OPEN, TEXT_ROLL_RECT,
    TEXT_ROLL_START, TEXT_ROLL_WAIT,
};

/// The first operand of each case.
const OPERAND_OFS: usize = 2;

impl EventVm {
    /// The open text roll.
    pub fn text_roll(&self) -> Option<TextRoll> {
        self.event_signals.lock().unwrap().text_roll
    }

    /// The host's report that the last line has left the screen.
    pub(super) fn end_text_roll_movement(&mut self) {
        self.event_signals.lock().unwrap().text_roll_ended = true;
    }

    /// Run one text roll case. Returns false while case 0x53 has to wait, so
    /// the caller does not advance. With no roll open each other case does
    /// nothing.
    pub(super) fn step_text_roll(&mut self, sub: u8) -> bool {
        let operand = |index: usize| self.getworkofs(OPERAND_OFS + 2 * index, 0);
        let open = self.text_roll();
        let mut started = false;
        let next = match (sub, open) {
            (TEXT_ROLL_OPEN, _) => Some(TextRoll {
                text_id: operand(0) as u16,
                ..TextRoll::default()
            }),
            (TEXT_ROLL_CLOSE, Some(_)) => None,
            (TEXT_ROLL_START, Some(roll)) => {
                // Ignored while the roll already moves, and for a negative value.
                let Ok(seconds) = u32::try_from(operand(0)) else {
                    return true;
                };
                if roll.seconds.is_some() {
                    return true;
                }
                started = true;
                Some(TextRoll {
                    seconds: Some(seconds),
                    ..roll
                })
            }
            (TEXT_ROLL_WAIT, Some(_)) => {
                return self.event_signals.lock().unwrap().text_roll_ended;
            }
            (TEXT_ROLL_RECT, Some(roll)) => Some(TextRoll {
                rect: Some([operand(0), operand(1), operand(2), operand(3)]),
                ..roll
            }),
            (TEXT_ROLL_COLOUR, Some(roll)) => Some(TextRoll {
                argb: Some(operand(0) as u32),
                ..roll
            }),
            _ => return true,
        };
        {
            let mut signals = self.event_signals.lock().unwrap();
            signals.text_roll = next;
            if matches!(sub, TEXT_ROLL_OPEN | TEXT_ROLL_CLOSE) {
                signals.text_roll_ended = false;
            }
        }
        self.cues.push(EventCue::TextRoll {
            roll: next,
            started,
        });
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::opcode_meta::OP_MENU;
    use crate::vm::{StepResult, OP_END};
    use crate::{ActorLookup, TEXT_ROLL_HOLD_KEY};
    use ffxi_dat::event_dat::{EventBlock, ZONE_PLAYER_ACTOR};

    fn vm(event_data: Vec<u8>, references: Vec<u32>) -> EventVm {
        let block = EventBlock {
            actor: ZONE_PLAYER_ACTOR,
            event_ids: vec![7],
            event_offsets: vec![0],
            references,
            event_data,
        };
        EventVm::start_at(&block, 0, 5, vec![])
    }

    /// Steps over the yields. Stops at the end or at a held case.
    fn run(e: &mut EventVm) -> (StepResult, Vec<EventCue>) {
        let mut cues = Vec::new();
        let mut result = StepResult::Waiting;
        for _ in 0..16 {
            result = e.step();
            cues.extend(e.take_cues());
            if result == StepResult::Done {
                break;
            }
        }
        (result, cues)
    }

    #[test]
    fn the_wait_case_holds_until_the_end_report() {
        // Open text 0, start it over 420 s, then wait.
        let data = vec![
            OP_MENU, 0x50, 0x00, 0x80, OP_MENU, 0x52, 0x01, 0x80, OP_MENU, 0x53, OP_END,
        ];
        let mut e = vm(data, vec![0, 420]);
        let (result, cues) = run(&mut e);
        assert_eq!(result, StepResult::Waiting);
        let roll = TextRoll {
            seconds: Some(420),
            ..TextRoll::default()
        };
        assert_eq!(
            cues,
            [
                EventCue::TextRoll {
                    roll: Some(TextRoll::default()),
                    started: false
                },
                EventCue::TextRoll {
                    roll: Some(roll),
                    started: true
                },
            ]
        );
        e.release_action_hold(ActorLookup::ZONE, TEXT_ROLL_HOLD_KEY);
        assert_eq!(run(&mut e).0, StepResult::Done);
    }

    #[test]
    fn the_cases_go_on_with_no_roll_open() {
        let data = vec![
            OP_MENU, 0x53, OP_MENU, 0x51, OP_MENU, 0x52, 0x00, 0x80, OP_END,
        ];
        let mut e = vm(data, vec![420]);
        assert_eq!(run(&mut e), (StepResult::Done, Vec::new()));
    }

    #[test]
    fn the_rectangle_is_kept_and_the_close_case_removes_the_roll() {
        let data = vec![
            OP_MENU, 0x50, 0x00, 0x80, OP_MENU, 0x54, 0x00, 0x80, 0x00, 0x80, 0x00, 0x80, 0x00,
            0x80, OP_MENU, 0x51, OP_END,
        ];
        let mut e = vm(data, vec![0]);
        let (result, cues) = run(&mut e);
        assert_eq!(result, StepResult::Done);
        assert_eq!(
            cues[1],
            EventCue::TextRoll {
                roll: Some(TextRoll {
                    rect: Some([0; 4]),
                    ..TextRoll::default()
                }),
                started: false
            }
        );
        assert_eq!(
            cues[2],
            EventCue::TextRoll {
                roll: None,
                started: false
            }
        );
        assert_eq!(e.text_roll(), None);
    }
}
