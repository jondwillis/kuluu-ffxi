//! The Quests > Vana'Bout objective list, drawn as the left list window.
//!
//! The Quests owner publishes one provider row per objective and describes
//! each row's progress in [`VanaboutListView`]. This plugin draws the window
//! under the help-bar title: a centred heading, then per objective an orb,
//! the objective name and a progress gauge with its `count/required` text.
//! At most [`VISIBLE_ROWS`] rows show; the window scrolls with the cursor.
//! The reference list is described in docs/vanabout-row-unlock-research-20261202.md,
//! docs/9mxi-lock-bundle-paired-observations-zz67-20261202.json (seven
//! visible rows, a bar and count per row) and result V2 of
//! docs/lock-bundle-ak76-paired-observations-20261204-w46.json.
//!
//! The row colours are not drawn yet. The static colour classes and the
//! observed row colours disagree, so every row uses the text colour and the
//! cursor row the cursor colour until a paired trial settles the palette.

use bevy::picking::{events::PointerPress, hover::Hovered};
use bevy::prelude::*;
use bevy::ui_widgets::Button;

use super::menu::{DynamicMenu, MenuRowActivated};
use super::menu_navigation::{
    MenuNavigationSet, MenuPageId, MenuProjection, MenuProjectionKey, MenuProviderHovered,
    MenuRoute, MenuRowSelection,
};
use super::style::{self, space, text_size, theme, Length};
use super::{chrome, item_screen::CoversCompassClock};
use crate::{InputMode, MenuKind};

/// The page of the Quests route that this plugin draws.
pub const VANABOUT_PAGE: MenuPageId = MenuPageId(4);

/// The heading inside the window (77.DAT entry 520).
pub const HEADING: &str = "Vana'Bout";

/// The reference showed seven objective rows at once.
pub const VISIBLE_ROWS: usize = 7;

const WINDOW_WIDTH: Length = Length::points(366.0);
const HEADING_HEIGHT: Length = Length::points(25.0);
const ROW_HEIGHT: Length = Length::points(32.0);
const TOP_PADDING: Length = Length::points(8.0);
const NAME_INSET: Length = Length::points(56.0);
const ORB_LEFT: Length = Length::points(38.0);
const ORB: Length = Length::points(12.0);
const GAUGE_WIDTH: Length = Length::points(72.0);
const GAUGE_HEIGHT: Length = Length::points(5.0);
const GAUGE_RIGHT: Length = Length::points(14.0);

/// The text color of the cursor row, sampled from the reference.
const CURSOR_ROW: Color = Color::Srgba(Srgba::new(1.0, 0.47, 0.80, 1.0));
const ORB_CENTRE: Color = Color::Srgba(Srgba::new(0.80, 0.90, 0.30, 1.0));
const GAUGE_TRACK: Color = Color::Srgba(Srgba::new(0.30, 0.33, 0.45, 1.0));
const GAUGE_FILL: Color = Color::Srgba(Srgba::new(0.75, 0.82, 0.95, 1.0));

/// Present while this plugin draws the page. The Quests owner publishes the
/// page as feature-owned only then.
#[derive(Resource)]
pub struct VanaboutListPresentationAvailable;

/// The colour class of a list row, in the order the reference tests them.
/// The first class of the reference, a completed objective that cannot be
/// repeated, needs the s2c 0x112 completion bits and is not modelled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VanaboutRowClass {
    /// The count has reached the required count.
    Completable,
    /// The objective id is also in log slot 63 or 42.
    Pinned,
    InLog,
}

/// One objective row of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VanaboutListRow {
    pub slot: u8,
    pub id: u16,
    /// `None` when the install has no record for the id. The reference
    /// leaves such a row blank but keeps it in the list.
    pub name: Option<String>,
    pub count: u32,
    pub required: Option<u32>,
    /// Log slots 43 to 52 hold objectives the player can remove. Slots 53
    /// to 62 hold fixed ones.
    pub removable: bool,
    pub class: VanaboutRowClass,
}

impl VanaboutListRow {
    /// The `count/required` text, or `None` for a row without a record.
    pub fn progress_text(&self) -> Option<String> {
        self.required
            .map(|required| format!("{}/{required}", self.count))
    }

    /// The filled part of the gauge, clamped at full.
    pub fn gauge_fraction(&self) -> f32 {
        match self.required {
            None => 0.0,
            Some(0) => 1.0,
            Some(required) => (self.count as f32 / required as f32).min(1.0),
        }
    }
}

/// What the owner says about the drawing: one entry per provider row, in
/// the same order.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct VanaboutListView {
    pub rows: Vec<VanaboutListRow>,
}

#[derive(Component)]
struct Surface(DrawKey);

#[derive(Clone, PartialEq)]
struct DrawKey {
    projection: MenuProjectionKey,
    rows: Vec<VanaboutListRow>,
    cursor: usize,
}

#[derive(Component)]
struct Row {
    index: usize,
    selection: MenuRowSelection,
}

pub struct VanaboutListPresentationPlugin;

impl Plugin for VanaboutListPresentationPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(VanaboutListPresentationAvailable)
            .init_resource::<VanaboutListView>()
            .add_message::<PointerPress>()
            .add_message::<MenuRowActivated>()
            .add_message::<MenuProviderHovered>()
            .add_systems(Update, pointer_intents.in_set(MenuNavigationSet::Pointer))
            .add_systems(
                Update,
                update_surface
                    .after(MenuNavigationSet::Presentation)
                    .before(chrome::apply_panel_chrome),
            );
    }
}

/// The first row index shown, so that the cursor row stays visible.
pub fn first_visible_row(cursor: usize, rows: usize) -> usize {
    let last_top = rows.saturating_sub(VISIBLE_ROWS);
    cursor.saturating_sub(VISIBLE_ROWS - 1).min(last_top)
}

/// The open Vana'Bout page and its cursor.
fn open_page<'a>(
    mode: Option<&InputMode>,
    dynamic: Option<&'a DynamicMenu>,
) -> Option<(usize, &'a MenuProjection)> {
    let InputMode::Menu(stack) = mode? else {
        return None;
    };
    let level = stack.current()?;
    let MenuKind::Provided { route, page } = level.kind else {
        return None;
    };
    if route != MenuRoute::Quests || page != VANABOUT_PAGE {
        return None;
    }
    let projection = dynamic?.provider_projection(level.kind)?;
    Some((level.cursor, projection))
}

fn update_surface(
    mut commands: Commands,
    mode: Option<Res<InputMode>>,
    dynamic: Option<Res<DynamicMenu>>,
    view: Res<VanaboutListView>,
    surfaces: Query<(Entity, &Surface)>,
) {
    let Some((cursor, projection)) = open_page(mode.as_deref(), dynamic.as_deref()) else {
        for (entity, _) in &surfaces {
            commands.entity(entity).despawn();
        }
        return;
    };
    let key = DrawKey {
        projection: projection.key,
        rows: view.rows.clone(),
        cursor,
    };
    if surfaces.iter().any(|(_, surface)| surface.0 == key) {
        return;
    }
    for (entity, _) in &surfaces {
        commands.entity(entity).despawn();
    }
    spawn_surface(&mut commands, key, projection);
}

fn spawn_surface(commands: &mut Commands, key: DrawKey, projection: &MenuProjection) {
    let (mut node, background, border) = chrome::menu_frame();
    node.position_type = PositionType::Absolute;
    node.left = space::MARGIN.val();
    node.top = space::BELOW_TOP_ROW.val();
    node.width = WINDOW_WIDTH.val();
    node.min_height = HEADING_HEIGHT
        .plus(ROW_HEIGHT.times(VISIBLE_ROWS as f32))
        .plus(TOP_PADDING.times(2.0))
        .val();
    node.flex_direction = FlexDirection::Column;
    node.padding = UiRect::vertical(TOP_PADDING.val());
    let cursor = key.cursor;
    let first = first_visible_row(cursor, projection.rows.len());
    let shown: Vec<(usize, MenuRowSelection, VanaboutListRow)> = projection
        .rows
        .iter()
        .zip(&key.rows)
        .enumerate()
        .skip(first)
        .take(VISIBLE_ROWS)
        .map(|(index, (row, view))| {
            let selection = MenuRowSelection {
                projection: projection.key,
                row: row.id,
            };
            (index, selection, view.clone())
        })
        .collect();
    commands
        .spawn((
            crate::components::InGameEntity,
            Surface(key),
            CoversCompassClock,
            node,
            background,
            border,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|panel| {
            panel.spawn((
                Text::new(HEADING),
                style::text_font(text_size::BODY),
                style::text_outline(),
                TextColor(theme::TEXT),
                Node {
                    align_self: AlignSelf::Center,
                    min_height: HEADING_HEIGHT.val(),
                    ..default()
                },
            ));
            for (index, selection, row) in shown {
                spawn_row(panel, index, selection, &row, index == cursor);
            }
        });
}

fn spawn_row(
    panel: &mut ChildSpawnerCommands,
    index: usize,
    selection: MenuRowSelection,
    row: &VanaboutListRow,
    selected: bool,
) {
    panel
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                min_height: ROW_HEIGHT.val(),
                padding: UiRect::left(NAME_INSET.val()),
                ..default()
            },
            Row { index, selection },
            Button,
            Hovered::default(),
        ))
        .with_children(|line| {
            let Some(progress) = row.progress_text() else {
                return;
            };
            line.spawn(Node {
                position_type: PositionType::Absolute,
                left: ORB_LEFT.val(),
                top: Length::points(4.0).val(),
                width: ORB.val(),
                height: ORB.val(),
                border_radius: BorderRadius::all(Val::Percent(50.0)),
                ..default()
            })
            .insert(BackgroundColor(ORB_CENTRE));
            line.spawn((
                Text::new(row.name.clone().unwrap_or_default()),
                style::text_font(text_size::BODY),
                style::text_outline(),
                TextColor(if selected { CURSOR_ROW } else { theme::TEXT }),
            ));
            line.spawn(Node {
                flex_direction: FlexDirection::Row,
                align_self: AlignSelf::FlexEnd,
                align_items: AlignItems::Center,
                margin: UiRect::right(GAUGE_RIGHT.val()),
                ..default()
            })
            .with_children(|gauge| {
                gauge
                    .spawn((
                        Node {
                            width: GAUGE_WIDTH.val(),
                            height: GAUGE_HEIGHT.val(),
                            border_radius: BorderRadius::all(GAUGE_HEIGHT.val()),
                            ..default()
                        },
                        BackgroundColor(GAUGE_TRACK),
                    ))
                    .with_children(|track| {
                        track.spawn((
                            Node {
                                width: Val::Percent(row.gauge_fraction() * 100.0),
                                height: Val::Percent(100.0),
                                border_radius: BorderRadius::all(GAUGE_HEIGHT.val()),
                                ..default()
                            },
                            BackgroundColor(GAUGE_FILL),
                        ));
                    });
                gauge.spawn((
                    Text::new(progress),
                    style::text_font(text_size::SMALL),
                    style::text_outline(),
                    TextColor(theme::TEXT),
                    Node {
                        margin: UiRect::left(space::GUTTER.val()),
                        ..default()
                    },
                ));
            });
        });
}

fn pointer_intents(
    mut presses: MessageReader<PointerPress>,
    mode: Option<Res<InputMode>>,
    dynamic: Option<Res<DynamicMenu>>,
    rows: Query<&Row>,
    hovered: Query<(&Row, &Hovered), Changed<Hovered>>,
    parents: Query<&ChildOf>,
    mut hover: MessageWriter<MenuProviderHovered>,
    mut activate: MessageWriter<MenuRowActivated>,
) {
    let pressed = super::primary_pressed_rows(&mut presses, &rows, &parents);
    if open_page(mode.as_deref(), dynamic.as_deref()).is_none() {
        return;
    }
    for (row, state) in &hovered {
        if state.0 {
            hover.write(MenuProviderHovered(row.selection));
        }
    }
    for row in pressed {
        activate.write(MenuRowActivated {
            slot: row.index,
            provider: Some(row.selection),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::menu_navigation::{
        MenuPageContent, MenuPresentation, MenuProviderId, MenuProviderRow, MenuProviders,
        MenuRowAction, MenuRowId, MenuSurface, MenuVerticalPolicy,
    };
    use crate::MenuStack;

    fn view_row(slot: u8, name: Option<&str>, count: u32, required: Option<u32>) -> VanaboutListRow {
        VanaboutListRow {
            slot,
            id: u16::from(slot),
            name: name.map(str::to_owned),
            count,
            required,
            removable: slot <= 52,
            class: VanaboutRowClass::InLog,
        }
    }

    fn app(rows: Vec<VanaboutListRow>, cursor: usize) -> App {
        let mut providers = MenuProviders::default();
        let owner = MenuProviderId("vanabout-list-test");
        providers.register(MenuRoute::Quests, owner).unwrap();
        providers
            .publish_presented(
                MenuRoute::Quests,
                owner,
                VANABOUT_PAGE,
                MenuPageContent {
                    title: "RoE".into(),
                    rows: rows
                        .iter()
                        .map(|row| MenuProviderRow {
                            id: MenuRowId(u64::from(row.slot)),
                            label: row.name.clone().unwrap_or_default(),
                            help: String::new(),
                            enabled: true,
                            action: MenuRowAction::ReadOnly,
                        })
                        .collect(),
                    vertical: MenuVerticalPolicy::Clamp,
                    presentation: MenuPresentation {
                        surface: MenuSurface::FeatureOwned,
                        ..default()
                    },
                },
            )
            .unwrap();
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Provided {
            route: MenuRoute::Quests,
            page: VANABOUT_PAGE,
        });
        stack.current_mut().unwrap().cursor = cursor;
        let projection = providers
            .projection(MenuRoute::Quests, VANABOUT_PAGE)
            .cloned();
        let mut app = App::new();
        app.insert_resource(InputMode::Menu(stack))
            .insert_resource(DynamicMenu {
                provider: projection,
                ..default()
            })
            .insert_resource(VanaboutListView { rows })
            .add_systems(Update, update_surface);
        app
    }

    fn texts(app: &mut App) -> Vec<String> {
        app.world_mut()
            .query::<&Text>()
            .iter(app.world())
            .map(|text| text.0.clone())
            .collect()
    }

    #[test]
    fn the_gauge_is_clamped_at_full() {
        assert_eq!(view_row(43, Some("A"), 1, Some(4)).gauge_fraction(), 0.25);
        assert_eq!(view_row(44, Some("B"), 2, Some(1)).gauge_fraction(), 1.0);
        assert_eq!(view_row(45, None, 2, None).gauge_fraction(), 0.0);
        assert_eq!(view_row(44, Some("B"), 2, Some(1)).progress_text().as_deref(), Some("2/1"));
    }

    #[test]
    fn each_row_draws_its_name_and_progress_and_a_blank_row_draws_nothing() {
        let mut app = app(
            vec![
                view_row(43, Some("Thanks and Come Again! (VB)"), 1, Some(3)),
                view_row(44, None, 1, None),
                view_row(62, Some("Lizard Skins (VBD)"), 0, Some(1)),
            ],
            0,
        );
        app.update();
        assert_eq!(
            texts(&mut app),
            [
                HEADING,
                "Thanks and Come Again! (VB)",
                "1/3",
                "Lizard Skins (VBD)",
                "0/1"
            ]
        );
        assert_eq!(app.world_mut().query::<&Row>().iter(app.world()).count(), 3);
    }

    #[test]
    fn seven_rows_show_and_the_window_follows_the_cursor() {
        assert_eq!(first_visible_row(0, 14), 0);
        assert_eq!(first_visible_row(6, 14), 0);
        assert_eq!(first_visible_row(7, 14), 1);
        assert_eq!(first_visible_row(13, 14), 7);
        assert_eq!(first_visible_row(3, 5), 0);
        let rows = (43..57)
            .map(|slot| view_row(slot, Some("Row"), 0, Some(1)))
            .collect();
        let mut app = app(rows, 13);
        app.update();
        let shown: Vec<usize> = app
            .world_mut()
            .query::<&Row>()
            .iter(app.world())
            .map(|row| row.index)
            .collect();
        assert_eq!(shown.len(), VISIBLE_ROWS);
        assert!(shown.contains(&13) && !shown.contains(&6));
    }

    #[test]
    fn the_surface_is_removed_when_the_page_closes() {
        let mut app = app(vec![view_row(62, Some("Lizard Skins (VBD)"), 0, Some(1))], 0);
        app.update();
        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
        app.update();
        assert!(texts(&mut app).is_empty());
    }
}
