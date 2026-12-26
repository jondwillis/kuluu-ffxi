use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use crate::client_profile::ItemBlockLayout;
use crate::le_read::{read_u16_le, read_u32_le};
use crate::map_image::{self, GraphicImage};

// vendor/POLUtils/PlayOnline.FFXI/Things/Item.cs Item: per-type item arrays keyed by the
// first block's id — general from 0x0000, usable from 0x1000, weapons from 0x4000, armor
// from 0x2800, puppet from 0x2000, vouchers and slips from 0x7000, monipulator from 0xF000,
// instincts from 0x7400.
pub const ITEM_DAT_GENERAL: u32 = 73;
pub const ITEM_DAT_USABLE: u32 = 74;
pub const ITEM_DAT_WEAPON: u32 = 75;
pub const ITEM_DAT_ARMOR: u32 = 76;
pub const ITEM_DAT_PUPPET: u32 = 77;
/// Currency.
pub const ITEM_DAT_CURRENCY: u32 = 91;
/// Vouchers and slips (maze tabulae and runes, storage slips, legion passes, grimoires).
pub const ITEM_DAT_VOUCHERS_AND_SLIPS: u32 = 55667;
/// Expansion armor.
pub const ITEM_DAT_ARMOR_EXPANSION: u32 = 55668;
pub const ITEM_DAT_MONIPULATOR: u32 = 55669;
pub const ITEM_DAT_INSTINCT: u32 = 55670;
/// Expansion items.
pub const ITEM_DAT_ITEMS_EXPANSION: u32 = 55671;

// vendor/POLUtils/PlayOnline.FFXI.Utils.DataBrowser/ROMFileMappings.xml Menu:ItemData / Menu:English.
pub const ITEM_DAT_FILE_IDS: [u32; 11] = [
    ITEM_DAT_GENERAL,
    ITEM_DAT_USABLE,
    ITEM_DAT_WEAPON,
    ITEM_DAT_ARMOR,
    ITEM_DAT_PUPPET,
    ITEM_DAT_CURRENCY,
    ITEM_DAT_VOUCHERS_AND_SLIPS,
    ITEM_DAT_ARMOR_EXPANSION,
    ITEM_DAT_MONIPULATOR,
    ITEM_DAT_INSTINCT,
    ITEM_DAT_ITEMS_EXPANSION,
];

/// [`ITEM_DAT_GENERAL`]'s era ROM path, named apart from the rest because
/// [`crate::client_profile::ClientProfile::probe`] reads the item block layout
/// from this file before any table is loaded.
pub(crate) const ITEM_DAT_GENERAL_ERA_ROM_PATH: &str = "ROM/118/106.DAT";

/// Where each item DAT id resolved on the horizonxi-2023 and retail-2026-09
/// [`crate::client_profile::KNOWN_CLIENTS`] rows. Reads go by file id through
/// the install's own VTABLE/FTABLE; this is the fallback for a root whose
/// tables cannot be loaded, and `ffxi-dat/tests/fixed_dat_ids.rs` fails when an
/// install moves one.
pub(crate) fn era_rom_path(file_id: u32) -> Option<&'static str> {
    Some(match file_id {
        ITEM_DAT_GENERAL => ITEM_DAT_GENERAL_ERA_ROM_PATH,
        ITEM_DAT_USABLE => "ROM/118/107.DAT",
        ITEM_DAT_WEAPON => "ROM/118/108.DAT",
        ITEM_DAT_ARMOR => "ROM/118/109.DAT",
        ITEM_DAT_PUPPET => "ROM/118/110.DAT",
        ITEM_DAT_CURRENCY => "ROM/174/48.DAT",
        ITEM_DAT_VOUCHERS_AND_SLIPS => "ROM/217/21.DAT",
        ITEM_DAT_ARMOR_EXPANSION => "ROM/286/73.DAT",
        ITEM_DAT_MONIPULATOR => "ROM/288/67.DAT",
        ITEM_DAT_INSTINCT => "ROM/288/80.DAT",
        ITEM_DAT_ITEMS_EXPANSION => "ROM/301/115.DAT",
        _ => return None,
    })
}

/// Icon offset; identical on both [`ItemBlockLayout`]s, the `Retail2026` pad follows it.
pub const ITEM_ICON_OFFSET: usize = 0x280;

const ITEM_BLOCK_SHIFT: u32 = crate::client_profile::ITEM_BYTE_SHIFT;

const ITEM_FLAGS_OFFSET: usize = 0x04;

/// `Legacy` offset of the header run stack/type/resource/targets; every
/// layout places it at this plus `ItemBlockLayout::header_shift`.
const ITEM_STACK_OFFSET: usize = 0x06;

const ITEM_TYPE_OFFSET: usize = ITEM_STACK_OFFSET + 2;

/// `Legacy` offset of the equipment tail (level/slots/races/jobs...); every
/// layout places it at this plus `ItemBlockLayout::header_shift`.
const ITEM_EQUIPMENT_TAIL_OFFSET: usize = 0x0E;

/// Where the string-table probe starts: the first offset past the common
/// header on either layout.
const STRING_TABLE_PROBE_START: usize = 0x10;

const STRING_TABLE_MAX_ENTRIES: u32 = 9;

const STRING_TABLE_META_LEN: usize = 8;

const STRING_TABLE_COUNT_LEN: usize = 4;

#[derive(Debug, thiserror::Error)]
pub enum ItemDatError {
    #[error("{path}: block layout not detected (no known stride ends the first block on the trailer byte)")]
    LayoutUndetected { path: PathBuf },

    #[error("{path}: {len} bytes is not a multiple of the {layout} stride {stride:#x}")]
    UnalignedLength {
        path: PathBuf,
        len: usize,
        layout: &'static str,
        stride: usize,
    },

    #[error("{path}: first block id unreadable")]
    HeaderUnreadable { path: PathBuf },
}

pub const ITEM_FLAG_RARE: u16 = 0x8000;

pub const ITEM_FLAG_EX: u16 = 0x4000;

/// Set on items the Items window can use: food, medicine, crystals, toolbags
/// and enchanted gear. Food and medicine rows draw yellow in the reference.
pub const ITEM_FLAG_USABLE: u16 = 0x0200;

/// Element and storage shown in a furnishing's item detail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Furnishing {
    pub element: u8,
    pub storage: u16,
}

#[derive(Debug, Clone)]
pub struct ItemStatic {
    pub name: String,

    /// Retail's chat-log name ("fire crystal", "sprig of chamomile") — its own
    /// string in the DAT, not a case-fold of `name`. Falls back to `name` when
    /// the block's string table carries no log entries.
    pub log_name: String,

    pub log_name_plural: String,

    pub description: String,

    pub slot_mask: u16,

    pub jobs_mask: u32,

    pub races_mask: u16,

    pub level: u8,

    /// The superior equipment level an equipment item requires (Su1..Su5);
    /// 0 when it requires none, and always 0 on [`ItemBlockLayout::Legacy`].
    pub superior_level: u8,

    /// The item level an equipment item's detail card prints as
    /// `<Item Level:N>`; 0 when the card prints no such row, and always 0 on
    /// [`ItemBlockLayout::Legacy`].
    pub item_level: u8,

    /// A weapon's combat skill id (3 = Sword); 0 for everything else.
    pub skill: u8,

    pub flags: u16,

    pub max_charges: u8,

    pub recast_base: u32,

    pub item_type: u8,

    pub furnishing: Option<Furnishing>,

    /// Raw preparation scalar for retail usable items and chargeable equipment.
    /// Zero remains distinct from an unqualified table.
    pub preparation_scalar: Option<u16>,

    /// The equip delay in seconds on retail equipment, printed in the item
    /// detail charge line. Always `None` on [`ItemBlockLayout::Legacy`].
    pub use_delay: Option<u16>,

    /// How many of the item one inventory slot holds; 1 for an item that
    /// does not stack.
    pub stack_size: u16,

    pub icon: Option<GraphicImage>,
}

impl ItemStatic {
    pub fn is_rare(&self) -> bool {
        self.flags & ITEM_FLAG_RARE != 0
    }

    pub fn is_ex(&self) -> bool {
        self.flags & ITEM_FLAG_EX != 0
    }
}

fn is_equipment(item_id: u32) -> bool {
    matches!(item_id, 0x2800..=0x6FFF)
}

/// `dat_bytes` is a whole item DAT: the layout comes from its first two
/// blocks and the base id from its first block.
pub fn lookup(dat_bytes: &[u8], item_id: u16) -> Option<ItemStatic> {
    let (layout, block) = decoded_block(dat_bytes, item_id)?;
    decode_item_static(&block, layout)
}

fn decode_item_static(block: &[u8], layout: ItemBlockLayout) -> Option<ItemStatic> {
    let stored_id = read_u32_le(block, 0x00)?;
    let flags = read_u16_le(block, ITEM_FLAGS_OFFSET)?;
    let stack_off = ITEM_STACK_OFFSET + layout.header_shift();
    let stack_size = read_u16_le(block, stack_off)?;
    let type_off = ITEM_TYPE_OFFSET + layout.header_shift();
    let item_type = read_u16_le(block, type_off)?;
    let mut preparation_scalar =
        if layout == ItemBlockLayout::Retail2026 && (0x1000..0x2000).contains(&stored_id) {
            read_u16_le(block, 0x10)
        } else {
            None
        };
    // The qualified retail layout carries furnishing element and storage here.
    // The older block layout has not been qualified for these fields.
    let furnishing = if layout == ItemBlockLayout::Retail2026 && matches!(item_type, 10 | 12 | 14) {
        let off = 0x0e + layout.header_shift();
        let element = read_u16_le(block, off)?;
        let storage = read_u16_le(block, off + 2)?;
        u8::try_from(element)
            .ok()
            .filter(|value| *value < 8)
            .map(|element| Furnishing { element, storage })
    } else {
        None
    };

    let (
        slot_mask,
        races_mask,
        jobs_mask,
        level,
        superior_level,
        item_level,
        skill,
        max_charges,
        recast_base,
        use_delay,
    ) = if is_equipment(stored_id) {
        let mut off = ITEM_EQUIPMENT_TAIL_OFFSET + layout.header_shift();
        let level = read_u16_le(block, off)?;
        off += 2;
        let slots = read_u16_le(block, off)?;
        off += 2;
        let races = read_u16_le(block, off)?;
        off += 2;
        off += layout.races_gap();
        let jobs = read_u32_le(block, off)?;
        off += 4;

        // A u16 superior level, then a u16 that is nonzero on shields only.
        // Measured on the retail-2026-11 item DATs: the first word holds
        // 1..=5 on level-99 equipment only (Hope Masque 4, Revelation
        // Masque 5). The Legacy layout has not been measured.
        let superior_level = match layout {
            ItemBlockLayout::Retail2026 => read_u16_le(block, off)?,
            ItemBlockLayout::Legacy => 0,
        };
        off += 4;

        // Damage, delay and DPS (u16 each), then the skill byte, the jug
        // size and four unknown bytes.
        let mut skill = 0;
        if is_weapon(stored_id) {
            skill = *block.get(off + 6)?;
            off += 6 + 1 + 1 + 4;
        }
        let max_charges = *block.get(off)?;
        off += 1;

        // The casting time byte, then a u16 use delay. Equipment with
        // charges is usable, and this byte is its preparation scalar.
        if layout == ItemBlockLayout::Retail2026 && max_charges > 0 {
            preparation_scalar = Some(u16::from(*block.get(off)?));
        }
        let use_delay = match layout {
            ItemBlockLayout::Retail2026 => Some(read_u16_le(block, off + 1)?),
            ItemBlockLayout::Legacy => None,
        };
        off += 1 + 2;
        let reuse_delay = read_u32_le(block, off)?;
        off += 4;

        // A u16, then the item level byte: block 0x36 on weapons and 0x2A
        // on armor. Identified binary FFXiMain 2026-11-02: the weapon and
        // armor record setups (0x1015dc60, 0x1015dab5) point the card's
        // item-level field here, and the card reads it as a byte
        // (0x1013ed45). The Legacy layout has not been measured.
        let item_level = match layout {
            ItemBlockLayout::Retail2026 => *block.get(off + 2)?,
            ItemBlockLayout::Legacy => 0,
        };
        (
            slots,
            races,
            jobs,
            (level.min(u8::MAX as u16)) as u8,
            (superior_level.min(u8::MAX as u16)) as u8,
            item_level,
            skill,
            max_charges,
            reuse_delay,
            use_delay,
        )
    } else {
        (0, 0, 0, 0, 0, 0, 0, 0, 0, None)
    };

    let strings = read_item_strings(block).unwrap_or_default();
    let icon = decode_icon(block);

    Some(ItemStatic {
        name: strings.name,
        log_name: strings.log_name,
        log_name_plural: strings.log_name_plural,
        description: strings.description,
        slot_mask,
        jobs_mask,
        races_mask,
        level,
        superior_level,
        item_level,
        skill,
        flags,
        max_charges,
        recast_base,
        item_type: item_type.min(u8::MAX as u16) as u8,
        furnishing,
        preparation_scalar,
        use_delay,
        stack_size,
        icon,
    })
}

pub fn icon_at(dat_bytes: &[u8], item_id: u16) -> Option<GraphicImage> {
    let (_, block) = decoded_block(dat_bytes, item_id)?;
    decode_icon(&block)
}

struct ItemDatFile {
    path: PathBuf,
    base: u16,
    blocks: usize,
    layout: ItemBlockLayout,
}

/// The retail item database resolved across the per-type DATs. Each file is a
/// gap-free ascending array of fixed-size blocks, so a lookup is `O(1)`: pick
/// the file whose `[base, base + blocks)` covers the id, then read block
/// `id - base`. Blocks are read on demand (and decoded with the per-byte
/// rotate-right-5 obfuscation), so the table itself stays tiny.
#[derive(Default)]
pub struct ItemTable {
    files: Vec<ItemDatFile>,
    skipped: Vec<ItemDatError>,
}

impl ItemTable {
    /// Open every available item DAT under `root_dir` (the retail install root).
    /// The tables there place each [`ITEM_DAT_FILE_IDS`] entry, so a caller
    /// holding only a path still reads through the FTABLE and any Pivot
    /// overlay; a directory carrying no tables (a synthetic fixture) falls back
    /// to the ROM paths the ids were measured at. Costs a second table load,
    /// which [`ItemTable::open_from_root`] avoids.
    pub fn open(root_dir: &Path) -> ItemTable {
        match crate::DatRoot::open(root_dir) {
            Ok(root) => Self::open_from_root(&root),
            Err(_) => Self::open_paths(
                ITEM_DAT_FILE_IDS
                    .iter()
                    .filter_map(|&id| era_rom_path(id))
                    .map(|rel| root_dir.join(rel)),
            ),
        }
    }

    /// Overlay-aware: resolves every [`ITEM_DAT_FILE_IDS`] entry through the
    /// install's VTABLE/FTABLE, skipping the ids it cannot place.
    pub fn open_from_root(root: &crate::DatRoot) -> ItemTable {
        Self::open_paths(
            ITEM_DAT_FILE_IDS
                .iter()
                .filter_map(|&id| root.resolve(id).ok())
                .map(|loc| loc.path_under(root)),
        )
    }

    /// A missing file is silently absent; a present but unusable one is skipped
    /// and reported by [`ItemTable::skipped`], so a partial install still
    /// yields whatever ranges it has.
    fn open_paths(paths: impl Iterator<Item = PathBuf>) -> ItemTable {
        let mut files = Vec::new();
        let mut skipped = Vec::new();
        for path in paths {
            let Ok(meta) = std::fs::metadata(&path) else {
                continue;
            };
            let len = meta.len() as usize;
            let Some(layout) = ItemBlockLayout::probe_file(&path) else {
                skipped.push(ItemDatError::LayoutUndetected { path });
                continue;
            };
            let stride = layout.stride();
            if len == 0 || !len.is_multiple_of(stride) {
                skipped.push(ItemDatError::UnalignedLength {
                    path,
                    len,
                    layout: layout.name(),
                    stride,
                });
                continue;
            }
            let Some(base) = block_id_at(&path, 0) else {
                skipped.push(ItemDatError::HeaderUnreadable { path });
                continue;
            };
            let blocks = if block_id_at(&path, stride) == Some(0) {
                1
            } else {
                len / stride
            };
            files.push(ItemDatFile {
                path,
                base: base as u16,
                blocks,
                layout,
            });
        }
        ItemTable { files, skipped }
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// Present item DATs that could not be opened, in [`ITEM_DAT_FILE_IDS`]
    /// order.
    pub fn skipped(&self) -> &[ItemDatError] {
        &self.skipped
    }

    /// Layouts present across the opened files, deduplicated in file order. A
    /// healthy install has exactly one.
    pub fn layouts(&self) -> Vec<ItemBlockLayout> {
        let mut out: Vec<ItemBlockLayout> = Vec::new();
        for f in &self.files {
            if !out.contains(&f.layout) {
                out.push(f.layout);
            }
        }
        out
    }

    fn block(&self, item_id: u16) -> Option<(ItemBlockLayout, Vec<u8>)> {
        let file = self
            .files
            .iter()
            .find(|f| item_id >= f.base && ((item_id - f.base) as usize) < f.blocks)?;
        let stride = file.layout.stride();
        let offset = (item_id - file.base) as usize * stride;
        let mut block = read_at(&file.path, offset, stride)?;
        decode_bytes(&mut block);
        (read_u32_le(&block, 0x00)? as u16 == item_id).then_some((file.layout, block))
    }

    pub fn lookup(&self, item_id: u16) -> Option<ItemStatic> {
        let (layout, block) = self.block(item_id)?;
        decode_item_static(&block, layout)
    }

    /// `None` when the item has no log strings or takes an unobserved form.
    pub fn log_article(&self, item_id: u16) -> Option<LogArticle> {
        let (_, block) = self.block(item_id)?;
        read_item_strings(&block)?.article
    }

    /// The common DAT sort value, independent of names, icons, and equipment tails.
    pub fn sort_value(&self, item_id: u16) -> Option<u16> {
        let (layout, block) = self.block(item_id)?;
        let offset = ITEM_TYPE_OFFSET + 2 + layout.header_shift();
        read_u16_le(&block, offset)
    }

    pub fn name(&self, item_id: u16) -> Option<String> {
        read_item_strings(&self.block(item_id)?.1).map(|strings| strings.name)
    }

    /// Every item's name, reading each item DAT once. A caller that wants an id
    /// for a name builds its map from this; a lookup by id uses
    /// [`ItemTable::name`].
    pub fn names(&self) -> Vec<(u16, String)> {
        let mut out = Vec::new();
        for file in &self.files {
            let Ok(data) = std::fs::read(&file.path) else {
                continue;
            };
            for (index, raw) in data
                .chunks_exact(file.layout.stride())
                .take(file.blocks)
                .enumerate()
            {
                let mut block = raw.to_vec();
                decode_bytes(&mut block);
                let item_id = file.base.wrapping_add(index as u16);
                if read_u32_le(&block, 0x00).map(|id| id as u16) != Some(item_id) {
                    continue;
                }
                if let Some(strings) = read_item_strings(&block) {
                    out.push((item_id, strings.name));
                }
            }
        }
        out
    }

    pub fn icon(&self, item_id: u16) -> Option<GraphicImage> {
        decode_icon(&self.block(item_id)?.1)
    }

    /// The Maze fields of a tabula, voucher or rune item.
    pub fn maze_data(&self, item_id: u16) -> Option<MazeItemData> {
        let (layout, block) = self.block(item_id)?;
        decode_maze(&block, layout)
    }

    /// Who may register a Celestite item. `None` outside the Celestite ids
    /// and for layouts whose Celestite block is unmeasured.
    pub fn celestite_gate(&self, item_id: u16) -> Option<CelestiteGate> {
        let (layout, block) = self.block(item_id)?;
        decode_celestite_gate(&block, layout)
    }

    /// The automaton fields of a puppet item (heads, frames and attachments).
    /// `None` for other items and for layouts whose puppet block is unmeasured.
    pub fn puppet(&self, item_id: u16) -> Option<PuppetItem> {
        let (layout, block) = self.block(item_id)?;
        decode_puppet(&block, layout)
    }
}

/// Item types of the Maze items (research F6,
/// docs/maze-monger-research-20261202.md).
const ITEM_TYPE_MAZE_TABULA: [u16; 2] = [0x16, 0x17];
const ITEM_TYPE_MAZE_VOUCHER: u16 = 0x18;
const ITEM_TYPE_MAZE_RUNE: u16 = 0x19;
/// The type-specific data of the Maze items, before the header shift.
const MAZE_DATA_OFFSET: usize = 0x12;
/// A tabula cell that takes no rune.
pub const MAZE_CELL_BLOCKED: u8 = 0xfe;
/// The rune element byte of a rune with no element.
pub const MAZE_ELEMENT_NONE: u8 = 0xff;

/// What a Maze item block carries beyond names and icon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MazeItemData {
    /// The 5x5 cell map, row-major: open, blocked or an element 0 to 7.
    Tabula { cells: [u8; 25] },
    /// Bit i allows rune item 28800 + i.
    Voucher { rune_mask: [u64; 8] },
    /// The element (0 to 7, or [`MAZE_ELEMENT_NONE`]) and the piece shape.
    Rune { element: u8, shape: u8 },
}

fn decode_maze(block: &[u8], layout: ItemBlockLayout) -> Option<MazeItemData> {
    let item_type = read_u16_le(block, ITEM_TYPE_OFFSET + layout.header_shift())?;
    let data = block.get(MAZE_DATA_OFFSET + layout.header_shift()..)?;
    if ITEM_TYPE_MAZE_TABULA.contains(&item_type) {
        return Some(MazeItemData::Tabula {
            cells: data.get(..25)?.try_into().ok()?,
        });
    }
    match item_type {
        ITEM_TYPE_MAZE_VOUCHER => {
            let bytes = data.get(..64)?;
            Some(MazeItemData::Voucher {
                rune_mask: std::array::from_fn(|i| {
                    u64::from_le_bytes(bytes[i * 8..i * 8 + 8].try_into().expect("8 bytes"))
                }),
            })
        }
        ITEM_TYPE_MAZE_RUNE => Some(MazeItemData::Rune {
            element: *data.first()?,
            shape: *data.get(1)?,
        }),
        _ => None,
    }
}

/// The registration gate of a Celestite item block. A block with no gate data
/// holds zeros, which allow no type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CelestiteGate {
    /// The lowest main job level that may register it.
    pub level: u8,
    /// Bit k allows alter ego type k, 1 (tank) to 6 (support).
    pub types: u8,
}

/// Celestite items, ids 29425 to 29455.
const CELESTITE_ITEMS: std::ops::RangeInclusive<u32> = 0x72f1..=0x730f;
/// Block offset of the level byte; the type mask follows. Identified binary
/// FFXiMain 2026-11-02: the list draw dims a row on these two bytes
/// (0x101181a0, 0x101181d0). Measured on ROM/217/21.DAT of 30261102_0, where
/// indexes 1 to 6 carry level 99 and mask 0xfe.
const CELESTITE_GATE_OFFSET: usize = 0x14;

fn decode_celestite_gate(block: &[u8], layout: ItemBlockLayout) -> Option<CelestiteGate> {
    if layout != ItemBlockLayout::Retail2026
        || !CELESTITE_ITEMS.contains(&read_u32_le(block, 0x00)?)
    {
        return None;
    }
    Some(CelestiteGate {
        level: *block.get(CELESTITE_GATE_OFFSET)?,
        types: *block.get(CELESTITE_GATE_OFFSET + 1)?,
    })
}

/// What a puppet item block carries beyond names and icon. Measured on the
/// retail-2026-11 puppet DAT (`ROM/118/110.DAT`); the Legacy layout is unmeasured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PuppetItem {
    /// 0 head, 1 frame, 2..=9 the attachment families.
    pub family: u8,
    /// Element values in the order fire, ice, wind, earth, thunder, water, light, dark:
    /// a head or frame's capacity, or an attachment's cost.
    pub elements: [u8; 8],
}

fn decode_puppet(block: &[u8], layout: ItemBlockLayout) -> Option<PuppetItem> {
    if layout != ItemBlockLayout::Retail2026 {
        return None;
    }
    let id = read_u32_le(block, 0x00)?;
    if !(0x2000..0x2200).contains(&id) {
        return None;
    }
    let family = u8::try_from(read_u32_le(block, 0x0c)?).ok()?;
    let kind = read_u32_le(block, 0x10)?;
    // Head, frame and attachment blocks carry 1, 2 and 3; unused ids carry zero.
    if family > 9 || kind != [1, 2, 3][usize::from(family.min(2))] {
        return None;
    }
    let packed = block.get(0x14..0x18)?;
    let elements = std::array::from_fn(|i| (packed[i / 2] >> (4 * (i % 2))) & 0x0f);
    Some(PuppetItem { family, elements })
}

fn read_at(path: &Path, offset: usize, len: usize) -> Option<Vec<u8>> {
    let mut f = std::fs::File::open(path).ok()?;
    f.seek(SeekFrom::Start(offset as u64)).ok()?;
    let mut buf = vec![0u8; len];
    f.read_exact(&mut buf).ok()?;
    Some(buf)
}

fn block_id_at(path: &Path, offset: usize) -> Option<u32> {
    let mut head = read_at(path, offset, 4)?;
    decode_bytes(&mut head);
    read_u32_le(&head, 0)
}

fn decode_bytes(bytes: &mut [u8]) {
    for b in bytes.iter_mut() {
        *b = rotate_byte_right(*b, ITEM_BLOCK_SHIFT);
    }
}

fn is_weapon(item_id: u32) -> bool {
    matches!(item_id, 0x4000..=0x59FF)
}

fn decoded_block(dat_bytes: &[u8], item_id: u16) -> Option<(ItemBlockLayout, Vec<u8>)> {
    let layout = ItemBlockLayout::detect(dat_bytes)?;
    let stride = layout.stride();
    let mut head = dat_bytes.get(0..4)?.to_vec();
    decode_bytes(&mut head);
    let base = read_u32_le(&head, 0)?;
    let index = (item_id as u32).checked_sub(base)? as usize;
    let start = index.checked_mul(stride)?;
    let end = start.checked_add(stride)?;
    let mut block = dat_bytes.get(start..end)?.to_vec();
    decode_bytes(&mut block);
    (read_u32_le(&block, 0x00)? == item_id as u32).then_some((layout, block))
}

fn decode_icon(block: &[u8]) -> Option<GraphicImage> {
    let size = read_u32_le(block, ITEM_ICON_OFFSET)? as usize;
    if size == 0 {
        return None;
    }
    let start = ITEM_ICON_OFFSET + 4;
    let end = start.checked_add(size)?;
    let chunk = block.get(start..end.min(block.len()))?;
    map_image::parse_graphic_icon(chunk)
        .ok()
        .flatten()
        .map(|(img, _)| img)
}

#[derive(Debug, Default)]
struct ItemStrings {
    name: String,
    log_name: String,
    log_name_plural: String,
    description: String,
    article: Option<LogArticle>,
}

/// The indefinite article the game prints before an item's singular log name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogArticle {
    A,
    An,
    /// Paired equipment: the reference prints "caught a pair of rusty
    /// leggings!" for log name "rusty leggings".
    PairOf,
}

impl LogArticle {
    pub fn word(self) -> &'static str {
        match self {
            LogArticle::A => "a",
            LogArticle::An => "an",
            LogArticle::PairOf => "a pair of",
        }
    }

    /// What stays in front of the log name when "the" takes the article's place: the
    /// reference asks "... for the pair of cesti?".
    pub fn counter(self) -> &'static str {
        match self {
            LogArticle::A | LogArticle::An => "",
            LogArticle::PairOf => "pair of ",
        }
    }
}

// The count==5 string table is (0=display name, 1=numeric kind flag,
// 2=log name singular, 3=log name plural, 4=description) — POLUtils Item.cs's
// LogNameSingular/LogNamePlural layout, verified against this install
// (id 636 "Chamomile" logs as "sprig of chamomile", a distinct string).
// Entry 1 holds a number, not text. In install 30261006_0 it is 0 where the
// log name takes "a" and 1 where it takes "an"; 2 marks paired equipment, printed
// with "a pair of"; 3 marks suited equipment, whose printed form is unobserved.
const STRING_TABLE_ARTICLE: usize = 1;
const STRING_TABLE_LOG_NAME: usize = 2;
const STRING_TABLE_LOG_NAME_PLURAL: usize = 3;
const STRING_TABLE_DESCRIPTION: usize = 4;

/// The table's first descriptor points just past the descriptors, so a
/// candidate count word is accepted only when the word after it agrees.
fn string_table_body_offset(count: usize) -> usize {
    STRING_TABLE_COUNT_LEN + count * STRING_TABLE_META_LEN
}

fn read_item_strings(block: &[u8]) -> Option<ItemStrings> {
    let table_region_end = ITEM_ICON_OFFSET;

    let mut probe = STRING_TABLE_PROBE_START;
    while probe + STRING_TABLE_COUNT_LEN <= table_region_end {
        let count = read_u32_le(block, probe)?;
        if (1..=STRING_TABLE_MAX_ENTRIES).contains(&count) {
            let count = count as usize;
            let first_meta = probe + STRING_TABLE_COUNT_LEN;
            let first_rel = read_u32_le(block, first_meta)? as usize;
            let body_start = probe + string_table_body_offset(count);
            if first_rel == string_table_body_offset(count) && body_start <= table_region_end {
                if let Some(parsed) = parse_string_table(block, probe, count) {
                    return Some(parsed);
                }
            }
        }
        probe += STRING_TABLE_COUNT_LEN;
    }
    None
}

fn parse_string_table(block: &[u8], table_off: usize, count: usize) -> Option<ItemStrings> {
    let mut metas = Vec::with_capacity(count);
    for i in 0..count {
        let m = table_off + STRING_TABLE_COUNT_LEN + i * STRING_TABLE_META_LEN;
        let rel_off = read_u32_le(block, m)? as usize;
        let kind = read_u32_le(block, m + 4)?;
        metas.push((rel_off, kind));
    }

    let read_at = |rel_off: usize| -> Option<String> {
        let abs = table_off + rel_off;
        read_inline_string(block, abs)
    };

    let name = read_at(metas.first()?.0)?;
    let article = (count == 5)
        .then(|| table_off + metas[STRING_TABLE_ARTICLE].0)
        .and_then(|at| read_u32_le(block, at))
        .and_then(|word| match word {
            0 => Some(LogArticle::A),
            1 => Some(LogArticle::An),
            2 => Some(LogArticle::PairOf),
            _ => None,
        });
    let (log_name, log_name_plural, description) = match count {
        5 => (
            read_at(metas[STRING_TABLE_LOG_NAME].0).unwrap_or_default(),
            read_at(metas[STRING_TABLE_LOG_NAME_PLURAL].0).unwrap_or_default(),
            read_at(metas[STRING_TABLE_DESCRIPTION].0).unwrap_or_default(),
        ),
        2 => (
            String::new(),
            String::new(),
            read_at(metas[1].0).unwrap_or_default(),
        ),
        _ => Default::default(),
    };

    if name.is_empty() {
        return None;
    }
    let fallback = |s: String| if s.is_empty() { name.clone() } else { s };
    Some(ItemStrings {
        log_name: fallback(log_name),
        log_name_plural: fallback(log_name_plural),
        name,
        description,
        article,
    })
}

fn read_inline_string(block: &[u8], at: usize) -> Option<String> {
    if read_u32_le(block, at)? != 1 {
        return None;
    }
    for i in 1..=6 {
        if read_u32_le(block, at + i * 4)? != 0 {
            return None;
        }
    }
    let text_start = at + 7 * 4;
    let mut end = text_start;
    while end < block.len() && block[end] != 0 {
        end += 1;
    }
    Some(decode_text(&block[text_start..end]))
}

/// Item text is the game's coding: ASCII, Shift-JIS pairs such as the range separator `0x8160`,
/// the accented Latin row and the element icons. [`ffxi_proto::text`] owns it.
fn decode_text(bytes: &[u8]) -> String {
    ffxi_proto::text::decode(bytes)
}

#[inline]
fn rotate_byte_right(b: u8, shift: u32) -> u8 {
    b.rotate_right(shift)
}

#[cfg(test)]
mod tests {
    #[test]
    fn puppet_blocks_decode_family_and_low_nibble_first_elements() {
        let block = |id: u32, family: u32, kind: u32, packed: [u8; 4]| {
            let mut b = vec![0u8; ItemBlockLayout::Retail2026.stride()];
            b[0..4].copy_from_slice(&id.to_le_bytes());
            b[0x0c..0x10].copy_from_slice(&family.to_le_bytes());
            b[0x10..0x14].copy_from_slice(&kind.to_le_bytes());
            b[0x14..0x18].copy_from_slice(&packed);
            b
        };
        // Valoredge Head as measured: 03 32 02 02 is fire 3, ice 0, wind 2, earth 3, ...
        let head = decode_puppet(
            &block(0x2002, 0, 1, [0x03, 0x32, 0x02, 0x02]),
            ItemBlockLayout::Retail2026,
        )
        .unwrap();
        assert_eq!((head.family, head.elements), (0, [3, 0, 2, 3, 2, 0, 2, 0]));
        let attachment = decode_puppet(
            &block(0x2101, 2, 3, [0x01, 0, 0, 0]),
            ItemBlockLayout::Retail2026,
        )
        .unwrap();
        assert_eq!(attachment.family, 2);
        assert_eq!(attachment.elements[0], 1);
        // An unused id and the unmeasured layout read as no puppet item.
        assert!(decode_puppet(&block(0x2007, 0, 0, [0; 4]), ItemBlockLayout::Retail2026).is_none());
        assert!(decode_puppet(&block(0x2002, 0, 1, [0; 4]), ItemBlockLayout::Legacy).is_none());
    }

    use super::*;
    use crate::DatRoot;

    #[test]
    fn element_markers_decode_for_all_eight_selectors() {
        for (index, selector) in (0x1Fu8..=0x26).enumerate() {
            let want = char::from_u32(0xE000 + index as u32).unwrap();
            assert_eq!(
                decode_text(&[b'a', 0xEF, selector, b'+', b'4', b'0']),
                format!("a{want}+40")
            );
        }
        assert_eq!(decode_text(&[0xEF, 0x27, b'+']), "\u{fffd}+");
        assert_eq!(decode_text(&[b'x', 0xEF]), "x\u{fffd}");
    }

    #[test]
    fn a_range_separator_decodes_as_one_wide_tilde() {
        // Tamas Ring (item 15545) description bytes.
        assert_eq!(
            decode_text(b"MP+15\x81\x6030 INT+2\x81\x605"),
            "MP+15\u{ff5e}30 INT+2\u{ff5e}5"
        );
    }

    #[test]
    fn furnishing_fields_are_separate_from_ordinary_item_headers() {
        for (kind, element, storage) in [(10u16, 5u16, 1u16), (12, 3, 1), (14, 6, 28)] {
            let mut block = vec![0; 0x1400];
            block[0..4].copy_from_slice(&2u32.to_le_bytes());
            block[10..12].copy_from_slice(&kind.to_le_bytes());
            block[16..18].copy_from_slice(&element.to_le_bytes());
            block[18..20].copy_from_slice(&storage.to_le_bytes());
            let item = decode_item_static(&block, ItemBlockLayout::Retail2026).unwrap();
            assert_eq!(
                item.furnishing,
                Some(Furnishing {
                    element: element as u8,
                    storage
                })
            );
            block[10..12].copy_from_slice(&11u16.to_le_bytes());
            assert_eq!(
                decode_item_static(&block, ItemBlockLayout::Retail2026)
                    .unwrap()
                    .furnishing,
                None
            );
        }
        let mut legacy = vec![0; 0xc00];
        legacy[8..10].copy_from_slice(&10u16.to_le_bytes());
        assert_eq!(
            decode_item_static(&legacy, ItemBlockLayout::Legacy)
                .unwrap()
                .furnishing,
            None
        );
    }

    #[test]
    fn preparation_scalar_is_scoped_to_retail_usable_items() {
        let mut block = vec![0; 0x1400];
        block[0..4].copy_from_slice(&4112u32.to_le_bytes());
        block[16..18].copy_from_slice(&4u16.to_le_bytes());
        assert_eq!(
            decode_item_static(&block, ItemBlockLayout::Retail2026)
                .unwrap()
                .preparation_scalar,
            Some(4)
        );
        block[16..18].copy_from_slice(&0u16.to_le_bytes());
        assert_eq!(
            decode_item_static(&block, ItemBlockLayout::Retail2026)
                .unwrap()
                .preparation_scalar,
            Some(0)
        );
        block[0..4].copy_from_slice(&2u32.to_le_bytes());
        assert_eq!(
            decode_item_static(&block, ItemBlockLayout::Retail2026)
                .unwrap()
                .preparation_scalar,
            None
        );
        block[0..4].copy_from_slice(&4112u32.to_le_bytes());
        assert_eq!(
            decode_item_static(&block, ItemBlockLayout::Legacy)
                .unwrap()
                .preparation_scalar,
            None
        );
    }

    #[test]
    fn chargeable_equipment_reads_its_casting_time_byte() {
        let mut block = vec![0; 0x1400];
        block[0..4].copy_from_slice(&28652u32.to_le_bytes());
        // Max charges 0x20, casting time 0x21.
        block[0x21] = 8;
        let item = decode_item_static(&block, ItemBlockLayout::Retail2026).unwrap();
        assert_eq!(item.preparation_scalar, None, "no charges, no use");
        block[0x20] = 1;
        let item = decode_item_static(&block, ItemBlockLayout::Retail2026).unwrap();
        assert_eq!((item.max_charges, item.preparation_scalar), (1, Some(8)));
        block[0x22..0x24].copy_from_slice(&30u16.to_le_bytes());
        let item = decode_item_static(&block, ItemBlockLayout::Retail2026).unwrap();
        assert_eq!(item.use_delay, Some(30));
        assert_eq!(
            decode_item_static(&block[..0xc00], ItemBlockLayout::Legacy)
                .unwrap()
                .use_delay,
            None
        );
    }

    #[test]
    fn superior_level_follows_the_retail_jobs_mask() {
        let mut block = vec![0; 0x1400];
        block[0..4].copy_from_slice(&24120u32.to_le_bytes());
        // Level 0x10, slots, races, reserved, jobs 0x18, superior level 0x1C,
        // shield size 0x1E.
        block[0x10..0x12].copy_from_slice(&99u16.to_le_bytes());
        block[0x18..0x1C].copy_from_slice(&0x2402u32.to_le_bytes());
        block[0x1C..0x1E].copy_from_slice(&4u16.to_le_bytes());
        block[0x1E..0x20].copy_from_slice(&3u16.to_le_bytes());
        let item = decode_item_static(&block, ItemBlockLayout::Retail2026).unwrap();
        assert_eq!((item.level, item.jobs_mask), (99, 0x2402));
        assert_eq!(item.superior_level, 4);
        let legacy = &block[..0xc00];
        assert_eq!(
            decode_item_static(legacy, ItemBlockLayout::Legacy)
                .unwrap()
                .superior_level,
            0
        );
    }

    #[test]
    fn item_level_follows_the_reuse_delay() {
        let mut block = vec![0; 0x1400];
        // Armor: reuse delay 0x24, a u16 at 0x28, the item level at 0x2A.
        block[0..4].copy_from_slice(&23758u32.to_le_bytes());
        block[0x2A] = 119;
        block[0x2B] = 1;
        let armor = decode_item_static(&block, ItemBlockLayout::Retail2026).unwrap();
        assert_eq!(armor.item_level, 119);
        // Weapons carry 12 more tail bytes, so the byte moves to 0x36.
        block[0..4].copy_from_slice(&21621u32.to_le_bytes());
        assert_eq!(
            decode_item_static(&block, ItemBlockLayout::Retail2026)
                .unwrap()
                .item_level,
            0
        );
        block[0x36] = 119;
        assert_eq!(
            decode_item_static(&block, ItemBlockLayout::Retail2026)
                .unwrap()
                .item_level,
            119
        );
        let legacy = &block[..0xc00];
        assert_eq!(
            decode_item_static(legacy, ItemBlockLayout::Legacy)
                .unwrap()
                .item_level,
            0
        );
    }

    #[test]
    #[ignore = "requires the qualified November game install"]
    fn installed_item_levels_match_reference_cards() {
        let root = DatRoot::open(std::env::var_os("FFXI_DAT_PATH").expect("set FFXI_DAT_PATH"))
            .unwrap()
            .with_overlays(Vec::new());
        let table = ItemTable::open_from_root(&root);
        // Naegling, Flametongue, Mpaca's Cap and Inyanga Dastanas show
        // <Item Level:119> on the reference card; Maple Shield and Bronze
        // Sword show no item-level row.
        for (id, item_level) in [
            (21621, 119),
            (20664, 119),
            (23758, 119),
            (25806, 119),
            (12290, 0),
            (16535, 0),
        ] {
            assert_eq!(
                table.lookup(id).unwrap().item_level,
                item_level,
                "item {id}"
            );
        }
    }

    #[test]
    #[ignore = "requires the qualified November game install"]
    fn installed_paired_equipment_takes_a_pair_of() {
        let root = DatRoot::open(std::env::var_os("FFXI_DAT_PATH").expect("set FFXI_DAT_PATH"))
            .unwrap()
            .with_overlays(Vec::new());
        let table = ItemTable::open_from_root(&root);
        // Rusty leggings, which the reference fishing line names "a pair of
        // rusty leggings".
        assert_eq!(table.log_article(14117), Some(LogArticle::PairOf));
        assert_eq!(table.lookup(14117).unwrap().log_name, "rusty leggings");
    }

    #[test]
    #[ignore = "requires the qualified November game install"]
    fn installed_superior_levels_match_measured_records() {
        let root = DatRoot::open(std::env::var_os("FFXI_DAT_PATH").expect("set FFXI_DAT_PATH"))
            .unwrap()
            .with_overlays(Vec::new());
        let table = ItemTable::open_from_root(&root);
        // Hope Masque, Revelation Masque, Pummeler's Mask +2, Skia Grip.
        for (id, superior) in [(24120, 4), (24122, 5), (23040, 0), (18795, 4)] {
            assert_eq!(
                table.lookup(id).unwrap().superior_level,
                superior,
                "item {id}"
            );
        }
    }

    #[test]
    #[ignore = "requires the qualified November game install"]
    fn installed_usable_preparation_scalars_match_reference_records() {
        let root = DatRoot::open(std::env::var_os("FFXI_DAT_PATH").expect("set FFXI_DAT_PATH"))
            .unwrap()
            .with_overlays(Vec::new());
        let table = ItemTable::open_from_root(&root);
        // Hatchling Shield is chargeable equipment.
        for (id, scalar) in [
            (4098, 0),
            (4112, 4),
            (4116, 4),
            (4120, 16),
            (4124, 8),
            (28652, 8),
        ] {
            assert_eq!(table.lookup(id).unwrap().preparation_scalar, Some(scalar));
        }
        // The same tail gives the shield's one charge and one-day reuse.
        let shield = table.lookup(28652).unwrap();
        assert_eq!((shield.max_charges, shield.recast_base), (1, 86400));
        // Treat Staff II and Shaded moogle rod +1 show a 0:30 equip delay.
        for id in [17588, 21951] {
            assert_eq!(table.lookup(id).unwrap().use_delay, Some(30), "item {id}");
        }
    }

    #[test]
    #[ignore = "requires the qualified November game install"]
    fn installed_furnishings_match_observed_details() {
        let root = DatRoot::open(std::env::var_os("FFXI_DAT_PATH").expect("set FFXI_DAT_PATH"))
            .unwrap()
            .with_overlays(Vec::new());
        let table = ItemTable::open_from_root(&root);
        for (id, element, storage) in [(2, 5, 1), (217, 3, 1), (46, 5, 5), (256, 6, 28)] {
            assert_eq!(
                table.lookup(id).unwrap().furnishing,
                Some(Furnishing { element, storage })
            );
        }
    }

    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with the qualified October item assets"]
    fn canonical_stack_sizes_match_known_items() {
        let root = DatRoot::open(std::env::var_os("FFXI_DAT_PATH").expect("set FFXI_DAT_PATH"))
            .unwrap()
            .with_overlays(Vec::new());
        let table = ItemTable::open_from_root(&root);
        // San d'Orian flour, an antidote, a fire crystal and an onion sword.
        for (id, stack) in [(610, 12), (4148, 12), (4096, 12), (16482, 1)] {
            assert_eq!(table.lookup(id).unwrap().stack_size, stack, "item {id}");
        }
    }

    #[test]
    fn celestite_gate_reads_the_level_and_type_mask_of_celestite_ids_only() {
        let mut block = vec![0; 0x20];
        block[..4].copy_from_slice(&29425u32.to_le_bytes());
        block[CELESTITE_GATE_OFFSET] = 99;
        block[CELESTITE_GATE_OFFSET + 1] = 0xfe;
        let gate = Some(CelestiteGate {
            level: 99,
            types: 0xfe,
        });
        assert_eq!(
            decode_celestite_gate(&block, ItemBlockLayout::Retail2026),
            gate
        );
        assert_eq!(decode_celestite_gate(&block, ItemBlockLayout::Legacy), None);
        block[..4].copy_from_slice(&29424u32.to_le_bytes());
        assert_eq!(
            decode_celestite_gate(&block, ItemBlockLayout::Retail2026),
            None
        );
    }
}
