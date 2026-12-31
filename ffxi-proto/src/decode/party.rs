use super::*;
use crate::s2c_layout::group_list as lsb;

/// `GAttr.PartyNo` sentinel for "not in a party of the alliance".
/// vendor/server/src/map/packets/s2c/0x0dd_group_list.cpp GP_SERV_COMMAND_GROUP_LIST::GP_SERV_COMMAND_GROUP_LIST.
pub const NO_PARTY: u8 = 3;

/// `GROUP_TBL.PartyNo : 2` (vendor/server/src/map/packets/s2c/0x0c8_group_tbl.h GROUP_TBL).
pub const PARTY_NO_MASK: u8 = 0x03;

/// The quartermaster bit of a member's flags, in GROUP_TBL and in GROUP_LIST
/// (`PartyRFlg` in the two headers).
const QUARTERMASTER_FLAG: u32 = 1 << 4;

/// The bit beside it: the member collects the alliance's treasure (`AllianceRFlg`).
const ALLIANCE_QUARTERMASTER_FLAG: u32 = 1 << 5;

/// One entry in the GROUP_TBL packet (12 bytes each, up to 20 entries).
/// vendor/server/src/map/packets/s2c/0x0c8_group_tbl.h.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct GroupTblEntry {
    pub unique_no: u32,
    pub act_index: u16,
    pub party_no: u8,
    pub is_party_leader: bool,
    pub is_alliance_leader: bool,
    pub zone_no: u16,
}

/// Kind byte from GROUP_TBL: what type of group this is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupKind {
    None,
    Party,
    Alliance,
    Unknown(u8),
}

/// Decoded GROUP_TBL (s2c 0x0C8, vendor/server/src/map/packets/s2c/0x0c8_group_tbl.h) packet.
#[derive(Debug, Clone)]
pub struct GroupTbl {
    pub kind: GroupKind,
    pub members: Vec<GroupTblEntry>,
    /// The members that collect their party's treasure.
    pub quartermasters: Vec<u32>,
    /// The members that collect the alliance's treasure.
    pub alliance_quartermasters: Vec<u32>,
}

impl GroupTbl {
    /// Decode the GROUP_TBL body (everything after the sub-packet header).
    ///
    /// Layout (vendor/server/src/map/packets/s2c/0x0c8_group_tbl.h):
    ///   [0]      Kind: u8 — PartyKind::Party = 0, PartyKind::Alliance = 5
    ///            (vendor/server/src/map/enums/party_kind.h). A solo/disbanded
    ///            packet is also 0: GP_SERV_PACKET zero-memsets its buffer and
    ///            DisbandParty sends GROUP_TBL(nullptr) (party.cpp CParty::DisbandParty), so byte 0
    ///            alone cannot tell Party from None — member presence decides.
    ///   [1..4]   padding
    ///   [4..]    array of up to 20 GROUP_TBL entries, 12 bytes each:
    ///     [0..4]   UniqueNo: u32
    ///     [4..6]   ActIndex: u16
    ///     [6]      flags byte (PartyNo[0:1], PartyLeaderFlg[2], AllianceLeaderFlg[3], ...)
    ///     [7]      padding
    ///     [8..10]  ZoneNo: u16
    ///     [10..12] padding
    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        if body.len() < 4 {
            return Err(DecodeError::Truncated(4, body.len()));
        }

        const ENTRY_SIZE: usize = 12;
        const ENTRY_START: usize = 4;
        const MAX_ENTRIES: usize = 20;

        let mut members = Vec::new();
        let mut quartermasters = Vec::new();
        let mut alliance_quartermasters = Vec::new();
        let entry_data = &body[ENTRY_START..];
        let entry_count = (entry_data.len() / ENTRY_SIZE).min(MAX_ENTRIES);

        for i in 0..entry_count {
            let off = i * ENTRY_SIZE;
            if off + ENTRY_SIZE > entry_data.len() {
                break;
            }
            let e = &entry_data[off..off + ENTRY_SIZE];
            let unique_no = u32::from_le_bytes(e[0..4].try_into().unwrap());
            if unique_no == 0 {
                continue;
            }
            let act_index = u16::from_le_bytes(e[4..6].try_into().unwrap());
            let flags = e[6];
            let party_no = flags & PARTY_NO_MASK;
            let is_party_leader = (flags >> 2) & 1 == 1;
            let is_alliance_leader = (flags >> 3) & 1 == 1;
            if u32::from(flags) & QUARTERMASTER_FLAG != 0 {
                quartermasters.push(unique_no);
            }
            if u32::from(flags) & ALLIANCE_QUARTERMASTER_FLAG != 0 {
                alliance_quartermasters.push(unique_no);
            }
            let zone_no = u16::from_le_bytes(e[8..10].try_into().unwrap());
            members.push(GroupTblEntry {
                unique_no,
                act_index,
                party_no,
                is_party_leader,
                is_alliance_leader,
                zone_no,
            });
        }

        let kind = match body[0] {
            // vendor/server/src/map/enums/party_kind.h: Alliance == 5.
            5 => GroupKind::Alliance,
            // Party == 0 — indistinguishable from the solo/disbanded packet
            // (zero-memset buffer, party.cpp CParty::DisbandParty), so member presence decides.
            0 if members.is_empty() => GroupKind::None,
            0 => GroupKind::Party,
            v => GroupKind::Unknown(v),
        };

        Ok(Self {
            kind,
            members,
            quartermasters,
            alliance_quartermasters,
        })
    }
}

#[derive(Debug, Clone)]
pub struct PartyAttrs {
    pub unique_no: u32,
    pub act_index: u16,
    pub hp: u32,
    pub mp: u32,
    pub tp: u32,
    pub hpp: u8,
    pub mpp: u8,
    pub kind: u8,

    pub moghouse_flg: u8,
    pub zone_no: u16,
    pub mjob_no: u8,
    pub mjob_lv: u8,
    pub sjob_no: u8,
    pub sjob_lv: u8,

    /// The member's monster name; only 0x0DF is read for it.
    pub monster_name: Option<crate::monstrosity::PartyMonsterName>,
}

#[derive(Debug, Clone)]
pub struct PartyListExtra {
    pub member_number: u8,
    pub is_party_leader: bool,
    pub is_alliance_leader: bool,

    /// `GAttr.PartyNo`: which party of the alliance this member sits in — 0..2,
    /// or 3 for "no party". vendor/server/src/map/packets/s2c/0x0dd_group_list.cpp GP_SERV_COMMAND_GROUP_LIST::GP_SERV_COMMAND_GROUP_LIST.
    /// Retail compares it against the first member's to tell an alliance-mate's
    /// claim from a party-mate's (research/XIClient/src/XIClient/source/World/Actor/ActorTelemetry.cpp ActorTelemetry::NameColorSet).
    pub party_no: u8,

    /// `GAttr.LevelSyncFlg`: the member is the Level Sync designee.
    pub is_level_sync: bool,

    /// The member collects the party's treasure.
    pub is_quartermaster: bool,

    /// The member collects the alliance's treasure.
    pub is_alliance_quartermaster: bool,

    pub name: Option<String>,
}

impl PartyAttrs {
    // vendor/server/src/map/packets/s2c/0x0dd_group_list.h GP_SERV_COMMAND_GROUP_LIST
    const LIST_UNIQUE_NO_OFFSET: usize = 0;
    const LIST_HP_OFFSET: usize = 4;
    const LIST_MP_OFFSET: usize = 8;
    const LIST_TP_OFFSET: usize = 12;
    const LIST_GATTR_OFFSET: usize = 16;
    const LIST_ACT_INDEX_OFFSET: usize = 20;
    const LIST_MEMBER_NUMBER_OFFSET: usize = 22;
    const LIST_MOGHOUSE_FLG_OFFSET: usize = 23;
    const LIST_KIND_OFFSET: usize = 24;
    const LIST_HPP_OFFSET: usize = 25;
    const LIST_MPP_OFFSET: usize = 26;
    const LIST_ZONE_NO_OFFSET: usize = 28;
    const LIST_MJOB_NO_OFFSET: usize = 30;
    const LIST_MJOB_LV_OFFSET: usize = 31;
    const LIST_SJOB_NO_OFFSET: usize = 32;
    const LIST_SJOB_LV_OFFSET: usize = 33;
    const LIST_NAME_OFFSET: usize = 36;
    const LIST_NAME_LEN: usize = 16;
    /// The server trims the name field to the name rounded up to four bytes,
    /// plus four bytes of padding, so a short name sends a short packet; an
    /// empty name still carries the padding.
    const GROUP_LIST_MIN_SIZE: usize = Self::LIST_NAME_OFFSET + 4;
    /// The full struct, sent for a 13- to 16-byte name.
    const GROUP_LIST_MAX_SIZE: usize = 52;

    pub fn decode_group_attr(body: &[u8]) -> Result<Self, DecodeError> {
        const NEEDED: usize = 32;
        if body.len() < NEEDED {
            return Err(DecodeError::Truncated(NEEDED, body.len()));
        }
        Ok(Self {
            unique_no: u32::from_le_bytes(body[0..4].try_into().unwrap()),
            hp: u32::from_le_bytes(body[4..8].try_into().unwrap()),
            mp: u32::from_le_bytes(body[8..12].try_into().unwrap()),
            tp: u32::from_le_bytes(body[12..16].try_into().unwrap()),
            act_index: u16::from_le_bytes(body[16..18].try_into().unwrap()),
            hpp: body[18],
            mpp: body[19],
            kind: body[20],
            moghouse_flg: body[21],
            zone_no: u16::from_le_bytes(body[22..24].try_into().unwrap()),
            mjob_no: body[28],
            mjob_lv: body[29],
            sjob_no: body[30],
            sjob_lv: body[31],
            monster_name: crate::monstrosity::PartyMonsterName::from_wire(
                u16::from_le_bytes(body[24..26].try_into().unwrap()),
                u16::from_le_bytes(body[26..28].try_into().unwrap()),
            ),
        })
    }

    pub fn decode_group_list(body: &[u8]) -> Result<(Self, PartyListExtra), DecodeError> {
        if body.len() < Self::GROUP_LIST_MIN_SIZE {
            return Err(DecodeError::Truncated(
                Self::GROUP_LIST_MIN_SIZE,
                body.len(),
            ));
        }
        let rd32 = |o: usize| u32::from_le_bytes(body[o..o + 4].try_into().unwrap());
        let rd16 = |o: usize| u16::from_le_bytes(body[o..o + 2].try_into().unwrap());
        let attrs = Self {
            unique_no: rd32(Self::LIST_UNIQUE_NO_OFFSET),
            hp: rd32(Self::LIST_HP_OFFSET),
            mp: rd32(Self::LIST_MP_OFFSET),
            tp: rd32(Self::LIST_TP_OFFSET),
            act_index: rd16(Self::LIST_ACT_INDEX_OFFSET),
            kind: body[Self::LIST_KIND_OFFSET],
            hpp: body[Self::LIST_HPP_OFFSET],
            mpp: body[Self::LIST_MPP_OFFSET],
            moghouse_flg: body[Self::LIST_MOGHOUSE_FLG_OFFSET],
            zone_no: rd16(Self::LIST_ZONE_NO_OFFSET),
            mjob_no: body[Self::LIST_MJOB_NO_OFFSET],
            mjob_lv: body[Self::LIST_MJOB_LV_OFFSET],
            sjob_no: body[Self::LIST_SJOB_NO_OFFSET],
            sjob_lv: body[Self::LIST_SJOB_LV_OFFSET],
            monster_name: None,
        };
        let gattr = rd32(Self::LIST_GATTR_OFFSET);

        let party_no = ((gattr >> lsb::G_ATTR_PARTY_NO_SHIFT) & lsb::G_ATTR_PARTY_NO_MASK) as u8;
        let is_party_leader =
            (gattr >> lsb::G_ATTR_PARTY_LEADER_FLG_SHIFT) & lsb::G_ATTR_PARTY_LEADER_FLG_MASK == 1;
        let is_alliance_leader = (gattr >> lsb::G_ATTR_ALLIANCE_LEADER_FLG_SHIFT)
            & lsb::G_ATTR_ALLIANCE_LEADER_FLG_MASK
            == 1;
        let is_level_sync =
            (gattr >> lsb::G_ATTR_LEVEL_SYNC_FLG_SHIFT) & lsb::G_ATTR_LEVEL_SYNC_FLG_MASK == 1;
        let name_end = body.len().min(Self::LIST_NAME_OFFSET + Self::LIST_NAME_LEN);
        let name_bytes = &body[Self::LIST_NAME_OFFSET..name_end];
        let n = name_bytes
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(name_bytes.len());
        let name = if n > 0 && name_bytes[..n].iter().all(|&b| (0x20..=0x7E).contains(&b)) {
            Some(String::from_utf8_lossy(&name_bytes[..n]).into_owned())
        } else {
            None
        };
        let extra = PartyListExtra {
            member_number: body[Self::LIST_MEMBER_NUMBER_OFFSET],
            is_party_leader,
            is_alliance_leader,
            party_no,
            is_level_sync,
            is_quartermaster: gattr & QUARTERMASTER_FLAG != 0,
            is_alliance_quartermaster: gattr & ALLIANCE_QUARTERMASTER_FLAG != 0,
            name,
        };
        Ok((attrs, extra))
    }
}

pin_s2c_offset!(
    PartyAttrs::LIST_UNIQUE_NO_OFFSET,
    lsb::UNIQUE_NO,
    "GP_SERV_COMMAND_GROUP_LIST.UniqueNo"
);
pin_s2c_offset!(
    PartyAttrs::LIST_HP_OFFSET,
    lsb::HP,
    "GP_SERV_COMMAND_GROUP_LIST.Hp"
);
pin_s2c_offset!(
    PartyAttrs::LIST_MP_OFFSET,
    lsb::MP,
    "GP_SERV_COMMAND_GROUP_LIST.Mp"
);
pin_s2c_offset!(
    PartyAttrs::LIST_TP_OFFSET,
    lsb::TP,
    "GP_SERV_COMMAND_GROUP_LIST.Tp"
);
pin_s2c_offset!(
    PartyAttrs::LIST_GATTR_OFFSET,
    lsb::G_ATTR,
    "GP_SERV_COMMAND_GROUP_LIST.GAttr"
);
pin_s2c_offset!(
    PartyAttrs::LIST_ACT_INDEX_OFFSET,
    lsb::ACT_INDEX,
    "GP_SERV_COMMAND_GROUP_LIST.ActIndex"
);
pin_s2c_offset!(
    PartyAttrs::LIST_MEMBER_NUMBER_OFFSET,
    lsb::MEMBER_NUMBER,
    "GP_SERV_COMMAND_GROUP_LIST.MemberNumber"
);
pin_s2c_offset!(
    PartyAttrs::LIST_MOGHOUSE_FLG_OFFSET,
    lsb::MOGHOUSE_FLG,
    "GP_SERV_COMMAND_GROUP_LIST.MoghouseFlg"
);
pin_s2c_offset!(
    PartyAttrs::LIST_KIND_OFFSET,
    lsb::KIND,
    "GP_SERV_COMMAND_GROUP_LIST.Kind"
);
pin_s2c_offset!(
    PartyAttrs::LIST_HPP_OFFSET,
    lsb::HPP,
    "GP_SERV_COMMAND_GROUP_LIST.Hpp"
);
pin_s2c_offset!(
    PartyAttrs::LIST_MPP_OFFSET,
    lsb::MPP,
    "GP_SERV_COMMAND_GROUP_LIST.Mpp"
);
pin_s2c_offset!(
    PartyAttrs::LIST_ZONE_NO_OFFSET,
    lsb::ZONE_NO,
    "GP_SERV_COMMAND_GROUP_LIST.ZoneNo"
);
pin_s2c_offset!(
    PartyAttrs::LIST_MJOB_NO_OFFSET,
    lsb::MJOB_NO,
    "GP_SERV_COMMAND_GROUP_LIST.mjob_no"
);
pin_s2c_offset!(
    PartyAttrs::LIST_MJOB_LV_OFFSET,
    lsb::MJOB_LV,
    "GP_SERV_COMMAND_GROUP_LIST.mjob_lv"
);
pin_s2c_offset!(
    PartyAttrs::LIST_SJOB_NO_OFFSET,
    lsb::SJOB_NO,
    "GP_SERV_COMMAND_GROUP_LIST.sjob_no"
);
pin_s2c_offset!(
    PartyAttrs::LIST_SJOB_LV_OFFSET,
    lsb::SJOB_LV,
    "GP_SERV_COMMAND_GROUP_LIST.sjob_lv"
);
pin_s2c_offset!(
    PartyAttrs::LIST_NAME_OFFSET,
    lsb::NAME,
    "GP_SERV_COMMAND_GROUP_LIST.Name"
);
pin_s2c_offset!(
    PartyAttrs::LIST_NAME_LEN,
    lsb::NAME_LEN,
    "GP_SERV_COMMAND_GROUP_LIST.Name length"
);
pin_s2c_offset!(
    PartyAttrs::GROUP_LIST_MAX_SIZE,
    lsb::SIZE,
    "GP_SERV_COMMAND_GROUP_LIST.PacketData size"
);

/// s2c 0x0E1 GROUP_CHECKID: the server-side party id, sent in answer to
/// c2s 0x078. Body: GroupID u32 at 0; zero when not in a party. The
/// reference then asks the search server for that party's player list
/// (docs/party-member-list-wire.json).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GroupCheckId {
    pub group_id: u32,
}

impl GroupCheckId {
    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        let bytes = body.get(..4).ok_or(DecodeError::Truncated(4, body.len()))?;
        Ok(Self {
            group_id: u32::from_le_bytes(bytes.try_into().unwrap()),
        })
    }
}

/// NUL-terminated text starting at `offset`, ending at `end` at the latest.
fn poll_text(body: &[u8], offset: usize, end: usize) -> String {
    let raw = body.get(offset..end.min(body.len())).unwrap_or_default();
    let len = raw.iter().position(|b| *b == 0).unwrap_or(raw.len());
    String::from_utf8_lossy(&raw[..len]).into_owned()
}

/// s2c 0x11D: a party request. Body offsets from the reference capture
/// (docs/party-request-packets-20261220.json): sender id u32 at 0, sender
/// entity index u16 at 4, status byte at 7, name (16 bytes) at 8, the sender id
/// again at 24.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartyRequestReceived {
    /// [`Self::STATUS_REQUESTING`] or [`Self::STATUS_STOPPED`]. The reference ignores others.
    pub status: u8,
    pub sender_id: u32,
    pub sender_index: u16,
    pub sender: String,
}

impl PartyRequestReceived {
    pub const STATUS_REQUESTING: u8 = 0;
    /// The sender took the request back.
    pub const STATUS_STOPPED: u8 = 1;

    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        const FIXED: usize = 24;
        if body.len() < FIXED {
            return Err(DecodeError::Truncated(FIXED, body.len()));
        }
        Ok(Self {
            status: body[7],
            sender_id: u32::from_le_bytes(body[0..4].try_into().unwrap()),
            sender_index: u16::from_le_bytes(body[4..6].try_into().unwrap()),
            sender: poll_text(body, 8, FIXED),
        })
    }
}

/// s2c 0x078: a player started a poll. Body offsets from the reference
/// capture (docs/party-poll-packets-20261219.json): proposer id u32 at 0,
/// a constant u32 at 4, target index u16 at 8, proposer name at 10 (15
/// bytes), kind byte at 25, then the server-formatted question and choices
/// to the end of the packet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PollStart {
    pub proposer_id: u32,
    pub proposer_index: u16,
    pub proposer: String,
    /// Question and choices, one line per `\n`; empty for a bare `/nominate`.
    pub text: String,
}

impl PollStart {
    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        const FIXED: usize = 26;
        if body.len() < FIXED {
            return Err(DecodeError::Truncated(FIXED, body.len()));
        }
        Ok(Self {
            proposer_id: u32::from_le_bytes(body[0..4].try_into().unwrap()),
            proposer_index: u16::from_le_bytes(body[8..10].try_into().unwrap()),
            proposer: poll_text(body, 10, 25),
            text: poll_text(body, FIXED, body.len()),
        })
    }
}

/// Whether an s2c 0x079 reports the running poll or its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PollPhase {
    Current,
    Final,
    Unknown(u8),
}

/// s2c 0x079: poll results. Body offsets: a constant u32 at 0, nine u16
/// counts at 4 (index n is choice n), kind byte at 22, phase at 23 (0
/// current, 2 final), choice count plus one at 24, proposer name at 25 (15
/// bytes), and for the final phase the server-formatted result text at 40.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PollResults {
    pub counts: [u16; 9],
    pub phase: PollPhase,
    /// Number of choices plus one, as sent.
    pub choices_plus_one: u8,
    pub proposer: String,
    pub text: String,
}

impl PollResults {
    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        const FIXED: usize = 40;
        if body.len() < FIXED {
            return Err(DecodeError::Truncated(FIXED, body.len()));
        }
        let mut counts = [0u16; 9];
        for (i, count) in counts.iter_mut().enumerate() {
            *count = u16::from_le_bytes(body[4 + 2 * i..6 + 2 * i].try_into().unwrap());
        }
        Ok(Self {
            counts,
            phase: match body[23] {
                0 => PollPhase::Current,
                2 => PollPhase::Final,
                other => PollPhase::Unknown(other),
            },
            choices_plus_one: body[24],
            proposer: poll_text(body, 25, 40),
            text: poll_text(body, FIXED, body.len()),
        })
    }
}

/// s2c 0x0CC: the message of a linkshell. The server sends it after c2s 0x0E1
/// and 0x0E2, and the reference prints it at zone-in and for `/lsmes`
/// (reference capture, pin 4cb22de, game 30261102_0). Body layout from that
/// capture: flags u32 at 0 (byte 1 bits 6-7 hold the slot), the message text
/// at 4 (128 bytes), the post time as a Unix time at 132, the poster's name
/// at 136 (16 bytes), a u32 at 152, and the shell name at 156 (16 bytes) in
/// the packing of an item's name field. The operation in the low u16 at 152
/// follows the server contract in
/// vendor/server/src/map/packets/s2c/0x0cc_linkshell_message.h
/// GP_SERV_COMMAND_LINKSHELL_MESSAGE::PacketData (`opType`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct LinkshellMessage {
    /// Equipped slot, 1 or 2, from body byte 1 bits 6-7 plus one.
    pub slot: u8,
    pub message: String,
    pub posted_unix: u32,
    pub poster: String,
    /// The shell name; `None` when the encoded name is malformed or empty.
    pub shell: Option<String>,
    /// [`Self::OP_RESULT`] is the result form, which carries no message.
    #[serde(default)]
    pub op_type: u16,
    /// The low four bits of body byte 0, 0 for success.
    #[serde(default)]
    pub status: u8,
    /// Who may write the message: 0 the linkshell holder, 1 pearlsack holders too,
    /// 2 all members.
    #[serde(default)]
    pub write_level: u8,
}

impl LinkshellMessage {
    pub const BODY_LEN: usize = 172;
    /// vendor/server/src/map/packets/s2c/0x0cc_linkshell_message.cpp: the
    /// `Result` constructor sets opType 3.
    pub const OP_RESULT: u16 = 0x03;
    /// The form that tells the group of a new message
    /// (`MessageOp::Post`, vendor/server/src/map/packets/s2c/0x0cc_linkshell_message.cpp).
    const OP_POST: u16 = 0x01;
    /// The form that answers a request to read the message.
    pub const OP_REQUEST: u16 = 0x02;
    /// The status of a request that the player's rank does not permit.
    pub const STATUS_DENIED: u8 = 3;
    /// A status that carries a message all the same.
    const STATUS_WITH_MESSAGE: u8 = 5;
    const OP_TYPE_OFFSET: usize = 152;

    /// Whether this is the result form, which answers a request with no message.
    pub fn is_result(&self) -> bool {
        self.op_type == Self::OP_RESULT
    }

    /// Whether this message form reports a failure, so its text fields are empty.
    pub fn is_refusal(&self) -> bool {
        matches!(self.op_type, Self::OP_POST | Self::OP_REQUEST)
            && !matches!(self.status, 0 | Self::STATUS_WITH_MESSAGE)
    }

    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        if body.len() < Self::BODY_LEN {
            return Err(DecodeError::Truncated(Self::BODY_LEN, body.len()));
        }
        let text = |range: std::ops::Range<usize>| {
            let field = &body[range];
            let end = field.iter().position(|b| *b == 0).unwrap_or(field.len());
            crate::autotranslate::decode(&field[..end])
        };
        Ok(Self {
            slot: ((body[1] >> 6) & 3) + 1,
            status: body[0] & 0x0F,
            write_level: (body[1] >> 2) & 3,
            message: text(4..132),
            posted_unix: u32::from_le_bytes(body[132..136].try_into().unwrap()),
            poster: text(136..152),
            shell: crate::linkshell_name::decode_present(&body[156..172]),
            op_type: u16::from_le_bytes(
                body[Self::OP_TYPE_OFFSET..Self::OP_TYPE_OFFSET + 2]
                    .try_into()
                    .unwrap(),
            ),
        })
    }
}

#[cfg(test)]
mod linkshell_message_tests {
    use super::*;

    #[test]
    fn a_result_form_carries_its_status_and_write_level() {
        let mut body = vec![0u8; LinkshellMessage::BODY_LEN];
        body[1] = 0b01_00_01_10;
        body[152] = 3;
        let level = LinkshellMessage::decode(&body).unwrap();
        assert!(level.is_result() && !level.is_refusal());
        assert_eq!((level.slot, level.status, level.write_level), (2, 0, 1));
        body[0] = 0x73;
        body[152] = 1;
        let denied = LinkshellMessage::decode(&body).unwrap();
        assert_eq!(denied.status, LinkshellMessage::STATUS_DENIED);
        assert!(denied.is_refusal());
        body[0] = 0x75;
        assert!(!LinkshellMessage::decode(&body).unwrap().is_refusal());
    }

    #[test]
    fn linkshell_message_decodes_the_reference_capture_layout() {
        let mut body = vec![0u8; LinkshellMessage::BODY_LEN];
        body[0..4].copy_from_slice(&0x0670u32.to_le_bytes());
        body[4..15].copy_from_slice(b"fourth line");
        body[132..136].copy_from_slice(&1_797_346_311u32.to_le_bytes());
        body[136..145].copy_from_slice(b"Surveyref");
        body[156..163].copy_from_slice(&[0xb5, 0x54, 0x96, 0x15, 0x93, 0x13, 0xfc]);
        let decoded = LinkshellMessage::decode(&body).unwrap();
        assert_eq!(decoded.slot, 1);
        assert_eq!(decoded.message, "fourth line");
        assert_eq!(decoded.posted_unix, 1_797_346_311);
        assert_eq!(decoded.poster, "Surveyref");
        assert_eq!(decoded.shell.as_deref(), Some("Surveyls"));
        assert!(!decoded.is_result());
        assert!(LinkshellMessage::decode(&body[..100]).is_err());
    }

    #[test]
    fn linkshell_message_decodes_the_result_form() {
        let mut body = vec![0u8; LinkshellMessage::BODY_LEN];
        let op = LinkshellMessage::OP_TYPE_OFFSET;
        body[op..op + 2].copy_from_slice(&LinkshellMessage::OP_RESULT.to_le_bytes());
        let decoded = LinkshellMessage::decode(&body).unwrap();
        assert_eq!(decoded.op_type, LinkshellMessage::OP_RESULT);
        assert!(decoded.is_result());
    }

    #[test]
    fn linkshell_message_reads_the_slot_from_body_byte_one() {
        let mut body = vec![0u8; LinkshellMessage::BODY_LEN];
        body[1] = 0x40;
        assert_eq!(LinkshellMessage::decode(&body).unwrap().slot, 2);
        body[1] = 0x80;
        assert_eq!(LinkshellMessage::decode(&body).unwrap().slot, 3);
        body[1] = 0xc0;
        assert_eq!(LinkshellMessage::decode(&body).unwrap().slot, 4);
        body[1] = 0x3f;
        assert_eq!(LinkshellMessage::decode(&body).unwrap().slot, 1);
    }
}

#[cfg(test)]
mod party_attrs_tests {
    use super::*;

    /// A reference 0x0DF body of a Feretory Rabbit: MonstrosityFlag and
    /// NameId are both `01 80`, at offsets 0x18 and 0x1A.
    #[test]
    fn group_attr_reads_the_monster_name_fields() {
        let mut body = vec![0u8; 36];
        body[24..28].copy_from_slice(&[0x01, 0x80, 0x01, 0x80]);
        body[28..32].copy_from_slice(&[23, 99, 23, 99]);
        let monster = PartyAttrs::decode_group_attr(&body).unwrap().monster_name;
        assert_eq!(
            monster,
            Some(crate::monstrosity::PartyMonsterName {
                species: 1,
                words: [1, 128],
            })
        );
        body[24..28].fill(0);
        let plain = PartyAttrs::decode_group_attr(&body).unwrap();
        assert_eq!(plain.monster_name, None);
    }

    #[test]
    fn party_attrs_group_attr_decodes() {
        let mut buf = vec![0u8; 36];
        buf[0..4].copy_from_slice(&0x0001_0042u32.to_le_bytes());
        buf[4..8].copy_from_slice(&1500u32.to_le_bytes());
        buf[8..12].copy_from_slice(&500u32.to_le_bytes());
        buf[12..16].copy_from_slice(&1234u32.to_le_bytes());
        buf[16..18].copy_from_slice(&0x0042u16.to_le_bytes());
        buf[18] = 75;
        buf[19] = 50;
        buf[20] = 0;
        buf[21] = 1;
        buf[22..24].copy_from_slice(&234u16.to_le_bytes());
        buf[28] = 6;
        buf[29] = 75;
        buf[30] = 1;
        buf[31] = 37;

        let p = PartyAttrs::decode_group_attr(&buf).unwrap();
        assert_eq!(p.unique_no, 0x0001_0042);
        assert_eq!(p.hp, 1500);
        assert_eq!(p.mp, 500);
        assert_eq!(p.tp, 1234);
        assert_eq!(p.act_index, 0x42);
        assert_eq!(p.hpp, 75);
        assert_eq!(p.mpp, 50);
        assert_eq!(p.moghouse_flg, 1);
        assert_eq!(p.zone_no, 234);
        assert_eq!(p.mjob_no, 6);
        assert_eq!(p.mjob_lv, 75);
        assert_eq!(p.sjob_no, 1);
        assert_eq!(p.sjob_lv, 37);
    }

    #[test]
    fn party_attrs_group_list_decodes_with_name_and_leader() {
        let mut buf = vec![0u8; 56];
        buf[0..4].copy_from_slice(&0x0010_0001u32.to_le_bytes());
        buf[4..8].copy_from_slice(&2000u32.to_le_bytes());
        buf[8..12].copy_from_slice(&100u32.to_le_bytes());
        buf[12..16].copy_from_slice(&0u32.to_le_bytes());

        buf[16..20].copy_from_slice(&0x0000_0005u32.to_le_bytes());
        buf[20..22].copy_from_slice(&0x0007u16.to_le_bytes());
        buf[22] = 1;
        buf[23] = 1;
        buf[24] = 0;
        buf[25] = 100;
        buf[26] = 100;
        buf[28..30].copy_from_slice(&230u16.to_le_bytes());
        buf[30] = 1;
        buf[31] = 75;
        buf[36..36 + 6].copy_from_slice(b"Vanari");

        let (attrs, extra) = PartyAttrs::decode_group_list(&buf).unwrap();
        assert_eq!(attrs.unique_no, 0x0010_0001);
        assert_eq!(attrs.hp, 2000);
        assert_eq!(attrs.act_index, 7);
        assert_eq!(attrs.zone_no, 230);
        assert_eq!(attrs.moghouse_flg, 1);
        assert_eq!(extra.member_number, 1);
        assert!(extra.is_party_leader);
        assert!(!extra.is_alliance_leader);
        assert_eq!(extra.name.as_deref(), Some("Vanari"));
    }

    #[test]
    fn party_attrs_group_list_truncated_errors() {
        let buf = vec![0u8; 39];
        assert!(matches!(
            PartyAttrs::decode_group_list(&buf),
            Err(DecodeError::Truncated(40, 39))
        ));
    }

    /// A trust named "Kupipi" arrives as a 48-byte body: the six-byte name
    /// rounded to eight, then four bytes of padding (kuluu-next-f6s0.22.14).
    #[test]
    fn party_attrs_group_list_reads_a_short_name_from_a_trimmed_packet() {
        let mut buf = vec![0u8; 48];
        buf[0..4].copy_from_slice(&17_217_536u32.to_le_bytes());
        buf[4..8].copy_from_slice(&1108u32.to_le_bytes());
        buf[36..36 + 6].copy_from_slice(b"Kupipi");
        let (attrs, extra) = PartyAttrs::decode_group_list(&buf).unwrap();
        assert_eq!(attrs.unique_no, 17_217_536);
        assert_eq!(attrs.hp, 1108);
        assert_eq!(extra.name.as_deref(), Some("Kupipi"));

        let mut empty = vec![0u8; 40];
        empty[0..4].copy_from_slice(&5u32.to_le_bytes());
        let (_, extra) = PartyAttrs::decode_group_list(&empty).unwrap();
        assert_eq!(extra.name, None);
    }
}

/// One member's status icons from GROUP_EFFECTS (s2c 0x076,
/// vendor/server/src/map/packets/s2c/0x076_group_effects.h
/// `partymemberbuffs_t`): UniqueNo u32, ActIndex u16, two padding bytes,
/// Bits u64 and 32 icon bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberEffects {
    pub unique_no: u32,
    pub icons: Vec<u16>,
}

/// Decoded GROUP_EFFECTS. The server sends every member it lists in one packet,
/// so the list replaces the previous one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupEffects {
    pub members: Vec<MemberEffects>,
}

impl GroupEffects {
    const MEMBER_SIZE: usize = 48;
    const MEMBER_SLOTS: usize = 5;
    const BITS_OFFSET: usize = 8;
    const ICONS_OFFSET: usize = 16;
    const ICON_SLOTS: usize = 32;
    const EMPTY_ICON: u16 = 0x00FF;
    pub const SIZE: usize = Self::MEMBER_SIZE * Self::MEMBER_SLOTS;

    pub fn decode(data: &[u8]) -> Result<Self, DecodeError> {
        if data.len() < Self::SIZE {
            return Err(DecodeError::Truncated(Self::SIZE, data.len()));
        }
        let members = data[..Self::SIZE]
            .as_chunks::<{ Self::MEMBER_SIZE }>()
            .0
            .iter()
            .filter_map(|member| {
                let unique_no = u32::from_le_bytes(member[0..4].try_into().unwrap());
                if unique_no == 0 {
                    return None;
                }
                let bits = u64::from_le_bytes(
                    member[Self::BITS_OFFSET..Self::ICONS_OFFSET]
                        .try_into()
                        .unwrap(),
                );
                // Two bits per slot carry the icon id's ninth and tenth bits
                // (LSB status_effect_container.cpp
                // CStatusEffectContainer::UpdateStatusIcons).
                let icons = (0..Self::ICON_SLOTS)
                    .map(|slot| {
                        let high = (bits >> (slot * 2)) & 0b11;
                        u16::from(member[Self::ICONS_OFFSET + slot]) | ((high as u16) << 8)
                    })
                    .filter(|&icon| icon != 0 && icon != Self::EMPTY_ICON)
                    .collect();
                Some(MemberEffects { unique_no, icons })
            })
            .collect();
        Ok(Self { members })
    }
}

#[cfg(test)]
mod group_effects_tests {
    use super::*;

    #[test]
    fn group_effects_reads_the_high_bits_and_skips_empty_slots() {
        let mut body = vec![0u8; GroupEffects::SIZE];
        body[0..4].copy_from_slice(&42u32.to_le_bytes());
        body[16..48].fill(0xFF);
        body[16] = 40;
        body[17] = 0x2C;
        // Slot 1 carries bit 8: icon 300.
        body[8..16].copy_from_slice(&(1u64 << 2).to_le_bytes());
        let effects = GroupEffects::decode(&body).unwrap();
        assert_eq!(
            effects.members,
            vec![MemberEffects {
                unique_no: 42,
                icons: vec![40, 300],
            }]
        );
    }

    #[test]
    fn group_effects_rejects_a_short_body() {
        assert!(matches!(
            GroupEffects::decode(&[0; 239]),
            Err(DecodeError::Truncated(240, 239))
        ));
    }
}

#[cfg(test)]
mod group_tbl_tests {
    use super::*;

    fn entry(unique_no: u32, act_index: u16, flags: u8, zone_no: u16) -> [u8; 12] {
        let mut e = [0u8; 12];
        e[0..4].copy_from_slice(&unique_no.to_le_bytes());
        e[4..6].copy_from_slice(&act_index.to_le_bytes());
        e[6] = flags;
        e[8..10].copy_from_slice(&zone_no.to_le_bytes());
        e
    }

    #[test]
    fn group_tbl_solo_nullptr_is_kind_none_zero_members() {
        // LSB's solo answer to 0x076: pushPacket<GROUP_TBL>(nullptr) — Kind 0,
        // all 20 slots zero-filled.
        let mut body = vec![0u8; 4 + 20 * 12];
        body[0] = 0;
        let tbl = GroupTbl::decode(&body).unwrap();
        assert_eq!(tbl.kind, GroupKind::None);
        assert!(tbl.members.is_empty());

        let tbl = GroupTbl::decode(&[0, 0, 0, 0]).unwrap();
        assert_eq!(tbl.kind, GroupKind::None);
        assert!(tbl.members.is_empty());
    }

    /// Fixture: slot 0 is party_no=1 with PartyLeaderFlg (bit 2) set, so flags
    /// 0b101; slot 1 is party_no=2 with no leader flags and ZoneNo 0, which is
    /// legal; slot 3 stays zero-filled and stops the scan.
    #[test]
    fn group_tbl_party_parses_flags_and_zones() {
        let mut body = vec![0u8; 4 + 20 * 12];
        // PartyKind::Party == 0 (vendor/server/src/map/enums/party_kind.h) — the
        // old test pinned 1, a value LSB never sends.
        body[0] = 0;
        body[4..16].copy_from_slice(&entry(0x0010_0042, 7, 0b101, 235));
        body[16..28].copy_from_slice(&entry(0x0010_0007, 9, 0b010, 0));

        let tbl = GroupTbl::decode(&body).unwrap();
        assert_eq!(tbl.kind, GroupKind::Party);
        assert_eq!(tbl.members.len(), 2);

        let self_row = &tbl.members[0];
        assert_eq!(self_row.unique_no, 0x0010_0042);
        assert_eq!(self_row.act_index, 7);
        assert_eq!(self_row.party_no, 1);
        assert!(self_row.is_party_leader);
        assert!(!self_row.is_alliance_leader);
        assert_eq!(self_row.zone_no, 235);

        let mate = &tbl.members[1];
        assert_eq!(mate.unique_no, 0x0010_0007);
        assert_eq!(mate.party_no, 2);
        assert!(!mate.is_party_leader);
        assert_eq!(mate.zone_no, 0);
    }

    #[test]
    fn group_tbl_and_group_list_read_the_quartermaster_bit() {
        let mut body = vec![0u8; 4 + 2 * 12];
        body[4..16].copy_from_slice(&entry(5, 1, 0b0_0100, 1));
        body[16..28].copy_from_slice(&entry(6, 2, 0b1_0000, 1));
        let tbl = GroupTbl::decode(&body).unwrap();
        assert_eq!(tbl.quartermasters, [6]);
        assert!(!tbl.members[1].is_party_leader);

        let mut list = vec![0u8; 60];
        list[16] = 0b1_0000;
        let (_, extra) = PartyAttrs::decode_group_list(&list).unwrap();
        assert!(extra.is_quartermaster);
        assert!(!extra.is_party_leader && !extra.is_level_sync);
        assert!(!extra.is_alliance_quartermaster);
    }

    #[test]
    fn group_tbl_and_group_list_read_the_alliance_quartermaster_bit() {
        let mut body = vec![0u8; 4 + 12];
        body[4..16].copy_from_slice(&entry(6, 2, 0b10_0000, 1));
        let tbl = GroupTbl::decode(&body).unwrap();
        assert_eq!(tbl.alliance_quartermasters, [6]);
        assert!(tbl.quartermasters.is_empty());

        let mut list = vec![0u8; 60];
        list[16] = 0b10_0000;
        let (_, extra) = PartyAttrs::decode_group_list(&list).unwrap();
        assert!(extra.is_alliance_quartermaster && !extra.is_quartermaster);
    }

    #[test]
    fn group_tbl_alliance_kind_and_truncated() {
        let mut body = vec![0u8; 4 + 12];
        // PartyKind::Alliance == 5 (vendor/server/src/map/enums/party_kind.h) — the
        // old test pinned 2, a value LSB never sends.
        body[0] = 5;
        body[4..16].copy_from_slice(&entry(5, 1, 0b1000, 1));
        let tbl = GroupTbl::decode(&body).unwrap();
        assert_eq!(tbl.kind, GroupKind::Alliance);
        assert!(tbl.members[0].is_alliance_leader);

        assert!(matches!(
            GroupTbl::decode(&[0, 0, 0]),
            Err(DecodeError::Truncated(4, 3))
        ));
    }
}

#[cfg(test)]
mod group_check_id_tests {
    use super::*;

    /// Body of the reference capture `e1 04 50 37 0f 00 00 00` after its header.
    #[test]
    fn group_check_id_reads_the_party_id() {
        let decoded = GroupCheckId::decode(&[0x0f, 0, 0, 0]).unwrap();
        assert_eq!(decoded.group_id, 15);
        assert!(GroupCheckId::decode(&[0x0f, 0]).is_err());
    }
}

#[cfg(test)]
mod poll_tests {
    use super::*;

    fn name15(name: &str) -> Vec<u8> {
        let mut v = name.as_bytes().to_vec();
        v.resize(15, 0);
        v
    }

    /// Body of the w01 capture: header `78 20 e4 00`, then these bytes.
    #[test]
    fn poll_start_reads_proposer_and_text() {
        let mut body = vec![0x0d, 0, 0, 0, 0, 0x02, 0, 0, 0x00, 0x04];
        body.extend(name15("Surveythrr"));
        body.push(5);
        body.extend(b"[Pick one]\n1:Red\n2:Blue\n3:Green\0\0\0");
        let start = PollStart::decode(&body).unwrap();
        assert_eq!(start.proposer_id, 13);
        assert_eq!(start.proposer_index, 0x0400);
        assert_eq!(start.proposer, "Surveythrr");
        assert_eq!(start.text, "[Pick one]\n1:Red\n2:Blue\n3:Green");
        assert!(PollStart::decode(&body[..20]).is_err());
    }

    #[test]
    fn bare_poll_start_has_no_text() {
        let mut body = vec![0x0d, 0, 0, 0, 0, 0x02, 0, 0, 0x00, 0x04];
        body.extend(name15("Surveythrr"));
        body.extend([5, 0, 0]);
        assert_eq!(PollStart::decode(&body).unwrap().text, "");
    }

    fn results_body(phase: u8, text: &str) -> Vec<u8> {
        let mut body = vec![0, 0x02, 0, 0, 0, 0, 1, 0, 1, 0];
        body.resize(22, 0);
        body.extend([5, phase, 4]);
        body.extend(name15("Surveythrr"));
        body.extend(text.as_bytes());
        body.resize(body.len().div_ceil(4) * 4 + 4, 0);
        body
    }

    /// The w03 current-results capture: counts 1 and 1 for choices 1 and 2.
    #[test]
    fn poll_results_read_counts_and_phase() {
        let current = PollResults::decode(&results_body(0, "")).unwrap();
        assert_eq!(current.phase, PollPhase::Current);
        assert_eq!(current.counts, [0, 1, 1, 0, 0, 0, 0, 0, 0]);
        assert_eq!(current.choices_plus_one, 4);
        assert_eq!(current.proposer, "Surveythrr");
        assert_eq!(current.text, "");
    }

    #[test]
    fn final_poll_results_carry_the_server_text() {
        let text = "[Pick one]\n1[1]:Red\n2[1]:Blue\n3[0]:Green";
        let done = PollResults::decode(&results_body(2, text)).unwrap();
        assert_eq!(done.phase, PollPhase::Final);
        assert_eq!(done.text, text);
        assert!(PollResults::decode(&[0; 30]).is_err());
    }
}

#[cfg(test)]
mod party_request_tests {
    use super::PartyRequestReceived;

    #[test]
    fn decodes_the_captured_request() {
        let mut body = vec![0u8; 28];
        body[0] = 7;
        body[4..8].copy_from_slice(&0x0401_u32.to_le_bytes());
        body[8..18].copy_from_slice(b"Shadecheck");
        body[24] = 7;
        let request = PartyRequestReceived::decode(&body).expect("body");
        assert_eq!(request.status, PartyRequestReceived::STATUS_REQUESTING);
        assert_eq!(request.sender_id, 7);
        assert_eq!(request.sender_index, 0x0401);
        assert_eq!(request.sender, "Shadecheck");
        assert!(PartyRequestReceived::decode(&body[..20]).is_err());
        body[7] = 1;
        let stopped = PartyRequestReceived::decode(&body).expect("body");
        assert_eq!(stopped.status, PartyRequestReceived::STATUS_STOPPED);
        assert_eq!(stopped.sender_index, 0x0401);
    }
}
