//! The button that compares a worn item with the item under the cursor of an Equipment list: Ctrl,
//! or the left trigger (docs/charts/ui-menus-equipment-comparison.md).

use bevy::prelude::*;
use kuluu_render::hud::equipment_screen::{held_item_slots, EquipmentCompare, EquipmentListSet};
use kuluu_render::hud::menu::DynamicMenu;
use kuluu_render::hud_hide::HudHidden;
use kuluu_render::input_mode::EquipmentItemChoice;
use kuluu_render::{InputMode, MenuKind, MenuStack, SceneState};
use kuluu_snapshot::EquippedRef;

use super::held_modifiers::HeldModifiers;
use crate::view_native::AppPhase;

/// Opens and closes the comparison card. Without this plugin the card stays closed.
pub struct EquipmentComparePlugin;

impl Plugin for EquipmentComparePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<EquipmentCompare>().add_systems(
            Update,
            compare_equipment
                .after(super::text_input_system)
                .after(EquipmentListSet)
                .run_if(in_state(AppPhase::InGame)),
        );
    }
}

/// The button and the list row, as the last frame left them.
#[derive(Default)]
struct Before {
    held: bool,
    row: Option<(MenuKind, usize)>,
}

fn compare_equipment(
    modifiers: HeldModifiers,
    hidden: Option<Res<HudHidden>>,
    dynamic: Option<Res<DynamicMenu>>,
    scene: Res<SceneState>,
    mut mode: ResMut<InputMode>,
    mut compare: ResMut<EquipmentCompare>,
    mut before: Local<Before>,
) {
    let held = modifiers.compares() && !hidden.is_some_and(|hidden| hidden.manual);
    let was_held = std::mem::replace(&mut before.held, held);
    let pressed = held && !was_held;
    let row = match &*mode {
        InputMode::Menu(stack) => stack.current().map(|level| (level.kind, level.cursor)),
        _ => None,
    }
    .filter(|(kind, _)| kind.is_equipment_items());
    let last = std::mem::replace(&mut before.row, row);
    let Some((kind, cursor)) = row else {
        compare.set_if_neq(EquipmentCompare::default());
        return;
    };
    let mut next = *compare;
    if last.is_some_and(|last| last != (kind, cursor)) {
        next.moved();
    }
    if pressed {
        let slots = match kind {
            MenuKind::EquipSlot(slot) => vec![slot],
            _ => highlighted_slots(dynamic.as_deref(), &scene, cursor),
        };
        let equipped = &scene.snapshot.equipped;
        let worn = |slot: u8| equipped.get(usize::from(slot)).copied().flatten();
        let compared = next.press(&slots, worn);
        if let (Some(slot), InputMode::Menu(stack)) = (compared, &mut *mode) {
            move_grid(stack, slot);
        }
    }
    compare.set_if_neq(next);
}

/// The slots of the item on list row `cursor`; row 0 is the container name.
fn highlighted_slots(dynamic: Option<&DynamicMenu>, scene: &SceneState, cursor: usize) -> Vec<u8> {
    let choice = cursor
        .checked_sub(1)
        .and_then(|row| dynamic?.rows.get(row))
        .and_then(|row| {
            let (container, container_index) = row.action.item_slot()?;
            Some(EquipmentItemChoice {
                item_no: row.action.item_no()?,
                reference: EquippedRef {
                    container,
                    container_index,
                },
            })
        });
    choice
        .and_then(|choice| held_item_slots(&scene.snapshot, choice))
        .unwrap_or_default()
}

/// The grid under the list shows the slot compared.
fn move_grid(stack: &mut MenuStack, slot: u8) {
    if let Some(grid) = stack
        .levels
        .iter_mut()
        .find(|level| level.kind == MenuKind::Equipment)
    {
        grid.cursor = usize::from(slot);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ctrl_compares_with_the_slot_that_opened_the_list() {
        let mut app = App::new();
        let mut stack = MenuStack::direct(MenuKind::Equipment);
        stack.push(MenuKind::EquipSlot(4));
        app.insert_resource(InputMode::Menu(stack))
            .init_resource::<SceneState>()
            .init_resource::<EquipmentCompare>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_systems(Update, compare_equipment);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .equipped[4] = Some(12448);
        let card = |app: &App| app.world().resource::<EquipmentCompare>().card();
        let press = |app: &mut App, down: bool| {
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            if down {
                keys.press(KeyCode::ControlLeft);
            } else {
                keys.release(KeyCode::ControlLeft);
            }
            app.update();
        };

        app.update();
        press(&mut app, true);
        assert_eq!(card(&app), Some(Some(12448)));
        app.update();
        assert_eq!(card(&app), Some(Some(12448)), "a held key acts once");
        press(&mut app, false);
        assert_eq!(card(&app), Some(Some(12448)), "the release keeps the card");
        press(&mut app, true);
        assert_eq!(card(&app), None);

        press(&mut app, false);
        press(&mut app, true);
        if let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() {
            stack.pop();
        }
        app.update();
        assert_eq!(card(&app), None, "the card closes with the list");
    }
}
