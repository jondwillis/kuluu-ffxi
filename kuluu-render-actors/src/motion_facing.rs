use bevy::prelude::Vec2;

/// Motion history for visible facing; it never changes travel direction.
///
/// The model is fitted to per-frame reference traces of free runs, releases and wall contact
/// (the `testdata/motion_facing_*.json` fixtures). The filtered step is the displacement of one
/// reference frame, low-passed with the observed factor 0.765625 per frame. Facing turns toward its
/// angle by the same fraction. Other frame lengths scale both to [`REFERENCE_FRAME_SECONDS`].
/// Wall contact makes the resolved position alternate between a penetrating step and an ejection.
/// When the filtered step then points against the requested travel, facing aims at the request instead,
/// so a head-on push holds its heading and an oblique slide keeps turning toward the wall tangent.
/// When the body is blocked, as in a concave corner, the filtered step decays below the guard.
/// If travel is still requested, facing then takes the request's direction at once; without one it holds.
#[derive(Default, Debug, Clone, Copy)]
pub struct MotionFacing {
    previous_position: Option<Vec2>,
    filtered_step: Vec2,
    previously_requested: bool,
}

/// A displacement below this, in yalms per reference frame, counts as a blocked body.
const BLOCKED_STEP: f32 = 0.001;

/// The paced length of one reference world frame at its 30 fps setting.
/// The pinned reference's frame pacer (FFXiMain 0x10012b7b) waits until a frame spans two sixtieths.
/// Its traced frames last 34 ms and never 33, so a 5.0 yalm/s run steps 0.170 a frame (kuluu-next-0cy.33).
/// The filter factor and the 0.01 guard count these frames, so a 1/30 s frame is 0.98 of one.
pub const REFERENCE_FRAME_SECONDS: f32 = 0.034;

impl MotionFacing {
    /// Discards motion from the previous actor, zone, or movement owner.
    pub fn reset(&mut self, position: Vec2) {
        self.previous_position = Some(position);
        self.filtered_step = Vec2::ZERO;
        self.previously_requested = false;
    }

    /// Returns facing in the horizontal position plane, or preserves idle facing with `None`.
    /// Position uses native X/Z axes; yaw zero points along positive X.
    /// `requested` is this frame's travel before terrain resolution, in the same axes; only its
    /// direction is used, and zero means no travel was requested.
    pub fn step(&mut self, position: Vec2, requested: Vec2, yaw: f32, dt: f32) -> Option<f32> {
        if !dt.is_finite() || dt <= 0.0 {
            return None;
        }
        let previous = self.previous_position.replace(position)?;
        let frames = dt / REFERENCE_FRAME_SECONDS;
        let alpha = 1.0 - 0.765625_f32.powf(frames);
        let displacement = (position - previous) / frames;
        self.filtered_step = self.filtered_step.lerp(displacement, alpha);
        let requesting = requested != Vec2::ZERO;
        let continued_request = requesting && self.previously_requested;
        self.previously_requested = requesting;
        let aim = if self.filtered_step.dot(requested) < 0.0 {
            requested
        } else if self.filtered_step.length() < 0.01
            || self.filtered_step.abs().max_element() <= 0.01
        {
            // The reference samples once per 30 Hz frame, and a new request has moved the body by then.
            // A faster Kuluu frame can see the request before its first step, so only a request held
            // from the previous frame over a still body counts as blocked.
            let blocked = continued_request && displacement.length() < BLOCKED_STEP;
            return blocked.then(|| requested.y.atan2(requested.x));
        } else {
            self.filtered_step
        };
        let desired = aim.y.atan2(aim.x);
        // An exact half turn wraps to +pi, the sign the reference turns in the head-on push
        // release of docs/parity-scorecard/movement.json.
        let mut error = (desired - yaw).rem_euclid(std::f32::consts::TAU);
        if error > std::f32::consts::PI {
            error -= std::f32::consts::TAU;
        }
        Some(yaw + error * alpha)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(serde::Deserialize)]
    struct Trial {
        source: String,
        samples: Vec<Sample>,
    }

    #[derive(serde::Deserialize)]
    struct Sample {
        position: [f32; 2],
        heading: f32,
    }

    #[test]
    fn full_reference_traces_match_motion_and_release() {
        let trials: Vec<Trial> =
            serde_json::from_str(include_str!("testdata/motion_facing_reference.json")).unwrap();
        for trial in trials {
            let mut facing = MotionFacing::default();
            let mut yaw = trial.samples[0].heading;
            facing.reset(Vec2::from_array(trial.samples[0].position));
            for (frame, sample) in trial.samples.iter().enumerate().skip(1) {
                yaw = facing
                    .step(
                        Vec2::from_array(sample.position),
                        Vec2::ZERO,
                        yaw,
                        REFERENCE_FRAME_SECONDS,
                    )
                    .unwrap_or(yaw);
                assert!(
                    (yaw - sample.heading).abs() < 0.00005,
                    "{} frame {frame}: {yaw} vs {}",
                    trial.source,
                    sample.heading
                );
            }
        }
    }

    #[derive(serde::Deserialize)]
    struct ContactTrial {
        source: String,
        samples: Vec<ContactSample>,
    }

    #[derive(serde::Deserialize)]
    struct ContactSample {
        position: [f32; 2],
        requested: [f32; 2],
        heading: f32,
    }

    /// Per-frame reference traces with the requested travel recorded beside the resolved position:
    /// a head-on push that alternates between two contact points, its release, and oblique slides.
    #[test]
    fn wall_contact_traces_hold_head_on_and_turn_through_the_slide() {
        let trials: Vec<ContactTrial> =
            serde_json::from_str(include_str!("testdata/motion_facing_wall_contact.json")).unwrap();
        for trial in trials {
            let mut facing = MotionFacing::default();
            let mut yaw = trial.samples[0].heading;
            facing.reset(Vec2::from_array(trial.samples[0].position));
            for (frame, sample) in trial.samples.iter().enumerate().skip(1) {
                yaw = facing
                    .step(
                        Vec2::from_array(sample.position),
                        Vec2::from_array(sample.requested),
                        yaw,
                        REFERENCE_FRAME_SECONDS,
                    )
                    .unwrap_or(yaw);
                assert!(
                    (yaw - sample.heading).abs() < 0.0005,
                    "{} frame {frame}: {yaw} vs {}",
                    trial.source,
                    sample.heading
                );
            }
        }
    }

    #[derive(serde::Deserialize)]
    struct PositionTrial {
        source: String,
        samples: Vec<[f32; 3]>,
    }

    /// Per-frame reference runs at the same Port San d'Oria walls whose observer did not record the
    /// requested step: a head-on push, an oblique slide and free runs in seven directions.
    /// A key was held from the first step to the release, so the request is the last full run step
    /// that does not reverse the previous request, and zero once the position stops.
    /// The largest error is the start of each run and the guard frames of the quad6 release.
    #[test]
    fn held_key_traces_match_with_the_run_step_as_the_request() {
        let trials: Vec<PositionTrial> =
            serde_json::from_str(include_str!("testdata/motion_facing_free_and_contact.json"))
                .unwrap();
        for trial in trials {
            let mut facing = MotionFacing::default();
            let [x, z, mut yaw] = trial.samples[0];
            let mut previous = Vec2::new(x, z);
            facing.reset(previous);
            let mut requested = Vec2::ZERO;
            for (frame, &[x, z, heading]) in trial.samples.iter().enumerate().skip(1) {
                let position = Vec2::new(x, z);
                let step = position - previous;
                previous = position;
                requested = if step == Vec2::ZERO {
                    Vec2::ZERO
                } else if requested.dot(step) < 0.0
                    || (step.length() < 0.165 && requested != Vec2::ZERO)
                {
                    requested
                } else {
                    step
                };
                yaw = facing
                    .step(position, requested, yaw, REFERENCE_FRAME_SECONDS)
                    .unwrap_or(yaw);
                let error = (yaw - heading + std::f32::consts::PI)
                    .rem_euclid(std::f32::consts::TAU)
                    - std::f32::consts::PI;
                assert!(
                    error.abs() < 0.008,
                    "{} frame {frame}: {yaw} vs {heading}",
                    trial.source
                );
            }
        }
    }

    #[test]
    fn a_blocked_request_takes_the_request_direction_and_a_release_holds() {
        let mut facing = MotionFacing::default();
        facing.reset(Vec2::ZERO);
        let request = Vec2::new(0.06, 0.16);
        let mut yaw = -1.5;
        // One slide step along +y, then the body is stuck while the key stays down.
        yaw = facing
            .step(Vec2::Y * 0.16, request, yaw, 1.0 / 30.0)
            .unwrap_or(yaw);
        let mut frames = 0;
        while facing.step(Vec2::Y * 0.16, request, yaw, 1.0 / 30.0)
            != Some(request.y.atan2(request.x))
        {
            frames += 1;
            assert!(frames < 20, "the filtered step never fell below the guard");
        }
        assert!(frames > 0, "the turn waits until the filtered step decays");
        yaw = request.y.atan2(request.x);
        assert_eq!(
            facing.step(Vec2::Y * 0.16, Vec2::ZERO, yaw, 1.0 / 30.0),
            None
        );
    }

    #[test]
    fn a_new_request_before_its_first_step_does_not_snap_the_body() {
        let mut facing = MotionFacing::default();
        facing.reset(Vec2::ZERO);
        // A 240 Hz frame sees the request one frame before the interpolated body moves.
        assert_eq!(facing.step(Vec2::ZERO, -Vec2::X, 0.0, 1.0 / 240.0), None);
        let yaw = facing.step(-Vec2::X * 0.02, -Vec2::X, 0.0, 1.0 / 240.0);
        assert!(yaw.is_none_or(|yaw| yaw.abs() < 0.5), "{yaw:?}");
    }

    #[test]
    fn head_on_ejection_keeps_facing_the_requested_travel() {
        let mut facing = MotionFacing::default();
        facing.reset(Vec2::ZERO);
        let mut yaw = 0.0;
        for frame in 1..=60 {
            let x = if frame % 2 == 0 { 0.0 } else { 0.17 };
            yaw = facing
                .step(Vec2::new(x, 0.0), Vec2::X * 0.17, yaw, 1.0 / 30.0)
                .unwrap_or(yaw);
            assert_eq!(yaw, 0.0, "frame {frame}");
        }
        // Without a request the same backward filtered step turns the body, as on release.
        assert!(facing
            .step(Vec2::ZERO, Vec2::ZERO, yaw, 1.0 / 30.0)
            .is_some());
    }

    #[test]
    fn reset_drops_the_previous_motion_and_zero_time_consumes_no_position() {
        let mut facing = MotionFacing::default();
        facing.reset(Vec2::ZERO);
        assert!(facing.step(Vec2::Y, Vec2::ZERO, 0.0, 1.0 / 30.0).is_some());
        facing.reset(Vec2::Y);
        assert_eq!(facing.step(Vec2::Y, Vec2::ZERO, 0.0, 1.0), None);
        assert_eq!(facing.step(Vec2::Y * 2.0, Vec2::ZERO, 0.0, 0.0), None);
        assert!(facing
            .step(Vec2::Y * 2.0, Vec2::ZERO, 0.0, 1.0 / 30.0)
            .is_some());
    }

    #[test]
    fn constant_motion_has_comparable_response_across_frame_rates() {
        let run = |hz: u32| {
            let mut facing = MotionFacing::default();
            facing.reset(Vec2::ZERO);
            let mut yaw = 0.0;
            for frame in 1..=hz {
                yaw = facing
                    .step(
                        Vec2::Y * (5.0 * frame as f32 / hz as f32),
                        Vec2::Y,
                        yaw,
                        1.0 / hz as f32,
                    )
                    .unwrap_or(yaw);
            }
            yaw
        };
        assert!((run(30) - run(120)).abs() < 0.001);
    }
}
