//! Skeletal matrix and root-motion selection for the existing actor pose systems.

use crate::actor_motion::{ActorMotionClockPlugin, MotionPublication, SharedMotionClock};
use bevy::app::PluginGroupBuilder;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use ffxi_actor::skeleton_instance::PosePolicy;

pub struct ActorPosePlugins;

impl PluginGroup for ActorPosePlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>()
            .add(ActorPosePlugin::default())
            .add(ActorMotionClockPlugin::default())
    }
}

#[derive(Default)]
pub struct ActorPosePlugin {
    pub policy: PosePolicy,
}

#[derive(Resource)]
struct ActorPoseSettings(PosePolicy);

impl Plugin for ActorPosePlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(ActorPoseSettings(self.policy));
    }
}

/// Keeps pose selection and frame timing together without adding another live-system parameter.
#[derive(SystemParam)]
pub struct ActorPoseContext<'w> {
    pub(crate) time: Res<'w, Time>,
    settings: Option<Res<'w, ActorPoseSettings>>,
    clock: Option<Res<'w, SharedMotionClock>>,
}

impl ActorPoseContext<'_> {
    pub(crate) fn publication(&self) -> Option<MotionPublication> {
        self.clock.as_ref().and_then(|clock| clock.publication())
    }
    pub(crate) fn policy(&self) -> PosePolicy {
        self.settings
            .as_ref()
            .map_or(PosePolicy::ACTOR_BASELINE, |settings| settings.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ffxi_actor_render::{render_actor_stub, tick_ffxi_render_actors, FfxiRenderActor};
    use crate::skinned_ffxi_material::FfxiSkinRegistry;

    #[test]
    fn omission_and_explicit_selection_share_the_existing_pose_owner() {
        for selected in [
            None,
            Some(PosePolicy::ACTOR_BASELINE),
            Some(PosePolicy::DIRECT_AFFINE),
        ] {
            let mut app = App::new();
            app.init_resource::<Time>()
                .init_resource::<FfxiSkinRegistry>();
            if let Some(policy) = selected {
                app.add_plugins(ActorPosePlugin { policy });
            }
            app.add_systems(Update, tick_ffxi_render_actors);
            let mut actor = render_actor_stub(1);
            actor.set_pose_policy(PosePolicy::DIRECT_AFFINE);
            let entity = app.world_mut().spawn(actor).id();
            app.update();
            assert_eq!(
                app.world()
                    .get::<FfxiRenderActor>(entity)
                    .unwrap()
                    .pose_policy(),
                selected.unwrap_or(PosePolicy::ACTOR_BASELINE)
            );
            app.world_mut().despawn(entity);
            app.update();
            let next = app.world_mut().spawn(render_actor_stub(2)).id();
            app.update();
            assert_eq!(
                app.world()
                    .get::<FfxiRenderActor>(next)
                    .unwrap()
                    .pose_policy(),
                selected.unwrap_or(PosePolicy::ACTOR_BASELINE)
            );
        }
    }
}
