//! The Ballista and Brenner scoreboard, shown while the player's allegiance is
//! a match team. The values are s2c 0x0E6 mode 2 and the Gate Breach bit of
//! s2c 0x037 (docs/ballista-brenner-match-research-20261202.md).

mod model;
mod plugin;
mod view;

pub use model::{ConflictView, Crest, Flammes};
pub use plugin::ConflictScoreboardPlugin;
pub use view::ConflictScoreboard;

#[cfg(test)]
mod tests;
