use super::*;

use kuluu_render::hud::friend_list::{FriendListState, FriendView, OnlineStatus};
use kuluu_render::hud::menu::MenuRowActivated;
use kuluu_session::state::{ConfigFlag, FlagChange};

/// Owns confirm on the Friend List rows and the Online Stat. choices, by key
/// and by row click. A row opens its view above the Friend List; a choice
/// sets the marked status. The shared menu keeps cursor movement and Escape,
/// and Escape returns to the row that opened the view. Left and Right move
/// the Online Stat. choice and wrap. A choice sets the marked status and
/// sends c2s 0x0DC as `/away` does: Away raises the Away flag; Online and
/// Invisible lower it, and the reference sends no other packet for Invisible
/// (artifacts/gw6l-w26, kuluu-next-gw6l).
pub struct FriendListMenuPlugin;

impl Plugin for FriendListMenuPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::{input::handle_input_system, AppPhase};
        app.init_resource::<MenuConfirmOwners>()
            .init_resource::<FriendListState>()
            .add_message::<MenuRowActivated>()
            .add_systems(
                Update,
                friend_list_input_system
                    .after(handle_input_system)
                    .before(super::text_input_system)
                    .before(super::mouse_nav_dispatch_system)
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(OnExit(AppPhase::InGame), reset_friend_status);
        app.world_mut()
            .resource_mut::<MenuConfirmOwners>()
            .register(|kind| matches!(kind, MenuKind::FriendList | MenuKind::FriendView(_)));
        app.init_resource::<crate::view_native::slash_commands::SlashCommandRegistry>();
        app.world_mut()
            .resource_mut::<crate::view_native::slash_commands::SlashCommandRegistry>()
            .register(
                "Friend List",
                crate::view_native::slash_commands::FRIEND_LIST_COMMANDS,
            )
            .unwrap_or_else(|e| panic!("FriendListMenuPlugin: {e}"));
    }
}

/// A new session starts Online until the service says otherwise.
fn reset_friend_status(mut state: ResMut<FriendListState>) {
    state.online = OnlineStatus::default();
}

fn friend_list_input_system(
    mut events: KeyEventStreams,
    mut clicks: MessageReader<MenuRowActivated>,
    bindings: Res<Bindings>,
    mut mode: ResMut<InputMode>,
    mut state: ResMut<FriendListState>,
    mut claims: ResMut<WorldKeyClaims>,
    cmd_tx: Res<CommandTx>,
) {
    let pad_synth: Vec<KeyboardInput> = events.pad.read().map(|e| e.0.clone()).collect();
    let pressed: Vec<Key> = events
        .keyboard
        .read()
        .chain(pad_synth.iter())
        .filter(|ev| ev.state == ButtonState::Pressed)
        .map(|ev| ev.logical_key.clone())
        .collect();
    let clicked: Vec<usize> = clicks.read().map(|ev| ev.slot).collect();
    let InputMode::Menu(stack) = &mut *mode else {
        return;
    };
    for key in pressed {
        let Some(level) = stack.current_mut() else {
            continue;
        };
        if level.kind == MenuKind::FriendView(FriendView::OnlineStat) {
            let step = if bindings.matches_logical(Action::NavLeft, &key) {
                -1
            } else if bindings.matches_logical(Action::NavRight, &key) {
                1
            } else {
                0
            };
            if step != 0 {
                claims.claim(&key);
                let count = OnlineStatus::ALL.len() as isize;
                level.cursor = (level.cursor as isize + step).rem_euclid(count) as usize;
                continue;
            }
        }
        if matches!(level.kind, MenuKind::FriendList | MenuKind::FriendView(_))
            && bindings.matches_logical(Action::NavConfirm, &key)
        {
            claims.claim(&key);
            confirm(stack, &mut state, &cmd_tx.0);
        }
    }
    for slot in clicked {
        let Some(level) = stack
            .current_mut()
            .filter(|l| matches!(l.kind, MenuKind::FriendList | MenuKind::FriendView(_)))
        else {
            continue;
        };
        level.cursor = slot;
        confirm(stack, &mut state, &cmd_tx.0);
    }
}

fn confirm(stack: &mut MenuStack, state: &mut FriendListState, cmd_tx: &Sender<AgentCommand>) {
    let Some(level) = stack.current() else {
        return;
    };
    match level.kind {
        MenuKind::FriendList => {
            if let Some(view) = FriendView::from_row(level.cursor) {
                stack.push(MenuKind::FriendView(view));
                // The chooser opens on the current status.
                if view == FriendView::OnlineStat {
                    if let Some(top) = stack.current_mut() {
                        top.cursor = OnlineStatus::ALL
                            .iter()
                            .position(|s| *s == state.online)
                            .unwrap_or(0);
                    }
                }
            }
        }
        MenuKind::FriendView(FriendView::OnlineStat) => {
            if let Some(status) = OnlineStatus::from_index(level.cursor) {
                state.online = status;
                let change = if status == OnlineStatus::Away {
                    FlagChange::Raise
                } else {
                    FlagChange::Lower
                };
                let _ = cmd_tx.try_send(AgentCommand::SetConfigFlag {
                    flag: ConfigFlag::Away,
                    change,
                });
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn channel() -> (
        Sender<AgentCommand>,
        tokio::sync::mpsc::Receiver<AgentCommand>,
    ) {
        tokio::sync::mpsc::channel(8)
    }

    fn at_friend_list(row: usize) -> MenuStack {
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Communication);
        stack.push(MenuKind::FriendList);
        stack.current_mut().unwrap().cursor = row;
        stack
    }

    #[test]
    fn a_row_opens_its_view_and_escape_returns_to_the_row() {
        let (tx, _rx) = channel();
        let mut state = FriendListState::default();
        let mut stack = at_friend_list(1);
        confirm(&mut stack, &mut state, &tx);
        assert_eq!(
            stack.current().unwrap().kind,
            MenuKind::FriendView(FriendView::Messages)
        );
        assert!(stack.pop());
        let top = stack.current().unwrap();
        assert_eq!((top.kind, top.cursor), (MenuKind::FriendList, 1));
    }

    #[test]
    fn the_chooser_marks_the_confirmed_status_and_reopens_on_it() {
        let (tx, mut rx) = channel();
        let mut state = FriendListState::default();
        let mut stack = at_friend_list(2);
        confirm(&mut stack, &mut state, &tx);
        assert_eq!(stack.current().unwrap().cursor, 0);
        stack.current_mut().unwrap().cursor = 1;
        confirm(&mut stack, &mut state, &tx);
        assert_eq!(state.online, OnlineStatus::Away);
        assert!(matches!(
            rx.try_recv(),
            Ok(AgentCommand::SetConfigFlag {
                flag: ConfigFlag::Away,
                change: FlagChange::Raise
            })
        ));
        stack.pop();
        confirm(&mut stack, &mut state, &tx);
        assert_eq!(stack.current().unwrap().cursor, 1);
    }
}
