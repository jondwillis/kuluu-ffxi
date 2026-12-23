//! Moblin Maze Mongers: the unlock sets of s2c 0x0AD, the 24 bytes of tabula
//! extdata, and the c2s 0x0D8 commit of an edited tabula. The layouts are in
//! docs/maze-monger-research-20261202.md (F1, F9) and were checked against the
//! reference's packets (kuluu-next-f6s0.27.58).

/// Extdata bytes of an item slot.
pub const EXDATA_LEN: usize = 24;

pub type TabulaExdata = [u8; EXDATA_LEN];

/// The voucher items: bit i of the s2c 0x0AD voucher set unlocks `VOUCHER_BASE + i`.
pub const VOUCHER_BASE: u16 = 28736;
/// The rune items: bit i of the rune set unlocks `RUNE_BASE + i`.
pub const RUNE_BASE: u16 = 28800;

const VOUCHER_BYTES: usize = 8;
const RUNE_WORDS: usize = 8;
/// The 0x0AD body: the voucher set, the rune set and 56 unused bytes.
const UNLOCKS_LEN: usize = VOUCHER_BYTES + RUNE_WORDS * 8;

/// The vouchers and runes the character has unlocked.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Unlocks {
    pub vouchers: u64,
    pub runes: [u64; RUNE_WORDS],
}

impl Unlocks {
    /// Decodes an s2c 0x0AD body. Bytes past the rune set are not read.
    pub fn decode(body: &[u8]) -> Option<Self> {
        let body = body.get(..UNLOCKS_LEN)?;
        let word = |at: usize| u64::from_le_bytes(body[at..at + 8].try_into().expect("8 bytes"));
        Some(Self {
            vouchers: word(0),
            runes: std::array::from_fn(|i| word(VOUCHER_BYTES + i * 8)),
        })
    }
}

/// Which tabula items open the picker, and whether they can be edited.
/// Items M01-M03 carry item type 0x16, R01-R03 type 0x17 (research F5).
pub fn tabula_editable(item_no: u16) -> Option<bool> {
    match item_no {
        28672..=28674 => Some(true),
        28704..=28706 => Some(false),
        _ => None,
    }
}

/// Cells of the 5x5 tabula grid, row-major.
pub const GRID_SIDE: u8 = 5;
pub const GRID_CELLS: u8 = GRID_SIDE * GRID_SIDE;
/// At most twelve runes fit the extdata.
pub const MAX_PLACED_RUNES: usize = 12;

const VOUCHER_BITS: usize = 7;
const RUNE_BITS_AT: usize = 32;
const RUNE_BITS: usize = 9;
const ROTATION_BITS_AT: usize = 140;
const ROTATION_BITS: usize = 2;
const OCCUPANCY_TOP_BIT: usize = 31;

/// One attached rune: the lowest cell its shape covers, the rune item and the
/// number of clockwise quarter turns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlacedRune {
    pub cell: u8,
    pub rune: u16,
    pub rotation: u8,
}

/// The decoded extdata of a tabula item.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tabula {
    pub voucher: Option<u16>,
    /// In ascending anchor cell order.
    pub runes: Vec<PlacedRune>,
}

fn get_bits(bytes: &TabulaExdata, at: usize, len: usize) -> u32 {
    (0..len).fold(0, |value, i| {
        let bit = at + i;
        value | u32::from((bytes[bit / 8] >> (bit % 8)) & 1) << i
    })
}

fn set_bits(bytes: &mut TabulaExdata, at: usize, len: usize, value: u32) {
    for i in 0..len {
        let bit = at + i;
        bytes[bit / 8] |= (((value >> i) & 1) as u8) << (bit % 8);
    }
}

impl Tabula {
    pub fn decode(bytes: &TabulaExdata) -> Self {
        let voucher = get_bits(bytes, 0, VOUCHER_BITS) as u16;
        let runes = (0..GRID_CELLS)
            .filter(|&cell| get_bits(bytes, OCCUPANCY_TOP_BIT - cell as usize, 1) == 1)
            .take(MAX_PLACED_RUNES)
            .enumerate()
            .filter_map(|(k, cell)| {
                let index = get_bits(bytes, RUNE_BITS_AT + k * RUNE_BITS, RUNE_BITS) as u16;
                (index != 0).then(|| PlacedRune {
                    cell,
                    rune: RUNE_BASE - 1 + index,
                    rotation: get_bits(bytes, ROTATION_BITS_AT + k * ROTATION_BITS, ROTATION_BITS)
                        as u8,
                })
            })
            .collect();
        Self {
            voucher: (voucher != 0).then(|| VOUCHER_BASE - 1 + voucher),
            runes,
        }
    }

    pub fn encode(&self) -> TabulaExdata {
        let mut bytes = [0u8; EXDATA_LEN];
        if let Some(voucher) = self.voucher {
            set_bits(
                &mut bytes,
                0,
                VOUCHER_BITS,
                u32::from(voucher + 1 - VOUCHER_BASE),
            );
        }
        let mut runes = self.runes.clone();
        runes.sort_by_key(|r| r.cell);
        for (k, rune) in runes.iter().take(MAX_PLACED_RUNES).enumerate() {
            set_bits(&mut bytes, OCCUPANCY_TOP_BIT - rune.cell as usize, 1, 1);
            set_bits(
                &mut bytes,
                RUNE_BITS_AT + k * RUNE_BITS,
                RUNE_BITS,
                u32::from(rune.rune + 1 - RUNE_BASE),
            );
            set_bits(
                &mut bytes,
                ROTATION_BITS_AT + k * ROTATION_BITS,
                ROTATION_BITS,
                u32::from(rune.rotation),
            );
        }
        bytes
    }
}

/// The body of c2s 0x0D8, after the four header bytes: actor index, tabula
/// item, inventory slot, three zero bytes, character id and the new extdata.
pub fn commit_body(
    act_index: u16,
    item_no: u16,
    slot: u8,
    char_id: u32,
    exdata: &TabulaExdata,
) -> [u8; 36] {
    let mut body = [0u8; 36];
    body[0..2].copy_from_slice(&act_index.to_le_bytes());
    body[2..4].copy_from_slice(&item_no.to_le_bytes());
    body[4] = slot;
    body[8..12].copy_from_slice(&char_id.to_le_bytes());
    body[12..].copy_from_slice(exdata);
    body
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    fn exdata(s: &str) -> TabulaExdata {
        hex(s).try_into().unwrap()
    }

    /// The reference's commit after placing rune 020 at cell 5, rune 021 turned
    /// once at cell 3 and rune 029 turned once at cell 22 under voucher 01
    /// (kuluu-next-f6s0.27.58, reference pin 4cb22de, game 30261102_0).
    const THREE_RUNES: &str = "010200141528740000000000000000000010010000000000";

    #[test]
    fn the_reference_exdata_round_trips() {
        let bytes = exdata(THREE_RUNES);
        let tabula = Tabula::decode(&bytes);
        assert_eq!(tabula.voucher, Some(VOUCHER_BASE));
        assert_eq!(
            tabula.runes,
            [
                PlacedRune {
                    cell: 3,
                    rune: 28820,
                    rotation: 1
                },
                PlacedRune {
                    cell: 5,
                    rune: 28819,
                    rotation: 0
                },
                PlacedRune {
                    cell: 22,
                    rune: 28828,
                    rotation: 1
                },
            ]
        );
        assert_eq!(tabula.encode(), bytes);
    }

    #[test]
    fn the_commit_body_matches_the_reference_packet() {
        // Bytes 4..40 of the recorded 40-byte packet: actor index 0x400, item
        // 0x7000, slot 0x19, character 9.
        let sent = hex("000400701900000009000000010200141528740000000000000000000010010000000000");
        let body = commit_body(0x400, 0x7000, 0x19, 9, &exdata(THREE_RUNES));
        assert_eq!(body.to_vec(), sent);
    }

    #[test]
    fn zero_and_twelve_runes_round_trip() {
        let empty = Tabula::default();
        assert_eq!(empty.encode(), [0; EXDATA_LEN]);
        let full = Tabula {
            voucher: Some(VOUCHER_BASE + 8),
            runes: (0..MAX_PLACED_RUNES as u8)
                .map(|i| PlacedRune {
                    cell: i * 2,
                    rune: RUNE_BASE + 118 - u16::from(i),
                    rotation: i % 4,
                })
                .collect(),
        };
        assert_eq!(Tabula::decode(&full.encode()), full);
    }

    #[test]
    fn unlocks_read_both_sets_and_ignore_the_tail() {
        let mut body = [0xffu8; 128];
        body[..72].fill(0);
        body[0] = 0b11;
        body[1] = 0b10; // voucher bit 9, past the nine items
        body[8] = 0b111;
        body[8 + 12] = 0b1000; // rune bit 99
        let unlocks = Unlocks::decode(&body).unwrap();
        assert_eq!(unlocks.vouchers, 0b10_0000_0011);
        assert_eq!(unlocks.runes[0], 0b111);
        assert_eq!(unlocks.runes[1], 1 << 35);
        assert_eq!(unlocks.runes[2..], [0; 6]);
        assert_eq!(Unlocks::decode(&body[..71]), None);
    }

    #[test]
    fn only_the_tabula_items_open_the_picker() {
        assert_eq!(tabula_editable(28672), Some(true));
        assert_eq!(tabula_editable(28706), Some(false));
        assert_eq!(tabula_editable(28736), None);
    }
}
