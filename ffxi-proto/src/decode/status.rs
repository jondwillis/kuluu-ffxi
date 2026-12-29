use super::*;
use crate::s2c_layout::clistatus as lsb;

/// s2c 0x037 GP_SERV_SERVERSTATUS (char status).
/// Effect slots require their complete source prefix; an incomplete tail leaves that field unknown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CharStatus {
    pub unique_no: u32,
    /// Ordered effect slots from a complete source; outer None means unknown.
    /// Only decoded 255 becomes an empty slot; zero remains a present ID.
    pub self_effects: Option<[Option<u16>; 32]>,
    pub hpp: u8,
    pub dead_counter1: u32,
    pub dead_counter2: u32,
    /// The self player's animation byte (ANIMATIONTYPE); see [`animation`]. Mirrors the
    /// `server_status` that 0x0D broadcasts for other players.
    pub server_status: u8,
    /// Seconds the client waits before it requests a hook check. Only meaningful while
    /// `server_status` is a fishing start. 0 if the packet was truncated before this field.
    pub fishing_timer: u16,
    /// Movement speed, 0 while bound
    /// (vendor/server/src/map/packets/char_status.cpp `Flags1.Speed`).
    pub speed: u16,
    /// `Flags1.FreezeFlag`: the server holds the player in place, as it does
    /// while a treasure chest opens. The reference closes open menus and
    /// ignores the menu and movement keys while it is set.
    pub frozen: bool,
    /// `Flags1.CharmFlag`: the server has charmed the player
    /// (vendor/server/src/map/packets/char_status.cpp).
    pub charmed: bool,
    /// `Flags1.InvisFlag`: the own character is GM hidden or under an
    /// Invisible effect (vendor/server/src/map/packets/char_status.cpp).
    /// Self never receives its own 0x0D, so this is the only channel for it.
    pub invis: bool,
    /// `Flags0.HideFlag`: the server hides the own character from the player, as it
    /// does while an event it started as hidden runs
    /// (docs/event-own-character-hide-reference-implement-084c-w384-20261225.json).
    pub hide_flag: bool,
    /// `MOUNTTYPE` of the mount being ridden, 0 when not mounted *and* when the
    /// mount is a plain chocobo — both are `MOUNT_CHOCOBO`. Read `server_status`
    /// through [`animation::is_mounted`] to tell those apart.
    /// `packet->mount_id` in CCharStatusPacket's constructor,
    /// vendor/server/src/map/packets/char_status.cpp.
    pub mount_id: u8,
    /// The allegiance byte retail's own nameplate keys off for self:
    /// `Flags2.BallistaFlg`. LSB writes `PChar->allegiance` there and ORs in the
    /// belligerence bit (0x08) while a monstrosity is outside the Ferretory, so 8/9
    /// are MOB/PLAYER | belligerent. Self never receives its own 0x0D —
    /// `CZoneEntities::UpdateEntityPacket` skips the sender
    /// (vendor/server/src/map/zone_entities.cpp) — this packet is the only channel.
    /// vendor/server/src/map/packets/char_status.cpp.
    pub allegiance: u8,
    /// Gate Breach of the player in a Conflict match (packet byte 0x2E bit 0),
    /// which `<gatebreach>` reads.
    pub gate_breach: bool,
    /// Self BallistaInfo (body 0x35, packet byte 0x39), which selects the team colour and
    /// glyph ahead of the allegiance (docs/conflict-nameplate-colour-research-20261202.md F3).
    /// LSB writes its allegiance there.
    pub ballista_info: u8,
    /// Self New Adventurer marker: `Flags3.NewCharacterFlag`
    /// (vendor/server/src/map/packets/char_status.cpp). Retail stores it in the
    /// same actor bit that 0x0D's `flags3::NEW_CHARACTER` feeds for other players
    /// (research/XIClient/src/XIClient/source/Game/Net/Packets/s2c/0x037.cpp
    /// `Field38Flags.BIT_3`).
    pub new_character: bool,
    /// Self mentor marker: the bit after `NewCharacterFlag` in the same flags
    /// byte, set while `/mentor` is on. Self never receives its own 0x0D, so
    /// this is the only channel for the player's own plate.
    pub mentor: bool,
    /// `Flags0.Chocobo_Index`, bits 13..15 of the word at body 0x24, which `/dig`
    /// reads. LSB names it and always sends 0 (vendor/server/src/map/packets/char_status.cpp).
    pub chocobo_index: u8,
    /// Bit 5 of the flags word at body 0x24. The pinned reference's packets
    /// carried it while `/anon` was on
    /// (docs/social-status-observations.json).
    pub anonymous: bool,
    /// Bit 7 of the same word, carried while `/away` was on.
    pub away: bool,
    /// Self visible GM level, `Flags0.GmLevel` (bits 29..31 of the word at
    /// body 0x24, char_status.cpp). Self never receives its own 0x0D, so this
    /// is the only channel for the own plate's GM colour and badge.
    pub gm_level: u8,
    /// `Flags1.GmIconFlag` (bit 31 of the word at body 0x28): hides the GM badge.
    pub gm_icon: bool,
    /// Self job-master stars: `Flags4.JobMasterFlag` (bit 7 of the byte at
    /// body 0x54, packet offset 0x58), the self counterpart of 0x0D's
    /// `Flags4.JobMasterFlag` (vendor/server/src/map/packets/char_status.cpp).
    /// Self never receives its own 0x0D, so this is the only channel for the
    /// own plate's three-star crown.
    pub job_master_display: bool,
    /// Self bazaar sack: `Flags1.BazaarFlag`, set while the player's own bazaar has a priced
    /// item (vendor/server/src/map/packets/char_status.cpp). Self never receives its own 0x0D,
    /// so this is the only channel for the own plate's sack.
    pub bazaar: bool,
    /// The Costume model id of the player, 0 without a costume (body 0x40). 0 when the body
    /// stops short of it
    /// (docs/costume-packet-fields-paired-implement-084c-w108-20261224.json).
    pub costume_id: u16,
    /// `Flags0.LinkShellFlag`: the own character wears a linkshell in slot 1. Self never
    /// receives its own 0x0D, so this is the only channel for its pearl icon.
    pub linkshell: bool,
    /// The equipped linkshell's pearl colour, the `r`, `g` and `b` bytes after
    /// `server_status`, in the expansion 0x0D carries. Meaningless unless `linkshell` is set.
    pub linkshell_color: [u8; 3],
}

impl CharStatus {
    /// The player's radius byte, in tenths of a yalm (packet byte 0x59,
    /// vendor/server/src/map/packets/char_status.cpp `model_hitbox_size`).
    pub fn model_radius(body: &[u8]) -> Option<u8> {
        body.get(Self::MODEL_RADIUS_OFFSET).copied()
    }

    const MODEL_RADIUS_OFFSET: usize = 0x59 - 4;

    // These payload-relative spans exclude the four-byte subrecord header.
    pub(crate) const EFFECT_LOW_OFFSET: usize = 0;
    pub(crate) const EFFECT_HIGH_OFFSET: usize = 72;
    pub(crate) const EFFECT_SOURCE_LEN: usize = Self::EFFECT_HIGH_OFFSET + 8;
    pub(crate) const UNIQUE_NO_OFFSET: usize = 0x20;
    pub(crate) const FLAGS0_OFFSET: usize = 0x24;
    /// `flags0_t.Chocobo_Index : 3` (vendor/server/src/map/packets/char_status.cpp flags0_t).
    pub(crate) const CHOCOBO_INDEX_SHIFT: u32 = 13;
    pub(crate) const CHOCOBO_INDEX_MASK: u32 = 0x7;
    /// `flags0_t.hpp : 8` at bits 16..24 (vendor/server/src/map/packets/char_status.cpp flags0_t).
    pub(crate) const HPP_SHIFT: u32 = 16;
    pub(crate) const HPP_MASK: u32 = 0xFF;
    /// `flags0_t.HideFlag`, the first bit (vendor/server/src/map/packets/char_status.cpp).
    pub(crate) const HIDE_BIT: u32 = 1;
    pub(crate) const ANONYMOUS_BIT: u32 = 1 << 5;
    pub(crate) const AWAY_BIT: u32 = 1 << 7;
    /// `flags0_t.LinkShellFlag` (vendor/server/src/map/packets/char_status.cpp flags0_t).
    pub(crate) const LINKSHELL_BIT: u32 = 1 << 25;
    /// The `r`, `g` and `b` bytes of the pearl colour (vendor/server/src/map/packets/char_status.cpp).
    pub(crate) const LINKSHELL_COLOR_OFFSET: usize = 0x2D;
    pub(crate) const GM_LEVEL_SHIFT: u32 = 29;
    pub(crate) const GM_LEVEL_MASK: u32 = 0x7;
    pub(crate) const FLAGS1_OFFSET: usize = 0x28;
    pub(crate) const GM_ICON_BIT: u32 = 1 << 31;
    pub(crate) const SPEED_OFFSET: usize = 0x28;
    /// `flags1_t.FreezeFlag`, after `Speed : 12` and `Hackmove : 1`.
    pub(crate) const FREEZE_BIT: u32 = 1 << 13;
    /// `flags1_t.InvisFlag`, after `FreezeFlag` and the one-bit field that follows it.
    pub(crate) const INVIS_BIT: u32 = 1 << 15;
    /// `flags1_t.CharmFlag`, the bit below `GmIconFlag`.
    pub(crate) const CHARM_BIT: u32 = 1 << 30;
    /// `flags1_t.BazaarFlag`, the bit below `CharmFlag`.
    pub(crate) const BAZAAR_BIT: u32 = 1 << 29;
    pub(crate) const SERVER_STATUS_OFFSET: usize = 0x2C;
    pub(crate) const DEAD_COUNTER1_OFFSET: usize = 0x38;
    pub(crate) const DEAD_COUNTER2_OFFSET: usize = 0x3C;
    pub(crate) const FISHING_TIMER_OFFSET: usize = 0x46;
    pub(crate) const COSTUME_ID_OFFSET: usize = 0x40;
    pub(crate) const GATE_BREACH_OFFSET: usize = 0x2A;
    pub(crate) const GATE_BREACH_BIT: u8 = 1;
    /// The `Flags2` word. Struct layout in char_status.cpp: BufStatus[32] @0x04,
    /// UniqueNo @0x24, Flags0 @0x28, Flags1 @0x2C, server_status/r/g/b
    /// @0x30..0x34, Flags2 @0x34 — the "Flags3 starts at 0x38" comment there is
    /// struct-relative. Retail's 0x037.h static_asserts the same word at body
    /// 0x30 (`MoreFlags`) and its handler reads `AUDIT_1FF = MoreFlags.dummy & 0xFF`
    /// (research/XIClient/src/XIClient/source/Game/Net/Packets/s2c/0x037.cpp).
    pub(crate) const FLAGS2_OFFSET: usize = 0x30;
    /// `BallistaFlg`'s position inside the Flags2 word (bits 21..28),
    /// char_status.cpp `flags2_t`.
    pub(crate) const BALLISTA_FLG_SHIFT: u32 = 21;
    pub(crate) const BALLISTA_FLG_MASK: u32 = 0xFF;
    /// The `Flags3` byte holding `NewCharacterFlag` at bit 3; retail's 0x037.h
    /// static_asserts `Field38Flags` at body 0x34.
    pub(crate) const FLAGS3_OFFSET: usize = 0x34;
    pub(crate) const BALLISTA_INFO_OFFSET: usize = 0x35;
    pub(crate) const NEW_CHARACTER_BIT: u8 = 1 << 3;
    pub(crate) const MENTOR_BIT: u8 = 1 << 4;
    /// `Flags4` byte at body 0x54; bit 7 is `JobMasterFlag`
    /// (vendor/server/src/map/packets/char_status.cpp).
    pub(crate) const FLAGS4_OFFSET: usize = 0x54;
    pub(crate) const JOB_MASTER_BIT: u8 = 1 << 7;
    pub(crate) const MONSTER_WORD_OFFSET: usize = 0x50;
    pub(crate) const NAME_TOKENS_OFFSET: usize = 0x52;
    /// `field_57`, the byte the disassembly's own struct puts right before
    /// `Field58Flags` (research/XIClient/src/XIClient/include/Game/Net/Packets/s2c/0x037.h
    /// static_asserts), which LSB fills from the mount effect's power.
    pub(crate) const MOUNT_ID_OFFSET: usize = 0x57;
    pub(crate) const SPEED_MASK: u16 = 0x0FFF;
    pub(crate) const MIN_LEN: usize = Self::DEAD_COUNTER2_OFFSET + 4;

    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        let need = Self::MIN_LEN;
        if body.len() < need {
            return Err(DecodeError::Truncated(need, body.len()));
        }
        let rd = |o: usize| u32::from_le_bytes([body[o], body[o + 1], body[o + 2], body[o + 3]]);
        let flags0 = rd(Self::FLAGS0_OFFSET);
        Ok(Self {
            unique_no: rd(Self::UNIQUE_NO_OFFSET),
            self_effects: body
                .get(Self::EFFECT_HIGH_OFFSET..Self::EFFECT_SOURCE_LEN)
                .map(|high| {
                    std::array::from_fn(|slot| {
                        let upper = u16::from((high[slot / 4] >> (2 * (slot % 4))) & 3);
                        let id = u16::from(body[Self::EFFECT_LOW_OFFSET + slot]) | (upper << 8);
                        (id != 255).then_some(id)
                    })
                }),
            hpp: ((flags0 >> Self::HPP_SHIFT) & Self::HPP_MASK) as u8,
            dead_counter1: rd(Self::DEAD_COUNTER1_OFFSET),
            dead_counter2: rd(Self::DEAD_COUNTER2_OFFSET),
            server_status: body[Self::SERVER_STATUS_OFFSET],
            fishing_timer: body
                .get(Self::FISHING_TIMER_OFFSET..Self::FISHING_TIMER_OFFSET + 2)
                .map_or(0, |b| u16::from_le_bytes([b[0], b[1]])),
            speed: u16::from_le_bytes([body[Self::SPEED_OFFSET], body[Self::SPEED_OFFSET + 1]])
                & Self::SPEED_MASK,
            frozen: rd(Self::FLAGS1_OFFSET) & Self::FREEZE_BIT != 0,
            invis: rd(Self::FLAGS1_OFFSET) & Self::INVIS_BIT != 0,
            charmed: rd(Self::FLAGS1_OFFSET) & Self::CHARM_BIT != 0,
            hide_flag: flags0 & Self::HIDE_BIT != 0,
            mount_id: body.get(Self::MOUNT_ID_OFFSET).copied().unwrap_or(0),
            allegiance: ((rd(Self::FLAGS2_OFFSET) >> Self::BALLISTA_FLG_SHIFT)
                & Self::BALLISTA_FLG_MASK) as u8,
            gate_breach: body
                .get(Self::GATE_BREACH_OFFSET)
                .is_some_and(|b| b & Self::GATE_BREACH_BIT != 0),
            ballista_info: body.get(Self::BALLISTA_INFO_OFFSET).copied().unwrap_or(0),
            new_character: body[Self::FLAGS3_OFFSET] & Self::NEW_CHARACTER_BIT != 0,
            mentor: body[Self::FLAGS3_OFFSET] & Self::MENTOR_BIT != 0,
            chocobo_index: ((flags0 >> Self::CHOCOBO_INDEX_SHIFT) & Self::CHOCOBO_INDEX_MASK) as u8,
            anonymous: flags0 & Self::ANONYMOUS_BIT != 0,
            away: flags0 & Self::AWAY_BIT != 0,
            gm_level: ((flags0 >> Self::GM_LEVEL_SHIFT) & Self::GM_LEVEL_MASK) as u8,
            gm_icon: rd(Self::FLAGS1_OFFSET) & Self::GM_ICON_BIT != 0,
            bazaar: rd(Self::FLAGS1_OFFSET) & Self::BAZAAR_BIT != 0,
            job_master_display: body
                .get(Self::FLAGS4_OFFSET)
                .is_some_and(|b| b & Self::JOB_MASTER_BIT != 0),
            costume_id: body
                .get(Self::COSTUME_ID_OFFSET..Self::COSTUME_ID_OFFSET + 2)
                .map_or(0, |b| u16::from_le_bytes([b[0], b[1]])),
            linkshell: flags0 & Self::LINKSHELL_BIT != 0,
            linkshell_color: std::array::from_fn(|channel| {
                body[Self::LINKSHELL_COLOR_OFFSET + channel]
            }),
        })
    }

    /// The monster word (packet byte 0x54): 0x8000 and the species while the character is in a
    /// monster form, else zero (LSB char_status.cpp `monstrosity_info`). `None` for a body that
    /// ends before it.
    pub fn monster_word(body: &[u8]) -> Option<u16> {
        let word = body.get(Self::MONSTER_WORD_OFFSET..Self::MONSTER_WORD_OFFSET + 2)?;
        Some(u16::from_le_bytes([word[0], word[1]]))
    }

    /// The two Monstrosity name tokens the server echoes (packet bytes 0x56 and
    /// 0x57). `None` for a body that ends before them.
    pub fn monster_name_tokens(body: &[u8]) -> Option<[u8; 2]> {
        let tokens = body.get(Self::NAME_TOKENS_OFFSET..Self::NAME_TOKENS_OFFSET + 2)?;
        Some([tokens[0], tokens[1]])
    }

    /// Seconds until the server force-warps a KO'd player home. Meaningless
    /// unless `hpp == 0`; see [`dead_counter_seconds_until_homepoint`].
    pub fn seconds_until_homepoint(&self) -> u32 {
        dead_counter_seconds_until_homepoint(self.dead_counter1)
    }
}

/// The scale LSB applies to the second count in every dead-counter carrier
/// (`60 * deadRemaining` in vendor/server/src/map/packets/char_status.cpp and
/// vendor/server/src/map/packets/s2c/0x00a_login.cpp). Retail divides straight
/// back out: `Payload.field_A4 / 60`
/// (research/XIClient/src/XIClient/source/Game/Net/Packets/s2c/0x00A.cpp S2C::RecvLogin).
pub(crate) const DEAD_COUNTER_UNITS_PER_SECOND: u32 = 60;

/// The fixed padding LSB prepends to the real remaining time (`6min +
/// PChar->GetTimeUntilDeathHomepoint()`), whose own comment records that the
/// client treats 66min as the death maximum and force-homepoints once the value
/// drops below 6min. vendor/server/src/map/packets/char_status.cpp.
pub(crate) const DEAD_COUNTER_PADDING_SECS: u32 = 6 * 60;

/// Seconds until the server force-warps a KO'd player home, from the raw counter
/// both 0x037 (`dead_counter1`) and 0x00A (`DeadCounter`) carry with the same
/// encoding. Stripping the fixed padding yields the real time left, which hits 0
/// when the server-side CDeathState completes at death + 60min
/// (vendor/server/src/map/entities/char_entity.cpp::GetTimeUntilDeathHomepoint,
/// vendor/server/src/map/ai/states/death_state.cpp).
///
/// The counter alone cannot tell a corpse from a living character: LSB computes
/// it unconditionally and `GetTimeSinceDeath()` returns 0s while alive, so a
/// living character is byte-identical to a fresh corpse. Callers must gate on the
/// carrier's `hpp == 0`.
pub fn dead_counter_seconds_until_homepoint(dead_counter: u32) -> u32 {
    (dead_counter / DEAD_COUNTER_UNITS_PER_SECOND).saturating_sub(DEAD_COUNTER_PADDING_SECS)
}

const _: () = assert!(CharStatus::SPEED_OFFSET + 2 <= CharStatus::MIN_LEN);
const _: () = assert!(CharStatus::FLAGS2_OFFSET + 4 <= CharStatus::MIN_LEN);

/// s2c 0x061 GP_SERV_COMMAND_CLISTATUS — the self-character stat block.
/// Field offsets follow the `CLISTATUS` struct in
/// vendor/server/src/map/packets/s2c/0x061_clistatus.h (mirror of
/// research/XiPackets/world/server/0x0061). `bp_base`/`bp_adj` are STR, DEX, VIT,
/// AGI, INT, MND, CHR in order; `bp_adj` is the signed gear/buff delta retail shows
/// as the "+N" beside each stat. `def_elem` is Fire, Ice, Wind, Earth, Lightning,
/// Water, Light, Dark. The struct declares `atk`/`def` as int16_t, but they are
/// sourced from the non-negative ATT()/DEF() calls in the packer, so we read them as u16.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CliStatus {
    pub hp_max: u32,
    pub mp_max: u32,
    pub mjob_no: u8,
    pub mjob_lv: u8,
    pub sjob_no: u8,
    pub sjob_lv: u8,
    /// Experience points in the current level, and the points that level needs.
    pub exp_now: u16,
    pub exp_next: u16,
    pub bp_base: [u16; Self::BP_COUNT],
    pub bp_adj: [i16; Self::BP_COUNT],
    pub attack: u16,
    pub defense: u16,
    pub def_elem: [i16; Self::DEF_ELEM_COUNT],
    /// Title id (`designation`); 0 is no title.
    pub title: u16,
    /// Rank in the home nation.
    pub rank: u16,
    /// Rank points drawn by the Profile gauge.
    pub rank_points: u16,
    /// Home point zone id (`BindZoneNo`).
    pub home_point_zone: u16,
    /// 0 San d'Oria, 1 Bastok, 2 Windurst.
    pub nation: u8,
    /// Superior equipment level.
    pub su_lv: u8,
    pub ilvl: u8,
    /// Master level block. Zero when the body ends before it.
    pub mastery: MasteryStatus,
}

/// The master level block of s2c 0x061: mastery job, master level, flags,
/// exemplar points and the points to the next master level.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MasteryStatus {
    pub job_no: u8,
    pub level: u8,
    /// Bit 0: master levels unlocked. Bit 1: highlight the exemplar bar.
    pub flags: u8,
    pub exemplar_points: u32,
    pub exemplar_next: u32,
}

impl MasteryStatus {
    pub const FLAG_UNLOCKED: u8 = 1;
    pub const FLAG_HIGHLIGHT: u8 = 2;

    pub fn unlocked(self) -> bool {
        self.flags & Self::FLAG_UNLOCKED != 0
    }
}

impl CliStatus {
    // vendor/server/src/map/packets/s2c/0x061_clistatus.h CLISTATUS
    const HP_MAX_OFFSET: usize = 0;
    const MP_MAX_OFFSET: usize = 4;
    const MJOB_NO_OFFSET: usize = 8;
    const MJOB_LV_OFFSET: usize = 9;
    const SJOB_NO_OFFSET: usize = 10;
    const SJOB_LV_OFFSET: usize = 11;
    const EXP_NOW_OFFSET: usize = 12;
    const EXP_NEXT_OFFSET: usize = 14;
    const BP_BASE_OFFSET: usize = 16;
    const BP_ADJ_OFFSET: usize = 30;
    const ATTACK_OFFSET: usize = 44;
    const DEFENSE_OFFSET: usize = 46;
    const DEF_ELEM_OFFSET: usize = 48;
    const DESIGNATION_OFFSET: usize = 64;
    const RANK_OFFSET: usize = 66;
    const RANKBAR_OFFSET: usize = 68;
    const BIND_ZONE_NO_OFFSET: usize = 70;
    const NATION_OFFSET: usize = 76;
    const SU_LV_OFFSET: usize = 78;
    const ILVL_OFFSET: usize = 81;
    const NEEDED: usize = Self::ILVL_OFFSET + 1;
    // Body offsets, 4 below the packet offsets 100, 101, 102, 104 and 108.
    const MASTERY_JOB_OFFSET: usize = 96;
    const MASTERY_LEVEL_OFFSET: usize = 97;
    const MASTERY_FLAGS_OFFSET: usize = 98;
    const EXEMPLAR_POINTS_OFFSET: usize = 100;
    const EXEMPLAR_NEXT_OFFSET: usize = 104;
    const MASTERY_END: usize = Self::EXEMPLAR_NEXT_OFFSET + 4;

    /// STR, DEX, VIT, AGI, INT, MND, CHR.
    pub const BP_COUNT: usize = 7;
    /// Fire, Ice, Wind, Earth, Lightning, Water, Light, Dark.
    pub const DEF_ELEM_COUNT: usize = 8;

    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        if body.len() < Self::NEEDED {
            return Err(DecodeError::Truncated(Self::NEEDED, body.len()));
        }
        let rd32 = |o: usize| u32::from_le_bytes([body[o], body[o + 1], body[o + 2], body[o + 3]]);
        let rd16 = |o: usize| u16::from_le_bytes([body[o], body[o + 1]]);
        let rdi16 = |o: usize| i16::from_le_bytes([body[o], body[o + 1]]);
        let mut bp_base = [0u16; Self::BP_COUNT];
        let mut bp_adj = [0i16; Self::BP_COUNT];
        for i in 0..Self::BP_COUNT {
            bp_base[i] = rd16(Self::BP_BASE_OFFSET + i * 2);
            bp_adj[i] = rdi16(Self::BP_ADJ_OFFSET + i * 2);
        }
        let mut def_elem = [0i16; Self::DEF_ELEM_COUNT];
        for (i, e) in def_elem.iter_mut().enumerate() {
            *e = rdi16(Self::DEF_ELEM_OFFSET + i * 2);
        }
        let mastery = if body.len() >= Self::MASTERY_END {
            MasteryStatus {
                job_no: body[Self::MASTERY_JOB_OFFSET],
                level: body[Self::MASTERY_LEVEL_OFFSET],
                flags: body[Self::MASTERY_FLAGS_OFFSET],
                exemplar_points: rd32(Self::EXEMPLAR_POINTS_OFFSET),
                exemplar_next: rd32(Self::EXEMPLAR_NEXT_OFFSET),
            }
        } else {
            MasteryStatus::default()
        };
        Ok(Self {
            hp_max: rd32(Self::HP_MAX_OFFSET),
            mp_max: rd32(Self::MP_MAX_OFFSET),
            mjob_no: body[Self::MJOB_NO_OFFSET],
            mjob_lv: body[Self::MJOB_LV_OFFSET],
            sjob_no: body[Self::SJOB_NO_OFFSET],
            sjob_lv: body[Self::SJOB_LV_OFFSET],
            exp_now: rd16(Self::EXP_NOW_OFFSET),
            exp_next: rd16(Self::EXP_NEXT_OFFSET),
            bp_base,
            bp_adj,
            attack: rd16(Self::ATTACK_OFFSET),
            defense: rd16(Self::DEFENSE_OFFSET),
            def_elem,
            title: rd16(Self::DESIGNATION_OFFSET),
            rank: rd16(Self::RANK_OFFSET),
            rank_points: rd16(Self::RANKBAR_OFFSET),
            home_point_zone: rd16(Self::BIND_ZONE_NO_OFFSET),
            nation: body[Self::NATION_OFFSET],
            su_lv: body[Self::SU_LV_OFFSET],
            ilvl: body[Self::ILVL_OFFSET],
            mastery,
        })
    }
}

/// s2c 0x062 GP_SERV_COMMAND_CLISTATUS2 — the self-character skill table.
/// `skill_base` follows `CommandRecast[31]` in
/// vendor/server/src/map/packets/s2c/0x062_clistatus2.h (research/XiPackets/world/server/0x0062).
/// Index = skill id. Encoding per vendor/server/src/map/utils/charutils.cpp
/// BuildingCharSkillsTable: ids below 48 carry the level in bits 0-14; ids 48-57 (crafts)
/// carry `level << 5 | rank`. Bit 15 marks a capped skill; alone it marks an unusable one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CliStatus2 {
    pub skill_base: [u16; Self::SKILL_COUNT],
}

impl CliStatus2 {
    const SKILL_BASE_OFFSET: usize = 31 * 4;
    pub const SKILL_COUNT: usize = 64;
    const NEEDED: usize = Self::SKILL_BASE_OFFSET + Self::SKILL_COUNT * 2;

    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        if body.len() < Self::NEEDED {
            return Err(DecodeError::Truncated(Self::NEEDED, body.len()));
        }
        let mut skill_base = [0u16; Self::SKILL_COUNT];
        for (i, v) in skill_base.iter_mut().enumerate() {
            let o = Self::SKILL_BASE_OFFSET + i * 2;
            *v = u16::from_le_bytes([body[o], body[o + 1]]);
        }
        Ok(Self { skill_base })
    }
}

/// One total in an s2c 0x113 / 0x118 CURRENCIES body. Offsets and widths follow
/// the `PacketData` structs in vendor/server/src/map/packets/s2c/0x113_currencies_1.h
/// and 0x118_currencies_2.h. Four-byte fields are signed there; narrower ones unsigned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CurrencyField {
    pub offset: u16,
    pub width: u8,
}

impl CurrencyField {
    pub const fn u8(offset: u16) -> Self {
        Self { offset, width: 1 }
    }

    pub const fn u16(offset: u16) -> Self {
        Self { offset, width: 2 }
    }

    pub const fn i32(offset: u16) -> Self {
        Self { offset, width: 4 }
    }

    /// `None` when the body is too short for the field.
    pub fn read(self, body: &[u8]) -> Option<i64> {
        let at = usize::from(self.offset);
        let b = body.get(at..at + usize::from(self.width))?;
        Some(match b {
            [v] => i64::from(*v),
            [a, c] => i64::from(u16::from_le_bytes([*a, *c])),
            [a, c, d, e] => i64::from(i32::from_le_bytes([*a, *c, *d, *e])),
            _ => return None,
        })
    }
}

/// s2c 0x01B GP_SERV_COMMAND_JOB_INFO — per-job levels + unlocked-jobs bitmask for
/// the self character. Body offsets follow the GP_MYROOM_DANCER struct in
/// vendor/server/src/map/packets/s2c/0x01b_job_info.h GP_MYROOM_DANCER (filled in 0x01b_job_info.cpp).
/// `job_levels` reads `job_lev2` (the full `jobs.job[24]` memcpy, index = JOBTYPE);
/// the legacy `job_lev[16]` @0x0C truncates at 16 jobs and is skipped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JobInfo {
    pub mjob_no: u8,
    pub sjob_no: u8,
    /// Bit N set = JOBTYPE N unlocked. Bit 0 is the subjob-feature flag, not a job
    /// (`sjobflg = jobs.unlocked & 1`, 0x01b_job_info.cpp).
    pub unlocked: u32,
    pub sub_job_unlocked: bool,
    pub job_levels: [u8; Self::MAX_JOBTYPE],
    pub hp_max: i32,
    pub mp_max: i32,
    pub sjobflg: u8,
    /// Equipment slots the server forbids changing, bit N for equipment slot N
    /// (the low half of `encumbrance` after GP_MYROOM_DANCER). Zero when the
    /// body ends before it.
    pub equip_lock_slots: u16,
    /// Mastery rank shown on the Profile page. Zero when the body ends before it.
    pub mastery_rank: u8,
    /// Above 0 when a non-mentor may rate Assist lines. Zero when the body
    /// ends before it.
    pub can_thumbs_up_mentor: u8,
    /// The mentor rank behind the Assist rank icon. Zero when the body ends
    /// before it.
    pub mentor_rank: u8,
    /// Bit N set = the Master Levels window lists JOBTYPE N. Zero when the
    /// body ends before it.
    pub job_mastery_flags: u32,
    /// Master level per JOBTYPE. Zero past the end of a short body.
    pub job_mastery_levels: [u8; Self::MAX_JOBTYPE],
}

impl JobInfo {
    /// MAX_JOBTYPE, vendor/server/src/map/entities/battle_entity.h (JOBTYPE 1=WAR..23=MON).
    pub const MAX_JOBTYPE: usize = 24;

    pub(crate) const MJOB_NO_OFFSET: usize = 0x04;
    pub(crate) const SJOB_NO_OFFSET: usize = 0x07;
    pub(crate) const UNLOCKED_OFFSET: usize = 0x08;
    pub(crate) const HP_MAX_OFFSET: usize = 0x38;
    pub(crate) const MP_MAX_OFFSET: usize = 0x3C;
    pub(crate) const SJOBFLG_OFFSET: usize = 0x40;
    pub(crate) const JOB_LEVELS_OFFSET: usize = 0x44;
    pub(crate) const MIN_LEN: usize = Self::JOB_LEVELS_OFFSET + Self::MAX_JOBTYPE;
    pub(crate) const ENCUMBRANCE_OFFSET: usize = Self::MIN_LEN;
    pub(crate) const CAN_THUMBS_UP_MENTOR_OFFSET: usize = 0x60;
    pub(crate) const MENTOR_RANK_OFFSET: usize = 0x61;
    pub(crate) const MASTERY_RANK_OFFSET: usize = 0x62;
    pub(crate) const JOB_MASTERY_FLAGS_OFFSET: usize = 0x64;
    pub(crate) const JOB_MASTERY_LEVELS_OFFSET: usize = 0x68;

    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        if body.len() < Self::MIN_LEN {
            return Err(DecodeError::Truncated(Self::MIN_LEN, body.len()));
        }
        let rdi32 = |o: usize| i32::from_le_bytes([body[o], body[o + 1], body[o + 2], body[o + 3]]);
        let unlocked = u32::from_le_bytes(
            body[Self::UNLOCKED_OFFSET..Self::UNLOCKED_OFFSET + 4]
                .try_into()
                .unwrap(),
        );
        let mut job_levels = [0u8; Self::MAX_JOBTYPE];
        job_levels.copy_from_slice(
            &body[Self::JOB_LEVELS_OFFSET..Self::JOB_LEVELS_OFFSET + Self::MAX_JOBTYPE],
        );
        let job_mastery_flags = body
            .get(Self::JOB_MASTERY_FLAGS_OFFSET..Self::JOB_MASTERY_FLAGS_OFFSET + 4)
            .map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        let mut job_mastery_levels = [0u8; Self::MAX_JOBTYPE];
        for (job, level) in job_mastery_levels.iter_mut().enumerate() {
            *level = body
                .get(Self::JOB_MASTERY_LEVELS_OFFSET + job)
                .copied()
                .unwrap_or(0);
        }
        Ok(Self {
            mjob_no: body[Self::MJOB_NO_OFFSET],
            sjob_no: body[Self::SJOB_NO_OFFSET],
            unlocked,
            sub_job_unlocked: unlocked & 1 != 0,
            job_levels,
            hp_max: rdi32(Self::HP_MAX_OFFSET),
            mp_max: rdi32(Self::MP_MAX_OFFSET),
            sjobflg: body[Self::SJOBFLG_OFFSET],
            equip_lock_slots: body
                .get(Self::ENCUMBRANCE_OFFSET..Self::ENCUMBRANCE_OFFSET + 2)
                .map_or(0, |b| u16::from_le_bytes([b[0], b[1]])),
            mastery_rank: body.get(Self::MASTERY_RANK_OFFSET).copied().unwrap_or(0),
            can_thumbs_up_mentor: body
                .get(Self::CAN_THUMBS_UP_MENTOR_OFFSET)
                .copied()
                .unwrap_or(0),
            mentor_rank: body.get(Self::MENTOR_RANK_OFFSET).copied().unwrap_or(0),
            job_mastery_flags,
            job_mastery_levels,
        })
    }
}

pin_s2c_offset!(
    CliStatus::HP_MAX_OFFSET,
    lsb::STATUSDATA_HPMAX,
    "CLISTATUS.hpmax"
);
pin_s2c_offset!(
    CliStatus::MP_MAX_OFFSET,
    lsb::STATUSDATA_MPMAX,
    "CLISTATUS.mpmax"
);
pin_s2c_offset!(
    CliStatus::MJOB_NO_OFFSET,
    lsb::STATUSDATA_MJOB_NO,
    "CLISTATUS.mjob_no"
);
pin_s2c_offset!(
    CliStatus::MJOB_LV_OFFSET,
    lsb::STATUSDATA_MJOB_LV,
    "CLISTATUS.mjob_lv"
);
pin_s2c_offset!(
    CliStatus::SJOB_NO_OFFSET,
    lsb::STATUSDATA_SJOB_NO,
    "CLISTATUS.sjob_no"
);
pin_s2c_offset!(
    CliStatus::SJOB_LV_OFFSET,
    lsb::STATUSDATA_SJOB_LV,
    "CLISTATUS.sjob_lv"
);
pin_s2c_offset!(
    CliStatus::BP_BASE_OFFSET,
    lsb::STATUSDATA_BP_BASE,
    "CLISTATUS.bp_base"
);
pin_s2c_offset!(
    CliStatus::BP_COUNT,
    lsb::STATUSDATA_BP_BASE_COUNT,
    "CLISTATUS.bp_base length"
);
pin_s2c_offset!(
    CliStatus::BP_ADJ_OFFSET,
    lsb::STATUSDATA_BP_ADJ,
    "CLISTATUS.bp_adj"
);
pin_s2c_offset!(
    CliStatus::BP_COUNT,
    lsb::STATUSDATA_BP_ADJ_COUNT,
    "CLISTATUS.bp_adj length"
);
pin_s2c_offset!(
    CliStatus::ATTACK_OFFSET,
    lsb::STATUSDATA_ATK,
    "CLISTATUS.atk"
);
pin_s2c_offset!(
    CliStatus::DEFENSE_OFFSET,
    lsb::STATUSDATA_DEF,
    "CLISTATUS.def"
);
pin_s2c_offset!(
    CliStatus::DEF_ELEM_OFFSET,
    lsb::STATUSDATA_DEF_ELEM,
    "CLISTATUS.def_elem"
);
pin_s2c_offset!(
    CliStatus::DEF_ELEM_COUNT,
    lsb::STATUSDATA_DEF_ELEM_COUNT,
    "CLISTATUS.def_elem length"
);
pin_s2c_offset!(
    CliStatus::ILVL_OFFSET,
    lsb::STATUSDATA_ILVL,
    "CLISTATUS.ilvl"
);
pin_s2c_offset!(
    CliStatus::DESIGNATION_OFFSET,
    lsb::STATUSDATA_DESIGNATION,
    "CLISTATUS.designation"
);
pin_s2c_offset!(
    CliStatus::RANK_OFFSET,
    lsb::STATUSDATA_RANK,
    "CLISTATUS.rank"
);
pin_s2c_offset!(
    CliStatus::RANKBAR_OFFSET,
    lsb::STATUSDATA_RANKBAR,
    "CLISTATUS.rankbar"
);
pin_s2c_offset!(
    CliStatus::BIND_ZONE_NO_OFFSET,
    lsb::STATUSDATA_BIND_ZONE_NO,
    "CLISTATUS.BindZoneNo"
);

#[cfg(test)]
mod cli_status_tests {
    use super::*;

    #[test]
    fn the_name_tokens_sit_at_packet_bytes_0x56_and_0x57() {
        let mut body = [0u8; 92];
        body[0x56 - 4] = 248;
        body[0x57 - 4] = 1;
        assert_eq!(CharStatus::monster_name_tokens(&body), Some([248, 1]));
        assert_eq!(CharStatus::monster_name_tokens(&body[..0x53]), None);
    }

    #[test]
    fn the_monster_word_sits_at_packet_bytes_0x54_and_0x55() {
        let mut body = [0u8; 92];
        body[0x54 - 4..0x56 - 4].copy_from_slice(&0x8001u16.to_le_bytes());
        assert_eq!(CharStatus::monster_word(&body), Some(0x8001));
        assert_eq!(CharStatus::monster_word(&body[..0x51]), None);
    }

    #[test]
    fn clistatus_reads_stat_block_offsets() {
        let mut buf = vec![0u8; 84];
        buf[0..4].copy_from_slice(&1946u32.to_le_bytes()); // hp_max
        buf[4..8].copy_from_slice(&1295u32.to_le_bytes()); // mp_max
        buf[8] = 5; // mjob_no (RDM)
        buf[9] = 75; // mjob_lv
        buf[10] = 4; // sjob_no (BLM)
        buf[11] = 37; // sjob_lv
        buf[12..14].copy_from_slice(&40_000u16.to_le_bytes()); // exp_now
        buf[14..16].copy_from_slice(&44_500u16.to_le_bytes()); // exp_next
        buf[64..66].copy_from_slice(&206u16.to_le_bytes()); // title
        buf[66..68].copy_from_slice(&6u16.to_le_bytes()); // rank
        buf[68..70].copy_from_slice(&1250u16.to_le_bytes()); // rank points
        buf[70..72].copy_from_slice(&230u16.to_le_bytes()); // home point zone
        buf[76] = 2; // nation
        buf[78] = 3; // su_lv
        for i in 0..7 {
            buf[16 + i * 2..18 + i * 2].copy_from_slice(&((10 + i as u16) * 5).to_le_bytes());
            buf[30 + i * 2..32 + i * 2].copy_from_slice(&((i as i16 + 1) * 7).to_le_bytes());
        }
        buf[44..46].copy_from_slice(&1048u16.to_le_bytes()); // attack
        buf[46..48].copy_from_slice(&1006u16.to_le_bytes()); // defense
        buf[48..50].copy_from_slice(&(-15i16).to_le_bytes()); // fire resist
        buf[81] = 119; // ilvl

        let cs = CliStatus::decode(&buf).expect("decodes");
        assert_eq!(cs.hp_max, 1946);
        assert_eq!(cs.mp_max, 1295);
        assert_eq!(cs.mjob_no, 5);
        assert_eq!(cs.mjob_lv, 75);
        assert_eq!(cs.sjob_no, 4);
        assert_eq!(cs.sjob_lv, 37);
        assert_eq!((cs.exp_now, cs.exp_next), (40_000, 44_500));
        assert_eq!((cs.rank, cs.nation, cs.su_lv), (6, 2, 3));
        assert_eq!(cs.title, 206, "designation");
        assert_eq!(cs.rank_points, 1250, "rankbar");
        assert_eq!(cs.home_point_zone, 230, "BindZoneNo");
        assert_eq!(cs.bp_base[0], 50, "STR base");
        assert_eq!(cs.bp_base[6], 80, "CHR base");
        assert_eq!(cs.bp_adj[0], 7, "STR gear delta");
        assert_eq!(cs.attack, 1048);
        assert_eq!(cs.defense, 1006);
        assert_eq!(cs.def_elem[0], -15, "fire resist signed");
        assert_eq!(cs.ilvl, 119);
        assert!(
            CliStatus::decode(&buf[..80]).is_err(),
            "truncation rejected"
        );
        assert_eq!(cs.mastery, MasteryStatus::default(), "short body has none");
    }

    /// Synthetic fixture master-level-unlocked-0x061: packet offsets 100-108.
    #[test]
    fn clistatus_reads_the_master_level_block() {
        let mut buf = vec![0u8; 112];
        buf[96] = 1;
        buf[97] = 10;
        buf[98] = 1;
        buf[100..104].copy_from_slice(&1234u32.to_le_bytes());
        buf[104..108].copy_from_slice(&5000u32.to_le_bytes());
        let m = CliStatus::decode(&buf).unwrap().mastery;
        assert_eq!((m.job_no, m.level), (1, 10));
        assert!(m.unlocked());
        assert_eq!((m.exemplar_points, m.exemplar_next), (1234, 5000));
        buf[98] = 2;
        assert!(!CliStatus::decode(&buf).unwrap().mastery.unlocked());
    }
}

#[cfg(test)]
mod cli_status2_tests {
    use super::*;

    #[test]
    fn clistatus2_reads_skill_base_after_command_recasts() {
        let mut buf = vec![0xAAu8; 252];
        let put = |buf: &mut Vec<u8>, id: usize, v: u16| {
            buf[124 + id * 2..126 + id * 2].copy_from_slice(&v.to_le_bytes());
        };
        put(&mut buf, 1, 5); // Hand-to-Hand 5
        put(&mut buf, 9, 0x8000); // Katana unusable
        put(&mut buf, 48, (12 << 5) | 1); // Fishing 12, rank 1
        put(&mut buf, 63, 0xFFFF);
        let cs = CliStatus2::decode(&buf).expect("decodes");
        assert_eq!(cs.skill_base[1], 5);
        assert_eq!(cs.skill_base[9], 0x8000);
        assert_eq!(cs.skill_base[48], (12 << 5) | 1);
        assert_eq!(cs.skill_base[63], 0xFFFF);
        assert!(
            CliStatus2::decode(&buf[..251]).is_err(),
            "truncation rejected"
        );
    }
}

#[cfg(test)]
mod currency_field_tests {
    use super::*;

    #[test]
    fn reads_each_width_little_endian_and_rejects_short_bodies() {
        let mut body = vec![0u8; 16];
        body[0..4].copy_from_slice(&(-5i32).to_le_bytes());
        body[4..6].copy_from_slice(&65000u16.to_le_bytes());
        body[6] = 200;
        assert_eq!(CurrencyField::i32(0).read(&body), Some(-5));
        assert_eq!(CurrencyField::u16(4).read(&body), Some(65000));
        assert_eq!(CurrencyField::u8(6).read(&body), Some(200));
        assert_eq!(CurrencyField::i32(14).read(&body), None);
    }
}

#[cfg(test)]
mod job_info_tests {
    use super::*;

    /// Pins JobInfo to LSB's GP_MYROOM_DANCER layout
    /// (vendor/server/src/map/packets/s2c/0x01b_job_info.h GP_MYROOM_DANCER; job_lev2, not
    /// the legacy job_lev[16] @0x0C) and MAX_JOBTYPE
    /// (vendor/server/src/map/entities/battle_entity.h MAX_JOBTYPE), since the decode
    /// tests build buffers through these same consts.
    #[test]
    fn job_info_offsets_match_gp_myroom_dancer_layout() {
        assert_eq!(JobInfo::MJOB_NO_OFFSET, 0x04);
        assert_eq!(JobInfo::SJOB_NO_OFFSET, 0x07);
        assert_eq!(JobInfo::UNLOCKED_OFFSET, 0x08);
        assert_eq!(JobInfo::HP_MAX_OFFSET, 0x38);
        assert_eq!(JobInfo::MP_MAX_OFFSET, 0x3C);
        assert_eq!(JobInfo::SJOBFLG_OFFSET, 0x40);
        assert_eq!(JobInfo::JOB_LEVELS_OFFSET, 0x44);
        assert_eq!(JobInfo::ENCUMBRANCE_OFFSET, 0x5C);
        assert_eq!(JobInfo::MASTERY_RANK_OFFSET, 0x62);
        assert_eq!(JobInfo::MAX_JOBTYPE, 24);
    }

    #[test]
    fn job_info_decodes_synthetic_body() {
        let mut buf = vec![0u8; 0x80];
        buf[JobInfo::MJOB_NO_OFFSET] = 5; // RDM
        buf[JobInfo::SJOB_NO_OFFSET] = 4; // BLM
                                          // bit 0 = subjob feature, bits 1..6 = WAR..THF unlocked.
        let unlocked: u32 = 0b0111_1111;
        buf[JobInfo::UNLOCKED_OFFSET..JobInfo::UNLOCKED_OFFSET + 4]
            .copy_from_slice(&unlocked.to_le_bytes());
        buf[JobInfo::HP_MAX_OFFSET..JobInfo::HP_MAX_OFFSET + 4]
            .copy_from_slice(&1946i32.to_le_bytes());
        buf[JobInfo::MP_MAX_OFFSET..JobInfo::MP_MAX_OFFSET + 4]
            .copy_from_slice(&1295i32.to_le_bytes());
        buf[JobInfo::SJOBFLG_OFFSET] = 1;
        for j in 0..JobInfo::MAX_JOBTYPE {
            buf[JobInfo::JOB_LEVELS_OFFSET + j] = j as u8 * 3;
        }
        // Slots Body and Hands locked; the high half is stat debilitation.
        buf[JobInfo::ENCUMBRANCE_OFFSET..JobInfo::ENCUMBRANCE_OFFSET + 4]
            .copy_from_slice(&0x0003_0060u32.to_le_bytes());
        buf[JobInfo::MASTERY_RANK_OFFSET] = 1;
        buf[JobInfo::CAN_THUMBS_UP_MENTOR_OFFSET] = 2;
        buf[JobInfo::MENTOR_RANK_OFFSET] = 3;
        // Legacy truncated job_lev[16] @0x0C left zeroed: proves we read job_lev2.
        let info = JobInfo::decode(&buf).unwrap();
        assert_eq!(info.mjob_no, 5);
        assert_eq!(info.sjob_no, 4);
        assert_eq!(info.unlocked, unlocked);
        assert!(info.sub_job_unlocked);
        assert_eq!(info.hp_max, 1946);
        assert_eq!(info.mp_max, 1295);
        assert_eq!(info.sjobflg, 1);
        assert_eq!(info.equip_lock_slots, 0x0060);
        assert_eq!(info.mastery_rank, 1);
        assert_eq!((info.can_thumbs_up_mentor, info.mentor_rank), (2, 3));
        assert_eq!(
            JobInfo::decode(&buf[..JobInfo::MIN_LEN])
                .unwrap()
                .equip_lock_slots,
            0
        );
        assert_eq!(
            JobInfo::decode(&buf[..JobInfo::MIN_LEN])
                .unwrap()
                .mastery_rank,
            0
        );
        assert_eq!(info.job_levels[1], 3, "WAR");
        assert_eq!(
            info.job_levels[22], 66,
            "RUN — beyond the legacy 16-job array"
        );
    }

    /// The Master Levels probe of
    /// docs/packet-inject-batch2-paired-observations-survey-b64a-w8-20261226.json
    /// case M: flags 0x0040001e with WAR 10, MNK 20, WHM 0, BLM 50, RUN 1 in
    /// a 128-byte body.
    #[test]
    fn job_info_decodes_the_mastery_flags_and_levels() {
        assert_eq!(JobInfo::JOB_MASTERY_FLAGS_OFFSET, 0x64);
        assert_eq!(JobInfo::JOB_MASTERY_LEVELS_OFFSET, 0x68);
        let mut buf = vec![0u8; 0x80];
        buf[0x64..0x68].copy_from_slice(&0x0040_001eu32.to_le_bytes());
        for (job, level) in [(1, 10), (2, 20), (3, 0), (4, 50), (22, 1)] {
            buf[0x68 + job] = level;
        }
        let info = JobInfo::decode(&buf).unwrap();
        assert_eq!(info.job_mastery_flags, 0x0040_001e);
        assert_eq!(info.job_mastery_levels[1], 10);
        assert_eq!(info.job_mastery_levels[4], 50);
        assert_eq!(info.job_mastery_levels[22], 1);
        let short = JobInfo::decode(&buf[..JobInfo::MIN_LEN]).unwrap();
        assert_eq!(short.job_mastery_flags, 0);
        assert_eq!(short.job_mastery_levels, [0; JobInfo::MAX_JOBTYPE]);
    }

    #[test]
    fn job_info_truncated_errors() {
        let buf = vec![0u8; JobInfo::MIN_LEN - 1];
        assert!(matches!(
            JobInfo::decode(&buf),
            Err(DecodeError::Truncated(_, _))
        ));
    }

    #[test]
    fn job_info_without_subjob_flag() {
        let mut buf = vec![0u8; JobInfo::MIN_LEN];
        buf[JobInfo::UNLOCKED_OFFSET..JobInfo::UNLOCKED_OFFSET + 4]
            .copy_from_slice(&0b0000_0110u32.to_le_bytes());
        let info = JobInfo::decode(&buf).unwrap();
        assert!(!info.sub_job_unlocked);
        assert_eq!(info.sjobflg, 0);
    }
}

#[cfg(test)]
mod char_status_tests {
    use super::*;

    #[test]
    fn char_status_decodes_death_counter_and_homepoint_seconds() {
        // Full wire body: GP_SERV_SERVERSTATUS is 0x60 incl. the 4-byte sub-header, so
        // the body (which `sub.data` exposes) is 0x5C. Sizing to that — rather than just
        // past dead_counter2 — keeps the fields anchored if a trailing field shifts.
        let mut body = vec![0u8; 0x5C];
        body[CharStatus::UNIQUE_NO_OFFSET..CharStatus::UNIQUE_NO_OFFSET + 4]
            .copy_from_slice(&0x000B_C5EBu32.to_le_bytes());
        // Flags0 with hpp (bits 16..24) == 0 → KO'd.
        body[CharStatus::FLAGS0_OFFSET..CharStatus::FLAGS0_OFFSET + 4]
            .copy_from_slice(&0u32.to_le_bytes());
        // 60 * (360 + 1800): 30 min until the forced home-point warp.
        body[CharStatus::DEAD_COUNTER1_OFFSET..CharStatus::DEAD_COUNTER1_OFFSET + 4]
            .copy_from_slice(&129_600u32.to_le_bytes());
        body[CharStatus::DEAD_COUNTER2_OFFSET..CharStatus::DEAD_COUNTER2_OFFSET + 4]
            .copy_from_slice(&0x1122_3344u32.to_le_bytes());
        body[CharStatus::SERVER_STATUS_OFFSET] = animation::FISHING_START;
        body[CharStatus::FISHING_TIMER_OFFSET] = 42;

        let cs = CharStatus::decode(&body).unwrap();
        assert_eq!(cs.unique_no, 0x000B_C5EB);
        assert_eq!(cs.hpp, 0);
        assert_eq!(cs.dead_counter1, 129_600);
        assert_eq!(cs.dead_counter2, 0x1122_3344);
        assert_eq!(cs.seconds_until_homepoint(), 1800);
        assert_eq!(cs.server_status, animation::FISHING_START);
        assert_eq!(cs.fishing_timer, 42);

        body[CharStatus::FISHING_TIMER_OFFSET..CharStatus::FISHING_TIMER_OFFSET + 2]
            .copy_from_slice(&300u16.to_le_bytes());
        assert_eq!(CharStatus::decode(&body).unwrap().fishing_timer, 300);
    }

    #[test]
    fn char_status_reads_the_own_hide_flag() {
        let mut body = vec![0u8; 0x5C];
        assert!(!CharStatus::decode(&body).unwrap().hide_flag);
        // `flags0_t.HideFlag`, bit 0 (vendor/server/src/map/packets/char_status.cpp).
        body[CharStatus::FLAGS0_OFFSET] = 1;
        assert!(CharStatus::decode(&body).unwrap().hide_flag);
    }

    #[test]
    fn char_status_fishing_timer_zero_when_truncated_before_field() {
        // dead_counter2 is the last guaranteed field; fishing_timer sits past it and must
        // default to 0 rather than panic when the body stops short.
        let body = vec![0u8; CharStatus::DEAD_COUNTER2_OFFSET + 4];
        let cs = CharStatus::decode(&body).unwrap();
        assert_eq!(cs.fishing_timer, 0);
    }

    #[test]
    fn char_status_reads_the_chocobo_index_from_flags0() {
        let mut body = vec![0u8; CharStatus::MIN_LEN];
        for index in 0..8u32 {
            // The neighbouring GraphSize and hpp bits are set and must not leak in.
            let flags0 = (0b11 << 11) | (index << 13) | (100 << 16);
            body[CharStatus::FLAGS0_OFFSET..CharStatus::FLAGS0_OFFSET + 4]
                .copy_from_slice(&flags0.to_le_bytes());
            let status = CharStatus::decode(&body).unwrap();
            assert_eq!(u32::from(status.chocobo_index), index);
            assert_eq!(status.hpp, 100);
        }
    }

    #[test]
    fn char_status_carries_the_own_linkshell_pearl() {
        let mut body = vec![0u8; CharStatus::MIN_LEN];
        assert!(!CharStatus::decode(&body).unwrap().linkshell);

        body[CharStatus::FLAGS0_OFFSET..CharStatus::FLAGS0_OFFSET + 4]
            .copy_from_slice(&CharStatus::LINKSHELL_BIT.to_le_bytes());
        body[CharStatus::LINKSHELL_COLOR_OFFSET..CharStatus::LINKSHELL_COLOR_OFFSET + 3]
            .copy_from_slice(&[0x1F, 0x2F, 0x3F]);
        let status = CharStatus::decode(&body).unwrap();
        assert!(status.linkshell);
        assert_eq!(status.linkshell_color, [0x1F, 0x2F, 0x3F]);
    }

    #[test]
    fn char_status_homepoint_seconds_boundaries() {
        let secs = |dc1: u32| {
            CharStatus {
                unique_no: 0,
                self_effects: None,
                hpp: 0,
                dead_counter1: dc1,
                dead_counter2: 0,
                server_status: 0,
                fishing_timer: 0,
                speed: 0,
                frozen: false,
                charmed: false,
                invis: false,
                hide_flag: false,
                mount_id: 0,
                allegiance: 0,
                gate_breach: false,
                ballista_info: 0,
                new_character: false,
                mentor: false,
                chocobo_index: 0,
                anonymous: false,
                away: false,
                gm_level: 0,
                gm_icon: false,
                job_master_display: false,
                bazaar: false,
                costume_id: 0,
                linkshell: false,
                linkshell_color: [0; 3],
            }
            .seconds_until_homepoint()
        };
        // Fresh death: 60 * (6min + 60min) → full 60 min remaining.
        assert_eq!(secs(60 * (360 + 3600)), 3600);
        // At/below the 6-min padding floor, saturate at 0 instead of wrapping.
        assert_eq!(secs(60 * 360), 0);
        assert_eq!(secs(0), 0);
    }

    /// Captured 0x037 bodies, cut after the costume field
    /// (docs/costume-packet-fields-paired-implement-084c-w108-20261224.json).
    #[test]
    fn char_status_reads_the_captured_costume_ids() {
        let body = |hex: &str| -> Vec<u8> {
            (0..hex.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
                .collect()
        };
        for (hex, costume) in [
            (
                "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff07000000000864003200640000000000000020000801000020a0030040cdfc2e00000000",
                0,
            ),
            (
                "7fffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff07000000000864003200640000000000000020000801000020a0030022cdfc2e1f000000",
                31,
            ),
            (
                "7fffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff07000000000864003200640000000000000020000801000020a0030052cdfc2e0c010000",
                268,
            ),
        ] {
            let status = CharStatus::decode(&body(hex)).unwrap();
            assert_eq!(status.unique_no, 7);
            assert_eq!(status.costume_id, costume, "{hex}");
        }
    }

    /// Bodies of the 0x037 packets the pinned reference received after
    /// `/anon on`, `/away` and `/online` (docs/social-status-observations.json).
    #[test]
    fn char_status_reads_the_observed_anonymous_and_away_flags() {
        let body = |flags_byte: &str| -> Vec<u8> {
            let hex = format!(
                "{}07000000{flags_byte}0964003200640000000000000020000801000020a00300ed7ac52e\
                 0000000000000000000000000000000000000000100400007b000000",
                "ff".repeat(32)
            );
            (0..hex.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
                .collect()
        };
        for (flags_byte, anonymous, away) in [
            ("20", true, false),
            ("80", false, true),
            ("00", false, false),
        ] {
            let cs = CharStatus::decode(&body(flags_byte)).unwrap();
            assert_eq!((cs.anonymous, cs.away), (anonymous, away), "{flags_byte}");
            assert_eq!(cs.unique_no, 7);
            assert_eq!(cs.hpp, 100);
        }
    }

    #[test]
    fn char_status_extracts_hpp_from_flags0() {
        let mut body = vec![0u8; CharStatus::DEAD_COUNTER2_OFFSET + 4];
        body[CharStatus::FLAGS0_OFFSET..CharStatus::FLAGS0_OFFSET + 4]
            .copy_from_slice(&(75u32 << 16).to_le_bytes());
        assert_eq!(CharStatus::decode(&body).unwrap().hpp, 75);
    }

    #[test]
    fn char_status_truncated_returns_err() {
        let need = CharStatus::DEAD_COUNTER2_OFFSET + 4;
        let buf = vec![0u8; need - 1];
        assert!(matches!(
            CharStatus::decode(&buf),
            Err(DecodeError::Truncated(n, have)) if n == need && have == need - 1
        ));
    }

    #[test]
    fn char_status_decodes_speed_and_masks_high_nibble() {
        let mut body = vec![0u8; CharStatus::MIN_LEN];
        body[CharStatus::SPEED_OFFSET..CharStatus::SPEED_OFFSET + 2]
            .copy_from_slice(&0xA078u16.to_le_bytes());
        assert_eq!(CharStatus::decode(&body).unwrap().speed, 0x078);
    }

    #[test]
    fn char_status_decodes_mount_id_and_defaults_when_truncated() {
        let mut body = vec![0u8; CharStatus::MOUNT_ID_OFFSET + 1];
        body[CharStatus::SERVER_STATUS_OFFSET] = animation::MOUNT;
        body[CharStatus::MOUNT_ID_OFFSET] = 17; // MOUNT_HIPPOGRYPH
        let cs = CharStatus::decode(&body).unwrap();
        assert_eq!(cs.mount_id, 17);
        assert!(animation::is_mounted(cs.server_status));

        // The mount byte sits past every field LSB guarantees, so a short body
        // must read 0 rather than panic.
        let short = vec![0u8; CharStatus::MIN_LEN];
        assert_eq!(CharStatus::decode(&short).unwrap().mount_id, 0);
    }

    #[test]
    fn char_status_chocobo_is_mount_id_zero_and_only_animation_tells_it_apart() {
        let mut body = vec![0u8; CharStatus::MOUNT_ID_OFFSET + 1];
        assert_eq!(CharStatus::decode(&body).unwrap().mount_id, 0);
        assert!(!animation::is_mounted(
            CharStatus::decode(&body).unwrap().server_status
        ));

        body[CharStatus::SERVER_STATUS_OFFSET] = animation::CHOCOBO;
        let cs = CharStatus::decode(&body).unwrap();
        assert_eq!(cs.mount_id, 0, "MOUNT_CHOCOBO shares the unmounted value");
        assert!(animation::is_mounted(cs.server_status));
    }

    /// Bit 30 of Flags1 alone sets `charmed`; its neighbours do not.
    #[test]
    fn char_status_decodes_the_self_charm_flag() {
        let mut body = vec![0u8; CharStatus::MIN_LEN];
        for (bit, charmed) in [(30u32, true), (29, false), (31, false)] {
            body[CharStatus::FLAGS1_OFFSET..CharStatus::FLAGS1_OFFSET + 4]
                .copy_from_slice(&(1u32 << bit).to_le_bytes());
            assert_eq!(CharStatus::decode(&body).unwrap().charmed, charmed, "{bit}");
        }
    }

    /// The two Flags1 words the pinned reference received with GM hide on and off.
    #[test]
    fn char_status_decodes_the_self_invisible_flag() {
        let mut body = vec![0u8; CharStatus::MIN_LEN];
        for (flags1, invis) in [(0x0064_8032u32, true), (0x0064_0032, false)] {
            body[CharStatus::FLAGS1_OFFSET..CharStatus::FLAGS1_OFFSET + 4]
                .copy_from_slice(&flags1.to_le_bytes());
            let status = CharStatus::decode(&body).unwrap();
            assert_eq!(status.invis, invis, "{flags1:#x}");
            assert_eq!(
                (status.speed, status.frozen, status.gm_icon),
                (50, false, false)
            );
        }
        for neighbour in [1u32 << 14, 1 << 16] {
            body[CharStatus::FLAGS1_OFFSET..CharStatus::FLAGS1_OFFSET + 4]
                .copy_from_slice(&neighbour.to_le_bytes());
            assert!(!CharStatus::decode(&body).unwrap().invis);
        }
    }

    #[test]
    fn char_status_base_speed_decodes() {
        let mut body = vec![0u8; CharStatus::MIN_LEN];
        body[CharStatus::SPEED_OFFSET..CharStatus::SPEED_OFFSET + 2]
            .copy_from_slice(&0x0032u16.to_le_bytes());
        assert_eq!(CharStatus::decode(&body).unwrap().speed, 50);
    }

    #[test]
    fn char_status_decodes_the_self_new_character_flag() {
        let mut body = vec![0u8; CharStatus::MIN_LEN];
        assert!(!CharStatus::decode(&body).unwrap().new_character);
        // LfgMaster, Trial and Silence share the byte and must not read as the flag.
        body[CharStatus::FLAGS3_OFFSET] = 0b0000_0111;
        assert!(!CharStatus::decode(&body).unwrap().new_character);
        body[CharStatus::FLAGS3_OFFSET] = 0b0000_1000;
        assert!(CharStatus::decode(&body).unwrap().new_character);
    }

    #[test]
    fn char_status_decodes_the_self_mentor_flag() {
        let mut body = vec![0u8; CharStatus::MIN_LEN];
        assert!(!CharStatus::decode(&body).unwrap().mentor);
        body[CharStatus::FLAGS3_OFFSET] = CharStatus::NEW_CHARACTER_BIT;
        assert!(!CharStatus::decode(&body).unwrap().mentor);
        body[CharStatus::FLAGS3_OFFSET] = CharStatus::MENTOR_BIT;
        let status = CharStatus::decode(&body).unwrap();
        assert!(status.mentor && !status.new_character);
    }

    #[test]
    fn char_status_decodes_the_self_job_master_flag() {
        let mut body = vec![0u8; CharStatus::MIN_LEN];
        assert!(!CharStatus::decode(&body).unwrap().job_master_display);
        body.resize(CharStatus::FLAGS4_OFFSET + 1, 0);
        // The GEO bits below bit 7 must not read as the flag.
        body[CharStatus::FLAGS4_OFFSET] = 0b0111_1111;
        assert!(!CharStatus::decode(&body).unwrap().job_master_display);
        body[CharStatus::FLAGS4_OFFSET] = CharStatus::JOB_MASTER_BIT;
        assert!(CharStatus::decode(&body).unwrap().job_master_display);
    }

    #[test]
    fn char_status_decodes_the_self_bazaar_flag() {
        let mut body = vec![0u8; CharStatus::MIN_LEN];
        let set = |body: &mut [u8], word: u32| {
            body[CharStatus::FLAGS1_OFFSET..CharStatus::FLAGS1_OFFSET + 4]
                .copy_from_slice(&word.to_le_bytes());
        };
        set(&mut body, CharStatus::CHARM_BIT | CharStatus::GM_ICON_BIT);
        assert!(!CharStatus::decode(&body).unwrap().bazaar);
        set(&mut body, CharStatus::BAZAAR_BIT);
        let status = CharStatus::decode(&body).unwrap();
        assert!(status.bazaar);
        assert!(!status.charmed);
    }

    #[test]
    fn char_status_bound_speed_zero_decodes() {
        let body = vec![0u8; CharStatus::MIN_LEN];
        assert_eq!(CharStatus::decode(&body).unwrap().speed, 0);
    }

    /// Pins allegiance to LSB's Flags2 word and BallistaFlg's bit position,
    /// since the decode tests build buffers through these same consts.
    #[test]
    fn char_status_allegiance_offsets_match_char_status_layout() {
        assert_eq!(CharStatus::FLAGS2_OFFSET, 0x30);
        assert_eq!(CharStatus::BALLISTA_FLG_SHIFT, 21);
    }

    /// BallistaFlg sits at bits 21..28 of Flags2, with a PetIndex (bits 3..18)
    /// that must not leak into the byte, so the fixture ORs noise into the word.
    #[test]
    fn char_status_decodes_ballista_info_from_packet_byte_0x39() {
        let mut body = [0u8; 92];
        assert_eq!(CharStatus::decode(&body).unwrap().ballista_info, 0);
        body[0x35] = 3;
        assert_eq!(CharStatus::decode(&body).unwrap().ballista_info, 3);
    }

    #[test]
    fn char_status_decodes_gate_breach_from_packet_byte_0x2e() {
        let mut body = [0u8; 92];
        body[0x2A] = 0xFF;
        assert!(CharStatus::decode(&body).unwrap().gate_breach);
        body[0x2A] = 0xFE;
        assert!(!CharStatus::decode(&body).unwrap().gate_breach);
    }

    #[test]
    fn char_status_decodes_allegiance_from_flags2_ballista_flg() {
        const PET_INDEX_NOISE: u32 = 0x1234;
        let mut body = vec![0u8; CharStatus::MIN_LEN];
        let flags2 = (5u32 << CharStatus::BALLISTA_FLG_SHIFT) | PET_INDEX_NOISE;
        body[CharStatus::FLAGS2_OFFSET..CharStatus::FLAGS2_OFFSET + 4]
            .copy_from_slice(&flags2.to_le_bytes());
        assert_eq!(CharStatus::decode(&body).unwrap().allegiance, 5);

        // The belligerence case: base allegiance OR'd with the 0x08 bit that
        // char_status.cpp sets outside the Ferretory.
        body[CharStatus::FLAGS2_OFFSET..CharStatus::FLAGS2_OFFSET + 4].copy_from_slice(
            &((9u32 << CharStatus::BALLISTA_FLG_SHIFT) | PET_INDEX_NOISE).to_le_bytes(),
        );
        assert_eq!(CharStatus::decode(&body).unwrap().allegiance, 9);
    }
}

#[cfg(test)]
mod received_main_job_tests {
    use super::*;

    #[test]
    fn clistatus_main_job_requires_complete_stat_block_and_preserves_every_byte() {
        for main_job in [0, 1, 23, 255] {
            let mut body = vec![0; CliStatus::NEEDED];
            body[CliStatus::MJOB_NO_OFFSET] = main_job;
            assert_eq!(CliStatus::decode(&body).unwrap().mjob_no, main_job);
            body.extend([0xAA; 2]);
            assert_eq!(CliStatus::decode(&body).unwrap().mjob_no, main_job);
        }
        for len in 0..CliStatus::NEEDED {
            assert!(CliStatus::decode(&vec![0; len]).is_err());
        }
    }
}

#[cfg(test)]
mod self_effect_slot_tests {
    use super::*;

    fn source() -> [u8; 80] {
        let mut body = [0; 80];
        body[..32].fill(255);
        body[32..36].copy_from_slice(&7u32.to_le_bytes());
        body
    }

    #[test]
    fn self_effect_slots_preserve_packed_groups_zero_and_high_ff_values() {
        let mut body = source();
        body[72] = 0xE4;
        body[79] = 0x1B;
        body[4] = 0;
        let decoded = CharStatus::decode(&body).unwrap();
        assert_eq!(decoded.unique_no, 7);
        let slots = decoded.self_effects.unwrap();
        assert_eq!(&slots[..4], &[None, Some(511), Some(767), Some(1023)]);
        assert_eq!(slots[4], Some(0));
        assert_eq!(&slots[28..], &[Some(1023), Some(767), Some(511), None]);
        assert_eq!(&slots[5..28], &[None; 23]);
        body[72..80].fill(0);
        body[4] = 255;
        assert_eq!(
            CharStatus::decode(&body).unwrap().self_effects,
            Some([None; 32])
        );
    }

    #[test]
    fn self_effect_source_requires_every_high_byte_and_ignores_trailing_fields() {
        let body = source();
        for len in 0..CharStatus::MIN_LEN {
            assert!(
                matches!(CharStatus::decode(&body[..len]), Err(DecodeError::Truncated(64, got)) if got == len)
            );
        }
        for len in CharStatus::MIN_LEN..80 {
            assert_eq!(CharStatus::decode(&body[..len]).unwrap().self_effects, None);
        }
        assert_eq!(
            CharStatus::decode(&body).unwrap().self_effects,
            Some([None; 32])
        );
        let mut extended = body.to_vec();
        extended.extend([0xFF; 16]);
        assert_eq!(
            CharStatus::decode(&extended).unwrap().self_effects,
            Some([None; 32])
        );
    }

    #[test]
    fn self_effect_slot_values_cover_all_ten_bit_values_in_every_position() {
        for slot in 0..32 {
            for id in 0u16..=1023 {
                let mut body = source();
                body[slot] = id as u8;
                body[72 + slot / 4] = ((id >> 8) as u8) << (2 * (slot % 4));
                let mut expected = [None; 32];
                expected[slot] = (id != 255).then_some(id);
                assert_eq!(
                    CharStatus::decode(&body).unwrap().self_effects,
                    Some(expected),
                    "slot={slot}, id={id}"
                );
            }
        }
    }
}

#[cfg(test)]
mod coherent_job_context_tests {
    use super::*;

    #[test]
    fn existing_clistatus_gate_preserves_all_four_bytes_without_normalization() {
        let mut body = [0; 112];
        for len in 0..82 {
            assert!(CliStatus::decode(&body[..len]).is_err());
        }
        for jobs in [[0, 0, 0, 0], [255, 254, 253, 252], [3, 11, 1, 5]] {
            body[8..12].copy_from_slice(&jobs);
            for len in [82, 108, 112] {
                let decoded = CliStatus::decode(&body[..len]).unwrap();
                assert_eq!(
                    [
                        decoded.mjob_no,
                        decoded.mjob_lv,
                        decoded.sjob_no,
                        decoded.sjob_lv
                    ],
                    jobs
                );
            }
        }
    }

    #[test]
    fn char_status_decodes_the_self_gm_level_and_icon_flag() {
        let mut body = vec![0u8; CharStatus::MIN_LEN + 0x40];
        let status = CharStatus::decode(&body).unwrap();
        assert_eq!((status.gm_level, status.gm_icon), (0, false));
        body[CharStatus::FLAGS0_OFFSET + 3] = 7 << 5;
        body[CharStatus::FLAGS1_OFFSET + 3] = 0x80;
        let status = CharStatus::decode(&body).unwrap();
        assert_eq!((status.gm_level, status.gm_icon), (7, true));
        assert_eq!(status.allegiance, 0);
        assert_eq!(status.hpp, 0);
    }
}
