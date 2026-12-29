#![cfg(not(target_arch = "wasm32"))]

use std::collections::VecDeque;
use std::fs;
use std::sync::Arc;

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::tasks::futures_lite::future;
use bevy::tasks::{AsyncComputeTaskPool, Task};
use ffxi_dat::mmb::MmbHeader;
use ffxi_dat::mzb::AreaResourceId;
use ffxi_dat::zone_draw_order::{self, PlacementBounds, PlacementTriangles};
use ffxi_dat::zone_interaction::ZoneInteraction;
use ffxi_dat::{mmb, mzb, sub_area, walk, ChunkKind, DatRoot};

use kuluu_render_core::components::{IsSelf, WorldEntity};
use kuluu_render_core::entity_table::EntityTable;
use kuluu_render_core::snapshot::SceneState;
use kuluu_snapshot::EntityKind;

/// XiZone.cpp XiZone::XiZone MinimumDrawDistance — the floor XiZone::GetDrawDistance
/// clamps the scaled distance to.
pub const RETAIL_MIN_DRAW_DISTANCE: f32 = 43.0;
/// XiZone.cpp XiZone::GetDrawDistance v9 — what an area with no world environment draws to.
pub const RETAIL_FALLBACK_DRAW_DISTANCE: f32 = 100.0;

/// XiZone.cpp XiZone::GetDrawDistance: the weather record's world draw distance
/// (WorldParameters field_C, ffxi-dat `max_far_clip`) times the multiplier
/// XiArea::GetAnotherSomething returns, floored at MinimumDrawDistance. Retail
/// culls zone chunks (ZoneRenderer::RenderChunk2), hides actors
/// (SkeletalMeshActor.cpp) and bounds unauthored generator ranges
/// (CYyGenerator.cpp) at this one distance.
pub fn zone_draw_distance(rec: Option<&ffxi_dat::weather::WeatherRecord>, draw_scale: f32) -> f32 {
    let authored = rec.map_or(RETAIL_FALLBACK_DRAW_DISTANCE, |r| r.max_far_clip);
    (authored * draw_scale).max(RETAIL_MIN_DRAW_DISTANCE)
}

pub const MMB_LOAD_DISTANCE_MARGIN: f32 = 1.25;

const MZB_TERRAIN_PALETTE_INDEX_MASK: u8 = 0x0F;
const MZB_TERRAIN_PALETTE: [[f32; 3]; 16] = [
    [0.85, 0.55, 0.40],
    [0.75, 0.65, 0.45],
    [0.50, 0.65, 0.55],
    [0.55, 0.70, 0.75],
    [0.65, 0.55, 0.75],
    [0.80, 0.65, 0.55],
    [0.65, 0.60, 0.50],
    [0.55, 0.55, 0.60],
    [0.70, 0.50, 0.45],
    [0.45, 0.55, 0.50],
    [0.60, 0.70, 0.40],
    [0.50, 0.45, 0.40],
    [0.75, 0.70, 0.50],
    [0.55, 0.60, 0.65],
    [0.45, 0.50, 0.55],
    [0.65, 0.65, 0.55],
];

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZoneGeomMode {
    #[default]
    Off,

    Collision,

    All,

    Camera,
}

impl ZoneGeomMode {
    pub fn cycle(self) -> Self {
        match self {
            Self::Collision => Self::All,
            Self::All => Self::Camera,
            Self::Camera => Self::Off,
            Self::Off => Self::Collision,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Collision => "collision",
            Self::All => "all",
            Self::Camera => "camera",
        }
    }
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum CameraCollisionSource {
    #[default]
    Mzb,

    Mmb,

    Both,
}

impl CameraCollisionSource {
    pub fn cycle(self) -> Self {
        match self {
            Self::Mzb => Self::Mmb,
            Self::Mmb => Self::Both,
            Self::Both => Self::Mzb,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Mzb => "mzb",
            Self::Mmb => "mmb",
            Self::Both => "both",
        }
    }

    pub fn uses_mzb(self) -> bool {
        matches!(self, Self::Mzb | Self::Both)
    }

    pub fn uses_mmb(self) -> bool {
        matches!(self, Self::Mmb | Self::Both)
    }
}

#[derive(Resource, Debug, Clone, Copy)]
pub struct DrawDistance {
    pub world: f32,
    pub mob: f32,

    pub zone_geom_mode: ZoneGeomMode,

    pub camera_collision_source: CameraCollisionSource,
}

impl Default for DrawDistance {
    fn default() -> Self {
        let retail = zone_draw_distance(None, mzb::RETAIL_DRAW_DISTANCE_SCALE);
        Self {
            world: retail,
            mob: retail,
            zone_geom_mode: ZoneGeomMode::default(),
            camera_collision_source: CameraCollisionSource::default(),
        }
    }
}

/// The Config > Misc. 2 Clipping Plane factors. The original field handler
/// writes one value to both the world and the actor draw scale. Both multiply
/// the graphics-quality scale before the zone floor applies.
/// [`ClippingPlane::in_zone`] gives the factors a zone draws with.
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct ClippingPlane {
    pub world: f32,
    pub actors: f32,
}

impl ClippingPlane {
    /// The highest of the 26 integer positions (0 through 25).
    pub const MAX_POSITION: u16 = 25;
    /// Each position advances both factors by this step, from 0.50 to 1.00.
    const STEP: f32 = 0.02;
    /// A zone that authors a draw distance above this also halves a lowered setting.
    const HALVING_ZONE_DISTANCE: f32 = 500.0;
    /// A factor below this counts as lowered: every position but the highest.
    const LOWERED_BELOW: f32 = 0.99;
    const HALVING: f32 = 0.5;

    /// The factors in a zone whose weather record is `record`.
    ///
    /// Identified binary 30261102_0, the scale getter at 0x1018A880: the draw distance, the
    /// radial LOD limit and the fog range all take this value. Zone 291 authors 1000 and the
    /// reference draws to 370 view depth at position 12
    /// (docs/zone291-dome-ridge-clipping-paired-observations-implement-084c-w11-20261223.json).
    pub fn in_zone(self, record: Option<&ffxi_dat::weather::WeatherRecord>) -> Self {
        let wide = record.is_some_and(|r| r.max_far_clip > Self::HALVING_ZONE_DISTANCE);
        let scale = |factor: f32| {
            if wide && factor < Self::LOWERED_BELOW {
                factor * Self::HALVING
            } else {
                factor
            }
        };
        Self {
            world: scale(self.world),
            actors: scale(self.actors),
        }
    }

    /// The observed field handler: `(position + 25) * 0.02` for both scales.
    pub fn from_position(position: u16) -> Self {
        let scale = f32::from(position.min(Self::MAX_POSITION) + 25) * Self::STEP;
        Self {
            world: scale,
            actors: scale,
        }
    }
}

impl Default for ClippingPlane {
    /// The full position, which leaves the retail distances unchanged.
    fn default() -> Self {
        Self::from_position(Self::MAX_POSITION)
    }
}

#[derive(Component)]
pub struct MzbCollisionMesh;

/// research/XIClient/src/XIClient/include/Rendering/ZoneRenderer.h ZoneRenderer MAX_ZONE_LOAD_COUNT
/// `MAX_ZONE_LOAD_COUNT = 2` — retail keeps the main zone block and the one
/// sub-area interior the player stands in loaded at the same time.
pub const ZONE_BLOCK_SLOTS: usize = 2;
pub const ZONE_SLOT_MAIN: u8 = 0;
pub const ZONE_SLOT_SUB_AREA: u8 = 1;

/// Which zone block an entity belongs to. Stamped on every entity a
/// [`LoadMzbRequest`] produces — the MZB overlay parent and its meshes, the
/// water planes, and the zone-model parents the MMB path spawns for it — so
/// retiring an interior cannot take the main zone with it. [`AutoMzbOverlay`]
/// cannot do that job: `dat_mmb` stamps it on interior zone models too.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZoneBlockSlot(pub u8);

/// The exterior shell placement an interior stands in for, from
/// `MmbPlacement::sub_area_link`. `0` is ordinary geometry.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZoneSubAreaLink(pub u32);

/// One loaded zone block's collision triangles.
#[derive(Default, Clone)]
pub struct MzbCollisionBlock {
    pub positions: Vec<Vec3>,

    pub indices: Vec<u32>,

    /// World-space authored face normal per triangle, parallel to
    /// `indices.chunks(3)`. Empty means "fall back to the winding-derived
    /// normal", which cannot distinguish a floor from a ceiling — see
    /// [`MzbSubMesh::tri_normal`].
    pub tri_normals: Vec<Vec3>,

    /// Authored contact inputs, separate from the existing grounding normals.
    pub tri_contacts: Vec<Option<TerrainContactFace>>,
    pub contact_grid: Option<TerrainContactGrid>,
    contact_cells: std::collections::HashMap<(u16, u16), Vec<usize>>,

    /// Per triangle, parallel to `indices.chunks(3)`: retail's
    /// `DoubleSidedSkipPolicy` verdict. Only [`Self::camera_triangles`] reads it
    /// — grounding deliberately does not, because retail's movement query uses
    /// `BacksideCullingPolicy`, which skips nothing. Empty means "skip nothing",
    /// matching the `tri_normals` fallback convention.
    pub camera_skip: Vec<bool>,

    /// Per triangle, parallel to `indices.chunks(3)`: the flags word of its
    /// collision mesh ([`MzbSubMesh::flags`]). Ground shadows skip a triangle
    /// whose word is not 0; grounding and the camera do not read it. Empty or
    /// short means a clear word.
    pub tri_mesh_flags: Vec<u16>,

    /// Per triangle, parallel to `indices.chunks(3)`: the MZB terrain nibble
    /// (`ffxi_dat::mzb::TerrainType`). Read by [`Self::terrain_nearest`], which
    /// is what the fishing gate asks "is the player facing water". Empty means
    /// "unknown terrain", matching the `tri_normals` fallback convention.
    pub tri_terrain: Vec<u8>,

    pub cell_index: std::collections::HashMap<(i32, i32), Vec<u32>>,

    /// DAT file the triangles came from. Grounding against a zone the player
    /// is no longer in sticks entities to the wrong surface (the nearest-floor
    /// snap is a fixed point), so the auto-loader clears this resource the
    /// moment the effective zone DAT changes instead of waiting for the new
    /// load to land.
    pub source_file_id: Option<u32>,

    /// Per triangle, parallel to `indices.chunks(3)`: the placeholder shell it
    /// belongs to, `NO_SUB_AREA_LINK` for ordinary zone surface. Empty means
    /// "no shells here", matching the `tri_normals` fallback convention.
    pub tri_sub_area: Vec<u32>,
    pub tri_lighting: Vec<Option<GroundLighting>>,
    /// Per triangle, parallel to `indices.chunks(3)`: the owning collision object's water
    /// surface height in Bevy Y ([`MzbInstance::water_height_bevy`]). Empty or short means
    /// no water surface.
    pub tri_water_height: Vec<Option<f32>>,
    /// Per triangle, parallel to `indices.chunks(3)`: the owning collision
    /// object's map number ([`TerrainContactPlacement::map_number`]). Empty or
    /// short means map 0, as for an object without contact metadata.
    pub tri_map_number: Vec<u8>,
    /// Per triangle, parallel to `indices.chunks(3)`: the owning collision
    /// object's place code ([`TerrainContactPlacement::place_code`]). Empty or
    /// short means a clear code.
    pub tri_place_code: Vec<bool>,

    /// Placement visibility lists of this block's collision objects, read
    /// through `TerrainContactFace::object_index`.
    pub visibility: Arc<mzb::CollisionVisibilityLists>,

    /// The zone-line boxes of the file, in FFXI zone space
    /// ([`MzbCollisionGeometry::arrival_starts_on_floor`]). Empty for a block loaded away from its
    /// authored place.
    pub zone_line_boxes: Vec<ZoneInteraction>,
}

/// Semantic contact metadata retained for a reference-derived terrain resolver.
#[derive(Clone, Copy, Debug)]
pub struct TerrainContactFace {
    pub source_order_supported: bool,
    pub vertices: [Vec3; 3],
    pub normal: Vec3,
    pub valid: bool,
    pub reverse_winding: bool,
    pub deferred: bool,
    pub object_index: Option<u32>,
    pub source_cell: (u16, u16),
    pub vertical_bounds: [f32; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TerrainContactGrid {
    pub width: u16,
    pub depth: u16,
    pub extended: bool,
}

impl TerrainContactGrid {
    /// Column and row of the 4-yalm cell over a Bevy position. Either can lie outside the grid.
    pub fn cell_of(&self, x: f32, z: f32) -> (i32, i32) {
        (
            ((x + f32::from(self.width) * 2.0) * 0.25) as i32,
            ((-z + f32::from(self.depth) * 2.0) * 0.25) as i32,
        )
    }

    /// The cells up to `reach` cells from the one over a Bevy position, each bound kept inside
    /// the grid.
    pub fn window(&self, x: f32, z: f32, reach: i32) -> [std::ops::RangeInclusive<i32>; 2] {
        let (column, row) = self.cell_of(x, z);
        [(column, self.width), (row, self.depth)].map(|(at, len)| {
            let last = (i32::from(len) - 1).max(0);
            (at - reach).clamp(0, last)..=(at + reach).clamp(0, last)
        })
    }
}

/// One step of the contact cell walk.
enum CellStep<'a> {
    Face(&'a TerrainContactFace),
    /// The sections that the reference links into this main-grid cell while it runs
    /// come here: after the cell's own faces and before the interior's.
    Linked(TerrainContactGrid, (u16, u16)),
}

#[derive(Clone, Copy, Debug)]
pub struct TerrainContactPlacement {
    pub source_order_supported: bool,
    pub world_transform: Mat4,
    pub normal_transform: Mat3,
    pub reverse_winding: bool,
    pub deferred: bool,
    pub object_index: Option<u32>,
    pub source_cell: (u16, u16),
    pub vertical_bounds: [f32; 2],
    pub grid: TerrainContactGrid,
    /// `ffxi_dat::mzb::CollisionContact::map_number`: the zone-map sub id the
    /// clock and Map window select while the player stands on this object.
    pub map_number: u8,
    /// `ffxi_dat::mzb::CollisionContact::place_code`.
    pub place_code: bool,
}

/// Where a placed seed finds support.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SeedResolution {
    /// Wire z of the floor the seed lands on.
    Floor(f32),
    /// Up-facing surfaces exist, but only beyond the seed's reach above and below it.
    Floorless,
    /// No up-facing surface in the column.
    Unresolved,
}

/// Every loaded zone block's collision, queried as one surface.
///
/// A sub-area interior does not floor its own doorway: measured over the
/// shipped town zones, 15-271 one-yalm columns per interior are floored by the
/// parent block only, and that is the doorway approach itself. So the two
/// blocks are folded into a single column read rather than replacing one with
/// the other, and each query applies its selection rule once over the union.
///
/// The blocks are shared and immutable once set, so a clone is a cheap snapshot that
/// another thread can query.
#[derive(Resource, Default, Clone)]
pub struct MzbCollisionGeometry {
    slots: [Arc<MzbCollisionBlock>; ZONE_BLOCK_SLOTS],
    /// Which shell every query walks past. It belongs to the query, not to the blocks:
    /// the suppression changes at a doorway, and a doorway crossing costs no reload.
    suppressed: Option<u32>,
}

impl MzbCollisionGeometry {
    /// Ordered authored contacts around a sphere-center motion segment.
    /// Missing metadata or an out-of-grid origin returns `None`.
    pub fn terrain_contact_candidates(
        &self,
        start: Vec3,
        end: Vec3,
    ) -> Option<Vec<TerrainContactFace>> {
        self.terrain_contact_candidates_linked(start, end, |contact| *contact, |_, _, _| {})
    }

    /// [`Self::terrain_contact_candidates`] with the caller's own sections in the walk:
    /// `linked` runs once for each main-grid cell, at the place of that cell's linked sections.
    pub fn terrain_contact_candidates_linked<T>(
        &self,
        start: Vec3,
        end: Vec3,
        face: impl Fn(&TerrainContactFace) -> T,
        mut linked: impl FnMut(TerrainContactGrid, (u16, u16), &mut Vec<T>),
    ) -> Option<Vec<T>> {
        let mut result = Vec::new();
        let loaded = self.visit_contact_cells(start, |step| match step {
            CellStep::Face(contact) => {
                if contact.valid
                    && contact.vertical_bounds[0] <= start.y.max(end.y) + 0.5
                    && contact.vertical_bounds[1] >= start.y.min(end.y) - 0.5
                {
                    result.push(face(contact));
                }
            }
            CellStep::Linked(grid, cell) => linked(grid, cell, &mut result),
        })?;
        loaded.then_some(result)
    }

    /// Height of the highest authored face that a vertical segment through `feet` crosses.
    /// The segment runs from `above` over the feet to `depth` under them.
    ///
    /// The reference frame-commit probe counts every face in the contact cells,
    /// whatever its contact flag, so this query does not filter on `valid`.
    /// An object counts only when its vertical bounds overlap the segment.
    /// An out-of-grid point has no ground.
    pub fn terrain_ground_probe(&self, feet: Vec3, above: f32, depth: f32) -> Option<f32> {
        let (top, bottom) = (feet.y + above, feet.y - depth);
        let point = Vec2::new(feet.x, feet.z);
        let mut raw = Vec::new();
        self.visit_contact_cells(feet, |step| {
            let CellStep::Face(contact) = step else {
                return;
            };
            if contact.vertical_bounds[0] > top || contact.vertical_bounds[1] < bottom {
                return;
            }
            raw.extend(column_crossing(contact, point));
        })?;
        let mut best: Option<f32> = None;
        for ColumnCrossing { height, .. } in confirmed_crossings(raw) {
            if height <= top && height > bottom && best.is_none_or(|b| height > b) {
                best = Some(height);
            }
        }
        best
    }

    /// Visits the contacts in the cells around `at`, in contact order. The first loaded
    /// block gives the grid. In each of its cells come that block's contacts, the linked
    /// step, then the other blocks' contacts at the same world cell.
    /// Returns whether any block is loaded, or `None` when contact metadata is
    /// missing or `at` is outside the grid.
    fn visit_contact_cells(&self, at: Vec3, mut visit: impl FnMut(CellStep<'_>)) -> Option<bool> {
        let mut blocks = self.slots.iter().filter(|block| !block.indices.is_empty());
        let Some(main) = blocks.next() else {
            return Some(false);
        };
        let grid = main.contact_grid?;
        let interiors = blocks
            .map(|block| block.contact_grid.map(|own| (block, own)))
            .collect::<Option<Vec<_>>>()?;
        let width = i32::from(grid.width);
        let depth = i32::from(grid.depth);
        let (column, row) = grid.cell_of(at.x, at.z);
        if column < 0 || column >= width || row < 0 || row >= depth {
            return None;
        }
        let reach = if grid.extended { 2 } else { 1 };
        for row in (row - reach).max(0)..=(row + reach).min(depth - 1) {
            for column in (column - reach).max(0)..=(column + reach).min(width - 1) {
                let cell = (column as u16, row as u16);
                self.visit_block_cell(main, cell, &mut visit)?;
                visit(CellStep::Linked(grid, cell));
                for &(block, own) in &interiors {
                    // Both grids share their centre.
                    let own_column = column - (width - i32::from(own.width)) / 2;
                    let own_row = row - (depth - i32::from(own.depth)) / 2;
                    if (0..i32::from(own.width)).contains(&own_column)
                        && (0..i32::from(own.depth)).contains(&own_row)
                    {
                        let own_cell = (own_column as u16, own_row as u16);
                        self.visit_block_cell(block, own_cell, &mut visit)?;
                    }
                }
            }
        }
        Some(true)
    }

    /// One block's contacts in one of its cells. `None` when contact metadata is missing.
    fn visit_block_cell(
        &self,
        block: &MzbCollisionBlock,
        cell: (u16, u16),
        visit: &mut impl FnMut(CellStep<'_>),
    ) -> Option<()> {
        for &index in block.contact_cells.get(&cell).into_iter().flatten() {
            if block.is_suppressed(index, self.suppressed) {
                continue;
            }
            let contact = block.tri_contacts[index]?;
            if !contact.source_order_supported {
                return None;
            }
            visit(CellStep::Face(&contact));
        }
        Some(())
    }

    /// Merged triangle soup of every loaded block (suppressed slot skipped),
    /// already in Bevy space, for mirroring the zone into an external physics
    /// trimesh (avian3d bridge). Suppressed shell triangles are walk-through in
    /// every MZB query; the physics mesh mirrors that or interiors get invisible
    /// walls.
    pub fn trimesh_data(&self) -> (Vec<Vec3>, Vec<[u32; 3]>) {
        let mut positions: Vec<Vec3> = Vec::new();
        let mut tris: Vec<[u32; 3]> = Vec::new();
        for block in self.slots.iter() {
            if block.indices.is_empty() {
                continue;
            }
            let base = positions.len() as u32;
            positions.extend_from_slice(&block.positions);
            for (i, t) in block.indices.as_chunks::<3>().0.iter().enumerate() {
                if block.is_suppressed(i, self.suppressed) {
                    continue;
                }
                tris.push([base + t[0], base + t[1], base + t[2]]);
            }
        }
        (positions, tris)
    }
}

/// Height where the vertical line through `point` (x, z) crosses a triangle.
/// A triangle seen edge-on from above has no crossing.
#[cfg(test)]
fn vertical_crossing(vertices: &[Vec3; 3], point: Vec2) -> Option<f32> {
    let (height, min_weight) = vertical_crossing_weights(vertices, point)?;
    (min_weight >= 0.0).then_some(height)
}

/// Height at the plane crossing under `point`, with the smallest barycentric weight there.
/// A negative weight means `point` lies outside the triangle.
fn vertical_crossing_weights(vertices: &[Vec3; 3], point: Vec2) -> Option<(f32, f32)> {
    let flat = vertices.map(|v| Vec2::new(v.x, v.z));
    let area = (flat[1] - flat[0]).perp_dot(flat[2] - flat[0]);
    if area.abs() < 1.0e-9 {
        return None;
    }
    let w0 = (flat[1] - point).perp_dot(flat[2] - point) / area;
    let w1 = (flat[2] - point).perp_dot(flat[0] - point) / area;
    let w2 = 1.0 - w0 - w1;
    Some((
        w0 * vertices[0].y + w1 * vertices[1].y + w2 * vertices[2].y,
        w0.min(w1).min(w2),
    ))
}

/// One face crossing a ground column: its height, its vertical bounds, and whether the column
/// only grazes the face edge within `EDGE_SLACK`.
#[derive(Clone, Copy)]
struct ColumnCrossing {
    height: f32,
    bounds: [f32; 2],
    grazing: bool,
}

/// Crossings of a column through the faces `contact` visits. A grazing crossing counts only
/// when another grazing face meets it at the same height, as a shared edge of one surface does.
/// A face edge with no neighbour in the cells keeps the reference's tile-seam gap.
fn confirmed_crossings(raw: Vec<ColumnCrossing>) -> Vec<ColumnCrossing> {
    let grazing: Vec<f32> = raw.iter().filter(|c| c.grazing).map(|c| c.height).collect();
    raw.into_iter()
        .filter(|c| {
            !c.grazing
                || grazing
                    .iter()
                    .filter(|h| (**h - c.height).abs() < 1e-3)
                    .count()
                    >= 2
        })
        .collect()
}

fn column_crossing(contact: &TerrainContactFace, point: Vec2) -> Option<ColumnCrossing> {
    let (height, min_weight) = vertical_crossing_weights(&contact.vertices, point)?;
    (min_weight >= -EDGE_SLACK).then_some(ColumnCrossing {
        height,
        bounds: contact.vertical_bounds,
        grazing: min_weight < 0.0,
    })
}

#[derive(Clone)]
pub struct LoadedZoneGeom {
    pub submeshes: Arc<Vec<MzbSubMesh>>,
    pub instances: Arc<Vec<MzbInstance>>,

    /// The collision block of the meshes at their authored place.
    pub collision: Arc<MzbCollisionBlock>,

    pub mmb_spawns: Result<ZoneMmbBuild, String>,
}

impl LoadedZoneGeom {
    /// Builds the collision block of every triangle in the file, so it runs in the load task.
    pub fn new(
        file_id: u32,
        submeshes: Vec<MzbSubMesh>,
        instances: Vec<MzbInstance>,
        mmb_spawns: Result<ZoneMmbBuild, String>,
    ) -> Self {
        let mut collision = build_collision_geometry(&submeshes, &instances, Some(file_id));
        if let Ok(build) = &mmb_spawns {
            collision.visibility = Arc::clone(&build.visibility);
            collision.zone_line_boxes = build.zone_line_boxes.clone();
        }
        Self {
            submeshes: Arc::new(submeshes),
            instances: Arc::new(instances),
            collision: Arc::new(collision),
            mmb_spawns,
        }
    }
}

#[derive(Resource, Default)]
pub struct LoadMzbInFlight {
    pub tasks: std::collections::HashMap<ZoneGeomKey, (Vec<LoadMzbRequest>, Task<LoadedZoneGeom>)>,
}

impl LoadMzbInFlight {
    /// Whether a load is outstanding for `slot`. The "zone is ready" gates ask
    /// this about [`ZONE_SLOT_MAIN`] only: an interior streaming in behind a
    /// doorway is not a zone transition, and treating it as one re-raises the
    /// loading overlay and stalls the minimap bake every time the player walks
    /// into a shop.
    pub fn pending_in_slot(&self, slot: u8) -> bool {
        self.tasks
            .values()
            .any(|(reqs, _)| reqs.iter().any(|r| r.slot == slot))
    }

    /// Whether a load is outstanding in *any* slot. A gate whose correctness
    /// needs the collision set to be complete asks this rather than
    /// [`Self::pending_in_slot`]: `sub_area_activation` swaps an interior in
    /// behind the exterior shell asynchronously, and mid-swap an indoor
    /// player's column can legitimately hold only the shell above them.
    pub fn any_pending(&self) -> bool {
        !self.tasks.is_empty()
    }
}

#[derive(Resource, Default)]
pub struct ZoneGeomCache {
    pub entries: VecDeque<(ZoneGeomKey, LoadedZoneGeom)>,
}

pub type ZoneGeomKey = (u32, Option<usize>, Option<u32>);

pub const ZONE_GEOM_CACHE_CAP: usize = 4;

impl ZoneGeomCache {
    fn get_and_promote(&mut self, key: ZoneGeomKey) -> Option<LoadedZoneGeom> {
        let pos = self.entries.iter().position(|(k, _)| *k == key)?;
        let entry = self.entries.remove(pos)?;
        let geom = entry.1.clone();
        self.entries.push_front(entry);
        Some(geom)
    }

    fn insert(&mut self, key: ZoneGeomKey, geom: LoadedZoneGeom) {
        if let Some(pos) = self.entries.iter().position(|(k, _)| *k == key) {
            self.entries.remove(pos);
        }
        self.entries.push_front((key, geom));
        while self.entries.len() > ZONE_GEOM_CACHE_CAP {
            self.entries.pop_back();
        }
    }
}

pub const MZB_GRID_CELL: f32 = 8.0;

/// research/XIClient/src/XIClient/source/World/Zone/Terrain/CollisionManager.cpp
/// CollisionManager::InterpolatePosition splits collision candidates at
/// `|ObjectNormal.y| <= 0.708`: a steeper face pushes the movement sphere
/// out sideways, a flatter one carries the height. cos(45 deg).
pub const FLOOR_NORMAL_MIN: f32 = 0.708;

/// Length of the upward second segment of [`MzbCollisionGeometry::ground_remote`].
pub const REMOTE_GROUND_UP_REACH: f32 = 15.0;

/// The noise that the high ray origin of a column query leaves in a hit height, in yalms.
const COLUMN_HIT_NOISE: f32 = 1e-4;

/// Faces whose heights in a column differ by less than this meet at an edge there.
const SEAM_HEIGHT: f32 = 1e-3;

/// The face that a reference floor probe keeps while it walks its faces.
///
/// A later face replaces the kept one only when it is strictly nearer to the probe's start. The
/// kept squared distance is single precision and the new one is not. So of faces that meet at one
/// height, the last wins when that distance rounds up and the first wins when it does not. The
/// probe read (-701, 116) and (-700, 116) of zone 105 gives the first and the last face.
struct NearestFace {
    distance_sq: f32,
    normal: Option<Vec3>,
}

impl NearestFace {
    const EMPTY: Self = Self {
        distance_sq: f32::INFINITY,
        normal: None,
    };

    fn offer(&mut self, start: f32, height: f32, normal: Vec3) {
        let distance_sq = (f64::from(start) - f64::from(height)).powi(2);
        if distance_sq < f64::from(self.distance_sq) {
            self.distance_sq = distance_sq as f32;
            self.normal = Some(normal);
        }
    }
}

/// The per-zone span of [`MzbCollisionGeometry::ground_remote`], in yalms.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RemoteGroundWindow {
    /// How far over the point segment 1 starts, and how far under it segment 2 starts.
    pub start_above: f32,
    /// How far under the point segment 1 ends.
    pub down: f32,
}

/// Zones whose segment 1 is shorter than the default. Read from the zone-load
/// table of `FFXiMain.dll` 30261102_0 (`docs/remote-actor-grounding-observations.md`).
const REMOTE_GROUND_DOWN_BY_ZONE: [(u16, f32); 5] =
    [(42, 3.0), (185, 7.0), (186, 7.0), (187, 3.0), (188, 4.8)];

/// The only zone whose start offset is not the default.
const REMOTE_GROUND_SHORT_START_ZONE: u16 = 149;

impl RemoteGroundWindow {
    pub const DEFAULT: Self = Self {
        start_above: 2.0,
        down: 50.0,
    };

    /// The span of the cast under a leg-pair midpoint, for
    /// [`MzbCollisionGeometry::ground_remote_down`]
    /// (docs/leg-pair-floor-normal-reference-implement-084c-w690-20261226.json).
    pub fn for_leg_pair(zone: Option<u16>) -> Self {
        let short_start = zone == Some(REMOTE_GROUND_SHORT_START_ZONE);
        Self {
            start_above: if short_start { 1.5 } else { 2.0 },
            down: 40.0,
        }
    }

    pub fn for_zone(zone: Option<u16>) -> Self {
        let Some(zone) = zone else {
            return Self::DEFAULT;
        };
        let start_above = if zone == REMOTE_GROUND_SHORT_START_ZONE {
            0.5
        } else {
            Self::DEFAULT.start_above
        };
        let down = REMOTE_GROUND_DOWN_BY_ZONE
            .iter()
            .find(|(id, _)| *id == zone)
            .map_or(Self::DEFAULT.down, |(_, down)| *down);
        Self { start_above, down }
    }
}

/// Below this the placement matrix is singular and its inverse-transpose is all
/// NaN, which would silently make every triangle in the placement non-grounding.
const NORMAL_MATRIX_MIN_DET: f32 = 1e-6;

/// Tallest rise [`MzbCollisionGeometry::ground_step`] will climb in one tick.
///
/// Accepts the authored half-yalm plaza curb in North San d'Oria (DAT 331).
/// The former 0.4-yalm limit blocked that curb. Larger structural rises remain
/// outside the step band. The walker derives its sweep clearance from this
/// same limit, so floor reach and horizontal clearance agree.
pub const MAX_GROUND_STEP_UP: f32 = 0.5;

/// f32 slack on the step-up reach boundary. The column ray is cast from a fixed
/// high origin, so reported hit heights carry ~1e-4-yalm numerical noise at zone
/// coordinate magnitudes — without this slack, a floor sitting exactly at
/// `feet + max_rise` (or exactly at current level) is coin-flipped in and out of
/// reach. Half a millimetre: invisible to gameplay, decisive over the noise.
const STEP_UP_REACH_EPSILON: f32 = 5e-4;

/// Fall window for a freshly placed walker, in yalms from the seed
/// ([`MzbCollisionGeometry::ground_seed_wire_z`]).
///
/// The highest floor above the seed that still takes the walker. In the reference it
/// takes a floor up to 0.786 above the seed and falls past one 0.811 above it
/// (docs/silver-sea-floor-choice-paired-implement-d433-w172-20261226.json). Its placement
/// cast starts only [`MAP_QUERY_START_OFFSET`] above the seed. The rest is taken to be the
/// body, a sphere of radius 0.4 on the feet, which lifts out of a floor it touches.
const GROUND_SEED_FLOOR_ABOVE: f32 = 0.8;
/// Farthest a floor may lie below the seed and still catch it when no nearer
/// surface above competes. Not decoded. A reference scan in Zeruhn Mines
/// (`!pos -100 Y -25 172`, floor wire z 5.5) snapped from 64.7 below the seed and
/// held from 65.0 (docs/zeruhn-far-below-limit-reference-impl-zer-w69-20261206.json).
/// One column only; other floor heights are unscanned. The Gustaberg scan bounds
/// [`GROUND_SEED_UP_REACH`], not this reach: those seeds lie under their floor.
const GROUND_SEED_FAR_DOWN_REACH: f32 = 64.85;
/// Downward reach of the reference's one-shot local snap through the contact cells
/// (50 minus the 0.51 start offset). Zeruhn's 64.7 snap is not explained by it, so the
/// column fallback keeps [`GROUND_SEED_FAR_DOWN_REACH`].
const GROUND_CONTACT_DOWN_REACH: f32 = 49.49;
/// Fall window used while a surface above the seed competes: a recorded seed
/// with a floor 3.9 above and one 12.5 below was caught by the one above, and a
/// seabed 6 below still wins over a dock 4 above. Reuses the map-number reach.
const GROUND_SEED_DOWN_REACH: f32 = MAP_QUERY_DOWN_REACH;
/// Farthest a surface above the seed may lie and still catch it. At North
/// Gustaberg x -290 z 380 the collision floor is at wire z 39.5. The reference
/// snapped up to it from seed z 53.9 (14.4 below it) and held at 54.0 (14.5 below)
/// (docs/floorless-hold-threshold-paired-impl-thr-w56-20261206.json). A plateau
/// 62.5 above a seed in the same column is held under, not climbed to. The value
/// equals the map-number up segment, which fits the scan; the placement cast
/// itself is not decoded.
const GROUND_SEED_UP_REACH: f32 = MAP_QUERY_UP_REACH;

/// Map-number query segments, in yalms from the feet
/// ([`MzbCollisionGeometry::map_number_at`]; FFXiMain VA 0x101827A0).
const MAP_QUERY_START_OFFSET: f32 = 0.51;
const MAP_QUERY_DOWN_REACH: f32 = 9.49;
const MAP_QUERY_UP_REACH: f32 = 14.49;

/// Farthest a floor may lie below a zone arrival that starts on it: the 30 yalm probe less its
/// start offset ([`MzbCollisionGeometry::arrival_starts_on_floor`]).
const ARRIVAL_FLOOR_DOWN_REACH: f32 = 29.49;

/// Place-code query segments, in yalms from the feet
/// ([`MzbCollisionGeometry::place_code_at`]). FFXiMain VA 0x101813F0,
/// game 30261102_0, casts from 0.51 above the feet to 100 yalms below that
/// start. On a miss it casts from 0.51 below the feet to 15 above them.
const PLACE_QUERY_START_OFFSET: f32 = 0.51;
const PLACE_QUERY_DOWN_REACH: f32 = 100.0 - PLACE_QUERY_START_OFFSET;
const PLACE_QUERY_UP_REACH: f32 = 15.0;

/// How far below the camera eye the visibility-list probe's downward segment ends. Its start and
/// its upward segment are those of the place-code query. FFXiMain VA 0x101829C0, game
/// 30261102_0 (docs/charts/world-render-visibility-floor.md).
const VISIBILITY_QUERY_DOWN_REACH: f32 = 100.0;

impl MzbCollisionBlock {
    pub fn tri_count(&self) -> usize {
        self.indices.len() / 3
    }

    /// World triangles retail's chase camera sees — everything except the
    /// `DoubleSidedSkipPolicy` skip set and a suppressed interior shell (the
    /// shell is invisible and walk-through while its interior is active; a
    /// camera colliding with it would pull in against nothing). The camera BVH
    /// and every camera probe must come through
    /// [`MzbCollisionGeometry::camera_triangles`], which folds this over every
    /// loaded block, or they disagree with the game.
    ///
    /// Filtering happens here, before the BVH is built, because `CollisionBvh`
    /// reorders its triangle copy by leaf order: no per-triangle array can be
    /// mapped back once it has, so the skip cannot be applied afterwards.
    fn camera_triangles(&self, suppressed: Option<u32>) -> Vec<[Vec3; 3]> {
        let desynced = !self.camera_skip.is_empty() && self.camera_skip.len() != self.tri_count();
        if desynced {
            warn!(
                camera_skip = self.camera_skip.len(),
                tri_count = self.tri_count(),
                "camera_skip desynced from the triangle list; skipping by a stale index would \
                 drop the wrong surfaces, so nothing is skipped"
            );
        }
        self.indices
            .as_chunks::<3>()
            .0
            .iter()
            .enumerate()
            .filter(|(i, _)| desynced || !self.camera_skip.get(*i).copied().unwrap_or(false))
            .filter(|(i, _)| !self.is_suppressed(*i, suppressed))
            .map(|(_, t)| {
                [
                    self.positions[t[0] as usize],
                    self.positions[t[1] as usize],
                    self.positions[t[2] as usize],
                ]
            })
            .collect()
    }

    /// A triangle's vertices, authored normal and mesh flags word.
    fn surface(&self, tri_id: usize) -> ([Vec3; 3], Vec3, u16) {
        let v = self.corners(tri_id);
        let normal = match self.tri_normals.get(tri_id) {
            Some(n) => *n,
            None => (v[1] - v[0]).cross(v[2] - v[0]).normalize_or_zero(),
        };
        let flags = self.tri_mesh_flags.get(tri_id).copied().unwrap_or(0);
        (v, normal, flags)
    }

    fn is_suppressed(&self, tri_id: usize, suppressed: Option<u32>) -> bool {
        self.tri_sub_area
            .get(tri_id)
            .is_some_and(|link| mzb::is_suppressed_placeholder(*link, suppressed))
    }

    fn for_each_hit_in_column(
        &self,
        xz: Vec2,
        suppressed: Option<u32>,
        mut visit: impl FnMut(usize, f32, Vec3),
    ) {
        const RAY_ORIGIN_Y: f32 = 1000.0;
        let orig = Vec3::new(xz.x, RAY_ORIGIN_Y, xz.y);
        let dir = Vec3::new(0.0, -1.0, 0.0);
        self.for_each_tri_id_in_column(xz, suppressed, |tri_id| {
            self.visit_tri(orig, dir, tri_id, &mut visit);
        });
    }

    fn for_each_triangle_in_column(
        &self,
        xz: Vec2,
        suppressed: Option<u32>,
        mut visit: impl FnMut(usize, [Vec3; 3]),
    ) {
        self.for_each_tri_id_in_column(xz, suppressed, |tri_id| {
            visit(tri_id, self.corners(tri_id));
        });
    }

    /// Each unsuppressed triangle that may cross the vertical column at `xz`, in cell order.
    fn for_each_tri_id_in_column(
        &self,
        xz: Vec2,
        suppressed: Option<u32>,
        mut visit: impl FnMut(usize),
    ) {
        let mut visit_tri = |tri_id: usize| {
            if !self.is_suppressed(tri_id, suppressed) {
                visit(tri_id);
            }
        };

        if !self.cell_index.is_empty() {
            let cell = (
                (xz.x / MZB_GRID_CELL).floor() as i32,
                (xz.y / MZB_GRID_CELL).floor() as i32,
            );
            if let Some(tri_ids) = self.cell_index.get(&cell) {
                for &tri_id in tri_ids {
                    visit_tri(tri_id as usize);
                }
            }
            return;
        }

        for tri_id in 0..(self.indices.len() / 3) {
            visit_tri(tri_id);
        }
    }

    fn visit_tri(
        &self,
        orig: Vec3,
        dir: Vec3,
        tri_id: usize,
        visit: &mut impl FnMut(usize, f32, Vec3),
    ) {
        let corners = self.corners(tri_id);
        let [v0, v1, v2] = corners;
        if let Some(t) = ray_tri_intersect(orig, dir, v0, v1, v2) {
            let hit_y = orig.y + t * dir.y;
            visit(tri_id, hit_y, self.facing(tri_id, corners));
        }
    }

    fn corners(&self, tri_id: usize) -> [Vec3; 3] {
        let base = tri_id * 3;
        std::array::from_fn(|corner| self.positions[self.indices[base + corner] as usize])
    }

    fn facing(&self, tri_id: usize, [v0, v1, v2]: [Vec3; 3]) -> Vec3 {
        match self.tri_normals.get(tri_id) {
            Some(n) => *n,
            None => (v1 - v0).cross(v2 - v0).normalize_or_zero(),
        }
    }
}

/// The floor the water ripple routine reads; see [`MzbCollisionGeometry::ripple_floor`].
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct RippleFloor {
    /// `None` without a face, or when the face lies more than [`RIPPLE_TERRAIN_REACH`] below
    /// the feet.
    pub terrain: Option<mzb::TerrainType>,
    /// The face's object water surface in Bevy Y. `None` for a legacy record without it.
    pub water_surface: Option<f32>,
}

const RIPPLE_CAST_ABOVE_OWN: f64 = 0.5;
const RIPPLE_CAST_ABOVE_OTHER: f64 = 2.0;
const RIPPLE_CAST_DEPTH: f64 = 40.0;
const RIPPLE_TERRAIN_REACH: f64 = 0.4;
/// How far outside a triangle, in barycentric weight, still counts as on its edge.
const RIPPLE_EDGE_TOLERANCE: f64 = 1e-4;

/// The height where the vertical line at `xz` meets the triangle. Computed in f64 so that two
/// faces 1e-5 apart stay apart.
fn column_hit_y([v0, v1, v2]: [Vec3; 3], xz: Vec2) -> Option<f64> {
    let [a, b, c] = [v0.as_dvec3(), v1.as_dvec3(), v2.as_dvec3()];
    let (px, pz) = (f64::from(xz.x), f64::from(xz.y));
    let area = (b.z - c.z) * (a.x - c.x) + (c.x - b.x) * (a.z - c.z);
    if area == 0.0 {
        return None;
    }
    let wa = ((b.z - c.z) * (px - c.x) + (c.x - b.x) * (pz - c.z)) / area;
    let wb = ((c.z - a.z) * (px - c.x) + (a.x - c.x) * (pz - c.z)) / area;
    let wc = 1.0 - wa - wb;
    [wa, wb, wc]
        .iter()
        .all(|&w| w >= -RIPPLE_EDGE_TOLERANCE)
        .then_some(wa * a.y + wb * b.y + wc * c.y)
}

/// Ranks two step-eligible floors for [`MzbCollisionGeometry::ground_step`].
///
/// Inside a `window`-sized band around the feet both blocks genuinely floor the
/// column — a shop doorway is floored by the town block *and* by the interior,
/// 0-136 such columns per interior — and retail has the player standing in the
/// interior there, so the higher slot wins. Outside the band the nearest floor
/// wins, exactly as with a single block, and ties keep the incumbent.
fn step_candidate_beats(cand: (u8, f32), best: (u8, f32), feet_y: f32, window: f32) -> bool {
    let (cand_slot, cand_y) = cand;
    let (best_slot, best_y) = best;
    let cand_dist = (cand_y - feet_y).abs();
    let best_dist = (best_y - feet_y).abs();
    if cand_slot != best_slot && cand_dist <= window && best_dist <= window {
        return cand_slot > best_slot;
    }
    cand_dist < best_dist
}

impl MzbCollisionGeometry {
    pub fn from_block(block: MzbCollisionBlock) -> Self {
        let mut geom = Self::default();
        geom.set_block(ZONE_SLOT_MAIN, block);
        geom
    }

    pub fn block(&self, slot: u8) -> &MzbCollisionBlock {
        &self.slots[slot as usize]
    }

    pub fn set_block(&mut self, slot: u8, block: impl Into<Arc<MzbCollisionBlock>>) {
        self.slots[slot as usize] = block.into();
    }

    pub fn clear_block(&mut self, slot: u8) {
        self.slots[slot as usize] = Arc::default();
    }

    /// Stop colliding with the shell the given interior replaced, the way
    /// `CollisionManager::KO_CharaCollision` does: the shell's triangles stay in
    /// the block and are walked past, so no reload is needed and the shell comes
    /// straight back when the player leaves. Applies across slots because a
    /// suppressed link is suppressed everywhere retail walks.
    pub fn set_suppressed(&mut self, sub_area: Option<u32>) {
        self.suppressed = sub_area;
    }

    /// DAT file the main zone block came from — the zone the player is in. An
    /// interior in [`ZONE_SLOT_SUB_AREA`] is a block *within* that zone and
    /// never answers "which zone is loaded".
    pub fn source_file_id(&self) -> Option<u32> {
        self.block(ZONE_SLOT_MAIN).source_file_id
    }

    pub fn tri_count(&self) -> usize {
        self.slots.iter().map(|block| block.tri_count()).sum()
    }

    pub fn camera_triangles(&self) -> Vec<[Vec3; 3]> {
        self.slots
            .iter()
            .flat_map(|block| block.camera_triangles(self.suppressed))
            .collect()
    }

    /// The source grid of the first loaded block, or `None` when a loaded block has none.
    pub fn source_grid(&self) -> Option<TerrainContactGrid> {
        let mut blocks = self.slots.iter().filter(|block| !block.indices.is_empty());
        let main = blocks.next()?.contact_grid?;
        blocks
            .all(|block| block.contact_grid.is_some())
            .then_some(main)
    }

    /// Visits every unsuppressed triangle of the collision objects that the source grid lists in
    /// `cell`, a column and row of [`Self::source_grid`], with its vertices, authored normal and
    /// mesh flags word. A triangle can reach past its cell.
    pub fn for_each_triangle_in_cell(
        &self,
        (column, row): (i32, i32),
        mut visit: impl FnMut([Vec3; 3], Vec3, u16),
    ) {
        let Some(grid) = self.source_grid() else {
            return;
        };
        for block in self.slots.iter().filter(|block| !block.indices.is_empty()) {
            let Some(own) = block.contact_grid else {
                continue;
            };
            // Both grids share their centre.
            let column = column - (i32::from(grid.width) - i32::from(own.width)) / 2;
            let row = row - (i32::from(grid.depth) - i32::from(own.depth)) / 2;
            if !(0..i32::from(own.width)).contains(&column)
                || !(0..i32::from(own.depth)).contains(&row)
            {
                continue;
            }
            let cell = (column as u16, row as u16);
            for &tri_id in block.contact_cells.get(&cell).into_iter().flatten() {
                if block.is_suppressed(tri_id, self.suppressed) {
                    continue;
                }
                let (v, normal, flags) = block.surface(tri_id);
                visit(v, normal, flags);
            }
        }
    }

    /// Visits every unsuppressed triangle whose grid cells overlap the XZ rectangle
    /// `[min, max]`, once each, with its vertices, authored normal and mesh flags word
    /// ([`MzbCollisionBlock::tri_mesh_flags`]). A triangle is a candidate, not a guaranteed
    /// overlap: the cell grid is coarser than the rectangle.
    pub fn for_each_triangle_near(
        &self,
        min: Vec2,
        max: Vec2,
        mut visit: impl FnMut([Vec3; 3], Vec3, u16),
    ) {
        let cell = |v: f32| (v / MZB_GRID_CELL).floor() as i32;
        let mut seen = std::collections::HashSet::new();
        for block in &self.slots {
            seen.clear();
            for cz in cell(min.y)..=cell(max.y) {
                for cx in cell(min.x)..=cell(max.x) {
                    let Some(tri_ids) = block.cell_index.get(&(cx, cz)) else {
                        continue;
                    };
                    for &tri_id in tri_ids {
                        let tri_id = tri_id as usize;
                        if !seen.insert(tri_id) || block.is_suppressed(tri_id, self.suppressed) {
                            continue;
                        }
                        let (v, normal, flags) = block.surface(tri_id);
                        visit(v, normal, flags);
                    }
                }
            }
        }
    }

    pub fn ground_raycast(&self, xz: Vec2, ceiling_y: f32) -> Option<f32> {
        let mut best_y: Option<f32> = None;
        self.for_each_hit_in_column(xz, |_, _, hit_y, normal| {
            if normal.y < FLOOR_NORMAL_MIN || hit_y > ceiling_y {
                return;
            }
            best_y = Some(match best_y {
                Some(prev) if prev > hit_y => prev,
                _ => hit_y,
            });
        });
        best_y
    }

    /// Up-facing floor in this column whose height is closest to `ref_y`.
    /// Unlike [`Self::ground_raycast`]'s one-sided `ceiling` cutoff, "nearest"
    /// is a fixed point under grounding (a grounded entity's nearest floor is
    /// the floor it stands on), so it doesn't oscillate when the reference Y
    /// wobbles near a cutoff, and it picks the entity's own level in a
    /// multi-floor building instead of the floor above.
    ///
    /// Down-facing surfaces are rejected: accepting them (`normal.y.abs()`)
    /// makes the underside of every roof a landing surface, which is how a short
    /// walk in Lower Jeuno used to strand the player on a ceiling (kuluu-0nnl).
    pub fn ground_nearest(&self, xz: Vec2, ref_y: f32) -> Option<f32> {
        let mut best: Option<f32> = None;
        self.for_each_hit_in_column(xz, |_, _, hit_y, normal| {
            if normal.y < FLOOR_NORMAL_MIN {
                return;
            }
            best = Some(match best {
                Some(prev) if (prev - ref_y).abs() <= (hit_y - ref_y).abs() => prev,
                _ => hit_y,
            });
        });
        best
    }

    /// The reference floor for a remote actor whose height reference is `ref_y`.
    ///
    /// Rule 3 of `docs/remote-actor-grounding-observations.md`. Segment 1 runs
    /// down from `window.start_above` over the point to `window.down` under it,
    /// and its first hit is the highest floor in that span. If it misses,
    /// segment 2 runs up from `window.start_above` under the point for
    /// [`REMOTE_GROUND_UP_REACH`], and its first hit is the lowest floor there.
    /// A floor at the end of a segment is not a hit. Zone 261 event 36 places its
    /// book exactly 50 yalms over the ground, and the book stays there.
    ///
    /// The query has no slope limit: the reference stands a remote actor on a face
    /// steeper than [`FLOOR_NORMAL_MIN`]
    /// (`docs/two-players-slope-grounding-observations-20261223.json`).
    /// The reference does not say if the cast rejects down-facing triangles.
    /// This query rejects them.
    pub fn ground_remote(&self, xz: Vec2, ref_y: f32, window: RemoteGroundWindow) -> Option<f32> {
        self.ground_remote_floor(xz, ref_y, window)
            .map(|(height, _)| height)
    }

    /// The floor that segment 1 of [`Self::ground_remote`] finds, without the upward
    /// segment 2. The per-frame ground pass of event actors missed a floor 2.5 yalms
    /// over the actor (docs/event-move2-reground-reference-observations-20261221.json).
    pub fn ground_remote_down(
        &self,
        xz: Vec2,
        ref_y: f32,
        window: RemoteGroundWindow,
    ) -> Option<f32> {
        // Segment 2 runs only after segment 1 missed, so its floor lies over segment 1.
        self.ground_remote(xz, ref_y, window)
            .filter(|height| *height <= ref_y + window.start_above)
    }

    /// [`Self::ground_remote`] with the normal of the triangle it chose.
    pub fn ground_remote_floor(
        &self,
        xz: Vec2,
        ref_y: f32,
        window: RemoteGroundWindow,
    ) -> Option<(f32, Vec3)> {
        self.remote_floor_among(xz, ref_y, window, |normal| normal.y > 0.0)
    }

    /// [`Self::ground_remote_floor`] over walkable faces only, those that meet
    /// [`FLOOR_NORMAL_MIN`]. It gives the floor normal under an actor that
    /// another system placed, the local player included.
    pub fn ground_remote_walkable_floor(
        &self,
        xz: Vec2,
        ref_y: f32,
        window: RemoteGroundWindow,
    ) -> Option<(f32, Vec3)> {
        self.remote_floor_among(xz, ref_y, window, |normal| normal.y >= FLOOR_NORMAL_MIN)
    }

    fn remote_floor_among(
        &self,
        xz: Vec2,
        ref_y: f32,
        window: RemoteGroundWindow,
        accepts: impl Fn(Vec3) -> bool,
    ) -> Option<(f32, Vec3)> {
        let down_start = ref_y + window.start_above;
        let down_end = ref_y - window.down + COLUMN_HIT_NOISE;
        let up_start = ref_y - window.start_above;
        let up_end = up_start + REMOTE_GROUND_UP_REACH - COLUMN_HIT_NOISE;
        let mut down_hit: Option<(f32, Vec3)> = None;
        let mut up_hit: Option<(f32, Vec3)> = None;
        let mut down_faces: Vec<(f32, Vec3)> = Vec::new();
        self.for_each_hit_in_column(xz, |_, _, hit_y, normal| {
            if !accepts(normal) {
                return;
            }
            let on_down = hit_y <= down_start && hit_y > down_end;
            let on_up = hit_y >= up_start && hit_y < up_end;
            if on_down {
                down_faces.push((hit_y, normal));
            }
            if on_down && down_hit.is_none_or(|(prev, _)| hit_y > prev) {
                down_hit = Some((hit_y, normal));
            }
            if on_up && up_hit.is_none_or(|(prev, _)| hit_y < prev) {
                up_hit = Some((hit_y, normal));
            }
        });
        let down_hit = down_hit.map(|(height, normal)| {
            let on_seam = down_faces
                .iter()
                .any(|(other, facing)| height - other < SEAM_HEIGHT && *facing != normal);
            let seam = on_seam
                .then(|| self.seam_floor_normal(xz, down_start, height, &accepts))
                .flatten();
            (height, seam.unwrap_or(normal))
        });
        down_hit.or(up_hit)
    }

    /// The normal that the reference probe takes where faces of different slopes meet at `height`,
    /// for a segment that starts at `start`. It walks the contact cells in their order and keeps
    /// one face by the rule of [`NearestFace`]. `None` when contact metadata is missing.
    fn seam_floor_normal(
        &self,
        xz: Vec2,
        start: f32,
        height: f32,
        accepts: impl Fn(Vec3) -> bool,
    ) -> Option<Vec3> {
        let mut nearest = NearestFace::EMPTY;
        self.visit_contact_cells(Vec3::new(xz.x, height, xz.y), |step| {
            let CellStep::Face(contact) = step else {
                return;
            };
            let normal = contact.normal.normalize_or_zero();
            if !accepts(normal) {
                return;
            }
            let crossing = column_hit_y(contact.vertices, xz).map(|crossing| crossing as f32);
            if let Some(crossing) = crossing.filter(|y| (y - height).abs() < SEAM_HEIGHT) {
                nearest.offer(start, crossing, normal);
            }
        })?;
        nearest.normal
    }

    /// [`Self::ground_nearest`] restricted to floors the walker could actually
    /// step up onto. Unbounded downwards — descending a ledge is a fall, and
    /// with no gravity model a downward snap is how a fall is expressed.
    ///
    /// This is the player-movement entry point. `ground_nearest` is for placing
    /// an entity whose height is already known-good (other PCs, mobs, markers),
    /// where a reference Y far below the floor must still snap up.
    ///
    /// `STEP_UP_REACH_EPSILON` absorbs the ~1e-4-yalm f32 noise the column ray's
    /// fixed high origin leaves in reported hit heights, so a riser sitting
    /// exactly at the bound (a real stair step right at MAX_GROUND_STEP_UP) is
    /// not coin-flipped out of reach.
    pub fn ground_step(&self, xz: Vec2, feet_y: f32, max_rise: f32) -> Option<f32> {
        let mut best: Option<(u8, f32)> = None;
        self.for_each_hit_in_column(xz, |slot, _, hit_y, normal| {
            if normal.y < FLOOR_NORMAL_MIN || hit_y > feet_y + max_rise + STEP_UP_REACH_EPSILON {
                return;
            }
            let cand = (slot, hit_y);
            if best.is_none_or(|prev| step_candidate_beats(cand, prev, feet_y, max_rise)) {
                best = Some(cand);
            }
        });
        best.map(|(_, hit_y)| hit_y)
    }

    /// [`Self::ground_step`] with an escape hatch for a walker already beneath
    /// every floor in its column. Walking cannot reach that state — descent is
    /// unbounded, so the floor you are standing on is always within reach — it
    /// only arises from a bad server seed or from walking into a hillside while
    /// wall collision is missing (kuluu-q5sn). Holding height there wedges the
    /// wire z permanently, because the server persists and echoes back whatever
    /// c2s 0x015 sends (kuluu-mo4q).
    pub fn ground_or_recover(&self, xz: Vec2, feet_y: f32, max_rise: f32) -> Option<f32> {
        self.ground_step(xz, feet_y, max_rise)
            .or_else(|| self.ground_nearest(xz, feet_y))
    }

    /// [`Self::ground_or_recover`] in wire coordinates: bevy.x = ffxi.x,
    /// bevy.z = -ffxi.y, bevy.y = -ffxi.z.
    pub fn ground_or_recover_wire_z(&self, x: f32, y: f32, z: f32) -> Option<f32> {
        self.ground_or_recover(Vec2::new(x, -y), -z, MAX_GROUND_STEP_UP)
            .map(|floor_bevy_y| -floor_bevy_y)
    }

    /// Surface height for a freshly placed walker at a wire position, as a wire z.
    ///
    /// Placement can begin below terrain or beside a steep face. The walkable-floor
    /// cutoff must not discard the initial support surface. This does not change
    /// the slope or step limits used during walking.
    ///
    /// A seed with an up-facing surface within `GROUND_SEED_DOWN_REACH` below it
    /// (or `GROUND_SEED_FLOOR_ABOVE` above it) falls to the highest such surface,
    /// so a seed under a dock lands on the seabed. With no surface in that window,
    /// the nearest surface above wins: a floor 3.9 above beats one 12.5 below.
    /// With nothing above either, a floor up to `GROUND_SEED_FAR_DOWN_REACH` below
    /// catches the seed.
    pub fn ground_seed_wire_z(&self, x: f32, y: f32, z: f32) -> Option<f32> {
        match self.ground_seed_resolution(x, y, z) {
            SeedResolution::Floor(z) => Some(z),
            SeedResolution::Floorless | SeedResolution::Unresolved => None,
        }
    }

    /// Whether a zone arrival sent to the wire point (`x`, `y`, `z`) starts on its floor `floor_z`.
    /// Otherwise it starts at the sent height and drops.
    ///
    /// The reference starts it on the floor when a zone-line box of the zone holds the sent point
    /// and its floor probe hits (docs/charts/zone-arrival-floor.md). A placement inside the zone
    /// does not run this test. The 0.001 that the reference adds over the floor is left out.
    pub fn arrival_starts_on_floor(&self, x: f32, y: f32, z: f32, floor_z: f32) -> bool {
        (-MAP_QUERY_UP_REACH..=ARRIVAL_FLOOR_DOWN_REACH).contains(&(floor_z - z))
            && self
                .block(ZONE_SLOT_MAIN)
                .zone_line_boxes
                .iter()
                .any(|line| line.contains([x, z, y]))
    }

    /// [`Self::ground_seed_wire_z`] that tells a seed with only out-of-reach floors
    /// from one with no up-facing surface. The reference keeps the placed height and
    /// refuses travel there (62.5 under the Gustaberg plateau), so that floor does not
    /// catch it. A nearer surface above the seed still wins, within `GROUND_SEED_UP_REACH`.
    pub fn ground_seed_resolution(&self, x: f32, y: f32, z: f32) -> SeedResolution {
        let seed_y = -z;
        if let Some(resolution) = self.contact_seed_resolution(x, y, seed_y) {
            return resolution;
        }
        let mut above: Option<f32> = None;
        let mut fall: Option<f32> = None;
        let mut far_fall: Option<f32> = None;
        let mut any = false;
        self.for_each_hit_in_column(Vec2::new(x, -y), |_, _, height, normal| {
            if !height.is_finite() || !normal.is_finite() || normal.y <= 0.0 {
                return;
            }
            any = true;
            if height <= seed_y + GROUND_SEED_FLOOR_ABOVE {
                if height >= seed_y - GROUND_SEED_DOWN_REACH {
                    if fall.is_none_or(|prior| height > prior) {
                        fall = Some(height);
                    }
                } else if height >= seed_y - GROUND_SEED_FAR_DOWN_REACH
                    && far_fall.is_none_or(|prior| height > prior)
                {
                    far_fall = Some(height);
                }
            } else if height <= seed_y + GROUND_SEED_UP_REACH
                && above.is_none_or(|prior| height < prior)
            {
                above = Some(height);
            }
        });
        match fall.or(above).or(far_fall) {
            Some(height) => SeedResolution::Floor(-height),
            None if any => SeedResolution::Floorless,
            None => SeedResolution::Unresolved,
        }
    }

    /// Seed placement through the contact cells, as the reference casts it after a
    /// zone arrival (docs/ground-placement-after-pos-implement-0013-w26-20261212.json).
    ///
    /// Segment 1 runs from `GROUND_SEED_FLOOR_ABOVE` above the seed down to
    /// `GROUND_CONTACT_DOWN_REACH` below it and keeps the highest crossing. On a miss,
    /// segment 2 runs from `MAP_QUERY_START_OFFSET` below the seed up to
    /// `GROUND_SEED_UP_REACH` above it and keeps the lowest. Both use only the contact
    /// cells and up-facing faces, so a seed on a seam that the contact faces miss
    /// holds in place. Segment filters keep objects whose vertical bounds overlap the
    /// segment, without margin.
    ///
    /// `None` when contact metadata is missing or the seed lies outside the grid.
    fn contact_seed_resolution(&self, x: f32, y: f32, seed_y: f32) -> Option<SeedResolution> {
        let point = Vec2::new(x, -y);
        let (down_top, down_bottom) = (
            seed_y + GROUND_SEED_FLOOR_ABOVE,
            seed_y - GROUND_CONTACT_DOWN_REACH,
        );
        let (up_top, up_bottom) = (
            seed_y + GROUND_SEED_UP_REACH,
            seed_y - MAP_QUERY_START_OFFSET,
        );
        let (mut down, mut up): (Option<f32>, Option<f32>) = (None, None);
        let mut raw = Vec::new();
        let loaded = self.visit_contact_cells(Vec3::new(x, seed_y, -y), |step| {
            let CellStep::Face(contact) = step else {
                return;
            };
            // A down-facing underside is no support: the column hold of the recorded
            // Northern San d'Oria placement past an upper floor edge lands under an
            // overhang's underside on the ground floor.
            if !contact.normal.is_finite() || contact.normal.y <= 0.0 {
                return;
            }
            raw.extend(column_crossing(contact, point));
        })?;
        for ColumnCrossing {
            height,
            bounds: [low, high],
            ..
        } in confirmed_crossings(raw)
        {
            if high >= down_bottom
                && low <= down_top
                && height <= down_top
                && height > down_bottom
                && down.is_none_or(|best| height > best)
            {
                down = Some(height);
            }
            if high >= up_bottom
                && low <= up_top
                && height >= up_bottom
                && height <= up_top
                && up.is_none_or(|best| height < best)
            {
                up = Some(height);
            }
        }
        if !loaded {
            return None;
        }
        if let Some(height) = down.or(up) {
            return Some(SeedResolution::Floor(-height));
        }
        let mut any = false;
        self.for_each_hit_in_column(point, |_, _, height, _| any |= height.is_finite());
        Some(if any {
            SeedResolution::Floorless
        } else {
            SeedResolution::Unresolved
        })
    }

    /// Highest up-facing floor in `xz`'s column at or below `ceiling_y + slack`.
    /// The slack above the nominal ceiling keeps a coplanar slab that meets its
    /// neighbour along a shared edge (quantized f32 vertices differ by ~1e-4) from
    /// flickering out of reach — the same edge noise that made Bastok's stair edge
    /// coin-flip grounding.
    pub fn ground_floor_at(&self, xz: Vec2, ceiling_y: f32, slack: f32) -> Option<f32> {
        let mut best: Option<f32> = None;
        self.for_each_hit_in_column(xz, |_, _, hit_y, normal| {
            if normal.y < FLOOR_NORMAL_MIN || hit_y > ceiling_y + slack {
                return;
            }
            best = Some(match best {
                Some(prev) if prev >= hit_y => prev,
                _ => hit_y,
            });
        });
        best
    }

    pub fn ground_raycast_all(&self, xz: Vec2) -> Vec<(f32, Vec3)> {
        let mut hits: Vec<(f32, Vec3)> = Vec::new();
        self.for_each_hit_in_column(xz, |_, _, hit_y, normal| hits.push((hit_y, normal)));
        hits.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        hits
    }

    /// Terrain of the up-facing floor in this column nearest `ref_y` — the same
    /// surface [`Self::ground_nearest`] would place an entity on, so "what am I
    /// standing on / looking at" and "where would I stand" cannot disagree.
    pub fn terrain_nearest(&self, xz: Vec2, ref_y: f32) -> Option<mzb::TerrainType> {
        let (slot, tri_id) = self.floor_nearest(xz, ref_y)?;
        mzb::TerrainType::from_nibble(*self.block(slot).tri_terrain.get(tri_id)?)
    }

    /// The collision face the water ripple routine reads under an actor whose feet are at
    /// `feet`. It casts down from just above the feet and takes the highest face; an exact tie
    /// keeps the first in slot and triangle order. The own character's cast starts lower and
    /// meets faces of either side, another actor's only up-facing floors
    /// (docs/ripple-shadow-river-reference-readings-implement-c399-w70-20261224.json).
    pub fn ripple_floor(&self, feet: Vec3, own: bool) -> RippleFloor {
        let above = if own {
            RIPPLE_CAST_ABOVE_OWN
        } else {
            RIPPLE_CAST_ABOVE_OTHER
        };
        let (from, to) = (
            f64::from(feet.y) + above,
            f64::from(feet.y) - RIPPLE_CAST_DEPTH,
        );
        let mut best: Option<(f64, u8, usize)> = None;
        for (slot, block) in self.slots.iter().enumerate() {
            block.for_each_triangle_in_column(feet.xz(), self.suppressed, |tri_id, corners| {
                let Some(hit_y) = column_hit_y(corners, feet.xz()) else {
                    return;
                };
                if hit_y > from || hit_y < to {
                    return;
                }
                if !own && block.facing(tri_id, corners).y < FLOOR_NORMAL_MIN {
                    return;
                }
                if best.is_none_or(|(prev, _, _)| hit_y > prev) {
                    best = Some((hit_y, slot as u8, tri_id));
                }
            });
        }
        let Some((hit_y, slot, tri_id)) = best else {
            return RippleFloor::default();
        };
        let block = self.block(slot);
        let under_reach = f64::from(feet.y) - hit_y <= RIPPLE_TERRAIN_REACH;
        RippleFloor {
            terrain: block
                .tri_terrain
                .get(tri_id)
                .filter(|_| under_reach)
                .and_then(|t| mzb::TerrainType::from_nibble(*t)),
            water_surface: block.tri_water_height.get(tri_id).copied().flatten(),
        }
    }

    /// Water surface height, in Bevy Y, of the collision object that owns the floor
    /// [`Self::terrain_nearest`] reads. `None` when that object carries no water height, or
    /// one of 0, which only [`Self::ripple_floor`] treats as a surface.
    pub fn water_surface_nearest(&self, xz: Vec2, ref_y: f32) -> Option<f32> {
        let (slot, tri_id) = self.floor_nearest(xz, ref_y)?;
        self.block(slot)
            .tri_water_height
            .get(tri_id)
            .copied()
            .flatten()
            .filter(|&surface| surface != 0.0)
    }

    /// The up-facing triangle in this column whose hit is nearest `ref_y`.
    fn floor_nearest(&self, xz: Vec2, ref_y: f32) -> Option<(u8, usize)> {
        let mut best: Option<(f32, u8, usize)> = None;
        self.for_each_hit_in_column(xz, |slot, tri_id, hit_y, normal| {
            if normal.y < FLOOR_NORMAL_MIN {
                return;
            }
            if best.is_none_or(|(prev, _, _)| (hit_y - ref_y).abs() < (prev - ref_y).abs()) {
                best = Some((hit_y, slot, tri_id));
            }
        });
        best.map(|(_, slot, tri_id)| (slot, tri_id))
    }

    // research/XIClient/src/XIClient/include/World/Zone/Terrain/CollisionQuery.hpp CollisionQuery.
    pub fn lighting_at(&self, feet: Vec3) -> Option<GroundLighting> {
        let mut best: Option<(u8, f32, usize)> = None;
        self.for_each_hit_in_column(feet.xz(), |slot, tri, height, normal| {
            if normal.y < FLOOR_NORMAL_MIN
                || height > feet.y + MAX_GROUND_STEP_UP + STEP_UP_REACH_EPSILON
            {
                return;
            }
            if best.is_none_or(|(old_slot, old_height, _)| {
                step_candidate_beats(
                    (slot, height),
                    (old_slot, old_height),
                    feet.y,
                    MAX_GROUND_STEP_UP,
                )
            }) {
                best = Some((slot, height, tri));
            }
        });
        let (slot, _, tri) = best?;
        self.block(slot).tri_lighting.get(tri).copied().flatten()
    }

    /// Map number of the collision object under `feet`, 0 when nothing is hit.
    ///
    /// The reference casts a segment from 0.51 above the feet to 9.49 below.
    /// On a miss it casts from 0.51 below to 14.49 above. Any facing counts.
    /// Each cast keeps the hit nearest its start; that choice is assumed, because
    /// the recorded points each cross one object
    /// (docs/map-cell-selection-observations.md).
    pub fn map_number_at(&self, feet: Vec3) -> u8 {
        self.object_hit_at(
            feet,
            MAP_QUERY_START_OFFSET,
            MAP_QUERY_DOWN_REACH,
            MAP_QUERY_UP_REACH,
        )
        .map_or(0, |(slot, tri)| {
            self.block(slot)
                .tri_map_number
                .get(tri)
                .copied()
                .unwrap_or(0)
        })
    }

    /// Place code of the collision object under `feet`, false when nothing is hit.
    ///
    /// The segments are longer than the map-number query's; the hit choice is
    /// the same assumption.
    pub fn place_code_at(&self, feet: Vec3) -> bool {
        self.object_hit_at(
            feet,
            PLACE_QUERY_START_OFFSET,
            PLACE_QUERY_DOWN_REACH,
            PLACE_QUERY_UP_REACH,
        )
        .is_some_and(|(slot, tri)| {
            self.block(slot)
                .tri_place_code
                .get(tri)
                .copied()
                .unwrap_or(false)
        })
    }

    /// Visibility list of the collision object under the camera `eye`, `None` when
    /// nothing is hit or the object has no list.
    ///
    /// Each frame the reference probes the collision map at its camera eye and draws the world
    /// from the hit object's list (docs/charts/world-render-visibility-floor.md).
    pub fn visibility_list_at(&self, eye: Vec3) -> Option<ActiveVisibilityList> {
        let (slot, tri) = self.object_hit_at(
            eye,
            PLACE_QUERY_START_OFFSET,
            VISIBILITY_QUERY_DOWN_REACH,
            PLACE_QUERY_UP_REACH,
        )?;
        let block = self.block(slot);
        let object = block
            .tri_contacts
            .get(tri)
            .copied()
            .flatten()?
            .object_index?;
        let list = block.visibility.list_of_object(object)?;
        Some(ActiveVisibilityList {
            slot,
            list,
            lists: Arc::clone(&block.visibility),
        })
    }

    // The downward cast keeps the highest hit and the upward cast the lowest:
    // each keeps the hit nearest its start.
    fn object_hit_at(
        &self,
        feet: Vec3,
        start_offset: f32,
        down_reach: f32,
        up_reach: f32,
    ) -> Option<(u8, usize)> {
        let mut down: Option<(f32, u8, usize)> = None;
        let mut up: Option<(f32, u8, usize)> = None;
        self.for_each_hit_in_column(feet.xz(), |slot, tri, height, _| {
            let rel = height - feet.y;
            if (-down_reach..=start_offset).contains(&rel)
                && down.is_none_or(|(best, _, _)| height > best)
            {
                down = Some((height, slot, tri));
            }
            if (-start_offset..=up_reach).contains(&rel)
                && up.is_none_or(|(best, _, _)| height < best)
            {
                up = Some((height, slot, tri));
            }
        });
        down.or(up).map(|(_, slot, tri)| (slot, tri))
    }

    /// Whether any up-facing floor in this column, from `from_y` down to
    /// `from_y - max_drop`, is water.
    ///
    /// Unlike [`Self::terrain_nearest`], this deliberately looks *past* the
    /// surface the player is standing on. A quay, pier or bridge railing puts
    /// solid ground at the angler's own height with the water several yalms
    /// below, and the nearest-floor answer there is always more quay — which is
    /// exactly where fishing is most obviously expected to work.
    pub fn water_below(&self, xz: Vec2, from_y: f32, max_drop: f32) -> bool {
        let mut found = false;
        self.for_each_hit_in_column(xz, |slot, tri_id, hit_y, normal| {
            if found || normal.y < FLOOR_NORMAL_MIN {
                return;
            }
            if hit_y > from_y + WATER_PROBE_HEAD_ROOM || hit_y < from_y - max_drop {
                return;
            }
            found = self
                .block(slot)
                .tri_terrain
                .get(tri_id)
                .and_then(|t| mzb::TerrainType::from_nibble(*t))
                .is_some_and(mzb::TerrainType::is_water);
        });
        found
    }

    /// The terrain of the nearest surface at or below `from_y`, within `reach`.
    /// Any facing counts as a surface, as a downward ray would find it. `None`
    /// means no surface, or a nibble outside the known terrain values.
    pub fn terrain_first_below(
        &self,
        xz: Vec2,
        from_y: f32,
        reach: f32,
    ) -> Option<mzb::TerrainType> {
        let mut best: Option<(f32, u8, usize)> = None;
        self.for_each_hit_in_column(xz, |slot, tri_id, hit_y, _| {
            if hit_y > from_y || hit_y < from_y - reach {
                return;
            }
            if best.is_none_or(|(prev, _, _)| hit_y > prev) {
                best = Some((hit_y, slot, tri_id));
            }
        });
        let (_, slot, tri_id) = best?;
        self.block(slot)
            .tri_terrain
            .get(tri_id)
            .and_then(|t| mzb::TerrainType::from_nibble(*t))
    }

    /// Whether the nearest surface at or below `from_y`, within `reach`, is
    /// water. Any facing counts as a surface, as a downward ray would find it.
    pub fn water_first_below(&self, xz: Vec2, from_y: f32, reach: f32) -> bool {
        self.terrain_first_below(xz, from_y, reach)
            .is_some_and(mzb::TerrainType::is_water)
    }

    /// Whether any unsuppressed triangle crosses the segment `from`..`to`.
    pub fn segment_blocked(&self, from: Vec3, to: Vec3) -> bool {
        let dir = to - from;
        let lo = Vec2::new(from.x.min(to.x), from.z.min(to.z));
        let hi = Vec2::new(from.x.max(to.x), from.z.max(to.z));
        let mut blocked = false;
        self.for_each_triangle_near(lo, hi, |[v0, v1, v2], _, _| {
            if !blocked {
                blocked = ray_tri_intersect(from, dir, v0, v1, v2).is_some_and(|t| t <= 1.0);
            }
        });
        blocked
    }

    /// Every loaded block's hits in one column, tagged with the slot that owns
    /// them so a query can reach that block's parallel per-triangle arrays and
    /// break ties between blocks.
    fn for_each_hit_in_column(&self, xz: Vec2, mut visit: impl FnMut(u8, usize, f32, Vec3)) {
        for (slot, block) in self.slots.iter().enumerate() {
            block.for_each_hit_in_column(xz, self.suppressed, |tri_id, hit_y, normal| {
                visit(slot as u8, tri_id, hit_y, normal)
            });
        }
    }
}

fn build_collision_geometry_at(
    submeshes: &[MzbSubMesh],
    instances: &[MzbInstance],
    file_id: Option<u32>,
    world_pos: Vec3,
) -> MzbCollisionBlock {
    let placed: Vec<MzbInstance> = instances
        .iter()
        .map(|instance| MzbInstance {
            bevy_transform: Transform {
                translation: instance.bevy_transform.translation + world_pos,
                ..instance.bevy_transform
            },
            contact: instance.contact.map(|contact| TerrainContactPlacement {
                world_transform: Mat4::from_translation(world_pos) * contact.world_transform,
                vertical_bounds: contact.vertical_bounds.map(|height| height + world_pos.y),
                ..contact
            }),
            ..*instance
        })
        .collect();
    let mut block = build_collision_geometry(submeshes, &placed, file_id);
    // Source-grid traversal for translated area blocks needs a separate adapter.
    // Preserve the existing resolver until that mapping has executable evidence.
    if world_pos != Vec3::ZERO {
        block.contact_grid = None;
    }
    block
}

/// Bakes placed submeshes into the geometry the player grounds on. The client
/// and the `zz-*` collision probes both go through here, so a probe can't
/// disagree with what the game actually walks on.
///
/// Every submesh contributes, regardless of mesh flag bit 0: that bit is
/// `doesnt_block_los` (`ffxi-dat/src/mzb.rs`), a line-of-sight property that
/// ordinary walkable street tiles set. Gating collision on it left 13% of the
/// Lower Jeuno street columns with no floor to ground against (kuluu-0nnl).
pub fn build_collision_geometry(
    submeshes: &[MzbSubMesh],
    instances: &[MzbInstance],
    file_id: Option<u32>,
) -> MzbCollisionBlock {
    let mut positions: Vec<Vec3> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    let mut tri_normals: Vec<Vec3> = Vec::new();
    let mut tri_contacts = Vec::new();
    let mut camera_skip: Vec<bool> = Vec::new();
    let mut tri_mesh_flags: Vec<u16> = Vec::new();
    let mut tri_terrain: Vec<u8> = Vec::new();
    let mut tri_sub_area: Vec<u32> = Vec::new();
    let mut tri_lighting = Vec::new();
    let mut tri_water_height = Vec::new();
    let mut tri_map_number = Vec::new();
    let mut tri_place_code = Vec::new();
    let mut missing = 0usize;

    for inst in instances {
        let Some(sub) = submeshes.get(inst.submesh_idx) else {
            continue;
        };
        let n_mat = Mat3::from_mat4(inst.bevy_transform.to_matrix());
        let n_mat = if n_mat.determinant().abs() > NORMAL_MATRIX_MIN_DET {
            n_mat.inverse().transpose()
        } else {
            Mat3::IDENTITY
        };

        let base = positions.len() as u32;
        positions.extend(
            sub.positions
                .iter()
                .map(|v| inst.bevy_transform.transform_point(Vec3::from_array(*v))),
        );
        indices.extend(sub.indices.iter().map(|i| i + base));
        for t in 0..sub.indices.len() / 3 {
            tri_contacts.push(inst.contact.and_then(|contact| {
                sub.tri_normal.get(t).map(|normal| TerrainContactFace {
                    source_order_supported: contact.source_order_supported,
                    vertices: std::array::from_fn(|corner| {
                        contact.world_transform.transform_point3(Vec3::from_array(
                            sub.positions[sub.indices[t * 3 + corner] as usize],
                        ))
                    }),
                    normal: contact.normal_transform * Vec3::from_array(*normal),
                    valid: sub.tri_contact_valid.get(t).copied().unwrap_or(true),
                    reverse_winding: contact.reverse_winding,
                    deferred: contact.deferred,
                    object_index: contact.object_index,
                    source_cell: contact.source_cell,
                    vertical_bounds: contact.vertical_bounds,
                })
            }));
            match sub.tri_normal.get(t) {
                Some(n) => tri_normals.push((n_mat * Vec3::from_array(*n)).normalize_or_zero()),
                None => {
                    missing += 1;
                    tri_normals.push(Vec3::ZERO);
                }
            }
            camera_skip.push(mzb::double_sided_skip(
                sub.flags,
                sub.tri_camera_transparent.get(t).copied().unwrap_or(false),
            ));
            tri_mesh_flags.push(sub.flags);
            tri_terrain.push(sub.tri_terrain.get(t).copied().unwrap_or_default());
            tri_sub_area.push(inst.sub_area_link);
            tri_lighting.push(inst.lighting);
            tri_water_height.push(inst.water_height_bevy);
            tri_map_number.push(inst.contact.map_or(0, |contact| contact.map_number));
            tri_place_code.push(inst.contact.is_some_and(|contact| contact.place_code));
        }
    }

    if missing > 0 {
        warn!(
            ?file_id,
            missing,
            total_tris = indices.len() / 3,
            "MZB triangles without an authored normal cannot be told floor-from-ceiling, \
             so they will not ground"
        );
    }

    let mut contact_cells: std::collections::HashMap<_, Vec<usize>> =
        std::collections::HashMap::new();
    for (index, contact) in tri_contacts.iter().enumerate() {
        if let Some(contact) = contact {
            contact_cells
                .entry(contact.source_cell)
                .or_default()
                .push(index);
        }
    }
    for indices in contact_cells.values_mut() {
        indices.sort_by_key(|index| tri_contacts[*index].unwrap().deferred);
    }
    let contact_grid = if tri_contacts.iter().any(Option::is_none) {
        None
    } else {
        instances
            .iter()
            .find_map(|instance| instance.contact.map(|c| c.grid))
    };
    MzbCollisionBlock {
        cell_index: build_cell_index(&positions, &indices),
        positions,
        indices,
        tri_normals,
        tri_contacts,
        contact_grid,
        contact_cells,
        camera_skip,
        tri_mesh_flags,
        tri_terrain,
        tri_sub_area,
        tri_lighting,
        tri_water_height,
        tri_map_number,
        tri_place_code,
        source_file_id: file_id,
        visibility: Arc::default(),
        zone_line_boxes: Vec::new(),
    }
}

/// Slack above the angler's feet, so water lapping fractionally higher than the
/// stone they stand on is not excluded by float noise.
const WATER_PROBE_HEAD_ROOM: f32 = 0.5;

/// Distance of the water probe ahead of the angler, in yalms.
const FISH_PROBE_AHEAD: f32 = 4.0;

/// Height the probe segment and the probe point sit above the angler's feet.
const FISH_PROBE_RAISE: f32 = 1.0;

/// How far below the probe point the downward ray looks for water.
const FISH_PROBE_DOWN_REACH: f32 = 100.0;

/// Whether the player is facing water close enough to cast into, the terrain
/// half of the reference's `/fish` location check. `facing` is the unit
/// direction the character model looks along, in Bevy world space.
///
/// The recorded Selbina transect refuses on dry ground up to x43 and accepts
/// from x44.5, so only one point ahead is tested. It passes when the raised
/// segment from the angler to that point is free of collision and the first
/// surface below the point is water.
pub fn facing_water(geom: &MzbCollisionGeometry, pos: Vec3, facing: Vec3) -> bool {
    let from = pos + Vec3::Y * FISH_PROBE_RAISE;
    let probe = from + facing * FISH_PROBE_AHEAD;
    if geom.segment_blocked(from, probe) {
        return false;
    }
    geom.water_first_below(Vec2::new(probe.x, probe.z), probe.y, FISH_PROBE_DOWN_REACH)
}

/// Height above the feet where the dig ground probe starts, in yalms.
const DIG_PROBE_RAISE: f32 = 1.0;

/// How far below the probe start the dig ground probe looks, in yalms.
const DIG_PROBE_REACH: f32 = 10.0;

/// Whether the ground under `pos` lets a chocobo dig: the highest surface from one yalm
/// above to nine below the feet is path, grass, sand, snow or water
/// (kuluu-next-yqoc; reference samples recorded there).
pub fn ground_allows_dig(geom: &MzbCollisionGeometry, pos: Vec3) -> bool {
    use mzb::TerrainType as T;
    matches!(
        geom.terrain_first_below(
            Vec2::new(pos.x, pos.z),
            pos.y + DIG_PROBE_RAISE,
            DIG_PROBE_REACH
        ),
        Some(T::Path | T::Grass | T::Sand | T::Snow | T::ShallowWater | T::DeepWater)
    )
}

fn build_cell_index(
    positions: &[Vec3],
    indices: &[u32],
) -> std::collections::HashMap<(i32, i32), Vec<u32>> {
    let mut idx: std::collections::HashMap<(i32, i32), Vec<u32>> = std::collections::HashMap::new();
    for (tri_id, tri) in indices.as_chunks::<3>().0.iter().enumerate() {
        let v0 = positions[tri[0] as usize];
        let v1 = positions[tri[1] as usize];
        let v2 = positions[tri[2] as usize];
        let min_x = v0.x.min(v1.x).min(v2.x);
        let max_x = v0.x.max(v1.x).max(v2.x);
        let min_z = v0.z.min(v1.z).min(v2.z);
        let max_z = v0.z.max(v1.z).max(v2.z);
        let cx0 = (min_x / MZB_GRID_CELL).floor() as i32;
        let cx1 = (max_x / MZB_GRID_CELL).floor() as i32;
        let cz0 = (min_z / MZB_GRID_CELL).floor() as i32;
        let cz1 = (max_z / MZB_GRID_CELL).floor() as i32;
        for cz in cz0..=cz1 {
            for cx in cx0..=cx1 {
                idx.entry((cx, cz)).or_default().push(tri_id as u32);
            }
        }
    }
    idx
}

/// Barycentric slack that keeps a ray on a shared triangle edge inside one of its two triangles.
///
/// Placement transforms leave the shared vertices of a coplanar neighbour pair ~1e-4 yalm apart.
/// A column on that diagonal, such as x + depth = 34 in zone 231, then fell outside both
/// triangles and dropped to the floor below, where the reference stands on the edge.
const EDGE_SLACK: f32 = 2e-4;

fn ray_tri_intersect(orig: Vec3, dir: Vec3, v0: Vec3, v1: Vec3, v2: Vec3) -> Option<f32> {
    const EPS: f32 = 1e-7;
    let e1 = v1 - v0;
    let e2 = v2 - v0;
    let h = dir.cross(e2);
    let a = e1.dot(h);
    if a.abs() < EPS {
        return None;
    }
    let f = 1.0 / a;
    let s = orig - v0;
    let u = f * s.dot(h);
    if !(-EDGE_SLACK..=1.0 + EDGE_SLACK).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let v = f * dir.dot(q);
    if v < -EDGE_SLACK || u + v > 1.0 + EDGE_SLACK {
        return None;
    }
    let t = f * e2.dot(q);
    if t > EPS {
        Some(t)
    } else {
        None
    }
}

#[derive(Component)]
pub struct MzbNonCollisionMesh;

pub fn apply_zone_geom_visibility(
    draw: Res<DrawDistance>,
    mut q_collision: Query<&mut Visibility, (With<MzbCollisionMesh>, Without<MzbNonCollisionMesh>)>,
    mut q_noncollision: Query<
        &mut Visibility,
        (With<MzbNonCollisionMesh>, Without<MzbCollisionMesh>),
    >,
) {
    if !draw.is_changed() {
        return;
    }
    let (want_collision, want_noncollision) = match draw.zone_geom_mode {
        ZoneGeomMode::Off => (Visibility::Hidden, Visibility::Hidden),
        ZoneGeomMode::Collision => (Visibility::Inherited, Visibility::Hidden),
        ZoneGeomMode::All => (Visibility::Inherited, Visibility::Inherited),

        ZoneGeomMode::Camera => (Visibility::Inherited, Visibility::Hidden),
    };
    for mut v in q_collision.iter_mut() {
        if *v != want_collision {
            *v = want_collision;
        }
    }
    for mut v in q_noncollision.iter_mut() {
        if *v != want_noncollision {
            *v = want_noncollision;
        }
    }
}

#[derive(Component)]
pub struct MzbOverlay;

#[derive(Component)]
pub struct AutoMzbOverlay;

#[derive(Message, Debug, Clone, Copy)]
pub struct LoadMzbRequest {
    pub file_id: u32,

    pub chunk_idx: Option<usize>,
    pub world_pos: Vec3,

    pub auto_loaded: bool,

    /// Which [`ZoneBlockSlot`] this block occupies, stamped on every entity the
    /// request produces. Installing a block overwrites the slot's collision,
    /// area and light boxes, but not its entities: an issuer that is replacing
    /// an occupant calls [`ZoneBlockRetire::retire`] first.
    pub slot: u8,

    /// Sub-area the player is inside while this block is built, so
    /// `mzb::drawn_placements` can demote the placeholder shell it stands in for
    /// (retail `SetRenderTypes`). Part of the [`ZoneGeomCache`] key.
    pub active_sub_area: Option<u32>,
}

impl LoadMzbRequest {
    pub fn cache_key(&self) -> ZoneGeomKey {
        (self.file_id, self.chunk_idx, self.active_sub_area)
    }
}

pub struct MzbSubMesh {
    pub positions: Vec<[f32; 3]>,
    pub indices: Vec<u32>,

    pub tri_terrain: Vec<u8>,

    /// Authored face normal per triangle, mesh-local. MZB winding does not
    /// imply facing — measured over Lower Jeuno / Port Jeuno / Windurst Woods /
    /// West Ronfaure, the winding-derived normal is exactly antiparallel to the
    /// authored one for 70-98% of triangles and parallel for the rest, never
    /// anything between. So `(v1-v0).cross(v2-v0)` recovers the plane but not
    /// which side is up, and only this can tell a floor from a ceiling.
    pub tri_normal: Vec<[f32; 3]>,

    /// Raw per-triangle camera-transparent bit, kept uncombined with [`Self::flags`]
    /// so probes can inspect both inputs to `double_sided_skip` independently.
    pub tri_camera_transparent: Vec<bool>,

    /// Authored contact eligibility; camera and legacy grounding remain separate.
    pub tri_contact_valid: Vec<bool>,

    pub flags: u16,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GroundLighting {
    pub area: u32,
    pub lights: [Option<mzb::LightId>; mzb::LIGHT_REFERENCE_COUNT],
}

/// [`MzbCollisionGeometry::lighting_at`] results by exact feet position.
///
/// Actor lighting and point-light selection probe each actor every frame. A
/// standing actor repeats the same position, so its column walk is skipped.
/// A change to the collision resource clears the memo. Each system keeps its
/// own memo as a `Local`.
#[derive(Resource, Default)]
pub struct GroundLightingMemo {
    geometry_changed: Option<bevy::ecs::change_detection::Tick>,
    entries: std::collections::HashMap<[u32; 3], Option<GroundLighting>>,
    place_codes: std::collections::HashMap<[u32; 3], bool>,
}

impl GroundLightingMemo {
    /// Moving actors add one entry a frame each; past this the memo restarts.
    const LIMIT: usize = 1024;

    pub fn lighting_at(
        &mut self,
        geometry: &Res<MzbCollisionGeometry>,
        feet: Vec3,
    ) -> Option<GroundLighting> {
        self.refresh(geometry);
        *self
            .entries
            .entry(feet.to_array().map(f32::to_bits))
            .or_insert_with(|| geometry.lighting_at(feet))
    }

    /// [`MzbCollisionGeometry::place_code_at`], kept like the lighting.
    pub fn place_code_at(&mut self, geometry: &Res<MzbCollisionGeometry>, feet: Vec3) -> bool {
        self.refresh(geometry);
        *self
            .place_codes
            .entry(feet.to_array().map(f32::to_bits))
            .or_insert_with(|| geometry.place_code_at(feet))
    }

    fn refresh(&mut self, geometry: &Res<MzbCollisionGeometry>) {
        let changed = geometry.last_changed();
        let full = self.entries.len().max(self.place_codes.len()) >= Self::LIMIT;
        if self.geometry_changed != Some(changed) || full {
            self.entries.clear();
            self.place_codes.clear();
            self.geometry_changed = Some(changed);
        }
    }
}

pub struct MzbInstance {
    pub submesh_idx: usize,
    pub bevy_transform: Transform,

    pub water_height_bevy: Option<f32>,
    pub lighting: Option<GroundLighting>,

    /// `ffxi_dat::mzb::MzbPlacement::sub_area_link` — the interior whose shell
    /// this is, `NO_SUB_AREA_LINK` for ordinary zone surface.
    pub sub_area_link: u32,
    pub contact: Option<TerrainContactPlacement>,
}

/// A zero CollisionDataOffset is a legal state, not a degraded parse: the
/// voyage scenery has none; the passenger hull occupies a separate MZB.
pub fn load_mzb_placed(
    root: &DatRoot,
    file_id: u32,
    chunk_idx: Option<usize>,
) -> Result<(Vec<MzbSubMesh>, Vec<MzbInstance>), String> {
    let (header, plain, _chunks) = load_decrypted(root, file_id, chunk_idx)?;

    if !header.has_collision_data() {
        info!(
            "MZB {file_id}: no collision section (substructure type {}); zone has no static collision",
            header.substructure_type
        );
        return Ok((Vec::new(), Vec::new()));
    }

    let bindings = mzb::parse_light_bindings(&plain, &header);
    let placements =
        mzb::parse_placements(&plain, &header).map_err(|e| format!("MZB parse_placements: {e}"))?;

    if placements.is_empty() {
        warn!(
            "MZB {file_id}: collision section at 0x{:X} yielded no placements for a {}x{} grid; \
             falling back to unplaced collision meshes",
            header.collision_data_offset,
            header.grid_cells_x(),
            header.grid_cells_z()
        );
        let meshes =
            mzb::parse_meshes(&plain, &header).map_err(|e| format!("MZB parse_meshes: {e}"))?;

        let pool = AsyncComputeTaskPool::get();
        let baked: Vec<Option<MzbSubMesh>> = pool.scope(|s| {
            for m in &meshes {
                s.spawn(async move {
                    if m.vertices.is_empty() || m.triangles.is_empty() {
                        None
                    } else {
                        Some(bake_submesh(m))
                    }
                });
            }
        });
        let mut submeshes = Vec::with_capacity(baked.len());
        let mut instances = Vec::with_capacity(baked.len());
        for sub in baked.into_iter().flatten() {
            let idx = submeshes.len();
            submeshes.push(sub);
            instances.push(MzbInstance {
                submesh_idx: idx,
                bevy_transform: Transform::IDENTITY,
                water_height_bevy: None,
                lighting: None,
                sub_area_link: 0,
                contact: None,
            });
        }
        return Ok((submeshes, instances));
    }

    let mut unique_offsets: Vec<u32> = Vec::new();
    let mut offset_to_idx: std::collections::HashMap<u32, usize> = std::collections::HashMap::new();
    for p in &placements {
        if let std::collections::hash_map::Entry::Vacant(e) = offset_to_idx.entry(p.geometry_offset)
        {
            e.insert(unique_offsets.len());
            unique_offsets.push(p.geometry_offset);
        }
    }

    let pool = AsyncComputeTaskPool::get();
    let baked: Vec<Option<MzbSubMesh>> = pool.scope(|s| {
        let plain_ref = &plain;
        for &offset in &unique_offsets {
            s.spawn(async move {
                let m = mzb::parse_mesh_at(plain_ref, offset as usize).ok()?;
                if m.vertices.is_empty() || m.triangles.is_empty() {
                    return None;
                }
                Some(bake_submesh(&m))
            });
        }
    });

    let mut submeshes: Vec<MzbSubMesh> = Vec::with_capacity(baked.len());
    let mut unique_to_dense: Vec<Option<usize>> = Vec::with_capacity(baked.len());
    for sub in baked {
        match sub {
            Some(s) => {
                unique_to_dense.push(Some(submeshes.len()));
                submeshes.push(s);
            }
            None => unique_to_dense.push(None),
        }
    }
    let mut instances: Vec<MzbInstance> = Vec::with_capacity(placements.len());

    for p in placements {
        let Some(&unique_idx) = offset_to_idx.get(&p.geometry_offset) else {
            continue;
        };
        let Some(idx) = unique_to_dense[unique_idx] else {
            continue;
        };

        let m_native = Mat4::from_cols_array(&p.transform);

        let to_bevy = Mat4::from_cols(
            Vec4::new(1.0, 0.0, 0.0, 0.0),
            Vec4::new(0.0, -1.0, 0.0, 0.0),
            Vec4::new(0.0, 0.0, -1.0, 0.0),
            Vec4::new(0.0, 0.0, 0.0, 1.0),
        );
        let m_bevy = to_bevy * m_native;

        let water_height_bevy = p.water_height.map(|h| -h);
        instances.push(MzbInstance {
            submesh_idx: idx,
            bevy_transform: Transform::from_matrix(m_bevy),
            water_height_bevy,
            lighting: p.lighting.map(|lighting| GroundLighting {
                area: lighting.area,
                lights: mzb::resolve_actor_lights(&lighting.light_references, &bindings),
            }),
            sub_area_link: p.sub_area_link,
            contact: p.contact.map(|contact| TerrainContactPlacement {
                source_order_supported: contact.source_order_supported,
                world_transform: m_bevy,
                normal_transform: Mat3::from_diagonal(Vec3::new(1.0, -1.0, -1.0))
                    * Mat3::from_cols_array(&contact.normal_transform),
                reverse_winding: contact.flags & 1 != 0,
                deferred: contact.flags & 2 != 0,
                object_index: p.object_index,
                source_cell: (p.grid_x, p.grid_y),
                vertical_bounds: [-contact.vertical_bounds[1], -contact.vertical_bounds[0]],
                grid: TerrainContactGrid {
                    width: header.grid_cells_x() as u16,
                    depth: header.grid_cells_z() as u16,
                    extended: header.collision_flags & 4 != 0,
                },
                map_number: contact.map_number(),
                place_code: contact.place_code(),
            }),
        });
    }

    Ok((submeshes, instances))
}

fn bake_submesh(m: &mzb::MzbMesh) -> MzbSubMesh {
    let positions: Vec<[f32; 3]> = m.vertices.iter().map(|v| v.pos).collect();
    let indices: Vec<u32> = m
        .triangles
        .iter()
        .flat_map(|t| [t[0], t[1], t[2]])
        .collect();
    let tri_terrain: Vec<u8> = m.tri_info.iter().map(|t| t.terrain).collect();
    let tri_normal: Vec<[f32; 3]> = m
        .triangle_normals
        .iter()
        .map(|&ni| m.normals.get(ni as usize).map_or([0.0; 3], |n| n.n))
        .collect();
    let tri_camera_transparent: Vec<bool> =
        m.tri_info.iter().map(|t| t.camera_transparent).collect();
    let tri_contact_valid = m
        .triangles
        .iter()
        .zip(&m.tri_info)
        .map(|(indices, triangle)| {
            !triangle.is_invalid
                && (0..3).all(|edge| {
                    m.vertices[indices[edge] as usize].pos
                        != m.vertices[indices[(edge + 1) % 3] as usize].pos
                })
        })
        .collect();
    MzbSubMesh {
        positions,
        indices,
        tri_terrain,
        tri_normal,
        tri_camera_transparent,
        tri_contact_valid,
        flags: m.flags,
    }
}

fn load_decrypted(
    root: &DatRoot,
    file_id: u32,
    chunk_idx: Option<usize>,
) -> Result<(mzb::MzbHeader, Vec<u8>, ()), String> {
    let location = root
        .resolve(file_id)
        .map_err(|e| format!("resolve({file_id}): {e}"))?;
    let path = location.path_under(root);
    let bytes = fs::read(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
    let chunks: Vec<_> = walk(&bytes).filter_map(Result::ok).collect();

    let (idx, chunk) = match chunk_idx {
        Some(i) => (
            i,
            chunks
                .get(i)
                .ok_or_else(|| format!("chunk_idx {i} out of range ({} chunks)", chunks.len()))?,
        ),
        None => ffxi_dat::vehicle::collision_mzb_index(&bytes)
            .and_then(|i| chunks.get(i).map(|c| (i, c)))
            .ok_or_else(|| {
                format!(
                    "no MZB (kind 0x1C) chunk in file_id {file_id} ({} chunks)",
                    chunks.len()
                )
            })?,
    };
    if chunk.kind != ChunkKind::Mzb as u8 {
        return Err(format!(
            "chunk[{idx}] kind=0x{:02X} ({:?}), not an MZB",
            chunk.kind,
            ChunkKind::label(chunk.kind),
        ));
    }

    let plain = mzb::decrypt(chunk.data).map_err(|e| format!("MZB decrypt: {e}"))?;
    let header = mzb::MzbHeader::parse(&plain).map_err(|e| format!("MZB header: {e}"))?;
    Ok((header, plain, ()))
}

#[derive(Debug, Clone, Copy)]
pub struct ZoneMmbSpawn {
    pub light_bindings: [Option<mzb::LightId>; mzb::LIGHT_REFERENCE_COUNT],
    pub area_id: u32,
    pub voyage_backdrop: bool,
    pub chunk_idx: usize,
    pub bevy_transform: Mat4,
    /// [`mzb::MmbPlacement::mirrored_winding`]; the sign cannot be recovered from
    /// `bevy_transform`.
    pub mirrored_winding: bool,
    // None when the placement resolved to a single mesh for all three LOD bands
    // (the majority), which needs no per-frame variant pick.
    pub lod: Option<ZoneMeshLod>,

    // Set only for a member of a `_`/`@` FourCC group — the placements a door's
    // Scheduler routines address by subchunk slot. None for every other
    // placement.
    pub door: Option<crate::zone_spawn_tags::ZoneDoorLeaf>,

    /// `MmbPlacement::sub_area_link` — the interior this placement is the
    /// closed-up exterior shell of, or 0 for ordinary geometry.
    pub sub_area_link: u32,
}

/// World-space (Bevy frame) footprint of one area-bound placement.
#[derive(Debug, Clone, Copy)]
pub struct ZoneAreaBox {
    pub area_id: AreaResourceId,
    pub min: Vec3,
    pub max: Vec3,
}

impl ZoneAreaBox {
    /// The block is "under the actor" when its footprint covers them and their
    /// feet sit inside its height, slackened by [`AREA_FOOT_SLACK`].
    ///
    /// Two block shapes carry an area and both have to answer yes: a room shell,
    /// which encloses the actor outright, and a floor slab, whose top *is* the
    /// surface the actor stands on and so coincides with their feet.
    fn holds(&self, p: Vec3) -> bool {
        block_holds(self.min, self.max, p)
    }

    fn footprint(&self) -> f32 {
        block_footprint(self.min, self.max)
    }
}

fn block_holds(min: Vec3, max: Vec3, p: Vec3) -> bool {
    p.x >= min.x
        && p.x <= max.x
        && p.z >= min.z
        && p.z <= max.z
        && p.y >= min.y - AREA_FOOT_SLACK
        && p.y <= max.y + AREA_FOOT_SLACK
}

/// Ground area the block covers. The tie-break between overlapping boxes is
/// horizontal, not volumetric: zones ship area-bound sheets with no thickness at
/// all (Al'Taieu's `ev02` planes), and a zero-volume box would otherwise outrank
/// every real interior it crosses.
fn block_footprint(min: Vec3, max: Vec3) -> f32 {
    (max.x - min.x).max(0.0) * (max.z - min.z).max(0.0)
}

/// Vertical slack on [`ZoneAreaBox::holds`]. An area box is the *render* mesh's
/// bounds while the player's Y comes from the MZB *collision* surface, so a floor
/// slab's top lands near — not exactly at — the feet standing on it. Sized by
/// [`MAX_GROUND_STEP_UP`]: a gap the walker would step over is still one floor.
const AREA_FOOT_SLACK: f32 = MAX_GROUND_STEP_UP;

/// One chunk's authored light binding with the footprint it lights.
///
/// Retail resolves `LightReferences[4]` once at load and holds the four D3D
/// slots for the whole chunk (ZoneRenderer.cpp ZoneRenderer::UpdateBlockLightSettings), so the set is a
/// property of the geometry, never of the camera.
#[derive(Debug, Clone, Copy)]
pub struct ZoneChunkLightBox {
    pub min: Vec3,
    pub max: Vec3,
    pub lights: [Option<mzb::LightId>; mzb::LIGHT_REFERENCE_COUNT],
}

#[derive(Clone)]
pub struct ZoneMmbBuild {
    pub voyage_routes: Vec<([u8; 4], ffxi_dat::vehicle::VoyageRoute)>,
    pub spawns: Vec<ZoneMmbSpawn>,
    pub area_boxes: Vec<ZoneAreaBox>,
    pub light_boxes: Vec<ZoneChunkLightBox>,

    /// The zone's sub-area trigger rects and the exterior shells they stand in
    /// for, both in FFXI zone space — everything
    /// [`sub_area::SubAreaLatch::new`] needs. Read off the same DAT parse the
    /// placements come from, so activation costs no extra file I/O.
    pub sub_area_triggers: Vec<ZoneInteraction>,
    pub sub_area_shells: Vec<sub_area::SubAreaShell>,

    /// Ascending, deduplicated ids among [`Self::sub_area_triggers`] whose
    /// interior DAT this install actually ships. Resolved here, where the
    /// VTABLE/FTABLE are already open on the task pool: asking the same
    /// question from the driver would re-read the whole file table on the main
    /// thread at every doorway.
    pub loadable_sub_areas: Vec<u32>,

    /// Every box with a zone-line tag, in FFXI zone space.
    pub zone_line_boxes: Vec<ZoneInteraction>,

    /// The collision objects' placement visibility lists, which index
    /// [`Self::spawns`]' `ZoneMeshLod::placement_index`.
    pub visibility: Arc<mzb::CollisionVisibilityLists>,
}

/// Which [`AreaResourceId`] each point of the zone belongs to.
///
#[derive(Resource, Default)]
pub struct ZoneAreaMap {
    slots: [ZoneAreaSlot; ZONE_BLOCK_SLOTS],
}

#[derive(Default, Clone)]
pub struct ZoneAreaSlot {
    pub boxes: Vec<ZoneAreaBox>,

    /// DAT file the boxes came from, so a stale zone's interiors can't keep
    /// tinting the new one (same reason
    /// [`MzbCollisionBlock::source_file_id`] exists).
    pub source_file_id: Option<u32>,
}

impl ZoneAreaMap {
    pub fn set_block(&mut self, slot: u8, boxes: Vec<ZoneAreaBox>, source_file_id: Option<u32>) {
        self.slots[slot as usize] = ZoneAreaSlot {
            boxes,
            source_file_id,
        };
    }

    pub fn clear_block(&mut self, slot: u8) {
        self.slots[slot as usize] = ZoneAreaSlot::default();
    }

    pub fn source_file_id(&self) -> Option<u32> {
        self.slots[ZONE_SLOT_MAIN as usize].source_file_id
    }

    /// The area at `p`, or `None` for the zone-wide environment.
    ///
    /// Innermost wins: areas nest (a room inside a building shell), and retail's
    /// per-block answer is the most specific block holding the actor. Boxes from
    /// every loaded block compete in that one comparison, so an interior's own
    /// rooms outrank the town block that contains them.
    pub fn area_at(&self, p: Vec3) -> Option<AreaResourceId> {
        self.slots
            .iter()
            .flat_map(|s| s.boxes.iter())
            .filter(|b| b.holds(p))
            .min_by(|a, b| {
                a.footprint()
                    .partial_cmp(&b.footprint())
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|b| b.area_id)
    }
}

/// Which lights each point of the zone is authored to receive.
///
/// Retail binds a chunk's `LightReferences[4]` into D3D light slots 2-5 once at
/// load (research/XIClient/src/XIClient/source/Rendering/ZoneRenderer.cpp ZoneRenderer::UpdateBlockLightSettings,
/// :339-353) and every model drawn over that chunk keeps those slots, so the
/// point lights on an actor are the ones its chunk authors — not the ones that
/// happen to be nearest. `boxes` is empty for a zone that ships no light-binding
/// table, which is the only case the nearest-N pick still answers.
#[derive(Resource, Default)]
pub struct ZoneChunkLightMap {
    slots: [ZoneChunkLightSlot; ZONE_BLOCK_SLOTS],
}

#[derive(Default, Clone)]
pub struct ZoneChunkLightSlot {
    pub boxes: Vec<ZoneChunkLightBox>,

    /// DAT file the boxes came from, so a stale zone cannot keep lighting the
    /// new one (same reason [`ZoneAreaMap::source_file_id`] exists).
    pub source_file_id: Option<u32>,
}

impl ZoneChunkLightMap {
    pub fn set_block(
        &mut self,
        slot: u8,
        boxes: Vec<ZoneChunkLightBox>,
        source_file_id: Option<u32>,
    ) {
        self.slots[slot as usize] = ZoneChunkLightSlot {
            boxes,
            source_file_id,
        };
    }

    pub fn clear_block(&mut self, slot: u8) {
        self.slots[slot as usize] = ZoneChunkLightSlot::default();
    }

    pub fn is_authored(&self) -> bool {
        self.slots.iter().any(|s| !s.boxes.is_empty())
    }

    /// The authored lights of the chunk at `p`, innermost chunk first — the same
    /// most-specific-block answer [`ZoneAreaMap::area_at`] gives.
    pub fn lights_at(&self, p: Vec3) -> Option<[Option<mzb::LightId>; mzb::LIGHT_REFERENCE_COUNT]> {
        self.slots
            .iter()
            .flat_map(|s| s.boxes.iter())
            .filter(|b| block_holds(b.min, b.max, p))
            .min_by(|a, b| {
                block_footprint(a.min, a.max)
                    .partial_cmp(&block_footprint(b.min, b.max))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|b| b.lights)
    }
}

/// The per-frame mesh-variant pick retail makes in `RenderChunk2`
/// (research/XIClient/src/XIClient/source/Rendering/ZoneRenderer.cpp ZoneRenderer::RenderChunk2).
/// One placement spawns one entity per *distinct* mesh in its
/// [`mzb::MmbLodSet`]; `level_mask` says which distance bands that entity serves.
#[derive(Component, Debug, Clone, Copy)]
pub struct ZoneMeshLod {
    pub thresholds: mzb::MmbLodThresholds,
    pub level_mask: u8,
    pub uses_lod_rendering: bool,
    /// `MmbPlacement::id`, kept so the harness readout can name the placement.
    pub placement: [u8; 16],
    /// Index into the block's `parse_mmb_placements` table, the key of a
    /// visibility list.
    pub placement_index: u32,
    /// Header box of the placement's high mesh. Every variant of the placement carries the same
    /// box, so the far plane hides them together.
    pub high_box: Option<ZoneModelBox>,
}

/// A model-local bounding box.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ZoneModelBox {
    center: Vec3,
    half: Vec3,
}

impl ZoneModelBox {
    pub fn from_min_max((min, max): ([f32; 3], [f32; 3])) -> Self {
        let (min, max) = (Vec3::from_array(min), Vec3::from_array(max));
        Self {
            center: (min + max) * 0.5,
            half: (max - min).abs() * 0.5,
        }
    }

    /// The least view depth of the eight corners, where depth runs along the camera's forward axis.
    fn nearest_depth(&self, chunk: &GlobalTransform, camera: &GlobalTransform) -> f32 {
        let forward = Vec3::from(camera.forward());
        let axes = chunk.affine().matrix3;
        let reach = Vec3::new(
            forward.dot(axes.x_axis.into()),
            forward.dot(axes.y_axis.into()),
            forward.dot(axes.z_axis.into()),
        )
        .abs()
        .dot(self.half);
        forward.dot(chunk.transform_point(self.center) - camera.translation()) - reach
    }
}

/// The limits [`ZoneMeshLod::is_drawn_from`] tests a placement against.
#[derive(Debug, Clone, Copy)]
pub struct ZoneChunkCull {
    pub draw_distance_sq: f32,
    pub draw_scale: f32,
}

/// The resources that set a frame's [`ZoneChunkCull`].
#[derive(bevy::ecs::system::SystemParam)]
pub struct ZoneChunkCullSettings<'w> {
    draw: Res<'w, DrawDistance>,
    settings: Res<'w, crate::graphics::GraphicsSettings>,
    clipping: Option<Res<'w, ClippingPlane>>,
    weather: Option<Res<'w, crate::weather::ZoneWeather>>,
}

impl ZoneChunkCullSettings<'_> {
    pub fn cull(&self) -> ZoneChunkCull {
        let record = self
            .weather
            .as_deref()
            .and_then(|w| w.area_current.or(w.current));
        let clipping = self.clipping.as_deref().copied().unwrap_or_default();
        ZoneChunkCull {
            draw_distance_sq: self.draw.world * self.draw.world,
            draw_scale: self.settings.draw_distance_scale * clipping.in_zone(record.as_ref()).world,
        }
    }
}

impl ZoneMeshLod {
    /// Whether `camera` draws this variant of the placement at `chunk`.
    ///
    /// Identified binary 30261102_0, the placement draw at 0x1017DF90: a radial test to the
    /// placement's translation, then a test of its box against the view frustum, whose far plane is
    /// the zone draw distance. The LOD flag changes only the radial limit, so a long authored far
    /// distance draws nothing past the far plane. Bevy culls the other planes of the frustum.
    pub fn is_drawn_from(
        &self,
        chunk: &GlobalTransform,
        camera: &GlobalTransform,
        cull: ZoneChunkCull,
    ) -> bool {
        let past_far_plane = self
            .high_box
            .is_some_and(|high| high.nearest_depth(chunk, camera) > cull.draw_distance_sq.sqrt());
        !past_far_plane
            && self.is_drawn_at(
                chunk.translation().distance_squared(camera.translation()),
                cull,
            )
    }

    /// The radial test and the distance band alone.
    fn is_drawn_at(&self, camera_dist_sq: f32, cull: ZoneChunkCull) -> bool {
        if self.uses_lod_rendering {
            if mzb::beyond_lod_far_cull(camera_dist_sq, self.thresholds, cull.draw_scale) {
                return false;
            }
        } else if camera_dist_sq > cull.draw_distance_sq {
            return false;
        }
        self.thresholds.select(camera_dist_sq).mask() & self.level_mask != 0
    }
}

/// [`zone_draw_order::overdrawn_decals`] over the meshes the placements resolve to. `mesh`
/// answers a mesh index of `meshes` with its local bounds and its MMB chunk.
fn overdrawn_placements<'a>(
    placements: &[mzb::MmbPlacement],
    ranks: &[Option<u32>],
    drawn: &[bool],
    meshes: &[Option<usize>],
    mesh: impl Fn(usize) -> (Option<([f32; 3], [f32; 3])>, &'a [u8]),
) -> Vec<usize> {
    if ranks.is_empty() {
        return Vec::new();
    }
    let transforms: Vec<Mat4> = placements
        .iter()
        .map(|p| {
            placement_bevy_transform(
                Vec3::from_array(p.scale),
                Vec3::from_array(p.rot),
                Vec3::from_array(p.trans),
            )
        })
        .collect();
    let bounds: Vec<Option<PlacementBounds>> = meshes
        .iter()
        .zip(&transforms)
        .map(|(local, &transform)| {
            let (min, max) = mesh((*local)?).0?;
            let (min, max) = world_bounds_from_local(transform, min, max);
            let (min, max) = ffxi_bounds_from_bevy(min, max);
            Some(PlacementBounds { min, max })
        })
        .collect();
    zone_draw_order::overdrawn_decals(placements, ranks, drawn, &bounds, |i| {
        let mut out = PlacementTriangles::default();
        let Some(Ok(plain)) = meshes[i].map(|local| mmb::decrypt(mesh(local).1)) else {
            return out;
        };
        for model in mmb::parse_models(&plain) {
            let side = if model.render_state.blend_enabled {
                &mut out.blended
            } else {
                &mut out.opaque
            };
            for corners in model.indices.as_chunks::<3>().0 {
                let point = |k: usize| {
                    let v = model.vertices.get(usize::from(corners[k]))?;
                    let w = transforms[i].transform_point3(Vec3::from_array(v.pos));
                    Some([w.x, -w.y, -w.z])
                };
                if let (Some(a), Some(b), Some(c)) = (point(0), point(1), point(2)) {
                    side.push([a, b, c]);
                }
            }
        }
        out
    })
}

/// World matrix of one MZB placement, from the TRS the record carries.
///
/// Retail composes Identity -> scale -> RotateX -> RotateY -> RotateZ ->
/// translate in D3D row-vector convention (research/XIClient/src/XIClient/
/// source/Rendering/ZoneRenderer.cpp ZoneRenderer::OpenMzb, with Matrix4.cpp Matrix4::MultiplyRight
/// `MultiplyRight` = this*r and :508-511 `out = v*M`), which transposes to
/// column-vector T*Rz*Ry*Rx*S — glam's *extrinsic* XYZ. The intrinsic
/// `EulerRot::XYZ` is Rx*Ry*Rz, the reverse. Self-proven by the
/// order-reversed inverse chain at ZoneRenderer.cpp ZoneRenderer::OpenMzb.
pub fn placement_bevy_transform(scale: Vec3, rot: Vec3, trans: Vec3) -> Mat4 {
    let to_bevy = Mat4::from_cols(
        Vec4::new(1.0, 0.0, 0.0, 0.0),
        Vec4::new(0.0, -1.0, 0.0, 0.0),
        Vec4::new(0.0, 0.0, -1.0, 0.0),
        Vec4::new(0.0, 0.0, 0.0, 1.0),
    );
    to_bevy
        * Mat4::from_scale_rotation_translation(
            scale,
            Quat::from_euler(EulerRot::XYZEx, rot.x, rot.y, rot.z),
            trans,
        )
}

pub fn build_zone_mmb_spawns(
    root: &DatRoot,
    file_id: u32,
    chunk_idx: Option<usize>,
    active_sub_area: Option<u32>,
) -> Result<ZoneMmbBuild, String> {
    let location = root
        .resolve(file_id)
        .map_err(|e| format!("resolve({file_id}): {e}"))?;
    let path = location.path_under(root);
    let bytes = fs::read(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
    let chunks: Vec<_> = walk(&bytes).filter_map(Result::ok).collect();
    let voyage_layout = ffxi_dat::vehicle::voyage_layout(&bytes);
    if chunk_idx.is_none() {
        if let Some(layout) = voyage_layout {
            let mut ship =
                build_zone_mmb_spawns(root, file_id, Some(layout.ship_mzb), active_sub_area)?;
            let mut scenery =
                build_zone_mmb_spawns(root, file_id, Some(layout.scenery_mzb), active_sub_area)?;
            for spawn in &mut scenery.spawns {
                spawn.voyage_backdrop = true;
                spawn.lod = None;
            }
            ship.spawns.extend(scenery.spawns);
            ship.voyage_routes = chunks
                .iter()
                .filter(|c| c.kind == ffxi_dat::vehicle::VOYAGE_ROUTE_KIND)
                .filter_map(|c| {
                    ffxi_dat::vehicle::VoyageRoute::parse(c.data).map(|route| (c.name, route))
                })
                .collect();
            return Ok(ship);
        }
    }

    let mut parents = Vec::with_capacity(chunks.len());
    let mut directories = Vec::new();
    for (index, chunk) in chunks.iter().enumerate() {
        parents.push(directories.last().copied());
        match ChunkKind::from_u8(chunk.kind) {
            Some(ChunkKind::Rmp) => directories.push(index),
            Some(ChunkKind::Terminate) => {
                directories.pop();
            }
            _ => {}
        }
    }
    let selected_parent = chunk_idx
        .and_then(|index| parents.get(index).copied())
        .flatten();
    let in_model_scope =
        |index: usize| voyage_layout.is_none() || parents[index] == selected_parent;
    let pool = AsyncComputeTaskPool::get();
    let mmb_chunk_refs: Vec<(usize, &[u8])> = chunks
        .iter()
        .enumerate()
        .filter(|(index, c)| c.kind == ChunkKind::Mmb as u8 && in_model_scope(*index))
        .map(|(idx, c)| (idx, c.data))
        .collect();
    type ParsedMmb = (usize, String, Option<([f32; 3], [f32; 3])>);
    let parsed: Vec<Option<ParsedMmb>> = pool.scope(|s| {
        for (idx, data) in &mmb_chunk_refs {
            let idx = *idx;
            let data = *data;
            s.spawn(async move {
                let dec = mmb::decrypt(data).ok()?;
                let hdr = MmbHeader::parse(&dec).ok()?;

                Some((idx, hdr.zone_mesh_name(), hdr.local_bounds()))
            });
        }
    });
    let mut mmb_names: Vec<String> = Vec::with_capacity(parsed.len());
    let mut mmb_indices: Vec<usize> = Vec::with_capacity(parsed.len());
    let mut mmb_bounds: Vec<Option<([f32; 3], [f32; 3])>> = Vec::with_capacity(parsed.len());
    for entry in parsed.into_iter().flatten() {
        mmb_indices.push(entry.0);
        mmb_names.push(entry.1);
        mmb_bounds.push(entry.2);
    }

    use std::collections::HashMap;
    let mut name_to_locals: HashMap<&str, Vec<usize>> = HashMap::new();
    for (local, name) in mmb_names.iter().enumerate() {
        if !name.is_empty() {
            name_to_locals.entry(name.as_str()).or_default().push(local);
        }
    }

    // A generator's linked model resolves by the MMB chunk's 4-byte DatId (chunk
    // name), which is NOT the same as the MMB header's zone_mesh_name — e.g. Port
    // Windurst "taki" (DatId) carries zone_mesh_name "takin". Keyed on chunks index
    // so it maps straight to ZoneMmbSpawn.chunk_idx.
    let mut datid_to_chunk_idx: HashMap<String, usize> = HashMap::new();
    for (idx, c) in chunks.iter().enumerate() {
        if c.kind != ChunkKind::Mmb as u8 || !in_model_scope(idx) {
            continue;
        }
        let id = String::from_utf8_lossy(&c.name)
            .trim_end_matches('\0')
            .trim_end()
            .to_string();
        if !id.is_empty() {
            datid_to_chunk_idx.entry(id).or_insert(idx);
        }
    }

    let (_, mzb_chunk) = match chunk_idx {
        Some(i) => (
            i,
            chunks
                .get(i)
                .ok_or_else(|| format!("chunk_idx {i} out of range ({} chunks)", chunks.len()))?,
        ),
        None => ffxi_dat::vehicle::collision_mzb_index(&bytes)
            .and_then(|i| chunks.get(i).map(|c| (i, c)))
            .ok_or_else(|| {
                format!(
                    "no MZB chunk in file_id {file_id} ({} chunks)",
                    chunks.len()
                )
            })?,
    };
    let plain = mzb::decrypt(mzb_chunk.data).map_err(|e| format!("MZB decrypt: {e}"))?;
    let header = mzb::MzbHeader::parse(&plain).map_err(|e| format!("MZB header: {e}"))?;
    let placements = mzb::parse_mmb_placements(&plain, &header)
        .map_err(|e| format!("MZB parse_mmb_placements: {e}"))?;

    let mut drawn_flags = mzb::drawn_placements(&placements, active_sub_area);
    let visibility = mzb::collision_object_visibility_lists(&plain, &header).unwrap_or_else(|e| {
        warn!("MZB {file_id}: visibility lists unreadable ({e}); every placement stays listed");
        mzb::CollisionVisibilityLists::default()
    });

    let door_leaf_slots = crate::zone_spawn_tags::leaf_slots(&placements);

    let interactions = match ffxi_dat::zone_interaction::from_dat(&bytes) {
        Ok(i) => i,
        Err(e) => {
            warn!("MZB {file_id}: sub-area section unreadable ({e}); no interiors offered");
            Vec::new()
        }
    };
    let sub_areas = sub_area::from_interactions(&interactions);
    if !sub_areas.is_empty() {
        info!(
            "MZB {file_id}: {} sub-area interior(s) declared — ids {:?}",
            sub_areas.len(),
            sub_areas.iter().map(|s| s.id).collect::<Vec<_>>()
        );
    }
    let undeclared = sub_area::undeclared_placeholder_links(&sub_areas, &placements);
    if !undeclared.is_empty() {
        warn!(
            "MZB {file_id}: placement sub-area links {undeclared:?} have no trigger rect; \
             retail could never swap those shells either"
        );
    }

    // A visibility list replaces the quadtree walk with its own order, which follows the floor
    // under the eye, so the draw-order rule is applied only to files without one.
    if visibility.lists.is_empty() {
        let ranks = zone_draw_order::quadtree_draw_ranks(&plain, &header);
        let meshes: Vec<Option<usize>> = placements
            .iter()
            .map(|p| {
                let id = p.id_str().trim_end_matches('\0').trim_end();
                name_to_locals.get(id).and_then(|l| l.first().copied())
            })
            .collect();
        let hidden = overdrawn_placements(&placements, &ranks, &drawn_flags, &meshes, |local| {
            (mmb_bounds[local], chunks[mmb_indices[local]].data)
        });
        for i in hidden {
            drawn_flags[i] = false;
        }
    }

    let mut rr_cursor: HashMap<String, usize> = HashMap::new();
    let mut gated = 0usize;
    let mut unresolved = 0usize;
    let mut lod_families = 0usize;
    let mut out = Vec::with_capacity(placements.len());
    let mut area_boxes: Vec<ZoneAreaBox> = Vec::new();
    let light_bindings = mzb::parse_light_bindings(&plain, &header);
    let mut light_boxes: Vec<ZoneChunkLightBox> = Vec::new();
    let mut shell_bounds: HashMap<u32, (Vec3, Vec3)> = HashMap::new();
    for (placement_idx, (p, &drawn)) in placements.iter().zip(drawn_flags.iter()).enumerate() {
        let id = p.id_str().trim_end_matches('\0').trim_end();

        // Retail's BlockManager.GetByName answers one mesh per name; duplicate
        // zone_mesh_names inside one zone file are an ambiguity only this client
        // has, and successive placements take successive duplicates. Only the
        // placement's own name advances that cursor, so the LOD sibling lookups
        // cannot shuffle which duplicate a later placement gets. Advance it even
        // for gated placements: retail resolves every chunk's mesh LOD before
        // SetRenderTypes classifies it (ZoneRenderer.cpp ZoneRenderer::OpenMzb ResolveMeshReference ->
        // InitializeMeshLOD :100-143, then :572).
        let mut base_pick: Option<Option<usize>> = None;
        let lod_set = mzb::resolve_mmb_lod_set_with(id, |name| {
            if name == id {
                if base_pick.is_none() {
                    base_pick = Some(name_to_locals.get(name).map(|locals| {
                        let cursor = rr_cursor.entry(name.to_string()).or_insert(0);
                        let local = locals[*cursor % locals.len()];
                        *cursor += 1;
                        local
                    }));
                }
                return base_pick.flatten();
            }
            name_to_locals.get(name).and_then(|l| l.first().copied())
        });

        let bevy_transform = placement_bevy_transform(
            Vec3::from_array(p.scale),
            Vec3::from_array(p.rot),
            Vec3::from_array(p.trans),
        );

        // Built before the render gate: retail binds every positioned block to
        // its area (ZoneRenderer.cpp ZoneRenderer::AllocateAndLinkAreas) and the interiors that carry one
        // are `_`-keyed blocks the *second* draw pass owns, so a gate-filtered
        // list would drop exactly the areas we need.
        let area_id = p.effective_area_resource_id();
        if area_id != 0 {
            if let Some(bounds) = lod_set
                .distinct_indices()
                .first()
                .and_then(|&local| mmb_bounds[local])
            {
                let (min, max) = world_bounds_from_local(bevy_transform, bounds.0, bounds.1);
                area_boxes.push(ZoneAreaBox { area_id, min, max });
            }
        }

        // Also built before the render gate, and for the same reason the areas
        // are: once an interior is active its own shell placement stops being
        // drawn, and the shell is exactly the volume the latch needs to know the
        // player has left.
        if p.sub_area_link != 0 {
            if let Some(bounds) = lod_set
                .distinct_indices()
                .first()
                .and_then(|&local| mmb_bounds[local])
            {
                let (min, max) = world_bounds_from_local(bevy_transform, bounds.0, bounds.1);
                shell_bounds
                    .entry(p.sub_area_link)
                    .and_modify(|b| {
                        b.0 = b.0.min(min);
                        b.1 = b.1.max(max);
                    })
                    .or_insert((min, max));
            }
        }

        if !drawn {
            gated += 1;
            continue;
        }
        let variants = lod_set.distinct_indices();
        if variants.is_empty() {
            unresolved += 1;
            continue;
        }

        let chunk_lights = mzb::resolve_chunk_lights(&p.light_references, &light_bindings);
        if chunk_lights.iter().any(Option::is_some) {
            if let Some(bounds) = variants.first().and_then(|&local| mmb_bounds[local]) {
                let (min, max) = world_bounds_from_local(bevy_transform, bounds.0, bounds.1);
                light_boxes.push(ZoneChunkLightBox {
                    min,
                    max,
                    lights: chunk_lights,
                });
            }
        }

        let uses_lod_rendering = p.uses_lod_rendering();
        if variants.len() > 1 {
            lod_families += 1;
        }
        let door = door_leaf_slots
            .get(&placement_idx)
            .map(|slot| crate::zone_spawn_tags::ZoneDoorLeaf::new(*slot, p));
        for local in variants {
            out.push(ZoneMmbSpawn {
                light_bindings: chunk_lights,
                area_id,
                chunk_idx: mmb_indices[local],
                bevy_transform,
                mirrored_winding: p.mirrored_winding(),
                door,
                sub_area_link: p.sub_area_link,
                lod: Some(ZoneMeshLod {
                    thresholds: p.lod_thresholds(),
                    level_mask: lod_set.level_mask(local),
                    uses_lod_rendering,
                    placement: p.id,
                    placement_index: placement_idx as u32,
                    high_box: lod_set
                        .high
                        .and_then(|local| mmb_bounds[local])
                        .map(ZoneModelBox::from_min_max),
                }),
                voyage_backdrop: false,
            });
        }
    }

    if gated > 0 || unresolved > 0 {
        info!(
            "MZB {file_id}: RenderType gate skipped {gated}/{} placements (zone-line stand-ins, \
             event geometry, sub-area placeholders, sheets the floor paints over), {unresolved} resolved to no mesh block; \
             {} spawned across {lod_families} multi-LOD families",
            placements.len(),
            out.len()
        );
    }

    let diag_enabled = match std::env::var("FFXI_DIAG_ZONE_GEOM") {
        Ok(s) if s == "*" || s == "all" || s.eq_ignore_ascii_case("any") => true,
        Ok(s) => s.parse::<u32>().ok() == Some(file_id),
        _ => false,
    };
    if diag_enabled {
        use std::collections::HashMap;

        let mut name_counts: HashMap<&str, u32> = HashMap::new();
        for n in &mmb_names {
            *name_counts.entry(n.trim_end()).or_insert(0) += 1;
        }
        let mut dup_names: Vec<(&str, u32)> = name_counts
            .iter()
            .filter(|(_, &c)| c > 1)
            .map(|(&n, &c)| (n, c))
            .collect();
        dup_names.sort_by_key(|x| std::cmp::Reverse(x.1));

        let mut placement_id_counts: HashMap<String, u32> = HashMap::new();
        let mut bucket0: Vec<String> = Vec::new();
        let mut bucket1: u32 = 0;
        let mut bucket_many: Vec<(String, usize)> = Vec::new();
        for p in &placements {
            let id = p.id_str().trim_end_matches('\0').trim_end().to_string();
            *placement_id_counts.entry(id.clone()).or_insert(0) += 1;
            let matches_len = name_to_locals.get(id.as_str()).map_or(0, |v| v.len());
            match matches_len {
                0 => bucket0.push(id),
                1 => bucket1 += 1,
                n => bucket_many.push((id, n)),
            }
        }

        let mut roundrobin_smoke: Vec<(String, u32, usize)> = Vec::new();
        for (id, count) in &placement_id_counts {
            if *count < 2 {
                continue;
            }
            let m = name_to_locals.get(id.as_str()).map_or(0, |v| v.len());
            if m > 1 {
                roundrobin_smoke.push((id.clone(), *count, m));
            }
        }
        roundrobin_smoke.sort_by_key(|x| std::cmp::Reverse(x.1));

        let mut unmatched_unique: HashMap<String, u32> = HashMap::new();
        for id in &bucket0 {
            *unmatched_unique.entry(id.clone()).or_insert(0) += 1;
        }
        let mut um_list: Vec<(String, u32)> = unmatched_unique.into_iter().collect();
        um_list.sort_by_key(|x| std::cmp::Reverse(x.1));

        info!(
            target: "kuluu_render::dat_mzb::diag",
            file_id,
            placements = placements.len(),
            spawned = out.len(),
            mmb_names = mmb_names.len(),
            distinct_names = name_to_locals.len(),
            dup_asset_names = dup_names.len(),
            match0 = bucket0.len(),
            match1 = bucket1,
            match_many = bucket_many.len(),
            roundrobin_smoke = roundrobin_smoke.len(),
            "DIAG-zonegeom summary",
        );
        if !dup_names.is_empty() {
            let head: Vec<&(&str, u32)> = dup_names.iter().take(20).collect();
            info!(
                target: "kuluu_render::dat_mzb::diag",
                "DIAG-zonegeom duplicate mmb asset_names (top 20): {head:?}",
            );
        }
        if !um_list.is_empty() {
            let head: Vec<&(String, u32)> = um_list.iter().take(20).collect();
            info!(
                target: "kuluu_render::dat_mzb::diag",
                "DIAG-zonegeom unmatched placement ids (id × count, top 20): {head:?}",
            );
        }
        if !roundrobin_smoke.is_empty() {
            let head: Vec<&(String, u32, usize)> = roundrobin_smoke.iter().take(20).collect();
            info!(
                target: "kuluu_render::dat_mzb::diag",
                "DIAG-zonegeom round-robin smoke (id, placement_count, matches, top 20): {head:?}",
            );
        }

        if !out.is_empty() {
            let mut tx_min = Vec3::splat(f32::INFINITY);
            let mut tx_max = Vec3::splat(f32::NEG_INFINITY);
            let mut sc_min = Vec3::splat(f32::INFINITY);
            let mut sc_max = Vec3::splat(f32::NEG_INFINITY);
            let mut tiny_scale: Vec<(usize, [f32; 3])> = Vec::new();
            let mut sample: Vec<(usize, [f32; 3], [f32; 3])> = Vec::new();
            for sp in out.iter() {
                let (scale, _rot, trans) = sp.bevy_transform.to_scale_rotation_translation();
                tx_min = tx_min.min(trans);
                tx_max = tx_max.max(trans);
                sc_min = sc_min.min(scale);
                sc_max = sc_max.max(scale);
                if scale.length() < 1e-3 {
                    tiny_scale.push((sp.chunk_idx, [scale.x, scale.y, scale.z]));
                }
                if sample.len() < 5 {
                    sample.push((
                        sp.chunk_idx,
                        [trans.x, trans.y, trans.z],
                        [scale.x, scale.y, scale.z],
                    ));
                }
            }
            info!(
                target: "kuluu_render::dat_mzb::diag",
                tx_min = ?[tx_min.x, tx_min.y, tx_min.z],
                tx_max = ?[tx_max.x, tx_max.y, tx_max.z],
                sc_min = ?[sc_min.x, sc_min.y, sc_min.z],
                sc_max = ?[sc_max.x, sc_max.y, sc_max.z],
                tiny_scale_n = tiny_scale.len(),
                "DIAG-zonegeom transform extents (Bevy frame)",
            );
            if !tiny_scale.is_empty() {
                let head: Vec<&(usize, [f32; 3])> = tiny_scale.iter().take(10).collect();
                info!(
                    target: "kuluu_render::dat_mzb::diag",
                    "DIAG-zonegeom tiny-scale spawns (chunk_idx, scale.xyz, top 10): {head:?}",
                );
            }
            info!(
                target: "kuluu_render::dat_mzb::diag",
                "DIAG-zonegeom sample spawns (chunk_idx, trans.xyz, scale.xyz, first 5): {sample:?}",
            );
        }
    }

    if !area_boxes.is_empty() {
        let ids = mzb::area_resource_ids(&placements);
        info!(
            file_id,
            "MZB: {} placements bound to {} area(s) {:?} — per-area fog/diffuse lighting",
            area_boxes.len(),
            ids.len(),
            ids.iter().map(area_id_label).collect::<Vec<_>>(),
        );
    }

    log_light_binding_coverage(file_id, &chunks, &light_bindings, &light_boxes);

    let sub_area_shells = shell_bounds
        .into_iter()
        .map(|(id, (min, max))| {
            let (ffxi_min, ffxi_max) = ffxi_bounds_from_bevy(min, max);
            sub_area::SubAreaShell {
                id,
                min: ffxi_min,
                max: ffxi_max,
            }
        })
        .collect();

    let zone_line_boxes: Vec<ZoneInteraction> = interactions
        .iter()
        .copied()
        .filter(ZoneInteraction::has_zone_line_tag)
        .collect();
    let sub_area_triggers: Vec<ZoneInteraction> = interactions
        .into_iter()
        .filter(ZoneInteraction::is_sub_area_trigger)
        .collect();
    let mut loadable_sub_areas: Vec<u32> = sub_area_triggers
        .iter()
        .filter_map(ZoneInteraction::sub_area_id)
        .filter(|id| root.resolve(sub_area::sub_area_file_id(*id)).is_ok())
        .collect();
    loadable_sub_areas.sort_unstable();
    loadable_sub_areas.dedup();

    Ok(ZoneMmbBuild {
        voyage_routes: Vec::new(),
        spawns: out,
        area_boxes,
        light_boxes,
        sub_area_triggers,
        sub_area_shells,
        loadable_sub_areas,
        zone_line_boxes,
        visibility: Arc::new(visibility),
    })
}

/// The authored bindings only light a chunk if the zone also ships the Generator
/// chunk that defines the light, and a zone can ship neither. Both gaps are
/// silent at the pixel level, so they are reported at load.
fn log_light_binding_coverage(
    file_id: u32,
    chunks: &[ffxi_dat::chunk::Chunk<'_>],
    light_bindings: &[mzb::LightId],
    light_boxes: &[ZoneChunkLightBox],
) {
    if light_bindings.is_empty() {
        info!(
            file_id,
            "MZB: no authored light-binding table — chunk point lighting falls back to the \
             nearest-N pick"
        );
        return;
    }
    let defined: std::collections::HashSet<mzb::LightId> = chunks
        .iter()
        .filter(|c| ChunkKind::from_u8(c.kind) == Some(ChunkKind::Generator))
        .filter(|c| {
            matches!(
                ffxi_dat::generator::Generator::parse_point_light(c.data),
                Ok(Some(_))
            )
        })
        .map(|c| u32::from_le_bytes(c.name))
        .collect();
    let missing: Vec<String> = light_bindings
        .iter()
        .filter(|id| !defined.contains(id))
        .map(light_id_label)
        .collect();
    info!(
        file_id,
        "MZB: {} authored light(s) bound to {} chunk(s) — static per-chunk light slots",
        light_bindings.len(),
        light_boxes.len(),
    );
    if !missing.is_empty() {
        warn!(
            file_id,
            "MZB: {} authored light(s) have no point-light Generator chunk {:?} — the chunks \
             binding them light with fewer slots than retail",
            missing.len(),
            missing,
        );
    }
}

/// FourCC of a [`mzb::LightId`] as authored, for logs.
pub fn light_id_label(id: &mzb::LightId) -> String {
    id.to_le_bytes()
        .iter()
        .map(|&b| if b.is_ascii_graphic() { b as char } else { '.' })
        .collect()
}

/// FourCC of an [`AreaResourceId`] as authored, for logs.
pub fn area_id_label(id: &AreaResourceId) -> String {
    id.to_le_bytes()
        .iter()
        .map(|&b| if b.is_ascii_graphic() { b as char } else { '.' })
        .collect()
}

fn world_bounds_from_local(
    transform: Mat4,
    local_min: [f32; 3],
    local_max: [f32; 3],
) -> (Vec3, Vec3) {
    let mut world_min = Vec3::splat(f32::INFINITY);
    let mut world_max = Vec3::splat(f32::NEG_INFINITY);
    for corner in 0..8 {
        let p = Vec3::new(
            if corner & 1 == 0 {
                local_min[0]
            } else {
                local_max[0]
            },
            if corner & 2 == 0 {
                local_min[1]
            } else {
                local_max[1]
            },
            if corner & 4 == 0 {
                local_min[2]
            } else {
                local_max[2]
            },
        );
        let w = transform.transform_point3(p);
        world_min = world_min.min(w);
        world_max = world_max.max(w);
    }
    (world_min, world_max)
}

/// Back-converts a Bevy-frame AABB to FFXI zone space, the frame the sub-area
/// trigger rects and the server's player position are expressed in. The only
/// difference between the frames is the axis-aligned Y/Z negation in
/// [`placement_bevy_transform`], so the corners swap rather than move.
fn ffxi_bounds_from_bevy(min: Vec3, max: Vec3) -> ([f32; 3], [f32; 3]) {
    ([min.x, -max.y, -max.z], [max.x, -min.y, -min.z])
}

/// One entry of [`zone_sub_areas`]: a building interior the zone can swap in,
/// paired with whether its DAT is actually present in this install.
#[derive(Debug, Clone)]
pub struct ZoneSubArea {
    pub sub_area: sub_area::SubArea,
    pub resolves: bool,
}

/// The sub-areas declared by the zone DAT `file_id`, ascending by id.
///
/// A declared sub-area whose interior DAT is missing stays in the list with
/// `resolves == false` rather than being dropped, so a gap reads as a gap.
pub fn zone_sub_areas(root: &DatRoot, file_id: u32) -> Result<Vec<ZoneSubArea>, String> {
    let location = root
        .resolve(file_id)
        .map_err(|e| format!("resolve({file_id}): {e}"))?;
    let path = location.path_under(root);
    let bytes = fs::read(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
    Ok(sub_area::from_dat(&bytes)
        .map_err(|e| format!("sub-area parse of file {file_id}: {e}"))?
        .into_iter()
        .map(|s| ZoneSubArea {
            resolves: root.resolve(s.file_id).is_ok(),
            sub_area: s,
        })
        .collect())
}

pub fn load_mzb(
    root: &DatRoot,
    file_id: u32,
    chunk_idx: Option<usize>,
) -> Result<Vec<MzbSubMesh>, String> {
    let location = root
        .resolve(file_id)
        .map_err(|e| format!("resolve({file_id}): {e}"))?;
    let path = location.path_under(root);
    let bytes = fs::read(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
    let chunks: Vec<_> = walk(&bytes).filter_map(Result::ok).collect();

    let (idx, chunk) = match chunk_idx {
        Some(i) => (
            i,
            chunks
                .get(i)
                .ok_or_else(|| format!("chunk_idx {i} out of range ({} chunks)", chunks.len()))?,
        ),
        None => ffxi_dat::vehicle::collision_mzb_index(&bytes)
            .and_then(|i| chunks.get(i).map(|c| (i, c)))
            .ok_or_else(|| {
                format!(
                    "no MZB (kind 0x1C) chunk in file_id {file_id} ({} chunks)",
                    chunks.len()
                )
            })?,
    };
    if chunk.kind != ChunkKind::Mzb as u8 {
        return Err(format!(
            "chunk[{idx}] kind=0x{:02X} ({:?}), not an MZB",
            chunk.kind,
            ChunkKind::label(chunk.kind),
        ));
    }

    let (_header, meshes) =
        mzb::parse_all(chunk.data).map_err(|e| format!("MZB parse_all: {e}"))?;

    let mut out = Vec::with_capacity(meshes.len());
    for m in meshes {
        if m.vertices.is_empty() || m.triangles.is_empty() {
            continue;
        }
        out.push(bake_submesh(&m));
    }
    Ok(out)
}

pub fn kick_load_mzb_tasks(
    mut events: MessageReader<LoadMzbRequest>,
    mut commands: Commands,
    mut toasts: MessageWriter<kuluu_render_core::snapshot::ToastEvent>,
    mut collision_geometry: ResMut<MzbCollisionGeometry>,
    mut area_map: ResMut<ZoneAreaMap>,
    mut chunk_light_map: ResMut<ZoneChunkLightMap>,
    mut load_mmb_tx: MessageWriter<crate::dat_mmb::LoadMmbRequest>,
    mut in_flight: ResMut<LoadMzbInFlight>,
    mut cache: ResMut<ZoneGeomCache>,
    mut activation: ResMut<crate::sub_area_activation::SubAreaActivation>,
    dat_root: Res<kuluu_render_core::dat_root::SharedDatRoot>,
) {
    let Some(root) = dat_root.get() else {
        return;
    };
    for req in events.read() {
        if req.slot as usize >= ZONE_BLOCK_SLOTS {
            warn!(
                slot = req.slot,
                file_id = req.file_id,
                "MZB load request names a zone block slot that does not exist; ignored"
            );
            continue;
        }
        if let Some(geom) = cache.get_and_promote(req.cache_key()) {
            spawn_mzb_overlay(
                *req,
                &geom,
                &mut commands,
                &mut toasts,
                &mut collision_geometry,
                &mut area_map,
                &mut chunk_light_map,
                &mut load_mmb_tx,
                &mut activation,
            );
            continue;
        }

        if let Some((reqs, _)) = in_flight.tasks.get_mut(&req.cache_key()) {
            reqs.push(*req);
            continue;
        }

        let file_id = req.file_id;
        let chunk_idx = req.chunk_idx;
        let active_sub_area = req.active_sub_area;
        let pool = AsyncComputeTaskPool::get();
        let root = root.clone();
        let task = pool.spawn(async move {
            let (submeshes, instances) = match load_mzb_placed(&root, file_id, chunk_idx) {
                Ok(s) => s,
                Err(msg) => {
                    return LoadedZoneGeom::new(file_id, Vec::new(), Vec::new(), Err(msg));
                }
            };
            let mmb_spawns = build_zone_mmb_spawns(&root, file_id, chunk_idx, active_sub_area);
            let start = bevy::platform::time::Instant::now();
            let geom = LoadedZoneGeom::new(file_id, submeshes, instances, mmb_spawns);
            debug!(
                file_id,
                ms = start.elapsed().as_secs_f32() * 1000.0,
                "zone collision block built off the main thread"
            );
            geom
        });
        in_flight.tasks.insert(req.cache_key(), (vec![*req], task));
    }
}

/// Polls the in-flight MZB loads. The poll does not tick `LoadMzbInFlight`:
/// `ZoneFloorGate::changed()` reads that resource's change tick as "a floor
/// landed", so an idle poll would read as one.
pub fn poll_load_mzb_tasks(
    mut commands: Commands,
    mut toasts: MessageWriter<kuluu_render_core::snapshot::ToastEvent>,
    mut collision_geometry: ResMut<MzbCollisionGeometry>,
    mut area_map: ResMut<ZoneAreaMap>,
    mut chunk_light_map: ResMut<ZoneChunkLightMap>,
    mut load_mmb_tx: MessageWriter<crate::dat_mmb::LoadMmbRequest>,
    mut in_flight: ResMut<LoadMzbInFlight>,
    mut cache: ResMut<ZoneGeomCache>,
    mut activation: ResMut<crate::sub_area_activation::SubAreaActivation>,
) {
    let mut completed: Vec<(ZoneGeomKey, Vec<LoadMzbRequest>, LoadedZoneGeom)> = Vec::new();
    in_flight
        .bypass_change_detection()
        .tasks
        .retain(
            |key, (reqs, task)| match future::block_on(future::poll_once(task)) {
                Some(geom) => {
                    completed.push((*key, std::mem::take(reqs), geom));
                    false
                }
                None => true,
            },
        );
    if !completed.is_empty() {
        in_flight.set_changed();
    }
    for (key, reqs, geom) in completed {
        let cache_eligible = !geom.submeshes.is_empty() && !geom.instances.is_empty();
        if cache_eligible {
            cache.insert(key, geom.clone());
        }
        for req in reqs {
            spawn_mzb_overlay(
                req,
                &geom,
                &mut commands,
                &mut toasts,
                &mut collision_geometry,
                &mut area_map,
                &mut chunk_light_map,
                &mut load_mmb_tx,
                &mut activation,
            );
        }
    }
}

/// The zone geometry whose debug meshes [`build_zone_debug_meshes`] has not built.
#[derive(Component)]
pub struct PendingDebugMesh {
    submeshes: Arc<Vec<MzbSubMesh>>,
    instances: Arc<Vec<MzbInstance>>,
}

/// Builds the zone geometry debug meshes while a [`ZoneGeomMode`] shows them. The mode is off by
/// default, and merging a zone takes too long to do for a mesh that stays hidden.
pub fn build_zone_debug_meshes(
    draw: Res<DrawDistance>,
    pending: Query<(
        Entity,
        &PendingDebugMesh,
        &ZoneBlockSlot,
        Has<AutoMzbOverlay>,
    )>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if draw.zone_geom_mode == ZoneGeomMode::Off {
        return;
    }
    let (collision_vis, noncollision_vis) = compute_init_visibility(draw.zone_geom_mode);
    for (parent, geom, slot, auto_loaded) in &pending {
        commands.entity(parent).try_remove::<PendingDebugMesh>();
        let (collision, noncollision) = merge_debug_meshes(&geom.submeshes, &geom.instances);
        for (mesh, vis, is_collision) in [
            (collision, collision_vis, true),
            (noncollision, noncollision_vis, false),
        ] {
            let Some(mesh) = mesh else {
                continue;
            };
            let material = materials.add(StandardMaterial {
                base_color: Color::WHITE,
                cull_mode: None,
                ..default()
            });
            let mut child = commands.spawn((
                MzbOverlay,
                *slot,
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(material),
                Transform::IDENTITY,
                vis,
                ChildOf(parent),
            ));
            if is_collision {
                child.insert(MzbCollisionMesh);
            } else {
                child.insert(MzbNonCollisionMesh);
            }
            if auto_loaded {
                child.insert(AutoMzbOverlay);
            }
        }
    }
}

/// The meshes that block line of sight and those that do not, each merged into one.
fn merge_debug_meshes(
    submeshes: &[MzbSubMesh],
    instances: &[MzbInstance],
) -> (Option<Mesh>, Option<Mesh>) {
    let mut collision_positions: Vec<[f32; 3]> = Vec::new();
    let mut collision_indices: Vec<u32> = Vec::new();
    let mut collision_tri_mat: Vec<u8> = Vec::new();
    let mut noncollision_positions: Vec<[f32; 3]> = Vec::new();
    let mut noncollision_indices: Vec<u32> = Vec::new();
    let mut noncollision_tri_mat: Vec<u8> = Vec::new();

    for inst in instances.iter() {
        let sub = &submeshes[inst.submesh_idx];
        let blocks_los = sub.flags & 1 == 0;
        let (positions, indices, tri_mat) = if blocks_los {
            (
                &mut collision_positions,
                &mut collision_indices,
                &mut collision_tri_mat,
            )
        } else {
            (
                &mut noncollision_positions,
                &mut noncollision_indices,
                &mut noncollision_tri_mat,
            )
        };
        let base = positions.len() as u32;
        for v in &sub.positions {
            let p = inst
                .bevy_transform
                .transform_point(Vec3::new(v[0], v[1], v[2]));
            positions.push([p.x, p.y, p.z]);
        }
        for &i in &sub.indices {
            indices.push(i + base);
        }
        tri_mat.extend_from_slice(&sub.tri_terrain);
    }
    (
        merged_debug_mesh(collision_positions, collision_indices, &collision_tri_mat),
        merged_debug_mesh(
            noncollision_positions,
            noncollision_indices,
            &noncollision_tri_mat,
        ),
    )
}

fn merged_debug_mesh(positions: Vec<[f32; 3]>, indices: Vec<u32>, tri_mat: &[u8]) -> Option<Mesh> {
    if positions.is_empty() || indices.is_empty() {
        return None;
    }

    let mut vert_mat: Vec<u8> = vec![0u8; positions.len()];
    for (tri_idx, tri) in indices.as_chunks::<3>().0.iter().enumerate() {
        let m = tri_mat.get(tri_idx).copied().unwrap_or(0);
        vert_mat[tri[0] as usize] = m;
        vert_mat[tri[1] as usize] = m;
        vert_mat[tri[2] as usize] = m;
    }
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_indices(Indices::U32(indices));

    mesh.compute_smooth_normals();

    if let Some(normals) = mesh
        .attribute(Mesh::ATTRIBUTE_NORMAL)
        .and_then(|a| a.as_float3())
    {
        let colors: Vec<[f32; 4]> = normals
            .iter()
            .zip(vert_mat.iter())
            .map(|(n, &m)| {
                let shade = 0.4 + 0.6 * (n[1] * 0.5 + 0.5);
                let pal = MZB_TERRAIN_PALETTE[(m & MZB_TERRAIN_PALETTE_INDEX_MASK) as usize];
                [pal[0] * shade, pal[1] * shade, pal[2] * shade, 1.0]
            })
            .collect();
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    }
    Some(mesh)
}

fn compute_init_visibility(mode: ZoneGeomMode) -> (Visibility, Visibility) {
    match mode {
        ZoneGeomMode::Off => (Visibility::Hidden, Visibility::Hidden),
        ZoneGeomMode::Collision | ZoneGeomMode::Camera => {
            (Visibility::Inherited, Visibility::Hidden)
        }
        ZoneGeomMode::All => (Visibility::Inherited, Visibility::Inherited),
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_mzb_overlay(
    req: LoadMzbRequest,
    geom: &LoadedZoneGeom,
    commands: &mut Commands,
    toasts: &mut MessageWriter<kuluu_render_core::snapshot::ToastEvent>,
    collision_geometry: &mut ResMut<MzbCollisionGeometry>,
    area_map: &mut ResMut<ZoneAreaMap>,
    chunk_light_map: &mut ResMut<ZoneChunkLightMap>,
    load_mmb_tx: &mut MessageWriter<crate::dat_mmb::LoadMmbRequest>,
    activation: &mut ResMut<crate::sub_area_activation::SubAreaActivation>,
) {
    // Ahead of the no-geometry bail below: the areas describe where the player
    // stands, which is a question the fog answers even for a zone whose
    // collision section is empty.
    if let Ok(build) = &geom.mmb_spawns {
        // Only the main block declares interiors: a sub-area DAT is a block
        // within a zone, not a zone that can hold blocks of its own.
        if req.slot == ZONE_SLOT_MAIN {
            commands.insert_resource(crate::zone_spawn_tags::VoyageState::new(
                req.file_id,
                build.voyage_routes.clone(),
            ));
            activation.install_zone(
                req.file_id,
                &build.sub_area_triggers,
                build.sub_area_shells.clone(),
                build.loadable_sub_areas.clone(),
            );
        }

        area_map.set_block(
            req.slot,
            build
                .area_boxes
                .iter()
                .map(|b| ZoneAreaBox {
                    area_id: b.area_id,
                    min: b.min + req.world_pos,
                    max: b.max + req.world_pos,
                })
                .collect(),
            Some(req.file_id),
        );

        chunk_light_map.set_block(
            req.slot,
            build
                .light_boxes
                .iter()
                .map(|b| ZoneChunkLightBox {
                    min: b.min + req.world_pos,
                    max: b.max + req.world_pos,
                    lights: b.lights,
                })
                .collect(),
            Some(req.file_id),
        );
    }

    let submeshes: &[MzbSubMesh] = geom.submeshes.as_slice();
    let instances: &[MzbInstance] = geom.instances.as_slice();
    if submeshes.is_empty() || instances.is_empty() {
        let err_detail = match &geom.mmb_spawns {
            Err(msg) => format!(" — load error: {msg}"),
            Ok(_) => String::new(),
        };
        push_system_msg(
            toasts,
            format!(
                "/load_mzb {}: 0 renderable meshes ({} submeshes, {} instances){}",
                req.file_id,
                submeshes.len(),
                instances.len(),
                err_detail,
            ),
        );
        return;
    }

    let n_submeshes = submeshes.len();
    let n_instances = instances.len();

    let mut parent_spawn = commands.spawn((
        kuluu_render_core::components::InGameEntity,
        MzbOverlay,
        ZoneBlockSlot(req.slot),
        PendingDebugMesh {
            submeshes: Arc::clone(&geom.submeshes),
            instances: Arc::clone(&geom.instances),
        },
        Transform::from_translation(req.world_pos),
        Visibility::default(),
    ));
    if req.auto_loaded {
        parent_spawn.insert(AutoMzbOverlay);
    }

    let mut merged = [(0usize, 0usize); 2];
    for inst in instances {
        let sub = &submeshes[inst.submesh_idx];
        let (verts, tris) = &mut merged[usize::from(sub.flags & 1)];
        *verts += sub.positions.len();
        *tris += sub.indices.len() / 3;
    }
    let [(collision_verts, collision_tris), (noncollision_verts, noncollision_tris)] = merged;

    if req.world_pos == Vec3::ZERO {
        collision_geometry.set_block(req.slot, Arc::clone(&geom.collision));
    } else {
        let mut block =
            build_collision_geometry_at(submeshes, instances, Some(req.file_id), req.world_pos);
        block.visibility = Arc::clone(&geom.collision.visibility);
        collision_geometry.set_block(req.slot, block);
    }

    let total_verts = collision_verts + noncollision_verts;
    let total_tris = collision_tris + noncollision_tris;
    push_system_msg(
        toasts,
        format!(
            "/load_mzb {}: {n_submeshes} submeshes, {n_instances} placements → merged {total_verts} verts / {total_tris} tris ({collision_verts}v {collision_tris}t collision, {noncollision_verts}v {noncollision_tris}t non-collision)",
            req.file_id,
        ),
    );

    // Collision water heights describe physical terrain, not an additional visual layer.
    // Authored MMB placements and generator sheets already own the rendered water.
    // Projecting collision geometry here double-draws canals and exposes tile seams.

    match &geom.mmb_spawns {
        Ok(build) => {
            let n = build.spawns.len();
            let offset = Mat4::from_translation(req.world_pos);
            for s in &build.spawns {
                load_mmb_tx.write(crate::dat_mmb::LoadMmbRequest {
                    file_id: req.file_id,
                    chunk_idx: s.chunk_idx,
                    world_pos: Vec3::ZERO,
                    entity_id: None,
                    parent: None,
                    world_transform: Some(offset * s.bevy_transform),
                    mirrored_winding: s.mirrored_winding,
                    light_bindings: s.light_bindings,
                    area_id: s.area_id,
                    lod: s.lod,
                    door: s.door.map(|d| d.with_world_offset(req.world_pos)),
                    slot: req.slot,
                    sub_area_link: s.sub_area_link,
                    voyage_backdrop: s.voyage_backdrop,
                });
            }
            push_system_msg(
                toasts,
                format!(
                    "/load_mzb {}: queued {n} visual MMB placements",
                    req.file_id
                ),
            );
        }
        Err(msg) => {
            push_system_msg(
                toasts,
                format!("/load_mzb {}: zone-MMB spawn: {msg}", req.file_id),
            );
        }
    }
}

/// Everything one zone block owns, taken back down together.
///
/// The despawn is by [`ZoneBlockSlot`] and never by [`AutoMzbOverlay`]: the MMB
/// path stamps `AutoMzbOverlay` on every zone-model placement it spawns,
/// interior ones included, so despawning by it takes the main zone with the
/// interior.
#[derive(bevy::ecs::system::SystemParam)]
pub struct ZoneBlockRetire<'w, 's> {
    pub commands: Commands<'w, 's>,
    pub slots: Query<'w, 's, (Entity, &'static ZoneBlockSlot)>,
    pub collision_geometry: ResMut<'w, MzbCollisionGeometry>,
    pub area_map: ResMut<'w, ZoneAreaMap>,
    pub chunk_light_map: ResMut<'w, ZoneChunkLightMap>,
    pub mmb_queue: ResMut<'w, crate::dat_mmb::MmbLoadQueue>,
    pub mzb_in_flight: ResMut<'w, LoadMzbInFlight>,
}

impl ZoneBlockRetire<'_, '_> {
    pub fn retire(&mut self, slot: u8) {
        for (e, s) in self.slots.iter() {
            if s.0 == slot {
                if let Ok(mut ec) = self.commands.get_entity(e) {
                    ec.try_despawn();
                }
            }
        }
        self.collision_geometry.clear_block(slot);
        self.area_map.clear_block(slot);
        self.chunk_light_map.clear_block(slot);
        self.mmb_queue.pending.retain(|r| r.slot != slot);
        self.mzb_in_flight
            .tasks
            .retain(|_, (reqs, _)| reqs.iter().all(|r| r.slot != slot));
    }
}

/// Retail's `SetRenderTypes` demotes the placements standing in for the active
/// interior to a type the draw passes skip
/// (research/XIClient/src/XIClient/source/Rendering/ZoneRenderer.cpp ZoneRenderer::SetRenderTypes).
/// Doing it as visibility rather than as a build-time gate is what lets the
/// shell come back when the player walks out, without reloading the zone.
/// Placements that also carry [`ZoneMeshLod`] are left to
/// [`select_zone_mmb_lod`], which owns their `Visibility` every frame and folds
/// the same suppression in — two writers on one component would fight.
///
/// The sweep is keyed on the selected id, not on `Res::is_changed`: the driver
/// ticks the latch through a `ResMut` every frame, so change detection on the
/// resource is always set and would sweep every shell every frame.
pub fn apply_sub_area_shell_visibility(
    active: Res<crate::sub_area_activation::SubAreaActivation>,
    mut last_applied: Local<Option<u32>>,
    mut shells: Query<(Ref<ZoneSubAreaLink>, &mut Visibility), Without<ZoneMeshLod>>,
) {
    let sweep_all = *last_applied != active.active();
    *last_applied = active.active();
    for (link, mut vis) in shells.iter_mut() {
        if !sweep_all && !link.is_added() {
            continue;
        }
        let want = if mzb::is_suppressed_placeholder(link.0, active.active()) {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        if *vis != want {
            *vis = want;
        }
    }
}

#[derive(Resource, Default)]
pub struct LastAutoLoadedZone {
    pub file_id: Option<u32>,
}

pub fn auto_load_zone_geometry_system(
    scene_state: Res<SceneState>,
    mut toasts: MessageWriter<kuluu_render_core::snapshot::ToastEvent>,
    mut last: ResMut<LastAutoLoadedZone>,
    mut commands: Commands,
    mut load_tx: MessageWriter<LoadMzbRequest>,
    auto_q: Query<Entity, With<AutoMzbOverlay>>,
    mut mzb_in_flight: ResMut<LoadMzbInFlight>,
    mut mmb_queue: ResMut<crate::dat_mmb::MmbLoadQueue>,
    mut mmb_in_flight: ResMut<crate::dat_mmb::MmbLoadInFlight>,
    mut collision_geometry: ResMut<MzbCollisionGeometry>,
    mut area_map: ResMut<ZoneAreaMap>,
) {
    let current = kuluu_render_core::snapshot::effective_zone_file_id(&scene_state.snapshot);
    if current == last.file_id {
        return;
    }

    for e in auto_q.iter() {
        if let Ok(mut ec) = commands.get_entity(e) {
            ec.try_despawn();
        }
    }

    // Keeping the old zone's triangles until the new load lands grounds
    // entities against geometry they're not in: entering a Mog House snapped
    // the player onto a city surface at the MH-origin column, and the
    // nearest-floor snap then resolved that stuck Y to the MH model's roof.
    if collision_geometry.source_file_id() != current {
        *collision_geometry = MzbCollisionGeometry::default();
    }
    if area_map.source_file_id() != current {
        *area_map = ZoneAreaMap::default();
    }

    if !mzb_in_flight.tasks.is_empty() {
        mzb_in_flight.tasks.clear();
    }
    mmb_queue
        .pending
        .retain(|r| !(r.entity_id.is_none() && r.world_transform.is_some()));
    mmb_in_flight.clear();
    last.file_id = current;

    match current {
        Some(file_id) => {
            load_tx.write(LoadMzbRequest {
                file_id,
                chunk_idx: None,
                world_pos: Vec3::ZERO,
                auto_loaded: true,
                slot: ZONE_SLOT_MAIN,
                // The main block keeps every shell placement spawned even when
                // the player zones in already inside one: suppression is the
                // per-frame visibility pass, which is reversible, and a
                // build-time gate here would leave a hole where the shell
                // belongs the moment they step back outside.
                active_sub_area: None,
            });

            let zone_label = scene_state
                .snapshot
                .zone_id
                .map_or_else(|| "?".to_string(), |z| z.to_string());
            let myroom_label = scene_state
                .snapshot
                .myroom
                .map(|m| format!(" (Mog House model {})", m.model))
                .unwrap_or_default();
            push_system_msg(
                &mut toasts,
                format!("auto-load: zone {zone_label}{myroom_label} -> DAT file {file_id}"),
            );
        }
        None => {
            let Some(zone_id) = scene_state.snapshot.zone_id else {
                return;
            };
            push_system_msg(
                &mut toasts,
                format!("auto-load: no DAT mapping for zone {zone_id} (Phase 11b table pending)"),
            );
        }
    }
}

/// Hard load-order gate for zone entry: true once the main-zone MZB load has
/// COMPLETED — success, empty DAT, or parse failure all count, because a
/// completion is what leaves [`LoadMzbInFlight`], and a zone whose floor does
/// not materialize must not hold its characters hostage behind the loading
/// screen either. The loading overlay's `ready` reads this same pair of
/// signals, so the gate opens exactly when that screen lifts. Zones without a
/// DAT mapping have no floor to wait for and are ready by definition.
pub fn main_zone_floor_ready(
    snapshot: &kuluu_snapshot::SceneSnapshot,
    last: &LastAutoLoadedZone,
    in_flight: &LoadMzbInFlight,
) -> bool {
    match kuluu_render_core::snapshot::effective_zone_file_id(snapshot) {
        None => true,
        Some(file_id) => {
            last.file_id == Some(file_id) && !in_flight.pending_in_slot(ZONE_SLOT_MAIN)
        }
    }
}

/// The visibility list of the collision object under the camera eye.
#[derive(Debug, Clone)]
pub struct ActiveVisibilityList {
    /// Block whose placements the list indexes.
    pub slot: u8,
    /// Index into `lists.lists`.
    pub list: u32,
    pub lists: Arc<mzb::CollisionVisibilityLists>,
}

impl ActiveVisibilityList {
    fn same_list(&self, other: &Self) -> bool {
        self.slot == other.slot && self.list == other.list && Arc::ptr_eq(&self.lists, &other.lists)
    }
}

/// The list the world pass draws from this frame. `None` falls back to every
/// placement, as the reference falls back to its quadtree when no list is
/// active.
#[derive(Resource, Debug, Clone, Default)]
pub struct ActiveZoneVisibility(pub Option<ActiveVisibilityList>);

impl ActiveZoneVisibility {
    /// Whether the world pass may draw placement `placement_index` of `slot`.
    /// The list hides only placements of its own block.
    pub fn admits(&self, slot: u8, placement_index: u32) -> bool {
        self.0.as_ref().is_none_or(|active| {
            active.slot != slot || active.lists.lists_placement(active.list, placement_index)
        })
    }
}

/// Sets [`ActiveZoneVisibility`] from the collision object under the camera eye, or under the
/// [`SceneLoadEye`](kuluu_render_core::view_camera::SceneLoadEye) while an event holds one.
pub fn update_active_zone_visibility(
    collision: Res<MzbCollisionGeometry>,
    view_q: Query<&GlobalTransform, With<kuluu_render_core::view_camera::ZoneViewCamera>>,
    scene_load: Option<Res<kuluu_render_core::view_camera::SceneLoadEye>>,
    mut active: ResMut<ActiveZoneVisibility>,
) {
    let eye = scene_load
        .and_then(|scene| scene.0)
        .or_else(|| view_q.single().ok().map(GlobalTransform::translation));
    let found = eye.and_then(|eye| collision.visibility_list_at(eye));
    let unchanged = match (&active.0, &found) {
        (Some(old), Some(new)) => old.same_list(new),
        (None, None) => true,
        _ => false,
    };
    if !unchanged {
        active.0 = found;
    }
}

/// Whether a placement carrying `link` is hidden: it stands in for the interior
/// now active, or the Mog House Layout view from above is open and hides it.
fn placement_suppressed(link: u32, active_sub_area: Option<u32>, in_layout: bool) -> bool {
    mzb::is_suppressed_placeholder(link, active_sub_area)
        || (in_layout && link == mzb::LAYOUT_HIDDEN_LINK)
}

/// Shows the one mesh variant of each placement that [`ZoneMeshLod::is_drawn_from`] picks.
///
/// A placement off the [`ActiveZoneVisibility`] list is hidden before the
/// distance tests. A door or lift leaf is not: it belongs to the pass for
/// `_`/`@` groups, and the reference draws a closed door from floors whose list
/// does not name it.
pub fn select_zone_mmb_lod(
    camera_q: Query<&GlobalTransform, With<kuluu_render_core::view_camera::ZoneViewCamera>>,
    active: Res<crate::sub_area_activation::SubAreaActivation>,
    listed: Res<ActiveZoneVisibility>,
    cull: ZoneChunkCullSettings,
    layout: Option<Res<kuluu_render_core::mog_view_state::MogLayoutView>>,
    mut lod_q: Query<(
        &GlobalTransform,
        &ZoneMeshLod,
        Option<&ZoneSubAreaLink>,
        Option<&ZoneBlockSlot>,
        Has<crate::zone_spawn_tags::ZoneDoorLeaf>,
        &mut Visibility,
    )>,
) {
    let Ok(camera_t) = camera_q.single() else {
        return;
    };
    let cull = cull.cull();

    let in_layout = layout.is_some_and(|view| view.hides_roof());

    for (chunk_t, lod, link, slot, door_leaf, mut vis) in lod_q.iter_mut() {
        let suppressed =
            link.is_some_and(|l| placement_suppressed(l.0, active.active(), in_layout));
        let hidden =
            crate::zone_hide_filter::hides_placement(&lod.placement, chunk_t.translation());
        let slot = slot.map_or(ZONE_SLOT_MAIN, |s| s.0);
        let unlisted = !door_leaf && !listed.admits(slot, lod.placement_index);
        let want =
            if !suppressed && !hidden && !unlisted && lod.is_drawn_from(chunk_t, camera_t, cull) {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
        if *vis != want {
            *vis = want;
        }
    }
}

/// Rewrites [`DrawDistance`] only when the zone's authored distance or the
/// setting moves, so a `/drawdistance` override holds until the next change.
pub fn resolve_draw_distance(
    zone_weather: Res<crate::weather::ZoneWeather>,
    settings: Res<crate::graphics::GraphicsSettings>,
    clipping: Option<Res<ClippingPlane>>,
    mut draw: ResMut<DrawDistance>,
    mut last: Local<Option<(f32, f32)>>,
) {
    let rec = zone_weather.area_current.or(zone_weather.current);
    let clipping = clipping
        .map_or_else(ClippingPlane::default, |c| *c)
        .in_zone(rec.as_ref());
    let want = (
        zone_draw_distance(rec.as_ref(), settings.draw_distance_scale * clipping.world),
        zone_draw_distance(rec.as_ref(), settings.draw_distance_scale * clipping.actors),
    );
    if *last == Some(want) {
        return;
    }
    *last = Some(want);
    draw.world = want.0;
    draw.mob = want.1;
}

pub fn cull_mzb_by_distance(
    draw: Res<DrawDistance>,
    self_q: Query<&GlobalTransform, With<IsSelf>>,

    mut mzb_q: Query<(&GlobalTransform, &mut Visibility), (With<MzbOverlay>, With<Mesh3d>)>,
) {
    let Ok(self_t) = self_q.single() else {
        return;
    };
    let self_pos = self_t.translation();
    let cull_sq = draw.world * draw.world;

    for (mzb_t, mut vis) in mzb_q.iter_mut() {
        let mzb_pos = mzb_t.translation();

        let dx = mzb_pos.x - self_pos.x;
        let dz = mzb_pos.z - self_pos.z;
        let d_sq = dx * dx + dz * dz;
        let want = if d_sq > cull_sq {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };

        if *vis != want {
            *vis = want;
        }
    }
}

/// Distance-culls the non-self entities. Cutscene-hidden models are owned by
/// the running event's choreography and server-invisible models by
/// sync_entities_system, so this pass leaves both untouched (the latter
/// kind-agnostic on purpose); re-showing either would undo the owning system
/// mid-scene or every frame.
///
/// A running event's participants ([`kuluu_render_core::components::DistanceCullExempt`])
/// are never hidden for distance.
///
/// While an event scene map is loaded the distance is measured from the view
/// camera: the scene's actors stand in the scene map's coordinates, far from
/// the player's zone position (docs/monarch-linn-cs15-scene-camera-20261215.json).
pub fn cull_entities_by_distance(
    draw: Res<DrawDistance>,
    table: Res<EntityTable>,
    scene: Option<Res<SceneState>>,
    exempt: Option<Res<kuluu_render_core::components::DistanceCullExempt>>,
    self_q: Query<&GlobalTransform, With<IsSelf>>,
    view_q: Query<&GlobalTransform, With<kuluu_render_core::view_camera::ZoneViewCamera>>,
    mut ent_q: Query<
        (
            &WorldEntity,
            &GlobalTransform,
            Option<&kuluu_render_core::components::CutsceneHidden>,
            &mut Visibility,
        ),
        Without<IsSelf>,
    >,
) {
    let scene_map = scene
        .as_deref()
        .is_some_and(|s| s.snapshot.event_scene_zone.is_some());
    let origin = if scene_map {
        view_q.single()
    } else {
        self_q.single()
    };
    let Ok(origin) = origin else {
        return;
    };
    let self_pos = origin.translation();
    let cull_sq = draw.mob * draw.mob;

    for (ent, ent_t, cutscene_hidden, mut vis) in ent_q.iter_mut() {
        if cutscene_hidden.is_some() {
            if *vis != Visibility::Hidden {
                *vis = Visibility::Hidden;
            }
            continue;
        }
        if table.get(ent.id).is_some_and(|r| r.is_invisible()) {
            continue;
        }
        if matches!(ent.kind, EntityKind::Pc) {
            if *vis != Visibility::Inherited {
                *vis = Visibility::Inherited;
            }
            continue;
        }
        let p = ent_t.translation();
        let dx = p.x - self_pos.x;
        let dz = p.z - self_pos.z;
        let participant = exempt.as_deref().is_some_and(|e| e.0.contains(&ent.id));
        let want = if !participant && dx * dx + dz * dz > cull_sq {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        if *vis != want {
            *vis = want;
        }
    }
}

fn push_system_msg(
    toasts: &mut MessageWriter<kuluu_render_core::snapshot::ToastEvent>,
    text: String,
) {
    toasts.write(kuluu_render_core::snapshot::ToastEvent::debug(text));
}

#[cfg(test)]
mod placement_transform_tests {
    use super::*;

    #[test]
    fn placement_euler_is_extrinsic_rz_ry_rx() {
        let (rx, ry, rz) = (0.3_f32, -0.7, 1.1);
        let composed = Quat::from_euler(EulerRot::XYZEx, rx, ry, rz);
        let by_hand =
            Quat::from_rotation_z(rz) * Quat::from_rotation_y(ry) * Quat::from_rotation_x(rx);
        assert!(
            composed.abs_diff_eq(by_hand, 1e-6),
            "{composed:?} != {by_hand:?}"
        );
        // A placement rotated on one axis cannot tell the two orders apart, which
        // is why the intrinsic form went unnoticed; a multi-axis one must.
        assert!(!composed.abs_diff_eq(Quat::from_euler(EulerRot::XYZ, rx, ry, rz), 1e-3));
    }
}

#[cfg(any(test, feature = "test-support"))]
pub mod ground_tests {
    use super::*;

    fn floor_at(h: f32) -> ([Vec3; 4], [u32; 6]) {
        (
            [
                Vec3::new(-4.0, h, -4.0),
                Vec3::new(4.0, h, -4.0),
                Vec3::new(4.0, h, 4.0),
                Vec3::new(-4.0, h, 4.0),
            ],
            [0, 1, 2, 0, 2, 3],
        )
    }

    /// `facings` is the authored normal per slab; `Vec3::Y` is a floor,
    /// `Vec3::NEG_Y` a ceiling. MZB winding does not imply facing, so these are
    /// independent of the vertex order in [`floor_at`].
    pub fn slab_block(slabs: &[(f32, Vec3)]) -> MzbCollisionBlock {
        let mut positions = Vec::new();
        let mut indices = Vec::new();
        let mut tri_normals = Vec::new();
        for (h, facing) in slabs {
            let (verts, idx) = floor_at(*h);
            let base = positions.len() as u32;
            positions.extend_from_slice(&verts);
            indices.extend(idx.iter().map(|i| base + i));
            tri_normals.extend([*facing; 2]);
        }
        MzbCollisionBlock {
            positions,
            indices,
            tri_normals,
            tri_contacts: Vec::new(),
            contact_grid: None,
            contact_cells: std::collections::HashMap::new(),
            camera_skip: Vec::new(),
            tri_mesh_flags: Vec::new(),
            tri_terrain: Vec::new(),
            tri_sub_area: Vec::new(),
            tri_lighting: Vec::new(),
            tri_water_height: Vec::new(),
            tri_map_number: Vec::new(),
            tri_place_code: Vec::new(),
            cell_index: std::collections::HashMap::new(),
            source_file_id: None,
            visibility: Arc::default(),
            zone_line_boxes: Vec::new(),
        }
    }

    /// One floor face at height 0 under the origin, in contact cell (16, 16) of a 32 x 32 grid.
    pub fn probe_floor(contact_valid: bool) -> MzbCollisionGeometry {
        let sub = MzbSubMesh {
            positions: vec![[-5.0, 0.0, -5.0], [5.0, 0.0, -5.0], [0.0, 0.0, 5.0]],
            indices: vec![0, 1, 2],
            tri_terrain: vec![0],
            tri_normal: vec![[0.0, 1.0, 0.0]],
            tri_camera_transparent: vec![false],
            tri_contact_valid: vec![contact_valid],
            flags: 0,
        };
        let instance = MzbInstance {
            submesh_idx: 0,
            bevy_transform: Transform::IDENTITY,
            water_height_bevy: None,
            lighting: None,
            sub_area_link: 0,
            contact: Some(TerrainContactPlacement {
                source_order_supported: true,
                world_transform: Mat4::IDENTITY,
                normal_transform: Mat3::IDENTITY,
                reverse_winding: false,
                deferred: false,
                object_index: Some(0),
                source_cell: (16, 16),
                vertical_bounds: [-1.0, 1.0],
                grid: TerrainContactGrid {
                    width: 32,
                    depth: 32,
                    extended: false,
                },
                map_number: 0,
                place_code: false,
            }),
        };
        MzbCollisionGeometry::from_block(build_collision_geometry(&[sub], &[instance], None))
    }

    /// A steep and a flat face that share the edge z = 0 at height 0, the steep one first in the
    /// contact walk. The edge is a contact cell border.
    #[cfg(test)]
    fn seam_floors() -> MzbCollisionGeometry {
        let sub = |apex: [f32; 3], normal: [f32; 3]| MzbSubMesh {
            positions: vec![[-2.0, 0.0, 0.0], [2.0, 0.0, 0.0], apex],
            indices: vec![0, 1, 2],
            tri_terrain: vec![0],
            tri_normal: vec![normal],
            tri_camera_transparent: vec![false],
            tri_contact_valid: vec![true],
            flags: 0,
        };
        let instance = |submesh_idx, row| MzbInstance {
            submesh_idx,
            bevy_transform: Transform::IDENTITY,
            water_height_bevy: None,
            lighting: None,
            sub_area_link: 0,
            contact: Some(TerrainContactPlacement {
                source_order_supported: true,
                world_transform: Mat4::IDENTITY,
                normal_transform: Mat3::IDENTITY,
                reverse_winding: false,
                deferred: false,
                object_index: Some(0),
                source_cell: (16, row),
                vertical_bounds: [-4.0, 4.0],
                grid: TerrainContactGrid {
                    width: 32,
                    depth: 32,
                    extended: false,
                },
                map_number: 0,
                place_code: false,
            }),
        };
        MzbCollisionGeometry::from_block(build_collision_geometry(
            &[
                sub([0.0, -1.5, 2.0], SEAM_STEEP.to_array()),
                sub([0.0, 0.0, -2.0], [0.0, 1.0, 0.0]),
            ],
            &[instance(0, 15), instance(1, 16)],
            None,
        ))
    }

    /// The normal of the plane y = -0.75 z.
    #[cfg(test)]
    const SEAM_STEEP: Vec3 = Vec3::new(0.0, 0.8, 0.6);

    #[test]
    fn the_rounding_of_the_kept_distance_picks_the_face_on_a_seam() {
        let geom = seam_floors();
        let normal = |z: f32, start_above: f32| {
            let window = RemoteGroundWindow {
                start_above,
                down: 1.0,
            };
            geom.ground_remote_floor(Vec2::new(0.0, z), 0.0, window)
                .expect("a floor")
                .1
        };
        // The square of 0.3 rounds down in single precision, and that of 0.4 rounds up.
        assert!(normal(0.0, 0.3).distance(SEAM_STEEP) < 1e-5);
        assert!(normal(0.0, 0.4).distance(Vec3::Y) < 1e-5);
        for start_above in [0.3, 0.4] {
            assert!(normal(0.5, start_above).distance(SEAM_STEEP) < 1e-5);
            assert!(normal(-0.5, start_above).distance(Vec3::Y) < 1e-5);
        }
    }

    /// [`slab_block`] with every face on terrain nibble 9 and one water surface per slab.
    #[cfg(test)]
    fn water_slabs(slabs: &[(f32, Option<f32>)]) -> MzbCollisionGeometry {
        let faces: Vec<(f32, Vec3)> = slabs.iter().map(|(h, _)| (*h, Vec3::Y)).collect();
        let mut block = slab_block(&faces);
        block.tri_terrain = vec![9; slabs.len() * 2];
        block.tri_water_height = slabs.iter().flat_map(|(_, w)| [*w; 2]).collect();
        MzbCollisionGeometry::from_block(block)
    }

    #[test]
    fn the_ripple_floor_takes_the_higher_of_two_faces_1e_5_apart() {
        let low = -4.9125_f32;
        let geom = water_slabs(&[(low, Some(-102.0)), (low + 1.1e-5, Some(-3.0))]);
        let feet = Vec3::new(1.0, low, 1.0);
        assert_eq!(geom.ripple_floor(feet, true).water_surface, Some(-3.0));
    }

    #[test]
    fn the_ripple_floor_keeps_the_first_face_of_an_exact_tie() {
        let geom = water_slabs(&[(1.0, Some(-102.0)), (1.0, Some(-3.0))]);
        let feet = Vec3::new(1.0, 1.0, 2.0);
        assert_eq!(geom.ripple_floor(feet, true).water_surface, Some(-102.0));
    }

    #[test]
    fn a_zero_water_height_is_a_surface_at_height_zero_for_the_ripple_only() {
        let geom = water_slabs(&[(40.2, Some(0.0))]);
        let feet = Vec3::new(1.0, 40.2, 1.0);
        let floor = geom.ripple_floor(feet, true);
        assert_eq!(floor.terrain, mzb::TerrainType::from_nibble(9));
        assert_eq!(floor.water_surface, Some(0.0));
        assert_eq!(geom.water_surface_nearest(feet.xz(), feet.y), None);
    }

    #[test]
    fn a_floor_far_under_the_feet_reads_no_ripple_terrain() {
        let geom = water_slabs(&[(0.0, Some(-3.0))]);
        assert_eq!(
            geom.ripple_floor(Vec3::new(1.0, 0.5, 1.0), true).terrain,
            None
        );
    }

    /// Two floors, 4 apart: the lower floor's object 0 carries list 0, the upper
    /// floor's object 1 carries list 1.
    pub fn listed_floors() -> MzbCollisionGeometry {
        let mut block = slab_block(&[(0.0, Vec3::Y), (4.0, Vec3::Y)]);
        block.tri_contacts = (0..4)
            .map(|tri| {
                Some(TerrainContactFace {
                    source_order_supported: false,
                    vertices: [Vec3::ZERO; 3],
                    normal: Vec3::Y,
                    valid: true,
                    reverse_winding: false,
                    deferred: false,
                    object_index: Some(tri / 2),
                    source_cell: (0, 0),
                    vertical_bounds: [0.0, 4.0],
                })
            })
            .collect();
        block.visibility = Arc::new(mzb::CollisionVisibilityLists {
            object_list: vec![Some(0), Some(1)],
            lists: vec![vec![1, 2], vec![2, 3]],
        });
        MzbCollisionGeometry::from_block(block)
    }

    /// Sub-area 266 authors no rug drawn last, so the floor paints over the two that its walk
    /// meets first; the same rugs of 265, and the third rug of 266, stay.
    #[test]
    fn the_floor_of_a_mines_house_paints_over_its_early_rugs() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        bevy::tasks::AsyncComputeTaskPool::get_or_init(Default::default);
        let rugs = |file| {
            let spawns = build_zone_mmb_spawns(&root, file, None, None)
                .unwrap()
                .spawns;
            let mut rugs: Vec<u32> = spawns
                .iter()
                .filter_map(|s| s.lod.as_ref())
                .filter(|lod| lod.placement.starts_with(b"min_carpet"))
                .map(|lod| lod.placement_index)
                .collect();
            rugs.sort_unstable();
            rugs.dedup();
            rugs
        };
        assert_eq!(rugs(365), [6, 7, 24]);
        assert_eq!(rugs(366), [23]);
    }

    /// Al Zahbi: a scene eye far from the player takes its own list, not the player's.
    #[test]
    fn a_scene_eye_in_al_zahbi_takes_its_own_visibility_list() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        bevy::tasks::AsyncComputeTaskPool::get_or_init(Default::default);
        let file = ffxi_dat::zone_dat::effective_zone_dat_file_id(Some(48), None).unwrap();
        let (meshes, instances) = load_mzb_placed(&root, file, None).unwrap();
        let mut block = build_collision_geometry(&meshes, &instances, Some(file));
        block.visibility = build_zone_mmb_spawns(&root, file, None, None)
            .unwrap()
            .visibility;
        let geom = MzbCollisionGeometry::from_block(block);
        let entries = |at: kuluu_snapshot::Vec3| {
            let active = geom
                .visibility_list_at(kuluu_render_core::coords::mzb_to_bevy(at))
                .unwrap();
            active.lists.lists[active.list as usize]
                .iter()
                .collect::<std::collections::HashSet<_>>()
                .len()
        };
        // MZB coordinates, y down.
        let mzb = |x, y, z| kuluu_snapshot::Vec3 { x, y, z };
        assert_eq!(entries(mzb(-69.83, 1.04, 31.30)), 786);
        assert_eq!(entries(mzb(54.23, 0.0, 119.5)), 613);
    }

    /// Terrain nibbles 1 to 4, 8 and 9 let a chocobo dig; stone, metal, wood and no
    /// surface within nine yalms below the feet refuse (kuluu-next-yqoc).
    #[test]
    fn dig_ground_follows_the_terrain_of_the_surface_under_the_feet() {
        let ground = |nibble: u8, y: f32| {
            let mut block = slab_block(&[(y, Vec3::Y)]);
            block.tri_terrain = vec![nibble; 2];
            MzbCollisionGeometry::from_block(block)
        };
        for nibble in [1, 2, 3, 4, 8, 9] {
            assert!(
                ground_allows_dig(&ground(nibble, 0.0), Vec3::ZERO),
                "{nibble}"
            );
        }
        for nibble in [0, 5, 6, 7, 10, 12] {
            assert!(
                !ground_allows_dig(&ground(nibble, 0.0), Vec3::ZERO),
                "{nibble}"
            );
        }
        // The probe starts one yalm above the feet and ends nine yalms below.
        assert!(ground_allows_dig(&ground(2, 0.9), Vec3::ZERO));
        assert!(!ground_allows_dig(&ground(2, 1.5), Vec3::ZERO));
        assert!(ground_allows_dig(&ground(2, -8.5), Vec3::ZERO));
        assert!(!ground_allows_dig(&ground(2, -9.5), Vec3::ZERO));
        assert!(!ground_allows_dig(
            &ground(2, 0.0),
            Vec3::new(50.0, 0.0, 0.0)
        ));
    }

    #[test]
    fn the_visibility_list_follows_the_floor_under_the_eye() {
        let geom = listed_floors();
        let lower = geom.visibility_list_at(Vec3::ZERO).unwrap();
        assert_eq!((lower.slot, lower.list), (ZONE_SLOT_MAIN, 0));
        assert_eq!(geom.visibility_list_at(Vec3::Y * 4.0).unwrap().list, 1);
        assert!(geom.visibility_list_at(Vec3::new(20.0, 0.0, 0.0)).is_none());
        // Far above the floors, as a scene camera can be.
        assert_eq!(geom.visibility_list_at(Vec3::Y * 64.0).unwrap().list, 1);
        // The probe ends 100 below the eye.
        assert_eq!(geom.visibility_list_at(Vec3::Y * 103.8).unwrap().list, 1);
        assert!(geom.visibility_list_at(Vec3::Y * 104.2).is_none());
        // Under both floors, the upward retry keeps the lowest one.
        assert_eq!(geom.visibility_list_at(Vec3::Y * -5.0).unwrap().list, 0);
        assert!(geom.visibility_list_at(Vec3::Y * -16.0).is_none());

        let mut unlisted = listed_floors();
        let floors = Arc::make_mut(&mut unlisted.slots[0]);
        Arc::make_mut(&mut floors.visibility).object_list = vec![None, None];
        assert!(unlisted.visibility_list_at(Vec3::ZERO).is_none());
    }

    #[test]
    fn a_scene_load_eye_takes_the_list_from_the_view() {
        use kuluu_render_core::view_camera::{SceneLoadEye, ZoneViewCamera};
        let mut app = App::new();
        app.insert_resource(listed_floors())
            .init_resource::<ActiveZoneVisibility>()
            .init_resource::<SceneLoadEye>()
            .add_systems(Update, update_active_zone_visibility);
        app.world_mut().spawn((
            ZoneViewCamera,
            GlobalTransform::from_translation(Vec3::ZERO),
        ));
        let list = |app: &App| {
            let active = app.world().resource::<ActiveZoneVisibility>();
            active.0.as_ref().map(|active| active.list)
        };
        app.update();
        assert_eq!(list(&app), Some(0));

        app.insert_resource(SceneLoadEye(Some(Vec3::Y * 4.0)));
        app.update();
        assert_eq!(list(&app), Some(1));
        app.insert_resource(SceneLoadEye(Some(Vec3::X * 20.0)));
        app.update();
        assert_eq!(list(&app), None);

        app.insert_resource(SceneLoadEye(None));
        app.update();
        assert_eq!(list(&app), Some(0));
    }

    /// Event 367 of zone 241 loads map 239 and keeps the chase view at z 40.0007, 0.0007 yalms past
    /// the edge of the terrain piece whose list leaves out the bridge `wi_bri02`
    /// (docs/windurst-opening-367-visibility-list-implement-084c-w741-20261226.json).
    #[test]
    fn the_windurst_opening_water_shot_draws_its_far_bridge() {
        const BRIDGE: [u32; 2] = [218, 1378];
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        bevy::tasks::AsyncComputeTaskPool::get_or_init(Default::default);
        let file = ffxi_dat::zone_dat::effective_zone_dat_file_id(Some(239), None).unwrap();
        let (meshes, instances) = load_mzb_placed(&root, file, None).unwrap();
        let mut block = build_collision_geometry(&meshes, &instances, Some(file));
        block.visibility = build_zone_mmb_spawns(&root, file, None, None)
            .unwrap()
            .visibility;
        let geom = MzbCollisionGeometry::from_block(block);
        let admits = |eye: Vec3| {
            let active = ActiveZoneVisibility(geom.visibility_list_at(eye));
            BRIDGE.map(|placement| active.admits(ZONE_SLOT_MAIN, placement))
        };
        assert_eq!(admits(Vec3::new(34.0, 0.64, 40.000_744)), [false; 2]);
        assert_eq!(admits(Vec3::new(0.0, 1.7, 0.0)), [true; 2]);
    }

    #[test]
    fn an_active_list_hides_only_unlisted_placements_of_its_block() {
        let none = ActiveZoneVisibility::default();
        assert!(none.admits(ZONE_SLOT_MAIN, 7));
        let active = ActiveZoneVisibility(listed_floors().visibility_list_at(Vec3::ZERO));
        assert!(active.admits(ZONE_SLOT_MAIN, 1));
        assert!(!active.admits(ZONE_SLOT_MAIN, 3));
        assert!(active.admits(ZONE_SLOT_SUB_AREA, 3));
    }

    #[test]
    fn floor_lighting_ignores_overhead_surfaces_and_suppressed_shells() {
        const INDOOR: u32 = u32::from_le_bytes(*b"ev01");
        const OUTDOOR: u32 = 0;
        const CEILING_HEIGHT: f32 = 4.0;
        const LIGHT: u32 = u32::from_le_bytes(*b"c14 ");
        let indoor = GroundLighting {
            area: INDOOR,
            lights: [Some(LIGHT), None, None, None],
        };
        let outdoor = GroundLighting {
            area: OUTDOOR,
            ..default()
        };
        let mut block = slab_block(&[(0.0, Vec3::Y), (CEILING_HEIGHT, Vec3::Y)]);
        block.tri_lighting = vec![Some(indoor), Some(indoor), Some(outdoor), Some(outdoor)];
        let mut geom = MzbCollisionGeometry::from_block(block);
        assert_eq!(geom.lighting_at(Vec3::ZERO), Some(indoor));
        assert_eq!(geom.lighting_at(Vec3::Y * CEILING_HEIGHT), Some(outdoor));
        Arc::make_mut(&mut geom.slots[0]).tri_sub_area = vec![INDOOR; 4];
        geom.set_suppressed(Some(INDOOR));
        assert_eq!(geom.lighting_at(Vec3::ZERO), None);
        geom.clear_block(ZONE_SLOT_MAIN);
        assert_eq!(geom.lighting_at(Vec3::ZERO), None);
    }

    #[test]
    fn the_ground_lighting_memo_follows_geometry_changes() {
        use bevy::ecs::system::RunSystemOnce;
        let lit = GroundLighting {
            area: u32::from_le_bytes(*b"ev01"),
            ..default()
        };
        let mut block = slab_block(&[(0.0, Vec3::Y)]);
        block.tri_lighting = vec![Some(lit); 2];
        let mut world = World::new();
        world.insert_resource(MzbCollisionGeometry::from_block(block));
        world.init_resource::<GroundLightingMemo>();
        let probe = |world: &mut World| {
            world
                .run_system_once(
                    |geometry: Res<MzbCollisionGeometry>, mut memo: ResMut<GroundLightingMemo>| {
                        (
                            memo.lighting_at(&geometry, Vec3::ZERO),
                            memo.lighting_at(&geometry, Vec3::X),
                        )
                    },
                )
                .unwrap()
        };
        assert_eq!(probe(&mut world), (Some(lit), Some(lit)));
        assert_eq!(world.resource::<GroundLightingMemo>().entries.len(), 2);
        assert_eq!(probe(&mut world), (Some(lit), Some(lit)));
        assert_eq!(world.resource::<GroundLightingMemo>().entries.len(), 2);

        world
            .resource_mut::<MzbCollisionGeometry>()
            .clear_block(ZONE_SLOT_MAIN);
        assert_eq!(probe(&mut world), (None, None));
    }

    #[test]
    fn map_number_prefers_the_surface_below_then_looks_up() {
        const LOWER: u8 = 2;
        const UPPER: u8 = 14;
        let mut block = slab_block(&[(0.0, Vec3::Y), (12.0, Vec3::NEG_Y)]);
        block.tri_map_number = vec![LOWER, LOWER, UPPER, UPPER];
        let geom = MzbCollisionGeometry::from_block(block);
        assert_eq!(geom.map_number_at(Vec3::ZERO), LOWER);
        assert_eq!(
            geom.map_number_at(Vec3::Y * 9.0),
            LOWER,
            "9 above the floor"
        );
        assert_eq!(
            geom.map_number_at(Vec3::Y * 10.0),
            UPPER,
            "past the down reach"
        );
        assert_eq!(geom.map_number_at(Vec3::Y * -2.0), LOWER, "the up cast");
        assert_eq!(geom.map_number_at(Vec3::Y * -15.0), 0, "past the up reach");
        assert_eq!(geom.map_number_at(Vec3::Y * 30.0), 0, "nothing in reach");
    }

    #[test]
    fn place_code_reads_the_object_under_the_feet_over_the_longer_segments() {
        let mut block = slab_block(&[(0.0, Vec3::Y), (12.0, Vec3::NEG_Y)]);
        block.tri_place_code = vec![true, true, false, false];
        let geom = MzbCollisionGeometry::from_block(block);
        assert!(geom.place_code_at(Vec3::ZERO));
        assert!(!geom.place_code_at(Vec3::Y * 13.0), "the upper object");
        assert!(
            geom.place_code_at(Vec3::Y * -14.0),
            "the up cast reaches 15"
        );

        let mut block = slab_block(&[(0.0, Vec3::Y)]);
        block.tri_place_code = vec![true, true];
        let geom = MzbCollisionGeometry::from_block(block);
        assert!(
            geom.place_code_at(Vec3::Y * 99.0),
            "the down cast reaches 99.49"
        );
        assert!(!geom.place_code_at(Vec3::Y * 100.0), "nothing in reach");
        assert!(!geom.place_code_at(Vec3::Y * -16.0), "past the up reach");
    }

    #[cfg(test)]
    fn slabs(slabs: &[(f32, Vec3)]) -> MzbCollisionGeometry {
        MzbCollisionGeometry::from_block(slab_block(slabs))
    }

    /// One up-facing slab whose footprint is centred on `centre_xz`, so two
    /// blocks can floor columns that do not overlap.
    pub fn slab_block_at(centre_xz: Vec2, y: f32) -> MzbCollisionBlock {
        let mut block = slab_block(&[(y, Vec3::Y)]);
        for p in &mut block.positions {
            p.x += centre_xz.x;
            p.z += centre_xz.y;
        }
        block
    }

    #[cfg(test)]
    fn two_floors(low: f32, high: f32) -> MzbCollisionGeometry {
        slabs(&[(low, Vec3::Y), (high, Vec3::Y)])
    }

    /// The shell roof stands above the interior floor, so whichever surface is
    /// live is the one `ground_step` lands on — walking into the shop has to put
    /// the player on the room's floor, not on the placeholder that stood there.
    #[test]
    fn an_active_interior_stops_its_shell_colliding_and_gets_it_back_on_leaving() {
        const SHELL: u32 = 328;
        const SHELL_ROOF_Y: f32 = 6.0;
        const INTERIOR_FLOOR_Y: f32 = 2.0;

        let mut block = slab_block(&[(INTERIOR_FLOOR_Y, Vec3::Y), (SHELL_ROOF_Y, Vec3::Y)]);
        block.tri_sub_area = vec![0, 0, SHELL, SHELL];
        let mut geom = MzbCollisionGeometry::from_block(block);

        let ground = |g: &MzbCollisionGeometry| g.ground_nearest(Vec2::ZERO, SHELL_ROOF_Y);
        assert_eq!(
            ground(&geom),
            Some(SHELL_ROOF_Y),
            "outside, the shell is solid"
        );

        geom.set_suppressed(Some(SHELL));
        assert_eq!(
            ground(&geom),
            Some(INTERIOR_FLOOR_Y),
            "inside, the walk passes the shell and lands on the room"
        );

        geom.set_suppressed(None);
        assert_eq!(ground(&geom), Some(SHELL_ROOF_Y), "leaving restores it");
    }

    /// A `0` link is ordinary zone surface (`NO_SUB_AREA_LINK`), so no active
    /// value may ever suppress it.
    #[test]
    fn suppressing_never_matches_ordinary_zone_surface() {
        let mut block = slab_block(&[(1.0, Vec3::Y)]);
        block.tri_sub_area = vec![0, 0];
        let mut geom = MzbCollisionGeometry::from_block(block);

        geom.set_suppressed(Some(0));
        assert_eq!(geom.ground_nearest(Vec2::ZERO, 5.0), Some(1.0));
    }

    /// A block arriving while the player is already inside must come up
    /// suppressed, or a main-zone reload re-solidifies the shell around them.
    #[test]
    fn a_block_landing_during_an_active_interior_inherits_the_suppression() {
        const SHELL: u32 = 328;
        let mut geom = MzbCollisionGeometry::default();
        geom.set_suppressed(Some(SHELL));

        let mut block = slab_block(&[(2.0, Vec3::Y), (6.0, Vec3::Y)]);
        block.tri_sub_area = vec![0, 0, SHELL, SHELL];
        geom.set_block(ZONE_SLOT_MAIN, block);

        assert_eq!(geom.ground_nearest(Vec2::ZERO, 6.0), Some(2.0));
    }

    #[test]
    fn collision_water_keeps_its_parent_transform_without_synthesizing_visual_planes() {
        const OFFSET: Vec3 = Vec3::new(40.0, 7.0, -30.0);
        let (positions, indices) = floor_at(0.0);
        let submeshes = [MzbSubMesh {
            positions: positions.iter().map(|v| v.to_array()).collect(),
            indices: indices.to_vec(),
            tri_terrain: vec![9; 2],
            tri_normal: vec![Vec3::Y.to_array(); 2],
            tri_camera_transparent: vec![false; 2],
            tri_contact_valid: Vec::new(),
            flags: 0,
        }];
        let instances = [MzbInstance {
            submesh_idx: 0,
            bevy_transform: Transform::IDENTITY,
            water_height_bevy: Some(1.0),
            lighting: None,
            sub_area_link: 0,
            contact: None,
        }];
        for offset in [Vec3::ZERO, OFFSET] {
            let geom = LoadedZoneGeom::new(
                u32::MAX,
                vec![MzbSubMesh {
                    positions: submeshes[0].positions.clone(),
                    indices: submeshes[0].indices.clone(),
                    tri_terrain: submeshes[0].tri_terrain.clone(),
                    tri_normal: submeshes[0].tri_normal.clone(),
                    tri_camera_transparent: submeshes[0].tri_camera_transparent.clone(),
                    tri_contact_valid: Vec::new(),
                    flags: submeshes[0].flags,
                }],
                vec![MzbInstance { ..instances[0] }],
                Err(String::new()),
            );
            let mut app = App::new();
            app.add_plugins(bevy::transform::TransformPlugin)
                .init_resource::<Assets<Mesh>>()
                .init_resource::<Assets<StandardMaterial>>()
                .init_resource::<MzbCollisionGeometry>()
                .init_resource::<ZoneAreaMap>()
                .init_resource::<ZoneChunkLightMap>()
                .init_resource::<crate::sub_area_activation::SubAreaActivation>()
                .insert_resource(DrawDistance {
                    zone_geom_mode: ZoneGeomMode::All,
                    ..default()
                })
                .add_message::<kuluu_render_core::snapshot::ToastEvent>()
                .add_message::<crate::dat_mmb::LoadMmbRequest>()
                .add_systems(
                    Update,
                    (
                        move |mut commands: Commands,
                              mut toasts: MessageWriter<
                            kuluu_render_core::snapshot::ToastEvent,
                        >,
                              mut collision: ResMut<MzbCollisionGeometry>,
                              mut areas: ResMut<ZoneAreaMap>,
                              mut lights: ResMut<ZoneChunkLightMap>,
                              mut mmb: MessageWriter<crate::dat_mmb::LoadMmbRequest>,
                              mut activation: ResMut<
                            crate::sub_area_activation::SubAreaActivation,
                        >| {
                            spawn_mzb_overlay(
                                LoadMzbRequest {
                                    file_id: u32::MAX,
                                    chunk_idx: None,
                                    world_pos: offset,
                                    auto_loaded: false,
                                    slot: ZONE_SLOT_MAIN,
                                    active_sub_area: None,
                                },
                                &geom,
                                &mut commands,
                                &mut toasts,
                                &mut collision,
                                &mut areas,
                                &mut lights,
                                &mut mmb,
                                &mut activation,
                            );
                        },
                        build_zone_debug_meshes,
                    )
                        .chain(),
                );
            app.update();
            let expected: Vec<_> = positions.iter().map(|p| *p + offset).collect();
            let geometry = app.world().resource::<MzbCollisionGeometry>();
            assert_eq!(geometry.block(ZONE_SLOT_MAIN).positions, expected);
            assert_eq!(
                geometry.ground_nearest(offset.xz(), offset.y),
                Some(offset.y)
            );
            if offset != Vec3::ZERO {
                assert_eq!(geometry.ground_nearest(Vec2::ZERO, offset.y), None);
            }
            let mut rendered = app
                .world_mut()
                .query_filtered::<(&Mesh3d, &GlobalTransform), With<MzbCollisionMesh>>();
            let (handle, transform) = rendered.single(app.world()).unwrap();
            let mesh = app
                .world()
                .resource::<Assets<Mesh>>()
                .get(&handle.0)
                .unwrap();
            let world_positions: Vec<_> = mesh
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .unwrap()
                .as_float3()
                .unwrap()
                .iter()
                .map(|p| transform.transform_point(Vec3::from_array(*p)))
                .collect();
            assert_eq!(world_positions, expected);
        }
    }

    #[test]
    fn the_layout_view_hides_its_linked_placements() {
        let roof = mzb::LAYOUT_HIDDEN_LINK;
        assert!(placement_suppressed(roof, None, true));
        assert!(!placement_suppressed(roof, None, false));
        assert!(!placement_suppressed(0, None, true));
        assert!(!placement_suppressed(7, None, true));
        assert!(placement_suppressed(7, Some(7), false));
    }

    /// `tri_sub_area` fans out per *placed* triangle like `camera_skip`: one
    /// submesh placed both as a shell and as ordinary surface must suppress
    /// only the shell instance's triangles.
    #[test]
    fn sub_area_link_is_per_placed_triangle() {
        const SHELL: u32 = 328;
        let (positions, indices) = floor_at(0.0);
        let submeshes = vec![MzbSubMesh {
            positions: positions.iter().map(|v| v.to_array()).collect(),
            indices: indices.to_vec(),
            tri_terrain: vec![0; 2],
            tri_normal: vec![[0.0, 1.0, 0.0]; 2],
            tri_camera_transparent: vec![false; 2],
            tri_contact_valid: Vec::new(),
            flags: 0,
        }];
        let instances = vec![
            MzbInstance {
                submesh_idx: 0,
                bevy_transform: Transform::IDENTITY,
                water_height_bevy: None,
                lighting: None,
                sub_area_link: SHELL,
                contact: None,
            },
            MzbInstance {
                submesh_idx: 0,
                bevy_transform: Transform::from_xyz(50.0, 0.0, 0.0),
                water_height_bevy: None,
                lighting: None,
                sub_area_link: 0,
                contact: None,
            },
        ];
        let block = build_collision_geometry(&submeshes, &instances, None);
        assert_eq!(block.tri_sub_area, vec![SHELL, SHELL, 0, 0]);

        let mut geom = MzbCollisionGeometry::from_block(block);
        assert_eq!(geom.camera_triangles().len(), 4);

        geom.set_suppressed(Some(SHELL));
        assert_eq!(
            geom.ground_nearest(Vec2::ZERO, 5.0),
            None,
            "the shell instance stops colliding"
        );
        assert_eq!(
            geom.ground_nearest(Vec2::new(50.0, 0.0), 5.0),
            Some(0.0),
            "the ordinary instance of the same submesh stays solid"
        );
        assert_eq!(
            geom.camera_triangles().len(),
            2,
            "the chase camera must not collide with the invisible shell either"
        );
    }

    /// Two instances of one submesh: `camera_skip` must be per *placed* triangle,
    /// so the submesh's pattern repeats once per instance and stays aligned with
    /// `indices.chunks(3)`.
    #[test]
    fn camera_skip_is_per_placed_triangle() {
        let sub = |flags: u16, transparent: [bool; 2]| MzbSubMesh {
            positions: floor_at(0.0)
                .0
                .to_vec()
                .iter()
                .map(|v| v.to_array())
                .collect(),
            indices: floor_at(0.0).1.to_vec(),
            tri_terrain: vec![0; 2],
            tri_normal: vec![[0.0, 1.0, 0.0]; 2],
            tri_camera_transparent: transparent.to_vec(),
            tri_contact_valid: Vec::new(),
            flags,
        };
        // Submesh 0 is camera-transparent on its second triangle; submesh 1 has
        // the bit set but flags == 0, so the mesh gate must veto it.
        let submeshes = vec![sub(1, [false, true]), sub(0, [true, true])];
        let instances = vec![
            MzbInstance {
                submesh_idx: 0,
                bevy_transform: Transform::IDENTITY,
                water_height_bevy: None,
                lighting: None,
                sub_area_link: 0,
                contact: None,
            },
            MzbInstance {
                submesh_idx: 0,
                bevy_transform: Transform::from_xyz(50.0, 0.0, 0.0),
                water_height_bevy: None,
                lighting: None,
                sub_area_link: 0,
                contact: None,
            },
            MzbInstance {
                submesh_idx: 1,
                bevy_transform: Transform::from_xyz(100.0, 0.0, 0.0),
                water_height_bevy: None,
                lighting: None,
                sub_area_link: 0,
                contact: None,
            },
        ];
        let geom = build_collision_geometry(&submeshes, &instances, None);

        assert_eq!(geom.camera_skip.len(), geom.tri_count());
        assert_eq!(
            geom.camera_skip,
            vec![false, true, false, true, false, false],
            "the submesh pattern repeats per instance, and flags == 0 vetoes"
        );
        assert_eq!(geom.tri_mesh_flags, vec![1, 1, 1, 1, 0, 0]);
        assert_eq!(
            geom.camera_triangles(None).len(),
            geom.tri_count() - 2,
            "camera_triangles drops exactly the skipped ones"
        );
    }

    /// Rounds away the column noise ([`COLUMN_HIT_NOISE`]).
    #[cfg(test)]
    fn remote_floor(geom: &MzbCollisionGeometry, window: RemoteGroundWindow) -> Option<f32> {
        geom.ground_remote(Vec2::ZERO, 0.0, window)
            .map(|y| (y * 1000.0).round() / 1000.0)
    }

    #[test]
    fn ground_remote_prefers_the_highest_floor_up_to_the_start_offset() {
        let geom = two_floors(-10.0, 1.9);
        let window = RemoteGroundWindow::DEFAULT;
        assert_eq!(remote_floor(&geom, window), Some(1.9));
        let geom = two_floors(-0.5, 1.5);
        assert_eq!(
            remote_floor(&geom, window),
            Some(1.5),
            "the nearer lower floor loses to the first hit from the top"
        );
    }

    #[test]
    fn ground_remote_reaches_up_only_when_segment_1_misses() {
        let window = RemoteGroundWindow::DEFAULT;
        let geom = slabs(&[(3.0, Vec3::Y)]);
        assert_eq!(remote_floor(&geom, window), Some(3.0));
        let geom = two_floors(3.0, 9.0);
        assert_eq!(
            remote_floor(&geom, window),
            Some(3.0),
            "segment 2 takes its first hit going up"
        );
        let geom = two_floors(-49.0, 3.0);
        assert_eq!(remote_floor(&geom, window), Some(-49.0));
    }

    #[test]
    fn ground_remote_down_never_reaches_up() {
        let window = RemoteGroundWindow::DEFAULT;
        let down = |geom: &MzbCollisionGeometry| {
            geom.ground_remote_down(Vec2::ZERO, 0.0, window)
                .map(|y| (y * 1000.0).round() / 1000.0)
        };
        assert_eq!(down(&two_floors(-10.0, 1.9)), Some(1.9));
        assert_eq!(down(&two_floors(-49.0, 3.0)), Some(-49.0));
        assert_eq!(down(&slabs(&[(2.5, Vec3::Y)])), None);
        assert_eq!(down(&two_floors(-51.0, 9.0)), None);
    }

    #[test]
    fn ground_remote_keeps_y_when_both_segments_miss() {
        let window = RemoteGroundWindow::DEFAULT;
        let geom = two_floors(-51.0, 13.5);
        assert_eq!(remote_floor(&geom, window), None);
    }

    #[test]
    fn ground_remote_excludes_a_floor_at_the_end_of_a_segment() {
        let window = RemoteGroundWindow::DEFAULT;
        assert_eq!(remote_floor(&slabs(&[(-50.0, Vec3::Y)]), window), None);
        assert_eq!(
            remote_floor(&slabs(&[(-49.99, Vec3::Y)]), window),
            Some(-49.99)
        );
        assert_eq!(remote_floor(&slabs(&[(13.0, Vec3::Y)]), window), None);
    }

    /// The one triangle under the recorded Valkurm Dunes point has this normal
    /// (`docs/remote-actor-grounding-observations.md`).
    #[cfg(test)]
    const DUNES_SLOPE_NORMAL: Vec3 = Vec3::new(-0.100, 0.617, 0.780);

    /// A slab tilted to the plane of `normal`, at `height` over the origin.
    #[cfg(test)]
    fn sloped_slab(height: f32, normal: Vec3) -> MzbCollisionGeometry {
        let mut block = slab_block(&[(height, normal)]);
        for p in &mut block.positions {
            p.y -= (normal.x * p.x + normal.z * p.z) / normal.y;
        }
        MzbCollisionGeometry::from_block(block)
    }

    #[test]
    fn ground_remote_stands_on_a_face_too_steep_to_walk() {
        let geom = sloped_slab(11.29, DUNES_SLOPE_NORMAL);
        let (height, normal) = geom
            .ground_remote_floor(Vec2::ZERO, 11.634, RemoteGroundWindow::DEFAULT)
            .expect("the steep face is a remote floor");
        assert!((height - 11.29).abs() < 1e-3, "{height}");
        assert_eq!(normal, DUNES_SLOPE_NORMAL);
    }

    #[test]
    fn walkable_floor_queries_still_reject_the_steep_face() {
        let geom = sloped_slab(11.29, DUNES_SLOPE_NORMAL);
        let window = RemoteGroundWindow::DEFAULT;
        assert_eq!(
            geom.ground_remote_walkable_floor(Vec2::ZERO, 11.634, window),
            None
        );
        assert_eq!(
            geom.ground_step(Vec2::ZERO, 11.634, MAX_GROUND_STEP_UP),
            None
        );
        assert_eq!(geom.ground_nearest(Vec2::ZERO, 11.634), None);
    }

    #[test]
    fn ground_remote_takes_the_stacked_face_nearest_the_segment_start() {
        let window = RemoteGroundWindow::DEFAULT;
        let geom = slabs(&[(-3.0, Vec3::Y), (1.0, DUNES_SLOPE_NORMAL)]);
        assert_eq!(remote_floor(&geom, window), Some(1.0));
        let geom = slabs(&[(-3.0, DUNES_SLOPE_NORMAL), (1.0, Vec3::Y)]);
        assert_eq!(remote_floor(&geom, window), Some(1.0));
    }

    #[test]
    fn ground_remote_misses_a_steep_face_outside_both_segments() {
        let geom = slabs(&[(-51.0, DUNES_SLOPE_NORMAL), (13.5, DUNES_SLOPE_NORMAL)]);
        assert_eq!(remote_floor(&geom, RemoteGroundWindow::DEFAULT), None);
    }

    #[test]
    fn ground_remote_rejects_a_down_facing_face() {
        let geom = slabs(&[(1.0, Vec3::NEG_Y)]);
        assert_eq!(remote_floor(&geom, RemoteGroundWindow::DEFAULT), None);
    }

    #[test]
    fn remote_ground_window_follows_the_zone_table() {
        assert_eq!(
            RemoteGroundWindow::for_zone(None),
            RemoteGroundWindow::DEFAULT
        );
        assert_eq!(
            RemoteGroundWindow::for_zone(Some(234)),
            RemoteGroundWindow::DEFAULT
        );
        assert_eq!(RemoteGroundWindow::for_zone(Some(149)).start_above, 0.5);
        assert_eq!(RemoteGroundWindow::for_zone(Some(188)).down, 4.8);
        let short = RemoteGroundWindow::for_zone(Some(42));
        assert_eq!((short.start_above, short.down), (2.0, 3.0));
        let geom = slabs(&[(-5.0, Vec3::Y)]);
        assert_eq!(geom.ground_remote(Vec2::ZERO, 0.0, short), None);
        assert_eq!(
            geom.ground_remote(Vec2::ZERO, 0.0, RemoteGroundWindow::DEFAULT),
            Some(-5.0)
        );
    }

    #[test]
    fn ground_nearest_is_fixed_point() {
        let geom = two_floors(0.0, 4.0);
        let g = geom.ground_nearest(Vec2::ZERO, 0.0).unwrap();
        assert_eq!(g, 0.0, "a grounded entity's nearest floor is its own floor");
        assert_eq!(
            geom.ground_nearest(Vec2::ZERO, g).unwrap(),
            g,
            "re-running on the result is stable (no per-frame oscillation)"
        );
    }

    #[test]
    fn ground_nearest_picks_own_level_not_floor_above() {
        let geom = two_floors(0.0, 4.0);
        assert_eq!(
            geom.ground_nearest(Vec2::ZERO, 4.3).unwrap(),
            4.0,
            "standing on the upper floor stays on it, not snapped down"
        );
        assert_eq!(
            geom.ground_nearest(Vec2::ZERO, 0.3).unwrap(),
            0.0,
            "near the lower floor stays low, not pulled up to the floor above"
        );
    }

    #[test]
    fn ground_nearest_ignores_ceilings() {
        // The Lower Jeuno shape that stranded the player on a roof (kuluu-0nnl):
        // street at 1.0, and the slab roofing the walkway below presenting its
        // underside at 6.44 and its walkable top at 7.01.
        let geom = slabs(&[
            (1.0, Vec3::Y),
            (6.44, Vec3::NEG_Y),
            (7.01, Vec3::Y),
            (9.2, Vec3::NEG_Y),
        ]);
        let at = |ref_y| geom.ground_nearest(Vec2::ZERO, ref_y).expect("a floor");
        assert!(
            (at(1.0) - 1.0).abs() < 1e-3,
            "standing on the street stays on the street, got {}",
            at(1.0)
        );
        assert!(
            (at(6.0) - 7.01).abs() < 1e-3,
            "a ceiling underside is not a landing surface; the slab's top is, got {}",
            at(6.0)
        );
    }

    #[test]
    fn ground_nearest_rejects_a_ceiling_only_column() {
        let geom = slabs(&[(6.44, Vec3::NEG_Y)]);
        assert_eq!(
            geom.ground_nearest(Vec2::ZERO, 1.0),
            None,
            "a column holding only a ceiling grounds nowhere, rather than snapping up to it"
        );
    }

    #[test]
    fn ground_step_refuses_an_out_of_reach_floor() {
        // Lower Jeuno step 42: the street tile is missing from this column, and
        // the only up-facing floor is the roof 6.1 above. Unbounded, that was a
        // single snap onto the roof (kuluu-0nnl).
        let geom = slabs(&[(7.13, Vec3::Y)]);
        assert_eq!(
            geom.ground_step(Vec2::ZERO, 1.0, MAX_GROUND_STEP_UP),
            None,
            "a floor beyond step-up range is not a landing surface"
        );
        assert!(
            geom.ground_nearest(Vec2::ZERO, 1.0).is_some(),
            "…while unbounded nearest-floor still finds it, which is the old bug"
        );
    }

    #[test]
    fn ground_step_climbs_a_stair_and_falls_freely() {
        // Walking onto the next tread: this column holds only the higher step.
        let tread = slabs(&[(0.4, Vec3::Y)]);
        let up = tread.ground_step(Vec2::ZERO, 0.0, MAX_GROUND_STEP_UP);
        assert!(
            up.is_some_and(|y| (y - 0.4).abs() < 1e-3),
            "a stair riser inside the bound still climbs, got {up:?}"
        );

        let geom = slabs(&[(0.4, Vec3::Y), (12.0, Vec3::Y)]);
        let down = geom.ground_step(Vec2::ZERO, 12.0, MAX_GROUND_STEP_UP);
        assert!(
            down.is_some_and(|y| (y - 12.0).abs() < 1e-3),
            "standing on the top floor is a fixed point, got {down:?}"
        );
        // Off the ledge: the upper floor is gone from this column, leaving a
        // drop of 11.6 — far past the step-up bound, which must not clamp it.
        let below = slabs(&[(0.4, Vec3::Y)]);
        let fall = below.ground_step(Vec2::ZERO, 12.0, MAX_GROUND_STEP_UP);
        assert!(
            fall.is_some_and(|y| (y - 0.4).abs() < 1e-3),
            "descent is unbounded — walking off a ledge falls, got {fall:?}"
        );
    }

    /// The West Ronfaure riverbed column (zone 100, ffxi x=-390.20 y=-437.21)
    /// reduced to its one floor: a self seed of wire z=0 puts the player 9.28
    /// under the world, where `ground_step` refuses forever (kuluu-mo4q).
    #[test]
    fn ground_or_recover_lifts_a_player_under_the_world() {
        let geom = slabs(&[(9.279, Vec3::Y)]);
        assert_eq!(
            geom.ground_step(Vec2::ZERO, 0.0, MAX_GROUND_STEP_UP),
            None,
            "the wedge: the only floor is past the step-up bound"
        );
        let recovered = geom.ground_or_recover(Vec2::ZERO, 0.0, MAX_GROUND_STEP_UP);
        assert!(
            recovered.is_some_and(|y| (y - 9.279).abs() < 1e-3),
            "under the world, recovery snaps to the real floor, got {recovered:?}"
        );
    }

    #[test]
    fn ground_or_recover_wire_z_matches_the_bevy_flip() {
        let geom = slabs(&[(9.279, Vec3::Y)]);
        let z = geom.ground_or_recover_wire_z(0.0, 0.0, 0.0);
        assert!(
            z.is_some_and(|z| (z + 9.279).abs() < 1e-3),
            "wire z is the negated bevy floor height, got {z:?}"
        );
    }

    /// The kuluu-0nnl pin: recovery must be inert whenever any floor is within
    /// step-up reach, or a hole in the street relaunches the player onto a roof.
    #[test]
    fn ground_or_recover_does_not_reach_a_roof_from_a_floor() {
        let geom = two_floors(0.4, 7.13);
        let grounded = geom.ground_or_recover(Vec2::ZERO, 0.0, MAX_GROUND_STEP_UP);
        assert!(
            grounded.is_some_and(|y| (y - 0.4).abs() < 1e-3),
            "the reachable floor wins over the roof, got {grounded:?}"
        );
    }

    #[test]
    fn ground_or_recover_holds_height_without_any_floor() {
        let geom = slabs(&[(6.44, Vec3::NEG_Y)]);
        assert_eq!(
            geom.ground_or_recover(Vec2::ZERO, 0.0, MAX_GROUND_STEP_UP),
            None,
            "a ceiling-only column grounds nowhere, so the caller keeps its height"
        );
    }

    #[test]
    fn ground_or_recover_still_falls_off_a_ledge() {
        let geom = slabs(&[(0.4, Vec3::Y)]);
        let fall = geom.ground_or_recover(Vec2::ZERO, 12.0, MAX_GROUND_STEP_UP);
        assert!(
            fall.is_some_and(|y| (y - 0.4).abs() < 1e-3),
            "recovery must not clamp the unbounded drop side, got {fall:?}"
        );
    }

    #[test]
    fn a_placed_seed_selects_the_nearest_floor_above_the_step_band() {
        let geom = two_floors(-20.0, -3.6);
        assert!((geom.ground_seed_wire_z(0.0, 0.0, 7.5).unwrap() - 3.6).abs() < 1e-3);
    }

    #[test]
    fn a_placed_seed_falls_past_a_nearer_surface_above_it_to_the_floor_below() {
        // Dock 4 above the seed, seabed 6 below: the seed falls to the seabed.
        let geom = two_floors(-6.0, 4.0);
        assert!((geom.ground_seed_wire_z(0.0, 0.0, 0.0).unwrap() - 6.0).abs() < 1e-3);
        // A seed on the dock stays on it.
        assert!((geom.ground_seed_wire_z(0.0, 0.0, -4.0).unwrap() + 4.0).abs() < 1e-3);
        // A seed 3 above the seabed lands on the seabed, not the dock 7 above.
        assert!((geom.ground_seed_wire_z(0.0, 0.0, 3.0).unwrap() - 6.0).abs() < 1e-3);
        // A seabed past the fall reach loses to the nearer surface above.
        let far = two_floors(-16.0, 4.0);
        assert!((far.ground_seed_wire_z(0.0, 0.0, 0.0).unwrap() + 4.0).abs() < 1e-3);
    }

    /// Whitegate's Silver Sea dock, floors at wire z 1.289 and 3.363.
    #[test]
    fn a_placed_seed_takes_a_floor_that_its_body_touches() {
        let geom = two_floors(-3.363, -1.289);
        for (sent, floor) in [(1.5, 1.289), (2.0, 1.289), (2.075, 1.289), (2.1, 3.363)] {
            let placed = geom.ground_seed_wire_z(0.0, 0.0, sent).unwrap();
            assert!((placed - floor).abs() < 1e-3, "{sent}: {placed}");
        }
    }

    #[test]
    fn a_placed_seed_over_only_a_far_floor_is_floorless() {
        let far = slabs(&[(-70.0, Vec3::Y)]);
        assert_eq!(
            far.ground_seed_resolution(0.0, 0.0, 0.0),
            SeedResolution::Floorless
        );
        let high_plateau = slabs(&[(62.5, Vec3::Y)]);
        assert_eq!(
            high_plateau.ground_seed_resolution(0.0, 0.0, 0.0),
            SeedResolution::Floorless
        );
        let near_above = two_floors(-70.0, 4.0);
        assert!(matches!(
            near_above.ground_seed_resolution(0.0, 0.0, 0.0),
            SeedResolution::Floor(_)
        ));
        let reachable = slabs(&[(-5.0, Vec3::Y)]);
        assert!(matches!(
            reachable.ground_seed_resolution(0.0, 0.0, 0.0),
            SeedResolution::Floor(_)
        ));
    }

    #[test]
    fn a_placed_seed_snaps_to_a_floor_64_7_below_and_holds_over_one_65_below() {
        let snap = slabs(&[(-64.7, Vec3::Y)]);
        assert!(matches!(
            snap.ground_seed_resolution(0.0, 0.0, 0.0),
            SeedResolution::Floor(_)
        ));
        // A surface above still beats a floor in the far band.
        let both = two_floors(-12.5, 3.9);
        assert!((both.ground_seed_wire_z(0.0, 0.0, 0.0).unwrap() + 3.9).abs() < 1e-3);
        let hold = slabs(&[(-65.0, Vec3::Y)]);
        assert_eq!(
            hold.ground_seed_resolution(0.0, 0.0, 0.0),
            SeedResolution::Floorless
        );
    }

    #[test]
    fn a_placed_seed_snaps_up_to_a_floor_14_4_above_and_holds_under_one_14_5_above() {
        let snap = slabs(&[(14.4, Vec3::Y)]);
        assert!((snap.ground_seed_wire_z(0.0, 0.0, 0.0).unwrap() + 14.4).abs() < 1e-3);
        let hold = slabs(&[(14.5, Vec3::Y)]);
        assert_eq!(
            hold.ground_seed_resolution(0.0, 0.0, 0.0),
            SeedResolution::Floorless
        );
    }

    #[test]
    fn a_placed_seed_keeps_its_level_under_an_overhang() {
        let geom = two_floors(8.0, 15.9);
        assert!((geom.ground_seed_wire_z(0.0, 0.0, -15.8).unwrap() + 15.9).abs() < 1e-3);
    }

    #[test]
    fn a_placed_seed_accepts_steep_support_without_changing_walkable_floors() {
        let geom = slabs(&[(-3.39, Vec3::new(0.7, 0.68, 0.2).normalize())]);
        assert!(geom
            .ground_step(Vec2::ZERO, -7.5, MAX_GROUND_STEP_UP)
            .is_none());
        assert!((geom.ground_seed_wire_z(0.0, 0.0, 7.5).unwrap() - 3.39).abs() < 1e-3);
    }

    #[test]
    fn a_placed_seed_without_an_upward_surface_stays_unresolved() {
        let geom = slabs(&[(6.44, Vec3::NEG_Y)]);
        assert_eq!(geom.ground_seed_wire_z(0.0, 0.0, 0.0), None);
    }

    #[test]
    fn ground_nearest_grounds_entity_below_floor() {
        let geom = two_floors(0.0, 4.0);
        assert_eq!(
            geom.ground_nearest(Vec2::ZERO, -50.0).unwrap(),
            0.0,
            "a pathing entity sent a flat reference Y far below ground still snaps up"
        );
    }

    /// The measured shape of the problem: over the shipped town zones 15-271
    /// one-yalm columns per interior are floored by the parent block and not by
    /// the interior, and those columns are the doorway approach. Replacing the
    /// block instead of folding the two would drop the player through it.
    #[cfg(test)]
    const DOORWAY_COLUMN: Vec2 = Vec2::new(0.0, 0.0);
    #[cfg(test)]
    const INTERIOR_COLUMN: Vec2 = Vec2::new(40.0, 0.0);
    #[cfg(test)]
    const PARENT_FLOOR_Y: f32 = 1.0;
    #[cfg(test)]
    const INTERIOR_FLOOR_Y: f32 = 3.0;

    #[cfg(test)]
    fn town_and_interior() -> MzbCollisionGeometry {
        let mut geom =
            MzbCollisionGeometry::from_block(slab_block_at(DOORWAY_COLUMN, PARENT_FLOOR_Y));
        geom.set_block(
            ZONE_SLOT_SUB_AREA,
            slab_block_at(INTERIOR_COLUMN, INTERIOR_FLOOR_Y),
        );
        geom
    }

    #[test]
    fn both_blocks_floor_their_own_columns_through_one_query() {
        let geom = town_and_interior();
        assert_eq!(
            geom.ground_step(DOORWAY_COLUMN, PARENT_FLOOR_Y, MAX_GROUND_STEP_UP),
            Some(PARENT_FLOOR_Y),
            "the doorway approach is floored by the parent block alone"
        );
        assert_eq!(
            geom.ground_step(INTERIOR_COLUMN, INTERIOR_FLOOR_Y, MAX_GROUND_STEP_UP),
            Some(INTERIOR_FLOOR_Y),
            "the interior is floored by the sub-area block alone"
        );
    }

    #[test]
    fn an_ambiguous_column_stands_on_the_interior_floor() {
        let mut geom = MzbCollisionGeometry::from_block(slab_block_at(
            INTERIOR_COLUMN,
            INTERIOR_FLOOR_Y - MAX_GROUND_STEP_UP / 2.0,
        ));
        geom.set_block(
            ZONE_SLOT_SUB_AREA,
            slab_block_at(INTERIOR_COLUMN, INTERIOR_FLOOR_Y),
        );
        assert_eq!(
            geom.ground_step(INTERIOR_COLUMN, INTERIOR_FLOOR_Y, MAX_GROUND_STEP_UP),
            Some(INTERIOR_FLOOR_Y),
            "where both blocks floor the column the player stands in the interior"
        );
    }

    #[test]
    fn outside_the_step_window_the_nearest_floor_still_wins() {
        let far_below = INTERIOR_FLOOR_Y - 10.0 * MAX_GROUND_STEP_UP;
        let mut geom =
            MzbCollisionGeometry::from_block(slab_block_at(INTERIOR_COLUMN, INTERIOR_FLOOR_Y));
        geom.set_block(
            ZONE_SLOT_SUB_AREA,
            slab_block_at(INTERIOR_COLUMN, far_below),
        );
        assert_eq!(
            geom.ground_step(INTERIOR_COLUMN, INTERIOR_FLOOR_Y, MAX_GROUND_STEP_UP),
            Some(INTERIOR_FLOOR_Y),
            "the slot preference is confined to the step-up window"
        );
    }

    #[test]
    fn terrain_and_water_read_the_block_that_owns_the_nearest_floor() {
        let mut geom = town_and_interior();
        const DEEP_WATER_NIBBLE: u8 = 9;
        assert_eq!(
            mzb::TerrainType::from_nibble(DEEP_WATER_NIBBLE),
            Some(mzb::TerrainType::DeepWater)
        );
        let interior = Arc::make_mut(&mut geom.slots[ZONE_SLOT_SUB_AREA as usize]);
        interior.tri_terrain = vec![DEEP_WATER_NIBBLE; interior.tri_count()];

        assert_eq!(
            geom.terrain_nearest(INTERIOR_COLUMN, INTERIOR_FLOOR_Y),
            Some(mzb::TerrainType::DeepWater),
            "the nibble comes from the block whose floor the query picked"
        );
        assert!(
            geom.water_below(INTERIOR_COLUMN, INTERIOR_FLOOR_Y, MAX_GROUND_STEP_UP),
            "water in either block answers the one global probe"
        );
        assert!(
            !geom.water_below(DOORWAY_COLUMN, PARENT_FLOOR_Y, MAX_GROUND_STEP_UP),
            "the parent block's untagged floor is not water"
        );
    }

    #[test]
    fn camera_triangles_and_tri_count_span_every_loaded_block() {
        let geom = town_and_interior();
        assert_eq!(geom.tri_count(), 4);
        assert_eq!(geom.camera_triangles().len(), 4);
    }

    /// Only the main block answers "which zone is loaded": an interior is a
    /// block within the zone, and letting it answer would make the auto-loader
    /// think the player had zoned.
    #[test]
    fn the_interior_block_does_not_claim_to_be_the_zone() {
        let mut geom = town_and_interior();
        Arc::make_mut(&mut geom.slots[ZONE_SLOT_SUB_AREA as usize]).source_file_id = Some(554);
        assert_eq!(geom.source_file_id(), None);
    }
}

#[cfg(test)]
mod lod_tests {
    use super::*;

    fn thresholds(near: f32, mid: f32, far: f32) -> mzb::MmbLodThresholds {
        mzb::MmbPlacement {
            id: [0u8; 16],
            trans: [0.0; 3],
            rot: [0.0; 3],
            scale: [1.0; 3],
            block_id: 0,
            lod_near: near,
            lod_mid: mid,
            lod_far: far,
            special_effects: 0,
            area_resource_id: 0,
            sub_area_link: 0,
            light_references: [0; 4],
        }
        .lod_thresholds()
    }

    const ALL_BANDS: u8 = mzb::MmbLodLevel::High.mask()
        | mzb::MmbLodLevel::Medium.mask()
        | mzb::MmbLodLevel::Low.mask();

    fn lod(level: mzb::MmbLodLevel, uses_lod_rendering: bool) -> ZoneMeshLod {
        ZoneMeshLod {
            thresholds: thresholds(10.0, 100.0, 1000.0),
            level_mask: level.mask(),
            uses_lod_rendering,
            placement: [0; 16],
            placement_index: 0,
            high_box: None,
        }
    }

    /// No zone draw-distance cull at all, at retail's multiplier, so only the
    /// band logic under test decides.
    const FAR_ZONE: ZoneChunkCull = ZoneChunkCull {
        draw_distance_sq: f32::INFINITY,
        draw_scale: mzb::RETAIL_DRAW_DISTANCE_SCALE,
    };

    #[test]
    fn launcher_and_game_cameras_each_select_one_zone_lod() {
        for launcher in [true, false] {
            let mut app = App::new();
            app.init_resource::<crate::sub_area_activation::SubAreaActivation>()
                .init_resource::<crate::graphics::GraphicsSettings>()
                .insert_resource(DrawDistance {
                    world: 1000.0,
                    ..default()
                })
                .init_resource::<ActiveZoneVisibility>()
                .add_systems(Update, select_zone_mmb_lod);
            let camera = app.world_mut().spawn(GlobalTransform::IDENTITY).id();
            if launcher {
                app.world_mut()
                    .entity_mut(camera)
                    .insert(kuluu_render_core::view_camera::ZoneViewCamera);
            } else {
                app.world_mut()
                    .entity_mut(camera)
                    .insert(kuluu_render_core::view_camera::OperatorCamera);
            }
            // An unrelated preview camera must not participate in world LOD selection.
            app.world_mut()
                .spawn((Camera3d::default(), GlobalTransform::IDENTITY));
            let variants = [
                mzb::MmbLodLevel::High,
                mzb::MmbLodLevel::Medium,
                mzb::MmbLodLevel::Low,
            ]
            .map(|level| {
                app.world_mut()
                    .spawn((
                        GlobalTransform::IDENTITY,
                        lod(level, false),
                        Visibility::Inherited,
                    ))
                    .id()
            });
            for (distance, expected) in [(5.0, 0), (50.0, 1), (200.0, 2)] {
                app.world_mut()
                    .entity_mut(camera)
                    .insert(GlobalTransform::from_translation(Vec3::X * distance));
                app.update();
                for (index, entity) in variants.into_iter().enumerate() {
                    assert_eq!(
                        *app.world().get::<Visibility>(entity).unwrap(),
                        if index == expected {
                            Visibility::Inherited
                        } else {
                            Visibility::Hidden
                        },
                        "launcher={launcher}, distance={distance}, variant={index}",
                    );
                }
            }
        }
    }

    #[test]
    fn the_world_pass_draws_only_placements_on_the_list_under_the_camera() {
        let mut app = App::new();
        app.init_resource::<crate::sub_area_activation::SubAreaActivation>()
            .init_resource::<crate::graphics::GraphicsSettings>()
            .init_resource::<ActiveZoneVisibility>()
            .insert_resource(DrawDistance {
                world: 1000.0,
                ..default()
            })
            .insert_resource(super::ground_tests::listed_floors())
            .add_systems(
                Update,
                (update_active_zone_visibility, select_zone_mmb_lod).chain(),
            );
        let camera = app
            .world_mut()
            .spawn((
                GlobalTransform::IDENTITY,
                kuluu_render_core::view_camera::ZoneViewCamera,
            ))
            .id();
        // The player stays on the lower floor throughout.
        app.world_mut().spawn((GlobalTransform::IDENTITY, IsSelf));
        let placements = [1u32, 3].map(|index| {
            let mut lod = lod(mzb::MmbLodLevel::High, false);
            lod.level_mask = ALL_BANDS;
            lod.placement_index = index;
            app.world_mut()
                .spawn((
                    GlobalTransform::IDENTITY,
                    lod,
                    ZoneBlockSlot(ZONE_SLOT_MAIN),
                    Visibility::Inherited,
                ))
                .id()
        });
        let drawn = |app: &App| {
            placements.map(|e| *app.world().get::<Visibility>(e).unwrap() == Visibility::Inherited)
        };

        app.update();
        assert_eq!(drawn(&app), [true, false]);

        app.world_mut()
            .entity_mut(camera)
            .insert(GlobalTransform::from_translation(Vec3::Y * 4.0));
        app.update();
        assert_eq!(drawn(&app), [false, true]);

        app.world_mut()
            .entity_mut(camera)
            .insert(GlobalTransform::from_translation(Vec3::X * 20.0));
        app.update();
        assert_eq!(
            drawn(&app),
            [true, true],
            "no list falls back to every placement"
        );
    }

    #[test]
    fn a_door_leaf_is_drawn_from_a_floor_whose_list_does_not_name_it() {
        let mut app = App::new();
        app.init_resource::<crate::sub_area_activation::SubAreaActivation>()
            .init_resource::<crate::graphics::GraphicsSettings>()
            .init_resource::<ActiveZoneVisibility>()
            .insert_resource(DrawDistance {
                world: 1000.0,
                ..default()
            })
            .insert_resource(super::ground_tests::listed_floors())
            .add_systems(
                Update,
                (update_active_zone_visibility, select_zone_mmb_lod).chain(),
            );
        app.world_mut().spawn((
            GlobalTransform::IDENTITY,
            kuluu_render_core::view_camera::ZoneViewCamera,
        ));
        let mut off_list = lod(mzb::MmbLodLevel::High, false);
        off_list.level_mask = ALL_BANDS;
        off_list.placement_index = 3;
        let leaf = app
            .world_mut()
            .spawn((
                GlobalTransform::IDENTITY,
                off_list,
                ZoneBlockSlot(ZONE_SLOT_MAIN),
                crate::zone_spawn_tags::ZoneDoorLeaf {
                    four_cc: u32::from_le_bytes(*b"_6f9"),
                    subchunk: 0,
                    base_scale: Vec3::ONE,
                    base_rot: Vec3::ZERO,
                    base_trans: Vec3::ZERO,
                    world_offset: Vec3::ZERO,
                },
                Visibility::Hidden,
            ))
            .id();

        app.update();
        assert_eq!(
            *app.world().get::<Visibility>(leaf).unwrap(),
            Visibility::Inherited
        );
    }

    // The three spawned variants of one placement partition the distance line, so
    // exactly one is ever drawn.
    #[test]
    fn exactly_one_variant_is_drawn_at_any_distance() {
        let variants = [
            lod(mzb::MmbLodLevel::High, false),
            lod(mzb::MmbLodLevel::Medium, false),
            lod(mzb::MmbLodLevel::Low, false),
        ];
        for dist in [0.0f32, 9.9, 10.0, 10.1, 99.9, 100.0, 100.1, 5_000.0] {
            let drawn = variants
                .iter()
                .filter(|v| v.is_drawn_at(dist * dist, FAR_ZONE))
                .count();
            assert_eq!(drawn, 1, "distance {dist}");
        }

        assert!(variants[0].is_drawn_at(10.0 * 10.0, FAR_ZONE));
        assert!(variants[1].is_drawn_at(100.0 * 100.0, FAR_ZONE));
        assert!(variants[2].is_drawn_at(100.1 * 100.1, FAR_ZONE));
    }

    // A placement whose bands collapse onto one mesh serves every band.
    #[test]
    fn a_single_mesh_serving_all_bands_is_always_drawn() {
        let all = ZoneMeshLod {
            thresholds: thresholds(10.0, 100.0, 1000.0),
            level_mask: ALL_BANDS,
            uses_lod_rendering: false,
            placement: [0; 16],
            placement_index: 0,
            high_box: None,
        };
        for dist in [0.0f32, 50.0, 500.0, 100_000.0] {
            assert!(all.is_drawn_at(dist * dist, FAR_ZONE));
        }
    }

    // ZoneRenderer.cpp ZoneRenderer::RenderChunk2 — a chunk without the LOD flag is
    // culled by the zone draw distance alone, whatever its authored far.
    #[test]
    fn unflagged_chunks_are_culled_at_the_zone_draw_distance() {
        let plain = ZoneMeshLod {
            thresholds: thresholds(10.0, 100.0, 1000.0),
            level_mask: ALL_BANDS,
            uses_lod_rendering: false,
            placement: [0; 16],
            placement_index: 0,
            high_box: None,
        };
        let cull = ZoneChunkCull {
            draw_distance_sq: 300.0 * 300.0,
            draw_scale: mzb::RETAIL_DRAW_DISTANCE_SCALE,
        };
        assert!(plain.is_drawn_at(299.0 * 299.0, cull));
        assert!(!plain.is_drawn_at(301.0 * 301.0, cull));

        let flagged = ZoneMeshLod {
            uses_lod_rendering: true,
            placement: [0; 16],
            placement_index: 0,
            ..plain
        };
        assert!(flagged.is_drawn_at(301.0 * 301.0, cull));
    }

    /// The Selbina sea from the quay: 40 yalm tiles in rows away from the camera, flagged with a
    /// far distance of 1000 in a zone that draws to 302. Zone coordinates, y down.
    #[test]
    fn a_box_past_the_far_plane_is_hidden_whatever_its_lod_far_distance() {
        let sea = ZoneMeshLod {
            level_mask: ALL_BANDS,
            high_box: Some(ZoneModelBox::from_min_max((
                [-20.0, 0.0, -20.0],
                [20.0, 0.0, 20.0],
            ))),
            ..lod(mzb::MmbLodLevel::High, true)
        };
        let to_bevy = |v: Vec3| Vec3::new(v.x, -v.y, -v.z);
        let tile = |x: f32, z: f32| {
            GlobalTransform::from(placement_bevy_transform(
                Vec3::ONE,
                Vec3::ZERO,
                Vec3::new(x, 1.04, z),
            ))
        };
        let (down, along) = 20.56f32.to_radians().sin_cos();
        let eye = to_bevy(Vec3::new(17.98, -17.26, 64.0));
        let facing = |zone_forward: Vec3| {
            GlobalTransform::from(
                Transform::from_translation(eye).looking_to(to_bevy(zone_forward), Vec3::Y),
            )
        };
        let seaward = facing(Vec3::new(0.0, down, -along));
        let limit = |distance: f32| ZoneChunkCull {
            draw_distance_sq: distance * distance,
            draw_scale: mzb::RETAIL_DRAW_DISTANCE_SCALE,
        };
        let drawn = |x, z, distance| sea.is_drawn_from(&tile(x, z), &seaward, limit(distance));

        assert!(drawn(20.0, -260.0, 302.0));
        for z in [-300.0, -340.0, -380.0] {
            assert!(!drawn(20.0, z, 302.0), "row {z}");
        }
        assert!(drawn(300.0, -260.0, 302.0), "430 away, but 291 deep");
        assert!(drawn(20.0, -380.0, 604.0));

        let sideways = facing(Vec3::X);
        assert!(
            sea.is_drawn_from(&tile(20.0, -300.0), &sideways, limit(302.0)),
            "depth follows the camera's heading"
        );

        let boxless = ZoneMeshLod {
            high_box: None,
            ..sea
        };
        assert!(boxless.is_drawn_from(&tile(20.0, -300.0), &seaward, limit(302.0)));
        let unflagged = ZoneMeshLod {
            uses_lod_rendering: false,
            ..sea
        };
        assert!(!unflagged.is_drawn_from(&tile(300.0, -260.0), &seaward, limit(302.0)));
    }

    // ZoneRenderer.cpp ZoneRenderer::RenderChunk2 — the far cull only applies to chunks that opted
    // into LOD rendering, and it outranks the band pick.
    #[test]
    fn the_far_cull_applies_only_to_lod_flagged_chunks() {
        // (10, 100, 40): retail authors far *inside* mid, so the low mesh's own
        // band starts past a cull that has already removed the chunk.
        let mut prop = lod(mzb::MmbLodLevel::Low, true);
        prop.thresholds = thresholds(10.0, 100.0, 40.0);
        prop.level_mask = ALL_BANDS;
        assert!(prop.is_drawn_at(39.0 * 39.0, FAR_ZONE));
        assert!(!prop.is_drawn_at(41.0 * 41.0, FAR_ZONE));

        prop.uses_lod_rendering = false;
        assert!(prop.is_drawn_at(41.0 * 41.0, FAR_ZONE));
    }

    // XiZone.cpp XiZone::GetDrawDistance — authored distance times the multiplier,
    // never below MinimumDrawDistance, and the no-environment fallback scales too.
    #[test]
    fn clipping_plane_positions_step_both_scales_by_two_hundredths() {
        let at = |p| ClippingPlane::from_position(p);
        assert_eq!((at(0).world, at(0).actors), (0.5, 0.5));
        assert!((at(1).world - 0.52).abs() < 1e-6);
        assert!((at(12).world - 0.74).abs() < 1e-6);
        assert!((at(25).world - 1.0).abs() < 1e-6);
        assert_eq!(at(25), ClippingPlane::default());
        // A legacy persisted value above the last position clamps.
        assert_eq!(at(100), at(25));
        for p in 0..25 {
            assert!((at(p + 1).world - at(p).world - 0.02).abs() < 1e-5);
        }
    }

    fn resolve_app(clipping: Option<ClippingPlane>) -> App {
        let mut app = App::new();
        app.init_resource::<crate::weather::ZoneWeather>()
            .init_resource::<crate::graphics::GraphicsSettings>()
            .init_resource::<DrawDistance>()
            .add_systems(Update, resolve_draw_distance);
        if let Some(c) = clipping {
            app.insert_resource(c);
        }
        app.update();
        app
    }

    #[test]
    fn clipping_plane_scales_world_and_actor_distance_through_their_owners() {
        let base = resolve_app(None);
        let base = *base.world().resource::<DrawDistance>();
        let mut app = resolve_app(Some(ClippingPlane::from_position(0)));
        let min = *app.world().resource::<DrawDistance>();
        assert_eq!(
            min.world,
            zone_draw_distance(None, 0.5 * mzb::RETAIL_DRAW_DISTANCE_SCALE)
        );
        assert_eq!(min.mob, min.world);
        assert!(min.world < base.world && min.mob < base.mob);
        // Independent factors move independently.
        app.insert_resource(ClippingPlane {
            world: 1.0,
            actors: 0.5,
        });
        app.update();
        let split = *app.world().resource::<DrawDistance>();
        assert_eq!(split.world, base.world);
        assert_eq!(split.mob, min.mob);
    }

    #[test]
    fn clipping_plane_default_and_omission_keep_the_retail_distance() {
        let omitted = *resolve_app(None).world().resource::<DrawDistance>();
        let full = *resolve_app(Some(ClippingPlane::default()))
            .world()
            .resource::<DrawDistance>();
        assert_eq!(omitted.world, full.world);
        assert_eq!(omitted.mob, full.mob);
        assert_eq!(omitted.world, DrawDistance::default().world);
    }

    #[test]
    fn a_wide_zone_halves_a_lowered_clipping_plane_and_not_the_full_one() {
        let zone = |max_far_clip| ffxi_dat::weather::WeatherRecord {
            max_far_clip,
            ..Default::default()
        };
        let at = |position, distance| {
            ClippingPlane::from_position(position)
                .in_zone(Some(&zone(distance)))
                .world
        };
        assert!((at(12, 1000.0) - 0.37).abs() < 1e-5);
        assert!((at(24, 1000.0) - 0.49).abs() < 1e-5);
        assert_eq!(at(25, 1000.0), 1.0);
        for narrow in [302.0, 500.0] {
            assert_eq!(at(12, narrow), ClippingPlane::from_position(12).world);
        }
        assert_eq!(
            ClippingPlane::from_position(12).in_zone(None),
            ClippingPlane::from_position(12)
        );
    }

    #[test]
    fn clipping_plane_keeps_the_zone_floor() {
        let app = resolve_app(Some(ClippingPlane::from_position(0)));
        let d = app.world().resource::<DrawDistance>();
        assert!(d.world >= RETAIL_MIN_DRAW_DISTANCE && d.mob >= RETAIL_MIN_DRAW_DISTANCE);
    }

    #[test]
    fn zone_draw_distance_scales_the_authored_value_above_the_retail_floor() {
        let rec = ffxi_dat::weather::WeatherRecord {
            max_far_clip: 302.0,
            ..Default::default()
        };
        assert_eq!(
            zone_draw_distance(Some(&rec), mzb::RETAIL_DRAW_DISTANCE_SCALE),
            302.0
        );
        assert_eq!(zone_draw_distance(Some(&rec), 2.0), 604.0);
        assert_eq!(
            zone_draw_distance(Some(&rec), 0.1),
            RETAIL_MIN_DRAW_DISTANCE
        );
        assert_eq!(
            zone_draw_distance(None, 2.0),
            RETAIL_FALLBACK_DRAW_DISTANCE * 2.0
        );
    }
}

#[cfg(test)]
mod area_map_tests {
    use super::*;

    fn area_box(name: &[u8; 4], min: Vec3, max: Vec3) -> ZoneAreaBox {
        ZoneAreaBox {
            area_id: mzb::area_resource_id_from_dir_name(name),
            min,
            max,
        }
    }

    fn map(boxes: Vec<ZoneAreaBox>) -> ZoneAreaMap {
        let mut m = ZoneAreaMap::default();
        m.set_block(ZONE_SLOT_MAIN, boxes, None);
        m
    }

    #[test]
    fn a_point_outside_every_area_is_the_zone_wide_environment() {
        let m = map(vec![area_box(b"ev01", Vec3::ZERO, Vec3::splat(10.0))]);
        assert_eq!(m.area_at(Vec3::new(-1.0, 5.0, 5.0)), None);
        assert_eq!(m.area_at(Vec3::new(5.0, 5.0, 11.0)), None);
        assert_eq!(map(Vec::new()).area_at(Vec3::ZERO), None);
    }

    // The block an actor stands *on* is a slab whose top is their feet, so the
    // Y window has to reach past the bounds in both directions — the alternative
    // is an interior whose floor never claims the player standing on it.
    #[test]
    fn feet_resting_on_a_slab_resolve_to_its_area() {
        const SLAB_TOP: f32 = 4.0;
        let m = map(vec![area_box(
            b"ev01",
            Vec3::new(0.0, 3.0, 0.0),
            Vec3::new(10.0, SLAB_TOP, 10.0),
        )]);
        let ev01 = Some(mzb::area_resource_id_from_dir_name(b"ev01"));
        assert_eq!(m.area_at(Vec3::new(5.0, SLAB_TOP, 5.0)), ev01);
        assert_eq!(
            m.area_at(Vec3::new(5.0, SLAB_TOP + AREA_FOOT_SLACK * 0.5, 5.0)),
            ev01
        );
        // A storey up is a different floor, not this one.
        assert_eq!(
            m.area_at(Vec3::new(5.0, SLAB_TOP + AREA_FOOT_SLACK + 1.0, 5.0)),
            None
        );
    }

    #[test]
    fn a_point_inside_one_area_resolves_to_it() {
        let m = map(vec![area_box(b"ev01", Vec3::ZERO, Vec3::splat(10.0))]);
        assert_eq!(
            m.area_at(Vec3::splat(5.0)),
            Some(mzb::area_resource_id_from_dir_name(b"ev01"))
        );
    }

    // A thickness-free sheet is not "more specific" than the room it crosses:
    // the tie-break has to be horizontal or Al'Taieu's zero-volume `ev02` planes
    // outrank every interior they pass through.
    #[test]
    fn a_flat_sheet_does_not_outrank_the_interior_it_crosses() {
        let m = map(vec![
            area_box(b"ev01", Vec3::splat(40.0), Vec3::splat(50.0)),
            area_box(
                b"ev02",
                Vec3::new(-500.0, 45.0, -500.0),
                Vec3::new(500.0, 45.0, 500.0),
            ),
        ]);
        assert_eq!(
            m.area_at(Vec3::splat(45.0)),
            Some(mzb::area_resource_id_from_dir_name(b"ev01"))
        );
    }

    // Areas nest — a room inside a building shell — and retail's per-block answer
    // is the block the actor is actually standing in, so the tighter box wins.
    #[test]
    fn nested_areas_resolve_to_the_innermost() {
        let m = map(vec![
            area_box(b"ev01", Vec3::ZERO, Vec3::splat(100.0)),
            area_box(b"ev02", Vec3::splat(40.0), Vec3::splat(50.0)),
        ]);
        assert_eq!(
            m.area_at(Vec3::splat(45.0)),
            Some(mzb::area_resource_id_from_dir_name(b"ev02"))
        );
        assert_eq!(
            m.area_at(Vec3::splat(60.0)),
            Some(mzb::area_resource_id_from_dir_name(b"ev01"))
        );
    }

    fn light_box(ids: &[&[u8; 4]], min: Vec3, max: Vec3) -> ZoneChunkLightBox {
        let mut lights = [None; mzb::LIGHT_REFERENCE_COUNT];
        for (slot, id) in ids.iter().enumerate() {
            lights[slot] = Some(u32::from_le_bytes(**id));
        }
        ZoneChunkLightBox { min, max, lights }
    }

    fn light_map(boxes: Vec<ZoneChunkLightBox>) -> ZoneChunkLightMap {
        let mut m = ZoneChunkLightMap::default();
        m.set_block(ZONE_SLOT_MAIN, boxes, None);
        m
    }

    #[test]
    fn a_zone_with_no_binding_table_is_not_authored() {
        let m = light_map(Vec::new());
        assert!(!m.is_authored());
        assert_eq!(m.lights_at(Vec3::ZERO), None);
    }

    #[test]
    fn a_point_over_a_chunk_takes_that_chunk_s_authored_lights() {
        let m = light_map(vec![light_box(
            &[b"li12", b"l421"],
            Vec3::ZERO,
            Vec3::splat(10.0),
        )]);
        assert!(m.is_authored());
        assert_eq!(
            m.lights_at(Vec3::splat(5.0)),
            Some([
                Some(u32::from_le_bytes(*b"li12")),
                Some(u32::from_le_bytes(*b"l421")),
                None,
                None
            ])
        );
        assert_eq!(
            m.lights_at(Vec3::new(50.0, 5.0, 5.0)),
            None,
            "off every chunk that binds a light, nothing is bound"
        );
    }

    // Same most-specific-block rule as the area map: the chunk an actor stands on
    // is the tightest one holding them, not the terrain slab underneath it.
    #[test]
    fn overlapping_chunks_bind_the_innermost_lights() {
        let m = light_map(vec![
            light_box(&[b"li12"], Vec3::ZERO, Vec3::splat(100.0)),
            light_box(&[b"lt01"], Vec3::splat(40.0), Vec3::splat(50.0)),
        ]);
        assert_eq!(
            m.lights_at(Vec3::splat(45.0)).unwrap()[0],
            Some(u32::from_le_bytes(*b"lt01"))
        );
        assert_eq!(
            m.lights_at(Vec3::splat(60.0)).unwrap()[0],
            Some(u32::from_le_bytes(*b"li12"))
        );
    }
}

/// The two slot-plumbing invariants a doorway crossing depends on and that
/// nothing else observes directly: the geom cache key and the per-slot
/// "still loading" gate.
#[cfg(test)]
mod zone_block_slot_tests {
    use super::*;

    /// Konschtat Highlands' zone DAT and one of the interiors a town zone
    /// declares; only their distinctness matters here.
    const ZONE_FILE_ID: u32 = 100;
    const SUB_AREA: u32 = 0x1C6;

    const SHELL_VISIBLE: &str = "built with every shell up";
    const SHELL_SUPPRESSED: &str = "built with the interior swapped in";

    fn geom(marker: &str) -> LoadedZoneGeom {
        LoadedZoneGeom::new(0, Vec::new(), Vec::new(), Err(marker.to_string()))
    }

    fn request(file_id: u32, slot: u8, active_sub_area: Option<u32>) -> LoadMzbRequest {
        LoadMzbRequest {
            file_id,
            chunk_idx: None,
            world_pos: Vec3::ZERO,
            auto_loaded: true,
            slot,
            active_sub_area,
        }
    }

    fn marker_of(geom: LoadedZoneGeom) -> String {
        match geom.mmb_spawns {
            Err(marker) => marker,
            Ok(_) => panic!("this fixture carries a marker"),
        }
    }

    /// `LoadedZoneGeom::mmb_spawns` is already latched to the sub-area that was
    /// active when it was built, so a file-id-only key hands a shell-visible
    /// build to a shell-suppressed request and the shop's exterior stays drawn
    /// over its own interior.
    #[test]
    fn the_geom_cache_tells_two_sub_area_states_of_one_file_apart() {
        let open = request(ZONE_FILE_ID, ZONE_SLOT_MAIN, None);
        let inside = request(ZONE_FILE_ID, ZONE_SLOT_MAIN, Some(SUB_AREA));
        assert_ne!(open.cache_key(), inside.cache_key());
        let mut ship = request(ZONE_FILE_ID, ZONE_SLOT_MAIN, None);
        ship.chunk_idx = Some(220);
        assert_ne!(open.cache_key(), ship.cache_key());

        let mut cache = ZoneGeomCache::default();
        cache.insert(open.cache_key(), geom(SHELL_VISIBLE));
        assert!(
            cache.get_and_promote(inside.cache_key()).is_none(),
            "a build made with every shell up cannot serve a suppressed request"
        );

        cache.insert(inside.cache_key(), geom(SHELL_SUPPRESSED));
        assert_eq!(
            marker_of(
                cache
                    .get_and_promote(open.cache_key())
                    .expect("still cached")
            ),
            SHELL_VISIBLE
        );
        assert_eq!(
            marker_of(
                cache
                    .get_and_promote(inside.cache_key())
                    .expect("still cached")
            ),
            SHELL_SUPPRESSED
        );
    }

    /// The zone-overlay fade and the minimap bake both gate on this. Answering
    /// it zone-wide re-raises the loading screen and stalls the bake every time
    /// the player walks into a shop.
    #[test]
    fn an_interior_streaming_in_is_not_a_pending_zone_load() {
        let pool = AsyncComputeTaskPool::get_or_init(bevy::tasks::TaskPool::default);
        let mut in_flight = LoadMzbInFlight::default();
        let req = request(
            sub_area::sub_area_file_id(SUB_AREA),
            ZONE_SLOT_SUB_AREA,
            Some(SUB_AREA),
        );
        in_flight.tasks.insert(
            req.cache_key(),
            (vec![req], pool.spawn(async { geom(SHELL_SUPPRESSED) })),
        );

        assert!(in_flight.pending_in_slot(ZONE_SLOT_SUB_AREA));
        assert!(
            !in_flight.pending_in_slot(ZONE_SLOT_MAIN),
            "the zone itself is loaded; only the interior is outstanding"
        );
    }
}

/// The DAT seam activation stands on, against the shipped zone files: what
/// [`build_zone_mmb_spawns`] hands [`crate::sub_area_activation::SubAreaActivation::install_zone`],
/// and that naming an interior really does gate its shell out of the build.
#[cfg(test)]
mod real_dat_sub_area_tests {
    use super::*;
    use std::collections::BTreeSet;

    /// The recorded Reisenjima pose, looking at the dome: at Clipping Plane 12 the reference
    /// draws the ridge and dome placements to 364 view depth and none from 370; at 25 it
    /// draws past 500.
    #[test]
    fn real_dat_reisenjima_ridge_ends_where_the_reference_ends_it_at_clipping_plane_12() {
        const REISENJIMA_ZONE: u16 = 291;
        const REFERENCE_UNDRAWN_FROM: f32 = 370.0;
        const RADIAL_LIMIT_AT_12: f32 = 608.3;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        AsyncComputeTaskPool::get_or_init(Default::default);
        let file = ffxi_dat::zone_dat::zone_id_to_mzb_file_id(REISENJIMA_ZONE).unwrap();
        let path = root.resolve(file).expect("zone DAT").path_under(&root);
        let sets = ffxi_dat::weather::collect_zone_weather_sets(&fs::read(path).unwrap());
        let record = *sets
            .by_type
            .values()
            .flat_map(|set| set.outdoor.iter())
            .next()
            .expect("the zone authors weather");
        assert_eq!(record.max_far_clip, 1000.0);
        let build = build_zone_mmb_spawns(&root, file, None, None).expect("zone builds");

        let to_bevy = |v: Vec3| Vec3::new(v.x, -v.y, -v.z);
        let camera = GlobalTransform::from(
            Transform::from_translation(to_bevy(Vec3::new(-250.0, -85.0, 430.0)))
                .looking_at(to_bevy(Vec3::new(-550.76, -83.38, 225.58)), Vec3::Y),
        );
        let cull = |position| {
            let factor = ClippingPlane::from_position(position)
                .in_zone(Some(&record))
                .world;
            let far = zone_draw_distance(Some(&record), factor);
            ZoneChunkCull {
                draw_distance_sq: far * far,
                draw_scale: factor,
            }
        };
        // The greatest nearest-box depth and eye distance among the drawn ridge variants.
        let reach = |position| {
            build
                .spawns
                .iter()
                .filter_map(|spawn| {
                    let lod = spawn.lod.as_ref()?;
                    let ridge =
                        lod.placement.starts_with(b"en_ya") || lod.placement.starts_with(b"tama");
                    let chunk = GlobalTransform::from(spawn.bevy_transform);
                    (ridge && lod.is_drawn_from(&chunk, &camera, cull(position))).then(|| {
                        (
                            lod.high_box
                                .map_or(0.0, |b| b.nearest_depth(&chunk, &camera)),
                            chunk.translation().distance(camera.translation()),
                        )
                    })
                })
                .fold((0.0f32, 0.0f32), |a, b| (a.0.max(b.0), a.1.max(b.1)))
        };
        let (depth, distance) = reach(12);
        assert!(depth > 0.0, "the near ridge is drawn");
        assert!(depth <= REFERENCE_UNDRAWN_FROM, "{depth}");
        assert!(distance <= RADIAL_LIMIT_AT_12, "{distance}");
        assert!(reach(25).0 > 500.0, "{:?}", reach(25));
    }

    /// Southern San d'Oria, whose shops and guilds are the canonical interiors.
    const SSANDY_ZONE_DAT: u32 = 330;

    fn build(active_sub_area: Option<u32>) -> Option<ZoneMmbBuild> {
        let root = ffxi_dat::archive::open_test_install()?;
        AsyncComputeTaskPool::get_or_init(Default::default);
        Some(
            build_zone_mmb_spawns(&root, SSANDY_ZONE_DAT, None, active_sub_area)
                .expect("Southern San d'Oria builds"),
        )
    }

    #[test]
    fn real_dat_a_town_zone_hands_the_latch_triggers_shells_and_loadable_ids() {
        let Some(build) = build(None) else {
            return;
        };

        assert!(
            build
                .sub_area_triggers
                .iter()
                .all(ZoneInteraction::is_sub_area_trigger),
            "install_zone builds a latch out of these; a plain zone line in the list \
             would teleport the player into an interior"
        );
        let declared: BTreeSet<u32> = build
            .sub_area_triggers
            .iter()
            .filter_map(ZoneInteraction::sub_area_id)
            .collect();
        assert!(!declared.is_empty(), "a town zone declares interiors");

        assert!(
            build.loadable_sub_areas.windows(2).all(|w| w[0] < w[1]),
            "ascending and deduplicated: SubAreaActivation::is_loadable binary-searches it"
        );
        for id in &build.loadable_sub_areas {
            assert!(
                declared.contains(id),
                "sub-area {id:#x} is loadable but no trigger rect can select it"
            );
            assert!(
                build.sub_area_shells.iter().any(|s| s.id == *id),
                "sub-area {id:#x} has no shell, so nothing tracks it while it is unloaded"
            );
        }
    }

    #[test]
    fn real_dat_activating_an_interior_gates_its_shell_out_of_the_build() {
        let Some(open) = build(None) else {
            return;
        };
        let id = *open
            .loadable_sub_areas
            .first()
            .expect("this install ships at least one Southern San d'Oria interior");
        let inside = build(Some(id)).expect("the install is present");

        assert!(
            inside.spawns.len() < open.spawns.len(),
            "naming {id:#x} must drop its placeholder shell; it is the same build otherwise \
             ({} spawns either way)",
            open.spawns.len()
        );
        assert_eq!(
            inside.sub_area_shells.len(),
            open.sub_area_shells.len(),
            "the shell bounds are measured ahead of the render gate, so the latch keeps \
             the shell of the interior it is standing in"
        );
    }
}

impl MzbCollisionBlock {
    /// Nearest wall-class triangle (authored normal.y < FLOOR_NORMAL_MIN —
    /// retail's 45 degree floor/wall rule) within `r` of `center`, by full
    /// point-to-triangle distance. Suppressed shell triangles are walked past,
    /// same as every collision query. Returns `(dist_sq, normal)` for the
    /// walker sweep's slide re-projection.
    ///
    /// Geometry-side half of the player walker: `point_tri_dist_sq` is its
    /// distance primitive; the sweep that consumes them lives in
    /// kuluu::view_native::walker.
    fn nearest_wall_contact(
        &self,
        center: Vec3,
        r: f32,
        suppressed: Option<u32>,
    ) -> Option<(f32, Vec3)> {
        let r2 = r * r;
        let mut best: Option<(f32, Vec3)> = None;
        let mut test = |tri_id: usize| {
            if self.is_suppressed(tri_id, suppressed) {
                return;
            }
            let normal = match self.tri_normals.get(tri_id) {
                Some(n) => *n,
                None => {
                    let base = tri_id * 3;
                    let v0 = self.positions[self.indices[base] as usize];
                    let v1 = self.positions[self.indices[base + 1] as usize];
                    let v2 = self.positions[self.indices[base + 2] as usize];
                    (v1 - v0).cross(v2 - v0).normalize_or_zero()
                }
            };
            if normal.y >= FLOOR_NORMAL_MIN {
                return;
            }
            let base = tri_id * 3;
            let v0 = self.positions[self.indices[base] as usize];
            let v1 = self.positions[self.indices[base + 1] as usize];
            let v2 = self.positions[self.indices[base + 2] as usize];
            let d2 = point_tri_dist_sq(center, v0, v1, v2);
            if d2 >= r2 {
                return;
            }
            if best.is_none_or(|(bd, _)| d2 < bd) {
                best = Some((d2, normal));
            }
        };
        if self.cell_index.is_empty() {
            for tri_id in 0..self.tri_count() {
                test(tri_id);
            }
            return best;
        }
        let lo = center - Vec3::splat(r);
        let hi = center + Vec3::splat(r);
        let cx0 = (lo.x / MZB_GRID_CELL).floor() as i32;
        let cx1 = (hi.x / MZB_GRID_CELL).floor() as i32;
        let cz0 = (lo.z / MZB_GRID_CELL).floor() as i32;
        let cz1 = (hi.z / MZB_GRID_CELL).floor() as i32;
        for cx in cx0..=cx1 {
            for cz in cz0..=cz1 {
                if let Some(ids) = self.cell_index.get(&(cx, cz)) {
                    for &id in ids {
                        test(id as usize);
                    }
                }
            }
        }
        best
    }
}
/// Squared distance from `p` to triangle (a, b, c) — Ericson,
/// "Real-Time Collision Detection" §1.3.6: vertex regions, edge projections,
/// then the plane interior.
pub fn point_tri_dist_sq(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> f32 {
    let ab = b - a;
    let ac = c - a;
    let ap = p - a;
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return ap.length_squared();
    }
    let bp = p - b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0.0 && d4 <= d3 {
        return bp.length_squared();
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return ((a + ab * v) - p).length_squared();
    }
    let cp = p - c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0.0 && d5 <= d6 {
        return cp.length_squared();
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return ((a + ac * w) - p).length_squared();
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return ((b + (c - b) * w) - p).length_squared();
    }
    let denom = 1.0 / (va + vb + vc);
    let v = vb * denom;
    let w = vc * denom;
    ((a + ab * v + ac * w) - p).length_squared()
}

impl MzbCollisionGeometry {
    /// Nearest wall-class triangle within `r` of `center`, across every loaded
    /// block (parent + active interior): the best of each block's
    /// [`MzbCollisionBlock::nearest_wall_contact`]. The walker sweep queries
    /// its two body spheres through this.
    pub fn nearest_wall_contact(&self, center: Vec3, r: f32) -> Option<(f32, Vec3)> {
        let mut best: Option<(f32, Vec3)> = None;
        for block in &self.slots {
            if let Some(c) = block.nearest_wall_contact(center, r, self.suppressed) {
                if best.is_none_or(|(bd, _)| c.0 < bd) {
                    best = Some(c);
                }
            }
        }
        best
    }

    /// True when any triangle (any face class — a ceiling is usually an
    /// underside) crosses the vertical slab `(lo_y, hi_y]` at `xz`. The walker
    /// uses this as its ceiling hold: a rise that would push the body top into
    /// geometry is rejected for the tick.
    pub fn any_tri_in_column_slab(&self, xz: Vec2, lo_y: f32, hi_y: f32) -> bool {
        let mut found = false;
        self.for_each_hit_in_column(xz, |_, _, hit_y, _| {
            if !found && hit_y > lo_y && hit_y <= hi_y {
                found = true;
            }
        });
        found
    }

    /// Highest up-facing triangle of any steepness crossing `[lo_y, hi_y]` at
    /// `xz`. The walker's landing test reaches for this once its floor-class
    /// search misses: retail's movement sphere collides with every polygon
    /// (research/XIClient/src/XIClient/source/World/Zone/Terrain/CollisionManager.cpp
    /// CollisionManager::KO_CharaCollision), so a fall stops on a bank too
    /// steep to stand on instead of passing through it. Down-facing faces stay
    /// out: the underside of a roof is not a landing surface (kuluu-0nnl).
    pub fn highest_up_facing_hit_in_slab(&self, xz: Vec2, lo_y: f32, hi_y: f32) -> Option<f32> {
        let mut best: Option<f32> = None;
        self.for_each_hit_in_column(xz, |_, _, hit_y, normal| {
            if normal.y > 0.0 && hit_y >= lo_y && hit_y <= hi_y && best.is_none_or(|b| hit_y > b) {
                best = Some(hit_y);
            }
        });
        best
    }
}

#[cfg(test)]
mod cull_tests {
    use super::*;
    use kuluu_snapshot::{Entity, Vec3 as WireVec3};

    fn wire_entity(id: u32, status: u8) -> Entity {
        Entity {
            id,
            act_index: 0,
            kind: EntityKind::Mob,
            name: None,
            pos: WireVec3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            heading: 0,
            hp_pct: Some(100),
            bt_target_id: 0,
            face_target: 0,
            position_update: None,
            name_vis: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            look: None,
            animation: 0,
            animationsub: 0,
            mount: None,
            status,
            char_flags: Default::default(),
            monstrosity: false,
            monster_name: None,
            costume: None,
        }
    }

    /// A server-invisible entity (status INVISIBLE) is hidden by sync_entities_system;
    /// distance-culling must not reset its Visibility back to Inherited every frame, or
    /// the model re-appears. Visible entities keep normal cull behavior.
    ///
    /// The cull distance is RETAIL_FALLBACK_DRAW_DISTANCE / 2: at the default
    /// the out-of-range fixture would sit on the boundary (the cull is a strict
    /// greater-than), so half the default keeps it well out of range; self is
    /// at the origin because the cull needs exactly one IsSelf.
    #[test]
    fn cull_respects_server_invisible_entities() {
        let mut app = App::new();
        // The out-of-range fixture must stay out of range regardless of where
        // the retail fallback default lands.
        const TEST_MOB_CULL_DISTANCE: f32 = RETAIL_FALLBACK_DRAW_DISTANCE / 2.0;
        app.insert_resource(DrawDistance {
            mob: TEST_MOB_CULL_DISTANCE,
            ..Default::default()
        })
        .init_resource::<EntityTable>()
        .add_systems(Update, cull_entities_by_distance);

        app.world_mut().spawn((
            IsSelf,
            GlobalTransform::from(Transform::from_xyz(0.0, 0.0, 0.0)),
        ));

        let invis = app
            .world_mut()
            .spawn((
                WorldEntity {
                    id: 1,
                    act_index: 0,
                    kind: EntityKind::Mob,
                },
                GlobalTransform::from(Transform::from_xyz(5.0, 0.0, 0.0)),
                Visibility::Hidden,
            ))
            .id();
        let vis_in_range = app
            .world_mut()
            .spawn((
                WorldEntity {
                    id: 2,
                    act_index: 0,
                    kind: EntityKind::Mob,
                },
                GlobalTransform::from(Transform::from_xyz(5.0, 0.0, 0.0)),
                Visibility::Hidden,
            ))
            .id();
        let vis_out_of_range = app
            .world_mut()
            .spawn((
                WorldEntity {
                    id: 3,
                    act_index: 0,
                    kind: EntityKind::Mob,
                },
                GlobalTransform::from(Transform::from_xyz(RETAIL_FALLBACK_DRAW_DISTANCE, 0.0, 0.0)),
                Visibility::Inherited,
            ))
            .id();

        let mut table = app.world_mut().resource_mut::<EntityTable>();
        table.upsert(&wire_entity(1, kuluu_snapshot::status_type::INVISIBLE));
        table.upsert(&wire_entity(2, 0));
        table.upsert(&wire_entity(3, 0));

        app.update();

        assert_eq!(
            *app.world().get::<Visibility>(invis).unwrap(),
            Visibility::Hidden,
            "server-invisible entity must stay hidden; cull must not reset it to Inherited"
        );
        assert_eq!(
            *app.world().get::<Visibility>(vis_in_range).unwrap(),
            Visibility::Inherited,
            "in-range visible entity is un-hidden by distance-culling (control)"
        );
        assert_eq!(
            *app.world().get::<Visibility>(vis_out_of_range).unwrap(),
            Visibility::Hidden,
            "out-of-range visible entity is hidden by distance-culling (control)"
        );
    }

    /// Monarch Linn event 15 places its actors in the scene map's coordinates, hundreds of
    /// yalms from the player's zone position: the cull measures from the view camera there.
    #[test]
    fn a_scene_map_culls_actors_from_the_view_camera() {
        let mut app = App::new();
        app.init_resource::<DrawDistance>()
            .init_resource::<EntityTable>()
            .init_resource::<SceneState>()
            .add_systems(Update, cull_entities_by_distance);
        app.world_mut().spawn((
            IsSelf,
            GlobalTransform::from(Transform::from_xyz(12.5, 0.0, 539.6)),
        ));
        app.world_mut().spawn((
            kuluu_render_core::view_camera::ZoneViewCamera,
            GlobalTransform::from(Transform::from_xyz(-60.0, 110.0, 20.0)),
        ));
        let actor = app
            .world_mut()
            .spawn((
                WorldEntity {
                    id: 16904370,
                    act_index: 0xB2,
                    kind: EntityKind::Npc,
                },
                GlobalTransform::from(Transform::from_xyz(-73.2, 132.2, 11.4)),
                Visibility::Inherited,
            ))
            .id();

        app.update();
        assert_eq!(
            app.world().get::<Visibility>(actor),
            Some(&Visibility::Hidden),
            "zone play culls from the player"
        );

        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .event_scene_zone = Some(540);
        app.update();
        assert_eq!(
            app.world().get::<Visibility>(actor),
            Some(&Visibility::Inherited),
            "the scene map culls from the view camera"
        );
    }

    /// Jugner Forest [S] event 200 places the player beside its second scene and stages
    /// Zogbog 424 yalms away, past the zone's 257-yalm draw distance.
    #[test]
    fn the_cull_keeps_an_event_participant_far_from_the_player() {
        const ZOGBOG: u32 = 0x0105_2356;
        const BYSTANDER: u32 = 0x0105_2316;
        let mut app = App::new();
        app.insert_resource(DrawDistance {
            mob: 257.0,
            ..Default::default()
        })
        .init_resource::<EntityTable>()
        .insert_resource(kuluu_render_core::components::DistanceCullExempt(
            [ZOGBOG].into(),
        ))
        .add_systems(Update, cull_entities_by_distance);
        app.world_mut().spawn((
            IsSelf,
            GlobalTransform::from(Transform::from_xyz(-326.0, 0.0, 444.6)),
        ));
        let spawn = |app: &mut App, id| {
            app.world_mut()
                .spawn((
                    WorldEntity {
                        id,
                        act_index: 0,
                        kind: EntityKind::Npc,
                    },
                    GlobalTransform::from(Transform::from_xyz(78.2, 0.0, 316.4)),
                    Visibility::Inherited,
                ))
                .id()
        };
        let participant = spawn(&mut app, ZOGBOG);
        let bystander = spawn(&mut app, BYSTANDER);

        app.update();

        assert_eq!(
            app.world().get::<Visibility>(participant),
            Some(&Visibility::Inherited),
            "a participant draws at any distance from the player"
        );
        assert_eq!(
            app.world().get::<Visibility>(bystander),
            Some(&Visibility::Hidden),
            "another actor keeps the distance cull"
        );
    }

    /// A model hidden by a running cutscene's EVENT_HIDE cue carries the CutsceneHidden marker;
    /// an in-range cull pass must not reset its Visibility back to Inherited, or event 503's
    /// knights re-appear mid-scene. Unmarked entities keep normal cull behavior. Self is at
    /// the origin because the cull needs exactly one IsSelf.
    #[test]
    fn cull_respects_cutscene_hidden_entities() {
        let mut app = App::new();
        app.init_resource::<DrawDistance>()
            .init_resource::<EntityTable>()
            .add_systems(Update, cull_entities_by_distance);

        app.world_mut().spawn((
            IsSelf,
            GlobalTransform::from(Transform::from_xyz(0.0, 0.0, 0.0)),
        ));

        let cs_hidden_in_range = app
            .world_mut()
            .spawn((
                WorldEntity {
                    id: 1,
                    act_index: 0,
                    kind: EntityKind::Pc,
                },
                GlobalTransform::from(Transform::from_xyz(5.0, 0.0, 0.0)),
                kuluu_render_core::components::CutsceneHidden,
                Visibility::Inherited,
            ))
            .id();
        let vis_in_range = app
            .world_mut()
            .spawn((
                WorldEntity {
                    id: 2,
                    act_index: 0,
                    kind: EntityKind::Pc,
                },
                GlobalTransform::from(Transform::from_xyz(5.0, 0.0, 0.0)),
                Visibility::Hidden,
            ))
            .id();

        app.update();

        assert_eq!(
            *app.world().get::<Visibility>(cs_hidden_in_range).unwrap(),
            Visibility::Hidden,
            "cutscene-hidden entity must stay hidden; cull must not reset it to Inherited"
        );
        assert_eq!(
            *app.world().get::<Visibility>(vis_in_range).unwrap(),
            Visibility::Inherited,
            "unmarked in-range entity keeps normal cull behavior (control)"
        );
    }
}

#[cfg(test)]
mod poll_change_detection_tests {
    use super::*;

    #[derive(Resource, Default)]
    struct InFlightChangedProbe(Vec<bool>);

    fn probe(in_flight: Res<LoadMzbInFlight>, mut out: ResMut<InFlightChangedProbe>) {
        out.0.push(in_flight.is_changed());
    }

    #[test]
    fn idle_poll_does_not_tick_in_flight() {
        let mut app = App::new();
        app.init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<StandardMaterial>>()
            .add_message::<kuluu_render_core::snapshot::ToastEvent>()
            .add_message::<crate::dat_mmb::LoadMmbRequest>()
            .init_resource::<DrawDistance>()
            .init_resource::<MzbCollisionGeometry>()
            .init_resource::<ZoneAreaMap>()
            .init_resource::<ZoneChunkLightMap>()
            .init_resource::<LoadMzbInFlight>()
            .init_resource::<ZoneGeomCache>()
            .init_resource::<crate::sub_area_activation::SubAreaActivation>()
            .init_resource::<InFlightChangedProbe>()
            .add_systems(Update, (poll_load_mzb_tasks, probe).chain());
        app.update();
        app.update();
        assert_eq!(
            app.world().resource::<InFlightChangedProbe>().0,
            vec![true, false],
            "first frame observes the insertion; an idle poll must not re-tick"
        );
    }
}

#[cfg(test)]
mod terrain_contact_metadata_tests {
    use super::ground_tests::{probe_floor, slab_block};
    use super::*;

    #[test]
    fn authored_contact_inputs_do_not_replace_existing_grounding_inputs() {
        let sub = MzbSubMesh {
            positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
            indices: vec![0, 1, 2],
            tri_terrain: vec![0],
            tri_normal: vec![[0.0, 1.0, 0.0]],
            tri_camera_transparent: vec![false],
            tri_contact_valid: Vec::new(),
            flags: 0,
        };
        let mut authored_transform = Mat4::IDENTITY;
        authored_transform.z_axis.x = 0.25;
        authored_transform.w_axis.x = 3.0;
        let instance = MzbInstance {
            submesh_idx: 0,
            bevy_transform: Transform::IDENTITY,
            water_height_bevy: None,
            lighting: None,
            sub_area_link: 0,
            contact: Some(TerrainContactPlacement {
                source_order_supported: true,
                world_transform: authored_transform,
                normal_transform: Mat3::from_diagonal(Vec3::new(2.0, 3.0, 4.0)),
                reverse_winding: true,
                deferred: true,
                object_index: Some(17),
                source_cell: (8, 9),
                vertical_bounds: [-1.0, 1.0],
                grid: TerrainContactGrid {
                    width: 32,
                    depth: 32,
                    extended: false,
                },
                map_number: 0,
                place_code: false,
            }),
        };
        let block = build_collision_geometry(&[sub], &[instance], None);
        assert_eq!(block.indices, vec![0, 1, 2]);
        assert_eq!(block.tri_normals, vec![Vec3::Y]);
        let contact = block.tri_contacts[0].unwrap();
        assert_eq!(
            contact.vertices,
            [Vec3::X * 3.0, Vec3::X * 4.0, Vec3::new(3.25, 0.0, 1.0)]
        );
        assert_eq!(contact.normal, Vec3::Y * 3.0);
        assert!(contact.reverse_winding);
        assert!(contact.deferred);
        assert_eq!(contact.object_index, Some(17));
        assert_eq!(contact.source_cell, (8, 9));
        let mut geometry = MzbCollisionGeometry::from_block(block);
        assert_eq!(geometry.ground_nearest(Vec2::splat(0.2), 0.0), Some(0.0));
        let center = Vec3::new(-32.0, 0.5, 28.0);
        assert!(geometry
            .terrain_contact_candidates(center, center)
            .is_some());
        Arc::make_mut(&mut geometry.slots[0]).tri_contacts[0]
            .as_mut()
            .unwrap()
            .source_order_supported = false;
        assert!(geometry
            .terrain_contact_candidates(center, center)
            .is_none());
        assert_eq!(geometry.ground_nearest(Vec2::splat(0.2), 0.0), Some(0.0));
    }

    /// One flat face in contact cell `cell` of a square grid `width` cells wide.
    fn cell_floor(width: u16, extended: bool, cell: (u16, u16)) -> MzbCollisionBlock {
        let mut block = slab_block(&[(0.0, Vec3::Y)]);
        block.tri_contacts = (0..2)
            .map(|triangle| {
                Some(TerrainContactFace {
                    source_order_supported: true,
                    vertices: [Vec3::ZERO; 3],
                    normal: Vec3::Y,
                    valid: triangle == 0,
                    reverse_winding: false,
                    deferred: false,
                    object_index: Some(u32::from(width)),
                    source_cell: cell,
                    vertical_bounds: [-1.0, 1.0],
                })
            })
            .collect();
        block.contact_grid = Some(TerrainContactGrid {
            width,
            depth: width,
            extended,
        });
        block.contact_cells = [(cell, vec![0, 1])].into_iter().collect();
        block
    }

    #[test]
    fn a_source_cell_gives_the_objects_each_block_lists_in_it() {
        let mut geometry = MzbCollisionGeometry::from_block(cell_floor(32, false, (15, 15)));
        geometry.set_block(ZONE_SLOT_SUB_AREA, cell_floor(16, false, (7, 7)));
        let listed = |cell| {
            let mut count = 0;
            geometry.for_each_triangle_in_cell(cell, |_, _, _| count += 1);
            count
        };
        assert_eq!(listed((15, 15)), 4);
        assert_eq!(listed((16, 15)), 0);
        let grid = geometry.source_grid().expect("both blocks have a grid");
        assert_eq!(grid.window(0.0, 0.0, 1), [15..=17, 15..=17]);
        assert_eq!(grid.window(1000.0, 0.0, 1), [31..=31, 15..=17]);
    }

    #[test]
    fn linked_sections_come_between_a_cells_main_and_interior_faces() {
        let mut geometry = MzbCollisionGeometry::from_block(cell_floor(32, false, (15, 15)));
        // Interior cell (7, 7) of a 16-cell grid is main cell (15, 15).
        geometry.set_block(ZONE_SLOT_SUB_AREA, cell_floor(16, false, (7, 7)));
        let order = geometry
            .terrain_contact_candidates_linked(
                Vec3::ZERO,
                Vec3::ZERO,
                |face| face.object_index,
                |_, cell, faces| {
                    if cell == (15, 15) || cell == (16, 15) {
                        faces.push(None);
                    }
                },
            )
            .unwrap();
        assert_eq!(order, vec![Some(32), None, Some(16), None]);
    }

    #[test]
    fn a_wider_interior_grid_is_read_about_the_shared_centre() {
        let mut geometry = MzbCollisionGeometry::from_block(cell_floor(32, false, (15, 15)));
        // Main cell (15, 15) of a 32-cell grid is cell (23, 23) of a 48-cell interior grid.
        geometry.set_block(ZONE_SLOT_SUB_AREA, cell_floor(48, false, (23, 23)));
        let order = geometry
            .terrain_contact_candidates_linked(
                Vec3::ZERO,
                Vec3::ZERO,
                |face| face.object_index,
                |_, _, _| {},
            )
            .unwrap();
        assert_eq!(order, vec![Some(32), Some(48)]);
    }

    /// The 5 by 5 window of the extended flag is from static reading; it was not observed live.
    #[test]
    fn an_extended_grid_visits_five_by_five_cells_from_static_reading() {
        let geometry = MzbCollisionGeometry::from_block(cell_floor(32, true, (18, 14)));
        let mut cells = Vec::new();
        let faces = geometry
            .terrain_contact_candidates_linked(
                Vec3::ZERO,
                Vec3::ZERO,
                |face| face.object_index,
                |_, cell, _| cells.push(cell),
            )
            .unwrap();
        assert_eq!(faces, vec![Some(32)]);
        assert_eq!(cells.len(), 25);
        assert_eq!(
            (cells[0], cells[1], cells[24]),
            ((14, 14), (15, 14), (18, 18))
        );
    }

    #[test]
    fn the_ground_probe_spans_from_over_the_feet_to_its_depth_under_them() {
        let geometry = probe_floor(true);
        let probe = |x: f32, y: f32| geometry.terrain_ground_probe(Vec3::new(x, y, 0.0), 0.5, 40.0);
        assert_eq!(probe(0.0, 0.2), Some(0.0));
        assert_eq!(
            probe(0.0, -0.4),
            Some(0.0),
            "a face 0.4 over the feet still counts"
        );
        assert_eq!(
            probe(0.0, -0.6),
            None,
            "a face more than 0.5 over the feet does not"
        );
        assert_eq!(probe(0.0, 39.0), Some(0.0));
        assert_eq!(
            probe(0.0, 41.0),
            None,
            "a face beyond the depth does not count"
        );
        assert_eq!(probe(4.0, 0.2), None, "no face under this column");
        assert_eq!(
            probe(-500.0, 0.2),
            None,
            "an out-of-grid point has no ground"
        );
    }

    #[test]
    fn the_ground_probe_counts_faces_that_contact_resolution_skips() {
        let geometry = probe_floor(false);
        let feet = Vec3::new(0.0, 0.2, 0.0);
        assert_eq!(geometry.terrain_ground_probe(feet, 0.5, 40.0), Some(0.0));
        assert!(geometry
            .terrain_contact_candidates(feet, feet)
            .is_some_and(|faces| faces.is_empty()));
    }
}

/// The remote floor query against real Bastok Mines collision, at the NPCs whose
/// drawn heights `docs/remote-actor-grounding-observations.md` records.
#[cfg(test)]
mod real_dat_remote_ground_tests {
    use super::*;

    #[test]
    fn real_dat_bastok_mines_npcs_land_where_the_reference_draws_them() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        AsyncComputeTaskPool::get_or_init(Default::default);
        let file = ffxi_dat::zone_dat::effective_zone_dat_file_id(Some(234), None).unwrap();
        let (meshes, instances) = load_mzb_placed(&root, file, None).unwrap();
        let geom = MzbCollisionGeometry::from_block(build_collision_geometry(
            &meshes,
            &instances,
            Some(file),
        ));
        let window = RemoteGroundWindow::for_zone(Some(234));
        // (name, server x, server height, server z, reference drawn height); FFXI
        // height grows downward.
        let cases = [
            ("crate NPC", 20.5, 0.0, -108.5, 0.0),
            ("Survival Guide", 20.0, 0.0, -115.0, 0.0),
            ("Wobke", 29.028, 0.874, -111.626, 0.872),
        ];
        for (name, x, height, z, drawn) in cases {
            let floor = geom
                .ground_remote(Vec2::new(x, -z), -height, window)
                .unwrap_or_else(|| panic!("{name} has a floor"));
            assert!(
                (-floor - drawn).abs() <= 0.01,
                "{name}: drawn {} vs reference {drawn}",
                -floor
            );
        }
    }
}

/// The face that the floor query takes on a grid edge where slopes meet, at the two points of
/// Batallia Downs where the reference's stored floor normal was read.
#[cfg(test)]
mod real_dat_seam_normal_tests {
    use super::*;

    const BATALLIA_DOWNS: u16 = 105;

    #[test]
    fn real_dat_batallia_seam_takes_the_face_the_reference_takes() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        AsyncComputeTaskPool::get_or_init(Default::default);
        let file =
            ffxi_dat::zone_dat::effective_zone_dat_file_id(Some(BATALLIA_DOWNS), None).unwrap();
        let (meshes, instances) = load_mzb_placed(&root, file, None).unwrap();
        let geom = MzbCollisionGeometry::from_block(build_collision_geometry(
            &meshes,
            &instances,
            Some(file),
        ));
        let placed = RemoteGroundWindow {
            start_above: 0.5,
            down: 0.5,
        };
        // (server x, floor height, reference normal). FFXI height grows downward.
        let cases = [
            (-701.0, -15.05, [0.03856, -0.77113, 0.63551]),
            (-700.0, -15.0, [-0.04994, -0.99875, 0.0]),
        ];
        for (x, height, [nx, ny, nz]) in cases {
            for window in [RemoteGroundWindow::DEFAULT, placed] {
                let (floor, normal) = geom
                    .ground_remote_floor(Vec2::new(x, -116.0), 15.05, window)
                    .unwrap_or_else(|| panic!("x {x} has a floor"));
                assert!((-floor - height).abs() < 1e-3, "x {x}: {floor}");
                let reference = Vec3::new(nx, -ny, -nz);
                assert!(
                    normal.distance(reference) < 1e-3,
                    "x {x}: {normal} vs reference {reference}"
                );
            }
        }
    }
}

/// The remote floor query against real Jugner Forest collision, along the walk of actor 682
/// in event 31. The reference reset each frame's start height to the recorded query result.
#[cfg(test)]
mod real_dat_event_walk_ground_tests {
    use super::*;

    const RECORD: &str =
        include_str!("../../docs/event-move2-reground-reference-observations-20261221.json");
    const JUGNER_FOREST: u16 = 104;
    /// The record's agreement between the reset height and the reference query.
    const RECORD_TOLERANCE: f64 = 1e-4;

    #[test]
    fn real_dat_jugner_walk_resets_to_the_remote_floor() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        AsyncComputeTaskPool::get_or_init(Default::default);
        let file =
            ffxi_dat::zone_dat::effective_zone_dat_file_id(Some(JUGNER_FOREST), None).unwrap();
        let (meshes, instances) = load_mzb_placed(&root, file, None).unwrap();
        let geom = MzbCollisionGeometry::from_block(build_collision_geometry(
            &meshes,
            &instances,
            Some(file),
        ));
        let window = RemoteGroundWindow::for_zone(Some(JUGNER_FOREST));

        let record: serde_json::Value = serde_json::from_str(RECORD).unwrap();
        let rows = record["traces"]["jugner_104_ev31_actor682"]["rows"]
            .as_array()
            .unwrap();
        // Columns 2 to 4 are the point after a step, and column 5 is the height that the
        // next step starts from. Rows outside the walk have no recorded query.
        let mut worst = (0.0, 0);
        let mut compared = 0;
        for (row, cells) in rows.iter().enumerate() {
            let Some(reset) = cells[5].as_f64() else {
                continue;
            };
            let [x, y, z] = [2, 3, 4].map(|column| cells[column].as_f64().unwrap() as f32);
            let xz = Vec2::new(x, -z);
            let floor = geom
                .ground_remote(xz, -y, window)
                .unwrap_or_else(|| panic!("row {row} has a floor"));
            assert_eq!(
                geom.ground_remote_down(xz, -y, window),
                Some(floor),
                "row {row}: the floor is on the downward segment"
            );
            let error = (f64::from(-floor) - reset).abs();
            if error > worst.0 {
                worst = (error, row);
            }
            compared += 1;
        }
        assert_eq!(compared, 162, "every step of the walk has a recorded query");
        // The column cast adds its own noise to the record's rounding: once for the
        // hit point and once for the ray parameter. The worst row measures 0.00022.
        assert!(
            worst.0 <= RECORD_TOLERANCE + 2.0 * f64::from(COLUMN_HIT_NOISE),
            "row {}: off by {} yalms",
            worst.1,
            worst.0
        );
    }
}

/// Walk of Echoes collision under the `!pos -200 12 227 182` stand, against
/// `docs/walk-of-echoes-column-182-implement-0013-w23-20261212.json`.
#[cfg(test)]
mod real_dat_walk_of_echoes_column_tests {
    use super::*;

    /// The column holds one up-facing face, at wire z 56. No drawn chunk crosses
    /// the column, so the reference player at wire z 12 stands in open air.
    ///
    /// x -200 lies on the seam between two collision tiles. Only the east tile is
    /// in the contact cells of that column, and the column touches only its edge.
    /// So the frame-commit probe finds no face there at any seed.
    /// 0.1 yalms east, the probe finds the z 56 face from seed 17 down, but not from seed 16 up.
    #[test]
    fn real_dat_the_stand_column_is_a_tile_seam_over_the_catch_plane_at_56() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        AsyncComputeTaskPool::get_or_init(Default::default);
        let file = ffxi_dat::zone_dat::effective_zone_dat_file_id(Some(182), None).unwrap();
        let (meshes, instances) = load_mzb_placed(&root, file, None).unwrap();
        let geom = MzbCollisionGeometry::from_block(build_collision_geometry(
            &meshes,
            &instances,
            Some(file),
        ));
        let (x, y) = (-200.0, 227.0);
        let mut up_facing: Vec<f32> = geom
            .ground_raycast_all(Vec2::new(x, -y))
            .into_iter()
            .filter(|(_, normal)| normal.y > 0.0)
            .map(|(height, _)| -height)
            .collect();
        // The seam column hits both edge-sharing tiles at one height.
        up_facing.dedup_by(|a, b| (*a - *b).abs() < 0.01);
        assert_eq!(up_facing.len(), 1, "up-facing wire z {up_facing:?}");
        assert!((up_facing[0] - 56.0).abs() < 0.01, "{up_facing:?}");

        let gate = |x: f32, seed: f32| {
            geom.terrain_ground_probe(Vec3::new(x, -seed, -y), 0.5, 40.0)
                .map(|height| -height)
        };
        for seed in [12.0, 17.0, 30.0, 50.0] {
            assert_eq!(gate(x, seed), None, "seam, seed {seed}");
        }
        let inside = x + 0.1;
        for seed in [12.0, 14.0, 16.0] {
            assert_eq!(gate(inside, seed), None, "seed {seed}");
        }
        for seed in [17.0, 30.0, 50.0] {
            assert!(
                gate(inside, seed).is_some_and(|z| (z - 56.0).abs() < 0.01),
                "seed {seed}"
            );
        }
    }
}

#[cfg(test)]
mod edge_hit_tests {
    use super::*;

    #[test]
    fn a_ray_on_a_shared_edge_hits_a_triangle_despite_vertex_noise() {
        let a = Vec3::new(0.0, 2.0, 0.0);
        let b = Vec3::new(4.0, 2.0, 0.0);
        let c = Vec3::new(0.0, 2.0, 4.0);
        let d = Vec3::new(4.0, 2.0, 4.0);
        // The two triangles meet on the b-c diagonal, which each gets 5e-5 yalm off the other.
        let shift = Vec3::new(5e-5, 0.0, 5e-5);
        let down = Vec3::NEG_Y;
        let at = Vec3::new(2.0, 5.0, 2.0);
        let hit = ray_tri_intersect(at, down, a, b + shift, c + shift)
            .or_else(|| ray_tri_intersect(at, down, d, c - shift, b - shift));
        assert!(hit.is_some_and(|t| (t - 3.0).abs() < 1e-3));
    }

    #[test]
    fn a_ray_clearly_outside_a_triangle_misses() {
        let hit = ray_tri_intersect(
            Vec3::new(3.0, 5.0, 3.0),
            Vec3::NEG_Y,
            Vec3::new(0.0, 2.0, 0.0),
            Vec3::new(4.0, 2.0, 0.0),
            Vec3::new(0.0, 2.0, 4.0),
        );
        assert!(hit.is_none());
    }

    #[test]
    fn a_vertical_line_on_a_shared_edge_crosses_a_triangle_despite_vertex_noise() {
        let low = Vec3::new(0.0, 2.0, 0.0);
        let tri = [
            low,
            Vec3::new(4.0 - 5e-5, 2.0, 0.0),
            Vec3::new(0.0, 2.0, 4.0 - 5e-5),
        ];
        let on_edge = Vec2::new(2.0, 2.0);
        let (height, weight) = vertical_crossing_weights(&tri, on_edge).unwrap();
        assert!((height - 2.0).abs() < 1e-4);
        assert!((-EDGE_SLACK..0.0).contains(&weight));
        assert!(vertical_crossing(&tri, on_edge).is_none());
        let outside = vertical_crossing_weights(&tri, Vec2::new(3.0, 3.0)).unwrap();
        assert!(outside.1 < -EDGE_SLACK);
    }

    fn crossing(height: f32, grazing: bool) -> ColumnCrossing {
        ColumnCrossing {
            height,
            bounds: [0.0, 5.0],
            grazing,
        }
    }

    #[test]
    fn two_grazing_faces_at_one_height_confirm_a_shared_edge() {
        let kept = confirmed_crossings(vec![crossing(2.0, true), crossing(2.0004, true)]);
        assert_eq!(kept.len(), 2);
    }

    #[test]
    fn a_lone_grazing_face_stays_a_tile_seam_gap() {
        let kept = confirmed_crossings(vec![crossing(2.0, true), crossing(0.0, false)]);
        assert_eq!(kept.len(), 1);
        assert!(!kept[0].grazing);
    }
}

/// The arrivals measured on the reference (docs/charts/zone-arrival-floor.md).
#[cfg(test)]
mod zone_arrival_tests {
    use super::*;
    use ffxi_dat::datid::DatId;
    use ffxi_dat::zone_interaction::RECT_CLASS_HIT_CHECKED;

    fn line(tag: &[u8; 4], position: [f32; 3], yaw: f32, size: [f32; 3]) -> ZoneInteraction {
        ZoneInteraction {
            position,
            rect_class: RECT_CLASS_HIT_CHECKED,
            orientation: [0.0, yaw, 0.0],
            size,
            source_id: DatId(*tag),
            dest_id: None,
            param: 0,
            terrain_flags: 0,
            map_id: 0,
            elevator_bottom_y: 0.0,
            elevator_top_y: 0.0,
        }
    }

    fn zone(lines: Vec<ZoneInteraction>) -> MzbCollisionGeometry {
        MzbCollisionGeometry::from_block(MzbCollisionBlock {
            zone_line_boxes: lines,
            ..Default::default()
        })
    }

    /// The boxes nearest to the measured points, as the zone files have them.
    fn east_ronfaure() -> MzbCollisionGeometry {
        zone(vec![
            line(b"z2t3", [86.13, -65.82, 273.86], 0.785, [2.0, 7.0, 12.0]),
            line(b"z2t2", [79.18, -70.09, 280.84], 0.785, [8.0, 20.0, 20.0]),
            line(b"z2t4", [56.14, -37.46, -199.96], 0.0, [8.0, 40.0, 50.0]),
        ])
    }

    fn port_san_doria() -> MzbCollisionGeometry {
        zone(vec![
            line(b"zmr4", [83.26, -19.49, -139.28], 2.356, [10.0, 10.0, 2.0]),
            line(b"zmr5", [79.36, -18.17, -135.45], 3.927, [1.0, 4.0, 4.0]),
        ])
    }

    #[test]
    fn an_arrival_inside_a_zone_line_box_starts_on_the_floor() {
        let gate = east_ronfaure();
        for z in [-67.0, -65.817, -65.0, -64.0, -63.0] {
            assert!(
                gate.arrival_starts_on_floor(86.131, 273.861, z, -62.0),
                "{z}"
            );
        }
        for z in [-19.0, -16.5] {
            assert!(
                port_san_doria().arrival_starts_on_floor(79.65, -135.3, z, -16.0),
                "{z}"
            );
        }
    }

    #[test]
    fn an_arrival_outside_the_boxes_starts_at_the_sent_height() {
        for (x, y, z, floor) in [
            (130.0, 200.0, -62.5, -59.5),
            (95.0, 255.0, -64.0, -61.0),
            (110.0, 235.0, -62.485, -59.485),
            (150.0, 120.0, -52.5, -49.5),
            (170.0, 0.0, -42.5, -39.5),
            (200.0, -200.0, -60.75, -57.75),
        ] {
            assert!(
                !east_ronfaure().arrival_starts_on_floor(x, y, z, floor),
                "{x} {y}"
            );
        }
        for (x, y, z) in [
            (0.0, -40.0, 3.0),
            (0.0, -40.0, 4.5),
            (0.0, -40.0, -2.0),
            (20.0, -60.0, 3.0),
            (-12.0, -42.0, 3.0),
            (0.0, -10.0, 3.0),
        ] {
            assert!(
                !port_san_doria().arrival_starts_on_floor(x, y, z, 6.0),
                "{x} {y} {z}"
            );
        }
    }

    #[test]
    fn a_floor_past_the_arrival_probe_keeps_the_sent_height() {
        let gate = east_ronfaure();
        assert!(gate.arrival_starts_on_floor(86.131, 273.861, -65.0, -35.6));
        assert!(!gate.arrival_starts_on_floor(86.131, 273.861, -65.0, -35.4));
        assert!(!gate.arrival_starts_on_floor(86.131, 273.861, -65.0, -80.0));
    }
}
