//! Monstrosity (job 23): the MON form of the extended job record, MISCDATA types 3 and 4,
//! and the c2s customization request.
//!
//! Layout provenance: the contracts recorded on Bead kuluu-next-f6s0.27.23 (survey-485f-h14,
//! pin 4cb22de, game 30261102_0) and the live capture in
//! docs/survey-485f-w13-monstrosity-packets-20261201.json. Offsets in this module count from
//! the start of the sub-packet body, which excludes the 4-byte header; the contracts count
//! from the packet start, so each contract offset is four higher.
//! The 0x044 record shares its opcode with the Blue Magic and Puppetmaster records,
//! selected by the job byte; the 0x102 request shares its opcode with their edits.

use serde::{Deserialize, Serialize};

use crate::decode::DecodeError;
use crate::self_blue_magic::{EXTENDED_JOB_OPCODE, SLOT_EDIT_BODY_BYTES, SLOT_EDIT_OPCODE};

pub const MONSTROSITY_JOB: u8 = 23;

/// The answers of a monipulator's K.O. window in c2s 0x01A category 0x0B
/// (vendor/server/src/map/packets/c2s/0x01a_action.h MonstrosityCancel and
/// MonstrosityRetry). The pinned reference sends the same values
/// (docs/shared-server-menus-monstrosity-paired-observations-survey-b64a-w38-20261227.json).
pub const KO_ANSWER_CANCEL: u32 = 1;
pub const KO_ANSWER_RETRY: u32 = 2;
pub const INSTINCT_SLOTS: usize = 12;
pub const RECORD_BYTES: usize = 156;
/// Item id of an instinct is `INSTINCT_ITEM_BASE + value`.
pub const INSTINCT_ITEM_BASE: u16 = 0x7400;
/// Item id of a species is `SPECIES_ITEM_BASE + species index`.
pub const SPECIES_ITEM_BASE: u16 = 0xF000;
/// The s2c opcode shared with the Blue Magic and Puppetmaster records.
pub const RECORD_OPCODE: u16 = EXTENDED_JOB_OPCODE;
/// The c2s opcode shared with the Blue Magic and Puppetmaster edits.
pub const EDIT_OPCODE: u16 = SLOT_EDIT_OPCODE;

pub const MISC_TYPE_PROFILE: u16 = 3;
pub const MISC_TYPE_LEVELS: u16 = 4;
pub const PROFILE_BODY_BYTES: usize = 216;
pub const LEVELS_BODY_BYTES: usize = 176;
/// Species indices 0..127 are in the profile, 128..255 in the levels block.
pub const SPECIES_PER_BLOCK: usize = 128;

fn u16_at(body: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([body[offset], body[offset + 1]])
}

fn require(body: &[u8], length: usize) -> Result<(), DecodeError> {
    if body.len() < length {
        Err(DecodeError::Truncated(length, body.len()))
    } else {
        Ok(())
    }
}

/// The own Monstrosity record from s2c 0x044. The sub-job flag selects one of two stores.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonstrosityRecord {
    /// Record is for the sub job.
    pub sub: bool,
    /// Species index; the species item id is `SPECIES_ITEM_BASE + species`.
    pub species: u16,
    /// Cost tier byte; the instinct cost limit is level plus 10, 30 or 50 for 0, 1 or 2.
    pub tier: u8,
    /// Equipped instinct values; zero is empty, the item id is `INSTINCT_ITEM_BASE + value`.
    pub instincts: [u16; INSTINCT_SLOTS],
    /// Name tokens "Descriptor 1" and "Descriptor 2". The reference kept them zero in this
    /// record after naming, so they are not an authority for the displayed name.
    pub name_tokens: [u8; 2],
}

impl MonstrosityRecord {
    /// Returns `None` for a record of another job or an out-of-range sub-job flag.
    pub fn decode(body: &[u8]) -> Result<Option<Self>, DecodeError> {
        if body.first() != Some(&MONSTROSITY_JOB) {
            return Ok(None);
        }
        require(body, RECORD_BYTES)?;
        if body[1] > 1 {
            return Ok(None);
        }
        Ok(Some(Self {
            sub: body[1] != 0,
            species: u16_at(body, 4),
            tier: body[6],
            instincts: std::array::from_fn(|slot| u16_at(body, 8 + 2 * slot)),
            name_tokens: [body[0x20], body[0x21]],
        }))
    }

    /// Instinct item id for a slot value, or `None` for an empty slot.
    pub fn instinct_item(value: u16) -> Option<u16> {
        (value != 0).then(|| INSTINCT_ITEM_BASE.wrapping_add(value))
    }
}

/// Type 3 of s2c 0x063: current species, rank, infamy, ownership and the first 128 levels.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonstrosityProfile {
    /// Low nine bits of the leading word: the current species index.
    pub species: u16,
    /// Rank-like byte; its meaning is not established.
    pub rank: u8,
    pub infamy: u16,
    /// 2-bit instinct ownership for 256 entries, packed in 64 bytes. Bit order is not
    /// established, so no per-entry accessor exists.
    pub instinct_ownership: Vec<u8>,
    /// Species levels for species 0..127.
    pub levels: Vec<u8>,
}

impl MonstrosityProfile {
    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        require(body, PROFILE_BODY_BYTES)?;
        let lead = u32::from_le_bytes([body[4], body[5], body[6], body[7]]);
        Ok(Self {
            species: (lead & 0x1FF) as u16,
            rank: body[8],
            infamy: u16_at(body, 0x0E),
            instinct_ownership: body[0x18..0x58].to_vec(),
            levels: body[0x58..0xD8].to_vec(),
        })
    }
}

/// Type 4 of s2c 0x063: levels for species 128..255, a second instinct bitfield and variant
/// ownership. The reference sends it at login and on a species change.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonstrosityLevels {
    /// Species levels for species 128..255.
    pub levels: Vec<u8>,
    /// Second instinct bitfield, 96 bits in 12 bytes.
    pub instinct_bits: Vec<u8>,
    /// Variant ownership, 256 bits in 32 bytes. Bit order is not established.
    pub variant_ownership: Vec<u8>,
}

impl MonstrosityLevels {
    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        require(body, LEVELS_BODY_BYTES)?;
        Ok(Self {
            levels: body[4..0x84].to_vec(),
            instinct_bits: body[0x84..0x90].to_vec(),
            variant_ownership: body[0x90..0xB0].to_vec(),
        })
    }
}

/// A decoded MISCDATA block of type 3 or 4.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MonstrosityMisc {
    Profile(MonstrosityProfile),
    Levels(MonstrosityLevels),
}

impl MonstrosityMisc {
    /// Returns `None` for any MISCDATA type other than 3 and 4.
    pub fn decode(body: &[u8]) -> Result<Option<Self>, DecodeError> {
        require(body, 2)?;
        match u16_at(body, 0) {
            MISC_TYPE_PROFILE => MonstrosityProfile::decode(body).map(|p| Some(Self::Profile(p))),
            MISC_TYPE_LEVELS => MonstrosityLevels::decode(body).map(|l| Some(Self::Levels(l))),
            _ => Ok(None),
        }
    }
}

/// The monster name s2c 0x0DF carries for a party box.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartyMonsterName {
    /// The species shown, the low 15 bits of MonstrosityFlag.
    pub species: u16,
    /// The two word indices, the low and high byte of MonstrosityNameId; 0 is
    /// no word.
    pub words: [u8; 2],
}

impl PartyMonsterName {
    /// `None` while MonstrosityFlag is zero: the member wears no monster.
    pub fn from_wire(flag: u16, name_id: u16) -> Option<Self> {
        (flag != 0).then(|| Self {
            species: flag & 0x7FFF,
            words: name_id.to_le_bytes(),
        })
    }
}

/// Everything received about the own monster; empty until received, cleared when the main
/// job is not Monstrosity, on logout and on disconnect.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonstrosityState {
    /// Records from s2c 0x044, indexed by the sub-job flag.
    pub records: [Option<MonstrosityRecord>; 2],
    pub profile: Option<MonstrosityProfile>,
    pub levels: Option<MonstrosityLevels>,
    /// The worn name tokens from s2c 0x037, which the server keeps current
    /// after a naming request.
    pub name_tokens: [u8; 2],
    /// The own party box name from s2c 0x0DF. The server's words there can
    /// differ from `name_tokens`, and the reference shows these.
    #[serde(default)]
    pub party_name: Option<PartyMonsterName>,
}

impl MonstrosityState {
    /// The main-job record.
    pub fn main(&self) -> Option<&MonstrosityRecord> {
        self.records[0].as_ref()
    }

    /// Level of a species index once the covering block has arrived.
    pub fn species_level(&self, species: usize) -> Option<u8> {
        let (block, index) = if species < SPECIES_PER_BLOCK {
            (self.profile.as_ref().map(|p| &p.levels), species)
        } else {
            (
                self.levels.as_ref().map(|l| &l.levels),
                species - SPECIES_PER_BLOCK,
            )
        };
        block?.get(index).copied()
    }

    pub fn apply_record(&mut self, record: MonstrosityRecord) -> bool {
        let slot = &mut self.records[usize::from(record.sub)];
        let changed = slot.as_ref() != Some(&record);
        *slot = Some(record);
        changed
    }

    pub fn apply_misc(&mut self, misc: MonstrosityMisc) -> bool {
        match misc {
            MonstrosityMisc::Profile(p) => {
                let changed = self.profile.as_ref() != Some(&p);
                self.profile = Some(p);
                changed
            }
            MonstrosityMisc::Levels(l) => {
                let changed = self.levels.as_ref() != Some(&l);
                self.levels = Some(l);
                changed
            }
        }
    }

    pub fn apply_name_tokens(&mut self, tokens: [u8; 2]) -> bool {
        let changed = self.name_tokens != tokens;
        self.name_tokens = tokens;
        changed
    }

    pub fn apply_party_name(&mut self, name: Option<PartyMonsterName>) -> bool {
        let changed = self.party_name != name;
        self.party_name = name;
        changed
    }

    /// Drops everything received; returns whether anything was held.
    pub fn clear(&mut self) -> bool {
        let held = *self != Self::default();
        *self = Self::default();
        held
    }
}

/// One instinct slot edit in a request.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SlotEdit {
    /// Leave the slot as it is (wire value zero).
    #[default]
    Keep,
    /// Empty the slot (wire value 0xFFFF).
    Clear,
    /// Equip the instinct value, which is the item id minus `INSTINCT_ITEM_BASE`.
    Equip(u16),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum EditError {
    #[error("the equip value must be between 1 and 0xFFFE")]
    InvalidInstinct,
    #[error("the request changes nothing")]
    Empty,
}

pub const MASK_SPECIES: u16 = 0x01;
pub const MASK_TIER: u16 = 0x02;
pub const MASK_INSTINCTS: u16 = 0x04;
pub const MASK_TOKEN_1: u16 = 0x08;
pub const MASK_TOKEN_2: u16 = 0x10;

/// A customization request. The reference resends its current species and tier with every
/// request and sets one mask bit per request; combined bits are not observed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonstrosityEdit {
    /// Copied from the received record being edited.
    pub sub: bool,
    /// Current species index, always written.
    pub species: u16,
    /// Current tier byte, always written.
    pub tier: u8,
    /// Sets the species mask bit: `species` is the requested species.
    pub change_species: bool,
    /// Sets the tier mask bit. The reference never sent it.
    pub change_tier: bool,
    pub instincts: [SlotEdit; INSTINCT_SLOTS],
    /// Requested name token; `None` writes `worn_tokens` without the mask bit.
    pub token_1: Option<u8>,
    pub token_2: Option<u8>,
    /// The tokens now worn. A naming request writes both bytes, so an unedited
    /// one carries its value here without a mask bit.
    pub worn_tokens: [u8; 2],
}

impl MonstrosityEdit {
    pub fn mask(&self) -> u16 {
        let mut mask = 0;
        if self.change_species {
            mask |= MASK_SPECIES;
        }
        if self.change_tier {
            mask |= MASK_TIER;
        }
        if self.instincts.iter().any(|e| *e != SlotEdit::Keep) {
            mask |= MASK_INSTINCTS;
        }
        if self.token_1.is_some() {
            mask |= MASK_TOKEN_1;
        }
        if self.token_2.is_some() {
            mask |= MASK_TOKEN_2;
        }
        mask
    }

    /// Builds the c2s 0x102 body for the existing map framer; it has no transport header.
    pub fn encode(&self) -> Result<MonstrosityEditRequest, EditError> {
        let mask = self.mask();
        if mask == 0 {
            return Err(EditError::Empty);
        }
        let mut body = [0u8; SLOT_EDIT_BODY_BYTES];
        body[4] = MONSTROSITY_JOB;
        body[5] = u8::from(self.sub);
        body[6..8].copy_from_slice(&mask.to_le_bytes());
        body[8..10].copy_from_slice(&self.species.to_le_bytes());
        body[10] = self.tier;
        for (slot, edit) in self.instincts.iter().enumerate() {
            let value = match *edit {
                SlotEdit::Keep => 0,
                SlotEdit::Clear => 0xFFFF,
                SlotEdit::Equip(0 | 0xFFFF) => return Err(EditError::InvalidInstinct),
                SlotEdit::Equip(value) => value,
            };
            body[12 + 2 * slot..14 + 2 * slot].copy_from_slice(&value.to_le_bytes());
        }
        body[36] = self.token_1.unwrap_or(self.worn_tokens[0]);
        body[37] = self.token_2.unwrap_or(self.worn_tokens[1]);
        Ok(MonstrosityEditRequest { body })
    }
}

/// A validated body for the existing map framer; it contains no transport header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MonstrosityEditRequest {
    body: [u8; SLOT_EDIT_BODY_BYTES],
}

impl MonstrosityEditRequest {
    pub fn body(&self) -> &[u8; SLOT_EDIT_BODY_BYTES] {
        &self.body
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record_body() -> [u8; 160] {
        let mut b = [0u8; 160];
        b[0] = 23;
        b
    }

    /// Decodes a captured packet hex and drops the 4-byte header.
    fn body_of(hex: &str) -> Vec<u8> {
        (4..hex.len() / 2)
            .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap())
            .collect()
    }

    /// Pads a captured packet prefix with zeros to the full 164 bytes.
    fn packet_164(prefix: &str) -> String {
        format!("{prefix:0<328}")
    }

    #[test]
    fn record_fields_decode_at_contract_offsets() {
        let mut b = record_body();
        b[4..6].copy_from_slice(&258u16.to_le_bytes());
        b[6] = 2;
        for slot in 0..12 {
            b[8 + 2 * slot..10 + 2 * slot].copy_from_slice(&(slot as u16 + 3).to_le_bytes());
        }
        b[0x20] = 7;
        b[0x21] = 9;
        let r = MonstrosityRecord::decode(&b).unwrap().unwrap();
        assert!(!r.sub);
        assert_eq!(r.species, 258);
        assert_eq!(r.tier, 2);
        assert_eq!(r.instincts, std::array::from_fn(|s| s as u16 + 3));
        assert_eq!(r.name_tokens, [7, 9]);
        b[1] = 1;
        assert!(MonstrosityRecord::decode(&b).unwrap().unwrap().sub);
        b[1] = 2;
        assert_eq!(MonstrosityRecord::decode(&b).unwrap(), None);
    }

    #[test]
    fn record_selects_by_job_and_rejects_short_bodies() {
        let mut b = record_body();
        for job in (0..=255u8).filter(|j| *j != 23) {
            b[0] = job;
            assert_eq!(MonstrosityRecord::decode(&b).unwrap(), None);
            assert_eq!(MonstrosityRecord::decode(&b[..4]).unwrap(), None);
        }
        b[0] = 23;
        for len in 1..156 {
            assert!(MonstrosityRecord::decode(&b[..len]).is_err());
        }
        assert_eq!(MonstrosityRecord::decode(&[]).unwrap(), None);
        assert!(MonstrosityRecord::decode(&b[..156]).unwrap().is_some());
    }

    #[test]
    fn captured_records_decode() {
        let login = packet_164("44500a00170000000100");
        let r = MonstrosityRecord::decode(&body_of(&login))
            .unwrap()
            .unwrap();
        assert_eq!((r.sub, r.species, r.tier, r.instincts[0]), (false, 1, 0, 0));
        let species = packet_164("44501700170100000201");
        let r = MonstrosityRecord::decode(&body_of(&species))
            .unwrap()
            .unwrap();
        assert_eq!((r.sub, r.species), (true, 258));
        let equip = packet_164("4450a4001700000002010000030000");
        let r = MonstrosityRecord::decode(&body_of(&equip))
            .unwrap()
            .unwrap();
        assert_eq!((r.species, r.instincts[0], r.instincts[1]), (258, 3, 0));
        assert_eq!(MonstrosityRecord::instinct_item(3), Some(0x7403));
        assert_eq!(MonstrosityRecord::instinct_item(0), None);
    }

    #[test]
    fn profile_fields_decode_at_contract_offsets() {
        let mut b = [0u8; 216];
        b[0] = 3;
        b[4..8].copy_from_slice(&(0xFFFF_FE00u32 | 258).to_le_bytes());
        b[8] = 5;
        b[0x0E..0x10].copy_from_slice(&1234u16.to_le_bytes());
        b[0x18] = 0xAA;
        b[0x57] = 0xBB;
        b[0x58] = 99;
        b[0xD7] = 98;
        let p = MonstrosityProfile::decode(&b).unwrap();
        assert_eq!((p.species, p.rank, p.infamy), (258, 5, 1234));
        assert_eq!(p.instinct_ownership.len(), 64);
        assert_eq!(
            (p.instinct_ownership[0], p.instinct_ownership[63]),
            (0xAA, 0xBB)
        );
        assert_eq!(p.levels.len(), 128);
        assert_eq!((p.levels[0], p.levels[127]), (99, 98));
        for len in 0..216 {
            assert!(MonstrosityProfile::decode(&b[..len]).is_err());
        }
    }

    #[test]
    fn captured_profile_species_decode() {
        let before = packet_164("636e0b000300d8000100440b00000000ec00");
        let after = packet_164("636e18000300d8000201440b00000000ec00");
        for (hex, species) in [(before, 1), (after, 258)] {
            let mut b = body_of(&hex);
            b.resize(216, 0);
            assert_eq!(MonstrosityProfile::decode(&b).unwrap().species, species);
        }
    }

    #[test]
    fn levels_block_fields_decode_at_contract_offsets() {
        let mut b = [0u8; 176];
        b[0] = 4;
        b[4] = 1;
        b[0x83] = 2;
        b[0x84] = 3;
        b[0x8F] = 4;
        b[0x90] = 5;
        b[0xAF] = 6;
        let l = MonstrosityLevels::decode(&b).unwrap();
        assert_eq!((l.levels.len(), l.levels[0], l.levels[127]), (128, 1, 2));
        assert_eq!(
            (
                l.instinct_bits.len(),
                l.instinct_bits[0],
                l.instinct_bits[11]
            ),
            (12, 3, 4)
        );
        assert_eq!(
            (
                l.variant_ownership.len(),
                l.variant_ownership[0],
                l.variant_ownership[31]
            ),
            (32, 5, 6)
        );
        for len in 0..176 {
            assert!(MonstrosityLevels::decode(&b[..len]).is_err());
        }
    }

    #[test]
    fn misc_dispatches_on_type_three_and_four_only() {
        let mut b = [0u8; 216];
        for t in 0..=20u16 {
            b[0..2].copy_from_slice(&t.to_le_bytes());
            let got = MonstrosityMisc::decode(&b).unwrap();
            match t {
                3 => assert!(matches!(got, Some(MonstrosityMisc::Profile(_)))),
                4 => assert!(matches!(got, Some(MonstrosityMisc::Levels(_)))),
                _ => assert_eq!(got, None),
            }
        }
        assert!(MonstrosityMisc::decode(&[3]).is_err());
    }

    #[test]
    fn state_applies_blocks_and_clears() {
        let mut p = [0u8; 216];
        p[0] = 3;
        p[0x58 + 127] = 11;
        let mut l = [0u8; 176];
        l[0] = 4;
        l[4] = 22;
        let mut s = MonstrosityState::default();
        assert_eq!(s.species_level(0), None);
        assert!(s.apply_misc(MonstrosityMisc::decode(&p).unwrap().unwrap()));
        assert!(!s.apply_misc(MonstrosityMisc::decode(&p).unwrap().unwrap()));
        assert!(s.apply_misc(MonstrosityMisc::decode(&l).unwrap().unwrap()));
        assert_eq!(s.species_level(127), Some(11));
        assert_eq!(s.species_level(128), Some(22));
        assert_eq!(s.species_level(256), None);
        let r = MonstrosityRecord::decode(&record_body()).unwrap().unwrap();
        assert!(s.apply_record(r));
        assert!(!s.apply_record(r));
        assert!(s.main().is_some());
        assert!(s.clear());
        assert!(!s.clear());
        assert_eq!(s, MonstrosityState::default());
    }

    #[test]
    fn species_change_matches_captured_bytes() {
        let edit = MonstrosityEdit {
            species: 0x0102,
            change_species: true,
            ..Default::default()
        };
        let want = body_of(&packet_164("02532a0000000000170001000201"));
        assert_eq!(edit.encode().unwrap().body().as_slice(), want.as_slice());
    }

    #[test]
    fn equip_and_remove_match_captured_bytes() {
        let mut edit = MonstrosityEdit {
            species: 0x0102,
            ..Default::default()
        };
        edit.instincts[0] = SlotEdit::Equip(3);
        let want = body_of(&packet_164("0253d70000000000170004000201000003"));
        assert_eq!(edit.encode().unwrap().body().as_slice(), want.as_slice());
        edit.instincts[0] = SlotEdit::Clear;
        let want = body_of(&packet_164("02530e01000000001700040002010000ffff"));
        assert_eq!(edit.encode().unwrap().body().as_slice(), want.as_slice());
    }

    #[test]
    fn name_tokens_match_captured_bytes() {
        let mut edit = MonstrosityEdit {
            species: 0x0102,
            token_2: Some(248),
            ..Default::default()
        };
        let mut expected = packet_164("0253360200000000170010000201");
        expected.replace_range(80..84, "00f8");
        let want = body_of(&expected);
        assert_eq!(edit.encode().unwrap().body().as_slice(), want.as_slice());
        edit.token_2 = None;
        edit.token_1 = Some(2);
        let mut expected = packet_164("0253f7030000000017000800020100");
        expected.replace_range(80..84, "0200");
        let want = body_of(&expected);
        assert_eq!(edit.encode().unwrap().body().as_slice(), want.as_slice());
    }

    #[test]
    fn a_naming_request_writes_the_other_token_without_its_mask_bit() {
        // Captured: Descriptor 1 = Abashed while Descriptor 2 already is.
        let edit = MonstrosityEdit {
            species: 1,
            token_1: Some(1),
            worn_tokens: [0, 1],
            ..Default::default()
        };
        assert_eq!(edit.mask(), MASK_TOKEN_1);
        let want = body_of(&packet_164(
            "0253940200000000170008000100000000000000000000000000000000000000000000000000000001010000",
        ));
        assert_eq!(edit.encode().unwrap().body().as_slice(), want.as_slice());
        let edit = MonstrosityEdit {
            species: 1,
            token_2: Some(1),
            worn_tokens: [248, 0],
            ..Default::default()
        };
        assert_eq!(edit.mask(), MASK_TOKEN_2);
        let want = body_of(&packet_164(
            "02530702000000001700100001000000000000000000000000000000000000000000000000000000f8010000",
        ));
        assert_eq!(edit.encode().unwrap().body().as_slice(), want.as_slice());
    }

    #[test]
    fn encoder_layout_covers_every_field() {
        let mut edit = MonstrosityEdit {
            sub: true,
            species: 0xABCD,
            tier: 2,
            change_species: true,
            change_tier: true,
            token_1: Some(0x11),
            token_2: Some(0x22),
            ..Default::default()
        };
        for (slot, instinct) in edit.instincts.iter_mut().enumerate() {
            *instinct = match slot % 3 {
                0 => SlotEdit::Keep,
                1 => SlotEdit::Clear,
                _ => SlotEdit::Equip(0x0100 + slot as u16),
            };
        }
        let r = edit.encode().unwrap();
        let b = r.body();
        assert_eq!(&b[..4], &[0; 4]);
        assert_eq!((b[4], b[5]), (23, 1));
        assert_eq!(u16::from_le_bytes([b[6], b[7]]), 0x1F);
        assert_eq!(u16::from_le_bytes([b[8], b[9]]), 0xABCD);
        assert_eq!((b[10], b[11]), (2, 0));
        for slot in 0..12 {
            let v = u16::from_le_bytes([b[12 + 2 * slot], b[13 + 2 * slot]]);
            let want = match slot % 3 {
                0 => 0,
                1 => 0xFFFF,
                _ => 0x0100 + slot as u16,
            };
            assert_eq!(v, want);
        }
        assert_eq!((b[36], b[37]), (0x11, 0x22));
        assert!(b[38..].iter().all(|&x| x == 0));
        assert_eq!(EDIT_OPCODE, 0x102);
        assert_eq!(RECORD_OPCODE, 0x044);
    }

    #[test]
    fn encoder_rejects_empty_and_reserved_values() {
        assert_eq!(MonstrosityEdit::default().encode(), Err(EditError::Empty));
        for bad in [0, 0xFFFF] {
            let mut edit = MonstrosityEdit::default();
            edit.instincts[5] = SlotEdit::Equip(bad);
            assert_eq!(edit.encode(), Err(EditError::InvalidInstinct));
        }
        let edit = MonstrosityEdit {
            token_1: Some(0),
            ..Default::default()
        };
        assert_eq!(edit.mask(), MASK_TOKEN_1);
    }
}
