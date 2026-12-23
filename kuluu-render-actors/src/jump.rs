//! The `/jump` motion: s2c 0x11E starts one jump on the named character, its own request
//! included (`docs/action-shorthand-observations.json` row /jump).

use bevy::prelude::*;

use crate::ffxi_actor_render::FfxiRenderActor;
use crate::scene::TrackedEntities;

/// Plays the jump on every character s2c 0x11E names.
pub struct JumpPlugin;

impl Plugin for JumpPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            dispatch_jumps
                .after(crate::scene::sync_entities_system)
                .before(crate::ffxi_actor_render::tick_live_ffxi_actors),
        );
    }
}

fn dispatch_jumps(
    events: Res<kuluu_render_core::snapshot::EventLog>,
    tracked: Res<TrackedEntities>,
    mut actors: Query<(&mut FfxiRenderActor, &ChildOf)>,
    mut last_seen: Local<u64>,
) {
    let new_count =
        (events.pushed_total.saturating_sub(*last_seen)).min(events.recent.len() as u64) as usize;
    *last_seen = events.pushed_total;
    for ev in events.recent.iter().rev().take(new_count).rev() {
        let kuluu_snapshot::ViewerEvent::EntityJumped { actor_id } = *ev else {
            continue;
        };
        let Some(&owner) = tracked.by_id.get(&actor_id) else {
            continue;
        };
        for (mut actor, parent) in &mut actors {
            if actor.world_id == actor_id && parent.parent() == owner {
                actor.begin_jump();
            }
        }
    }
}
