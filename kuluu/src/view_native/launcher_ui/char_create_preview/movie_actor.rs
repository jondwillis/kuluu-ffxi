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
use ffxi_dat::creation_movie::{CreationMovie, CreationMovieError};
use kuluu_render::scheduler_runtime::main_dll_for_root;

use super::studio::{CreationActorMaterial, Gloss, Mirror, Shine};
use super::{CharCreatePreviewParent, CharCreatePreviewRoot, PreviewStyle};
use crate::view_native::launcher_backdrop::creation_movie::{CreationView, MovieFlight};
use crate::view_native::launcher_backdrop::PREVIEW_RENDER_LAYER;
use crate::view_native::launcher_ui::CharCreateForm;
use crate::view_native::DatRootRes;

/// The reference blends hair ends and eyelashes over sorted triangles. A cut
/// needs no sorting.
const HAIR_CUT: f32 = 0.4;

/// The movie time of the first frame the reference draws, in seconds.
const FIRST_DRAWN: f32 = 1.0 / 30.0;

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
    /// The install's scale for this race and head. The chosen size does not scale
    /// the movie's actor.
    scale: f32,
    meshes: Vec<Handle<Mesh>>,
    strands: Strands,
}

/// The reference takes the directions of the hair from the first frame it
/// draws of a head and keeps them while the head turns.
enum Strands {
    /// To take at this movie time, or at the moment on show without one.
    Wanted(Option<f32>),
    Kept,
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
    mut materials: ResMut<Assets<CreationActorMaterial>>,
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
    let mut first_drawn = Some(FIRST_DRAWN);
    for (entity, old) in &shown {
        if old.look.race == look.race {
            commands.entity(entity).despawn();
            first_drawn = None;
        }
    }
    let parts = actor.parts(look.hair());
    let handles: Vec<_> = parts.iter().map(|part| meshes.add(mesh(part))).collect();
    let surfaces: Vec<_> = parts
        .iter()
        .map(|part| materials.add(surface(part, &mut images)))
        .collect();
    let scale = main_dll_for_root(install.root())
        .and_then(|dll| dll.creation_actor_scale(look.race, look.head()))
        .unwrap_or(1.0);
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
            scale,
            meshes: handles,
            strands: Strands::Wanted(first_drawn),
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

/// Poses the actor for the moment the camera shows.
pub(super) fn pose(
    view: Res<CreationView>,
    flight: Option<Res<MovieFlight>>,
    mut actors: Query<(&mut MovieActor, &mut Transform)>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let (CreationView::Playing(shot), Some(flight)) = (*view, flight) else {
        return;
    };
    for (mut shown, mut transform) in &mut actors {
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
        if let Strands::Wanted(first) = shown.strands {
            match strands(&shown.actor, movie, first.unwrap_or(shot.seconds)) {
                Ok(strands) => {
                    for (handle, strands) in shown.meshes.iter().zip(strands) {
                        if let (Some(strands), Some(mut mesh)) = (strands, meshes.get_mut(handle)) {
                            mesh.insert_attribute(Mesh::ATTRIBUTE_TANGENT, strands);
                        }
                    }
                }
                Err(error) => warn_once!("Cannot place the creation actor's hair: {error}"),
            }
            shown.strands = Strands::Kept;
        }
        for (handle, posed) in shown.meshes.iter().zip(posed) {
            if let Some(mut mesh) = meshes.get_mut(handle) {
                mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, posed.positions);
                mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, posed.normals);
            }
        }
        *transform = scaled_about(shot.mark, shown.scale);
    }
}

/// The hair directions of each part at a movie time. Parts without a highlight
/// have none.
fn strands(
    actor: &CreationActor,
    movie: &CreationMovie,
    seconds: f32,
) -> Result<Vec<Option<Vec<[f32; 4]>>>, CreationMovieError> {
    let posed = actor.pose(movie, seconds)?;
    Ok(actor
        .parts(0)
        .iter()
        .zip(&posed)
        .map(|(part, posed)| {
            let strands = part.mesh.strands(posed, part.shine?.axis);
            Some(strands.into_iter().map(tangent).collect())
        })
        .collect())
}

/// The mesh shader normalises a tangent, so a vertex without one takes any.
fn tangent(strand: [f32; 3]) -> [f32; 4] {
    Vec3::from(strand)
        .normalize_or(Vec3::Y)
        .extend(1.0)
        .to_array()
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
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_TANGENT,
        vec![[0.0_f32, 1.0, 0.0, 1.0]; count],
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, part.mesh.coordinates.clone())
    .with_inserted_indices(Indices::U32(part.mesh.triangles.concat()))
}

fn surface(part: &ActorPart, images: &mut Assets<Image>) -> CreationActorMaterial {
    let gloss = if let Some(shine) = part.shine {
        Some(Gloss::Hair(Shine {
            highlight: images.add(image(shine.highlight, ImageAddressMode::ClampToEdge)),
            axis: shine.axis,
            glow: shine.glow,
        }))
    } else {
        part.sheen.map(|sheen| {
            Gloss::Reflection(Mirror {
                map: images.add(image(sheen.map, ImageAddressMode::ClampToEdge)),
                axes: sheen.axes,
                masked: sheen.masked,
            })
        })
    };
    CreationActorMaterial::new(
        part.material,
        part.texture
            .map(|texture| images.add(image(texture, ImageAddressMode::Repeat))),
        gloss,
        part.mesh.blended.then_some(HAIR_CUT),
    )
}

fn image(texture: &ModelTexture, edge: ImageAddressMode) -> Image {
    let mut image = Image::new(
        Extent3d {
            width: texture.width,
            height: texture.height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        texture.pixels.clone(),
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: edge,
        address_mode_v: edge,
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
    fn a_vertex_without_a_strand_keeps_a_usable_tangent() {
        assert_eq!(tangent([0.0; 3]), [0.0, 1.0, 0.0, 1.0]);
        assert_eq!(tangent([0.0, 0.0, -2.0]), [0.0, 0.0, -1.0, 1.0]);
    }

    #[test]
    fn a_scale_keeps_the_actor_on_its_mark() {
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
