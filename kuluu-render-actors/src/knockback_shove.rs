//! The knockback shove: what a knockback stage moves its victim by
//! (docs/knockback-event-door-trigger-map-static-research-20261202.md, dwfc.7.7).
//! Positions are FFXI wire space: x/y horizontal, z height.

use bevy::math::Vec3;
use ffxi_dat::scheduler::KnockbackStage;
use ffxi_proto::decode::animation;
use kuluu_render_core::frame_clock::ROUTINE_FPS;

/// One row of the reference level table; velocity is yalms per tick.
struct LevelRow {
    velocity: f32,
    damper: f32,
    timer: f32,
}

const fn row(velocity: f32, damper: f32, timer: f32) -> LevelRow {
    LevelRow {
        velocity,
        damper,
        timer,
    }
}

/// Levels 1..=7 of the table at 0x1035cc60; level 0 shoves nobody.
const LEVEL_ROWS: [LevelRow; 7] = [
    row(1.0 / 12.0, 0.075, 5.0),
    row(1.0 / 6.0, 0.15, 5.0),
    row(1.0 / 6.0, 0.15, 10.0),
    row(1.0 / 6.0, 0.15, 18.0),
    row(1.0 / 6.0, 0.125, 30.0),
    row(1.0 / 6.0, 0.1, 35.0),
    row(1.0 / 6.0, 0.05, 45.0),
];

/// An authored velocity is in yalms per second; a shove tick is one routine frame.
const AUTHORED_VELOCITY_SCALE: f32 = 1.0 / ROUTINE_FPS;
/// An authored timer of zero runs one tick.
const AUTHORED_ZERO_TIMER: f32 = 1.0;
/// The shove ends when its squared speed falls under this (0x1032f83c).
const END_SPEED_SQUARED: f32 = 9.0e-6;
/// A pull does not step to within this distance of its source.
const PULL_FLOOR_YALMS: f32 = 0.9;
/// The reference lock watchdog, so an authored shove that never slows still ends.
const WATCHDOG_TICKS: u32 = 1800;
/// Float slack on a whole tick, so a 60 Hz frame delta a hair short still ticks.
const TICK_SLACK: f32 = 1.0e-3;

/// Whether a knockback moves an actor of this server status. A rider, an angler and a defeated
/// actor stay where they are.
pub fn status_moves(status: u8) -> bool {
    const UNNAMED_FISHING: std::ops::RangeInclusive<u8> = 51..=53;
    !(animation::is_defeated(status)
        || animation::is_mounted(status)
        || animation::fishing_phase(status).is_some()
        || UNNAMED_FISHING.contains(&status))
}

/// Whether the knock-down and stand-up clips play on an actor of this server status. The name of
/// status 7 is unknown.
pub fn status_plays_clips(status: u8) -> bool {
    matches!(
        status,
        animation::NONE
            | animation::ATTACK
            | 7
            | animation::HEALING
            | animation::SIT
            | animation::RANGED
            | animation::SITCHAIR_FIRST..=animation::SITCHAIR_LAST
    )
}

/// One shove in flight: constant velocity for the timer, then a geometric ease-out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KnockbackShove {
    velocity: Vec3,
    damper: f32,
    timer: f32,
    source: Vec3,
    /// The signed speed was negative: the victim moves toward the source.
    pull: bool,
    /// Elapsed time not yet spent as a whole tick.
    carry: f32,
    ticks: u32,
}

impl KnockbackShove {
    /// The shove of a knockback stage on `victim`. `stage` picks the authored
    /// values or the level row and may reverse the direction. `None` when the level
    /// shoves nobody or the two positions give no direction.
    pub fn new(
        stage: Option<KnockbackStage>,
        level: u8,
        source: Vec3,
        victim: Vec3,
    ) -> Option<Self> {
        let (speed, damper, timer) = match stage.and_then(|s| s.authored) {
            Some(authored) => (
                authored.velocity * AUTHORED_VELOCITY_SCALE,
                authored.damper,
                if authored.timer == 0.0 {
                    AUTHORED_ZERO_TIMER
                } else {
                    authored.timer
                },
            ),
            None => {
                let row = LEVEL_ROWS.get(usize::from(level).checked_sub(1)?)?;
                (row.velocity, row.damper, row.timer)
            }
        };
        let speed = if stage.is_some_and(|s| s.reverse) {
            -speed
        } else {
            speed
        };
        let direction = (victim - source).try_normalize()?;
        Some(Self {
            velocity: direction * speed,
            damper,
            timer,
            source,
            pull: speed < 0.0,
            carry: 0.0,
            ticks: 0,
        })
    }

    /// Whether the shove still moves and locks its victim.
    pub fn active(&self) -> bool {
        self.ticks == 0
            || (self.velocity.length_squared() >= END_SPEED_SQUARED && self.ticks < WATCHDOG_TICKS)
    }

    /// Whether the constant part of the shove is over and the ease-out runs.
    pub fn timer_ran_out(&self) -> bool {
        self.timer <= 0.0
    }

    /// Runs the whole ticks that `elapsed_ticks` completes and returns their
    /// displacement. The first call always runs one tick. `victim` is the live
    /// position, which only the pull floor reads.
    pub fn step(&mut self, victim: Option<Vec3>, elapsed_ticks: f32) -> Vec3 {
        self.carry += elapsed_ticks;
        if self.ticks == 0 {
            self.carry = self.carry.max(1.0);
        }
        let mut moved = Vec3::ZERO;
        while self.carry >= 1.0 - TICK_SLACK && self.active() {
            self.carry -= 1.0;
            moved += self.tick(victim.map(|at| at + moved));
        }
        moved
    }

    fn tick(&mut self, at: Option<Vec3>) -> Vec3 {
        self.ticks += 1;
        self.timer -= 1.0;
        let blocked = self.pull
            && at.is_some_and(|at| {
                (at + self.velocity - self.source).length_squared()
                    < PULL_FLOOR_YALMS * PULL_FLOOR_YALMS
            });
        let step = if blocked { Vec3::ZERO } else { self.velocity };
        if self.timer <= 0.0 {
            self.velocity -= self.velocity * self.damper;
        }
        step
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffxi_dat::scheduler::AuthoredShove;

    const AHEAD: Vec3 = Vec3::new(10.0, 0.0, 0.0);

    /// Total distance and tick count of a shove stepped one tick at a time.
    fn run(mut shove: KnockbackShove, mut at: Vec3) -> (Vec3, u32) {
        let start = at;
        let mut ticks = 0;
        while shove.active() {
            at += shove.step(Some(at), 1.0);
            ticks += 1;
        }
        (at - start, ticks)
    }

    fn level(level: u8) -> KnockbackShove {
        KnockbackShove::new(None, level, Vec3::ZERO, AHEAD).expect("a shoving level")
    }

    fn authored(velocity: f32, damper: f32, timer: f32, reverse: bool) -> Option<KnockbackStage> {
        Some(KnockbackStage {
            authored: Some(AuthoredShove {
                velocity,
                damper,
                timer,
            }),
            reverse,
        })
    }

    #[test]
    fn level_totals_and_tick_counts_match_the_reference_table() {
        let want = [
            (1.41, 47),
            (1.76, 29),
            (2.59, 34),
            (3.93, 42),
            (6.15, 60),
            (7.31, 73),
            (10.61, 123),
        ];
        for (index, (distance, ticks)) in want.into_iter().enumerate() {
            let number = index as u8 + 1;
            let (moved, ran) = run(level(number), AHEAD);
            assert!(
                (moved.x - distance).abs() < 0.05,
                "level {number}: {moved} yalms, want {distance}"
            );
            assert!(
                ran.abs_diff(ticks) <= 1,
                "level {number}: {ran} ticks, want {ticks}"
            );
        }
    }

    #[test]
    fn level_zero_and_coincident_positions_shove_nobody() {
        assert!(KnockbackShove::new(None, 0, Vec3::ZERO, AHEAD).is_none());
        assert!(KnockbackShove::new(None, 1, AHEAD, AHEAD).is_none());
    }

    #[test]
    fn frame_rate_does_not_change_the_distance() {
        for elapsed in [0.25, 0.4, 2.0, 7.0] {
            let mut shove = level(3);
            let mut moved = Vec3::ZERO;
            while shove.active() {
                moved += shove.step(None, elapsed);
            }
            assert!(
                (moved.x - 2.59).abs() < 0.05,
                "{elapsed} ticks a frame: {moved}"
            );
        }
    }

    #[test]
    fn the_shove_is_inactive_on_the_tick_it_ends() {
        let mut shove = level(1);
        for tick in 1..47 {
            shove.step(None, 1.0);
            assert!(shove.active(), "tick {tick}");
        }
        shove.step(None, 1.0);
        assert!(!shove.active());
        assert_eq!(shove.step(None, 1.0), Vec3::ZERO);
    }

    #[test]
    fn the_direction_is_three_dimensional() {
        let victim = Vec3::new(3.0, 0.0, 4.0);
        let shove = KnockbackShove::new(None, 1, Vec3::ZERO, victim).expect("a shove");
        let (moved, _) = run(shove, victim);
        assert!(
            (moved.z / moved.x - 4.0 / 3.0).abs() < 1e-3,
            "along the source to victim line: {moved}"
        );
        assert!((moved.length() - 1.41).abs() < 0.05, "{moved}");
    }

    #[test]
    fn authored_values_replace_the_level_row() {
        let shove = KnockbackShove::new(authored(6.0, 0.5, 10.0, false), 7, Vec3::ZERO, AHEAD)
            .expect("a shove");
        let (moved, _) = run(shove, AHEAD);
        // 10 ticks at 0.1 yalm, then 0.05 + 0.025 + 0.0125 + 0.00625 + 0.003125.
        assert!((moved.x - 1.096875).abs() < 1e-4, "{moved}");
    }

    #[test]
    fn an_authored_zero_timer_eases_from_the_first_tick() {
        let shove = KnockbackShove::new(authored(6.0, 0.5, 0.0, false), 1, Vec3::ZERO, AHEAD)
            .expect("a shove");
        let (moved, ticks) = run(shove, AHEAD);
        assert!((moved.x - 0.196875).abs() < 1e-4, "{moved}");
        assert_eq!(ticks, 6);
    }

    #[test]
    fn reverse_pulls_and_stops_short_of_the_source() {
        let reverse = Some(KnockbackStage {
            authored: None,
            reverse: true,
        });
        let pull = |victim: Vec3| {
            run(
                KnockbackShove::new(reverse, 7, Vec3::ZERO, victim).expect("a shove"),
                victim,
            )
            .0
        };
        let far = Vec3::new(20.0, 0.0, 0.0);
        assert!((pull(far).x + 10.61).abs() < 0.05, "{}", pull(far));

        let near = Vec3::new(3.0, 0.0, 0.0);
        let end = near + pull(near);
        assert!(
            end.x >= PULL_FLOOR_YALMS && end.x < PULL_FLOOR_YALMS + 1.0 / 6.0,
            "the step into the floor is skipped: {end}"
        );
    }

    #[test]
    fn a_push_from_inside_the_floor_still_moves() {
        let victim = Vec3::new(0.2, 0.0, 0.0);
        let shove = KnockbackShove::new(None, 1, Vec3::ZERO, victim).expect("a shove");
        let (moved, _) = run(shove, victim);
        assert!((moved.x - 1.41).abs() < 0.05, "{moved}");
    }

    #[test]
    fn a_shove_that_never_slows_ends_at_the_watchdog() {
        let shove = KnockbackShove::new(authored(6.0, 0.0, 1.0, false), 1, Vec3::ZERO, AHEAD)
            .expect("a shove");
        assert_eq!(run(shove, AHEAD).1, WATCHDOG_TICKS);
    }
}
