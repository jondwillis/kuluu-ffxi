//! Records the agent socket `motion_trace` samples from live render actors.
//!
//! While a trace runs, this system reads each traced actor's motion playback
//! after the pose update and pushes one sample per frame. It never changes
//! actor state, and the baseline render path does not depend on it.

use bevy::diagnostic::FrameCount;
use bevy::prelude::*;
use kuluu_render::actor_motion::ActorMotionSystems;
use kuluu_render::combat_stance::EntityPrediction;
use kuluu_render::ffxi_actor_render::{FfxiRenderActor, MotionPlaybackSample};
use kuluu_session::motion_trace::{
    host_seconds, MotionTraceActor, MotionTraceLayer, MotionTracePlace, MotionTraceSample,
    MotionTraceStage,
};

/// Feeds the `motion_trace` socket command.
pub struct MotionTracePlugin;

impl Plugin for MotionTracePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, record_motion_trace.after(ActorMotionSystems::Pose));
    }
}

fn trace_actor(
    id: u32,
    playback: MotionPlaybackSample,
    place: Option<MotionTracePlace>,
) -> MotionTraceActor {
    MotionTraceActor {
        id,
        place,
        stage: playback.stage.map(|stage| MotionTraceStage {
            clip: stage.clip.as_str(),
            loop_limit: stage.loop_limit,
            unlimited: stage.unlimited,
        }),
        layers: playback
            .layers
            .into_iter()
            .map(|layer| MotionTraceLayer {
                slot: layer.slot,
                clip: layer.clip.as_str(),
                frame: layer.frame,
                extent: layer.extent,
                custom_extent: layer.custom_extent,
                loops_completed: layer.loops_completed,
                loop_limit: layer.loop_limit,
                finished: layer.finished,
                blending: layer.blending,
            })
            .collect(),
    }
}

fn record_motion_trace(
    handle: Option<Res<super::DebugControlHandle>>,
    frame: Option<Res<FrameCount>>,
    prediction: Option<Res<EntityPrediction>>,
    actors: Query<(&FfxiRenderActor, Option<&GlobalTransform>)>,
) {
    let Some(handle) = handle else {
        return;
    };
    let Ok(mut ctrl) = handle.0.lock() else {
        return;
    };
    let trace = ctrl.motion_trace();
    if !trace.active() {
        return;
    }
    let mut traced: Vec<MotionTraceActor> = actors
        .iter()
        .filter(|(actor, _)| trace.wants(actor.world_id))
        .map(|(actor, root)| {
            let sample = prediction
                .as_ref()
                .and_then(|prediction| prediction.by_id.get(&actor.world_id));
            let place = root.zip(sample).map(|(root, sample)| MotionTracePlace {
                drawn: root.translation().to_array(),
                arrival: sample.rendered_pos.to_array(),
                target: sample.server_pos.to_array(),
                heading: sample.target_heading,
            });
            trace_actor(actor.world_id, actor.motion_playback(), place)
        })
        .collect();
    traced.sort_by_key(|actor| actor.id);
    trace.push(MotionTraceSample {
        host_s: host_seconds(),
        frame: frame.map_or(0, |f| f.0),
        actors: traced,
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render::ffxi_actor_render::{render_actor_stub, MotionLayerSample};
    use kuluu_session::debug_control::DebugControl;
    use kuluu_session::motion_trace::MotionTraceOp;

    fn app_with_trace() -> (App, kuluu_session::debug_control::SharedDebugControl) {
        let ctrl = DebugControl::new_shared();
        let mut app = App::new();
        app.insert_resource(super::super::DebugControlHandle(ctrl.clone()))
            .add_plugins(MotionTracePlugin);
        app.world_mut().spawn(render_actor_stub(11));
        app.world_mut().spawn(render_actor_stub(12));
        (app, ctrl)
    }

    #[test]
    fn no_samples_are_recorded_until_a_trace_starts() {
        let (mut app, ctrl) = app_with_trace();
        app.update();
        let reply =
            ctrl.lock()
                .unwrap()
                .motion_trace()
                .apply(MotionTraceOp::Read, None, None, false);
        assert!(reply.samples.is_empty());
    }

    #[test]
    fn a_running_trace_records_only_the_selected_actors() {
        let (mut app, ctrl) = app_with_trace();
        ctrl.lock().unwrap().motion_trace().apply(
            MotionTraceOp::Start,
            Some(vec![12]),
            None,
            false,
        );
        app.update();
        app.update();
        let reply =
            ctrl.lock()
                .unwrap()
                .motion_trace()
                .apply(MotionTraceOp::Read, None, None, false);
        assert_eq!(reply.samples.len(), 2);
        let ids: Vec<u32> = reply.samples[0].actors.iter().map(|a| a.id).collect();
        assert_eq!(ids, vec![12]);
        assert!(reply.samples[1].host_s >= reply.samples[0].host_s);
    }

    #[test]
    fn a_layer_keeps_its_clip_name_and_loop_count() {
        let playback = MotionPlaybackSample {
            stage: None,
            layers: vec![MotionLayerSample {
                slot: 1,
                clip: ffxi_dat::datid::DatId::from_str("aa01"),
                frame: 3.0,
                extent: 12.0,
                custom_extent: false,
                loops_completed: 4,
                loop_limit: Some(5),
                finished: false,
                blending: true,
            }],
        };
        let row = trace_actor(9, playback, None);
        assert_eq!(row.layers[0].clip, "aa01");
        assert_eq!(row.layers[0].loops_completed, 4);
        assert_eq!(row.layers[0].loop_limit, Some(5));
        assert!(row.layers[0].blending);
    }
}
