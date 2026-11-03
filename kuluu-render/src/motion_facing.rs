use bevy::prelude::Vec2;

/// Motion history for visible facing; it never changes travel direction.
#[derive(Default, Debug, Clone, Copy)]
pub struct MotionFacing {
    previous_position: Option<Vec2>,
    filtered_step: Vec2,
}

impl MotionFacing {
    /// Discards motion from the previous actor, zone, or movement owner.
    pub fn reset(&mut self, position: Vec2) {
        self.previous_position = Some(position);
        self.filtered_step = Vec2::ZERO;
    }

    /// Returns facing in the horizontal position plane, or preserves idle facing with `None`.
    /// Position uses native X/Z axes; yaw zero points along positive X.
    pub fn step(&mut self, position: Vec2, yaw: f32, dt: f32) -> Option<f32> {
        if !dt.is_finite() || dt <= 0.0 {
            return None;
        }
        let previous = self.previous_position.replace(position)?;
        let ticks = dt * 30.0;
        let alpha = 1.0 - 0.765625_f32.powf(ticks);
        let displacement = (position - previous) / ticks;
        self.filtered_step = self.filtered_step.lerp(displacement, alpha);
        if self.filtered_step.length() < 0.01 || self.filtered_step.abs().max_element() <= 0.01 {
            return None;
        }
        let desired = self.filtered_step.y.atan2(self.filtered_step.x);
        let error = (desired - yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
            - std::f32::consts::PI;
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
                    .step(Vec2::from_array(sample.position), yaw, 1.0 / 30.0)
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

    #[test]
    fn reset_drops_the_previous_motion_and_zero_time_consumes_no_position() {
        let mut facing = MotionFacing::default();
        facing.reset(Vec2::ZERO);
        assert!(facing.step(Vec2::Y, 0.0, 1.0 / 30.0).is_some());
        facing.reset(Vec2::Y);
        assert_eq!(facing.step(Vec2::Y, 0.0, 1.0), None);
        assert_eq!(facing.step(Vec2::Y * 2.0, 0.0, 0.0), None);
        assert!(facing.step(Vec2::Y * 2.0, 0.0, 1.0 / 30.0).is_some());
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
