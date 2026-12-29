//! The reply to a state query that the app could not answer: each query's empty reading with a status.

use super::{
    actor_joints, body_overlay, chat_log, chat_sources_response, clock_hold, config,
    distortion_draws, draw_lights, effect_draws, entities, event_actors, event_state, fog_range,
    menu_stack, model_draws, moon_screen, particle_census, point_lights, recasts, routine_census,
    routine_clock, screen_colour, sun_screen, transport_pose, unity_info, world_input_response,
    zone_lod, StateQuery,
};

pub(super) fn response(query: StateQuery, status: &str) -> serde_json::Value {
    let mut response = match query {
        StateQuery::Rumble(_) => serde_json::json!({"query":"rumble","events":[]}),
        StateQuery::ChatSources => chat_sources_response(None),
        StateQuery::ZoneLod(placement) => zone_lod::response(None, placement),
        StateQuery::ParticleCensus { filter, elements } => {
            particle_census::response(None, None, None, filter, elements)
        }
        StateQuery::DistortionDraws => distortion_draws::response(None),
        StateQuery::EffectDraws => effect_draws::response(None, None),
        StateQuery::SunScreen => sun_screen::response(None, None),
        StateQuery::MoonScreen => moon_screen::response(None, None, false, None),
        StateQuery::ClockHold => clock_hold::response(None),
        StateQuery::EventActors => event_actors::unavailable(),
        StateQuery::RoutineClock => routine_clock::response(None),
        StateQuery::RoutineCensus(filter) => routine_census::response(None, None, filter),
        StateQuery::BodyOverlay => body_overlay::response(std::iter::empty(), None),
        StateQuery::ModelDraws => model_draws::unavailable(),
        StateQuery::ActorJoints(id) => actor_joints::status(id, "resources_unavailable"),
        StateQuery::TransportPose => transport_pose::unavailable(),
        StateQuery::FogRange => fog_range::unavailable(),
        StateQuery::PointLights => point_lights::response(None),
        StateQuery::DrawLights(_) => draw_lights::unavailable(),
        StateQuery::ScreenColour => screen_colour::unavailable(),
        StateQuery::MenuStack => menu_stack::response(None, None, false, None, None),
        StateQuery::UnityInfo => unity_info::response(None, None, None),
        StateQuery::Recasts => recasts::response(None, 0),
        StateQuery::Entities => entities::response(None, |_| None),
        StateQuery::EventState => event_state::response(None, None, &Default::default()),
        StateQuery::ChatLog { since, limit } => chat_log::response(
            None,
            None,
            chat_log::Toasts {
                lines: &[],
                pushed: 0,
                held: None,
            },
            since,
            limit,
        ),
        StateQuery::Config => config::response(None),
        StateQuery::WorldInput => {
            let mut response = world_input_response(None, None, None, None, None);
            response["source"] = serde_json::Value::Null;
            response["selected_entity_status"] = serde_json::Value::Null;
            response
        }
    };
    response["status"] = serde_json::Value::String(status.into());
    response
}
