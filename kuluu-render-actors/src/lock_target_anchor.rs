//! The height a lock-on aims at above its target's feet. The reference samples a posed point of the
//! target ([`lock_point`]) when the lock starts and keeps that height through later posture
//! changes; a new lock samples again (docs/first-person-eye-pose.md, "Lock-activation sampling").
//! The points that a routine sets, [`LockPoint`] and [`CameraPoint`], are here too
//! (docs/charts/effects-stages-and-commands-ignored.md, "Body stages").

use bevy::prelude::*;
use ffxi_dat::cib::MovementType;
use ffxi_dat::skel::standard_position;
use kuluu_render_core::components::{MountedRider, WorldEntity};
use kuluu_render_core::lock_on::LockOn;
use kuluu_render_core::snapshot::SceneState;
use kuluu_snapshot::{EntityLook, SceneSnapshot};

use crate::ffxi_actor_render::{FfxiRenderActor, FfxiRenderRoot};

/// The share of the head point that a lock aims at on a sliding or large body
/// (`FFXiMain.dll retail-2026-11` RVA 0xD6719).
const LOW_BODY_SHARE: f32 = 0.8;

/// The skeleton reference that [`LOW_BODY_SHARE`] applies to.
const LOW_BODY_POINT: usize = 5;

/// The share of the aimed height that a Tarutaru player's lock takes
/// (`FFXiMain.dll retail-2026-11` RVA 0xC549C and 0xC551C).
const TARUTARU_LOCK_SHARE: f32 = 0.8;

const TARUTARU_RACES: std::ops::RangeInclusive<u8> = 5..=6;

/// The skeleton reference that a lock on the actor aims at, from stage 0xAD.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LockPoint {
    pub reference: u8,
    /// The model root that ran the stage. The point ends with that model.
    pub root: Entity,
}

/// The skeleton reference whose height the free camera looks at while it follows the actor, from
/// stage 0xBD. Without it the camera looks at a share of the body height.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct CameraPoint {
    pub reference: u8,
    /// The model root that ran the stage. The point ends with that model.
    pub root: Entity,
}

impl LockPoint {
    /// The skeleton reference while the actor still draws the model that set it.
    pub fn on(&self, root: &FfxiRenderRoot) -> Option<usize> {
        (self.root == root.0).then_some(usize::from(self.reference))
    }
}

impl CameraPoint {
    /// The skeleton reference while the actor still draws the model that set it.
    pub fn on(&self, root: &FfxiRenderRoot) -> Option<usize> {
        (self.root == root.0).then_some(usize::from(self.reference))
    }
}

/// The skeleton reference that a lock aims at, and the share of its height it takes. `own` is the
/// target's [`LockPoint`].
pub fn lock_point(movement: MovementType, own: Option<usize>) -> (usize, f32) {
    match (own, movement) {
        (Some(reference), _) => (reference, 1.0),
        (None, MovementType::Sliding | MovementType::Large) => (LOW_BODY_POINT, LOW_BODY_SHARE),
        (None, _) => (standard_position::CHEST, 1.0),
    }
}

/// The share of the aimed height that the player's own race takes. A costume has no race.
pub fn own_lock_share(snapshot: &SceneSnapshot) -> f32 {
    let look = snapshot
        .entities
        .iter()
        .find(|entity| Some(entity.id) == snapshot.self_char_id)
        .and_then(|own| own.drawn_look());
    match look {
        Some(EntityLook::Equipped { race, .. }) if TARUTARU_RACES.contains(&race) => {
            TARUTARU_LOCK_SHARE
        }
        _ => 1.0,
    }
}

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
        Option<&LockPoint>,
        Has<MountedRider>,
    )>,
    actors: Query<(&FfxiRenderActor, &Transform)>,
    mut anchor: ResMut<LockTargetAnchor>,
) {
    let locked = lock_on
        .and_then(|lock| lock.target_id)
        .and_then(|id| targets.iter().find(|(_, world, ..)| world.id == id));
    let Some((entity, world, root, own, mounted)) = locked else {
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
    let own = root.zip(own).and_then(|(root, own)| own.on(root));
    let share = scene
        .as_ref()
        .map_or(1.0, |scene| own_lock_share(&scene.snapshot));
    let sample = sample_of(actor, local, own, share);
    if sample != Sample::Pending {
        anchor.sample = sample;
    }
}

/// `local` is the render actor's transform under the scene entity, whose origin is the feet. `own`
/// is the target's [`LockPoint`], and `player_share` is [`own_lock_share`].
fn sample_of(
    actor: &FfxiRenderActor,
    local: &Transform,
    own: Option<usize>,
    player_share: f32,
) -> Sample {
    if !actor.pose_evaluated() || actor.world_pose().is_empty() {
        return Sample::Pending;
    }
    let (slot, share) = lock_point(actor.movement_type(), own);
    actor
        .standard_point(slot)
        .map(|point| local.transform_point(point).y * share * player_share)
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
            actor(1.3, LOW_BODY_POINT, MovementType::Large),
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

    #[test]
    fn a_sliding_or_large_target_is_aimed_at_a_share_of_its_head_point() {
        for movement in [MovementType::Sliding, MovementType::Large] {
            let (mut world, _, model) = world();
            world
                .entity_mut(model)
                .insert(actor(2.0, LOW_BODY_POINT + 1, movement));
            assert_rise(&mut world, 1.6);
        }
    }

    #[test]
    fn the_point_that_a_routine_set_replaces_the_default_until_the_model_changes() {
        let own = 2;
        assert_eq!(lock_point(MovementType::Large, Some(own)), (own, 1.0));
        let (mut world, target, model) = world();
        world
            .entity_mut(model)
            .insert(actor(1.3, own + 1, MovementType::Walking));
        let point = |root| LockPoint {
            reference: own as u8,
            root,
        };
        world.entity_mut(target).insert(point(target));
        assert_eq!(sampled(&mut world), None, "another model set the point");
        world.resource_mut::<LockTargetAnchor>().sample = Sample::Pending;
        world.entity_mut(target).insert(point(model));
        assert_rise(&mut world, 1.3);
    }

    #[test]
    fn a_tarutaru_player_aims_lower_and_a_costume_does_not() {
        let mut own = crate::scene::tests::pc_entity(1, false);
        own.look = Some(EntityLook::Equipped {
            face: 0,
            race: 6,
            head: 0,
            body: 0,
            hands: 0,
            legs: 0,
            feet: 0,
            main: 0,
            sub: 0,
            ranged: 0,
        });
        let mut snapshot = SceneSnapshot {
            self_char_id: Some(1),
            entities: vec![own],
            ..Default::default()
        };
        assert_eq!(own_lock_share(&snapshot), TARUTARU_LOCK_SHARE);
        snapshot.entities[0].costume = Some(1072);
        assert_eq!(own_lock_share(&snapshot), 1.0);
        snapshot.self_char_id = None;
        assert_eq!(own_lock_share(&snapshot), 1.0);
    }
}
