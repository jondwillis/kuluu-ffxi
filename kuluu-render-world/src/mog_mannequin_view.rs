//! The close view of the mannequin being dressed
//! (docs/mog-house-mannequin-dress-paired-implement-1462-w84-20261223.json).
//!
//! While an Equip level of the Mog House menu is the snapshot's frame, this
//! module owns the operator camera's transform and turns the mannequin. The
//! reference turned it at a steady rate, clockwise seen from above, and started
//! again from the same facing when the gear changed.
//! Leaving the levels puts the mannequin's facing back; the chase camera takes
//! the transform back on its next frame.

use bevy::prelude::*;

use kuluu_render_core::schedule_sets::MogLayoutCameraSet;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_core::view_camera::OperatorCamera;

use crate::mog_house::{PlacedFurniture, PlacedFurnitureSet};

/// Seconds for one turn: the best phase fit over 40 reference frames.
const TURN_SECONDS: f32 = 8.16;

/// The turn the mannequin has already made when the view opens: 225 degrees,
/// from reference captures at known delays after the Equip key.
const OPENING_TURN: f32 = 0.625;

/// The eye's pose against the mannequin, solved from the head, feet and far
/// wall heights in a 1280x720 reference frame of a Hume mannequin at the chase
/// camera's field of view. Other races were not observed.
const EYE_HEIGHT: f32 = 1.79;
const EYE_BEHIND: f32 = 2.22;
const EYE_PITCH: f32 = 0.341;

/// The mannequin the view looks at.
#[derive(Resource, Debug, Default)]
struct DressedMannequin(Option<Turning>);

#[derive(Debug, Clone, Copy)]
struct Turning {
    entity: Entity,
    placed: Transform,
    started: f32,
}

pub struct MogMannequinViewPlugin;

impl Plugin for MogMannequinViewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DressedMannequin>().add_systems(
            Update,
            (
                turn_mannequin,
                place_mannequin_camera.in_set(MogLayoutCameraSet),
            )
                .chain()
                .after(PlacedFurnitureSet),
        );
    }
}

/// The pose that looks at the back of a mannequin placed at `placed`.
pub fn mannequin_camera_pose(placed: &Transform) -> Transform {
    // A DAT actor faces its local +X.
    let facing = placed.transform_point(Vec3::X) - placed.translation;
    let facing = facing.reject_from(Vec3::Y).normalize_or(Vec3::X);
    let eye = placed.translation - facing * EYE_BEHIND + Vec3::Y * EYE_HEIGHT;
    let look = facing * EYE_PITCH.cos() - Vec3::Y * EYE_PITCH.sin();
    Transform::from_translation(eye).looking_to(look, Vec3::Y)
}

/// `placed` turned by `seconds` of the reference's turntable.
fn turned(placed: Transform, seconds: f32) -> Transform {
    let angle = -std::f32::consts::TAU * (seconds / TURN_SECONDS + OPENING_TURN).fract();
    Transform {
        rotation: Quat::from_rotation_y(angle) * placed.rotation,
        ..placed
    }
}

fn turn_mannequin(
    state: Res<SceneState>,
    time: Res<Time>,
    mut dressed: ResMut<DressedMannequin>,
    mut drawn: Query<(Entity, &PlacedFurniture, &mut Transform)>,
) {
    let target = state
        .snapshot
        .dialog
        .as_ref()
        .and_then(|dialog| dialog.mannequin_frame())
        .and_then(|frame| {
            drawn
                .iter()
                .find(|(_, placed, _)| {
                    (placed.0.container, placed.0.slot) == (frame.container, frame.slot)
                })
                .map(|(entity, ..)| entity)
        });
    let now = time.elapsed_secs();
    if let Some(old) = dressed.0.filter(|old| Some(old.entity) != target) {
        if let Ok((_, _, mut transform)) = drawn.get_mut(old.entity) {
            *transform = old.placed;
        }
        dressed.0 = None;
    }
    let Some(entity) = target else {
        return;
    };
    let Ok((_, _, mut transform)) = drawn.get_mut(entity) else {
        return;
    };
    let turning = *dressed.0.get_or_insert(Turning {
        entity,
        placed: *transform,
        started: now,
    });
    *transform = turned(turning.placed, now - turning.started);
}

fn place_mannequin_camera(
    dressed: Res<DressedMannequin>,
    mut cameras: Query<&mut Transform, With<OperatorCamera>>,
) {
    let Some(turning) = dressed.0 else {
        return;
    };
    let pose = mannequin_camera_pose(&turning.placed);
    for mut transform in &mut cameras {
        transform.translation = pose.translation;
        transform.rotation = pose.rotation;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_snapshot::{DialogState, MannequinFrame, MogHouseMenuLevel, MOG_MENU_NPC_ID};

    fn mannequin() -> kuluu_snapshot::FurnishingPlacement {
        kuluu_snapshot::FurnishingPlacement {
            container: 1,
            slot: 11,
            item: 256,
            floor: 0,
            column: 4,
            level: 0,
            row: 8,
            rotation: 2,
            growth: 0,
            seed: 0,
            mannequin: None,
        }
    }

    /// Rotation 2 faces the reference's mannequin west, so the eye stands east
    /// of it.
    #[test]
    fn the_eye_stands_behind_the_placed_facing() {
        let placed = crate::transport::native_model_transform(
            Vec3::new(-3.3, 0.0, -2.1),
            std::f32::consts::PI,
        );
        let pose = mannequin_camera_pose(&placed);
        assert!((pose.translation.x - (placed.translation.x + EYE_BEHIND)).abs() < 1e-4);
        assert!((pose.translation.z - placed.translation.z).abs() < 1e-4);
        assert!((pose.translation.y - EYE_HEIGHT).abs() < 1e-4);
        assert!(pose.forward().x < 0.0 && pose.forward().y < 0.0);
    }

    #[test]
    fn the_view_turns_the_mannequin_and_puts_it_back() {
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .init_resource::<Time>()
            .add_plugins(MogMannequinViewPlugin);
        let placed = crate::transport::native_model_transform(Vec3::ZERO, 0.0);
        let entity = app
            .world_mut()
            .spawn((PlacedFurniture(mannequin()), placed))
            .id();
        let frame = MannequinFrame {
            container: 1,
            slot: 11,
            item: 256,
            focus: None,
            worn: [None; 8],
            rows: Vec::new(),
        };
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = Some(DialogState {
            npc_id: MOG_MENU_NPC_ID,
            prompt: Some(MogHouseMenuLevel::MannequinEquip.prompt().into()),
            nums: frame.to_nums(),
            ..Default::default()
        });
        app.update();
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(TURN_SECONDS / 4.0));
        app.update();
        let turned = *app.world().get::<Transform>(entity).unwrap();
        let facing = |t: &Transform| t.transform_point(Vec3::X) - t.translation;
        // A quarter turn past the opening one, clockwise seen from above.
        let angle = (225.0_f32 + 90.0).to_radians();
        let expected = Quat::from_rotation_y(-angle) * Vec3::X;
        assert!(facing(&turned).distance(expected) < 1e-4, "{turned:?}");

        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = None;
        app.update();
        assert_eq!(*app.world().get::<Transform>(entity).unwrap(), placed);
    }
}
