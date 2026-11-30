use super::*;

use kuluu_render::hud::menu::{DynamicMenu, DynamicMenuAction, MenuRowActivated};

/// Owns confirm on the Key Items category list, the section lists, the
/// Examine prompt and the detail pane, by key and by row click. The shared
/// menu keeps cursor movement and Escape; `KeyItemsUiPlugin` keeps the text,
/// the seen marking and the zone cleanup. Without this plugin the Key Items
/// rows confirm nothing.
pub struct KeyItemsMenuPlugin;

impl Plugin for KeyItemsMenuPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::{input::handle_input_system, AppPhase};
        // /keyitem opens the same lists directly.
        crate::view_native::slash_commands::register_key_item_commands(app);
        app.init_resource::<MenuConfirmOwners>()
            .add_message::<MenuRowActivated>()
            .add_systems(
                Update,
                key_items_menu_input_system
                    .after(handle_input_system)
                    .before(super::text_input_system)
                    .before(super::mouse_nav_dispatch_system)
                    .run_if(in_state(AppPhase::InGame)),
            );
        app.world_mut()
            .resource_mut::<MenuConfirmOwners>()
            .register(owns_key_items);
    }
}

fn owns_key_items(kind: MenuKind) -> bool {
    matches!(
        kind,
        MenuKind::KeyItemCategories
            | MenuKind::KeyItems { .. }
            | MenuKind::KeyItemExamine { .. }
            | MenuKind::KeyItemDetail { .. }
    )
}

fn key_items_menu_input_system(
    mut events: KeyEventStreams,
    mut clicks: MessageReader<MenuRowActivated>,
    bindings: Res<Bindings>,
    dynamic: Res<DynamicMenu>,
    mut mode: ResMut<InputMode>,
    mut scene_state: ResMut<SceneState>,
    mut claims: ResMut<WorldKeyClaims>,
) {
    let pad_synth: Vec<KeyboardInput> = events.pad.read().map(|e| e.0.clone()).collect();
    let confirms: Vec<Key> = events
        .keyboard
        .read()
        .chain(pad_synth.iter())
        .filter(|ev| ev.state == ButtonState::Pressed)
        .map(|ev| ev.logical_key.clone())
        .filter(|key| bindings.matches_logical(Action::NavConfirm, key))
        .collect();
    let clicked: Vec<usize> = clicks.read().map(|ev| ev.slot).collect();
    let InputMode::Menu(stack) = &mut *mode else {
        return;
    };
    for key in confirms {
        if stack.current().is_some_and(|l| owns_key_items(l.kind)) {
            claims.claim(&key);
            confirm_key_items(stack, &dynamic, &mut scene_state);
        }
    }
    for slot in clicked {
        let Some(level) = stack.current_mut().filter(|l| owns_key_items(l.kind)) else {
            continue;
        };
        level.cursor = slot;
        confirm_key_items(stack, &dynamic, &mut scene_state);
    }
}

/// A category opens its section. An unseen item asks "Examine <name>?" with
/// the cursor on Yes; a seen one opens its detail directly (kuluu-next-zdd.3,
/// zdd.5, artifacts/zdd-menus-20261029 frame 40, dif-root-20261030 20/26).
/// Yes replaces the prompt with the detail, so Escape from the detail lands
/// on the list with its cursor kept; No returns to the list. Confirm in the
/// detail does nothing.
fn confirm_key_items(stack: &mut MenuStack, dynamic: &DynamicMenu, scene_state: &mut SceneState) {
    let Some((kind, cursor)) = stack.current().map(|l| (l.kind, l.cursor)) else {
        return;
    };
    match kind {
        MenuKind::KeyItemCategories | MenuKind::KeyItems { .. } => {
            match kuluu_render::hud::menu::entry_action(kind, cursor, dynamic) {
                Some(DynamicMenuAction::KeyItemCategory { section }) => {
                    stack.push(MenuKind::KeyItems { section });
                }
                Some(DynamicMenuAction::KeyItem { id }) => {
                    let seen = scene_state
                        .snapshot
                        .key_items_seen
                        .binary_search(&id)
                        .is_ok();
                    stack.push(if seen {
                        MenuKind::KeyItemDetail { id }
                    } else {
                        MenuKind::KeyItemExamine { id }
                    });
                }
                Some(_) => {}
                None => {
                    push_system_chat_line(scene_state, format!("[menu] {kind:?} list is empty"));
                }
            }
        }
        MenuKind::KeyItemExamine { id } => {
            let label = kuluu_render::hud::menu::entry_label(kind, cursor, dynamic);
            let yes = label == kuluu_render::hud::menu::DROP_CONFIRM_YES;
            stack.pop();
            if yes {
                stack.push(MenuKind::KeyItemDetail { id });
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render::hud::menu::DynamicMenuRow;

    fn rows(actions: &[(&str, DynamicMenuAction)]) -> DynamicMenu {
        let mut menu = DynamicMenu::default();
        menu.rows = actions
            .iter()
            .map(|(label, action)| DynamicMenuRow {
                label: (*label).into(),
                action: *action,
            })
            .collect();
        menu
    }

    fn top(stack: &MenuStack) -> MenuKind {
        stack.current().unwrap().kind
    }

    /// A category opens its section; an unseen item asks to examine, a seen
    /// one opens its detail; Yes swaps the prompt for the detail and No
    /// returns to the list.
    #[test]
    fn categories_items_examine_and_detail() {
        let mut scene = SceneState::default();
        scene.snapshot.key_items_seen = vec![7];
        let mut stack = MenuStack::root();
        stack.push(MenuKind::KeyItemCategories);
        let categories = rows(&[(
            "Temporary Key Items",
            DynamicMenuAction::KeyItemCategory { section: Some(0) },
        )]);
        confirm_key_items(&mut stack, &categories, &mut scene);
        assert_eq!(top(&stack), MenuKind::KeyItems { section: Some(0) });

        let items = rows(&[
            ("Seen", DynamicMenuAction::KeyItem { id: 7 }),
            ("New", DynamicMenuAction::KeyItem { id: 9 }),
        ]);
        confirm_key_items(&mut stack, &items, &mut scene);
        assert_eq!(top(&stack), MenuKind::KeyItemDetail { id: 7 });
        confirm_key_items(&mut stack, &items, &mut scene);
        assert_eq!(
            top(&stack),
            MenuKind::KeyItemDetail { id: 7 },
            "detail inert"
        );
        stack.pop();

        stack.current_mut().unwrap().cursor = 1;
        confirm_key_items(&mut stack, &items, &mut scene);
        assert_eq!(top(&stack), MenuKind::KeyItemExamine { id: 9 });
        let empty = DynamicMenu::default();
        // Cursor 0 on the prompt is Yes.
        confirm_key_items(&mut stack, &empty, &mut scene);
        assert_eq!(top(&stack), MenuKind::KeyItemDetail { id: 9 });
        stack.pop();
        stack.push(MenuKind::KeyItemExamine { id: 9 });
        stack.current_mut().unwrap().cursor = 1;
        confirm_key_items(&mut stack, &empty, &mut scene);
        assert_eq!(top(&stack), MenuKind::KeyItems { section: Some(0) });
        assert_eq!(stack.current().unwrap().cursor, 1, "list cursor kept");
    }
}
