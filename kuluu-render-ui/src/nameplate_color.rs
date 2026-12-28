//! Nameplate name colours: the `menu    ncol    ` table of the game's menu DAT,
//! and the per-actor row selection, which the reference runs on each actor update
//! (docs/conflict-nameplate-colour-research-20261202.md F1, F2 and F5).

use bevy::prelude::*;
use ffxi_dat::ui_element::find_ui_element_group;
use kuluu_snapshot::{CharFlags, Entity, EntityKind};

use crate::ui_element_atlas::UiElementDatRoot;
use kuluu_render_core::name_claim::{
    claim_color, is_called_for_help, pc_flags_are_real, pre_claim_color, team_color,
};
pub use kuluu_render_core::name_claim::{is_party_claimed, ncol, NameColorChoice, SelfContext};

const NCOL_GROUP: &str = "menu    ncol    ";

// The reference loads 23 rows of the group, though the DAT ships more
// (docs/conflict-nameplate-colour-research-20261202.md F1).
pub const NAME_COLOR_COUNT: usize = 23;

/// ALLEGIANCE_TYPE::PLAYER (vendor/server/data/enums/allegiance.yaml).
const PLAYER_ALLEGIANCE: u8 = 1;

/// The belligerence bit LSB ORs into the allegiance byte while a monstrosity is
/// outside the Ferretory (`Flags3.BallistaTeam |= 0x08`, char_update.cpp;
/// `Flags2.BallistaFlg |= 0x08`, char_status.cpp), on top of the base
/// ALLEGIANCE_TYPE. A player's base is always PLAYER (charentity.cpp m_PlayTime), so a
/// belligerent one reads BELLIGERENT_PLAYER_ALLEGIANCE on the wire; the MOB
/// result only reaches it through an unvalidated `setAllegiance` script call.
/// The team block gives a player with either value the PC or party row; these
/// name the wire values in the tests pinning that behaviour.
#[allow(dead_code)] // test fixture + wire documentation; see doc comment
const BELLIGERENT_MOB_ALLEGIANCE: u8 = 0b1_000;
#[allow(dead_code)]
const BELLIGERENT_PLAYER_ALLEGIANCE: u8 = 0b1_001;

/// The table's 0x7F-based values reach the screen doubled
/// (docs/own-nameplate-colour-observations-20261220.json).
const MODULATE_2X: f32 = 2.0;

#[derive(Resource, Default)]
pub struct NameColorTable {
    colors: Vec<Color>,
    loaded: bool,
    /// Bumped every time the table content actually changes. Consumers fold it
    /// into their change keys so a late load (the DAT root can land after the
    /// first HUD draw) forces exactly one rebuild instead of waiting for an
    /// unrelated key field to move; idempotent reloads do not bump.
    generation: u64,
}

impl NameColorTable {
    pub fn is_loaded(&self) -> bool {
        self.loaded
    }

    /// Content version: 0 until the first successful load, +1 per content change.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn len(&self) -> usize {
        self.colors.len()
    }

    pub fn is_empty(&self) -> bool {
        self.colors.is_empty()
    }

    /// The drawn colour for an `ncol` row, already doubled for MODULATE2X.
    /// Until the retail table has been read, the built-in [`DEFAULT_ROW`] stands
    /// in: a plate's colour is a fact about the entity (kind/status from the
    /// live table), not about whether a DAT read has finished, so it is
    /// drawable on the first frame. The real table overrides these on load; any
    /// plate whose row moved re-rasters via its key comparison.
    pub fn color(&self, index: usize) -> Color {
        self.colors
            .get(index)
            .copied()
            .unwrap_or_else(|| DEFAULT_ROW.get(index).copied().unwrap_or(Color::WHITE))
    }

    /// Retail's alliance-but-other-party claim colour: the average of the two
    /// claim rows. `NameColorSet` halves and adds the packed D3D
    /// colours, which is a per-channel mean.
    pub fn blend(&self, a: usize, b: usize) -> Color {
        let (a, b) = (self.color(a).to_srgba(), self.color(b).to_srgba());
        Color::srgba(
            (a.red + b.red) * 0.5,
            (a.green + b.green) * 0.5,
            (a.blue + b.blue) * 0.5,
            (a.alpha + b.alpha) * 0.5,
        )
    }

    pub fn load_from_dat(&mut self, dat_bytes: &[u8]) -> bool {
        let Some(group) = find_ui_element_group(dat_bytes, NCOL_GROUP) else {
            return false;
        };
        let colors = group
            .elements
            .iter()
            .take(NAME_COLOR_COUNT)
            .map(|el| {
                el.components
                    .first()
                    .map(|c| name_color(c.colors[0]))
                    .unwrap_or(Color::WHITE)
            })
            .collect();
        if colors != self.colors {
            self.colors = colors;
            self.loaded = !self.colors.is_empty();
            self.generation += 1;
        }
        self.loaded
    }
}

/// One menu-shape quad vertex colour → the drawn nameplate colour.
/// Each RGB byte below 255 goes up by one and then doubles; reference plates show
/// the resulting rows (docs/own-nameplate-colour-observations-20261220.json).
/// Partial alpha is rescaled by 1.5. Unverified: that rescale, for menu shapes.
/// Names do not use it ([`name_color`]).
pub fn quad_color(raw: [u8; 4]) -> Color {
    let channel = |v: u8| if v == u8::MAX { v } else { v + 1 };
    let alpha = match raw[3] {
        0 | u8::MAX => raw[3],
        v => ((f32::from(v + 1) * ALPHA_LEGACY_SCALE).min(f32::from(u8::MAX))) as u8,
    };
    Color::srgba(
        (f32::from(channel(raw[0])) / f32::from(u8::MAX) * MODULATE_2X).min(1.0),
        (f32::from(channel(raw[1])) / f32::from(u8::MAX) * MODULATE_2X).min(1.0),
        (f32::from(channel(raw[2])) / f32::from(u8::MAX) * MODULATE_2X).min(1.0),
        f32::from(alpha) / f32::from(u8::MAX),
    )
}

/// The drawn colour of one `ncol` quad. Every one has alpha 0x7F, and the reference draws it
/// solid over an actor, in the target window and in the party list: the name pass multiplies
/// alpha by 4 (docs/charts/nameplate-target-pulse.md,
/// docs/nameplate-outline-width-20261227.json).
fn name_color(raw: [u8; 4]) -> Color {
    quad_color(raw).with_alpha(1.0)
}

// The partial-alpha rescale of [`quad_color`].
const ALPHA_LEGACY_SCALE: f32 = 1.5;

/// Turns a [`NameColorChoice`] into a drawn colour. It is a trait because the choice
/// sits in a lower layer than the colour table.
pub trait NameColorResolve {
    /// The drawn colour: the retail row once the install's table has loaded,
    /// the built-in stand-in until then (see [`NameColorTable::color`]).
    fn resolve(self, table: &NameColorTable) -> Color;
}

impl NameColorResolve for NameColorChoice {
    fn resolve(self, table: &NameColorTable) -> Color {
        match self {
            Self::Row(i) => table.color(i),
            Self::Blend(a, b) => table.blend(a, b),
        }
    }
}

/// Built-in stand-ins for every `ncol` row, drawn until (and unless) the
/// retail table loads from the install's UI DAT. Kind and status come from the
/// live entity table, so a plate's colour is known on its first frame — it does
/// not hold a white placeholder waiting on a DAT read. The rows that matter at
/// a glance follow the per-kind stand-ins the minimap already uses (PC white /
/// NPC green / MOB yellow); the row numbers are the `ncol` indices
/// `NameColorSet` uses (ActorTelemetry.cpp), and the claim and dead rows match
/// the real table's pinned values
/// (`real_dat_table_loads_with_retail_claim_colors`).
const DEFAULT_ROW: [Color; NAME_COLOR_COUNT] = [
    // row indices are the `ncol` rows `NameColorSet` uses (ActorTelemetry.cpp)
    Color::srgb(1.00, 1.00, 1.00), // 0 PC — plain white
    Color::srgb(0.45, 0.75, 1.00), // 1 PARTY — pale blue (minimap party stand-in)
    Color::srgb(1.00, 0.85, 0.35), // 2 SEEKING — gold
    Color::srgb(0.70, 0.70, 0.70), // 3 ANONYMOUS — grey
    Color::srgb(0.35, 0.95, 0.45), // 4 NPC — green (minimap npc stand-in)
    Color::srgb(1.00, 0.95, 0.35), // 5 MOB — yellow (minimap mob stand-in)
    Color::srgb(1.00, 0.51, 0.51), // 6 CLAIMED_BY_PARTY — retail's #FF8282 claim red
    Color::srgb(0.75, 0.55, 1.00), // 7 CLAIMED_BY_OTHER — retail's purple
    Color::srgb(1.00, 0.35, 0.35), // 8 YELL — red
    Color::srgb(0.55, 0.55, 0.55), // 9 DEAD — neutral grey (the real row is a neutral grey)
    Color::WHITE,                  // 10 GM level 3-4
    Color::WHITE,                  // 11 GM level 4
    Color::WHITE,                  // 12 GM level 5
    Color::WHITE,                  // 13 GM level 6
    Color::WHITE,                  // 14 GM level 7
    Color::WHITE,                  // 15 GM level 8
    Color::WHITE,                  // 16 GM level 9-10
    Color::srgb(0.45, 0.65, 1.00), // 17 (unused row — keep the table full)
    Color::srgb(0.45, 0.65, 1.00), // 18 SAN_DORIA allegiance
    Color::srgb(1.00, 0.60, 0.35), // 19 BASTOK allegiance
    Color::srgb(0.45, 0.95, 0.55), // 20 WINDURST allegiance
    Color::srgb(0.40, 0.85, 0.85), // 21 WYVERNS allegiance
    Color::srgb(0.75, 0.55, 0.95), // 22 GRIFFONS allegiance
];

/// The HUD surface that asks for a name colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NameColorSurface {
    /// World nameplates, minimap markers and the other plate consumers.
    #[default]
    Nameplate,
    /// The Target window header text.
    TargetHeader,
}

/// The row an event's 0xAE sub 1 forces on an actor's plate, before every other
/// rule. A word outside the table, including
/// [`kuluu_snapshot::DEFAULT_EVENT_NAME_COLOUR`], forces nothing
/// (docs/event-actor-name-colour-paired-implement-b978-w24-20261222.json).
pub fn event_name_colour_choice(word: u16) -> Option<NameColorChoice> {
    let row = usize::from(word);
    (row < NAME_COLOR_COUNT).then_some(NameColorChoice::Row(row))
}

/// Name colour for one HUD surface. The Target window header draws the local
/// player's plain PC name in the anonymous row; the own world plate keeps the
/// PC row (docs/lock-bundle-ak76-bauw-paired-observations-20261204-w73.json,
/// docs/own-nameplate-colour-observations-20261220.json).
pub fn name_color_choice_for(
    entity: &Entity,
    ctx: SelfContext<'_>,
    surface: NameColorSurface,
) -> NameColorChoice {
    let choice = name_color_choice(entity, ctx);
    if surface == NameColorSurface::TargetHeader
        && ctx.self_id == Some(entity.id)
        && choice == NameColorChoice::Row(ncol::PC)
    {
        return NameColorChoice::Row(ncol::ANONYMOUS);
    }
    choice
}

/// The name colour row of an actor, in the reference's order
/// (docs/conflict-nameplate-colour-research-20261202.md F5; the local player's own
/// rows are confirmed live in docs/own-nameplate-colour-observations-20261220.json).
/// Two reference inputs are handled elsewhere or approximated:
/// - a forced colour row: no s2c field carries it. An event writes it, and the
///   plate applies it through [`event_name_colour_choice`];
/// - a pet or charmed actor takes its master's colour. `charm && !pet → PARTY`
///   below stands in for that. Unverified: that the two agree. Check: compare the
///   name of a pet whose master is outside the party.
///
/// The team block is [`team_color`]
/// (docs/conflict-nameplate-colour-research-20261202.md F5): it beats the GM, claim, yell,
/// seeking and anonymous rows for a player, and a party mate takes the party row. A value
/// without a row, such as BallistaInfo 8, falls through to the rules below.
/// Self receives its own byte via 0x037
/// `Flags2.BallistaFlg` (the server skips its own 0x0D), decoded into this same
/// field.
pub fn name_color_choice(entity: &Entity, ctx: SelfContext<'_>) -> NameColorChoice {
    use NameColorChoice::Row;
    let flags = &entity.char_flags;
    // Every flag below except `allegiance`, `charm`, `trust`, `pet` and `yell`
    // is only real on CHAR_PC. `yell` is read on a monster, for a call for
    // help. See `pc_flags_are_real`.
    let is_pc = pc_flags_are_real(entity.kind);

    if let Some(choice) = pre_claim_color(entity, ctx) {
        return choice;
    }

    // The team block ends the selection for a player. On other kinds every later rule
    // overwrites it, so `team_color` answers for players only.
    if let Some(choice) = team_color(entity, ctx) {
        return choice;
    }

    if is_called_for_help(entity) {
        return Row(ncol::YELL);
    }

    if let Some(choice) = claim_color(entity, ctx) {
        return choice;
    }

    let is_self = ctx.self_id == Some(entity.id);
    // An alliance member of another party keeps the non-party colour; only the
    // own party takes the party row (docs/alliance-three-client-paired-observations-20261202.json).
    if !is_self
        && ctx
            .member(entity.id)
            .is_some_and(|m| ctx.own_party_no() == Some(m.party_no))
    {
        return Row(ncol::PARTY);
    }

    if is_pc {
        if flags.yell {
            return Row(ncol::YELL);
        }
        if flags.lfg_master || flags.lfg || flags.auto_party {
            return Row(ncol::SEEKING);
        }
        if flags.anonymous {
            return Row(ncol::ANONYMOUS);
        }
        return Row(ncol::PC);
    }

    // A mob whose master is a PC — LSB sets CharmFlag for both a summoned pet
    // and a charmed monster (entity_update.cpp `CEntityUpdatePacket::updateWith`)
    // — draws in the party colour.
    if flags.charm && !flags.pet {
        return Row(ncol::PARTY);
    }

    // The reference gives a non-player of the player allegiance the PC row, after its
    // claim, party and pet rows
    // (docs/nameplate-rules-paired-implement-084c-w700-20261226.json).
    if flags.allegiance == PLAYER_ALLEGIANCE && !flags.charm && entity.kind != EntityKind::Pet {
        return Row(ncol::PC);
    }

    // The session classifies Flags1.MonsterFlag (bit 0 of the status byte)
    // together with the look and ownership, so the kind is the signal here.
    if matches!(entity.kind, EntityKind::Mob) {
        Row(ncol::MOB)
    } else {
        Row(ncol::NPC)
    }
}

/// The icon glyphs draw with a neutral diffuse so the sprite's own colours come
/// through unchanged; only the linkshell pearl is tinted.
pub const ICON_NEUTRAL_DIFFUSE: u8 = 0x80;

/// The pearl tint for an actor's linkshell icon, from the packet's linkshell
/// colour. Unverified: the tint on a reference plate (only a grey pearl is
/// recorded, docs/nameplate-bazaar-star-observations.json). Check: give a remote
/// character a saturated linkshell colour and compare the pearl pixels.
pub fn linkshell_tint(flags: &CharFlags) -> Color {
    let [r, g, b] = flags.linkshell_color;
    Color::srgb(
        (f32::from(r) / f32::from(u8::MAX) * MODULATE_2X).min(1.0),
        (f32::from(g) / f32::from(u8::MAX) * MODULATE_2X).min(1.0),
        (f32::from(b) / f32::from(u8::MAX) * MODULATE_2X).min(1.0),
    )
}

pub fn load_name_colors_system(
    mut table: ResMut<NameColorTable>,
    dat_root: Res<UiElementDatRoot>,
    mut scanned_without_group: Local<bool>,
) {
    if table.is_loaded() {
        return;
    }
    let Some(root) = dat_root.0.as_ref() else {
        return;
    };
    for (id, bytes) in crate::ui_element_atlas::read_ui_dats(root) {
        if table.load_from_dat(&bytes) {
            info!(
                entries = table.len(),
                dat = id,
                "loaded retail nameplate name-colour table"
            );
            return;
        }
    }
    if !*scanned_without_group {
        *scanned_without_group = true;
        warn!(
            group = NCOL_GROUP,
            "retail install present but no UI DAT carries the nameplate colour table; plates use the built-in stand-in colours"
        );
    }
}

pub struct NameColorPlugin;

impl Plugin for NameColorPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<NameColorTable>()
            .add_systems(Update, load_name_colors_system);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_snapshot::{Entity, EntityKind, PartyMember, Vec3};

    use kuluu_render_core::name_claim::{ALLEGIANCE_COLOR_INDICES, GM_COLOR_INDICES, MIN_GM_LEVEL};

    use kuluu_render_core::test_support::SELF_ID;
    const MATE_ID: u32 = 0x0100_0002;
    const STRANGER_ID: u32 = 0x0100_0003;

    fn entity(kind: EntityKind, id: u32) -> Entity {
        Entity {
            id,
            act_index: 1,
            kind,
            name: Some("Test".into()),
            pos: Vec3::default(),
            heading: 0,
            hp_pct: Some(100),
            bt_target_id: 0,
            name_vis: None,
            face_target: 0,
            position_update: None,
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

    fn mob(claim_id: u32) -> Entity {
        let mut e = entity(EntityKind::Mob, 0x0200_0001);
        e.claim_id = claim_id;
        e.char_flags.monster = true;
        e
    }

    fn member(id: u32, party_no: u8) -> PartyMember {
        PartyMember {
            id,
            act_index: 0,
            name: Some("Mate".into()),
            hp: 1,
            mp: 0,
            tp: 0,
            hp_pct: 100,
            mp_pct: 100,
            zone_no: 0,
            main_job: 1,
            main_job_lv: 1,
            sub_job: 0,
            sub_job_lv: 0,
            is_party_leader: false,
            is_alliance_leader: false,
            party_no,
            is_level_sync: false,
            in_mog_house: false,
        }
    }

    fn solo(party: &[PartyMember]) -> SelfContext<'_> {
        SelfContext {
            self_id: Some(SELF_ID),
            party,
            self_server_status: 0,
            live_dead: None,
        }
    }

    #[test]
    fn a_revived_player_stays_grey_while_the_live_status_is_defeated() {
        let live = kuluu_render_core::live_dead::LiveDead([SELF_ID, STRANGER_ID].into());
        let mut player = mob(0);
        player.kind = EntityKind::Pc;
        player.hp_pct = Some(50);
        player.animation = ffxi_proto::decode::animation::NONE;
        for id in [SELF_ID, STRANGER_ID] {
            player.id = id;
            let mut ctx = solo(&[]);
            ctx.live_dead = Some(&live);
            assert_eq!(
                name_color_choice(&player, ctx),
                NameColorChoice::Row(ncol::DEAD)
            );
        }
        player.id = MATE_ID;
        let mut ctx = solo(&[]);
        ctx.live_dead = Some(&live);
        assert_ne!(
            name_color_choice(&player, ctx),
            NameColorChoice::Row(ncol::DEAD)
        );
    }

    #[test]
    fn a_revived_player_stays_grey_until_the_status_byte_drops() {
        let mut other = mob(0);
        other.kind = EntityKind::Pc;
        other.id = STRANGER_ID;
        other.hp_pct = Some(9);
        other.animation = ffxi_proto::decode::animation::DEATH;
        assert_eq!(
            name_color_choice(&other, solo(&[])),
            NameColorChoice::Row(ncol::DEAD)
        );
        other.animation = ffxi_proto::decode::animation::NONE;
        assert_ne!(
            name_color_choice(&other, solo(&[])),
            NameColorChoice::Row(ncol::DEAD)
        );
    }

    #[test]
    fn an_idle_npc_at_zero_hp_keeps_the_npc_row() {
        let mut npc = entity(EntityKind::Npc, 0x0100_0100);
        npc.hp_pct = Some(0);
        npc.animation = ffxi_proto::decode::animation::NONE;
        assert_eq!(
            name_color_choice(&npc, solo(&[])),
            NameColorChoice::Row(ncol::NPC)
        );
        let mut corpse = mob(0);
        corpse.hp_pct = Some(0);
        assert_eq!(
            name_color_choice(&corpse, solo(&[])),
            NameColorChoice::Row(ncol::DEAD)
        );
    }

    #[test]
    fn the_own_plate_follows_the_own_status_byte() {
        let mut own = mob(0);
        own.kind = EntityKind::Pc;
        own.id = SELF_ID;
        own.hp_pct = Some(61);
        let mut ctx = solo(&[]);
        ctx.self_server_status = ffxi_proto::decode::animation::DEATH;
        assert_eq!(
            name_color_choice(&own, ctx),
            NameColorChoice::Row(ncol::DEAD)
        );
        ctx.self_server_status = 0;
        assert_ne!(
            name_color_choice(&own, ctx),
            NameColorChoice::Row(ncol::DEAD)
        );
    }

    #[test]
    fn an_event_name_colour_forces_its_row_until_the_default_word() {
        assert_eq!(
            event_name_colour_choice(0),
            Some(NameColorChoice::Row(ncol::PC))
        );
        assert_eq!(
            event_name_colour_choice(kuluu_snapshot::DEFAULT_EVENT_NAME_COLOUR),
            None
        );
    }

    #[test]
    fn unclaimed_monster_is_the_mob_row() {
        assert_eq!(
            name_color_choice(&mob(0), solo(&[])),
            NameColorChoice::Row(ncol::MOB)
        );
    }

    #[test]
    fn own_claim_is_the_party_claim_row() {
        assert_eq!(
            name_color_choice(&mob(SELF_ID), solo(&[])),
            NameColorChoice::Row(ncol::CLAIMED_BY_PARTY)
        );
    }

    #[test]
    fn call_for_help_flag_takes_the_yell_row_over_any_claim() {
        let party = [member(SELF_ID, 0), member(MATE_ID, 0)];
        for claimer in [0, SELF_ID, STRANGER_ID, MATE_ID] {
            let mut called = mob(claimer);
            called.char_flags.yell = true;
            assert_eq!(
                name_color_choice(&called, solo(&party)),
                NameColorChoice::Row(ncol::YELL),
                "claimer {claimer:#x}"
            );
        }
    }

    #[test]
    fn call_for_help_does_not_clear_the_party_claim_music_flag() {
        let mut called = mob(SELF_ID);
        called.char_flags.yell = true;
        assert!(is_party_claimed(&called, solo(&[])));
    }

    #[test]
    fn yell_bit_on_a_non_monster_keeps_its_own_colour() {
        let mut npc = entity(EntityKind::Npc, 0x0100_0100);
        npc.char_flags.yell = true;
        assert_eq!(
            name_color_choice(&npc, solo(&[])),
            NameColorChoice::Row(ncol::NPC)
        );
    }

    #[test]
    fn a_strangers_claim_is_the_other_claim_row() {
        assert_eq!(
            name_color_choice(&mob(STRANGER_ID), solo(&[])),
            NameColorChoice::Row(ncol::CLAIMED_BY_OTHER)
        );
    }

    #[test]
    fn a_party_mates_claim_is_the_party_claim_row() {
        let party = [member(SELF_ID, 0), member(MATE_ID, 0)];
        assert_eq!(
            name_color_choice(&mob(MATE_ID), solo(&party)),
            NameColorChoice::Row(ncol::CLAIMED_BY_PARTY)
        );
    }

    #[test]
    fn an_alliance_member_of_another_party_keeps_the_pc_row() {
        let party = [
            member(SELF_ID, 0),
            member(MATE_ID, 0),
            member(STRANGER_ID, 1),
        ];
        let pc = |id| {
            let mut e = mob(0);
            e.id = id;
            e.kind = EntityKind::Pc;
            e
        };
        assert_eq!(
            name_color_choice(&pc(MATE_ID), solo(&party)),
            NameColorChoice::Row(ncol::PARTY)
        );
        assert_eq!(
            name_color_choice(&pc(STRANGER_ID), solo(&party)),
            NameColorChoice::Row(ncol::PC)
        );
    }

    #[test]
    fn an_alliance_mate_in_another_party_blends_the_two_claim_rows() {
        let party = [member(SELF_ID, 0), member(MATE_ID, 1)];
        assert_eq!(
            name_color_choice(&mob(MATE_ID), solo(&party)),
            NameColorChoice::Blend(ncol::CLAIMED_BY_PARTY, ncol::CLAIMED_BY_OTHER)
        );
    }

    /// A monster never shows a team colour: the claim rules overwrite it (D3).
    #[test]
    fn an_allegiance_carrying_claim_takes_the_claim_colour() {
        let party = [member(SELF_ID, 0), member(MATE_ID, 0)];
        for (allegiance, _) in ALLEGIANCE_COLOR_INDICES {
            let mut m = mob(MATE_ID);
            m.char_flags.allegiance = allegiance;
            assert_eq!(
                name_color_choice(&m, solo(&party)),
                NameColorChoice::Row(ncol::CLAIMED_BY_PARTY),
                "allegiance {allegiance}"
            );
            assert!(is_party_claimed(&m, solo(&party)));
        }
    }

    #[test]
    fn only_a_party_or_alliance_claim_counts_as_party_claimed() {
        let party = [member(SELF_ID, 0), member(MATE_ID, 1)];
        assert!(is_party_claimed(&mob(SELF_ID), solo(&[])));
        assert!(
            is_party_claimed(&mob(MATE_ID), solo(&party)),
            "an alliance claim blends the two rows and still raises music"
        );
        assert!(!is_party_claimed(&mob(STRANGER_ID), solo(&[])));
        assert!(!is_party_claimed(&mob(0), solo(&[])));

        let mut dead = mob(MATE_ID);
        dead.hp_pct = Some(0);
        assert!(
            !is_party_claimed(&dead, solo(&party)),
            "NameColorSet returns the dead colour before the claim branch"
        );
    }

    /// The reference draws the team colour at every visible GM level; the GM
    /// colour appears only without a team allegiance (allegiance 0 or 1).
    #[test]
    fn a_team_allegiance_outranks_the_gm_colour() {
        for (allegiance, row) in ALLEGIANCE_COLOR_INDICES {
            for level in MIN_GM_LEVEL..=7 {
                let mut gm = entity(EntityKind::Pc, STRANGER_ID);
                gm.char_flags.allegiance = allegiance;
                gm.char_flags.gm_level = level;
                assert_eq!(
                    name_color_choice(&gm, solo(&[])),
                    NameColorChoice::Row(row),
                    "allegiance {allegiance} level {level}"
                );
            }
        }
        for allegiance in [0u8, 1] {
            let mut gm = entity(EntityKind::Pc, STRANGER_ID);
            gm.char_flags.allegiance = allegiance;
            gm.char_flags.gm_level = 3;
            assert_eq!(
                name_color_choice(&gm, solo(&[])),
                NameColorChoice::Row(GM_COLOR_INDICES[3]),
                "allegiance {allegiance}"
            );
        }
    }

    /// The first team code of a player update moves the plate name, the Target
    /// window name and the header icon off the plain player's
    /// (docs/stale-rows-recheck-implement-b978-w40-20261223.json).
    #[test]
    fn a_team_code_recolours_both_names_and_gives_the_header_its_icon() {
        use crate::nameplate_marker::{glyph, header_marker};
        const FIRST_TEAM_CODE: u8 = 0x22;
        let surfaces = [NameColorSurface::Nameplate, NameColorSurface::TargetHeader];
        let mut pc = entity(EntityKind::Pc, STRANGER_ID);
        for surface in surfaces {
            assert_eq!(
                name_color_choice_for(&pc, solo(&[]), surface),
                NameColorChoice::Row(ncol::PC)
            );
        }
        assert_eq!(header_marker(&pc), None);

        pc.char_flags.allegiance = FIRST_TEAM_CODE;
        for surface in surfaces {
            assert_eq!(
                name_color_choice_for(&pc, solo(&[]), surface),
                NameColorChoice::Row(ALLEGIANCE_COLOR_INDICES[0].1),
                "{surface:?}"
            );
        }
        assert_eq!(header_marker(&pc), Some(glyph::BESIEGED_EVEN));
    }

    /// The own plate takes the GM colour from the self flags at allegiance 1.
    #[test]
    fn the_own_plate_takes_the_gm_colour_at_allegiance_one() {
        let mut me = entity(EntityKind::Pc, SELF_ID);
        me.char_flags.allegiance = 1;
        me.char_flags.gm_level = 7;
        assert_eq!(
            name_color_choice(&me, solo(&[])),
            NameColorChoice::Row(GM_COLOR_INDICES[7])
        );
    }

    /// The group list arrives in server order, not with the local player first,
    /// so the comparison must find the player by id.
    #[test]
    fn own_party_number_is_found_wherever_the_player_sits_in_the_list() {
        let party = [member(MATE_ID, 1), member(SELF_ID, 1)];
        assert_eq!(
            name_color_choice(&mob(MATE_ID), solo(&party)),
            NameColorChoice::Row(ncol::CLAIMED_BY_PARTY),
            "both are in party 1, so the claim is a party-mate's"
        );

        let party = [member(MATE_ID, 0), member(SELF_ID, 2)];
        assert_eq!(
            name_color_choice(&mob(MATE_ID), solo(&party)),
            NameColorChoice::Blend(ncol::CLAIMED_BY_PARTY, ncol::CLAIMED_BY_OTHER)
        );
    }

    #[test]
    fn a_dead_monster_is_grey_whoever_claimed_it() {
        let mut m = mob(STRANGER_ID);
        m.hp_pct = Some(0);
        assert_eq!(
            name_color_choice(&m, solo(&[])),
            NameColorChoice::Row(ncol::DEAD)
        );
    }

    #[test]
    fn a_plain_player_is_white_and_a_party_mate_is_the_party_row() {
        let stranger = entity(EntityKind::Pc, STRANGER_ID);
        assert_eq!(
            name_color_choice(&stranger, solo(&[])),
            NameColorChoice::Row(ncol::PC)
        );

        let party = [member(SELF_ID, 0), member(STRANGER_ID, 0)];
        assert_eq!(
            name_color_choice(&stranger, solo(&party)),
            NameColorChoice::Row(ncol::PARTY)
        );
    }

    #[test]
    fn the_target_header_draws_the_own_plain_name_in_the_anonymous_row() {
        let me = entity(EntityKind::Pc, SELF_ID);
        assert_eq!(
            name_color_choice_for(&me, solo(&[]), NameColorSurface::TargetHeader),
            NameColorChoice::Row(ncol::ANONYMOUS)
        );
        assert_eq!(
            name_color_choice(&me, solo(&[])),
            NameColorChoice::Row(ncol::PC),
            "the own world plate keeps the PC row"
        );
    }

    #[test]
    fn the_target_header_keeps_the_team_colour_and_remote_rows() {
        let mut team = entity(EntityKind::Pc, SELF_ID);
        team.char_flags.allegiance = 3;
        assert_eq!(
            name_color_choice_for(&team, solo(&[]), NameColorSurface::TargetHeader),
            NameColorChoice::Row(19)
        );
        let stranger = entity(EntityKind::Pc, STRANGER_ID);
        assert_eq!(
            name_color_choice_for(&stranger, solo(&[]), NameColorSurface::TargetHeader),
            NameColorChoice::Row(ncol::PC)
        );
    }

    #[test]
    fn own_plate_is_never_the_party_colour() {
        let me = entity(EntityKind::Pc, SELF_ID);
        let party = [member(SELF_ID, 0)];
        assert_eq!(
            name_color_choice(&me, solo(&party)),
            NameColorChoice::Row(ncol::PC),
            "retail's group walk skips the local player"
        );
    }

    #[test]
    fn a_players_pet_takes_the_party_colour() {
        let mut pet = entity(EntityKind::Pet, 0x0200_0009);
        pet.char_flags.charm = true;
        assert_eq!(
            name_color_choice(&pet, solo(&[])),
            NameColorChoice::Row(ncol::PARTY)
        );
    }

    #[test]
    fn a_charmed_monster_is_not_given_the_pet_colour() {
        // LSB only sets the triggerable PetFlag bit for TYPE_MOB
        // (entity_update.cpp `CEntityUpdatePacket::updateWith`), which is how
        // retail tells a charmed mob from a summoned pet.
        let mut charmed = entity(EntityKind::Mob, 0x0200_000A);
        charmed.char_flags.charm = true;
        charmed.char_flags.pet = true;
        charmed.char_flags.monster = true;
        assert_eq!(
            name_color_choice(&charmed, solo(&[])),
            NameColorChoice::Row(ncol::MOB)
        );
    }

    #[test]
    fn a_non_player_of_the_player_allegiance_takes_the_pc_row() {
        let mut npc = entity(EntityKind::Npc, 0x0100_0100);
        npc.char_flags.allegiance = PLAYER_ALLEGIANCE;
        // LSB writes its triggerable bit where a mob carries the pet bit.
        npc.char_flags.pet = true;
        assert_eq!(
            name_color_choice(&npc, solo(&[])),
            NameColorChoice::Row(ncol::PC)
        );

        let mut claimed = mob(STRANGER_ID);
        claimed.char_flags.allegiance = PLAYER_ALLEGIANCE;
        assert_eq!(
            name_color_choice(&claimed, solo(&[])),
            NameColorChoice::Row(ncol::CLAIMED_BY_OTHER)
        );

        let mut charmed = mob(0);
        charmed.char_flags.allegiance = PLAYER_ALLEGIANCE;
        charmed.char_flags.charm = true;
        charmed.char_flags.pet = true;
        assert_eq!(
            name_color_choice(&charmed, solo(&[])),
            NameColorChoice::Row(ncol::MOB)
        );

        let mut pet = entity(EntityKind::Pet, 0x0200_0009);
        pet.char_flags.allegiance = PLAYER_ALLEGIANCE;
        assert_eq!(
            name_color_choice(&pet, solo(&[])),
            NameColorChoice::Row(ncol::NPC)
        );
    }

    #[test]
    fn an_npc_is_the_npc_row() {
        assert_eq!(
            name_color_choice(&entity(EntityKind::Npc, 0x0300_0001), solo(&[])),
            NameColorChoice::Row(ncol::NPC)
        );
    }

    /// On 0x0E, `ref<uint32>(0x21) = m_flags` covers Flags1 bits 8..31, so an
    /// ordinary NPC's flag word lights LfgFlag, AnonymousFlag, YellFlag and a
    /// GmLevel at random. None of them may reach the colour: a friendly NPC is
    /// green whatever that word happens to hold.
    #[test]
    fn npc_flag_bytes_are_junk_and_never_recolour_it() {
        let mut npc = entity(EntityKind::Npc, 0x0300_0001);
        npc.char_flags = CharFlags {
            lfg: true,
            lfg_master: true,
            auto_party: true,
            anonymous: true,
            yell: true,
            gm_level: 7,
            linkshell: true,
            away: true,
            ..CharFlags::default()
        };
        assert_eq!(
            name_color_choice(&npc, solo(&[])),
            NameColorChoice::Row(ncol::NPC),
            "m_flags bleeding through Flags1 must not colour an NPC"
        );
    }

    /// The same junk on a mob must leave it the plain mob colour.
    #[test]
    fn mob_flag_bytes_are_junk_and_never_recolour_it() {
        let mut m = mob(0);
        m.char_flags.lfg = true;
        m.char_flags.anonymous = true;
        m.char_flags.gm_level = 5;
        assert_eq!(
            name_color_choice(&m, solo(&[])),
            NameColorChoice::Row(ncol::MOB)
        );
    }

    /// The kind already carries the monster bit, so colouring must not depend
    /// on the flag a second time.
    #[test]
    fn a_mob_colours_from_its_kind_not_the_monster_bit() {
        let mut unclaimed = mob(0);
        unclaimed.char_flags.monster = false;
        assert_eq!(
            name_color_choice(&unclaimed, solo(&[])),
            NameColorChoice::Row(ncol::MOB),
            "the kind alone picks the mob row"
        );

        let mut claimed = mob(STRANGER_ID);
        claimed.char_flags.monster = false;
        assert_eq!(
            name_color_choice(&claimed, solo(&[])),
            NameColorChoice::Row(ncol::CLAIMED_BY_OTHER),
            "the claim colour must not need the monster bit"
        );
    }

    /// A GM colour is a PC-only outcome; the bits are junk on any other spawn.
    #[test]
    fn only_players_can_take_a_gm_colour() {
        for kind in [EntityKind::Npc, EntityKind::Mob, EntityKind::Pet] {
            let mut e = entity(kind, 0x0300_0002);
            e.char_flags.gm_level = 5;
            assert_ne!(
                name_color_choice(&e, solo(&[])),
                NameColorChoice::Row(GM_COLOR_INDICES[5]),
                "{kind:?} must not take a GM colour"
            );
        }
    }

    #[test]
    fn gm_levels_outrank_party_membership_but_low_levels_do_not() {
        let party = [member(SELF_ID, 0), member(STRANGER_ID, 0)];
        let mut gm = entity(EntityKind::Pc, STRANGER_ID);

        gm.char_flags.gm_level = MIN_GM_LEVEL - 1;
        assert_eq!(
            name_color_choice(&gm, solo(&party)),
            NameColorChoice::Row(ncol::PARTY),
            "GmLevel below 3 is not a GM colour"
        );

        for level in MIN_GM_LEVEL..=7 {
            gm.char_flags.gm_level = level;
            assert_eq!(
                name_color_choice(&gm, solo(&party)),
                NameColorChoice::Row(GM_COLOR_INDICES[usize::from(level)])
            );
        }
    }

    #[test]
    fn seeking_and_anonymous_rank_below_party_membership() {
        let mut pc = entity(EntityKind::Pc, STRANGER_ID);
        pc.char_flags.lfg = true;
        assert_eq!(
            name_color_choice(&pc, solo(&[])),
            NameColorChoice::Row(ncol::SEEKING)
        );

        let party = [member(SELF_ID, 0), member(STRANGER_ID, 0)];
        assert_eq!(
            name_color_choice(&pc, solo(&party)),
            NameColorChoice::Row(ncol::PARTY)
        );

        let mut anon = entity(EntityKind::Pc, STRANGER_ID);
        anon.char_flags.anonymous = true;
        assert_eq!(
            name_color_choice(&anon, solo(&[])),
            NameColorChoice::Row(ncol::ANONYMOUS)
        );
    }

    #[test]
    fn allegiance_nations_take_their_own_rows() {
        for (allegiance, row) in ALLEGIANCE_COLOR_INDICES {
            let mut pc = entity(EntityKind::Pc, STRANGER_ID);
            pc.char_flags.allegiance = allegiance;
            assert_eq!(
                name_color_choice(&pc, solo(&[])),
                NameColorChoice::Row(row),
                "allegiance {allegiance}"
            );
        }
    }

    #[test]
    fn player_and_mob_allegiances_do_not_take_a_nation_row() {
        for allegiance in [0u8, 1] {
            let mut pc = entity(EntityKind::Pc, STRANGER_ID);
            pc.char_flags.allegiance = allegiance;
            assert_eq!(
                name_color_choice(&pc, solo(&[])),
                NameColorChoice::Row(ncol::PC),
                "allegiance {allegiance}"
            );
        }
    }

    /// Belligerence (base | 0x08 outside the Ferretory; char_update.cpp) takes
    /// no nation row: retail maps 8/9 to the PC row without returning, so a
    /// belligerent player draws plain white and a belligerent mob keeps its
    /// kind colour.
    #[test]
    fn belligerent_allegiances_fall_through_to_the_kind_colour() {
        for allegiance in [BELLIGERENT_MOB_ALLEGIANCE, BELLIGERENT_PLAYER_ALLEGIANCE] {
            let mut pc = entity(EntityKind::Pc, STRANGER_ID);
            pc.char_flags.allegiance = allegiance;
            assert_eq!(
                name_color_choice(&pc, solo(&[])),
                NameColorChoice::Row(ncol::PC),
                "allegiance {allegiance}"
            );

            let mut m = mob(0);
            m.char_flags.allegiance = allegiance;
            assert_eq!(
                name_color_choice(&m, solo(&[])),
                NameColorChoice::Row(ncol::MOB),
                "allegiance {allegiance}"
            );
        }
    }

    /// Retail's 8/9 white is set without returning: a claimed belligerent mob
    /// still takes its claim colour, and a belligerent party mate still takes
    /// the party row.
    #[test]
    fn belligerence_does_not_outrank_claim_or_party() {
        let mut m = mob(MATE_ID);
        m.char_flags.allegiance = BELLIGERENT_MOB_ALLEGIANCE;
        assert_eq!(
            name_color_choice(&m, solo(&[])),
            NameColorChoice::Row(ncol::CLAIMED_BY_OTHER),
            "the claim colour overwrites retail's 8/9 white"
        );

        let party = [member(SELF_ID, 0), member(STRANGER_ID, 0)];
        let mut pc = entity(EntityKind::Pc, STRANGER_ID);
        pc.char_flags.allegiance = BELLIGERENT_PLAYER_ALLEGIANCE;
        assert_eq!(
            name_color_choice(&pc, solo(&party)),
            NameColorChoice::Row(ncol::PARTY),
            "the party walk overwrites retail's 8/9 white"
        );
    }

    /// Nation allegiance OR'd with belligerence (10–14) gets no allegiance
    /// colour at all in retail — the switch leaves it on the dead-row default,
    /// which resets to "no colour".
    #[test]
    fn nation_allegiance_with_belligerence_takes_no_colour() {
        for allegiance in 10..=14 {
            let mut pc = entity(EntityKind::Pc, STRANGER_ID);
            pc.char_flags.allegiance = allegiance;
            assert_eq!(
                name_color_choice(&pc, solo(&[])),
                NameColorChoice::Row(ncol::PC),
                "allegiance {allegiance}"
            );
        }
    }

    #[test]
    fn quad_color_applies_the_legacy_channel_nudge_and_doubles_for_modulate2x() {
        // The real table's white row: 0x7F -> 0x80 -> doubled to full white.
        let white = quad_color([0x7F, 0x7F, 0x7F, 0x7F]).to_srgba();
        assert!((white.red - 1.0).abs() < 1e-6);
        assert!((white.green - 1.0).abs() < 1e-6);
        assert!((white.blue - 1.0).abs() < 1e-6);

        // The claim row: 0x7F4040 -> #FF8282 after the nudge and doubling.
        let claim = quad_color([0x7F, 0x40, 0x40, 0x7F]).to_srgba();
        assert!((claim.red - 1.0).abs() < 1e-6);
        assert!((claim.green - claim.blue).abs() < 1e-6);
        assert!(claim.green > 0.5 && claim.green < 0.55);
    }

    #[test]
    fn a_name_colour_is_solid_and_keeps_its_channels() {
        let raw = [0x7F, 0x40, 0x40, 0x7F];
        let name = name_color(raw).to_srgba();
        assert_eq!(name.alpha, 1.0);
        assert_eq!(
            name.with_alpha(quad_color(raw).alpha()),
            quad_color(raw).to_srgba()
        );
    }

    #[test]
    fn saturated_channels_are_not_nudged_past_full() {
        let c = quad_color([u8::MAX, u8::MAX, u8::MAX, u8::MAX]).to_srgba();
        assert!((c.red - 1.0).abs() < 1e-6);
        assert!((c.alpha - 1.0).abs() < 1e-6);
    }

    #[test]
    fn an_unloaded_table_resolves_to_the_builtin_rows() {
        let table = NameColorTable::default();
        assert!(!table.is_loaded());
        assert_eq!(
            NameColorChoice::Row(ncol::PC).resolve(&table),
            DEFAULT_ROW[ncol::PC]
        );
        assert_eq!(
            NameColorChoice::Row(ncol::NPC).resolve(&table),
            DEFAULT_ROW[ncol::NPC]
        );
        assert_eq!(
            NameColorChoice::Row(ncol::MOB).resolve(&table),
            DEFAULT_ROW[ncol::MOB]
        );

        let blended = NameColorChoice::Blend(ncol::CLAIMED_BY_PARTY, ncol::CLAIMED_BY_OTHER)
            .resolve(&table)
            .to_srgba();
        let (a, b) = (
            DEFAULT_ROW[ncol::CLAIMED_BY_PARTY].to_srgba(),
            DEFAULT_ROW[ncol::CLAIMED_BY_OTHER].to_srgba(),
        );
        assert!((blended.red - (a.red + b.red) * 0.5).abs() < 1e-6);
        assert!((blended.green - (a.green + b.green) * 0.5).abs() < 1e-6);
        assert!((blended.blue - (a.blue + b.blue) * 0.5).abs() < 1e-6);
    }

    #[test]
    fn blend_is_the_per_channel_mean_of_the_two_rows() {
        let mut table = NameColorTable {
            colors: vec![Color::BLACK; NAME_COLOR_COUNT],
            ..Default::default()
        };
        table.colors[ncol::CLAIMED_BY_PARTY] = Color::srgba(1.0, 0.0, 0.0, 1.0);
        table.colors[ncol::CLAIMED_BY_OTHER] = Color::srgba(1.0, 0.0, 1.0, 1.0);
        table.loaded = true;

        let blended = table
            .blend(ncol::CLAIMED_BY_PARTY, ncol::CLAIMED_BY_OTHER)
            .to_srgba();
        assert!((blended.red - 1.0).abs() < 1e-6);
        assert!((blended.green - 0.0).abs() < 1e-6);
        assert!((blended.blue - 0.5).abs() < 1e-6);
    }

    /// Gated on a retail install (self-skips). Pins the real table's shape and
    /// the two rows the claim colours depend on.
    #[test]
    fn real_dat_table_loads_with_retail_claim_colors() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let mut table = NameColorTable::default();
        let loaded = crate::ui_element_atlas::read_ui_dats(&root)
            .into_iter()
            .any(|(_, bytes)| table.load_from_dat(&bytes));
        assert!(
            loaded,
            "the ncol group must resolve from the retail UI DATs"
        );
        assert_eq!(table.len(), NAME_COLOR_COUNT);
        for row in 0..NAME_COLOR_COUNT {
            assert_eq!(table.color(row).alpha(), 1.0, "row {row} draws solid");
        }

        let party_claim = table.color(ncol::CLAIMED_BY_PARTY).to_srgba();
        assert!(
            party_claim.red > party_claim.green && party_claim.red > party_claim.blue,
            "an own-party claim is retail's red"
        );

        let other_claim = table.color(ncol::CLAIMED_BY_OTHER).to_srgba();
        assert!(
            other_claim.red > other_claim.green && other_claim.blue > other_claim.green,
            "another party's claim is retail's purple"
        );

        let dead = table.color(ncol::DEAD).to_srgba();
        assert!(
            dead.red < 0.75 && dead.red == dead.green && dead.green == dead.blue,
            "the dead row is a neutral grey"
        );
    }

    fn team(id: u32, allegiance: u8, ballista_info: u8) -> Entity {
        let mut e = entity(EntityKind::Pc, id);
        e.char_flags.allegiance = allegiance;
        e.char_flags.ballista_info = ballista_info;
        e
    }

    #[test]
    fn ballista_info_picks_the_row_over_the_allegiance() {
        for (info, row) in [
            (1, 18),
            (2, 19),
            (3, 20),
            (4, 21),
            (5, 22),
            (6, 21),
            (7, 22),
        ] {
            assert_eq!(
                name_color_choice(&team(STRANGER_ID, 2, info), solo(&[])),
                NameColorChoice::Row(row),
                "BallistaInfo {info}"
            );
        }
        assert_eq!(
            name_color_choice(&team(STRANGER_ID, 2, 8), solo(&[])),
            NameColorChoice::Row(ncol::PC),
            "a value without a row writes nothing"
        );
    }

    #[test]
    fn a_party_mate_of_a_team_takes_the_party_row_and_the_player_does_not() {
        let party = [member(SELF_ID, 0), member(STRANGER_ID, 0)];
        assert_eq!(
            name_color_choice(&team(STRANGER_ID, 3, 0), solo(&party)),
            NameColorChoice::Row(ncol::PARTY)
        );
        assert_eq!(
            name_color_choice(&team(SELF_ID, 3, 0), solo(&party)),
            NameColorChoice::Row(19)
        );
    }

    #[test]
    fn a_team_colour_never_shows_on_a_non_player() {
        for kind in [EntityKind::Npc, EntityKind::Mob] {
            let mut e = entity(kind, STRANGER_ID);
            e.char_flags.allegiance = 3;
            assert_ne!(
                name_color_choice(&e, solo(&[])),
                NameColorChoice::Row(19),
                "{kind:?}"
            );
        }
    }

    #[test]
    fn belligerent_and_parity_allegiances_end_the_selection() {
        let mut belligerent = team(STRANGER_ID, BELLIGERENT_PLAYER_ALLEGIANCE, 0);
        belligerent.char_flags.gm_level = 7;
        belligerent.char_flags.yell = true;
        assert_eq!(
            name_color_choice(&belligerent, solo(&[])),
            NameColorChoice::Row(ncol::PC)
        );
        assert_eq!(
            name_color_choice(&team(STRANGER_ID, 0x20, 0), solo(&[])),
            NameColorChoice::Row(18)
        );
        assert_eq!(
            name_color_choice(&team(STRANGER_ID, 0x27, 0), solo(&[])),
            NameColorChoice::Row(19)
        );
    }
}
