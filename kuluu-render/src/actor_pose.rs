//! Skeletal matrix and root-motion selection for the existing actor pose systems.

use crate::actor_motion::{
    ActorMotionClockPlugin, MotionPublication, PlatformMotionClockPlugin, SharedMotionClock,
};
use bevy::app::PluginGroupBuilder;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use ffxi_actor::animation::AnimationRoleAdmission;
use ffxi_actor::skeleton_instance::PosePolicy;

pub struct ActorPosePlugins;

impl PluginGroup for ActorPosePlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>()
            .add(ActorPosePlugin::default())
            .add(ActorMotionClockPlugin::default())
            .add(PlatformMotionClockPlugin)
            .disable::<PlatformMotionClockPlugin>()
    }
}

/// Which owner turns actor motion requests into the published pose.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum MotionProducer {
    /// The native clip chooser with its held crossfades, matched idle settling and look correction.
    #[default]
    Native,
    /// The prepared seven-role queue for every actor. The native chooser and its crossfades do not
    /// compose any pose. This selection requires a shared clock publication.
    Baseline,
}

impl std::str::FromStr for MotionProducer {
    type Err = String;

    /// Parses the launch selection `native` or `baseline`.
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "native" => Ok(Self::Native),
            "baseline" => Ok(Self::Baseline),
            other => Err(format!(
                "motion producer must be native or baseline, not {other:?}"
            )),
        }
    }
}

#[derive(Default)]
pub struct ActorPosePlugin {
    pub policy: PosePolicy,
    pub role_admission: AnimationRoleAdmission,
    pub producer: MotionProducer,
}

#[derive(Resource)]
struct ActorPoseSettings {
    policy: PosePolicy,
    role_admission: AnimationRoleAdmission,
    producer: MotionProducer,
}

impl Plugin for ActorPosePlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(ActorPoseSettings {
            policy: self.policy,
            role_admission: self.role_admission,
            producer: self.producer,
        });
        app.add_systems(
            PostUpdate,
            (suppress_invalid_pose_meshes, ApplyDeferred)
                .chain()
                .before(bevy::camera::visibility::VisibilitySystems::CalculateBounds),
        );
    }

    fn finish(&self, app: &mut App) {
        assert!(
            self.producer == MotionProducer::Native
                || app.world().contains_resource::<SharedMotionClock>(),
            "the baseline motion producer requires ActorMotionClockPlugin"
        );
    }
}

/// Retains meshes removed by the invalid-pose guard. Model replacement despawns the owning actor root.
#[derive(Component)]
struct SuppressedPoseMesh {
    owner: Entity,
    mesh: Handle<Mesh>,
}

fn suppress_invalid_pose_meshes(
    mut commands: Commands,
    actors: Query<(Entity, &crate::ffxi_actor_render::FfxiRenderActor)>,
    children: Query<&Children>,
    parents: Query<&ChildOf>,
    meshes: Query<&Mesh3d>,
    retained: Query<(Entity, &SuppressedPoseMesh)>,
) {
    for (entity, retained) in &retained {
        let mut current = entity;
        let mut visited = std::collections::HashSet::new();
        let owner = loop {
            if !visited.insert(current) {
                break None;
            }
            if let Ok((owner, actor)) = actors.get(current) {
                break Some((owner, actor));
            }
            let Ok(parent) = parents.get(current) else {
                break None;
            };
            current = parent.parent();
        };
        match owner {
            Some((owner, actor)) if owner == retained.owner => {
                if actor.pose_graph_error().is_none() {
                    // Never replace a newer mesh or alter another presentation owner's visibility.
                    if meshes.get(entity).is_err() {
                        commands
                            .entity(entity)
                            .insert(Mesh3d(retained.mesh.clone()));
                    }
                    commands.entity(entity).remove::<SuppressedPoseMesh>();
                }
            }
            _ => {
                commands.entity(entity).remove::<SuppressedPoseMesh>();
            }
        }
    }
    for (owner, actor) in &actors {
        if actor.pose_graph_error().is_none() {
            continue;
        }
        let mut pending = vec![owner];
        let mut visited = std::collections::HashSet::new();
        while let Some(entity) = pending.pop() {
            if !visited.insert(entity) {
                continue;
            }
            if entity != owner && actors.get(entity).is_ok() {
                continue;
            }
            if let Ok(children) = children.get(entity) {
                pending.extend(children.iter());
            }
            if let Ok(mesh) = meshes.get(entity) {
                commands
                    .entity(entity)
                    .insert(SuppressedPoseMesh {
                        owner,
                        mesh: mesh.0.clone(),
                    })
                    .remove::<Mesh3d>();
            }
        }
    }
}

/// Keeps pose selection and frame timing together without adding another live-system parameter.
#[derive(SystemParam)]
pub struct ActorPoseContext<'w> {
    pub(crate) time: Res<'w, Time>,
    settings: Option<Res<'w, ActorPoseSettings>>,
    clock: Option<Res<'w, SharedMotionClock>>,
    pose_gate: Option<Res<'w, crate::pose_update_gate::PoseUpdateGate>>,
    pub(crate) departures: Option<Res<'w, crate::mount_departure::MountDepartures>>,
    pub(crate) fishing: Option<Res<'w, crate::fishing_rod::FishingAnglers>>,
}

impl ActorPoseContext<'_> {
    pub(crate) fn publication(&self) -> Option<MotionPublication> {
        self.clock.as_ref().and_then(|clock| clock.publication())
    }
    pub(crate) fn pose_gate(&self) -> Option<&crate::pose_update_gate::PoseUpdateGate> {
        self.pose_gate.as_deref()
    }
    pub(crate) fn role_admission(&self) -> AnimationRoleAdmission {
        self.settings
            .as_ref()
            .map_or(AnimationRoleAdmission::ObservedSeven, |settings| {
                settings.role_admission
            })
    }
    pub(crate) fn policy(&self) -> PosePolicy {
        self.settings
            .as_ref()
            .map_or(PosePolicy::ACTOR_BASELINE, |settings| settings.policy)
    }
    pub(crate) fn producer(&self) -> MotionProducer {
        self.settings
            .as_ref()
            .map_or(MotionProducer::Native, |settings| settings.producer)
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
            Some(PosePolicy {
                nonfinite_rotation:
                    ffxi_actor::skeleton_instance::NonfiniteRotationPolicy::BindOrIdentity,
                ..PosePolicy::ACTOR_BASELINE
            }),
        ] {
            let mut app = App::new();
            app.init_resource::<Time>()
                .init_resource::<FfxiSkinRegistry>();
            if let Some(policy) = selected {
                app.add_plugins(ActorPosePlugin {
                    policy,
                    ..Default::default()
                });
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
    #[test]
    fn viewer_and_group_select_explicit_nonfinite_policy() {
        use ffxi_actor::skeleton_instance::NonfiniteRotationPolicy;
        for nonfinite_rotation in [
            NonfiniteRotationPolicy::Propagate,
            NonfiniteRotationPolicy::BindOrIdentity,
        ] {
            let policy = PosePolicy {
                nonfinite_rotation,
                ..PosePolicy::ACTOR_BASELINE
            };
            let viewer = crate::ViewerCorePlugin::<()>::default().with_pose_policy(policy);
            assert_eq!(viewer.pose_policy, policy);
            let mut app = App::new();
            app.add_plugins(ActorPosePlugins.build().set(ActorPosePlugin {
                policy,
                ..Default::default()
            }));
            assert_eq!(app.world().resource::<ActorPoseSettings>().policy, policy);
            assert!(app.is_plugin_added::<ActorPosePlugin>());
            assert!(app.is_plugin_added::<ActorMotionClockPlugin>());
        }
        assert_eq!(
            crate::ViewerCorePlugin::<()>::default()
                .pose_policy
                .nonfinite_rotation,
            NonfiniteRotationPolicy::Propagate
        );
    }

    #[test]
    fn duplicate_pose_plugin_rejects_a_second_owner_before_policy_override() {
        use ffxi_actor::skeleton_instance::NonfiniteRotationPolicy;
        let policy = PosePolicy {
            nonfinite_rotation: NonfiniteRotationPolicy::BindOrIdentity,
            ..PosePolicy::ACTOR_BASELINE
        };
        let mut app = App::new();
        app.add_plugins(ActorPosePlugin {
            policy,
            role_admission: AnimationRoleAdmission::NativeEight,
            ..Default::default()
        });
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            app.add_plugins(ActorPosePlugins);
        }));
        assert!(result.is_err());
        assert_eq!(app.world().resource::<ActorPoseSettings>().policy, policy);
        assert_eq!(
            app.world().resource::<ActorPoseSettings>().role_admission,
            AnimationRoleAdmission::NativeEight
        );
    }
    #[test]
    fn viewer_role_selection_reaches_the_existing_plugin_group() {
        for admission in [
            AnimationRoleAdmission::ObservedSeven,
            AnimationRoleAdmission::NativeEight,
        ] {
            let viewer = crate::ViewerCorePlugin::<()>::default().with_role_admission(admission);
            assert_eq!(viewer.role_admission, admission);
            let mut app = App::new();
            app.add_plugins(ActorPosePlugins.build().set(ActorPosePlugin {
                role_admission: admission,
                ..Default::default()
            }));
            assert_eq!(
                app.world().resource::<ActorPoseSettings>().role_admission,
                admission
            );
        }
        assert_eq!(
            crate::ViewerCorePlugin::<()>::default().role_admission,
            AnimationRoleAdmission::ObservedSeven
        );
    }
}
