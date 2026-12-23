//! The lists the Help Desk opens below its entry page: the Adventuring Primer
//! topics and entries, the support requests and the Config menu.
//!
//! The Help Desk owner publishes each page through the shared provider
//! projection and describes its drawing in [`HelpDeskListPages`]. This plugin
//! draws the framed list that replaces the Commands window, compass and clock
//! while a page is open, and turns pointer presses into row activation. Rows
//! keep their provider identity, so a stale projection cannot activate.

use std::collections::BTreeMap;

use bevy::ecs::system::SystemParam;
use bevy::picking::{events::PointerPress, hover::Hovered};
use bevy::prelude::*;
use bevy::ui_widgets::Button;

use super::help_desk::HelpDeskArt;
use super::help_desk_page::PrimerPageView;
use super::item_screen::CoversCompassClock;
use super::list_view::{ScrollGripDrag, ScrollGripKey};
use super::menu::{DynamicMenu, MenuRowActivated};
use super::menu_navigation::{
    MenuNavigationSet, MenuPageId, MenuProjection, MenuProviderHovered, MenuRoute, MenuRowSelection,
};
use super::style::{space, text_size, theme, Length};
use super::HudCursorArt;
use super::{chrome, list_view, style};
use kuluu_render_ui::input_mode::{InputMode, MenuKind};
use kuluu_render_ui::ui_element_atlas::spawn_element_quads;

/// The text color of the cursor row in the lists, sampled from the reference
/// (artifacts/parity-survey-20261111/ref-r1/r08r.png).
const CURSOR_ROW: Color = Color::Srgba(Srgba::new(1.0, 0.44, 0.69, 1.0));
/// The scroll thumb of a list that outgrows its window.
const THUMB: Color = Color::Srgba(Srgba::new(1.0, 0.88, 0.89, 1.0));
const TRACK: Color = Color::Srgba(Srgba::new(0.47, 0.50, 0.70, 1.0));
/// The arrows at both ends of an entry list's header.
const HEADER_ARROW: Color = Color::Srgba(Srgba::new(0.85, 0.25, 0.25, 1.0));

const WINDOW_WIDTH: Length = Length::points(366.0);
const WINDOW_HEIGHT: Length = Length::points(248.0);
const BULLET: Length = Length::points(7.0);
const SCROLLBAR_WIDTH: Length = Length::points(6.0);
const ARROW_INSET: Length = Length::points(16.0);
/// Where the hand's tip rests, measured from the window's left edge.
const HAND_TIP: Length = Length::points(34.0);

/// The measured spacing of one kind of list.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ListLayout {
    /// The Primer topics: six rows of one line.
    Topics,
    /// A topic's entries under their header: eight rows in view.
    Entries,
    /// Support requests: rows that wrap onto further lines.
    Wrapped,
    /// The Config menu: three rows under a left-aligned title, then a notice
    /// paragraph that clips at the window's bottom.
    Config,
}

struct Metrics {
    top_padding: Length,
    row_min_height: Length,
    row_gap: Length,
    label_indent: Length,
    bullet_left: Length,
    visible: usize,
}

impl ListLayout {
    fn metrics(self) -> Metrics {
        match self {
            Self::Topics => Metrics {
                top_padding: Length::points(25.0),
                row_min_height: Length::points(27.0),
                row_gap: Length::points(0.0),
                label_indent: Length::points(55.0),
                bullet_left: Length::points(42.0),
                visible: usize::MAX,
            },
            Self::Entries => Metrics {
                top_padding: Length::points(10.0),
                row_min_height: Length::points(23.0),
                row_gap: Length::points(0.0),
                label_indent: Length::points(55.0),
                bullet_left: Length::points(42.0),
                visible: 8,
            },
            Self::Wrapped => Metrics {
                top_padding: Length::points(20.0),
                row_min_height: Length::points(15.0),
                row_gap: Length::points(9.0),
                label_indent: Length::points(28.0),
                bullet_left: Length::points(12.0),
                visible: usize::MAX,
            },
            Self::Config => Metrics {
                top_padding: Length::points(10.0),
                row_min_height: Length::points(23.0),
                row_gap: Length::points(0.0),
                label_indent: Length::points(28.0),
                bullet_left: Length::points(12.0),
                visible: usize::MAX,
            },
        }
    }
}

/// What the owner says about drawing one page.
#[derive(Debug, Clone, PartialEq)]
pub struct HelpDeskListPage {
    pub layout: ListLayout,
    /// A title across the top with arrows at both ends.
    pub header: Option<String>,
    /// A paragraph above the rows.
    pub intro: Option<String>,
    /// A paragraph below the rows.
    pub notice: Option<String>,
    /// Whether each row draws a bullet. A row past the end draws one.
    pub bullets: Vec<bool>,
}

/// The drawing of every page of the Help Desk route below the entry page.
#[derive(Resource, Default)]
pub struct HelpDeskListPages(BTreeMap<MenuPageId, HelpDeskListPage>);

impl HelpDeskListPages {
    pub fn set(&mut self, page: MenuPageId, drawing: HelpDeskListPage) {
        if self.0.get(&page) != Some(&drawing) {
            self.0.insert(page, drawing);
        }
    }

    pub fn clear(&mut self) {
        if !self.0.is_empty() {
            self.0.clear();
        }
    }
}

#[derive(Component)]
struct Surface {
    epoch: u64,
    key: DrawKey,
}

#[derive(Clone, PartialEq, Eq)]
struct DrawKey {
    projection: super::menu_navigation::MenuProjectionKey,
    cursor: usize,
    start: usize,
}

#[derive(Component)]
struct Row {
    index: usize,
    selection: MenuRowSelection,
}

#[derive(Component)]
struct HandFrame(usize);

const GRIP: ScrollGripKey = ScrollGripKey("help-desk");

/// Pages the list while its scroll grip is held; the cursor keeps its drawn row.
fn drag_grip(
    mut mode: ResMut<InputMode>,
    mut drag: ResMut<ScrollGripDrag>,
    mut window: ResMut<ListWindow>,
    dynamic: Option<Res<DynamicMenu>>,
    pages: Res<HelpDeskListPages>,
) {
    let InputMode::Menu(stack) = mode.bypass_change_detection() else {
        return;
    };
    let Some(level) = stack.current_mut() else {
        return;
    };
    let MenuKind::Provided { page, .. } = level.kind else {
        return;
    };
    let Some(visible) = pages
        .0
        .get(&page)
        .map(|drawing| drawing.layout.metrics().visible)
        .filter(|_| window.page == Some(page))
    else {
        return;
    };
    let Some(projection) = dynamic
        .as_deref()
        .and_then(|dynamic| dynamic.provider_projection(level.kind))
    else {
        return;
    };
    if let Some((start, cursor)) = drag.page_for(
        GRIP,
        window.start,
        level.cursor,
        projection.rows.len(),
        visible,
    ) {
        window.start = start;
        level.cursor = cursor;
        mode.set_changed();
    }
}

/// The first row in view; it follows the cursor and resets with the page.
#[derive(Resource, Default)]
struct ListWindow {
    page: Option<MenuPageId>,
    start: usize,
}

pub struct HelpDeskListPlugin;

impl Plugin for HelpDeskListPlugin {
    fn build(&self, app: &mut App) {
        list_view::add_scroll_grip(app);
        app.init_resource::<HelpDeskListPages>()
            .init_resource::<ListWindow>()
            .init_resource::<HelpDeskArt>()
            .add_message::<PointerPress>()
            .add_message::<MenuRowActivated>()
            .add_message::<MenuProviderHovered>()
            .add_systems(Update, pointer_intents.in_set(MenuNavigationSet::Pointer))
            .add_systems(
                Update,
                drag_grip
                    .run_if(resource_exists::<InputMode>)
                    .before(MenuNavigationSet::Presentation),
            )
            .add_systems(
                Update,
                (update_surface, animate_hand)
                    .chain()
                    .after(MenuNavigationSet::Presentation)
                    .before(chrome::apply_panel_chrome),
            );
    }
}

/// What decides whether a list page is open.
#[derive(SystemParam)]
struct OpenList<'w> {
    mode: Option<Res<'w, InputMode>>,
    dynamic: Option<Res<'w, DynamicMenu>>,
    pages: Res<'w, HelpDeskListPages>,
    page_view: Option<Res<'w, PrimerPageView>>,
}

impl OpenList<'_> {
    /// The open list page, its cursor, projection and drawing.
    fn current(&self) -> Option<(MenuPageId, usize, &MenuProjection, HelpDeskListPage)> {
        if self
            .page_view
            .as_deref()
            .is_some_and(PrimerPageView::is_open)
        {
            return None;
        }
        let InputMode::Menu(stack) = self.mode.as_deref()? else {
            return None;
        };
        let level = stack.current()?;
        let MenuKind::Provided { route, page } = level.kind else {
            return None;
        };
        if route != MenuRoute::HelpDesk || page == MenuPageId::ROOT {
            return None;
        }
        let projection = self.dynamic.as_deref()?.provider_projection(level.kind)?;
        let drawing = self.pages.0.get(&page)?.clone();
        Some((page, level.cursor, projection, drawing))
    }
}

fn follow(window: &mut ListWindow, page: MenuPageId, cursor: usize, visible: usize, total: usize) {
    if window.page != Some(page) {
        window.page = Some(page);
        window.start = 0;
    }
    if cursor < window.start {
        window.start = cursor;
    } else if visible != usize::MAX && cursor >= window.start + visible {
        window.start = cursor + 1 - visible;
    }
    if visible != usize::MAX {
        window.start = window.start.min(total.saturating_sub(visible));
    }
}

fn update_surface(
    mut commands: Commands,
    art: Res<HelpDeskArt>,
    list: OpenList,
    mut window: ResMut<ListWindow>,
    surfaces: Query<(Entity, &Surface)>,
) {
    let open = list.current();
    let (Some((page, cursor, projection, drawing)), true) = (open, art.drawable()) else {
        for (entity, _) in &surfaces {
            commands.entity(entity).despawn();
        }
        return;
    };
    let metrics = drawing.layout.metrics();
    let total = projection.rows.len();
    let cursor = cursor.min(total.saturating_sub(1));
    follow(&mut window, page, cursor, metrics.visible, total);
    let key = DrawKey {
        projection: projection.key,
        cursor,
        start: window.start,
    };
    if surfaces
        .iter()
        .any(|(_, surface)| surface.epoch == art.epoch && surface.key == key)
    {
        return;
    }
    for (entity, _) in &surfaces {
        commands.entity(entity).despawn();
    }
    spawn_surface(
        &mut commands,
        &art,
        art.epoch,
        key,
        projection,
        &drawing,
        &metrics,
    );
}

fn spawn_surface(
    commands: &mut Commands,
    art: &HelpDeskArt,
    epoch: u64,
    key: DrawKey,
    projection: &MenuProjection,
    drawing: &HelpDeskListPage,
    metrics: &Metrics,
) {
    let (mut node, background, border) = chrome::menu_frame();
    node.position_type = PositionType::Absolute;
    node.left = space::MARGIN.val();
    node.top = space::BELOW_TOP_ROW.val();
    node.width = WINDOW_WIDTH.val();
    if drawing.layout == ListLayout::Wrapped {
        // A support page's notice and answers can be longer than the other
        // lists' window; it grows to keep every row on screen.
        node.min_height = WINDOW_HEIGHT.val();
    } else {
        node.height = WINDOW_HEIGHT.val();
    }
    node.flex_direction = FlexDirection::Column;
    node.padding = UiRect::top(metrics.top_padding.val());
    if matches!(drawing.layout, ListLayout::Entries | ListLayout::Config) {
        // Eight entry rows and the Config rows fit the window without the
        // frame's row gap.
        node.row_gap = Val::ZERO;
    }
    node.overflow = Overflow::clip();
    let total = projection.rows.len();
    let end = if metrics.visible == usize::MAX {
        total
    } else {
        (key.start + metrics.visible).min(total)
    };
    let scrolls = metrics.visible != usize::MAX && total > metrics.visible;
    let (cursor, start) = (key.cursor, key.start);
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            Surface { epoch, key },
            CoversCompassClock,
            node,
            background,
            border,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|panel| {
            if let Some(header) = &drawing.header {
                spawn_header(panel, header, drawing.layout == ListLayout::Config);
            }
            if let Some(intro) = &drawing.intro {
                panel.spawn((
                    Text::new(intro.clone()),
                    style::text_font(text_size::BODY),
                    style::text_outline(),
                    TextColor(theme::TEXT),
                    Node {
                        margin: UiRect::axes(metrics.bullet_left.val(), Length::points(8.0).val()),
                        ..default()
                    },
                ));
            }
            for (index, row) in projection
                .rows
                .iter()
                .enumerate()
                .skip(start)
                .take(end - start)
            {
                let selected = index == cursor;
                let bullet = drawing.bullets.get(index).copied().unwrap_or(true);
                let set_apart = !bullet
                    && index
                        .checked_sub(1)
                        .is_some_and(|before| drawing.bullets.get(before).copied().unwrap_or(true));
                panel
                    .spawn((
                        Row {
                            index,
                            selection: MenuRowSelection {
                                projection: projection.key,
                                row: row.id,
                            },
                        },
                        Button,
                        Hovered::default(),
                        Node {
                            flex_direction: FlexDirection::Row,
                            align_items: AlignItems::Center,
                            min_height: metrics.row_min_height.val(),
                            margin: UiRect {
                                // A command row is set apart from the list by a blank line.
                                top: if set_apart && drawing.layout == ListLayout::Wrapped {
                                    metrics.row_min_height.plus(metrics.row_gap).val()
                                } else {
                                    Val::ZERO
                                },
                                bottom: metrics.row_gap.val(),
                                ..default()
                            },
                            padding: UiRect::right(
                                (SCROLLBAR_WIDTH.plus(Length::points(8.0))).val(),
                            ),
                            ..default()
                        },
                    ))
                    .with_children(|line| {
                        if bullet {
                            line.spawn((
                                Node {
                                    position_type: PositionType::Absolute,
                                    left: metrics.bullet_left.val(),
                                    width: BULLET.val(),
                                    height: BULLET.val(),
                                    border_radius: BorderRadius::all(Val::Percent(50.0)),
                                    ..default()
                                },
                                BackgroundColor(Color::srgb_u8(145, 170, 80)),
                            ));
                        }
                        line.spawn((
                            Text::new(row.label.clone()),
                            style::text_font(text_size::BODY),
                            style::text_outline(),
                            TextColor(if selected {
                                CURSOR_ROW
                            } else if row.enabled {
                                theme::TEXT
                            } else {
                                theme::MUTED
                            }),
                            Node {
                                margin: UiRect::left(metrics.label_indent.val()),
                                flex_basis: Val::ZERO,
                                flex_grow: 1.0,
                                ..default()
                            },
                        ));
                        if selected {
                            spawn_hand(line, art);
                        }
                    });
            }
            if let Some(notice) = &drawing.notice {
                panel.spawn((
                    Text::new(notice.clone()),
                    style::text_font(text_size::BODY),
                    style::text_outline(),
                    TextColor(theme::TEXT),
                    Node {
                        margin: UiRect {
                            left: metrics.label_indent.val(),
                            right: Length::points(12.0).val(),
                            top: Length::points(4.0).val(),
                            ..default()
                        },
                        ..default()
                    },
                ));
            }
            if scrolls {
                list_view::spawn_page_scrollbar(
                    panel,
                    Node {
                        position_type: PositionType::Absolute,
                        right: Length::points(2.0).val(),
                        top: Length::points(2.0).val(),
                        bottom: Length::points(2.0).val(),
                        width: SCROLLBAR_WIDTH.val(),
                        ..default()
                    },
                    (TRACK, THUMB),
                    GRIP,
                    start,
                    total,
                    end - start,
                );
            }
        });
}

fn spawn_header(panel: &mut ChildSpawnerCommands, header: &str, left_aligned: bool) {
    panel
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            justify_content: if left_aligned {
                JustifyContent::Start
            } else {
                JustifyContent::Center
            },
            min_height: Length::points(26.0).val(),
            margin: UiRect::bottom(Length::points(5.0).val()),
            ..default()
        })
        .with_children(|bar| {
            if !left_aligned {
                for left in [true, false] {
                    bar.spawn((
                        Text::new(if left { "\u{25C0}" } else { "\u{25B6}" }),
                        style::text_font(text_size::SMALL),
                        TextColor(HEADER_ARROW),
                        Node {
                            position_type: PositionType::Absolute,
                            left: if left { ARROW_INSET.val() } else { Val::Auto },
                            right: if left { Val::Auto } else { ARROW_INSET.val() },
                            ..default()
                        },
                    ));
                }
            }
            bar.spawn((
                Text::new(header),
                style::text_font(text_size::BODY),
                style::text_outline(),
                TextColor(theme::TEXT),
            ));
        });
}

fn spawn_hand(row: &mut ChildSpawnerCommands, art: &HelpDeskArt) {
    row.spawn(Node {
        position_type: PositionType::Absolute,
        left: HAND_TIP.val(),
        top: Length::points(4.0).val(),
        ..default()
    })
    .with_children(|hand| {
        let Some(frames) = art
            .frames
            .as_ref()
            .filter(|_| art.provider != HudCursorArt::Owned)
        else {
            super::help_desk::spawn_owned_hand(hand);
            return;
        };
        for (index, quads) in frames.iter().enumerate() {
            hand.spawn((
                HandFrame(index),
                if index == 0 {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                },
                Node {
                    position_type: PositionType::Absolute,
                    ..default()
                },
            ))
            .with_children(|frame| spawn_element_quads(frame, quads.clone(), None));
        }
    });
}

fn animate_hand(time: Option<Res<Time>>, mut frames: Query<(&HandFrame, &mut Visibility)>) {
    let current = time.map_or(0, |time| {
        (time.elapsed_secs() / list_view::POINTER_FRAME_SECS) as usize % list_view::POINTER_FRAMES
    });
    for (frame, mut visibility) in &mut frames {
        let want = if frame.0 == current {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *visibility != want {
            *visibility = want;
        }
    }
}

fn pointer_intents(
    mut presses: MessageReader<PointerPress>,
    list: OpenList,
    rows: Query<&Row>,
    hovered: Query<(&Row, &Hovered), Changed<Hovered>>,
    parents: Query<&ChildOf>,
    mut hover: MessageWriter<MenuProviderHovered>,
    mut activate: MessageWriter<MenuRowActivated>,
) {
    let pressed = super::primary_pressed_rows(&mut presses, &rows, &parents);
    if list.current().is_none() {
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
    use super::super::menu_navigation::{
        MenuPageContent, MenuPresentation, MenuProviderId, MenuProviderRow, MenuProviders,
        MenuRowAction, MenuRowId, MenuSurface, MenuVerticalPolicy,
    };
    use super::*;
    use kuluu_render_ui::ui_element_atlas::UiElementQuad;

    const PAGE: MenuPageId = MenuPageId(0x100);

    fn quad() -> UiElementQuad {
        UiElementQuad {
            image: Handle::default(),
            rect: Rect::new(-32.0, -2.0, 0.0, 18.0),
            color: Color::WHITE,
            additive: false,
            rotation: Rot2::IDENTITY,
        }
    }

    fn app(row_count: usize, layout: ListLayout, header: Option<&str>) -> App {
        let mut providers = MenuProviders::default();
        let owner = MenuProviderId("help-desk-list-test");
        providers.register(MenuRoute::HelpDesk, owner).unwrap();
        providers
            .publish_presented(
                MenuRoute::HelpDesk,
                owner,
                PAGE,
                MenuPageContent {
                    title: "Help Desk".into(),
                    rows: (0..row_count)
                        .map(|index| MenuProviderRow {
                            note: None,
                            id: MenuRowId(index as u64),
                            label: format!("Row {index}"),
                            help: String::new(),
                            enabled: true,
                            action: MenuRowAction::ReadOnly,
                        })
                        .collect(),
                    vertical: MenuVerticalPolicy::Clamp,
                    presentation: MenuPresentation {
                        surface: MenuSurface::FeatureOwned,
                        retain_root_backdrop: false,
                        counter: None,
                        underlined_row: None,
                    },
                },
            )
            .unwrap();
        let kind = MenuKind::Provided {
            route: MenuRoute::HelpDesk,
            page: PAGE,
        };
        let mut pages = HelpDeskListPages::default();
        pages.set(
            PAGE,
            HelpDeskListPage {
                layout,
                header: header.map(str::to_owned),
                intro: None,
                notice: None,
                bullets: Vec::new(),
            },
        );
        let mut app = App::new();
        app.insert_resource(HelpDeskArt::with_frames(vec![
            vec![quad()];
            list_view::POINTER_FRAMES
        ]))
        .insert_resource(pages)
        .init_resource::<ListWindow>()
        .insert_resource(InputMode::Menu(
            kuluu_render_ui::input_mode::MenuStack::direct(kind),
        ))
        .insert_resource(DynamicMenu {
            provider: providers.projection(MenuRoute::HelpDesk, PAGE).cloned(),
            ..Default::default()
        })
        .add_systems(Update, update_surface);
        app
    }

    fn count<T: Component>(app: &mut App) -> usize {
        app.world_mut().query::<&T>().iter(app.world()).count()
    }

    #[test]
    fn owned_provider_draws_the_vector_hand_with_no_retail_frames() {
        let mut app = app(12, ListLayout::Entries, Some("Basics"));
        app.insert_resource(HelpDeskArt::default());
        app.update();
        assert_eq!(count::<Surface>(&mut app), 1);
        assert_eq!(count::<HandFrame>(&mut app), 0);
        assert_eq!(count::<Row>(&mut app), 8);
    }

    #[test]
    fn a_long_list_draws_eight_rows_with_a_scroll_bar_and_covers_the_hud() {
        let mut app = app(12, ListLayout::Entries, Some("Basics"));
        app.update();
        assert_eq!(count::<Surface>(&mut app), 1);
        assert_eq!(count::<Row>(&mut app), 8);
        assert_eq!(count::<HandFrame>(&mut app), list_view::POINTER_FRAMES);
        assert_eq!(count::<CoversCompassClock>(&mut app), 1);
    }

    #[test]
    fn a_short_list_draws_every_row_and_leaving_the_page_clears_the_surface() {
        let mut app = app(6, ListLayout::Topics, None);
        app.update();
        assert_eq!(count::<Row>(&mut app), 6);
        app.insert_resource(InputMode::World);
        app.update();
        assert_eq!(count::<Surface>(&mut app), 0);
        assert_eq!(count::<Row>(&mut app), 0);
    }

    #[test]
    fn the_window_follows_the_cursor_and_resets_with_the_page() {
        let mut window = ListWindow::default();
        follow(&mut window, PAGE, 0, 8, 12);
        assert_eq!(window.start, 0);
        follow(&mut window, PAGE, 7, 8, 12);
        assert_eq!(window.start, 0);
        follow(&mut window, PAGE, 8, 8, 12);
        assert_eq!(window.start, 1);
        follow(&mut window, PAGE, 5, 8, 12);
        assert_eq!(window.start, 1);
        follow(&mut window, PAGE, 0, 8, 12);
        assert_eq!(window.start, 0);
        follow(&mut window, PAGE, 11, 8, 12);
        follow(&mut window, MenuPageId(7), 0, 8, 12);
        assert_eq!(window.start, 0);
    }
}
