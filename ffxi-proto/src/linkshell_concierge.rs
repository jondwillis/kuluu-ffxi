//! s2c 0x048, the linkshell concierge recruitment list.
//!
//! The server sends one header packet and then four record packets of four slots each, 16 slots in
//! all; the last record packet holds only empty slots. Layout from the bytes both clients received
//! (docs/linkshell-concierge-listing-paired-observations-20261206-w275.json). Offsets count from
//! the byte after the 4-byte packet header.

/// s2c 0x048.
pub const S2C_LIST: u16 = 0x048;

/// Slots in one record packet.
const SLOTS_PER_PACKET: usize = 4;
/// Slots in the whole list.
pub const SLOT_COUNT: usize = 16;
/// The first four bytes of the header packet.
const HEADER_SENTINEL: [u8; 4] = [0xFE; 4];
/// The slot id of an empty entry.
const EMPTY_SLOT: u8 = 0xFF;

/// The header's own slot (u16) and registration flag, both from the sentinel's start. The server
/// writes them only for a character with a listing.
const OWN_SLOT_OFFSET: usize = 4;
const REGISTERED_OFFSET: usize = 24;

const BODIES_OFFSET: usize = 12;
const BODY_LEN: usize = 24;
const NAME_OFFSET: usize = 9;
const NAME_LEN: usize = 15;
const COLOR_OFFSET: usize = 6;
const ATTRS_OFFSET: usize = BODIES_OFFSET + SLOTS_PER_PACKET * BODY_LEN;
const RECORD_LEN: usize = ATTRS_OFFSET + SLOTS_PER_PACKET * 4;

const ATTR_LANG_JP: u32 = 1 << 1;
const ATTR_LANG_EN: u32 = 1 << 2;
const ATTR_LANG_OTHER: u32 = 1 << 5;
const ATTR_MEMBERS_SHIFT: u32 = 6;
const ATTR_MEMBERS_MASK: u32 = 0xF;

/// The language a listed linkshell recruits in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ConciergeLanguage {
    Japanese,
    English,
    Other,
}

/// One filled slot of the list.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ConciergeEntry {
    /// The list slot, 0 to 15.
    pub slot: u8,
    pub group_id: u32,
    pub name: String,
    /// RGBA4444 as the linkshell item stores it, red in the low nibble.
    pub color: u16,
    pub language: Option<ConciergeLanguage>,
    /// New members the linkshell still wants.
    pub members_left: u8,
    /// The attribute word as received. The concierge event splits it itself: the
    /// language, the members wanted, the active members in bits 14 and 15 and the
    /// characteristics from bit 16
    /// (docs/linkshell-concierge-pick-paired-observation-implement-084c-w294-20261225.json).
    pub attributes: u32,
}

/// One s2c 0x048 packet.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ConciergePacket {
    /// A new list starts; every earlier entry is stale. `own_slot` is the slot of the
    /// character's own listing.
    Header {
        own_slot: Option<u8>,
    },
    Records(Vec<ConciergeEntry>),
}

impl ConciergePacket {
    pub fn decode(body: &[u8]) -> Option<Self> {
        if body.get(..4)? == HEADER_SENTINEL {
            let registered = body.get(REGISTERED_OFFSET).is_some_and(|&flag| flag != 0);
            let own_slot = body
                .get(OWN_SLOT_OFFSET..OWN_SLOT_OFFSET + 2)
                .map(|b| u16::from_le_bytes([b[0], b[1]]))
                .filter(|&slot| registered && usize::from(slot) < SLOT_COUNT)
                .map(|slot| slot as u8);
            return Some(Self::Header { own_slot });
        }
        let body = body.get(..RECORD_LEN)?;
        let mut entries = Vec::new();
        for (i, &slot) in body[..SLOTS_PER_PACKET].iter().enumerate() {
            if slot == EMPTY_SLOT || usize::from(slot) >= SLOT_COUNT {
                continue;
            }
            let record = &body[BODIES_OFFSET + i * BODY_LEN..][..BODY_LEN];
            let attrs_at = ATTRS_OFFSET + i * 4;
            let attrs = u32::from_le_bytes(body[attrs_at..attrs_at + 4].try_into().ok()?);
            let language = [
                (ATTR_LANG_JP, ConciergeLanguage::Japanese),
                (ATTR_LANG_EN, ConciergeLanguage::English),
                (ATTR_LANG_OTHER, ConciergeLanguage::Other),
            ]
            .into_iter()
            .find_map(|(bit, language)| (attrs & bit != 0).then_some(language));
            entries.push(ConciergeEntry {
                slot,
                group_id: u32::from_le_bytes(record[..4].try_into().ok()?),
                name: crate::linkshell_name::decode(&record[NAME_OFFSET..NAME_OFFSET + NAME_LEN]),
                color: u16::from_le_bytes([record[COLOR_OFFSET], record[COLOR_OFFSET + 1]]),
                language,
                members_left: ((attrs >> ATTR_MEMBERS_SHIFT) & ATTR_MEMBERS_MASK) as u8,
                attributes: attrs,
            });
        }
        Some(Self::Records(entries))
    }

    /// Updates `listing`, which stays in slot order: a header empties it and a
    /// record replaces the entry in its slot.
    pub fn apply_to(&self, listing: &mut Vec<ConciergeEntry>) {
        match self {
            Self::Header { .. } => listing.clear(),
            Self::Records(entries) => {
                for entry in entries {
                    listing.retain(|e| e.slot != entry.slot);
                    listing.push(entry.clone());
                }
                listing.sort_by_key(|e| e.slot);
            }
        }
    }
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

    /// The record packet of the observed three-row fixture, without its 4-byte header.
    fn observed() -> Vec<u8> {
        let mut bytes = hex("0001ffff0302030203020302");
        bytes.extend(hex("05000000000077f700b55496159313fc0000000000000000"));
        bytes.extend(hex("650000000000f0f0006cc40806d20530cf00000000000000"));
        bytes.extend([0u8; 48]);
        bytes.extend(hex("45410300"));
        bytes.extend(hex("c5000500"));
        bytes.extend([0u8; 8]);
        bytes
    }

    #[test]
    fn the_observed_record_packet_lists_two_slots() {
        let Some(ConciergePacket::Records(rows)) = ConciergePacket::decode(&observed()) else {
            panic!("a record packet");
        };
        let summary: Vec<_> = rows
            .iter()
            .map(|r| (r.slot, r.name.as_str(), r.language, r.members_left))
            .collect();
        assert_eq!(
            summary,
            vec![
                (0, "Surveyls", Some(ConciergeLanguage::English), 5),
                (1, "AlphaShell", Some(ConciergeLanguage::English), 3),
            ]
        );
        assert_eq!(rows[1].group_id, 101);
        assert_eq!(rows[1].color, 0xF0F0);
    }

    /// The two record packets of the paired pick trial, without their 4-byte headers
    /// (docs/linkshell-concierge-pick-paired-observation-implement-084c-w294-20261225.json):
    /// AlphaShell in slot 1, BetaShell in slot 4 and GammaShell in slot 7.
    fn pick_trial() -> [Vec<u8>; 2] {
        let empty = "00".repeat(24);
        let alpha = "650000003512f0f0016cc40806d20530cf00000000000000";
        let beta = "660000003812ff0f01705501b4814c33f000000000000000";
        let gamma = "670000003b120f0f0084134d06d20530cf00000000000000";
        [
            format!("ff01ffff0302030203020302{empty}{alpha}{empty}{empty}00000000c54005000000000000000000"),
            format!("04ffff070302030203020302{beta}{empty}{empty}{gamma}03820500000000000000000005410100"),
        ]
        .map(|body| hex(&body))
    }

    #[test]
    fn an_entry_keeps_the_whole_attribute_word() {
        let mut listing = Vec::new();
        for body in pick_trial() {
            ConciergePacket::decode(&body)
                .expect("a record packet")
                .apply_to(&mut listing);
        }
        let words: Vec<_> = listing
            .iter()
            .map(|e| (e.slot, e.group_id, e.name.as_str(), e.attributes))
            .collect();
        assert_eq!(
            words,
            [
                (1, 101, "AlphaShell", 0x0005_40C5),
                (4, 102, "BetaShell", 0x0005_8203),
                (7, 103, "GammaShell", 0x0001_4105),
            ]
        );
        assert_eq!(listing[1].language, Some(ConciergeLanguage::Japanese));
        assert_eq!(listing[1].members_left, 8);
    }

    #[test]
    fn a_listing_replaces_a_repeated_slot_and_empties_on_a_header() {
        let [first, second] = pick_trial().map(|body| ConciergePacket::decode(&body).unwrap());
        let mut listing = Vec::new();
        for packet in [&second, &first, &first] {
            packet.apply_to(&mut listing);
        }
        let slots: Vec<u8> = listing.iter().map(|e| e.slot).collect();
        assert_eq!(slots, [1, 4, 7]);
        ConciergePacket::Header { own_slot: None }.apply_to(&mut listing);
        assert!(listing.is_empty());
    }

    #[test]
    fn the_header_sentinel_starts_a_new_list() {
        let mut body = vec![0xFE; 4];
        body.resize(124, 0);
        assert_eq!(
            ConciergePacket::decode(&body),
            Some(ConciergePacket::Header { own_slot: None })
        );
    }

    #[test]
    fn a_registered_header_names_the_own_slot() {
        let mut body = vec![0xFE; 4];
        body.resize(124, 0);
        body[OWN_SLOT_OFFSET] = 7;
        assert_eq!(
            ConciergePacket::decode(&body),
            Some(ConciergePacket::Header { own_slot: None }),
            "slot 7 without the registration flag is not an own listing"
        );
        body[REGISTERED_OFFSET] = 1;
        assert_eq!(
            ConciergePacket::decode(&body),
            Some(ConciergePacket::Header { own_slot: Some(7) })
        );
    }
}
