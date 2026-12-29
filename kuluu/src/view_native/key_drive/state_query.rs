//! The read-only queries a key-drive line can ask for.

use super::{effect_draws::Read as Draw, scene_reads, KeyMsg};

#[derive(Clone, Copy, Debug)]
pub enum StateQuery {
    Rumble(bool),
    ChatSources,
    WorldInput,
    ZoneLod(Option<[u8; 16]>),
    ParticleCensus {
        filter: Option<[u8; 4]>,
        elements: bool,
    },
    DistortionDraws,
    EffectDraws,
    SunScreen,
    MoonScreen,
    ClockHold,
    EventActors,
    RoutineClock,
    RoutineCensus(Option<[u8; 4]>),
    BodyOverlay,
    ModelDraws,
    ActorJoints(u32),
    TransportPose,
    FogRange,
    PointLights,
    DrawLights(super::draw_lights::Filter),
    ScreenColour,
    MenuStack,
    UnityInfo,
    Recasts,
    Entities,
    EventState,
    ChatLog {
        since: u64,
        limit: usize,
    },
    Config,
}

impl StateQuery {
    /// The queued message that answers this query on `reply`.
    pub(super) fn message(self, reply: tokio::sync::oneshot::Sender<serde_json::Value>) -> KeyMsg {
        match self {
            StateQuery::ChatSources => KeyMsg::ReadChatSources(reply),
            StateQuery::WorldInput => KeyMsg::ReadWorldInput(reply),
            StateQuery::ZoneLod(placement) => KeyMsg::ReadZoneLod(placement, reply),
            StateQuery::ParticleCensus { filter, elements } => {
                KeyMsg::ReadParticleCensus(filter, elements, reply)
            }
            StateQuery::DistortionDraws => KeyMsg::ReadDistortionDraws(Draw::Haze, reply),
            StateQuery::EffectDraws => KeyMsg::ReadDistortionDraws(Draw::Effects, reply),
            StateQuery::SunScreen => KeyMsg::ReadDistortionDraws(Draw::SunScreen, reply),
            StateQuery::MoonScreen => KeyMsg::ReadDistortionDraws(Draw::MoonScreen, reply),
            StateQuery::ModelDraws => KeyMsg::ReadDistortionDraws(Draw::ModelDraws, reply),
            StateQuery::ActorJoints(id) => {
                KeyMsg::ReadDistortionDraws(Draw::ActorJoints(id), reply)
            }
            StateQuery::TransportPose => KeyMsg::ReadDistortionDraws(Draw::TransportPoses, reply),
            StateQuery::PointLights => KeyMsg::ReadDistortionDraws(Draw::PointLights, reply),
            StateQuery::DrawLights(filter) => {
                KeyMsg::ReadDistortionDraws(Draw::DrawLights(filter), reply)
            }
            StateQuery::FogRange => KeyMsg::ReadDistortionDraws(Draw::FogRange, reply),
            StateQuery::ScreenColour => KeyMsg::ReadDistortionDraws(Draw::ScreenColour, reply),
            StateQuery::MenuStack => KeyMsg::ReadMenuStack(false, reply),
            StateQuery::UnityInfo => KeyMsg::ReadMenuStack(true, reply),
            StateQuery::Recasts => KeyMsg::ReadScene(scene_reads::Read::Recasts, reply),
            StateQuery::Entities => KeyMsg::ReadScene(scene_reads::Read::Entities, reply),
            StateQuery::EventState => KeyMsg::ReadScene(scene_reads::Read::EventState, reply),
            StateQuery::ChatLog { since, limit } => {
                KeyMsg::ReadScene(scene_reads::Read::ChatLog { since, limit }, reply)
            }
            StateQuery::Config => KeyMsg::ReadScene(scene_reads::Read::Config, reply),
            StateQuery::ClockHold => KeyMsg::ReadScene(scene_reads::Read::ClockHold, reply),
            StateQuery::EventActors => KeyMsg::ReadScene(scene_reads::Read::EventActors, reply),
            StateQuery::RoutineClock => KeyMsg::ReadScene(scene_reads::Read::RoutineClock, reply),
            StateQuery::RoutineCensus(filter) => {
                KeyMsg::ReadScene(scene_reads::Read::RoutineCensus(filter), reply)
            }
            StateQuery::BodyOverlay => KeyMsg::ReadScene(scene_reads::Read::BodyOverlay, reply),
            StateQuery::Rumble(clear) => KeyMsg::ReadRumble(clear, reply),
        }
    }
}
