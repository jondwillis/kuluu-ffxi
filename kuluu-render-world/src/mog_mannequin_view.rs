//! The close view of the mannequin being dressed
//! (docs/mog-house-mannequin-dress-paired-implement-1462-w84-20261223.json).
//!
//! While an Equip level of the Mog House menu is the snapshot's frame, this
//! module owns the operator camera's transform and field of view and raises and
//! turns the mannequin clockwise seen from above. Leaving the levels puts the
//! mannequin back; the Layout view or the chase camera takes the camera back on
//! its next frame.

use bevy::prelude::*;

use kuluu_render_actors::scene::StandingCameraLocator;
use kuluu_render_core::schedule_sets::MogLayoutCameraSet;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_core::view_camera::OperatorCamera;

use crate::mog_close_view::{ease_close_view, set_fov, CloseEase, CloseView};
use crate::mog_house::{PlacedFurniture, PlacedFurnitureSet};
use crate::mog_view_pose::{add_view_pose, PlayerBody, ShownViewPose};

/// Radians a second: the reference turns 3 degrees in each drawn frame (VA 0x101CFC70, constant
/// 0x10338F74), whatever its frame rate, so this is its speed at the baseline 30 frames a second.
const TURN_SPEED: f32 = std::f32::consts::FRAC_PI_2;

/// The heading the view gives a mannequin. It starts at 0, not at the placed facing, and keeps
/// its value while the view is closed. New gear draws the mannequin anew, which starts it at 0
/// again.
#[derive(Component, Debug, Default, Clone, Copy)]
pub(crate) struct TurntableHeading(f32);

// The dress view of `FFXiMain.dll` 30261102_0 VA 0x101D5D30. It looks half way
// up the mannequin, whose height is its skeleton's standing camera point (body
// point 12) at its drawn scale, so each race has its own target and distance.
/// The rise of the eye's direction (VA 0x1032C15C).
const EYE_LIFT: f32 = 0.3;
/// The distance is this factor times the look point's height over the world
/// origin less [`EYE_LIFT`] (VA 0x1033960C); the height is not taken over the
/// mannequin's own floor.
const DISTANCE_PER_HEIGHT: f32 = 2.5;
const FOCAL: f32 = 300.0;
/// The least height over the world origin of the mannequin being dressed (VA
/// 0x101CFC70, constant 0x1032EFA4). It is not taken over the floor, so a
/// mannequin upstairs is not raised. Leaving the view puts it back.
const DRESSED_HEIGHT: f32 = 0.3;

/// The mannequin the view looks at.
#[derive(Resource, Debug, Default)]
struct DressedMannequin(Option<Turning>);

#[derive(Debug, Clone, Copy)]
struct Turning {
    entity: Entity,
    placed: Transform,
}

pub struct MogMannequinViewPlugin;

impl Plugin for MogMannequinViewPlugin {
    fn build(&self, app: &mut App) {
        add_view_pose(app);
        app.init_resource::<DressedMannequin>().add_systems(
            Update,
            (
                turn_mannequin,
                place_mannequin_camera.in_set(MogLayoutCameraSet),
                set_mannequin_fov.after(crate::camera::apply_view_fov_system),
            )
                .chain()
                .after(PlacedFurnitureSet),
        );
    }
}

/// The view of a mannequin whose feet are at `feet`, a Bevy position, and
/// whose standing camera point is `rise` above them.
pub fn mannequin_close_view(feet: Vec3, rise: f32) -> CloseView {
    let target = feet + Vec3::Y * (rise * 0.5);
    CloseView {
        target,
        lift: EYE_LIFT,
        distance: DISTANCE_PER_HEIGHT * (target.y - EYE_LIFT),
        focal: FOCAL,
    }
}

/// Where the view holds a mannequin that was placed at `placed`.
fn raised(placed: Vec3) -> Vec3 {
    placed.with_y(placed.y.max(DRESSED_HEIGHT))
}

/// `placed`, raised and turned to `heading`.
fn turned(placed: Transform, heading: f32) -> Transform {
    Transform {
        translation: raised(placed.translation),
        rotation: crate::transport::native_model_transform(Vec3::ZERO, heading).rotation,
        ..placed
    }
}

fn turn_mannequin(
    state: Res<SceneState>,
    time: Res<Time>,
    mut dressed: ResMut<DressedMannequin>,
    mut drawn: Query<(
        Entity,
        &PlacedFurniture,
        &mut Transform,
        &mut TurntableHeading,
    )>,
) {
    let target = state
        .snapshot
        .dialog
        .as_ref()
        .and_then(|dialog| dialog.mannequin_frame())
        .and_then(|frame| {
            drawn
                .iter()
                .find(|(_, placed, ..)| {
                    (placed.0.container, placed.0.slot) == (frame.container, frame.slot)
                })
                .map(|(entity, ..)| entity)
        });
    if let Some(old) = dressed.0.filter(|old| Some(old.entity) != target) {
        if let Ok((_, _, mut transform, _)) = drawn.get_mut(old.entity) {
            *transform = old.placed;
        }
        dressed.0 = None;
    }
    let Some(entity) = target else {
        return;
    };
    let Ok((_, _, mut transform, mut heading)) = drawn.get_mut(entity) else {
        return;
    };
    let turning = *dressed.0.get_or_insert(Turning {
        entity,
        placed: *transform,
    });
    *transform = turned(turning.placed, heading.0);
    heading.0 = (heading.0 + TURN_SPEED * time.delta_secs()) % std::f32::consts::TAU;
}

/// The open view, once the mannequin's model has given its height.
fn viewed(dressed: &DressedMannequin, models: &Query<&StandingCameraLocator>) -> Option<CloseView> {
    let turning = dressed.0?;
    let rise = models.get(turning.entity).ok()?.rise?;
    Some(mannequin_close_view(
        raised(turning.placed.translation),
        rise,
    ))
}

/// The goal of the view's first reference frame: the mannequin where it was
/// placed, before the view raised it, as the reference's camera log of three
/// openings shows.
fn viewed_at_opening(
    dressed: &DressedMannequin,
    models: &Query<&StandingCameraLocator>,
) -> Option<CloseView> {
    let turning = dressed.0?;
    let rise = models.get(turning.entity).ok()?.rise?;
    Some(mannequin_close_view(turning.placed.translation, rise))
}

fn place_mannequin_camera(
    dressed: Res<DressedMannequin>,
    models: Query<&StandingCameraLocator>,
    time: Res<Time>,
    mut ease: Local<Option<CloseEase>>,
    mut shown: ResMut<ShownViewPose>,
    player: PlayerBody,
    mut cameras: Query<&mut Transform, With<OperatorCamera>>,
) {
    let (Some(close), Some(opening)) = (
        viewed(&dressed, &models),
        viewed_at_opening(&dressed, &models),
    ) else {
        *ease = None;
        return;
    };
    ease_close_view(
        opening,
        close,
        time.delta_secs(),
        &mut ease,
        &mut shown,
        &player,
        &mut cameras,
    );
}

fn set_mannequin_fov(
    dressed: Res<DressedMannequin>,
    models: Query<&StandingCameraLocator>,
    mut cameras: Query<&mut Projection, With<OperatorCamera>>,
) {
    let Some(close) = viewed(&dressed, &models) else {
        return;
    };
    for mut projection in &mut cameras {
        set_fov(&mut projection, close.fov());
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

    /// The Hume male standing camera point at the mannequin's scale.
    const HUME_MALE_RISE: f32 = 1.81 * 0.95;

    /// The recorded mannequin, at guest (-3.3, 0, -6.6): the reference looked
    /// at (-3.3, -1.16, -6.6) from (-2.34, -1.247, -4.679).
    #[test]
    fn the_eye_stands_toward_the_room_origin() {
        let feet = raised(Vec3::new(-3.3, 0.0, 6.6));
        let close = mannequin_close_view(feet, HUME_MALE_RISE);
        assert!(
            close.target.distance(Vec3::new(-3.3, 1.16, 6.6)) < 2e-3,
            "{close:?}"
        );
        let pose = close.pose().expect("a pose");
        assert!(
            pose.translation.distance(Vec3::new(-2.34, 1.247, 4.679)) < 5e-3,
            "{pose:?}"
        );
        assert!(
            pose.forward()
                .distance((close.target - pose.translation).normalize())
                < 1e-5
        );
    }

    /// The reference's look heights of three races on the ground floor.
    #[test]
    fn each_measured_race_is_looked_at_as_high_as_the_reference_did() {
        for (rise, height) in [
            (HUME_MALE_RISE, 1.160),
            (1.0 * 0.82, 0.710),
            (2.3 * 0.92, 1.358),
        ] {
            let close = mannequin_close_view(raised(Vec3::ZERO), rise);
            assert!((close.target.y - height).abs() < 1e-3, "{close:?}");
        }
    }

    #[test]
    fn only_a_mannequin_below_the_dressed_height_is_raised() {
        assert_eq!(raised(Vec3::new(1.0, 0.0, 2.0)).y, DRESSED_HEIGHT);
        assert_eq!(raised(Vec3::new(1.0, 3.0, 2.0)).y, 3.0);
    }

    #[test]
    fn a_taller_mannequin_is_looked_at_higher_and_from_farther() {
        let feet = Vec3::new(3.0, DRESSED_HEIGHT, -4.0);
        let (short, tall) = (
            mannequin_close_view(feet, 1.0),
            mannequin_close_view(feet, 2.3),
        );
        assert!(tall.target.y > short.target.y);
        assert!(tall.distance > short.distance);
        let eye = tall.pose().expect("a pose").translation;
        assert!(eye.x < feet.x && eye.z > feet.z, "{eye}");
    }

    /// The first two updates of a dress view in the reference's camera log,
    /// from the Layout view's pose: only the first heads for the mannequin
    /// before its raise.
    #[test]
    fn the_view_opens_at_the_reference_rows() {
        let frame = 1.0 / 30.0;
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .init_resource::<Time>()
            .add_plugins(MogMannequinViewPlugin);
        let placed = Transform::from_xyz(-3.3, 0.0, 6.6);
        app.world_mut().spawn((
            PlacedFurniture(mannequin()),
            placed,
            StandingCameraLocator {
                rise: Some(HUME_MALE_RISE),
            },
        ));
        let layout = Transform::from_xyz(-3.3, 7.2984, 5.1489)
            .looking_at(Vec3::new(-3.3, 0.3, 5.0), Vec3::Y);
        let camera = app.world_mut().spawn((OperatorCamera, layout)).id();
        app.world_mut()
            .resource_mut::<ShownViewPose>()
            .show(crate::mog_view_pose::ViewPose {
                eye: layout.translation,
                target: Vec3::new(-3.3, 0.3, 5.0),
            });
        let frame_nums = MannequinFrame {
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
            nums: frame_nums.to_nums(),
            ..Default::default()
        });
        for (eye, target) in [
            (
                Vec3::new(-3.1124, 5.3839, 5.2090),
                Vec3::new(-3.3, 0.4679, 5.48),
            ),
            (
                Vec3::new(-2.8806, 4.1428, 5.0501),
                Vec3::new(-3.3, 0.6755, 5.816),
            ),
        ] {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f32(frame));
            app.update();
            let pose = *app.world().get::<Transform>(camera).unwrap();
            assert!(pose.translation.distance(eye) < 5e-3, "{pose:?}");
            let sight = (target - eye).normalize();
            assert!(pose.forward().distance(sight) < 2e-3, "{pose:?}");
        }
    }

    #[test]
    fn the_view_turns_the_mannequin_from_heading_0_and_puts_it_back() {
        const FRAME: f32 = 1.0 / 30.0;
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .init_resource::<Time>()
            .add_plugins(MogMannequinViewPlugin);
        // Placed a quarter turn away from the heading that the view starts at.
        let placed =
            crate::transport::native_model_transform(Vec3::ZERO, std::f32::consts::FRAC_PI_2);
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
        let open = Some(DialogState {
            npc_id: MOG_MENU_NPC_ID,
            prompt: Some(MogHouseMenuLevel::MannequinEquip.prompt().into()),
            nums: frame.to_nums(),
            ..Default::default()
        });
        let mut step = |dialog: &Option<DialogState>| {
            app.world_mut().resource_mut::<SceneState>().snapshot.dialog = dialog.clone();
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f32(FRAME));
            app.update();
            *app.world().get::<Transform>(entity).unwrap()
        };
        // Clockwise seen from above.
        let faces = |shown: Transform, degrees: f32| {
            let expected = Quat::from_rotation_y(-degrees.to_radians()) * Vec3::X;
            let facing = shown.transform_point(Vec3::X) - shown.translation;
            assert!(facing.distance(expected) < 1e-3, "{degrees}: {facing:?}");
        };

        let first = step(&open);
        assert_eq!(first.translation.y, DRESSED_HEIGHT);
        faces(first, 0.0);
        faces(step(&open), 3.0);
        for _ in 0..28 {
            step(&open);
        }
        faces(step(&open), 90.0);

        assert_eq!(step(&None), placed);
        faces(step(&open), 93.0);
    }
}
