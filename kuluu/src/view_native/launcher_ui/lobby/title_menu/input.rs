//! Title menu input: keys and pad move the cursor and act on its row.

use bevy::input::keyboard::KeyboardInput;
use bevy::prelude::*;

use super::super::input;
use super::super::title_config::TitleConfigOpen;
use super::super::RosterMode;
use super::model::{TitleAction, TitleCursor};
use crate::view_native::gamepad_input::LauncherNav;
use crate::view_native::launcher_ui::LauncherState;

pub(super) fn title_keys_system(
    mut keys: MessageReader<KeyboardInput>,
    mut pad: MessageReader<LauncherNav>,
    mut cursor: ResMut<TitleCursor>,
    mut commands: Commands,
    mut next: ResMut<NextState<LauncherState>>,
    mut exit: MessageWriter<AppExit>,
    config: Option<Res<TitleConfigOpen>>,
) {
    let pressed = input::read(&mut keys, &mut pad);
    if config.is_some() {
        return;
    }
    for key in pressed {
        if let Some(action) = cursor.apply(key) {
            perform(action, &mut commands, &mut next, &mut exit);
            return;
        }
    }
}

/// Carries out a row's action. Pointer clicks share it with the keys.
pub(super) fn perform(
    action: TitleAction,
    commands: &mut Commands,
    next: &mut NextState<LauncherState>,
    exit: &mut MessageWriter<AppExit>,
) {
    match action {
        TitleAction::Roster(mode) => {
            commands.insert_resource(mode);
            next.set(LauncherState::CharList);
        }
        TitleAction::Open(state) => {
            commands.insert_resource(RosterMode::Play);
            next.set(state);
        }
        TitleAction::OpenConfig => {
            commands.insert_resource(TitleConfigOpen);
        }
        TitleAction::Exit => {
            exit.write(AppExit::Success);
        }
    }
}
