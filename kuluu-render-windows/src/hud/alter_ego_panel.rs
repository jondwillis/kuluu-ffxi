//! The alter ego point windows: the category list with its level, cap and cost
//! columns (`fp_cat`, `fp_cat2`) and the balance box (`fp_info`). The owner
//! fills [`AlterEgoPanelView`]; this plugin draws it and removes it when the
//! view is empty. The reference windows are described in
//! docs/trust-ascension-spend-research-20261202.md.

use bevy::prelude::*;

use super::chrome;
use super::item_screen::CoversCompassClock;
use super::style::{self, space, text_size, theme, Length};
use crate::hud::window_effect::WindowIdentity;

const ROW_HEIGHT: Length = Length::points(16.0);
const LIST_WIDTH: Length = Length::points(366.0);
/// Rows the reference list window holds.
const LIST_ROWS: f32 = 11.0;
const LIST_PADDING: Length = Length::points(4.0);
const BALANCE_WIDTH: Length = Length::points(112.0);
/// Widths of the level, cap and cost columns.
const LEVEL_WIDTH: Length = Length::points(32.0);
const CAP_WIDTH: Length = Length::points(32.0);
const COST_WIDTH: Length = Length::points(96.0);

/// How a cell is drawn.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CellTone {
    #[default]
    Normal,
    Dim,
    /// The highlight of a maxed row and of a full balance.
    Highlight,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cell {
    pub text: String,
    pub tone: CellTone,
}

/// A list row. A group row has only a name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AlterEgoRow {
    pub name: Cell,
    pub level: Option<Cell>,
    pub cap: Option<Cell>,
    /// None hides the cost column.
    pub cost: Option<Cell>,
}

/// What the windows show. An empty view draws nothing.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct AlterEgoPanelView {
    pub rows: Vec<AlterEgoRow>,
    pub cursor: usize,
    pub balance: Cell,
}

#[derive(Component)]
struct Surface(AlterEgoPanelView);

/// The systems that draw [`AlterEgoPanelView`]. Its writer runs before this set.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct AlterEgoPanelSystems;

pub struct AlterEgoPanelPlugin;

impl Plugin for AlterEgoPanelPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<AlterEgoPanelView>().add_systems(
            Update,
            update_surface
                .in_set(AlterEgoPanelSystems)
                .before(chrome::apply_panel_chrome),
        );
    }
}

/// The highlight, 0x802060a0 in the reference's half-scale colour.
const HIGHLIGHT: Color = Color::Srgba(Srgba::new(0.25, 0.75, 1.0, 1.0));
const DIM: Color = Color::Srgba(Srgba::new(0.62, 0.62, 0.70, 1.0));
/// The cursor row's name, as the other Kuluu lists draw it.
const CURSOR: Color = Color::Srgba(Srgba::new(1.0, 0.44, 0.69, 1.0));

fn tone_color(tone: CellTone) -> Color {
    match tone {
        CellTone::Normal => theme::TEXT,
        CellTone::Dim => DIM,
        CellTone::Highlight => HIGHLIGHT,
    }
}

fn update_surface(
    mut commands: Commands,
    view: Res<AlterEgoPanelView>,
    surfaces: Query<(Entity, &Surface)>,
) {
    let wanted = (!view.rows.is_empty()).then(|| view.clone());
    if surfaces.iter().count() == usize::from(wanted.is_some())
        && surfaces
            .iter()
            .all(|(_, surface)| Some(&surface.0) == wanted.as_ref())
    {
        return;
    }
    for (entity, _) in &surfaces {
        commands.entity(entity).despawn();
    }
    let Some(view) = wanted else {
        return;
    };
    let (mut list_node, list_background, list_border) = chrome::menu_frame();
    list_node.width = LIST_WIDTH.val();
    list_node.min_height = ROW_HEIGHT
        .times(LIST_ROWS)
        .plus(LIST_PADDING.times(2.0))
        .val();
    list_node.flex_direction = FlexDirection::Column;
    list_node.row_gap = Val::ZERO;
    list_node.padding = UiRect::all(LIST_PADDING.val());
    let (mut balance_node, balance_background, balance_border) = chrome::menu_frame();
    balance_node.min_width = BALANCE_WIDTH.val();
    balance_node.justify_content = JustifyContent::FlexEnd;
    balance_node.padding = UiRect::all(LIST_PADDING.val());
    commands
        .spawn((
            Surface(view.clone()),
            CoversCompassClock,
            Node {
                position_type: PositionType::Absolute,
                left: space::MARGIN.val(),
                top: space::BELOW_TOP_ROW.val(),
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::FlexStart,
                column_gap: space::GUTTER.val(),
                ..default()
            },
            GlobalZIndex(style::WINDOW_Z),
            kuluu_render_core::components::InGameEntity,
        ))
        .with_children(|root| {
            root.spawn((
                WindowIdentity::new("alter-ego-list"),
                list_node,
                list_background,
                list_border,
            ))
            .with_children(|list| {
                for (index, row) in view.rows.iter().enumerate() {
                    spawn_row(list, row, index == view.cursor);
                }
            });
            root.spawn((
                WindowIdentity::new("alter-ego-balance"),
                balance_node,
                balance_background,
                balance_border,
            ))
            .with_children(|balance| {
                spawn_cell(balance, &view.balance, tone_color(view.balance.tone), None);
            });
        });
}

fn spawn_row(list: &mut ChildSpawnerCommands, row: &AlterEgoRow, cursor: bool) {
    list.spawn(Node {
        height: ROW_HEIGHT.val(),
        flex_shrink: 0.0,
        column_gap: space::GUTTER.val(),
        ..default()
    })
    .with_children(|line| {
        let name_color = if cursor {
            CURSOR
        } else {
            tone_color(row.name.tone)
        };
        line.spawn(Node {
            flex_grow: 1.0,
            ..default()
        })
        .with_children(|name| spawn_cell(name, &row.name, name_color, None));
        for (cell, width) in [
            (&row.level, LEVEL_WIDTH),
            (&row.cap, CAP_WIDTH),
            (&row.cost, COST_WIDTH),
        ] {
            match cell {
                Some(cell) => spawn_cell(line, cell, tone_color(cell.tone), Some(width)),
                None => {
                    line.spawn(Node {
                        width: width.val(),
                        ..default()
                    });
                }
            }
        }
    });
}

fn spawn_cell(parent: &mut ChildSpawnerCommands, cell: &Cell, color: Color, width: Option<Length>) {
    let mut entity = parent.spawn((
        Text::new(cell.text.clone()),
        style::text_font(text_size::BODY),
        style::text_outline(),
        TextColor(color),
    ));
    if let Some(width) = width {
        entity.insert((
            Node {
                width: width.val(),
                flex_shrink: 0.0,
                ..default()
            },
            TextLayout::justify(Justify::Right),
        ));
    }
}
