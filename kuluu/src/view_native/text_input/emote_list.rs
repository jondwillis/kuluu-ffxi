//! The keys of the Emote List window. Cursor movement stays with the generic
//! menu; this handles the emote pick, Manual Sort and its cancel steps.

use bevy::input::keyboard::Key;
use kuluu_render::hud::emote_list::{row_emote, EmoteSort};
use kuluu_render::hud::menu::DynamicMenu;
use kuluu_render::input_mode::{InputMode, MenuKind, MenuStack, SubTargetAction};
use kuluu_render::SceneState;

use super::{open_sub_target, Action, Bindings, SlashWriters};

/// One key press and what it is read against.
pub(super) struct EmoteKey<'a> {
    pub key: &'a Key,
    pub bindings: &'a Bindings,
    pub dynamic: &'a DynamicMenu,
    pub scene_state: &'a mut SceneState,
    pub current_target: std::option::Option<u32>,
}

/// Handles a key while the Emote List is the open window. `None` leaves the key
/// to the generic menu; `Some` consumes it, with the mode to switch to if any.
pub(super) fn handle_emote_list_key(
    pressed: EmoteKey,
    stack: &mut MenuStack,
    slash_writers: &mut SlashWriters,
) -> Option<Option<InputMode>> {
    let EmoteKey {
        key,
        bindings,
        dynamic,
        scene_state,
        current_target,
    } = pressed;
    let state = slash_writers.emote_list.as_deref_mut()?;
    let level = stack.current()?;
    if level.kind != MenuKind::EmoteList {
        return None;
    }
    let cursor = level.cursor;
    let row = dynamic.rows.get(cursor);
    if bindings.matches_logical(Action::SelectActiveWindow, key) {
        if state.sort == EmoteSort::Browse {
            state.sort = EmoteSort::Option;
        }
        return Some(None);
    }
    if bindings.matches_logical(Action::NavCancel, key) {
        state.sort = match state.sort {
            EmoteSort::Browse => return None,
            EmoteSort::Option => EmoteSort::Browse,
            EmoteSort::Source => EmoteSort::Option,
            // The reference returned to the Manual box from a reorder.
            EmoteSort::Destination(_) => EmoteSort::Option,
        };
        return Some(None);
    }
    if !bindings.matches_logical(Action::NavConfirm, key) {
        // The Option box holds the cursor, so the rows do not move.
        return (state.sort == EmoteSort::Option).then_some(None);
    }
    match state.sort {
        EmoteSort::Option => state.sort = EmoteSort::Source,
        EmoteSort::Source => {
            if let Some(id) = row.and_then(row_emote) {
                state.sort = EmoteSort::Destination(id);
            }
        }
        EmoteSort::Destination(picked) => {
            state.move_to(&dynamic.rows, picked, cursor);
            state.sort = EmoteSort::Browse;
        }
        EmoteSort::Browse => {
            // The pick is the same held line a typed `/bow <st>` makes, and it
            // returns to this window.
            let (Some(row), Some(tokens)) = (row, slash_writers.text_tokens.as_deref_mut()) else {
                return Some(None);
            };
            let next = open_sub_target(
                SubTargetAction::HeldLine,
                current_target,
                scene_state,
                InputMode::Menu(stack.clone()),
            );
            if next.is_some() {
                tokens.hold_menu_line(format!("{} <st>", row.label));
            }
            return Some(next);
        }
    }
    Some(None)
}
