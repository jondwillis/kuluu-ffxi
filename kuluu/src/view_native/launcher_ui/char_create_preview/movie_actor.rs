//! The race movie's own actor. It takes the place of the player model while
//! the movie plays
//! (docs/character-creation-movie-format-implement-084c-w722-20261226.json).

use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::{NoFrustumCulling, RenderLayers};
use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
use bevy::log::warn_once;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::tasks::futures_lite::future;
use bevy::tasks::{AsyncComputeTaskPool, Task};
use ffxi_dat::creation_actor::{ActorPart, CreationActor};
use ffxi_dat::creation_model::ModelTexture;
use ffxi_dat::creation_movie::CreationMovieError;

use super::{CharCreatePreviewParent, CharCreatePreviewRoot, PreviewStyle};
use crate::view_native::launcher_backdrop::creation_movie::{CreationView, MovieFlight};
use crate::view_native::launcher_backdrop::PREVIEW_RENDER_LAYER;
use crate::view_native::launcher_ui::CharCreateForm;
use crate::view_native::DatRootRes;

/// The reference blends hair ends and eyelashes over sorted triangles. A cut
/// needs no sorting.
const HAIR_CUT: f32 = 0.4;

/// A race and its wire `face`, which packs the head and the hair.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Look {
    race: u8,
    face: u8,
}

impl Look {
    fn head(self) -> u8 {
        self.face / 2
    }

    fn hair(self) -> u8 {
        self.face % 2
    }
}

/// The actor on show and the meshes of its parts, in the order it poses them.
#[derive(Component)]
pub(super) struct MovieActor {
    look: Look,
    actor: CreationActor,
    meshes: Vec<Handle<Mesh>>,
}

#[derive(Resource, Default)]
pub(super) enum ActorLoad {
    #[default]
    Idle,
    Running(Look, Task<Result<CreationActor, CreationMovieError>>),
    /// The install has no such actor, so the player model stays.
    Failed(Look),
}

/// Keeps one actor of the chosen look. The old one plays on until the new one
/// is ready, unless the race and with it the movie changes.
pub(super) fn load(
    form: Res<CharCreateForm>,
    style: Res<PreviewStyle>,
    view: Res<CreationView>,
    install: Res<DatRootRes>,
    roots: Query<Entity, With<CharCreatePreviewRoot>>,
    shown: Query<(Entity, &MovieActor)>,
    mut load: ResMut<ActorLoad>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let look = Look {
        race: form.race,
        face: form.face,
    };
    let wanted = style.follows_movie && *view != CreationView::None;
    for (entity, actor) in &shown {
        if !wanted || actor.look.race != look.race {
            commands.entity(entity).despawn();
        }
    }
    let (true, Some(install), Ok(root)) = (wanted, install.0.as_ref(), roots.single()) else {
        *load = ActorLoad::Idle;
        return;
    };
    if shown.iter().any(|(_, actor)| actor.look == look) {
        *load = ActorLoad::Idle;
        return;
    }
    let loaded = match load.as_mut() {
        ActorLoad::Failed(failed) if *failed == look => return,
        ActorLoad::Running(running, task) if *running == look => {
            let Some(loaded) = future::block_on(future::poll_once(task)) else {
                return;
            };
            loaded
        }
        _ => {
            let install = install.clone();
            let task = AsyncComputeTaskPool::get()
                .spawn(async move { CreationActor::load(&install, look.race, look.head()) });
            *load = ActorLoad::Running(look, task);
            return;
        }
    };
    let actor = match loaded {
        Ok(actor) => actor,
        Err(error) => {
            warn!("Cannot load the creation actor: {error}");
            *load = ActorLoad::Failed(look);
            return;
        }
    };
    *load = ActorLoad::Idle;
    for (entity, old) in &shown {
        if old.look.race == look.race {
            commands.entity(entity).despawn();
        }
    }
    let parts = actor.parts(look.hair());
    let handles: Vec<_> = parts.iter().map(|part| meshes.add(mesh(part))).collect();
    let surfaces: Vec<_> = parts
        .iter()
        .map(|part| materials.add(surface(part, &mut images)))
        .collect();
    commands
        .spawn((Transform::default(), Visibility::default(), ChildOf(root)))
        .with_children(|children| {
            for (handle, surface) in handles.iter().zip(surfaces) {
                children.spawn((
                    Mesh3d(handle.clone()),
                    MeshMaterial3d(surface),
                    RenderLayers::layer(PREVIEW_RENDER_LAYER),
                    NoFrustumCulling,
                ));
            }
        })
        .insert(MovieActor {
            look,
            actor,
            meshes: handles,
        });
}

/// Hides the player model while the movie has an actor of its own.
pub(super) fn hide_player_model(
    load: Res<ActorLoad>,
    shown: Query<(), With<MovieActor>>,
    mut models: Query<&mut Visibility, With<CharCreatePreviewParent>>,
) {
    let replaced = !shown.is_empty() || matches!(*load, ActorLoad::Running(..));
    for mut visibility in &mut models {
        visibility.set_if_neq(if replaced {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        });
    }
}

/// Poses the actor for the moment the camera shows. The player model's size
/// scales it about the ground.
pub(super) fn pose(
    view: Res<CreationView>,
    flight: Option<Res<MovieFlight>>,
    models: Query<&Transform, With<CharCreatePreviewParent>>,
    mut actors: Query<(&MovieActor, &mut Transform), Without<CharCreatePreviewParent>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let (CreationView::Playing(shot), Some(flight)) = (*view, flight) else {
        return;
    };
    for (shown, mut transform) in &mut actors {
        let Some(movie) = flight.movie(shown.look.race) else {
            continue;
        };
        let posed = match shown.actor.pose(movie, shot.seconds) {
            Ok(posed) => posed,
            Err(error) => {
                warn_once!("Cannot pose the creation actor: {error}");
                continue;
            }
        };
        for (handle, posed) in shown.meshes.iter().zip(posed) {
            if let Some(mut mesh) = meshes.get_mut(handle) {
                mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, posed.positions);
                mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, posed.normals);
            }
        }
        let scale = models.iter().next().map_or(1.0, |model| model.scale.y);
        *transform = scaled_about(shot.mark, scale);
    }
}

fn scaled_about(mark: Vec3, scale: f32) -> Transform {
    Transform::from_translation(mark * (1.0 - scale)).with_scale(Vec3::splat(scale))
}

/// A part before its first pose, which gives the vertices their places.
fn mesh(part: &ActorPart) -> Mesh {
    let count = part.mesh.coordinates.len();
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0_f32; 3]; count])
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0_f32, 1.0, 0.0]; count])
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, part.mesh.coordinates.clone())
    .with_inserted_indices(Indices::U32(part.mesh.triangles.concat()))
}

fn surface(part: &ActorPart, images: &mut Assets<Image>) -> StandardMaterial {
    StandardMaterial {
        base_color: Color::srgb_from_array(part.material.tint),
        base_color_texture: part.texture.map(|texture| images.add(image(texture))),
        perceptual_roughness: 1.0,
        reflectance: 0.0,
        alpha_mode: if part.mesh.blended {
            AlphaMode::Mask(HAIR_CUT)
        } else {
            AlphaMode::Opaque
        },
        ..default()
    }
}

fn image(texture: &ModelTexture) -> Image {
    let mut image = Image::new(
        Extent3d {
            width: texture.width,
            height: texture.height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        texture.pixels.clone(),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        ..ImageSamplerDescriptor::linear()
    });
    image
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wire_face_packs_the_head_above_the_hair() {
        let look = |face| Look { race: 1, face };
        assert_eq!((look(0).head(), look(0).hair()), (0, 0));
        assert_eq!((look(15).head(), look(15).hair()), (7, 1));
    }

    #[test]
    fn a_size_keeps_the_actor_on_its_mark() {
        let mark = Vec3::new(3.0, 0.5, -2.0);
        let placed = scaled_about(mark, 1.25);
        assert!(placed.transform_point(mark).distance(mark) < 1.0e-5);
        let head = placed.transform_point(mark + Vec3::Y);
        assert!(head.distance(mark + Vec3::Y * 1.25) < 1.0e-5);
    }

    #[test]
    fn the_player_model_hides_only_behind_an_actor() {
        let mut app = App::new();
        app.insert_resource(ActorLoad::Failed(Look { race: 1, face: 0 }))
            .add_systems(Update, hide_player_model);
        let model = app
            .world_mut()
            .spawn((CharCreatePreviewParent, Visibility::Inherited))
            .id();
        let shown = |app: &App| *app.world().get::<Visibility>(model).unwrap();
        app.update();
        assert_eq!(shown(&app), Visibility::Inherited);

        AsyncComputeTaskPool::get_or_init(Default::default);
        let task = AsyncComputeTaskPool::get().spawn(future::pending());
        app.insert_resource(ActorLoad::Running(Look { race: 1, face: 0 }, task));
        app.update();
        assert_eq!(shown(&app), Visibility::Hidden);
    }
}
