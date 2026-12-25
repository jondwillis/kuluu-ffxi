//! The s2c 0x075 objective area fence: a ring of vertical light pillars, red or
//! blue, around the packet's centre. Only the arc beyond the centre draws.
//! Spacing, size, arc and colour are screen estimates from reference frames
//! (docs/fence-mogsafe-question-reference-frames-implement-084c-w412-20261225.json).
//!
//! [`ObjectiveFencePlugin`] owns the ring entity and its cleanup. It only reads
//! `SceneSnapshot::objective.fence`, which the session sets and clears.

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::picking::Pickable;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use std::f32::consts::TAU;

use kuluu_render_core::components::InGameEntity;
use kuluu_render_core::coords::ffxi_to_bevy;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_core::view_camera::OperatorCamera;
use kuluu_render_gfx::dat_mzb::MzbCollisionGeometry;
use kuluu_snapshot::{ObjectiveFenceView, Vec3 as WireVec3};

const PILLAR_COUNT: usize = 24;
const PILLAR_HEIGHT: f32 = 3.8;
/// The full glow; the opaque core is the middle seventh of it.
const PILLAR_WIDTH: f32 = 0.7;
/// How far the drawn arc runs from the far point of the ring, to screen left
/// and right. The reference showed about 75 degrees on the left and 45 to 60 on
/// the right; these bounds are a fit to that range, not a known formula.
const FAR_ARC_LEFT_DEG: f32 = 80.0;
const FAR_ARC_RIGHT_DEG: f32 = 50.0;
const PROFILE_TEXELS: u32 = 128;
const CURTAIN_RGBA: [u8; 4] = [45, 35, 130, 26];

/// The ring, holding the fence it was built from.
#[derive(Component)]
struct ObjectiveFenceRing(ObjectiveFenceView);

#[derive(Component)]
struct ObjectiveFencePillar(usize);

/// The curtain from the pillar of the same index to the next one.
#[derive(Component)]
struct ObjectiveFenceCurtain(usize);

/// Colour across a pillar, from its middle (0) to its edge (1).
type Profile = [(f32, [u8; 4]); 6];

const BLUE_PROFILE: Profile = [
    (0.0, [176, 236, 255, 255]),
    (0.12, [176, 236, 255, 255]),
    (0.2, [85, 103, 255, 242]),
    (0.35, [70, 80, 225, 217]),
    (0.55, [45, 35, 140, 166]),
    (1.0, [35, 25, 100, 0]),
];

/// The red glow is less certain than the blue one: the only red frame is small,
/// and shows a faint blue-tinted fringe.
const RED_PROFILE: Profile = [
    (0.0, [255, 127, 108, 255]),
    (0.12, [255, 127, 108, 255]),
    (0.2, [170, 75, 120, 217]),
    (0.35, [100, 60, 120, 166]),
    (0.55, [50, 40, 115, 115]),
    (1.0, [35, 25, 100, 0]),
];

fn profile_colour(profile: &Profile, at: f32) -> [u8; 4] {
    let upper = profile
        .iter()
        .position(|(stop, _)| *stop >= at)
        .unwrap_or(profile.len() - 1)
        .max(1);
    let ((from, a), (to, b)) = (profile[upper - 1], profile[upper]);
    let t = ((at - from) / (to - from)).clamp(0.0, 1.0);
    std::array::from_fn(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t).round() as u8)
}

fn profile_image(profile: &Profile) -> Image {
    let half = PROFILE_TEXELS as f32 * 0.5;
    let data = (0..PROFILE_TEXELS)
        .flat_map(|x| {
            // Texel centres, with the two middle texels both on the core and
            // the two outer ones fully clear.
            let from_middle = ((x as f32 + 0.5 - half).abs() - 0.5) / (half - 1.0);
            profile_colour(profile, from_middle)
        })
        .collect();
    let mut image = Image::new(
        Extent3d {
            width: PROFILE_TEXELS,
            height: 1,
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

#[derive(Clone)]
struct FenceArt {
    pillar_mesh: Handle<Mesh>,
    curtain_mesh: Handle<Mesh>,
    red: Handle<StandardMaterial>,
    blue: Handle<StandardMaterial>,
    curtain: Handle<StandardMaterial>,
}

impl FenceArt {
    fn new(
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
        images: &mut Assets<Image>,
    ) -> Self {
        // Alpha blending, never additive: the glow darkens bright ground.
        let mut glow = |base_color: Color, texture: Option<Handle<Image>>| {
            materials.add(StandardMaterial {
                base_color,
                base_color_texture: texture,
                unlit: true,
                alpha_mode: AlphaMode::Blend,
                double_sided: true,
                cull_mode: None,
                ..default()
            })
        };
        let [r, g, b, a] = CURTAIN_RGBA;
        Self {
            pillar_mesh: meshes.add(Rectangle::new(PILLAR_WIDTH, PILLAR_HEIGHT)),
            // One yalm wide, scaled to the chord between two pillars.
            curtain_mesh: meshes.add(Rectangle::new(1.0, PILLAR_HEIGHT)),
            red: glow(Color::WHITE, Some(images.add(profile_image(&RED_PROFILE)))),
            blue: glow(Color::WHITE, Some(images.add(profile_image(&BLUE_PROFILE)))),
            curtain: glow(Color::srgba_u8(r, g, b, a), None),
        }
    }
}

fn ring_centre(fence: &ObjectiveFenceView) -> Vec2 {
    let centre = ffxi_to_bevy(WireVec3 {
        x: fence.x,
        y: fence.z,
        z: 0.0,
    });
    Vec2::new(centre.x, centre.z)
}

/// Where pillar `index` stands, in render space. The floor under it is the one
/// nearest the player's height; with no floor the pillar stands at that height.
fn pillar_translation(
    fence: &ObjectiveFenceView,
    index: usize,
    player_y: f32,
    geometry: Option<&MzbCollisionGeometry>,
) -> Vec3 {
    let angle = index as f32 / PILLAR_COUNT as f32 * TAU;
    let at = ring_centre(fence) + Vec2::from_angle(angle) * fence.radius;
    let floor = geometry
        .and_then(|geometry| geometry.ground_nearest(at, player_y))
        .unwrap_or(player_y);
    Vec3::new(at.x, floor + PILLAR_HEIGHT * 0.5, at.y)
}

fn curtain_transform(from: Vec3, to: Vec3) -> Transform {
    let chord = to - from;
    let length = Vec2::new(chord.x, chord.z).length();
    Transform::from_translation((from + to) * 0.5)
        .with_rotation(Quat::from_rotation_y((-chord.z).atan2(chord.x)))
        .with_scale(Vec3::new(length, 1.0, 1.0))
}

/// Whether the pillar at `at` draws for a camera at `eye`, all on the
/// render-space ground plane. Bearings run from the far point of the ring, as
/// seen from `eye`, so no pillar of the near half ever draws.
fn pillar_in_far_arc(eye: Vec2, centre: Vec2, at: Vec2) -> bool {
    let far = centre - eye;
    let left = Vec2::new(far.y, -far.x);
    let out = at - centre;
    let bearing = out.dot(left).atan2(out.dot(far)).to_degrees();
    (-FAR_ARC_RIGHT_DEG..=FAR_ARC_LEFT_DEG).contains(&bearing)
}

fn visibility_for(drawn: bool) -> Visibility {
    if drawn {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    }
}

/// Turns the pillars to the camera and hides what lies outside the far arc.
fn face_objective_fence(
    cameras: Query<&Transform, With<OperatorCamera>>,
    rings: Query<&ObjectiveFenceRing>,
    mut pillars: Query<
        (&ObjectiveFencePillar, &mut Transform, &mut Visibility),
        Without<OperatorCamera>,
    >,
    mut curtains: Query<(&ObjectiveFenceCurtain, &mut Visibility), Without<ObjectiveFencePillar>>,
) {
    let (Some(camera), Some(ring)) = (cameras.iter().next(), rings.iter().next()) else {
        return;
    };
    let eye = Vec2::new(camera.translation.x, camera.translation.z);
    let centre = ring_centre(&ring.0);
    let mut drawn = [false; PILLAR_COUNT];
    for (pillar, mut transform, mut visibility) in &mut pillars {
        let at = Vec2::new(transform.translation.x, transform.translation.z);
        let in_arc = pillar_in_far_arc(eye, centre, at);
        drawn[pillar.0] = in_arc;
        visibility.set_if_neq(visibility_for(in_arc));
        let toward = eye - at;
        transform.rotation = Quat::from_rotation_y(toward.x.atan2(toward.y));
    }
    for (curtain, mut visibility) in &mut curtains {
        let both = drawn[curtain.0] && drawn[(curtain.0 + 1) % PILLAR_COUNT];
        visibility.set_if_neq(visibility_for(both));
    }
}

fn sync_objective_fence(
    state: Res<SceneState>,
    geometry: Option<Res<MzbCollisionGeometry>>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut art: Local<Option<FenceArt>>,
    rings: Query<(Entity, &ObjectiveFenceRing)>,
    mut pillars: Query<(&ObjectiveFencePillar, &mut Transform), Without<ObjectiveFenceCurtain>>,
    mut curtains: Query<(&ObjectiveFenceCurtain, &mut Transform), Without<ObjectiveFencePillar>>,
) {
    let wanted = state.snapshot.objective.fence;
    let mut standing = false;
    for (entity, ring) in &rings {
        if Some(ring.0) == wanted {
            standing = true;
        } else {
            commands.entity(entity).despawn();
        }
    }
    let Some(fence) = wanted else {
        return;
    };
    let player_y = ffxi_to_bevy(state.snapshot.self_pos.pos).y;
    let geometry_changed = geometry.as_ref().is_some_and(|g| g.is_changed());
    let geometry = geometry.as_deref();
    if standing {
        if geometry_changed {
            for (pillar, mut transform) in &mut pillars {
                transform.translation = pillar_translation(&fence, pillar.0, player_y, geometry);
            }
            for (curtain, mut transform) in &mut curtains {
                *transform = curtain_transform(
                    pillar_translation(&fence, curtain.0, player_y, geometry),
                    pillar_translation(&fence, (curtain.0 + 1) % PILLAR_COUNT, player_y, geometry),
                );
            }
        }
        return;
    }
    let art = art
        .get_or_insert_with(|| FenceArt::new(&mut meshes, &mut materials, &mut images))
        .clone();
    let pillar_material = if fence.blue { &art.blue } else { &art.red };
    let at: [Vec3; PILLAR_COUNT] =
        std::array::from_fn(|index| pillar_translation(&fence, index, player_y, geometry));
    commands
        .spawn((
            InGameEntity,
            ObjectiveFenceRing(fence),
            Transform::default(),
            Visibility::default(),
        ))
        .with_children(|ring| {
            for index in 0..PILLAR_COUNT {
                ring.spawn((
                    ObjectiveFencePillar(index),
                    Mesh3d(art.pillar_mesh.clone()),
                    MeshMaterial3d(pillar_material.clone()),
                    Transform::from_translation(at[index]),
                    Visibility::default(),
                    Pickable::IGNORE,
                    NotShadowCaster,
                    NotShadowReceiver,
                ));
                ring.spawn((
                    ObjectiveFenceCurtain(index),
                    Mesh3d(art.curtain_mesh.clone()),
                    MeshMaterial3d(art.curtain.clone()),
                    curtain_transform(at[index], at[(index + 1) % PILLAR_COUNT]),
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
            face_objective_fence.before(bevy::transform::TransformSystems::Propagate),
        );
    }
}

#[cfg(test)]
mod tests;
