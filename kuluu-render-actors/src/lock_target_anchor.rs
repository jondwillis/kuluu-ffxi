//! The height a lock-on aims at above its target's feet. The reference samples the target's posed
//! chest point when the lock starts and keeps that height through later posture changes; a new
//! lock samples again (docs/first-person-eye-pose.md, "Lock-activation sampling").

use bevy::prelude::*;
use ffxi_dat::cib::MovementType;
use ffxi_dat::skel::standard_position;
use kuluu_render_core::components::{MountedRider, WorldEntity};
use kuluu_render_core::lock_on::LockOn;
use kuluu_render_core::snapshot::SceneState;

use crate::ffxi_actor_render::{FfxiRenderActor, FfxiRenderRoot};

/// What one lock has learned about its target.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
enum Sample {
    /// The target's model has not been posed yet.
    #[default]
    Pending,
    /// Rise of the posed chest point above the target's feet.
    Rise(f32),
    /// No recorded rule covers this target, so the lock keeps the consumer's own height.
    Unsupported,
}

/// The lock the sample belongs to: target id, the target's scene entity, zone and zone generation.
type LockKey = (u32, Entity, Option<u16>, u64);

#[derive(Resource, Debug, Default)]
pub struct LockTargetAnchor {
    key: Option<LockKey>,
    sample: Sample,
}

impl LockTargetAnchor {
    /// The sampled rise for a lock on `target_id`; None while there is no sample, so the consumer
    /// keeps its own height.
    pub fn rise_for(&self, target_id: u32) -> Option<f32> {
        match (self.key, self.sample) {
            (Some((id, ..)), Sample::Rise(rise)) if id == target_id => Some(rise),
            _ => None,
        }
    }
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LockTargetAnchorSet;

/// Publishes [`LockTargetAnchor`]. Without this plugin a lock keeps the consumer's fixed height.
pub struct LockTargetAnchorPlugin;

impl Plugin for LockTargetAnchorPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LockTargetAnchor>().add_systems(
            Update,
            sample_lock_target_anchor.in_set(LockTargetAnchorSet),
        );
    }
}

fn sample_lock_target_anchor(
    lock_on: Option<Res<LockOn>>,
    scene: Option<Res<SceneState>>,
    targets: Query<(
        Entity,
        &WorldEntity,
        Option<&FfxiRenderRoot>,
        Has<MountedRider>,
    )>,
    actors: Query<(&FfxiRenderActor, &Transform)>,
    mut anchor: ResMut<LockTargetAnchor>,
) {
    let locked = lock_on
        .and_then(|lock| lock.target_id)
        .and_then(|id| targets.iter().find(|(_, world, ..)| world.id == id));
    let Some((entity, world, root, mounted)) = locked else {
        if anchor.key.is_some() {
            *anchor = LockTargetAnchor::default();
        }
        return;
    };
    let zone = scene.as_ref().and_then(|scene| scene.snapshot.zone_id);
    let generation = scene
        .as_ref()
        .map_or(0, |scene| scene.snapshot.zone_generation);
    let key = Some((world.id, entity, zone, generation));
    if anchor.key != key {
        *anchor = LockTargetAnchor {
            key,
            sample: Sample::Pending,
        };
    }
    if anchor.sample != Sample::Pending {
        return;
    }
    if mounted {
        anchor.sample = Sample::Unsupported;
        return;
    }
    let Some((actor, local)) = root.and_then(|root| actors.get(root.0).ok()) else {
        return;
    };
    let sample = sample_of(actor, local);
    if sample != Sample::Pending {
        anchor.sample = sample;
    }
}

/// `local` is the render actor's transform under the scene entity, whose origin is the feet.
fn sample_of(actor: &FfxiRenderActor, local: &Transform) -> Sample {
    if !actor.pose_evaluated() || actor.world_pose().is_empty() {
        return Sample::Pending;
    }
    // The reference has another branch for these movement types that no trial has observed.
    if matches!(
        actor.movement_type(),
        MovementType::Sliding | MovementType::Large
    ) {
        return Sample::Unsupported;
    }
    actor
        .standard_point(standard_position::CHEST)
        .map(|point| local.transform_point(point).y)
        .filter(|rise| rise.is_finite())
        .map_or(Sample::Unsupported, Sample::Rise)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ffxi_actor_render::{render_actor_with_movement_for_test, MotionSlot};
    use bevy::ecs::system::RunSystemOnce;
    use ffxi_dat::datid::DatId;
    use ffxi_dat::skel::{Joint, JointReference, Skeleton};
    use kuluu_render_core::coords::ffxi_to_bevy_basis;
    use kuluu_snapshot::EntityKind;

    const TARGET: u32 = 7;

    /// A posed one-joint model whose chest reference sits `rise` above the root. DAT space points
    /// down, so the offset is negative. `references` below the chest slot leaves it out.
    fn actor(rise: f32, references: usize, movement: MovementType) -> FfxiRenderActor {
        let reference = JointReference {
            index: 0,
            rotation: [0.0; 3],
            position_offset: [0.0, -rise, 0.0],
        };
        let skeleton = Skeleton {
            id: DatId::from_str("0000"),
            joints: vec![Joint {
                rotation: [0.0, 0.0, 0.0, 1.0],
                translation: [0.0; 3],
                parent: None,
            }],
            references: vec![reference; references],
            bounding_boxes: Vec::new(),
            look_at_limits: Vec::new(),
        };
        let mut actor =
            render_actor_with_movement_for_test(skeleton, vec![Mat4::IDENTITY], movement);
        actor.motion_slot = MotionSlot::Filled;
        actor
    }

    fn standing(rise: f32) -> FfxiRenderActor {
        actor(rise, standard_position::CHEST + 1, MovementType::Walking)
    }

    fn world() -> (World, Entity, Entity) {
        let mut world = World::new();
        world.init_resource::<LockTargetAnchor>();
        world.init_resource::<SceneState>();
        world.insert_resource(LockOn {
            target_id: Some(TARGET),
            ..Default::default()
        });
        let model = world
            .spawn(Transform::from_rotation(ffxi_to_bevy_basis()))
            .id();
        let target = world
            .spawn((
                WorldEntity {
                    id: TARGET,
                    act_index: 7,
                    kind: EntityKind::Mob,
                },
                FfxiRenderRoot(model),
            ))
            .id();
        (world, target, model)
    }

    fn sampled(world: &mut World) -> Option<f32> {
        world.run_system_once(sample_lock_target_anchor).unwrap();
        world.resource::<LockTargetAnchor>().rise_for(TARGET)
    }

    fn assert_rise(world: &mut World, rise: f32) {
        let got = sampled(world).expect("a sample");
        assert!((got - rise).abs() < 1e-4, "{got} is not {rise}");
    }

    #[test]
    fn the_lock_keeps_the_height_it_sampled_until_it_is_made_again() {
        let (mut world, _, model) = world();
        world.entity_mut(model).insert(standing(1.3));
        assert_rise(&mut world, 1.3);
        world.entity_mut(model).insert(standing(0.68));
        assert_rise(&mut world, 1.3);

        world.resource_mut::<LockOn>().target_id = None;
        assert_eq!(sampled(&mut world), None);
        world.resource_mut::<LockOn>().target_id = Some(TARGET);
        assert_rise(&mut world, 0.68);

        world.entity_mut(model).insert(standing(1.1));
        world.resource_mut::<SceneState>().snapshot.zone_generation += 1;
        assert_rise(&mut world, 1.1);
    }

    #[test]
    fn a_target_without_a_posed_model_is_sampled_once_it_has_one() {
        let (mut world, _, model) = world();
        assert_eq!(sampled(&mut world), None);
        let mut unposed = standing(1.3);
        unposed.motion_slot = MotionSlot::Unrequested;
        world.entity_mut(model).insert(unposed);
        assert_eq!(sampled(&mut world), None);
        world.entity_mut(model).insert(standing(1.3));
        assert_rise(&mut world, 1.3);
    }

    #[test]
    fn uncovered_targets_publish_no_height() {
        for uncovered in [
            actor(1.3, standard_position::CHEST, MovementType::Walking),
            actor(1.3, standard_position::CHEST + 1, MovementType::Sliding),
            actor(1.3, standard_position::CHEST + 1, MovementType::Large),
            standing(f32::NAN),
        ] {
            let (mut world, _, model) = world();
            world.entity_mut(model).insert(uncovered);
            assert_eq!(sampled(&mut world), None);
        }
        let (mut world, target, model) = world();
        world.entity_mut(model).insert(standing(1.3));
        world.entity_mut(target).insert(MountedRider);
        assert_eq!(sampled(&mut world), None);
        world.entity_mut(target).remove::<MountedRider>();
        assert_eq!(sampled(&mut world), None, "decided when the lock started");
    }
}
