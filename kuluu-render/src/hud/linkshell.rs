//! Linkshell presentation owned by its menu provider.

use bevy::prelude::*;

use super::chrome::menu_frame;
use super::menu::DynamicMenu;
use super::menu_list::{self, MenuList, MenuListRow, MenuListSet};
use super::menu_navigation::{MenuNavigationSet, MenuPageId, MenuProviders, MenuRoute};
use super::style::{self, space, text_size};
use super::typography::CatalogueItalic;
use crate::{InputMode, MenuKind};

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

/// One row of the Link List page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkshellMemberView {
    /// Main and support job with levels, such as `[WHM99/      ]`.
    pub jobs: String,
    pub name: String,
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
    DropConfirm(u8),
    /// The question before an item replaces the item in linkshell slot No.1, or No.2 when `true`.
    SwitchConfirm(u8, bool),
}

impl LinkshellPage {
    pub fn id(self) -> MenuPageId {
        let (class, index) = match self {
            Self::Root => return MenuPageId::ROOT,
            Self::Actions(index) => (1, index),
            Self::Naming(index) => (2, index),
            Self::Members(index) => (3, index),
            Self::DropConfirm(index) => (4, index),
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
        match page.0 >> 8 {
            1 => Some(Self::Actions(index)),
            2 => Some(Self::Naming(index)),
            3 => Some(Self::Members(index)),
            4 => Some(Self::DropConfirm(index)),
            5 => Some(Self::SwitchConfirm(index, false)),
            6 => Some(Self::SwitchConfirm(index, true)),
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

#[derive(Component)]
struct SlotTwoBadge(usize);

#[derive(Component)]
struct EmptyLinkshellSurface;

pub struct LinkshellPresentationPlugin;

impl Plugin for LinkshellPresentationPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<menu_list::MenuListPlugin>() {
            app.add_plugins(menu_list::MenuListPlugin);
        }
        app.insert_resource(LinkshellPresentationReady)
            .init_resource::<LinkshellScreen>()
            .init_resource::<LinkshellNamingForm>()
            .add_systems(
                Update,
                (
                    update_surface,
                    (update_held_surface, update_naming_form)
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
        matches!(mode, InputMode::Menu(stack) if stack.current().is_some_and(|level| level.kind == kind))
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
                    row.spawn((
                        Node {
                            width: space::TOP_ROW.val(),
                            height: space::TOP_ROW.val(),
                            border: UiRect::all(space::GUTTER.val()),
                            ..default()
                        },
                        BackgroundColor(style::theme::CELL_BG),
                        BorderColor::all(style::theme::CELL_EDGE),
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
                    space::MARGIN.val()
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
                space::MARGIN.val()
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

/// The open Linkshell page and the item-list cursor beneath it.
fn open_page(mode: Option<&InputMode>) -> Option<(LinkshellPage, usize, usize)> {
    let InputMode::Menu(stack) = mode? else {
        return None;
    };
    let level = stack.current()?;
    let page = LinkshellPage::of(level.kind)?;
    let root = stack
        .levels
        .iter()
        .find(|level| level.kind == LinkshellPage::Root.kind())?;
    Some((page, level.cursor, root.cursor))
}

fn spawn_naming_form(parent: &mut ChildSpawnerCommands) {
    let cell = || Node {
        align_items: AlignItems::Center,
        column_gap: space::GUTTER.val(),
        padding: UiRect::axes(space::GUTTER.times(2.0).val(), space::GUTTER.val()),
        border: UiRect::all(space::GUTTER.times(0.5).val()),
        ..default()
    };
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
                column_gap: space::GUTTER.times(2.0).val(),
                ..default()
            },
        ))
        .with_children(|form| {
            form.spawn((
                NamingCell(NamingField::Name),
                Node {
                    flex_grow: 1.0,
                    min_height: space::TOP_ROW.val(),
                    ..cell()
                },
                BackgroundColor(Color::NONE),
                BorderColor::all(style::theme::CELL_EDGE),
            ))
            .with_children(|name| {
                name.spawn((NamingName { italic: false }, Node::default(), label("")));
                name.spawn((
                    NamingName { italic: true },
                    CatalogueItalic,
                    Node::default(),
                    label(""),
                ));
            });
            form.spawn(Node {
                flex_direction: FlexDirection::Column,
                ..default()
            })
            .with_children(|sliders| {
                for (channel, field) in [NamingField::Red, NamingField::Green, NamingField::Blue]
                    .into_iter()
                    .enumerate()
                {
                    sliders
                        .spawn((
                            NamingCell(field),
                            Node {
                                padding: UiRect::horizontal(space::GUTTER.val()),
                                ..cell()
                            },
                            BackgroundColor(Color::NONE),
                            BorderColor::all(Color::NONE),
                        ))
                        .with_children(|slider| {
                            slider.spawn(label(field.label()));
                            slider
                                .spawn((
                                    Node {
                                        width: space::PANEL_WIDTH.times(0.5).val(),
                                        height: space::GUTTER.times(1.5).val(),
                                        ..default()
                                    },
                                    BackgroundColor(style::theme::CELL_BG),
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
                        });
                }
            });
            for field in [NamingField::Ok, NamingField::Cancel] {
                form.spawn((
                    NamingCell(field),
                    cell(),
                    BackgroundColor(Color::NONE),
                    BorderColor::all(style::theme::CELL_EDGE),
                ))
                .with_children(|button| {
                    button.spawn(label(field.label()));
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
    )>,
    mut cells: Query<(&NamingCell, &mut BackgroundColor, &mut BorderColor), Without<HeldIcon>>,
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
    let Some(focus) = focus else {
        return;
    };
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
    for (cell, mut fill, mut border) in &mut cells {
        let focused = cell.0 == focus;
        let active = focused && (form.editing || form.adjusting.is_some());
        let want_fill = if focused {
            style::theme::CURSOR_BG
        } else {
            Color::NONE
        };
        let want_border = if active {
            style::theme::CURSOR
        } else if cell.0.channel().is_some() {
            Color::NONE
        } else {
            style::theme::CELL_EDGE
        };
        if fill.0 != want_fill {
            fill.0 = want_fill;
        }
        if *border != BorderColor::all(want_border) {
            *border = BorderColor::all(want_border);
        }
    }
}

fn update_held_surface(
    mut commands: Commands,
    mode: Option<Res<InputMode>>,
    providers: Option<Res<MenuProviders>>,
    screen: Res<LinkshellScreen>,
    surfaces: Query<Entity, With<HeldLinkshellSurface>>,
    mut lists: Query<(&mut MenuList, &mut Node), With<HeldLinkshellList>>,
    mut headers: Query<&mut Text, With<HeldLinkshellHeader>>,
    mut icons: Query<(&HeldIcon, &mut Node), (Without<HeldLinkshellList>, Without<SlotTwoBadge>)>,
    mut badges: Query<(&SlotTwoBadge, &mut Node), (Without<HeldLinkshellList>, Without<HeldIcon>)>,
) {
    let projection = providers
        .as_ref()
        .and_then(|providers| providers.projection(MenuRoute::Linkshell, MenuPageId::ROOT));
    let active = open_page(mode.as_deref())
        .zip(projection)
        .filter(|(_, projection)| !projection.rows.is_empty());
    let Some(((page, page_cursor, cursor), projection)) = active else {
        for entity in &surfaces {
            commands.entity(entity).despawn();
        }
        return;
    };
    let members = matches!(page, LinkshellPage::Members(_));
    if surfaces.is_empty() {
        let (mut header, header_fill, header_border) = menu_frame();
        header.width = Val::Percent(100.0);
        header.min_height = space::TOP_ROW.times(1.75).val();
        header.flex_direction = FlexDirection::Row;
        header.align_items = AlignItems::Center;
        header.column_gap = space::MARGIN.times(1.5).val();
        header.padding = UiRect::all(space::GUTTER.times(2.0).val());
        let (list, mut body, fill, border) = menu_list::frame();
        body.width = Val::Percent(100.0);
        body.flex_grow = 1.0;
        commands
            .spawn((
                HeldLinkshellSurface,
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
                        spawn_shell_icon(row, space::TOP_ROW.val(), false, None);
                        for kind in [IconKind::Sack, IconKind::Pearl] {
                            spawn_round_icon(row, kind, space::TOP_ROW.val(), false, None);
                        }
                        row.spawn((
                            HeldLinkshellHeader,
                            Text::new(""),
                            style::text_font(text_size::BODY),
                            style::text_outline(),
                            TextColor(style::theme::TEXT),
                        ));
                        spawn_naming_form(row);
                    });
                root.spawn((HeldLinkshellList, list, body, fill, border))
                    .with_children(|list| {
                        menu_list::spawn_slots(list, 15, |row, slot| {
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
                            });
                        });
                    });
            });
        return;
    }
    let want = if members {
        MenuList {
            rows: screen
                .members
                .iter()
                .map(|member| MenuListRow {
                    note: Some(member.name.clone()),
                    detail_column: true,
                    ..MenuListRow::new(&member.jobs)
                })
                .collect(),
            cursor: Some(page_cursor),
            focused: true,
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
                    label_tint: item.equipped.map(|_| EQUIPPED_TEXT),
                    detail_column: item.name.is_some(),
                    ..MenuListRow::new(&entry.label)
                })
                .collect(),
            cursor: Some(cursor),
            // The cursor row stays marked without focus while a page of that item is open.
            focused: page == LinkshellPage::Root,
            ..default()
        }
    };
    for (mut list, mut node) in &mut lists {
        menu_list::present_with_min_width(
            &mut node,
            &mut list,
            Some(want.clone()),
            space::PANEL_WIDTH.times(3.25).val(),
        );
    }
    for (icon, mut node) in &mut icons {
        let item = screen
            .items
            .get(icon.row.unwrap_or(cursor))
            .filter(|_| icon.row.is_none() || !members);
        let want = item.is_some_and(|item| icon.kind.shows(&item.kind));
        let display = if want { Display::Flex } else { Display::None };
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_ids_round_trip() {
        for page in [
            LinkshellPage::Root,
            LinkshellPage::Actions(12),
            LinkshellPage::SwitchConfirm(12, false),
            LinkshellPage::SwitchConfirm(12, true),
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
