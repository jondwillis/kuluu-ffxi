//! Retail nameplate status icons: which glyphs prefix an actor's name.
//!
//! Retail builds the plate as one string — icon markers, then a space, then the
//! name — and the icon glyphs live in the same `font    fontshp ` shape group
//! as the letters, at codes 0x8E..0xB1, cropped off the `menu    ustatshd`
//! sheet. research/XIClient/src/XIClient/source/World/Actor/ActorTelemetry.cpp
//! `BuildTelemetryActorName` assembles the prefix; :204
//! `GetPrimaryActorNameMarker` and :296 `GetSecondaryActorNameMarker` choose it.

use bevy::prelude::Resource;
use kuluu_render_core::name_claim::in_team_block;
use kuluu_snapshot::{CharFlags, Entity, EntityKind};

/// Glyph codes retail uses for the nameplate icons, indexed into the shape
/// group as `code - FIRST_GLYPH_CODE`
/// (`GetActorNameGlyphData`).
pub mod glyph {
    /// PlayOnelineFlag — the PlayOnline icon.
    pub const PLAY_ONLINE: u8 = 0x8E;
    pub const LINKDEAD: u8 = 0x8F;
    pub const AWAY: u8 = 0x90;
    /// LfgFlag — seeking party.
    pub const SEEKING: u8 = 0x91;
    /// The linkshell pearl. The one icon retail tints, using the actor's
    /// linkshell colour (`DrawActorNameText`).
    pub const LINKSHELL: u8 = 0x92;
    /// GM name markers, retail `GetPrimaryActorNameMarker`'s `ActorNameMarkers`
    /// table. GmLevel 1..=3 share the first glyph.
    pub const GM_1: u8 = 0x93; // GmLevel 1..=3
    pub const GM_4: u8 = 0x95; // GmLevel 3
    pub const GM_5: u8 = 0x96; // GmLevel 4
    pub const GM_6: u8 = 0x97; // GmLevel 5
    pub const GM_7: u8 = 0x98; // GmLevel 6
    pub const GM_8: u8 = 0x99; // GmLevel 7
    pub const BAZAAR: u8 = 0x9C;
    /// New Adventurer marker — the red question mark. Retail returns it for
    /// `AUDIT_130.BIT_21` in `GetPrimaryActorNameMarker`, just above bazaar; on
    /// LSB that state is `Flags3.NewCharacterFlag` (bit 23), which
    /// `CCharUpdatePacket::updateWith` writes under SendFlg.General from
    /// `!playerConfig.NewAdventurerOffFlg` — bit 10 of the `chars.settings`
    /// u32 (vendor/server/src/map/packets/char_update.cpp CCharUpdatePacket::updateWith, common/mmo.h).
    pub const NEW_PLAYER: u8 = 0xA1;
    /// Mentor marker — the blue globe with an "M". It sits in the same shape
    /// group as the other icons and is drawn when `Flags3.MentorFlag` is set
    /// (`/mentor` on, via `SAVE_CONF.MentorFlg`). The reference shows it in place
    /// of both the linkshell pearl and the New Adventurer question mark.
    pub const MENTOR: u8 = 0xA2;
    /// AutoPartyFlag — accepting invites automatically.
    pub const AUTO_PARTY: u8 = 0x9D;
    /// Level Sync, shown in place of the New Adventurer mark on each synced member
    /// (docs/level-sync-party-20261222.md).
    pub const LEVEL_SYNC: u8 = 0xA8;
    /// Ballista/besieged nation markers, selected by `Flags3.BallistaTeam`
    /// (ALLEGIANCE_TYPE) when the allegiance is a nation value. Retail
    /// `GetPrimaryActorNameMarker`'s ballista block
    /// (research/XIClient/src/XIClient/source/World/Actor/ActorTelemetry.cpp).
    pub const NATION_SAN_DORIA: u8 = 0x9E; // ALLEGIANCE SAN_DORIA (2)
    pub const NATION_BASTOK: u8 = 0x9F; // BASTOK (3)
    pub const NATION_WINDURST: u8 = 0xA0; // WINDURST (4)
    pub const NATION_BEAUFORT: u8 = 0xA3; // WYVERNS/Beaufort (5)
    pub const NATION_RABANASTRE: u8 = 0xA4; // GRIFFONS/Rabanastre (6)
    /// Besieged markers, returned immediately for the ballista team codes
    /// 0x20 through 0x27 (even/odd; ActorTelemetry.cpp).
    pub const BESIEGED_EVEN: u8 = 0xA6;
    pub const BESIEGED_ODD: u8 = 0xA7;
    /// Belligerent marker of allegiance 8 or 9, crossed weapons.
    pub const BELLIGERENT: u8 = 0xA9;
    /// Flamme holder, in place of the type 6 and 7 team glyph while the team word is set.
    pub const FLAMME: u8 = 0xA5;
    /// NPC away sub-glyphs for away sub-values 5, 6 and 7.
    pub const NPC_AWAY_5: u8 = 0xAE;
    pub const NPC_AWAY_6: u8 = 0xAF;
    pub const NPC_AWAY_7: u8 = 0xB0;
    /// Monstrosity marker — `MonstrosityFlags != 0`.
    pub const MONSTROSITY: u8 = 0xAB;
    /// The blue "i" of an NPC the server marks with [`super::NAMEVIS_ICON`].
    pub const NPC_INFO: u8 = 0xB1;
    /// The job-master star, drawn as a pair with its tail. Retail keys it off
    /// `Flags3.LfgMasterFlag` (`AUDIT_140.BIT_3`,
    /// research/XIClient/src/XIClient/source/Game/Net/Packets/s2c/0x00D.cpp RecvCharPc),
    /// which LSB hardcodes to 0 (vendor/server/src/map/packets/char_update.cpp
    /// CCharUpdatePacket::updateWith) — on this server the star comes from
    /// `Flags4.JobMasterFlag` instead.
    pub const JOB_MASTER: u8 = 0xAC;
    /// The half-scale companion glyph retail appends after JOB_MASTER
    /// (`DrawActorNameText`).
    pub const JOB_MASTER_TAIL: u8 = 0xAD;
    /// Not a glyph code. Marks a plate that draws the job-master star run
    /// (`Flags4.JobMasterFlag`): three stars above the name, centred over the
    /// whole plate, not part of the icon prefix. The stars use glyph
    /// [`JOB_MASTER_TAIL`], whose art is a star.
    pub const JOB_MASTER_CROWN: u8 = 0xFF;
}

/// `GetActorNameGlyphData` — the shape group starts at
/// the space character.
pub const FIRST_GLYPH_CODE: u8 = 0x20;

/// `GetPrimaryActorNameMarker` — retail's GmLevel marker
/// table, verbatim. Index 0 is unreachable: the lookup is guarded on a non-zero
/// level, so a level-0 actor keeps whatever marker it already had.
const GM_MARKERS: [u8; 8] = [
    glyph::GM_1,
    glyph::GM_1,
    glyph::GM_1,
    glyph::GM_4,
    glyph::GM_5,
    glyph::GM_6,
    glyph::GM_7,
    glyph::GM_8,
];

/// The namevis bit that puts the "i" icon on a non-player, on its plate and in the Target window
/// (kuluu-next-kege: in the reference, 0x00E byte 0x2B is 0x01 on the A.M.A.N. Liaison and 0 on
/// the Greeter Moogle beside it).
const NAMEVIS_ICON: u8 = 0x01;

fn npc_info_marker(entity: &Entity) -> Option<u8> {
    entity
        .name_vis
        .is_some_and(|flags| flags & NAMEVIS_ICON != 0)
        .then_some(glyph::NPC_INFO)
}

/// The icon prefix for an actor's nameplate, in draw order (leftmost first).
///
/// Retail's rule is a strict priority list, not a set: the primary marker is
/// the *first* matching condition, and a secondary marker may follow it.
/// `BuildTelemetryActorName` seeds the primary slot with the linkshell pearl,
/// so the pearl shows unless a higher-priority state replaces it.
///
/// A non-player carries no player icon. It shows the [`npc_info_marker`], else the away
/// sub-glyph or the team glyph of [`resolve_primary`] (docs/lock-ak76-survey-67d9-p64-20261205.json,
/// docs/lock-bundle-ak76-paired-observations-20261203-w54.json).
pub fn nameplate_markers(entity: &Entity) -> Vec<u8> {
    let mut markers = Vec::new();
    if !matches!(entity.kind, EntityKind::Pc) {
        markers.extend(npc_info_marker(entity).or_else(|| non_player_marker(entity)));
        return markers;
    }
    let flags = &entity.char_flags;

    // Retail expands every star in the marker string into a half-scale pair at
    // draw time (research/XIClient/src/XIClient/source/Rendering/Active/CXiActorNameDraw.cpp DrawActorNameText), so append the
    // tail after each occurrence — a ballista-allegiance job master carries two.
    let push_marker = |markers: &mut Vec<u8>, code: u8| {
        markers.push(code);
        if code == glyph::JOB_MASTER {
            markers.push(glyph::JOB_MASTER_TAIL);
        }
    };

    if let Some(primary) = primary_marker(flags, entity.monstrosity, true) {
        push_marker(&mut markers, primary);
        if let Some(secondary) = secondary_marker(flags) {
            push_marker(&mut markers, secondary);
        }
    }
    // `Flags4.JobMasterFlag` is not an icon of the prefix. The reference draws
    // its star run above the name, whatever the primary marker is
    // (kuluu-next-fk50.10, docs/nameplate-bazaar-star-observations.json).
    if flags.job_master_display {
        markers.push(glyph::JOB_MASTER_CROWN);
    }
    markers
}

/// The plate glyph of a non-player beyond the "i" icon: the away sub-glyph or the team glyph.
/// The other primary rows are not observed on a non-player plate.
fn non_player_marker(entity: &Entity) -> Option<u8> {
    let flags = &entity.char_flags;
    if in_team_block(flags.allegiance) {
        return team_marker(flags);
    }
    if flags.away {
        return away_sub_marker(flags.npc_away_sub);
    }
    None
}

fn away_sub_marker(sub: u8) -> Option<u8> {
    match sub {
        5 => Some(glyph::NPC_AWAY_5),
        6 => Some(glyph::NPC_AWAY_6),
        7 => Some(glyph::NPC_AWAY_7),
        _ => None,
    }
}

/// The glyph the Target window header draws for its current target.
///
/// Observed in the reference (docs/gap-731-header-icon-paired-observations-20261203.json,
/// T1-T11) and specified in bead kuluu-next-bobe: the header shares the
/// nameplate's precedence list but has no linkshell pearl seed and no
/// secondary slot, and allegiance 8 or 9 shows [`glyph::BELLIGERENT`] above it.
/// Unlike the nameplate it runs for every target kind.
pub fn header_marker(entity: &Entity) -> Option<u8> {
    if matches!(entity.char_flags.allegiance, 8 | 9) {
        return Some(glyph::BELLIGERENT);
    }
    if !matches!(entity.kind, EntityKind::Pc) {
        if let Some(info) = npc_info_marker(entity) {
            return Some(info);
        }
    }
    resolve_primary(entity, false)
}

/// The primary marker for any entity kind. On a non-player the 0x0E update
/// clears seeking, auto-party, PlayOnline, linkshell, linkdead and job master
/// and never writes mentor or new adventurer, so those cannot show. An away
/// non-player shows its sub-glyph and never falls through.
fn resolve_primary(entity: &Entity, pearl_seed: bool) -> Option<u8> {
    if matches!(entity.kind, EntityKind::Pc) {
        return primary_marker(&entity.char_flags, entity.monstrosity, pearl_seed);
    }
    let mut flags = entity.char_flags;
    flags.lfg = false;
    flags.auto_party = false;
    flags.play_online = false;
    flags.linkshell = false;
    flags.linkdead = false;
    flags.lfg_master = false;
    flags.mentor = false;
    flags.new_character = false;
    if flags.away && !in_team_block(flags.allegiance) {
        return away_sub_marker(entity.char_flags.npc_away_sub);
    }
    primary_marker(&flags, false, pearl_seed)
}

/// The nameplate text of the own character while it is not the character's
/// name. A monipulator's owner sets it.
#[derive(Resource, Default, Debug, PartialEq, Eq)]
pub struct OwnNameplateText(pub Option<String>);

/// The nameplate text of each other player's monipulator, by entity id. The owner of
/// [`OwnNameplateText`] sets it.
#[derive(Resource, Default, Debug, PartialEq, Eq)]
pub struct MonsterNameplateText(pub std::collections::HashMap<u32, String>);

/// `GetPrimaryActorNameMarker`, restricted to the states the snapshot carries.
/// The pet/trust-link markers keyed off `AUDIT_130` come from s2c 0x067
/// ActorSupplement, which LSB does not implement (no "Supplement" in
/// vendor/server/src/map), so they are omitted rather than guessed. The away
/// sub-case for a specific server type (`ServerID & 0xFF000000 == 0x01000000`)
/// is likewise skipped: it is not the retail NA/LSB path.
///
/// Deliberately NOT implemented, with reasons (do not re-derive):
/// - Glyphs 0x94 (`AUDIT_1DA`) and the second 0x93 (`AUDIT_130.BIT_22`) ride only
///   s2c 0x067 RecvActorSupplement fields that LSB leaves zero.
/// - The 0xA2/0xB1 bazaar check reads `AUDIT_130.BIT_20`, which the client sets
///   only in the 0x00E NPC path (research/XIClient/src/XIClient/source/Game/Net/Packets/s2c/0x00E.cpp ActorTelemetry::IsOnChair);
///   the PC bazaar is `AUDIT_128.BIT_9` → glyph 0x9C, which we do draw.
/// - The campaign special markers (glyphs 0xC8-0xCB/0xCD via
///   `GetSpecialActorNameMarker`, keyed off Flags4 bits 2-5) are not decodable:
///   LSB never sets those bits and the glyphs do not exist in the NA `fontshp`
///   shape group, which ends at 0xB1.
fn primary_marker(flags: &CharFlags, monstrosity: bool, pearl_seed: bool) -> Option<u8> {
    // The seed: an actor in a linkshell starts with the pearl in the primary
    // slot, and every check below may overwrite it (`BuildTelemetryActorName`).
    let seed = (pearl_seed && flags.linkshell).then_some(glyph::LINKSHELL);

    if flags.play_online {
        return Some(glyph::PLAY_ONLINE);
    }
    if flags.linkdead {
        return Some(glyph::LINKDEAD);
    }
    if monstrosity {
        return Some(glyph::MONSTROSITY);
    }

    // The team/conflict block. For an allegiance in the combatant range it always returns, so
    // nothing below can show: the team glyph, or the seed without one
    // (docs/conflict-nameplate-colour-research-20261202.md F6).
    if in_team_block(flags.allegiance) {
        return team_marker(flags).or(seed);
    }

    if flags.away {
        return Some(glyph::AWAY);
    }
    if !flags.gm_icon && flags.gm_level != 0 {
        if let Some(&marker) = GM_MARKERS.get(usize::from(flags.gm_level)) {
            return Some(marker);
        }
    }
    // The primary star check is `Flags3.LfgMasterFlag`. LSB hardcodes that
    // flag to 0; its Flags4.JobMasterFlag draws the star run instead (see
    // `nameplate_markers`).
    if flags.lfg_master {
        return Some(glyph::JOB_MASTER);
    }
    if flags.auto_party {
        return Some(glyph::AUTO_PARTY);
    }
    if flags.lfg {
        return Some(glyph::SEEKING);
    }
    // Observed above the pearl and the New Adventurer mark. Its rank against
    // away, GM, auto-party and seeking has not been observed, so the slot just
    // above New Adventurer is provisional.
    if flags.mentor {
        return Some(glyph::MENTOR);
    }
    // Observed in place of the New Adventurer mark. Its rank against the marks
    // above has not been observed.
    if flags.level_sync {
        return Some(glyph::LEVEL_SYNC);
    }
    if flags.new_character {
        return Some(glyph::NEW_PLAYER);
    }
    if flags.bazaar {
        return Some(glyph::BAZAAR);
    }

    seed
}

/// The glyph of the team/conflict block, or none. The type is BallistaInfo, or
/// `allegiance - 1` for allegiance up to 6 without it. Types 1 to 5 take the five nation
/// glyphs; types 6 and 7 repeat the last two. Besieged codes 0x20 to 0x27 override the type
/// and alternate by parity. Allegiance 8 and 9 take the belligerent glyph. Types 6 and 7 with a
/// non-zero team word take the Flamme-holder glyph.
fn team_marker(flags: &CharFlags) -> Option<u8> {
    if matches!(flags.allegiance, 8 | 9) {
        return Some(glyph::BELLIGERENT);
    }
    if matches!(flags.allegiance, 0x20..=0x27) {
        return Some(if flags.allegiance & 1 == 0 {
            glyph::BESIEGED_EVEN
        } else {
            glyph::BESIEGED_ODD
        });
    }
    let kind = match flags.ballista_info {
        0 if flags.allegiance <= 6 => flags.allegiance - 1,
        info => info,
    };
    if matches!(kind, 6 | 7) && flags.team_word != 0 {
        return Some(glyph::FLAMME);
    }
    match kind {
        1 => Some(glyph::NATION_SAN_DORIA),
        2 => Some(glyph::NATION_BASTOK),
        3 => Some(glyph::NATION_WINDURST),
        4 | 6 => Some(glyph::NATION_BEAUFORT),
        5 | 7 => Some(glyph::NATION_RABANASTRE),
        _ => None,
    }
}

/// `GetSecondaryActorNameMarker`. Retail bails out of
/// the whole slot unless the actor is in the ballista/besieged allegiance range
/// (or is a pet, which rides a packet we do not decode), so ordinary play draws
/// one icon, not two.
fn secondary_marker(flags: &CharFlags) -> Option<u8> {
    if !in_team_block(flags.allegiance) {
        return None;
    }
    if flags.lfg_master {
        return Some(glyph::JOB_MASTER);
    }
    if flags.auto_party {
        return Some(glyph::AUTO_PARTY);
    }
    if flags.lfg {
        return Some(glyph::SEEKING);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_snapshot::Vec3;

    /// The first allegiance of the team block, and the first of the gap inside it.
    const SECONDARY_ALLEGIANCE_MIN: u8 = 2;
    const SECONDARY_ALLEGIANCE_GAP: std::ops::RangeInclusive<u8> = 0x28..=0x2B;

    fn pc() -> Entity {
        Entity {
            id: 0x0100_0001,
            act_index: 1,
            kind: EntityKind::Pc,
            name: Some("Test".into()),
            pos: Vec3::default(),
            heading: 0,
            hp_pct: Some(100),
            bt_target_id: 0,
            face_target: 0,
            position_update: None,
            name_vis: None,
            claim_id: 0,
            speed: 25,
            speed_base: 25,
            look: None,
            animation: 0,
            animationsub: 0,
            mount: None,
            status: 0,
            char_flags: CharFlags::default(),
            monstrosity: false,
            monster_name: None,
            costume: None,
        }
    }

    #[test]
    fn level_sync_replaces_the_new_player_mark_and_clears() {
        let mut flags = CharFlags {
            new_character: true,
            linkshell: true,
            level_sync: true,
            ..Default::default()
        };
        assert_eq!(primary_marker(&flags, false, true), Some(glyph::LEVEL_SYNC));
        flags.level_sync = false;
        assert_eq!(primary_marker(&flags, false, true), Some(glyph::NEW_PLAYER));
    }

    #[test]
    fn the_namevis_icon_bit_marks_a_non_player() {
        let mut npc = pc();
        npc.kind = EntityKind::Npc;
        assert!(nameplate_markers(&npc).is_empty());
        npc.name_vis = Some(NAMEVIS_ICON);
        assert_eq!(nameplate_markers(&npc), [glyph::NPC_INFO]);
        assert_eq!(header_marker(&npc), Some(glyph::NPC_INFO));

        let mut player = pc();
        player.name_vis = Some(NAMEVIS_ICON);
        assert!(!nameplate_markers(&player).contains(&glyph::NPC_INFO));
    }

    #[test]
    fn a_plain_player_gets_no_icons() {
        assert!(nameplate_markers(&pc()).is_empty());
    }

    #[test]
    fn mentor_replaces_the_new_adventurer_mark_and_the_pearl() {
        let mut e = pc();
        e.char_flags.linkshell = true;
        e.char_flags.new_character = true;
        assert_eq!(nameplate_markers(&e), vec![glyph::NEW_PLAYER]);
        e.char_flags.mentor = true;
        assert_eq!(nameplate_markers(&e), vec![glyph::MENTOR]);
        e.char_flags.new_character = false;
        assert_eq!(nameplate_markers(&e), vec![glyph::MENTOR]);
        e.char_flags.mentor = false;
        assert_eq!(nameplate_markers(&e), vec![glyph::LINKSHELL]);
    }

    #[test]
    fn a_linkshell_member_gets_the_pearl() {
        let mut e = pc();
        e.char_flags.linkshell = true;
        assert_eq!(nameplate_markers(&e), vec![glyph::LINKSHELL]);
    }

    #[test]
    fn non_players_never_draw_icons() {
        for kind in [
            EntityKind::Npc,
            EntityKind::Mob,
            EntityKind::Pet,
            EntityKind::Other,
        ] {
            let mut e = pc();
            e.kind = kind;
            e.char_flags.linkshell = true;
            e.char_flags.away = true;
            assert!(
                nameplate_markers(&e).is_empty(),
                "0x0E clears every marker flag ({kind:?})"
            );
        }
    }

    #[test]
    fn away_outranks_the_pearl_in_the_primary_slot() {
        let mut e = pc();
        e.char_flags.linkshell = true;
        e.char_flags.away = true;
        assert_eq!(nameplate_markers(&e), vec![glyph::AWAY]);
    }

    #[test]
    fn linkdead_outranks_away_and_playonline_outranks_both() {
        let mut e = pc();
        e.char_flags.away = true;
        e.char_flags.linkdead = true;
        assert_eq!(nameplate_markers(&e), vec![glyph::LINKDEAD]);

        e.char_flags.play_online = true;
        assert_eq!(nameplate_markers(&e), vec![glyph::PLAY_ONLINE]);
    }

    #[test]
    fn gm_levels_from_one_upward_take_retails_gm_marker() {
        let mut e = pc();
        e.char_flags.linkshell = true;
        for level in 1..=7u8 {
            e.char_flags.gm_level = level;
            assert_eq!(
                nameplate_markers(&e),
                vec![GM_MARKERS[usize::from(level)]],
                "gm level {level}"
            );
        }
    }

    #[test]
    fn gm_level_zero_leaves_the_pearl_alone() {
        let mut e = pc();
        e.char_flags.linkshell = true;
        e.char_flags.gm_level = 0;
        assert_eq!(nameplate_markers(&e), vec![glyph::LINKSHELL]);
    }

    /// `Flags2.GmIconFlag` is retail's "let the other icons show alongside the
    /// GM name colour" switch (char_update.cpp `CCharUpdatePacket::updateWith`),
    /// so it suppresses the GM glyph itself (`GetPrimaryActorNameMarker`).
    #[test]
    fn the_gm_icon_flag_suppresses_the_gm_marker() {
        let mut e = pc();
        e.char_flags.linkshell = true;
        e.char_flags.gm_level = 3;
        e.char_flags.gm_icon = true;
        assert_eq!(nameplate_markers(&e), vec![glyph::LINKSHELL]);
    }

    #[test]
    fn a_new_adventurer_gets_the_question_mark() {
        let mut e = pc();
        e.char_flags.new_character = true;
        assert_eq!(nameplate_markers(&e), vec![glyph::NEW_PLAYER]);

        e.char_flags.bazaar = true;
        e.char_flags.linkshell = true;
        assert_eq!(
            nameplate_markers(&e),
            vec![glyph::NEW_PLAYER],
            "the ? beats bazaar and the pearl"
        );
        e.char_flags.lfg = true;
        assert_eq!(
            nameplate_markers(&e),
            vec![glyph::SEEKING],
            "seeking outranks the ?; allegiance back to 0 keeps the secondary slot shut"
        );
    }

    #[test]
    fn the_bazaar_icon_is_the_lowest_priority_primary() {
        let mut e = pc();
        e.char_flags.bazaar = true;
        assert_eq!(nameplate_markers(&e), vec![glyph::BAZAAR]);

        e.char_flags.lfg = true;
        assert_eq!(
            nameplate_markers(&e),
            vec![glyph::SEEKING],
            "seeking outranks bazaar for the primary slot"
        );
    }

    #[test]
    fn the_bazaar_icon_still_beats_the_bare_pearl() {
        let mut e = pc();
        e.char_flags.linkshell = true;
        e.char_flags.bazaar = true;
        assert_eq!(nameplate_markers(&e), vec![glyph::BAZAAR]);
    }

    #[test]
    fn the_job_master_star_draws_with_its_tail_glyph() {
        let mut e = pc();
        e.char_flags.lfg_master = true;
        assert_eq!(
            nameplate_markers(&e),
            vec![glyph::JOB_MASTER, glyph::JOB_MASTER_TAIL]
        );
    }

    /// LSB's job-master state, `Flags4.JobMasterFlag`, never takes an icon
    /// slot: the reference draws the star run above the name on top of the
    /// plate's own marker (bazaar sack, ?, linkshell pearl).
    #[test]
    fn the_job_master_display_flag_adds_the_crown_and_keeps_the_marker() {
        let mut e = pc();
        e.char_flags.job_master_display = true;
        assert_eq!(nameplate_markers(&e), vec![glyph::JOB_MASTER_CROWN]);

        e.char_flags.linkshell = true;
        assert_eq!(
            nameplate_markers(&e),
            vec![glyph::LINKSHELL, glyph::JOB_MASTER_CROWN]
        );

        e.char_flags.bazaar = true;
        assert_eq!(
            nameplate_markers(&e),
            vec![glyph::BAZAAR, glyph::JOB_MASTER_CROWN],
            "an open bazaar replaces the pearl (reference trial)"
        );

        e.char_flags.new_character = true;
        assert_eq!(
            nameplate_markers(&e),
            vec![glyph::NEW_PLAYER, glyph::JOB_MASTER_CROWN],
            "the ? outranks the bazaar sack (reference trial)"
        );

        e.char_flags.away = true;
        assert_eq!(
            nameplate_markers(&e),
            vec![glyph::AWAY, glyph::JOB_MASTER_CROWN]
        );
    }

    /// Retail's own primary star, `Flags3.LfgMasterFlag`, stays an icon.
    #[test]
    fn the_lfg_master_flag_keeps_its_star_icon_pair() {
        let mut e = pc();
        e.char_flags.lfg_master = true;
        assert_eq!(
            nameplate_markers(&e),
            vec![glyph::JOB_MASTER, glyph::JOB_MASTER_TAIL]
        );
    }

    /// Only the ballista secondary slot repeats a star, and only for the
    /// retail flag.
    #[test]
    fn the_secondary_slot_ignores_the_job_master_display_flag() {
        let mut e = pc();
        e.char_flags.job_master_display = true;
        e.char_flags.allegiance = SECONDARY_ALLEGIANCE_MIN;
        assert_eq!(
            nameplate_markers(&e),
            vec![glyph::NATION_SAN_DORIA, glyph::JOB_MASTER_CROWN]
        );
    }

    #[test]
    fn ordinary_play_draws_a_single_icon() {
        let mut e = pc();
        e.char_flags.away = true;
        e.char_flags.lfg = true;
        assert_eq!(
            nameplate_markers(&e),
            vec![glyph::AWAY],
            "the secondary slot stays shut outside the ballista allegiance range"
        );
    }

    #[test]
    fn the_secondary_slot_opens_inside_the_ballista_allegiance_range() {
        let mut e = pc();
        e.char_flags.away = true;
        e.char_flags.lfg = true;
        e.char_flags.allegiance = SECONDARY_ALLEGIANCE_MIN;
        assert_eq!(
            nameplate_markers(&e),
            vec![glyph::NATION_SAN_DORIA, glyph::SEEKING]
        );

        e.char_flags.allegiance = *SECONDARY_ALLEGIANCE_GAP.start();
        assert_eq!(
            nameplate_markers(&e),
            vec![glyph::AWAY],
            "the 0x28..0x2B categories are excluded"
        );
    }

    #[test]
    fn monstrosity_outranks_away_and_gm_but_not_linkdead() {
        let mut e = pc();
        e.monstrosity = true;
        e.char_flags.away = true;
        e.char_flags.gm_level = 5;
        assert_eq!(nameplate_markers(&e), vec![glyph::MONSTROSITY]);

        e.char_flags.linkdead = true;
        assert_eq!(nameplate_markers(&e), vec![glyph::LINKDEAD]);
    }

    #[test]
    fn a_monstrosity_in_a_linkshell_still_shows_the_marker_not_the_pearl() {
        let mut e = pc();
        e.monstrosity = true;
        e.char_flags.linkshell = true;
        assert_eq!(nameplate_markers(&e), vec![glyph::MONSTROSITY]);
    }

    #[test]
    fn ballista_nation_allegiance_selects_the_nation_marker() {
        let cases = [
            (2u8, glyph::NATION_SAN_DORIA),
            (3, glyph::NATION_BASTOK),
            (4, glyph::NATION_WINDURST),
            (5, glyph::NATION_BEAUFORT),
            (6, glyph::NATION_RABANASTRE),
        ];
        for (allegiance, want) in cases {
            let mut e = pc();
            e.char_flags.allegiance = allegiance;
            assert_eq!(nameplate_markers(&e), vec![want], "allegiance {allegiance}");
        }
    }

    #[test]
    fn the_team_block_returns_above_away() {
        let mut e = pc();
        e.char_flags.allegiance = 2;
        e.char_flags.away = true;
        assert_eq!(nameplate_markers(&e), vec![glyph::NATION_SAN_DORIA]);
    }

    #[test]
    fn besieged_team_codes_return_immediately_above_away_and_gm() {
        let mut e = pc();
        e.char_flags.allegiance = 0x20;
        e.char_flags.away = true;
        e.char_flags.gm_level = 4;
        assert_eq!(nameplate_markers(&e), vec![glyph::BESIEGED_EVEN]);

        e.char_flags.allegiance = 0x21;
        assert_eq!(nameplate_markers(&e), vec![glyph::BESIEGED_ODD]);
    }

    /// Reference paired trial T1-T11 (docs/gap-731-header-icon-paired-observations-20261203.json).
    #[test]
    fn header_matches_the_paired_trial_states() {
        let mut e = pc();
        assert_eq!(header_marker(&e), None, "T1");
        e.char_flags.new_character = true;
        assert_eq!(header_marker(&e), Some(glyph::NEW_PLAYER), "T2");
        e.char_flags.anonymous = true;
        assert_eq!(
            header_marker(&e),
            Some(glyph::NEW_PLAYER),
            "T3 anon has no glyph"
        );
        e.char_flags.anonymous = false;
        e.char_flags.mentor = true;
        assert_eq!(header_marker(&e), Some(glyph::MENTOR), "T4");
        e.char_flags.mentor = false;
        e.char_flags.away = true;
        assert_eq!(header_marker(&e), Some(glyph::AWAY), "T5");
        e.char_flags.away = false;
        e.char_flags.gm_level = 7;
        assert_eq!(header_marker(&e), Some(glyph::GM_8), "T6a");
        e.char_flags.gm_level = 3;
        assert_eq!(header_marker(&e), Some(glyph::GM_4), "T6b");
        e.char_flags.gm_icon = true;
        assert_eq!(header_marker(&e), Some(glyph::NEW_PLAYER), "T7 GM hidden");
        e.char_flags.gm_icon = false;
        e.char_flags.away = true;
        e.char_flags.new_character = false;
        assert_eq!(header_marker(&e), Some(glyph::AWAY), "T8 away over GM");
        e.char_flags = CharFlags {
            new_character: true,
            mentor: true,
            away: true,
            gm_level: 7,
            anonymous: true,
            ..CharFlags::default()
        };
        assert_eq!(header_marker(&e), Some(glyph::AWAY), "T9 all set");
    }

    #[test]
    fn header_self_target_follows_the_same_precedence() {
        let mut e = pc();
        e.char_flags.new_character = true;
        assert_eq!(header_marker(&e), Some(glyph::NEW_PLAYER), "T10a");
        e.char_flags.away = true;
        assert_eq!(header_marker(&e), Some(glyph::AWAY), "T10b");
    }

    #[test]
    fn a_plain_npc_target_shows_no_header_icon() {
        for kind in [EntityKind::Npc, EntityKind::Mob, EntityKind::Pet] {
            let mut e = pc();
            e.kind = kind;
            assert_eq!(header_marker(&e), None, "T11 {kind:?}");
            e.char_flags.new_character = true;
            e.char_flags.mentor = true;
            e.char_flags.lfg = true;
            e.char_flags.linkshell = true;
            assert_eq!(
                header_marker(&e),
                None,
                "0x0E never writes these flags ({kind:?})"
            );
        }
    }

    #[test]
    fn header_has_no_pearl_and_no_secondary_slot() {
        let mut e = pc();
        e.char_flags.linkshell = true;
        assert_eq!(header_marker(&e), None);
        assert_eq!(nameplate_markers(&e), vec![glyph::LINKSHELL]);

        e.char_flags.allegiance = 2;
        e.char_flags.lfg = true;
        assert_eq!(header_marker(&e), Some(glyph::NATION_SAN_DORIA));
        assert_eq!(
            nameplate_markers(&e),
            vec![glyph::NATION_SAN_DORIA, glyph::SEEKING]
        );
    }

    #[test]
    fn header_belligerent_allegiance_overrides_the_resolver() {
        for allegiance in [8u8, 9] {
            let mut e = pc();
            e.char_flags.allegiance = allegiance;
            e.char_flags.away = true;
            e.char_flags.play_online = true;
            assert_eq!(header_marker(&e), Some(glyph::BELLIGERENT));
            e.kind = EntityKind::Npc;
            assert_eq!(header_marker(&e), Some(glyph::BELLIGERENT));
        }
    }

    #[test]
    fn header_precedence_rows_in_order() {
        let mut e = pc();
        e.monstrosity = true;
        e.char_flags = CharFlags {
            play_online: true,
            linkdead: true,
            allegiance: 2,
            away: true,
            gm_level: 5,
            lfg_master: true,
            auto_party: true,
            lfg: true,
            mentor: true,
            new_character: true,
            bazaar: true,
            ..CharFlags::default()
        };
        let mut seen = Vec::new();
        let steps: [fn(&mut Entity); 10] = [
            |e| e.char_flags.play_online = false,
            |e| e.char_flags.linkdead = false,
            |e| e.monstrosity = false,
            |e| e.char_flags.allegiance = 0,
            |e| e.char_flags.away = false,
            |e| e.char_flags.gm_level = 0,
            |e| e.char_flags.lfg_master = false,
            |e| e.char_flags.auto_party = false,
            |e| e.char_flags.lfg = false,
            |e| e.char_flags.mentor = false,
        ];
        seen.push(header_marker(&e));
        for step in steps {
            step(&mut e);
            seen.push(header_marker(&e));
        }
        e.char_flags.new_character = false;
        seen.push(header_marker(&e));
        e.char_flags.bazaar = false;
        seen.push(header_marker(&e));
        let want = [
            glyph::PLAY_ONLINE,
            glyph::LINKDEAD,
            glyph::MONSTROSITY,
            glyph::NATION_SAN_DORIA,
            glyph::AWAY,
            glyph::GM_6,
            glyph::JOB_MASTER,
            glyph::AUTO_PARTY,
            glyph::SEEKING,
            glyph::MENTOR,
            glyph::NEW_PLAYER,
            glyph::BAZAAR,
        ];
        let want: Vec<_> = want.iter().map(|g| Some(*g)).chain([None]).collect();
        assert_eq!(seen, want);
    }

    #[test]
    fn header_team_block_covers_nation_besieged_and_blocks_lower_rows() {
        let mut e = pc();
        e.char_flags.away = true;
        e.char_flags.new_character = true;
        for (allegiance, want) in [
            (2u8, Some(glyph::NATION_SAN_DORIA)),
            (6, Some(glyph::NATION_RABANASTRE)),
            (7, None),
            (0x10, None),
            (0x20, Some(glyph::BESIEGED_EVEN)),
            (0x27, Some(glyph::BESIEGED_ODD)),
            (0x28, Some(glyph::AWAY)),
            (0x63, None),
            (0x64, Some(glyph::AWAY)),
        ] {
            e.char_flags.allegiance = allegiance;
            assert_eq!(header_marker(&e), want, "allegiance {allegiance:#x}");
        }
    }

    #[test]
    fn an_away_npc_shows_its_sub_glyph_and_never_falls_through() {
        let mut e = pc();
        e.kind = EntityKind::Npc;
        e.char_flags.away = true;
        e.char_flags.gm_level = 3;
        for (sub, want) in [
            (5u8, Some(glyph::NPC_AWAY_5)),
            (6, Some(glyph::NPC_AWAY_6)),
            (7, Some(glyph::NPC_AWAY_7)),
            (0, None),
            (4, None),
        ] {
            e.char_flags.npc_away_sub = sub;
            assert_eq!(header_marker(&e), want, "sub {sub}");
            assert_eq!(nameplate_markers(&e), want.into_iter().collect::<Vec<_>>());
        }
        e.char_flags.away = false;
        assert_eq!(header_marker(&e), Some(glyph::GM_4), "NPCs show GM glyphs");
        e.char_flags.gm_level = 0;
        e.char_flags.bazaar = true;
        assert_eq!(header_marker(&e), Some(glyph::BAZAAR));
    }

    #[test]
    fn allegiance_8_and_9_draw_the_belligerent_marker_on_the_plate() {
        for allegiance in [8u8, 9] {
            let mut e = pc();
            e.char_flags.allegiance = allegiance;
            assert_eq!(nameplate_markers(&e), vec![glyph::BELLIGERENT]);
        }
    }

    #[test]
    fn a_flamme_holder_replaces_the_type_6_and_7_team_glyph() {
        let mut e = pc();
        e.char_flags.allegiance = 6;
        for (info, without) in [(6, glyph::NATION_BEAUFORT), (7, glyph::NATION_RABANASTRE)] {
            e.char_flags.ballista_info = info;
            e.char_flags.team_word = 0;
            assert_eq!(nameplate_markers(&e), vec![without]);
            e.char_flags.team_word = 1;
            assert_eq!(nameplate_markers(&e), vec![glyph::FLAMME]);
            assert_eq!(header_marker(&e), Some(glyph::FLAMME));
        }
        e.char_flags.ballista_info = 5;
        assert_eq!(nameplate_markers(&e), vec![glyph::NATION_RABANASTRE]);
    }

    #[test]
    fn a_non_player_in_the_team_block_draws_the_team_glyph() {
        for (allegiance, want) in [
            (2u8, glyph::NATION_SAN_DORIA),
            (3, glyph::NATION_BASTOK),
            (4, glyph::NATION_WINDURST),
            (5, glyph::NATION_BEAUFORT),
            (6, glyph::NATION_RABANASTRE),
        ] {
            let mut e = pc();
            e.kind = EntityKind::Npc;
            e.char_flags.allegiance = allegiance;
            assert_eq!(nameplate_markers(&e), vec![want], "allegiance {allegiance}");
        }
    }

    #[test]
    fn every_marker_is_inside_the_shape_group_icon_range() {
        let mut e = pc();
        e.char_flags = CharFlags {
            play_online: true,
            linkdead: true,
            away: true,
            lfg: true,
            linkshell: true,
            bazaar: true,
            auto_party: true,
            lfg_master: true,
            gm_level: 7,
            allegiance: SECONDARY_ALLEGIANCE_MIN,
            ..CharFlags::default()
        };
        for monstrosity in [false, true] {
            e.monstrosity = monstrosity;
            for marker in nameplate_markers(&e) {
                assert!(
                    (0x8Eu8..=0xB1).contains(&marker),
                    "marker 0x{marker:02X} outside the icon glyph range"
                );
            }
        }
    }

    #[test]
    fn ballista_info_picks_the_team_glyph_over_the_allegiance() {
        let mut e = pc();
        e.char_flags.allegiance = 2;
        e.char_flags.away = true;
        for (info, glyph) in [
            (1, glyph::NATION_SAN_DORIA),
            (2, glyph::NATION_BASTOK),
            (3, glyph::NATION_WINDURST),
            (4, glyph::NATION_BEAUFORT),
            (5, glyph::NATION_RABANASTRE),
            (6, glyph::NATION_BEAUFORT),
            (7, glyph::NATION_RABANASTRE),
        ] {
            e.char_flags.ballista_info = info;
            assert_eq!(nameplate_markers(&e), vec![glyph], "BallistaInfo {info}");
        }
        e.char_flags.ballista_info = 8;
        assert!(nameplate_markers(&e).is_empty(), "no type shows no mark");
        e.char_flags.linkshell = true;
        assert_eq!(nameplate_markers(&e), vec![glyph::LINKSHELL]);
    }
}
