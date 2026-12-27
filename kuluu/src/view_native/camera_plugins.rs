//! The native camera policies: which systems move the operator camera, the
//! [`CameraSet`] stage each belongs to, and the cleanup on leaving the game.
//! The shared view state and the chase and first-person placement are the
//! viewer's `CameraViewPlugin` and `CameraPresentationPlugin`.
//!
//! The camera transition stays in the viewer core's ordered chain, and the
//! self render position seed stays with the movement systems.

use bevy::app::PluginGroupBuilder;
use bevy::prelude::*;
use kuluu_render::camera::CameraSet;

use super::{camera_collision, collision_bvh, input, AppPhase};

/// The camera policies over the viewer's presentation. Disable a member to omit
/// or replace it.
pub struct CameraPolicyPlugins;

impl PluginGroup for CameraPolicyPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>()
            .add(kuluu_render::first_person_aim::FirstPersonAimPlugin)
            .add(kuluu_render::lock_target_anchor::LockTargetAnchorPlugin)
            .add(CameraIntentPlugin)
            .add(camera_collision::CameraTerrainFramePlugin)
            .add(CameraCollisionPlugin)
            .add(CutsceneCameraPlugin)
            .add(CameraFinalViewPlugin)
            .add(CameraCleanupPlugin)
    }
}

/// Turns the player's camera input into the chase rig's angles before any view
/// is placed from them.
pub struct CameraIntentPlugin;

impl Plugin for CameraIntentPlugin {
    fn build(&self, app: &mut App) {
        app.configure_sets(
            Update,
            kuluu_render::first_person_aim::FirstPersonAimSet.in_set(CameraSet::Intent),
        )
        .add_systems(
            Update,
            input::camera_polish_system
                .in_set(CameraSet::Intent)
                .after(kuluu_render::lock_target_anchor::LockTargetAnchorSet)
                .after(kuluu_render::npc_presentation_motion::NpcPresentationMotionSet::Apply)
                .before(kuluu_render::first_person_aim::FirstPersonAimSet)
                .before(kuluu_render::chase_camera_system)
                .before(kuluu_render::firstperson_camera_system)
                .run_if(in_state(AppPhase::InGame))
                .run_if(kuluu_render::cutscene::player_camera_allowed),
        );
    }
}

/// Resolves the free camera against zone collision, and draws its debug view.
pub struct CameraCollisionPlugin;

impl Plugin for CameraCollisionPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            camera_collision::resolve_camera
                .in_set(CameraSet::Solve)
                .after(collision_bvh::ZoneCollisionBvhSystems::Rebuild)
                .after(kuluu_render::camera::camera_transition_system)
                // The chase follows the event's placement of the player, not the server pose.
                .after(kuluu_render::cutscene_self_placement::hold_cutscene_self_placement)
                // An event's camera seat lands before the chase resumes from it.
                .after(kuluu_render::cutscene::apply_cutscene_camera_seats)
                .before(kuluu_render::nameplate_billboard::update_nameplate_billboards_system)
                .before(kuluu_render::near_camera_fade::NearCameraFadeSet)
                // Scene map framing and the Mog views replace the free camera's pose.
                .before(kuluu_render::scene_map_camera::frame_scene_map_camera)
                .before(kuluu_render::mog_layout_view::MogLayoutCameraSet)
                .run_if(in_state(AppPhase::InGame)),
        )
        .add_systems(
            Update,
            camera_collision::draw_camera_collision_debug
                .after(camera_collision::resolve_camera)
                .run_if(in_state(AppPhase::InGame)),
        );
    }
}

/// Plays an event's camera route. The route runs before the collision solve: a
/// locked route writes the camera and `resolve_camera` stays off it, and an
/// unlocked route only seeds its free step through `CutsceneCameraOverride`.
/// The route's focal is written after the zoom's, so it is the fov that draws.
pub struct CutsceneCameraPlugin;

impl Plugin for CutsceneCameraPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            kuluu_render::cutscene_camera::advance_cutscene_camera_task
                .in_set(CameraSet::Solve)
                .before(camera_collision::resolve_camera)
                .after(kuluu_render::camera::camera_transition_system)
                .after(kuluu_render::camera::apply_view_fov_system)
                .after(kuluu_render::cutscene_self_placement::hold_cutscene_self_placement)
                .before(kuluu_render::near_camera_fade::NearCameraFadeSet)
                .run_if(in_state(AppPhase::InGame)),
        );
    }
}

/// Places the Layout and Gardening views' pose writers after the chase,
/// collision and cutscene writers.
pub struct CameraFinalViewPlugin;

impl Plugin for CameraFinalViewPlugin {
    fn build(&self, app: &mut App) {
        app.configure_sets(
            Update,
            kuluu_render::mog_layout_view::MogLayoutCameraSet
                .in_set(CameraSet::FinalView)
                .after(kuluu_render::cutscene_camera::advance_cutscene_camera_task)
                .before(kuluu_render::nameplate_billboard::update_nameplate_billboards_system),
        );
    }
}

/// Drops the camera's follow state on leaving the game.
pub struct CameraCleanupPlugin;

impl Plugin for CameraCleanupPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            OnExit(AppPhase::InGame),
            kuluu_render::camera::reset_camera_follow,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::schedule::ScheduleLabel;

    /// Systems in `schedule` whose name ends with `name`.
    fn count(app: &mut App, schedule: impl ScheduleLabel, name: &str) -> usize {
        app.world_mut().schedule_scope(schedule, |world, schedule| {
            schedule.initialize(world).unwrap();
            schedule
                .systems()
                .unwrap()
                .filter(|(_, system)| system.name().as_string().ends_with(name))
                .count()
        })
    }

    const SYSTEMS: [&str; 4] = [
        "camera_polish_system",
        "resolve_camera",
        "draw_camera_collision_debug",
        "advance_cutscene_camera_task",
    ];

    #[test]
    fn each_camera_system_is_registered_once_by_its_member() {
        let mut app = App::new();
        app.add_plugins(CameraPolicyPlugins);
        for name in SYSTEMS {
            assert_eq!(count(&mut app, Update, name), 1, "{name}");
        }
        assert_eq!(
            count(&mut app, OnExit(AppPhase::InGame), "reset_camera_follow"),
            1
        );

        let mut app = App::new();
        app.add_plugins(
            CameraPolicyPlugins
                .build()
                .disable::<CameraCollisionPlugin>(),
        );
        assert_eq!(count(&mut app, Update, "resolve_camera"), 0);
        assert_eq!(count(&mut app, Update, "draw_camera_collision_debug"), 0);
        assert_eq!(count(&mut app, Update, "camera_polish_system"), 1);
        assert_eq!(count(&mut app, Update, "advance_cutscene_camera_task"), 1);
    }

    #[derive(Resource, Default)]
    struct Ran(Vec<CameraSet>);

    /// The stages run in the order the sets state. The probes are added last
    /// stage first, so registration order cannot satisfy it.
    #[test]
    fn intent_precedes_follow_and_solve_precedes_the_final_view() {
        fn probe(set: CameraSet) -> impl FnMut(ResMut<Ran>) {
            move |mut ran: ResMut<Ran>| ran.0.push(set)
        }
        let mut app = App::new();
        kuluu_render::camera::configure_camera_sets(&mut app);
        app.init_resource::<Ran>();
        for set in [
            CameraSet::FinalView,
            CameraSet::Solve,
            CameraSet::Follow,
            CameraSet::Intent,
        ] {
            app.add_systems(Update, probe(set).in_set(set));
        }
        app.update();
        let ran = &app.world().resource::<Ran>().0;
        let at = |set: CameraSet| ran.iter().position(|s| *s == set).unwrap();
        assert!(at(CameraSet::Intent) < at(CameraSet::Follow), "{ran:?}");
        assert!(at(CameraSet::Solve) < at(CameraSet::FinalView), "{ran:?}");
    }
}
