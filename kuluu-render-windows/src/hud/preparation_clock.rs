//! Preparation clock steps, one per engine update.
//!
//! The original preparation gauge consumes one step per engine update, sized
//! by the four-sample frame mean, in 1/60 s ticks, that also drives actor
//! motion: a steady 30 FPS gives two units per update
//! (docs/preparation-clock-october-samples.json). When the capped
//! [`SharedMotionClock`] publishes, its `stored_delta` is that mean and each
//! new publication becomes one [`PreparationEvent::Step`]. Without a
//! publisher, [`FrameMean`] applies the same rule to the frame time.

use bevy::prelude::*;

use super::preparation_gauge::{
    PreparationEvent, PreparationGaugeInput, PreparationGaugeSet, PreparationScope,
};
use super::preparation_lifecycle::PreparationLifecycleSet;
use kuluu_render_core::motion_clock::{ActorMotionSystems, SharedMotionClock};

/// Forwards motion clock publications to the gauge.
pub struct PreparationClockPlugin;

impl Plugin for PreparationClockPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ClockCursor>()
            .add_message::<PreparationGaugeInput>()
            .add_systems(
                Update,
                publish
                    .in_set(PreparationGaugeSet::Publish)
                    .after(ActorMotionSystems::PrepareClock)
                    // A start received this update keeps its full budget until
                    // the next update, as the original's first active sample did.
                    .before(PreparationLifecycleSet),
            );
    }
}

#[derive(Resource, Default)]
struct ClockCursor {
    scope: Option<u64>,
    last: Option<u64>,
    frames: FrameMean,
}

/// The original rule over frame intervals: the truncated mean of the last
/// four intervals in 1/60 s ticks, at least one tick and at most twenty.
/// The original read a whole-millisecond timer, so a capped 30 FPS frame
/// measured 34 or 35 ms; each interval rounds up to a whole millisecond to
/// keep that frame at two ticks rather than just under.
#[derive(Debug, Default, Clone, Copy)]
struct FrameMean {
    samples: [f32; 4],
    index: usize,
    updates: u64,
}

impl FrameMean {
    /// Records one update's interval and returns its ordinal and mean.
    fn push(&mut self, interval_secs: f32) -> (u64, f32) {
        self.index = (self.index + 1) % self.samples.len();
        let millis = (interval_secs * 1000.0).ceil();
        self.samples[self.index] = (millis * 0.06).clamp(0.0, 20.0);
        self.updates += 1;
        let mean = self.samples.iter().sum::<f32>() * 0.25;
        (self.updates, mean.trunc().clamp(1.0, 20.0))
    }
}

impl ClockCursor {
    /// The step for publication `sequence` with mean `stored_delta`, if it is
    /// new in this scope. The first publication in a scope only primes it.
    fn step(&mut self, scope: Option<u64>, sequence: u64, stored_delta: f32) -> Option<i32> {
        if self.scope != scope {
            self.scope = scope;
            self.last = scope.map(|_| sequence);
            return None;
        }
        scope?;
        if self.last.is_some_and(|last| sequence <= last) {
            return None;
        }
        self.last = Some(sequence);
        Some((stored_delta.trunc() as i32).max(1))
    }
}

fn publish(
    scope: Option<Res<PreparationScope>>,
    clock: Option<Res<SharedMotionClock>>,
    time: Option<Res<Time<Real>>>,
    mut cursor: ResMut<ClockCursor>,
    mut inputs: MessageWriter<PreparationGaugeInput>,
) {
    let scope = scope.and_then(|scope| scope.0);
    let (ordinal, mean) = match clock.and_then(|clock| clock.publication()) {
        Some(publication) => (publication.sequence, publication.frame.stored_delta),
        None => match time {
            Some(time) => cursor.frames.push(time.delta_secs()),
            None => return,
        },
    };
    if let (Some(scope), Some(factor)) = (scope, cursor.step(scope, ordinal, mean)) {
        inputs.write(PreparationGaugeInput {
            scope,
            event: PreparationEvent::Step { ordinal, factor },
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_new_publication_steps_once_after_priming() {
        let mut cursor = ClockCursor::default();
        assert_eq!(
            cursor.step(Some(1), 10, 2.0),
            None,
            "first publication primes"
        );
        assert_eq!(cursor.step(Some(1), 10, 2.0), None, "a repeat never steps");
        assert_eq!(cursor.step(Some(1), 11, 2.0), Some(2));
        assert_eq!(cursor.step(Some(1), 12, 3.7), Some(3));
        assert_eq!(
            cursor.step(Some(1), 11, 2.0),
            None,
            "a regression never steps"
        );
    }

    #[test]
    fn the_frame_mean_follows_the_last_four_intervals() {
        let mut frames = FrameMean::default();
        let thirty = 1.0 / 30.0;
        let means: Vec<f32> = (0..5).map(|_| frames.push(thirty).1).collect();
        // The ring starts empty, so the first updates count at least one tick.
        assert_eq!(means, vec![1.0, 1.0, 1.0, 2.0, 2.0]);
        assert_eq!(
            frames.push(1.0).1,
            6.0,
            "one long frame counts at most twenty"
        );
        assert_eq!(frames.updates, 6);
    }

    #[test]
    fn a_new_scope_primes_again_and_no_scope_never_steps() {
        let mut cursor = ClockCursor::default();
        cursor.step(Some(1), 10, 2.0);
        assert_eq!(cursor.step(Some(2), 11, 2.0), None);
        assert_eq!(cursor.step(Some(2), 12, 2.0), Some(2));
        assert_eq!(cursor.step(None, 13, 2.0), None);
        assert_eq!(cursor.step(None, 14, 2.0), None);
    }
}
