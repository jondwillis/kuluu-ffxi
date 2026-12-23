use bevy::prelude::*;
use kuluu_render::SceneState;

use crate::view_native::AppPhase;

use super::{text_input_system, InputMode};

/// Owns the menu side of the server freeze flag.
pub(crate) struct FrozenMenusPlugin;

impl Plugin for FrozenMenusPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            close_menus_while_frozen
                .after(text_input_system)
                .run_if(in_state(AppPhase::InGame)),
        );
    }
}

/// While 0x037's freeze flag is set the reference closes open menus and its
/// menu key opens none, as observed around a treasure chest trade
/// (kuluu-next-f6s0.40.1).
pub(crate) fn close_menus_while_frozen(scene: Res<SceneState>, mut mode: ResMut<InputMode>) {
    if scene.snapshot.self_frozen && matches!(*mode, InputMode::Menu(_)) {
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
            .add_systems(Update, close_menus_while_frozen);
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
