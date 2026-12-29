//! Registers the Maze Monger picker's keys, state and view publication.

use bevy::prelude::*;
use kuluu_render::hud::maze_monger::{
    MazeCellClicked, MazeFilterClicked, MazePageRows, MazePickerView, MazeRowClicked,
};
use kuluu_render::hud::menu::MenuRowActivated;

use super::super::{MenuConfirmOwners, MenuKind};
use super::input::{self, MazeSession};

/// The item menu asks for the picker on the tabula in this inventory slot.
#[derive(Resource, Debug, Default)]
pub struct MazePickerRequest(pub Option<PickerTarget>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PickerTarget {
    pub container: u8,
    pub index: u8,
    pub item_no: u16,
}

/// Owns the tabula picker. Items' Use on a tabula opens it (the item menu reads
/// [`MazePickerRequest`], so without this plugin Use stays an item use), an
/// event's 0x71 tabula view draws it read-only, and closing a changed tabula
/// sends c2s 0x0D8.
pub struct MazeMongerPlugin;

impl Plugin for MazeMongerPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::{input::handle_input_system, AppPhase};
        app.init_resource::<MazePickerRequest>()
            .init_resource::<MazeSession>()
            .init_resource::<MazePickerView>()
            .init_resource::<MazePageRows>()
            .init_resource::<MenuConfirmOwners>()
            .add_message::<MenuRowActivated>()
            .add_message::<MazeRowClicked>()
            .add_message::<MazeCellClicked>()
            .add_message::<MazeFilterClicked>()
            .add_message::<kuluu_render::audio::SfxEvent>()
            .add_systems(
                Update,
                (
                    input::maze_input_system
                        .after(handle_input_system)
                        .before(super::super::text_input_system)
                        .before(super::super::mouse_nav_dispatch_system),
                    input::publish_view.after(super::super::text_input_system),
                )
                    .chain()
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(OnExit(AppPhase::InGame), input::reset);
        app.world_mut()
            .resource_mut::<MenuConfirmOwners>()
            .register(|kind| kind == MenuKind::MazeTabula);
    }
}
