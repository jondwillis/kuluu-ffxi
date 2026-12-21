//! The nudge motions an angler plays as a hooked fish starts to fight.
//!
//! Observable contract (`docs/fishing-idle-nudge-fsh7-9-paired-survey-131d-w499-20261209.json`):
//! the fight pose is the `fsh7` routine from the fight start. Its first Motion stage loops
//! `fhb?` and its lock outlasts the fight. Two sibling routines, `fsh8` (`fhc?`) and `fsh9`
//! (`fhd?`), each stop the other fight routines when they start. In the reference, no input
//! reaches the client during a fight, yet in 4 of 10 fights a second routine starts within
//! 0.1 s of the fight start:
//!
//! * `fsh8` (2 fights) or `fsh9` (1 fight) first, with `fsh7` restored within 0.1 s;
//! * `fsh7` first, then `fsh8` at 0.1 s, which holds until the fight ends (1 fight).
//!
//! The reference does not restart a fight routine later in the fight. The w499 "mid-fight
//! restarts" carry a continuous `loops_completed` (8 to 21, one loop per 1.37 s from the fight
//! start). They are the first sample of a new motion-trace read, which reports every live
//! layer as a start. Kuluu shows the same artifact at the same read spacing
//! (`docs/fishing-idle-nudge-fsh7-9-retrial-survey-131d-w510-20261209.json`).
//!
//! The plan is client-local state: no packet carries it.

use std::collections::VecDeque;

/// The routine that holds the fight pose.
pub const FIGHT_ROUTINE: [u8; 4] = *b"fsh7";
/// The nudge routines, in the order of the reference's `fhc?` then `fhd?` clips.
pub const NUDGE_ROUTINES: [[u8; 4]; 2] = [*b"fsh8", *b"fsh9"];
/// Every routine that can hold the angler's fight pose. Each one stops the others, and all of
/// them must end when the fight does.
pub const FIGHT_ROUTINES: [[u8; 4]; 3] = [FIGHT_ROUTINE, NUDGE_ROUTINES[0], NUDGE_ROUTINES[1]];

/// Seconds between the two opening routines (0.0 to 0.1 s observed).
const OPENING_SECS: f32 = 0.1;

/// The fight openings and their shares of fights (out of 10 observed). Each entry lists the
/// routines started after the fight routine, with their start times.
const OPENINGS: [(f32, &[FightEvent]); 3] = [
    (
        0.2,
        &[
            FightEvent {
                at_secs: 0.0,
                routine: NUDGE_ROUTINES[0],
            },
            FightEvent {
                at_secs: OPENING_SECS,
                routine: FIGHT_ROUTINE,
            },
        ],
    ),
    (
        0.1,
        &[
            FightEvent {
                at_secs: 0.0,
                routine: NUDGE_ROUTINES[1],
            },
            FightEvent {
                at_secs: OPENING_SECS,
                routine: FIGHT_ROUTINE,
            },
        ],
    ),
    (
        0.1,
        &[FightEvent {
            at_secs: OPENING_SECS,
            routine: NUDGE_ROUTINES[0],
        }],
    ),
];

/// A routine to start a number of seconds into the fight.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FightEvent {
    pub at_secs: f32,
    pub routine: [u8; 4],
}

/// The routines one fight starts after its opening `fsh7`, in time order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FightPlan {
    elapsed: f32,
    pending: VecDeque<FightEvent>,
}

/// A small deterministic generator, so a fight's plan is reproducible from its seed.
#[derive(Debug, Clone, Copy)]
pub struct Draws(u64);

impl Draws {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    /// The next value in `[0, 1)` (splitmix64).
    pub fn unit(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        ((z >> 40) as f32) / (1u64 << 24) as f32
    }
}

impl FightPlan {
    /// Draws the opening for one fight from the reference's observed rates.
    pub fn roll(draws: &mut Draws) -> Self {
        let mut roll = draws.unit();
        let mut pending = VecDeque::new();
        for (share, events) in OPENINGS {
            if roll < share {
                pending.extend(events.iter().copied());
                break;
            }
            roll -= share;
        }
        Self {
            elapsed: 0.0,
            pending,
        }
    }

    /// Advances the fight clock and returns the routines now due, oldest first.
    pub fn advance(&mut self, dt_secs: f32) -> Vec<[u8; 4]> {
        self.elapsed += dt_secs;
        let mut due = Vec::new();
        while self
            .pending
            .front()
            .is_some_and(|e| e.at_secs <= self.elapsed)
        {
            due.extend(self.pending.pop_front().map(|e| e.routine));
        }
        due
    }

    pub fn pending(&self) -> impl Iterator<Item = &FightEvent> {
        self.pending.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fight_routines_are_fsh7_to_fsh9() {
        assert_eq!(FIGHT_ROUTINE, *b"fsh7");
        assert_eq!(NUDGE_ROUTINES, [*b"fsh8", *b"fsh9"]);
    }

    #[test]
    fn draws_stay_in_the_unit_interval_and_repeat_per_seed() {
        let mut a = Draws::new(7);
        let mut b = Draws::new(7);
        for _ in 0..1000 {
            let v = a.unit();
            assert!((0.0..1.0).contains(&v));
            assert_eq!(v, b.unit());
        }
    }

    #[test]
    fn plans_follow_the_observed_opening_rates() {
        const FIGHTS: u32 = 4000;
        let (mut restored, mut fsh9, mut held, mut none) = (0u32, 0u32, 0u32, 0u32);
        let mut draws = Draws::new(0x1315);
        for _ in 0..FIGHTS {
            let plan = FightPlan::roll(&mut draws);
            let events: Vec<_> = plan.pending().copied().collect();
            assert!(
                events.iter().all(|e| e.at_secs <= OPENING_SECS),
                "{events:?}"
            );
            match events.as_slice() {
                [] => none += 1,
                [only] => {
                    assert_eq!(only.routine, NUDGE_ROUTINES[0], "fsh8 holds");
                    held += 1;
                }
                [nudge, back] => {
                    assert_eq!(back.routine, FIGHT_ROUTINE, "fsh7 is restored");
                    assert!(nudge.at_secs < back.at_secs);
                    restored += 1;
                    fsh9 += u32::from(nudge.routine == NUDGE_ROUTINES[1]);
                }
                _ => panic!("{events:?}"),
            }
        }
        let share = |n: u32| n as f32 / FIGHTS as f32;
        assert!((share(restored) - 0.3).abs() < 0.03, "{restored}");
        assert!((share(fsh9) - 0.1).abs() < 0.02, "{fsh9}");
        assert!((share(held) - 0.1).abs() < 0.02, "{held}");
        assert!((share(none) - 0.6).abs() < 0.03, "{none}");
    }

    #[test]
    fn the_clock_releases_events_in_order_once() {
        let mut plan = FightPlan {
            elapsed: 0.0,
            pending: VecDeque::from([
                FightEvent {
                    at_secs: 0.0,
                    routine: NUDGE_ROUTINES[1],
                },
                FightEvent {
                    at_secs: 0.1,
                    routine: FIGHT_ROUTINE,
                },
                FightEvent {
                    at_secs: 20.0,
                    routine: FIGHT_ROUTINE,
                },
            ]),
        };
        assert_eq!(plan.advance(0.0), vec![NUDGE_ROUTINES[1]]);
        assert!(plan.advance(0.05).is_empty());
        assert_eq!(plan.advance(0.05), vec![FIGHT_ROUTINE]);
        assert!(plan.advance(19.0).is_empty());
        assert_eq!(plan.advance(1.0), vec![FIGHT_ROUTINE]);
        assert!(plan.advance(60.0).is_empty(), "each event fires once");
    }

    #[test]
    fn no_fight_routine_starts_after_the_opening() {
        let mut draws = Draws::new(0x77);
        for _ in 0..2000 {
            let mut plan = FightPlan::roll(&mut draws);
            let mut clock = 0.0f32;
            while clock < 60.0 {
                clock += 1.0 / 30.0;
                for routine in plan.advance(1.0 / 30.0) {
                    assert!(clock <= OPENING_SECS + 0.05, "{routine:?} at {clock}");
                }
            }
        }
    }

    #[test]
    fn a_default_plan_is_idle() {
        let mut plan = FightPlan::default();
        assert!(plan.advance(100.0).is_empty());
    }
}
