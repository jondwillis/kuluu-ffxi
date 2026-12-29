//! The close view of a flowerpot that the Gardening levels show
//! (docs/mog-gardening-reference-observations-implement-ad37-w39-20261216.json).
//!
//! The reference moved to the pot when the pot list opened
//! ([`crate::mog_close_view`] gives the ease). It kept that view
//! through the pot menu, the seed chooser, the seed list and both questions.
//! It restored the room view when the pot list closed. The pose depended on
//! the pot only, not on the player.
//!
//! While a Gardening view level is the snapshot's frame and its pot is drawn,
//! this module owns the operator camera's transform and field of view. The
//! chase camera takes them back on the first frame without such a level.
//! [`crate::mog_view_pose`] hides the player's body while the view draws.

use bevy::prelude::*;

use crate::mog_close_view::{ease_close_view, set_fov, CloseEase, CloseView};
use crate::mog_house::PlacedFurniture;
use crate::mog_view_pose::{add_view_pose, PlayerBody, ShownViewPose};
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_core::view_camera::OperatorCamera;

/// Height of the eye and of the look point above the pot's own position, on
/// the floor or on a table (VA 0x1032EF40).
const LOOK_HEIGHT: f32 = 0.4;
/// How far the eye stands from the look point (VA 0x1032B3AC).
const EYE_DISTANCE: f32 = 1.5;
const FOCAL: f32 = 350.0;

/// The flowerpot the open Gardening frame looks at, by safe and slot.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct MogGardeningView(pub Option<(u8, u8)>);

/// Looks at the chosen flowerpot while a Gardening level is open.
pub struct MogGardeningViewPlugin;

impl Plugin for MogGardeningViewPlugin {
    fn build(&self, app: &mut App) {
        add_view_pose(app);
        app.init_resource::<MogGardeningView>().add_systems(
            Update,
            (
                track_gardening_view,
                place_gardening_camera.in_set(kuluu_render_core::schedule_sets::MogLayoutCameraSet),
                set_gardening_fov.after(crate::camera::apply_view_fov_system),
            )
                .chain(),
        );
    }
}

fn track_gardening_view(
    state: Res<SceneState>,
    mode: Res<kuluu_render_ui::input_mode::InputMode>,
    mut view: ResMut<MogGardeningView>,
) {
    let cursor = match &*mode {
        kuluu_render_ui::input_mode::InputMode::Dialog(cursor) => cursor.cursor as usize,
        _ => 0,
    };
    let pot = state
        .snapshot
        .dialog
        .as_ref()
        .and_then(|dialog| dialog.gardening_pot(cursor));
    if view.0 != pot {
        view.0 = pot;
    }
}

/// The view of a pot drawn at `pot`, a Bevy position. It looks level.
pub fn gardening_close_view(pot: Vec3) -> CloseView {
    CloseView {
        target: pot + Vec3::Y * LOOK_HEIGHT,
        lift: 0.0,
        distance: EYE_DISTANCE,
        focal: FOCAL,
    }
}

fn place_gardening_camera(
    view: Res<MogGardeningView>,
    pots: Query<(&PlacedFurniture, &Transform), Without<OperatorCamera>>,
    time: Res<Time>,
    mut ease: Local<Option<CloseEase>>,
    mut shown: ResMut<ShownViewPose>,
    player: PlayerBody,
    mut cameras: Query<&mut Transform, With<OperatorCamera>>,
) {
    let Some(pot) = viewed_pot(&view, &pots) else {
        *ease = None;
        return;
    };
    let close = gardening_close_view(pot);
    ease_close_view(
        close,
        close,
        time.delta_secs(),
        &mut ease,
        &mut shown,
        &player,
        &mut cameras,
    );
}

fn viewed_pot(
    view: &MogGardeningView,
    pots: &Query<(&PlacedFurniture, &Transform), Without<OperatorCamera>>,
) -> Option<Vec3> {
    let (container, slot) = view.0?;
    pots.iter().find_map(|(furniture, transform)| {
        (furniture.0.container == container && furniture.0.slot == slot)
            .then_some(transform.translation)
    })
}

fn set_gardening_fov(
    view: Res<MogGardeningView>,
    pots: Query<(&PlacedFurniture, &Transform), Without<OperatorCamera>>,
    mut cameras: Query<&mut Projection, With<OperatorCamera>>,
) {
    let Some(close) = viewed_pot(&view, &pots).map(gardening_close_view) else {
        return;
    };
    if close.pose().is_none() {
        return;
    }
    for mut projection in &mut cameras {
        set_fov(&mut projection, close.fov());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_snapshot::{
        DialogState, FurnishingPlacement, GardeningPot, MogHouseMenuLevel, MOG_MENU_NPC_ID,
    };

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .init_resource::<Time>()
            .init_resource::<kuluu_render_ui::input_mode::InputMode>()
            .add_plugins(MogGardeningViewPlugin);
        app
    }

    const POT: GardeningPot = GardeningPot {
        container: 1,
        slot: 3,
        item: 217,
    };

    fn show(app: &mut App, level: Option<MogHouseMenuLevel>) {
        let nums = match level {
            Some(MogHouseMenuLevel::GardeningPotList) => vec![1, 3],
            _ => POT.to_nums().into(),
        };
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog =
            level.map(|level| DialogState {
                npc_id: MOG_MENU_NPC_ID,
                prompt: Some(level.prompt().into()),
                nums,
                ..Default::default()
            });
        // Long enough for the ease to settle.
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs(2));
        app.update();
    }

    /// Opens the pot list from the room view of the reference's camera log and
    /// runs `frames` frames of `seconds`.
    fn opened(frames: u32, seconds: f32) -> Transform {
        let mut app = app();
        let start = Transform::from_xyz(-0.0007, 2.6398, 4.0)
            .looking_at(Vec3::new(-0.0007, 1.14, 0.0), Vec3::Y);
        let camera = app.world_mut().spawn((OperatorCamera, start)).id();
        app.world_mut()
            .spawn((kuluu_render_core::components::IsSelf, Transform::default()));
        app.world_mut()
            .spawn((placed_pot(), Transform::from_xyz(-5.7, 0.0, 6.9)));
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = Some(DialogState {
            npc_id: MOG_MENU_NPC_ID,
            prompt: Some(MogHouseMenuLevel::GardeningPot.prompt().into()),
            nums: POT.to_nums().into(),
            ..Default::default()
        });
        for _ in 0..frames {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f32(seconds));
            app.update();
            // The chase camera writes its own pose again before the view does.
            *app.world_mut().get_mut::<Transform>(camera).unwrap() = start;
        }
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::ZERO);
        app.update();
        *app.world().get::<Transform>(camera).unwrap()
    }

    fn placed_pot() -> PlacedFurniture {
        PlacedFurniture(FurnishingPlacement {
            container: 1,
            slot: 3,
            item: 217,
            floor: 0,
            column: 8,
            level: 0,
            row: 9,
            rotation: 0,
            growth: 0,
            seed: 0,
            mannequin: None,
        })
    }

    #[test]
    fn the_view_opens_at_the_reference_rate() {
        for (updates, eye, target) in [
            (
                1,
                Vec3::new(-1.4239, 1.9679, 4.5231),
                Vec3::new(-1.71, 0.918, 2.07),
            ),
            (
                2,
                Vec3::new(-2.4201, 1.4975, 4.8892),
                Vec3::new(-2.907, 0.7626, 3.519),
            ),
        ] {
            let pose = opened(updates, 1.0 / 30.0);
            assert!(pose.translation.distance(eye) < 2e-3, "{pose:?}");
            let sight = (target - eye).normalize();
            assert!(pose.forward().distance(sight) < 1e-3, "{pose:?}");
        }
    }

    #[test]
    fn the_view_eases_by_time_not_by_frame_count() {
        let thirty = opened(3, 1.0 / 30.0);
        for (frames, seconds) in [(6, 1.0 / 60.0), (12, 1.0 / 120.0), (1, 0.1)] {
            let other = opened(frames, seconds);
            assert!(
                other.translation.distance(thirty.translation) < 1e-3
                    && other.forward().distance(*thirty.forward()) < 1e-3,
                "{frames} {other:?} {thirty:?}"
            );
        }
    }

    /// Two recorded pots and the first one mirrored, in Bevy axes: each eye
    /// stands toward the room origin, from opposite quadrants.
    #[test]
    fn the_eye_stands_toward_the_room_origin() {
        for (pot, eye) in [
            (Vec3::new(-5.7, 0.0, 6.9), Vec3::new(-4.745, 0.4, 5.744)),
            (Vec3::new(-0.9, 0.0, 1.5), Vec3::new(-0.1283, 0.4, 0.2138)),
            (Vec3::new(5.7, 0.0, -6.9), Vec3::new(4.745, 0.4, -5.744)),
        ] {
            let pose = gardening_close_view(pot).pose().expect("a pose");
            assert!(pose.translation.distance(eye) < 2e-3, "{pot} {pose:?}");
            assert!(pose.forward().y.abs() < 1e-5, "level pitch");
        }
    }

    #[test]
    fn a_pot_on_a_table_is_looked_at_from_its_own_height() {
        let pot = Vec3::new(-5.7, 0.8, 6.9);
        let pose = gardening_close_view(pot).pose().expect("a pose");
        assert!((pose.translation.y - 1.2).abs() < 1e-5, "{pose:?}");
    }

    #[test]
    fn the_gardening_levels_look_at_the_pot() {
        let mut app = app();
        let start = Transform::from_xyz(3.0, 2.0, 1.0);
        let camera = app.world_mut().spawn((OperatorCamera, start)).id();
        // The observed pot: DAT (-0.9, 0, -1.5).
        app.world_mut().spawn((
            PlacedFurniture(FurnishingPlacement {
                container: 1,
                slot: 3,
                item: 217,
                floor: 0,
                column: 8,
                level: 0,
                row: 9,
                rotation: 0,
                growth: 0,
                seed: 0,
                mannequin: None,
            }),
            Transform::from_xyz(-0.9, 0.0, 1.5),
        ));
        // Between the pot and the eye. No camera system runs here to show the
        // body again.
        let body = app
            .world_mut()
            .spawn((
                kuluu_render_core::components::IsSelf,
                Transform::from_xyz(-0.5, 0.0, 0.8),
                Visibility::Inherited,
            ))
            .id();
        for level in [None, Some(MogHouseMenuLevel::GardeningSafe)] {
            show(&mut app, level);
            assert_eq!(*app.world().get::<Transform>(camera).unwrap(), start);
            assert_eq!(
                *app.world().get::<Visibility>(body).unwrap(),
                Visibility::Inherited
            );
        }
        for level in [
            MogHouseMenuLevel::GardeningPotList,
            MogHouseMenuLevel::GardeningPot,
            MogHouseMenuLevel::GardeningSeedSafe,
            MogHouseMenuLevel::GardeningSeedList,
            MogHouseMenuLevel::GardeningSowConfirm,
            MogHouseMenuLevel::GardeningEmptyConfirm,
            MogHouseMenuLevel::GardeningCrystalSafe,
            MogHouseMenuLevel::GardeningCrystalList,
            MogHouseMenuLevel::GardeningFeedConfirm,
            MogHouseMenuLevel::GardeningDryConfirm,
            MogHouseMenuLevel::GardeningHarvestConfirm,
        ] {
            *app.world_mut().get_mut::<Visibility>(body).unwrap() = Visibility::Inherited;
            show(&mut app, Some(level));
            assert_eq!(
                *app.world().get::<Visibility>(body).unwrap(),
                Visibility::Hidden,
                "{level:?}"
            );
            let pose = app.world().get::<Transform>(camera).unwrap();
            // The reference eye in DAT axes: (-0.1283, -0.4, -0.2138).
            assert!(
                pose.translation.distance(Vec3::new(-0.1283, 0.4, 0.2138)) < 0.01,
                "{level:?} {pose:?}"
            );
            assert!(pose.forward().y.abs() < 1e-5, "level pitch");
        }
    }
}
