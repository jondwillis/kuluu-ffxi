use super::*;
use crate::s2c_layout::{grap_list, login};
use std::fmt;

#[derive(Debug, Clone, Copy)]
pub struct PosHead {
    pub unique_no: u32,

    pub act_index: u16,

    pub send_flag: u8,

    pub dir: u8,

    pub x: f32,

    pub z: f32,

    pub y: f32,

    /// POS block word 0x18. Bits 17..31 carry the head-look target (see `facetarget`); the low
    /// 13 bits are LSB's moving step counter: entity_update.cpp CEntityUpdatePacket::updateWith
    /// writes `ref<uint16>(0x18) = PEntity->loc.p.moving`, and pathfind.cpp CPathFind::StepTo
    /// advances it by 0x35 per step (0x28 on a speed change), mod 0x2000. Retail phases walk/run
    /// cycles off the delta between two POS updates.
    pub flags0: u32,

    pub speed: u8,

    pub speed_base: u8,

    pub hpp: u8,

    pub server_status: u8,
    pub flags1: u32,
    pub flags2: u32,
    pub flags3: u32,

    pub bt_target_id: u32,
}

impl PosHead {
    pub(crate) const SIZE: usize = 40;

    /// `HpMax` in GP_SERV_POS_HEAD
    /// (vendor/server/src/map/packets/s2c/0x00a_login.h GP_SERV_POS_HEAD HpMax). The name is a
    /// misnomer: every carrier fills it from `PChar->GetHPP()`, a percentage.
    pub const HPP_OFFSET: usize = 26;

    pub(crate) const SIZE_WITH_BT_TARGET: usize = 44;

    /// Bit of [`PosHead::flags2`] on a General CHAR_NPC update: battle and emote lines name the
    /// entity without an article. Packet byte 0x27 bit 5, copied by the 0x00E handler of the
    /// 2026-11-02 FFXiMain (VA 0x1009c3d1) and read by its message setup (VA 0x100c12c9).
    pub const PROPER_NAME: u32 = 1 << 29;

    /// Bit of [`PosHead::flags2`] on a General CHAR_PC or CHAR_NPC update: the name is a plural,
    /// so battle lines print the plural verb. Packet byte 0x27 bit 6
    /// (docs/charts/chat-text-control-codes-dropped.md).
    pub const PLURAL_NAME: u32 = 1 << 30;

    /// Our `flags0..flags3` are the header's `flags1..flags4`: the names are
    /// off by one, the offsets are not.
    const FLAGS0_OFFSET: usize = 20;
    /// `flags0_t.KingFlag`, bit 16 of the word
    /// (vendor/server/src/map/packets/entity_update.cpp flags0_t).
    const KING_FLAG_BYTE: usize = Self::FLAGS0_OFFSET + 2;
    const KING_FLAG_MASK: u8 = 0x01;

    /// Whether a `CHAR_NPC` body marks a King NPC, one of those a zone-in
    /// event waits for.
    pub fn char_npc_king_flag(body: &[u8]) -> bool {
        body.get(Self::KING_FLAG_BYTE)
            .is_some_and(|byte| byte & Self::KING_FLAG_MASK != 0)
    }

    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        if body.len() < Self::SIZE {
            return Err(DecodeError::Truncated(Self::SIZE, body.len()));
        }
        let bt_target_id = if body.len() >= Self::SIZE_WITH_BT_TARGET {
            u32::from_le_bytes(body[40..44].try_into().unwrap())
        } else {
            0
        };
        Ok(Self {
            unique_no: u32::from_le_bytes(body[0..4].try_into().unwrap()),
            act_index: u16::from_le_bytes(body[4..6].try_into().unwrap()),
            send_flag: body[6],
            dir: body[7],
            x: f32::from_le_bytes(body[8..12].try_into().unwrap()),
            z: f32::from_le_bytes(body[12..16].try_into().unwrap()),
            y: f32::from_le_bytes(body[16..20].try_into().unwrap()),
            flags0: u32::from_le_bytes(
                body[Self::FLAGS0_OFFSET..Self::FLAGS0_OFFSET + 4]
                    .try_into()
                    .unwrap(),
            ),
            speed: body[24],
            speed_base: body[25],
            hpp: body[Self::HPP_OFFSET],
            server_status: body[27],
            flags1: u32::from_le_bytes(body[28..32].try_into().unwrap()),
            flags2: u32::from_le_bytes(body[32..36].try_into().unwrap()),
            flags3: u32::from_le_bytes(body[36..40].try_into().unwrap()),
            bt_target_id,
        })
    }

    /// BallistaInfo of a non-despawn CHAR_PC packet, carried outside the send-flag blocks. A
    /// short packet supplies no update.
    pub fn ballista_info(body: &[u8]) -> Option<u8> {
        body.get(Self::BALLISTA_INFO_OFFSET).copied()
    }

    const BALLISTA_INFO_OFFSET: usize = 0x2E;

    /// The Costume model id of a non-despawn CHAR_PC packet, including position-only updates.
    /// Zero clears it; a short packet supplies no update. The look block does not change under a
    /// costume (docs/costume-packet-fields-paired-implement-084c-w108-20261224.json).
    pub fn pc_costume_id(body: &[u8]) -> Option<u16> {
        let bytes = body.get(Self::COSTUME_ID_OFFSET..Self::COSTUME_ID_OFFSET + 2)?;
        Some(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    const COSTUME_ID_OFFSET: usize = 0x2C;

    const FLAGS1_OFFSET: usize = 0x1C;
    const CHOCOBO_INDEX_SHIFT: u32 = 5;
    const CHOCOBO_INDEX_MASK: u32 = 0x7;
    const CUSTOM_PROPERTIES_OFFSET: usize = 0x30;

    /// The chocobo words of a CHAR_PC: `Flags1.ChocoboIndex` and the two custom property words
    /// (vendor/server/src/map/packets/char_update.cpp `GP_SERV_CHAR_PC`). Only meaningful on an
    /// update with the General block. `None` when the packet stops short of them.
    pub fn pc_chocobo_words(body: &[u8]) -> Option<ChocoboWords> {
        let flags1 = body.get(Self::FLAGS1_OFFSET..Self::FLAGS1_OFFSET + 4)?;
        let flags1 = u32::from_le_bytes(flags1.try_into().ok()?);
        Some(ChocoboWords {
            index: ((flags1 >> Self::CHOCOBO_INDEX_SHIFT) & Self::CHOCOBO_INDEX_MASK) as u8,
            properties: chocobo_properties(body, Self::CUSTOM_PROPERTIES_OFFSET)?,
        })
    }

    /// The Gate Breach bit of the General block (packet byte 0x27 bit 0), which the reference
    /// copies into the actor (docs/ballista-brenner-match-research-20261202.md section 2.3).
    pub fn gate_breach(&self) -> bool {
        bit(self.flags2, flags2::GATE_BREACH)
    }

    /// The bit behind [`CharFlags::no_ground_shadow`]. The own character takes it from the head
    /// of s2c 0x00A. s2c 0x037 is not read for it: LSB's layout of that packet has no such field.
    pub fn no_ground_shadow(&self) -> bool {
        bit(self.flags2, flags2::NO_GROUND_SHADOW)
    }

    /// The pet index in a non-despawn CHAR_PC packet, including position-only updates.
    /// Zero clears ownership; a short packet supplies no update.
    /// See `docs/pet-target-owner-observations.json` for the captured wire contract.
    pub fn pc_pet_index(body: &[u8]) -> Option<u16> {
        let bytes = body.get(0x38..0x3a)?;
        Some(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    // Head-look target = the targid the entity has selected, packed into Flags0
    // bits 17..31. Both 0x0D (char_update.cpp `Flags0.facetarget = m_TargID`) and
    // 0x0E (entity_update.cpp `ref<uint16>(0x1A) = m_TargID << 1`) write it here.
    // Distinct from bt_target_id (the combat-claim UniqueNo).
    const FACETARGET_SHIFT: u32 = 17;
    const FACETARGET_MASK: u32 = 0x7FFF;

    pub fn facetarget(&self) -> u16 {
        ((self.flags0 >> Self::FACETARGET_SHIFT) & Self::FACETARGET_MASK) as u16
    }

    // `Flags0.MovTime`: the low 13 bits of the POS block's moving u16. LSB writes
    // `ref<uint16>(0x18) = PEntity->loc.p.moving` (vendor/server/src/map/packets/
    // entity_update.cpp CEntityUpdatePacket::updateWith), and the pathfinder advances that
    // counter by a fixed amount per step (a different one on a speed change), wrapping at
    // the 13-bit width (vendor/server/src/map/ai/helpers/pathfind/pathfind.cpp StepTo). So the delta
    // between two POS updates counts server steps since the last one. XiPackets
    // world/server/0x000E UpdateMoveTime reads the same 13 bits; retail
    // phases walk/run cycles off it so foot timing matches, instead of re-deriving a phase
    // from position deltas.
    const MOV_TIME_MASK: u32 = 0x1FFF;

    pub fn mov_time(&self) -> u16 {
        (self.flags0 & Self::MOV_TIME_MASK) as u16
    }

    /// Flags0 bit 15, above the MovTime counter. In a 0x00E position update it makes the
    /// reference skip its collision-floor snap and draw the entity at its server height.
    /// See `docs/remote-actor-grounding-observations.md`.
    const KEEPS_SERVER_HEIGHT: u32 = 0x8000;

    pub fn keeps_server_height(&self) -> bool {
        self.flags0 & Self::KEEPS_SERVER_HEIGHT != 0
    }

    // `Flags6.MountIndex` — the MOUNTTYPE this character last mounted. LSB's own
    // comment warns it stays set after dismounting
    // (vendor/server/src/map/packets/char_update.cpp,
    // CCharUpdatePacket::updateWith), so it is only
    // meaningful once `server_status` says the character is mounted. Flags6 sits
    // past `PosHead`, inside the `SendFlg.General` block, so a position-only
    // update does not carry it.
    const FLAGS6_OFFSET: usize = 64;
    const MOUNT_INDEX_SHIFT: u32 = 4;
    const MOUNT_INDEX_MASK: u32 = 0xFF;

    /// The `MOUNTTYPE` in a 0x0D `CHAR_PC`, or `None` when the packet stops short
    /// of `Flags6`. `MOUNT_CHOCOBO` is 0, which is also the not-mounted value.
    pub fn mount_index(body: &[u8]) -> Option<u8> {
        let b = body.get(Self::FLAGS6_OFFSET..Self::FLAGS6_OFFSET + 4)?;
        let flags6 = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        Some(((flags6 >> Self::MOUNT_INDEX_SHIFT) & Self::MOUNT_INDEX_MASK) as u8)
    }

    // `GP_SERV_CHAR_PC.MonstrosityFlags` — the int16 at body offset 0x3A, past
    // `PosHead`, inside the Model block. research/XIClient/src/XIClient/include/Game/Net/Packets/s2c/0x00D.h pins it:
    // `static_assert(offsetof(GP_SERV_CHAR_PC, field_3E) == 0x3A)` with PosHead at
    // 0x00 (our body start), so this is a direct body offset like FLAGS6_OFFSET.
    const MONSTROSITY_FLAGS_OFFSET: usize = 0x3A;
    const MONSTROSITY_NAME_WORDS_OFFSET: usize = 0x3C;

    /// `MonstrosityFlags` and the two Naming word indices of a 0x0D `CHAR_PC`. LSB fills them
    /// under `SendFlg.Model` (vendor/server/src/map/packets/char_update.cpp
    /// `CCharUpdatePacket::updateWith`): the word is `0x8000 | Species` when the character is a
    /// monstrosity, else 0. The reference reads them under `SendFlg.General`, so the caller
    /// gates on that block (docs/monstrosity-remote-plate-name-source-implement-084c-w576-20261225.json).
    ///
    /// Returns `None` when the packet stops short of the word. A packet that stops short of the
    /// Naming words names no words.
    pub fn monstrosity(body: &[u8]) -> Option<MonstrosityPlate> {
        let b = body.get(Self::MONSTROSITY_FLAGS_OFFSET..Self::MONSTROSITY_FLAGS_OFFSET + 2)?;
        let name_words = body
            .get(Self::MONSTROSITY_NAME_WORDS_OFFSET..Self::MONSTROSITY_NAME_WORDS_OFFSET + 2)
            .map_or([0; 2], |w| [w[0], w[1]]);
        Some(MonstrosityPlate {
            word: u16::from_le_bytes([b[0], b[1]]),
            name_words,
        })
    }

    // `GP_SERV_CHAR_PC.Flags4` — the u8 at body offset 0x2F, past `PosHead`. Unlike
    // Flags1..3 it is written by LSB outside every SendFlg block: "Fields that are
    // always checked if this isnt a despawn packet"
    // (vendor/server/src/map/packets/char_update.cpp `CCharUpdatePacket::updateWith`),
    // and the minimum non-despawn size already covers it. Retail reads it
    // unconditionally too — research/XIClient/src/XIClient/include/Game/Net/Packets/s2c/0x00D.h pins the byte:
    // `static_assert(offsetof(GP_SERV_CHAR_PC, Field33Flags) == 0x2F)` with PosHead at
    // 0x00 (our body start). PC-only: in a 0x0E CHAR_NPC that offset is inside the
    // SubKind/Status word (vendor/server/src/map/packets/entity_update.cpp
    // `GP_SERV_CHAR_NPC`), so callers must gate on the opcode.
    const FLAGS4_OFFSET: usize = 0x2F;

    /// The job-master display bit of a 0x0D `CHAR_PC`'s `Flags4.JobMasterFlag`
    /// (bit 6). LSB sets it from `getMod(Mod::SUPERIOR_LEVEL) == 5 &&
    /// m_jobMasterDisplay` — the /mastery-display toggle, persisted per character
    /// (vendor/server/src/map/packets/c2s/0x11b_mastery_display.cpp).
    ///
    /// Retail's nameplate star is keyed off `Flags3.LfgMasterFlag`
    /// (`AUDIT_140.BIT_3`, research/XIClient/src/XIClient/source/World/Actor/ActorTelemetry.cpp
    /// `GetPrimaryActorNameMarker`), which LSB hardcodes to 0 in char_update — so on
    /// this server the star only ever comes from this bit. The same byte's bits 2-5
    /// are the campaign special-marker index (retail `AUDIT_13C.BIT_2..5`,
    /// `GetSpecialActorNameMarker`), which LSB never sets and whose glyphs (0xC8-0xCB)
    /// do not exist in the NA `fontshp` group, so they are not decoded.
    pub fn flags4_job_master(body: &[u8]) -> Option<bool> {
        Some(body.get(Self::FLAGS4_OFFSET)? & (1 << flags4::JOB_MASTER as u8) != 0)
    }

    pub fn decode_char_npc(body: &[u8]) -> Result<(Self, u32), DecodeError> {
        let head = Self::decode(body)?;
        Ok((head, head.bt_target_id))
    }

    pub(crate) const UPDATE_DESPAWN: u8 = 0x20;

    pub fn is_entity_despawn(opcode: u16, body: &[u8]) -> bool {
        use crate::map::s2c;
        (opcode == s2c::CHAR_PC || opcode == s2c::CHAR_NPC)
            && body
                .get(6)
                .copied()
                .is_some_and(|mask| mask & Self::UPDATE_DESPAWN != 0)
    }

    /// Whether a 0x00E `CHAR_NPC` update may bring an actor the client does not hold into being.
    /// It must carry position, status and General, plus the look block for the equipped look
    /// kinds 1 and 7. A lesser update creates nothing: the reference asks for the actor with c2s
    /// 0x016 instead (docs/despawn-partial-update-paired-observations-20261226.md).
    pub fn creates_char_npc(body: &[u8]) -> bool {
        const FULL: u8 = 0x07;
        const FULL_WITH_LOOK: u8 = FULL | PosHead::SEND_LOOK;
        let Some(&send_flag) = body.get(6) else {
            return false;
        };
        let look_kind = body
            .get(Self::NPC_LOOK_KIND_OFFSET..Self::NPC_LOOK_KIND_OFFSET + 2)
            .map_or(0, |s| u16::from_le_bytes([s[0], s[1]]) & 7);
        let required = if matches!(look_kind, 1 | 7) {
            FULL_WITH_LOOK
        } else {
            FULL
        };
        send_flag & required == required
    }

    /// Whether a 0x00D `CHAR_PC` update may bring a player the client does not hold into being.
    /// One packet must carry the position, claim, general, name and look bits; a lesser one
    /// stores nothing (docs/charts/world-render-remote-player-appear.md#remote-player-appear).
    pub fn creates_char_pc(send_flag: u8) -> bool {
        const FULL: u8 = 0x1F;
        send_flag & FULL == FULL
    }

    /// Whether a 0x00E update's look bytes are meant to be read: it flags the look block, or it
    /// is a full update. A position or status update on its own leaves them stale or zero.
    pub fn marks_char_npc_look(send_flag: u8) -> bool {
        const FULL: u8 = 0x07;
        send_flag & PosHead::SEND_LOOK != 0 || send_flag & FULL == FULL
    }

    /// The radius byte of a CHAR_PC General block, in tenths of a yalm (packet byte 0x43,
    /// vendor/server/src/map/packets/char_update.cpp `ModelHitboxSize`).
    pub fn pc_model_radius(body: &[u8]) -> Option<u8> {
        body.get(Self::PC_MODEL_RADIUS_OFFSET).copied()
    }

    /// The radius byte of a CHAR_NPC General block, in tenths of a yalm (packet byte 0x25,
    /// vendor/server/src/map/packets/entity_update.cpp `Flags2.g`).
    pub fn npc_model_radius(body: &[u8]) -> Option<u8> {
        body.get(Self::NPC_MODEL_RADIUS_OFFSET).copied()
    }

    const PC_MODEL_RADIUS_OFFSET: usize = 0x43 - 4;
    const NPC_MODEL_RADIUS_OFFSET: usize = 0x25 - 4;

    /// `sendflags_t.Model`, the look block follows.
    const SEND_LOOK: u8 = 0x10;
    /// `sendflags_t.Name` — `UPDATE_NAME`, the ordinary "a name follows" bit
    /// (vendor/server/src/map/entities/base_entity.h UPDATETYPE UPDATE_NAME).
    const SEND_NAME: u8 = 0x08;
    /// `sendflags_t.Name2` (entity_update.cpp). Set on every equipped-model
    /// spawn, which is why it alone does not imply a name is present.
    const SEND_NAME2: u8 = 0x40;

    /// Body offsets of the 0x00E header and name block (packet offset minus the
    /// 4-byte sub-packet header).
    const NPC_ACT_INDEX_OFFSET: usize = 0x08 - 4;
    const NPC_LOOK_KIND_OFFSET: usize = 0x30 - 4;
    const NPC_STANDARD_NAME_OFFSET: usize = 0x34 - 4;
    const NPC_RENAMED_NAME_OFFSET: usize = 0x35 - 4;
    const NPC_LONG_NAME_OFFSET: usize = 0x44 - 4;

    /// Rule D copies up to 24 bytes from the renamed slot; rules A..C copy at
    /// most the 15-byte `PacketNameLength` name
    /// (vendor/server/src/common/utils.h).
    const NPC_RENAMED_NAME_MAX: usize = 24;
    const NPC_PACKET_NAME_MAX: usize = 15;

    /// The end of the static `ActIndex` range: zone actors sit below it
    /// (docs/npc-0x00e-name-selection-research-20261204-w12.json).
    pub const STATIC_ACT_INDEX_END: u16 = 0x400;
    /// The dynamic `ActIndex` range that the 0x00E gate accepts
    /// (docs/npc-0x00e-name-selection-research-20261204-w12.json).
    pub const DYNAMIC_ACT_INDEXES: core::ops::RangeInclusive<u16> = 0x700..=0x8FF;

    /// Whether the reference accepts a 0x00E `CHAR_NPC` update at all.
    /// It ignores `SendFlg` 0 and every `ActIndex` outside the static range
    /// below [`Self::STATIC_ACT_INDEX_END`] and [`Self::DYNAMIC_ACT_INDEXES`].
    pub fn accepts_char_npc(act_index: u16, send_flag: u8) -> bool {
        send_flag != 0
            && (act_index < Self::STATIC_ACT_INDEX_END
                || Self::DYNAMIC_ACT_INDEXES.contains(&act_index))
    }

    /// Extracts the packet name of a 0x00E `CHAR_NPC` under reference rules
    /// A..D (docs/npc-0x00e-name-selection-research-20261204-w12.json).
    /// `None` means no packet name applies: static actors (ActIndex below
    /// 0x400) then take the zone NPC-list name or `NPC` (rule E), and dynamic
    /// actors keep their previous name (rule F). Both are resolved by the
    /// session, which owns the DAT and the name cache.
    pub fn try_extract_name(opcode: u16, body: &[u8]) -> Option<String> {
        use crate::map::s2c;

        let &send_flag = body.get(6)?;
        if opcode == s2c::CHAR_PC {
            const NAME_START: usize = 0x56;
            if send_flag & Self::SEND_NAME == 0 {
                return None;
            }
            return body.get(NAME_START..).and_then(read_name_slot);
        }
        if opcode != s2c::CHAR_NPC {
            return None;
        }

        let act_index = u16::from_le_bytes([
            *body.get(Self::NPC_ACT_INDEX_OFFSET)?,
            *body.get(Self::NPC_ACT_INDEX_OFFSET + 1)?,
        ]);
        if !Self::accepts_char_npc(act_index, send_flag) {
            return None;
        }
        let look_kind = u16::from_le_bytes([
            *body.get(Self::NPC_LOOK_KIND_OFFSET)?,
            *body.get(Self::NPC_LOOK_KIND_OFFSET + 1)?,
        ]) & 7;
        let dynamic = act_index >= *Self::DYNAMIC_ACT_INDEXES.start();

        // A: a dynamic spawn or rename of look kinds 0, 1, 5, 6, 7 carries its
        // name at 0x34.
        if dynamic && matches!(look_kind, 0 | 1 | 5 | 6 | 7) && send_flag & Self::SEND_NAME != 0 {
            return read_npc_name(
                body,
                Self::NPC_STANDARD_NAME_OFFSET,
                Self::NPC_PACKET_NAME_MAX,
            );
        }
        // B: a dynamic equipped spawn puts its name after the look block at 0x44.
        // The 0x18 marker is not required
        // (docs/lock-bundle-ak76-0x00e-long-name-paired-observations-20261204-w48.json).
        if dynamic && look_kind == 1 && send_flag & Self::SEND_NAME2 != 0 {
            return read_npc_name(body, Self::NPC_LONG_NAME_OFFSET, Self::NPC_PACKET_NAME_MAX);
        }
        // C: a static equipped update uses the same 0x44 field when it starts with
        // a printable byte.
        if !dynamic
            && look_kind == 1
            && send_flag & Self::SEND_NAME2 != 0
            && body
                .get(Self::NPC_LONG_NAME_OFFSET)
                .is_some_and(|&b| b > 0x20)
        {
            return read_npc_name(body, Self::NPC_LONG_NAME_OFFSET, Self::NPC_PACKET_NAME_MAX);
        }
        // D: a static rename marks byte 0x34 with 0x01 and puts the text at 0x35.
        if !dynamic
            && send_flag & Self::SEND_NAME != 0
            && body.get(Self::NPC_STANDARD_NAME_OFFSET) == Some(&0x01)
            && body
                .get(Self::NPC_RENAMED_NAME_OFFSET)
                .is_some_and(|&b| b > 0x20)
        {
            return read_npc_name(
                body,
                Self::NPC_RENAMED_NAME_OFFSET,
                Self::NPC_RENAMED_NAME_MAX,
            );
        }
        None
    }
}

/// Reads a bounded packet name field: up to `max` bytes, stopping at NUL and
/// at the packet end. An empty field yields `Some("")`; non-printable bytes
/// yield `None`.
fn read_npc_name(body: &[u8], start: usize, max: usize) -> Option<String> {
    let slot = body.get(start..)?;
    let slot = &slot[..slot.len().min(max)];
    let end = slot.iter().position(|&b| b == 0).unwrap_or(slot.len());
    let bytes = &slot[..end];
    if !bytes.iter().all(|&b| (0x20..=0x7E).contains(&b)) {
        return None;
    }
    Some(String::from_utf8_lossy(bytes).into_owned())
}

/// What a 0x0D `CHAR_PC` General block says about a monipulator.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MonstrosityPlate {
    /// `MonstrosityFlags`; 0 is a character that is not a monstrosity.
    pub word: u16,
    /// The two Naming word indices; 0 is no word.
    pub name_words: [u8; 2],
}

impl MonstrosityPlate {
    const SPECIES_BASE: u16 = 0x8000;

    /// Whether the nameplate takes the monster icon.
    pub fn is_monstrosity(self) -> bool {
        self.word != 0
    }

    /// The species whose record names the plate.
    pub fn species(self) -> Option<u16> {
        self.word.checked_sub(Self::SPECIES_BASE)
    }
}

/// The `Flags1`/`Flags2`/`Flags3` bitfields shared by `CHAR_PC` (0x0D) and
/// `CHAR_NPC` (0x0E), named per
/// `vendor/server/src/map/packets/char_update.cpp` (`flags1_t`, `flags2_t`,
/// `flags3_t`); `entity_update.cpp` declares the same three layouts for 0x0E. Only meaningful when the packet's General send-flag bit
/// (0x04) is set — the server refreshes the words in that block alone.
///
/// Drives the retail nameplate: colour selection
/// (research/XIClient/src/XIClient/source/World/Actor/ActorTelemetry.cpp `NameColorSet`) and the icon
/// markers prefixed to the name
/// (research/XIClient/src/XIClient/source/World/Actor/ActorTelemetry.cpp `GetPrimaryActorNameMarker`).
/// `untargetable` is the targetability authority, not a nameplate concern.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CharFlags {
    pub monster: bool,
    pub lfg: bool,
    pub anonymous: bool,
    /// `Flags1.YellFlag` on a CHAR_PC. On a CHAR_NPC the same bit is m_flags `CALL_FOR_HELP` (0x20),
    /// set after the claimer used Call for Help (docs/help-call-for-help-observations-20261214.md).
    pub yell: bool,
    pub away: bool,
    pub play_online: bool,
    pub linkshell: bool,
    pub linkdead: bool,
    pub gm_level: u8,
    pub bazaar: bool,

    /// `Flags1.GraphSize` (bits 9-10): LSB writes `PEntity->modelSize` here for
    /// NPC/MOB and `PChar->look.size` for PCs
    /// (vendor/server/src/map/packets/entity_update.cpp
    /// `CEntityUpdatePacket::updateWith`, char_update.cpp
    /// `CCharUpdatePacket::updateWith`), clamped to 0..=3 by
    /// `lua_baseentity.cpp CLuaBaseEntity::setModelSize`. It is not a
    /// multiplier: retail indexes the model's four authored CIB scales with it
    /// (research/XIClient/src/XIClient/source/World/Actor/SkeletalMeshActor.cpp
    /// `SkeletalMeshActor::GetCibScaleIndex`), so the same value means
    /// different sizes on different models.
    pub graph_size: u8,
    /// Selects the authored NPC motion family for ordinary equipped actors.
    pub npc_motion: bool,
    /// The record authors model variant 2 (`docs/model-variant-two-motion-names-static-implement-d433-w162-20261226.json`).
    pub motion_variant_two: bool,

    /// `Flags2.r/g/b`: the equipped linkshell's pearl colour, already expanded
    /// from the 4-bit Exdata channel by the server as `(c << 4) + 15`
    /// (`CCharUpdatePacket::updateWith`). Meaningless unless `linkshell` is set.
    pub linkshell_color: [u8; 3],

    /// `Flags2.ShadowFlag` (bit 25, packet byte 0x27 mask 0x02): the actor casts no ground
    /// shadow while it is set. The Western Adoulin Waypoint carries it
    /// (docs/ripple-shadow-river-reference-readings-implement-c399-w70-20261224.json).
    pub no_ground_shadow: bool,
    pub charm: bool,
    pub gm_icon: bool,
    pub auto_party: bool,
    pub trust: bool,
    pub lfg_master: bool,
    pub pet: bool,

    /// `Flags3.BallistaTeam`: LSB writes `PChar->allegiance` here
    /// (`CCharUpdatePacket::updateWith`, `CEntityUpdatePacket::updateWith`).
    /// ALLEGIANCE_TYPE, so 0 =
    /// MOB, 1 = PLAYER, 2..6 = the nation/team values that select the ballista
    /// name colours and markers.
    pub allegiance: u8,

    pub new_character: bool,
    pub mentor: bool,

    /// BallistaInfo (0x0D body 0x2E, 0x037 body 0x35), 0 for none. It selects the team colour
    /// and glyph ahead of `allegiance` (docs/conflict-nameplate-colour-research-20261202.md F3).
    /// It rides outside the General block, so the session folds it in, not this word decode.
    pub ballista_info: u8,
    /// The u32 an s2c 0x067 or 0x068 type-2 record writes for this actor (body 0x10), 0 for
    /// none (same spec; its meaning is open).
    pub team_word: u32,
    /// Level Sync on this actor, from the s2c 0x067 type-2 record. It rides outside the
    /// General block, so the session folds it in.
    pub level_sync: bool,

    /// `Flags4.JobMasterFlag` (bit 6 of the u8 at body offset 0x2F): LSB's
    /// job-master display toggle — `SUPERIOR_LEVEL == 5 && m_jobMasterDisplay`
    /// (vendor/server/src/map/packets/char_update.cpp CCharUpdatePacket::updateWith). Written on every
    /// non-despawn 0x0D, outside all SendFlg blocks. Drives the same nameplate
    /// star as `lfg_master` (retail keys it off `Flags3.LfgMasterFlag`, which LSB
    /// hardcodes to 0 — see [`PosHead::flags4_job_master`]).
    pub job_master_display: bool,

    /// `Flags1.InvisFlag` (bit 29): the server's player-invisibility bit — set
    /// for PCs only, when a GM hides themselves or an EFFECTFLAG_INVISIBLE
    /// status effect is active. Retail keeps such players targetable but draws
    /// nothing: no model, no nameplate.
    pub invis: bool,

    /// `Flags1.TargetOffFlag` (bit 19): the server's untargetable bit. For
    /// NPC/MOB/PET/TRUST that word carries `m_flags` — LSB writes it at
    /// `ref<uint32>(0x21)` under UPDATE_HP, so ENTITYFLAGS
    /// `FLAG_UNTARGETABLE = 0x800` (vendor/server/data/enums/entity_flags.yaml)
    /// lands exactly on this bit; for CHAR_PC it is char_update's explicit
    /// "Untargetable player" field. vendor/server/src/map/packets/
    /// entity_update.cpp `flags1_t`, char_update.cpp CCharUpdatePacket::updateWith.
    pub untargetable: bool,

    /// `Flags3` bit 2: the entity arrives with its special spawn effect. LSB sets it in the
    /// first spawn packet of a pet or trust (`spawnAnimation == Special`,
    /// vendor/server/src/map/packets/entity_update.cpp). The reference then builds the model
    /// transparent and runs its `spop` routine (docs/avatar-summon-arrival-spec-20261221.md).
    pub special_spawn: bool,

    /// `Flags1` bit 30 of a CHAR_NPC: the actor turns without its turn routine (`@tl0`, `@tr0`).
    /// Zon-Fobun carries it (docs/npc-arrival-placement-implement-b978-w30-20261222.json).
    pub no_turn_routine: bool,

    /// The away sub-value of a CHAR_NPC, `Flags3` bits 16..18: 5, 6 and 7 pick the away glyph
    /// (docs/lock-ak76-survey-67d9-p64-20261205.json). Meaningless on a CHAR_PC.
    pub npc_away_sub: u8,
}

impl CharFlags {
    /// `flags4` is the decoded `Flags4.JobMasterFlag` bit — `None` when the packet
    /// stops short of body offset 0x2F or the caller is not on a CHAR_PC (the byte
    /// means something else in a 0x0E), which reads as "not set"
    /// (vendor/server/src/map/packets/char_update.cpp `flags4_t`).
    pub fn from_pos_head(head: &PosHead, flags4_job_master: Option<bool>) -> Self {
        let (f1, f2, f3) = (head.flags1, head.flags2, head.flags3);
        Self {
            monster: bit(f1, flags1::MONSTER),
            lfg: bit(f1, flags1::LFG),
            anonymous: bit(f1, flags1::ANONYMOUS),
            yell: bit(f1, flags1::YELL),
            away: bit(f1, flags1::AWAY),
            play_online: bit(f1, flags1::PLAY_ONLINE),
            linkshell: bit(f1, flags1::LINKSHELL),
            linkdead: bit(f1, flags1::LINKDEAD),
            gm_level: field(f1, flags1::GM_LEVEL, flags1::GM_LEVEL_BITS) as u8,
            graph_size: field(f1, flags1::GRAPH_SIZE, flags1::GRAPH_SIZE_BITS) as u8,
            npc_motion: !bit(f1, flags1::MONSTER) && !bit(f3, 26) && field(f3, 16, 2) == 1,
            motion_variant_two: !bit(f1, flags1::MONSTER) && !bit(f3, 26) && field(f3, 16, 2) == 2,
            bazaar: bit(f1, flags1::BAZAAR),
            linkshell_color: [
                field(f2, flags2::LS_R, flags2::CHANNEL_BITS) as u8,
                field(f2, flags2::LS_G, flags2::CHANNEL_BITS) as u8,
                field(f2, flags2::LS_B, flags2::CHANNEL_BITS) as u8,
            ],
            no_ground_shadow: head.no_ground_shadow(),
            charm: bit(f2, flags2::CHARM),
            gm_icon: bit(f2, flags2::GM_ICON),
            auto_party: bit(f2, flags2::AUTO_PARTY),
            trust: bit(f3, flags3::TRUST),
            lfg_master: bit(f3, flags3::LFG_MASTER),
            pet: bit(f3, flags3::PET),
            allegiance: field(f3, flags3::BALLISTA_TEAM, flags3::BALLISTA_TEAM_BITS) as u8,
            new_character: bit(f3, flags3::NEW_CHARACTER),
            mentor: bit(f3, flags3::MENTOR),
            ballista_info: 0,
            team_word: 0,
            level_sync: false,
            job_master_display: flags4_job_master.unwrap_or(false),
            invis: bit(f1, flags1::INVIS),
            untargetable: bit(f1, flags1::TARGET_OFF),
            special_spawn: bit(f3, flags3::SPECIAL_SPAWN),
            no_turn_routine: bit(f1, flags1::NO_TURN_ROUTINE),
            npc_away_sub: field(f3, flags3::NPC_AWAY_SUB, flags3::NPC_AWAY_SUB_BITS) as u8,
        }
    }
}

fn bit(word: u32, shift: u32) -> bool {
    word >> shift & 1 != 0
}

fn field(word: u32, shift: u32, width: u32) -> u32 {
    word >> shift & ((1 << width) - 1)
}

// vendor/server/src/map/packets/char_update.cpp `flags1_t`
mod flags1 {
    pub const MONSTER: u32 = 0;
    pub const LFG: u32 = 11;
    pub const ANONYMOUS: u32 = 12;
    pub const YELL: u32 = 13;
    pub const AWAY: u32 = 14;
    pub const PLAY_ONLINE: u32 = 16;
    pub const LINKSHELL: u32 = 17;
    pub const LINKDEAD: u32 = 18;
    pub const GM_LEVEL: u32 = 24;
    pub const GM_LEVEL_BITS: u32 = 3;
    pub const GRAPH_SIZE: u32 = 9;
    pub const GRAPH_SIZE_BITS: u32 = 2;
    pub const BAZAAR: u32 = 31;
    pub const NO_TURN_ROUTINE: u32 = 30;
    /// `TargetOffFlag` — bit 19 in both char_update.cpp and entity_update.cpp
    /// `flags1_t`. For NPC/MOB this is where `m_flags & FLAG_UNTARGETABLE`
    /// (0x800) lands: LSB writes the u16 at upstream offset 0x21, i.e. bytes
    /// 1-2 of this word.
    pub const TARGET_OFF: u32 = 19;
    /// `InvisFlag` — bit 29 in char_update.cpp's `flags1_t`. LSB sets it for
    /// PCs only: `m_isGMHidden || HasStatusEffectByFlag(EFFECTFLAG_INVISIBLE)`
    /// (vendor/server/src/map/packets/char_update.cpp CCharUpdatePacket::updateWith, char_status.cpp CCharStatusPacket::CCharStatusPacket).
    /// entity_update declares the same bit but never writes it.
    pub const INVIS: u32 = 29;
}

// vendor/server/src/map/packets/char_update.cpp `flags2_t`
mod flags2 {
    pub const LS_R: u32 = 0;
    pub const LS_G: u32 = 8;
    /// On 0x0E CHAR_NPC General updates LSB overwrites this channel's high
    /// nibble with the confrontation gate id
    /// (vendor/server/src/map/packets/entity_update.cpp CEntityUpdatePacket::updateWith
    /// `Fenced content ID`); only 0x0D CHAR_PC carries a full linkshell colour.
    pub const LS_B: u32 = 16;
    pub const CHANNEL_BITS: u32 = 8;
    pub const GATE_BREACH: u32 = 24;
    pub const NO_GROUND_SHADOW: u32 = 25;
    pub const CHARM: u32 = 27;
    pub const GM_ICON: u32 = 28;
    pub const AUTO_PARTY: u32 = 31;
}

// vendor/server/src/map/packets/char_update.cpp `flags3_t`
mod flags3 {
    pub const TRUST: u32 = 0;
    pub const LFG_MASTER: u32 = 1;
    /// Packet byte 0x28 bit 0x04, the special spawn flag.
    pub const SPECIAL_SPAWN: u32 = 2;
    pub const PET: u32 = 6;
    pub const BALLISTA_TEAM: u32 = 8;
    pub const BALLISTA_TEAM_BITS: u32 = 8;
    pub const NEW_CHARACTER: u32 = 23;
    pub const MENTOR: u32 = 24;
    pub const NPC_AWAY_SUB: u32 = 16;
    pub const NPC_AWAY_SUB_BITS: u32 = 3;
}

// vendor/server/src/map/packets/char_update.cpp `flags4_t` — the byte at body
// offset 0x2F. Only JobMasterFlag (bit 6) is decoded; see
// [`PosHead::flags4_job_master`] for why the rest stays out.
mod flags4 {
    pub const JOB_MASTER: u32 = 6;
}

/// The FourCC a `MODEL_DOOR` entity carries in `CHAR_NPC` (0x0E) —
/// `GP_SERV_CHAR_NPC` `packet_data_2.DoorId`
/// (research/XIClient/src/XIClient/include/Game/Net/Packets/s2c/0x00E.h `CharNpcTypeFields`).
/// LSB fills it with the entity's `npc_list.name`
/// (vendor/server/src/map/packets/entity_update.cpp
/// `CEntityUpdatePacket::updateWith`, `case MODEL_DOOR`).
///
/// The same FourCC is the `BlockID` of the door's MMB placement group in the
/// zone MZB and names the zone-DAT directory holding its `open`/`clos`
/// Scheduler routines, so this — not the entity name, which only rides an
/// `UPDATE_NAME` packet — is the join from wire entity to geometry.
#[derive(Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct DoorId([u8; 4]);

impl DoorId {
    pub const LEN: usize = 4;

    /// `BlockID == 0` is the MZB "not in a FourCC group" sentinel that
    /// `MmbPlacement::in_underscore_at_group` (ffxi-dat) tests, and it is what
    /// LSB leaves in the field for a door entity with an empty name.
    const UNGROUPED: u32 = 0;

    pub fn new(bytes: [u8; Self::LEN]) -> Option<Self> {
        (u32::from_le_bytes(bytes) != Self::UNGROUPED).then_some(Self(bytes))
    }

    pub const fn bytes(self) -> [u8; Self::LEN] {
        self.0
    }

    /// The MZB `BlockID` form. Retail reads the FourCC as a little-endian
    /// `int32` and tests `(unsigned char)BlockID` for the group prefix
    /// (research/XIClient/src/XIClient/source/World/Zone/Terrain/ZoneLayoutData.cpp
    /// `InitUnderscoreAtStructs`), so this compares directly against
    /// `MmbPlacement::block_id`.
    pub const fn block_id(self) -> u32 {
        u32::from_le_bytes(self.0)
    }
}

impl fmt::Display for DoorId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0.escape_ascii())
    }
}

impl fmt::Debug for DoorId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "DoorId({self})")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum LookData {
    Standard {
        modelid: u16,
    },

    Equipped {
        face: u8,

        race: u8,
        head: u16,
        body: u16,
        hands: u16,
        legs: u16,
        feet: u16,
        main: u16,
        sub: u16,
        ranged: u16,
    },

    Door {
        size: u16,
        door_id: Option<DoorId>,
    },

    Transport {
        size: u16,
        #[serde(default)]
        model_id: Option<u32>,
        #[serde(default)]
        animation_start: Option<u32>,
        /// Seconds a lift spends between floors, elevators only
        /// (`getTransportNPCName` writes it at name+8).
        #[serde(default)]
        travel_secs: Option<u8>,
    },
    /// A separate appearance source whose composition is not yet qualified.
    Appearance {
        modelid: u16,
    },
    /// An appearance source whose authored initialization selects its base model.
    InitializedAppearance {
        modelid: u16,
    },
}

/// One word of a [`LookData::Equipped`] look, in the order that the event opcode 0xB6 writes them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum LookWord {
    Race,
    Face,
    Head,
    Body,
    Hands,
    Legs,
    Feet,
    Main,
    Sub,
    Ranged,
}

impl LookWord {
    /// The word that 0xB6 case `case` writes, for cases 1 to 0x0A.
    pub fn from_lookset_case(case: u8) -> Option<Self> {
        Some(match case {
            0x01 => Self::Race,
            0x02 => Self::Face,
            0x03 => Self::Head,
            0x04 => Self::Body,
            0x05 => Self::Hands,
            0x06 => Self::Legs,
            0x07 => Self::Feet,
            0x08 => Self::Main,
            0x09 => Self::Sub,
            0x0A => Self::Ranged,
            _ => return None,
        })
    }
}

impl LookData {
    /// This look with `word` replaced. `None` when the look has no equipment words.
    pub fn with_word(mut self, word: LookWord, value: u16) -> Option<Self> {
        let Self::Equipped {
            face,
            race,
            head,
            body,
            hands,
            legs,
            feet,
            main,
            sub,
            ranged,
        } = &mut self
        else {
            return None;
        };
        match word {
            LookWord::Race => *race = value as u8,
            LookWord::Face => *face = value as u8,
            LookWord::Head => *head = value,
            LookWord::Body => *body = value,
            LookWord::Hands => *hands = value,
            LookWord::Legs => *legs = value,
            LookWord::Feet => *feet = value,
            LookWord::Main => *main = value,
            LookWord::Sub => *sub = value,
            LookWord::Ranged => *ranged = value,
        }
        Some(self)
    }

    pub(crate) const LOOK_BODY_OFFSET: usize = 0x2C;

    /// `CharNpcTypeFields::field_30`, whose retail struct offsets are relative
    /// to `GP_SERV_POS_HEAD` — exactly this `body` — so
    /// `offsetof(GP_SERV_CHAR_NPC, Data) + offsetof(CharNpcGenericData, Extra)
    /// == 0x30` (research/XIClient/src/XIClient/include/Game/Net/Packets/s2c/0x00E.h) is this constant verbatim.
    /// LSB writes the same bytes at packet 0x34, four past the `look.size` it
    /// puts at packet 0x30.
    pub(crate) const DOOR_ID_BODY_OFFSET: usize = 0x30;

    fn door_id(body: &[u8]) -> Option<DoorId> {
        let off = Self::DOOR_ID_BODY_OFFSET;
        let raw = body.get(off..off + DoorId::LEN)?;
        DoorId::new(raw.try_into().ok()?)
    }

    pub fn decode_char_npc(body: &[u8]) -> Option<Self> {
        let off = Self::LOOK_BODY_OFFSET;
        if body.len() < off + 4 {
            return None;
        }
        let size = u16::from_le_bytes([body[off], body[off + 1]]);

        match size {
            kind if matches!(kind & 7, 0 | 5 | 6) => {
                let modelid = u16::from_le_bytes([body[off + 2], body[off + 3]]);
                Some(match kind & 7 {
                    0 => LookData::Standard { modelid },
                    5 => LookData::Appearance { modelid },
                    _ => LookData::InitializedAppearance { modelid },
                })
            }
            1 | 7 => {
                // Ordinary names overlap gear bytes; only model updates authorize equipped appearance.
                // See docs/npc-equipped-update-observations.md for the bounded admission contract.
                const UPDATE_MODEL: u8 = 0x10;
                if body[6] & UPDATE_MODEL == 0 || body.len() < off + 20 {
                    return None;
                }
                // Kind 1 takes face from header byte 0 and race from byte 1. Kind 7 takes race from
                // byte 0 and the whole header word as its first look word, which `face` keeps the low
                // byte of (docs/npc-kind7-equipped-storage-observations.json `wire_contract`).
                const KIND7: u16 = 7;
                let race = if size == KIND7 {
                    body[off + 2]
                } else {
                    body[off + 3]
                };
                Some(LookData::Equipped {
                    face: body[off + 2],
                    race,
                    head: u16::from_le_bytes([body[off + 4], body[off + 5]]),
                    body: u16::from_le_bytes([body[off + 6], body[off + 7]]),
                    hands: u16::from_le_bytes([body[off + 8], body[off + 9]]),
                    legs: u16::from_le_bytes([body[off + 10], body[off + 11]]),
                    feet: u16::from_le_bytes([body[off + 12], body[off + 13]]),
                    main: u16::from_le_bytes([body[off + 14], body[off + 15]]),
                    sub: u16::from_le_bytes([body[off + 16], body[off + 17]]),
                    ranged: u16::from_le_bytes([body[off + 18], body[off + 19]]),
                })
            }
            2 => Some(LookData::Door {
                size,
                door_id: Self::door_id(body),
            }),
            ffxi_vocab::transport::MODEL_ELEVATOR | ffxi_vocab::transport::MODEL_SHIP => {
                // vendor/server/src/map/packets/entity_update.cpp getTransportNPCName
                const MODEL_OFFSET: usize = 0x30;
                const TIME_OFFSET: usize = 0x34;
                const TRAVEL_OFFSET: usize = 0x38;
                let word = |offset| {
                    body.get(offset..offset + 4)
                        .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
                };
                let travel_secs = (size == ffxi_vocab::transport::MODEL_ELEVATOR)
                    .then(|| body.get(TRAVEL_OFFSET).copied())
                    .flatten();
                Some(LookData::Transport {
                    size,
                    model_id: word(MODEL_OFFSET),
                    animation_start: word(TIME_OFFSET),
                    travel_secs,
                })
            }
            _ => None,
        }
    }

    /// The retail entity Type byte (ent+0xEE) this 0x0E payload's SubKind
    /// dispatch writes — the input the 0x5B/0x66 motion resource readers'
    /// load gate reads. The vendored XiClient's RecvCharNpc switch mirrors
    /// the SubKind dispatch (research/XiClient/src/XIClient/source/Game/Net/Packets/s2c/0x00E.cpp).
    /// CHAR_PC sets Type 0.
    pub fn retail_type(opcode: u16, body: &[u8]) -> Option<u8> {
        use crate::map::s2c;
        if opcode == s2c::CHAR_PC {
            return Some(0);
        }
        if opcode != s2c::CHAR_NPC {
            return None;
        }
        let off = Self::LOOK_BODY_OFFSET;
        let size = u16::from_le_bytes(body.get(off..off + 2)?.try_into().ok()?);
        Some(Self::retail_type_of_look_size(size))
    }

    /// The same SubKind-to-Type table read on its own, for consumers that hold a decoded `look.size`
    /// rather than the packet body. Retail takes the three low bits of `look.size` (`mov al, byte ptr
    /// [esi + 0x30] / and eax, 7`, `FFXiMain.dll retail-2026-09` RVA 0x9C90A) into an eight-arm jump
    /// table at RVA 0x9CE88 (`jmp dword ptr [eax*4 + 0x1009ce88]`, RVA 0x9C916), so every masked value
    /// has its own arm and none of them is a default — the `ja` that precedes it (RVA 0x9C910) can only
    /// reach an epilogue. SubKind 1 is the one arm with two stores (Type 1, or Type 0 when bit 30 of the
    /// entity's `+0x12C` flags says otherwise); it lands as 1 here because kuluu has no such flag.
    pub const fn retail_type_of_look_size(size: u16) -> u8 {
        match size & 7 {
            0 => 2,
            1 => 1,
            2 => 3,
            3 => 4,
            4 => 5,
            5 => 6,
            6 => 7,
            _ => 8,
        }
    }

    pub const CHAR_PC_GRAP_OFFSET: usize = 0x44;

    /// `GP_SERV_COMMAND_GRAP_LIST::PacketData` opens with `GrapIDTbl`
    /// (vendor/server/src/map/packets/s2c/0x051_grap_list.h), so the table sits
    /// at the start of the body.
    pub const GRAP_LIST_TBL_OFFSET: usize = 0;

    pub const GRAP_ID_TBL_SLOTS: usize = 9;
    pub const GRAP_ID_TBL_LEN: usize = Self::GRAP_ID_TBL_SLOTS * 2;

    /// Slot tag stripped from `GrapIDTbl[i]`: LSB writes `look.<slot> + 0x{i}000`
    /// (vendor/server/src/map/packets/s2c/0x051_grap_list.cpp GP_SERV_COMMAND_GRAP_LIST::GP_SERV_COMMAND_GRAP_LIST and
    /// vendor/server/src/map/packets/char_update.cpp), the same encoding in all
    /// three carriers of the table (0x00D CHAR_PC, 0x00A LOGIN, 0x051 GRAP_LIST).
    const GRAP_ID_MODEL_MASK: u16 = 0x0FFF;
    /// `GrapIDTbl[0] = face | race << 8`
    /// (vendor/server/src/map/packets/s2c/0x051_grap_list.cpp GP_SERV_COMMAND_GRAP_LIST::GP_SERV_COMMAND_GRAP_LIST).
    const GRAP_ID_FACE_RACE_MASK: u16 = 0x00FF;
    const GRAP_ID_RACE_SHIFT: u32 = 8;
    /// In the last slot this is not equipment: `GrapIDTbl[0]` is then a whole
    /// NPC model id (monster form, costume) that replaces the equipped look.
    /// Reference observation:
    /// docs/monstrosity-species-record-layout-implement-084c-w70-20261224.json.
    const GRAP_ID_WHOLE_MODEL: u16 = 0xFFFF;

    pub fn decode_char_pc(body: &[u8]) -> Option<Self> {
        Self::decode_grap_id_tbl(body, Self::CHAR_PC_GRAP_OFFSET)
    }

    pub fn decode_grap_list(body: &[u8]) -> Option<Self> {
        Self::decode_grap_id_tbl(body, Self::GRAP_LIST_TBL_OFFSET)
    }

    pub fn decode_grap_id_tbl(body: &[u8], off: usize) -> Option<Self> {
        if body.len() < off + Self::GRAP_ID_TBL_LEN {
            return None;
        }
        let slot0 = u16::from_le_bytes([body[off], body[off + 1]]);
        if slot0 == 0 {
            return None;
        }
        let raw_slot = |i: usize| -> u16 {
            let p = off + 2 * i;
            u16::from_le_bytes([body[p], body[p + 1]])
        };
        if raw_slot(Self::GRAP_ID_TBL_SLOTS - 1) == Self::GRAP_ID_WHOLE_MODEL {
            return Some(LookData::Standard { modelid: slot0 });
        }
        let face = (slot0 & Self::GRAP_ID_FACE_RACE_MASK) as u8;
        let race = ((slot0 >> Self::GRAP_ID_RACE_SHIFT) & Self::GRAP_ID_FACE_RACE_MASK) as u8;

        let read_slot = |i: usize| raw_slot(i) & Self::GRAP_ID_MODEL_MASK;
        Some(LookData::Equipped {
            face,
            race,
            head: read_slot(1),
            body: read_slot(2),
            hands: read_slot(3),
            legs: read_slot(4),
            feet: read_slot(5),
            main: read_slot(6),
            sub: read_slot(7),
            ranged: read_slot(8),
        })
    }
}

/// NPC/MOB appearance-state from the General block of the 0x0E `CHAR_NPC`
/// packet, alongside the [`LookData`] at 0x2C. Offsets per
/// `vendor/server/src/map/packets/entity_update.cpp` (`updateWith`), with
/// body[0] == LSB packet 0x04: `animation` at LSB 0x1F → body[0x1B],
/// `status` at LSB 0x20 → body[0x1C], `animationsub` at LSB 0x2A → body[0x26].
///
/// `animationsub != 0` is the server's "active sub-animation effect" signal that
/// drives brazier/lamp/torch flames. On spawn LSB sets 0x2A to `4 | animationsub`
/// (bit 2 is a spawn flag), so the raw byte is kept and consumers mask 0x04 for
/// the bare selector.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct NpcState {
    pub animation: u8,
    pub animationsub: u8,
    pub status: u8,
}

impl NpcState {
    pub(crate) const ANIMATION_OFFSET: usize = 0x1B;
    pub(crate) const STATUS_OFFSET: usize = 0x1C;
    pub(crate) const ANIMATIONSUB_OFFSET: usize = 0x26;
    /// LSB writes `4 | animationsub` on spawn (vendor/server/src/map/packets/entity_update.cpp
    /// CEntityUpdatePacket::updateWith); consumers mask this off to read the selector.
    pub const ANIMATIONSUB_SPAWN_FLAG: u8 = 0x04;

    /// Decode the appearance-state bytes from a `CHAR_NPC` (0x0E) body. Returns
    /// `None` if the body is too short to reach `animationsub` (the furthest of
    /// the three fields). Callers should only trust `animation`/`animationsub`
    /// when the packet's General/UPDATE_HP send-flag bit (0x04) is set — the
    /// server only refreshes them in that block — whereas `status` (0x20) is
    /// written on every update.
    pub fn decode_char_npc(body: &[u8]) -> Option<Self> {
        if body.len() <= Self::ANIMATIONSUB_OFFSET {
            return None;
        }
        Some(Self {
            animation: body[Self::ANIMATION_OFFSET],
            animationsub: body[Self::ANIMATIONSUB_OFFSET],
            status: body[Self::STATUS_OFFSET],
        })
    }

    /// Decode appearance-state from a `CHAR_PC` (0x0D) body. PCs share the
    /// `GP_SERV_POS_HEAD` prefix, so `animation` (`server_status`) sits at the
    /// same body[0x1B] — but unlike `CHAR_NPC` the 0x1C/0x26 bytes fall inside
    /// the PC `Flags1`/`Flags3` bitfields, so only `animation` is meaningful
    /// (`animationsub`/`status` left zero). Drives PC death pose / cast / sit.
    /// vendor/server/src/map/packets/char_update.cpp (`GP_SERV_CHAR_PC`).
    /// Trust only when the General send-flag bit (0x04) is set.
    pub fn decode_char_pc(body: &[u8]) -> Option<Self> {
        if body.len() <= Self::ANIMATION_OFFSET {
            return None;
        }
        Some(Self {
            animation: body[Self::ANIMATION_OFFSET],
            animationsub: 0,
            status: 0,
        })
    }

    /// `status` (LSB 0x20 → body[0x1C]) alone, for `CHAR_NPC`. Unlike the General
    /// block's `animation`/`animationsub`, the server writes this byte on every
    /// update regardless of the UPDATE_HP send-flag, so it is valid on pos-only /
    /// status-only ticks. vendor/server/src/map/packets/entity_update.cpp.
    pub fn decode_char_npc_status(body: &[u8]) -> Option<u8> {
        body.get(Self::STATUS_OFFSET).copied()
    }
}

const _: () = {
    assert!(NpcState::ANIMATION_OFFSET < NpcState::STATUS_OFFSET);
    assert!(NpcState::STATUS_OFFSET < NpcState::ANIMATIONSUB_OFFSET);
    assert!(NpcState::ANIMATIONSUB_OFFSET < LookData::LOOK_BODY_OFFSET);
    assert!(LookData::LOOK_BODY_OFFSET < LookData::DOOR_ID_BODY_OFFSET);
};

pin_s2c_offset!(
    PosHead::HPP_OFFSET,
    login::POS_HEAD_HP_MAX,
    "GP_SERV_POS_HEAD.HpMax"
);
pin_s2c_offset!(
    PosHead::FLAGS0_OFFSET,
    login::POS_HEAD_FLAGS1,
    "GP_SERV_POS_HEAD.flags1"
);
pin_s2c_offset!(
    PosHead::SIZE,
    login::POS_HEAD_BT_TARGET_ID,
    "GP_SERV_POS_HEAD.BtTargetID"
);
pin_s2c_offset!(
    PosHead::SIZE_WITH_BT_TARGET,
    login::ZONE_NO,
    "GP_SERV_POS_HEAD size"
);
pin_s2c_offset!(
    LookData::GRAP_LIST_TBL_OFFSET,
    grap_list::GRAP_ID_TBL,
    "GP_SERV_COMMAND_GRAP_LIST.GrapIDTbl"
);
pin_s2c_offset!(
    LookData::GRAP_ID_TBL_SLOTS,
    grap_list::GRAP_ID_TBL_COUNT,
    "GP_SERV_COMMAND_GRAP_LIST.GrapIDTbl length"
);
pin_s2c_offset!(
    LookData::GRAP_ID_TBL_LEN,
    grap_list::GRAP_ID_TBL_LEN,
    "GP_SERV_COMMAND_GRAP_LIST.GrapIDTbl length"
);

#[cfg(test)]
mod despawn_tests {
    use super::*;

    use crate::map::s2c;

    fn body_with_updatemask(mask: u8) -> Vec<u8> {
        let mut body = vec![0u8; PosHead::SIZE_WITH_BT_TARGET];
        body[6] = mask;
        body
    }

    #[test]
    fn a_char_npc_is_created_only_by_a_full_update() {
        let body = |send_flag: u8, look_kind: u16| {
            let mut body = [0u8; 48];
            body[6] = send_flag;
            body[0x2C..0x2E].copy_from_slice(&look_kind.to_le_bytes());
            body
        };
        for (send_flag, look_kind, creates) in [
            (0x0F, 0, true),
            (0x07, 5, true),
            (0x57, 1, true),
            (0x17, 7, true),
            (0x0F, 1, false),
            (0x0F, 7, false),
            (0x01, 0, false),
            (0x04, 0, false),
            (0x09, 0, false),
            (0x10, 1, false),
        ] {
            assert_eq!(
                PosHead::creates_char_npc(&body(send_flag, look_kind)),
                creates,
                "send_flag {send_flag:#04x} look kind {look_kind}"
            );
        }
        assert!(!PosHead::creates_char_npc(&[]));
        assert!(PosHead::marks_char_npc_look(0x10));
        assert!(PosHead::marks_char_npc_look(0x0F));
        assert!(!PosHead::marks_char_npc_look(0x01));
        assert!(!PosHead::marks_char_npc_look(0x09));
    }

    #[test]
    fn lsb_despawn_byte_0x30_on_char_npc_is_despawn() {
        let body = body_with_updatemask(0x30);
        assert!(PosHead::is_entity_despawn(s2c::CHAR_NPC, &body));
    }

    #[test]
    fn despawn_bit_alone_is_despawn() {
        let body = body_with_updatemask(PosHead::UPDATE_DESPAWN);
        assert!(PosHead::is_entity_despawn(s2c::CHAR_NPC, &body));
    }

    #[test]
    fn spawn_and_normal_updatemasks_are_not_despawn() {
        for mask in [0x0F, 0x57, 0x01, 0x07, 0x08, 0x10, 0x1F] {
            assert_eq!(mask & PosHead::UPDATE_DESPAWN, 0, "test mask sanity");
            let body = body_with_updatemask(mask);
            assert!(
                !PosHead::is_entity_despawn(s2c::CHAR_NPC, &body),
                "CHAR_NPC updatemask 0x{mask:02x} must not be treated as despawn",
            );
            assert!(
                !PosHead::is_entity_despawn(s2c::CHAR_PC, &body),
                "CHAR_PC SendFlg 0x{mask:02x} must not be treated as despawn",
            );
        }
    }

    #[test]
    fn despawn_bit_on_char_pc_is_despawn() {
        let body = body_with_updatemask(PosHead::UPDATE_DESPAWN);
        assert!(PosHead::is_entity_despawn(s2c::CHAR_PC, &body));
    }

    #[test]
    fn truncated_body_is_not_despawn() {
        assert!(!PosHead::is_entity_despawn(s2c::CHAR_NPC, &[]));
        assert!(!PosHead::is_entity_despawn(s2c::CHAR_NPC, &[0u8; 4]));
        assert!(!PosHead::is_entity_despawn(s2c::CHAR_PC, &[0u8; 4]));
    }
}

pub(super) fn read_name_slot(slot: &[u8]) -> Option<String> {
    let n = slot.iter().position(|&b| b == 0).unwrap_or(slot.len());
    if n < 3 {
        return None;
    }
    let bytes = &slot[..n];
    if !bytes.iter().all(|&b| (0x20..=0x7E).contains(&b)) {
        return None;
    }
    Some(String::from_utf8_lossy(bytes).into_owned())
}

fn chocobo_properties(body: &[u8], offset: usize) -> Option<[u32; 2]> {
    let words = body.get(offset..offset + 8)?;
    Some([
        u32::from_le_bytes(words[..4].try_into().ok()?),
        u32::from_le_bytes(words[4..].try_into().ok()?),
    ])
}

/// What a rider's packets say about its chocobo: the index of 0x00D or 0x037 and the custom
/// property words of 0x00D or the 0x067 type-2 record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ChocoboWords {
    pub index: u8,
    pub properties: [u32; 2],
}

/// The race config and the head, body, hands, legs and feet models of a chocobo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChocoboParts {
    pub race: u8,
    pub models: [u16; 5],
}

impl ChocoboWords {
    /// The parts of a personal chocobo, or `None` for one that keeps its default look. The rule
    /// is a static reading of the reference
    /// (docs/personal-chocobo-fixture-note-implement-084c-w802-20261227.md): index 2, 3 or 4
    /// reads the words. Bit 0 of the second word marks the Noble Chocobo, a yellow one with
    /// its own fixed parts. The server packs the first word as `ChocoboCustomProperties`
    /// (vendor/server/src/map/utils/mountutils.h): beak, talons, tail and colour.
    pub fn personal_parts(self) -> Option<ChocoboParts> {
        const PERSONAL_INDICES: std::ops::RangeInclusive<u8> = 2..=4;
        const NOBLE_BIT: u32 = 1;
        const YELLOW_RACE: u8 = 32;
        const PERSONAL_BODY: u16 = 7;
        const NOBLE_MODELS: [u16; 5] = [3, 3, 3, 1, 3];
        let [looks, marks] = self.properties;
        if !PERSONAL_INDICES.contains(&self.index) {
            return None;
        }
        if marks & NOBLE_BIT != 0 {
            return Some(ChocoboParts {
                race: YELLOW_RACE,
                models: NOBLE_MODELS,
            });
        }
        let field = |shift: u32| ((looks >> shift) & 0x7) as u16;
        Some(ChocoboParts {
            race: YELLOW_RACE + field(9) as u8,
            models: [field(0), PERSONAL_BODY, field(6), 0, field(3)],
        })
    }
}

#[derive(Debug, Clone, Copy)]
pub struct CharSync {
    pub targid: u16,
    pub id: u32,
    /// Expansion bit0, consumed for the local actor's Safe2 selection.
    /// `None` when the packet does not carry the flag.
    pub mh_2f_unlocked: Option<bool>,
    /// Whether the Mog House the player stands in belongs to another
    /// character. The word holds the owner's id there and 0 in the player's own
    /// (docs/charts/slash-commands-mog-house-words.md). `None` when the packet
    /// does not carry the word.
    pub mog_house_guest: Option<bool>,
    /// Whether the player opened the own Mog House to visitors. `None` when
    /// the packet does not carry the byte.
    pub mog_house_open: Option<bool>,
    /// The actor's team word (body 0x10). `None` when the record stops short of it.
    pub team_word: Option<u32>,
    /// The Level Sync icon bit of body 0x0C (vendor/server/src/map/packets/char_sync.cpp
    /// CCharSyncPacket::CCharSyncPacket). `None` when the record stops short of it.
    pub level_sync: Option<bool>,
    /// The actor's custom property words (body 0x14), zero while it is not mounted. `None`
    /// when the record stops short of them.
    pub chocobo_properties: Option<[u32; 2]>,
}

impl CharSync {
    pub const SUB_TYPE: u8 = 0x02;
    pub(crate) const SIZE: usize = 8;

    pub(crate) const MH_2F_UNLOCKED_OFFSET: usize = 0x23;
    pub(crate) const MOG_HOUSE_OWNER_OFFSET: usize = 0x1C;
    pub(crate) const MOG_HOUSE_OPEN_OFFSET: usize = 0x20;
    const TEAM_WORD_OFFSET: usize = 0x10;
    const STATUS_BITS_OFFSET: usize = 0x0C;
    const LEVEL_SYNC_BIT: u8 = 0x04;
    const CHOCOBO_PROPERTIES_OFFSET: usize = 0x14;

    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        if body.len() < Self::SIZE {
            return Err(DecodeError::Truncated(Self::SIZE, body.len()));
        }
        Ok(Self {
            targid: u16::from_le_bytes(body[2..4].try_into().unwrap()),
            id: u32::from_le_bytes(body[4..8].try_into().unwrap()),
            mh_2f_unlocked: body.get(Self::MH_2F_UNLOCKED_OFFSET).map(|&b| b & 1 != 0),
            mog_house_guest: body
                .get(Self::MOG_HOUSE_OWNER_OFFSET..Self::MOG_HOUSE_OWNER_OFFSET + 4)
                .map(|owner| owner != [0; 4]),
            mog_house_open: body.get(Self::MOG_HOUSE_OPEN_OFFSET).map(|&b| b != 0),
            team_word: body
                .get(Self::TEAM_WORD_OFFSET..Self::TEAM_WORD_OFFSET + 4)
                .map(|b| u32::from_le_bytes(b.try_into().unwrap())),
            level_sync: body
                .get(Self::STATUS_BITS_OFFSET)
                .map(|&b| b & Self::LEVEL_SYNC_BIT != 0),
            chocobo_properties: chocobo_properties(body, Self::CHOCOBO_PROPERTIES_OFFSET),
        })
    }
}

#[derive(Debug, Clone)]
pub struct EntitySetName {
    pub targid: u16,
    pub id: u32,
    pub master_targid: u16,
    pub name: Option<String>,
}

impl EntitySetName {
    pub const SUB_TYPE: u8 = 0x03;

    pub(crate) const SIZE: usize = 0x14;

    /// The reference reads the name here
    /// (docs/pet-and-wide-scan-name-observation-20261226.json).
    const NAME_AT: usize = 0x10;

    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        if body.len() < Self::SIZE {
            return Err(DecodeError::Truncated(Self::SIZE, body.len()));
        }
        let name = read_name_slot(&body[Self::NAME_AT..]);
        Ok(Self {
            targid: u16::from_le_bytes(body[2..4].try_into().unwrap()),
            id: u32::from_le_bytes(body[4..8].try_into().unwrap()),
            master_targid: u16::from_le_bytes(body[8..10].try_into().unwrap()),
            name,
        })
    }
}

#[derive(Debug, Clone)]
pub struct PetSync {
    pub owner_targid: u16,
    pub owner_id: u32,
    pub pet_targid: u16,
    pub hp_pct: u8,
    pub mp_pct: u8,
    pub tp: u16,
    pub bt_target_id: u32,
    pub name: Option<String>,
}

impl PetSync {
    pub(crate) const DESPAWN_SIZE: usize = 8;

    pub(crate) const FULL_HEADER_SIZE: usize = 0x14;

    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        if body.len() < Self::DESPAWN_SIZE {
            return Err(DecodeError::Truncated(Self::DESPAWN_SIZE, body.len()));
        }
        let owner_targid = u16::from_le_bytes(body[2..4].try_into().unwrap());
        let owner_id = u32::from_le_bytes(body[4..8].try_into().unwrap());
        if body.len() < Self::FULL_HEADER_SIZE {
            return Ok(Self {
                owner_targid,
                owner_id,
                pet_targid: 0,
                hp_pct: 0,
                mp_pct: 0,
                tp: 0,
                bt_target_id: 0,
                name: None,
            });
        }
        let name = read_name_slot(&body[0x14..]);
        Ok(Self {
            owner_targid,
            owner_id,
            pet_targid: u16::from_le_bytes(body[8..10].try_into().unwrap()),
            hp_pct: body[0x0A],
            mp_pct: body[0x0B],
            tp: u16::from_le_bytes(body[0x0C..0x0E].try_into().unwrap()),
            bt_target_id: u32::from_le_bytes(body[0x10..0x14].try_into().unwrap()),
            name,
        })
    }
}

#[cfg(test)]
mod char_flags_tests {
    use super::*;

    fn head_with(flags1: u32, flags2: u32, flags3: u32) -> PosHead {
        let mut buf = vec![0u8; PosHead::SIZE];
        buf[28..32].copy_from_slice(&flags1.to_le_bytes());
        buf[32..36].copy_from_slice(&flags2.to_le_bytes());
        buf[36..40].copy_from_slice(&flags3.to_le_bytes());
        PosHead::decode(&buf).unwrap()
    }

    #[test]
    fn all_flags_clear_by_default() {
        let flags = CharFlags::from_pos_head(&head_with(0, 0, 0), None);
        assert_eq!(flags, CharFlags::default());
    }

    /// A named bit paired with the `CharFlags` field it is supposed to light.
    type FlagProbe = (u32, fn(&CharFlags) -> bool);

    /// Each named bit must light exactly its own field: a lone set bit at the
    /// documented shift, decoded, must differ from the all-clear decode in that
    /// one field only. Catches a shift that silently aliases a neighbour.
    #[test]
    fn each_flag1_bit_is_isolated() {
        let probes: [FlagProbe; 11] = [
            (flags1::MONSTER, |f| f.monster),
            (flags1::LFG, |f| f.lfg),
            (flags1::ANONYMOUS, |f| f.anonymous),
            (flags1::YELL, |f| f.yell),
            (flags1::AWAY, |f| f.away),
            (flags1::PLAY_ONLINE, |f| f.play_online),
            (flags1::LINKSHELL, |f| f.linkshell),
            (flags1::LINKDEAD, |f| f.linkdead),
            (flags1::TARGET_OFF, |f| f.untargetable),
            (flags1::INVIS, |f| f.invis),
            (flags1::BAZAAR, |f| f.bazaar),
        ];
        for (shift, get) in probes {
            let flags = CharFlags::from_pos_head(&head_with(1 << shift, 0, 0), None);
            assert!(get(&flags), "flags1 bit {shift} did not set its field");
            let others = probes
                .iter()
                .filter(|(s, _)| *s != shift)
                .filter(|(_, g)| g(&flags))
                .count();
            assert_eq!(others, 0, "flags1 bit {shift} bled into another field");
            assert_eq!(flags.gm_level, 0, "flags1 bit {shift} bled into GmLevel");
            assert_eq!(
                flags.graph_size, 0,
                "flags1 bit {shift} bled into GraphSize"
            );
        }
    }

    /// `GraphSize` sits at bits 9-10, immediately under `LfgFlag` and above
    /// `CliPosInitFlag`, so a maxed size class must not light either neighbour
    /// (vendor/server/src/map/packets/entity_update.cpp `flags1_t`).
    #[test]
    fn graph_size_is_a_two_bit_field_under_lfg() {
        for size in 0..=3u8 {
            let flags = CharFlags::from_pos_head(
                &head_with(u32::from(size) << flags1::GRAPH_SIZE, 0, 0),
                None,
            );
            assert_eq!(flags.graph_size, size);
            assert!(!flags.lfg, "GraphSize {size} bled into LfgFlag");
        }
        let flags = CharFlags::from_pos_head(&head_with(1 << flags1::LFG, 0, 0), None);
        assert_eq!(flags.graph_size, 0, "LfgFlag bled into GraphSize");
    }

    /// Pins the byte mapping against LSB's write site: for NPC/MOB the
    /// `m_flags` u16 is written at upstream offset 0x21 — four bytes before our
    /// body base, i.e. our 0x1D — so ENTITYFLAGS bit N lands on flags1 word bit
    /// N+8. FLAG_UNTARGETABLE (0x800) must therefore light `untargetable` and
    /// nothing else.
    #[test]
    fn mob_m_flags_untargetable_lands_on_target_off() {
        let mut body = vec![0u8; PosHead::SIZE];
        // vendor/server/src/map/packets/entity_update.cpp CEntityUpdatePacket::updateWith
        // `ref<uint32>(0x21) = m_flags` under UPDATE_HP.
        const M_FLAGS_OFFSET: usize = 0x1D;
        body[M_FLAGS_OFFSET..M_FLAGS_OFFSET + 4].copy_from_slice(&0x800u32.to_le_bytes());
        let flags = CharFlags::from_pos_head(&PosHead::decode(&body).unwrap(), None);
        assert!(
            flags.untargetable,
            "FLAG_UNTARGETABLE did not light TargetOffFlag"
        );
        // The neighbouring ENTITYFLAGS bits (HIDE_NAME 0x8, CALL_FOR_HELP 0x20,
        // HIDE_MODEL 0x80, HIDE_HP 0x100) must not bleed into any decoded field
        // (vendor/server/data/enums/entity_flags.yaml).
        for m_flags in [0x008u32, 0x020, 0x080, 0x100] {
            let mut body = vec![0u8; PosHead::SIZE];
            body[M_FLAGS_OFFSET..M_FLAGS_OFFSET + 4].copy_from_slice(&m_flags.to_le_bytes());
            let flags = CharFlags::from_pos_head(&PosHead::decode(&body).unwrap(), None);
            assert!(
                !flags.untargetable,
                "m_flags {m_flags:#x} bled into untargetable"
            );
        }
    }

    /// Zon-Fobun's recorded packet dword at 0x20 is 0x20000004 in the reference's entity copy; the
    /// bit in the packet is bit 30.
    #[test]
    fn the_turn_routine_bit_is_flags1_bit_30() {
        for (byte, expected) in [(0x40, true), (0xBF, false)] {
            let mut body = vec![0u8; PosHead::SIZE];
            body[0x1F] = byte;
            let flags = CharFlags::from_pos_head(&PosHead::decode(&body).unwrap(), None);
            assert_eq!(flags.no_turn_routine, expected, "{byte:#x}");
        }
    }

    /// LSB sets packet byte 0x28 bit 0x04 on a Special spawn
    /// (vendor/server/src/map/packets/entity_update.cpp). Packet offset 0x28 is body 0x24, the
    /// low byte of `flags3`.
    #[test]
    fn the_special_spawn_bit_is_flags3_bit_2() {
        let mut body = vec![0u8; PosHead::SIZE];
        body[0x24] = 0x04;
        let flags = CharFlags::from_pos_head(&PosHead::decode(&body).unwrap(), None);
        assert!(flags.special_spawn);
        assert!(!flags.trust && !flags.lfg_master && !flags.pet);
        body[0x24] = 0x41;
        let flags = CharFlags::from_pos_head(&PosHead::decode(&body).unwrap(), None);
        assert!(
            !flags.special_spawn,
            "trust and pet bits bled into the spawn flag"
        );
    }

    #[test]
    fn gm_level_is_a_three_bit_field_above_the_singles() {
        for level in 0..=7u8 {
            let flags = CharFlags::from_pos_head(
                &head_with(u32::from(level) << flags1::GM_LEVEL, 0, 0),
                None,
            );
            assert_eq!(flags.gm_level, level);
            assert!(!flags.bazaar, "GmLevel {level} bled into BazaarFlag");
        }
    }

    /// `CCharUpdatePacket::updateWith` packs the pearl colour into the low three bytes
    /// of Flags2 as `(Exdata channel << 4) + 15`.
    #[test]
    fn linkshell_color_reads_the_low_three_bytes_of_flags2() {
        let flags2 = 0x11u32 | (0x22 << 8) | (0x33 << 16);
        let flags = CharFlags::from_pos_head(&head_with(0, flags2, 0), None);
        assert_eq!(flags.linkshell_color, [0x11, 0x22, 0x33]);
        assert!(!flags.charm);
        assert!(!flags.auto_party);
    }

    #[test]
    fn flags2_singles_sit_above_the_colour_channels() {
        for (shift, get) in [
            (
                flags2::CHARM,
                (|f: &CharFlags| f.charm) as fn(&CharFlags) -> bool,
            ),
            (flags2::NO_GROUND_SHADOW, |f: &CharFlags| f.no_ground_shadow),
            (flags2::GM_ICON, |f: &CharFlags| f.gm_icon),
            (flags2::AUTO_PARTY, |f: &CharFlags| f.auto_party),
        ] {
            let flags = CharFlags::from_pos_head(&head_with(0, 1 << shift, 0), None);
            assert!(get(&flags), "flags2 bit {shift} did not set its field");
            assert_eq!(
                flags.linkshell_color,
                [0, 0, 0],
                "flags2 bit {shift} bled into the pearl colour"
            );
        }
    }

    /// Packet byte 0x27 is body 0x23.
    #[test]
    fn the_no_ground_shadow_bit_is_bit_1_of_packet_byte_0x27() {
        for (byte, expected) in [(0x02, true), (0x00, false), (0xFD, false)] {
            let mut body = vec![0u8; PosHead::SIZE];
            body[0x23] = byte;
            let flags = CharFlags::from_pos_head(&PosHead::decode(&body).unwrap(), None);
            assert_eq!(flags.no_ground_shadow, expected, "{byte:#x}");
        }
    }

    #[test]
    fn team_fields_come_from_their_packet_bytes() {
        let mut body = [0u8; 0x40];
        assert_eq!(PosHead::ballista_info(&body), Some(0));
        assert!(!PosHead::decode(&body).unwrap().gate_breach());
        // Packet bytes 0x32 and 0x27 are body 0x2E and 0x23.
        body[0x2E] = 5;
        body[0x23] = 1;
        assert_eq!(PosHead::ballista_info(&body), Some(5));
        assert!(PosHead::decode(&body).unwrap().gate_breach());

        body[0x10] = 7;
        assert_eq!(CharSync::decode(&body).unwrap().team_word, Some(7));
        assert_eq!(CharSync::decode(&body[..8]).unwrap().team_word, None);
    }

    #[test]
    fn allegiance_is_the_ballista_team_byte() {
        // ALLEGIANCE_TYPE::WINDURST (vendor/server/data/enums/allegiance.yaml)
        const WINDURST: u8 = 4;
        let flags = CharFlags::from_pos_head(
            &head_with(0, 0, u32::from(WINDURST) << flags3::BALLISTA_TEAM),
            None,
        );
        assert_eq!(flags.allegiance, WINDURST);
        assert!(!flags.trust);
        assert!(!flags.new_character);
        assert!(!flags.mentor);
    }

    #[test]
    fn flags3_singles_straddle_the_ballista_team_byte() {
        let probes: [FlagProbe; 5] = [
            (flags3::TRUST, |f| f.trust),
            (flags3::LFG_MASTER, |f| f.lfg_master),
            (flags3::PET, |f| f.pet),
            (flags3::NEW_CHARACTER, |f| f.new_character),
            (flags3::MENTOR, |f| f.mentor),
        ];
        for (shift, get) in probes {
            let flags = CharFlags::from_pos_head(&head_with(0, 0, 1 << shift), None);
            assert!(get(&flags), "flags3 bit {shift} did not set its field");
            assert_eq!(
                flags.allegiance, 0,
                "flags3 bit {shift} bled into BallistaTeam"
            );
            let others = probes
                .iter()
                .filter(|(s, _)| *s != shift)
                .filter(|(_, g)| g(&flags))
                .count();
            assert_eq!(others, 0, "flags3 bit {shift} bled into another field");
        }
    }

    /// `Flags4.JobMasterFlag` — bit 6 of the u8 at body offset 0x2F, past
    /// `PosHead` (vendor/server/src/map/packets/char_update.cpp `flags4_t`).
    /// Unlike the flags1..3 words it is not part of any decoded word, so a lone
    /// set bit must light exactly one field, and the neighbouring bits of the
    /// same byte (unknown_0_0, TrialFlag, unknown_0_2/0_4, unknown_0_7) must
    /// not bleed in.
    #[test]
    fn flags4_job_master_bit_lights_the_field() {
        let mut body = vec![0u8; 48];
        body[0x2F] |= 1 << flags4::JOB_MASTER;
        let head = PosHead::decode(&body).unwrap();
        assert_eq!(PosHead::flags4_job_master(&body), Some(true));
        let flags = CharFlags::from_pos_head(&head, PosHead::flags4_job_master(&body));
        assert!(flags.job_master_display);

        for bit in [0u32, 1, 2, 3, 4, 5, 7] {
            let mut body = vec![0u8; 0x30];
            body[0x2F] |= 1 << bit;
            assert_eq!(PosHead::flags4_job_master(&body), Some(false));
        }
    }

    /// A body that stops short of byte 0x2F decodes to "not set" rather than
    /// erroring — `from_pos_head` treats it as false
    /// (vendor/server/src/map/packets/char_update.cpp `flags4_t`).
    #[test]
    fn flags4_job_master_is_none_when_the_body_stops_short() {
        let body = vec![0u8; PosHead::SIZE];
        assert_eq!(PosHead::flags4_job_master(&body), None);
        let head = PosHead::decode(&body).unwrap();
        let flags = CharFlags::from_pos_head(&head, PosHead::flags4_job_master(&body));
        assert!(!flags.job_master_display);
    }
}

#[cfg(test)]
mod look_data_tests {
    use super::*;

    #[test]
    fn look_data_decodes_standard_modelid() {
        let mut buf = vec![0u8; 0x40];
        buf[0x2C..0x2E].copy_from_slice(&0u16.to_le_bytes());
        buf[0x2E..0x30].copy_from_slice(&0x1234u16.to_le_bytes());
        assert_eq!(
            LookData::decode_char_npc(&buf),
            Some(LookData::Standard { modelid: 0x1234 })
        );
    }

    #[test]
    fn npc_appearance_discriminators_remain_distinct_on_partial_updates() {
        let mut body = vec![0u8; 84];
        body[6] = 1;
        body[0x2e..0x30].copy_from_slice(&1977u16.to_le_bytes());
        for (word, expected) in [
            (0u16, LookData::Standard { modelid: 1977 }),
            (5, LookData::Appearance { modelid: 1977 }),
            (6, LookData::InitializedAppearance { modelid: 1977 }),
            (262, LookData::InitializedAppearance { modelid: 1977 }),
        ] {
            body[0x2c..0x2e].copy_from_slice(&word.to_le_bytes());
            assert_eq!(LookData::decode_char_npc(&body), Some(expected));
        }
    }

    #[test]
    fn look_data_decodes_equipped_look_t() {
        let mut buf = vec![0u8; 0x50];
        buf[6] = 0x10;
        buf[0x2C..0x2E].copy_from_slice(&1u16.to_le_bytes());
        buf[0x2E] = 0x07;
        buf[0x2F] = 0x03;
        for (i, v) in [
            0xA001u16, 0xA002, 0xA003, 0xA004, 0xA005, 0xA006, 0xA007, 0xA008,
        ]
        .iter()
        .enumerate()
        {
            buf[0x30 + 2 * i..0x32 + 2 * i].copy_from_slice(&v.to_le_bytes());
        }
        assert_eq!(
            LookData::decode_char_npc(&buf),
            Some(LookData::Equipped {
                face: 0x07,
                race: 0x03,
                head: 0xA001,
                body: 0xA002,
                hands: 0xA003,
                legs: 0xA004,
                feet: 0xA005,
                main: 0xA006,
                sub: 0xA007,
                ranged: 0xA008,
            })
        );
    }

    /// The synthetic provider fixture fellow-0x00e-spawn-zone102 sends a Hume female with slot-tagged gear words
    /// (slot nibble over model 0). The decoder keeps the words as sent; the resolver strips the tag. The pinned
    /// reference and Kuluu draw the same gear for it (docs/fellow-marker-lock-paired-observations-zz73-20261202.json).
    #[test]
    fn fellow_spawn_fixture_look_decodes_to_slot_tagged_words() {
        let mut body = vec![0u8; 0x48 - 4];
        body[6] = 0x57;
        body[0x2C..0x2E].copy_from_slice(&1u16.to_le_bytes());
        body[0x2E] = 1;
        body[0x2F] = 2;
        for slot in 1..=8u16 {
            let at = 0x30 + 2 * (usize::from(slot) - 1);
            body[at..at + 2].copy_from_slice(&(slot << 12).to_le_bytes());
        }
        assert_eq!(
            LookData::decode_char_npc(&body),
            Some(LookData::Equipped {
                face: 1,
                race: 2,
                head: 0x1000,
                body: 0x2000,
                hands: 0x3000,
                legs: 0x4000,
                feet: 0x5000,
                main: 0x6000,
                sub: 0x7000,
                ranged: 0x8000,
            })
        );
    }

    /// The stable Chocobo (server id 17719586) in zone 230 event 821 sends this kind 7 look. The pinned
    /// reference stores race 32 and draws a yellow chocobo (docs/event-visibility-retrial-w-f18-20261213.json).
    #[test]
    fn kind7_equipped_look_takes_race_from_the_first_header_byte() {
        let mut body = [0u8; 68];
        body[6] = 0x57;
        body[0x2C..0x34].copy_from_slice(&[0x07, 0x00, 0x20, 0x00, 0x00, 0x00, 0x01, 0x00]);
        let Some(LookData::Equipped {
            face, race, body, ..
        }) = LookData::decode_char_npc(&body)
        else {
            panic!("kind 7 with the model update bit is an equipped look");
        };
        assert_eq!((face, race, body), (0x20, 32, 1));
    }

    #[test]
    fn equipped_npc_look_requires_model_authority_and_complete_payload() {
        for kind in [1u16, 7] {
            for flags in [0, 0x01, 0x09, 0x10, 0x57] {
                let mut body = [0u8; 64];
                body[6] = flags;
                body[44..46].copy_from_slice(&kind.to_le_bytes());
                for len in 0..=body.len() {
                    let look = LookData::decode_char_npc(&body[..len]);
                    assert_eq!(
                        matches!(look, Some(LookData::Equipped { .. })),
                        flags & 0x10 != 0 && len == body.len(),
                        "kind {kind} flags {flags:#04x} length {len}"
                    );
                }
            }
        }
    }

    #[test]
    fn look_data_truncated_returns_none() {
        let buf = vec![0u8; 0x20];
        assert_eq!(LookData::decode_char_npc(&buf), None);
    }

    /// `MODELTYPE::MODEL_DOOR` (vendor/server/src/map/packets/entity_update.h).
    const MODEL_DOOR: u16 = 2;

    /// `case MODEL_DOOR` in `CEntityUpdatePacket::updateWith` calls
    /// `setSize(0x48)`, and body[0] is LSB packet 0x04.
    const DOOR_BODY_LEN: usize = 0x48 - 4;

    fn door_body(name: &[u8]) -> Vec<u8> {
        let mut buf = vec![0u8; DOOR_BODY_LEN];
        let look = LookData::LOOK_BODY_OFFSET;
        buf[look..look + 2].copy_from_slice(&MODEL_DOOR.to_le_bytes());
        let id = LookData::DOOR_ID_BODY_OFFSET;
        buf[id..id + name.len()].copy_from_slice(name);
        buf
    }

    /// Pins the two door offsets to LSB's packet-relative writes, minus the
    /// 4-byte sub-packet header this decoder's `body` starts past
    /// (vendor/server/src/map/packets/entity_update.cpp `case MODEL_DOOR`:
    /// `ref<uint16>(0x30) = look.size`, name memcpy'd to 0x34).
    #[test]
    fn door_offsets_map_to_lsb_packet_bytes_0x30_and_0x34() {
        assert_eq!(LookData::LOOK_BODY_OFFSET, 0x30 - 4);
        assert_eq!(LookData::DOOR_ID_BODY_OFFSET, 0x34 - 4);
    }

    #[test]
    fn look_data_decodes_door_fourcc() {
        // Southern San d'Oria's Chocobo Stables door
        // (vendor/server/sql/npc_list.sql, npcid 17719475, look 0x0200…).
        const SANDORIA_STABLES: &[u8; DoorId::LEN] = b"_6ey";

        let buf = door_body(SANDORIA_STABLES);
        let LookData::Door { size, door_id } =
            LookData::decode_char_npc(&buf).expect("MODEL_DOOR look")
        else {
            panic!("look.size 2 must classify as Door");
        };
        assert_eq!(size, MODEL_DOOR);

        let door_id = door_id.expect("a named door carries its FourCC");
        assert_eq!(door_id.bytes(), *SANDORIA_STABLES);
        assert_eq!(door_id.to_string(), "_6ey");

        // The join: the FourCC read little-endian is the MZB `BlockID`, whose
        // first byte is what `MmbPlacement::in_underscore_at_group` tests.
        assert_eq!(door_id.block_id(), u32::from_le_bytes(*SANDORIA_STABLES));
        assert_eq!(door_id.block_id().to_le_bytes()[0], b'_');
    }

    /// The FourCC is written by the `look.size` switch, which sits outside every
    /// `updatemask` branch, so it must survive a body carrying no send flags at
    /// all — unlike the name, which needs UPDATE_NAME.
    #[test]
    fn door_fourcc_survives_an_empty_updatemask() {
        let buf = door_body(b"_6ey");
        assert_eq!(buf[6], 0, "test body sanity: no send flags set");
        assert!(matches!(
            LookData::decode_char_npc(&buf),
            Some(LookData::Door {
                door_id: Some(_),
                ..
            })
        ));
    }

    #[test]
    fn nameless_door_still_classifies_as_a_door() {
        let buf = door_body(b"");
        assert_eq!(
            LookData::decode_char_npc(&buf),
            Some(LookData::Door {
                size: MODEL_DOOR,
                door_id: None,
            })
        );
    }

    /// A body that stops at the look word (a private server sending the short
    /// 0x0E form) must still classify as a door rather than vanish.
    #[test]
    fn door_body_truncated_before_the_fourcc_yields_no_id() {
        let mut buf = vec![0u8; LookData::DOOR_ID_BODY_OFFSET + DoorId::LEN - 1];
        let look = LookData::LOOK_BODY_OFFSET;
        buf[look..look + 2].copy_from_slice(&MODEL_DOOR.to_le_bytes());
        assert_eq!(
            LookData::decode_char_npc(&buf),
            Some(LookData::Door {
                size: MODEL_DOOR,
                door_id: None,
            })
        );
    }

    #[test]
    fn look_data_unknown_sentinel_returns_none() {
        let mut buf = vec![0u8; 0x40];
        buf[0x2C..0x2E].copy_from_slice(&0x00FFu16.to_le_bytes());
        assert_eq!(LookData::decode_char_npc(&buf), None);
    }

    #[test]
    fn look_data_decodes_pc_grapidtbl() {
        let mut buf = vec![0u8; 0x60];
        let off = LookData::CHAR_PC_GRAP_OFFSET;

        buf[off..off + 2].copy_from_slice(&0x0107u16.to_le_bytes());

        let gear: [u16; 8] = [0x111, 0x222, 0x333, 0x444, 0x555, 0x666, 0x777, 0x888];
        for (i, raw) in gear.iter().enumerate() {
            let slot_idx = i + 1;
            let masked = *raw | ((slot_idx as u16) << 12);
            let p = off + 2 * slot_idx;
            buf[p..p + 2].copy_from_slice(&masked.to_le_bytes());
        }
        assert_eq!(
            LookData::decode_char_pc(&buf),
            Some(LookData::Equipped {
                face: 0x07,
                race: 0x01,
                head: 0x111,
                body: 0x222,
                hands: 0x333,
                legs: 0x444,
                feet: 0x555,
                main: 0x666,
                sub: 0x777,
                ranged: 0x888,
            })
        );
    }

    #[test]
    fn look_data_pc_zero_modelid_returns_none() {
        let buf = vec![0u8; 0x60];
        assert_eq!(LookData::decode_char_pc(&buf), None);
    }

    #[test]
    fn look_data_pc_truncated_returns_none() {
        let mut buf = vec![0u8; 0x55];

        buf[LookData::CHAR_PC_GRAP_OFFSET..LookData::CHAR_PC_GRAP_OFFSET + 2]
            .copy_from_slice(&0x0107u16.to_le_bytes());
        assert_eq!(LookData::decode_char_pc(&buf), None);
    }

    fn grap_id_tbl_bytes() -> Vec<u8> {
        let mut tbl = vec![0u8; LookData::GRAP_ID_TBL_LEN];
        let slots: [u16; LookData::GRAP_ID_TBL_SLOTS] = [
            0x0307, 0x1001, 0x2002, 0x3003, 0x4004, 0x5005, 0x6006, 0x7007, 0x8008,
        ];
        for (i, v) in slots.iter().enumerate() {
            tbl[i * 2..i * 2 + 2].copy_from_slice(&v.to_le_bytes());
        }
        tbl
    }

    #[test]
    fn grap_list_and_char_pc_decode_the_same_table() {
        let tbl = grap_id_tbl_bytes();

        let mut grap_list = vec![0u8; LookData::GRAP_LIST_TBL_OFFSET + tbl.len()];
        grap_list[LookData::GRAP_LIST_TBL_OFFSET..].copy_from_slice(&tbl);

        let mut char_pc = vec![0u8; LookData::CHAR_PC_GRAP_OFFSET + tbl.len()];
        char_pc[LookData::CHAR_PC_GRAP_OFFSET..].copy_from_slice(&tbl);

        let expected = LookData::Equipped {
            face: 0x07,
            race: 0x03,
            head: 1,
            body: 2,
            hands: 3,
            legs: 4,
            feet: 5,
            main: 6,
            sub: 7,
            ranged: 8,
        };
        assert_eq!(LookData::decode_grap_list(&grap_list), Some(expected));
        assert_eq!(LookData::decode_char_pc(&char_pc), Some(expected));
    }

    #[test]
    fn a_filled_last_slot_makes_the_first_slot_a_whole_model() {
        const RABBIT_MODEL: u16 = 268;
        let mut tbl = vec![0u8; LookData::GRAP_ID_TBL_LEN];
        tbl[..2].copy_from_slice(&RABBIT_MODEL.to_le_bytes());
        tbl[LookData::GRAP_ID_TBL_LEN - 2..].copy_from_slice(&[0xFF, 0xFF]);
        assert_eq!(
            LookData::decode_grap_list(&tbl),
            Some(LookData::Standard {
                modelid: RABBIT_MODEL
            })
        );
    }

    #[test]
    fn grap_list_zero_slot0_returns_none() {
        let buf = vec![0u8; LookData::GRAP_ID_TBL_LEN];
        assert_eq!(LookData::decode_grap_list(&buf), None);
    }
}

#[cfg(test)]
mod npc_state_tests {
    use super::*;

    #[test]
    fn npc_state_decodes_lsb_general_block_offsets() {
        let mut body = vec![0u8; 0x30];
        body[NpcState::ANIMATION_OFFSET] = 0x21;
        body[NpcState::STATUS_OFFSET] = 0x02;
        body[NpcState::ANIMATIONSUB_OFFSET] = 0x05;
        assert_eq!(
            NpcState::decode_char_npc(&body),
            Some(NpcState {
                animation: 0x21,
                animationsub: 0x05,
                status: 0x02,
            })
        );
    }

    #[test]
    fn npc_state_matches_fireworks_effect_npc() {
        let mut body = vec![0u8; 0x48];
        body[NpcState::ANIMATION_OFFSET] = 0;
        body[NpcState::STATUS_OFFSET] = 2;
        body[NpcState::ANIMATIONSUB_OFFSET] = NpcState::ANIMATIONSUB_SPAWN_FLAG | 1;
        let st = NpcState::decode_char_npc(&body).expect("decode");
        assert_eq!(st.animation, 0);
        assert_eq!(st.status, 2);
        assert_ne!(st.animationsub, 0);
        assert_eq!(st.animationsub & !NpcState::ANIMATIONSUB_SPAWN_FLAG, 1);
    }

    #[test]
    fn npc_state_truncated_returns_none() {
        assert_eq!(NpcState::decode_char_npc(&[0u8; 0x26]), None);
        assert!(NpcState::decode_char_npc(&[0u8; 0x27]).is_some());
    }

    #[test]
    fn npc_state_status_readable_without_general_block() {
        let mut body = vec![0u8; NpcState::STATUS_OFFSET + 1];
        body[NpcState::STATUS_OFFSET] = 3;
        assert_eq!(
            NpcState::decode_char_npc(&body),
            None,
            "full NpcState needs the General block at ANIMATIONSUB_OFFSET"
        );
        assert_eq!(
            NpcState::decode_char_npc_status(&body),
            Some(3),
            "status alone reads from a body reaching only STATUS_OFFSET"
        );

        assert_eq!(
            NpcState::decode_char_npc_status(&[0u8; NpcState::STATUS_OFFSET]),
            None,
            "body not reaching 0x1C yields no status"
        );
    }

    #[test]
    fn npc_state_char_pc_reads_only_animation() {
        const DEATH: u8 = 3;
        let mut body = vec![0u8; PosHead::SIZE];
        body[NpcState::ANIMATION_OFFSET] = DEATH;
        // Bytes that are status/animationsub for CHAR_NPC are PC bitfield bits
        // here; decode_char_pc must ignore them.
        body[NpcState::STATUS_OFFSET] = 0xFF;
        let st = NpcState::decode_char_pc(&body).expect("decode");
        assert_eq!(st.animation, DEATH);
        assert_eq!(st.status, 0);
        assert_eq!(st.animationsub, 0);
    }

    #[test]
    fn npc_state_char_pc_truncated_returns_none() {
        assert_eq!(
            NpcState::decode_char_pc(&[0u8; NpcState::ANIMATION_OFFSET]),
            None
        );
        assert!(NpcState::decode_char_pc(&[0u8; NpcState::ANIMATION_OFFSET + 1]).is_some());
    }
}

#[cfg(test)]
mod pos_head_tests {
    use super::*;
    use crate::map::s2c;

    #[test]
    fn pos_head_minimal_decode() {
        let mut buf = vec![0u8; PosHead::SIZE];
        buf[0..4].copy_from_slice(&0xDEAD_BEEFu32.to_le_bytes());
        buf[4..6].copy_from_slice(&0x0042u16.to_le_bytes());
        buf[6] = 0b0000_0001;
        buf[7] = 64;
        buf[8..12].copy_from_slice(&123.5f32.to_le_bytes());
        buf[12..16].copy_from_slice(&(-12.0f32).to_le_bytes());
        buf[16..20].copy_from_slice(&7.25f32.to_le_bytes());
        buf[24] = 25;
        buf[25] = 25;
        buf[26] = 100;
        buf[27] = 1;

        let h = PosHead::decode(&buf).unwrap();
        assert_eq!(h.unique_no, 0xDEAD_BEEF);
        assert_eq!(h.act_index, 0x42);
        assert_eq!(h.send_flag, 1);
        assert_eq!(h.dir, 64);
        assert_eq!(h.x, 123.5);
        assert_eq!(h.z, -12.0);
        assert_eq!(h.y, 7.25);
        assert_eq!(h.speed, 25);
        assert_eq!(h.speed_base, 25);
        assert_eq!(h.hpp, 100);
    }

    #[test]
    fn char_pc_mount_index_reads_flags6_and_needs_the_general_block() {
        // Flags6.MountIndex is bits 4..11; GateId occupies the low nibble and must
        // not bleed in (flags6_t, vendor/server/src/map/packets/char_update.cpp).
        const GATE_ID_MASK: u32 = (1 << PosHead::MOUNT_INDEX_SHIFT) - 1;
        let mut buf = vec![0u8; PosHead::FLAGS6_OFFSET + 4];
        let flags6 = (u32::from(34u8) << PosHead::MOUNT_INDEX_SHIFT) | GATE_ID_MASK;
        buf[PosHead::FLAGS6_OFFSET..PosHead::FLAGS6_OFFSET + 4]
            .copy_from_slice(&flags6.to_le_bytes());
        assert_eq!(PosHead::mount_index(&buf), Some(34));

        // A position-only update stops before Flags6.
        let short = vec![0u8; PosHead::SIZE_WITH_BT_TARGET];
        assert_eq!(PosHead::mount_index(&short), None);
    }

    /// A body that stops before the field gives no answer.
    #[test]
    fn char_pc_monstrosity_reads_the_flags_word() {
        // MonstrosityFlags is the int16 at body 0x3A; LSB writes `0x8000 | Species`
        // when monstrosity, else leaves it 0. Any
        // non-zero value means "is a monstrosity" to retail's nameplate.
        let mut buf = vec![0u8; PosHead::MONSTROSITY_FLAGS_OFFSET + 2];
        assert_eq!(
            PosHead::monstrosity(&buf),
            Some(MonstrosityPlate::default())
        );

        // The 0x8000 high bit LSB always sets, with the species in the low bits.
        buf[PosHead::MONSTROSITY_FLAGS_OFFSET..].copy_from_slice(&0x8005u16.to_le_bytes());
        let plate = PosHead::monstrosity(&buf).expect("word present");
        assert!(plate.is_monstrosity());
        assert_eq!(plate.species(), Some(5));
        assert_eq!(plate.name_words, [0; 2]);

        buf.extend([3, 7]);
        assert_eq!(
            PosHead::monstrosity(&buf).map(|p| p.name_words),
            Some([3, 7])
        );

        let short = vec![0u8; PosHead::SIZE_WITH_BT_TARGET];
        assert_eq!(PosHead::monstrosity(&short), None);
    }

    /// Captured 0x00D bodies, cut after the costume field
    /// (docs/costume-packet-fields-paired-implement-084c-w108-20261224.json).
    #[test]
    fn char_pc_costume_id_reads_the_captured_packets() {
        let body = |hex: &str| -> Vec<u8> {
            (0..hex.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
                .collect()
        };
        for (hex, costume) in [
            (
                "08000000010414000000000000000000000000000000000000006400000200000000000000018000000000000000",
                0,
            ),
            (
                "08000000010414000000000000000000000000000000000000006400000200000000000000018000000000001f00",
                31,
            ),
            (
                "08000000010414000000000000000000000000000000000000006400000200000000000000018000000000000c01",
                268,
            ),
            // Position-only update (send flag 0x01) while walking under costume 31.
            (
                "08000000010401e1e9e6fa4200000080feecaa420000000032320000000000000000000000000000000000001f00",
                31,
            ),
        ] {
            assert_eq!(PosHead::pc_costume_id(&body(hex)), Some(costume), "{hex}");
        }
        assert_eq!(PosHead::pc_costume_id(&[0u8; 44]), None);
    }

    #[test]
    fn pos_head_truncated_errors() {
        let buf = vec![0u8; PosHead::SIZE - 1];
        assert!(matches!(
            PosHead::decode(&buf),
            Err(DecodeError::Truncated(_, _))
        ));
    }

    #[test]
    fn pos_head_extracts_bt_target_id_when_present() {
        let mut buf = vec![0u8; PosHead::SIZE_WITH_BT_TARGET];
        buf[0..4].copy_from_slice(&0xCAFE_F00Du32.to_le_bytes());
        buf[40..44].copy_from_slice(&0xDEAD_BEEFu32.to_le_bytes());
        let h = PosHead::decode(&buf).unwrap();
        assert_eq!(h.unique_no, 0xCAFE_F00D);
        assert_eq!(h.bt_target_id, 0xDEAD_BEEF);
    }

    #[test]
    fn pos_head_extracts_facetarget_from_flags0() {
        // facetarget occupies Flags0 bits 17..31; targid 0x1A2 must round-trip
        // and not bleed into the low MovTime/RunMode/GroundFlag/KingFlag bits.
        const BELOW_FACETARGET_MASK: u32 = (1 << PosHead::FACETARGET_SHIFT) - 1;
        let mut buf = vec![0u8; PosHead::SIZE_WITH_BT_TARGET];
        let flags0 = (0x01A2u32 << PosHead::FACETARGET_SHIFT) | BELOW_FACETARGET_MASK;
        buf[20..24].copy_from_slice(&flags0.to_le_bytes());
        let h = PosHead::decode(&buf).unwrap();
        assert_eq!(h.facetarget(), 0x01A2);
    }

    #[test]
    fn pos_head_zero_flags0_has_no_facetarget() {
        let buf = vec![0u8; PosHead::SIZE];
        let h = PosHead::decode(&buf).unwrap();
        assert_eq!(h.facetarget(), 0);
    }

    #[test]
    fn pos_head_server_height_bit_is_flags0_bit_15() {
        // Bastok Mines Mandragora: moving 0x8001 (vendor/server/data/zones/bastok_mines/npcs.yaml).
        let mut buf = vec![0u8; PosHead::SIZE];
        buf[20..24].copy_from_slice(&0x8001u32.to_le_bytes());
        let h = PosHead::decode(&buf).unwrap();
        assert!(h.keeps_server_height());
        assert_eq!(h.mov_time(), 1);
        buf[20..24].copy_from_slice(&0x1FFFu32.to_le_bytes());
        assert!(!PosHead::decode(&buf).unwrap().keeps_server_height());
    }

    #[test]
    fn pos_head_mov_time_is_flags0_low_13_bits() {
        // LSB's moving u16 (entity_update.cpp CEntityUpdatePacket::updateWith) carries MovTime
        // in its low 13 bits;
        // a value at the top of the counter's range must decode without bleeding into
        // facetarget.
        const FACETARGET_SAMPLE: u32 = 0x01A2;
        // vendor/server/src/map/ai/helpers/pathfind/pathfind.cpp StepTo: the per-step MovTime increment.
        const PATHFIND_STEP_MOV_TIME: u32 = 0x35;
        let mut buf = vec![0u8; PosHead::SIZE];
        let flags0 = (FACETARGET_SAMPLE << PosHead::FACETARGET_SHIFT) | PosHead::MOV_TIME_MASK;
        buf[20..24].copy_from_slice(&flags0.to_le_bytes());
        let h = PosHead::decode(&buf).unwrap();
        assert_eq!(u32::from(h.mov_time()), PosHead::MOV_TIME_MASK);
        assert_eq!(
            u32::from(h.facetarget()),
            FACETARGET_SAMPLE,
            "MovTime must not bleed into facetarget"
        );

        let mut buf = vec![0u8; PosHead::SIZE];
        buf[20..24].copy_from_slice(&PATHFIND_STEP_MOV_TIME.to_le_bytes());
        assert_eq!(
            u32::from(PosHead::decode(&buf).unwrap().mov_time()),
            PATHFIND_STEP_MOV_TIME
        );
    }

    #[test]
    fn the_radius_byte_sits_at_its_own_offset_in_each_update() {
        let mut body = [0u8; 0x40];
        body[0x3F] = 4;
        body[0x21] = 9;
        assert_eq!(PosHead::pc_model_radius(&body), Some(4));
        assert_eq!(PosHead::npc_model_radius(&body), Some(9));
        assert_eq!(PosHead::pc_model_radius(&body[..0x3F]), None);
    }

    #[test]
    fn decode_char_npc_extracts_claim_id() {
        let mut buf = vec![0u8; PosHead::SIZE_WITH_BT_TARGET];
        buf[0..4].copy_from_slice(&0xAABB_CCDDu32.to_le_bytes());
        buf[4..6].copy_from_slice(&0x07F0u16.to_le_bytes());
        buf[40..44].copy_from_slice(&0x0123_4567u32.to_le_bytes());
        let (head, claim_id) = PosHead::decode_char_npc(&buf).unwrap();
        assert_eq!(head.unique_no, 0xAABB_CCDD);
        assert_eq!(head.act_index, 0x07F0);
        assert_eq!(claim_id, 0x0123_4567);
    }

    #[test]
    fn decode_char_npc_unclaimed_yields_zero_claim() {
        let buf = vec![0u8; PosHead::SIZE];
        let (_, claim_id) = PosHead::decode_char_npc(&buf).unwrap();
        assert_eq!(claim_id, 0);
    }

    #[test]
    fn pos_head_legacy_40_byte_body_yields_zero_bt_target() {
        let buf = vec![0u8; PosHead::SIZE];
        let h = PosHead::decode(&buf).unwrap();
        assert_eq!(h.bt_target_id, 0);
    }

    fn char_npc_body(act_index: u16, send_flag: u8, look_kind: u16, len: usize) -> Vec<u8> {
        let mut buf = vec![0u8; len];
        buf[4..6].copy_from_slice(&act_index.to_le_bytes());
        buf[6] = send_flag;
        buf[0x2C..0x2E].copy_from_slice(&look_kind.to_le_bytes());
        buf
    }

    #[test]
    fn char_npc_gate_rejects_send_flag_zero_and_ignored_act_index_ranges() {
        for act_index in [0, 0x3FF, 0x700, 0x8FF] {
            assert!(PosHead::accepts_char_npc(act_index, 0x08), "{act_index:#x}");
        }
        assert!(!PosHead::accepts_char_npc(0x100, 0));
        for act_index in [0x400, 0x500, 0x6FF, 0x900, 0xFFF] {
            assert!(
                !PosHead::accepts_char_npc(act_index, 0x08),
                "{act_index:#x}"
            );
        }

        let mut buf = char_npc_body(0x500, 0x08, 0, 0x40);
        buf[0x30..0x36].copy_from_slice(b"Turner");
        assert!(PosHead::try_extract_name(s2c::CHAR_NPC, &buf).is_none());
    }

    #[test]
    fn try_extract_name_rule_a_reads_the_dynamic_standard_name() {
        for kind in [0u16, 1, 5, 6, 7] {
            let mut buf = char_npc_body(0x7D0, 0x08, kind, 0x40);
            buf[0x30..0x30 + 9].copy_from_slice(b"Sigli-Sea");
            assert_eq!(
                PosHead::try_extract_name(s2c::CHAR_NPC, &buf).as_deref(),
                Some("Sigli-Sea"),
                "kind {kind}"
            );
        }
        let mut door = char_npc_body(0x7D0, 0x08, 2, 0x40);
        door[0x30..0x36].copy_from_slice(b"Turner");
        assert!(PosHead::try_extract_name(s2c::CHAR_NPC, &door).is_none());
    }

    #[test]
    fn try_extract_name_rule_a_empty_field_is_an_empty_name() {
        let buf = char_npc_body(0x7D0, 0x08, 0, 0x40);
        assert_eq!(
            PosHead::try_extract_name(s2c::CHAR_NPC, &buf).as_deref(),
            Some("")
        );
    }

    #[test]
    fn try_extract_name_rule_d_renames_a_static_actor_from_the_marker_slot() {
        let mut buf = char_npc_body(0x3E8, 0x08, 0, 68);
        buf[0x30] = 0x01;
        buf[0x31..0x31 + 12].copy_from_slice(b"Big Bad Bee\0");
        assert_eq!(
            PosHead::try_extract_name(s2c::CHAR_NPC, &buf).as_deref(),
            Some("Big Bad Bee")
        );
    }

    #[test]
    fn try_extract_name_rule_d_keeps_up_to_24_bytes() {
        let name = b"ABCDEFGHIJKLMNOPQRSTUVWX";
        let mut buf = char_npc_body(0x3E9, 0x08, 0, 0x60);
        buf[0x30] = 0x01;
        buf[0x31..0x31 + name.len()].copy_from_slice(name);
        assert_eq!(
            PosHead::try_extract_name(s2c::CHAR_NPC, &buf).as_deref(),
            Some(std::str::from_utf8(name).unwrap())
        );
        buf[0x31 + name.len()] = b'Y';
        assert_eq!(
            PosHead::try_extract_name(s2c::CHAR_NPC, &buf).as_deref(),
            Some(std::str::from_utf8(name).unwrap())
        );
    }

    #[test]
    fn try_extract_name_ignores_a_plain_static_name_at_0x34() {
        let mut buf = char_npc_body(0x3E8, 0x08, 0, 0x40);
        buf[0x30..0x36].copy_from_slice(b"Turner");
        assert!(PosHead::try_extract_name(s2c::CHAR_NPC, &buf).is_none());
    }

    #[test]
    fn try_extract_name_returns_none_without_update_name() {
        let mut buf = char_npc_body(0x3E8, 0, 0, 0x40);
        buf[0x30..0x35].copy_from_slice(b"Junk!");
        assert!(PosHead::try_extract_name(s2c::CHAR_NPC, &buf).is_none());
    }

    #[test]
    fn try_extract_name_char_pc_uses_fixed_offset_with_send_flag() {
        use crate::map::s2c;

        let mut buf = vec![0u8; 0x60];
        buf[6] = 0x08;
        buf[0x56..0x56 + 6].copy_from_slice(b"Cleric");
        let name = PosHead::try_extract_name(s2c::CHAR_PC, &buf);
        assert_eq!(name.as_deref(), Some("Cleric"));
    }

    #[test]
    fn try_extract_name_char_pc_rejects_when_send_flag_clear() {
        use crate::map::s2c;

        let mut buf = vec![0u8; 0x60];
        buf[6] = 0x01;
        buf[0x56..0x56 + 6].copy_from_slice(b"Junked");
        assert!(PosHead::try_extract_name(s2c::CHAR_PC, &buf).is_none());
    }

    /// Rule B and C layout: a look kind 1 (equipped) update carries its name at
    /// packet 0x44, after the look block, without requiring the 0x18 marker
    /// (docs/lock-bundle-ak76-0x00e-long-name-paired-observations-20261204-w48.json).
    fn equipped_name_body(act_index: u16, name: &[u8]) -> Vec<u8> {
        let mut buf = char_npc_body(act_index, 0x57, 1, 0x54);
        buf[0x30..0x40].copy_from_slice(&[0x11u8; 0x10]);
        buf[0x40..0x40 + name.len()].copy_from_slice(name);
        buf
    }

    #[test]
    fn try_extract_name_rule_b_reads_the_dynamic_equipped_slot_without_a_marker() {
        let buf = equipped_name_body(0x7F0, b"Ranger Trust\0");
        assert_eq!(
            PosHead::try_extract_name(s2c::CHAR_NPC, &buf).as_deref(),
            Some("Ranger Trust")
        );
    }

    #[test]
    fn try_extract_name_rule_b_needs_the_name2_flag() {
        let mut buf = equipped_name_body(0x7F0, b"Ranger Trust\0");
        buf[6] &= !PosHead::SEND_NAME2;
        assert!(PosHead::try_extract_name(s2c::CHAR_NPC, &buf).is_none());
    }

    #[test]
    fn try_extract_name_rule_c_reads_a_static_equipped_name_at_0x44() {
        let buf = equipped_name_body(0x3E8, b"RuleCname\0");
        assert_eq!(
            PosHead::try_extract_name(s2c::CHAR_NPC, &buf).as_deref(),
            Some("RuleCname")
        );

        let mut empty = equipped_name_body(0x3E8, b"\0");
        empty[0x40] = 0x20;
        assert!(PosHead::try_extract_name(s2c::CHAR_NPC, &empty).is_none());
    }

    #[test]
    fn try_extract_name_rule_f_leaves_dynamic_updates_without_a_name_unchanged() {
        let mut door = char_npc_body(0x7D1, 0x08, 2, 0x40);
        door[0x30..0x36].copy_from_slice(b"Turner");
        assert!(PosHead::try_extract_name(s2c::CHAR_NPC, &door).is_none());

        let plain = char_npc_body(0x7D1, 0x01, 0, 0x40);
        assert!(PosHead::try_extract_name(s2c::CHAR_NPC, &plain).is_none());
    }
}

#[cfg(test)]
mod char_sync_tests {
    use super::*;

    /// Pins the 2F-unlock byte to LSB's full-packet offset 0x27 minus the 4-byte
    /// sub-packet header (vendor/server/src/map/packets/char_sync.cpp CCharSyncPacket::CCharSyncPacket).
    #[test]
    fn char_sync_2f_flag_sits_at_lsb_packet_byte_0x27() {
        assert_eq!(CharSync::MH_2F_UNLOCKED_OFFSET, 0x27 - 4);
    }

    #[test]
    fn a_personal_chocobo_takes_its_colour_and_parts_from_the_server_bit_fields() {
        // `ChocoboCustomProperties`: largeBeak bit 0, largeTalons bit 3, fullTail bit 6 and
        // colour from bit 9.
        const GREEN: u32 = 4;
        let looks = 1 | 1 << 3 | 1 << 6 | GREEN << 9 | 80 << 12;
        let mut body = vec![0u8; 0x38];
        body[0x1C..0x20].copy_from_slice(&(2u32 << 5).to_le_bytes());
        body[0x30..0x34].copy_from_slice(&looks.to_le_bytes());
        let words = PosHead::pc_chocobo_words(&body).unwrap();
        assert_eq!(
            words,
            ChocoboWords {
                index: 2,
                properties: [looks, 0]
            }
        );
        assert_eq!(
            words.personal_parts(),
            Some(ChocoboParts {
                race: 36,
                models: [1, 7, 1, 0, 1]
            })
        );
        // A rented chocobo (index 1) keeps its default look, also with the Noble Chocobo's bit.
        assert_eq!(ChocoboWords { index: 1, ..words }.personal_parts(), None);
        let noble = ChocoboWords {
            index: 4,
            properties: [0, 1],
        };
        assert_eq!(ChocoboWords { index: 1, ..noble }.personal_parts(), None);
        for index in 2..=4 {
            assert_eq!(
                ChocoboWords { index, ..noble }.personal_parts(),
                Some(ChocoboParts {
                    race: 32,
                    models: [3, 3, 3, 1, 3],
                })
            );
        }
        assert_eq!(PosHead::pc_chocobo_words(&body[..0x37]), None);
    }

    #[test]
    fn char_sync_reads_the_level_sync_icon_bit() {
        let mut body = vec![0u8; 0x24];
        body[0] = CharSync::SUB_TYPE;
        assert_eq!(CharSync::decode(&body).unwrap().level_sync, Some(false));
        body[0x0C] = 0x06;
        assert_eq!(CharSync::decode(&body).unwrap().level_sync, Some(true));
        assert_eq!(CharSync::decode(&body[..8]).unwrap().level_sync, None);
    }

    #[test]
    fn char_sync_decodes_ids() {
        let mut buf = vec![0u8; CharSync::SIZE];
        buf[0] = 0x02;
        buf[1] = 0x09;
        buf[2..4].copy_from_slice(&0x07F0u16.to_le_bytes());
        buf[4..8].copy_from_slice(&0x0123_4567u32.to_le_bytes());

        let sync = CharSync::decode(&buf).unwrap();
        assert_eq!(sync.targid, 0x07F0);
        assert_eq!(sync.id, 0x0123_4567);
        assert_eq!(
            sync.mh_2f_unlocked, None,
            "minimal body does not reach the 2F byte"
        );
    }

    /// Two server bodies: one sent inside another character's Mog House,
    /// one inside the player's own.
    #[test]
    fn char_sync_reads_the_mog_house_owner_and_the_open_byte() {
        let bytes = |hex: &str| -> Vec<u8> {
            (0..hex.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
                .collect()
        };
        let guest_body =
            bytes("020900040700000000000000000000000000000000000000000000000100000000010000");
        let own_body =
            bytes("020900040700000000000000000000000000000000000000000000000000000000010000");
        let guest = CharSync::decode(&guest_body).unwrap();
        let own = CharSync::decode(&own_body).unwrap();
        assert_eq!((guest.id, guest.targid), (7, 0x0400));
        assert_eq!(guest.mog_house_guest, Some(true));
        assert_eq!(own.mog_house_guest, Some(false));
        assert_eq!(own.mog_house_open, Some(false));

        let mut opened = own_body.clone();
        opened[CharSync::MOG_HOUSE_OPEN_OFFSET] = 1;
        let opened = CharSync::decode(&opened).unwrap();
        assert_eq!(opened.mog_house_open, Some(true));
        assert_eq!(opened.mog_house_guest, Some(false));
        assert_eq!(opened.mh_2f_unlocked, own.mh_2f_unlocked);

        let mut round_owner_id = own_body;
        round_owner_id[CharSync::MOG_HOUSE_OWNER_OFFSET + 1] = 1;
        let round_owner_id = CharSync::decode(&round_owner_id).unwrap();
        assert_eq!(round_owner_id.mog_house_guest, Some(true));

        let mut short = vec![0u8; 8];
        short[0] = CharSync::SUB_TYPE;
        let short = CharSync::decode(&short).unwrap();
        assert_eq!((short.mog_house_guest, short.mog_house_open), (None, None));
    }

    #[test]
    fn char_sync_reads_mh_2f_unlock_bit() {
        // char_sync.cpp builds a 0x28-byte packet → 0x24-byte body.
        let mut buf = vec![0u8; 0x24];
        buf[0] = CharSync::SUB_TYPE;
        buf[4..8].copy_from_slice(&0x0123_4567u32.to_le_bytes());

        let sync = CharSync::decode(&buf).unwrap();
        assert_eq!(sync.mh_2f_unlocked, Some(false));

        buf[CharSync::MH_2F_UNLOCKED_OFFSET] = 1;
        let sync = CharSync::decode(&buf).unwrap();
        assert_eq!(sync.mh_2f_unlocked, Some(true));
        for (flags, expected) in [(2, false), (0x80, false), (0xFE, false), (0xFF, true)] {
            buf[CharSync::MH_2F_UNLOCKED_OFFSET] = flags;
            assert_eq!(
                CharSync::decode(&buf).unwrap().mh_2f_unlocked,
                Some(expected)
            );
        }
    }
}

#[cfg(test)]
mod entity_set_name_tests {
    use super::*;

    #[test]
    fn entity_set_name_decodes_trust_name() {
        let mut buf = vec![0u8; 0x28];
        buf[0] = 0x03;
        buf[1] = 0x05;
        buf[2..4].copy_from_slice(&0x07F2u16.to_le_bytes());
        buf[4..8].copy_from_slice(&0x0123_45F2u32.to_le_bytes());
        buf[8..10].copy_from_slice(&0x0042u16.to_le_bytes());
        buf[0x10..0x10 + 13].copy_from_slice(b"Mihli Aliapoh");

        let ent = EntitySetName::decode(&buf).unwrap();
        assert_eq!(ent.targid, 0x07F2);
        assert_eq!(ent.id, 0x0123_45F2);
        assert_eq!(ent.master_targid, 0x0042);
        assert_eq!(ent.name.as_deref(), Some("Mihli Aliapoh"));
    }

    #[test]
    fn entity_set_name_short_name_rejected() {
        let mut buf = vec![0u8; 0x28];
        buf[0] = 0x03;
        buf[4..8].copy_from_slice(&0x42u32.to_le_bytes());
        buf[0x10..0x10 + 2].copy_from_slice(b"Mi");

        let ent = EntitySetName::decode(&buf).unwrap();
        assert!(ent.name.is_none());
    }

    #[test]
    fn entity_set_name_truncated_errors() {
        let buf = vec![0u8; EntitySetName::SIZE - 1];
        assert!(matches!(
            EntitySetName::decode(&buf),
            Err(DecodeError::Truncated(_, _))
        ));
    }
}

#[cfg(test)]
mod pet_sync_tests {
    use super::*;

    #[test]
    fn pet_sync_decodes_full_pet_record() {
        let mut buf = vec![0u8; 0x28];
        buf[0] = 0x04;
        buf[2..4].copy_from_slice(&0x0001u16.to_le_bytes());
        buf[4..8].copy_from_slice(&0x0010_0001u32.to_le_bytes());
        buf[8..10].copy_from_slice(&0x07A5u16.to_le_bytes());
        buf[0x0A] = 87;
        buf[0x0B] = 60;
        buf[0x0C..0x0E].copy_from_slice(&1234u16.to_le_bytes());
        buf[0x10..0x14].copy_from_slice(&0xDEAD_BEEFu32.to_le_bytes());
        buf[0x14..0x14 + 11].copy_from_slice(b"Crab Family");

        let pet = PetSync::decode(&buf).unwrap();
        assert_eq!(pet.owner_targid, 0x0001);
        assert_eq!(pet.owner_id, 0x0010_0001);
        assert_eq!(pet.pet_targid, 0x07A5);
        assert_eq!(pet.hp_pct, 87);
        assert_eq!(pet.mp_pct, 60);
        assert_eq!(pet.tp, 1234);
        assert_eq!(pet.bt_target_id, 0xDEAD_BEEF);
        assert_eq!(pet.name.as_deref(), Some("Crab Family"));
    }

    #[test]
    fn pet_sync_despawn_variant_skips_pet_fields() {
        let mut buf = vec![0u8; 0x18];
        buf[0] = 0x04;
        buf[2..4].copy_from_slice(&0x0001u16.to_le_bytes());
        buf[4..8].copy_from_slice(&0x0010_0001u32.to_le_bytes());

        let pet = PetSync::decode(&buf).unwrap();
        assert_eq!(pet.owner_targid, 0x0001);
        assert_eq!(pet.owner_id, 0x0010_0001);
        assert_eq!(pet.pet_targid, 0);
        assert_eq!(pet.hp_pct, 0);
        assert!(pet.name.is_none());
    }

    #[test]
    fn pet_sync_truncated_below_owner_header_errors() {
        let buf = vec![0u8; PetSync::DESPAWN_SIZE - 1];
        assert!(matches!(
            PetSync::decode(&buf),
            Err(DecodeError::Truncated(_, _))
        ));
    }
}

#[cfg(test)]
mod transport_tests {
    use super::LookData;

    #[test]
    fn transport_binary_words_preserve_zero_and_partial_presence() {
        const MODEL: usize = 44;
        const SELECTOR: usize = 48;
        const START: usize = 52;
        const TRAVEL: usize = 56;
        const FULL: usize = 57;
        const STAMP: u32 = 0x1200_3400;
        const TRAVEL_SECS: u8 = 8;
        for size in [
            ffxi_vocab::transport::MODEL_ELEVATOR,
            ffxi_vocab::transport::MODEL_SHIP,
        ] {
            let elevator = size == ffxi_vocab::transport::MODEL_ELEVATOR;
            let mut body = [0u8; FULL];
            body[MODEL..MODEL + 2].copy_from_slice(&size.to_le_bytes());
            body[SELECTOR..SELECTOR + 4].copy_from_slice(b"@6l0");
            body[START..START + 4].copy_from_slice(&STAMP.to_le_bytes());
            body[TRAVEL] = TRAVEL_SECS;
            for length in 0..=FULL {
                let decoded = LookData::decode_char_npc(&body[..length]);
                if length < SELECTOR {
                    assert_eq!(decoded, None);
                } else {
                    assert_eq!(
                        decoded,
                        Some(LookData::Transport {
                            size,
                            model_id: (length >= START).then_some(u32::from_le_bytes(*b"@6l0")),
                            animation_start: (length >= TRAVEL).then_some(STAMP),
                            travel_secs: (elevator && length == FULL).then_some(TRAVEL_SECS),
                        }),
                        "size {size} length {length}"
                    );
                }
            }
            body[SELECTOR..].fill(0);
            assert_eq!(
                LookData::decode_char_npc(&body),
                Some(LookData::Transport {
                    size,
                    model_id: Some(0),
                    animation_start: Some(0),
                    travel_secs: elevator.then_some(0),
                })
            );
        }
    }
}

#[cfg(test)]
mod npc_motion_tests {
    use super::*;

    #[test]
    fn model_variant_two_comes_from_the_ordinary_npc_family_only() {
        for (monster, pet, family, expected) in [
            (false, false, 2u32, true),
            (false, false, 1, false),
            (false, false, 3, false),
            (true, false, 2, false),
            (false, true, 2, false),
        ] {
            let mut body = [0u8; 44];
            body[28..32].copy_from_slice(&u32::from(monster).to_le_bytes());
            body[36..40].copy_from_slice(&((family << 16) | (u32::from(pet) << 26)).to_le_bytes());
            let head = PosHead::decode(&body).unwrap();
            assert_eq!(
                CharFlags::from_pos_head(&head, None).motion_variant_two,
                expected
            );
        }
    }

    #[test]
    fn ordinary_npc_motion_family_does_not_reinterpret_monster_or_pet_bits() {
        for (monster, pet, family, expected) in [
            (false, false, 1u32, true),
            (false, false, 0, false),
            (false, false, 2, false),
            (true, false, 1, false),
            (false, true, 1, false),
        ] {
            let mut body = [0u8; 44];
            body[28..32].copy_from_slice(&u32::from(monster).to_le_bytes());
            body[36..40].copy_from_slice(&((family << 16) | (u32::from(pet) << 26)).to_le_bytes());
            let head = PosHead::decode(&body).unwrap();
            assert_eq!(CharFlags::from_pos_head(&head, None).npc_motion, expected);
        }
    }
}
