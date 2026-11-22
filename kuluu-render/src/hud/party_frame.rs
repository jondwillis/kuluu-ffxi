//! XIUI-style party/alliance frame — the single party/self HUD.
//!
//! Self is row 0 of Party A (XIUI behavior), so there is exactly ONE panel
//! drawing player/party state. This module owns the ROSTER column slot.
//!
//! Geometry:
//! - Party A = L1 "compact vertical": no name row — the name overlays the HP
//!   bar's top edge, bars start right of a fixed job-icon slot, MP bar is
//!   right-aligned under the HP bar.
//! - Alliance B/C = L2 "super compact": one text row [name … HP value] that
//!   dips into the HP bar's top; entry box wider than the bars with the bars
//!   right-aligned in the box; MP bar tucked up under the HP bar.
//!
//! Runtime knobs live in `PartyFrameSettings`, edited only from the Debug
//! menu "UI Settings" panel. No user-facing settings UI.
//!
//! Data: SceneSnapshot.party (GROUP_LIST 0x0DD / GROUP_ATTR 0x0DF; see
//! vendor/server/src/map/packets/s2c/0x0dd_group_list.cpp), Res<Target>,
//! NameColorTable, ZoneNameResolver.

use bevy::picking::events::PointerPress;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;

use crate::hud::gauge::{Gauge, GaugeKind, GaugePaint};
use crate::hud::layout::{HudPlace, HudRegion};
use crate::hud::status_panel::job_abbrev;
use crate::hud::style::{self, theme};
use crate::hud::HudPanels;
use crate::nameplate_color::{ncol, NameColorTable};
use crate::scene::Target;
use crate::snapshot::SceneState;
use crate::ui_element_atlas::{UiElementAtlas, UiElementDatRoot};

/// Pending-invitation icon: `menu    keytops3` element 69, one 12x12 quad
/// cropping the `menu    ustats` invitation cell. The reference party window
/// draws it centred on its top-left corner while an invitation is pending
/// (kuluu-next-5te.4; artifacts/invite-drawlog-20261029/findings.md).
const INVITE_ICON_GROUP: &str = "menu    keytops3";
const INVITE_ICON_ELEMENT: usize = 69;
const INVITE_ICON_PX: f32 = 12.0;

/// XIUI PARTY_BAR_BASE_WIDTH_MULT: applied to every template width.
const BASE_MULT: f32 = 0.8;

// L1 — Party A "compact vertical" (display.lua layout 1).
const L1_HP_BASE_W: f32 = 150.0;
const L1_MP_BASE_W: f32 = 100.0;
const L1_BAR_H: f32 = 20.0;
const L1_ICON_SIZE: f32 = 28.0;
const L1_BAR_INSET: f32 = 4.0;
const L1_ROW_BORDER_PX: f32 = 1.0;

// Reference row (docs/hud-reference-baseline.md, 1:1 UI pixels).
const REF_BAR_GAP: f32 = 1.0;
/// Right inset of the HP value and of the room the name line shares with it.
const REF_MP_COLUMN: f32 = 10.0;
/// Right insets of the gauges in the row. The HP gauge ends where the
/// Target HP gauge ends; the MP gauge ends 5 px further right.
const REF_HP_GAUGE_RIGHT_PX: f32 = 7.0;
const REF_MP_GAUGE_RIGHT_PX: f32 = 2.0;
/// The optional TP numeral ends 2 px left of the MP gauge.
const REF_TP_RIGHT_PX: f32 = REF_MP_GAUGE_RIGHT_PX + GaugeKind::Mp.art().width.pt() + 2.0;
/// The reference name line overlaps the HP bar top; measured against the
/// baseline-profile fight frames (kuluu-next-vty).
const REF_NAME_BAR_TOUCH_PX: f32 = 5.0;
/// Least room between the name cells and the value cells. The glyph ink is
/// narrower than its cell, so a four-digit value still stands clear of a
/// seven-letter name, as on the reference.
const REF_NAME_VALUE_GAP_PX: f32 = 0.5;
/// The reference HP value sits about 2 px lower than the name glyphs.
const REF_VALUE_DROP_PX: f32 = 2.0;
/// The MP gauge sits this far below the HP gauge line, beyond the row gap.
const REF_MP_GAUGE_DROP_PX: f32 = 2.0;
/// The MP and TP numerals hang this far below the row's content box. Their
/// glyphs then straddle the gap between the two gauges, as on the reference.
const REF_MP_DROP_PX: f32 = 1.0;
/// A shortened name keeps at most this many cells, the ellipsis included.
/// The reference cuts every observed long name to seven letters, whatever
/// the width of the HP value beside it.
const REF_SHORT_NAME_CELLS: usize = 8;
const REF_PAD_X: f32 = 4.0;
const REF_PAD_TOP: f32 = 1.0;
const REF_PAD_BOTTOM: f32 = 5.0;
// display.lua HX_BAR_WIDTH_MULT: HP/MP bar length in layout 1 only.
const L1_HP_W_MULT: f32 = 0.82;
// display.lua: the MP bar takes an extra 10% trim on top of HX_BAR_WIDTH_MULT.
const L1_MP_EXTRA_W_MULT: f32 = 0.9;

// L2 — Alliance B/C "super compact" (display.lua layout 2).
const L2_HP_BASE_W: f32 = 135.0;
const L2_MP_BASE_W: f32 = 80.0;
const L2_BAR_H: f32 = 12.0;
/// Entry box width; wider than the bars, which sit right-aligned in it.
const L2_ENTRY_W: f32 = 160.0;
/// Text row dips this many px into the HP bar top.
const L2_NAME_BAR_OVERLAP: f32 = 3.0;
/// MP bar shifted up under the HP bar by this many px.
const L2_MP_OVERLAP: f32 = 2.0;

const NAME_PX: f32 = 12.0;
const JOB_PX: f32 = 10.0;
const TITLE_PX: f32 = style::text_size::TITLE.pt();
/// The title straddles the top border; this much of its line box sits above
/// the frame and is reserved by the panel column.
const TITLE_OVERHANG_PX: f32 = style::space::TITLE_RULE_OFFSET.pt();
/// L1 name line top, in name-font ems above the row's padding box. The
/// reference name sits on the HP bar and touches only its top edge
/// (docs/hud-reference-baseline.md); the earlier 0.45 em overlapped half the
/// glyph height with the bar (kuluu-next-q7y.2).
const L1_NAME_LINE_RISE_EM: f32 = 0.85;

const MP_COLOR: Color = GaugeKind::Mp.art().flat_fill;
const TP_FULL: Color = Color::srgb(1.00, 0.80, 0.20);
/// The grey face of the `/partyinfo showtp` numeral below 1000 TP, measured
/// at about (140,140,150) in the reference.
const TP_BELOW_FULL: Color = Color::srgb_u8(140, 140, 150);
const OUT_OF_ZONE_BLOCK: Color = Color::srgb(0.02, 0.02, 0.02);
/// The yellow of the reference leader mark.
const LEADER_DOT: Color = Color::srgb(0.90, 0.90, 0.38);
const TARGET_BG: Color = Color::srgba(0.35, 0.55, 0.95, 0.30);
const TARGET_BORDER: Color = Color::srgb(0.65, 0.80, 1.00);
/// Reserved for the subtarget highlight: Res<Target> carries one id until a
/// second slot lands.
#[allow(dead_code)]
const SUBTARGET_BG: Color = Color::srgba(0.95, 0.80, 0.25, 0.30);
#[allow(dead_code)]
const SUBTARGET_BORDER: Color = Color::srgb(1.00, 0.87, 0.40);
const BAND_COLOR: Color = Color::srgba(0.35, 0.06, 0.06, 0.55);
// Activity-flag marker colors (XIUI display.lua DrawCurrentTarget block).
const FLAG_DC: Color = Color::srgb(0.60, 0.60, 0.60);
const FLAG_GM: Color = Color::srgb(1.00, 0.20, 0.20);
const FLAG_MENTOR: Color = Color::srgb(1.00, 0.85, 0.30);
const FLAG_NEW: Color = Color::srgb(0.40, 0.90, 0.40);
const FLAG_AWAY: Color = Color::srgb(0.55, 0.55, 0.55);
const FLAG_LFP: Color = Color::srgb(0.45, 0.70, 1.00);
const FLAG_BAZAAR: Color = Color::srgb(1.00, 0.80, 0.20);

#[derive(Resource, Clone)]
pub struct PartyFrameSettings {
    /// Per-window layout override: 0 = default (A=L1, B/C=L2), 1 = force L1,
    /// 2 = force L2. The ONLY layout switching that exists anywhere.
    pub layout_a: u8,
    pub layout_b: u8,
    pub layout_c: u8,
    /// Show Party A when solo. This is a client HUD, not XIUI: the frame
    /// draws regardless; the flag only exists so the Debug menu can hide it.
    pub show_when_solo: bool,
    /// Draw the MP bar for no-MP jobs too.
    pub always_show_mp_bar: bool,
    /// Additional TP numeral on Reference rows; TP values on L1/L2 rows. Off
    /// by default: the reference baseline profile draws no TP numeral on the
    /// Solo row (artifacts/nameplate-size-20261110/reference-v34-chatzone).
    pub show_tp: bool,
    /// Per-member distance to self (L1 name line).
    pub show_member_distance: bool,
    /// Distance-to-target on the Party A title row (right side). Off in the
    /// baseline: the reference Solo frame has none, and the target panel
    /// already shows it.
    pub show_target_distance: bool,
    /// Target panel kind tag, HP percent, distance, and the "Engaged" row.
    /// Off in the baseline: the reference target panel shows only its name,
    /// HP bar and Locked tag.
    pub show_target_details: bool,
    /// Green-to-red HP ramp instead of the reference constant pink fill and
    /// stepped value colors (kuluu-next-vty).
    pub hp_ramp_colors: bool,
    /// Box chrome (1 px frame, flat fill) instead of the reference panel
    /// chrome (hud::chrome, kuluu-next-q7y.6).
    pub box_chrome: bool,
    /// Alternating dark-red band on odd L1 rows.
    pub alternating_bands: bool,
    /// Tinted box on the targeted row. The reference marks that row with
    /// the cursor arrow only, so the baseline leaves this off.
    pub selection_box: bool,
    /// HP value display mode: 0 number, 1 percent, 2 current/max.
    pub hp_display_mode: u8,
    /// Empty placeholder rows kept under the live members (retail-style).
    pub min_rows: u8,
    /// Uniform scale applied to all bar/entry dimensions.
    pub scale: f32,
}

impl Default for PartyFrameSettings {
    fn default() -> Self {
        Self {
            layout_a: 0,
            layout_b: 0,
            layout_c: 0,
            show_when_solo: true,
            always_show_mp_bar: true,
            show_tp: false,
            show_member_distance: true,
            show_target_distance: false,
            show_target_details: false,
            box_chrome: false,
            hp_ramp_colors: false,
            alternating_bands: true,
            selection_box: false,
            hp_display_mode: 0,
            min_rows: 1,
            scale: 1.0,
        }
    }
}

/// Single activity marker per member, retail priority order (XIUI mirrors
/// FFXI's player-icon rule: only one at a time):
/// link-dead > GM > mentor > new-adv > away > LFP/LFG > bazaar.
/// Sync is omitted: it needs buff data (0x076, vendor/server/src/map/packets/s2c/0x076_group_effects.cpp),
/// not entity flags.
fn activity_marker(flags: &kuluu_snapshot::CharFlags) -> Option<(&'static str, Color)> {
    if flags.linkdead {
        Some(("D/C", FLAG_DC))
    } else if flags.gm_level > 0 {
        Some(("GM", FLAG_GM))
    } else if flags.mentor {
        Some(("Mtr", FLAG_MENTOR))
    } else if flags.new_character {
        Some(("New", FLAG_NEW))
    } else if flags.away {
        Some(("Away", FLAG_AWAY))
    } else if flags.lfg {
        Some(("LFP", FLAG_LFP))
    } else if flags.bazaar {
        Some(("Baz", FLAG_BAZAAR))
    } else {
        None
    }
}

/// Returns true for L1, false for L2; window A defaults to L1, B/C to L2.
/// Member row layout. `Reference` is the baseline Party A layout observed on
/// the executable reference (kuluu-next-q7y.5). L1 and L2 are the XIUI
/// compact layouts, kept as explicit selections.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RowLayout {
    Reference,
    L1,
    L2,
}

/// Layout setting values: 0 default (A reference, B/C L2), 1 L1, 2 L2,
/// 3 reference.
const LAYOUT_CHOICES: u8 = 4;

fn layout_for(party_no: u8, s: &PartyFrameSettings) -> RowLayout {
    let forced = match party_no {
        0 => s.layout_a,
        1 => s.layout_b,
        _ => s.layout_c,
    };
    match forced {
        1 => RowLayout::L1,
        2 => RowLayout::L2,
        3 => RowLayout::Reference,
        _ if party_no == 0 => RowLayout::Reference,
        _ => RowLayout::L2,
    }
}

/// Window padding per layout: (left/right, top, bottom).
fn window_padding(layout: RowLayout) -> UiRect {
    let (x, top, bottom) = match layout {
        RowLayout::Reference => (REF_PAD_X, REF_PAD_TOP, REF_PAD_BOTTOM),
        // 3 px sides keep the XIUI L1 rows inside the reference column.
        RowLayout::L1 => (3.0, TITLE_OVERHANG_PX + 3.0, 6.0),
        RowLayout::L2 => (3.0, 8.0, 6.0),
    };
    UiRect {
        left: Val::Px(x),
        right: Val::Px(x),
        top: Val::Px(top),
        bottom: Val::Px(bottom),
    }
}

/// Root of one party window (A/B/C).
#[derive(Component)]
pub struct PartyFrameRoot {
    pub party_no: u8,
}

/// Title text ("Solo"/"Party"/"Party B"/"Party C").
#[derive(Component)]
pub struct PartyTitle {
    pub party_no: u8,
}

/// Distance-to-target readout on the Party A title row.
#[derive(Component)]
pub struct PartyTargetDist;

/// Per-member distance text on an L1 name line. Updated in place between row
/// rebuilds: a clear-and-respawn made the panel's measured size oscillate —
/// the "double box" ghost.
#[derive(Component)]
pub struct MemberDistText(pub u32);

/// The pool marker on the Party A title row, left of the title. It shows
/// while the party treasure pool holds items.
pub use super::pool_marker::PoolMarker as PartyTreasureFlag;

/// Container that holds the member rows for one window.
#[derive(Component)]
pub struct PartyRowsHost {
    pub party_no: u8,
}

/// Clickable member row: click sets Res<Target> to this entity
///.
#[derive(Component)]
pub struct PartyRowTarget(pub u32);

#[derive(Component)]
pub struct UiSettingsPanel;

/// One clickable settings row. `key` indexes the setting it toggles/cycles.
#[derive(Component, Clone, Copy, PartialEq)]
pub enum UiSettingKey {
    LayoutA,
    LayoutB,
    LayoutC,
    ShowWhenSolo,
    AlwaysShowMpBar,
    ShowTp,
    ShowMemberDistance,
    ShowTargetDistance,
    TargetDetails,
    PanelChrome,
    HpColors,
    AlternatingBands,
    SelectionBox,
    HpDisplayMode,
    MinRows,
    Scale,
}

#[derive(Component)]
pub struct UiSettingsRow {
    pub key: UiSettingKey,
}

fn setting_label(key: UiSettingKey, s: &PartyFrameSettings) -> String {
    let layout = |v: u8| match v {
        0 => "default",
        1 => "L1 compact",
        2 => "L2 super",
        _ => "reference",
    };
    let onoff = |b: bool| if b { "on" } else { "off" };
    match key {
        UiSettingKey::LayoutA => format!("Layout A [{}]", layout(s.layout_a)),
        UiSettingKey::LayoutB => format!("Layout B [{}]", layout(s.layout_b)),
        UiSettingKey::LayoutC => format!("Layout C [{}]", layout(s.layout_c)),
        UiSettingKey::ShowWhenSolo => format!("Solo window [{}]", onoff(s.show_when_solo)),
        UiSettingKey::AlwaysShowMpBar => format!("MP bar always [{}]", onoff(s.always_show_mp_bar)),
        UiSettingKey::ShowTp => format!("TP [{}]", onoff(s.show_tp)),
        UiSettingKey::ShowMemberDistance => {
            format!("Member distance [{}]", onoff(s.show_member_distance))
        }
        UiSettingKey::ShowTargetDistance => {
            format!("Target distance [{}]", onoff(s.show_target_distance))
        }
        UiSettingKey::TargetDetails => {
            format!("Target details [{}]", onoff(s.show_target_details))
        }
        UiSettingKey::HpColors => format!(
            "HP colors [{}]",
            if s.hp_ramp_colors {
                "ramp"
            } else {
                "reference"
            }
        ),
        UiSettingKey::PanelChrome => format!(
            "Panel chrome [{}]",
            if s.box_chrome { "box" } else { "reference" }
        ),
        UiSettingKey::AlternatingBands => format!("Alt bands [{}]", onoff(s.alternating_bands)),
        UiSettingKey::SelectionBox => format!("Sel box [{}]", onoff(s.selection_box)),
        UiSettingKey::HpDisplayMode => {
            let m = match s.hp_display_mode {
                1 => "percent",
                2 => "cur/max",
                _ => "number",
            };
            format!("HP mode [{}]", m)
        }
        UiSettingKey::MinRows => format!("Min rows [{}]", s.min_rows),
        UiSettingKey::Scale => format!("Scale [{:.2}]", s.scale),
    }
}

/// Cycles/toggles one setting. MinRows floors the placeholder row count at
/// 0..=6.
fn cycle_setting(key: UiSettingKey, s: &mut PartyFrameSettings) {
    match key {
        UiSettingKey::LayoutA => s.layout_a = (s.layout_a + 1) % LAYOUT_CHOICES,
        UiSettingKey::LayoutB => s.layout_b = (s.layout_b + 1) % LAYOUT_CHOICES,
        UiSettingKey::LayoutC => s.layout_c = (s.layout_c + 1) % LAYOUT_CHOICES,
        UiSettingKey::ShowWhenSolo => s.show_when_solo = !s.show_when_solo,
        UiSettingKey::AlwaysShowMpBar => s.always_show_mp_bar = !s.always_show_mp_bar,
        UiSettingKey::ShowTp => s.show_tp = !s.show_tp,
        UiSettingKey::ShowMemberDistance => s.show_member_distance = !s.show_member_distance,
        UiSettingKey::ShowTargetDistance => s.show_target_distance = !s.show_target_distance,
        UiSettingKey::TargetDetails => s.show_target_details = !s.show_target_details,
        UiSettingKey::PanelChrome => s.box_chrome = !s.box_chrome,
        UiSettingKey::HpColors => s.hp_ramp_colors = !s.hp_ramp_colors,
        UiSettingKey::AlternatingBands => s.alternating_bands = !s.alternating_bands,
        UiSettingKey::SelectionBox => s.selection_box = !s.selection_box,
        UiSettingKey::HpDisplayMode => s.hp_display_mode = (s.hp_display_mode + 1) % 3,
        UiSettingKey::MinRows => s.min_rows = (s.min_rows + 1) % 7,
        UiSettingKey::Scale => {
            let next = match s
                .scale
                .partial_cmp(&0.85)
                .unwrap_or(std::cmp::Ordering::Less)
            {
                std::cmp::Ordering::Less => 1.0,
                std::cmp::Ordering::Equal => 1.25,
                _ => 0.75,
            };
            s.scale = next;
        }
    }
}

pub fn hp_ramp(pct: u8) -> Color {
    let p = pct as f32;
    if p >= 70.0 {
        Color::srgb(0.25, 0.80, 0.30)
    } else if p >= 40.0 {
        lerp_rgb((0.85, 0.80, 0.20), (0.35, 0.75, 0.25), (p - 40.0) / 30.0)
    } else if p >= 20.0 {
        lerp_rgb((0.90, 0.45, 0.15), (0.85, 0.75, 0.20), (p - 20.0) / 20.0)
    } else {
        Color::srgb(0.85, 0.20, 0.20)
    }
}

fn lerp_rgb(a: (f32, f32, f32), b: (f32, f32, f32), t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color::srgb(
        a.0 + (b.0 - a.0) * t,
        a.1 + (b.1 - a.1) * t,
        a.2 + (b.2 - a.2) * t,
    )
}

fn party_windows(
    party: &[kuluu_snapshot::PartyMember],
    self_id: Option<u32>,
) -> [Vec<&kuluu_snapshot::PartyMember>; 3] {
    // LSB's PartyNo is alliance-wide: vendor/server/src/map/packets/s2c/0x0dd_group_list.cpp GP_SERV_COMMAND_GROUP_LIST::GP_SERV_COMMAND_GROUP_LIST.
    let self_party = party
        .iter()
        .find(|m| Some(m.id) == self_id)
        .map(|m| m.party_no)
        .filter(|party_no| *party_no < ffxi_proto::decode::NO_PARTY)
        .unwrap_or(0);
    let mut windows = [vec![], vec![], vec![]];
    for member in party {
        let window = if Some(member.id) == self_id || member.party_no == self_party {
            0
        } else if member.party_no < ffxi_proto::decode::NO_PARTY {
            usize::from(member.party_no) + usize::from(member.party_no < self_party)
        } else {
            continue;
        };
        windows[window].push(member);
    }
    for members in &mut windows {
        members.sort_by_key(|m| (Some(m.id) != self_id, m.act_index));
    }
    windows
}

/// The member on a row of the own party's list, counted from zero. Row
/// zero is the player. Keyboard party targeting uses this so that it
/// follows the drawn rows, not the server's roster order.
pub fn own_party_row_member(
    party: &[kuluu_snapshot::PartyMember],
    self_id: Option<u32>,
    row: usize,
) -> Option<u32> {
    if row == 0 {
        return self_id;
    }
    party_windows(party, self_id)[0].get(row).map(|m| m.id)
}

/// True for a member in another zone than the player. GROUP_LIST sends ZoneNo
/// 0 for a member in the recipient's zone and GROUP_TBL sends the absolute
/// zone (0x0dd_group_list.cpp, 0x0c8_group_tbl.cpp), so only a nonzero zone
/// other than ours is away. The session keeps a stored zone through the
/// zone-less GROUP_ATTR vitals.
pub fn member_out_of_zone(
    m: &kuluu_snapshot::PartyMember,
    snap: &kuluu_snapshot::SceneSnapshot,
) -> bool {
    m.zone_no != 0 && Some(m.zone_no) != snap.zone_id
}

/// The members on the own party's list in drawn order, the player first.
/// Without a published self id the list is empty.
pub fn own_party_rows(party: &[kuluu_snapshot::PartyMember], self_id: Option<u32>) -> Vec<u32> {
    let Some(self_id) = self_id else {
        return Vec::new();
    };
    std::iter::once(self_id)
        .chain(
            party_windows(party, Some(self_id))[0]
                .iter()
                .map(|m| m.id)
                .filter(|&id| id != self_id),
        )
        .collect()
}

fn hp_value_text(m: &kuluu_snapshot::PartyMember, mode: u8) -> String {
    match mode {
        1 => format!("{}%", m.hp_pct),
        2 => format!("{}/{}", m.hp, max_from_pct(m)),
        _ => format!("{}", m.hp),
    }
}

/// Derived max, used only for the "current/max" display mode: PartyMember
/// carries no max HP/MP field, so the max is back-solved from the current
/// value and its percentage; the authoritative source is the 0x061 CLISTATUS
/// block (vendor/server/src/map/packets/s2c/0x061_clistatus.cpp).
fn max_from_pct(m: &kuluu_snapshot::PartyMember) -> u32 {
    if m.hp_pct > 0 {
        (m.hp as f32 / m.hp_pct as f32 * 100.0).round() as u32
    } else {
        m.hp
    }
}

/// Spawns the three window roots + the Debug-menu UI Settings panel. Window
/// padding per layout: L1 x=10, L2 x=3. The title straddles the top border,
/// centered; the treasure-pool flag sits left of the title (Party A only),
/// lit while the pool holds items; the distance-to-target readout sits right
/// (Party A only, owned by update_party_dist_text_system). The rows host
/// (re)builds member entries each dirty frame.
pub fn spawn_party_frames(mut commands: Commands) {
    for party_no in 0u8..3 {
        let padding = window_padding(layout_for(party_no, &PartyFrameSettings::default()));
        commands
            .spawn((
                crate::components::InGameEntity,
                PartyFrameRoot { party_no },
                // Above the full-screen map, as on the reference.
                GlobalZIndex(style::WINDOW_Z - 1),
                // Below the target panel. The player's own party is last.
                HudPlace::at(HudRegion::RightColumn).order(3 - party_no as i8),
                crate::hud::chrome::PanelChrome::PLAIN,
                Node {
                    // The title stands above the frame; the margin keeps it
                    // clear of the panel above.
                    margin: UiRect::top(style::space::TITLE_PROTRUSION.val()),
                    flex_direction: FlexDirection::Column,
                    padding,
                    border: UiRect::all(Val::Px(1.0)),
                    row_gap: Val::Px(2.0),
                    overflow: Overflow::visible(),
                    display: if party_no == 0 {
                        Display::Flex
                    } else {
                        Display::None
                    },
                    ..default()
                },
                BackgroundColor(theme::FRAME_BG),
                BorderColor::all(theme::FRAME_EDGE),
            ))
            .with_children(|root| {
                crate::hud::chrome::spawn_title_row(root, |holder| {
                    if party_no == 0 {
                        super::pool_marker::spawn_pool_marker(holder);
                    }
                    style::spawn_title(
                        holder,
                        PartyTitle { party_no },
                        if party_no == 0 { "Solo" } else { "" },
                    );
                });
                if party_no == 0 {
                    root.spawn((
                        PartyTargetDist,
                        Text::new(""),
                        style::text_font(JOB_PX),
                        TextColor(theme::MUTED),
                        Node {
                            position_type: PositionType::Absolute,
                            top: Val::Px(-TITLE_PX * 0.65),
                            right: Val::Px(4.0),
                            ..default()
                        },
                    ));
                }
                if party_no == 0 {
                    // Centred on the frame's outer corner (the 1 px border included).
                    let corner = -(INVITE_ICON_PX / 2.0 + 1.0);
                    root.spawn((
                        PartyInviteIcon,
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Px(corner),
                            top: Val::Px(corner),
                            width: Val::Px(INVITE_ICON_PX),
                            height: Val::Px(INVITE_ICON_PX),
                            display: Display::None,
                            ..default()
                        },
                        bevy::picking::Pickable::IGNORE,
                    ));
                }
                root.spawn((
                    PartyRowsHost { party_no },
                    Node {
                        flex_direction: FlexDirection::Column,
                        // Bars keep the column's right edge, like the reference.
                        align_items: AlignItems::FlexEnd,
                        row_gap: Val::Px(3.0),
                        ..default()
                    },
                ));
            });
    }

    spawn_ui_settings_panel(commands);
}

fn spawn_ui_settings_panel(mut commands: Commands) {
    let rows = [
        UiSettingKey::LayoutA,
        UiSettingKey::LayoutB,
        UiSettingKey::LayoutC,
        UiSettingKey::ShowWhenSolo,
        UiSettingKey::AlwaysShowMpBar,
        UiSettingKey::ShowTp,
        UiSettingKey::ShowMemberDistance,
        UiSettingKey::ShowTargetDistance,
        UiSettingKey::TargetDetails,
        UiSettingKey::PanelChrome,
        UiSettingKey::HpColors,
        UiSettingKey::AlternatingBands,
        UiSettingKey::SelectionBox,
        UiSettingKey::HpDisplayMode,
        UiSettingKey::MinRows,
        UiSettingKey::Scale,
    ];
    commands
        .spawn((
            crate::components::InGameEntity,
            UiSettingsPanel,
            HudPlace::at(HudRegion::LeftStack),
            Node {
                width: Val::Px(230.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(1.0),
                padding: UiRect::all(Val::Px(6.0)),
                border: UiRect::all(Val::Px(1.0)),
                display: Display::None,
                ..default()
            },
            BackgroundColor(theme::FRAME_BG),
            BorderColor::all(theme::CURSOR),
        ))
        .with_children(|p| {
            p.spawn((
                Text::new("UI Settings (click rows)"),
                style::text_font(TITLE_PX - 2.0),
                TextColor(theme::CURSOR),
                Node {
                    margin: UiRect {
                        bottom: Val::Px(4.0),
                        ..default()
                    },
                    ..default()
                },
            ));
            for key in rows {
                p.spawn((
                    UiSettingsRow { key },
                    Hovered::default(),
                    Text::new(setting_label(key, &PartyFrameSettings::default())),
                    style::text_font(12.0),
                    TextColor(theme::TEXT),
                    Node {
                        padding: UiRect::axes(Val::Px(4.0), Val::Px(2.0)),
                        ..default()
                    },
                ));
            }
        });
}

/// Rebuilds member rows + titles from the snapshot when anything relevant
/// changed: snapshot dirty, target changed (the highlight cannot wait for the
/// next packet), or settings changed.
///
/// Rebuilds only when rendered content actually changes: `state.dirty` fires
/// on every packet (position updates while moving), and a clear-and-respawn
/// per frame made the panel's measured size oscillate between frames — a
/// temporal double image ("double box"). `enhanced-job-display` is the
/// compile-time half of the Retail+ gate: without it a persisted
/// `job_display` from an enhanced build stays off in a plain one. A cheap
/// field gate runs before the expensive key build: party_content_key
/// deep-clones the party list and scans every entity per member, so it stays
/// out of the idle path; ingest_system (PreUpdate) sets `dirty` only when
/// fresh data lands, so with no new snapshot the cheap fields prove the whole
/// key would be unchanged. A fresh snapshot still pays for the full scan:
/// char_flags can move without touching any field the cheap gate reads (a
/// member toggling seeking-party). Titles + treasure flag share one merged
/// query: two separate `&mut Text` queries would conflict at runtime (B0001);
/// Bevy cannot prove the entities disjoint. Self prefers the session's own
/// char id over resolve_self's party.first() fallback: on a zone-in the group
/// list can land before our own entry, and pulling a stranger into window A as
/// "self" miscolours their row. Window show/hide is a client HUD, not XIUI:
/// missing party data keeps window A up; retail hides the frame only while a
/// map-server transition is in flight (Stage::Zoning), and its first draw
/// after load is the self row with name + 0/0 until group data lands. Rows
/// rebuild per window by clear-and-respawn (row counts are tiny); window A
/// with no group data yet shows a synthetic self row, name + 0/0, instead of
/// hiding, and min_rows keeps dimmed placeholder rows under the live members.
/// The Solo frame's pending-invitation icon.
#[derive(Component)]
pub struct PartyInviteIcon;

/// The marker left of a reference row's name while that member is the main
/// target: one `anc_l` arrow cell, unrotated at half size (reference draw
/// logs, artifacts/kuluu-5gx-20261101 drawlog/self-draws.txt).
#[derive(Component)]
pub struct PartyRowPointer(pub u32);

const ROW_POINTER_TEXTURE: &str = "anc     anc";
/// The `anc     anc_l   ` frame cells in animation order, 32x20 texels each.
const ROW_POINTER_CELLS: [[u16; 2]; 6] = [[0, 1], [0, 22], [0, 43], [32, 1], [32, 22], [32, 43]];
const ROW_POINTER_CELL: [u16; 2] = [32, 20];
const ROW_POINTER_SIZE: Vec2 = Vec2::new(16.0, 10.0);
/// From the name line's left and top: the arrow's tip ends 4 px left of the
/// first glyph's ink and its top sits 4 px below the glyph tops, measured
/// against the reference at 1280x720.
const ROW_POINTER_AT: Vec2 = Vec2::new(-17.0, 6.0);
/// The `anc_l` components' DAT vertex colour.
const ROW_POINTER_VERTEX: u8 = 0x7f;

/// Shows the row marker on the main target's row and steps it through the
/// `anc_l` cycle. While the Party menu's member picker is open, the marker
/// shows the picker's row instead. Without the UI DATs it stays hidden.
pub fn update_party_row_pointer_system(
    target: Res<Target>,
    mode: Option<Res<crate::InputMode>>,
    time: Res<Time>,
    mut atlas: ResMut<UiElementAtlas>,
    dat_root: Res<UiElementDatRoot>,
    mut images: ResMut<Assets<Image>>,
    mut pointers: Query<(&PartyRowPointer, &mut ImageNode, &mut Visibility)>,
) {
    if pointers.is_empty() {
        return;
    }
    let step = (time.elapsed_secs() / crate::hud::list_view::POINTER_FRAME_SECS) as usize
        % ROW_POINTER_CELLS.len();
    let [x, y] = ROW_POINTER_CELLS[step];
    let [w, h] = ROW_POINTER_CELL;
    let alpha = crate::nameplate_color::quad_color([ROW_POINTER_VERTEX; 4]).alpha();
    let frame = atlas.ensure_texture_region(
        ROW_POINTER_TEXTURE,
        [x, y, w, h],
        alpha,
        &dat_root,
        &mut images,
    );
    let marked = match mode.as_deref() {
        Some(crate::InputMode::Menu(stack)) if stack.party_pick.is_some() => {
            stack.party_pick.as_ref().and_then(|pick| pick.member())
        }
        _ => target.id,
    };
    for (pointer, mut image, mut visibility) in &mut pointers {
        let shown = frame.is_some() && marked == Some(pointer.0);
        let want = if shown {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *visibility != want {
            *visibility = want;
        }
        if let Some(frame) = frame.as_ref().filter(|_| shown) {
            if image.image != *frame {
                image.image = frame.clone();
            }
        }
    }
}

/// Shows the invitation icon while `party_invite` is set. The session clears
/// it when /join or /decline is sent, when a roster includes self, and on zone
/// change or disconnect. Without the UI DATs the icon stays hidden.
pub fn update_party_invite_icon_system(
    mut commands: Commands,
    state: Res<SceneState>,
    mut atlas: ResMut<UiElementAtlas>,
    dat_root: Res<UiElementDatRoot>,
    mut images: ResMut<Assets<Image>>,
    mut icons: Query<(Entity, &mut Node, Has<ImageNode>), With<PartyInviteIcon>>,
) {
    let pending = state.snapshot.party_invite.is_some();
    for (entity, mut node, mut loaded) in &mut icons {
        if pending && !loaded {
            if let Some(quad) = atlas
                .ensure_element(
                    INVITE_ICON_GROUP,
                    INVITE_ICON_ELEMENT,
                    &dat_root,
                    &mut images,
                )
                .and_then(|quads| quads.into_iter().next())
            {
                commands.entity(entity).insert(ImageNode {
                    color: quad.color,
                    ..ImageNode::new(quad.image)
                });
                loaded = true;
            }
        }
        let display = if pending && loaded {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
}

pub fn update_party_frame_system(
    mut commands: Commands,
    state: Res<SceneState>,
    target: Res<Target>,
    graphics: Res<crate::graphics_settings::GraphicsSettings>,
    settings: Res<PartyFrameSettings>,
    colors: Res<NameColorTable>,
    zone_names: Option<Res<crate::hud::zone_flash::ZoneNameResolver>>,
    short_names: Option<Res<ZoneShortNames>>,
    mut root_q: Query<(&PartyFrameRoot, &mut Node), Without<PartyRowsHost>>,
    mut title_q: Query<(&mut Text, &PartyTitle)>,
    mut marker_q: Query<&mut Node, (With<PartyTreasureFlag>, Without<PartyFrameRoot>)>,
    host_q: Query<(Entity, &PartyRowsHost, Option<&Children>)>,
    mut last_key: Local<Option<PartyContentKey>>,
) {
    let snap = &state.snapshot;
    #[cfg(feature = "enhanced-job-display")]
    let job_on = graphics.job_display;
    #[cfg(not(feature = "enhanced-job-display"))]
    let job_on: bool = {
        let _ = &graphics;
        false
    };
    if !target.is_changed() && !settings.is_changed() {
        if let Some(last) = last_key.as_ref() {
            let cheap_equal = snap.zone_id == last.zone_id
                && snap.stage == last.stage
                && snap.zone_generation == last.zone_generation
                && colors.generation() == last.name_color_generation
                && short_names.as_ref().map_or(0, |t| t.generation) == last.zone_short_generation
                && (!snap.treasure_pool.is_empty()) == last.treasure_nonempty
                && snap.party == last.party
                && snap.char_name.as_deref() == last.char_name.as_deref()
                && snap.self_char_id == last.self_char_id
                && job_on == last.job_display;
            if cheap_equal && !state.dirty {
                return;
            }
        }
    }
    let short_generation = short_names.as_ref().map_or(0, |t| t.generation);
    let key = party_content_key(snap, colors.generation(), short_generation, job_on);
    if !target.is_changed() && !settings.is_changed() && Some(&key) == last_key.as_ref() {
        return;
    }
    *last_key = Some(key);

    let self_member = crate::snapshot::resolve_self(&snap.party, snap.self_char_id);
    let self_id = snap.self_char_id.or(self_member.map(|m| m.id));
    let self_pos = snap.self_pos.pos;

    let windows = party_windows(&snap.party, self_id);

    let solo = windows[0].len() <= 1;
    let self_in_party = self_member
        .map(|m| m.party_no != ffxi_proto::decode::NO_PARTY)
        .unwrap_or(false);

    let zoning = snap.stage == kuluu_snapshot::Stage::Zoning;
    for (root, mut node) in root_q.iter_mut() {
        let show = if zoning {
            false
        } else if root.party_no == 0 {
            settings.show_when_solo
        } else {
            !windows[root.party_no as usize].is_empty()
        };
        node.display = if show { Display::Flex } else { Display::None };
        let padding = window_padding(layout_for(root.party_no, &settings));
        if node.padding != padding {
            node.padding = padding;
        }
    }

    for (mut text, title) in title_q.iter_mut() {
        let want = match title.party_no {
            0 => {
                if self_in_party
                    && (!solo || self_member.is_some_and(|member| member.is_party_leader))
                {
                    "Party"
                } else {
                    "Solo"
                }
            }
            1 => "Party B",
            2 => "Party C",
            _ => "",
        };
        if **text != want {
            **text = want.to_string();
        }
    }
    for mut node in &mut marker_q {
        super::pool_marker::set_pool_marker(&mut node, !snap.treasure_pool.is_empty());
    }

    for (host_entity, host, children) in host_q.iter() {
        if let Some(children) = children {
            for c in children.iter() {
                commands.entity(c).despawn();
            }
        }
        let layout = layout_for(host.party_no, &settings);

        let synthetic_self;
        let members: Vec<&kuluu_snapshot::PartyMember> =
            if host.party_no == 0 && windows[0].is_empty() {
                synthetic_self = kuluu_snapshot::PartyMember {
                    id: snap.self_char_id.unwrap_or(0),
                    act_index: 0,
                    name: snap.char_name.clone(),
                    hp: 0,
                    mp: 0,
                    tp: 0,
                    hp_pct: 0,
                    mp_pct: 0,
                    zone_no: snap.zone_id.unwrap_or(0),
                    main_job: 0,
                    main_job_lv: 0,
                    sub_job: 0,
                    sub_job_lv: 0,
                    is_party_leader: false,
                    is_alliance_leader: false,
                    party_no: ffxi_proto::decode::NO_PARTY,
                    in_mog_house: false,
                };
                vec![&synthetic_self]
            } else {
                windows[host.party_no as usize].clone()
            };

        let total_rows = members.len().max(settings.min_rows as usize);
        commands.entity(host_entity).with_children(|host_cb| {
            for slot in 0..total_rows {
                match members.get(slot) {
                    Some(m) => {
                        spawn_member_row(
                            host_cb,
                            m,
                            layout,
                            &settings,
                            &colors,
                            zone_names.as_deref(),
                            short_names.as_deref(),
                            self_id,
                            target.id,
                            snap,
                            self_pos,
                            job_on,
                        );
                    }
                    None => spawn_placeholder_row(host_cb, layout, &settings),
                }
            }
        });
    }
}

/// Everything that affects row/title rendering, cheaply comparable. Position
/// data is deliberately excluded: distance readouts are updated in place by
/// update_party_dist_text_system, so movement does not trigger a rebuild.
/// Zone + stage are included: a zone-in forces the first default draw even
/// when the party list matches the last zone's (or is empty), and
/// Zoning<->InZone flips re-run the show/hide logic.
#[derive(Debug, Clone, PartialEq)]
pub struct PartyContentKey {
    self_char_id: Option<u32>,
    party: Vec<kuluu_snapshot::PartyMember>,
    char_name: Option<String>,
    flags: Vec<(u32, kuluu_snapshot::CharFlags)>,
    treasure_nonempty: bool,
    zone_id: Option<u16>,
    stage: kuluu_snapshot::Stage,
    /// Monotonically increasing counter from the session, bumped on every zone
    /// change: after a zone transition the key differs even when the actual
    /// party data is byte-identical, forcing the UI to rebuild.
    zone_generation: u64,
    /// NameColorTable content version (0 until the retail table loads). The
    /// table can land after the first draw and its colours feed every row's
    /// name tint — without it in the key, late-loaded colours would sit stale
    /// until some unrelated field happened to change.
    name_color_generation: u64,
    zone_short_generation: u64,
    /// Retail+ gate (GraphicsSettings.job_display): toggling it must rebuild
    /// the L1 rows with/without the job-icon column even when nothing else in
    /// the snapshot changed.
    job_display: bool,
}

fn party_content_key(
    snap: &kuluu_snapshot::SceneSnapshot,
    name_color_generation: u64,
    zone_short_generation: u64,
    job_display: bool,
) -> PartyContentKey {
    let mut flags = snap
        .party
        .iter()
        .filter_map(|m| {
            snap.entities
                .iter()
                .find(|e| e.id == m.id)
                .map(|e| (m.id, e.char_flags))
        })
        .collect::<Vec<_>>();
    flags.sort_by_key(|(id, _)| *id);
    PartyContentKey {
        self_char_id: snap.self_char_id,
        party: snap.party.clone(),
        char_name: snap.char_name.clone(),
        flags,
        treasure_nonempty: !snap.treasure_pool.is_empty(),
        zone_id: snap.zone_id,
        stage: snap.stage,
        zone_generation: snap.zone_generation,
        name_color_generation,
        zone_short_generation,
        job_display,
    }
}

fn dist_str(a: kuluu_snapshot::Vec3, b: kuluu_snapshot::Vec3) -> String {
    let dx = a.x - b.x;
    let dy = a.y - b.y;
    let dz = a.z - b.z;
    format!("{:.1}", (dx * dx + dy * dy + dz * dz).sqrt())
}

fn target_dist_text(
    target_id: Option<u32>,
    snap: &kuluu_snapshot::SceneSnapshot,
    self_pos: kuluu_snapshot::Vec3,
) -> String {
    let Some(tid) = target_id else {
        return String::new();
    };
    let Some(ent) = snap.entities.iter().find(|e| e.id == tid) else {
        return String::new();
    };
    format!("d={}y", dist_str(self_pos, ent.pos))
}

/// Keeps distance readouts fresh between row rebuilds (in place, no churn):
/// per-member distances on L1 name lines + target distance on the Party A
/// title line. Runs every frame; writes only when a string actually changes.
/// Registered in its own add_systems call: the main HUD tuple above it is
/// already at Bevy's 20-element limit, and it must follow the row rebuild so
/// freshly spawned distance texts get their value same-frame.
pub fn update_party_dist_text_system(
    state: Res<SceneState>,
    target: Res<Target>,
    settings: Res<PartyFrameSettings>,
    mut q: Query<(&mut Text, Option<&MemberDistText>, Option<&PartyTargetDist>)>,
) {
    let snap = &state.snapshot;
    let self_pos = snap.self_pos.pos;
    for (mut text, member, target_dist) in q.iter_mut() {
        let want = if let Some(member) = member {
            snap.entities
                .iter()
                .find(|e| e.id == member.0)
                .map(|e| dist_str(self_pos, e.pos))
                .unwrap_or_default()
        } else if target_dist.is_some() {
            if settings.show_target_distance {
                target_dist_text(target.id, snap, self_pos)
            } else {
                String::new()
            }
        } else {
            continue;
        };
        if **text != want {
            **text = want;
        }
    }
}

/// The TP numeral's colour. The face at 1000 TP and above is unobserved, so
/// it keeps the earlier full-TP colour.
fn tp_numeral_color(tp: u32) -> Color {
    if tp >= 1000 {
        TP_FULL
    } else {
        TP_BELOW_FULL
    }
}

/// Builds one member row's data. Self's PartyMember.name is often None (the
/// party packet does not carry the own name); fall back to the snapshot
/// char_name, and vice versa. The name colour comes from
/// [`member_name_color`]. Member distance to
/// self appears on L1 name lines; self gets none, its distance to itself is
/// 0.0 (the "weird 0.0" behind the frame). The activity marker comes from
/// entity flags; only members present as visible entities carry one
/// (out-of-zone rows have no Entity).
fn spawn_member_row(
    parent: &mut ChildSpawnerCommands,
    m: &kuluu_snapshot::PartyMember,
    layout: RowLayout,
    s: &PartyFrameSettings,
    colors: &NameColorTable,
    zone_names: Option<&crate::hud::zone_flash::ZoneNameResolver>,
    short_names: Option<&ZoneShortNames>,
    self_id: Option<u32>,
    target_id: Option<u32>,
    snap: &kuluu_snapshot::SceneSnapshot,
    self_pos: kuluu_snapshot::Vec3,
    job_display: bool,
) {
    let out_of_zone = member_out_of_zone(m, snap);
    let is_target = target_id == Some(m.id);

    let name = if Some(m.id) == self_id {
        snap.char_name
            .clone()
            .filter(|s| !s.is_empty())
            .or_else(|| m.name.clone())
            .unwrap_or_default()
    } else {
        m.name.clone().unwrap_or_default()
    };
    let zone_label = out_of_zone.then(|| {
        short_names
            .and_then(|t| t.get(m.zone_no))
            .map(str::to_string)
            .unwrap_or_else(|| short_zone(m.zone_no, zone_names))
    });
    let name_label = match &zone_label {
        Some(zone) => format!("{name} ({zone})"),
        None => name.clone(),
    };

    let is_self = Some(m.id) == self_id;
    let name_color = member_name_color(colors, out_of_zone);

    let member_dist: Option<String> = if s.show_member_distance && !out_of_zone && !is_self {
        snap.entities
            .iter()
            .find(|e| e.id == m.id)
            .map(|e| dist_str(self_pos, e.pos))
    } else {
        None
    };

    let flag = snap
        .entities
        .iter()
        .find(|e| e.id == m.id)
        .and_then(|e| activity_marker(&e.char_flags));

    match layout {
        // The reference puts the zone on its own line instead of the bars.
        RowLayout::Reference => {
            spawn_row_ref(parent, m, s, name, name_color, zone_label, is_target)
        }
        RowLayout::L1 => spawn_row_l1(
            parent,
            m,
            s,
            name_label,
            name_color,
            member_dist,
            flag,
            out_of_zone,
            is_target,
            job_display,
        ),
        RowLayout::L2 => spawn_row_l2(
            parent,
            m,
            s,
            name_label,
            name_color,
            flag,
            out_of_zone,
            is_target,
        ),
    }
}

/// Every in-zone row draws its name in the `ncol` PC white, self and others
/// alike; an out-of-zone row dims it. The reference party list does not use
/// the cyan party nameplate row (parity-survey-61fc g2 pt1, oz2).
fn member_name_color(colors: &NameColorTable, out_of_zone: bool) -> Color {
    if out_of_zone {
        theme::MUTED
    } else {
        colors.color(ncol::PC)
    }
}

/// The yellow disc on the party leader's row.
#[derive(Component)]
pub struct PartyLeaderMark;

#[derive(Component)]
pub(super) struct PartyMemberName;

/// Text roles in the reference row, for layout checks and captures.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefRowText {
    Name,
    Hp,
    Mp,
    Tp,
    /// "(NSandOria)" under an out-of-zone member's name.
    Zone,
}

/// Retail zone short names (DAT file id 66), by zone id. Empty until the DAT
/// root lands; rows then fall back to a name-derived abbreviation.
#[derive(Resource, Default)]
pub struct ZoneShortNames {
    names: Vec<String>,
    generation: u64,
}

impl ZoneShortNames {
    fn get(&self, zone_no: u16) -> Option<&str> {
        self.names
            .get(zone_no as usize)
            .map(String::as_str)
            .filter(|n| !n.is_empty())
    }
}

pub fn load_zone_short_names_system(
    mut table: ResMut<ZoneShortNames>,
    dat_root: Res<crate::ui_element_atlas::UiElementDatRoot>,
    mut tried: Local<bool>,
) {
    if *tried {
        return;
    }
    let Some(root) = dat_root.0.as_ref() else {
        return;
    };
    *tried = true;
    use ffxi_dat::zone_short_names::{parse_zone_short_names, ZONE_SHORT_NAMES_FILE_ID};
    let names = root
        .resolve(ZONE_SHORT_NAMES_FILE_ID)
        .ok()
        .and_then(|loc| std::fs::read(loc.path_under(root)).ok())
        .and_then(|bytes| parse_zone_short_names(&bytes));
    match names {
        Some(names) => {
            info!(zones = names.len(), "loaded retail zone short names");
            table.names = names;
            table.generation += 1;
        }
        None => warn!("zone short-name table unavailable; party rows abbreviate zone names"),
    }
}

/// A name that fits `max_chars` shows whole. A longer one is cut to the
/// smaller of that room and [`REF_SHORT_NAME_CELLS`]; the ellipsis takes one
/// monospaced cell.
fn reference_name(name: &str, max_chars: usize) -> String {
    if name.chars().count() <= max_chars {
        name.to_string()
    } else {
        let cells = max_chars.min(REF_SHORT_NAME_CELLS);
        let head: String = name.chars().take(cells.saturating_sub(1)).collect();
        format!("{head}…")
    }
}

/// Characters of name that fit beside the HP value on the reference name
/// line, so the two never touch (kuluu-next-q7y.2). The HUD font is
/// monospaced.
fn reference_name_budget(value: &str, scale: f32) -> usize {
    let advance = |size: f32| size * scale * style::MONO_ADVANCE_EM;
    let content = style::space::PANEL_WIDTH.pt() - 2.0 - 2.0 * REF_PAD_X;
    let value_w = value.chars().count() as f32 * advance(style::text_size::VALUE.pt());
    let room = content - REF_MP_COLUMN * scale - value_w - REF_NAME_VALUE_GAP_PX;
    (room / advance(style::text_size::NAME.pt()))
        .floor()
        .max(4.0) as usize
}

/// Primary reference row: name and HP above the HP bar, then MP beside its gauge.
/// MP stays visible; the native TP setting adds a separate numeral left of its gauge.
fn spawn_row_ref(
    parent: &mut ChildSpawnerCommands,
    m: &kuluu_snapshot::PartyMember,
    s: &PartyFrameSettings,
    name_label: String,
    name_color: Color,
    zone_label: Option<String>,
    is_target: bool,
) {
    let sc = s.scale;
    let out_of_zone = zone_label.is_some();
    let mut row = parent.spawn((
        Node {
            position_type: PositionType::Relative,
            width: Val::Percent(100.0),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::FlexEnd,
            row_gap: Val::Px(REF_BAR_GAP * sc),
            ..default()
        },
        PartyRowTarget(m.id),
        Hovered::default(),
    ));
    row.with_children(super::treasure_roll::spawn_roll_slot);
    if s.selection_box && is_target {
        row.insert(BackgroundColor(TARGET_BG));
    }
    row.with_children(|row| {
        // The name line draws over the HP bar it overlaps, as on the reference.
        row.spawn((
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::FlexEnd,
                margin: UiRect::bottom(Val::Px(-REF_NAME_BAR_TOUCH_PX * sc)),
                ..default()
            },
            ZIndex(1),
        ))
        .with_children(|line| {
            line.spawn((
                PartyRowPointer(m.id),
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(ROW_POINTER_AT.x * sc),
                    top: Val::Px(ROW_POINTER_AT.y * sc),
                    width: Val::Px(ROW_POINTER_SIZE.x * sc),
                    height: Val::Px(ROW_POINTER_SIZE.y * sc),
                    ..default()
                },
                ImageNode::default(),
                Visibility::Hidden,
            ));
            let value = if out_of_zone {
                String::new()
            } else {
                hp_value_text(m, s.hp_display_mode)
            };
            style::spawn_outlined(
                line,
                Node {
                    flex_shrink: 1.0,
                    ..default()
                },
                RefRowText::Name,
                // An absent member keeps the in-zone name budget, as on the
                // reference, so its row truncates like the others.
                &reference_name(
                    &name_label,
                    reference_name_budget(&hp_value_text(m, s.hp_display_mode), sc),
                ),
                style::text_size::NAME.pt() * sc,
                name_color,
            );
            line.spawn(Node {
                flex_grow: 1.0,
                ..default()
            });
            if !out_of_zone {
                style::spawn_outlined(
                    line,
                    Node {
                        margin: UiRect {
                            right: Val::Px(REF_MP_COLUMN * sc),
                            bottom: Val::Px(-REF_VALUE_DROP_PX * sc),
                            ..default()
                        },
                        ..default()
                    },
                    RefRowText::Hp,
                    &value,
                    style::text_size::VALUE.pt() * sc,
                    if s.hp_ramp_colors {
                        Color::WHITE
                    } else {
                        style::bar::hp_value_color(m.hp_pct)
                    },
                );
            }
        });
        // An out-of-zone member shows its zone, right-aligned, instead of
        // bars and values (kuluu-next-5te, party-layout-20261029 r-02).
        if let Some(zone) = zone_label {
            style::spawn_outlined(
                row,
                Node::default(),
                RefRowText::Zone,
                &format!("({zone})"),
                style::text_size::NAME.pt() * sc,
                theme::TEXT,
            );
            return;
        }
        let paint = |ramp: Color| {
            if s.hp_ramp_colors {
                GaugePaint::Flat {
                    fill: ramp,
                    track: theme::CELL_BG,
                }
            } else {
                GaugePaint::Reference
            }
        };
        // The HP line: the leader mark in the start slot, the gauge at the end.
        row.spawn(Node {
            width: Val::Percent(100.0),
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceBetween,
            ..default()
        })
        .with_children(|line| {
            let mut mark = line.spawn(Node::default());
            if m.is_party_leader {
                mark.insert((PartyLeaderMark, dot_node(LEADER_DOT)));
            }
            Gauge::new(GaugeKind::Hp, sc, m.hp_pct as f32)
                .paint(paint(hp_ramp(m.hp_pct)))
                .margin(UiRect::right(Val::Px(REF_HP_GAUGE_RIGHT_PX * sc)))
                .spawn(line);
        });
        Gauge::new(GaugeKind::Mp, sc, m.mp_pct as f32)
            .paint(paint(GaugeKind::Mp.art().flat_fill))
            .margin(UiRect::px(
                0.0,
                REF_MP_GAUGE_RIGHT_PX * sc,
                REF_MP_GAUGE_DROP_PX * sc,
                0.0,
            ))
            .spawn(row);
        // Absolute numerals cannot move the gauge when their width or visibility changes.
        // The MP numeral ends where the HP gauge ends and overlaps the MP gauge.
        style::spawn_outlined(
            row,
            Node {
                position_type: PositionType::Absolute,
                right: Val::Px(REF_HP_GAUGE_RIGHT_PX * sc),
                bottom: Val::Px(-REF_MP_DROP_PX * sc),
                ..default()
            },
            RefRowText::Mp,
            &m.mp.to_string(),
            style::text_size::VALUE.pt() * sc,
            theme::TEXT,
        );
        if s.show_tp {
            style::spawn_outlined(
                row,
                Node {
                    position_type: PositionType::Absolute,
                    right: Val::Px(REF_TP_RIGHT_PX * sc),
                    bottom: Val::Px(-REF_MP_DROP_PX * sc),
                    ..default()
                },
                RefRowText::Tp,
                &m.tp.to_string(),
                style::text_size::VALUE.pt() * sc,
                tp_numeral_color(m.tp),
            );
        }
    });
}

/// L1 compact vertical (Party A): [icon slot | HP bar / MP bar], with the
/// name line overlaid on the HP bar's top edge and distance right-aligned.
/// Retail+ gate: with the job column off the row is just the bars, no icon
/// slot, no gap (retail's party frame has no jobs). The row root is relative
/// so the absolute name line anchors to it; uniform padding on every row, the
/// selection box toggles colors, not geometry. The job icon slot is
/// placeholder text until icon textures land, with no background box: the
/// filled rectangle read as a leftover artifact. The bars column puts HP on
/// top, MP right-aligned under it (display.lua L1); [TP value] [MP bar] share
/// one line under the HP bar's right edge, TP a bare number (gold at 1000).
/// The name line straddles the HP bar's top edge: [leader dot(s)] [name]
/// ......... [distance].
fn spawn_row_l1(
    parent: &mut ChildSpawnerCommands,
    m: &kuluu_snapshot::PartyMember,
    s: &PartyFrameSettings,
    name_label: String,
    name_color: Color,
    member_dist: Option<String>,
    flag: Option<(&'static str, Color)>,
    out_of_zone: bool,
    is_target: bool,
    job_display: bool,
) {
    let sc = s.scale;
    let hp_w = L1_HP_BASE_W * BASE_MULT * L1_HP_W_MULT * sc;
    let mp_w = L1_MP_BASE_W * BASE_MULT * L1_HP_W_MULT * L1_MP_EXTRA_W_MULT * sc;
    let bar_h = L1_BAR_H * sc;
    let icon_size = if job_display { L1_ICON_SIZE * sc } else { 0.0 };
    let inset = if job_display { L1_BAR_INSET * sc } else { 0.0 };
    let entry_h = bar_h + 1.0 + bar_h;
    let name_px = NAME_PX * sc.max(0.75);
    let name_top = -name_px * L1_NAME_LINE_RISE_EM;
    // The name line rises above the row border by this much; the margin keeps
    // it clear of the row or title above.
    let name_rise = (-(L1_ROW_BORDER_PX + name_top)).max(0.0);

    let mut row = parent.spawn((
        Node {
            position_type: PositionType::Relative,
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: Val::Px(inset),
            // The row spans the panel: the name line starts at its left edge
            // and the bars sit at its right edge, as on the reference.
            width: Val::Percent(100.0),
            min_width: Val::Px(icon_size + inset + hp_w),
            justify_content: JustifyContent::FlexEnd,
            height: Val::Px(entry_h),
            margin: UiRect::top(Val::Px(name_rise)),
            padding: UiRect::all(Val::Px(2.0)),
            border: UiRect::all(Val::Px(L1_ROW_BORDER_PX)),
            ..default()
        },
        PartyRowTarget(m.id),
        Hovered::default(),
    ));
    row.with_children(super::treasure_roll::spawn_roll_slot);
    if s.selection_box && is_target {
        row.insert((BackgroundColor(TARGET_BG), BorderColor::all(TARGET_BORDER)));
    } else if s.alternating_bands && m.act_index % 2 == 1 {
        row.insert(BackgroundColor(BAND_COLOR));
    }

    row.with_children(|row| {
        if job_display {
            row.spawn((Node {
                width: Val::Px(icon_size),
                height: Val::Px(entry_h),
                flex_shrink: 0.0,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },))
                .with_children(|icon| {
                    icon.spawn((
                        Text::new(job_abbrev(m.main_job)),
                        style::text_font(JOB_PX * sc.max(0.75)),
                        TextColor(theme::MUTED),
                    ));
                });
        }

        row.spawn((Node {
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(1.0),
            ..default()
        },))
            .with_children(|bars| {
                bars.spawn(bar_track(hp_w, bar_h)).with_children(|hp| {
                    fill_or_block(
                        hp,
                        out_of_zone,
                        m.hp_pct as f32,
                        hp_ramp(m.hp_pct),
                        &hp_value_text(m, s.hp_display_mode),
                        NAME_PX * sc.max(0.75),
                    );
                });

                let show_mp = s.always_show_mp_bar || m.mp > 0;
                if show_mp || s.show_tp {
                    bars.spawn(Node {
                        position_type: PositionType::Relative,
                        width: Val::Px(hp_w),
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::FlexEnd,
                        column_gap: Val::Px(4.0),
                        ..default()
                    })
                    .with_children(|line| {
                        if s.show_tp {
                            line.spawn((
                                Text::new(format!("{}", m.tp)),
                                style::text_font(JOB_PX * sc.max(0.75)),
                                TextColor(tp_numeral_color(m.tp)),
                                style::text_outline(),
                            ));
                        }
                        if show_mp {
                            line.spawn(bar_track(mp_w, bar_h)).with_children(|mp| {
                                fill_or_block(
                                    mp,
                                    out_of_zone,
                                    m.mp_pct as f32,
                                    MP_COLOR,
                                    &format!("{}", m.mp),
                                    JOB_PX * sc.max(0.75),
                                );
                            });
                        }
                    });
                }
            });

        row.spawn((Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            right: Val::Px(0.0),
            top: Val::Px(name_top),
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: Val::Px(4.0),
            overflow: Overflow::clip_x(),
            ..default()
        },))
            .with_children(|line| {
                if m.is_alliance_leader {
                    line.spawn(dot_node(LEADER_DOT));
                    line.spawn(dot_node(LEADER_DOT));
                } else if m.is_party_leader {
                    line.spawn((PartyLeaderMark, dot_node(LEADER_DOT)));
                }
                line.spawn((
                    PartyMemberName,
                    Text::new(name_label),
                    style::text_font(name_px),
                    TextColor(name_color),
                    style::text_outline(),
                    TextLayout::no_wrap(),
                ));
                if let Some((label, color)) = flag {
                    line.spawn((
                        Text::new(label.to_string()),
                        style::text_font(JOB_PX * s.scale.max(0.75)),
                        TextColor(color),
                    ));
                }
                if let Some(d) = member_dist {
                    line.spawn((Node {
                        flex_grow: 1.0,
                        ..default()
                    },));
                    line.spawn((
                        MemberDistText(m.id),
                        Text::new(d),
                        style::text_font(JOB_PX * s.scale.max(0.75)),
                        TextColor(theme::MUTED),
                    ));
                }
            });
    });
}

/// L2 super compact (Alliance B/C): text row [name … HP value] dipping into
/// the HP bar top; bars right-aligned in an entry box wider than they are.
/// The text row is [leader dot(s)] [name] ......... [HP value], dipping into
/// the HP bar top by `overlap` px (the bar starts at hp_top). The HP bar is
/// right-aligned in the entry box; the MP bar sits below it, shifted up so
/// the HP bar covers its top sliver. The TP value is text only in L2.
fn spawn_row_l2(
    parent: &mut ChildSpawnerCommands,
    m: &kuluu_snapshot::PartyMember,
    s: &PartyFrameSettings,
    name_label: String,
    name_color: Color,
    flag: Option<(&'static str, Color)>,
    out_of_zone: bool,
    is_target: bool,
) {
    let sc = s.scale;
    let hp_w = L2_HP_BASE_W * BASE_MULT * sc;
    let mp_w = L2_MP_BASE_W * BASE_MULT * sc;
    let bar_h = L2_BAR_H * sc;
    let entry_w = (L2_ENTRY_W * BASE_MULT).max(hp_w) * 1.0;
    let name_row_h = NAME_PX + 2.0;
    let overlap = L2_NAME_BAR_OVERLAP * sc;
    let mp_overlap = L2_MP_OVERLAP * sc;
    let hp_top = name_row_h - overlap;
    let entry_h = (name_row_h - overlap) + bar_h + bar_h - mp_overlap;

    let mut row = parent.spawn((
        Node {
            position_type: PositionType::Relative,
            width: Val::Px(entry_w),
            height: Val::Px(entry_h),
            padding: UiRect::all(Val::Px(1.0)),
            border: UiRect::all(Val::Px(1.0)),
            ..default()
        },
        PartyRowTarget(m.id),
        Hovered::default(),
    ));
    row.with_children(super::treasure_roll::spawn_roll_slot);
    if s.selection_box && is_target {
        row.insert((BackgroundColor(TARGET_BG), BorderColor::all(TARGET_BORDER)));
    } else if s.alternating_bands && m.act_index % 2 == 1 {
        row.insert(BackgroundColor(BAND_COLOR));
    }

    row.with_children(|row| {
        row.spawn((Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            right: Val::Px(0.0),
            top: Val::Px(0.0),
            height: Val::Px(name_row_h),
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: Val::Px(3.0),
            padding: UiRect {
                left: Val::Px(4.0),
                ..default()
            },
            ..default()
        },))
            .with_children(|line| {
                if m.is_alliance_leader {
                    line.spawn(dot_node(LEADER_DOT));
                    line.spawn(dot_node(LEADER_DOT));
                } else if m.is_party_leader {
                    line.spawn((PartyLeaderMark, dot_node(LEADER_DOT)));
                }
                line.spawn((
                    PartyMemberName,
                    Text::new(name_label),
                    style::text_font(NAME_PX * sc.max(0.75)),
                    TextColor(name_color),
                    style::text_outline(),
                    TextLayout::no_wrap(),
                ));
                if let Some((label, color)) = flag {
                    line.spawn((
                        Text::new(label.to_string()),
                        style::text_font(JOB_PX * sc.max(0.75)),
                        TextColor(color),
                    ));
                }
                line.spawn(Node {
                    flex_grow: 1.0,
                    ..default()
                });
                if !out_of_zone {
                    line.spawn((
                        Text::new(hp_value_text(m, s.hp_display_mode)),
                        style::text_font(JOB_PX * sc.max(0.75)),
                        TextColor(Color::WHITE),
                        style::text_outline(),
                    ));
                }
            });

        row.spawn(Node {
            position_type: PositionType::Absolute,
            left: Val::Px(entry_w - hp_w),
            top: Val::Px(hp_top),
            ..bar_track(hp_w, bar_h)
        })
        .with_children(|hp| {
            fill_or_block(hp, out_of_zone, m.hp_pct as f32, hp_ramp(m.hp_pct), "", 0.0);
        });

        let show_mp = s.always_show_mp_bar || m.mp > 0;
        if show_mp {
            row.spawn(Node {
                position_type: PositionType::Absolute,
                left: Val::Px(entry_w - mp_w),
                top: Val::Px(hp_top + bar_h - mp_overlap),
                ..bar_track(mp_w, bar_h)
            })
            .with_children(|mp| {
                fill_or_block(
                    mp,
                    out_of_zone,
                    m.mp_pct as f32,
                    MP_COLOR,
                    &format!("{}", m.mp),
                    JOB_PX * sc.max(0.75),
                );
            });
        }

        if s.show_tp {
            row.spawn((
                Text::new(format!("TP {}", m.tp)),
                style::text_font(JOB_PX * 0.9 * sc.max(0.75)),
                TextColor(tp_numeral_color(m.tp)),
                style::text_outline(),
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(4.0),
                    top: Val::Px(hp_top + bar_h - mp_overlap + bar_h * 0.25),
                    ..default()
                },
            ));
        }
    });
}

/// Dimmed empty row (min_rows floor). An empty track (no fill) reads as a
/// dimmed empty slot; Bevy's Node has no per-node opacity in 0.19, so the
/// dimming is the track's own colors, not an overlay.
fn spawn_placeholder_row(
    parent: &mut ChildSpawnerCommands,
    layout: RowLayout,
    s: &PartyFrameSettings,
) {
    let sc = s.scale;
    if layout == RowLayout::Reference {
        parent
            .spawn(Node {
                width: Val::Percent(100.0),
                justify_content: JustifyContent::FlexEnd,
                padding: UiRect::right(Val::Px(REF_HP_GAUGE_RIGHT_PX * sc)),
                ..default()
            })
            .with_children(|row| {
                let art = GaugeKind::Hp.art();
                row.spawn(bar_track(art.width.pt() * sc, art.rows as f32 * sc));
            });
        return;
    }
    let is_l1 = layout == RowLayout::L1;
    let hp_w = if is_l1 {
        L1_HP_BASE_W * BASE_MULT * L1_HP_W_MULT * sc
    } else {
        L2_HP_BASE_W * BASE_MULT * sc
    };
    let bar_h = (if is_l1 { L1_BAR_H } else { L2_BAR_H }) * sc;
    parent
        .spawn((Node {
            position_type: PositionType::Relative,
            width: Val::Px(if is_l1 {
                L1_ICON_SIZE * sc + L1_BAR_INSET * sc + hp_w
            } else {
                (L2_ENTRY_W * BASE_MULT).max(hp_w)
            }),
            height: Val::Px(bar_h),
            padding: UiRect::all(Val::Px(if is_l1 { 2.0 } else { 1.0 })),
            ..default()
        },))
        .with_children(|row| {
            row.spawn(bar_track(hp_w, bar_h));
        });
}

fn bar_track(w: f32, h: f32) -> Node {
    Node {
        position_type: PositionType::Relative,
        width: Val::Px(w),
        height: Val::Px(h),
        flex_shrink: 0.0,
        overflow: Overflow::clip(),
        ..default()
    }
}

/// Fills a bar track with the percent fill + right-aligned value text, or an
/// opaque black block when out of zone.
/// `value_font_px == 0`
/// suppresses the value text (L2 HP value lives in the text row instead).
fn fill_or_block(
    parent: &mut ChildSpawnerCommands,
    out_of_zone: bool,
    pct: f32,
    color: Color,
    value: &str,
    value_font_px: f32,
) {
    if out_of_zone {
        parent.spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                ..default()
            },
            BackgroundColor(OUT_OF_ZONE_BLOCK),
        ));
        return;
    }
    parent.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            top: Val::Px(0.0),
            bottom: Val::Px(0.0),
            width: Val::Percent(pct.clamp(0.0, 100.0)),
            ..default()
        },
        BackgroundColor(color),
    ));
    if value_font_px > 0.0 && !value.is_empty() {
        parent
            .spawn((Node {
                position_type: PositionType::Absolute,
                right: Val::Px(4.0),
                top: Val::Px(0.0),
                bottom: Val::Px(0.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },))
            .with_children(|v| {
                v.spawn((
                    Text::new(value.to_string()),
                    style::text_font(value_font_px),
                    TextColor(Color::WHITE),
                    style::text_outline(),
                ));
            });
    }
}

fn dot_node(color: Color) -> (Node, BackgroundColor) {
    (
        Node {
            width: Val::Px(5.0),
            height: Val::Px(5.0),
            border_radius: BorderRadius::MAX,
            flex_shrink: 0.0,
            ..default()
        },
        BackgroundColor(color),
    )
}

/// XIUI shortenZoneName over the resolved zone display name; falls back to a
/// stable "Z{id}" placeholder when no name is known. Word slicing is
/// char-based, not byte-sliced: a first word starting with a multi-byte char
/// (CJK/emoji zone names) would panic on a byte index that is not a char
/// boundary.
fn short_zone(zone_no: u16, resolver: Option<&crate::hud::zone_flash::ZoneNameResolver>) -> String {
    let Some(name) = resolver.and_then(|r| r.0(zone_no)) else {
        return format!("Z{zone_no}");
    };
    let cleaned: String = name.chars().filter(|c| *c != '\'').collect();
    let words: Vec<&str> = cleaned.split_whitespace().collect();
    match words.len() {
        0 => format!("Z{zone_no}"),
        1 => words[0].to_string(),
        _ if words.get(1) == Some(&"of") => words.last().copied().unwrap_or(words[0]).to_string(),
        2 => {
            let head: String = words[0].chars().take(2).collect();
            format!("{}{}", head, words[1])
        }
        _ => {
            let initials: String = words[..words.len() - 1]
                .iter()
                .filter_map(|w| w.chars().next())
                .collect();
            format!("{initials}{}", words.last().copied().unwrap_or(""))
        }
    }
}

/// Clicking a member row targets that entity — same path as world picking.
/// Settings rows carry no PartyRowTarget, so no filter is needed here.
pub fn party_row_click_system(
    q: Query<&PartyRowTarget>,
    mut target: ResMut<Target>,
    mut presses: MessageReader<PointerPress>,
    parents: Query<&ChildOf>,
) {
    let pressed_rows = super::primary_pressed_rows(&mut presses, &q, &parents);
    for row_target in pressed_rows {
        {
            target.id = Some(row_target.0);
        }
    }
}

/// Shows/hides the panel with the Debug menu flag and refreshes row labels
/// when settings change.
pub fn update_ui_settings_system(
    panels: Res<HudPanels>,
    settings: Res<PartyFrameSettings>,
    mut panel_q: Query<&mut Node, With<UiSettingsPanel>>,
    mut rows_q: Query<(&UiSettingsRow, &mut Text)>,
) {
    let Ok(mut node) = panel_q.single_mut() else {
        return;
    };
    let want = if panels.ui_settings {
        Display::Flex
    } else {
        Display::None
    };
    if node.display != want {
        node.display = want;
    }
    if settings.is_changed() || panels.ui_settings {
        for (row, mut text) in rows_q.iter_mut() {
            let label = setting_label(row.key, &settings);
            if **text != label {
                **text = label;
            }
        }
    }
}

/// Click a settings row: cycle/toggle the value.
pub fn ui_settings_click_system(
    q: Query<&UiSettingsRow>,
    mut settings: ResMut<PartyFrameSettings>,
    mut presses: MessageReader<PointerPress>,
    parents: Query<&ChildOf>,
) {
    let pressed_rows = super::primary_pressed_rows(&mut presses, &q, &parents);
    for row in pressed_rows {
        {
            cycle_setting(row.key, &mut settings);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::gauge::{GaugeFill, GaugeTrack};

    /// Gated on a retail install (self-skips): the marker shows on the main
    /// target's row only and hides with no target.
    #[test]
    fn real_dat_row_pointer_follows_the_target() {
        use bevy::ecs::system::RunSystemOnce;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let mut world = World::new();
        world.insert_resource(UiElementDatRoot(Some(std::sync::Arc::new(root))));
        world.init_resource::<UiElementAtlas>();
        world.init_resource::<Assets<Image>>();
        world.init_resource::<Time>();
        world.insert_resource(Target { id: Some(7) });
        let spawn = |world: &mut World, id| {
            world
                .spawn((
                    PartyRowPointer(id),
                    ImageNode::default(),
                    Visibility::Hidden,
                ))
                .id()
        };
        let (own, other) = (spawn(&mut world, 7), spawn(&mut world, 8));
        world
            .run_system_once(update_party_row_pointer_system)
            .unwrap();
        let shown =
            |world: &World, e| *world.get::<Visibility>(e).unwrap() == Visibility::Inherited;
        assert!(shown(&world, own) && !shown(&world, other));
        assert_ne!(
            world.get::<ImageNode>(own).unwrap().image,
            ImageNode::default().image,
            "the arrow cell loaded"
        );
        world.resource_mut::<Target>().id = None;
        world
            .run_system_once(update_party_row_pointer_system)
            .unwrap();
        assert!(!shown(&world, own) && !shown(&world, other));
    }

    fn invite_icon_app() -> App {
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .init_resource::<UiElementAtlas>()
            .init_resource::<UiElementDatRoot>()
            .init_resource::<Assets<Image>>()
            .add_systems(Update, update_party_invite_icon_system);
        app
    }

    fn icon_display(app: &mut App) -> Display {
        let mut q = app
            .world_mut()
            .query_filtered::<&Node, With<PartyInviteIcon>>();
        q.single(app.world()).unwrap().display
    }

    #[test]
    fn invite_icon_shows_only_while_an_invitation_is_pending() {
        let mut app = invite_icon_app();
        app.world_mut().spawn((
            PartyInviteIcon,
            Node {
                display: Display::None,
                ..default()
            },
            ImageNode::default(),
        ));
        app.update();
        assert_eq!(icon_display(&mut app), Display::None);

        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .party_invite = Some("Cleanup".into());
        app.update();
        assert_eq!(icon_display(&mut app), Display::Flex);

        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .party_invite = None;
        app.update();
        assert_eq!(icon_display(&mut app), Display::None);
    }

    /// Without the UI DATs there is no art to draw, so nothing appears.
    #[test]
    fn invite_icon_stays_hidden_without_art() {
        let mut app = invite_icon_app();
        app.world_mut().spawn((
            PartyInviteIcon,
            Node {
                display: Display::None,
                ..default()
            },
        ));
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .party_invite = Some("Cleanup".into());
        app.update();
        assert_eq!(icon_display(&mut app), Display::None);
    }

    #[test]
    fn the_solo_frame_carries_one_invite_icon_on_its_corner() {
        let mut app = App::new();
        app.add_systems(Startup, spawn_party_frames);
        app.update();
        let mut q = app
            .world_mut()
            .query_filtered::<(&Node, &ChildOf), With<PartyInviteIcon>>();
        let icons: Vec<_> = q.iter(app.world()).collect();
        assert_eq!(icons.len(), 1);
        let (node, parent) = icons[0];
        let root = app.world().get::<PartyFrameRoot>(parent.parent()).unwrap();
        assert_eq!(root.party_no, 0);
        assert_eq!(node.left, Val::Px(-7.0));
        assert_eq!(node.top, Val::Px(-7.0));
        assert_eq!(node.width, Val::Px(INVITE_ICON_PX));
    }

    #[test]
    fn party_title_survives_member_departure_until_breakup() {
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .init_resource::<Target>()
            .init_resource::<crate::graphics_settings::GraphicsSettings>()
            .init_resource::<PartyFrameSettings>()
            .init_resource::<NameColorTable>()
            .add_systems(Startup, spawn_party_frames)
            .add_systems(Update, update_party_frame_system);
        let mut leader = test_member("Leader");
        leader.party_no = ffxi_proto::decode::NO_PARTY;
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.self_char_id = Some(leader.id);
            scene.snapshot.party = vec![leader.clone()];
        }
        fn title(app: &mut App) -> String {
            app.update();
            let world = app.world_mut();
            world
                .query::<(&PartyTitle, &Text)>()
                .iter(world)
                .find(|(title, _)| title.party_no == 0)
                .unwrap()
                .1
                 .0
                .clone()
        }
        assert_eq!(title(&mut app), "Solo");
        leader.party_no = 0;
        leader.is_party_leader = true;
        // Zone 0 puts both members in the own zone, so their rows have bars.
        leader.zone_no = 0;
        let mut member = test_member("Member");
        member.id = leader.id + 1;
        member.zone_no = 0;
        app.world_mut().resource_mut::<SceneState>().snapshot.party = vec![leader.clone(), member];
        assert_eq!(title(&mut app), "Party");
        let marks = |app: &mut App| {
            let world = app.world_mut();
            world.query::<&PartyLeaderMark>().iter(world).count()
        };
        assert_eq!(marks(&mut app), 1, "only the leader's row has the mark");
        app.world_mut().resource_mut::<SceneState>().snapshot.party = vec![leader.clone()];
        assert_eq!(
            title(&mut app),
            "Party",
            "a remaining leader still owns a party"
        );
        leader.is_party_leader = false;
        leader.party_no = ffxi_proto::decode::NO_PARTY;
        app.world_mut().resource_mut::<SceneState>().snapshot.party = vec![leader];
        assert_eq!(title(&mut app), "Solo");
        assert_eq!(marks(&mut app), 0);
    }

    /// The retail colour table can land after the first party draw; its content
    /// version has to be part of the key or late-loaded colours sit stale until
    /// an unrelated field happens to change.
    #[test]
    fn content_key_tracks_name_color_table_generation() {
        let snap = kuluu_snapshot::SceneSnapshot::default();
        let a = party_content_key(&snap, 0, 0, false);
        let b = party_content_key(&snap, 1, 0, false);
        assert_eq!(a.party, b.party, "same scene, only the table moved");
        assert_ne!(a.name_color_generation, b.name_color_generation);
        assert_ne!(a, b, "late table load must force a rebuild");
    }

    #[test]
    fn content_key_tracks_self_identity_for_alliance_grouping() {
        let mut snap = kuluu_snapshot::SceneSnapshot::default();
        let unknown = party_content_key(&snap, 0, 0, false);
        snap.self_char_id = Some(42);
        assert_ne!(unknown, party_content_key(&snap, 0, 0, false));
    }

    #[test]
    fn content_key_tracks_job_display_gate() {
        let snap = kuluu_snapshot::SceneSnapshot::default();
        let a = party_content_key(&snap, 0, 0, false);
        let b = party_content_key(&snap, 0, 0, true);
        assert_eq!(a.name_color_generation, b.name_color_generation);
        assert_ne!(a.job_display, b.job_display);
        assert_ne!(a, b, "job gate toggle must force a rebuild");
    }

    #[test]
    fn hp_ramp_bands() {
        let hi = hp_ramp(100).to_srgba();
        let lo = hp_ramp(5).to_srgba();
        assert!(hi.green > hi.red, "high hp should be green-dominant");
        assert!(lo.red > lo.green, "low hp should be red-dominant");
    }

    #[test]
    fn baseline_solo_frame_has_no_target_distance() {
        assert!(
            !PartyFrameSettings::default().show_target_distance,
            "the reference Solo frame shows no distance; the target panel owns it"
        );
    }

    #[test]
    fn a_party_title_keeps_clear_of_the_panel_above() {
        let mut app = App::new();
        app.add_systems(Startup, spawn_party_frames);
        app.update();
        let world = app.world_mut();
        let margins: Vec<Val> = world
            .query_filtered::<&Node, With<PartyFrameRoot>>()
            .iter(world)
            .map(|node| node.margin.top)
            .collect();
        assert_eq!(margins, vec![style::space::TITLE_PROTRUSION.val(); 3]);
        let titles: Vec<Entity> = world
            .query_filtered::<&ChildOf, With<PartyTitle>>()
            .iter(world)
            .map(|c| c.parent())
            .collect();
        assert_eq!(titles.len(), 3);
        for title in titles {
            let holder = world.get::<ChildOf>(title).unwrap().parent();
            let node = world.get::<Node>(holder).unwrap();
            assert_eq!(node.top, (-style::space::TITLE_RULE_OFFSET).val());
            assert!(world.get::<crate::hud::chrome::TitleRow>(holder).is_some());
            let strokes = world
                .get::<Children>(title)
                .unwrap()
                .iter()
                .filter(|c| world.get::<style::OutlineStroke>(*c).is_some())
                .count();
            assert_eq!(strokes, 8, "titles are outlined like the reference");
        }
    }

    fn test_member(name: &str) -> kuluu_snapshot::PartyMember {
        kuluu_snapshot::PartyMember {
            id: 5,
            act_index: 0,
            name: Some(name.into()),
            hp: 34,
            mp: 0,
            tp: 0,
            hp_pct: 100,
            mp_pct: 0,
            zone_no: 230,
            main_job: 1,
            main_job_lv: 1,
            sub_job: 0,
            sub_job_lv: 0,
            is_party_leader: false,
            is_alliance_leader: false,
            party_no: 0,
            in_mog_house: false,
        }
    }

    /// Spawns one L1 row under a host and returns (row node, name line node).
    fn spawn_l1_row(name: &str, scale: f32) -> (Node, Node) {
        let mut app = App::new();
        let settings = PartyFrameSettings { scale, ..default() };
        let member = test_member(name);
        app.add_systems(Startup, move |mut commands: Commands| {
            commands.spawn(Node::default()).with_children(|host| {
                spawn_row_l1(
                    host,
                    &member,
                    &settings,
                    member.name.clone().unwrap(),
                    Color::WHITE,
                    None,
                    None,
                    false,
                    false,
                    false,
                );
            });
        });
        app.update();
        let world = app.world_mut();
        let row = world
            .query_filtered::<&Node, With<PartyRowTarget>>()
            .single(world)
            .unwrap()
            .clone();
        let name_text = world
            .query::<(&Text, &ChildOf)>()
            .iter(world)
            .find(|(t, _)| t.0 == name)
            .map(|(_, parent)| parent.parent())
            .unwrap();
        let line = world.get::<Node>(name_text).unwrap().clone();
        (row, line)
    }

    #[test]
    fn l1_name_line_sits_above_the_bar_and_reserves_its_rise() {
        for scale in [0.75, 1.0, 1.5] {
            let (row, line) = spawn_l1_row("Launchtwo", scale);
            let name_px = NAME_PX * scale.max(0.75);
            let top = -name_px * L1_NAME_LINE_RISE_EM;
            assert_eq!(line.top, Val::Px(top), "scale {scale}");
            assert_eq!(
                row.margin.top,
                Val::Px(-(L1_ROW_BORDER_PX + top)),
                "the row reserves the name rise at scale {scale}"
            );
            assert_eq!(line.overflow.x, OverflowAxis::Clip);
        }
    }

    #[test]
    fn l2_row_spawns_with_outlined_unwrapped_text() {
        let mut app = App::new();
        let member = test_member("Launchtwo");
        app.add_systems(Startup, move |mut commands: Commands| {
            commands.spawn(Node::default()).with_children(|host| {
                spawn_row_l2(
                    host,
                    &member,
                    &PartyFrameSettings::default(),
                    member.name.clone().unwrap(),
                    Color::WHITE,
                    None,
                    false,
                    false,
                );
            });
        });
        app.update();
        let world = app.world_mut();
        let texts: Vec<(String, bool)> = world
            .query::<(&Text, Has<TextShadow>)>()
            .iter(world)
            .map(|(t, shadow)| (t.0.clone(), shadow))
            .collect();
        for want in ["Launchtwo", "34"] {
            assert!(
                texts.iter().any(|(t, shadow)| t == want && *shadow),
                "{want} is outlined: {texts:?}"
            );
        }
    }

    #[test]
    fn l1_long_name_does_not_wrap() {
        let mut app = App::new();
        let member = test_member("Abcdefghijklmnop");
        app.add_systems(Startup, move |mut commands: Commands| {
            commands.spawn(Node::default()).with_children(|host| {
                spawn_row_l1(
                    host,
                    &member,
                    &PartyFrameSettings::default(),
                    member.name.clone().unwrap(),
                    Color::WHITE,
                    Some("12.3".into()),
                    None,
                    false,
                    false,
                    false,
                );
            });
        });
        app.update();
        let world = app.world_mut();
        let layout = world
            .query::<(&Text, &TextLayout)>()
            .iter(world)
            .find(|(t, _)| t.0 == "Abcdefghijklmnop")
            .map(|(_, l)| *l)
            .expect("name text has an explicit layout");
        assert_eq!(layout.linebreak, bevy::text::LineBreak::NoWrap);
    }

    #[test]
    fn layout_defaults_a_reference_bc_l2() {
        let s = PartyFrameSettings::default();
        assert_eq!(layout_for(0, &s), RowLayout::Reference);
        assert_eq!(layout_for(1, &s), RowLayout::L2);
        assert_eq!(layout_for(2, &s), RowLayout::L2);
    }

    #[test]
    fn layout_override_cycles_through_every_layout() {
        let mut s = PartyFrameSettings::default();
        let mut seen = vec![];
        for _ in 0..LAYOUT_CHOICES {
            cycle_setting(UiSettingKey::LayoutA, &mut s);
            seen.push(layout_for(0, &s));
        }
        assert_eq!(
            seen,
            [
                RowLayout::L1,
                RowLayout::L2,
                RowLayout::Reference,
                RowLayout::Reference
            ]
        );
        assert_eq!(s.layout_a, 0, "a full cycle returns to the default");
        cycle_setting(UiSettingKey::LayoutB, &mut s);
        assert_eq!(layout_for(1, &s), RowLayout::L1, "forced L1 on B");
    }

    #[test]
    fn reference_name_uses_one_cell_for_the_ellipsis() {
        assert_eq!(reference_name("Launchtwo", 10), "Launchtwo");
        assert_eq!(reference_name("Launchtwo", 9), "Launchtwo");
        assert_eq!(reference_name("Launchtwo", 8), "Launcht…");
        assert_eq!(reference_name("Shadenative", 9), "Shadena…");
        assert_eq!(reference_name("Shadecheck", 9), "Shadech…");
        assert_eq!(reference_name("Shadecheck", 7), "Shadec…");
    }

    #[test]
    fn reference_name_and_value_fit_the_panel_without_touching() {
        let advance = |size: f32| size * style::MONO_ADVANCE_EM;
        let content = style::space::PANEL_WIDTH.pt() - 2.0 - 2.0 * REF_PAD_X;
        for value in ["0", "34", "1234", "9999/9999"] {
            for name in ["Launchtwo", "Abcdefghijklmnop"] {
                let shown = reference_name(name, reference_name_budget(value, 1.0));
                let used = shown.chars().count() as f32 * advance(style::text_size::NAME.pt())
                    + REF_NAME_VALUE_GAP_PX
                    + value.chars().count() as f32 * advance(style::text_size::VALUE.pt())
                    + REF_MP_COLUMN;
                assert!(
                    used <= content || shown.chars().count() <= 4,
                    "{shown} + {value} needs {used} of {content}"
                );
            }
        }
    }

    #[test]
    fn content_key_tracks_zone_short_name_generation() {
        let snap = kuluu_snapshot::SceneSnapshot::default();
        assert_ne!(
            party_content_key(&snap, 0, 0, false),
            party_content_key(&snap, 0, 1, false),
            "a late short-name table load must force a rebuild"
        );
    }

    /// Rows for `member` seen from a player in `self_zone`, as (role, text).
    fn reference_rows(
        member: kuluu_snapshot::PartyMember,
        self_zone: u16,
    ) -> Vec<(RefRowText, String)> {
        let parts = reference_row_parts(member, self_zone).into_iter();
        parts.map(|(role, text, _)| (role, text)).collect()
    }

    /// As [`reference_rows`], with each main text's colour. Self is char 1.
    fn reference_row_parts(
        member: kuluu_snapshot::PartyMember,
        self_zone: u16,
    ) -> Vec<(RefRowText, String, Color)> {
        let mut app = App::new();
        app.add_systems(Startup, move |mut commands: Commands| {
            let snap = kuluu_snapshot::SceneSnapshot {
                zone_id: Some(self_zone),
                ..Default::default()
            };
            let mut short = ZoneShortNames {
                names: vec![String::new(); 232],
                ..Default::default()
            };
            short.names[230] = "SSandOria".into();
            short.names[231] = "NSandOria".into();
            commands.spawn(Node::default()).with_children(|host| {
                spawn_member_row(
                    host,
                    &member,
                    RowLayout::Reference,
                    &PartyFrameSettings::default(),
                    &NameColorTable::default(),
                    None,
                    Some(&short),
                    Some(1),
                    None,
                    &snap,
                    snap.self_pos.pos,
                    false,
                );
            });
        });
        app.update();
        let world = app.world_mut();
        world
            .query::<(&RefRowText, &Text, &TextColor)>()
            .iter(world)
            .map(|(role, t, c)| (*role, t.0.clone(), c.0))
            .collect()
    }

    /// Party list names are white for self and other members alike, and
    /// dimmed for a member in another zone (parity-survey-61fc g2 pt1, oz2).
    #[test]
    fn member_names_draw_white_and_dim_when_away() {
        let white = NameColorTable::default().color(ncol::PC);
        assert_ne!(white, NameColorTable::default().color(ncol::PARTY));
        for (id, zone_no, want) in [(1, 0, white), (2, 0, white), (2, 230, theme::MUTED)] {
            let mut m = test_member("Surveytwon");
            (m.id, m.zone_no) = (id, zone_no);
            let rows = reference_row_parts(m, 100);
            let name = rows.iter().find(|(role, _, _)| *role == RefRowText::Name);
            assert_eq!(name.unwrap().2, want, "member {id} in zone {zone_no}");
        }
    }

    /// GROUP_LIST/ATTR zone 0 and GROUP_TBL's own zone both mean "here";
    /// another nonzero zone puts the zone under the name instead of bars.
    #[test]
    fn out_of_zone_rows_follow_server_zone_semantics() {
        let mut here = test_member("Readability");
        here.zone_no = 0;
        assert!(reference_rows(here.clone(), 231)
            .iter()
            .any(|(role, _)| *role == RefRowText::Hp));
        here.zone_no = 231;
        assert!(reference_rows(here.clone(), 231)
            .iter()
            .all(|(role, _)| *role != RefRowText::Zone));

        let mut away = test_member("Readability");
        away.zone_no = 230;
        let rows = reference_rows(away, 231);
        assert!(
            rows.contains(&(RefRowText::Zone, "(SSandOria)".into())),
            "{rows:?}"
        );
        assert!(
            rows.iter()
                .all(|(role, _)| !matches!(role, RefRowText::Hp | RefRowText::Mp | RefRowText::Tp)),
            "no values for an absent member: {rows:?}"
        );
        let name_of = |rows: &[(RefRowText, String)]| {
            rows.iter()
                .find(|(role, _)| *role == RefRowText::Name)
                .map(|(_, t)| t.clone())
                .unwrap()
        };
        let mut present = test_member("Readability");
        present.zone_no = 0;
        assert_eq!(
            name_of(&rows),
            name_of(&reference_rows(present, 231)),
            "absent and present rows truncate a name alike"
        );
        assert!(
            !name_of(&rows).contains('('),
            "the zone is not appended to the name"
        );
    }

    #[test]
    fn reference_row_spawns_name_value_and_bars() {
        let mut app = App::new();
        let mut member = test_member("Launchtwo");
        member.mp = 73;
        member.mp_pct = 42;
        member.tp = 1345;
        app.add_systems(Startup, move |mut commands: Commands| {
            commands.spawn(Node::default()).with_children(|host| {
                spawn_row_ref(
                    host,
                    &member,
                    &PartyFrameSettings {
                        show_tp: false,
                        ..default()
                    },
                    member.name.clone().unwrap(),
                    Color::WHITE,
                    None,
                    false,
                );
            });
        });
        app.update();
        let world = app.world_mut();
        let texts: Vec<(RefRowText, String)> = world
            .query::<(&RefRowText, &Text)>()
            .iter(world)
            .map(|(role, t)| (*role, t.0.clone()))
            .collect();
        assert_eq!(
            texts,
            [
                (RefRowText::Name, "Launchtwo".into()),
                (RefRowText::Hp, "34".into()),
                (RefRowText::Mp, "73".into())
            ]
        );
        let mp_color = world
            .query::<(&RefRowText, &TextColor)>()
            .iter(world)
            .find(|(role, _)| **role == RefRowText::Mp)
            .unwrap()
            .1;
        assert_eq!(mp_color.0, theme::TEXT, "TP cannot color the MP numeral");
        let strokes = world
            .query_filtered::<(), With<style::OutlineStroke>>()
            .iter(world)
            .count();
        assert_eq!(strokes, 24, "name, HP, and MP are outlined");
        let gauges: Vec<(Val, Val, UiRect)> = world
            .query_filtered::<&Children, With<Node>>()
            .iter(world)
            .filter_map(|children| {
                let body = children
                    .iter()
                    .find(|c| world.get::<GaugeTrack>(*c).is_some())?;
                let root = world.get::<ChildOf>(body)?.parent();
                let n = world.get::<Node>(root)?;
                Some((n.width, n.height, n.margin))
            })
            .collect();
        for kind in [GaugeKind::Hp, GaugeKind::Mp] {
            let art = kind.art();
            let margin = match kind {
                GaugeKind::Hp => UiRect::right(Val::Px(REF_HP_GAUGE_RIGHT_PX)),
                GaugeKind::Mp => UiRect::px(0.0, REF_MP_GAUGE_RIGHT_PX, REF_MP_GAUGE_DROP_PX, 0.0),
            };
            assert!(
                gauges.contains(&(
                    art.width.val(),
                    style::Length::points(art.rows as f32).val(),
                    margin
                )),
                "{kind:?} gauge at its measured span and inset: {gauges:?}"
            );
        }
    }

    #[test]
    fn reference_primary_resource_follows_roster_mp_independently_of_tp() {
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .init_resource::<Target>()
            .init_resource::<crate::graphics_settings::GraphicsSettings>()
            .insert_resource(PartyFrameSettings {
                show_tp: false,
                ..default()
            })
            .init_resource::<NameColorTable>()
            .add_systems(Startup, spawn_party_frames)
            .add_systems(Update, update_party_frame_system);
        let mut member = test_member("Launchtwo");
        member.party_no = ffxi_proto::decode::NO_PARTY;
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.self_char_id = Some(member.id);
            scene.snapshot.zone_id = Some(member.zone_no);
            scene.snapshot.party = vec![member];
        }
        for (hp, mp, mp_pct, tp) in [
            (25, 0, 0, 462),
            (34, 0, 0, 162),
            (34, 73, 42, 1345),
            (34, 73, 42, 5),
            (34, 12, 7, 5),
        ] {
            {
                let mut scene = app.world_mut().resource_mut::<SceneState>();
                let member = &mut scene.snapshot.party[0];
                member.hp = hp;
                member.mp = mp;
                member.mp_pct = mp_pct;
                member.tp = tp;
            }
            app.update();
            let world = app.world_mut();
            let texts: Vec<_> = world
                .query::<(&RefRowText, &Text)>()
                .iter(world)
                .map(|(role, text)| (*role, text.0.clone()))
                .collect();
            assert_eq!(
                texts,
                [
                    (RefRowText::Name, "Launchtwo".into()),
                    (RefRowText::Hp, hp.to_string()),
                    (RefRowText::Mp, mp.to_string()),
                ],
                "HP={hp}, MP={mp}, TP={tp}"
            );
            let fills: Vec<_> = world
                .query_filtered::<(&Node, &ChildOf), With<GaugeFill>>()
                .iter(world)
                .filter(|(_, body)| {
                    let root = world.get::<ChildOf>(body.parent()).unwrap().parent();
                    world.get::<Node>(root).unwrap().width == GaugeKind::Mp.art().width.val()
                })
                .map(|(node, _)| node.width)
                .collect();
            assert_eq!(fills, [Val::Percent(mp_pct as f32)]);
        }
    }

    #[test]
    fn reference_tp_toggle_preserves_resource_and_gauge_anchors() {
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .init_resource::<Target>()
            .init_resource::<crate::graphics_settings::GraphicsSettings>()
            .init_resource::<PartyFrameSettings>()
            .init_resource::<NameColorTable>()
            .add_systems(Startup, spawn_party_frames)
            .add_systems(Update, update_party_frame_system);
        let mut member = test_member("Launchtwo");
        member.hp = 30;
        member.party_no = ffxi_proto::decode::NO_PARTY;
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.self_char_id = Some(member.id);
            scene.snapshot.zone_id = Some(member.zone_no);
            scene.snapshot.party = vec![member];
        }
        let geometry = |node: &Node| {
            (
                node.position_type,
                node.width,
                node.height,
                node.left,
                node.right,
                node.top,
                node.bottom,
                node.margin,
            )
        };
        let mut baseline = None;
        for (mp, tp, show_tp) in [
            (12, 0, false),
            (12, 0, true),
            (12, 0, false),
            (73, 1345, false),
            (73, 1345, true),
            (73, 1345, false),
            (0, 5, true),
        ] {
            app.world_mut().resource_mut::<PartyFrameSettings>().show_tp = show_tp;
            {
                let mut scene = app.world_mut().resource_mut::<SceneState>();
                scene.snapshot.party[0].mp = mp;
                scene.snapshot.party[0].tp = tp;
                scene.snapshot.party[0].mp_pct = 100;
            }
            app.update();
            let world = app.world_mut();
            let mut anchors = Vec::new();
            let mut tp_seen = false;
            for (role, text, color, parent) in world
                .query::<(&RefRowText, &Text, &TextColor, &ChildOf)>()
                .iter(world)
            {
                let node = world.get::<Node>(parent.parent()).unwrap();
                match role {
                    RefRowText::Name => assert_eq!(text.0, "Launchtwo"),
                    RefRowText::Hp => assert_eq!(text.0, "30"),
                    RefRowText::Mp => {
                        assert_eq!(text.0, mp.to_string());
                        assert_eq!(color.0, theme::TEXT);
                        assert_eq!(node.position_type, PositionType::Absolute);
                        assert_eq!(node.right, Val::Px(REF_HP_GAUGE_RIGHT_PX));
                        assert_eq!(node.bottom, Val::Px(-REF_MP_DROP_PX));
                    }
                    RefRowText::Tp => {
                        tp_seen = true;
                        assert!(show_tp);
                        assert_eq!(text.0, tp.to_string());
                        assert_eq!(color.0, tp_numeral_color(tp));
                        assert_eq!(node.position_type, PositionType::Absolute);
                        assert_eq!(node.right, Val::Px(REF_TP_RIGHT_PX));
                        assert_eq!(node.bottom, Val::Px(-REF_MP_DROP_PX));
                    }
                    RefRowText::Zone => panic!("local row must not show a zone label"),
                }
                if *role != RefRowText::Tp {
                    anchors.push((*role, geometry(node)));
                }
            }
            assert_eq!(tp_seen, show_tp);
            assert_eq!(anchors.len(), 3);
            let tracks: Vec<_> = world
                .query_filtered::<&ChildOf, With<GaugeTrack>>()
                .iter(world)
                .filter_map(|body| world.get::<Node>(body.parent()))
                .filter(|root| root.width == GaugeKind::Mp.art().width.val())
                .map(geometry)
                .collect();
            assert_eq!(tracks.len(), 1);
            if let Some(expected) = &baseline {
                assert_eq!(
                    &(anchors, tracks),
                    expected,
                    "MP={mp}, TP={tp}, show_tp={show_tp}"
                );
            } else {
                baseline = Some((anchors, tracks));
            }
        }
    }

    #[test]
    fn min_rows_cycles_0_to_6() {
        let mut s = PartyFrameSettings::default();
        for _ in 0..7 {
            cycle_setting(UiSettingKey::MinRows, &mut s);
        }
        assert_eq!(s.min_rows, 1, "full cycle returns to default");
    }

    #[test]
    fn activity_marker_priority() {
        use kuluu_snapshot::CharFlags;
        let label = |f: &CharFlags| activity_marker(f).map(|(l, _)| l);
        assert!(label(&CharFlags::default()).is_none());
        let mut f = CharFlags {
            bazaar: true,
            ..Default::default()
        };
        assert_eq!(label(&f), Some("Baz"));
        f.lfg = true;
        assert_eq!(label(&f), Some("LFP"), "lfg outranks bazaar");
        f.away = true;
        assert_eq!(label(&f), Some("Away"), "away outranks lfp");
        f.linkdead = true;
        assert_eq!(label(&f), Some("D/C"), "link-dead is top priority");
    }

    /// A two-word zone whose first word starts with multi-byte chars must not
    /// hit a non-char-boundary byte slice (pre-fix this panicked).
    #[test]
    fn short_zone_two_word_multibyte_first_word_does_not_panic() {
        let resolver = crate::hud::zone_flash::ZoneNameResolver::new(|_: u16| Some("水城 広場"));
        assert_eq!(short_zone(1, Some(&resolver)), "水城広場");
    }

    #[test]
    fn short_zone_rules() {
        assert_eq!(
            short_zone(234, None),
            "Z234",
            "no resolver falls back to the placeholder"
        );
    }

    #[test]
    fn alliance_keeps_self_party_together_in_first_window() {
        for self_party in 0..3 {
            let mut party = Vec::new();
            for party_no in 0..3 {
                party.push(member(u32::from(party_no) * 10 + 1, party_no));
                party.push(member(u32::from(party_no) * 10 + 2, party_no));
            }
            let self_id = u32::from(self_party) * 10 + 2;
            let windows = party_windows(&party, Some(self_id));
            assert_eq!(windows[0][0].id, self_id);
            assert_eq!(windows.map(|window| window.len()), [2, 2, 2]);
            let windows = party_windows(&party, Some(self_id));
            assert!(windows[0].iter().all(|m| m.party_no == self_party));
            assert!(windows[1]
                .iter()
                .all(|m| m.party_no == windows[1][0].party_no));
            assert!(windows[2]
                .iter()
                .all(|m| m.party_no == windows[2][0].party_no));
            assert_ne!(windows[1][0].party_no, windows[2][0].party_no);
        }
    }

    #[test]
    fn solo_self_and_missing_self_group_safely() {
        let party = [member(1, ffxi_proto::decode::NO_PARTY)];
        assert_eq!(party_windows(&party, Some(1))[0][0].id, 1);
        let party = [member(10, 1), member(20, 2)];
        let windows = party_windows(&party, Some(99));
        assert!(windows[0].is_empty());
        assert_eq!(windows[1][0].id, 10);
        assert_eq!(windows[2][0].id, 20);
    }

    fn member(id: u32, party_no: u8) -> kuluu_snapshot::PartyMember {
        kuluu_snapshot::PartyMember {
            id,
            act_index: 0,
            name: Some("x".into()),
            hp: 800,
            mp: 400,
            tp: 500,
            hp_pct: 80,
            mp_pct: 50,
            zone_no: 1,
            main_job: 1,
            main_job_lv: 99,
            sub_job: 0,
            sub_job_lv: 0,
            is_party_leader: false,
            is_alliance_leader: false,
            party_no,
            in_mog_house: false,
        }
    }

    #[test]
    fn own_party_rows_start_with_the_player_whoever_leads() {
        let mut leader = member(7, 0);
        leader.is_party_leader = true;
        let party = [leader, member(9, 0)];
        assert_eq!(own_party_row_member(&party, Some(9), 0), Some(9));
        assert_eq!(own_party_row_member(&party, Some(9), 1), Some(7));
        assert_eq!(own_party_row_member(&party, Some(9), 2), None);
        assert_eq!(own_party_row_member(&[], Some(9), 0), Some(9));
        assert_eq!(own_party_row_member(&[], Some(9), 1), None);
    }

    #[test]
    fn hp_value_modes() {
        let m = member(1, 0);
        assert_eq!(hp_value_text(&m, 0), "800");
        assert_eq!(hp_value_text(&m, 1), "80%");
        assert_eq!(hp_value_text(&m, 2), "800/1000");
    }
}
