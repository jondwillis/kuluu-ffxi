//! The s2c 0x075 objective area fence: a ring of vertical light pillars, red or
//! blue, around the packet's centre
//! (docs/objective-utility-0x075-observations-20261201.json). Pillar spacing,
//! size and colour are screen estimates from its frames
//! (docs/objective-utility-fence-geometry-implement-084c-w381-20261225.json).
//!
//! [`ObjectiveFencePlugin`] owns the ring entity and its cleanup. It only reads
//! `SceneSnapshot::objective.fence`, which the session sets and clears.

use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::picking::Pickable;
use bevy::prelude::*;
use std::f32::consts::TAU;

use kuluu_render_core::components::InGameEntity;
use kuluu_render_core::coords::ffxi_to_bevy;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_gfx::dat_mzb::MzbCollisionGeometry;
use kuluu_snapshot::{ObjectiveFenceView, Vec3 as WireVec3};

const PILLAR_COUNT: usize = 24;
const PILLAR_HEIGHT: f32 = 4.0;
const CORE_RADIUS: f32 = 0.04;
const HALO_RADIUS: f32 = 0.16;
const HALO_ALPHA: f32 = 0.35;

/// The ring, holding the fence it was built from.
#[derive(Component)]
struct ObjectiveFenceRing(ObjectiveFenceView);

#[derive(Component)]
struct ObjectiveFencePillar(usize);

#[derive(Clone)]
struct PillarArt {
    core: Handle<StandardMaterial>,
    halo: Handle<StandardMaterial>,
}

#[derive(Clone)]
struct FenceArt {
    core_mesh: Handle<Mesh>,
    halo_mesh: Handle<Mesh>,
    red: PillarArt,
    blue: PillarArt,
}

impl FenceArt {
    fn new(meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>) -> Self {
        let mut glow = |base_color: Color| {
            materials.add(StandardMaterial {
                base_color,
                unlit: true,
                alpha_mode: AlphaMode::Add,
                ..default()
            })
        };
        Self {
            core_mesh: meshes.add(Cylinder::new(CORE_RADIUS, PILLAR_HEIGHT)),
            halo_mesh: meshes.add(Cylinder::new(HALO_RADIUS, PILLAR_HEIGHT)),
            red: PillarArt {
                core: glow(Color::srgb_u8(255, 127, 108)),
                halo: glow(Color::srgb_u8(255, 60, 50).with_alpha(HALO_ALPHA)),
            },
            blue: PillarArt {
                core: glow(Color::srgb_u8(181, 255, 255)),
                halo: glow(Color::srgb_u8(70, 80, 255).with_alpha(HALO_ALPHA)),
            },
        }
    }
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
    let centre = ffxi_to_bevy(WireVec3 {
        x: fence.x,
        y: fence.z,
        z: 0.0,
    });
    let at = Vec2::new(centre.x, centre.z) + Vec2::from_angle(angle) * fence.radius;
    let floor = geometry
        .and_then(|geometry| geometry.ground_nearest(at, player_y))
        .unwrap_or(player_y);
    Vec3::new(at.x, floor + PILLAR_HEIGHT * 0.5, at.y)
}

fn sync_objective_fence(
    state: Res<SceneState>,
    geometry: Option<Res<MzbCollisionGeometry>>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut art: Local<Option<FenceArt>>,
    rings: Query<(Entity, &ObjectiveFenceRing)>,
    mut pillars: Query<(&ObjectiveFencePillar, &mut Transform)>,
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
        }
        return;
    }
    let art = art
        .get_or_insert_with(|| FenceArt::new(&mut meshes, &mut materials))
        .clone();
    let colour = if fence.blue { &art.blue } else { &art.red };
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
                    Mesh3d(art.core_mesh.clone()),
                    MeshMaterial3d(colour.core.clone()),
                    Transform::from_translation(pillar_translation(
                        &fence, index, player_y, geometry,
                    )),
                    Pickable::IGNORE,
                    NotShadowCaster,
                    NotShadowReceiver,
                ))
                .with_children(|pillar| {
                    pillar.spawn((
                        Mesh3d(art.halo_mesh.clone()),
                        MeshMaterial3d(colour.halo.clone()),
                        Pickable::IGNORE,
                        NotShadowCaster,
                        NotShadowReceiver,
                    ));
                });
            }
        });
}

/// Draws the objective fence. Omitting it leaves the rest of the objective
/// utility unchanged.
pub struct ObjectiveFencePlugin;

impl Plugin for ObjectiveFencePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, sync_objective_fence);
    }
}

#[cfg(test)]
mod tests;
