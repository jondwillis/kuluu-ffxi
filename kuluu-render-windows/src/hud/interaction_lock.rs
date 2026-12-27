//! The one publisher of the interaction lock and its edges.
//!
//! The reference locks the player while an event runs, while the freeze or charm
//! flag is set, and at the fishing statuses
//! (docs/runsheets/interaction-lock-triggers-survey-b64a-w51.md).

use bevy::prelude::*;
use kuluu_render_core::snapshot::{EventLog, SceneState};
use kuluu_snapshot::ViewerEvent;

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
            .add_systems(Update, publish_lock.in_set(InteractionLockSet));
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
