//! The `/jump` motion. A `/jump` starts the player's own hop at once, and s2c 0x11E starts one on
//! the character it names (`docs/jump-hop-start-static-read-implement-084c-w825-20261227.json`).

use std::collections::HashMap;

use bevy::prelude::*;

use crate::ffxi_actor_render::FfxiRenderActor;
use crate::scene::TrackedEntities;

/// How long a hop refuses another start on the same character: 32 units at 60 per second.
/// The server's answer to the player's own `/jump` normally lands inside it.
const HOP_GUARD_SECS: f32 = 32.0 / 60.0;

/// When each character last started a hop, in seconds of app time.
#[derive(Default)]
struct HopGuard(HashMap<u32, f32>);

impl HopGuard {
    /// Whether a start for `actor_id` at `now` plays. A refused start is dropped, not queued.
    fn admit(&mut self, actor_id: u32, now: f32) -> bool {
        self.0.retain(|_, start| now - *start <= HOP_GUARD_SECS);
        if self.0.contains_key(&actor_id) {
            return false;
        }
        self.0.insert(actor_id, now);
        true
    }
}

/// Plays the jump on every character an `EntityJumped` event names.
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
    time: Res<Time>,
    mut actors: Query<(&mut FfxiRenderActor, &ChildOf)>,
    mut last_seen: Local<u64>,
    mut guard: Local<HopGuard>,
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
        if !guard.admit(actor_id, time.elapsed_secs()) {
            continue;
        }
        for (mut actor, parent) in &mut actors {
            if actor.world_id == actor_id && parent.parent() == owner {
                actor.begin_jump();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_echo_does_not_start_a_second_hop() {
        let mut guard = HopGuard::default();
        assert!(guard.admit(7, 10.0));
        assert!(!guard.admit(7, 10.3), "the echo of the same /jump");
        assert!(guard.admit(8, 10.3), "another character hops on its own");
        assert!(
            !guard.admit(7, 10.5),
            "a refused start does not extend the guard"
        );
        assert!(guard.admit(7, 10.6), "a later /jump hops again");
    }
}
