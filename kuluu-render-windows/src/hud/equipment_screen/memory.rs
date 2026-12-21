use bevy::prelude::*;

use crate::hud::command_menu::CommandMenuMemorySet;
use kuluu_render_core::equip_slot::EquipmentIndex;
use kuluu_render_ui::input_mode::{InputMode, MenuKind};

#[derive(Resource)]
struct GridMemory(EquipmentIndex);

impl Default for GridMemory {
    fn default() -> Self {
        Self(EquipmentIndex::Main)
    }
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<GridMemory>().add_systems(
        Update,
        remember_grid_slot
            .in_set(CommandMenuMemorySet)
            .after(super::EquipmentResetSet)
            .before(super::EquipmentInputSet)
            .before(crate::hud::menu::refresh_dynamic_menu_rows),
    );
}

fn remember_grid_slot(
    mut mode: ResMut<InputMode>,
    mut memory: ResMut<GridMemory>,
    mut was_open: Local<bool>,
) {
    let InputMode::Menu(stack) = mode.bypass_change_detection() else {
        *was_open = false;
        return;
    };
    let Some(index) = stack
        .levels
        .iter()
        .position(|level| level.kind == MenuKind::Equipment)
    else {
        *was_open = false;
        return;
    };
    let opened = !*was_open;
    *was_open = true;
    let cursor = stack.levels[index].cursor;
    if opened && cursor == 0 {
        let restored = memory.0 as usize;
        if restored != cursor {
            mode.set_changed();
            if let InputMode::Menu(stack) = &mut *mode {
                stack.levels[index].cursor = restored;
            }
        }
        return;
    }
    if let Some(slot) = EquipmentIndex::ALL.get(cursor) {
        memory.0 = *slot;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render_core::snapshot::SceneState;
    use kuluu_render_ui::input_mode::{EquipmentItemChoice, MenuStack};

    fn make_app() -> App {
        let mut app = App::new();
        app.init_resource::<InputMode>()
            .init_resource::<SceneState>();
        install(&mut app);
        app.add_systems(
            Update,
            super::super::close_equipment_on_session_boundary
                .in_set(super::super::EquipmentResetSet),
        );
        app.world_mut().resource_mut::<SceneState>().snapshot.stage = kuluu_snapshot::Stage::InZone;
        app
    }

    fn edit(app: &mut App, f: impl FnOnce(&mut MenuStack)) {
        let mut mode = app.world_mut().resource_mut::<InputMode>();
        let InputMode::Menu(stack) = &mut *mode else {
            panic!("menu required")
        };
        f(stack);
    }

    fn open(app: &mut App) {
        if !matches!(*app.world().resource::<InputMode>(), InputMode::Menu(_)) {
            app.world_mut()
                .insert_resource(InputMode::Menu(MenuStack::root()));
        }
        edit(app, |stack| stack.push(MenuKind::Equipment));
        app.update();
    }

    fn cursor(app: &App) -> usize {
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            panic!("menu required")
        };
        stack
            .levels
            .iter()
            .find(|level| level.kind == MenuKind::Equipment)
            .unwrap()
            .cursor
    }

    #[test]
    fn remembers_grid_through_commands_world_and_same_process_session() {
        let mut app = make_app();
        open(&mut app);
        assert_eq!(cursor(&app), EquipmentIndex::Main as usize);
        for selected in [EquipmentIndex::Body, EquipmentIndex::RightRing] {
            edit(&mut app, |stack| {
                stack.current_mut().unwrap().cursor = selected as usize
            });
            app.update();
            edit(&mut app, |stack| {
                stack.pop();
            });
            app.update();
            open(&mut app);
            assert_eq!(cursor(&app), selected as usize);
            app.world_mut().insert_resource(InputMode::World);
            app.update();
            open(&mut app);
            assert_eq!(cursor(&app), selected as usize);
        }
        app.world_mut().resource_mut::<SceneState>().snapshot.stage =
            kuluu_snapshot::Stage::default();
        app.update();
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::World
        ));
        app.world_mut().resource_mut::<SceneState>().snapshot.stage = kuluu_snapshot::Stage::InZone;
        open(&mut app);
        assert_eq!(cursor(&app), EquipmentIndex::RightRing as usize);
        let mut fresh = make_app();
        open(&mut fresh);
        assert_eq!(cursor(&fresh), EquipmentIndex::Main as usize);
    }

    #[test]
    fn candidate_storage_cancel_and_confirmation_keep_separate_grid_memory() {
        let mut app = make_app();
        open(&mut app);
        edit(&mut app, |stack| {
            stack.current_mut().unwrap().cursor = EquipmentIndex::Body as usize;
            stack.push(MenuKind::EquipSlot(EquipmentIndex::Body as u8));
            stack.current_mut().unwrap().cursor = 7;
            stack.equipment_container = 8;
            stack.equipment_cursor = 7;
            stack.equipment_viewport.start = 3;
            stack.push(MenuKind::EquipmentStorage);
            stack.current_mut().unwrap().cursor = 4;
        });
        app.update();
        assert_eq!(app.world().resource::<GridMemory>().0, EquipmentIndex::Body);
        edit(&mut app, |stack| {
            stack.pop();
            stack.pop();
        });
        app.update();
        assert_eq!(cursor(&app), EquipmentIndex::Body as usize);
        edit(&mut app, |stack| {
            stack.equipment_pending_item = Some(EquipmentItemChoice {
                reference: kuluu_snapshot::EquippedRef {
                    container: 0,
                    container_index: 4,
                },
                item_no: 12706,
            });
            stack.current_mut().unwrap().cursor = EquipmentIndex::Hands as usize;
        });
        app.update();
        edit(&mut app, |stack| {
            stack.equipment_pending_item = None;
            stack.push(MenuKind::EquipInventory);
        });
        app.update();
        edit(&mut app, |stack| {
            stack.pop();
            stack.pop();
        });
        app.update();
        open(&mut app);
        assert_eq!(cursor(&app), EquipmentIndex::Hands as usize);
        edit(&mut app, |stack| {
            assert_eq!(stack.equipment_cursor, 0);
            assert_eq!(stack.equipment_viewport.start, 0);
            assert_eq!(stack.equipment_container, 0);
            assert!(stack.equipment_pending_item.is_none());
        });
    }

    #[test]
    fn restores_before_consumers_and_preserves_explicit_selection() {
        #[derive(Resource, Default)]
        struct Seen(usize);
        let mut app = make_app();
        app.init_resource::<Seen>().add_systems(
            Update,
            (|mode: Res<InputMode>, mut seen: ResMut<Seen>| {
                if let InputMode::Menu(stack) = &*mode {
                    if let Some(level) = stack
                        .levels
                        .iter()
                        .find(|level| level.kind == MenuKind::Equipment)
                    {
                        seen.0 = level.cursor;
                    }
                }
            })
            .in_set(super::super::EquipmentInputSet),
        );
        app.world_mut().resource_mut::<GridMemory>().0 = EquipmentIndex::RightRing;
        open(&mut app);
        assert_eq!(
            app.world().resource::<Seen>().0,
            EquipmentIndex::RightRing as usize
        );
        app.world_mut().insert_resource(InputMode::World);
        app.update();
        let mut chosen = MenuStack::root();
        chosen.push(MenuKind::Equipment);
        chosen.current_mut().unwrap().cursor = EquipmentIndex::Body as usize;
        app.world_mut().insert_resource(InputMode::Menu(chosen));
        app.update();
        assert_eq!(cursor(&app), EquipmentIndex::Body as usize);
        assert_eq!(app.world().resource::<GridMemory>().0, EquipmentIndex::Body);
        let mut unrelated = MenuStack::root();
        unrelated.push(MenuKind::Items);
        unrelated.current_mut().unwrap().cursor = 4;
        app.world_mut().insert_resource(InputMode::Menu(unrelated));
        app.update();
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            panic!("menu required")
        };
        assert_eq!(stack.current().unwrap().cursor, 4);
        let mut omitted = App::new();
        omitted.init_resource::<InputMode>();
        assert!(omitted.world().get_resource::<GridMemory>().is_none());
    }
}
