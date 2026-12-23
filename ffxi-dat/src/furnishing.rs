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

/// Record flag bit 3 marks a flowerpot, which draws a plant (VA 0x101D01E0).
const FLAG_FLOWERPOT: u8 = 0x08;

/// Edge of one floor cell, in DAT units.
pub const CELL: f32 = 0.6;
/// One level step, in DAT units. DAT space points Y down, so a higher level
/// has a smaller Y.
const LEVEL_STEP: f32 = 0.1;

/// The cell at the DAT-space origin for each floor index, as (column, level,
/// row). Floor 0 is the ground floor, floor 1 the second floor.
const FLOOR_ORIGIN: [[f32; 3]; 2] = [[10.0, 0.0, 12.0], [10.0, 0.0, 13.0]];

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

impl FurnishingRecord {
    pub fn is_wall(&self) -> bool {
        self.flags & FLAG_WALL != 0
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
}
