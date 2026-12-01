//! The own automaton set a Puppetmaster receives, as published to the viewer.

use serde::{Deserialize, Serialize};

/// Set bytes hold head, frame, then twelve attachments. Head and frame are item id minus
/// 0x2000 and attachments are item id minus 0x2100; zero is empty.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelfAutomaton {
    pub sub: bool,
    pub opaque_prefix: [u8; 2],
    pub set: [u8; 14],
    pub unlocked_heads: u32,
    pub unlocked_frames: u32,
    pub unlocked_attachments: [u32; 8],
    pub name: String,
    pub hp: [u16; 2],
    pub mp: [u16; 2],
    /// Melee, Ranged and Magic skill as current and maximum.
    pub skills: [[u16; 2]; 3],
    /// STR, DEX, VIT, AGI, INT, MND, CHR.
    pub attributes: [u16; 7],
}

impl SelfAutomaton {
    pub const HEAD_BASE: u16 = 0x2000;
    pub const FRAME_BASE: u16 = 0x2020;
    pub const ATTACHMENT_BASE: u16 = 0x2100;

    /// Item id the set byte of `slot` names; `None` for an empty slot.
    pub fn item_in_slot(&self, slot: usize) -> Option<u16> {
        let byte = u16::from(*self.set.get(slot)?);
        if byte == 0 {
            return None;
        }
        Some(match slot {
            0 | 1 => Self::HEAD_BASE + byte,
            _ => Self::ATTACHMENT_BASE + byte,
        })
    }

    /// Whether the set bytes unlock `item`.
    pub fn has_unlocked(&self, item: u16) -> bool {
        if (Self::HEAD_BASE..Self::FRAME_BASE).contains(&item) {
            return self.unlocked_heads >> (item - Self::HEAD_BASE) & 1 != 0;
        }
        if (Self::FRAME_BASE..Self::ATTACHMENT_BASE).contains(&item) {
            return self.unlocked_frames >> (item - Self::FRAME_BASE) & 1 != 0;
        }
        let Some(offset) = item.checked_sub(Self::ATTACHMENT_BASE) else {
            return false;
        };
        self.unlocked_attachments
            .get(usize::from(offset / 0x20))
            .is_some_and(|mask| mask >> (offset % 0x20) & 1 != 0)
    }
}
