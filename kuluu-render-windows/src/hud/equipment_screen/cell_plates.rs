//! Owned plates under the equipment grid cells. The selected slot's plate
//! takes the orange focus tint, as the comparison plate does.

use bevy::picking::Pickable;
use bevy::prelude::*;

use super::{screen_state, EquipCellArt, EquipCellArtReady, EquipCellArtRequest, ScreenState};
use crate::hud::style::{theme, Length};
use crate::hud::HudCursorArt;

/// The plate's edge, the size of the installed `keytops3` 51 plate.
const PLATE: f32 = 32.0;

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

/// Draws owned plates for cells that have none. It needs no installed art.
pub(super) fn draw_owned(
    mut commands: Commands,
    art: Option<Res<HudCursorArt>>,
    cells: Query<(Entity, &EquipCellArtRequest), Without<EquipCellArtReady>>,
) {
    if selection(art) != HudCursorArt::Owned {
        return;
    }
    let normal = theme::CELL_EDGE.with_alpha(0.45);
    for (cell, request) in &cells {
        let plate = commands
            .spawn((
                EquipCellArt {
                    slot: request.slot,
                    normal,
                },
                OwnedCellPlate,
                Node {
                    position_type: PositionType::Absolute,
                    left: Length::points(request.origin.x).val(),
                    top: Length::points(request.origin.y).val(),
                    width: Length::points(PLATE).val(),
                    height: Length::points(PLATE).val(),
                    border: UiRect::all(Length::points(1.0).val()),
                    ..default()
                },
                BackgroundColor(normal),
                BorderColor {
                    left: theme::CELL_BG,
                    top: theme::CELL_BG,
                    right: theme::FRAME_EDGE.with_alpha(0.5),
                    bottom: theme::FRAME_EDGE.with_alpha(0.5),
                },
                Pickable::IGNORE,
            ))
            .id();
        commands
            .entity(cell)
            .insert(EquipCellArtReady)
            .insert_children(0, &[plate]);
    }
}

/// Tints the selected slot's owned plate with the comparison plate's focus factor.
pub(super) fn tint_owned(
    mode: Res<kuluu_render_ui::input_mode::InputMode>,
    mut plates: Query<(&EquipCellArt, &mut BackgroundColor), With<OwnedCellPlate>>,
) {
    let selected = match screen_state(&mode) {
        ScreenState::Closed => return,
        ScreenState::SlotPicker { selected_slot }
        | ScreenState::StoragePicker { selected_slot, .. } => selected_slot,
    };
    for (art, mut background) in &mut plates {
        let want = if art.slot == Some(selected) {
            theme::CURSOR.with_alpha(art.normal.alpha())
        } else {
            art.normal
        };
        if background.0 != want {
            background.0 = want;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::EquipmentUiPlugin;
    use super::*;
    use kuluu_render_core::equip_slot::EquipmentIndex;
    use kuluu_render_core::snapshot::SceneState;
    use kuluu_render_ui::input_mode::{InputMode, MenuKind, MenuStack};

    #[test]
    fn owned_plates_need_no_install_art_tint_focus_and_yield_on_swap() {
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
                .query_filtered::<(&EquipCellArt, &BackgroundColor), With<OwnedCellPlate>>()
                .iter(world)
                .map(|(art, background)| (art.slot, background.0))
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
        for (slot, color) in owned {
            if slot == Some(EquipmentIndex::Main) {
                assert_eq!(color, theme::CURSOR.with_alpha(0.45));
            } else {
                assert_eq!(color, theme::CELL_EDGE.with_alpha(0.45));
            }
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
