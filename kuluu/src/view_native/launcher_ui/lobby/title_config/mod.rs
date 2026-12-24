mod input;
mod model;
mod plugin;
#[cfg(test)]
mod tests;
mod title_audio;
mod view;

pub(crate) use model::{LogoutDestination, TitleSettings};
pub(crate) use plugin::TitleConfigPlugin;

/// Present while the title Config window is open over the title menu.
#[derive(bevy::prelude::Resource, Debug)]
pub(crate) struct TitleConfigOpen;
