//! Mog House furnishing footprints and floor placement.
//!
//! The reference loads [`FURNISHING_DATA_FILE_ID`] when a Mog House opens and
//! reads its [`FURNISHING_TABLE_KIND`] chunk: one 8-byte record per
//! furnishing item. It places a floor furnishing from the record's footprint
//! and the cell stored in the item's extdata. The layout below was read from
//! `FFXiMain.dll` 30261102_0 (VA 0x101D46FE loads the file, VA 0x101CF360
//! places a floor item, VA 0x101CF520 sets its yaw); the table bytes come from
//! the install at run time.

use crate::walk;

/// DAT file holding the Mog House room data, including the furnishing table.
/// `ROM/74/21.DAT` on game 30261102_0.
pub const FURNISHING_DATA_FILE_ID: u32 = 0x809A;

/// Chunk kind of the furnishing table (`furn`) in [`FURNISHING_DATA_FILE_ID`].
pub const FURNISHING_TABLE_KIND: u8 = 0x59;

/// Chunk kind of the plant model table in [`FURNISHING_DATA_FILE_ID`]. It
/// holds a u32 seed kind count and one u32 offset per kind. Each offset leads
/// to a u32 stage count and one u32 static-model word per growth stage (VA
/// 0x101D7490).
pub const PLANT_TABLE_KIND: u8 = 0x5B;

/// The plant table's word for a stage without a model.
const PLANT_NONE: u32 = 999;

const RECORD_LEN: usize = 8;

/// Items from this id share the table with the low range, offset down by
/// [`HIGH_RANGE_SHIFT`].
const HIGH_RANGE_START: u16 = 0xE00;
const HIGH_RANGE_SHIFT: u16 = 0xC00;

/// Record flag bit 0 marks a wall furnishing, which takes a wall slot instead
/// of a floor cell.
const FLAG_WALL: u8 = 0x01;

/// Record flag bit 1 marks a furnishing that others can stand on (VA
/// 0x101D01C0, 0x101D0350).
const FLAG_SURFACE: u8 = 0x02;

/// Record flag bit 2 marks a furnishing that can stand on another one (VA
/// 0x101D01D0, 0x101D06E0).
const FLAG_STACKABLE: u8 = 0x04;

/// Record flag bit 3 marks a flowerpot, which draws a plant (VA 0x101D01E0).
const FLAG_FLOWERPOT: u8 = 0x08;

/// Edge of one floor cell, in DAT units.
pub const CELL: f32 = 0.6;
/// One level step, in DAT units. DAT space points Y down, so a higher level
/// has a smaller Y.
pub const LEVEL_STEP: f32 = 0.1;

/// DAT-space y of the top of a furnishing's solid box, relative to its
/// origin: 1.0 above it, whatever the model's height (VA 0x1016EB50).
const SOLID_TOP_Y: f32 = -1.0;

/// One height unit of a record's height word, in DAT units (VA 0x101CE980).
pub const HEIGHT_UNIT: f32 = 0.01;

/// A furnishing whose origin is below this DAT-space y, so raised above it,
/// does not block the player. The reference skips it in the movement contact
/// pass (VA 0x1016FF00).
const COLLISION_FLOOR_Y: f32 = -0.1;

/// Mannequins (0x100..=0x107) and the other items the reference builds as
/// skeleton actors. Its movement contact pass tests only model actors, so they
/// do not block (VA 0x101CE980, 0x1016FF00).
const SKELETON_FURNISHINGS: std::ops::RangeInclusive<u16> = 0x100..=0x12B;

/// Items the reference draws as mannequins (item type 14), dressed from their
/// extdata.
const MANNEQUINS: std::ops::RangeInclusive<u16> = 0x100..=0x107;

/// Whether `item` is drawn as a mannequin.
pub fn is_mannequin(item: u16) -> bool {
    MANNEQUINS.contains(&item)
}

/// The first motion file of each playable race's mannequin poses, race 1
/// first; the files are those of the install.
const MANNEQUIN_MOTION_FILES: [u32; 8] = [10088, 13264, 16440, 19616, 22792, 23016, 26192, 29368];

/// The clip the reference plays for pose 8.
const HURRAY_CLIP: u8 = 6;

/// The race a mannequin draws as. The reference's mannequin motion table opens
/// with the Hume male files twice, for race 0 and race 1, and its reader takes
/// race 1 from 9 up. The extdata byte decides;
/// the item does not.
pub fn mannequin_drawn_race(race: u8) -> u8 {
    if (1..=8).contains(&race) {
        race
    } else {
        1
    }
}

/// The motion file and clip number of `pose` for `race`. The clip number names
/// the clips `mq{clip}{part}`: the low three bits of the pose byte pick it and
/// the rest pick the file after the race's first (`FFXiMain.dll` 30261102_0 VA
/// 0x101CE980, names at VA 0x1037F0F0).
pub fn mannequin_pose_clip(race: u8, pose: u8) -> (u32, u8) {
    let base = MANNEQUIN_MOTION_FILES[usize::from(mannequin_drawn_race(race) - 1)];
    let clip = if pose == 8 { HURRAY_CLIP } else { pose & 7 };
    (base + u32::from(pose >> 3), clip)
}

/// Whether the reference draws `item` as a skeleton model from its static
/// model file, such as a statue or a campfire (VA 0x101CE980). Mannequins are
/// skeleton actors too, but their look comes from the item's extdata.
pub fn is_skeleton_prop(item: u16) -> bool {
    SKELETON_FURNISHINGS.contains(&item) && !MANNEQUINS.contains(&item)
}

/// The ground-floor room models whose furniture blocks movement
/// (VA 0x100F9790).
const SOLID_GROUND_ROOM_MODELS: std::ops::RangeInclusive<u16> = 0x121..=0x123;

/// Whether placed furniture blocks the player in the room of `room_model` on
/// `floor`: every second floor, and the ground floor of the home-nation city
/// rooms (VA 0x10094190, 0x100F9790).
pub fn room_blocks_movement(room_model: u16, floor: u8) -> bool {
    floor != 0 || SOLID_GROUND_ROOM_MODELS.contains(&room_model)
}

/// The room model whose ground-floor wall slots stand further from the wall
/// (VA 0x101CE460).
const NARROW_WALL_ROOM_MODEL: u16 = 0x121;

/// The number of wall slots on the ground floor.
pub const GROUND_WALL_SLOT_COUNT: u8 = GROUND_WALL_SLOTS.len() as u8;

/// The five ground-floor wall slots as (x sign, z), in slot order.
const GROUND_WALL_SLOTS: [(f32, f32); 5] = [
    (1.0, 4.55),
    (1.0, -4.8),
    (-1.0, -4.8),
    (-1.0, 0.0),
    (-1.0, 4.55),
];
const GROUND_WALL_X: f32 = 6.5;
const GROUND_WALL_X_NARROW: f32 = 6.233;
const GROUND_WALL_Y: f32 = -3.0;

/// The second floor's wall slots stack four heights at each place along a
/// wall (VA 0x10338F44).
const UPPER_WALL_HEIGHTS: [f32; 4] = [-5.6, -3.2, -2.5, -1.8];
const UPPER_WALL_PLACES: [f32; 9] = [-6.2, -5.15, -4.1, -1.0, 0.0, 1.0, 4.1, 5.15, 6.2];
const UPPER_SIDE_WALL: f32 = 6.2;
const UPPER_END_WALL: f32 = 8.0;

/// DAT-space position of wall `slot` on `floor` in the room of
/// `room_model`. `None` for an unknown floor or slot.
fn wall_slot(room_model: u16, floor: u8, slot: u8) -> Option<[f32; 3]> {
    let slot = usize::from(slot);
    match floor {
        0 => {
            let &(sign, z) = GROUND_WALL_SLOTS.get(slot)?;
            let x = if room_model == NARROW_WALL_ROOM_MODEL {
                GROUND_WALL_X_NARROW
            } else {
                GROUND_WALL_X
            };
            Some([sign * x, GROUND_WALL_Y, z])
        }
        1 => {
            // Slots run along the west wall, the north wall, the east wall
            // and then the south wall.
            let places = UPPER_WALL_PLACES.len();
            let (place, height) = (slot / 4, UPPER_WALL_HEIGHTS[slot % 4]);
            let ends = [-4.0, 0.0, 4.0];
            let (x, z) = if place < places {
                (-UPPER_SIDE_WALL, UPPER_WALL_PLACES[place])
            } else if place < places + ends.len() {
                (ends[place - places], UPPER_END_WALL)
            } else if place < 2 * places + ends.len() {
                (
                    UPPER_SIDE_WALL,
                    UPPER_WALL_PLACES[place - places - ends.len()],
                )
            } else {
                let south = [-4.0, 4.0];
                (
                    *south.get(place - 2 * places - ends.len())?,
                    -UPPER_END_WALL,
                )
            };
            Some([x, height, z])
        }
        _ => None,
    }
}

/// DAT-space position of wall `slot` on the ground floor of the room of
/// `room_model`.
pub fn ground_wall_position(room_model: u16, slot: u8) -> Option<[f32; 3]> {
    wall_slot(room_model, 0, slot)
}

/// The facing, in quarter turns, the layout editor gives ground-floor wall
/// `slot`: 1 on the east wall and 3 on the west wall.
pub fn ground_wall_rotation(slot: u8) -> Option<i8> {
    GROUND_WALL_SLOTS
        .get(usize::from(slot))
        .map(|&(sign, _)| if sign > 0.0 { 1 } else { 3 })
}

/// The ground-floor wall slot the cursor moves to from `slot`. `east` and
/// `north` are the arrow pressed, as -1, 0 or 1. Up and Down move along one
/// wall. Left and Right cross to the nearest slot of the other wall. The
/// cursor stays where no slot lies that way. The pinned reference showed
/// these moves from the 1F slots 3, 0 and 4
/// (docs/mog-house-mannequin-dress-paired-implement-1462-w84-20261223.json).
pub fn ground_wall_step(slot: u8, east: i8, north: i8) -> u8 {
    let Some(&(wall, z)) = GROUND_WALL_SLOTS.get(usize::from(slot)) else {
        return slot;
    };
    let others = GROUND_WALL_SLOTS.iter().enumerate();
    let target = if north != 0 {
        let toward = f32::from(north.signum());
        others
            .filter(|(_, &(x, other))| x == wall && (other - z) * toward > 0.0)
            .min_by(|a, b| (a.1 .1 - z).abs().total_cmp(&(b.1 .1 - z).abs()))
    } else if f32::from(east) * wall < 0.0 {
        others
            .filter(|(_, &(x, _))| x != wall)
            .min_by(|a, b| (a.1 .1 - z).abs().total_cmp(&(b.1 .1 - z).abs()))
    } else {
        None
    };
    target.map_or(slot, |(index, _)| index as u8)
}

/// The arrow of a wall slot step: Up, Right, Down or Left in the layout view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WallArrow {
    Up,
    Right,
    Down,
    Left,
}

/// The wall slot the reference moves to from second-floor `slot`, the rule of
/// its adjacency table (`FFXiMain.dll` 30261102_0 VA 0x1037E8B8, 92 rows).
/// Slots run in fours, the highest first, so a step toward the floor on a side
/// wall ends on the opposite side wall. The cursor stays where no slot lies
/// that way.
fn upper_wall_step(slot: u8, arrow: WallArrow) -> u8 {
    const WEST: u8 = 0;
    const NORTH: u8 = 36;
    const EAST: u8 = 48;
    const SOUTH: u8 = 84;
    const END: u8 = 92;
    const SIDE_PLACES: u8 = 9;
    if slot >= END {
        return slot;
    }
    let start = match slot {
        s if s < NORTH => WEST,
        s if s < EAST => NORTH,
        s if s < SOUTH => EAST,
        _ => SOUTH,
    };
    let (place, height) = ((slot - start) / 4, slot % 4);
    let at = |start: u8, place: u8, height: u8| start + place * 4 + height;
    match (start, arrow) {
        (WEST | EAST, WallArrow::Up) if place + 1 < SIDE_PLACES => at(start, place + 1, height),
        (WEST, WallArrow::Up) => at(NORTH, 0, height),
        (EAST, WallArrow::Up) => at(NORTH, 2, height),
        (WEST | EAST, WallArrow::Down) if place > 0 => at(start, place - 1, height),
        (WEST, WallArrow::Down) => at(SOUTH, 0, height),
        (EAST, WallArrow::Down) => at(SOUTH, 1, height),
        (WEST, WallArrow::Left) | (EAST, WallArrow::Right) => {
            at(start, place, height.saturating_sub(1))
        }
        (WEST, WallArrow::Right) | (EAST, WallArrow::Left) if height < 3 => {
            at(start, place, height + 1)
        }
        (WEST, WallArrow::Right) => at(EAST, place, height),
        (EAST, WallArrow::Left) => at(WEST, place, height),
        (NORTH, WallArrow::Up) => at(start, place, height.saturating_sub(1)),
        (SOUTH, WallArrow::Down) => at(start, place, height.saturating_sub(1)),
        (NORTH, WallArrow::Down) | (SOUTH, WallArrow::Up) if height < 3 => {
            at(start, place, height + 1)
        }
        (NORTH, WallArrow::Down) => match place {
            0 => at(SOUTH, 0, height),
            2 => at(SOUTH, 1, height),
            _ => slot,
        },
        (SOUTH, WallArrow::Up) => at(NORTH, place * 2, height),
        (NORTH, WallArrow::Left) if place > 0 => at(start, place - 1, height),
        (NORTH, WallArrow::Left) => at(WEST, SIDE_PLACES - 1, height),
        (NORTH, WallArrow::Right) if place < 2 => at(start, place + 1, height),
        (NORTH, WallArrow::Right) => at(EAST, SIDE_PLACES - 1, height),
        (SOUTH, WallArrow::Left) if place > 0 => at(start, place - 1, height),
        (SOUTH, WallArrow::Left) => at(WEST, 0, height),
        (SOUTH, WallArrow::Right) if place < 1 => at(start, place + 1, height),
        (SOUTH, WallArrow::Right) => at(EAST, 0, height),
        _ => slot,
    }
}

/// The wall slot the cursor moves to from `slot` on `floor`. `east` and
/// `north` are the arrow pressed, as -1, 0 or 1.
pub fn wall_step(floor: u8, slot: u8, east: i8, north: i8) -> u8 {
    if floor == 0 {
        return ground_wall_step(slot, east, north);
    }
    let arrow = match (east.signum(), north.signum()) {
        (_, 1) => WallArrow::Up,
        (_, -1) => WallArrow::Down,
        (1, _) => WallArrow::Right,
        (-1, _) => WallArrow::Left,
        _ => return slot,
    };
    upper_wall_step(slot, arrow)
}

/// The facing, in quarter turns, the layout editor gives wall `slot` on
/// `floor` (`FFXiMain.dll` 30261102_0 VA 0x1037EA28 and 0x1037EA30).
pub fn wall_rotation(floor: u8, slot: u8) -> Option<i8> {
    match floor {
        0 => ground_wall_rotation(slot),
        1 => match slot {
            0..36 => Some(3),
            36..48 => Some(0),
            48..84 => Some(1),
            84..92 => Some(2),
            _ => None,
        },
        _ => None,
    }
}

/// DAT-space position of wall `slot` on `floor` in the room of `room_model`.
pub fn wall_position(room_model: u16, floor: u8, slot: u8) -> Option<[f32; 3]> {
    wall_slot(room_model, floor, slot)
}

/// The number of wall slots on `floor`.
pub fn wall_slot_count(floor: u8) -> u8 {
    match floor {
        0 => GROUND_WALL_SLOT_COUNT,
        1 => 92,
        _ => 0,
    }
}

/// One placed furnishing as the layout view's object cursor reads it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CursorObject {
    /// DAT-space position.
    pub position: [f32; 3],
    /// A wall furnishing's facing, which unfolds its wall onto the floor plan.
    pub wall_rotation: Option<i8>,
    /// Half of the rotated footprint along x and z, in yalms. Zero for a wall
    /// furnishing.
    pub half: [f32; 2],
    /// Stacking level; 0 stands on the floor.
    pub level: i8,
    /// Whether other furnishings stand on this one.
    pub carries: bool,
}

/// Two objects closer than this, by the sum of their offsets, share a spot.
const SAME_SPOT: f32 = 0.1;

impl CursorObject {
    /// The floor-plan point, with a wall furnishing's height laid out past its
    /// wall.
    fn plan(&self) -> [f32; 2] {
        let [x, y, z] = self.position;
        let height = -y;
        match self.wall_rotation.map(|turn| turn.rem_euclid(4)) {
            None => [x, z],
            Some(0) => [x, z + height],
            Some(1) => [x + height, z],
            Some(2) => [x, z - height],
            Some(_) => [x - height, z],
        }
    }
}

/// The object the layout view's cursor moves to from `current` for an arrow,
/// `east` and `north` as -1, 0 or 1 (`FFXiMain.dll` 30261102_0 VA
/// 0x101D6CE0). The nearest object wins among those past the current one's
/// half footprint in the arrow's direction and no further off that axis than
/// along it. An object that shares a floor object's spot is taken at once,
/// and a floor-level object wins over a stacked one at the same distance.
pub fn cursor_step(objects: &[CursorObject], current: usize, east: i8, north: i8) -> usize {
    let Some(from) = objects.get(current) else {
        return current;
    };
    if east == 0 && north == 0 {
        return current;
    }
    let [from_x, from_z] = from.plan();
    let [half_x, half_z] = match from.wall_rotation {
        None if !from.carries => from.half,
        _ => [0.0, 0.0],
    };
    let mut best: Option<(usize, f32)> = None;
    let mut plain: Option<(usize, f32)> = None;
    for (index, object) in objects.iter().enumerate() {
        if index == current {
            continue;
        }
        let [x, z] = object.plan();
        let (dx, dz) = (x - from_x, z - from_z);
        if from.level == 0 && dx.abs() + dz.abs() < SAME_SPOT {
            return index;
        }
        if east != 0 && (dx * f32::from(east) <= half_x || dx.abs() < dz.abs()) {
            continue;
        }
        if north != 0 && (dz * f32::from(north) <= half_z || dz.abs() < dx.abs()) {
            continue;
        }
        let distance = dx * dx + dz * dz;
        if best.is_none_or(|(_, nearest)| distance < nearest) {
            best = Some((index, distance));
        }
        if object.level == 0 && plain.is_none_or(|(_, nearest)| distance < nearest) {
            plain = Some((index, distance));
        }
    }
    match (plain, best) {
        (Some((index, plain)), Some((_, best))) if (plain - best).abs() < SAME_SPOT => index,
        (_, Some((index, _))) => index,
        _ => current,
    }
}

/// The cell at the DAT-space origin for each floor index, as (column, level,
/// row). Floor 0 is the ground floor, floor 1 the second floor.
const FLOOR_ORIGIN: [[f32; 3]; 2] = [[10.0, 0.0, 12.0], [10.0, 0.0, 13.0]];

/// The floor grid of each floor index, as (columns, rows) (`FFXiMain.dll`
/// 30261102_0 VA 0x1037E89C).
const FLOOR_CELLS: [(i8, i8); 2] = [(20, 24), (20, 26)];

/// The ground floor's cells that are closed to every furnishing: eight columns
/// up the middle, from the south end (VA 0x101D02C0). The second floor has
/// none.
const CLOSED_COLUMNS: std::ops::Range<i8> = 6..14;
const CLOSED_ROWS: std::ops::Range<i8> = 0..18;

/// The floor grid of `floor` as (columns, rows). An unknown floor takes the
/// ground floor's.
pub fn floor_cells(floor: u8) -> (i8, i8) {
    FLOOR_CELLS
        .get(usize::from(floor))
        .copied()
        .unwrap_or(FLOOR_CELLS[0])
}

/// Whether the room closes the cell at `column` and `row` of `floor`.
pub fn floor_cell_closed(floor: u8, column: i8, row: i8) -> bool {
    floor == 0 && CLOSED_COLUMNS.contains(&column) && CLOSED_ROWS.contains(&row)
}

/// One furnishing's row in the table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FurnishingRecord {
    pub flags: u8,
    pub item: u16,
    /// Footprint along the column axis at rotation 0, in cells.
    pub width: u8,
    /// Footprint along the row axis at rotation 0, in cells.
    pub depth: u8,
    pub height: u16,
}

/// A footprint on the floor grid: its south-west cell and its size in cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Footprint {
    pub column: i8,
    pub row: i8,
    pub width: i8,
    pub depth: i8,
}

/// The cells of `rider`, standing on `surface`, after the surface moves its
/// origin to `origin` and turns `quarters_down` quarter turns the way that
/// lowers its rotation. The rider turns with it: counterclockwise seen from
/// above with north up. Read with a 1x1 rider; a larger one follows the same
/// geometry
/// (docs/mog-house-layout-rider-turn-observations-implement-ae58-w60-20270102.json).
pub fn carried_footprint(
    surface: Footprint,
    origin: (i8, i8),
    quarters_down: i8,
    rider: Footprint,
) -> Footprint {
    let mut along_column = rider.column.saturating_sub(surface.column);
    let mut along_row = rider.row.saturating_sub(surface.row);
    let (mut width, mut depth) = (rider.width, rider.depth);
    let (mut surface_width, mut surface_depth) = (surface.width, surface.depth);
    for _ in 0..quarters_down.rem_euclid(4) {
        (along_column, along_row) = (
            surface_depth
                .saturating_sub(along_row)
                .saturating_sub(depth),
            along_column,
        );
        std::mem::swap(&mut width, &mut depth);
        std::mem::swap(&mut surface_width, &mut surface_depth);
    }
    Footprint {
        column: origin.0.saturating_add(along_column),
        row: origin.1.saturating_add(along_row),
        width,
        depth,
    }
}

impl Footprint {
    pub fn columns(self) -> std::ops::Range<i8> {
        self.column..self.column.saturating_add(self.width)
    }

    pub fn rows(self) -> std::ops::Range<i8> {
        self.row..self.row.saturating_add(self.depth)
    }

    pub fn overlaps(self, other: Footprint) -> bool {
        self.column < other.columns().end
            && other.column < self.columns().end
            && self.row < other.rows().end
            && other.row < self.rows().end
    }

    pub fn covers_closed_cell(self, floor: u8) -> bool {
        self.columns()
            .any(|column| self.rows().any(|row| floor_cell_closed(floor, column, row)))
    }

    pub fn contains(self, column: i8, row: i8) -> bool {
        self.columns().contains(&column) && self.rows().contains(&row)
    }
}

impl FurnishingRecord {
    pub fn is_wall(&self) -> bool {
        self.flags & FLAG_WALL != 0
    }

    /// Whether other furnishings can stand on this one.
    pub fn is_surface(&self) -> bool {
        self.flags & FLAG_SURFACE != 0
    }

    /// Whether this one can stand on a surface as well as on the floor.
    pub fn is_stackable(&self) -> bool {
        self.flags & FLAG_STACKABLE != 0
    }

    /// Height of the top of this surface above its cell, in DAT units.
    pub fn surface_height(&self) -> f32 {
        f32::from(self.height) * HEIGHT_UNIT
    }

    /// The level a furnishing standing on this surface takes: its height in
    /// whole level steps (VA 0x101D01F0).
    pub fn surface_level(&self) -> i8 {
        const UNITS_PER_LEVEL: u16 = 10;
        i8::try_from(self.height / UNITS_PER_LEVEL).unwrap_or(i8::MAX)
    }

    pub fn is_flowerpot(&self) -> bool {
        self.flags & FLAG_FLOWERPOT != 0
    }

    /// Footprint along the column and row axes after `rotation` quarter turns.
    /// Odd rotations swap the two edges.
    pub fn rotated_footprint(&self, rotation: i8) -> (u8, u8) {
        if rotation & 1 == 0 {
            (self.width, self.depth)
        } else {
            (self.depth, self.width)
        }
    }

    /// The cells of this floor furnishing with its stored cell at (`column`, `row`).
    pub fn footprint_at(&self, column: i8, row: i8, rotation: i8) -> Footprint {
        let (width, depth) = self.rotated_footprint(rotation);
        Footprint {
            column,
            row,
            width: width as i8,
            depth: depth as i8,
        }
    }

    /// DAT-space centre and yaw of this furnishing where the reference draws
    /// it in the room of `room_model`. A wall furnishing takes the wall slot
    /// that the cell's column names; a floor furnishing takes [`floor_pose`].
    ///
    /// [`floor_pose`]: Self::floor_pose
    pub fn placed_pose(&self, room_model: u16, cell: FurnishingCell) -> Option<([f32; 3], f32)> {
        if !self.is_wall() {
            return self.floor_pose(cell);
        }
        if !(0..4).contains(&cell.rotation) {
            return None;
        }
        let slot = u8::try_from(cell.column).ok()?;
        let position = wall_slot(room_model, cell.floor, slot)?;
        let yaw = f32::from(cell.rotation) * std::f32::consts::FRAC_PI_2;
        Some((position, yaw))
    }

    /// Smallest and largest corner of the box that blocks the player, relative
    /// to the furnishing's origin, in DAT units at rotation 0. It covers the
    /// footprint, reaches 1.0 above the origin and half the record's height
    /// below it. `None` for a skeleton furnishing and when the furnishing at
    /// `origin_y` is raised too high to block (VA 0x101CE980, 0x1016FF00,
    /// 0x1016EB50). The room must also block ([`room_blocks_movement`]).
    pub fn collision_box(&self, origin_y: f32) -> Option<([f32; 3], [f32; 3])> {
        let solid = origin_y >= COLLISION_FLOOR_Y && !SKELETON_FURNISHINGS.contains(&self.item);
        solid.then(|| {
            let x = f32::from(self.width) * CELL / 2.0;
            let z = f32::from(self.depth) * CELL / 2.0;
            let bottom = f32::from(self.height) * HEIGHT_UNIT / 2.0;
            ([-x, SOLID_TOP_Y, -z], [x, bottom, z])
        })
    }

    /// DAT-space centre and yaw of this furnishing on `floor` at the stored
    /// cell. `None` for a wall furnishing, an unknown floor, or a rotation
    /// outside 0..=3.
    pub fn floor_pose(&self, cell: FurnishingCell) -> Option<([f32; 3], f32)> {
        if self.is_wall() || !(0..4).contains(&cell.rotation) {
            return None;
        }
        let origin = FLOOR_ORIGIN.get(usize::from(cell.floor))?;
        let (along_column, along_row) = self.rotated_footprint(cell.rotation);
        let x = (f32::from(cell.column) - origin[0]) * CELL + f32::from(along_column) * CELL / 2.0;
        let y = -(f32::from(cell.level) - origin[1]) * LEVEL_STEP;
        let z = (f32::from(cell.row) - origin[2]) * CELL + f32::from(along_row) * CELL / 2.0;
        let yaw = f32::from(cell.rotation) * std::f32::consts::FRAC_PI_2;
        Some(([x, y, z], yaw))
    }
}

/// DAT-space corner of the floor cell at `column` and `row` on `floor`, at
/// level 0: the corner with the smallest x and z. `None` for an unknown floor.
pub fn cell_corner(floor: u8, column: f32, row: f32) -> Option<[f32; 3]> {
    let origin = FLOOR_ORIGIN.get(usize::from(floor))?;
    Some([
        (column - origin[0]) * CELL,
        origin[1] * LEVEL_STEP,
        (row - origin[2]) * CELL,
    ])
}

/// Where a placed furnishing sits, as stored in its item extdata.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FurnishingCell {
    pub floor: u8,
    pub column: i8,
    pub level: i8,
    pub row: i8,
    pub rotation: i8,
}

/// The furnishing table from [`FURNISHING_DATA_FILE_ID`].
#[derive(Debug, Clone, Default)]
pub struct FurnishingTable {
    records: Vec<[u8; RECORD_LEN]>,
    /// Model words by seed kind (from 1), then growth stage.
    plants: Vec<Vec<u32>>,
}

impl FurnishingTable {
    /// Reads the first [`FURNISHING_TABLE_KIND`] and [`PLANT_TABLE_KIND`]
    /// chunks of a whole DAT. A missing plant table draws no plants.
    pub fn parse(dat_bytes: &[u8]) -> Option<Self> {
        let chunk = walk(dat_bytes)
            .filter_map(Result::ok)
            .find(|chunk| chunk.kind == FURNISHING_TABLE_KIND)?;
        let (records, _) = chunk.data.as_chunks::<RECORD_LEN>();
        Some(Self {
            records: records.to_vec(),
            plants: walk(dat_bytes)
                .filter_map(Result::ok)
                .find(|chunk| chunk.kind == PLANT_TABLE_KIND)
                .and_then(|chunk| parse_plants(chunk.data))
                .unwrap_or_default(),
        })
    }

    /// The static-model word of the plant of seed kind `seed` at growth
    /// `stage`, or `None` when the reference draws none. The reference reads a
    /// seed kind of 0 as kind 1. The dried flag does not change the model.
    pub fn plant_model_word(&self, seed: u8, stage: u8) -> Option<u32> {
        if stage == 0 {
            return None;
        }
        let kind = usize::from(seed.saturating_sub(1));
        let word = *self.plants.get(kind)?.get(usize::from(stage))?;
        (word != PLANT_NONE).then_some(word)
    }

    /// The record for `item`. `None` when the item has no row, or its row
    /// names another item.
    pub fn record(&self, item: u16) -> Option<FurnishingRecord> {
        let index = if item >= HIGH_RANGE_START {
            item - HIGH_RANGE_SHIFT
        } else {
            item
        };
        let row = self.records.get(usize::from(index))?;
        let record = FurnishingRecord {
            flags: row[0],
            item: u16::from_le_bytes([row[2], row[3]]),
            width: row[4],
            depth: row[5],
            height: u16::from_le_bytes([row[6], row[7]]),
        };
        (record.item == item && item != 0).then_some(record)
    }
}

fn parse_plants(data: &[u8]) -> Option<Vec<Vec<u32>>> {
    let word = |offset: usize| {
        let bytes = data.get(offset..offset.checked_add(4)?)?;
        Some(u32::from_le_bytes(bytes.try_into().ok()?))
    };
    let words = |offset: usize| -> Option<Vec<u32>> {
        let count = usize::try_from(word(offset)?).ok()?;
        if count > data.len() / 4 {
            return None;
        }
        (1..=count).map(|i| word(offset + i * 4)).collect()
    };
    words(0)?
        .into_iter()
        .map(|offset| words(usize::try_from(offset).ok()?))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statues_are_skeleton_props_and_mannequins_and_furniture_are_not() {
        assert!(is_skeleton_prop(0x108));
        assert!(is_skeleton_prop(0x12B));
        assert!(!is_skeleton_prop(0x107), "mannequin");
        assert!(!is_skeleton_prop(2), "bed");
        assert!(!is_skeleton_prop(0x12C));
    }

    fn row(flags: u8, item: u16, width: u8, depth: u8) -> [u8; RECORD_LEN] {
        let [lo, hi] = item.to_le_bytes();
        [flags, 0, lo, hi, width, depth, 0x46, 0]
    }

    fn dat(rows: &[(usize, [u8; RECORD_LEN])]) -> Vec<u8> {
        let count = 0x400;
        let mut body = vec![0u8; count * RECORD_LEN];
        for (index, bytes) in rows {
            body[index * RECORD_LEN..(index + 1) * RECORD_LEN].copy_from_slice(bytes);
        }
        let mut out = Vec::new();
        let units = (16 + body.len()) / 16;
        out.extend_from_slice(b"furn");
        out.extend_from_slice(
            &(u32::from(FURNISHING_TABLE_KIND) | (units as u32) << 7).to_le_bytes(),
        );
        out.extend_from_slice(&[0; 8]);
        out.extend_from_slice(&body);
        out.extend_from_slice(b"end\0");
        out.extend_from_slice(&(1u32 << 7).to_le_bytes());
        out.extend_from_slice(&[0; 8]);
        out
    }

    fn cell(column: i8, level: i8, row: i8, rotation: i8) -> FurnishingCell {
        FurnishingCell {
            floor: 0,
            column,
            level,
            row,
            rotation,
        }
    }

    #[test]
    fn records_are_indexed_by_item_and_the_high_range_shares_the_table() {
        let table =
            FurnishingTable::parse(&dat(&[(2, row(0, 2, 4, 6)), (0x27A, row(1, 0xE7A, 1, 1))]))
                .unwrap();
        assert_eq!(table.record(2).unwrap().width, 4);
        assert!(table.record(0xE7A).unwrap().is_wall());
        // Index 0x27A belongs to item 0xE7A, not to item 0x27A.
        assert_eq!(table.record(0x27A), None);
        assert_eq!(table.record(3), None);
        assert_eq!(table.record(0), None);
    }

    #[test]
    fn the_record_flags_and_height_say_what_carries_what() {
        let desk = FurnishingRecord {
            flags: 0x02,
            item: 21,
            width: 3,
            depth: 3,
            height: 50,
        };
        assert!(desk.is_surface() && !desk.is_stackable());
        assert_eq!(desk.surface_level(), 5);
        assert!((desk.surface_height() - 0.5).abs() < 1e-6);
        let pitcher = FurnishingRecord {
            flags: 0x04,
            height: 45,
            ..desk
        };
        assert!(pitcher.is_stackable() && !pitcher.is_surface());
        // The level truncates the height.
        assert_eq!(pitcher.surface_level(), 4);
        let pot = FurnishingRecord {
            flags: 0x0C,
            ..desk
        };
        assert!(pot.is_stackable() && pot.is_flowerpot());
    }

    #[test]
    fn the_plant_table_gives_a_model_word_by_seed_and_stage() {
        // Two seed kinds with three stages each; 999 draws nothing.
        let words: [u32; 11] = [2, 12, 28, 3, 999, 0xE7, 0xE8, 3, 999, 0xF1, 0xF2];
        let data: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        let table = FurnishingTable {
            records: Vec::new(),
            plants: parse_plants(&data).unwrap(),
        };
        assert_eq!(table.plant_model_word(2, 1), Some(0xF1));
        assert_eq!(table.plant_model_word(1, 2), Some(0xE8));
        assert_eq!(table.plant_model_word(0, 1), Some(0xE7));
        assert_eq!(table.plant_model_word(1, 0), None);
        assert_eq!(table.plant_model_word(1, 3), None);
        assert_eq!(table.plant_model_word(3, 1), None);
    }

    #[test]
    fn a_simple_bed_at_row_six_centres_on_its_footprint() {
        let bed = FurnishingRecord {
            flags: 0,
            item: 2,
            width: 4,
            depth: 6,
            height: 70,
        };
        let (pos, yaw) = bed.floor_pose(cell(0, 0, 6, 0)).unwrap();
        assert!((pos[0] + 4.8).abs() < 1e-5, "{pos:?}");
        assert_eq!(pos[1], 0.0);
        assert!((pos[2] + 1.8).abs() < 1e-5, "{pos:?}");
        assert_eq!(yaw, 0.0);
    }

    #[test]
    fn a_rider_turns_with_its_surface() {
        let cells = |column, row, width, depth| Footprint {
            column,
            row,
            width,
            depth,
        };
        // (surface before, origin after, quarters down, rider before, rider after)
        let table = cells(1, 7, 3, 5);
        let turned = cells(1, 7, 5, 3);
        for (surface, origin, quarters, rider, after) in [
            (table, (1, 7), 2, (1, 11), (3, 7)),
            (table, (1, 7), 1, (3, 7), (5, 9)),
            (turned, (15, 7), 2, (5, 9), (15, 7)),
            (cells(15, 7, 5, 3), (15, 7), 3, (15, 7), (15, 11)),
            (table, (2, 8), 4, (1, 11), (2, 12)),
        ] {
            let moved = carried_footprint(surface, origin, quarters, cells(rider.0, rider.1, 1, 1));
            assert_eq!(
                moved,
                cells(after.0, after.1, 1, 1),
                "{surface:?} {quarters}"
            );
        }
    }

    #[test]
    fn odd_rotations_swap_the_footprint_and_turn_a_quarter_each() {
        let bed = FurnishingRecord {
            flags: 0,
            item: 2,
            width: 4,
            depth: 6,
            height: 70,
        };
        let (pos, yaw) = bed.floor_pose(cell(0, 0, 6, 1)).unwrap();
        assert!((pos[0] + 4.2).abs() < 1e-5, "{pos:?}");
        assert!((pos[2] + 2.4).abs() < 1e-5, "{pos:?}");
        assert!((yaw - std::f32::consts::FRAC_PI_2).abs() < 1e-6);
        assert_eq!(bed.floor_pose(cell(0, 0, 6, 4)), None);
    }

    #[test]
    fn a_raised_level_moves_up_and_the_second_floor_shifts_one_row() {
        let pot = FurnishingRecord {
            flags: 0x0C,
            item: 217,
            width: 1,
            depth: 1,
            height: 100,
        };
        let (ground, _) = pot.floor_pose(cell(0, 0, 0, 0)).unwrap();
        assert!((ground[0] + 5.7).abs() < 1e-5 && (ground[2] + 6.9).abs() < 1e-5);
        let (raised, _) = pot.floor_pose(cell(0, 7, 0, 0)).unwrap();
        assert!((raised[1] + 0.7).abs() < 1e-5, "DAT Y points down");
        let upstairs = FurnishingCell {
            floor: 1,
            ..cell(0, 0, 0, 0)
        };
        let (second, _) = pot.floor_pose(upstairs).unwrap();
        assert!((second[2] - ground[2] + CELL).abs() < 1e-5);
        assert_eq!(
            pot.floor_pose(FurnishingCell {
                floor: 2,
                ..cell(0, 0, 0, 0)
            }),
            None
        );
    }

    #[test]
    fn a_cell_corner_is_the_footprint_edge_of_a_furnishing_there() {
        let record = FurnishingRecord {
            flags: 0,
            item: 2,
            width: 4,
            depth: 6,
            height: 0,
        };
        let (centre, _) = record.floor_pose(cell(0, 0, 6, 0)).unwrap();
        let corner = cell_corner(0, 0.0, 6.0).unwrap();
        assert!((centre[0] - (corner[0] + 2.0 * CELL)).abs() < 1e-5);
        assert!((centre[2] - (corner[2] + 3.0 * CELL)).abs() < 1e-5);
        assert_eq!(cell_corner(2, 0.0, 0.0), None);
    }

    #[test]
    fn wall_furnishings_have_no_floor_pose() {
        let clock = FurnishingRecord {
            flags: FLAG_WALL,
            item: 0xE7A,
            width: 1,
            depth: 1,
            height: 240,
        };
        assert_eq!(clock.floor_pose(cell(0, 0, 0, 0)), None);
    }

    #[test]
    fn the_collision_box_covers_the_footprint_unless_raised() {
        let bed = FurnishingRecord {
            flags: 0,
            item: 2,
            width: 4,
            depth: 6,
            height: 70,
        };
        let (min, max) = bed.collision_box(0.0).unwrap();
        assert_eq!(min, [-2.0 * CELL, -1.0, -3.0 * CELL]);
        assert_eq!(max, [2.0 * CELL, 0.35, 3.0 * CELL]);
        assert!(bed.collision_box(-LEVEL_STEP).is_some(), "level 1");
        assert!(bed.collision_box(-2.0 * LEVEL_STEP).is_none(), "level 2");
        assert!(bed.collision_box(GROUND_WALL_Y).is_none(), "on a wall");
        let statue = FurnishingRecord { item: 0x108, ..bed };
        assert!(statue.collision_box(0.0).is_none(), "skeleton furnishing");
    }

    #[test]
    fn furniture_blocks_in_home_nation_rooms_and_on_second_floors() {
        assert!(room_blocks_movement(0x121, 0));
        assert!(room_blocks_movement(0x123, 0));
        assert!(!room_blocks_movement(0x101, 0));
        assert!(!room_blocks_movement(0x124, 0));
        assert!(room_blocks_movement(0x101, 1));
    }

    #[test]
    fn a_wall_furnishing_takes_the_slot_of_its_column() {
        let clock = FurnishingRecord {
            flags: FLAG_WALL,
            item: 0xE7A,
            width: 1,
            depth: 1,
            height: 240,
        };
        let cell = |floor, column| FurnishingCell {
            floor,
            column,
            level: 0,
            row: 0,
            rotation: 3,
        };
        let pose = |model, floor, column| {
            clock
                .placed_pose(model, cell(floor, column))
                .map(|(position, _)| position)
        };
        assert_eq!(pose(0x101, 0, 3), Some([-6.5, -3.0, 0.0]));
        assert_eq!(pose(0x121, 0, 0), Some([6.233, -3.0, 4.55]));
        assert_eq!(pose(0x101, 0, 5), None);
        assert_eq!(pose(0x101, 1, 0), Some([-6.2, -5.6, -6.2]));
        assert_eq!(pose(0x101, 1, 35), Some([-6.2, -1.8, 6.2]));
        assert_eq!(pose(0x101, 1, 36), Some([-4.0, -5.6, 8.0]));
        assert_eq!(pose(0x101, 1, 48), Some([6.2, -5.6, -6.2]));
        assert_eq!(pose(0x101, 1, 83), Some([6.2, -1.8, 6.2]));
        assert_eq!(pose(0x101, 1, 84), Some([-4.0, -5.6, -8.0]));
        assert_eq!(pose(0x101, 1, 91), Some([4.0, -1.8, -8.0]));
        assert_eq!(pose(0x101, 1, 92), None);
        let (_, yaw) = clock.placed_pose(0x101, cell(0, 3)).unwrap();
        assert!((yaw - 3.0 * std::f32::consts::FRAC_PI_2).abs() < 1e-6);
        assert!(clock.floor_pose(cell(0, 3)).is_none());
    }

    #[test]
    fn the_wall_cursor_moves_as_the_reference_did() {
        // Slot 3 is mid west wall, 0 the north east, 4 the north west.
        assert_eq!(ground_wall_step(3, 1, 0), 0);
        assert_eq!(ground_wall_step(3, -1, 0), 3);
        assert_eq!(ground_wall_step(0, -1, 0), 4);
        assert_eq!(ground_wall_step(4, 0, -1), 3);
        assert_eq!(ground_wall_step(0, 0, 1), 0);
        assert_eq!(ground_wall_step(3, 0, 1), 4);
        assert_eq!(ground_wall_step(3, 0, -1), 2);
        assert_eq!(ground_wall_rotation(0), Some(1));
        assert_eq!(ground_wall_rotation(3), Some(3));
        assert_eq!(ground_wall_rotation(5), None);
    }

    #[test]
    fn a_pose_picks_its_file_and_clip() {
        assert_eq!(mannequin_pose_clip(1, 4), (10088, 4));
        assert_eq!(mannequin_pose_clip(6, 8), (23017, 6));
        assert_eq!(mannequin_pose_clip(7, 16), (26194, 0));
        assert_eq!(mannequin_pose_clip(0, 0), (10088, 0));
    }

    /// The reference drew item 256 with a zero race byte as a Hume male.
    #[test]
    fn a_race_byte_outside_the_playable_races_draws_a_hume_male() {
        for race in [0, 9, 29, 255] {
            assert_eq!(mannequin_drawn_race(race), 1, "{race}");
        }
        for race in 1..=8 {
            assert_eq!(mannequin_drawn_race(race), race);
        }
    }

    /// Each row is (slot, up, right, down, left) from the reference's adjacency
    /// table.
    #[test]
    fn the_upper_wall_cursor_follows_the_reference_table() {
        for (slot, up, right, down, left) in [
            (0, 4, 1, 84, 0),
            (3, 7, 51, 87, 2),
            (35, 39, 83, 31, 34),
            (36, 36, 40, 37, 32),
            (39, 38, 43, 87, 35),
            (43, 42, 47, 43, 39),
            (47, 46, 83, 91, 43),
            (48, 52, 48, 88, 49),
            (51, 55, 50, 91, 3),
            (80, 44, 80, 76, 81),
            (84, 85, 88, 84, 0),
            (87, 39, 91, 86, 3),
            (91, 47, 51, 90, 87),
        ] {
            let step = |east, north| wall_step(1, slot, east, north);
            assert_eq!(
                (step(0, 1), step(1, 0), step(0, -1), step(-1, 0)),
                (up, right, down, left),
                "slot {slot}"
            );
        }
        assert_eq!(wall_rotation(1, 36), Some(0));
        assert_eq!(wall_rotation(1, 84), Some(2));
        assert_eq!(wall_rotation(1, 92), None);
    }

    fn floor_object(x: f32, z: f32) -> CursorObject {
        CursorObject {
            position: [x, 0.0, z],
            wall_rotation: None,
            half: [0.6, 0.6],
            level: 0,
            carries: false,
        }
    }

    #[test]
    fn the_object_cursor_takes_the_nearest_object_in_the_arrows_cone() {
        let objects = [
            floor_object(0.0, 0.0),
            floor_object(2.0, 1.0),
            floor_object(4.0, 0.0),
            floor_object(1.0, 3.0),
            floor_object(-0.3, -2.0),
        ];
        assert_eq!(cursor_step(&objects, 0, 1, 0), 1);
        assert_eq!(cursor_step(&objects, 0, 0, 1), 3);
        assert_eq!(cursor_step(&objects, 0, 0, -1), 4);
        assert_eq!(cursor_step(&objects, 0, -1, 0), 0, "nothing to the west");
        assert_eq!(cursor_step(&objects, 1, 1, 0), 2);
    }

    #[test]
    fn a_wall_object_lies_past_its_wall_by_its_height() {
        let wall = CursorObject {
            position: [6.5, -3.0, 0.0],
            wall_rotation: Some(1),
            half: [0.0, 0.0],
            level: 0,
            carries: false,
        };
        let objects = [floor_object(5.0, 0.0), wall];
        assert_eq!(cursor_step(&objects, 0, 1, 0), 1);
        assert_eq!(cursor_step(&objects, 1, -1, 0), 0);
        assert_eq!(wall.plan(), [9.5, 0.0]);
    }
}
