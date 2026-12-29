//! The read-only queries a key-drive line can ask for.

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
