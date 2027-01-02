//! Applies the targets that input paths ask for.

use bevy::prelude::*;
#[cfg(not(target_arch = "wasm32"))]
use kuluu_render_core::audio_state::{SfxEvent, SystemSfxTable};
use kuluu_render_core::lock_on::{has_main_target, suppresses_retarget, LockOn};
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_core::target_request::{TargetAssignQueue, TargetAssignSet};
use kuluu_render_core::target_state::Target;

/// The apply step of [`TargetAssignQueue`]. A target selection owner adds this plugin and orders
/// [`TargetAssignSet`] among its own stages. The browser viewer has no such owner and adds it
/// directly.
pub struct TargetAssignPlugin;

impl Plugin for TargetAssignPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<TargetAssignQueue>()
            .add_systems(Update, apply_target_assign_system.in_set(TargetAssignSet));
    }
}

pub(crate) fn apply_target_assign_system(
    mut queue: ResMut<TargetAssignQueue>,
    mut target: ResMut<Target>,
    scene: Res<SceneState>,
    lock_on: Option<Res<LockOn>>,
    #[cfg(not(target_arch = "wasm32"))] table: Option<Res<SystemSfxTable>>,
    #[cfg(not(target_arch = "wasm32"))] mut sfx: Option<ResMut<Messages<SfxEvent>>>,
) {
    if queue.0.is_empty() {
        return;
    }
    let engaged = matches!(
        scene.snapshot.current_goal,
        Some(kuluu_snapshot::ReactorGoal::Engaged { .. })
    );
    let has_target = has_main_target(&scene.snapshot, target.id);
    let pinned = lock_on.as_deref().map_or(engaged && has_target, |lock| {
        suppresses_retarget(engaged, has_target, lock)
    });
    for request in queue.0.drain(..) {
        if request.engage_lock && pinned {
            continue;
        }
        #[cfg(not(target_arch = "wasm32"))]
        let before = target.id;
        target.id = request.id;
        #[cfg(not(target_arch = "wasm32"))]
        if let (true, Some(table), Some(sfx)) = (request.cue, table.as_deref(), sfx.as_deref_mut())
        {
            for se_id in table.target_cues(before, target.id, false) {
                sfx.write(SfxEvent::new(se_id));
            }
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use kuluu_render_core::target_request::TargetAssign;

    use super::*;

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<Target>()
            .init_resource::<SceneState>()
            .init_resource::<LockOn>()
            .insert_resource(SystemSfxTable::reference_baseline())
            .add_message::<SfxEvent>()
            .add_plugins(TargetAssignPlugin);
        app
    }

    fn ask(app: &mut App, request: TargetAssign) -> (Option<u32>, usize) {
        app.world_mut()
            .resource_mut::<TargetAssignQueue>()
            .0
            .push(request);
        app.update();
        let cues = app
            .world()
            .resource::<Messages<SfxEvent>>()
            .iter_current_update_messages()
            .count();
        (app.world().resource::<Target>().id, cues)
    }

    #[test]
    fn a_request_applies_once_and_sounds_only_when_it_asks() {
        let mut app = app();
        assert_eq!(ask(&mut app, TargetAssign::silent(Some(5))), (Some(5), 0));
        app.world_mut().resource_mut::<Target>().id = None;
        app.update();
        assert_eq!(app.world().resource::<Target>().id, None);
        let audible = TargetAssign {
            cue: true,
            ..TargetAssign::silent(Some(6))
        };
        assert_eq!(ask(&mut app, audible), (Some(6), 1));
    }

    #[test]
    fn a_lock_refuses_only_the_requests_that_respect_it() {
        let mut app = app();
        app.world_mut().resource_mut::<Target>().id = Some(5);
        app.world_mut().resource_mut::<LockOn>().target_id = Some(5);
        let clear = TargetAssign::silent(None);
        assert_eq!(ask(&mut app, clear.with_engage_lock()).0, Some(5));
        assert_eq!(ask(&mut app, clear).0, None);
    }
}
