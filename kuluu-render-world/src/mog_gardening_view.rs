//! The fixed view of a flowerpot that the Gardening levels show
//! (docs/mog-gardening-reference-observations-implement-ad37-w39-20261216.json).
//!
//! The reference cut to the pot when the pot list opened. It kept that view
//! through the pot menu, the seed chooser, the seed list and both questions.
//! It restored the room view when the pot list closed. The pose depended on
//! the pot only, not on the player.
//!
//! While a Gardening view level is the snapshot's frame and its pot is drawn,
//! this module owns the operator camera's transform. The chase camera takes it
//! back on the first frame without such a level.

use bevy::prelude::*;

use crate::mog_house::PlacedFurniture;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_core::view_camera::OperatorCamera;

/// Height of the eye and of the look point above the pot. The reference
/// looked level at the pot.
const LOOK_HEIGHT: f32 = 0.4;

/// The eye's offset from the look point in Bevy axes: 1.5 units along the
/// fixed direction (0.514, 0.857) in DAT x and z. Bevy z is DAT -z. One pot
/// position was observed; the direction is taken as fixed for every pot.
const EYE_OFFSET: Vec3 = Vec3::new(0.514 * 1.5, 0.0, -0.857 * 1.5);

/// The flowerpot the open Gardening frame looks at, by safe and slot.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct MogGardeningView(pub Option<(u8, u8)>);

/// Looks at the chosen flowerpot while a Gardening level is open.
pub struct MogGardeningViewPlugin;

impl Plugin for MogGardeningViewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MogGardeningView>().add_systems(
            Update,
            (
                track_gardening_view,
                place_gardening_camera.in_set(kuluu_render_core::schedule_sets::MogLayoutCameraSet),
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

/// The pose that looks at a pot drawn at `pot`, a Bevy floor position.
pub fn gardening_camera_pose(pot: Vec3) -> Transform {
    let target = Vec3::new(pot.x, pot.y + LOOK_HEIGHT, pot.z);
    Transform::from_translation(target + EYE_OFFSET).looking_at(target, Vec3::Y)
}

fn place_gardening_camera(
    view: Res<MogGardeningView>,
    pots: Query<(&PlacedFurniture, &Transform), Without<OperatorCamera>>,
    mut cameras: Query<&mut Transform, With<OperatorCamera>>,
) {
    let Some((container, slot)) = view.0 else {
        return;
    };
    let Some(pot) = pots.iter().find_map(|(furniture, transform)| {
        (furniture.0.container == container && furniture.0.slot == slot)
            .then_some(transform.translation)
    }) else {
        return;
    };
    let pose = gardening_camera_pose(pot);
    for mut transform in &mut cameras {
        transform.translation = pose.translation;
        transform.rotation = pose.rotation;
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
        app.update();
    }

    #[test]
    fn the_gardening_levels_look_at_the_pot_from_a_fixed_direction() {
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
        for level in [None, Some(MogHouseMenuLevel::GardeningSafe)] {
            show(&mut app, level);
            assert_eq!(*app.world().get::<Transform>(camera).unwrap(), start);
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
            show(&mut app, Some(level));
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
