//! Requests from input paths that have already chosen the next target.
//!
//! The target selection owner inserts [`TargetAssignQueue`] and applies it in [`TargetAssignSet`],
//! in the frame of the input. Without an owner there is no queue, and a request has no effect.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::target_state::Target;

/// The step that applies the queue. Every system that asks for a target runs before it, and the
/// ChangeTarget dispatch runs after it.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TargetAssignSet;

/// The server's retarget (s2c 0x058). The host orders it after every local selection step and
/// before the ChangeTarget dispatch, so the server's target is the one left at the end of the
/// frame (docs/charts/targeting-server-retarget-same-frame.md).
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ServerRetargetSet;

/// One chosen target, or no target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TargetAssign {
    pub id: Option<u32>,
    /// Play the target set or change cue.
    pub cue: bool,
    /// Refuse the request while an engage or a lock-on pins the target.
    pub engage_lock: bool,
}

impl TargetAssign {
    /// A request with no cue that an engage or a lock-on does not refuse.
    pub const fn silent(id: Option<u32>) -> Self {
        Self {
            id,
            cue: false,
            engage_lock: false,
        }
    }

    pub const fn with_engage_lock(self) -> Self {
        Self {
            engage_lock: true,
            ..self
        }
    }
}

/// The requests of this frame, in input order.
#[derive(Resource, Debug, Default)]
pub struct TargetAssignQueue(pub Vec<TargetAssign>);

/// Asks the target selection owner for a target.
#[derive(SystemParam)]
pub struct TargetAssigner<'w> {
    queue: Option<ResMut<'w, TargetAssignQueue>>,
}

impl TargetAssigner<'_> {
    pub fn assign(&mut self, request: TargetAssign) {
        if let Some(queue) = self.queue.as_deref_mut() {
            queue.0.push(request);
        }
    }

    /// A copy of the target with this frame's requests in it, so a macro's `<t>` line reads the
    /// pick of the line before it. A request that the engage lock can refuse is left out.
    pub fn draft(&self, target: &Target) -> Target {
        let asked = self
            .queue
            .as_deref()
            .and_then(|queue| queue.0.iter().rev().find(|request| !request.engage_lock));
        Target {
            id: asked.map_or(target.id, |request| request.id),
        }
    }

    /// Asks silently for the target of an edited [`Self::draft`]. An unmoved draft asks for nothing.
    pub fn commit(&mut self, target: &Target, draft: &Target) {
        if self.draft(target).id != draft.id {
            self.assign(TargetAssign::silent(draft.id));
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;

    use super::*;

    #[test]
    fn a_draft_reads_the_requests_of_its_frame() {
        let mut world = World::new();
        world.init_resource::<TargetAssignQueue>();
        world.insert_resource(Target { id: Some(1) });
        world
            .run_system_once(|mut assigner: TargetAssigner, target: Res<Target>| {
                assigner.assign(TargetAssign::silent(None).with_engage_lock());
                assert_eq!(assigner.draft(&target).id, Some(1));
                assigner.commit(&target, &Target { id: Some(1) });
                assigner.commit(&target, &Target { id: Some(2) });
                assert_eq!(assigner.draft(&target).id, Some(2));
                assigner.commit(&target, &Target { id: Some(2) });
            })
            .unwrap();
        assert_eq!(
            world.resource::<TargetAssignQueue>().0,
            [
                TargetAssign::silent(None).with_engage_lock(),
                TargetAssign::silent(Some(2)),
            ]
        );
    }

    #[test]
    fn without_an_owner_a_request_has_no_effect() {
        let mut world = World::new();
        world.insert_resource(Target { id: Some(1) });
        world
            .run_system_once(|mut assigner: TargetAssigner, target: Res<Target>| {
                assigner.assign(TargetAssign::silent(Some(2)));
                assigner.commit(&target, &Target { id: Some(3) });
                assert_eq!(assigner.draft(&target).id, Some(1));
            })
            .unwrap();
        assert_eq!(world.resource::<Target>().id, Some(1));
    }
}
