//! The s2c 0x075 objective utility HUD: the time-limit box, the progress
//! rows or scoreboard below it, and the objective line in the top Help strip
//! (docs/objective-utility-0x075-observations-20261201.json and
//! docs/battlefield-time-limit-box-20261202.md).
//!
//! Every member reads `SceneSnapshot::objective`, which the session builds
//! packet by packet. The box and the rows share one column in the slot before
//! the status icons, below the engaged gauge. The world-space fence is
//! drawn by `kuluu_render_world::objective_fence`.

mod column;
mod countdown;
mod help;
mod model;
mod plugin;
mod progress;

pub use countdown::ObjectiveCountdownShown;
pub use help::{ObjectiveHelpReturn, ObjectiveHelpText};
pub use plugin::{
    ObjectiveCountdownPlugin, ObjectiveHelpPlugin, ObjectiveProgressPlugin,
    ObjectiveUtilityPlugins, ObjectiveUtilitySet,
};

#[cfg(test)]
mod tests;
