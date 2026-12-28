use super::*;

#[derive(Debug, Clone, Copy)]
pub struct ItemMax {
    pub capacities: [u16; Self::CONTAINER_COUNT],
    /// Legacy bounds with the reserved slot removed, independent of normalized capacity selection.
    pub legacy_display_capacities: [u16; Self::CONTAINER_COUNT],
    pub satchel_selectable: bool,
    pub locker_access: bool,
}

impl ItemMax {
    /// One capacity per LSB CONTAINER_ID (LOC_INVENTORY..=LOC_RECYCLEBIN),
    /// vendor/server/src/map/item_container.h CONTAINER_ID LOC_INVENTORY.
    pub const CONTAINER_COUNT: usize = 18;
    pub(crate) const SIZE: usize = 96;
    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        if body.len() < Self::SIZE {
            return Err(DecodeError::Truncated(Self::SIZE, body.len()));
        }
        let mut capacities = [0u16; Self::CONTAINER_COUNT];
        // Fall back to the legacy u8 array only when the whole wide array is
        // absent (pre-widening servers). A per-slot fallback would erase LSB's
        // "container disabled" sentinel — ItemNum2 = 0 while the legacy byte
        // stays sized, e.g. a lapsed Mog Locker lease
        // (vendor/server/src/map/packets/s2c/0x01c_item_max.cpp GP_SERV_COMMAND_ITEM_MAX::GP_SERV_COMMAND_ITEM_MAX).
        let wide_at = |i: usize| {
            let off = 18 + 14 + i * 2;
            u16::from_le_bytes(body[off..off + 2].try_into().unwrap())
        };
        let wide_present = (0..Self::CONTAINER_COUNT).any(|i| wide_at(i) != 0);
        for (i, cap) in capacities.iter_mut().enumerate() {
            let raw = if wide_present {
                wide_at(i)
            } else {
                body[i] as u16
            };
            *cap = raw.saturating_sub(1);
        }
        let legacy_display_capacities =
            std::array::from_fn(|i| u16::from(body[i]).saturating_sub(1));
        Ok(Self {
            capacities,
            legacy_display_capacities,
            satchel_selectable: body[crate::map::container::LOC_MOGSATCHEL as usize] >= 30,
            locker_access: wide_at(crate::map::container::LOC_MOGLOCKER as usize) > 0,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemSameState {
    StillLoading,
    AllLoaded,
}

#[derive(Debug, Clone, Copy)]
pub struct ItemSame {
    pub state: ItemSameState,
    pub flags: u32,
}

impl ItemSame {
    pub(crate) const SIZE: usize = 8;
    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        if body.len() < Self::SIZE {
            return Err(DecodeError::Truncated(Self::SIZE, body.len()));
        }
        let state = match body[0] {
            0 => ItemSameState::StillLoading,

            _ => ItemSameState::AllLoaded,
        };
        let flags = u32::from_le_bytes(body[4..8].try_into().unwrap());
        Ok(Self { state, flags })
    }
}

/// Slot lock flags the server stamps on an item.
/// vendor/server/src/map/enums/item_lockflg.h ItemLockFlg.
pub mod lock_flg {
    /// vendor/server/src/map/enums/item_lockflg.h ItemLockFlg `NoDrop` and `Mannequin`; the
    /// delivery send list leaves these rows white (kuluu-next-i0cp).
    pub const NO_DROP: u8 = 0x05;
    pub const MANNEQUIN: u8 = 0x1B;
    /// The slot cannot be picked: LSB raises it for the span of an item use, a synth or a trade
    /// offer and clears it when that resolves (vendor/server/src/map/ai/states/item_state.cpp
    /// CItemState::init and CItemState::Cleanup). For a use it is the only signal that lands
    /// before the ITEM_ATTR carrying the new recast, which LSB only sends at the span's end.
    pub const NO_SELECT: u8 = 0x0F;
}

#[derive(Debug, Clone, Copy)]
pub struct ItemNum {
    pub quantity: u32,

    pub category: u8,

    pub index: u8,

    pub lock_flg: u8,
}

impl ItemNum {
    pub(crate) const SIZE: usize = 8;
    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        if body.len() < Self::SIZE {
            return Err(DecodeError::Truncated(Self::SIZE, body.len()));
        }
        Ok(Self {
            quantity: u32::from_le_bytes(body[0..4].try_into().unwrap()),
            category: body[4],
            index: body[5],
            lock_flg: body[6],
        })
    }
}

/// The look words of a placed mannequin (s2c 0x026). `words[0]` holds the face
/// in its low byte; `words[1..9]` are the head, body, hands, legs, feet, main,
/// sub and ranged model ids. All are zero for another item.
/// vendor/server/src/map/packets/s2c/0x026_item_subcontainer.h.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemSubContainer {
    pub category: u8,
    pub index: u8,
    pub words: [u16; 9],
}

impl ItemSubContainer {
    const WORDS_AT: usize = 6;
    pub(crate) const SIZE: usize = Self::WORDS_AT + 18;
    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        if body.len() < Self::SIZE {
            return Err(DecodeError::Truncated(Self::SIZE, body.len()));
        }
        let mut words = [0u16; 9];
        let (raw, _) = body[Self::WORDS_AT..Self::SIZE].as_chunks::<2>();
        for (word, raw) in words.iter_mut().zip(raw) {
            *word = u16::from_le_bytes(*raw);
        }
        Ok(Self {
            category: body[1],
            index: body[2],
            words,
        })
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ItemList {
    pub quantity: u32,

    pub item_no: u16,
    pub category: u8,
    pub index: u8,
    pub lock_flg: u8,
}

impl ItemList {
    pub(crate) const SIZE: usize = 12;
    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        if body.len() < Self::SIZE {
            return Err(DecodeError::Truncated(Self::SIZE, body.len()));
        }
        Ok(Self {
            quantity: u32::from_le_bytes(body[0..4].try_into().unwrap()),
            item_no: u16::from_le_bytes(body[4..6].try_into().unwrap()),
            category: body[6],
            index: body[7],
            lock_flg: body[8],
        })
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ItemAttr {
    pub quantity: u32,
    pub price: u32,
    pub item_no: u16,
    pub category: u8,
    pub index: u8,
    pub lock_flg: u8,
    pub extdata: [u8; 24],
}

/// Charged-item state from `ItemTimerInfo` extdata.
///
/// `vendor/server/src/map/packets/s2c/0x020_item_attr.cpp
/// GP_SERV_COMMAND_ITEM_ATTR::GP_SERV_COMMAND_ITEM_ATTR` leaves both timestamps
/// stale on the ready path, so `ready` is the authoritative readiness signal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChargeInfo {
    pub charges: u8,
    pub next_use_vana_ts: u32,
    pub use_delay_end_vana_ts: u32,
    pub ready: bool,
}

/// Item extdata byte layout for charged items.
/// vendor/server/src/map/items/exdata/timer_info.h ItemTimerInfo and
/// vendor/server/src/map/packets/s2c/0x020_item_attr.cpp GP_SERV_COMMAND_ITEM_ATTR::GP_SERV_COMMAND_ITEM_ATTR.
mod extdata {
    use core::ops::Range;
    pub(crate) const HEADER_CHARGED: u8 = 0x01;
    /// Only equipment carries the charged header (vendor/server/src/map/packets/s2c/0x020_item_attr.cpp
    /// writes it for charged equipment). Other items' extdata can begin with
    /// the same byte, such as a linkshell id or an Evolith effect.
    pub(crate) const CHARGED_ITEMS: Range<u16> = 0x2800..0x7000;
    pub(crate) const OFF_HEADER: usize = 0;
    pub(crate) const OFF_CHARGES: usize = 1;
    pub(crate) const OFF_FLAGS_HI: usize = 3;
    pub(crate) const NEXT_USE: Range<usize> = 4..8;
    pub(crate) const USE_DELAY_END: Range<usize> = 8..12;
    pub(crate) const FLAG_READY: u8 = 0x40;
}

/// Layout cell of a placed furnishing, from its item extdata.
///
/// The reference reads this from any item it builds as furniture
/// (`FFXiMain.dll` 30261102_0 VA 0x101CEE80): byte 1 bit 0x40 marks the item
/// placed and its low two bits pick the floor; bytes 6 to 9 are signed column,
/// level, row and rotation. Callers decide which items are furnishings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FurnishingExtdata {
    pub floor: u8,
    pub column: i8,
    pub level: i8,
    pub row: i8,
    pub rotation: i8,
}

mod furnishing_extdata {
    pub(crate) const OFF_FLAGS: usize = 1;
    pub(crate) const FLAG_PLACED: u8 = 0x40;
    pub(crate) const FLOOR_MASK: u8 = 0x03;
    pub(crate) const OFF_COLUMN: usize = 6;
    pub(crate) const OFF_LEVEL: usize = 7;
    pub(crate) const OFF_ROW: usize = 8;
    pub(crate) const OFF_ROTATION: usize = 9;
}

impl FurnishingExtdata {
    /// The placed cell, or `None` when the placed bit is clear.
    pub fn decode(extdata: &[u8; 24]) -> Option<Self> {
        use furnishing_extdata::*;
        let flags = extdata[OFF_FLAGS];
        if flags & FLAG_PLACED == 0 {
            return None;
        }
        let signed = |offset: usize| extdata[offset] as i8;
        Some(Self {
            floor: flags & FLOOR_MASK,
            column: signed(OFF_COLUMN),
            level: signed(OFF_LEVEL),
            row: signed(OFF_ROW),
            rotation: signed(OFF_ROTATION),
        })
    }
}

/// The planting state of a flowerpot, from its item extdata. The placement
/// bytes are those of [`FurnishingExtdata`].
///
/// The pinned FFXiMain reads byte 0 as the growth stage and bit 7 of byte 1 as
/// the dried flag to pick the pot menu (stage table 0x103865bc) and the
/// Examine line (function 0x10207e40). Byte 4 is the seed kind: a sow of Herb
/// Seeds set it to 2
/// (docs/mog-gardening-reference-observations-implement-ad37-w39-20261216.json).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlowerpotExtdata {
    pub stage: u8,
    pub dried: bool,
    pub seed: u8,
}

impl FlowerpotExtdata {
    const OFF_STAGE: usize = 0;
    const OFF_FLAGS: usize = 1;
    const OFF_SEED: usize = 4;
    const DRIED_BIT: u8 = 0x80;

    pub fn decode(extdata: &[u8; 24]) -> Self {
        Self {
            stage: extdata[Self::OFF_STAGE],
            dried: extdata[Self::OFF_FLAGS] & Self::DRIED_BIT != 0,
            seed: extdata[Self::OFF_SEED],
        }
    }
}

/// Augment words of an item built by the standard augment text path.
///
/// Byte 0 is the augment kind (0x02, has augments), byte 1 the sub-kind and
/// bytes 2..12 hold five little-endian words: the augment id in the low 11
/// bits and its value in the high 5 bits. The sub-kind selects other builders
/// on bits 0x80, 0x20, 0x10 and 0x08; those decode to `None`. Bit 0x40 marks
/// a trial item, where word 5 holds the trial number and only words 1..4
/// decode (docs/augment-text-client-data-20261202.md sections 2 and 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AugmentExtdata {
    pub words: [u16; 5],
}

mod augment_extdata {
    pub(crate) const OFF_KIND: usize = 0;
    pub(crate) const OFF_SUB_KIND: usize = 1;
    pub(crate) const OFF_WORDS: usize = 2;
    pub(crate) const KIND_HAS_AUGMENTS: u8 = 0x02;
    /// The second augment kind; its badge rule is the gate alone.
    pub(crate) const KIND_AUGMENTS_3: u8 = 0x03;
    /// Sub-kind bits that select a different builder than the standard path.
    pub(crate) const SUB_KIND_OTHER_BUILDER: u8 = 0xB8;
    /// Sub-kind bit 0x10: kind 2 is not augmented for badges.
    pub(crate) const SUB_KIND_BADGE_HIDDEN: u8 = 0x10;
    /// Sub-kind bit 0x02 adds Ex to the badge row.
    pub(crate) const SUB_KIND_BADGE_EX: u8 = 0x02;
    /// Sub-kind bit 0x01 adds the unused 0x0040 flag and reserves an Ex slot.
    pub(crate) const SUB_KIND_BADGE_SLOT: u8 = 0x01;
}

/// The item DAT type words of weapons and armor, the only types that take augments.
const AUGMENT_ITEM_TYPES: std::ops::RangeInclusive<u8> = 4..=5;

/// The item ids that never take augments
/// (docs/augment-text-client-data-20261202.md section 2).
fn is_augment_excluded(item_no: u16) -> bool {
    const NO_ITEM: u16 = 0xFFFF;
    const EXCLUDED: [u16; 9] = [
        0, 0x200, 0x201, 0x202, 0x203, 0x108C, 0x108D, 0x1525, 0x1526,
    ];
    item_no == NO_ITEM || EXCLUDED.contains(&item_no)
}

/// The item whose extdata the detail card decodes whatever its augment kind
/// (docs/extdata-detail-builders-20261202.md section 1).
pub const EVOLITH_ITEM: u16 = 2783;

/// The extdata bytes a detail builder reads.
pub const DETAIL_EXTDATA_LEN: usize = 12;

/// The leading extdata bytes of an item instance that has an augment header,
/// or that is the Evolith item.
pub fn detail_extdata(item_no: u16, extdata: &[u8; 24]) -> Option<[u8; DETAIL_EXTDATA_LEN]> {
    let kind = AugmentHeader::decode(extdata).kind;
    if item_no != EVOLITH_ITEM && kind != 0x02 && kind != 0x03 {
        return None;
    }
    extdata.get(..DETAIL_EXTDATA_LEN)?.try_into().ok()
}

/// Whether an item of DAT type `item_type` carries augment extdata
/// (docs/augment-text-client-data-20261202.md section 2).
pub fn takes_augments(item_no: u16, item_type: u8) -> bool {
    AUGMENT_ITEM_TYPES.contains(&item_type) && !is_augment_excluded(item_no)
}

/// The augment kind and sub-kind in extdata bytes 0 and 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct AugmentHeader {
    pub kind: u8,
    pub sub_kind: u8,
}

impl AugmentHeader {
    pub fn decode(extdata: &[u8; 24]) -> Self {
        use augment_extdata::*;
        Self {
            kind: extdata[OFF_KIND],
            sub_kind: extdata[OFF_SUB_KIND],
        }
    }
}

/// The 50 item ids that never show the Aug badge for kind 2.
/// Recorded in docs/augment-text-client-data-20261202.md section 8 (pin 4cb22de).
pub const AUGMENT_BADGE_EXCLUDED_IDS: [u16; 50] = [
    16607, 16735, 16793, 16892, 16952, 17207, 17275, 17451, 17456, 17507, 17509, 17527, 17589,
    17616, 17654, 17699, 17742, 17743, 17744, 17773, 17793, 17815, 17827, 17933, 17944, 17956,
    18003, 18005, 18034, 18052, 18053, 18097, 18120, 18144, 18146, 18217, 18378, 18426, 18443,
    18492, 18589, 18590, 18592, 18719, 18720, 18753, 18754, 18851, 18944, 19102,
];

/// The augment badge facts of one item instance.
/// Rule: docs/augment-text-client-data-20261202.md section 8 (pin 4cb22de,
/// game 30261102_0). `item_type` is the item DAT type word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AugmentBadges {
    /// The instance shows the Aug badge.
    pub augmented: bool,
    /// The sub-kind adds Ex to this row's flags (bit 0x02).
    pub added_ex: bool,
    /// The row reserves one slot for Ex when the sub-kind has bit 0x01 or 0x02.
    pub reserves_ex_slot: bool,
}

impl AugmentBadges {
    /// The badge rule from the item id, its DAT type word and extdata bytes 0..1.
    pub fn decode(item_no: u16, item_type: u8, kind: u8, sub_kind: u8) -> Self {
        use augment_extdata::*;
        let gate = takes_augments(item_no, item_type);
        let augmented = match kind {
            KIND_HAS_AUGMENTS => {
                gate && sub_kind & SUB_KIND_BADGE_HIDDEN == 0
                    && !AUGMENT_BADGE_EXCLUDED_IDS.contains(&item_no)
            }
            KIND_AUGMENTS_3 => gate,
            _ => false,
        };
        Self {
            augmented,
            added_ex: augmented && sub_kind & SUB_KIND_BADGE_EX != 0,
            reserves_ex_slot: augmented
                && sub_kind & (SUB_KIND_BADGE_EX | SUB_KIND_BADGE_SLOT) != 0,
        }
    }
}

impl AugmentExtdata {
    /// The augment words, or `None` for an item with no standard augments.
    pub fn decode(extdata: &[u8; 24]) -> Option<Self> {
        use augment_extdata::*;
        let header = AugmentHeader::decode(extdata);
        let sub_kind = header.sub_kind;
        if header.kind != KIND_HAS_AUGMENTS || sub_kind & SUB_KIND_OTHER_BUILDER != 0 {
            return None;
        }
        let mut words = [0u16; 5];
        for (i, word) in words.iter_mut().enumerate() {
            let at = OFF_WORDS + i * 2;
            *word = u16::from_le_bytes([extdata[at], extdata[at + 1]]);
        }
        words.iter().any(|w| *w != 0).then_some(Self { words })
    }
}

/// The exdata of a Chocobet Ticket (2479) or Completion Certificate (2481), item DAT type 17
/// (kuluu-next-f6s0.27.6.2; FFXiMain.dll 30261102_0 0x1013F107).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChocoboTicket {
    pub race_number: u32,
    /// Index into the race-name table.
    pub grade: u8,
    /// Shown one higher than stored.
    pub pair: [u8; 2],
    pub quills: u16,
    /// The ticket shows the pair and quills; the certificate shows only the race.
    pub shows_pair: bool,
}

pub const CHOCOBET_TICKET_ITEM: u16 = 2479;
pub const CHOCOBET_CERTIFICATE_ITEM: u16 = 2481;

impl ChocoboTicket {
    pub fn decode(item_no: u16, extdata: &[u8]) -> Option<Self> {
        if item_no != CHOCOBET_TICKET_ITEM && item_no != CHOCOBET_CERTIFICATE_ITEM {
            return None;
        }
        let dword = |at: usize| {
            Some(u32::from_le_bytes(
                extdata.get(at..at + 4)?.try_into().ok()?,
            ))
        };
        let (first, second) = (dword(0)?, dword(4)?);
        Some(Self {
            race_number: first & 0x3_FFFF,
            grade: (first >> 18 & 0x3F) as u8,
            pair: [(first >> 24 & 0xF) as u8 + 1, (first >> 28) as u8 + 1],
            quills: (second & 0x3FF) as u16,
            shows_pair: item_no == CHOCOBET_TICKET_ITEM,
        })
    }

    /// The item help's last line; `race_name` is empty when the table lacks the grade.
    pub fn help_line(&self, race_name: &str) -> String {
        let race = format!("{race_name}({})", self.race_number);
        if !self.shows_pair {
            return format!("<{race}>");
        }
        let [left, right] = self.pair;
        format!("<{left}-{right}({}):{race}>", self.quills)
    }
}

/// The exdata of a Perpetual Hourglass: the state bits at byte 2, the end time
/// at bytes 8-11, the start time at 12-15 and the zone id at 16-17. The times
/// are Unix seconds
/// (docs/message-codes-item-help-paired-observations-20261202.json case G1,
/// pin 4cb22de, game 30261102_0). The void rule is a static lead, not observed:
/// docs/einherjar-entry-research-20261202.md, "Glowing Lamp item".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HourglassExdata {
    pub state: u8,
    pub end_time: u32,
    pub start_time: u32,
    pub zone_id: u16,
}

pub const PERPETUAL_HOURGLASS_ITEM: u16 = 4237;

impl HourglassExdata {
    const OFF_STATE: usize = 2;
    const OFF_END: usize = 8;
    const OFF_START: usize = 12;
    const OFF_ZONE: usize = 16;
    const STATE_MASK: u8 = 0x03;

    pub fn decode(item_no: u16, extdata: &[u8; 24]) -> Option<Self> {
        if item_no != PERPETUAL_HOURGLASS_ITEM {
            return None;
        }
        let dword = |at: usize| {
            u32::from_le_bytes([
                extdata[at],
                extdata[at + 1],
                extdata[at + 2],
                extdata[at + 3],
            ])
        };
        Some(Self {
            state: extdata[Self::OFF_STATE] & Self::STATE_MASK,
            end_time: dword(Self::OFF_END),
            start_time: dword(Self::OFF_START),
            zone_id: u16::from_le_bytes([extdata[Self::OFF_ZONE], extdata[Self::OFF_ZONE + 1]]),
        })
    }

    /// Void draws the help line in grey: any state other than 1 or 2 (static
    /// lead, not observed; docs/einherjar-entry-research-20261202.md).
    pub fn is_void(&self) -> bool {
        !matches!(self.state, 1 | 2)
    }
}

/// The exdata of a measured fish: size at bytes 0-1, weight at 2-3 and the
/// ranked flag in bit 0 of byte 4 (FFXiMain.dll 30261102_0 0x1013EC9C, item
/// DAT type 3). The reference shows no line for size 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FishMeasure {
    pub size: u16,
    pub weight: u16,
    pub ranked: bool,
}

impl FishMeasure {
    pub const ITEM_TYPE: u8 = 3;

    pub fn decode(extdata: &[u8]) -> Option<Self> {
        let word = |at: usize| {
            Some(u16::from_le_bytes(
                extdata.get(at..at + 2)?.try_into().ok()?,
            ))
        };
        let fish = Self {
            size: word(0)?,
            weight: word(2)?,
            ranked: extdata.get(4)? & 1 != 0,
        };
        (fish.size != 0).then_some(fish)
    }

    /// The reference writes "Ranking:×" for every ranked fish.
    pub fn help_line(&self) -> String {
        let rank = if self.ranked { " (Ranking:\u{d7})" } else { "" };
        format!("<{}[Im]/{}[Pz]{rank}>", self.size, self.weight)
    }
}

/// Unfinished Escutcheon progress from the selected slot's ITEM_ATTR extdata.
/// See docs/escutcheon-display-research-20261202.md for the field layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EscutcheonExtdata {
    pub hundredths: u16,
    pub penalty: u8,
    pub objective: u8,
}

impl EscutcheonExtdata {
    pub fn decode(item: u16, bytes: &[u8; 24]) -> Option<Self> {
        let word = u32::from_le_bytes(bytes[8..12].try_into().unwrap());
        let stage = word & 0xf;
        if item < 0x2800 || bytes[0] != 2 || bytes[1] & 0xb8 != 8 || bytes[4] == 0 || stage == 0 {
            return None;
        }
        let raw = u32::from(u16::from_le_bytes([bytes[6], bytes[7]]));
        let rate = (word >> 4) & 0xffff;
        let (divisor, penalty) = match stage {
            1 => (3000, 30u32.saturating_sub(raw / 100)),
            2 => (5000, (raw / 300).min(15)),
            3 => (10000, (128u32.saturating_sub(rate) / 3).min(30)),
            4 => (30000, 0),
            _ => (9999, 100),
        };
        Some(Self {
            hundredths: (raw * 10000 / divisor).min(10000) as u16,
            penalty: penalty as u8,
            objective: bytes[5],
        })
    }
}

/// The names an item's extdata can be signed with. The DAT item type picks which of the two
/// the item help shows.
///
/// The reference reads a name as 6-bit codes, most significant bit first: 0 ends it, 1 to 10
/// are the digits, 11 to 36 the capitals, 37 and up the small letters. A name exists only when
/// its first byte is not zero, and a few item numbers never have one (`FFXiMain.dll`
/// 30261102_0 VA 0x100FE490 and 0x100FE2A0). The server packs the same layout
/// (vendor/server/src/common/utils.cpp `EncodeStringSignature`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignatureExtdata {
    /// The name of general items, weapons, armor and usable items.
    pub name: Option<String>,
    /// The name of a furnishing, which sits two bytes earlier.
    pub furnishing_name: Option<String>,
}

impl SignatureExtdata {
    const NAME_OFFSET: usize = 0x0C;
    const FURNISHING_NAME_OFFSET: usize = 0x0A;
    /// Linkshells and the chocobo and lottery tickets, whose bytes hold other data.
    const UNSIGNED_ITEMS: [u16; 10] = [
        0, 0x200, 0x201, 0x202, 0x203, 0x108C, 0x108D, 0x1525, 0x1526, 0xFFFF,
    ];

    pub fn decode(item_no: u16, extdata: &[u8; 24]) -> Option<Self> {
        if Self::UNSIGNED_ITEMS.contains(&item_no) {
            return None;
        }
        let signature = Self {
            name: Self::name_at(&extdata[Self::NAME_OFFSET..]),
            furnishing_name: Self::name_at(&extdata[Self::FURNISHING_NAME_OFFSET..]),
        };
        (signature.name.is_some() || signature.furnishing_name.is_some()).then_some(signature)
    }

    /// The end of the extdata also ends a name; a server writes a terminator long before it.
    fn name_at(bytes: &[u8]) -> Option<String> {
        if *bytes.first()? == 0 {
            return None;
        }
        let bit = |at: usize| (bytes[at / 8] >> (7 - at % 8)) & 1;
        let name = (0..bytes.len() * 8 / 6)
            .map(|i| (i * 6..i * 6 + 6).fold(0u8, |code, at| (code << 1) | bit(at)))
            .take_while(|&code| code != 0)
            .map(|code| {
                char::from(match code {
                    1..=10 => b'0' + (code - 1),
                    11..=36 => b'A' + (code - 11),
                    _ => b'a' + (code - 37),
                })
            })
            .collect();
        Some(name)
    }
}

impl ItemAttr {
    pub(crate) const SIZE: usize = 37;
    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        if body.len() < Self::SIZE {
            return Err(DecodeError::Truncated(Self::SIZE, body.len()));
        }
        let mut extdata = [0u8; 24];
        extdata.copy_from_slice(&body[13..37]);
        Ok(Self {
            quantity: u32::from_le_bytes(body[0..4].try_into().unwrap()),
            price: u32::from_le_bytes(body[4..8].try_into().unwrap()),
            item_no: u16::from_le_bytes(body[8..10].try_into().unwrap()),
            category: body[10],
            index: body[11],
            lock_flg: body[12],
            extdata,
        })
    }

    /// Charge/recast info for charged equipment, or `None` for any other item
    /// and when the extdata header marks it as non-charged.
    pub fn charge_info(&self) -> Option<ChargeInfo> {
        if !extdata::CHARGED_ITEMS.contains(&self.item_no)
            || self.extdata[extdata::OFF_HEADER] != extdata::HEADER_CHARGED
        {
            return None;
        }
        Some(ChargeInfo {
            charges: self.extdata[extdata::OFF_CHARGES],
            next_use_vana_ts: u32::from_le_bytes(
                self.extdata[extdata::NEXT_USE].try_into().unwrap(),
            ),
            use_delay_end_vana_ts: u32::from_le_bytes(
                self.extdata[extdata::USE_DELAY_END].try_into().unwrap(),
            ),
            ready: self.extdata[extdata::OFF_FLAGS_HI] & extdata::FLAG_READY != 0,
        })
    }
}

#[derive(Debug, Clone, Copy)]
pub struct EquipList {
    pub container_index: u8,

    pub equip_slot: u8,

    pub container: u8,
}

impl EquipList {
    pub(crate) const SIZE: usize = 4;
    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        if body.len() < Self::SIZE {
            return Err(DecodeError::Truncated(Self::SIZE, body.len()));
        }
        Ok(Self {
            container_index: body[0],
            equip_slot: body[1],
            container: body[2],
        })
    }
}

#[cfg(test)]
mod item_tests {
    use super::*;

    #[test]
    fn detail_extdata_keeps_augment_kinds_and_the_evolith_item() {
        let mut extdata = [0u8; 24];
        extdata[..4].copy_from_slice(&[2, 0x10, 7, 8]);
        assert_eq!(
            detail_extdata(12448, &extdata),
            Some([2, 0x10, 7, 8, 0, 0, 0, 0, 0, 0, 0, 0])
        );
        extdata[0] = 3;
        assert!(detail_extdata(12448, &extdata).is_some());
        extdata[0] = 1;
        assert_eq!(detail_extdata(12448, &extdata), None);
        assert!(detail_extdata(EVOLITH_ITEM, &extdata).is_some());
    }

    fn extdata(prefix: &[u8]) -> [u8; 24] {
        let mut out = [0u8; 24];
        out[..prefix.len()].copy_from_slice(prefix);
        out
    }

    fn signed(offset: usize, packed: &[u8]) -> [u8; 24] {
        let mut extdata = [0; 24];
        extdata[offset..offset + packed.len()].copy_from_slice(packed);
        extdata
    }

    #[test]
    fn signature_reads_six_bit_codes_most_significant_bit_first() {
        let packed = [0x76, 0xc9, 0x68, 0xa6, 0x7d, 0xa5, 0xab, 0x8a, 0x76];
        let signature = SignatureExtdata::decode(12289, &signed(0x0C, &packed)).unwrap();
        assert_eq!(signature.name.as_deref(), Some("Shadecrafter"));

        let signature = SignatureExtdata::decode(12289, &signed(0x0C, &[0x2f, 0xe0, 0x4a]));
        assert_eq!(signature.unwrap().name.as_deref(), Some("Az09"));
    }

    #[test]
    fn a_character_the_server_cannot_encode_ends_the_signature() {
        let packed = [0xe6, 0xd0, 0x38, 0x96, 0xbd, 0xc2, 0x08, 0x11];
        let signature = SignatureExtdata::decode(12289, &signed(0x0C, &packed)).unwrap();
        assert_eq!(signature.name.as_deref(), Some("ui"));
    }

    #[test]
    fn a_furnishing_name_sits_two_bytes_earlier() {
        let signature = SignatureExtdata::decode(12289, &signed(0x0A, &[0x2f, 0xe0, 0x4a]));
        let signature = signature.unwrap();
        assert_eq!(signature.furnishing_name.as_deref(), Some("Az09"));
        assert_eq!(signature.name.as_deref(), None);
    }

    #[test]
    fn unsigned_extdata_and_linkshell_items_have_no_signature() {
        assert_eq!(SignatureExtdata::decode(12289, &[0; 24]), None);
        let extdata = signed(0x0C, &[0x2f, 0xe0, 0x4a]);
        for item in [0x201, 0x108D] {
            assert_eq!(SignatureExtdata::decode(item, &extdata), None);
        }
    }

    #[test]
    fn a_name_without_a_terminator_stops_at_the_extdata_end() {
        let packed = [
            0x2e, 0x69, 0xe8, 0xa6, 0xaa, 0xec, 0xb6, 0xeb, 0xf0, 0xc7, 0x2c, 0xc0,
        ];
        let signature = SignatureExtdata::decode(12289, &signed(0x0C, &packed)).unwrap();
        assert_eq!(signature.name.as_deref(), Some("AbcdefghijklmnoP"));
    }

    #[test]
    fn a_chocobet_ticket_help_line_reads_the_recorded_exdata() {
        let mut extdata = [0u8; 24];
        extdata[..4].copy_from_slice(&[0x0C, 0x41, 0x3E, 0x10]);
        extdata[4] = 1;
        let ticket = ChocoboTicket::decode(CHOCOBET_TICKET_ITEM, &extdata).expect("a ticket");
        assert_eq!(
            ticket.help_line("C4 Chocobo Race"),
            "<1-2(1):C4 Chocobo Race(147724)>"
        );
        let certificate =
            ChocoboTicket::decode(CHOCOBET_CERTIFICATE_ITEM, &extdata).expect("a certificate");
        assert_eq!(
            certificate.help_line("C4 Chocobo Race"),
            "<C4 Chocobo Race(147724)>"
        );
        assert_eq!(ChocoboTicket::decode(2480, &extdata), None);
    }

    /// Case G1 of docs/message-codes-item-help-paired-observations-20261202.json.
    #[test]
    fn hourglass_exdata_reads_the_observed_bytes() {
        let extdata = extdata(&[
            0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x08, 0xD0, 0x0C, 0x6B, 0x00, 0xC9,
            0x0C, 0x6B, 0xB9, 0x00,
        ]);
        let hourglass =
            HourglassExdata::decode(PERPETUAL_HOURGLASS_ITEM, &extdata).expect("an hourglass");
        assert_eq!(
            hourglass,
            HourglassExdata {
                state: 1,
                end_time: 1_796_001_800,
                start_time: 1_796_000_000,
                zone_id: 185,
            }
        );
        assert!(!hourglass.is_void());
    }

    /// Static leads from docs/einherjar-entry-research-20261202.md; neither the
    /// void state nor the zero time is observed.
    #[test]
    fn hourglass_exdata_unobserved_void_and_zero_time() {
        for (state_byte, void) in [(0, true), (1, false), (2, false), (3, true), (0x05, false)] {
            let hourglass =
                HourglassExdata::decode(PERPETUAL_HOURGLASS_ITEM, &extdata(&[0, 0, state_byte]))
                    .expect("an hourglass");
            assert_eq!(hourglass.is_void(), void, "state byte {state_byte}");
            assert_eq!(hourglass.end_time, 0);
        }
    }

    /// The document names the line for item 4237 only; 4236 gets none (not
    /// observed; docs/einherjar-entry-research-20261202.md).
    #[test]
    fn hourglass_exdata_is_only_read_for_the_perpetual_hourglass() {
        for item_no in [4236, CHOCOBET_TICKET_ITEM, 0] {
            assert_eq!(HourglassExdata::decode(item_no, &extdata(&[0, 0, 1])), None);
        }
    }

    #[test]
    fn escutcheon_progress_obeys_stage_caps_objectives_and_layout_gates() {
        for (stage, raw, rate, objective, hundredths, penalty) in [
            (1, 2500u16, 0u32, 2, 8333, 5),
            (1, 2500, 0, 0, 8333, 5),
            (1, 2600, 0, 2, 8666, 4),
            (1, 0, 0, 1, 0, 30),
            (1, 3066, 0, 0, 10000, 0),
            (1, 3000, 0, 2, 10000, 0),
            (2, 2500, 0, 10, 5000, 8),
            (2, 5000, 0, 0, 10000, 15),
            (3, 1234, 98, 28, 1234, 10),
            (3, 1234, 0, 0, 1234, 30),
            (3, 1234, 128, 0, 1234, 0),
            (4, 15000, 0, 0, 5000, 0),
            (1, 2500, 0, 29, 8333, 5),
            (5, 9999, 0, 29, 10000, 100),
        ] {
            let mut data = extdata(&[2, 0x0b, 0, 0, 1, objective]);
            data[6..8].copy_from_slice(&raw.to_le_bytes());
            data[8..12].copy_from_slice(&(rate << 4 | stage).to_le_bytes());
            assert_eq!(
                EscutcheonExtdata::decode(26423, &data),
                Some(EscutcheonExtdata {
                    hundredths,
                    penalty,
                    objective
                })
            );
        }
        let valid = extdata(&[2, 0x0b, 0, 0, 1, 0, 0, 0, 1]);
        for (offset, value) in [
            (0, 0),
            (1, 3),
            (1, 0x8b),
            (1, 0x1b),
            (1, 0x2b),
            (4, 0),
            (8, 0),
        ] {
            let mut data = valid;
            data[offset] = value;
            assert_eq!(EscutcheonExtdata::decode(26423, &data), None);
        }
        assert_eq!(EscutcheonExtdata::decode(0x27ff, &valid), None);
        assert_eq!(EscutcheonExtdata::decode(12289, &[0; 24]), None);
    }

    #[test]
    fn furnishing_extdata_reads_the_stored_cell_of_a_placed_item() {
        // Trial-server rows for a placed Simple Bed and Armor Box.
        let bed = FurnishingExtdata::decode(&extdata(&[0, 0x40, 0, 0, 0, 0, 0, 0, 6])).unwrap();
        assert_eq!(
            bed,
            FurnishingExtdata {
                floor: 0,
                column: 0,
                level: 0,
                row: 6,
                rotation: 0
            }
        );
        let upstairs =
            FurnishingExtdata::decode(&extdata(&[0, 0x41, 0, 0, 0, 0, 4, 0xFF, 3, 3])).unwrap();
        assert_eq!(
            upstairs,
            FurnishingExtdata {
                floor: 1,
                column: 4,
                level: -1,
                row: 3,
                rotation: 3
            }
        );
    }

    #[test]
    fn flowerpot_extdata_reads_the_sown_and_emptied_pot() {
        // The pot's 0x020 extdata after the sow and after Empty Pot.
        let sown = FlowerpotExtdata::decode(&extdata(&[1, 0x40, 0, 0, 2, 0x19, 8, 0, 9]));
        assert_eq!(
            sown,
            FlowerpotExtdata {
                stage: 1,
                dried: false,
                seed: 2
            }
        );
        let dried = FlowerpotExtdata::decode(&extdata(&[6, 0xc0, 0, 0, 2, 0x19, 8, 0, 9]));
        assert_eq!((dried.stage, dried.dried), (6, true));
        let emptied = FlowerpotExtdata::decode(&extdata(&[0, 0x40, 0, 0, 0, 0x19, 8, 0, 9]));
        assert_eq!(emptied.stage, 0);
    }

    #[test]
    fn augment_extdata_reads_the_bronze_cap_fixture_words() {
        // '!additem 12448 1 1 10 9 15 23 3': ids 1, 9, 23 with values 10, 15, 3.
        let word = |id: u16, value: u16| (value << 11) | id;
        let mut ext = [0u8; 24];
        ext[0] = 0x02;
        ext[1] = 0x03;
        for (i, w) in [word(1, 10), word(9, 15), word(23, 3)].iter().enumerate() {
            ext[2 + i * 2..4 + i * 2].copy_from_slice(&w.to_le_bytes());
        }
        let decoded = AugmentExtdata::decode(&ext).unwrap();
        assert_eq!(decoded.words, [word(1, 10), word(9, 15), word(23, 3), 0, 0]);
    }

    #[test]
    fn augment_extdata_rejects_plain_charged_and_other_builders() {
        assert_eq!(AugmentExtdata::decode(&[0; 24]), None);
        let mut charged = [0u8; 24];
        charged[0] = 0x01;
        charged[1] = 0x03;
        charged[2] = 1;
        assert_eq!(AugmentExtdata::decode(&charged), None);
        let mut empty = [0u8; 24];
        empty[0] = 0x02;
        empty[1] = 0x03;
        assert_eq!(AugmentExtdata::decode(&empty), None);
        // Kind 3 and the other-builder sub-kind bits decode to None.
        for (kind, sub_kind) in [
            (0x03, 0x03),
            (0x02, 0x80),
            (0x02, 0x20),
            (0x02, 0x10),
            (0x02, 0x08),
        ] {
            let mut ext = [0u8; 24];
            ext[0] = kind;
            ext[1] = sub_kind;
            ext[2] = 1;
            assert_eq!(
                AugmentExtdata::decode(&ext),
                None,
                "{kind:#x} {sub_kind:#x}"
            );
        }
    }

    #[test]
    fn augment_extdata_keeps_trial_word_five() {
        // Case F: sub-kind 0x43 is standard with the trial bit; word 5 is 1234.
        let word = |id: u16, value: u16| (value << 11) | id;
        let mut ext = [0u8; 24];
        ext[0] = 0x02;
        ext[1] = 0x43;
        for (i, w) in [word(1, 10), word(9, 15), word(23, 3), word(25, 1), 1234]
            .iter()
            .enumerate()
        {
            ext[2 + i * 2..4 + i * 2].copy_from_slice(&w.to_le_bytes());
        }
        let decoded = AugmentExtdata::decode(&ext).unwrap();
        assert_eq!(
            decoded.words,
            [word(1, 10), word(9, 15), word(23, 3), word(25, 1), 1234]
        );
    }

    #[test]
    fn augment_badges_follow_the_kind_and_sub_kind_rule() {
        // Bronze Cap (12448) fixture extdata 02 03: Aug and Ex.
        assert_eq!(
            AugmentBadges::decode(12448, 5, 0x02, 0x03),
            AugmentBadges {
                augmented: true,
                added_ex: true,
                reserves_ex_slot: true,
            }
        );
        // Sub-kind 0x01: Aug only, with the Ex slot reserved.
        assert_eq!(
            AugmentBadges::decode(12448, 5, 0x02, 0x01),
            AugmentBadges {
                augmented: true,
                added_ex: false,
                reserves_ex_slot: true,
            }
        );
        // Sub-kind bit 0x10 suppresses Aug for kind 2.
        assert_eq!(
            AugmentBadges::decode(12448, 5, 0x02, 0x10),
            AugmentBadges::default()
        );
        // An excluded id never shows Aug for kind 2.
        assert_eq!(
            AugmentBadges::decode(16607, 5, 0x02, 0x03),
            AugmentBadges::default()
        );
        // Kind 3 shows Aug and reads sub-kind bits for Ex.
        assert_eq!(
            AugmentBadges::decode(12448, 4, 0x03, 0x02),
            AugmentBadges {
                augmented: true,
                added_ex: true,
                reserves_ex_slot: true,
            }
        );
        // The gate needs DAT type 4 or 5 and rejects the listed ids.
        assert!(!AugmentBadges::decode(12448, 3, 0x02, 0x03).augmented);
        assert!(!AugmentBadges::decode(12448, 6, 0x03, 0x03).augmented);
        for id in [0xFFFF, 0, 0x200, 0x203, 0x108C, 0x108D, 0x1525, 0x1526] {
            assert!(
                !AugmentBadges::decode(id, 4, 0x02, 0x03).augmented,
                "{id:#x}"
            );
        }
        // Another kind has no Aug.
        assert_eq!(
            AugmentBadges::decode(12448, 4, 0x01, 0x03),
            AugmentBadges::default()
        );
    }

    #[test]
    fn furnishing_extdata_without_the_placed_bit_is_not_placed() {
        assert_eq!(
            FurnishingExtdata::decode(&extdata(&[0, 0, 0, 0, 0, 0, 4, 0, 3])),
            None
        );
    }

    #[test]
    fn item_max_decodes_legacy_and_wide_capacity() {
        let mut buf = vec![0u8; ItemMax::SIZE];

        buf[0] = 81;

        buf[1] = 81;
        let wide_off = 18 + 14 + 2;
        buf[wide_off..wide_off + 2].copy_from_slice(&201u16.to_le_bytes());

        let wide_off = 18 + 14 + 10 * 2;
        buf[wide_off..wide_off + 2].copy_from_slice(&81u16.to_le_bytes());

        let m = ItemMax::decode(&buf).unwrap();
        assert_eq!(
            m.capacities[1], 200,
            "Mog Safe: wide takes precedence, +1 inverted"
        );
        assert_eq!(m.capacities[10], 80, "Wardrobe2: wide-only, +1 inverted");
        assert_eq!(
            m.capacities[17], 0,
            "Recycle Bin: zeroed (disabled sentinel)"
        );
    }

    /// LSB's only ItemNum2 = 0 emitter is a DISABLED container (a lapsed Mog
    /// Locker lease keeps its legacy byte sized), so once any wide value is
    /// present a zero must stay zero rather than fall back per-slot
    /// (vendor/server/src/map/packets/s2c/0x01c_item_max.cpp GP_SERV_COMMAND_ITEM_MAX::GP_SERV_COMMAND_ITEM_MAX).
    #[test]
    fn item_max_wide_zero_is_the_disable_sentinel_not_a_fallback() {
        let mut buf = vec![0u8; ItemMax::SIZE];
        buf[0] = 31;
        buf[4] = 31; // lapsed locker: legacy still sized...
        let wide_off = 18 + 14;
        buf[wide_off..wide_off + 2].copy_from_slice(&31u16.to_le_bytes());
        // ...but ItemNum2[LOC_MOGLOCKER] stays 0.

        let m = ItemMax::decode(&buf).unwrap();
        assert_eq!(m.capacities[0], 30);
        assert_eq!(m.capacities[4], 0, "wide 0 = disabled, no legacy fallback");
    }

    #[test]
    fn item_max_falls_back_to_legacy_only_when_wide_is_absent() {
        let mut buf = vec![0u8; ItemMax::SIZE];

        buf[0] = 81;
        buf[4] = 21;

        let m = ItemMax::decode(&buf).unwrap();
        assert_eq!(m.capacities[0], 80, "pre-widening server: legacy decoded");
        assert_eq!(m.capacities[4], 20, "moglocker: legacy decoded with -1");
        assert_eq!(
            m.capacities[1], 0,
            "fully-disabled stays at 0, no underflow"
        );
    }

    #[test]
    fn item_max_truncated_errors() {
        let buf = vec![0u8; ItemMax::SIZE - 1];
        assert!(matches!(
            ItemMax::decode(&buf),
            Err(DecodeError::Truncated(96, _))
        ));
    }

    #[test]
    fn storage_predicates_preserve_legacy_display_and_wide_zero_one_distinction() {
        use crate::map::container::{LOC_MOGLOCKER, LOC_MOGSATCHEL};
        for (wide, access) in [(0u16, false), (1, true), (31, true)] {
            let mut body = vec![0; ItemMax::SIZE];
            body[LOC_MOGLOCKER as usize] = 31;
            body[0] = 31;
            body[32..34].copy_from_slice(&31u16.to_le_bytes());
            let offset = 32 + usize::from(LOC_MOGLOCKER) * 2;
            body[offset..offset + 2].copy_from_slice(&wide.to_le_bytes());
            let decoded = ItemMax::decode(&body).unwrap();
            assert_eq!(
                decoded.legacy_display_capacities[LOC_MOGLOCKER as usize],
                30
            );
            assert_eq!(decoded.locker_access, access);
            assert_eq!(
                decoded.capacities[LOC_MOGLOCKER as usize],
                wide.saturating_sub(1)
            );
        }
        for bound in [0u8, 1, 29, 30, 31, 255] {
            let mut body = vec![0; ItemMax::SIZE];
            body[LOC_MOGSATCHEL as usize] = bound;
            let decoded = ItemMax::decode(&body).unwrap();
            assert_eq!(decoded.satchel_selectable, bound >= 30);
            assert_eq!(
                decoded.legacy_display_capacities[LOC_MOGSATCHEL as usize],
                u16::from(bound).saturating_sub(1)
            );
        }
    }

    #[test]
    fn item_same_decodes_state_and_flags() {
        let mut buf = vec![0u8; ItemSame::SIZE];
        buf[0] = 0;
        buf[4..8].copy_from_slice(&0xCAFEu32.to_le_bytes());
        let s = ItemSame::decode(&buf).unwrap();
        assert_eq!(s.state, ItemSameState::StillLoading);
        assert_eq!(s.flags, 0xCAFE);

        buf[0] = 1;
        let s = ItemSame::decode(&buf).unwrap();
        assert_eq!(s.state, ItemSameState::AllLoaded);
    }

    #[test]
    fn item_num_decodes() {
        let mut buf = vec![0u8; ItemNum::SIZE];
        buf[0..4].copy_from_slice(&12345u32.to_le_bytes());
        buf[4] = 0;
        buf[5] = 7;
        buf[6] = 1;
        let n = ItemNum::decode(&buf).unwrap();
        assert_eq!(n.quantity, 12345);
        assert_eq!(n.category, 0);
        assert_eq!(n.index, 7);
        assert_eq!(n.lock_flg, 1);
    }

    /// The lock byte is the only field an item use rewrites, and it sits right
    /// after the slot index - reading either a byte off swaps two small numbers
    /// with no other symptom. (The flag's value is pinned by the ItemLockFlg
    /// citation, not by this test.)
    #[test]
    fn item_list_decodes() {
        let mut buf = vec![0u8; ItemList::SIZE];
        buf[0..4].copy_from_slice(&1u32.to_le_bytes());
        buf[4..6].copy_from_slice(&4112u16.to_le_bytes());
        buf[6] = 5;
        buf[7] = 12;
        buf[8] = 0;
        let l = ItemList::decode(&buf).unwrap();
        assert_eq!(l.quantity, 1);
        assert_eq!(l.item_no, 4112);
        assert_eq!(l.category, 5);
        assert_eq!(l.index, 12);
        assert_eq!(l.lock_flg, 0);

        buf[8] = lock_flg::NO_SELECT;
        let locked = ItemList::decode(&buf).unwrap();
        assert_eq!(locked.lock_flg, lock_flg::NO_SELECT);
        assert_eq!(locked.index, 12, "the index is its own byte");
    }

    #[test]
    fn item_attr_decodes_with_extdata() {
        let mut buf = vec![0u8; ItemAttr::SIZE];
        buf[0..4].copy_from_slice(&1u32.to_le_bytes());
        buf[4..8].copy_from_slice(&500_000u32.to_le_bytes());
        buf[8..10].copy_from_slice(&8000u16.to_le_bytes());
        buf[10] = 0;
        buf[11] = 3;
        buf[12] = 0;
        for (i, b) in buf[13..37].iter_mut().enumerate() {
            *b = i as u8;
        }
        let a = ItemAttr::decode(&buf).unwrap();
        assert_eq!(a.quantity, 1);
        assert_eq!(a.price, 500_000);
        assert_eq!(a.item_no, 8000);
        assert_eq!(a.category, 0);
        assert_eq!(a.index, 3);
        assert_eq!(a.extdata[0], 0);
        assert_eq!(a.extdata[23], 23);
    }

    #[test]
    fn item_attr_truncated_errors() {
        let buf = vec![0u8; ItemAttr::SIZE - 1];
        assert!(matches!(
            ItemAttr::decode(&buf),
            Err(DecodeError::Truncated(37, _))
        ));
    }

    /// Kupofried's Ring, a charged piece of equipment.
    const CHARGED_RING: u16 = 15840;

    fn item_attr_with_extdata(ext: [u8; 24]) -> ItemAttr {
        item_attr(CHARGED_RING, ext)
    }

    fn item_attr(item_no: u16, ext: [u8; 24]) -> ItemAttr {
        let mut buf = vec![0u8; ItemAttr::SIZE];
        buf[8..10].copy_from_slice(&item_no.to_le_bytes());
        buf[13..37].copy_from_slice(&ext);
        ItemAttr::decode(&buf).unwrap()
    }

    #[test]
    fn charge_info_none_for_non_charged_header() {
        let mut ext = [0u8; 24];
        ext[0] = 0x00;
        assert_eq!(item_attr_with_extdata(ext).charge_info(), None);
    }

    #[test]
    fn charge_info_none_for_a_non_equipment_item_that_starts_with_the_header_byte() {
        // An Evolith effect record and the id of linkshell 1.
        for (item_no, bytes) in [(2783, [0x01, 0x0C, 0x04, 0x00]), (515, [0x01, 0, 0, 0])] {
            let mut ext = [0u8; 24];
            ext[..4].copy_from_slice(&bytes);
            assert_eq!(item_attr(item_no, ext).charge_info(), None, "{item_no}");
        }
    }

    #[test]
    fn charge_info_reads_charges_timestamps_and_ready() {
        let mut ext = [0u8; 24];
        ext[0] = 0x01;
        ext[1] = 2;
        ext[3] = 0x90;
        ext[4..8].copy_from_slice(&123_456u32.to_le_bytes());
        ext[8..12].copy_from_slice(&123_486u32.to_le_bytes());
        let ci = item_attr_with_extdata(ext).charge_info().unwrap();
        assert_eq!(ci.charges, 2);
        assert_eq!(ci.next_use_vana_ts, 123_456);
        assert_eq!(ci.use_delay_end_vana_ts, 123_486);
        assert!(!ci.ready);
    }

    #[test]
    fn charge_info_ready_bit_set_and_zero_timestamp() {
        let mut ext = [0u8; 24];
        ext[0] = 0x01;
        ext[1] = 1;
        ext[3] = 0xC0;
        let ci = item_attr_with_extdata(ext).charge_info().unwrap();
        assert_eq!(ci.charges, 1);
        assert_eq!(ci.next_use_vana_ts, 0);
        assert_eq!(ci.use_delay_end_vana_ts, 0);
        assert!(ci.ready);
    }
}

#[cfg(test)]
mod equip_list_tests {
    use super::*;

    #[test]
    fn equip_list_decodes_field_order() {
        let buf = [0x05u8, 0x04, 0x08, 0x00];
        let e = EquipList::decode(&buf).expect("decode");
        assert_eq!(e.container_index, 5);
        assert_eq!(e.equip_slot, 4);
        assert_eq!(e.container, 8);
    }

    #[test]
    fn equip_list_truncated_returns_err() {
        let buf = [0u8; EquipList::SIZE - 1];
        assert!(matches!(
            EquipList::decode(&buf),
            Err(DecodeError::Truncated(EquipList::SIZE, n)) if n == EquipList::SIZE - 1
        ));
    }

    #[test]
    fn a_measured_fish_shows_size_weight_and_rank() {
        let exdata = |size: u16, weight: u16, ranked: u8| {
            let mut bytes = [0u8; 24];
            bytes[0..2].copy_from_slice(&size.to_le_bytes());
            bytes[2..4].copy_from_slice(&weight.to_le_bytes());
            bytes[4] = ranked;
            bytes
        };
        let line = |bytes: [u8; 24]| FishMeasure::decode(&bytes).map(|fish| fish.help_line());
        assert_eq!(line(exdata(80, 60, 0)).as_deref(), Some("<80[Im]/60[Pz]>"));
        assert_eq!(
            line(exdata(300, 1000, 1)).as_deref(),
            Some("<300[Im]/1000[Pz] (Ranking:\u{d7})>")
        );
        assert_eq!(line(exdata(7, 0, 0)).as_deref(), Some("<7[Im]/0[Pz]>"));
        assert_eq!(line(exdata(0, 5, 0)), None);
    }
}
