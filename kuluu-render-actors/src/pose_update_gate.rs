//! Config Animation Frame Rate: which rendered frames other actors hold their previous pose.
//!
//! The setting is a policy input. It does not own a second animation clock: the gate only decides
//! whether the pose computed this frame is published or the previous one stays on screen.

use bevy::prelude::*;

#[cfg(not(target_arch = "wasm32"))]
use crate::ffxi_actor_render::FfxiRenderActor;
use kuluu_render_core::config_values::{ConfigFieldValues, ConfigKey};

pub const ANIMATION_FRAME_RATE: ConfigKey = ConfigKey::new("animation_frame_rate");
/// The Misc. 2 page opens the slider on Max.
pub const ANIMATION_FRAME_RATE_INITIAL: u16 = 3;

/// The slider has four positions, 0 (Min) to 3 (Max).
pub const MAX_LEVEL: u16 = 3;

const PHASES: usize = 4;

/// The throttle and the rendered-frame count that selects each actor's skip candidates.
///
/// Throttle 0 updates every frame. Higher throttles make more frames skip candidates.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PoseUpdateGate {
    throttle: u8,
    frame: u32,
}

impl PoseUpdateGate {
    pub fn from_level(level: u16) -> Self {
        Self {
            throttle: (MAX_LEVEL - level.min(MAX_LEVEL)) as u8,
            frame: 0,
        }
    }

    pub fn throttle(&self) -> u8 {
        self.throttle
    }

    pub fn frame(&self) -> u32 {
        self.frame
    }

    fn advance(&mut self) {
        self.frame = self.frame.wrapping_add(1);
    }

    /// Whether `phase` makes this frame a skip candidate.
    fn candidate(&self, phase: u8) -> bool {
        let m = (self.frame % PHASES as u32) as u8;
        match self.throttle {
            0 => false,
            1 => m == phase,
            2 => (m & 1) != (phase & 1),
            _ => m != phase,
        }
    }
}

/// One actor's place in the skip schedule.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ActorPoseSchedule {
    phase: Option<u8>,
    skipped_last: bool,
    published: bool,
    hold: bool,
    published_total: u64,
    held_total: u64,
}

impl ActorPoseSchedule {
    /// Decides this frame. An exempt actor, an actor that never published a pose, and an actor that
    /// skipped the previous frame all update.
    pub fn decide(&mut self, gate: Option<&PoseUpdateGate>, exempt: bool) -> bool {
        let candidate = match (gate, self.phase) {
            (Some(gate), Some(phase)) if !exempt && self.published => gate.candidate(phase),
            _ => false,
        };
        self.hold = candidate && !self.skipped_last;
        self.skipped_last = self.hold;
        if self.hold {
            self.held_total += 1;
        } else {
            self.published = true;
            self.published_total += 1;
        }
        self.hold
    }

    /// Frames that published a pose, and frames that held the previous one.
    pub fn totals(&self) -> (u64, u64) {
        (self.published_total, self.held_total)
    }

    /// Whether this frame's decision holds the previous pose.
    pub fn holds(&self) -> bool {
        self.hold
    }
}

pub(crate) fn apply_animation_frame_rate(
    values: Option<Res<ConfigFieldValues>>,
    mut gate: ResMut<PoseUpdateGate>,
) {
    let level = values.map_or(MAX_LEVEL, |values| {
        values.get_or(ANIMATION_FRAME_RATE, ANIMATION_FRAME_RATE_INITIAL)
    });
    let want = PoseUpdateGate::from_level(level);
    if gate.throttle != want.throttle {
        gate.throttle = want.throttle;
    }
    gate.advance();
}

/// Gives each new actor the least-used of the four phase buckets.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn assign_pose_phases(mut actors: Query<&mut FfxiRenderActor>) {
    let mut counts = [0u32; PHASES];
    let mut unassigned = false;
    for mut actor in &mut actors {
        match actor.bypass_change_detection().pose_schedule.phase {
            Some(phase) => counts[usize::from(phase) % PHASES] += 1,
            None => unassigned = true,
        }
    }
    if !unassigned {
        return;
    }
    for mut actor in &mut actors {
        if actor
            .bypass_change_detection()
            .pose_schedule
            .phase
            .is_some()
        {
            continue;
        }
        let (phase, _) = counts
            .iter()
            .enumerate()
            .min_by_key(|(_, count)| **count)
            .unwrap_or((0, &0));
        counts[phase] += 1;
        actor.pose_schedule.phase = Some(phase as u8);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn updates(level: u16, phase: u8, exempt: bool, frames: u32) -> (u32, bool) {
        let mut gate = PoseUpdateGate::from_level(level);
        let mut schedule = ActorPoseSchedule {
            phase: Some(phase),
            ..Default::default()
        };
        let (mut updated, mut consecutive_skip, mut last_hold) = (0, false, false);
        for _ in 0..frames {
            gate.advance();
            let hold = schedule.decide(Some(&gate), exempt);
            consecutive_skip |= hold && last_hold;
            last_hold = hold;
            updated += u32::from(!hold);
        }
        (updated, consecutive_skip)
    }

    #[test]
    fn levels_update_the_observed_fractions() {
        for phase in 0..4 {
            assert_eq!(updates(3, phase, false, 400).0, 400);
            // The first frame always publishes, so a run can gain one update.
            for (level, want) in [(2, 300), (1, 200), (0, 200)] {
                let got = updates(level, phase, false, 400).0;
                assert!(
                    got.abs_diff(want) <= 1,
                    "level {level} phase {phase}: {got}"
                );
            }
        }
    }

    #[test]
    fn no_two_consecutive_skips() {
        for level in 0..=3 {
            for phase in 0..4 {
                assert!(!updates(level, phase, false, 400).1);
            }
        }
    }

    #[test]
    fn exempt_actor_updates_every_frame() {
        assert_eq!(updates(0, 1, true, 400).0, 400);
    }

    #[test]
    fn setting_change_releases_the_hold() {
        let mut gate = PoseUpdateGate::from_level(0);
        let mut schedule = ActorPoseSchedule {
            phase: Some(0),
            ..Default::default()
        };
        for _ in 0..8 {
            gate.advance();
            schedule.decide(Some(&gate), false);
        }
        gate = PoseUpdateGate {
            frame: gate.frame,
            ..PoseUpdateGate::from_level(3)
        };
        for _ in 0..8 {
            gate.advance();
            assert!(!schedule.decide(Some(&gate), false));
        }
    }

    #[test]
    fn first_frame_always_publishes() {
        let mut gate = PoseUpdateGate::from_level(0);
        gate.frame = 1;
        let mut schedule = ActorPoseSchedule {
            phase: Some(0),
            ..Default::default()
        };
        assert!(!schedule.decide(Some(&gate), false));
    }
}
