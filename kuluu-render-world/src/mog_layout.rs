//! The Layout editor's floor grid, placement preview and placement cursor
//! (docs/mog-layout-reference-observations-20261216.json).
//!
//! While the snapshot's frame is the Layout placement level, this module keeps
//! the placement cursor and draws the blue cell grid on the floor's free
//! cells. At the cursor it draws the furnishing itself, a placed one moved from
//! its cell or a stored one built for the cursor, and the footprint: red cells
//! where Enter would place it, grey cell lines where it would not. The footprint draws over every model;
//! the floor grid does not. The cursor mark stands over the footprint. The
//! module moves the Layout camera so the cursor stays at the frame centre. The
//! dialog input owner steps the cursor and sends the placement; the session
//! owns the levels and the packets. The selected or carried mannequin pulses
//! in brightness. Placed furniture is drawn without this plugin.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{MeshVertexBufferLayoutRef, PrimitiveTopology};
use bevy::pbr::{
    ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline,
    MaterialPlugin,
};
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, CompareFunction, DepthBiasState, RenderPipelineDescriptor,
    SpecializedMeshPipelineError,
};
use kuluu_render_actors::ffxi_actor_render::{PropActorColour, PropActorLoad};
use kuluu_snapshot::{FurnishingPlacement, LayoutCell, LayoutEdit, SceneSnapshot};

use crate::mog_house::{
    placed_furnishing, plant_pose, shown_placements, FurnishingTableSource, LoadingFurnitureModel,
    PlacedFurniture, PlacedPlant,
};
use ffxi_dat::furnishing::{is_skeleton_prop, CursorObject};
use kuluu_render_core::frame_clock::ROUTINE_FPS;
use kuluu_render_core::mog_view_state::MogLayoutView;
use kuluu_render_core::schedule_sets::MogLayoutCameraSet;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::ui_style::theme;

/// The cell the reference centres a new furnishing on when no floor
/// furnishing is selected (`FFXiMain.dll` 30261102_0 VA 0x101CE980).
const DEFAULT_START: (i8, i8) = (9, 12);

/// Height of the floor grid above the floor (VA 0x101D0920).
const LIFT: f32 = 0.04;

/// How far the second square of a red cell is drawn inside the first
/// (VA 0x101D0920).
const CELL_INSET: f32 = 0.05;

/// Moves the always-on-top parts to the end of the translucent draw order,
/// after the preview model.
const ON_TOP_SORT_BIAS: f32 = 1000.0;

/// The line colours, which the reference drew opaque, unlit and unfogged
/// (`FFXiMain.dll` 30261102_0 VA 0x101D06E0, 0x101D0920, 0x101D0AA0, whose
/// colour words are in ABGR order;
/// docs/mog-house-layout-live-check-implement-d433-w148-20261226.json).
const GRID_TINT: Color = theme::LAYOUT_GRID;
const CELL_TINT: Color = theme::LAYOUT_CELL;
/// The two outlines the reference drew on the wall round a wall furnishing's
/// slot, as (width along the wall, height), and their centre height. Solved
/// from a 1280x720 frame of the 1F east wall with a clock
/// (docs/mog-house-mannequin-dress-paired-implement-1462-w84-20261223.json).
const WALL_FRAMES: [(f32, f32); 2] = [(3.5, 4.2), (3.1, 3.75)];
const WALL_FRAME_HEIGHT: f32 = 2.8;
/// A second-floor slot's outline as (width along the wall, height): the current
/// slot draws both, a free slot the first. It stands from the slot's position
/// up (docs/mog-house-layout-cursor-paired-implement-1462-w88-20261223.json).
const UPPER_WALL_FRAMES: [(f32, f32); 2] = [(1.0, 0.65), (0.85, 0.5)];

/// How far from the room's centre the view follows a furnishing or the cursor,
/// along x and along z on the ground and second floors (`FFXiMain.dll`
/// 30261102_0 VA 0x101D5650, table 0x1037FC90). The eye stays inside the room.
const VIEW_LIMIT_X: f32 = 4.0;
const VIEW_LIMIT_Z: [f32; 2] = [5.0, 6.0];

const FREE_CELL_TINT: Color = theme::LAYOUT_FREE_CELL;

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

    fn covers_closed_cell(self, floor: u8) -> bool {
        self.columns().any(|column| {
            self.rows()
                .any(|row| ffxi_dat::furnishing::floor_cell_closed(floor, column, row))
        })
    }

    fn contains(self, column: i8, row: i8) -> bool {
        self.columns().contains(&column) && self.rows().contains(&row)
    }
}

/// The cell a new `width` by `depth` placement starts at: the footprint centred
/// on `selected`, the cell of the selected floor furnishing, or on
/// [`DEFAULT_START`] without one, and kept on the grid of `floor` (VA
/// 0x101CE980, 0x101CE720).
pub fn start_cell(selected: Option<(i8, i8)>, width: i8, depth: i8, floor: u8) -> (i8, i8) {
    let (column, row) = selected.unwrap_or(DEFAULT_START);
    let at_base = Footprint {
        column,
        row,
        width,
        depth,
    };
    let start = step(at_base, -(width / 2), -(depth / 2), floor);
    (start.column, start.row)
}

/// `footprint` moved by `columns` and `rows`, kept on the grid of `floor`. The
/// reference cursor stopped at the grid edge and did not wrap.
pub fn step(footprint: Footprint, columns: i8, rows: i8, floor: u8) -> Footprint {
    let (grid_columns, grid_rows) = ffxi_dat::furnishing::floor_cells(floor);
    let last_column = (grid_columns - footprint.width).max(0);
    let last_row = (grid_rows - footprint.depth).max(0);
    Footprint {
        column: footprint
            .column
            .saturating_add(columns)
            .clamp(0, last_column),
        row: footprint.row.saturating_add(rows).clamp(0, last_row),
        ..footprint
    }
}

/// Whether Enter is refused at `footprint`: it covers a cell the room closes
/// or another furnishing on the floor.
pub fn blocked(footprint: Footprint, others: &[Footprint], floor: u8) -> bool {
    footprint.covers_closed_cell(floor) || others.iter().any(|other| footprint.overlaps(*other))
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
    /// The wall slot cursor, which a wall furnishing takes in place of a
    /// floor footprint.
    pub wall: Option<WallCursor>,
    /// The position of the furnishing the view follows, its height included.
    pub focus: Option<Vec3>,
    /// The furnishings the object cursor moves over, as (container, slot), in
    /// container and slot order.
    pub objects: Vec<((u8, u8), CursorObject)>,
    /// The furnishing under the object cursor. It stays for as long as the
    /// Layout view is open.
    pub object: Option<(u8, u8)>,
    /// The furnishing whose new cell Enter sent, until the next placement
    /// starts or the view closes.
    pub confirmed: Option<(u8, u8)>,
    /// The object cursor's furnishing while a mannequin is being dressed,
    /// which the Layout view takes again.
    pub dressing: Option<(u8, u8)>,
}

/// The cursor over the floor's wall slots.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct WallCursor {
    pub slot: u8,
    pub room_model: u16,
    /// The slots other wall furnishings take.
    pub taken: Vec<u8>,
}

impl MogLayoutCursor {
    /// Moves the cursor by whole cells. Right adds a column and Up adds a row.
    pub fn step(&mut self, columns: i8, rows: i8) {
        if let Some(wall) = self.wall.as_mut() {
            wall.slot = ffxi_dat::furnishing::wall_step(self.floor, wall.slot, columns, rows);
        }
        if let Some(footprint) = self.footprint.as_mut() {
            *footprint = step(*footprint, columns, rows, self.floor);
        }
    }

    /// The furnishing under the object cursor.
    pub fn selected(&self) -> Option<(u8, u8)> {
        self.object
    }

    /// Where the cursor mark stands: over the selected furnishing, over the
    /// footprint of the one being placed, or over the wall slot a wall
    /// furnishing moves to.
    pub fn marker(&self) -> Option<Vec3> {
        let [x, y, z] = if let Some(wall) = &self.wall {
            ffxi_dat::furnishing::wall_position(wall.room_model, self.floor, wall.slot)?
        } else if let Some(footprint) = self.footprint {
            let (centre, _) = footprint_on_floor(self.floor, footprint)?;
            return Some(centre + Vec3::Y * (CURSOR_MARK_HEIGHT - LIFT));
        } else {
            self.edit.is_none().then_some(())?;
            let (_, object) = self
                .objects
                .iter()
                .find(|(id, _)| Some(*id) == self.object)?;
            object.position
        };
        // DAT y grows down and DAT z grows north.
        Some(Vec3::new(x, CURSOR_MARK_HEIGHT - y, -z))
    }

    /// Whether a furnishing is selected or being placed.
    pub fn has_selection(&self) -> bool {
        self.object.is_some() || self.edit.is_some()
    }

    /// Moves the object cursor by a world step, one of east or north.
    pub fn step_object(&mut self, east: i8, north: i8) {
        let Some(current) = self
            .objects
            .iter()
            .position(|(id, _)| Some(*id) == self.object)
        else {
            return;
        };
        let objects: Vec<CursorObject> = self.objects.iter().map(|(_, object)| *object).collect();
        let next = ffxi_dat::furnishing::cursor_step(&objects, current, east, north);
        self.object = Some(self.objects[next].0);
        self.focus = view_point(objects[next].position);
    }

    /// The facing the placement keeps: Rearrange's stored rotation, else 0.
    pub fn rotation(&self) -> i8 {
        if let Some(wall) = &self.wall {
            return ffxi_dat::furnishing::wall_rotation(self.floor, wall.slot).unwrap_or(0);
        }
        self.edit
            .and_then(|edit| edit.from)
            .map_or(0, |cell| cell.rotation)
    }

    /// The cell Enter places at, or `None` while the cursor is blocked.
    pub fn target(&self) -> Option<LayoutCell> {
        if let Some(wall) = &self.wall {
            let free = !wall.taken.contains(&wall.slot)
                && wall.slot < ffxi_dat::furnishing::wall_slot_count(self.floor);
            return free.then(|| LayoutCell {
                column: wall.slot as i8,
                row: 0,
                rotation: self.rotation(),
            });
        }
        let footprint = self.footprint?;
        (!blocked(footprint, &self.others, self.floor)).then_some(LayoutCell {
            column: footprint.column,
            row: footprint.row,
            rotation: self.rotation(),
        })
    }
}

/// The footprint of `record` with its south-west cell at `column` and `row`,
/// after `rotation` quarter turns.
fn footprint_at(
    record: ffxi_dat::furnishing::FurnishingRecord,
    column: i8,
    row: i8,
    rotation: i8,
) -> Footprint {
    let (width, depth) = record.rotated_footprint(rotation);
    Footprint {
        column,
        row,
        width: width as i8,
        depth: depth as i8,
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
            .init_resource::<CarriedFurnishing>()
            .add_plugins(MaterialPlugin::<OnTopMaterial>::default())
            .add_systems(
                Update,
                (
                    sync_layout_cursor,
                    draw_layout_grid,
                    show_layout_preview,
                    carry_placed_furnishing,
                    pulse_selected_mannequin,
                )
                    .chain()
                    .before(MogLayoutCameraSet)
                    .before(crate::mog_house::PlacedFurnitureSet),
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
    dat_root: Option<Res<kuluu_render_core::dat_root::SharedDatRoot>>,
    mut source: ResMut<FurnishingTableSource>,
    mut cursor: ResMut<MogLayoutCursor>,
) {
    let snapshot = &state.snapshot;
    let dialog = snapshot.dialog.as_ref();
    let in_view = dialog
        .and_then(|dialog| dialog.mog_house_menu_level())
        .is_some_and(|level| level.is_layout_view());
    let edit = dialog.and_then(|dialog| dialog.layout_edit());
    let Some(edit) = edit else {
        let dressing = dialog
            .and_then(|dialog| dialog.mog_house_menu_level())
            .is_some_and(|level| level.is_mannequin_view());
        let previous = cursor.object.or(cursor.dressing);
        let mut idle = MogLayoutCursor {
            floor: current_floor(snapshot),
            confirmed: cursor.confirmed.filter(|_| in_view),
            dressing: previous.filter(|_| dressing),
            ..Default::default()
        };
        if in_view {
            let Some(Some(table)) = source.poll(dat_root.as_deref().and_then(|root| root.get()))
            else {
                return;
            };
            idle.objects = cursor_objects(&table, snapshot);
            // A furnishing menu names its furnishing; otherwise the cursor
            // stays, and starts on the first in container and slot order.
            let item = dialog
                .and_then(|dialog| dialog.layout_item())
                .map(|item| (item.container, item.slot));
            let listed = |id: &(u8, u8)| idle.objects.iter().any(|(other, _)| other == id);
            // A piece carried out of storage was the selection, so Escape
            // leaves the furnishing nearest to where it was.
            let cancelled = cursor
                .edit
                .filter(|edit| edit.from.is_none())
                .filter(|edit| idle.confirmed != Some((edit.container, edit.slot)))
                .and(cursor.marker());
            idle.object = match cancelled {
                Some(at) => nearest_object(&idle.objects, at),
                None => object_under_cursor(
                    &idle.objects,
                    &cursor.objects,
                    [idle.confirmed, item, previous],
                ),
            };
            idle.focus = idle
                .objects
                .iter()
                .find(|(id, _)| Some(*id) == idle.object)
                .and_then(|(_, object)| view_point(object.position));
            // Until then the view stays on the cell Enter sent.
            if idle.confirmed.is_some_and(|id| !listed(&id)) {
                idle.focus = cursor
                    .footprint
                    .and_then(|footprint| footprint_on_floor(cursor.floor, footprint))
                    .map(|(centre, _)| centre)
                    .or(cursor.focus);
            }
        }
        if *cursor != idle {
            *cursor = idle;
        }
        return;
    };
    if cursor.edit == Some(edit) && (cursor.footprint.is_some() || cursor.wall.is_some()) {
        return;
    }
    let Some(Some(table)) = source.poll(dat_root.as_deref().and_then(|root| root.get())) else {
        return;
    };
    let Some(record) = table.record(edit.item) else {
        return;
    };
    if record.is_wall() {
        *cursor = MogLayoutCursor {
            edit: Some(edit),
            floor: current_floor(snapshot),
            wall: Some(wall_cursor(&table, snapshot, edit)),
            object: cursor.object,
            ..Default::default()
        };
        return;
    }
    let rotation = edit.from.map_or(0, |cell| cell.rotation);
    let size = footprint_at(record, 0, 0, rotation);
    let floor = current_floor(snapshot);
    let (column, row) = edit
        .from
        .map(|cell| (cell.column, cell.row))
        .unwrap_or_else(|| {
            let selected = shown_placements(snapshot)
                .find(|placed| Some((placed.container, placed.slot)) == cursor.object)
                .filter(|placed| {
                    table
                        .record(placed.item)
                        .is_some_and(|record| !record.is_wall())
                })
                .map(|placed| (placed.column, placed.row));
            start_cell(selected, size.width, size.depth, floor)
        });
    let others = shown_placements(snapshot)
        .filter(|placed| (placed.container, placed.slot) != (edit.container, edit.slot))
        .filter_map(|placed| {
            let record = table
                .record(placed.item)
                .filter(|record| !record.is_wall())?;
            Some(footprint_at(
                record,
                placed.column,
                placed.row,
                placed.rotation,
            ))
        })
        .collect();
    *cursor = MogLayoutCursor {
        edit: Some(edit),
        footprint: Some(Footprint {
            column,
            row,
            ..size
        }),
        others,
        floor,
        object: cursor.object,
        ..Default::default()
    };
}

/// The wall cursor of `edit`: on the stored slot for Rearrange, else on slot 0,
/// held or not
/// (docs/reference-search-lists-party-pick-mog-wall-implement-084c-w372-20261225.json).
/// The second floor takes the same rule; the reference was not read there.
fn wall_cursor(
    table: &ffxi_dat::furnishing::FurnishingTable,
    snapshot: &SceneSnapshot,
    edit: LayoutEdit,
) -> WallCursor {
    let taken: Vec<u8> = shown_placements(snapshot)
        .filter(|placed| (placed.container, placed.slot) != (edit.container, edit.slot))
        .filter(|placed| {
            table
                .record(placed.item)
                .is_some_and(|record| record.is_wall())
        })
        .filter_map(|placed| u8::try_from(placed.column).ok())
        .collect();
    let slot = edit
        .from
        .and_then(|cell| u8::try_from(cell.column).ok())
        .unwrap_or(0);
    WallCursor {
        slot,
        room_model: snapshot.myroom.map_or(0, |room| room.model),
        taken,
    }
}

/// How far over a furnishing's origin the cursor mark stands: the height the
/// reference camera looks at.
const CURSOR_MARK_HEIGHT: f32 = 0.3;

/// The point the view follows for something at `position`, in DAT units,
/// before the room limit. `None` for a position that is not finite.
fn view_point([x, y, z]: [f32; 3]) -> Option<Vec3> {
    // DAT y grows down and DAT z grows north; Bevy north is -Z.
    (x.is_finite() && y.is_finite() && z.is_finite()).then(|| Vec3::new(x, -y, -z))
}

/// `centre` held inside the room of `floor`, at its own height.
fn room_view(centre: Vec3, floor: u8) -> Vec3 {
    let depth = VIEW_LIMIT_Z[usize::from(floor.min(1))];
    Vec3::new(
        centre.x.clamp(-VIEW_LIMIT_X, VIEW_LIMIT_X),
        centre.y,
        centre.z.clamp(-depth, depth),
    )
}

/// The furnishing nearest to `at`, a Bevy position, across the floor; the
/// first in container and slot order of equally near ones (`FFXiMain.dll`
/// 30261102_0 VA 0x101D72A0, which VA 0x101D6710 calls when the selected
/// furnishing is removed).
fn nearest_object(objects: &[((u8, u8), CursorObject)], at: Vec3) -> Option<(u8, u8)> {
    let distance = |object: &CursorObject| {
        let [x, _, z] = object.position;
        // DAT z grows north; Bevy north is -Z.
        Vec2::new(x - at.x, z + at.z).length_squared()
    };
    objects
        .iter()
        .min_by(|a, b| distance(&a.1).total_cmp(&distance(&b.1)))
        .map(|(id, _)| *id)
}

/// The furnishing the object cursor stands on. `confirmed`, the one whose new
/// cell Enter sent, takes it when it first shows among `objects`, then the
/// menu's `named` furnishing, the `previous` one and the first.
fn object_under_cursor(
    objects: &[((u8, u8), CursorObject)],
    seen: &[((u8, u8), CursorObject)],
    [confirmed, named, previous]: [Option<(u8, u8)>; 3],
) -> Option<(u8, u8)> {
    let listed = |id: &(u8, u8)| objects.iter().any(|(other, _)| other == id);
    confirmed
        .filter(|id| listed(id) && !seen.iter().any(|(other, _)| other == id))
        .or_else(|| named.filter(listed))
        .or_else(|| previous.filter(listed))
        .or_else(|| objects.first().map(|(id, _)| *id))
}

/// The furnishings on this floor as the object cursor reads them, in container
/// and slot order.
fn cursor_objects(
    table: &ffxi_dat::furnishing::FurnishingTable,
    snapshot: &SceneSnapshot,
) -> Vec<((u8, u8), CursorObject)> {
    let room_model = snapshot.myroom.map_or(0, |room| room.model);
    let placed: Vec<_> = shown_placements(snapshot)
        .filter_map(|placed| {
            let record = table.record(placed.item)?;
            let (transform, ..) = placed_furnishing(table, room_model, placed)?;
            let at = transform.translation;
            let wall = record.is_wall();
            let (width, depth) = record.rotated_footprint(placed.rotation);
            let footprint =
                (!wall).then(|| footprint_at(record, placed.column, placed.row, placed.rotation));
            let half = if wall {
                [0.0, 0.0]
            } else {
                [width, depth].map(|cells| f32::from(cells) * ffxi_dat::furnishing::CELL / 2.0)
            };
            let object = CursorObject {
                // Back to DAT axes: y grows down and z grows north.
                position: [at.x, -at.y, -at.z],
                wall_rotation: wall.then_some(placed.rotation),
                half,
                level: placed.level,
                carries: false,
            };
            Some(((placed.container, placed.slot), object, footprint))
        })
        .collect();
    let mut objects: Vec<_> = placed
        .iter()
        .map(|(id, object, footprint)| {
            let mut object = *object;
            object.carries = footprint.is_some_and(|footprint| {
                placed.iter().any(|(_, other, above)| {
                    other.level > object.level
                        && above.is_some_and(|above| above.overlaps(footprint))
                })
            });
            (*id, object)
        })
        .collect();
    objects.sort_by_key(|(id, _)| *id);
    objects
}

/// The parts this plugin draws besides the preview model.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
enum LayoutPart {
    /// The cell lines of the floor's free cells. Furnishings hide them.
    Grid,
    /// The footprint's cell lines where Enter is refused, drawn over
    /// everything.
    Cells,
    /// The footprint as red cells, shown instead of [`Self::Cells`] where
    /// Enter would place the furnishing.
    RedCells,
    /// The outlines round the wall slot under the cursor.
    WallFrame,
    /// The outlines of a wall slot the cursor is not on, one for the slot of
    /// its [`PartShape`]. A held slot keeps them
    /// (docs/mog-layout-wall-outline-list-colour-reference-implement-084c-w315-20261224.json).
    OtherWallFrame,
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

fn line_mesh(positions: Vec<[f32; 3]>) -> Mesh {
    Mesh::new(PrimitiveTopology::LineList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
}

/// The floor and the furnishings the grid mesh was built for.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
struct GridCells {
    floor: u8,
    others: Vec<Footprint>,
}

/// The cells of the grid: those the room leaves open and no other furnishing
/// covers (VA 0x101D06E0).
fn free_cells(floor: u8, others: &[Footprint]) -> Vec<(i8, i8)> {
    let (columns, rows) = ffxi_dat::furnishing::floor_cells(floor);
    (0..columns)
        .flat_map(|column| (0..rows).map(move |row| (column, row)))
        .filter(|&(column, row)| {
            !ffxi_dat::furnishing::floor_cell_closed(floor, column, row)
                && !others.iter().any(|other| other.contains(column, row))
        })
        .collect()
}

/// The square of each free cell as a line list, in Bevy space.
fn grid_mesh(floor: u8, others: &[Footprint]) -> Option<Mesh> {
    let corner = |column: i8, row: i8| {
        ffxi_dat::furnishing::cell_corner(floor, f32::from(column), f32::from(row))
            .map(|[x, y, z]| [x, -y + LIFT, -z])
    };
    let mut positions = Vec::new();
    for (column, row) in free_cells(floor, others) {
        let corners = [
            corner(column, row)?,
            corner(column + 1, row)?,
            corner(column + 1, row + 1)?,
            corner(column, row + 1)?,
        ];
        for side in 0..4 {
            positions.extend([corners[side], corners[(side + 1) % 4]]);
        }
    }
    Some(line_mesh(positions))
}

/// The cell lines of a `width` by `depth` footprint, centred on the origin.
fn cell_lines_mesh(width: i8, depth: i8) -> Mesh {
    let cell = ffxi_dat::furnishing::CELL;
    let (half_x, half_z) = (f32::from(width) * cell / 2.0, f32::from(depth) * cell / 2.0);
    let mut positions = Vec::new();
    for column in 0..=width {
        let x = f32::from(column) * cell - half_x;
        positions.extend([[x, 0.0, -half_z], [x, 0.0, half_z]]);
    }
    for row in 0..=depth {
        let z = f32::from(row) * cell - half_z;
        positions.extend([[-half_x, 0.0, z], [half_x, 0.0, z]]);
    }
    line_mesh(positions)
}

/// Each cell of a `width` by `depth` footprint as a square with a second one
/// inside it, centred on the origin.
fn cell_squares_mesh(width: i8, depth: i8) -> Mesh {
    let cell = ffxi_dat::furnishing::CELL;
    let (half_x, half_z) = (f32::from(width) * cell / 2.0, f32::from(depth) * cell / 2.0);
    let mut positions = Vec::new();
    for column in 0..width {
        for row in 0..depth {
            for inset in [0.0, CELL_INSET] {
                let west = f32::from(column) * cell - half_x + inset;
                let east = west + cell - 2.0 * inset;
                let north = f32::from(row) * cell - half_z + inset;
                let south = north + cell - 2.0 * inset;
                let corners = [
                    [west, 0.0, north],
                    [east, 0.0, north],
                    [east, 0.0, south],
                    [west, 0.0, south],
                ];
                for side in 0..4 {
                    positions.extend([corners[side], corners[(side + 1) % 4]]);
                }
            }
        }
    }
    line_mesh(positions)
}

/// The outlines of a wall slot as a line list, in the plane across x, centred
/// on the origin.
fn wall_frame_mesh(floor: u8, current: bool) -> Mesh {
    let frames: &[(f32, f32)] = match (floor, current) {
        (0, _) => &WALL_FRAMES,
        (_, true) => &UPPER_WALL_FRAMES,
        (_, false) => &UPPER_WALL_FRAMES[..1],
    };
    let mut positions = Vec::new();
    for &(width, height) in frames {
        let (z, y) = (width / 2.0, height / 2.0);
        let corners = [[0.0, -y, -z], [0.0, -y, z], [0.0, y, z], [0.0, y, -z]];
        for side in 0..4 {
            positions.extend([corners[side], corners[(side + 1) % 4]]);
        }
    }
    line_mesh(positions)
}

/// Where the outlines of `slot` stand, for its `position` in DAT units. The
/// mesh spans an east or west wall; an even rotation turns it to a north or
/// south wall.
fn wall_frame_pose(floor: u8, slot: u8, [x, y, z]: [f32; 3]) -> Transform {
    let centre = if floor == 0 {
        WALL_FRAME_HEIGHT
    } else {
        UPPER_WALL_FRAMES[0].1 / 2.0 - y
    };
    let even = ffxi_dat::furnishing::wall_rotation(floor, slot).is_some_and(|turns| turns % 2 == 0);
    let yaw = if even {
        std::f32::consts::FRAC_PI_2
    } else {
        0.0
    };
    Transform::from_xyz(x, centre, -z).with_rotation(Quat::from_rotation_y(yaw))
}

/// A line material that shows `tint` as it is. It blends so that the
/// always-on-top lines sort after the models.
fn overlay_material(tint: Color) -> StandardMaterial {
    StandardMaterial {
        base_color: tint,
        unlit: true,
        fog_enabled: false,
        alpha_mode: AlphaMode::Blend,
        cull_mode: None,
        ..default()
    }
}

/// A material that draws over every model, after the other translucent
/// meshes.
type OnTopMaterial = ExtendedMaterial<StandardMaterial, DrawOnTop>;

fn on_top_material(tint: Color) -> OnTopMaterial {
    ExtendedMaterial {
        base: StandardMaterial {
            depth_bias: ON_TOP_SORT_BIAS,
            ..overlay_material(tint)
        },
        extension: DrawOnTop {},
    }
}

/// Turns off the depth test, so the mesh is never hidden.
#[derive(Asset, AsBindGroup, TypePath, Debug, Clone, Default)]
pub struct DrawOnTop {}

impl MaterialExtension for DrawOnTop {
    fn specialize(
        _pipeline: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        _key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if let Some(depth) = descriptor.depth_stencil.as_mut() {
            depth.depth_compare = Some(CompareFunction::Always);
            depth.depth_write_enabled = Some(false);
            // The base material turns its sort bias into a depth bias, which
            // line meshes refuse. Without a depth test it changes nothing.
            depth.bias = DepthBiasState::default();
        }
        Ok(())
    }
}

/// The floor of the grid mesh, or the size of a footprint mesh, so a change
/// rebuilds the mesh.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
struct PartShape(i8, i8);

fn draw_layout_grid(
    mut commands: Commands,
    cursor: Res<MogLayoutCursor>,
    mut view: ResMut<MogLayoutView>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut on_top: ResMut<Assets<OnTopMaterial>>,
    mut parts: Query<(
        Entity,
        &LayoutPart,
        &mut Transform,
        &mut Visibility,
        &PartShape,
        Option<&GridCells>,
    )>,
) {
    let placing = cursor.footprint;
    let on_floor = placing.and_then(|footprint| footprint_on_floor(cursor.floor, footprint));
    let wall = cursor.wall.as_ref().and_then(|wall| {
        ffxi_dat::furnishing::wall_position(wall.room_model, cursor.floor, wall.slot)
    });
    let centre = match (on_floor, wall) {
        (Some((centre, _)), _) => Some(centre),
        (None, Some(position)) => view_point(position),
        (None, None) => cursor.focus,
    };
    let centre = room_view(centre.unwrap_or(Vec3::ZERO), cursor.floor);
    if view.centre != centre {
        view.centre = centre;
    }
    if view.upper_floor != (cursor.floor != 0) {
        view.upper_floor = cursor.floor != 0;
    }
    let mark = cursor.marker();
    if view.cursor_mark != mark {
        view.cursor_mark = mark;
    }
    let is_frame =
        |part: &LayoutPart| matches!(part, LayoutPart::WallFrame | LayoutPart::OtherWallFrame);
    if wall.is_some() && !parts.iter().any(|(_, part, ..)| is_frame(part)) {
        let slots = 0..ffxi_dat::furnishing::wall_slot_count(cursor.floor);
        let others = slots.map(|slot| (LayoutPart::OtherWallFrame, slot, GRID_TINT));
        for (part, slot, tint) in others.chain([(LayoutPart::WallFrame, 0, FREE_CELL_TINT)]) {
            let current = part == LayoutPart::WallFrame;
            commands.spawn((
                part,
                PartShape(slot as i8, 0),
                Mesh3d(meshes.add(wall_frame_mesh(cursor.floor, current))),
                MeshMaterial3d(on_top.add(on_top_material(tint))),
                Transform::IDENTITY,
                Visibility::Hidden,
            ));
        }
    }
    if placing.is_none() && parts.is_empty() {
        return;
    }
    let has_floor = parts.iter().any(|(_, part, ..)| !is_frame(part));
    if let (false, Some(footprint)) = (has_floor, placing) {
        spawn_parts(
            &mut commands,
            cursor.floor,
            &cursor.others,
            footprint,
            &mut meshes,
            &mut materials,
            &mut on_top,
        );
        return;
    }
    let refused = placing.is_some_and(|footprint| blocked(footprint, &cursor.others, cursor.floor));
    for (entity, part, mut transform, mut visibility, shape, grid) in &mut parts {
        let want_shape = match (part, placing) {
            (LayoutPart::Grid | LayoutPart::WallFrame | LayoutPart::OtherWallFrame, _)
            | (_, None) => *shape,
            (_, Some(footprint)) => PartShape(footprint.width, footprint.depth),
        };
        if let (Some(grid), Some(_)) = (grid, placing) {
            if grid.floor != cursor.floor || grid.others != cursor.others {
                if let Some(mesh) = grid_mesh(cursor.floor, &cursor.others) {
                    commands.entity(entity).insert((
                        Mesh3d(meshes.add(mesh)),
                        GridCells {
                            floor: cursor.floor,
                            others: cursor.others.clone(),
                        },
                    ));
                }
            }
        }
        if placing.is_some() && *shape != want_shape {
            let mesh = match part {
                LayoutPart::Cells => Some(cell_lines_mesh(want_shape.0, want_shape.1)),
                LayoutPart::RedCells => Some(cell_squares_mesh(want_shape.0, want_shape.1)),
                LayoutPart::Grid | LayoutPart::WallFrame | LayoutPart::OtherWallFrame => None,
            };
            if let Some(mesh) = mesh {
                commands
                    .entity(entity)
                    .insert((Mesh3d(meshes.add(mesh)), want_shape));
            }
        }
        let at_footprint = || on_floor.map(|(centre, _)| Transform::from_translation(centre));
        let pose = match part {
            LayoutPart::Grid => placing.map(|_| Transform::IDENTITY),
            LayoutPart::Cells => at_footprint().filter(|_| refused),
            LayoutPart::RedCells => at_footprint().filter(|_| !refused),
            LayoutPart::WallFrame => cursor
                .wall
                .as_ref()
                .zip(wall)
                .map(|(wall, position)| wall_frame_pose(cursor.floor, wall.slot, position)),
            LayoutPart::OtherWallFrame => cursor
                .wall
                .as_ref()
                .map(|wall| (wall, shape.0 as u8))
                .filter(|(wall, slot)| *slot != wall.slot)
                .and_then(|(wall, slot)| {
                    ffxi_dat::furnishing::wall_position(wall.room_model, cursor.floor, slot)
                        .map(|position| wall_frame_pose(cursor.floor, slot, position))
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
    others: &[Footprint],
    footprint: Footprint,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    on_top: &mut Assets<OnTopMaterial>,
) {
    let Some(grid) = grid_mesh(floor, others) else {
        return;
    };
    commands.spawn((
        LayoutPart::Grid,
        PartShape(0, 0),
        GridCells {
            floor,
            others: others.to_vec(),
        },
        Mesh3d(meshes.add(grid)),
        MeshMaterial3d(materials.add(overlay_material(GRID_TINT))),
        Transform::IDENTITY,
        Visibility::Hidden,
    ));
    let (width, depth) = (footprint.width, footprint.depth);
    for (part, tint, mesh) in [
        (LayoutPart::Cells, CELL_TINT, cell_lines_mesh(width, depth)),
        (
            LayoutPart::RedCells,
            FREE_CELL_TINT,
            cell_squares_mesh(width, depth),
        ),
    ] {
        commands.spawn((
            part,
            PartShape(width, depth),
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(on_top.add(on_top_material(tint))),
            Transform::IDENTITY,
            Visibility::Hidden,
        ));
    }
}

/// The root of the model of a stored furnishing at the cursor. Its MMB meshes
/// or prop actor are its children.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
struct LayoutPreview {
    item: u16,
}

/// The furnishing being placed as it would stand in the cursor's cell. A
/// mannequin that is not placed wears nothing
/// (vendor/server/src/map/packets/c2s/0x0fb_myroom_bankin.cpp takes its gear off).
fn cursor_placement(cursor: &MogLayoutCursor) -> Option<FurnishingPlacement> {
    let cell = cursor
        .footprint
        .map(|footprint| (footprint.column, footprint.row))
        .or_else(|| cursor.wall.as_ref().map(|wall| (wall.slot as i8, 0)));
    cursor
        .edit
        .zip(cell)
        .map(|(edit, (column, row))| FurnishingPlacement {
            container: edit.container,
            slot: edit.slot,
            item: edit.item,
            floor: cursor.floor,
            column,
            level: 0,
            row,
            rotation: cursor.rotation(),
            growth: 0,
            seed: 0,
            mannequin: edit
                .mannequin
                .map(|(race, pose)| kuluu_snapshot::Mannequin {
                    race,
                    pose,
                    look: [0; 9],
                }),
        })
}

/// Keeps one model of the stored furnishing at the cursor cell, drawn as a
/// placed one is. A mannequin's is the drawn mannequin, not the item's model.
fn show_layout_preview(
    mut commands: Commands,
    cursor: Res<MogLayoutCursor>,
    dat_root: Option<Res<kuluu_render_core::dat_root::SharedDatRoot>>,
    mut source: ResMut<FurnishingTableSource>,
    mut previews: Query<(Entity, &LayoutPreview, &mut Transform)>,
    placed: Query<&PlacedFurniture>,
) {
    let placed_stands = |placement: &FurnishingPlacement| {
        placed.iter().any(|furniture| {
            (furniture.0.container, furniture.0.slot) == (placement.container, placement.slot)
        })
    };
    // A placed furnishing is moved itself (`carry_placed_furnishing`).
    let placement = cursor_placement(&cursor).filter(|placement| !placed_stands(placement));
    let mut shown = false;
    for (entity, preview, _) in &previews {
        if placement.is_some_and(|placement| placement.item == preview.item) && !shown {
            shown = true;
        } else {
            commands.entity(entity).despawn();
        }
    }
    let Some(placement) = placement else {
        return;
    };
    let Some(Some(table)) = source.poll(dat_root.as_deref().and_then(|root| root.get())) else {
        return;
    };
    let room_model = cursor.wall.as_ref().map_or(0, |wall| wall.room_model);
    let Some((pose, file_id, _)) = placed_furnishing(&table, room_model, &placement) else {
        return;
    };
    if shown {
        for (_, preview, mut transform) in &mut previews {
            if preview.item == placement.item && *transform != pose {
                *transform = pose;
            }
        }
        return;
    }
    let Some(root) = dat_root.as_deref().and_then(|root| root.get()).cloned() else {
        return;
    };
    let mut preview = commands.spawn((
        LayoutPreview {
            item: placement.item,
        },
        kuluu_render_core::components::InGameEntity,
        pose,
        Visibility::default(),
    ));
    match placement.mannequin {
        Some(look) => preview.insert(PropActorLoad::mannequin(root, look)),
        None if is_skeleton_prop(placement.item) => {
            preview.insert(PropActorLoad::start(root, file_id))
        }
        None => preview.insert(LoadingFurnitureModel::start(root, file_id)),
    };
}

/// The placed furnishing that is off its cell, following the placement cursor.
#[derive(Resource, Debug, Default)]
struct CarriedFurnishing(Option<Carried>);

#[derive(Debug, Clone, Copy)]
struct Carried {
    entity: Entity,
    /// Where it stood when it was taken, to which a cancel returns it.
    placement: FurnishingPlacement,
    home: Transform,
}

/// Puts the plant of the flowerpot at `placement`'s slot over `pot`.
fn move_plant(
    plants: &mut Query<(&PlacedPlant, &mut Transform), Without<PlacedFurniture>>,
    placement: &FurnishingPlacement,
    pot: Transform,
) {
    let pose = plant_pose(pot);
    for (plant, mut transform) in plants {
        if (plant.0.container, plant.0.slot) == (placement.container, placement.slot)
            && *transform != pose
        {
            *transform = pose;
        }
    }
}

/// Rearrange moves a placed furnishing itself, as the reference did: a figure
/// or a bed followed the footprint, drawn as at rest, and none stayed at the
/// old cell
/// (docs/mannequin-carry-and-shadow-frame-readings-implement-d433-w136-20261226.json,
/// docs/mog-house-layout-live-check-implement-d433-w148-20261226.json).
/// After Enter it holds the new cell until the server's placement replaces the
/// old one.
fn carry_placed_furnishing(
    cursor: Res<MogLayoutCursor>,
    dat_root: Option<Res<kuluu_render_core::dat_root::SharedDatRoot>>,
    mut source: ResMut<FurnishingTableSource>,
    mut carried: ResMut<CarriedFurnishing>,
    mut drawn: Query<(Entity, &PlacedFurniture, &mut Transform), Without<PlacedPlant>>,
    mut plants: Query<(&PlacedPlant, &mut Transform), Without<PlacedFurniture>>,
) {
    let target = cursor
        .edit
        .filter(|edit| edit.from.is_some())
        .map(|edit| (edit.container, edit.slot))
        .or(cursor.confirmed);
    if let Some(old) = carried
        .0
        .filter(|old| Some((old.placement.container, old.placement.slot)) != target)
    {
        if let Ok((_, furniture, mut transform)) = drawn.get_mut(old.entity) {
            if furniture.0 == old.placement {
                *transform = old.home;
                move_plant(&mut plants, &old.placement, old.home);
            }
        }
        carried.0 = None;
    }
    let Some(placement) =
        cursor_placement(&cursor).filter(|p| Some((p.container, p.slot)) == target)
    else {
        return;
    };
    let Some((entity, furniture, mut transform)) = drawn.iter_mut().find(|(_, furniture, _)| {
        (furniture.0.container, furniture.0.slot) == (placement.container, placement.slot)
    }) else {
        return;
    };
    let Some(Some(table)) = source.poll(dat_root.as_deref().and_then(|root| root.get())) else {
        return;
    };
    // The room model places wall furnishings only.
    let room_model = cursor.wall.as_ref().map_or(0, |wall| wall.room_model);
    let Some((pose, ..)) = placed_furnishing(&table, room_model, &placement) else {
        return;
    };
    carried.0.get_or_insert(Carried {
        entity,
        placement: furniture.0,
        home: *transform,
    });
    if *transform != pose {
        *transform = pose;
    }
    move_plant(&mut plants, &placement, pose);
}

/// The colour byte the selected actor starts its pulse at, its step per
/// routine frame, the bounds it turns at and the value it restarts from below
/// the low one (`FFXiMain.dll` 30261102_0 VA 0x101CFFB0, 0x101CFED0).
const PULSE_START: i32 = 0x80;
const PULSE_STEP: i32 = 8;
const PULSE_LOW: i32 = 0x20;
const PULSE_HIGH: i32 = 0xFF;
const PULSE_RESTART: i32 = 0x40;

/// The colour of a pulse `frames` routine frames after it started.
fn pulse_colour(frames: u32) -> PropActorColour {
    let (mut value, mut step) = (PULSE_START, -PULSE_STEP);
    for _ in 0..frames {
        value += step;
        if value < PULSE_LOW {
            (value, step) = (PULSE_RESTART, PULSE_STEP);
        } else if value > PULSE_HIGH {
            (value, step) = (PULSE_HIGH, -PULSE_STEP);
        }
    }
    PropActorColour(value as u8)
}

/// The frames of one pulse before it first restarts, and of each cycle after.
const PULSE_LEAD_FRAMES: u32 = 13;
const PULSE_CYCLE_FRAMES: u32 = 52;

/// The pulsing furnishing: whether it is being placed, which it is, and when
/// the pulse started in seconds.
type PulseClock = Option<(bool, (u8, u8), f32)>;

/// Pulses the brightness of the selected or carried mannequin. A new selection
/// or placement starts the pulse again; a step of the placement cursor does
/// not. The reference pulsed no other furnishing that was observed: a carried
/// bed stayed steady.
fn pulse_selected_mannequin(
    mut commands: Commands,
    time: Res<Time>,
    cursor: Res<MogLayoutCursor>,
    mut clock: Local<PulseClock>,
    placed: Query<(Entity, &PlacedFurniture, Option<&PropActorColour>)>,
    previews: Query<(Entity, Option<&PropActorColour>), With<LayoutPreview>>,
) {
    let placing = cursor.edit.is_some();
    let target = cursor
        .edit
        .map(|edit| (edit.container, edit.slot))
        .or(cursor.object);
    let now = time.elapsed_secs();
    *clock = target.map(|target| {
        clock
            .filter(|&(was_placing, was, _)| (was_placing, was) == (placing, target))
            .unwrap_or((placing, target, now))
    });
    let frames = clock.map_or(0, |(.., start)| ((now - start) * ROUTINE_FPS) as u32);
    let pulse = pulse_colour(match frames.checked_sub(PULSE_LEAD_FRAMES) {
        Some(past) => PULSE_LEAD_FRAMES + past % PULSE_CYCLE_FRAMES,
        None => frames,
    });
    let mut paint = |entity, held: Option<&PropActorColour>, colour: PropActorColour| {
        if held.copied().unwrap_or(PropActorColour::NEUTRAL) != colour {
            commands.entity(entity).insert(colour);
        }
    };
    for (entity, furniture, held) in &placed {
        if furniture.0.mannequin.is_none() {
            continue;
        }
        let selected = target == Some((furniture.0.container, furniture.0.slot));
        let colour = if selected {
            pulse
        } else {
            PropActorColour::NEUTRAL
        };
        paint(entity, held, colour);
    }
    // Only a mannequin's preview is an actor, and only an actor reads the colour.
    for (entity, held) in &previews {
        paint(entity, held, pulse);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The reference's Escape from a carried Maple Table selected the armor box
    /// under it, not the bed that was selected before.
    #[test]
    fn a_cancelled_carry_selects_the_furnishing_nearest_to_it() {
        let at = |x: f32, z: f32| CursorObject {
            position: [x, 0.0, z],
            wall_rotation: None,
            half: [0.0, 0.0],
            level: 0,
            carries: false,
        };
        let objects = [((1, 2), at(-4.0, -2.0)), ((1, 10), at(1.0, 1.0))];
        let carried = Vec3::new(0.8, 2.0, -1.2);
        assert_eq!(nearest_object(&objects, carried), Some((1, 10)));
        assert_eq!(
            nearest_object(&objects, Vec3::new(-3.0, 2.0, 2.0)),
            Some((1, 2))
        );
        assert_eq!(nearest_object(&[], carried), None);
    }

    const BED: Footprint = Footprint {
        column: 8,
        row: 9,
        width: 4,
        depth: 6,
    };

    /// The reference started a mannequin from storage on the selected bed's
    /// cell, and a 4x6 bed in an empty room at column 7.
    #[test]
    fn a_new_placement_starts_centred_on_the_selected_furnishing() {
        assert_eq!(start_cell(None, 4, 6, 0), (7, 9));
        assert_eq!(start_cell(None, 3, 5, 0), (8, 10));
        assert_eq!(start_cell(Some((0, 6)), 2, 1, 0), (0, 6));
        assert_eq!(start_cell(Some((5, 8)), 3, 2, 0), (4, 7));
        assert_eq!(start_cell(Some((19, 25)), 4, 6, 1), (16, 20));
    }

    #[test]
    fn the_view_point_keeps_its_height_inside_the_room() {
        let at = view_point([9.0, -1.5, -8.0]).unwrap();
        assert_eq!(at, Vec3::new(9.0, 1.5, 8.0));
        assert_eq!(room_view(at, 0), Vec3::new(4.0, 1.5, 5.0));
        assert_eq!(room_view(at, 1), Vec3::new(4.0, 1.5, 6.0));
    }

    #[test]
    fn the_cursor_stops_at_the_grid_edges() {
        let west = step(BED, -20, 0, 0);
        assert_eq!((west.column, west.row), (0, 9));
        let north_east = step(BED, 20, 20, 0);
        assert_eq!((north_east.column, north_east.row), (16, 18));
        let south = step(BED, 0, -1, 0);
        assert_eq!((south.column, south.row), (8, 8));
        assert_eq!(step(BED, 0, 20, 1).row, 20);
    }

    #[test]
    fn closed_cells_and_other_furnishings_block_enter() {
        assert!(blocked(BED, &[], 0));
        assert!(!blocked(BED, &[], 1));
        let beside = Footprint { column: 2, ..BED };
        assert!(!blocked(beside, &[], 0));
        assert!(blocked(Footprint { column: 3, ..BED }, &[], 0));
        assert!(!blocked(Footprint { row: 18, ..BED }, &[], 0));
        let placed = Footprint {
            column: 0,
            row: 12,
            width: 3,
            depth: 5,
        };
        assert!(blocked(beside, &[placed], 0));
        assert!(!blocked(step(beside, 0, -4, 0), &[placed], 0));
    }

    #[test]
    fn the_grid_leaves_out_closed_and_furnished_cells() {
        let bed = Footprint {
            column: 0,
            row: 6,
            width: 4,
            depth: 6,
        };
        let cells = free_cells(0, &[bed]);
        assert_eq!(cells.len(), 20 * 24 - 8 * 18 - 4 * 6);
        for closed in [(6, 0), (13, 17), (0, 6), (3, 11)] {
            assert!(!cells.contains(&closed), "{closed:?}");
        }
        for free in [(5, 0), (14, 0), (6, 18), (4, 6), (0, 12)] {
            assert!(cells.contains(&free), "{free:?}");
        }
        assert_eq!(free_cells(1, &[]).len(), 20 * 26);
    }

    /// The reference's selected mannequin went darker, brighter than rest and
    /// back, about once a second.
    #[test]
    fn the_pulse_turns_at_its_bounds_and_repeats() {
        assert_eq!(pulse_colour(0), PropActorColour::NEUTRAL);
        assert_eq!(pulse_colour(1), PropActorColour(0x78));
        assert_eq!(pulse_colour(12), PropActorColour(0x20));
        assert_eq!(pulse_colour(PULSE_LEAD_FRAMES), PropActorColour(0x40));
        assert_eq!(pulse_colour(PULSE_LEAD_FRAMES + 24), PropActorColour(0xFF));
        let cycle = |frame| pulse_colour(PULSE_LEAD_FRAMES + frame);
        assert_eq!(cycle(0), cycle(PULSE_CYCLE_FRAMES));
        assert!((1..PULSE_CYCLE_FRAMES).all(|frame| cycle(frame) != cycle(0)));
    }

    #[test]
    fn enter_leaves_the_placed_furnishing_selected() {
        let object = |slot| {
            let object = CursorObject {
                position: [0.0; 3],
                wall_rotation: None,
                half: [0.3; 2],
                level: 0,
                carries: false,
            };
            ((1, slot), object)
        };
        let (bed, placed) = (object(1), object(2));
        let pick = |objects: &[_], seen: &[_], previous| {
            object_under_cursor(objects, seen, [Some(placed.0), None, Some(previous)])
        };
        // Until the server's placement arrives the bed keeps the cursor.
        assert_eq!(pick(&[bed], &[], bed.0), Some(bed.0));
        assert_eq!(pick(&[bed, placed], &[bed], bed.0), Some(placed.0));
        // A later step off the placed furnishing stays.
        assert_eq!(pick(&[bed, placed], &[bed, placed], bed.0), Some(bed.0));
    }

    #[test]
    fn the_mark_stands_over_the_furnishing_being_placed() {
        let cursor = rearranging(1);
        let at = cursor.marker().expect("a mark");
        let (centre, _) = footprint_on_floor(0, cursor.footprint.unwrap()).unwrap();
        assert_eq!((at.x, at.z), (centre.x, centre.z));
        assert!((at.y - CURSOR_MARK_HEIGHT).abs() < 1e-6, "{}", at.y);
    }

    #[test]
    fn the_cursor_refuses_a_blocked_target() {
        let mut cursor = MogLayoutCursor {
            footprint: Some(BED),
            ..Default::default()
        };
        assert_eq!(cursor.target(), None);
        cursor.step(-6, 0);
        assert_eq!(
            cursor.target(),
            Some(LayoutCell {
                column: 2,
                row: 9,
                rotation: 0
            })
        );
    }

    #[test]
    fn an_odd_rotation_swaps_the_footprint_edges() {
        let bed = ffxi_dat::furnishing::FurnishingRecord {
            flags: 0,
            item: 0,
            width: 4,
            depth: 6,
            height: 0,
        };
        assert_eq!(footprint_at(bed, 8, 9, 0), BED);
        let turned = footprint_at(bed, 8, 9, 1);
        assert_eq!((turned.width, turned.depth), (6, 4));
        let twice = footprint_at(bed, 8, 9, 2);
        assert_eq!((twice.width, twice.depth), (4, 6));
    }

    #[test]
    fn rearrange_keeps_the_stored_rotation() {
        let from = LayoutCell {
            column: 0,
            row: 9,
            rotation: 3,
        };
        let cursor = MogLayoutCursor {
            edit: Some(LayoutEdit {
                container: 0,
                slot: 1,
                item: 2,
                from: Some(from),
                mannequin: None,
            }),
            footprint: Some(step(BED, -8, 0, 0)),
            ..Default::default()
        };
        assert_eq!(cursor.rotation(), 3);
        assert_eq!(cursor.target(), Some(from));
    }

    #[test]
    fn the_grid_spans_the_floor_around_the_room_centre() {
        let mesh = grid_mesh(0, &[]).unwrap();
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
        // A 4x6 footprint at column 8 is centred on the room centre.
        let (centre, size) = footprint_on_floor(0, BED).unwrap();
        assert!(centre.x.abs() < 1e-4 && centre.z.abs() < 1e-4);
        assert!(size.abs_diff_eq(Vec2::new(2.4, 3.6), 1e-4));
    }

    /// A wall furnishing moves between wall slots, takes the slot's facing and
    /// cannot take a slot another wall furnishing holds.
    #[test]
    fn a_wall_cursor_steps_slots_and_refuses_a_taken_one() {
        let mut cursor = MogLayoutCursor {
            wall: Some(WallCursor {
                slot: 3,
                room_model: 0x101,
                taken: vec![4],
            }),
            ..Default::default()
        };
        cursor.step(1, 0);
        assert_eq!(
            cursor.target(),
            Some(LayoutCell {
                column: 0,
                row: 0,
                rotation: 1,
            })
        );
        cursor.step(-1, 0);
        assert_eq!(cursor.wall.as_ref().map(|wall| wall.slot), Some(4));
        assert_eq!(cursor.target(), None);
        cursor.step(0, -1);
        assert_eq!(cursor.target().map(|cell| cell.rotation), Some(3));
    }

    /// A new wall placement opens on slot 0 even while another clock holds it,
    /// where Enter is refused
    /// (docs/reference-search-lists-party-pick-mog-wall-implement-084c-w372-20261225.json).
    #[test]
    fn a_new_wall_placement_opens_on_slot_zero_even_when_held() {
        // Item 3706, a Vana'clock, is the wall row at index 0x27A.
        let item = 0x0E7A;
        let mut body = vec![0u8; 0x400 * 8];
        body[0x27A * 8..0x27B * 8].copy_from_slice(&[1, 0, 0x7A, 0x0E, 1, 1, 0xF0, 0]);
        let mut dat = b"furn".to_vec();
        let units = (16 + body.len()) / 16;
        dat.extend_from_slice(&(0x59u32 | (units as u32) << 7).to_le_bytes());
        dat.extend_from_slice(&[0; 8]);
        dat.extend_from_slice(&body);
        let table = ffxi_dat::furnishing::FurnishingTable::parse(&dat).unwrap();
        let held = FurnishingPlacement {
            container: 0,
            slot: 1,
            item,
            floor: 0,
            column: 0,
            level: 0,
            row: 0,
            rotation: 0,
            growth: 0,
            seed: 0,
            mannequin: None,
        };
        let snapshot = SceneSnapshot {
            furnishings: vec![held],
            myroom: Some(kuluu_snapshot::MyRoom {
                model: 0x101,
                sub_map: 0,
            }),
            ..Default::default()
        };
        let edit = LayoutEdit {
            container: 0,
            slot: 2,
            item,
            from: None,
            mannequin: None,
        };
        let wall = wall_cursor(&table, &snapshot, edit);
        assert_eq!(wall.slot, 0);
        assert_eq!(wall.taken, [0]);
        let cursor = MogLayoutCursor {
            wall: Some(wall),
            ..Default::default()
        };
        assert_eq!(cursor.target(), None);
    }

    /// The wall slots drawn with an outline other than the cursor's, for a
    /// ground-floor cursor on `slot` with `taken` slots held.
    fn outlined_other_slots(slot: u8, taken: Vec<u8>) -> Vec<i8> {
        let mut app = App::new();
        app.insert_resource(Assets::<Mesh>::default())
            .insert_resource(Assets::<StandardMaterial>::default())
            .insert_resource(Assets::<OnTopMaterial>::default())
            .insert_resource(MogLayoutView::default())
            .insert_resource(MogLayoutCursor {
                wall: Some(WallCursor {
                    slot,
                    room_model: 0x101,
                    taken,
                }),
                ..Default::default()
            })
            .add_systems(Update, draw_layout_grid);
        // The first update spawns the frames and the second poses them.
        app.update();
        app.update();
        let world = app.world_mut();
        let mut frames = world.query::<(&LayoutPart, &PartShape, &Visibility)>();
        let mut shown: Vec<i8> = frames
            .iter(world)
            .filter(|(part, _, visibility)| {
                !matches!(part, LayoutPart::WallFrame) && **visibility == Visibility::Visible
            })
            .map(|(_, shape, _)| shape.0)
            .collect();
        shown.sort_unstable();
        shown
    }

    /// The reference outlines the wall slots around the cursor whether a
    /// furnishing holds them or not
    /// (docs/mog-layout-wall-outline-list-colour-reference-implement-084c-w315-20261224.json).
    #[test]
    fn the_wall_cursor_outlines_held_and_free_slots_alike() {
        assert_eq!(outlined_other_slots(4, vec![2, 3]), [0, 1, 2, 3]);
        assert_eq!(outlined_other_slots(3, vec![2, 3]), [0, 1, 2, 4]);
        assert_eq!(outlined_other_slots(0, vec![0, 1, 2, 3, 4]), [1, 2, 3, 4]);
    }

    /// A table whose item 256 stands on three by two cells.
    fn mannequin_table() -> ffxi_dat::furnishing::FurnishingTable {
        let mut body = vec![0u8; 0x400 * 8];
        body[0x100 * 8..0x101 * 8].copy_from_slice(&[0, 0, 0, 1, 3, 2, 0x46, 0]);
        let mut dat = b"furn".to_vec();
        let units = (16 + body.len()) / 16;
        dat.extend_from_slice(&(0x59u32 | (units as u32) << 7).to_le_bytes());
        dat.extend_from_slice(&[0; 8]);
        dat.extend_from_slice(&body);
        ffxi_dat::furnishing::FurnishingTable::parse(&dat).unwrap()
    }

    fn placed_mannequin() -> FurnishingPlacement {
        FurnishingPlacement {
            container: 1,
            slot: 11,
            item: 256,
            floor: 0,
            column: 4,
            level: 0,
            row: 8,
            rotation: 1,
            growth: 0,
            seed: 0,
            mannequin: Some(kuluu_snapshot::Mannequin {
                race: 8,
                pose: 2,
                look: [1; 9],
            }),
        }
    }

    fn rearranging(column: i8) -> MogLayoutCursor {
        let placed = placed_mannequin();
        MogLayoutCursor {
            edit: Some(LayoutEdit {
                container: placed.container,
                slot: placed.slot,
                item: placed.item,
                from: Some(LayoutCell {
                    column: placed.column,
                    row: placed.row,
                    rotation: placed.rotation,
                }),
                mannequin: Some((8, 2)),
            }),
            footprint: Some(Footprint {
                column,
                row: placed.row,
                width: 3,
                depth: 2,
            }),
            ..Default::default()
        }
    }

    /// The pose of the placed mannequin's cell at `column`.
    fn mannequin_pose(column: i8) -> Transform {
        let placement = FurnishingPlacement {
            column,
            ..placed_mannequin()
        };
        placed_furnishing(&mannequin_table(), 0, &placement)
            .expect("a pose")
            .0
    }

    #[test]
    fn rearrange_carries_the_drawn_mannequin_and_cancel_returns_it() {
        let mut app = App::new();
        app.init_resource::<CarriedFurnishing>()
            .insert_resource(FurnishingTableSource::Ready(Some(std::sync::Arc::new(
                mannequin_table(),
            ))))
            .insert_resource(rearranging(4))
            .add_systems(Update, carry_placed_furnishing);
        let home = mannequin_pose(4);
        let entity = app
            .world_mut()
            .spawn((PlacedFurniture(placed_mannequin()), home))
            .id();
        let at = |app: &App| *app.world().get::<Transform>(entity).unwrap();

        app.insert_resource(rearranging(9));
        app.update();
        assert_eq!(at(&app), mannequin_pose(9));
        assert_ne!(at(&app), home);

        app.insert_resource(MogLayoutCursor::default());
        app.update();
        assert_eq!(at(&app), home, "cancel");

        app.insert_resource(rearranging(9));
        app.update();
        app.insert_resource(MogLayoutCursor {
            confirmed: Some((1, 11)),
            ..Default::default()
        });
        app.update();
        assert_eq!(at(&app), mannequin_pose(9), "held until the server answers");

        app.insert_resource(MogLayoutCursor::default());
        app.update();
        assert_eq!(at(&app), home, "the view closed with no answer");
    }

    /// A furnishing that is no mannequin moves itself too, with its plant.
    #[test]
    fn rearrange_carries_the_furnishing_and_its_plant_without_a_copy() {
        let pot = FurnishingPlacement {
            mannequin: None,
            ..placed_mannequin()
        };
        let carrying = |column| {
            let mut cursor = rearranging(column);
            cursor.edit = cursor.edit.map(|edit| LayoutEdit {
                mannequin: None,
                ..edit
            });
            cursor
        };
        let mut app = App::new();
        app.init_resource::<CarriedFurnishing>()
            .insert_resource(FurnishingTableSource::Ready(Some(std::sync::Arc::new(
                mannequin_table(),
            ))))
            .insert_resource(carrying(9))
            .add_systems(Update, (show_layout_preview, carry_placed_furnishing));
        let home = mannequin_pose(4);
        let entity = app.world_mut().spawn((PlacedFurniture(pot), home)).id();
        let plant = app
            .world_mut()
            .spawn((PlacedPlant(pot), plant_pose(home)))
            .id();
        let at = |app: &App, entity| *app.world().get::<Transform>(entity).unwrap();
        app.update();
        assert_eq!(at(&app, entity), mannequin_pose(9));
        assert_eq!(at(&app, plant), plant_pose(mannequin_pose(9)));
        let copies = app
            .world_mut()
            .query::<&LayoutPreview>()
            .iter(app.world())
            .count();
        assert_eq!(copies, 0);

        app.insert_resource(MogLayoutCursor::default());
        app.update();
        assert_eq!(at(&app, entity), home);
        assert_eq!(at(&app, plant), plant_pose(home));
    }

    #[test]
    fn the_lines_show_the_references_colours_without_fog_or_blending_in() {
        for (tint, bytes) in [
            (GRID_TINT, [96, 96, 255, 255]),
            (CELL_TINT, [96, 96, 96, 255]),
            (FREE_CELL_TINT, [255, 128, 128, 255]),
        ] {
            let material = overlay_material(tint);
            assert_eq!(material.base_color.to_srgba().to_u8_array(), bytes);
            assert!(material.unlit && !material.fog_enabled);
        }
    }

    #[test]
    fn the_selection_survives_dressing_a_mannequin() {
        use kuluu_snapshot::{DialogState, MogHouseMenuLevel, MyRoom, MOG_MENU_NPC_ID};
        let frame = |level: MogHouseMenuLevel| SceneState {
            snapshot: SceneSnapshot {
                dialog: Some(DialogState {
                    npc_id: MOG_MENU_NPC_ID,
                    prompt: Some(level.prompt().to_string()),
                    ..Default::default()
                }),
                furnishings: vec![
                    FurnishingPlacement {
                        slot: 2,
                        column: 0,
                        ..placed_mannequin()
                    },
                    placed_mannequin(),
                ],
                myroom: Some(MyRoom {
                    model: 0x0101,
                    sub_map: 0,
                }),
                ..Default::default()
            },
            ..Default::default()
        };
        let mut app = App::new();
        app.add_plugins(bevy::MinimalPlugins)
            .init_resource::<MogLayoutCursor>()
            .insert_resource(FurnishingTableSource::Ready(Some(std::sync::Arc::new(
                mannequin_table(),
            ))))
            .insert_resource(frame(MogHouseMenuLevel::LayoutPlace))
            .add_systems(Update, sync_layout_cursor);
        app.update();
        app.world_mut().resource_mut::<MogLayoutCursor>().object = Some((1, 11));
        for level in [
            MogHouseMenuLevel::MannequinEquip,
            MogHouseMenuLevel::MannequinPick,
        ] {
            app.insert_resource(frame(level));
            app.update();
            let cursor = app.world().resource::<MogLayoutCursor>();
            assert_eq!(cursor.object, None, "no arrow over the close view");
        }
        app.insert_resource(frame(MogHouseMenuLevel::LayoutPlace));
        app.update();
        let cursor = app.world().resource::<MogLayoutCursor>();
        assert_eq!(cursor.object, Some((1, 11)));
    }

    #[test]
    fn a_stored_mannequin_is_previewed_in_its_race_and_pose_wearing_nothing() {
        let mut cursor = rearranging(4);
        cursor.edit = cursor.edit.map(|edit| LayoutEdit { from: None, ..edit });
        let placement = cursor_placement(&cursor).expect("a placement");
        assert_eq!(
            placement.mannequin,
            Some(kuluu_snapshot::Mannequin {
                race: 8,
                pose: 2,
                look: [0; 9],
            })
        );
        assert_eq!(placement.rotation, 0);
        assert_eq!(cursor_placement(&rearranging(4)).unwrap().rotation, 1);
    }
}
