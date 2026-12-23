//! The forced rename over the roster: a notice with OK, the name entry and the
//! server's answer. The observed order is in
//! `docs/lobby-session-paired-observations-20261201.json` (`forced-rename`).

mod model;
mod plugin;
mod view;

pub(crate) use plugin::RosterRenamePlugin;
