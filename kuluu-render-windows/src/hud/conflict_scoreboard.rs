//! The Ballista and Brenner scoreboard, shown while the player's allegiance is
//! a match team. The values are s2c 0x0E6 mode 2 and the Gate Breach bit of
//! s2c 0x037 (docs/ballista-brenner-match-research-20261202.md). Zone 286 adds
//! the Base rows of s2c 0x072
//! (docs/ballista-zone286-0x072-hud-observations-implement-084c-w362-20261225.json).

mod model;
mod plugin;
mod view;

pub use model::{
    percent_fill, second_fill, BallistaView, ConflictHud, ConflictView, Crest, Flammes,
};
pub use plugin::ConflictScoreboardPlugin;
pub use view::ConflictScoreboard;

#[cfg(test)]
mod tests;
