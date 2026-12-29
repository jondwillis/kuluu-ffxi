//! The Solo, party and alliance windows.
//!
//! Self is row 0 of window A, the own party. Windows B and C list the other
//! parties of an alliance. Every window draws the reference row: the name and
//! HP value on a line over the HP gauge, and the MP numeral under its right
//! end (docs/hud-reference-baseline.md). Window A adds the MP gauge.
//!
//! Data: SceneSnapshot.party (GROUP_LIST 0x0DD / GROUP_ATTR 0x0DF; see
//! vendor/server/src/map/packets/s2c/0x0dd_group_list.cpp), Res<Target>,
//! NameColorTable, ZoneNameResolver.

use crate::hud::style::pt;
use bevy::picking::events::PointerPress;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;

use crate::command_text::OriginalCommandText;
use crate::hud::gauge::{Gauge, GaugeKind};
use crate::hud::layout::{HudPlace, HudRegion};
use crate::hud::party_menu::PartyRowOrder;
use crate::hud::style::{self, theme, Length};
use crate::hud::HudCursorArt;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_core::target_state::Target;
use kuluu_render_ui::input_mode::{
    CommandRange, CommandReach, CommandSpan, ALLIANCE_ROWS, PARTY_ROWS,
};
use kuluu_render_ui::nameplate_color::{ncol, NameColorTable};

/// Pending-invitation icon: `menu    keytops3` element 69, one 12x12 quad
/// cropping the `menu    ustats` invitation cell. The reference party window
/// draws it centred on its top-left corner while an invitation is pending.
const INVITE_ICON_GROUP: &str = "menu    keytops3";
const INVITE_ICON_ELEMENT: usize = 69;
const INVITE_ICON_PX: f32 = 12.0;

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
/// The same overlap in the player's own party window, whose rows stand closer.
const OWN_NAME_BAR_TOUCH_PX: f32 = 7.0;
/// Gap between the rows of the player's own party window. The name line's
/// empty top overlaps the row above, for the reference pitch of 3% of the
/// window height (pair 2026-12-23, Northern San d'Oria).
const OWN_ROW_GAP_PX: f32 = -4.0;
const ALLIANCE_ROW_GAP_PX: f32 = 3.0;
/// The leader discs of the own party window stand on the frame's left edge.
const OWN_LEADER_MARK_LEFT_PX: f32 = -6.0;
/// The HP value an absent member's row reserves room for, so its name
/// truncates like an in-zone name.
const ABSENT_VALUE: &str = "0000";
/// Least room between the name cells and the value cells. The glyph ink is
/// narrower than its cell, so a four-digit value still stands clear of a
/// seven-letter name, as on the reference.
const REF_NAME_VALUE_GAP_PX: f32 = 0.5;
/// The reference HP value sits about 2 px lower than the name glyphs.
const REF_VALUE_DROP_PX: f32 = 2.0;
/// The MP gauge sits this far below the HP gauge line, beyond the row gap.
const REF_MP_GAUGE_DROP_PX: f32 = 1.0;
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
/// The reference alliance window keeps room for six rows, whatever the
/// member count. Each row is about 16 px high at 720 lines (kuluu-next-f6s0.26.3,
/// live pair 2026-12-16).
const ALLIANCE_ROW_SLOTS: f32 = 6.0;
const ALLIANCE_ROW_PITCH: Length = Length::points(16.0);

/// The blue face of the `/partyinfo showtp` numeral at 1000 TP and above,
/// measured at about (57,138,211) in the reference (kuluu-next-7m8.9.6.5).
const TP_FULL: Color = Color::srgb_u8(57, 138, 211);
/// The grey face of the `/partyinfo showtp` numeral below 1000 TP, measured
/// at about (140,140,150) in the reference.
const TP_BELOW_FULL: Color = Color::srgb_u8(140, 140, 150);
/// The yellow of the reference leader mark.
const LEADER_DOT: Color = Color::srgb(0.90, 0.90, 0.38);
/// The white of the reference alliance leader mark, measured at about
/// (240,238,234).
const ALLIANCE_LEADER_DOT: Color = Color::srgb_u8(240, 238, 234);

/// Party window options the player sets with `/partyinfo`.
#[derive(Resource, Clone, Default)]
pub struct PartyFrameSettings {
    /// `/partyinfo showtp`: a TP numeral left of the MP gauge on the own
    /// party's rows. Off by default: the reference baseline profile draws no
    /// TP numeral on the Solo row.
    pub show_tp: bool,
}

/// Window padding of the reference rows.
fn window_padding() -> UiRect {
    UiRect {
        left: pt(REF_PAD_X),
        right: pt(REF_PAD_X),
        top: pt(REF_PAD_TOP),
        bottom: pt(REF_PAD_BOTTOM),
    }
}

/// Ordering label for the Solo and party window presentation.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PartyFrameSet;

/// Owns the Solo, party and alliance windows: their entities, rows, invite
/// icon and row pointer handling.
///
/// [`PartyFrameSettings`] and [`ZoneShortNames`] stay with the HUD's shared
/// state, because the option commands and the linkshell window read them
/// too. A row click still selects its member as the target here; moving that
/// to the targeting owner is separate work.
pub struct PartyFramePlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl PartyFramePlugin {
    /// `schedule` spawns the windows; the host despawns `InGameEntity` roots.
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for PartyFramePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PartyFrameSettings>()
            .init_resource::<ZoneShortNames>()
            .init_resource::<Target>()
            .add_systems(self.spawn_schedule, spawn_party_frames)
            .add_systems(
                Update,
                (
                    update_party_frame_system.after(load_zone_short_names_system),
                    update_party_invite_icon_system,
                    update_party_row_pointer_system.after(update_party_frame_system),
                    pick_columns::update_party_pick_columns_system.after(update_party_frame_system),
                    party_row_click_system,
                )
                    .in_set(PartyFrameSet),
            );
    }
}

/// Root of one party window (A/B/C).
#[derive(Component)]
pub struct PartyFrameRoot {
    pub party_no: u8,
}

/// Title text ("Solo"/"Party"). Alliance windows have no title.
#[derive(Component)]
pub struct PartyTitle {
    pub party_no: u8,
}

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

/// The members of the three party windows: the own party, then each other party in the order
/// its first member stands in the list. Members keep the list's order, the player first
/// (`f_10205290`, `FFXiMain.dll`, game 30261102_0).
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
    let mut allied: Vec<u8> = Vec::new();
    for member in party {
        let window = if Some(member.id) == self_id || member.party_no == self_party {
            0
        } else if member.party_no < ffxi_proto::decode::NO_PARTY {
            let seen = allied.iter().position(|no| *no == member.party_no);
            1 + seen.unwrap_or_else(|| {
                allied.push(member.party_no);
                allied.len() - 1
            })
        } else {
            continue;
        };
        windows[window].push(member);
    }
    windows[0].sort_by_key(|m| Some(m.id) != self_id);
    windows
}

/// The leader of an allied party window, counted from one in drawn order: one
/// is the first allied window and two the second. The reference's F11 and F12
/// pick that leader (reference observation:
/// `docs/alliance-three-client-paired-observations-20261201.json`). The
/// flagged party leader wins; an unflagged party falls back to its first row.
pub fn allied_party_leader(
    party: &[kuluu_snapshot::PartyMember],
    self_id: Option<u32>,
    window: usize,
) -> Option<u32> {
    if window == 0 {
        return None;
    }
    let windows = party_windows(party, self_id);
    let members = windows.get(window)?;
    members
        .iter()
        .find(|m| m.is_party_leader)
        .or_else(|| members.first())
        .map(|m| m.id)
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
    m.is_out_of_zone(snap.zone_id)
}

/// The members on the own party's list in the server's order, the player first.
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

/// The member ids by row for the `<stpt>` and `<stal>` cursor: the own party
/// as drawn, then each allied window, six slots each. Row 0 is the player even
/// before any group packet.
pub fn party_cursor_rows(
    party: &[kuluu_snapshot::PartyMember],
    self_id: Option<u32>,
    order: Option<&PartyRowOrder>,
) -> [Option<u32>; ALLIANCE_ROWS] {
    let mut windows = party_windows(party, self_id);
    if let Some(order) = order {
        windows[0].sort_by_key(|m| order.position(m.id));
    }
    let mut rows = [None; ALLIANCE_ROWS];
    for (window, members) in windows.iter().enumerate() {
        for (row, member) in members.iter().take(PARTY_ROWS).enumerate() {
            rows[window * PARTY_ROWS + row] = Some(member.id);
        }
    }
    if rows[0].is_none() {
        rows[0] = self_id;
    }
    rows
}

/// Spawns the three window roots. Window A stands in the right column under
/// the target panel. Windows B and C stand at the right edge at mid-height,
/// untitled, as on the reference alliance window (kuluu-next-f6s0.26.3, live
/// pair 2026-12-16). The title straddles the top border; the treasure-pool
/// flag sits left of the title (window A only). The rows host rebuilds member
/// rows each dirty frame.
pub fn spawn_party_frames(mut commands: Commands) {
    for party_no in 0u8..3 {
        let place = if party_no == 0 {
            // Below the target panel.
            HudPlace::at(HudRegion::RightColumn).order(3)
        } else {
            HudPlace::at(HudRegion::RightMiddle).order(party_no as i8)
        };
        commands
            .spawn((
                kuluu_render_core::components::InGameEntity,
                PartyFrameRoot { party_no },
                // Above the full-screen map and the command menus, as on the
                // reference.
                style::party_box_layer(),
                place,
                Node {
                    // The title stands above the frame; the margin keeps it
                    // clear of the panel above.
                    margin: UiRect::top(style::space::TITLE_PROTRUSION.val()),
                    flex_direction: FlexDirection::Column,
                    padding: window_padding(),
                    border: UiRect::all(pt(1.0)),
                    row_gap: pt(2.0),
                    overflow: Overflow::visible(),
                    display: if party_no == 0 {
                        Display::Flex
                    } else {
                        Display::None
                    },
                    ..default()
                },
                crate::hud::chrome::panel_frame(crate::hud::chrome::PanelChrome::PLAIN),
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
                    // Centred on the frame's outer corner (the 1 px border included).
                    let corner = -(INVITE_ICON_PX / 2.0 + 1.0);
                    root.spawn((
                        PartyInviteIcon,
                        Node {
                            position_type: PositionType::Absolute,
                            left: pt(corner),
                            top: pt(corner),
                            width: pt(INVITE_ICON_PX),
                            height: pt(INVITE_ICON_PX),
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
                        row_gap: pt(if party_no == 0 {
                            OWN_ROW_GAP_PX
                        } else {
                            ALLIANCE_ROW_GAP_PX
                        }),
                        min_height: if party_no == 0 {
                            Val::Auto
                        } else {
                            ALLIANCE_ROW_PITCH.times(ALLIANCE_ROW_SLOTS).val()
                        },
                        ..default()
                    },
                ));
            });
    }
}

/// The Solo frame's pending-invitation icon.
#[derive(Component)]
pub struct PartyInviteIcon;

/// The marker left of a reference row's name while that member is the main
/// target: one `anc_l` arrow cell, unrotated at half size (reference draw
/// logs).
#[derive(Component)]
pub struct PartyRowPointer(pub u32);

fn row_pointer_node() -> (Node, Visibility) {
    (
        Node {
            position_type: PositionType::Absolute,
            left: pt(ROW_POINTER_AT.x),
            top: pt(ROW_POINTER_AT.y),
            width: pt(ROW_POINTER_SIZE.x),
            height: pt(ROW_POINTER_SIZE.y),
            ..default()
        },
        Visibility::Hidden,
    )
}

/// The member under a party-row cursor and the range of its pending command,
/// also under a chat line opened over it. The outer `None` means no such cursor
/// is up.
fn party_cursor_mark(
    mode: &kuluu_render_ui::input_mode::InputMode,
) -> Option<(Option<u32>, Option<CommandRange>)> {
    use kuluu_render_ui::input_mode::InputMode;
    let state = match mode {
        InputMode::SubTarget(st) => Some(st),
        InputMode::Chat(buffer) => buffer.under_sub_target.as_deref(),
        _ => None,
    }?;
    Some((state.party.as_ref()?.member(), state.command_range()))
}

/// A member with no actor in the zone reads as within range.
fn member_reach(
    snapshot: &kuluu_snapshot::SceneSnapshot,
    member: u32,
    range: CommandRange,
) -> CommandReach {
    let Some(actor) = snapshot.entities.iter().find(|e| e.id == member) else {
        return CommandReach::Within;
    };
    let own = snapshot.self_pos.pos;
    let (dx, dy, dz) = (
        actor.pos.x - own.x,
        actor.pos.y - own.y,
        actor.pos.z - own.z,
    );
    let span = CommandSpan {
        flat: (dx * dx + dy * dy).sqrt(),
        full: (dx * dx + dy * dy + dz * dz).sqrt(),
        radii: snapshot
            .self_char_id
            .map_or(0.0, |own| CommandSpan::radii_of(snapshot, own, member)),
    };
    CommandReach::of(span, range)
}

const ROW_POINTER_TEXTURE: &str = "anc     anc";
/// The `anc     anc_l   ` frame cells in animation order, 32x20 texels each.
const ROW_POINTER_CELLS: [[u16; 2]; 6] = [[0, 1], [0, 22], [0, 43], [32, 1], [32, 22], [32, 43]];
const ROW_POINTER_CELL: [u16; 2] = [32, 20];
const ROW_POINTER_SIZE: Vec2 = Vec2::new(16.0, 10.0);
/// From the name line's left and top: the arrow's tip ends 4 px left of the
/// first glyph's ink and its top sits 4 px below the glyph tops, measured
/// against the reference on a 720-line frame.
const ROW_POINTER_AT: Vec2 = Vec2::new(-17.0, 6.0);
/// The `anc_l` components' DAT vertex colour.
const ROW_POINTER_VERTEX: u8 = 0x7f;

/// The gain the reference's marker takes while a party-row cursor is up: the colour
/// `0xa04040d0` that `f_10204390` sets for `f_10203720` (`FFXiMain.dll`, game 30261102_0),
/// where `0x80` is one.
const PARTY_CURSOR_GAIN: Color = Color::linear_rgb(0.2176, 0.2176, 2.91);
/// The gains of 0xe0d0d040 and 0xe0d04040, the colours at and beyond the range.
const PARTY_CURSOR_LIMIT_GAIN: Color = Color::linear_rgb(2.91, 2.91, 0.2176);
const PARTY_CURSOR_BEYOND_GAIN: Color = Color::linear_rgb(2.91, 0.2176, 0.2176);

/// The light parts of the owned marker under a party-row cursor: within the
/// pending command's range, at it and beyond it. They are lighter than the
/// world arrow's colours, because the marker's small dark-centred shape reads
/// darker than its colour.
const PARTY_CURSOR_LIGHT: Color = Color::srgb_u8(130, 122, 204);
const PARTY_CURSOR_LIMIT_LIGHT: Color = Color::srgb_u8(250, 250, 90);
const PARTY_CURSOR_BEYOND_LIGHT: Color = Color::srgb_u8(255, 100, 100);

/// The art provider whose sign an invitation icon holds.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
struct PartyArtProvider(HudCursorArt);

/// The art a row pointer holds, so a change of either part replaces it.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
struct RowPointerArt {
    provider: HudCursorArt,
    /// Coloured for a party-row cursor, by the member's reach.
    party_cursor: Option<CommandReach>,
}

/// Shows the row marker on the row of the actor the Target box shows and steps
/// it through the `anc_l` cycle. While the Party menu's member picker is open,
/// the marker shows the picker's row instead, and an `<stpt>` or `<stal>`
/// cursor shows its own row. The party-row cursor of those two colours the
/// marker blue-violet, yellow at the pending command's range and red beyond it.
/// The owned marker needs no installed art.
/// The comparison marker stays hidden without the UI DATs.
fn update_party_row_pointer_system(
    mut commands: Commands,
    sources: owned_art::PartyArtSources,
    target: Res<Target>,
    mode: Option<Res<kuluu_render_ui::input_mode::InputMode>>,
    scene: Option<Res<SceneState>>,
    time: Res<Time>,
    mut pointers: Query<(
        Entity,
        &PartyRowPointer,
        Option<&RowPointerArt>,
        Option<&mut ImageNode>,
        &mut Visibility,
    )>,
) {
    if pointers.is_empty() {
        return;
    }
    let selection = sources.selection();
    let frame = match (selection, sources.atlas, sources.dat_root, sources.images) {
        (HudCursorArt::ClientDat, Some(mut atlas), Some(dat_root), Some(mut images)) => {
            let step = (time.elapsed_secs() / crate::hud::list_view::POINTER_FRAME_SECS) as usize
                % ROW_POINTER_CELLS.len();
            let [x, y] = ROW_POINTER_CELLS[step];
            let [w, h] = ROW_POINTER_CELL;
            let alpha =
                kuluu_render_ui::nameplate_color::quad_color([ROW_POINTER_VERTEX; 4]).alpha();
            let region = [x, y, w, h];
            match atlas.cached_texture_region(ROW_POINTER_TEXTURE, region, alpha, &dat_root) {
                Some(frame) => frame,
                None => atlas.ensure_texture_region(
                    ROW_POINTER_TEXTURE,
                    region,
                    alpha,
                    &dat_root,
                    &mut images,
                ),
            }
        }
        _ => None,
    };
    let party_mark = mode.as_deref().and_then(party_cursor_mark);
    let marked = match mode.as_deref() {
        _ if party_mark.is_some() => party_mark.and_then(|(member, _)| member),
        Some(kuluu_render_ui::input_mode::InputMode::Menu(stack)) if stack.party_pick.is_some() => {
            stack.party_pick.as_ref().and_then(|pick| pick.member())
        }
        mode => crate::hud::target_panel::shown_target(mode, target.id),
    };
    let art = RowPointerArt {
        provider: selection,
        party_cursor: party_mark.map(|mark| match (mark, scene.as_deref()) {
            ((Some(member), Some(range)), Some(scene)) => {
                member_reach(&scene.snapshot, member, range)
            }
            _ => CommandReach::Within,
        }),
    };
    let (light, gain) = match art.party_cursor {
        Some(CommandReach::Within) => (PARTY_CURSOR_LIGHT, PARTY_CURSOR_GAIN),
        Some(CommandReach::AtLimit) => (PARTY_CURSOR_LIMIT_LIGHT, PARTY_CURSOR_LIMIT_GAIN),
        Some(CommandReach::Beyond) => (PARTY_CURSOR_BEYOND_LIGHT, PARTY_CURSOR_BEYOND_GAIN),
        None => (theme::TEXT, Color::WHITE),
    };
    for (entity, pointer, held, image, mut visibility) in &mut pointers {
        let current = held == Some(&art);
        if !current {
            let mut entity = commands.entity(entity);
            entity
                .despawn_related::<Children>()
                .remove::<ImageNode>()
                .insert(art);
            if selection == HudCursorArt::Owned {
                entity.with_children(|pointer| owned_art::spawn_row_pointer(pointer, light));
            }
        }
        let ready = match selection {
            HudCursorArt::Owned => current,
            HudCursorArt::ClientDat => frame.is_some(),
        };
        let shown = ready && marked == Some(pointer.0);
        let want = if shown {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *visibility != want {
            *visibility = want;
        }
        if let Some(frame) = frame.as_ref().filter(|_| shown) {
            match image.filter(|_| current) {
                Some(mut image) if image.image != *frame => image.image = frame.clone(),
                Some(_) => {}
                None => {
                    commands.entity(entity).insert(ImageNode {
                        color: gain,
                        ..ImageNode::new(frame.clone())
                    });
                }
            }
        }
    }
}

/// Shows the invitation icon while `party_invite` is set. The session clears
/// it when /join or /decline is sent, when a roster includes self, and on zone
/// change or disconnect. The owned sign needs no installed art. Without the
/// UI DATs the comparison icon stays hidden.
fn update_party_invite_icon_system(
    mut commands: Commands,
    state: Res<SceneState>,
    sources: owned_art::PartyArtSources,
    mut icons: Query<(Entity, &mut Node, Option<&PartyArtProvider>), With<PartyInviteIcon>>,
) {
    let pending = state.snapshot.party_invite.is_some();
    let selection = sources.selection();
    let mut sources = (sources.atlas, sources.dat_root, sources.images);
    for (entity, mut node, provider) in &mut icons {
        let mut loaded = provider.map(|p| p.0) == Some(selection);
        if !loaded && provider.is_some() {
            commands
                .entity(entity)
                .despawn_related::<Children>()
                .remove::<(ImageNode, PartyArtProvider)>();
        }
        if pending && !loaded {
            match (selection, &mut sources) {
                (HudCursorArt::Owned, _) => {
                    commands
                        .entity(entity)
                        .insert(PartyArtProvider(selection))
                        .with_children(owned_art::spawn_invite_sign);
                    loaded = true;
                }
                (HudCursorArt::ClientDat, (Some(atlas), Some(dat_root), Some(images))) => {
                    if let Some(quad) = atlas
                        .ensure_element(INVITE_ICON_GROUP, INVITE_ICON_ELEMENT, dat_root, images)
                        .and_then(|quads| quads.into_iter().next())
                    {
                        commands.entity(entity).insert((
                            PartyArtProvider(selection),
                            ImageNode {
                                color: quad.color,
                                ..ImageNode::new(quad.image)
                            },
                        ));
                        loaded = true;
                    }
                }
                _ => {}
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

/// Rebuilds member rows and titles when the drawn content changes: a new
/// snapshot or a settings change. The row pointer follows the target apart
/// from this rebuild.
///
/// `state.dirty` fires on every packet, and a clear-and-respawn per frame
/// made the panel's measured size oscillate between frames. A cheap field
/// gate runs first: with no new snapshot the cheap fields prove the whole key
/// unchanged. Titles and the treasure flag share one query, because two
/// `&mut Text` queries would conflict (B0001). Self prefers the session's own
/// char id over resolve_self's party.first() fallback: on a zone-in the group
/// list can land before our own entry. Window A with no group data yet shows
/// a synthetic self row, name and 0/0, instead of hiding; the windows hide
/// only while a map-server transition is in flight (Stage::Zoning).
pub fn update_party_frame_system(
    mut commands: Commands,
    state: Res<SceneState>,
    settings: Res<PartyFrameSettings>,
    colors: Res<NameColorTable>,
    zone_names: Option<Res<crate::hud::zone_flash::ZoneNameResolver>>,
    short_names: Option<Res<ZoneShortNames>>,
    mut root_q: Query<(&PartyFrameRoot, &mut Node), Without<PartyRowsHost>>,
    mut title_q: Query<(&mut Text, &PartyTitle)>,
    mut marker_q: Query<&mut Node, (With<PartyTreasureFlag>, Without<PartyFrameRoot>)>,
    host_q: Query<(Entity, &PartyRowsHost, Option<&Children>)>,
    mut last_key: Local<Option<PartyContentKey>>,
    order: Option<Res<PartyRowOrder>>,
    command_text: Option<Res<OriginalCommandText>>,
) {
    let snap = &state.snapshot;
    let text_generation = command_text.as_ref().map_or(0, |text| text.generation());
    let restyled = settings.is_changed() || order.as_ref().is_some_and(|o| o.is_changed());
    if !restyled {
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
                && snap.self_monster == last.self_monster
                && text_generation == last.command_text_generation;
            if cheap_equal && !state.dirty {
                return;
            }
        }
    }
    let short_generation = short_names.as_ref().map_or(0, |t| t.generation);
    let key = party_content_key(snap, colors.generation(), short_generation, text_generation);
    if !restyled && Some(&key) == last_key.as_ref() {
        return;
    }
    *last_key = Some(key);

    let self_member = kuluu_render_core::snapshot::resolve_self(&snap.party, snap.self_char_id);
    let self_id = snap.self_char_id.or(self_member.map(|m| m.id));

    let mut windows = party_windows(&snap.party, self_id);
    if let Some(order) = order.as_deref() {
        // Stable, so members outside the order keep the server's.
        windows[0].sort_by_key(|m| order.position(m.id));
    }

    let solo = windows[0].len() <= 1;
    let self_in_party = self_member
        .map(|m| m.party_no != ffxi_proto::decode::NO_PARTY)
        .unwrap_or(false);

    let zoning = snap.stage == kuluu_snapshot::Stage::Zoning;
    for (root, mut node) in root_q.iter_mut() {
        let show = if zoning {
            false
        } else if root.party_no == 0 {
            true
        } else {
            !windows[root.party_no as usize].is_empty()
        };
        let display = if show { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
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
            // The reference alliance windows carry no title.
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
                    is_level_sync: false,
                    in_mog_house: false,
                };
                vec![&synthetic_self]
            } else {
                windows[host.party_no as usize].clone()
            };

        let alliance = host.party_no != 0;
        let monster_label = command_text
            .as_deref()
            .and_then(|text| monster_party_label(snap, text));
        commands.entity(host_entity).with_children(|host_cb| {
            for m in members {
                spawn_member_row(
                    host_cb,
                    m,
                    alliance,
                    &settings,
                    &colors,
                    zone_names.as_deref(),
                    short_names.as_deref(),
                    self_id,
                    monster_label.as_deref(),
                    snap,
                );
            }
        });
    }
}

/// Everything that affects row and title rendering, cheaply comparable.
/// Zone and stage are included: a zone-in forces the first default draw even
/// when the party list matches the last zone's (or is empty), and
/// Zoning<->InZone flips re-run the show/hide logic.
#[derive(Debug, Clone, PartialEq)]
pub struct PartyContentKey {
    self_char_id: Option<u32>,
    party: Vec<kuluu_snapshot::PartyMember>,
    char_name: Option<String>,
    treasure_nonempty: bool,
    zone_id: Option<u16>,
    stage: kuluu_snapshot::Stage,
    /// Bumped by the session on every zone change: after a zone transition
    /// the key differs even when the party data is byte-identical.
    zone_generation: u64,
    /// NameColorTable content version (0 until the reference table loads).
    /// The table can land after the first draw and its colours tint every
    /// row's name.
    name_color_generation: u64,
    zone_short_generation: u64,
    /// The own monster's party box name and the tables that spell it.
    self_monster: Option<kuluu_snapshot::SelfMonster>,
    command_text_generation: u64,
}

fn party_content_key(
    snap: &kuluu_snapshot::SceneSnapshot,
    name_color_generation: u64,
    zone_short_generation: u64,
    command_text_generation: u64,
) -> PartyContentKey {
    PartyContentKey {
        self_char_id: snap.self_char_id,
        party: snap.party.clone(),
        char_name: snap.char_name.clone(),
        treasure_nonempty: !snap.treasure_pool.is_empty(),
        zone_id: snap.zone_id,
        stage: snap.stage,
        zone_generation: snap.zone_generation,
        name_color_generation,
        zone_short_generation,
        self_monster: snap.self_monster,
        command_text_generation,
    }
}

/// The name a monster gives the own row, or `None` outside a monster or while
/// its species record is missing.
fn monster_party_label(
    snap: &kuluu_snapshot::SceneSnapshot,
    text: &OriginalCommandText,
) -> Option<String> {
    let name = snap.self_monster?.party_name?;
    let species = text.monster_species(name.species)?;
    Some(ffxi_dat::monipulator::monster_party_name(
        text.monster_name_words(),
        name.words,
        &species.name,
    ))
}

/// The name of one row. The own `PartyMember.name` is often None (the party
/// packet does not carry it), so the own row falls back to `char_name`; a
/// monster's party name replaces both.
fn member_name(
    m: &kuluu_snapshot::PartyMember,
    self_id: Option<u32>,
    char_name: Option<&str>,
    monster_label: Option<&str>,
) -> String {
    if Some(m.id) != self_id {
        return m.name.clone().unwrap_or_default();
    }
    monster_label
        .or_else(|| char_name.filter(|name| !name.is_empty()))
        .or(m.name.as_deref())
        .unwrap_or_default()
        .to_string()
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

/// Builds one member row, named by [`member_name`]. The name colour comes
/// from [`member_name_color`]. `alliance` marks a row of window B or C.
fn spawn_member_row(
    parent: &mut ChildSpawnerCommands,
    m: &kuluu_snapshot::PartyMember,
    alliance: bool,
    s: &PartyFrameSettings,
    colors: &NameColorTable,
    zone_names: Option<&crate::hud::zone_flash::ZoneNameResolver>,
    short_names: Option<&ZoneShortNames>,
    self_id: Option<u32>,
    monster_label: Option<&str>,
    snap: &kuluu_snapshot::SceneSnapshot,
) {
    let out_of_zone = member_out_of_zone(m, snap);
    let name = member_name(m, self_id, snap.char_name.as_deref(), monster_label);
    let zone_label = out_of_zone.then(|| {
        // Empty draws no zone line text: the member's zone is none.
        if m.zone_no == kuluu_snapshot::PARTY_ZONE_NOWHERE {
            return String::new();
        }
        short_names
            .and_then(|t| t.get(m.zone_no))
            .map(str::to_string)
            .unwrap_or_else(|| short_zone(m.zone_no, zone_names))
    });
    let name_color = member_name_color(colors, out_of_zone);
    spawn_row_ref(parent, m, alliance, s, name, name_color, zone_label);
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

/// The white disc on the alliance leader's row, drawn left of the yellow
/// party leader disc (docs/alliance-kick-leader-paired-observations-20261202.json).
#[derive(Component)]
pub struct AllianceLeaderMark;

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

/// Zone short names by zone id: file id 66, with the zones it leaves blank or
/// does not reach taken from the short area-name table
/// ([`ffxi_dat::zone_short_names::AREA_SHORT_NAMES_SUB_PATH`]). Empty until
/// the DAT root lands; party rows then fall back to a name-derived
/// abbreviation.
#[derive(Resource, Default)]
pub struct ZoneShortNames {
    names: Vec<String>,
    generation: u64,
}

impl ZoneShortNames {
    pub fn get(&self, zone_no: u16) -> Option<&str> {
        self.names
            .get(zone_no as usize)
            .map(String::as_str)
            .filter(|n| !n.is_empty())
    }
}

pub fn load_zone_short_names_system(
    mut table: ResMut<ZoneShortNames>,
    dat_root: Res<kuluu_render_ui::ui_element_atlas::UiElementDatRoot>,
    mut tried: Local<bool>,
) {
    if *tried {
        return;
    }
    let Some(root) = dat_root.0.as_ref() else {
        return;
    };
    *tried = true;
    use ffxi_dat::zone_short_names::{
        parse_zone_short_names, read_area_short_names, ZONE_SHORT_NAMES_FILE_ID,
    };
    let mut names = root
        .resolve(ZONE_SHORT_NAMES_FILE_ID)
        .ok()
        .and_then(|loc| std::fs::read(loc.path_under(root)).ok())
        .and_then(|bytes| parse_zone_short_names(&bytes))
        .unwrap_or_default();
    for (zone, name) in read_area_short_names(root).into_iter().enumerate() {
        match names.get_mut(zone) {
            Some(known) if known.is_empty() => *known = name,
            Some(_) => {}
            None => names.push(name),
        }
    }
    if names.is_empty() {
        warn!("zone short-name table unavailable; party rows abbreviate zone names");
        return;
    }
    info!(zones = names.len(), "loaded retail zone short names");
    table.names = names;
    table.generation += 1;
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
fn reference_name_budget(value: &str) -> usize {
    let advance = |size: f32| size * style::MONO_ADVANCE_EM;
    let content = style::space::PANEL_WIDTH.pt() - 2.0 - 2.0 * REF_PAD_X;
    let value_w = value.chars().count() as f32 * advance(style::text_size::VALUE.pt());
    let room = content - REF_MP_COLUMN - value_w - REF_NAME_VALUE_GAP_PX;
    (room / advance(style::text_size::NAME.pt()))
        .floor()
        .max(4.0) as usize
}

/// The reference row: name and HP value over the HP gauge, then the MP
/// numeral at the right end. An own-party row adds the MP gauge and, with
/// `/partyinfo showtp`, the TP numeral. An alliance row draws neither: the
/// reference alliance window shows only the HP gauge (kuluu-next-f6s0.26.3,
/// live pair 2026-12-16).
fn spawn_row_ref(
    parent: &mut ChildSpawnerCommands,
    m: &kuluu_snapshot::PartyMember,
    alliance: bool,
    s: &PartyFrameSettings,
    name_label: String,
    name_color: Color,
    zone_label: Option<String>,
) {
    let out_of_zone = zone_label.is_some();
    let mut row = parent.spawn((
        Node {
            position_type: PositionType::Relative,
            width: Val::Percent(100.0),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::FlexEnd,
            row_gap: pt(REF_BAR_GAP),
            ..default()
        },
        PartyRowTarget(m.id),
        Hovered::default(),
    ));
    row.with_children(super::treasure_roll::spawn_roll_slot);
    row.with_children(|row| {
        // The name line draws over the HP bar it overlaps, as on the reference.
        row.spawn((
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::FlexEnd,
                margin: UiRect::bottom(pt(if alliance {
                    -REF_NAME_BAR_TOUCH_PX
                } else {
                    -OWN_NAME_BAR_TOUCH_PX
                })),
                ..default()
            },
            ZIndex(1),
        ))
        .with_children(|line| {
            if !alliance {
                // Before the pointer, which draws over the mark.
                pick_columns::spawn_pick_columns(line, m);
            }
            line.spawn((PartyRowPointer(m.id), row_pointer_node()));
            let value = m.hp.to_string();
            style::spawn_outlined(
                line,
                Node {
                    flex_shrink: 1.0,
                    ..default()
                },
                RefRowText::Name,
                &reference_name(
                    &name_label,
                    reference_name_budget(if out_of_zone { ABSENT_VALUE } else { &value }),
                ),
                style::text_size::NAME.pt(),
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
                            right: pt(REF_MP_COLUMN),
                            bottom: pt(-REF_VALUE_DROP_PX),
                            ..default()
                        },
                        ..default()
                    },
                    RefRowText::Hp,
                    &value,
                    style::text_size::VALUE.pt(),
                    style::bar::hp_value_color(m.hp_pct),
                );
            }
        });
        // An out-of-zone member shows its zone, right-aligned, instead of
        // bars and values (kuluu-next-5te, party-layout-20261029 r-02).
        if let Some(zone) = zone_label {
            row.spawn(mark_line()).with_children(|line| {
                spawn_leader_marks(line, m, alliance);
                if zone.is_empty() {
                    return;
                }
                style::spawn_outlined(
                    line,
                    Node::default(),
                    RefRowText::Zone,
                    &format!("({zone})"),
                    style::text_size::NAME.pt(),
                    name_color,
                );
            });
            return;
        }
        // The HP line: the leader marks in the start slot, the gauge at the end.
        row.spawn(mark_line()).with_children(|line| {
            spawn_leader_marks(line, m, alliance);
            Gauge::new(GaugeKind::Hp, 1.0, m.hp_pct as f32)
                .margin(UiRect::right(pt(REF_HP_GAUGE_RIGHT_PX)))
                .spawn(line);
        });
        if alliance {
            style::spawn_outlined(
                row,
                Node {
                    margin: UiRect::right(pt(REF_HP_GAUGE_RIGHT_PX)),
                    ..default()
                },
                RefRowText::Mp,
                &m.mp.to_string(),
                style::text_size::VALUE.pt(),
                theme::TEXT,
            );
            return;
        }
        spawn_mp_line(row, m, s.show_tp);
    });
}

/// The line of the MP gauge and the two numerals that stand over it. The line
/// takes the gauge's height alone, and each numeral ends at its own column's
/// right edge, so a numeral's width or visibility moves nothing.
fn spawn_mp_line(row: &mut ChildSpawnerCommands, m: &kuluu_snapshot::PartyMember, show_tp: bool) {
    let height = GaugeKind::Mp.art().rows as f32 + REF_MP_GAUGE_DROP_PX;
    row.spawn(Node {
        display: Display::Grid,
        width: Val::Percent(100.0),
        grid_template_columns: vec![
            GridTrack::flex(1.0),
            GridTrack::rem(Length::points(REF_TP_RIGHT_PX - REF_HP_GAUGE_RIGHT_PX).rem()),
            GridTrack::rem(Length::points(REF_HP_GAUGE_RIGHT_PX).rem()),
        ],
        grid_template_rows: vec![GridTrack::rem(Length::points(height).rem())],
        ..default()
    })
    .with_children(|line| {
        line.spawn(Node {
            grid_row: GridPlacement::start(1),
            grid_column: GridPlacement::start_span(1, 3),
            justify_self: JustifySelf::End,
            align_self: AlignSelf::Start,
            ..default()
        })
        .with_children(|gauge| {
            Gauge::new(GaugeKind::Mp, 1.0, m.mp_pct as f32)
                .margin(UiRect::px(
                    0.0,
                    REF_MP_GAUGE_RIGHT_PX,
                    REF_MP_GAUGE_DROP_PX,
                    0.0,
                ))
                .spawn(gauge);
        });
        // The MP numeral ends where the HP gauge ends and overlaps the MP gauge.
        style::spawn_outlined(
            line,
            mp_numeral_node(2),
            RefRowText::Mp,
            &m.mp.to_string(),
            style::text_size::VALUE.pt(),
            theme::TEXT,
        );
        if show_tp {
            style::spawn_outlined(
                line,
                mp_numeral_node(1),
                RefRowText::Tp,
                &m.tp.to_string(),
                style::text_size::VALUE.pt(),
                tp_numeral_color(m.tp),
            );
        }
    });
}

/// A numeral in grid column `column` of the MP line, standing on its bottom
/// edge and reaching above it.
fn mp_numeral_node(column: i16) -> Node {
    Node {
        grid_row: GridPlacement::start(1),
        grid_column: GridPlacement::start(column),
        justify_self: JustifySelf::End,
        align_self: AlignSelf::End,
        margin: UiRect::bottom(pt(-REF_MP_DROP_PX)),
        ..default()
    }
}

/// A row line with the leader marks at its start and its content at its end.
fn mark_line() -> Node {
    Node {
        width: Val::Percent(100.0),
        flex_direction: FlexDirection::Row,
        align_items: AlignItems::Center,
        justify_content: JustifyContent::SpaceBetween,
        ..default()
    }
}

/// The leader marks, which a member in another zone keeps.
fn spawn_leader_marks(
    line: &mut ChildSpawnerCommands,
    m: &kuluu_snapshot::PartyMember,
    alliance: bool,
) {
    line.spawn(Node {
        flex_direction: FlexDirection::Row,
        margin: UiRect::left(pt(if alliance {
            0.0
        } else {
            OWN_LEADER_MARK_LEFT_PX
        })),
        ..default()
    })
    .with_children(|marks| {
        if m.is_alliance_leader {
            marks.spawn((AllianceLeaderMark, dot_node(ALLIANCE_LEADER_DOT)));
        }
        if m.is_party_leader {
            marks.spawn((PartyLeaderMark, dot_node(LEADER_DOT)));
        }
    });
}

fn dot_node(color: Color) -> (Node, BackgroundColor) {
    (
        Node {
            width: pt(5.0),
            height: pt(5.0),
            border_radius: BorderRadius::MAX,
            flex_shrink: 0.0,
            ..default()
        },
        BackgroundColor(color),
    )
}

/// A zone abbreviation from the resolved zone display name, for use before
/// the DAT short-name table loads; falls back to a stable "Z{id}" placeholder
/// when no name is known. Word slicing is char-based, so a multi-byte first
/// word cannot split a char boundary.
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

mod owned_art;
mod pick_columns;
#[cfg(test)]
mod tests;
