//! The Status > Unity pages drawn as the left information window: Unity
//! Information, Ranking Information and its two ranking lists.
//!
//! The Unity owner publishes the rows through the shared provider projection
//! and describes the current setting in [`UnityInfoView`]. This plugin draws
//! the window under the help-bar title: a centred heading, the information
//! rows in the text colour, and an orb before each Unity chat setting that
//! is lit on the current one. It also turns pointer presses on the setting
//! rows into row activation. The reference page is described in
//! docs/unity-info-observations-20261201.json.

use crate::hud::list_hover::ListHover;
use bevy::picking::{events::PointerPress, hover::Hovered};
use bevy::prelude::*;
use bevy::ui_widgets::Button;

use super::layout::{HudPlace, HudRegion};
use super::menu::{DynamicMenu, MenuRowActivated};
use super::menu_navigation::{
    MenuNavigationSet, MenuPageId, MenuProjection, MenuProjectionKey, MenuProviderHovered,
    MenuProviderRow, MenuRoute, MenuRowId, MenuRowSelection,
};
use super::style::{self, space, text_size, theme, Length};
use super::{chrome, item_screen::CoversCompassClock, list_view};
use crate::hud::window_effect::WindowIdentity;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::input_mode::{InputMode, MenuKind};

/// The page of the Unity route that this plugin draws.
pub const UNITY_INFO_PAGE: MenuPageId = MenuPageId(1);

/// The Ranking Information page.
pub const RANKING_PAGE: MenuPageId = MenuPageId(2);

/// The Ranking Results list, then the Partial Ranking Results list.
pub const LIST_PAGES: [MenuPageId; 2] = [MenuPageId(3), MenuPageId(4)];

/// Rows of a ranking list drawn at once. The reference draws eight and
/// scrolls through the other three.
const LIST_VISIBLE: usize = 8;

/// The heading inside the window.
pub const HEADING: &str = "Unity Information";

const RANKING_HEADING: &str = "Ranking Information";

/// The headings of the two ranking lists, in [`LIST_PAGES`] order.
pub const LIST_TITLES: [&str; 2] = ["Ranking Results", "Partial Ranking Results"];

/// Heading of the Unity Points box shown beside the Unity submenu.
pub const POINTS_HEADING: &str = "Unity Points";

/// The points ceiling the reference shows after the slash.
pub const UNITY_POINTS_MAX: u32 = 99_999;

/// Column order of the Unity Points box, above the Solo party frame.
const UNITY_POINTS_ORDER: i8 = 2;

/// The space right of the box's value beyond its padding, from the reference box.
const POINTS_VALUE_INSET: Length = Length::points(8.0);

const WINDOW_WIDTH: Length = Length::points(366.0);
const ROW_HEIGHT: Length = Length::points(25.0);
const TOP_PADDING: Length = Length::points(8.0);
const TEXT_INSET: Length = Length::points(16.0);
/// A setting label sits right of its orb.
const SETTING_INSET: Length = Length::points(41.0);
/// Where an information row's value column starts, from the text inset.
const VALUE_COLUMN: Length = Length::points(250.0);
const ORB_LEFT: Length = Length::points(22.0);
const ORB_LIT: Length = Length::points(14.0);
const ORB_DIM: Length = Length::points(8.0);
const RANK_COLUMN: Length = Length::points(41.0);
const POINTS_COLUMN: Length = Length::points(70.0);
const ARROW_INSET: Length = Length::points(10.0);

/// The text color of the cursor row, sampled from the reference.
const CURSOR_ROW: Color = Color::Srgba(Srgba::new(1.0, 0.47, 0.80, 1.0));
const ORB_LIT_CENTRE: Color = Color::Srgba(Srgba::new(0.65, 1.0, 0.37, 1.0));
const ORB_LIT_RIM: Color = Color::Srgba(Srgba::new(0.90, 0.75, 0.25, 1.0));
const ORB_DIM_CENTRE: Color = Color::Srgba(Srgba::new(0.59, 0.70, 0.35, 1.0));

/// Present while this plugin draws the page. The Unity owner publishes the
/// page as feature-owned only then.
#[derive(Resource)]
pub struct UnityInfoPresentationAvailable;

/// What the owner says about the drawing.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct UnityInfoView {
    /// The setting row that holds the current Unity chat setting.
    pub current_setting: Option<MenuRowId>,
    /// The value drawn in the column right of an information row's label.
    pub values: Vec<(MenuRowId, String)>,
    /// The rank and points columns of each ranking list, in row order.
    pub lists: [Vec<(String, String)>; 2],
}

#[derive(Component)]
struct Surface(DrawKey);

#[derive(Clone, PartialEq, Eq)]
struct DrawKey {
    projection: MenuProjectionKey,
    rows: Vec<(MenuRowId, String)>,
    cursor: usize,
    current: Option<MenuRowId>,
    values: Vec<(MenuRowId, String)>,
    page: MenuPageId,
    columns: Vec<(String, String)>,
    /// The first ranking row drawn.
    top: usize,
}

#[derive(Component)]
struct ValueText;

/// Root of the Unity Points box.
#[derive(Component)]
pub struct UnityPointsBox;

/// The "points/max" line of the Unity Points box.
#[derive(Component)]
pub struct UnityPointsValue;

#[derive(Component)]
struct Row {
    index: usize,
    selection: MenuRowSelection,
}

pub struct UnityInfoPresentationPlugin;

impl Plugin for UnityInfoPresentationPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(UnityInfoPresentationAvailable)
            .init_resource::<UnityInfoView>()
            .add_message::<PointerPress>()
            .add_message::<MenuRowActivated>()
            .add_message::<MenuProviderHovered>()
            .add_systems(Update, pointer_intents.in_set(MenuNavigationSet::Pointer))
            .add_systems(
                Update,
                update_surface
                    .after(MenuNavigationSet::Presentation)
                    .before(chrome::apply_panel_chrome),
            )
            .add_systems(
                Update,
                update_unity_points_box.before(chrome::apply_panel_chrome),
            );
    }
}

/// The open Unity page that this plugin draws, and its cursor.
fn open_page<'a>(
    mode: Option<&InputMode>,
    dynamic: Option<&'a DynamicMenu>,
) -> Option<(MenuPageId, usize, &'a MenuProjection)> {
    let InputMode::Menu(stack) = mode? else {
        return None;
    };
    let level = stack.current()?;
    let MenuKind::Provided { route, page } = level.kind else {
        return None;
    };
    let drawn = [UNITY_INFO_PAGE, RANKING_PAGE].contains(&page) || LIST_PAGES.contains(&page);
    if route != MenuRoute::Unity || !drawn {
        return None;
    }
    let projection = dynamic?.provider_projection(level.kind)?;
    Some((page, level.cursor, projection))
}

/// The first row drawn after `cursor` moves: the window moves only as far as
/// the cursor pushes it.
fn follow_cursor(top: usize, cursor: usize, total: usize) -> usize {
    top.clamp((cursor + 1).saturating_sub(LIST_VISIBLE), cursor)
        .min(total.saturating_sub(LIST_VISIBLE))
}

/// True while the menu stack holds the Unity route of Status: its pages, and
/// the search results that take the Unity Lists page's place
/// (docs/unity-lists-observations-20261221.json `unity_points_box`).
fn unity_menu_open(mode: Option<&InputMode>) -> bool {
    let Some(InputMode::Menu(stack)) = mode.map(InputMode::menu_presentation) else {
        return false;
    };
    stack.levels.iter().any(|level| {
        matches!(
            level.kind,
            MenuKind::Provided {
                route: MenuRoute::Unity,
                ..
            }
        )
    })
}

/// The Unity Points box, shown at the lower right while the Unity route is
/// open and removed when it closes. The value is `—/99999` until the server
/// reports the points.
fn update_unity_points_box(
    mut commands: Commands,
    mode: Option<Res<InputMode>>,
    state: Option<Res<SceneState>>,
    boxes: Query<Entity, With<UnityPointsBox>>,
    mut values: Query<&mut Text, With<UnityPointsValue>>,
) {
    if !unity_menu_open(mode.as_deref()) {
        for entity in &boxes {
            commands.entity(entity).despawn();
        }
        return;
    }
    let points = state.and_then(|state| state.snapshot.unity_info.unity_points);
    if boxes.is_empty() {
        let (node, background, border) = chrome::menu_frame();
        commands
            .spawn((
                kuluu_render_core::components::InGameEntity,
                UnityPointsBox,
                HudPlace::at(HudRegion::RightColumn).order(UNITY_POINTS_ORDER),
                Node {
                    width: space::PANEL_WIDTH.val(),
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::axes(Length::points(4.0).val(), Length::points(4.0).val()),
                    row_gap: Length::points(2.0).val(),
                    ..node
                },
                background,
                border,
                GlobalZIndex(style::WINDOW_Z),
            ))
            .with_children(|box_| {
                // The reference box sets its title left and its value right.
                box_.spawn((
                    Node {
                        align_self: AlignSelf::FlexStart,
                        ..default()
                    },
                    Text::new(POINTS_HEADING),
                    style::text_font(text_size::SMALL),
                    style::text_outline(),
                    TextColor(theme::TEXT),
                ));
                box_.spawn((
                    UnityPointsValue,
                    Node {
                        align_self: AlignSelf::FlexEnd,
                        margin: UiRect::right(POINTS_VALUE_INSET.val()),
                        ..default()
                    },
                    Text::new(points_text(points)),
                    style::text_font(text_size::VALUE),
                    style::text_outline(),
                    TextColor(theme::TEXT),
                ));
            });
        return;
    }
    let want = points_text(points);
    for mut text in &mut values {
        if text.0 != want {
            text.0 = want.clone();
        }
    }
}

/// The Unity Points line: the points over the ceiling, or the placeholder.
pub fn points_text(points: Option<u32>) -> String {
    match points {
        Some(points) => format!("{points}/{UNITY_POINTS_MAX}"),
        None => format!("{}/{}", super::status_text::MISSING_VALUE, UNITY_POINTS_MAX),
    }
}

fn update_surface(
    mut commands: Commands,
    mode: Option<Res<InputMode>>,
    dynamic: Option<Res<DynamicMenu>>,
    view: Res<UnityInfoView>,
    surfaces: Query<(Entity, &Surface)>,
) {
    let Some((page, cursor, projection)) = open_page(mode.as_deref(), dynamic.as_deref()) else {
        for (entity, _) in &surfaces {
            commands.entity(entity).despawn();
        }
        return;
    };
    let key = DrawKey {
        projection: projection.key,
        rows: projection
            .rows
            .iter()
            .map(|row| (row.id, row.label.clone()))
            .collect(),
        cursor,
        current: view.current_setting,
        values: view.values.clone(),
        page,
        columns: list_index(page)
            .map(|list| view.lists[list].clone())
            .unwrap_or_default(),
        top: list_index(page).map_or(0, |_| {
            let top = surfaces
                .iter()
                .find(|(_, surface)| surface.0.page == page)
                .map_or(0, |(_, surface)| surface.0.top);
            follow_cursor(top, cursor, projection.rows.len())
        }),
    };
    if surfaces.iter().any(|(_, surface)| surface.0 == key) {
        return;
    }
    for (entity, _) in &surfaces {
        commands.entity(entity).despawn();
    }
    spawn_surface(&mut commands, key, projection);
}

fn list_index(page: MenuPageId) -> Option<usize> {
    LIST_PAGES.iter().position(|list| *list == page)
}

fn spawn_surface(commands: &mut Commands, key: DrawKey, projection: &MenuProjection) {
    let (mut node, background, border) = chrome::menu_frame();
    node.position_type = PositionType::Absolute;
    node.left = space::MARGIN.val();
    node.top = space::BELOW_TOP_ROW.val();
    node.width = WINDOW_WIDTH.val();
    node.flex_direction = FlexDirection::Column;
    node.padding = UiRect::vertical(TOP_PADDING.val());
    if key.page == RANKING_PAGE {
        // The reference draws the Ranking Information window as tall as its lists.
        node.min_height = ROW_HEIGHT.times(LIST_VISIBLE as f32 + 1.5).val();
    }
    if let Some(list) = list_index(key.page) {
        return spawn_list(commands, (node, background, border), list, key, projection);
    }
    let (cursor, current) = (key.cursor, key.current);
    let ranking = key.page == RANKING_PAGE;
    let values = key.values.clone();
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            list_identity(&key),
            Surface(key),
            CoversCompassClock,
            node,
            background,
            border,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|panel| {
            panel.spawn((
                Text::new(if ranking { RANKING_HEADING } else { HEADING }),
                style::text_font(text_size::BODY),
                style::text_outline(),
                TextColor(theme::TEXT),
                Node {
                    align_self: AlignSelf::Center,
                    min_height: ROW_HEIGHT.val(),
                    ..default()
                },
            ));
            for (index, row) in projection.rows.iter().enumerate() {
                // The setting rows are the enabled ones; the rest only inform.
                let setting = row.enabled;
                let selected = setting && index == cursor;
                if ranking {
                    panel
                        .spawn(row_bundle(index, row, projection))
                        .with_children(|line| {
                            spawn_orb(line, false);
                            line.spawn(text(&row.label, selected));
                        });
                    continue;
                }
                let mut line = panel.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    min_height: ROW_HEIGHT.val(),
                    padding: UiRect::left(if setting { Val::ZERO } else { TEXT_INSET.val() }),
                    ..default()
                });
                if setting {
                    line.insert((
                        Row {
                            index,
                            selection: MenuRowSelection {
                                projection: projection.key,
                                row: row.id,
                            },
                        },
                        Button,
                        Hovered::default(),
                    ));
                }
                line.with_children(|line| {
                    if setting {
                        spawn_orb(line, current == Some(row.id));
                    }
                    let value = values.iter().find(|(id, _)| *id == row.id);
                    let mut label = line.spawn((
                        Text::new(row.label.clone()),
                        style::text_font(text_size::BODY),
                        style::text_outline(),
                        TextColor(if selected { CURSOR_ROW } else { theme::TEXT }),
                    ));
                    if value.is_some() {
                        label.insert(Node {
                            min_width: VALUE_COLUMN.val(),
                            ..default()
                        });
                    }
                    if let Some((_, value)) = value {
                        line.spawn((
                            ValueText,
                            Text::new(value.clone()),
                            style::text_font(text_size::BODY),
                            style::text_outline(),
                            TextColor(theme::TEXT),
                        ));
                    }
                });
            }
        });
}

fn text(label: &str, selected: bool) -> impl Bundle {
    (
        Text::new(label),
        style::text_font(text_size::BODY),
        style::text_outline(),
        TextColor(if selected { CURSOR_ROW } else { theme::TEXT }),
    )
}

/// A pointer row of a ranking page.
/// A row that takes the cursor. Its [`spawn_orb`] column starts it.
fn row_bundle(index: usize, row: &MenuProviderRow, projection: &MenuProjection) -> impl Bundle {
    (
        Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            min_height: ROW_HEIGHT.val(),
            padding: UiRect::right(TEXT_INSET.val()),
            ..default()
        },
        Row {
            index,
            selection: MenuRowSelection {
                projection: projection.key,
                row: row.id,
            },
        },
        Button,
        Hovered::default(),
    )
}

fn list_identity(key: &DrawKey) -> WindowIdentity {
    WindowIdentity::page("unity", key.projection.route, key.page.0)
}

/// One ranking list: a heading between the arrows that swap the lists, then
/// eight rows of rank, Unity name and points beside a scrollbar.
fn spawn_list(
    commands: &mut Commands,
    (node, background, border): (Node, BackgroundColor, impl Bundle),
    list: usize,
    key: DrawKey,
    projection: &MenuProjection,
) {
    let (cursor, top) = (key.cursor, key.top);
    let columns = key.columns.clone();
    let total = projection.rows.len();
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            list_identity(&key),
            Surface(key),
            CoversCompassClock,
            node,
            background,
            border,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|panel| {
            panel
                .spawn(Node {
                    justify_content: JustifyContent::SpaceBetween,
                    min_height: ROW_HEIGHT.val(),
                    padding: UiRect::horizontal(ARROW_INSET.val()),
                    ..default()
                })
                .with_children(|head| {
                    head.spawn(text("\u{25C0}", false));
                    head.spawn(text(LIST_TITLES[list], false));
                    head.spawn(text("\u{25B6}", false));
                });
            for (index, row) in projection
                .rows
                .iter()
                .enumerate()
                .skip(top)
                .take(LIST_VISIBLE)
            {
                let selected = index == cursor;
                let (rank, points) = columns.get(index).cloned().unwrap_or_default();
                panel
                    .spawn(row_bundle(index, row, projection))
                    .with_children(|line| {
                        spawn_orb(line, false);
                        line.spawn((
                            Node {
                                width: RANK_COLUMN.val(),
                                ..default()
                            },
                            children![text(&rank, selected)],
                        ));
                        line.spawn((
                            Node {
                                flex_grow: 1.0,
                                ..default()
                            },
                            children![text(&row.label, selected)],
                        ));
                        line.spawn((
                            Node {
                                min_width: POINTS_COLUMN.val(),
                                ..default()
                            },
                            children![text(&points, selected)],
                        ));
                    });
            }
            list_view::spawn_still_page_scrollbar(
                panel,
                Node {
                    position_type: PositionType::Absolute,
                    right: Val::ZERO,
                    top: ROW_HEIGHT.val(),
                    bottom: Val::ZERO,
                    width: space::SCROLL_BAR_WIDTH.val(),
                    ..default()
                },
                list_view::list_bar_colors(),
                top,
                total,
                LIST_VISIBLE,
            );
        });
}

/// The orb's column, which ends where a row's text starts.
#[derive(Component)]
struct OrbColumn;

/// The owned vector orb in its column: a lit orb with a gold rim marks the
/// current setting, a small dim one marks the other.
fn spawn_orb(line: &mut ChildSpawnerCommands, lit: bool) {
    let (diameter, centre) = if lit {
        (ORB_LIT, ORB_LIT_CENTRE)
    } else {
        (ORB_DIM, ORB_DIM_CENTRE)
    };
    let column = (
        OrbColumn,
        Node {
            width: SETTING_INSET.val(),
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            padding: UiRect::left(ORB_LEFT.val()),
            ..default()
        },
    );
    line.spawn(column).with_children(|column| {
        let mut orb = column.spawn(Node {
            width: diameter.val(),
            height: diameter.val(),
            flex_shrink: 0.0,
            border: UiRect::all(if lit {
                Length::points(2.0).val()
            } else {
                Val::ZERO
            }),
            border_radius: BorderRadius::all(Val::Percent(50.0)),
            ..default()
        });
        orb.insert(BackgroundColor(centre));
        if lit {
            orb.insert(BorderColor::all(ORB_LIT_RIM));
        }
    });
}

fn pointer_intents(
    mut presses: MessageReader<PointerPress>,
    mode: Option<Res<InputMode>>,
    dynamic: Option<Res<DynamicMenu>>,
    rows: Query<&Row>,
    mut pointing: ListHover,
    hovered: Query<(Entity, &Row, &Hovered)>,
    parents: Query<&ChildOf>,
    mut hover: MessageWriter<MenuProviderHovered>,
    mut activate: MessageWriter<MenuRowActivated>,
) {
    let pointed = pointing.take(hovered.iter().map(|(row, _, over)| (row, over.0)));
    let pressed = super::primary_pressed_rows(&mut presses, &rows, &parents);
    if open_page(mode.as_deref(), dynamic.as_deref()).is_none() {
        return;
    }
    if let Some((_, row, _)) = pointed.and_then(|row| hovered.get(row).ok()) {
        hover.write(MenuProviderHovered(row.selection));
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

    #[test]
    fn the_list_window_moves_only_when_the_cursor_leaves_it() {
        assert_eq!(follow_cursor(0, 7, 11), 0);
        assert_eq!(follow_cursor(0, 8, 11), 1);
        assert_eq!(follow_cursor(3, 9, 11), 3);
        assert_eq!(follow_cursor(3, 2, 11), 2);
        assert_eq!(follow_cursor(3, 0, 11), 0);
        assert_eq!(follow_cursor(0, 10, 11), 3);
    }
    use crate::hud::menu_navigation::{
        MenuPageContent, MenuPresentation, MenuProviderId, MenuProviders, MenuRowAction,
        MenuSurface, MenuVerticalPolicy,
    };
    use kuluu_render_ui::input_mode::MenuStack;

    fn row(id: u64, label: &str, enabled: bool) -> MenuProviderRow {
        MenuProviderRow {
            note: None,
            id: MenuRowId(id),
            label: label.into(),
            help: String::new(),
            enabled,
            action: MenuRowAction::ReadOnly,
        }
    }

    fn app() -> App {
        let mut providers = MenuProviders::default();
        let owner = MenuProviderId("unity-info-test");
        providers.register(MenuRoute::Unity, owner).unwrap();
        providers
            .publish_presented(
                MenuRoute::Unity,
                owner,
                UNITY_INFO_PAGE,
                MenuPageContent {
                    title: "Information".into(),
                    rows: vec![
                        row(10, "Current Unity:  Pieuje", false),
                        row(16, "Active", true),
                        row(17, "Inactive", true),
                    ],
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
            route: MenuRoute::Unity,
            page: UNITY_INFO_PAGE,
        });
        stack.current_mut().unwrap().cursor = 1;
        let projection = providers
            .projection(MenuRoute::Unity, UNITY_INFO_PAGE)
            .cloned();
        let mut app = App::new();
        app.insert_resource(InputMode::Menu(stack))
            .insert_resource(DynamicMenu {
                provider: projection,
                ..default()
            })
            .init_resource::<UnityInfoView>()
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
    fn the_page_draws_a_heading_then_the_rows() {
        let mut app = app();
        app.update();
        assert_eq!(
            texts(&mut app),
            [HEADING, "Current Unity:  Pieuje", "Active", "Inactive"]
        );
    }

    #[test]
    fn a_value_draws_in_its_own_text_after_the_label() {
        let mut app = app();
        app.world_mut().resource_mut::<UnityInfoView>().values =
            vec![(MenuRowId(10), "10  3pt".into())];
        app.update();
        let values: Vec<_> = app
            .world_mut()
            .query_filtered::<&Text, With<ValueText>>()
            .iter(app.world())
            .map(|text| text.0.clone())
            .collect();
        assert_eq!(values, ["10  3pt"]);
    }

    #[test]
    fn only_the_setting_rows_take_pointer_presses() {
        let mut app = app();
        app.update();
        assert_eq!(app.world_mut().query::<&Row>().iter(app.world()).count(), 2);
    }

    fn points_app() -> App {
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Status);
        stack.push(MenuKind::Provided {
            route: MenuRoute::Unity,
            page: MenuPageId::ROOT,
        });
        let mut app = App::new();
        app.insert_resource(InputMode::Menu(stack))
            .init_resource::<SceneState>()
            .add_systems(Update, update_unity_points_box);
        app
    }

    #[test]
    fn the_points_box_shows_above_the_party_frame_while_unity_is_open() {
        let mut app = points_app();
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .unity_info
            .unity_points = Some(300);
        app.update();
        let all = texts(&mut app);
        assert_eq!(all, [POINTS_HEADING, "300/99999"]);
        let place = app
            .world_mut()
            .query_filtered::<&HudPlace, With<UnityPointsBox>>()
            .single(app.world())
            .unwrap();
        assert_eq!(place.region, HudRegion::RightColumn);
        assert_eq!(place.order, UNITY_POINTS_ORDER);

        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .unity_info
            .unity_points = Some(450);
        app.update();
        assert_eq!(texts(&mut app), [POINTS_HEADING, "450/99999"]);
    }

    #[test]
    fn the_points_box_sets_the_title_left_and_the_value_right() {
        let mut app = points_app();
        app.update();
        let sides: Vec<(String, AlignSelf)> = app
            .world_mut()
            .query::<(&Text, &Node)>()
            .iter(app.world())
            .map(|(text, node)| (text.0.clone(), node.align_self))
            .collect();
        assert_eq!(sides[0], (POINTS_HEADING.to_owned(), AlignSelf::FlexStart));
        assert_eq!(sides[1].1, AlignSelf::FlexEnd);
    }

    #[test]
    fn the_points_box_shows_the_placeholder_without_a_report() {
        let mut app = points_app();
        app.update();
        assert_eq!(texts(&mut app), [POINTS_HEADING, "—/99999"]);
    }

    #[test]
    fn the_points_box_leaves_with_the_unity_submenu() {
        let mut app = points_app();
        app.update();
        assert!(!texts(&mut app).is_empty());
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Status);
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(stack);
        app.update();
        assert!(texts(&mut app).is_empty(), "Unity submenu closed");
    }

    #[test]
    fn the_points_box_stays_under_the_unity_search_results() {
        let mut app = points_app();
        app.update();
        let mut mode = app.world_mut().resource_mut::<InputMode>();
        let InputMode::Menu(stack) = &mut *mode else {
            panic!("the Unity menu is open");
        };
        stack.push(MenuKind::Search);
        app.update();
        assert!(!texts(&mut app).is_empty());
    }

    #[test]
    fn the_surface_is_removed_when_the_page_closes() {
        let mut app = app();
        app.update();
        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
        app.update();
        assert!(texts(&mut app).is_empty());
    }

    #[test]
    fn a_scroll_bar_takes_the_shared_width() {
        let mut app = App::new();
        app.add_systems(Startup, |mut commands: Commands| {
            let mut providers = MenuProviders::default();
            let owner = MenuProviderId("unity-list-test");
            providers.register(MenuRoute::Unity, owner).unwrap();
            providers
                .publish_presented(
                    MenuRoute::Unity,
                    owner,
                    LIST_PAGES[0],
                    MenuPageContent {
                        title: "Ranking".into(),
                        rows: (0..LIST_VISIBLE as u64 + 3)
                            .map(|id| row(id, "Unity", true))
                            .collect(),
                        vertical: MenuVerticalPolicy::Clamp,
                        presentation: MenuPresentation {
                            surface: MenuSurface::FeatureOwned,
                            ..default()
                        },
                    },
                )
                .unwrap();
            let projection = providers
                .projection(MenuRoute::Unity, LIST_PAGES[0])
                .unwrap();
            let key = DrawKey {
                projection: projection.key,
                rows: Vec::new(),
                cursor: 0,
                current: None,
                values: Vec::new(),
                page: LIST_PAGES[0],
                columns: Vec::new(),
                top: 0,
            };
            spawn_surface(&mut commands, key, projection);
        });
        app.update();
        assert_eq!(
            list_view::drawn_bar_width(app.world_mut(), list_view::list_bar_colors().1),
            Some(space::SCROLL_BAR_WIDTH.val())
        );
    }

    /// Each setting row keeps its orb column before its label at each UI Scale,
    /// inside the panel and in row order; at scale 1 the orb and label keep
    /// their old places.
    #[test]
    fn the_orb_column_keeps_the_orb_and_label_places() {
        use bevy::ui::UiGlobalTransform;
        for scale in [1.0, 1.5, 2.0] {
            let fixture = self::app();
            let mode = fixture.world().resource::<InputMode>().clone();
            let provider = fixture.world().resource::<DynamicMenu>().provider.clone();
            let mut app = crate::hud::icon_cell::tests::layout_app();
            app.insert_resource(mode)
                .insert_resource(DynamicMenu {
                    provider,
                    ..default()
                })
                .init_resource::<UnityInfoView>()
                .insert_resource(UiScale(scale))
                .add_systems(Update, update_surface);
            for _ in 0..4 {
                app.update();
            }
            let world = app.world_mut();
            let columns: Vec<(Entity, Entity)> = world
                .query_filtered::<(Entity, &ChildOf), With<OrbColumn>>()
                .iter(world)
                .map(|(column, row)| (column, row.parent()))
                .collect();
            assert_eq!(columns.len(), 2);
            let rect = |entity: Entity| {
                let computed = world.get::<ComputedNode>(entity).expect("laid out");
                let transform = world.get::<UiGlobalTransform>(entity).expect("laid out");
                Rect::from_center_size(transform.translation / scale, computed.size() / scale)
            };
            let mut rows = Vec::new();
            for (column, row) in columns {
                let label = world
                    .get::<Children>(row)
                    .expect("row parts")
                    .iter()
                    .find(|child| world.get::<Text>(*child).is_some())
                    .expect("a label");
                let orb = world.get::<Children>(column).expect("an orb")[0];
                let panel = rect(world.get::<ChildOf>(row).expect("panel").parent());
                let (row, orb, label) = (rect(row), rect(orb), rect(label));
                assert!(orb.max.x <= label.min.x + 0.5, "scale {scale}");
                for part in [orb, label] {
                    assert!(
                        panel.contains(part.min) && panel.contains(part.max),
                        "scale {scale}: {part:?} outside {panel:?}"
                    );
                }
                if scale == 1.0 {
                    assert!((orb.min.x - row.min.x - ORB_LEFT.pt()).abs() <= 1.0);
                    assert!((label.min.x - row.min.x - SETTING_INSET.pt()).abs() <= 1.0);
                    assert!((orb.center().y - row.center().y).abs() <= 1.0);
                }
                rows.push(row);
            }
            rows.sort_by(|a, b| a.min.y.total_cmp(&b.min.y));
            assert!(rows[1].min.y >= rows[0].max.y - 0.5, "scale {scale}");
        }
    }
}
