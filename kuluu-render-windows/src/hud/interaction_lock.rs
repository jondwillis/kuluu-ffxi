//! The one publisher of the interaction lock edges, and the timer window that
//! closes at the falling edge.
//!
//! The reference locks the player while an event runs, while the freeze or charm
//! flag is set, and at the fishing statuses. Its window broadcaster closes the
//! cast and hold timer windows when the lock ends, not when it starts
//! (docs/runsheets/interaction-lock-triggers-survey-b64a-w51.md). The cast
//! itself goes on.

use bevy::prelude::*;
use kuluu_render_core::snapshot::{EventLog, SceneState};
use kuluu_snapshot::ViewerEvent;

use super::preparation_gauge::{
    PreparationEvent, PreparationGauge, PreparationGaugeInput, PreparationGaugeSet,
    PreparationScope,
};

/// Readers of [`InteractionLock`] run after this set.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct InteractionLockSet;

/// The lock and its edges on this frame.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct InteractionLock {
    pub locked: bool,
    pub started: bool,
    pub ended: bool,
}

pub struct InteractionLockPlugin;

impl Plugin for InteractionLockPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<InteractionLock>()
            .add_message::<PreparationGaugeInput>()
            .add_systems(
                Update,
                (
                    publish_lock.in_set(InteractionLockSet),
                    close_casting_time_at_lock_end
                        .after(InteractionLockSet)
                        .in_set(PreparationGaugeSet::Publish),
                ),
            );
    }
}

fn publish_lock(
    scene: Option<Res<SceneState>>,
    events: Option<Res<EventLog>>,
    mut in_event: Local<bool>,
    mut seen: Local<u64>,
    mut lock: ResMut<InteractionLock>,
) {
    if let Some(events) = events {
        let total = events.pushed_total;
        let first = total.saturating_sub(events.recent.len() as u64);
        for index in (*seen).max(first)..total {
            match events.recent[(index - first) as usize] {
                ViewerEvent::CutsceneStarted { .. } => *in_event = true,
                ViewerEvent::CutsceneEnded | ViewerEvent::ZoneChanged { .. } => *in_event = false,
                _ => {}
            }
        }
        *seen = total;
    }
    let locked = *in_event
        || scene.is_some_and(|scene| {
            let snapshot = &scene.snapshot;
            snapshot.self_server_locked()
                || ffxi_proto::decode::animation::fishing_phase(snapshot.self_server_status)
                    .is_some()
        });
    let next = InteractionLock {
        locked,
        started: locked && !lock.locked,
        ended: !locked && lock.locked,
    };
    lock.set_if_neq(next);
}

fn close_casting_time_at_lock_end(
    lock: Res<InteractionLock>,
    scope: Option<Res<PreparationScope>>,
    gauge: Option<Res<PreparationGauge>>,
    mut inputs: MessageWriter<PreparationGaugeInput>,
) {
    if !lock.ended {
        return;
    }
    let scope = scope.and_then(|scope| scope.0);
    let action = gauge.and_then(|gauge| gauge.sample().action);
    if let (Some(scope), Some(action)) = (scope, action) {
        inputs.write(PreparationGaugeInput {
            scope,
            event: PreparationEvent::End { action },
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::casting_time_pane::{CastingTimePane, CastingTimePanePlugin};
    use crate::hud::preparation_gauge::PreparationGaugePlugin;
    use std::num::NonZeroU32;

    fn panes(app: &mut App) -> usize {
        app.world_mut()
            .query_filtered::<(), With<CastingTimePane>>()
            .iter(app.world())
            .count()
    }

    fn freeze(app: &mut App, frozen: bool) {
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_frozen = frozen;
        app.update();
        app.update();
    }

    #[test]
    fn the_casting_time_pane_stays_through_a_lock_and_closes_when_it_ends() {
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .add_plugins((PreparationGaugePlugin, CastingTimePanePlugin));
        app.world_mut().resource_mut::<PreparationScope>().0 = Some(1);
        app.world_mut().write_message(PreparationGaugeInput {
            scope: 1,
            event: PreparationEvent::Begin {
                action: 1,
                budget: NonZeroU32::new(1200).unwrap(),
            },
        });
        app.update();
        app.update();
        assert_eq!(panes(&mut app), 1);
        freeze(&mut app, true);
        assert_eq!(panes(&mut app), 1);
        freeze(&mut app, false);
        assert_eq!(panes(&mut app), 0);
    }
}
