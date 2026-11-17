//! Linkshell presentation owned by its menu provider.

use bevy::prelude::*;

use super::chrome::menu_frame;
use super::menu::DynamicMenu;
use super::menu_list::{self, MenuList, MenuListRow, MenuListSet};
use super::menu_navigation::{MenuNavigationSet, MenuPageId, MenuRoute};
use super::style::{self, space, text_size};
use crate::{InputMode, MenuKind};

pub const ROOT_HELP: &str = "Set up and equip linkshell items.";
pub const EMPTY_HELP: &str = "Select a linkshell item.";
const EQUIPPED_TEXT: Color = Color::srgb_u8(128, 255, 160);
const EMPTY_TEXT: Color = Color::srgb_u8(255, 128, 160);

#[derive(Resource)]
pub struct LinkshellPresentationReady;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkshellItemView {
    pub kind: String,
    pub name: Option<String>,
    pub equipped: Option<usize>,
}

#[derive(Resource, Default, Clone, Debug, PartialEq, Eq)]
pub struct LinkshellScreen {
    pub items: Vec<LinkshellItemView>,
}

#[derive(Component)]
struct HeldLinkshellSurface;

#[derive(Component)]
struct HeldLinkshellHeader;

#[derive(Component)]
struct HeldLinkshellList;

#[derive(Clone, Copy, PartialEq, Eq)]
enum IconKind {
    Shell,
    Pearl,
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
            .add_systems(
                Update,
                (update_surface, update_held_surface.before(MenuListSet))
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
            BackgroundColor(Color::srgb_u8(151, 120, 109)),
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
                shell.spawn((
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
        });
}

fn spawn_pearl_icon(
    parent: &mut ChildSpawnerCommands,
    size: Val,
    overlay: bool,
    row: Option<usize>,
) {
    parent.spawn((
        HeldIcon {
            row,
            kind: IconKind::Pearl,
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
            border: UiRect::all(space::GUTTER.times(0.5).val()),
            border_radius: BorderRadius::all(Val::Percent(50.0)),
            ..default()
        },
        BackgroundColor(Color::srgb_u8(224, 214, 190)),
        BorderColor::all(Color::srgb_u8(255, 245, 210)),
    ));
}

fn update_held_surface(
    mut commands: Commands,
    mode: Option<Res<InputMode>>,
    dynamic: Option<Res<DynamicMenu>>,
    screen: Res<LinkshellScreen>,
    surfaces: Query<Entity, With<HeldLinkshellSurface>>,
    mut lists: Query<(&mut MenuList, &mut Node), With<HeldLinkshellList>>,
    mut headers: Query<&mut Text, With<HeldLinkshellHeader>>,
    mut icons: Query<(&HeldIcon, &mut Node), (Without<HeldLinkshellList>, Without<SlotTwoBadge>)>,
    mut badges: Query<(&SlotTwoBadge, &mut Node), (Without<HeldLinkshellList>, Without<HeldIcon>)>,
) {
    let kind = MenuKind::Provided {
        route: MenuRoute::Linkshell,
        page: MenuPageId::ROOT,
    };
    let cursor = mode.as_deref().and_then(|mode| match mode {
        InputMode::Menu(stack) => stack
            .current()
            .filter(|level| level.kind == kind)
            .map(|level| level.cursor),
        _ => None,
    });
    let projection = dynamic
        .as_ref()
        .and_then(|dynamic| dynamic.provider_projection(kind));
    let active = cursor
        .zip(projection)
        .filter(|(_, projection)| !projection.rows.is_empty());
    let Some((cursor, projection)) = active else {
        for entity in &surfaces {
            commands.entity(entity).despawn();
        }
        return;
    };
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
                        spawn_pearl_icon(row, space::TOP_ROW.val(), false, None);
                        row.spawn((
                            HeldLinkshellHeader,
                            Text::new(""),
                            style::text_font(text_size::BODY),
                            style::text_outline(),
                            TextColor(style::theme::TEXT),
                        ));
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
                                spawn_pearl_icon(
                                    children,
                                    space::TOP_ROW.times(0.5).val(),
                                    true,
                                    Some(slot),
                                );
                            });
                        });
                    });
            });
        return;
    }
    let want = MenuList {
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
        focused: true,
        ..default()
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
        let item = screen.items.get(icon.row.unwrap_or(cursor));
        let want = item.is_some_and(|item| match icon.kind {
            IconKind::Shell => matches!(item.kind.as_str(), "New Linkshell" | "Linkshell"),
            IconKind::Pearl => item.kind == "Linkpearl",
        });
        let display = if want { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
    }
    for (badge, mut node) in &mut badges {
        let show = screen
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
