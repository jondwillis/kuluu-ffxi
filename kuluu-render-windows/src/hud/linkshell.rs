//! Linkshell presentation owned by its menu provider.

use bevy::ecs::system::EntityCommands;
use bevy::prelude::*;
use bevy::text::LetterSpacing;

use super::chrome::{self, menu_frame, PanelChrome};
use super::exchange_panes::cell_node;
use super::item_screen::CoversCompassClock;
use super::menu::DynamicMenu;
use super::menu_cell_art::{
    self, bare_cell, spawn_menu_cell, BareCell, MenuCellArt, MenuCellArtLoaded, MenuCellCursor,
    MenuCellFocus, FOCUS_TINT,
};
use super::menu_field::{self, MenuField, MenuFieldKind, MenuFieldPlugin};
use super::menu_list::{self, MenuList, MenuListRow, MenuListSet, RowText};
use super::menu_navigation::{MenuNavigationSet, MenuPageId, MenuProviders, MenuRoute};
use super::style::{self, space, text_size};
use super::typography::{CatalogueItalic, ProportionalFace};
use kuluu_render_ui::input_mode::{InputMode, MenuKind};

pub const ROOT_HELP: &str = "Set up and equip linkshell items.";
pub const EMPTY_HELP: &str = "Select a linkshell item.";
const EQUIPPED_TEXT: Color = Color::srgb_u8(128, 255, 160);
const EMPTY_TEXT: Color = Color::srgb_u8(255, 128, 160);
const SHELL_FILL: [u8; 3] = [151, 120, 109];
const SACK_FILL: [u8; 3] = [118, 96, 168];
const PEARL_FILL: [u8; 3] = [224, 214, 190];
/// The level each slider of the naming form starts at.
pub const DEFAULT_COLOUR_LEVEL: u8 = 7;
const SLIDER_FILLS: [[u8; 3]; 3] = [[208, 72, 72], [64, 168, 88], [72, 96, 216]];

// Sizes of the window head and naming form, measured on a 1280x720 reference
// frame.
const HEAD_HEIGHT: style::Length = style::Length::points(56.0);
/// Inside the frame's 1 px border.
const HEAD_PADDING_LEFT: style::Length = style::Length::points(7.0);
const HEAD_PADDING_RIGHT: style::Length = style::Length::points(5.0);
const HEAD_ICON: style::Length = style::Length::points(32.0);
const HEAD_GAP: style::Length = style::Length::points(2.0);
/// The group name stands farther from the icon than the form does.
const HEAD_NAME_INSET: style::Length = style::Length::points(22.0);
const SLIDER_ROW_HEIGHT: style::Length = style::Length::points(8.0);
const SLIDER_ROW_GAP: style::Length = style::Length::points(2.0);
const SLIDER_LABEL_WIDTH: style::Length = style::Length::points(8.0);
const SLIDER_LABEL_GAP: style::Length = style::Length::points(1.0);
const SLIDER_TRACK_WIDTH: style::Length = style::Length::points(72.0);
const SLIDER_TRACK_ALPHA: f32 = 0.3;
const SLIDER_TRACK_FOCUS_ALPHA: f32 = 0.45;
const OK_INSET: style::Length = style::Length::points(1.0);
const CANCEL_INSET: style::Length = style::Length::points(4.0);
/// The label cell of an item row, which sets the column of the group names.
const ITEM_KIND_WIDTH: style::Length = style::Length::points(153.0);
/// Room before a row's label for its icon.
const ROW_LABEL_INSET: style::Length = space::MARGIN;
/// The room left of a row's icon.
const ROW_ICON_LEFT: style::Length = space::GUTTER;

#[derive(Resource)]
pub struct LinkshellPresentationReady;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkshellItemView {
    pub kind: String,
    pub name: Option<String>,
    pub equipped: Option<usize>,
    /// The group colour as red, green and blue levels, each 0 to [`COLOUR_LEVEL_MAX`].
    pub colour: Option<[u8; 3]>,
}

/// The details of a member who hides them.
const HIDDEN_JOBS: &str = "[      /      ]";
/// The reference sets the spaces of [`HIDDEN_JOBS`] narrower than its letters.
const HIDDEN_JOBS_TRACKING: style::Length = style::Length::points(-1.0);

/// The blank form of a Link List job slot, one column wider than the party member list's.
const BLANK_LINK_JOB: &str = "      ";

/// One job of a Link List row: its code and a two-digit level ("WAR01"), or blank for
/// [`super::status_panel::job_slot_blank`].
fn link_job_field(job: u8, level: u8) -> String {
    if super::status_panel::job_slot_blank(job) {
        return BLANK_LINK_JOB.to_string();
    }
    format!("{}{level:02}", super::status_panel::job_abbrev(job))
}

/// The party state that colours a Link List name. The viewer's own party has no part in it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PartyStanding {
    #[default]
    Solo,
    InParty,
    Leader,
}

impl PartyStanding {
    /// White, cyan and yellow, as the reference drew the three states. The yellow and cyan are
    /// the shared name tokens of the search window, not samples of the Link List.
    fn name_color(self) -> Color {
        match self {
            Self::Solo => style::theme::TEXT,
            Self::InParty => style::theme::SEARCH_PARTY_NAME,
            Self::Leader => style::theme::SEARCH_SELF_NAME,
        }
    }
}

/// One row of the Link List page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkshellMemberView {
    /// Main and support job with levels and the race tag, such as
    /// `[WHM99/WHM49]Hum`. A member who hides their details shows `[ / ]`.
    pub jobs: String,
    /// Nation and nation rank of the badge after the details; none for a hidden member.
    pub emblem: Option<(u8, u8)>,
    pub name: String,
    /// The member's zone when it differs from the player's own; an empty cell otherwise.
    pub zone: Option<u16>,
    /// The member's rank in the listed shell: 1 Linkshell, 2 Pearlsack, 3 Linkpearl.
    pub rank: Option<u8>,
    /// Colours the name, on the cursor row too.
    pub standing: PartyStanding,
}

impl LinkshellMemberView {
    /// The row for one search-server entry. `own_zone` blanks the zone cell of a member in the player's zone.
    pub fn from_roster(row: &kuluu_snapshot::LinkshellRosterRow, own_zone: Option<u16>) -> Self {
        let shown = !row.anonymous;
        let jobs = match (shown, row.jobs, row.levels) {
            (true, Some((main, sub)), Some((main_level, sub_level))) => format!(
                "[{}/{}]{}",
                link_job_field(main, main_level),
                link_job_field(sub, sub_level),
                super::party_member_list::race_abbrev(row.race),
            ),
            _ => HIDDEN_JOBS.to_string(),
        };
        let emblem = match (shown, row.nation, row.nation_rank) {
            (true, Some(nation), Some(rank)) => Some((nation, rank)),
            _ => None,
        };
        Self {
            jobs,
            emblem,
            name: row.name.clone(),
            zone: row.zone.filter(|zone| Some(*zone) != own_zone),
            rank: row.linkshell_rank,
            standing: match (row.party_leader, row.in_party) {
                (true, _) => PartyStanding::Leader,
                (false, true) => PartyStanding::InParty,
                (false, false) => PartyStanding::Solo,
            },
        }
    }
}

#[derive(Resource, Default, Clone, Debug, PartialEq, Eq)]
pub struct LinkshellScreen {
    pub items: Vec<LinkshellItemView>,
    pub members: Vec<LinkshellMemberView>,
}

/// A page of the Linkshell route. Each page except the root belongs to one inventory index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkshellPage {
    Root,
    /// The action menu of one item.
    Actions(u8),
    Naming(u8),
    Members(u8),
    /// The menu of one Link List member. `key` is [`member_key`] of the row.
    MemberActions(u8, u32),
    DropConfirm(u8),
    /// The first question before the main linkshell item is dropped.
    DropShellFirst(u8),
    /// The second question before the main linkshell item is dropped.
    DropShellSecond(u8),
    /// The question before an item replaces the item in linkshell slot No.1, or No.2 when `true`.
    SwitchConfirm(u8, bool),
    /// The question before a Link List member is removed. `key` is [`member_key`] of the row.
    KickConfirm(u8, u32),
}

/// Page ids with this bit belong to member menus; their key sits above the index byte.
const MEMBER_ACTIONS_CLASS: u64 = 1 << 40;
/// Page ids with this bit belong to kick questions, keyed like member menus.
const KICK_CONFIRM_CLASS: u64 = 1 << 41;

/// Identity of a Link List row inside one roster: the member's character id,
/// or a position past the id range when the server sent none.
pub fn member_key(id: Option<u32>, position: usize) -> u32 {
    id.unwrap_or((1 << 24) | position as u32)
}

impl LinkshellPage {
    /// Whether the Link List rows stay drawn on this page.
    pub fn shows_members(self) -> bool {
        matches!(
            self,
            Self::Members(_) | Self::MemberActions(..) | Self::KickConfirm(..)
        )
    }

    pub fn id(self) -> MenuPageId {
        let (class, index) = match self {
            Self::Root => return MenuPageId::ROOT,
            Self::Actions(index) => (1, index),
            Self::Naming(index) => (2, index),
            Self::Members(index) => (3, index),
            Self::MemberActions(index, key) => {
                return MenuPageId(MEMBER_ACTIONS_CLASS | u64::from(key) << 8 | u64::from(index))
            }
            Self::KickConfirm(index, key) => {
                return MenuPageId(KICK_CONFIRM_CLASS | u64::from(key) << 8 | u64::from(index))
            }
            Self::DropConfirm(index) => (4, index),
            Self::DropShellFirst(index) => (7, index),
            Self::DropShellSecond(index) => (8, index),
            Self::SwitchConfirm(index, false) => (5, index),
            Self::SwitchConfirm(index, true) => (6, index),
        };
        MenuPageId(class << 8 | u64::from(index))
    }

    pub fn from_id(page: MenuPageId) -> Option<Self> {
        if page == MenuPageId::ROOT {
            return Some(Self::Root);
        }
        let index = u8::try_from(page.0 & 0xFF).ok()?;
        if page.0 & (MEMBER_ACTIONS_CLASS | KICK_CONFIRM_CLASS) != 0 {
            let key = u32::try_from(page.0 >> 8 & 0xFFFF_FFFF).ok()?;
            return match page.0 >> 40 {
                1 => Some(Self::MemberActions(index, key)),
                2 => Some(Self::KickConfirm(index, key)),
                _ => None,
            };
        }
        match page.0 >> 8 {
            1 => Some(Self::Actions(index)),
            2 => Some(Self::Naming(index)),
            3 => Some(Self::Members(index)),
            4 => Some(Self::DropConfirm(index)),
            5 => Some(Self::SwitchConfirm(index, false)),
            6 => Some(Self::SwitchConfirm(index, true)),
            7 => Some(Self::DropShellFirst(index)),
            8 => Some(Self::DropShellSecond(index)),
            _ => None,
        }
    }

    pub fn kind(self) -> MenuKind {
        MenuKind::Provided {
            route: MenuRoute::Linkshell,
            page: self.id(),
        }
    }

    /// The Linkshell page a menu level shows, if any.
    pub fn of(kind: MenuKind) -> Option<Self> {
        match kind {
            MenuKind::Provided {
                route: MenuRoute::Linkshell,
                page,
            } => Self::from_id(page),
            _ => None,
        }
    }
}

/// The focus stops of the naming form, in the order of its provider rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NamingField {
    Name,
    Red,
    Green,
    Blue,
    Ok,
    Cancel,
}

impl NamingField {
    pub const ALL: [Self; 6] = [
        Self::Name,
        Self::Red,
        Self::Green,
        Self::Blue,
        Self::Ok,
        Self::Cancel,
    ];

    pub fn at(cursor: usize) -> Option<Self> {
        Self::ALL.get(cursor).copied()
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Red => "R",
            Self::Green => "G",
            Self::Blue => "B",
            Self::Ok => "OK",
            Self::Cancel => "Cancel",
        }
    }

    pub fn help(self) -> &'static str {
        match self {
            Self::Name => "Give a name to the linkshell group. Once set it cannot be changed.",
            Self::Red | Self::Green | Self::Blue => "Set linkshell group color.",
            Self::Ok => "Name linkshell group with these settings.",
            Self::Cancel => "Cancel naming.",
        }
    }

    /// The colour channel a slider stop adjusts.
    pub fn channel(self) -> Option<usize> {
        match self {
            Self::Red => Some(0),
            Self::Green => Some(1),
            Self::Blue => Some(2),
            _ => None,
        }
    }
}

/// The highest of the 16 colour levels.
pub const COLOUR_LEVEL_MAX: u8 = 15;
pub const NAME_LETTER_LIMIT: usize = 20;

/// What the mouse does on a stop of the naming form. The input owner applies it.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct NamingPointer {
    pub field: NamingField,
    /// A primary press and release both landed on the stop; otherwise the pointer moved onto it.
    pub clicked: bool,
}

/// What the player has entered in the naming form.
#[derive(Resource, Clone, Debug, PartialEq, Eq)]
pub struct LinkshellNamingForm {
    pub name: String,
    pub editing: bool,
    /// Red, green and blue, each 0 to [`COLOUR_LEVEL_MAX`].
    pub levels: [u8; 3],
    /// The level to restore when the player cancels a slider adjustment.
    pub adjusting: Option<u8>,
}

impl Default for LinkshellNamingForm {
    fn default() -> Self {
        Self {
            name: String::new(),
            editing: false,
            levels: [DEFAULT_COLOUR_LEVEL; 3],
            adjusting: None,
        }
    }
}

#[derive(Component)]
struct NamingFormRoot;

#[derive(Component)]
struct NamingCell(NamingField);

#[derive(Component)]
struct NamingName {
    italic: bool,
}

#[derive(Component)]
struct NamingFill(usize);

#[derive(Component)]
struct NamingSliderLabel(usize);

#[derive(Component)]
struct NamingTrack(usize);

/// The caption of OK or Cancel, shown only where no art draws it.
#[derive(Component)]
struct NamingButtonLabel(NamingField);

#[derive(Component)]
struct HeldLinkshellSurface;

#[derive(Component)]
struct HeldLinkshellHeader;

#[derive(Component)]
struct HeldLinkshellList;

#[derive(Clone, Copy, PartialEq, Eq)]
enum IconKind {
    Shell,
    Sack,
    Pearl,
}

impl IconKind {
    /// The icon of a Link List member's rank. The reference gives a member
    /// with no rank, or one above 3, the holder's icon,
    /// as read from its Link List row code.
    fn of_rank(rank: Option<u8>) -> Self {
        match rank {
            Some(2) => Self::Sack,
            Some(3) => Self::Pearl,
            _ => Self::Shell,
        }
    }

    fn shows(self, kind: &str) -> bool {
        match self {
            Self::Shell => matches!(kind, "New Linkshell" | "Linkshell"),
            Self::Sack => kind == "Pearlsack",
            Self::Pearl => kind == "Linkpearl",
        }
    }

    /// The fill at the default colour levels. A Pearlsack does not take the group colour.
    fn fill(self) -> [u8; 3] {
        match self {
            Self::Shell => SHELL_FILL,
            Self::Sack => SACK_FILL,
            Self::Pearl => PEARL_FILL,
        }
    }
}

/// Scales an icon fill by the group colour. The default levels keep the fill.
fn tinted(fill: [u8; 3], levels: [u8; 3]) -> [u8; 3] {
    std::array::from_fn(|channel| {
        let scaled = u16::from(fill[channel]) * u16::from(levels[channel].min(COLOUR_LEVEL_MAX))
            / u16::from(DEFAULT_COLOUR_LEVEL);
        scaled.min(255) as u8
    })
}

#[derive(Component)]
struct HeldIcon {
    row: Option<usize>,
    kind: IconKind,
}

/// The square of an unused Link List row.
#[derive(Component)]
struct EmptyMemberCell(usize);

/// Cells of one Link List page: members, then empty squares.
const MEMBER_CELLS: usize = 10;

#[derive(Component)]
struct SlotTwoBadge(usize);

/// The cells a Link List row draws over its cursor bar, by row.
#[derive(Component, Clone, Copy)]
struct MemberCell {
    row: usize,
    part: MemberPart,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MemberPart {
    /// The job and race details.
    Jobs,
    /// The nation badge; its child text is the rank.
    Emblem,
    Name,
    Zone,
}

/// The job text cell holds its longest text, `[WHM99/WHM49]Hum`, in the fixed-pitch face.
const JOBS_WIDTH: style::Length = MEMBER_TEXT.times(10.0);
/// Room before each cell that follows the job text.
const MEMBER_GAP: style::Length = menu_list::ROW_END;
/// Room for a name of ten letters.
const NAME_WIDTH: style::Length = style::Length::points(84.0);
const EMBLEM_SIZE: style::Length = style::Length::points(14.0);
const MEMBER_TEXT: style::Length = style::Length::points(11.0);

#[derive(Component)]
struct EmptyLinkshellSurface;

pub struct LinkshellPresentationPlugin;

impl Plugin for LinkshellPresentationPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<menu_list::MenuListPlugin>() {
            app.add_plugins(menu_list::MenuListPlugin);
        }
        if !app.is_plugin_added::<menu_cell_art::MenuCellArtPlugin>() {
            app.add_plugins(menu_cell_art::MenuCellArtPlugin);
        }
        if !app.is_plugin_added::<MenuFieldPlugin>() {
            app.add_plugins(MenuFieldPlugin);
        }
        app.insert_resource(LinkshellPresentationReady)
            .init_resource::<LinkshellScreen>()
            .init_resource::<LinkshellNamingForm>()
            .add_message::<NamingPointer>()
            .add_message::<bevy::picking::events::PointerClick>()
            .add_systems(
                Update,
                (
                    update_surface,
                    naming_pointer,
                    (update_held_surface, update_member_cells, update_naming_form)
                        .chain()
                        .before(MenuListSet),
                )
                    .after(MenuNavigationSet::Presentation)
                    .before(super::chrome::apply_panel_chrome),
            );
    }
}

fn update_surface(
    mut commands: Commands,
    mode: Option<Res<InputMode>>,
    dynamic: Option<Res<DynamicMenu>>,
    surfaces: Query<Entity, With<EmptyLinkshellSurface>>,
) {
    let kind = MenuKind::Provided {
        route: MenuRoute::Linkshell,
        page: MenuPageId::ROOT,
    };
    let active = mode.as_deref().is_some_and(|mode| {
        matches!(mode.menu_presentation(), InputMode::Menu(stack) if stack.current().is_some_and(|level| level.kind == kind))
    }) && dynamic
        .as_ref()
        .is_some_and(|dynamic| {
            dynamic
                .provider_projection(kind)
                .is_some_and(|projection| projection.rows.is_empty())
        });
    if !active {
        for entity in &surfaces {
            commands.entity(entity).despawn();
        }
        return;
    }
    if !surfaces.is_empty() {
        return;
    }
    let (mut header, header_fill, header_border) = menu_frame();
    header.width = Val::Percent(100.0);
    header.flex_direction = FlexDirection::Row;
    header.min_height = space::TOP_ROW.times(1.75).val();
    header.align_items = AlignItems::Center;
    header.column_gap = space::MARGIN.times(1.5).val();
    header.padding = UiRect::all(space::GUTTER.times(2.0).val());
    let (mut body, body_fill, body_border) = menu_frame();
    body.width = Val::Percent(100.0);
    body.flex_grow = 1.0;
    body.padding = UiRect::all(space::MARGIN.times(2.0).val());
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            EmptyLinkshellSurface,
            Node {
                position_type: PositionType::Absolute,
                left: space::MARGIN.val(),
                top: space::BELOW_TOP_ROW.val(),
                width: space::PANEL_WIDTH.times(3.25).val(),
                height: space::PANEL_WIDTH.times(2.2).val(),
                flex_direction: FlexDirection::Column,
                row_gap: space::GUTTER.val(),
                ..default()
            },
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|root| {
            root.spawn((header, header_fill, header_border))
                .with_children(|row| {
                    row.spawn(bare_cell(
                        Node {
                            width: HEAD_ICON.val(),
                            height: HEAD_ICON.val(),
                            border: UiRect::all(space::GUTTER.val()),
                            ..default()
                        },
                        BareCell::default(),
                    ));
                    row.spawn((
                        Text::new("No linkshell items equipped."),
                        TextLayout::no_wrap(),
                        style::text_outline(),
                        style::text_font(text_size::BODY),
                        TextColor(EMPTY_TEXT),
                    ));
                });
            root.spawn((body, body_fill, body_border))
                .with_children(|body| {
                    body.spawn((
                        Text::new("No linkshell items in inventory."),
                        TextLayout::no_wrap(),
                        style::text_outline(),
                        style::text_font(text_size::BODY),
                        TextColor(EMPTY_TEXT),
                    ));
                });
        });
}

fn spawn_shell_icon(
    parent: &mut ChildSpawnerCommands,
    size: Val,
    overlay: bool,
    row: Option<usize>,
) {
    parent
        .spawn((
            HeldIcon {
                row,
                kind: IconKind::Shell,
            },
            Node {
                display: Display::None,
                position_type: if overlay {
                    PositionType::Absolute
                } else {
                    PositionType::Relative
                },
                left: if overlay {
                    ROW_ICON_LEFT.val()
                } else {
                    Val::Auto
                },
                width: size,
                height: size,
                align_items: AlignItems::Stretch,
                justify_content: JustifyContent::SpaceEvenly,
                padding: UiRect::all(space::GUTTER.val()),
                border: UiRect::all(space::GUTTER.times(0.5).val()),
                border_radius: BorderRadius::all(Val::Percent(45.0)),
                ..default()
            },
            BackgroundColor(style::bar::rgb(SHELL_FILL)),
            BorderColor::all(Color::srgb_u8(221, 202, 181)),
        ))
        .with_children(|shell| {
            for _ in 0..3 {
                shell.spawn((
                    Node {
                        width: Val::Percent(8.0),
                        height: Val::Percent(100.0),
                        ..default()
                    },
                    BackgroundColor(Color::srgb_u8(224, 205, 186)),
                ));
            }
            if let Some(row) = row {
                spawn_slot_two_badge(shell, row);
            }
        });
}

fn spawn_slot_two_badge(icon: &mut ChildSpawnerCommands, row: usize) {
    icon.spawn((
        SlotTwoBadge(row),
        Node {
            display: Display::None,
            position_type: PositionType::Absolute,
            right: Val::ZERO,
            top: Val::ZERO,
            ..default()
        },
        Text::new("2"),
        style::text_font(text_size::SMALL),
        style::text_outline(),
        TextColor(style::theme::TEXT),
    ));
}

/// A round icon for a Pearlsack (`IconKind::Sack`) or a Linkpearl.
fn spawn_round_icon(
    parent: &mut ChildSpawnerCommands,
    kind: IconKind,
    size: Val,
    overlay: bool,
    row: Option<usize>,
) {
    let sack = kind == IconKind::Sack;
    let mut icon = parent.spawn((
        HeldIcon { row, kind },
        Node {
            display: Display::None,
            position_type: if overlay {
                PositionType::Absolute
            } else {
                PositionType::Relative
            },
            left: if overlay {
                ROW_ICON_LEFT.val()
            } else {
                Val::Auto
            },
            width: size,
            height: size,
            border: UiRect::all(space::GUTTER.times(0.5).val()),
            border_radius: if sack {
                BorderRadius::new(
                    Val::Percent(25.0),
                    Val::Percent(25.0),
                    Val::Percent(50.0),
                    Val::Percent(50.0),
                )
            } else {
                BorderRadius::all(Val::Percent(50.0))
            },
            ..default()
        },
        BackgroundColor(style::bar::rgb(kind.fill())),
        BorderColor::all(Color::srgb_u8(255, 245, 210)),
    ));
    if let Some(row) = row {
        icon.with_children(|icon| spawn_slot_two_badge(icon, row));
    }
}

fn spawn_empty_member_cell(parent: &mut ChildSpawnerCommands, slot: usize) {
    parent.spawn((
        EmptyMemberCell(slot),
        bare_cell(
            Node {
                display: Display::None,
                position_type: PositionType::Absolute,
                left: ROW_ICON_LEFT.val(),
                width: space::TOP_ROW.times(0.5).val(),
                height: space::TOP_ROW.times(0.5).val(),
                border: UiRect::all(space::GUTTER.times(0.5).val()),
                ..default()
            },
            BareCell::default(),
        ),
    ));
}

/// The open Linkshell page and the item-list cursor beneath it.
fn open_page(mode: Option<&InputMode>) -> Option<(LinkshellPage, usize, usize)> {
    let InputMode::Menu(stack) = mode?.menu_presentation() else {
        return None;
    };
    let level = stack.current()?;
    let page = LinkshellPage::of(level.kind)?;
    let root = stack
        .levels
        .iter()
        .find(|level| level.kind == LinkshellPage::Root.kind())?;
    // A member menu and its kick question keep the member row they opened from marked.
    let cursor = match page {
        LinkshellPage::MemberActions(..) | LinkshellPage::KickConfirm(..) => {
            stack
                .levels
                .iter()
                .find(|level| {
                    matches!(
                        LinkshellPage::of(level.kind),
                        Some(LinkshellPage::Members(_))
                    )
                })?
                .cursor
        }
        _ => level.cursor,
    };
    Some((page, cursor, root.cursor))
}

/// Reports what the mouse does on the naming form. It follows the menu rule observed on other
/// windows: pointing moves the focus and a release activates (docs/pointer-hover-observations.md).
fn naming_pointer(
    mode: Option<Res<InputMode>>,
    cells: Query<(Entity, &NamingCell, &bevy::picking::hover::Hovered)>,
    targets: Query<&NamingCell>,
    mut hover: super::list_hover::ListHover,
    mut clicks: MessageReader<bevy::picking::events::PointerClick>,
    parents: Query<&ChildOf>,
    mut out: MessageWriter<NamingPointer>,
) {
    let pointed = hover.take(cells.iter().map(|(entity, _, over)| (entity, over.0)));
    let clicked = super::primary_clicked_rows(&mut clicks, &targets, &parents);
    if !matches!(
        open_page(mode.as_deref()),
        Some((LinkshellPage::Naming(_), ..))
    ) {
        return;
    }
    if let Some((_, cell, _)) = pointed.and_then(|entity| cells.get(entity).ok()) {
        out.write(NamingPointer {
            field: cell.0,
            clicked: false,
        });
    }
    for cell in clicked {
        out.write(NamingPointer {
            field: cell.0,
            clicked: true,
        });
    }
}

fn spawn_naming_form(parent: &mut ChildSpawnerCommands) {
    let label = |text: &str| {
        (
            Text::new(text),
            TextLayout::no_wrap(),
            style::text_font(text_size::SMALL),
            style::text_outline(),
            TextColor(style::theme::TEXT),
        )
    };
    parent
        .spawn((
            NamingFormRoot,
            Node {
                display: Display::None,
                flex_grow: 1.0,
                align_items: AlignItems::Center,
                ..default()
            },
        ))
        .with_children(|form| {
            let (state, mut node, fill, edge) = menu_field::field(MenuFieldKind::Text);
            node.flex_grow = 1.0;
            node.height = menu_field::FIELD_HEIGHT.val();
            node.padding = UiRect::left(menu_field::FIELD_INSET.val());
            let name_cell = (
                NamingCell(NamingField::Name),
                bevy::picking::hover::Hovered::default(),
            );
            form.spawn((name_cell, state, node, fill, edge))
                .with_children(|name| {
                    name.spawn((NamingName { italic: false }, Node::default(), label("")));
                    name.spawn((
                        NamingName { italic: true },
                        CatalogueItalic,
                        Node::default(),
                        label(""),
                    ));
                    menu_field::spawn_pointer(name);
                });
            form.spawn(Node {
                flex_direction: FlexDirection::Column,
                row_gap: SLIDER_ROW_GAP.val(),
                margin: UiRect::left(HEAD_GAP.val()),
                ..default()
            })
            .with_children(|sliders| {
                for (channel, field) in [NamingField::Red, NamingField::Green, NamingField::Blue]
                    .into_iter()
                    .enumerate()
                {
                    let (state, mut node, fill, edge) = menu_field::field(MenuFieldKind::Label);
                    node.height = SLIDER_ROW_HEIGHT.val();
                    node.column_gap = SLIDER_LABEL_GAP.val();
                    let cell = (NamingCell(field), bevy::picking::hover::Hovered::default());
                    sliders
                        .spawn((cell, state, node, fill, edge))
                        .with_children(|slider| {
                            slider.spawn((
                                NamingSliderLabel(channel),
                                Node {
                                    width: SLIDER_LABEL_WIDTH.val(),
                                    ..default()
                                },
                                label(field.label()),
                            ));
                            slider
                                .spawn((
                                    NamingTrack(channel),
                                    Node {
                                        width: SLIDER_TRACK_WIDTH.val(),
                                        height: SLIDER_ROW_HEIGHT.val(),
                                        ..default()
                                    },
                                    BackgroundColor(
                                        style::theme::TEXT.with_alpha(SLIDER_TRACK_ALPHA),
                                    ),
                                ))
                                .with_children(|track| {
                                    track.spawn((
                                        NamingFill(channel),
                                        Node {
                                            height: Val::Percent(100.0),
                                            ..default()
                                        },
                                        BackgroundColor(style::bar::rgb(SLIDER_FILLS[channel])),
                                    ));
                                });
                            menu_field::spawn_pointer(slider);
                        });
                }
            });
            for (field, art, inset) in [
                (NamingField::Ok, MenuCellArt::Ok, OK_INSET),
                (NamingField::Cancel, MenuCellArt::Cancel, CANCEL_INSET),
            ] {
                let mut node = cell_node();
                node.margin = UiRect::left(inset.val());
                let cell = (NamingCell(field), bevy::picking::hover::Hovered::default());
                spawn_menu_cell(form, cell, art, node, |button| {
                    button.spawn((NamingButtonLabel(field), label(field.label())));
                });
            }
        });
}

fn set_display(node: &mut Mut<Node>, show: bool) {
    let display = if show { Display::Flex } else { Display::None };
    if node.display != display {
        node.display = display;
    }
}

/// Shows the naming form in the window head in place of the selected item's name.
fn update_naming_form(
    mode: Option<Res<InputMode>>,
    form: Res<LinkshellNamingForm>,
    screen: Res<LinkshellScreen>,
    mut nodes: ParamSet<(
        Query<&mut Node, With<NamingFormRoot>>,
        Query<&mut Node, With<HeldLinkshellHeader>>,
        Query<(&NamingFill, &mut Node)>,
        Query<(&NamingName, &mut Node, &mut Text)>,
        Query<(&NamingButtonLabel, &mut Text)>,
    )>,
    mut fields: Query<(&NamingCell, &mut MenuField)>,
    mut buttons: Query<(
        &NamingCell,
        &mut MenuCellFocus,
        &mut MenuCellCursor,
        Has<MenuCellArtLoaded>,
    )>,
    mut slider_labels: Query<(&NamingSliderLabel, &mut TextColor)>,
    mut tracks: Query<(&NamingTrack, &mut BackgroundColor), Without<HeldIcon>>,
    mut icons: Query<(&HeldIcon, &mut BackgroundColor)>,
) {
    let page = open_page(mode.as_deref());
    let list_cursor = page.map_or(0, |(_, _, cursor)| cursor);
    let focus = match page {
        Some((LinkshellPage::Naming(_), cursor, _)) => NamingField::at(cursor),
        _ => None,
    };
    for mut node in &mut nodes.p0() {
        set_display(&mut node, focus.is_some());
    }
    for mut node in &mut nodes.p1() {
        set_display(&mut node, focus.is_none());
    }
    for (icon, mut fill) in &mut icons {
        let levels = match (icon.row, focus) {
            (None, Some(_)) => Some(form.levels),
            (row, _) => screen
                .items
                .get(row.unwrap_or(list_cursor))
                .and_then(|item| item.colour),
        };
        let levels = levels
            .filter(|_| icon.kind != IconKind::Sack)
            .unwrap_or([DEFAULT_COLOUR_LEVEL; 3]);
        let want = style::bar::rgb(tinted(icon.kind.fill(), levels));
        if fill.0 != want {
            fill.0 = want;
        }
    }
    // Runs for a closed form too, so no pointer stays on a hidden box.
    for (cell, mut field) in &mut fields {
        let focused = focus == Some(cell.0);
        // The reference draws no pointer at the lit name box, where it would
        // stand on the shell icon.
        MenuField::set(&mut field, focused, focused && cell.0 != NamingField::Name);
    }
    for (cell, mut cell_focus, mut cursor, _) in &mut buttons {
        let focused = focus == Some(cell.0);
        let want = MenuCellFocus(focused);
        if *cell_focus != want {
            *cell_focus = want;
        }
        let want = if focused {
            MenuCellCursor::Side
        } else {
            MenuCellCursor::Hidden
        };
        if *cursor != want {
            *cursor = want;
        }
    }
    let Some(focus) = focus else {
        return;
    };
    let art_drawn: Vec<NamingField> = buttons
        .iter()
        .filter(|(.., loaded)| *loaded)
        .map(|(cell, ..)| cell.0)
        .collect();
    for (caption, mut text) in &mut nodes.p4() {
        let want = if art_drawn.contains(&caption.0) {
            ""
        } else {
            caption.0.label()
        };
        if text.0 != want {
            text.0 = want.to_owned();
        }
    }
    for (label, mut color) in &mut slider_labels {
        let want = match (focus.channel() == Some(label.0), form.adjusting) {
            (true, Some(_)) => style::theme::CURSOR,
            (true, None) => FOCUS_TINT,
            (false, _) => style::theme::CHANNEL_LETTERS[label.0],
        };
        if color.0 != want {
            color.0 = want;
        }
    }
    for (track, mut fill) in &mut tracks {
        let want = if focus.channel() == Some(track.0) {
            FOCUS_TINT.with_alpha(SLIDER_TRACK_FOCUS_ALPHA)
        } else {
            style::theme::TEXT.with_alpha(SLIDER_TRACK_ALPHA)
        };
        if fill.0 != want {
            fill.0 = want;
        }
    }
    for (fill, mut node) in &mut nodes.p2() {
        let width = Val::Percent(
            f32::from(form.levels[fill.0].min(COLOUR_LEVEL_MAX)) * 100.0
                / f32::from(COLOUR_LEVEL_MAX),
        );
        if node.width != width {
            node.width = width;
        }
    }
    for (name, mut node, mut text) in &mut nodes.p3() {
        // The name is upright with a caret during entry and italic once entered.
        set_display(&mut node, name.italic != form.editing);
        let want = if form.editing {
            format!("{}|", form.name)
        } else {
            form.name.clone()
        };
        if text.0 != want {
            text.0 = want;
        }
    }
}

fn update_held_surface(
    mut commands: Commands,
    mode: Option<Res<InputMode>>,
    providers: Option<Res<MenuProviders>>,
    screen: Res<LinkshellScreen>,
    surfaces: Query<(Entity, Has<CoversCompassClock>), With<HeldLinkshellSurface>>,
    mut lists: Query<(&mut MenuList, &mut Node, &mut PanelChrome), With<HeldLinkshellList>>,
    mut headers: Query<&mut Text, With<HeldLinkshellHeader>>,
    mut icons: Query<(&HeldIcon, &mut Node), (Without<HeldLinkshellList>, Without<SlotTwoBadge>)>,
    mut badges: Query<(&SlotTwoBadge, &mut Node), (Without<HeldLinkshellList>, Without<HeldIcon>)>,
    mut empty_cells: Query<
        (&EmptyMemberCell, &mut Node),
        (
            Without<HeldLinkshellList>,
            Without<HeldIcon>,
            Without<SlotTwoBadge>,
        ),
    >,
) {
    let projection = providers
        .as_ref()
        .and_then(|providers| providers.projection(MenuRoute::Linkshell, MenuPageId::ROOT));
    let active = open_page(mode.as_deref())
        .zip(projection)
        .filter(|(_, projection)| !projection.rows.is_empty());
    let Some(((page, page_cursor, cursor), projection)) = active else {
        for (entity, _) in &surfaces {
            commands.entity(entity).despawn();
        }
        return;
    };
    let members = page.shows_members();
    // The Link List hides the compass and clock; the item list leaves them.
    for (entity, covers) in &surfaces {
        if members && !covers {
            commands.entity(entity).insert(CoversCompassClock);
        } else if !members && covers {
            commands.entity(entity).remove::<CoversCompassClock>();
        }
    }
    if surfaces.is_empty() {
        let (mut header, header_fill, header_border) = menu_frame();
        header.width = Val::Percent(100.0);
        header.min_height = HEAD_HEIGHT.val();
        header.flex_direction = FlexDirection::Row;
        header.align_items = AlignItems::Center;
        header.column_gap = HEAD_GAP.val();
        header.padding = UiRect {
            left: HEAD_PADDING_LEFT.val(),
            right: HEAD_PADDING_RIGHT.val(),
            ..default()
        };
        let (list, mut body, fill, border) = menu_list::frame();
        body.width = Val::Percent(100.0);
        body.flex_grow = 1.0;
        commands
            .spawn((
                kuluu_render_core::components::InGameEntity,
                HeldLinkshellSurface,
                Node {
                    position_type: PositionType::Absolute,
                    left: space::MARGIN.val(),
                    top: space::BELOW_TOP_ROW.val(),
                    width: menu_field::FORM_WIDTH.val(),
                    height: space::PANEL_WIDTH.times(2.2).val(),
                    flex_direction: FlexDirection::Column,
                    row_gap: space::GUTTER.val(),
                    ..default()
                },
                GlobalZIndex(style::WINDOW_Z),
            ))
            .with_children(|root| {
                root.spawn((header, header_fill, header_border))
                    .with_children(|row| {
                        spawn_shell_icon(row, HEAD_ICON.val(), false, None);
                        for kind in [IconKind::Sack, IconKind::Pearl] {
                            spawn_round_icon(row, kind, HEAD_ICON.val(), false, None);
                        }
                        row.spawn((
                            HeldLinkshellHeader,
                            Node {
                                margin: UiRect::left(HEAD_NAME_INSET.val()),
                                ..default()
                            },
                            Text::new(""),
                            style::text_font(text_size::BODY),
                            style::text_outline(),
                            TextColor(style::theme::TEXT),
                            ProportionalFace,
                        ));
                        spawn_naming_form(row);
                    });
                root.spawn((HeldLinkshellList, RowText::Named, list, body, fill, border))
                    .with_children(|list| {
                        let slot_marks = |row: &mut EntityCommands, slot: usize| {
                            row.with_children(|children| {
                                spawn_shell_icon(
                                    children,
                                    space::TOP_ROW.times(0.5).val(),
                                    true,
                                    Some(slot),
                                );
                                for kind in [IconKind::Sack, IconKind::Pearl] {
                                    spawn_round_icon(
                                        children,
                                        kind,
                                        space::TOP_ROW.times(0.5).val(),
                                        true,
                                        Some(slot),
                                    );
                                }
                                spawn_empty_member_cell(children, slot);
                            });
                        };
                        menu_list::spawn_filled_slots(
                            list,
                            RowText::Named,
                            15,
                            spawn_member_cells,
                            slot_marks,
                        );
                    });
            });
        return;
    }
    // A menu or form of the cursor row takes input from the list and its cursor bar.
    let takes_input = matches!(page, LinkshellPage::Root | LinkshellPage::Members(_));
    let want = if members {
        MenuList {
            rows: (0..screen.members.len().max(MEMBER_CELLS))
                .map(|_| member_row())
                .collect(),
            cursor: takes_input.then_some(page_cursor),
            focused: takes_input,
            ..default()
        }
    } else {
        MenuList {
            rows: projection
                .rows
                .iter()
                .zip(&screen.items)
                .map(|(entry, item)| MenuListRow {
                    note: item.name.clone(),
                    enabled: entry.enabled,
                    leading_icon: true,
                    label_inset: Some(ROW_LABEL_INSET),
                    label_width: Some(ITEM_KIND_WIDTH),
                    label_tint: item.equipped.map(|_| EQUIPPED_TEXT),
                    detail_column: item.name.is_some(),
                    ..MenuListRow::new(&entry.label)
                })
                .collect(),
            cursor: takes_input.then_some(cursor),
            focused: takes_input && !matches!(mode.as_deref(), Some(InputMode::Chat(_))),
            ..default()
        }
    };
    for (mut list, mut node, mut body) in &mut lists {
        chrome::set_menu_focus(&mut body, takes_input);
        menu_list::present_with_min_width(
            &mut node,
            &mut list,
            Some(want.clone()),
            menu_field::FORM_WIDTH.val(),
        );
    }
    for (icon, mut node) in &mut icons {
        let want = match icon.row {
            None => screen
                .items
                .get(cursor)
                .is_some_and(|item| icon.kind.shows(&item.kind)),
            Some(row) if members => screen
                .members
                .get(row)
                .is_some_and(|member| IconKind::of_rank(member.rank) == icon.kind),
            Some(row) => screen
                .items
                .get(row)
                .is_some_and(|item| icon.kind.shows(&item.kind)),
        };
        let display = if want { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
    }
    for (cell, mut node) in &mut empty_cells {
        let show = members && (screen.members.len()..MEMBER_CELLS).contains(&cell.0);
        let display = if show { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
    }
    for (badge, mut node) in &mut badges {
        let show = !members
            && screen
                .items
                .get(badge.0)
                .is_some_and(|item| item.equipped == Some(1));
        let display = if show { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
    }
    let detail = screen
        .items
        .get(cursor)
        .and_then(|item| item.name.as_deref())
        .unwrap_or("");
    for mut header in &mut headers {
        if header.0 != detail {
            header.0 = detail.to_owned();
        }
    }
}

/// A Link List row of the shared list. Its cell is left empty and without a set width, so
/// the cursor bar spans the row under the member cells.
fn member_row() -> MenuListRow {
    MenuListRow {
        leading_icon: true,
        label_inset: Some(ROW_LABEL_INSET),
        ..MenuListRow::new("")
    }
}

/// The cells sit inside the row's cursor bar, each starting where the previous one ends.
fn spawn_member_cells(row: &mut ChildSpawnerCommands, slot: usize) {
    let cell = |part: MemberPart| {
        (
            MemberCell { row: slot, part },
            Node {
                display: Display::None,
                flex_shrink: 0.0,
                margin: UiRect::left(MEMBER_GAP.val()),
                ..default()
            },
        )
    };
    let (marker, mut node) = cell(MemberPart::Jobs);
    node.width = JOBS_WIDTH.val();
    node.margin = UiRect::ZERO;
    row.spawn((
        marker,
        node,
        Text::new(""),
        TextLayout::no_wrap(),
        style::text_font(MEMBER_TEXT),
        LetterSpacing::Px(0.0),
        style::text_outline(),
        TextColor(style::theme::TEXT),
    ));
    let mut emblem = cell(MemberPart::Emblem);
    let (badge, fill, edge) = crate::hud::chrome::mark_badge(EMBLEM_SIZE, Color::NONE);
    emblem.1 = Node {
        display: emblem.1.display,
        margin: emblem.1.margin,
        ..badge
    };
    row.spawn((emblem, fill, edge)).with_children(|badge| {
        badge.spawn((
            Text::new(""),
            style::text_font(text_size::SMALL),
            TextColor(Color::WHITE),
        ));
    });
    for part in [MemberPart::Name, MemberPart::Zone] {
        let (marker, mut node) = cell(part);
        if part == MemberPart::Name {
            node.width = NAME_WIDTH.val();
        }
        row.spawn((
            marker,
            node,
            Text::new(""),
            TextLayout::no_wrap(),
            style::text_font(MEMBER_TEXT),
            style::text_outline(),
            TextColor(style::theme::TEXT),
            CatalogueItalic,
        ));
    }
}

/// Fills the Link List cells beside each row's details.
fn update_member_cells(
    mode: Option<Res<InputMode>>,
    screen: Res<LinkshellScreen>,
    short_names: Option<Res<super::party_frame::ZoneShortNames>>,
    mut cells: Query<(
        &MemberCell,
        &mut Node,
        Option<&mut Text>,
        Option<&mut TextColor>,
        Option<&mut BackgroundColor>,
        Option<&Children>,
        Option<&mut Visibility>,
        Option<&mut LetterSpacing>,
    )>,
    mut texts: Query<&mut Text, Without<MemberCell>>,
) {
    let open = open_page(mode.as_deref());
    let cursor = open
        .filter(|(page, _, _)| page.shows_members())
        .map(|(_, cursor, _)| cursor);
    for (cell, mut node, text, color, fill, children, visibility, spacing) in &mut cells {
        let member = cursor.and_then(|_| screen.members.get(cell.row));
        let display = if member.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
        let Some(member) = member else {
            continue;
        };
        match cell.part {
            MemberPart::Jobs => {
                if let Some(mut text) = text {
                    if text.0 != member.jobs {
                        text.0 = member.jobs.clone();
                    }
                }
                if let Some(mut spacing) = spacing {
                    let tracking = if member.jobs == HIDDEN_JOBS {
                        HIDDEN_JOBS_TRACKING.pt()
                    } else {
                        0.0
                    };
                    spacing.set_if_neq(LetterSpacing::Px(tracking));
                }
            }
            MemberPart::Emblem => {
                // A hidden member keeps the badge's room so the names line up.
                let want = if member.emblem.is_some() {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                };
                if let Some(mut visibility) = visibility {
                    if *visibility != want {
                        *visibility = want;
                    }
                }
                let Some((nation, rank)) = member.emblem else {
                    continue;
                };
                let want = super::party_member_list::emblem_color(nation);
                if let Some(mut fill) = fill {
                    if fill.0 != want {
                        fill.0 = want;
                    }
                }
                for child in children.into_iter().flat_map(|children| children.iter()) {
                    if let Ok(mut text) = texts.get_mut(child) {
                        let rank = rank.to_string();
                        if text.0 != rank {
                            text.0 = rank;
                        }
                    }
                }
            }
            MemberPart::Name => {
                if let Some(mut text) = text {
                    if text.0 != member.name {
                        text.0 = member.name.clone();
                    }
                }
                if let Some(mut color) = color {
                    let want = member.standing.name_color();
                    if color.0 != want {
                        color.0 = want;
                    }
                }
            }
            MemberPart::Zone => {
                let name = member
                    .zone
                    .and_then(|zone| short_names.as_ref().and_then(|names| names.get(zone)))
                    .unwrap_or("");
                if let Some(mut text) = text {
                    if text.0 != name {
                        text.0 = name.to_owned();
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_member_emblem_is_a_shared_badge() {
        let mut app = App::new();
        app.add_systems(Startup, |mut commands: Commands| {
            commands
                .spawn(Node::default())
                .with_children(|row| spawn_member_cells(row, 0));
        });
        app.update();
        let (badge, fill, edge) = crate::hud::chrome::mark_badge(EMBLEM_SIZE, Color::NONE);
        let world = app.world_mut();
        let mut cells = world.query::<(&Node, &BackgroundColor, &BorderColor, &MemberCell)>();
        let emblem = cells
            .iter(world)
            .find(|(.., cell)| matches!(cell.part, MemberPart::Emblem))
            .unwrap();
        assert_eq!((emblem.1, emblem.2), (&fill, &edge));
        assert_eq!(emblem.0.width, badge.width);
        assert_eq!(emblem.0.border_radius, badge.border_radius);
        assert_eq!(emblem.0.display, Display::None);
    }

    fn roster_row(name: &str) -> kuluu_snapshot::LinkshellRosterRow {
        kuluu_snapshot::LinkshellRosterRow {
            name: name.into(),
            zone: Some(230),
            jobs: Some((3, 3)),
            levels: Some((99, 49)),
            race: Some(1),
            nation: Some(0),
            nation_rank: Some(1),
            ..default()
        }
    }

    #[test]
    fn member_rows_show_details_badge_and_remote_zone_only() {
        let shown = LinkshellMemberView::from_roster(&roster_row("Surveytwor"), Some(100));
        assert_eq!(shown.jobs, "[WHM99/WHM49]Hum");
        assert_eq!(shown.emblem, Some((0, 1)));
        assert_eq!(shown.zone, Some(230));
        let same_zone = LinkshellMemberView::from_roster(&roster_row("Surveytwor"), Some(230));
        assert_eq!(
            same_zone.zone, None,
            "a member in the player's zone has a blank cell"
        );
    }

    fn held_app(pages: &[LinkshellPage], members: Vec<LinkshellMemberView>) -> App {
        use crate::hud::menu_navigation::{
            MenuPageContent, MenuPresentation, MenuProviderId, MenuProviderRow, MenuRowAction,
            MenuRowId, MenuVerticalPolicy,
        };
        let owner = MenuProviderId("test-linkshell");
        let mut providers = MenuProviders::default();
        providers.register(MenuRoute::Linkshell, owner).unwrap();
        providers
            .publish_presented(
                MenuRoute::Linkshell,
                owner,
                MenuPageId::ROOT,
                MenuPageContent {
                    title: "Linkshell".into(),
                    rows: vec![MenuProviderRow {
                        note: None,
                        id: MenuRowId(1),
                        label: "Linkpearl".into(),
                        help: String::new(),
                        enabled: true,
                        action: MenuRowAction::ReadOnly,
                    }],
                    vertical: MenuVerticalPolicy::Clamp,
                    presentation: MenuPresentation::default(),
                },
            )
            .unwrap();
        let mut stack = kuluu_render_ui::input_mode::MenuStack::root();
        for page in pages {
            stack.push(page.kind());
        }
        let mut app = App::new();
        app.insert_resource(providers)
            .insert_resource(InputMode::Menu(stack))
            .insert_resource(LinkshellScreen {
                items: vec![LinkshellItemView {
                    kind: "Linkpearl".into(),
                    name: None,
                    equipped: None,
                    colour: None,
                }],
                members,
            })
            .add_systems(Update, update_held_surface);
        app.update();
        app.update();
        app
    }

    #[test]
    fn a_command_menu_takes_the_cursor_bar_and_focus_from_its_list() {
        let list_state = |pages: &[LinkshellPage]| {
            let members = vec![LinkshellMemberView::from_roster(
                &roster_row("Surveytwor"),
                Some(100),
            )];
            let mut app = held_app(pages, members);
            let world = app.world_mut();
            let mut lists =
                world.query_filtered::<(&MenuList, &PanelChrome), With<HeldLinkshellList>>();
            let (list, body) = lists.single(world).unwrap();
            (list.cursor, list.focused, body.lacks_input())
        };
        let items = [LinkshellPage::Root];
        let members = [LinkshellPage::Root, LinkshellPage::Members(0)];
        assert_eq!(list_state(&items), (Some(0), true, false));
        assert_eq!(list_state(&members), (Some(0), true, false));
        let item_menu = [LinkshellPage::Root, LinkshellPage::Actions(0)];
        assert_eq!(list_state(&item_menu), (None, false, true));
        let key = member_key(None, 0);
        let member_menu = [
            LinkshellPage::Root,
            LinkshellPage::Members(0),
            LinkshellPage::MemberActions(0, key),
        ];
        assert_eq!(list_state(&member_menu), (None, false, true));
    }

    #[test]
    fn a_member_without_a_known_rank_draws_the_holder_icon() {
        let ranks = [None, Some(0), Some(7), Some(2), Some(3)];
        let members = ranks
            .iter()
            .map(|&linkshell_rank| {
                let row = kuluu_snapshot::LinkshellRosterRow {
                    linkshell_rank,
                    ..roster_row("Surveytwor")
                };
                LinkshellMemberView::from_roster(&row, Some(100))
            })
            .collect();
        let pages = [LinkshellPage::Root, LinkshellPage::Members(0)];
        let mut app = held_app(&pages, members);
        let world = app.world_mut();
        let drawn: Vec<(usize, IconKind)> = world
            .query::<(&HeldIcon, &Node)>()
            .iter(world)
            .filter(|(_, node)| node.display == Display::Flex)
            .filter_map(|(icon, _)| icon.row.map(|row| (row, icon.kind)))
            .collect();
        for (row, kind) in [
            IconKind::Shell,
            IconKind::Shell,
            IconKind::Shell,
            IconKind::Sack,
            IconKind::Pearl,
        ]
        .into_iter()
        .enumerate()
        {
            let shown: Vec<bool> = drawn
                .iter()
                .filter(|(at, _)| *at == row)
                .map(|(_, shown)| *shown == kind)
                .collect();
            assert_eq!(shown, [true], "row {row}");
        }
    }

    #[test]
    fn member_names_are_coloured_by_party_state_on_the_cursor_row_too() {
        let states = [(false, false), (true, false), (true, true)];
        let members: Vec<_> = states
            .iter()
            .map(|&(in_party, party_leader)| {
                let row = kuluu_snapshot::LinkshellRosterRow {
                    in_party,
                    party_leader,
                    ..roster_row("Surveytwor")
                };
                LinkshellMemberView::from_roster(&row, Some(100))
            })
            .collect();
        let want = [
            style::theme::TEXT,
            style::theme::SEARCH_PARTY_NAME,
            style::theme::SEARCH_SELF_NAME,
        ];
        let mut app = App::new();
        app.insert_resource(LinkshellScreen {
            items: Vec::new(),
            members,
        })
        .insert_resource(InputMode::World)
        .add_systems(Startup, |mut commands: Commands| {
            for slot in 0..3 {
                commands
                    .spawn(Node::default())
                    .with_children(|row| spawn_member_cells(row, slot));
            }
        })
        .add_systems(Update, update_member_cells);
        for cursor in 0..3 {
            let mut stack = kuluu_render_ui::input_mode::MenuStack::root();
            stack.push(LinkshellPage::Root.kind());
            stack.push(LinkshellPage::Members(0).kind());
            stack.current_mut().unwrap().cursor = cursor;
            *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(stack);
            app.update();
            let world = app.world_mut();
            let mut names: Vec<(usize, Color)> = world
                .query::<(&MemberCell, &TextColor)>()
                .iter(world)
                .filter(|(cell, _)| matches!(cell.part, MemberPart::Name))
                .map(|(cell, color)| (cell.row, color.0))
                .collect();
            names.sort_by_key(|(row, _)| *row);
            let colors: Vec<Color> = names.into_iter().map(|(_, color)| color).collect();
            assert_eq!(colors, want, "cursor on row {cursor}");
        }
    }

    #[test]
    fn the_job_field_fits_its_cell_and_the_cursor_bar_spans_the_row() {
        let shown = LinkshellMemberView::from_roster(&roster_row("Surveytwor"), Some(100));
        let width = kuluu_render_ui::ui_font::text_width_px(&shown.jobs, MEMBER_TEXT.pt());
        // The reference field is 108 px wide at 1280x720.
        assert!((0.9..=1.1).contains(&(width / 108.0)), "{width}");
        assert!(width <= JOBS_WIDTH.pt(), "{width}");
        let row = member_row();
        assert_eq!((row.label.as_str(), row.label_width), ("", None));

        let mut app = App::new();
        app.insert_resource(LinkshellScreen {
            items: Vec::new(),
            members: vec![shown.clone()],
        })
        .add_systems(Startup, |mut commands: Commands| {
            commands
                .spawn(Node::default())
                .with_children(|row| spawn_member_cells(row, 0));
        })
        .add_systems(Update, update_member_cells);
        let mut stack = kuluu_render_ui::input_mode::MenuStack::root();
        stack.push(LinkshellPage::Root.kind());
        stack.push(LinkshellPage::Members(0).kind());
        app.insert_resource(InputMode::Menu(stack));
        app.update();
        let world = app.world_mut();
        let details: Vec<String> = world
            .query::<(&MemberCell, &Text)>()
            .iter(world)
            .filter(|(cell, _)| matches!(cell.part, MemberPart::Jobs))
            .map(|(_, text)| text.0.clone())
            .collect();
        assert_eq!(details, [shown.jobs]);
    }

    #[test]
    fn job_levels_are_two_digits_and_a_missing_support_job_is_blank() {
        let jobs = |jobs, levels| {
            let row = kuluu_snapshot::LinkshellRosterRow {
                jobs: Some(jobs),
                levels: Some(levels),
                ..roster_row("Surveytwor")
            };
            LinkshellMemberView::from_roster(&row, Some(100)).jobs
        };
        assert_eq!(jobs((1, 0), (1, 0)), "[WAR01/      ]Hum");
        assert_eq!(jobs((4, 4), (99, 5)), "[BLM99/BLM05]Hum");
    }

    #[test]
    fn hidden_members_show_empty_brackets_without_a_badge_but_keep_their_zone() {
        let mut row = roster_row("Surveyref");
        row.anonymous = true;
        row.zone = Some(246);
        row.jobs = None;
        row.levels = None;
        row.race = None;
        row.nation = None;
        row.nation_rank = None;
        let view = LinkshellMemberView::from_roster(&row, Some(230));
        assert_eq!(view.jobs, "[      /      ]");
        assert_eq!(view.emblem, None);
        assert_eq!(view.zone, Some(246));
    }

    #[test]
    fn the_naming_form_marks_one_shared_box_and_clears_it_when_closed() {
        let mut app = App::new();
        app.init_resource::<LinkshellNamingForm>()
            .init_resource::<LinkshellScreen>()
            .insert_resource(InputMode::World)
            .add_systems(Startup, |mut commands: Commands| {
                commands
                    .spawn(Node::default())
                    .with_children(spawn_naming_form);
            })
            .add_systems(Update, update_naming_form);
        let marked = |app: &mut App| {
            let world = app.world_mut();
            let mut marked: Vec<NamingField> = world
                .query::<(&NamingCell, &MenuField)>()
                .iter(world)
                .filter(|(_, field)| field.lit)
                .map(|(cell, _)| cell.0)
                .collect();
            marked.extend(
                world
                    .query::<(&NamingCell, &MenuCellCursor)>()
                    .iter(world)
                    .filter(|(_, cursor)| **cursor == MenuCellCursor::Side)
                    .map(|(cell, _)| cell.0),
            );
            marked
        };
        let open = |app: &mut App, field: usize| {
            let mut stack = kuluu_render_ui::input_mode::MenuStack::root();
            stack.push(LinkshellPage::Root.kind());
            stack.push(LinkshellPage::Naming(0).kind());
            stack.current_mut().unwrap().cursor = field;
            *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(stack);
            app.update();
        };
        for (cursor, field) in NamingField::ALL.into_iter().enumerate() {
            open(&mut app, cursor);
            assert_eq!(marked(&mut app), [field]);
            let world = app.world_mut();
            let pointed: Vec<NamingField> = world
                .query::<(&NamingCell, &MenuField)>()
                .iter(world)
                .filter(|(_, field)| field.pointed)
                .map(|(cell, _)| cell.0)
                .collect();
            let wants_pointer = field.channel().is_some();
            assert_eq!(
                pointed,
                if wants_pointer { vec![field] } else { vec![] },
                "the name box lights without a pointer"
            );
            for (label, color) in world
                .query::<(&NamingSliderLabel, &TextColor)>()
                .iter(world)
            {
                if field.channel() != Some(label.0) {
                    assert_eq!(color.0, style::theme::CHANNEL_LETTERS[label.0]);
                }
            }
        }
        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
        app.update();
        assert!(marked(&mut app).is_empty());
    }

    #[test]
    fn pointing_and_clicking_report_naming_stops_only_while_the_form_is_open() {
        use bevy::camera::NormalizedRenderTarget;
        use bevy::picking::backend::HitData;
        use bevy::picking::events::{Pointer, PointerClick};
        use bevy::picking::hover::Hovered;
        use bevy::picking::pointer::{Location, PointerButton, PointerId, PointerInput};

        let mut app = App::new();
        app.add_message::<NamingPointer>()
            .add_message::<PointerClick>()
            .add_message::<PointerInput>()
            .add_systems(Update, naming_pointer);
        let cell = app
            .world_mut()
            .spawn((NamingCell(NamingField::Ok), Hovered(false)))
            .id();
        let caption = app.world_mut().spawn(ChildOf(cell)).id();
        let point_and_click = |app: &mut App| {
            app.world_mut().entity_mut(cell).insert(Hovered(true));
            app.world_mut().write_message(PointerClick {
                entity: caption,
                pointer: Pointer::new(
                    PointerId::Mouse,
                    Location {
                        target: NormalizedRenderTarget::None {
                            width: 1280,
                            height: 720,
                        },
                        position: Vec2::ZERO,
                    },
                ),
                button: PointerButton::Primary,
                hit: HitData::new(Entity::PLACEHOLDER, 0.0, None, None),
                duration: std::time::Duration::ZERO,
                count: 1,
            });
            super::super::list_hover::test_pointer::move_mouse(app);
            app.update();
            app.world_mut()
                .resource_mut::<Messages<NamingPointer>>()
                .drain()
                .collect::<Vec<_>>()
        };

        assert_eq!(point_and_click(&mut app), [], "the form is closed");

        let mut stack = kuluu_render_ui::input_mode::MenuStack::root();
        stack.push(LinkshellPage::Root.kind());
        stack.push(LinkshellPage::Naming(0).kind());
        app.insert_resource(InputMode::Menu(stack));
        app.world_mut().entity_mut(cell).insert(Hovered(false));
        super::super::list_hover::test_pointer::move_mouse(&mut app);
        app.update();
        let ok = |clicked| NamingPointer {
            field: NamingField::Ok,
            clicked,
        };
        assert_eq!(point_and_click(&mut app), [ok(false), ok(true)]);
    }

    #[test]
    fn only_the_link_list_covers_the_compass_and_clock() {
        use crate::hud::menu_navigation::{
            MenuProviderId, MenuProviderRow, MenuRowAction, MenuRowId, MenuVerticalPolicy,
        };
        let covers = |page: LinkshellPage| {
            let mut stack = kuluu_render_ui::input_mode::MenuStack::root();
            stack.push(LinkshellPage::Root.kind());
            if page != LinkshellPage::Root {
                stack.push(page.kind());
            }
            let mut providers = MenuProviders::default();
            let owner = MenuProviderId("test");
            providers.register(MenuRoute::Linkshell, owner).unwrap();
            providers
                .publish(
                    MenuRoute::Linkshell,
                    owner,
                    MenuPageId::ROOT,
                    MenuVerticalPolicy::Wrap,
                    String::new(),
                    vec![MenuProviderRow {
                        id: MenuRowId(1),
                        label: String::new(),
                        help: String::new(),
                        enabled: true,
                        action: MenuRowAction::ReadOnly,
                        note: None,
                    }],
                )
                .unwrap();
            let mut app = App::new();
            app.insert_resource(InputMode::Menu(stack))
                .insert_resource(providers)
                .init_resource::<LinkshellScreen>()
                .add_systems(Update, update_held_surface);
            app.update();
            app.update();
            let world = app.world_mut();
            world
                .query_filtered::<Has<CoversCompassClock>, With<HeldLinkshellSurface>>()
                .single(world)
                .expect("one held linkshell surface")
        };
        assert!(!covers(LinkshellPage::Root));
        assert!(covers(LinkshellPage::Members(1)));
    }

    #[test]
    fn page_ids_round_trip() {
        for page in [
            LinkshellPage::Root,
            LinkshellPage::Actions(12),
            LinkshellPage::SwitchConfirm(12, false),
            LinkshellPage::SwitchConfirm(12, true),
            LinkshellPage::Members(12),
            LinkshellPage::MemberActions(12, 0xF_FFFF),
            LinkshellPage::KickConfirm(12, 0xF_FFFF),
            LinkshellPage::KickConfirm(0, u32::MAX),
            LinkshellPage::MemberActions(3, u32::MAX),
            LinkshellPage::MemberActions(0, member_key(None, 3)),
        ] {
            assert_eq!(LinkshellPage::from_id(page.id()), Some(page));
        }
    }

    #[test]
    fn default_levels_keep_the_fill_and_other_levels_scale_it() {
        let fill = [224, 214, 190];
        assert_eq!(tinted(fill, [DEFAULT_COLOUR_LEVEL; 3]), fill);
        assert_eq!(tinted(fill, [0, 7, 14]), [0, 214, 255]);
    }
}
