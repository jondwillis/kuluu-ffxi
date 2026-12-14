use super::*;

use kuluu_render::input_mode::PassiveCursorFocus;

/// Owns the status icon cursor and its cancel request: arrows move the
/// selection over the ribbon, Enter cancels a cancelable effect with one
/// `CancelBuff`, Escape returns to world input. The shared passive-cursor
/// handler keeps the Select active window step between windows. Without
/// this plugin the ribbon draws and the icons stay unselectable.
pub struct StatusSelectionPlugin;

impl Plugin for StatusSelectionPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::{input::handle_input_system, AppPhase};
        app.add_systems(
            Update,
            status_selection_input_system
                .after(handle_input_system)
                .before(super::text_input_system)
                .run_if(in_state(AppPhase::InGame)),
        );
    }
}

fn status_selection_input_system(
    mut events: KeyEventStreams,
    bindings: Res<Bindings>,
    scene_state: Res<SceneState>,
    cmd_tx: Res<CommandTx>,
    mut mode: ResMut<InputMode>,
    mut claims: ResMut<WorldKeyClaims>,
) {
    if status_focus_is_stale(&mode, &scene_state.snapshot.status_icons) {
        *mode = InputMode::World;
        return;
    }
    let pad_synth: Vec<KeyboardInput> = events.pad.read().map(|e| e.0.clone()).collect();
    let keys: Vec<Key> = events
        .keyboard
        .read()
        .chain(pad_synth.iter())
        .filter(|ev| ev.state == ButtonState::Pressed)
        .map(|ev| ev.logical_key.clone())
        .collect();
    for key in keys {
        let InputMode::PassiveCursor(state) = &mut *mode else {
            return;
        };
        if state.focus != PassiveCursorFocus::StatusIcons
            || bindings.matches_logical(Action::SelectActiveWindow, &key)
        {
            continue;
        }
        claims.claim(&key);
        let icons = &scene_state.snapshot.status_icons;
        if let Some(next) = status_key(&key, &bindings, &mut state.status_cursor, icons, &cmd_tx.0)
        {
            *mode = next;
        }
    }
}

/// True while the status icons hold focus but no effect is left to select:
/// after the last cancel, an expiry, or a zone change.
fn status_focus_is_stale(mode: &InputMode, icons: &[u16]) -> bool {
    matches!(
        mode,
        InputMode::PassiveCursor(state)
            if state.focus == PassiveCursorFocus::StatusIcons && icons.is_empty()
    )
}

/// One key on the status icons. Returns the mode to switch to, if any.
fn status_key(
    key: &Key,
    bindings: &Bindings,
    cursor: &mut usize,
    icons: &[u16],
    cmd_tx: &Sender<AgentCommand>,
) -> Option<InputMode> {
    if icons.is_empty() {
        return Some(InputMode::World);
    }
    let last = icons.len() - 1;
    *cursor = (*cursor).min(last);
    const ROW: usize = kuluu_render::hud::status_ribbon::ICONS_PER_ROW;
    if bindings.matches_logical(Action::NavLeft, key) {
        *cursor = cursor.saturating_sub(1);
    } else if bindings.matches_logical(Action::NavRight, key) {
        *cursor = (*cursor + 1).min(last);
    } else if bindings.matches_logical(Action::NavUp, key) {
        *cursor = cursor.saturating_sub(ROW);
    } else if bindings.matches_logical(Action::NavDown, key) {
        *cursor = (*cursor + ROW).min(last);
    } else if bindings.matches_logical(Action::NavConfirm, key) {
        if let Some(&icon) = icons.get(*cursor) {
            if ffxi_vocab::status_effects::is_cancelable(icon) {
                let _ = cmd_tx.try_send(AgentCommand::CancelBuff { icon });
            }
        }
    } else if bindings.matches_logical(Action::NavCancel, key) {
        return Some(InputMode::World);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render::input_mode::PassiveCursorState;

    fn send(rx: &mut tokio::sync::mpsc::Receiver<AgentCommand>) -> Vec<AgentCommand> {
        std::iter::from_fn(|| rx.try_recv().ok()).collect()
    }

    /// Focus leaves the icons once the list is empty, and only then.
    #[test]
    fn focus_leaves_the_icons_when_the_list_empties() {
        let focused = InputMode::PassiveCursor(PassiveCursorState::fresh_status());
        assert!(status_focus_is_stale(&focused, &[]));
        assert!(!status_focus_is_stale(&focused, &[40]));
        assert!(!status_focus_is_stale(&InputMode::World, &[]));
    }

    /// Arrows clamp on the ribbon, Enter cancels a cancelable effect once,
    /// and Escape returns to world input.
    #[test]
    fn status_keys_move_cancel_once_and_leave() {
        let bindings = kuluu_render::keybinds::presets::compact1();
        let (tx, mut rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let icons = [40u16, 41];
        let mut cursor = 0;
        assert!(status_key(&Key::ArrowLeft, &bindings, &mut cursor, &icons, &tx).is_none());
        assert_eq!(cursor, 0);
        status_key(&Key::ArrowRight, &bindings, &mut cursor, &icons, &tx);
        status_key(&Key::ArrowRight, &bindings, &mut cursor, &icons, &tx);
        assert_eq!(cursor, 1, "Right clamps at the last icon");
        status_key(&Key::Enter, &bindings, &mut cursor, &icons, &tx);
        let sent = send(&mut rx);
        assert_eq!(sent.len(), 1);
        assert!(matches!(sent[0], AgentCommand::CancelBuff { icon: 41 }));
        assert!(matches!(
            status_key(&Key::Escape, &bindings, &mut cursor, &icons, &tx),
            Some(InputMode::World)
        ));
        assert!(matches!(
            status_key(&Key::ArrowLeft, &bindings, &mut cursor, &[], &tx),
            Some(InputMode::World)
        ));
    }
}
