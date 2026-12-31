#![cfg(not(target_arch = "wasm32"))]

//! Static models for look size 4 entities that the reference does not treat
//! as transports.
//!
//! The reference builds a size 4 entity whose animation is
//! [`STATIC_MODEL_ANIMATION`] from a static model file, such as furniture,
//! instead of a transport hull. The model sits at the entity's position and
//! heading with no path playback. [`crate::transport::size4_route`] makes the
//! choice for both loaders, so the transport plugin ignores these entities.
//!
//! While an event runs, its place and turn opcodes pose the model instead: the
//! reference copies the event position and all three event angles to the actor
//! of every kind on each update (0x1008F740). Many such props wait hidden at a
//! spare place until an event stands them somewhere.
//!
//! The model is lit by the floor under it, and the auto-run generators of its
//! file run on it, as on a Mog House furnishing ([`crate::mog_house`]), which
//! is the same reference class.
//!
//! The route is chosen once, when a loader claims the entity, and
//! [`Size4ModelOwner`] records it for both loaders. The reference also reads
//! the animation once per model build. Whether a later animation change
//! rebuilds the model in the reference is not established, so neither loader
//! revisits an entity it or the other loader has claimed while the entity keeps
//! its model word. A new look releases the built model.
//!
//! [`STATIC_MODEL_ANIMATION`]: ffxi_dat::vehicle::STATIC_MODEL_ANIMATION

use bevy::prelude::*;
use bevy::tasks::{futures_lite::future, AsyncComputeTaskPool, Task};
use ffxi_dat::{vehicle::Size4Model, walk, ChunkKind, DatRoot};
use {
    crate::{
        mog_house::{read_furniture_model, FurnitureModelRead},
        transport::{
            release_stale_size4_bodies, size4_mesh_request, size4_route, spawn_size4_body,
            Size4ModelBody, Size4ModelOwner,
        },
    },
    kuluu_render_actors::cutscene_actor_state::{CutsceneActorState, EventModelPose},
    kuluu_render_core::{
        components::WorldEntity,
        coords::{ffxi_to_bevy, ffxi_to_bevy_basis},
        entity_table::EntityTable,
    },
    kuluu_render_effects::scheduler_runtime::event_model_rotation,
    kuluu_render_gfx::{
        action_assets::ActorAutoRunEffects, dat_mmb::LoadMmbRequest, dat_mzb::MzbCollisionGeometry,
    },
};

/// Event angle units, 4096 in a circle, in one step of the server's heading byte.
const EVENT_ANGLE_PER_HEADING_STEP: i32 = 4096 / 256;

/// Marks an entity whose static model has been built. Its MMB meshes, if
/// any, are spawned under its [`Size4ModelBody`] node.
#[derive(Component)]
pub(crate) struct StaticLookModel;

#[derive(Component)]
pub(crate) struct LoadingStaticLookModel {
    file_id: u32,
    task: Task<FurnitureModelRead>,
}

/// Where the model of `wire` stands. The reference turns it about z, then y, then x (0x100C4B50).
fn model_transform(wire: &kuluu_snapshot::Entity, event: Option<EventModelPose>) -> Transform {
    let event = event.unwrap_or_default();
    let [x, y, z] = event.turn;
    let turn = event_model_rotation([
        x.unwrap_or(0),
        y.unwrap_or(i32::from(wire.heading) * EVENT_ANGLE_PER_HEADING_STEP),
        z.unwrap_or(0),
    ]);
    Transform {
        translation: event.translation.unwrap_or_else(|| ffxi_to_bevy(wire.pos)),
        rotation: ffxi_to_bevy_basis() * turn,
        scale: Vec3::ONE,
    }
}

/// The MMB chunk indices of a whole model file; empty when it cannot be read.
pub(crate) fn mmb_chunks(root: &DatRoot, file_id: u32) -> Vec<usize> {
    let Some(bytes) = root
        .resolve(file_id)
        .ok()
        .and_then(|location| std::fs::read(location.path_under(root)).ok())
    else {
        return Vec::new();
    };
    walk(&bytes)
        .filter_map(Result::ok)
        .enumerate()
        .filter(|(_, chunk)| ChunkKind::from_u8(chunk.kind) == Some(ChunkKind::Mmb))
        .map(|(idx, _)| idx)
        .collect()
}

fn load_static_look_models(
    mut commands: Commands,
    entities: Res<EntityTable>,
    candidates: Query<(Entity, &WorldEntity), Without<Size4ModelOwner>>,
    mut loading: Query<(
        Entity,
        &WorldEntity,
        &Size4ModelBody,
        &mut LoadingStaticLookModel,
    )>,
    mut models: MessageWriter<LoadMmbRequest>,
    collision: Option<Res<MzbCollisionGeometry>>,
    event: Option<Res<CutsceneActorState>>,
    dat_root: Res<kuluu_render_core::dat_root::SharedDatRoot>,
) {
    let Some(root) = dat_root.get() else {
        return;
    };
    for (entity, world) in &candidates {
        // The reference builds no actor for a hidden spawn, so the route
        // reads the animation the entity carries when it is revealed.
        let Some(record) = entities.get(world.id).filter(|r| r.is_revealed()) else {
            continue;
        };
        let Some(Size4Model::Static(file_id)) =
            size4_route(record.entity.look.as_ref(), record.entity.animation)
        else {
            continue;
        };
        let Some(body) = spawn_size4_body(&mut commands, entity, record.entity.look.as_ref())
        else {
            continue;
        };
        let Some(file_id) = file_id else {
            // The reference maps this model word to no file and draws nothing.
            commands
                .entity(entity)
                .insert((Size4ModelOwner::Static, body, StaticLookModel));
            continue;
        };
        let root = root.clone();
        commands.entity(entity).insert((
            Size4ModelOwner::Static,
            body,
            LoadingStaticLookModel {
                file_id,
                task: AsyncComputeTaskPool::get()
                    .spawn(async move { read_furniture_model(&root, file_id) }),
            },
        ));
    }
    for (entity, world, body, mut pending) in &mut loading {
        let Some(read) = future::block_on(future::poll_once(&mut pending.task)) else {
            continue;
        };
        let floor = entities
            .get(world.id)
            .zip(collision.as_ref())
            .and_then(|(record, geometry)| {
                let pose = event.as_ref().and_then(|event| event.model_pose(world.id));
                geometry.lighting_at(model_transform(&record.entity, pose).translation)
            })
            .unwrap_or_default();
        for chunk_idx in read.chunks {
            models.write(LoadMmbRequest {
                light_bindings: floor.lights,
                area_id: floor.area,
                ..size4_mesh_request(pending.file_id, chunk_idx, world.id, *body)
            });
        }
        if let Some(assets) = read.effects {
            commands
                .entity(body.root)
                .try_insert(ActorAutoRunEffects { assets });
        }
        commands
            .entity(entity)
            .remove::<LoadingStaticLookModel>()
            .insert(StaticLookModel);
    }
}

fn release_stale_static_models(
    mut commands: Commands,
    entities: Res<EntityTable>,
    claimed: Query<(Entity, &WorldEntity, &Size4ModelOwner, &Size4ModelBody)>,
) {
    release_stale_size4_bodies(
        &mut commands,
        &entities,
        &claimed,
        Size4ModelOwner::Static,
        |entity| {
            entity.remove::<(LoadingStaticLookModel, StaticLookModel)>();
        },
    );
}

/// Places the model at its event or wire pose. The scene sync and the event cues
/// write a Bevy-space rotation for these entities; this pass replaces it with
/// the DAT-space basis that the attached MMB children need.
fn pose_static_look_models(
    table: Res<EntityTable>,
    event: Option<Res<CutsceneActorState>>,
    mut query: Query<(&WorldEntity, &mut Transform), With<StaticLookModel>>,
) {
    for (world, mut transform) in &mut query {
        let Some(record) = table.get(world.id) else {
            continue;
        };
        let pose = event.as_ref().and_then(|event| event.model_pose(world.id));
        *transform = model_transform(&record.entity, pose);
    }
}

/// Builds and places static models for look size 4 entities that
/// [`size4_route`] sends away from the transport loader.
pub struct StaticLookModelPlugin;

impl Plugin for StaticLookModelPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (release_stale_static_models, load_static_look_models)
                .chain()
                .after(kuluu_render_actors::scene::sync_entities_system),
        )
        .add_systems(
            PostUpdate,
            pose_static_look_models.before(bevy::transform::TransformSystems::Propagate),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::tests::{size4_app, size4_entity, update_until, EmptyRoot, SIZE4_ID};
    use crate::transport::{heading_yaw, native_model_transform, wire_native_position};
    use kuluu_render_gfx::action_assets::ActionAssets;
    use kuluu_render_gfx::dat_mzb::{ground_tests::slab_block, GroundLighting};
    use std::sync::Arc;

    fn wire() -> kuluu_snapshot::Entity {
        let mut wire = size4_entity(55, 0);
        wire.pos = kuluu_snapshot::Vec3 {
            x: 300.0,
            y: 20.0,
            z: -7.5,
        };
        wire.heading = 86;
        wire
    }

    fn assert_same(a: Transform, b: Transform) {
        assert!(a.translation.abs_diff_eq(b.translation, 1e-3), "{a:?}");
        // The event angle constant is 0.0002 radians short of a circle.
        assert!(a.rotation.angle_between(b.rotation) < 1e-3, "{a:?} {b:?}");
    }

    #[test]
    fn without_an_event_a_prop_stands_at_its_wire_pose() {
        let wire = wire();
        assert_same(
            model_transform(&wire, None),
            native_model_transform(wire_native_position(wire.pos), heading_yaw(wire.heading)),
        );
    }

    /// The z turn takes the model's x axis to DAT y, and the x turn takes it on to DAT z.
    #[test]
    fn an_event_turns_a_prop_about_z_before_x() {
        let turned = model_transform(
            &wire(),
            Some(EventModelPose {
                translation: Some(Vec3::ONE),
                turn: [Some(1024), Some(0), Some(1024)],
            }),
        );
        assert_eq!(turned.translation, Vec3::ONE);
        let dat_z = ffxi_to_bevy_basis() * Vec3::Z;
        assert!((turned.rotation * Vec3::X).abs_diff_eq(dat_z, 1e-3));
    }

    /// Zone 245 event 20089 stands hidden props of the server in a room and lights them there.
    #[test]
    fn a_prop_follows_the_event_and_returns_to_its_wire_pose() {
        let root = EmptyRoot::new("event-pose");
        let (mut app, prop) = size4_app(&root, true, 55, 0);
        app.world_mut()
            .resource_mut::<EntityTable>()
            .upsert(&wire());
        let lit = GroundLighting {
            area: 7,
            lights: [Some(11), None, None, None],
        };
        let mut room = slab_block(&[(0.0, Vec3::Y)]);
        room.tri_lighting = vec![Some(lit); 2];
        app.insert_resource(MzbCollisionGeometry::from_block(room));
        let mut event = CutsceneActorState::default();
        event.place_model(SIZE4_ID, Vec3::new(1.0, 0.0, -2.0), 1376);
        app.insert_resource(event);
        update_until(&mut app, |world| {
            world.get::<StaticLookModel>(prop).is_some()
        });
        let body = app.world().get::<Size4ModelBody>(prop).unwrap().root;
        app.world_mut()
            .entity_mut(prop)
            .remove::<StaticLookModel>()
            .insert(LoadingStaticLookModel {
                file_id: 62933,
                task: AsyncComputeTaskPool::get().spawn(async {
                    FurnitureModelRead {
                        chunks: vec![2],
                        effects: Some(Arc::new(ActionAssets::default())),
                    }
                }),
            });
        update_until(&mut app, |world| {
            world.get::<ActorAutoRunEffects>(body).is_some()
        });
        let request = app
            .world_mut()
            .resource_mut::<Messages<LoadMmbRequest>>()
            .drain()
            .next()
            .expect("the mesh of the prop");
        assert_eq!((request.file_id, request.chunk_idx), (62933, 2));
        assert_eq!(request.parent, Some(body));
        assert_eq!((request.area_id, request.light_bindings), (7, lit.lights));

        app.update();
        let drawn = |app: &App| *app.world().get::<Transform>(prop).unwrap();
        assert_same(
            drawn(&app),
            native_model_transform(
                Vec3::new(1.0, 0.0, 2.0),
                1376.0 * std::f32::consts::TAU / 4096.0,
            ),
        );
        app.world_mut().resource_mut::<CutsceneActorState>().clear();
        app.update();
        assert_same(drawn(&app), model_transform(&wire(), None));
    }
}
