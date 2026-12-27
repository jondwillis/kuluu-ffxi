use bevy::prelude::*;
use kuluu_render::SceneState;

use crate::view_native::AppPhase;

use super::commands_row_memory::CommandsRowMemory;
use super::{text_input_system, InputMode};

/// Owns the menu side of the server lock.
pub(crate) struct FrozenMenusPlugin;

impl Plugin for FrozenMenusPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            close_menus_while_locked
                .after(text_input_system)
                .run_if(in_state(AppPhase::InGame)),
        );
    }
}

/// While the server locks the player the reference closes open menus and its
/// menu key opens none, as observed around a treasure chest trade.
pub(crate) fn close_menus_while_locked(
    scene: Res<SceneState>,
    mut mode: ResMut<InputMode>,
    memory: Option<ResMut<CommandsRowMemory>>,
) {
    if scene.snapshot.self_server_locked() && matches!(*mode, InputMode::Menu(_)) {
        if let Some(mut memory) = memory {
            memory.store_forced_close(&mode);
        }
        *mode = InputMode::World;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_native::text_input::{MenuKind, MenuStack};

    #[test]
    fn a_frozen_player_has_no_open_menu_until_the_flag_clears() {
        let mut app = App::new();
        app.insert_resource(InputMode::Menu(MenuStack::direct(MenuKind::Map)))
            .init_resource::<SceneState>()
            .add_systems(Update, close_menus_while_locked);
        app.update();
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::Menu(_)
        ));
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_frozen = true;
        app.update();
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::World
        ));
    }
}
