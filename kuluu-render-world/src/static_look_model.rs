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
    crate::transport::{
        heading_yaw, native_model_transform, release_stale_size4_bodies, size4_mesh_request,
        size4_route, spawn_size4_body, wire_native_position, Size4ModelBody, Size4ModelOwner,
    },
    kuluu_render_core::{components::WorldEntity, entity_table::EntityTable},
    kuluu_render_gfx::dat_mmb::LoadMmbRequest,
};

/// Marks an entity whose static model has been built. Its MMB meshes, if
/// any, are spawned under its [`Size4ModelBody`] node.
#[derive(Component)]
pub(crate) struct StaticLookModel;

#[derive(Component)]
pub(crate) struct LoadingStaticLookModel {
    file_id: u32,
    task: Task<Vec<usize>>,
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
                task: AsyncComputeTaskPool::get().spawn(async move { mmb_chunks(&root, file_id) }),
            },
        ));
    }
    for (entity, world, body, mut pending) in &mut loading {
        let Some(chunks) = future::block_on(future::poll_once(&mut pending.task)) else {
            continue;
        };
        for chunk_idx in chunks {
            models.write(size4_mesh_request(
                pending.file_id,
                chunk_idx,
                world.id,
                *body,
            ));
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

/// Places the model at the wire position and heading. The scene sync writes a
/// Bevy-space rotation for these entities; this pass replaces it with the
/// DAT-space basis that the attached MMB children need.
fn pose_static_look_models(
    table: Res<EntityTable>,
    mut query: Query<(&WorldEntity, &mut Transform), With<StaticLookModel>>,
) {
    for (world, mut transform) in &mut query {
        let Some(record) = table.get(world.id) else {
            continue;
        };
        let wire = &record.entity;
        *transform =
            native_model_transform(wire_native_position(wire.pos), heading_yaw(wire.heading));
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
