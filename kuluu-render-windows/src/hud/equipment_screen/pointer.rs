use bevy::picking::events::{PointerCancel, PointerMove, PointerPress, PointerRelease};
use bevy::picking::pointer::{PointerButton, PointerId};
use bevy::platform::collections::HashSet;
use bevy::prelude::*;

use super::{equipment_storage_rows, EquipCellFrame, EquipmentHeader, EquipmentRowCursor};
use crate::hud::menu::{DynamicMenu, MainMenuRow, MenuRowActivated};
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::input_mode::{InputMode, MenuKind, MenuStack};

/// Resolve Equipment pointer focus before rebuilding candidate rows.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EquipmentInputSet;

#[derive(Resource, Default)]
struct CapturedPresses(HashSet<(PointerId, PointerButton)>);

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Hit {
    Grid(u8),
    Row(usize),
    Header,
    Storage(usize),
}

pub(super) fn install(app: &mut App) {
    app.add_message::<PointerMove>()
        .add_message::<PointerPress>()
        .add_message::<PointerRelease>()
        .add_message::<PointerCancel>()
        .add_message::<bevy::window::WindowFocused>()
        .init_resource::<CapturedPresses>()
        .add_systems(
            Update,
            equipment_pointer_input
                .in_set(EquipmentInputSet)
                .before(crate::hud::menu::refresh_dynamic_menu_rows),
        );
}

fn active(stack: &MenuStack) -> bool {
    stack.current().is_some_and(|level| {
        level.kind == MenuKind::Equipment
            || level.kind.is_equipment_items()
            || level.kind == MenuKind::EquipmentStorage
    })
}

fn focus_hit(
    stack: &mut MenuStack,
    hit: Hit,
    restore_on_entry: bool,
    total: usize,
) -> Option<usize> {
    if !active(stack) {
        return None;
    }
    let kind = stack.current()?.kind;
    if kind == MenuKind::EquipmentStorage {
        let Hit::Storage(row) = hit else { return None };
        if row >= crate::hud::menu::EQUIPMENT_STORAGE_IDS.len() {
            return None;
        }
        stack.current_mut()?.cursor = row;
        return Some(row);
    }
    match hit {
        Hit::Grid(slot) => {
            if kind.is_equipment_items() {
                stack.pop();
                stack.equipment_pending_item = None;
                // Pane entry restores its saved selection; further motion selects the hit.
                if restore_on_entry {
                    return None;
                }
            }
            stack.current_mut()?.cursor = slot as usize;
            Some(slot as usize)
        }
        Hit::Header | Hit::Row(_) => {
            if kind == MenuKind::Equipment {
                if matches!(hit, Hit::Header) && !restore_on_entry {
                    return None;
                }
                stack.equipment_pending_item = None;
                stack.push(MenuKind::EquipInventory);
                if restore_on_entry {
                    return None;
                }
            }
            let cursor = match hit {
                Hit::Header => 0,
                Hit::Row(cursor) if cursor > 0 && cursor <= total => cursor,
                Hit::Row(_) => return None,
                _ => unreachable!(),
            };
            stack.current_mut()?.cursor = cursor;
            Some(cursor)
        }
        Hit::Storage(_) => None,
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn equipment_pointer_input(
    mut mode: ResMut<InputMode>,
    scene: Res<SceneState>,
    dynamic: Res<DynamicMenu>,
    order: Option<Res<super::EquipmentItemOrder>>,
    hits: Query<(
        Option<&EquipCellFrame>,
        Option<&EquipmentRowCursor>,
        Option<&EquipmentHeader>,
        Option<&MainMenuRow>,
    )>,
    parents: Query<&ChildOf>,
    mut moves: MessageReader<PointerMove>,
    mut presses: MessageReader<PointerPress>,
    mut releases: MessageReader<PointerRelease>,
    mut cancels: MessageReader<PointerCancel>,
    mut focus: MessageReader<bevy::window::WindowFocused>,
    mut captured: ResMut<CapturedPresses>,
    mut out: MessageWriter<MenuRowActivated>,
) {
    let focus_lost = focus.read().any(|event| !event.focused);
    for event in cancels.read() {
        captured
            .0
            .retain(|(pointer, _)| *pointer != event.pointer.id);
    }
    if focus_lost {
        captured.0.clear();
        moves.clear();
        presses.clear();
        releases.clear();
        return;
    }
    let InputMode::Menu(stack) = &mut *mode else {
        captured.0.clear();
        moves.clear();
        presses.clear();
        releases.clear();
        return;
    };
    if !active(stack) || scene.snapshot.stage != kuluu_snapshot::Stage::InZone {
        captured.0.clear();
        moves.clear();
        presses.clear();
        releases.clear();
        return;
    }
    let resolve = |target: Entity| {
        std::iter::once(target)
            .chain(parents.iter_ancestors(target))
            .find_map(|entity| {
                let (cell, row, header, modal) = hits.get(entity).ok()?;
                cell.map(|cell| Hit::Grid(cell.0 as u8))
                    .or_else(|| row.and_then(|row| row.0).map(Hit::Row))
                    .or_else(|| header.map(|_| Hit::Header))
                    .or_else(|| modal.map(|row| Hit::Storage(row.slot)))
            })
    };
    let total = equipment_storage_rows(
        &scene.snapshot,
        &dynamic,
        stack
            .current()
            .is_some_and(|level| level.kind.is_equipment_items()),
        stack.equipment_container,
        order.as_deref(),
        None,
    )
    .len();
    let mut seen = HashSet::<(PointerId, Hit)>::default();
    for event in moves.read() {
        if let Some(hit) = resolve(event.entity) {
            if seen.insert((event.pointer.id, hit)) {
                focus_hit(stack, hit, true, total);
            }
        }
    }
    for event in presses.read() {
        let modal = stack
            .current()
            .is_some_and(|level| level.kind == MenuKind::EquipmentStorage);
        let accepts = if event.button == PointerButton::Secondary {
            !modal
        } else if event.button == PointerButton::Primary {
            resolve(event.entity).is_some_and(|hit| !modal || matches!(hit, Hit::Storage(_)))
        } else {
            false
        };
        if accepts {
            captured.0.insert((event.pointer.id, event.button));
        }
    }

    let mut released: Vec<_> = releases.read().cloned().collect();
    released.sort_by_key(|event| event.button != PointerButton::Secondary);
    let mut activated = false;
    let mut canceled = false;
    for event in released {
        if !captured.0.remove(&(event.pointer.id, event.button)) {
            continue;
        }
        if event.button == PointerButton::Secondary {
            if stack
                .current()
                .is_some_and(|level| level.kind != MenuKind::EquipmentStorage)
            {
                if !stack.cancel_equipment_flow() {
                    stack.pop();
                }
                canceled = true;
            }
        } else if event.button == PointerButton::Primary && !activated && !canceled {
            let Some(hit) = resolve(event.entity) else {
                continue;
            };
            if let Some(slot) = focus_hit(stack, hit, false, total) {
                // One transition keeps queued activations bound to the current pane.
                out.write(MenuRowActivated {
                    slot,
                    provider: None,
                });
                activated = true;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::menu::{DynamicMenuAction, DynamicMenuRow};
    use bevy::camera::NormalizedRenderTarget;
    use bevy::picking::{backend::HitData, events::Pointer, pointer::Location};

    fn pointer() -> Pointer {
        Pointer::new(
            PointerId::Mouse,
            Location {
                target: NormalizedRenderTarget::None {
                    width: 1280,
                    height: 720,
                },
                position: Vec2::ZERO,
            },
        )
    }
    fn hit() -> HitData {
        HitData::new(Entity::PLACEHOLDER, 0.0, None, None)
    }
    fn motion(entity: Entity) -> PointerMove {
        PointerMove {
            entity,
            pointer: pointer(),
            hit: hit(),
            delta: Vec2::ONE,
        }
    }
    fn press(entity: Entity, button: PointerButton) -> PointerPress {
        PointerPress {
            entity,
            pointer: pointer(),
            button,
            hit: hit(),
            count: 1,
        }
    }
    fn release(entity: Entity, button: PointerButton) -> PointerRelease {
        PointerRelease {
            entity,
            pointer: pointer(),
            button,
            hit: hit(),
        }
    }
    fn fixture(kind: MenuKind) -> App {
        let mut app = App::new();
        app.add_message::<MenuRowActivated>()
            .init_resource::<SceneState>()
            .init_resource::<DynamicMenu>();
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Equipment);
        if kind != MenuKind::Equipment {
            stack.push(kind);
        }
        app.insert_resource(InputMode::Menu(stack));
        app.world_mut().resource_mut::<SceneState>().snapshot.stage = kuluu_snapshot::Stage::InZone;
        app.world_mut().resource_mut::<DynamicMenu>().rows = (1..=6)
            .map(|index| DynamicMenuRow {
                label: "Copper Ring".into(),
                action: DynamicMenuAction::SelectEquipmentItem {
                    container: 0,
                    container_index: index,
                    item_no: 13454,
                },
            })
            .collect();
        install(&mut app);
        app
    }
    fn level(app: &App) -> (MenuKind, usize) {
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            panic!("menu")
        };
        let level = stack.current().unwrap();
        (level.kind, level.cursor)
    }
    fn activations(app: &mut App) -> Vec<usize> {
        app.world_mut()
            .resource_mut::<Messages<MenuRowActivated>>()
            .drain()
            .map(|event| event.slot)
            .collect()
    }

    #[test]
    fn equipment_pointer_hover_and_cross_cell_release_activate_once() {
        let mut app = fixture(MenuKind::Equipment);
        let hands = app
            .world_mut()
            .spawn(EquipCellFrame(super::super::EquipmentIndex::Hands))
            .id();
        let label = app.world_mut().spawn(ChildOf(hands)).id();
        let body = app
            .world_mut()
            .spawn(EquipCellFrame(super::super::EquipmentIndex::Body))
            .id();
        app.world_mut().write_message(motion(label));
        app.update();
        assert_eq!(level(&app), (MenuKind::Equipment, 6));
        app.world_mut()
            .write_message(press(label, PointerButton::Primary));
        app.world_mut()
            .write_message(press(hands, PointerButton::Primary));
        app.update();
        assert!(activations(&mut app).is_empty());
        app.world_mut().write_message(motion(body));
        app.update();
        app.world_mut()
            .write_message(release(body, PointerButton::Primary));
        app.world_mut()
            .write_message(release(body, PointerButton::Primary));
        app.update();
        assert_eq!(level(&app), (MenuKind::Equipment, 5));
        assert_eq!(activations(&mut app), [5]);
    }

    #[test]
    fn equipment_pointer_outside_release_and_inactive_input_do_not_leak() {
        let mut app = fixture(MenuKind::Equipment);
        let cell = app
            .world_mut()
            .spawn(EquipCellFrame(super::super::EquipmentIndex::Main))
            .id();
        let outside = app.world_mut().spawn_empty().id();
        app.world_mut()
            .write_message(press(cell, PointerButton::Primary));
        app.update();
        app.world_mut()
            .write_message(release(outside, PointerButton::Primary));
        app.update();
        assert!(activations(&mut app).is_empty());
        app.insert_resource(InputMode::World);
        app.world_mut()
            .write_message(press(cell, PointerButton::Primary));
        app.update();
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Equipment);
        app.insert_resource(InputMode::Menu(stack));
        app.world_mut()
            .write_message(release(cell, PointerButton::Primary));
        app.update();
        assert!(activations(&mut app).is_empty());
    }

    #[test]
    fn equipment_pointer_focus_loss_and_cancel_clear_captures() {
        for cancel in [true, false] {
            let mut app = fixture(MenuKind::Equipment);
            let cell = app
                .world_mut()
                .spawn(EquipCellFrame(super::super::EquipmentIndex::Main))
                .id();
            app.world_mut()
                .write_message(press(cell, PointerButton::Primary));
            app.update();
            if cancel {
                app.world_mut().write_message(PointerCancel {
                    entity: cell,
                    pointer: pointer(),
                    hit: hit(),
                });
            } else {
                app.world_mut().write_message(bevy::window::WindowFocused {
                    window: Entity::PLACEHOLDER,
                    focused: false,
                });
            }
            app.update();
            app.world_mut()
                .write_message(release(cell, PointerButton::Primary));
            app.update();
            assert!(activations(&mut app).is_empty());
        }
    }

    #[test]
    fn equipment_pointer_pane_entry_restores_focus_then_motion_selects() {
        let mut app = fixture(MenuKind::Equipment);
        let row = app.world_mut().spawn(EquipmentRowCursor(Some(3))).id();
        let body = app
            .world_mut()
            .spawn(EquipCellFrame(super::super::EquipmentIndex::Body))
            .id();
        app.world_mut().write_message(motion(row));
        app.update();
        assert_eq!(level(&app), (MenuKind::EquipInventory, 0));
        app.world_mut().write_message(motion(row));
        app.update();
        assert_eq!(level(&app), (MenuKind::EquipInventory, 3));
        app.world_mut().write_message(motion(body));
        app.update();
        assert_eq!(level(&app), (MenuKind::Equipment, 0));
        app.world_mut().write_message(motion(body));
        app.update();
        assert_eq!(level(&app), (MenuKind::Equipment, 5));
        assert!(activations(&mut app).is_empty());
    }

    #[test]
    fn equipment_pointer_header_hover_enters_the_item_pane_before_release_activation() {
        for kind in [MenuKind::Equipment, MenuKind::EquipSlot(0)] {
            let mut app = fixture(kind);
            let header = app.world_mut().spawn(EquipmentHeader).id();
            app.world_mut().write_message(motion(header));
            app.update();
            assert_eq!(
                level(&app).0,
                if kind == MenuKind::Equipment {
                    MenuKind::EquipInventory
                } else {
                    kind
                }
            );
            app.world_mut()
                .write_message(press(header, PointerButton::Primary));
            app.update();
            assert!(activations(&mut app).is_empty());
            app.world_mut()
                .write_message(release(header, PointerButton::Primary));
            app.update();
            assert_eq!(activations(&mut app), vec![0]);
        }
    }

    #[test]
    fn header_entry_restores_item_memory_then_further_motion_selects_header() {
        for remembered in [0, 3] {
            let mut app = fixture(MenuKind::Equipment);
            if let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() {
                stack.equipment_cursor = remembered;
            }
            let header = app.world_mut().spawn(EquipmentHeader).id();
            app.world_mut().write_message(motion(header));
            app.update();
            assert_eq!(level(&app), (MenuKind::EquipInventory, remembered));
            assert!(activations(&mut app).is_empty());
            app.world_mut().write_message(motion(header));
            app.update();
            assert_eq!(level(&app), (MenuKind::EquipInventory, 0));
            assert!(activations(&mut app).is_empty());
        }
    }

    #[test]
    fn header_release_without_motion_keeps_the_existing_grid_policy() {
        let mut app = fixture(MenuKind::Equipment);
        let header = app.world_mut().spawn(EquipmentHeader).id();
        app.world_mut()
            .write_message(press(header, PointerButton::Primary));
        app.update();
        app.world_mut()
            .write_message(release(header, PointerButton::Primary));
        app.update();
        assert_eq!(level(&app), (MenuKind::Equipment, 0));
        assert!(activations(&mut app).is_empty());
    }

    #[test]
    fn equipment_pointer_cancel_cannot_reactivate_a_pane_with_another_release() {
        for (kind, pending, expected) in [
            (MenuKind::Equipment, false, MenuKind::Root),
            (MenuKind::Equipment, true, MenuKind::EquipInventory),
            (MenuKind::EquipSlot(0), false, MenuKind::Equipment),
            (MenuKind::EquipInventory, false, MenuKind::Root),
        ] {
            for secondary_first in [true, false] {
                let mut app = fixture(kind);
                if pending {
                    let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>()
                    else {
                        panic!("menu")
                    };
                    stack.equipment_pending_item =
                        Some(kuluu_render_ui::input_mode::EquipmentItemChoice {
                            reference: kuluu_snapshot::EquippedRef {
                                container: 0,
                                container_index: 1,
                            },
                            item_no: 13454,
                        });
                }
                let cell = app
                    .world_mut()
                    .spawn(EquipCellFrame(super::super::EquipmentIndex::Main))
                    .id();
                app.world_mut()
                    .write_message(press(cell, PointerButton::Secondary));
                app.world_mut()
                    .write_message(press(cell, PointerButton::Primary));
                app.update();
                let buttons = if secondary_first {
                    [PointerButton::Secondary, PointerButton::Primary]
                } else {
                    [PointerButton::Primary, PointerButton::Secondary]
                };
                for button in buttons {
                    app.world_mut().write_message(release(cell, button));
                }
                app.update();
                assert_eq!(level(&app).0, expected);
                assert!(activations(&mut app).is_empty());
            }
        }
    }

    #[test]
    fn equipment_pointer_secondary_cancel_does_not_require_a_cell_hit() {
        let mut app = fixture(MenuKind::Equipment);
        let outside = app.world_mut().spawn_empty().id();
        app.world_mut()
            .write_message(press(outside, PointerButton::Secondary));
        app.update();
        assert_eq!(level(&app).0, MenuKind::Equipment);
        app.world_mut()
            .write_message(release(outside, PointerButton::Secondary));
        app.update();
        assert_eq!(level(&app).0, MenuKind::Root);
        assert!(activations(&mut app).is_empty());
    }

    #[test]
    fn equipment_pointer_modal_owns_hits_and_ignores_secondary_release() {
        let mut app = fixture(MenuKind::EquipmentStorage);
        let cell = app
            .world_mut()
            .spawn(EquipCellFrame(super::super::EquipmentIndex::Body))
            .id();
        let option = app.world_mut().spawn(MainMenuRow { slot: 1 }).id();
        app.world_mut()
            .write_message(press(cell, PointerButton::Primary));
        app.world_mut()
            .write_message(release(cell, PointerButton::Primary));
        app.update();
        assert!(activations(&mut app).is_empty());
        app.world_mut()
            .write_message(press(option, PointerButton::Secondary));
        app.world_mut()
            .write_message(release(option, PointerButton::Secondary));
        app.update();
        assert_eq!(level(&app).0, MenuKind::EquipmentStorage);
        assert!(activations(&mut app).is_empty());
        app.world_mut()
            .write_message(press(option, PointerButton::Primary));
        app.update();
        assert!(activations(&mut app).is_empty());
        app.world_mut()
            .write_message(release(option, PointerButton::Primary));
        app.update();
        assert_eq!(activations(&mut app), [1]);
    }
    #[test]
    fn equipment_pointer_uses_the_displayed_row_after_keyboard_viewport_changes() {
        let mut app = fixture(MenuKind::EquipInventory);
        let template = app.world().resource::<DynamicMenu>().rows[0].clone();
        app.world_mut()
            .resource_mut::<DynamicMenu>()
            .rows
            .resize(20, template);
        let row = app.world_mut().spawn(EquipmentRowCursor(Some(3))).id();
        let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() else {
            panic!("menu")
        };
        stack.current_mut().unwrap().cursor = 20;
        stack.equipment_viewport.start = 11;
        app.world_mut()
            .write_message(press(row, PointerButton::Primary));
        app.world_mut()
            .write_message(release(row, PointerButton::Primary));
        app.update();
        assert_eq!(level(&app), (MenuKind::EquipInventory, 3));
        assert_eq!(activations(&mut app), [3]);
    }
}
