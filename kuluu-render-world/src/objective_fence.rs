//! The s2c 0x075 objective area fence: a ring of vertical light pillars, red or
//! blue, around the packet's centre. The ring has 24 places and eight pillars,
//! which stand on eight neighbouring places chosen by the camera's horizontal
//! forward direction and move along the ring as the camera turns
//! (docs/fence-arc-yaw-sweep-reference-implement-084c-w421-20261225.json,
//! `rule`). Each pillar is the looping effect of NPC model 2446 (red) or 2456
//! (blue), started by its `efon` routine
//! (docs/fence-pillar-model-effects-static-20261225.md). Spacing and the curtain
//! are screen estimates from reference frames
//! (docs/fence-mogsafe-question-reference-frames-implement-084c-w412-20261225.json).
//!
//! [`ObjectiveFencePlugin`] owns the ring entity, the pillar routines and their
//! cleanup. It only reads `SceneSnapshot::objective.fence`, which the session
//! sets and clears.

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::picking::Pickable;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use std::f32::consts::TAU;
use std::sync::Arc;

use ffxi_dat::DatRoot;
use kuluu_render_actors::routine_timeline::{ActiveScheduler, ActiveSchedulers};
use kuluu_render_core::components::InGameEntity;
use kuluu_render_core::coords::ffxi_to_bevy;
use kuluu_render_core::dat_root::SharedDatRoot;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_core::view_camera::OperatorCamera;
use kuluu_render_effects::particle_sim::ParticleSimulator;
use kuluu_render_gfx::action_assets::{parse_action_bytes, EffectFileLoad};
use kuluu_render_gfx::dat_mzb::MzbCollisionGeometry;
use kuluu_snapshot::ObjectiveFenceView;

/// The places on the ring where a pillar can stand.
const PLACE_COUNT: usize = 24;
const PILLAR_COUNT: usize = 8;
/// The curtain's height.
const PILLAR_HEIGHT: f32 = 4.5;
/// The files of NPC models 2446 (red) and 2456 (blue).
const RED_PILLAR_FILE: u32 = 52741;
const BLUE_PILLAR_FILE: u32 = 52751;
/// The models' routine that starts the looping effect.
const PILLAR_START_ROUTINE: [u8; 4] = *b"efon";
const CURTAIN_RGBA: [u8; 4] = [45, 35, 130, 14];
const CURTAIN_ROWS: u32 = 32;
/// A view angle this close to 0, in degrees, is on the step there.
const ZERO_STEP_DEGREES: f32 = 0.01;

/// The ring, holding the fence it was built from and its places in render space.
#[derive(Component)]
struct ObjectiveFenceRing {
    fence: ObjectiveFenceView,
    places: [Vec3; PLACE_COUNT],
}

/// A pillar, by its position in the run of eight.
#[derive(Component)]
struct ObjectiveFencePillar(usize);

/// The curtain from the place of the same index to the next one.
#[derive(Component)]
struct ObjectiveFenceCurtain(usize);

fn texture(width: u32, height: u32, data: Vec<u8>) -> Image {
    let mut image = Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::linear();
    image
}

/// The curtain's colour, clear at the top and full over its lower half.
fn curtain_image() -> Image {
    let [r, g, b, a] = CURTAIN_RGBA;
    let data = (0..CURTAIN_ROWS)
        .flat_map(|row| {
            let down = (row as f32 / (CURTAIN_ROWS / 2) as f32).min(1.0);
            [r, g, b, (a as f32 * down).round() as u8]
        })
        .collect();
    texture(1, CURTAIN_ROWS, data)
}

#[derive(Clone)]
struct FenceArt {
    curtain_mesh: Handle<Mesh>,
    curtain: Handle<StandardMaterial>,
}

impl FenceArt {
    fn new(
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
        images: &mut Assets<Image>,
    ) -> Self {
        Self {
            // One yalm wide, scaled to the chord between two pillars.
            curtain_mesh: meshes.add(Rectangle::new(1.0, PILLAR_HEIGHT)),
            curtain: materials.add(StandardMaterial {
                base_color: Color::WHITE,
                base_color_texture: Some(images.add(curtain_image())),
                unlit: true,
                alpha_mode: AlphaMode::Blend,
                fog_enabled: false,
                double_sided: true,
                cull_mode: None,
                ..default()
            }),
        }
    }
}

/// The routine every pillar of one colour runs, or `None` when the install
/// does not hold its model.
fn pillar_routine(root: &DatRoot, blue: bool) -> Option<ActiveScheduler> {
    let file = if blue {
        BLUE_PILLAR_FILE
    } else {
        RED_PILLAR_FILE
    };
    let location = root.resolve(file).ok()?;
    let bytes = std::fs::read(location.path_under(root)).ok()?;
    let (schedulers, mut assets, _cameras) = parse_action_bytes(&bytes);
    // An actor model is read on demand, so its meshes keep their authored colour.
    assets.apply_d3m_load_context(EffectFileLoad::OutsideZoneLoad);
    Some(
        ActiveScheduler::from_main(&schedulers, &PILLAR_START_ROUTINE)?
            .with_assets(Arc::new(assets)),
    )
}

/// Carries a ground-plane vector between the game's (x, z) and render (x, z):
/// the two share x and mirror each other on the second axis. Its own inverse.
fn swap_game_and_render_ground(v: Vec2) -> Vec2 {
    Vec2::new(v.x, -v.y)
}

/// Where a pillar at place `index` stands, in render space: on the floor nearest
/// the player's height, or at that height with no floor.
fn place_translation(
    fence: &ObjectiveFenceView,
    index: usize,
    player_y: f32,
    geometry: Option<&MzbCollisionGeometry>,
) -> Vec3 {
    // The angle runs from game +x toward game +z.
    let angle = index as f32 / PLACE_COUNT as f32 * TAU;
    let at = swap_game_and_render_ground(
        Vec2::new(fence.x, fence.z) + Vec2::from_angle(angle) * fence.radius,
    );
    let floor = geometry
        .and_then(|geometry| geometry.ground_nearest(at, player_y))
        .unwrap_or(player_y);
    Vec3::new(at.x, floor, at.y)
}

fn places(
    fence: &ObjectiveFenceView,
    player_y: f32,
    geometry: Option<&MzbCollisionGeometry>,
) -> [Vec3; PLACE_COUNT] {
    std::array::from_fn(|index| place_translation(fence, index, player_y, geometry))
}

fn curtain_transform(from: Vec3, to: Vec3) -> Transform {
    let chord = to - from;
    let length = Vec2::new(chord.x, chord.z).length();
    Transform::from_translation((from + to) * 0.5 + Vec3::Y * PILLAR_HEIGHT * 0.5)
        .with_rotation(Quat::from_rotation_y((-chord.z).atan2(chord.x)))
        .with_scale(Vec3::new(length, 1.0, 1.0))
}

/// The place of the first pillar for a camera looking along `forward`, the
/// horizontal view direction in game (x, z). The reference run starts one
/// place earlier when `forward` points toward -x. A view angle of exactly 0
/// takes the run for an angle just below it.
fn first_pillar_place(forward: Vec2) -> usize {
    let step = 360.0 / PLACE_COUNT as f32;
    let mut degrees = forward.y.atan2(forward.x).to_degrees();
    if degrees.abs() < ZERO_STEP_DEGREES {
        degrees = -ZERO_STEP_DEGREES;
    }
    let steps = (degrees / step).floor() as i32;
    let behind = if forward.x > 0.0 { 2 } else { 3 };
    (steps - behind).rem_euclid(PLACE_COUNT as i32) as usize
}

fn place_has_pillar(index: usize, first: usize) -> bool {
    (index + PLACE_COUNT - first) % PLACE_COUNT < PILLAR_COUNT
}

/// Stands the pillars on the run of places the camera chooses and shows the
/// curtains between them. A pillar keeps its running effect when it moves.
fn place_pillars(
    cameras: Query<&Transform, With<OperatorCamera>>,
    rings: Query<&ObjectiveFenceRing>,
    mut pillars: Query<(&ObjectiveFencePillar, &ChildOf, &mut Transform), Without<OperatorCamera>>,
    mut curtains: Query<(&ObjectiveFenceCurtain, &mut Visibility)>,
) {
    let first = cameras.iter().next().map_or(0, |camera| {
        let forward = camera.forward();
        first_pillar_place(swap_game_and_render_ground(Vec2::new(forward.x, forward.z)))
    });
    for (pillar, ring, mut transform) in &mut pillars {
        let Ok(ring) = rings.get(ring.parent()) else {
            continue;
        };
        transform.set_if_neq(Transform::from_translation(
            ring.places[(first + pillar.0) % PLACE_COUNT],
        ));
    }
    for (curtain, mut visibility) in &mut curtains {
        let both = place_has_pillar(curtain.0, first)
            && place_has_pillar((curtain.0 + 1) % PLACE_COUNT, first);
        visibility.set_if_neq(if both {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

fn sync_objective_fence(
    state: Res<SceneState>,
    geometry: Option<Res<MzbCollisionGeometry>>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    dat_root: Option<Res<SharedDatRoot>>,
    mut sim: Option<ResMut<ParticleSimulator>>,
    mut art: Local<Option<FenceArt>>,
    mut rings: Query<(Entity, &mut ObjectiveFenceRing)>,
    pillars: Query<Entity, With<ObjectiveFencePillar>>,
    mut curtains: Query<(&ObjectiveFenceCurtain, &mut Transform)>,
) {
    let wanted = state.snapshot.objective.fence;
    let player_y = ffxi_to_bevy(state.snapshot.self_pos.pos).y;
    let geometry_changed = geometry.as_ref().is_some_and(|g| g.is_changed());
    let geometry = geometry.as_deref();
    let mut standing = false;
    for (entity, mut ring) in &mut rings {
        if Some(ring.fence) == wanted {
            standing = true;
            if geometry_changed {
                ring.places = places(&ring.fence, player_y, geometry);
                for (curtain, mut transform) in &mut curtains {
                    *transform = curtain_transform(
                        ring.places[curtain.0],
                        ring.places[(curtain.0 + 1) % PLACE_COUNT],
                    );
                }
            }
        } else {
            // The pillars' effects go with the ring, so no old colour runs on.
            if let Some(sim) = sim.as_mut() {
                for pillar in &pillars {
                    sim.clear_owner_routines(pillar);
                }
            }
            commands.entity(entity).despawn();
        }
    }
    let Some(fence) = wanted.filter(|_| !standing) else {
        return;
    };
    let art = art
        .get_or_insert_with(|| FenceArt::new(&mut meshes, &mut materials, &mut images))
        .clone();
    let routine = dat_root
        .as_ref()
        .and_then(|root| root.get())
        .and_then(|root| pillar_routine(root, fence.blue));
    let places = places(&fence, player_y, geometry);
    commands
        .spawn((
            InGameEntity,
            ObjectiveFenceRing { fence, places },
            Transform::default(),
            Visibility::default(),
        ))
        .with_children(|ring| {
            for (index, place) in places.iter().enumerate().take(PILLAR_COUNT) {
                let mut pillar = ring.spawn((
                    ObjectiveFencePillar(index),
                    Transform::from_translation(*place),
                    Visibility::default(),
                ));
                if let Some(routine) = &routine {
                    pillar.insert(ActiveSchedulers::one(routine.clone()));
                }
            }
            for index in 0..PLACE_COUNT {
                ring.spawn((
                    ObjectiveFenceCurtain(index),
                    Mesh3d(art.curtain_mesh.clone()),
                    MeshMaterial3d(art.curtain.clone()),
                    curtain_transform(places[index], places[(index + 1) % PLACE_COUNT]),
                    Visibility::default(),
                    Pickable::IGNORE,
                    NotShadowCaster,
                    NotShadowReceiver,
                ));
            }
        });
}

/// Draws the objective fence. Omitting it leaves the rest of the objective
/// utility unchanged.
pub struct ObjectiveFencePlugin;

impl Plugin for ObjectiveFencePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, sync_objective_fence).add_systems(
            PostUpdate,
            place_pillars.before(bevy::transform::TransformSystems::Propagate),
        );
    }
}

#[cfg(test)]
mod tests;
