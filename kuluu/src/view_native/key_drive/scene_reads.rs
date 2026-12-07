//! Replies to the reads that need only the published scene or the Config values.

use super::{chat_log, clock_hold, config, entities, recasts};

/// One of the reads answered from the scene snapshot or the Config values.
#[derive(Debug)]
pub(super) enum Read {
    Recasts,
    Entities,
    ChatLog { since: u64, limit: usize },
    Config,
    ClockHold,
}

impl Read {
    pub(super) fn reply(
        self,
        scene: Option<&kuluu_render::SceneState>,
        controls: &super::HostControlRequests,
    ) -> serde_json::Value {
        let snapshot = scene.map(|scene| &scene.snapshot);
        match self {
            Self::Recasts => recasts::reading(scene),
            Self::Entities => entities::response(snapshot),
            Self::ChatLog { since, limit } => chat_log::response(snapshot, since, limit),
            Self::Config => config::response(controls.config_values.as_deref()),
            Self::ClockHold => clock_hold::reading(controls),
        }
    }
}
