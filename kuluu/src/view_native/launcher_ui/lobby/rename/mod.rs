//! The forced rename over the roster: a notice with OK, the name entry, the
//! register question and the server's answer. The observed order is in
//! `docs/lobby-session-paired-observations-20261201.json` (`forced-rename`);
//! the question and what follows it are charted in
//! `docs/charts/lobby-rename-required.md`.

mod model;
mod plugin;
mod view;

pub(crate) use plugin::RosterRenamePlugin;
