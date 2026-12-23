//! The Maze Monger tabula picker (kuluu-next-f6s0.27.58): the client half of the
//! feature. `kuluu_render::hud::maze_monger` draws it.

mod input;
pub mod model;
mod plugin;

pub use plugin::{MazeMongerPlugin, MazePickerRequest, PickerTarget};
