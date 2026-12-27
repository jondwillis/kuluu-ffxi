use super::*;
use kuluu_render::hud::player_search::SearchResultsFocus;

use kuluu_render::hud::menu::{DynamicMenu, MenuRowActivated};

use super::player_search::SearchRowConfirmed;

/// Owns confirm on the Search rows, by key and by row click. A confirmed row
/// becomes one [`SearchRowConfirmed`]; the shell sends nothing itself.
/// `PlayerSearchUiPlugin` takes the Area row and `SearchCriteriaPlugin` takes
/// the criterion and pick-list rows. With the results window open, Enter opens the refine
/// menu instead of confirming a row. The shared menu keeps cursor movement
/// and Escape. While the area list, a criterion window, a pick list, the
/// refine menu or the edit-comment flow is open, its owner takes the keys instead.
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
    // The area list, a criterion window, a pick list, the refine menu, the
    // edit-comment flow and a Mute List row own the keys while open.
    // A window that waits for its answer has no refine menu; whether the
    // reference opens one then is unobserved.
    if stack
        .search_results
        .is_some_and(|focus| focus.awaiting.is_some())
        || stack.search_results.is_some_and(player_row_owns_confirm)
        || stack.search_area.is_some()
        || stack.search_comment.is_some()
        || stack.search_criteria.is_some()
        || stack.search_refine.is_some()
        || stack.search_pick.is_some()
    {
        return;
    }
    for key in confirms {
        if claims.contains(&key) {
            continue;
        }
        let results = stack.search_results.is_some()
            && kuluu_render::hud::player_search::holds_results_level(stack);
        if results || stack.current().is_some_and(|l| l.kind == MenuKind::Search) {
            claims.claim(&key);
            if stack.search_results.is_some() {
                stack.search_refine = Some(0);
            } else {
                confirmed.write(confirm_search_row(stack, &dynamic));
            }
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

/// A player row, or the box it opened, takes Enter itself; the title row
/// still opens the refine menu.
fn player_row_owns_confirm(focus: SearchResultsFocus) -> bool {
    focus.cursor > 0 || focus.removal.is_some() || focus.row_option.is_some()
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

    #[test]
    fn a_player_row_keeps_enter_from_the_refine_menu() {
        let title = SearchResultsFocus::default();
        assert!(!player_row_owns_confirm(title));
        assert!(player_row_owns_confirm(SearchResultsFocus {
            cursor: 1,
            ..title
        }));
    }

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
