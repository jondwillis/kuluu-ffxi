//! The claim and party decisions behind nameplate name colours, kept apart from the colour table.
//! The battle music reads [`is_party_claimed`]; `nameplate_color` turns a [`NameColorChoice`]
//! into a drawn colour.
//!
//! research/XIClient/src/XIClient/source/World/Actor/ActorTelemetry.cpp — `NameColorSet` (selection).

use kuluu_snapshot::{Entity, EntityKind, PartyMember};

use crate::live_dead::LiveDead;
use crate::snapshot::defeated_status;

/// Semantic names for the `ncol` indices `NameColorSet` selects. Only the ones
/// reachable without a live event/ballista context are named here; the
/// GM-level and allegiance rows are addressed by table lookup instead.
pub mod ncol {
    /// A player who is not in your party — plain white.
    pub const PC: usize = 0;
    /// A party or alliance member, and a player's pet.
    pub const PARTY: usize = 1;
    /// Seeking party / seeking master / auto-invite.
    pub const SEEKING: usize = 2;
    pub const ANONYMOUS: usize = 3;
    /// NPCs, doors, lifts and scenery models.
    pub const NPC: usize = 4;
    /// A monster nobody has claimed.
    pub const MOB: usize = 5;
    /// A monster claimed by you or your own party.
    pub const CLAIMED_BY_PARTY: usize = 6;
    /// A monster claimed by anyone else.
    pub const CLAIMED_BY_OTHER: usize = 7;
    pub const YELL: usize = 8;
    pub const DEAD: usize = 9;
}

// research/XIClient/src/XIClient/source/World/Actor/ActorTelemetry.cpp `NameColorIndicesByState` —
// GmLevel indexes this from 3 upward; levels 0..2 fall through to the normal
// selection instead of taking a GM colour.
pub const GM_COLOR_INDICES: [usize; 8] = [10, 10, 11, 12, 13, 14, 15, 16];
pub const MIN_GM_LEVEL: u8 = 3;

/// ALLEGIANCE_TYPE values that pick a nation/team colour, and the `ncol` row
/// each one takes. vendor/server/data/enums/allegiance.yaml `ALLEGIANCE_TYPE`
/// names the allegiances; `NameColorSet` maps them to rows.
pub const ALLEGIANCE_COLOR_INDICES: [(u8, usize); 5] =
    [(2, 18), (3, 19), (4, 20), (5, 21), (6, 22)];

/// The `ncol` rows of BallistaInfo 1 to 7, which outrank the allegiance rows.
pub const BALLISTA_INFO_COLOR_INDICES: [usize; 7] = [18, 19, 20, 21, 22, 21, 22];

/// The allegiances the team block claims, and the gap inside them
/// (docs/conflict-nameplate-colour-research-20261202.md F5).
const TEAM_BLOCK: std::ops::RangeInclusive<u8> = 2..=0x63;
const TEAM_BLOCK_GAP: std::ops::RangeInclusive<u8> = 0x28..=0x2b;

/// The two sides of the team block that take the PC colour row and are in no Conflict match.
pub const PC_COLOR_SIDES: std::ops::RangeInclusive<u8> = 8..=9;

/// Whether the team block claims an allegiance.
pub fn in_team_block(allegiance: u8) -> bool {
    TEAM_BLOCK.contains(&allegiance) && !TEAM_BLOCK_GAP.contains(&allegiance)
}

/// Everything the colour rule needs about the viewer's own situation.
#[derive(Debug, Clone, Copy)]
pub struct SelfContext<'a> {
    pub self_id: Option<u32>,
    pub party: &'a [PartyMember],
    /// The player's server status byte. The player's own entity receives no 0x00D, so its
    /// `animation` and `hp_pct` do not follow a defeat.
    pub self_server_status: u8,
    /// The actors whose defeat outlasts the server's status, when the caller draws a name.
    pub live_dead: Option<&'a LiveDead>,
}

impl SelfContext<'_> {
    pub fn member(&self, id: u32) -> Option<&PartyMember> {
        self.party.iter().find(|m| m.id == id)
    }

    /// The party number every claim is compared against: the local player's.
    /// Retail reads it off the head of its own group list, which is always the
    /// local player (`NameColorSet`); our list arrives in server
    /// order, so look the player up by id and only fall back to the head.
    pub fn own_party_no(&self) -> Option<u8> {
        self.self_id
            .and_then(|id| self.member(id))
            .or_else(|| self.party.first())
            .map(|m| m.party_no)
    }
}

/// Which `ncol` row this actor's name draws in. `Blend(a, b)` is retail's
/// alliance-but-other-party claim colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameColorChoice {
    Row(usize),
    Blend(usize, usize),
}

/// Whether an entity's `CharFlags` carry their documented `CHAR_PC` meaning.
///
/// They only do on 0x0D. `CHAR_NPC` (0x0E) reuses the same bytes for unrelated
/// data — `ref<uint8>(0x20) = status` puts STATUS_TYPE over `Flags1`'s low byte
/// (so `MonsterFlag` is really `status & 1`, and 0 for a live mob), and
/// `ref<uint32>(0x21) = m_flags` covers the rest of `Flags1`, landing `m_flags`
/// bit 3 exactly on `LfgFlag` — which is why a plain NPC would otherwise draw in
/// the seeking-party colour. vendor/server/src/map/packets/entity_update.cpp
/// `CEntityUpdatePacket::updateWith`.
///
/// Retail reaches the same place from the other side: its 0x0E handler *zeroes*
/// LfgFlag, AutoPartyFlag, AnonymousFlag, PlayOnelineFlag, LinkShellFlag and
/// LinkDeadFlag rather than reading them off the packet
/// (research/XIClient/src/XIClient/source/Game/Net/Packets/s2c/0x00E.cpp `RecvCharNpc`).
///
/// `allegiance` (0x29), `charm` (0x27 bit 3), `trust` and `pet` (0x28) survive:
/// LSB writes those explicitly on 0x0E.
pub fn pc_flags_are_real(kind: EntityKind) -> bool {
    matches!(kind, EntityKind::Pc)
}

/// The `ncol` row the team block writes for a player, if it writes one. BallistaInfo, when
/// set, picks the row; otherwise the allegiance does. Allegiance 8 and 9 take the PC row, and
/// 0x20 to 0x27 alternate by parity. A value without a row writes nothing
/// (docs/conflict-nameplate-colour-research-20261202.md F5).
pub fn team_color_row(allegiance: u8, ballista_info: u8) -> Option<usize> {
    if !in_team_block(allegiance) {
        return None;
    }
    if ballista_info != 0 {
        return BALLISTA_INFO_COLOR_INDICES
            .get(usize::from(ballista_info) - 1)
            .copied();
    }
    match allegiance {
        side if PC_COLOR_SIDES.contains(&side) => Some(ncol::PC),
        0x20..=0x27 => Some(if allegiance & 1 == 0 { 18 } else { 19 }),
        _ => ALLEGIANCE_COLOR_INDICES
            .iter()
            .find(|(a, _)| *a == allegiance)
            .map(|&(_, row)| row),
    }
}

/// The team block: it colours players only, ahead of the GM, claim and social rows. A member
/// of the own party, other than the player, takes the party row instead. Opposing 8/9
/// belligerents are not told apart here.
pub fn team_color(entity: &Entity, ctx: SelfContext<'_>) -> Option<NameColorChoice> {
    if !pc_flags_are_real(entity.kind) {
        return None;
    }
    let flags = &entity.char_flags;
    let row = team_color_row(flags.allegiance, flags.ballista_info)?;
    let party_mate = ctx.self_id != Some(entity.id)
        && ctx
            .member(entity.id)
            .is_some_and(|m| ctx.own_party_no() == Some(m.party_no));
    Some(NameColorChoice::Row(if party_mate {
        ncol::PARTY
    } else {
        row
    }))
}

/// The defeated state the grey row follows. The player reads its own status byte; anyone else
/// reads its broadcast status byte or [`Entity::is_dead`]. [`LiveDead`] keeps the row through a
/// Raise get-up, after the status byte has left the defeat.
fn is_defeated(entity: &Entity, ctx: SelfContext<'_>) -> bool {
    if ctx.live_dead.is_some_and(|live| live.contains(entity.id)) {
        return true;
    }
    if ctx.self_id == Some(entity.id) {
        return defeated_status(ctx.self_server_status);
    }
    let fighter = matches!(
        entity.kind,
        EntityKind::Pc | EntityKind::Mob | EntityKind::Pet
    );
    entity.is_dead() || (fighter && defeated_status(entity.animation))
}

/// The `NameColorSet` branches that return before retail reaches the
/// claimed-monster block: doors/lifts/models and the dead
/// (research/XIClient/src/XIClient/source/World/Actor/ActorTelemetry.cpp ActorTelemetry::NameColorSet), then the
/// GM rows, whose `state >= 3` lookup returns ahead of the claim branch. A
/// player the team block colours ([`team_color`]) takes no GM row.
pub fn pre_claim_color(entity: &Entity, ctx: SelfContext<'_>) -> Option<NameColorChoice> {
    use NameColorChoice::Row;
    if entity.is_door()
        || matches!(
            entity.look,
            Some(kuluu_snapshot::EntityLook::Transport { .. })
        )
    {
        return Some(Row(ncol::NPC));
    }

    if is_defeated(entity, ctx) {
        return Some(Row(ncol::DEAD));
    }

    let flags = &entity.char_flags;
    // The team colour wins over the GM colour on the plate: the reference draws it at every
    // visible GM level
    // (docs/xi-trial-allegiance-pond-paired-observations-survey-5ef9-w11-20261203.json).
    if pc_flags_are_real(entity.kind)
        && flags.gm_level >= MIN_GM_LEVEL
        && team_color(entity, ctx).is_none()
    {
        if let Some(&row) = GM_COLOR_INDICES.get(usize::from(flags.gm_level)) {
            return Some(Row(row));
        }
    }

    None
}

/// Whether this actor is claimed by the player's party or alliance - the exact
/// decision retail hangs its battle-music flag off: `NameColorSet` raises
/// `GameManager::SomeMusicByte` from inside the branch that paints a
/// party- or alliance-claimed monster
/// (research/XIClient/src/XIClient/source/World/Actor/ActorTelemetry.cpp ActorTelemetry::NameColorSet). Only the
/// returns that precede that branch gate the music; it is deliberately not
/// derived from `nameplate_color::name_color_choice`.
pub fn is_party_claimed(entity: &Entity, ctx: SelfContext<'_>) -> bool {
    pre_claim_color(entity, ctx).is_none()
        && matches!(
            claim_color(entity, ctx),
            Some(
                NameColorChoice::Row(ncol::CLAIMED_BY_PARTY)
                    | NameColorChoice::Blend(ncol::CLAIMED_BY_PARTY, ncol::CLAIMED_BY_OTHER)
            )
        )
}

/// A monster whose claimer used Call for Help. The server sets entity flag
/// `CALL_FOR_HELP` (0x20), which lands on the `Yell` bit of the `CHAR_NPC`
/// flags word; the observed name takes the yell row's orange, ahead of the
/// claim colours (docs/help-call-for-help-observations-20261214.md).
pub fn is_called_for_help(entity: &Entity) -> bool {
    matches!(entity.kind, EntityKind::Mob) && entity.char_flags.yell
}

/// The claimed-monster block of `NameColorSet`. A claim only
/// colours something retail treats as a monster.
pub fn claim_color(entity: &Entity, ctx: SelfContext<'_>) -> Option<NameColorChoice> {
    // Retail gates this on Flags1.MonsterFlag; that bit is unusable against LSB
    // (see `pc_flags_are_real`), so gate on the classified kind instead.
    if !matches!(entity.kind, EntityKind::Mob) || entity.claim_id == 0 {
        return None;
    }
    let claimed_by_self = ctx.self_id == Some(entity.claim_id);
    let Some(member) = ctx.member(entity.claim_id) else {
        return Some(NameColorChoice::Row(if claimed_by_self {
            ncol::CLAIMED_BY_PARTY
        } else {
            ncol::CLAIMED_BY_OTHER
        }));
    };
    let same_party = ctx.own_party_no() == Some(member.party_no);
    Some(if same_party {
        NameColorChoice::Row(ncol::CLAIMED_BY_PARTY)
    } else {
        NameColorChoice::Blend(ncol::CLAIMED_BY_PARTY, ncol::CLAIMED_BY_OTHER)
    })
}
