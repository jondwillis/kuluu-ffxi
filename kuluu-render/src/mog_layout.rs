//! The Layout editor's floor grid, placement preview and placement cursor
//! (docs/mog-layout-reference-observations-20261216.json).
//!
//! While the snapshot's frame is the Layout placement level, this module keeps
//! the placement cursor, draws the blue cell grid over the floor, a
//! translucent preview of the furnishing's footprint with a facing arrow, and,
//! for Rearrange, the furnishing's old footprint as red cells. It moves the
//! Layout camera so the cursor stays at the frame centre. The dialog input
//! owner steps the cursor and sends the placement; the session owns the
//! levels and the packets. Placed furniture is drawn without this plugin.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use kuluu_snapshot::{LayoutCell, LayoutEdit, SceneSnapshot};

use crate::mog_house::{shown_placements, FurnishingTableSource};
use crate::mog_layout_view::{MogLayoutCameraSet, MogLayoutView};
use crate::snapshot::SceneState;

/// Floor cells along the column axis, west to east.
pub const GRID_COLUMNS: i8 = 20;
/// Floor cells along the row axis, south to north.
pub const GRID_ROWS: i8 = 24;

/// The cells at the floor centre that no furnishing may cover. This rule is
/// inferred: the reference refused Enter at the start cell of a 4x6 bed and of
/// a 3x5 table, whose footprints both cover these cells, and placed both at
/// column 0. Its reason was not observed.
const CENTRE_COLUMNS: std::ops::RangeInclusive<i8> = 9..=10;
const CENTRE_ROWS: std::ops::RangeInclusive<i8> = 11..=12;

/// Height of the grid and the previews above the floor, so they draw over it.
const LIFT: f32 = 0.02;

const GRID_TINT: LinearRgba = LinearRgba::new(0.1, 0.35, 1.0, 0.9);
const PREVIEW_TINT: LinearRgba = LinearRgba::new(0.75, 0.85, 1.0, 0.35);
const OLD_FOOTPRINT_TINT: LinearRgba = LinearRgba::new(1.0, 0.1, 0.05, 0.45);
const ARROW_TINT: LinearRgba = LinearRgba::new(1.0, 0.85, 0.2, 0.9);

/// A footprint on the floor grid: its south-west cell and its size in cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Footprint {
    pub column: i8,
    pub row: i8,
    pub width: i8,
    pub depth: i8,
}

impl Footprint {
    fn columns(self) -> std::ops::Range<i8> {
        self.column..self.column + self.width
    }

    fn rows(self) -> std::ops::Range<i8> {
        self.row..self.row + self.depth
    }

    fn overlaps(self, other: Footprint) -> bool {
        self.column < other.column + other.width
            && other.column < self.column + self.width
            && self.row < other.row + other.depth
            && other.row < self.row + self.depth
    }

    fn covers_centre(self) -> bool {
        self.columns()
            .any(|column| CENTRE_COLUMNS.contains(&column))
            && self.rows().any(|row| CENTRE_ROWS.contains(&row))
    }
}

/// The cell a new placement starts at: the footprint centred on the grid.
pub fn start_cell(width: i8, depth: i8) -> (i8, i8) {
    ((GRID_COLUMNS - width) / 2, (GRID_ROWS - depth) / 2)
}

/// `footprint` moved by `columns` and `rows`, kept on the grid. The reference
/// cursor stopped at the grid edge and did not wrap.
pub fn step(footprint: Footprint, columns: i8, rows: i8) -> Footprint {
    let last_column = (GRID_COLUMNS - footprint.width).max(0);
    let last_row = (GRID_ROWS - footprint.depth).max(0);
    Footprint {
        column: footprint
            .column
            .saturating_add(columns)
            .clamp(0, last_column),
        row: footprint.row.saturating_add(rows).clamp(0, last_row),
        ..footprint
    }
}

/// Whether Enter is refused at `footprint`: it covers the floor centre or
/// another furnishing on the floor.
pub fn blocked(footprint: Footprint, others: &[Footprint]) -> bool {
    footprint.covers_centre() || others.iter().any(|other| footprint.overlaps(*other))
}

/// The placement cursor of the open placement level.
#[derive(Resource, Debug, Default, Clone, PartialEq)]
pub struct MogLayoutCursor {
    /// The furnishing being placed, from the frame.
    pub edit: Option<LayoutEdit>,
    /// Where the furnishing would go.
    pub footprint: Option<Footprint>,
    /// The other furnishings on this floor.
    pub others: Vec<Footprint>,
    pub floor: u8,
}

impl MogLayoutCursor {
    /// Moves the cursor by whole cells. Right adds a column and Up adds a row.
    pub fn step(&mut self, columns: i8, rows: i8) {
        if let Some(footprint) = self.footprint.as_mut() {
            *footprint = step(*footprint, columns, rows);
        }
    }

    /// The cell Enter places at, or `None` while the cursor is blocked.
    pub fn target(&self) -> Option<LayoutCell> {
        let footprint = self.footprint?;
        (!blocked(footprint, &self.others)).then_some(LayoutCell {
            column: footprint.column,
            row: footprint.row,
            rotation: 0,
        })
    }
}

/// Draws the Layout grid and the placement preview, and keeps the placement
/// cursor.
pub struct MogLayoutPlugin;

impl Plugin for MogLayoutPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FurnishingTableSource>()
            .init_resource::<MogLayoutCursor>()
            .init_resource::<MogLayoutView>()
            .add_systems(
                Update,
                (sync_layout_cursor, draw_layout_grid)
                    .chain()
                    .before(MogLayoutCameraSet),
            );
    }
}

/// The floor the snapshot's room is on: 1 for the second floor.
fn current_floor(snapshot: &SceneSnapshot) -> u8 {
    snapshot.myroom.map_or(0, |room| {
        u8::from(room.sub_map == ffxi_proto::decode::ServerLoginMyroom::SUB_MAP_2F)
    })
}

fn sync_layout_cursor(
    state: Res<SceneState>,
    dat_root: Option<Res<crate::dat_root::SharedDatRoot>>,
    mut source: ResMut<FurnishingTableSource>,
    mut cursor: ResMut<MogLayoutCursor>,
) {
    let snapshot = &state.snapshot;
    let edit = snapshot
        .dialog
        .as_ref()
        .and_then(|dialog| dialog.layout_edit());
    let Some(edit) = edit else {
        if cursor.edit.is_some() || cursor.footprint.is_some() {
            *cursor = MogLayoutCursor::default();
        }
        return;
    };
    if cursor.edit == Some(edit) && cursor.footprint.is_some() {
        return;
    }
    let Some(Some(table)) = source.poll(dat_root.as_deref().and_then(|root| root.get())) else {
        return;
    };
    let Some(record) = table.record(edit.item) else {
        return;
    };
    let (width, depth) = (record.width as i8, record.depth as i8);
    let (column, row) = edit
        .from
        .map(|cell| (cell.column, cell.row))
        .unwrap_or_else(|| start_cell(width, depth));
    let others = shown_placements(snapshot)
        .filter(|placed| (placed.container, placed.slot) != (edit.container, edit.slot))
        .filter_map(|placed| {
            let record = table
                .record(placed.item)
                .filter(|record| !record.is_wall())?;
            Some(Footprint {
                column: placed.column,
                row: placed.row,
                width: record.width as i8,
                depth: record.depth as i8,
            })
        })
        .collect();
    *cursor = MogLayoutCursor {
        edit: Some(edit),
        footprint: Some(Footprint {
            column,
            row,
            width,
            depth,
        }),
        others,
        floor: current_floor(snapshot),
    };
}

/// The parts this plugin draws.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
enum LayoutPart {
    Grid,
    Preview,
    Arrow,
    OldFootprint,
}

/// The Bevy-space centre of `footprint` on `floor` and its size along x and z.
fn footprint_on_floor(floor: u8, footprint: Footprint) -> Option<(Vec3, Vec2)> {
    let [x, y, z] = ffxi_dat::furnishing::cell_corner(
        floor,
        f32::from(footprint.column),
        f32::from(footprint.row),
    )?;
    let size = Vec2::new(
        f32::from(footprint.width) * ffxi_dat::furnishing::CELL,
        f32::from(footprint.depth) * ffxi_dat::furnishing::CELL,
    );
    // DAT z grows north; Bevy north is -Z.
    Some((
        Vec3::new(x + size.x / 2.0, -y + LIFT, -(z + size.y / 2.0)),
        size,
    ))
}

/// The cell lines of the whole floor as a line list, in Bevy space.
fn grid_mesh(floor: u8) -> Option<Mesh> {
    let corner = |column: i8, row: i8| {
        ffxi_dat::furnishing::cell_corner(floor, f32::from(column), f32::from(row))
            .map(|[x, y, z]| [x, -y + LIFT, -z])
    };
    let mut positions = Vec::new();
    for column in 0..=GRID_COLUMNS {
        positions.push(corner(column, 0)?);
        positions.push(corner(column, GRID_ROWS)?);
    }
    for row in 0..=GRID_ROWS {
        positions.push(corner(0, row)?);
        positions.push(corner(GRID_COLUMNS, row)?);
    }
    Some(
        Mesh::new(PrimitiveTopology::LineList, RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions),
    )
}

/// A flat triangle that points south, Bevy +Z.
fn arrow_mesh() -> Mesh {
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_POSITION,
        vec![[-0.2, 0.0, -0.15], [0.2, 0.0, -0.15], [0.0, 0.0, 0.3]],
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; 3])
    .with_inserted_indices(Indices::U16(vec![0, 2, 1]))
}

fn overlay_material(tint: LinearRgba) -> StandardMaterial {
    StandardMaterial {
        base_color: Color::LinearRgba(tint),
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        cull_mode: None,
        ..default()
    }
}

/// The grid's floor, so a floor change rebuilds its mesh.
#[derive(Component)]
struct GridFloor(u8);

fn draw_layout_grid(
    mut commands: Commands,
    cursor: Res<MogLayoutCursor>,
    mut view: ResMut<MogLayoutView>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut parts: Query<(
        Entity,
        &LayoutPart,
        &mut Transform,
        &mut Visibility,
        Option<&GridFloor>,
    )>,
) {
    let placing = cursor.footprint;
    let centre = placing
        .and_then(|footprint| footprint_on_floor(cursor.floor, footprint))
        .map_or(Vec3::ZERO, |(centre, _)| Vec3::new(centre.x, 0.0, centre.z));
    if view.centre != centre {
        view.centre = centre;
    }
    if placing.is_none() && parts.is_empty() {
        return;
    }
    if parts.is_empty() {
        spawn_parts(&mut commands, cursor.floor, &mut meshes, &mut materials);
        return;
    }
    let old = cursor
        .edit
        .and_then(|edit| edit.from)
        .zip(placing)
        .map(|(cell, footprint)| Footprint {
            column: cell.column,
            row: cell.row,
            ..footprint
        });
    for (entity, part, mut transform, mut visibility, grid_floor) in &mut parts {
        let pose = match part {
            LayoutPart::Grid => {
                if placing.is_some() && grid_floor.is_some_and(|floor| floor.0 != cursor.floor) {
                    if let Some(mesh) = grid_mesh(cursor.floor) {
                        commands
                            .entity(entity)
                            .insert((Mesh3d(meshes.add(mesh)), GridFloor(cursor.floor)));
                    }
                }
                placing.map(|_| Transform::IDENTITY)
            }
            LayoutPart::Preview => placing
                .and_then(|footprint| footprint_on_floor(cursor.floor, footprint))
                .map(|(centre, size)| {
                    Transform::from_translation(centre).with_scale(Vec3::new(size.x, 1.0, size.y))
                }),
            LayoutPart::Arrow => placing
                .and_then(|footprint| footprint_on_floor(cursor.floor, footprint))
                .map(|(centre, _)| Transform::from_translation(centre + Vec3::Y * LIFT)),
            LayoutPart::OldFootprint => old
                .and_then(|footprint| footprint_on_floor(cursor.floor, footprint))
                .map(|(centre, size)| {
                    Transform::from_translation(centre - Vec3::Y * LIFT / 2.0)
                        .with_scale(Vec3::new(size.x, 1.0, size.y))
                }),
        };
        let want = if pose.is_some() {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        if *visibility != want {
            *visibility = want;
        }
        if let Some(pose) = pose.filter(|pose| *transform != *pose) {
            *transform = pose;
        }
    }
}

fn spawn_parts(
    commands: &mut Commands,
    floor: u8,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    let Some(grid) = grid_mesh(floor) else {
        return;
    };
    let unit = meshes.add(Plane3d::new(Vec3::Y, Vec2::splat(0.5)));
    commands.spawn((
        LayoutPart::Grid,
        GridFloor(floor),
        Mesh3d(meshes.add(grid)),
        MeshMaterial3d(materials.add(overlay_material(GRID_TINT))),
        Transform::IDENTITY,
        Visibility::Hidden,
    ));
    for (part, tint) in [
        (LayoutPart::Preview, PREVIEW_TINT),
        (LayoutPart::OldFootprint, OLD_FOOTPRINT_TINT),
    ] {
        commands.spawn((
            part,
            Mesh3d(unit.clone()),
            MeshMaterial3d(materials.add(overlay_material(tint))),
            Transform::IDENTITY,
            Visibility::Hidden,
        ));
    }
    commands.spawn((
        LayoutPart::Arrow,
        Mesh3d(meshes.add(arrow_mesh())),
        MeshMaterial3d(materials.add(overlay_material(ARROW_TINT))),
        Transform::IDENTITY,
        Visibility::Hidden,
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    const BED: Footprint = Footprint {
        column: 8,
        row: 9,
        width: 4,
        depth: 6,
    };

    #[test]
    fn a_new_placement_starts_centred_on_the_grid() {
        assert_eq!(start_cell(4, 6), (8, 9));
        assert_eq!(start_cell(3, 5), (8, 9));
    }

    #[test]
    fn the_cursor_stops_at_the_grid_edges() {
        let west = step(BED, -20, 0);
        assert_eq!((west.column, west.row), (0, 9));
        let north_east = step(BED, 20, 20);
        assert_eq!((north_east.column, north_east.row), (16, 18));
        let south = step(BED, 0, -1);
        assert_eq!((south.column, south.row), (8, 8));
    }

    #[test]
    fn the_floor_centre_and_other_furnishings_block_enter() {
        // The start cell covers columns 9-10 and rows 11-12.
        assert!(blocked(BED, &[]));
        let west = step(BED, -1, 0);
        assert!(blocked(west, &[]));
        let clear = step(BED, -8, 0);
        assert!(!blocked(clear, &[]));
        let placed = Footprint {
            column: 2,
            row: 12,
            width: 3,
            depth: 5,
        };
        assert!(blocked(clear, &[placed]));
        assert!(!blocked(step(clear, 0, -4), &[placed]));
    }

    #[test]
    fn the_cursor_refuses_a_blocked_target() {
        let mut cursor = MogLayoutCursor {
            footprint: Some(BED),
            ..Default::default()
        };
        assert_eq!(cursor.target(), None);
        cursor.step(-8, 0);
        assert_eq!(
            cursor.target(),
            Some(LayoutCell {
                column: 0,
                row: 9,
                rotation: 0
            })
        );
    }

    #[test]
    fn the_grid_spans_the_floor_around_the_room_centre() {
        let mesh = grid_mesh(0).unwrap();
        let Some(bevy::mesh::VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("grid positions");
        };
        let xs: Vec<f32> = positions.iter().map(|p| p[0]).collect();
        let zs: Vec<f32> = positions.iter().map(|p| p[2]).collect();
        let span = |values: &[f32]| {
            let min = values.iter().copied().fold(f32::MAX, f32::min);
            let max = values.iter().copied().fold(f32::MIN, f32::max);
            (min, max)
        };
        let (west, east) = span(&xs);
        let (north, south) = span(&zs);
        assert!((west + 6.0).abs() < 1e-4 && (east - 6.0).abs() < 1e-4);
        assert!((north + 7.2).abs() < 1e-4 && (south - 7.2).abs() < 1e-4);
        // The bed's start footprint is centred on the room centre.
        let (centre, size) = footprint_on_floor(0, BED).unwrap();
        assert!(centre.x.abs() < 1e-4 && centre.z.abs() < 1e-4);
        assert!(size.abs_diff_eq(Vec2::new(2.4, 3.6), 1e-4));
    }
}
