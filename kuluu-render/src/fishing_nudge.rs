//! The idle and nudge motions an angler plays while a hooked fish fights.
//!
//! Observable contract (`docs/fishing-idle-nudge-fsh7-9-paired-survey-131d-w499-20261209.json`):
//! the fight pose is the `fsh7` routine from the fight start. Its first Motion stage loops
//! `fhb?` and its lock outlasts the fight. Two sibling routines, `fsh8` (`fhc?`) and `fsh9`
//! (`fhd?`), each stop the other fight routines when they start. In the reference, no input
//! reaches the client during a fight, yet these routines start by themselves:
//!
//! * at the fight start, a nudge in about 4 of 10 fights (`fsh8` in 3, `fsh9` in 1), with `fsh7`
//!   restored within about 0.1 s;
//! * a later restart of the fight routine, 11.8 to 29.0 s in, in 8 of 10 fights. `fsh7` restarts
//!   in 7 of those 8, and `fsh8` stays until the fight ends in the other.
//!
//! The trial did not isolate a timer constant, so [`FightPlan::roll`] draws the restart time
//! uniformly over the observed span. The plan is client-local state: no packet carries it.

use std::collections::VecDeque;

/// The routine that holds the fight pose.
pub const FIGHT_ROUTINE: [u8; 4] = *b"fsh7";
/// The nudge routines, in the order of the reference's `fhc?` then `fhd?` clips.
pub const NUDGE_ROUTINES: [[u8; 4]; 2] = [*b"fsh8", *b"fsh9"];
/// Every routine that can hold the angler's fight pose. Each one stops the others, and all of
/// them must end when the fight does.
pub const FIGHT_ROUTINES: [[u8; 4]; 3] = [FIGHT_ROUTINE, NUDGE_ROUTINES[0], NUDGE_ROUTINES[1]];

/// Share of fights that open with a nudge (4 of 10 observed).
const START_NUDGE_CHANCE: f32 = 0.4;
/// Share of nudges that are `fsh8` (3 of 4 observed).
const FSH8_SHARE: f32 = 0.75;
/// Seconds the opening nudge runs before `fsh7` is restored (0.0 to 0.1 s observed).
const START_NUDGE_SECS: f32 = 0.1;
/// Share of fights with a later restart (8 of 10 observed).
const RESTART_CHANCE: f32 = 0.8;
/// Observed span of the restart time, seconds after the fight start.
const RESTART_SECS: (f32, f32) = (11.8, 29.0);
/// Share of restarts that are `fsh8` instead of `fsh7` (1 of 8 observed).
const RESTART_FSH8_SHARE: f32 = 0.125;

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
    /// Draws the plan for one fight from the reference's observed rates.
    pub fn roll(draws: &mut Draws) -> Self {
        let mut pending = VecDeque::new();
        if draws.unit() < START_NUDGE_CHANCE {
            let nudge = if draws.unit() < FSH8_SHARE {
                NUDGE_ROUTINES[0]
            } else {
                NUDGE_ROUTINES[1]
            };
            pending.push_back(FightEvent {
                at_secs: 0.0,
                routine: nudge,
            });
            pending.push_back(FightEvent {
                at_secs: START_NUDGE_SECS,
                routine: FIGHT_ROUTINE,
            });
        }
        if draws.unit() < RESTART_CHANCE {
            let (lo, hi) = RESTART_SECS;
            let at_secs = lo + (hi - lo) * draws.unit();
            let routine = if draws.unit() < RESTART_FSH8_SHARE {
                NUDGE_ROUTINES[0]
            } else {
                FIGHT_ROUTINE
            };
            pending.push_back(FightEvent { at_secs, routine });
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
    fn plans_follow_the_observed_rates_and_spans() {
        const FIGHTS: u32 = 4000;
        let (mut opening, mut fsh9, mut restarts) = (0u32, 0u32, 0u32);
        let mut draws = Draws::new(0x1315);
        for _ in 0..FIGHTS {
            let plan = FightPlan::roll(&mut draws);
            let events: Vec<_> = plan.pending().copied().collect();
            let mut times = events.iter().map(|e| e.at_secs);
            assert!(
                times.clone().zip(times.by_ref().skip(1)).all(|(a, b)| a <= b),
                "events in time order: {events:?}"
            );
            if events.first().is_some_and(|e| e.at_secs == 0.0) {
                opening += 1;
                assert_eq!(events[1].routine, FIGHT_ROUTINE, "fsh7 is restored");
                assert_eq!(events[1].at_secs, START_NUDGE_SECS);
                fsh9 += u32::from(events[0].routine == NUDGE_ROUTINES[1]);
            }
            if let Some(restart) = events.iter().find(|e| e.at_secs > START_NUDGE_SECS) {
                restarts += 1;
                assert!((RESTART_SECS.0..=RESTART_SECS.1).contains(&restart.at_secs));
            }
        }
        let share = |n: u32, of: u32| n as f32 / of as f32;
        assert!((share(opening, FIGHTS) - 0.4).abs() < 0.04, "{opening}");
        assert!((share(fsh9, opening) - 0.25).abs() < 0.06, "{fsh9}");
        assert!((share(restarts, FIGHTS) - 0.8).abs() < 0.04, "{restarts}");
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
    fn a_fight_restarts_at_most_once_and_never_before_the_observed_minimum() {
        let mut draws = Draws::new(0x77);
        for _ in 0..2000 {
            let mut plan = FightPlan::roll(&mut draws);
            let (mut clock, mut restarts) = (0.0f32, 0);
            while clock < 60.0 {
                clock += 1.0 / 30.0;
                for routine in plan.advance(1.0 / 30.0) {
                    if clock > START_NUDGE_SECS + 0.05 {
                        assert!(clock >= RESTART_SECS.0, "restart at {clock} ({routine:?})");
                        restarts += 1;
                    }
                }
            }
            assert!(restarts <= 1, "{restarts} restarts");
        }
    }

    #[test]
    fn a_default_plan_is_idle() {
        let mut plan = FightPlan::default();
        assert!(plan.advance(100.0).is_empty());
    }
}
