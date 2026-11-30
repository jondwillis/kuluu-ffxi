use super::*;

use kuluu_render::hud::menu::{DynamicMenu, MenuRowActivated};

/// Owns confirm on the Search rows, by key and by row click. Search queries
/// and comment editing are unobserved (kuluu-next-cfv), so a row sends
/// nothing; its stub line stays out of the chat log. The shared menu keeps
/// cursor movement and Escape.
pub struct SearchMenuPlugin;

impl Plugin for SearchMenuPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::{input::handle_input_system, AppPhase};
        app.init_resource::<MenuConfirmOwners>()
            .add_message::<MenuRowActivated>()
            .add_systems(
                Update,
                search_menu_input_system
                    .after(handle_input_system)
                    .before(super::text_input_system)
                    .before(super::mouse_nav_dispatch_system)
                    .run_if(in_state(AppPhase::InGame)),
            );
        app.world_mut()
            .resource_mut::<MenuConfirmOwners>()
            .register(|kind| kind == MenuKind::Search);
    }
}

fn search_menu_input_system(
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
        if stack.current().is_some_and(|l| l.kind == MenuKind::Search) {
            claims.claim(&key);
            confirm_search_row(stack, &dynamic, &mut scene_state);
        }
    }
    for slot in clicked {
        let Some(level) = stack.current_mut().filter(|l| l.kind == MenuKind::Search) else {
            continue;
        };
        level.cursor = slot;
        confirm_search_row(stack, &dynamic, &mut scene_state);
    }
}

fn confirm_search_row(stack: &MenuStack, dynamic: &DynamicMenu, scene_state: &mut SceneState) {
    let Some(level) = stack.current() else {
        return;
    };
    let label = kuluu_render::hud::menu::entry_label(level.kind, level.cursor, dynamic);
    push_system_chat_line(scene_state, format!("[menu] {label} — not implemented"));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Search row stays put and sends nothing. Its stub line is kept out
    /// of the chat log, so the log stays unchanged.
    #[test]
    fn a_search_row_sends_nothing() {
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Search);
        stack.current_mut().unwrap().cursor = 16;
        let mut scene = SceneState::default();
        confirm_search_row(&stack, &DynamicMenu::default(), &mut scene);
        assert_eq!(stack.current().unwrap().kind, MenuKind::Search);
        assert!(scene.local_toasts.is_empty());
    }
}
