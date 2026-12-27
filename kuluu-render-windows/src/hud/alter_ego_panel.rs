//! The alter ego point windows: the category list with its level, cap and cost
//! columns (`fp_cat`, `fp_cat2`), and under it the balance box (`fp_info`)
//! beside the box that describes the cursor row. The owner fills
//! [`AlterEgoPanelView`]; this plugin draws it and removes it when the view is
//! empty. The reference windows are described in
//! docs/trust-ascension-spend-research-20261202.md; their grouping is the frames
//! of docs/packet-inject-batch2-paired-observations-survey-b64a-w8-20261226.json.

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
/// Indent of the description under its name.
const DESCRIPTION_INDENT: Length = Length::points(12.0);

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
    /// The list window's title; the group list has none.
    pub heading: Option<String>,
    pub balance_heading: String,
    pub balance: Cell,
    /// The cursor row's name and description.
    pub detail: RowDetail,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RowDetail {
    pub name: String,
    pub description: String,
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
    commands
        .spawn((
            Surface(view.clone()),
            CoversCompassClock,
            Node {
                position_type: PositionType::Absolute,
                left: space::MARGIN.val(),
                top: space::BELOW_TOP_ROW.val(),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexStart,
                row_gap: space::GUTTER.val(),
                ..default()
            },
            GlobalZIndex(style::WINDOW_Z),
            kuluu_render_core::components::InGameEntity,
        ))
        .with_children(|root| {
            spawn_list(root, &view);
            root.spawn(Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::FlexStart,
                column_gap: space::GUTTER.val(),
                ..default()
            })
            .with_children(|under| {
                spawn_balance(under, &view);
                spawn_detail(under, &view.detail);
            });
        });
}

/// A menu window body whose contents stack, with room for a title over it.
fn window(width: Length) -> (Node, BackgroundColor, (BorderColor, chrome::PanelChrome)) {
    let (mut node, background, border) = chrome::menu_frame();
    node.width = width.val();
    node.flex_direction = FlexDirection::Column;
    node.row_gap = Val::ZERO;
    node.padding = UiRect::all(LIST_PADDING.val());
    chrome::clear_title(&mut node);
    (node, background, border)
}

fn spawn_list(root: &mut ChildSpawnerCommands, view: &AlterEgoPanelView) {
    let (mut node, background, border) = window(LIST_WIDTH);
    node.min_height = ROW_HEIGHT
        .times(LIST_ROWS)
        .plus(LIST_PADDING.times(2.0))
        .val();
    root.spawn((
        WindowIdentity::new("alter-ego-list"),
        node,
        background,
        border,
    ))
    .with_children(|list| {
        if let Some(heading) = &view.heading {
            chrome::spawn_title_row(list, |row| style::spawn_title(row, (), heading));
        }
        for (index, row) in view.rows.iter().enumerate() {
            spawn_row(list, row, index == view.cursor);
        }
    });
}

fn spawn_balance(under: &mut ChildSpawnerCommands, view: &AlterEgoPanelView) {
    let (mut node, background, border) = window(BALANCE_WIDTH);
    node.align_items = AlignItems::FlexEnd;
    under
        .spawn((
            WindowIdentity::new("alter-ego-balance"),
            node,
            background,
            border,
        ))
        .with_children(|balance| {
            // The title nearly fills the box, so it takes no rule beside it.
            chrome::spawn_title_row_at(balance, chrome::TitlePlace::Bare, |row| {
                style::spawn_title(row, (), &view.balance_heading)
            });
            spawn_cell(balance, &view.balance, tone_color(view.balance.tone), None);
        });
}

fn spawn_detail(under: &mut ChildSpawnerCommands, detail: &RowDetail) {
    let (node, background, border) = window(LIST_WIDTH);
    under
        .spawn((
            WindowIdentity::new("alter-ego-description"),
            node,
            background,
            border,
        ))
        .with_children(|body| {
            body.spawn(line_text(&detail.name, theme::TEXT));
            body.spawn(Node {
                padding: UiRect::left(DESCRIPTION_INDENT.val()),
                ..default()
            })
            .with_children(|description| {
                description.spawn(line_text(&detail.description, theme::TEXT));
            });
        });
}

fn line_text(value: &str, color: Color) -> impl Bundle {
    (
        Text::new(value.to_string()),
        style::text_font(text_size::BODY),
        style::text_outline(),
        TextColor(color),
    )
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
    let mut entity = parent.spawn(line_text(&cell.text, color));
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

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(view: AlterEgoPanelView) -> Vec<String> {
        let mut app = App::new();
        app.add_plugins(AlterEgoPanelPlugin).insert_resource(view);
        app.update();
        app.world_mut()
            .query::<&Text>()
            .iter(app.world())
            .map(|text| text.0.clone())
            .collect()
    }

    fn view(heading: Option<&str>) -> AlterEgoPanelView {
        AlterEgoPanelView {
            rows: vec![AlterEgoRow::default()],
            heading: heading.map(Into::into),
            balance_heading: "Points".into(),
            balance: Cell {
                text: "50/1000".into(),
                tone: CellTone::Normal,
            },
            detail: RowDetail {
                name: "Max HP".into(),
                description: "Raises it.".into(),
            },
            ..default()
        }
    }

    #[test]
    fn the_boxes_under_the_list_hold_the_balance_and_the_row_description() {
        let drawn = texts(view(None));
        for wanted in ["Points", "50/1000", "Max HP", "Raises it."] {
            assert!(drawn.iter().any(|text| text == wanted), "{wanted}");
        }
        assert!(!drawn.iter().any(|text| text == "Headed"));
        assert!(texts(view(Some("Headed")))
            .iter()
            .any(|text| text == "Headed"));
    }
}
