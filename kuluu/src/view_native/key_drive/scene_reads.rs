//! Replies to the reads that need only the published scene or the Config values.

use super::{
    body_overlay, chat_log, clock_hold, config, entities, event_actors, event_state, recasts,
    routine_census, routine_clock,
};

/// One of the reads answered from the scene snapshot or the Config values.
#[derive(Debug)]
pub enum Read {
    Recasts,
    Entities,
    EventState,
    ChatLog { since: u64, limit: usize },
    Config,
    ClockHold,
    RoutineClock,
    RoutineCensus(Option<[u8; 4]>),
    BodyOverlay,
    EventActors,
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
            Self::Entities => entities::response(snapshot, |id| controls.joints.actor(id)),
            Self::EventState => event_state::reading(snapshot, controls),
            Self::ChatLog { since, limit } => chat_log::response(
                snapshot,
                scene.map(|scene| &scene.chat_hidden),
                scene.map_or(
                    chat_log::Toasts {
                        lines: &[],
                        pushed: 0,
                        held: None,
                    },
                    |scene| chat_log::Toasts {
                        lines: &scene.local_toasts,
                        pushed: scene.local_toasts_pushed,
                        held: Some(&scene.chat_held),
                    },
                ),
                since,
                limit,
            ),
            Self::Config => config::response(controls.config_values.as_deref()),
            Self::ClockHold => clock_hold::reading(controls),
            Self::RoutineClock => routine_clock::reading(controls),
            Self::RoutineCensus(filter) => routine_census::reading(controls, filter),
            Self::BodyOverlay => body_overlay::reading(controls),
            Self::EventActors => event_actors::reading(controls),
        }
    }
}
