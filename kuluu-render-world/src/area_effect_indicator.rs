//! The ground circle drawn while a song's target is chosen. The reference draws a blue
//! perimeter and a tint over the ground around the caster when Area Display is on
//! (docs/november-field-survey-20261120.json, trial "Army's Paeon", frames
//! artifacts/survey-f643/song/same-song-{on,off}-*).
//!
//! [`AreaEffectIndicatorPlugin`] owns [`AreaEffectPreview`] and the geometry. The pick, the
//! spell catalogue and the applied switch stay with their owners; the plugin only reads them.
//! Omitting the plugin leaves target selection and the cast unchanged.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use std::f32::consts::TAU;

use ffxi_dat::spell_catalog::SpellId;
use ffxi_dat::spell_info::MagicType;
use kuluu_render_core::components::WorldEntity;
use kuluu_render_core::entity_table::EntityTable;
use kuluu_render_core::spell_catalog::OriginalSpellCatalog;
use kuluu_render_ui::input_mode::{InputMode, SubTargetAction};

/// Yalms of the song circle. Measured by matching the reference frame with the same camera.
pub const SONG_AREA_RADIUS: f32 = 10.0;

const GROUND_LIFT: f32 = 0.06;
const MAX_GROUND_STEP: f32 = 2.0;
const SEGMENTS: usize = 96;
const TINT_RINGS: usize = 24;
const REBUILD_DISTANCE: f32 = 0.05;
const PERIMETER_RGBA: [f32; 4] = [0.30, 0.32, 1.0, 1.0];
const TINT_RGBA: [f32; 4] = [0.02, 0.04, 0.35, 0.25];
const PERIMETER_THICKNESS: [f32; 3] = [-0.06, 0.0, 0.06];

/// Applied Area Display switch. `ClientOptions` reads and writes it through its consumer slot.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct AreaEffectDisplay(pub bool);

impl Default for AreaEffectDisplay {
    fn default() -> Self {
        Self(true)
    }
}

/// The circle the current pick would affect.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Default)]
pub struct AreaEffectPreview {
    pub spell: Option<u16>,
    pub target: Option<u32>,
    pub center: Vec2,
    pub ground_y: f32,
    pub radius: f32,
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AreaEffectPreviewSet;

pub struct AreaEffectIndicatorPlugin;

impl Plugin for AreaEffectIndicatorPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<AreaEffectDisplay>()
            .init_resource::<AreaEffectPreview>()
            .add_systems(
                Update,
                (publish_preview_system, draw_indicator_system)
                    .chain()
                    .in_set(AreaEffectPreviewSet)
                    .in_set(kuluu_render_core::schedule_sets::ActorPresentationSet::Attachments)
                    .after(kuluu_render_actors::scene::sync_entities_system),
            );
    }
}

/// Radius of the circle for a spell, or `None` when the spell draws none.
fn spell_radius(catalog: &OriginalSpellCatalog, spell: u16) -> Option<f32> {
    let entry = catalog.entry(SpellId(spell)).ok()?;
    (entry.category == MagicType::Songs).then_some(SONG_AREA_RADIUS)
}

fn publish_preview_system(
    display: Res<AreaEffectDisplay>,
    mode: Res<InputMode>,
    catalog: Option<Res<OriginalSpellCatalog>>,
    table: Res<EntityTable>,
    world_q: Query<(
        &Transform,
        &WorldEntity,
        Option<&kuluu_render_core::components::ActorVisualPosition>,
    )>,
    mut preview: ResMut<AreaEffectPreview>,
) {
    let next = (|| {
        if !display.0 {
            return None;
        }
        let InputMode::SubTarget(state) = &*mode else {
            return None;
        };
        let SubTargetAction::Spell(spell) = state.action else {
            return None;
        };
        let radius = spell_radius(catalog.as_deref()?, spell)?;
        let self_id = table.self_id()?;
        let (tr, _, visual) = world_q.iter().find(|(_, w, _)| w.id == self_id)?;
        let placement = visual.map_or(*tr, |p| p.transform(tr));
        Some(AreaEffectPreview {
            spell: Some(spell),
            target: state.candidate,
            center: Vec2::new(placement.translation.x, placement.translation.z),
            ground_y: placement.translation.y,
            radius,
        })
    })()
    .unwrap_or_default();
    if *preview != next {
        *preview = next;
    }
}

#[derive(Component)]
struct IndicatorTint {
    center: Vec2,
    radius: f32,
}

fn ground_point(
    geom: Option<&kuluu_render_gfx::dat_mzb::MzbCollisionGeometry>,
    xz: Vec2,
    ref_y: f32,
) -> Vec3 {
    let floor = geom
        .and_then(|g| g.ground_nearest(xz, ref_y))
        .filter(|y| (y - ref_y).abs() <= MAX_GROUND_STEP);
    Vec3::new(xz.x, floor.unwrap_or(ref_y) + GROUND_LIFT, xz.y)
}

fn tint_mesh(
    preview: &AreaEffectPreview,
    geom: Option<&kuluu_render_gfx::dat_mzb::MzbCollisionGeometry>,
) -> Mesh {
    let mut positions: Vec<[f32; 3]> =
        vec![ground_point(geom, preview.center, preview.ground_y).to_array()];
    for ring in 1..=TINT_RINGS {
        let r = preview.radius * ring as f32 / TINT_RINGS as f32;
        for i in 0..SEGMENTS {
            let a = i as f32 / SEGMENTS as f32 * TAU;
            let xz = preview.center + Vec2::new(a.cos(), a.sin()) * r;
            positions.push(ground_point(geom, xz, preview.ground_y).to_array());
        }
    }
    let mut indices: Vec<u32> = Vec::new();
    for i in 0..SEGMENTS {
        let j = (i + 1) % SEGMENTS;
        indices.extend([0, 1 + i as u32, 1 + j as u32]);
    }
    for ring in 1..TINT_RINGS {
        let inner = 1 + (ring - 1) * SEGMENTS;
        let outer = 1 + ring * SEGMENTS;
        for i in 0..SEGMENTS {
            let j = (i + 1) % SEGMENTS;
            let (a, b, c, d) = (
                (inner + i) as u32,
                (inner + j) as u32,
                (outer + i) as u32,
                (outer + j) as u32,
            );
            indices.extend([a, c, b, b, c, d]);
        }
    }
    let normals = vec![[0.0, 1.0, 0.0]; positions.len()];
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

fn draw_indicator_system(
    preview: Res<AreaEffectPreview>,
    geom: Option<Res<kuluu_render_gfx::dat_mzb::MzbCollisionGeometry>>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut tint: Query<(Entity, &mut IndicatorTint, &Mesh3d)>,
    mut gizmos: Gizmos,
) {
    if preview.spell.is_none() {
        for (entity, _, _) in &tint {
            commands.entity(entity).despawn();
        }
        return;
    }
    let geom = geom.as_deref();
    let perimeter = LinearRgba::new(
        PERIMETER_RGBA[0],
        PERIMETER_RGBA[1],
        PERIMETER_RGBA[2],
        PERIMETER_RGBA[3],
    );
    for dr in PERIMETER_THICKNESS {
        let r = preview.radius + dr;
        let at = |i: usize| {
            let a = i as f32 / SEGMENTS as f32 * TAU;
            ground_point(
                geom,
                preview.center + Vec2::new(a.cos(), a.sin()) * r,
                preview.ground_y,
            )
        };
        let mut prev = at(0);
        for i in 1..=SEGMENTS {
            let cur = at(i % SEGMENTS);
            gizmos.line(prev, cur, perimeter);
            prev = cur;
        }
    }

    match tint.single_mut() {
        Ok((_, mut held, mesh)) => {
            if held.center.distance(preview.center) > REBUILD_DISTANCE
                || held.radius != preview.radius
            {
                if let Some(mut slot) = meshes.get_mut(&mesh.0) {
                    *slot = tint_mesh(&preview, geom);
                }
                held.center = preview.center;
                held.radius = preview.radius;
            }
        }
        Err(_) => {
            let material = materials.add(StandardMaterial {
                base_color: Color::linear_rgba(
                    TINT_RGBA[0],
                    TINT_RGBA[1],
                    TINT_RGBA[2],
                    TINT_RGBA[3],
                ),
                unlit: true,
                alpha_mode: AlphaMode::Blend,
                cull_mode: None,
                ..default()
            });
            commands.spawn((
                IndicatorTint {
                    center: preview.center,
                    radius: preview.radius,
                },
                Mesh3d(meshes.add(tint_mesh(&preview, geom))),
                MeshMaterial3d(material),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tint_covers_the_circle_with_triangles() {
        let preview = AreaEffectPreview {
            spell: Some(1),
            radius: 10.0,
            ..default()
        };
        let mesh = tint_mesh(&preview, None);
        let count = mesh.indices().unwrap().len() / 3;
        assert_eq!(count, SEGMENTS * (2 * TINT_RINGS - 1));
    }

    #[test]
    fn the_preview_is_empty_by_default() {
        assert!(AreaEffectPreview::default().spell.is_none());
        assert!(AreaEffectDisplay::default().0);
    }
}
