//! A one-system schedule for lamp shadow maps.
//!
//! Bevy runs the whole `Core3d` schedule for each cube face of a shadowed point light.
//! With CPU-built draw lists, only the shadow pass of that schedule applies to a face.
//! GPU-built draw lists also need the preprocess passes, so then the faces stay on `Core3d`.

use bevy::core_pipeline::schedule::RootNonCameraView;
use bevy::core_pipeline::Core3d;
use bevy::ecs::schedule::{InternedScheduleLabel, ScheduleLabel, SingleThreadedExecutor};
use bevy::pbr::{prepare_lights, shared_shadow_pass, LightEntity, EARLY_SHADOW_PASS};
use bevy::prelude::*;
use bevy::render::batching::gpu_preprocessing::GpuPreprocessingSupport;
use bevy::render::{Render, RenderApp, RenderSystems};

/// Runs once for each shadow map that no camera owns.
#[derive(ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash, Default)]
struct LampShadowFace;

/// Draws lamp shadow maps from [`LampShadowFace`] while the CPU builds the draw lists.
pub struct LampShadowSchedulePlugin;

impl Plugin for LampShadowSchedulePlugin {
    fn build(&self, app: &mut App) {
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app
            .add_schedule(lamp_shadow_face_schedule())
            .add_systems(
                Render,
                choose_lamp_shadow_schedule
                    .after(prepare_lights)
                    .in_set(RenderSystems::PrepareViews),
            );
    }
}

/// The late shadow pass is absent because it draws only with occlusion culling, which needs
/// GPU-built draw lists. The executor's final apply submits the pass's command encoder.
fn lamp_shadow_face_schedule() -> Schedule {
    let mut schedule = Schedule::new(LampShadowFace);
    schedule.set_executor(SingleThreadedExecutor::new());
    schedule.add_systems(shared_shadow_pass::<EARLY_SHADOW_PASS>);
    schedule
}

/// `prepare_lights` writes the `Core3d` label again each time a lamp changes, so this runs
/// every frame.
fn choose_lamp_shadow_schedule(
    support: Res<GpuPreprocessingSupport>,
    mut faces: Query<&mut RootNonCameraView, With<LightEntity>>,
) {
    let wanted: InternedScheduleLabel = if support.is_available() {
        Core3d.intern()
    } else {
        LampShadowFace.intern()
    };
    for mut face in &mut faces {
        if face.0 != wanted {
            face.0 = wanted;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::render::batching::gpu_preprocessing::GpuPreprocessingMode;

    fn label_after(mode: GpuPreprocessingMode, start: InternedScheduleLabel) -> [bool; 2] {
        let mut app = App::new();
        app.insert_resource(GpuPreprocessingSupport {
            max_supported_mode: mode,
        })
        .add_systems(Update, choose_lamp_shadow_schedule);
        let light_entity = app.world_mut().spawn_empty().id();
        let face = app
            .world_mut()
            .spawn((
                RootNonCameraView(start),
                LightEntity::Point {
                    light_entity,
                    face_index: 0,
                },
            ))
            .id();
        app.update();
        let label = app.world().get::<RootNonCameraView>(face).unwrap().0;
        [label == LampShadowFace.intern(), label == Core3d.intern()]
    }

    #[test]
    fn cpu_draw_lists_move_lamp_faces_to_their_own_schedule() {
        let start = Core3d.intern();
        assert_eq!(
            label_after(GpuPreprocessingMode::None, start),
            [true, false]
        );
    }

    #[test]
    fn gpu_draw_lists_keep_lamp_faces_on_core_3d() {
        for start in [Core3d.intern(), LampShadowFace.intern()] {
            for mode in [
                GpuPreprocessingMode::PreprocessingOnly,
                GpuPreprocessingMode::Culling,
            ] {
                assert_eq!(label_after(mode, start), [false, true]);
            }
        }
    }

    #[test]
    fn a_view_that_is_not_a_light_keeps_its_schedule() {
        let mut app = App::new();
        app.insert_resource(GpuPreprocessingSupport {
            max_supported_mode: GpuPreprocessingMode::None,
        })
        .add_systems(Update, choose_lamp_shadow_schedule);
        let view = app
            .world_mut()
            .spawn(RootNonCameraView(Core3d.intern()))
            .id();
        app.update();
        let label = app.world().get::<RootNonCameraView>(view).unwrap().0;
        assert!(label == Core3d.intern());
    }

    #[test]
    fn a_lamp_face_runs_one_system() {
        assert_eq!(lamp_shadow_face_schedule().systems_len(), 1);
    }
}
