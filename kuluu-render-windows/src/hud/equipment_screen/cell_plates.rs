//! The baseline plates under the equipment grid cells: the shared menu slot
//! cell face, which the Edit Equip. Set and Check grids also draw.

use bevy::picking::Pickable;
use bevy::prelude::*;

use super::{screen_state, EquipCellArt, EquipCellArtReady, EquipCellArtRequest, ScreenState};
use crate::hud::menu_cell_art::{MenuCellArt, MenuCellFocus};
use crate::hud::style::Length;
use crate::hud::HudCursorArt;

/// Marks a plate drawn by the owned provider.
#[derive(Component)]
pub(super) struct OwnedCellPlate;

/// The selected plate provider. Without a selection the comparison plates
/// stay, because the reference cell captions (unverified lead) blend over their material.
pub(super) fn selection(selection: Option<Res<HudCursorArt>>) -> HudCursorArt {
    selection
        .as_deref()
        .copied()
        .unwrap_or(HudCursorArt::ClientDat)
}

/// Removes every plate when the provider changes, so the selected one redraws them.
pub(super) fn retire(
    mut commands: Commands,
    art: Option<Res<HudCursorArt>>,
    plates: Query<(Entity, &ChildOf), With<EquipCellArt>>,
) {
    if !art.is_some_and(|art| art.is_changed() && !art.is_added()) {
        return;
    }
    for (plate, cell) in &plates {
        commands.entity(plate).despawn();
        commands.entity(cell.parent()).remove::<EquipCellArtReady>();
    }
}

/// Gives each cell without a plate the shared slot face. It needs no installed art.
pub(super) fn draw_owned(
    mut commands: Commands,
    art: Option<Res<HudCursorArt>>,
    cells: Query<(Entity, &EquipCellArtRequest), Without<EquipCellArtReady>>,
) {
    if selection(art) != HudCursorArt::Owned {
        return;
    }
    for (cell, request) in &cells {
        let plate = commands
            .spawn((
                EquipCellArt {
                    slot: request.slot,
                    normal: Color::WHITE,
                },
                OwnedCellPlate,
                MenuCellArt::Slot,
                Node {
                    position_type: PositionType::Absolute,
                    left: Length::points(request.origin.x).val(),
                    top: Length::points(request.origin.y).val(),
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .id();
        commands
            .entity(cell)
            .insert((EquipCellArtReady, MenuCellFocus(false)))
            .insert_children(0, &[plate]);
    }
}

/// Focuses the selected slot's cell, so the shared face takes its cursor tint.
pub(super) fn tint_owned(
    mode: Res<kuluu_render_ui::input_mode::InputMode>,
    plates: Query<(&EquipCellArt, &ChildOf), With<OwnedCellPlate>>,
    mut cells: Query<&mut MenuCellFocus>,
) {
    let selected = match screen_state(&mode) {
        ScreenState::Closed => return,
        ScreenState::SlotPicker { selected_slot }
        | ScreenState::StoragePicker { selected_slot, .. } => selected_slot,
    };
    for (art, cell) in &plates {
        if let Ok(mut focus) = cells.get_mut(cell.parent()) {
            focus.set_if_neq(MenuCellFocus(art.slot == Some(selected)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::EquipmentUiPlugin;
    use super::*;
    use crate::hud::menu_cell_art::MenuCellArtLoaded;
    use kuluu_render_core::equip_slot::EquipmentIndex;
    use kuluu_render_core::snapshot::SceneState;
    use kuluu_render_ui::input_mode::{InputMode, MenuKind, MenuStack};

    #[test]
    fn empty_grid_cells_wear_the_shared_slot_cell_face_and_yield_on_swap() {
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Equipment);
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .init_resource::<HudCursorArt>()
            .init_resource::<crate::hud::item_dat_root::ItemDatRoot>()
            .init_resource::<crate::hud::item_dat_root::ItemIconCache>()
            .init_resource::<crate::hud::menu::DynamicMenu>()
            .init_resource::<SceneState>()
            .insert_resource(InputMode::Menu(stack))
            .add_plugins(EquipmentUiPlugin::new(Startup));
        app.world_mut().resource_mut::<SceneState>().snapshot.stage = kuluu_snapshot::Stage::InZone;
        app.update();
        app.update();
        let plates = |app: &mut App| {
            let world = app.world_mut();
            world
                .query_filtered::<(Entity, &EquipCellArt, &MenuCellArt, &ChildOf), With<OwnedCellPlate>>()
                .iter(world)
                .map(|(plate, art, face, cell)| (plate, art.slot, *face, cell.parent()))
                .collect::<Vec<_>>()
        };
        let requests = {
            let world = app.world_mut();
            world
                .query_filtered::<(), With<EquipCellArtRequest>>()
                .iter(world)
                .count()
        };
        assert!(requests >= 16);
        let owned = plates(&mut app);
        assert_eq!(owned.len(), requests);
        for (plate, slot, face, cell) in owned {
            assert_eq!(face, MenuCellArt::Slot);
            let world = app.world();
            assert!(
                world.get::<MenuCellArtLoaded>(plate).is_some(),
                "the shared provider drew the face"
            );
            assert_eq!(
                world.get::<Children>(plate).map(|faces| faces.len()),
                Some(2),
                "one resting face and one focused face"
            );
            assert_eq!(world.get::<Children>(cell).unwrap()[0], plate);
            assert_eq!(
                world.get::<MenuCellFocus>(cell),
                Some(&MenuCellFocus(slot == Some(EquipmentIndex::Main)))
            );
        }

        *app.world_mut().resource_mut::<HudCursorArt>() = HudCursorArt::ClientDat;
        app.update();
        app.update();
        assert!(plates(&mut app).is_empty(), "owned plates are torn down");
        let world = app.world_mut();
        assert_eq!(
            world
                .query_filtered::<(), With<EquipCellArtReady>>()
                .iter(world)
                .count(),
            0,
            "the comparison plates wait for the UI DAT"
        );
        *world.resource_mut::<HudCursorArt>() = HudCursorArt::Owned;
        app.update();
        assert_eq!(plates(&mut app).len(), requests);
    }
}
