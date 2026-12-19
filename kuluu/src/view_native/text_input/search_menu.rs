use super::*;

use kuluu_render::hud::menu::{DynamicMenu, MenuRowActivated};

use super::player_search::SearchRowConfirmed;

/// Owns confirm on the Search rows, by key and by row click. A confirmed row
/// becomes one [`SearchRowConfirmed`]; the shell sends nothing itself.
/// `PlayerSearchUiPlugin` takes the Area row; the other rows have no owner
/// yet and stay inert. The shared menu keeps cursor movement and Escape.
/// While the area list or the results window is open, their owner takes the
/// keys instead.
pub struct SearchMenuPlugin;

impl Plugin for SearchMenuPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::{input::handle_input_system, AppPhase};
        app.init_resource::<MenuConfirmOwners>()
            .add_message::<MenuRowActivated>()
            .add_message::<SearchRowConfirmed>()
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

pub(super) fn search_menu_input_system(
    mut events: KeyEventStreams,
    mut clicks: MessageReader<MenuRowActivated>,
    bindings: Res<Bindings>,
    dynamic: Res<DynamicMenu>,
    mut mode: ResMut<InputMode>,
    mut confirmed: MessageWriter<SearchRowConfirmed>,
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
    // The area list and the results window own the keys while open.
    if stack.search_area.is_some()
        || stack.search_results.is_some()
        || stack.search_comment.is_some()
    {
        return;
    }
    for key in confirms {
        if stack.current().is_some_and(|l| l.kind == MenuKind::Search) {
            claims.claim(&key);
            confirmed.write(confirm_search_row(stack, &dynamic));
        }
    }
    for slot in clicked {
        let Some(level) = stack.current_mut().filter(|l| l.kind == MenuKind::Search) else {
            continue;
        };
        level.cursor = slot;
        confirmed.write(confirm_search_row(stack, &dynamic));
    }
}

fn confirm_search_row(stack: &MenuStack, dynamic: &DynamicMenu) -> SearchRowConfirmed {
    let label = stack
        .current()
        .map(|level| kuluu_render::hud::menu::entry_label(level.kind, level.cursor, dynamic))
        .unwrap_or_default();
    SearchRowConfirmed {
        label: label.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Search row stays put and names itself for its owner.
    #[test]
    fn a_search_row_reports_its_label() {
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Search);
        let confirmed = confirm_search_row(&stack, &DynamicMenu::default());
        assert_eq!(confirmed.label, "Area");
        stack.current_mut().unwrap().cursor = 16;
        let confirmed = confirm_search_row(&stack, &DynamicMenu::default());
        assert_eq!(confirmed.label, "Edit Comment");
        assert_eq!(stack.current().unwrap().kind, MenuKind::Search);
    }
}
