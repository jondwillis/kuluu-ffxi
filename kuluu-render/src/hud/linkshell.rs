//! Empty Linkshell presentation owned by its menu provider.

use bevy::prelude::*;

use super::chrome::menu_frame;
use super::menu::DynamicMenu;
use super::menu_navigation::{MenuNavigationSet, MenuPageId, MenuRoute};
use super::style::{self, space, text_size};
use crate::{InputMode, MenuKind};

pub const ROOT_HELP: &str = "Set up and equip linkshell items.";
pub const EMPTY_HELP: &str = "Select a linkshell item.";
const EMPTY_TEXT: Color = Color::srgb_u8(255, 128, 160);

#[derive(Resource)]
pub struct LinkshellPresentationReady;

#[derive(Component)]
struct EmptyLinkshellSurface;

pub struct LinkshellPresentationPlugin;

impl Plugin for LinkshellPresentationPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(LinkshellPresentationReady).add_systems(
            Update,
            update_surface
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
