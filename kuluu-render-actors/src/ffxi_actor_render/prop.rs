//! Skeleton models that no tracked entity owns, such as a placed statue.
//!
//! The owner inserts [`PropActorLoad`] on the entity that places the model,
//! whose transform maps the model's DAT space into the world. The model is
//! drawn below that entity, plays its idle motion, runs its auto-run effects
//! and despawns with it.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::tasks::{futures_lite::future, AsyncComputeTaskPool, Task};

use super::*;

/// A prop model that is being read.
#[derive(Component)]
pub struct PropActorLoad(Task<Result<LoadedActor, String>>);

impl PropActorLoad {
    pub fn start(root: Arc<DatRoot>, file_id: u32) -> Self {
        Self(AsyncComputeTaskPool::get().spawn(async move { load_npc(&root, file_id) }))
    }
}

/// The drawn actor of a [`PropActorLoad`].
#[derive(Component)]
pub struct PropActor;

/// The assets a drawn actor's meshes, skin and textures go into.
#[derive(SystemParam)]
pub struct PropActorAssets<'w> {
    meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<FfxiSkinnedMaterial>>,
    material_cache: ResMut<'w, FfxiSkinnedMaterialCache>,
    registry: ResMut<'w, FfxiSkinRegistry>,
    images: ResMut<'w, Assets<Image>>,
}

/// Draws each prop model once it has been read.
pub fn spawn_prop_actors(
    mut commands: Commands,
    mut pending: Query<(Entity, &mut PropActorLoad)>,
    settings: kuluu_render_gfx::graphics::enhanced::GraphicsLevers,
    mut assets: PropActorAssets,
) {
    for (owner, mut load) in &mut pending {
        let Some(result) = future::block_on(future::poll_once(&mut load.0)) else {
            continue;
        };
        commands.entity(owner).remove::<PropActorLoad>();
        let loaded = match result {
            Ok(loaded) => loaded,
            Err(error) => {
                warn!("prop model load failed: {error}");
                continue;
            }
        };
        let actor = spawn_loaded_actor(
            &mut commands,
            &mut assets.meshes,
            &mut assets.materials,
            &mut assets.material_cache,
            &mut assets.registry,
            &mut assets.images,
            &loaded,
            Vec3::ZERO,
            0.0,
            1.0,
            settings.texture_quality(),
        );
        // The owner's transform already turns DAT space into world space.
        commands
            .entity(actor)
            .insert((PropActor, Transform::IDENTITY, ChildOf(owner)));
    }
}

/// Advances each prop's idle motion.
pub fn tick_prop_actors(
    context: crate::actor_pose::ActorPoseContext,
    registry: ResMut<FfxiSkinRegistry>,
    actors: Query<&mut FfxiRenderActor, With<PropActor>>,
) {
    tick_untracked_actors(context, registry, actors);
}
