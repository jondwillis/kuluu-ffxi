//! The observed Help Desk entry surface shares provider navigation, skin, and cursor assets.

use crate::hud::list_hover::ListHover;
use crate::hud::style::pt;
use std::sync::Arc;

use bevy::picking::{events::PointerRelease, hover::Hovered, Pickable};
use bevy::prelude::*;
use bevy::ui_widgets::Button;
use ffxi_dat::DatRoot;

use super::item_screen::CoversCompassClock;
use super::layout::{HudPlace, HudRegion};
use super::menu::{DynamicMenu, MenuRowActivated};
use super::menu_navigation::{
    MenuNavigationSet, MenuPageId, MenuProviderHovered, MenuRoute, MenuRowSelection,
};
use super::{chrome, list_view, menu_list, style, HudCursorArt};
use kuluu_render_ui::input_mode::{InputMode, MenuKind};
use kuluu_render_ui::list_cursor::ListViewport;
use kuluu_render_ui::row_budget::{BudgetFixed, RowBudget};
use kuluu_render_ui::ui_element_atlas::{
    spawn_element_quads, UiElementAtlas, UiElementDatRoot, UiElementQuad,
};

const ROW_WIDTH: style::Length = style::Length::points(350.0);
const ROW_HEIGHT: style::Length = style::Length::points(24.0);
const PANEL_PAD_TOP: style::Length = style::Length::points(16.0);
const KEYWORD_GAP_ABOVE: style::Length = style::Length::points(4.0);
const KEYWORD_GAP_BELOW: style::Length = style::Length::points(12.0);
const KEYWORD_INDENT: style::Length = style::Length::points(48.0);
const BULLET_INDENT: style::Length = style::Length::points(11.0);
const BULLET_TOP: style::Length = style::Length::points(6.0);
const LABEL_GAP: style::Length = style::Length::points(9.0);
/// Q&A has a lower text baseline without moving its cursor or bullet.
const FIRST_LABEL_DROP: style::Length = style::Length::points(3.0);
const HAND_LEFT: style::Length = style::Length::points(16.0);
const HAND_TOP: style::Length = style::Length::points(4.0);

pub const ROOT_HELP: &str =
    "Search for solutions to past problems or report new instances of trouble.";
pub const HELP_DESK_ROWS: [(&str, &str); 6] = [
    ("Q&A", "You can search Q&A by typing in keywords."),
    ("Adventuring Primer", "Display the adventuring primer."),
    ("Mentor Search", "Transferring to the Mentor Search."),
    ("Help Desk", "Transferring to the Help Desk."),
    ("Config", "Transferring to the Config Menu."),
    ("Back", ""),
];

/// False until the selected cursor art can be drawn; providers must not publish without it.
#[derive(Resource, Default)]
pub struct HelpDeskPresentationReady(pub bool);

#[derive(Resource, Default)]
pub(super) struct HelpDeskArt {
    source: Option<Arc<DatRoot>>,
    /// The pointer provider these frames belong to; `Owned` draws vector art and loads none.
    pub(super) provider: HudCursorArt,
    pub(super) frames: Option<Vec<Vec<UiElementQuad>>>,
    pub(super) epoch: u64,
}

impl HelpDeskArt {
    /// True when the selected provider can draw the pointer now.
    pub(super) fn drawable(&self) -> bool {
        self.provider == HudCursorArt::Owned || self.frames.is_some()
    }
}

/// Spawns the owned scalable hand under a node placed at the pointer tip.
pub(super) fn spawn_owned_hand(hand: &mut ChildSpawnerCommands) {
    use style::Length;
    hand.spawn(Node {
        position_type: PositionType::Absolute,
        left: Length::points(-4.0 - super::menu_cell_art::OWNED_POINTER_SIZE.x).val(),
        top: Length::points(-2.0).val(),
        width: Length::points(super::menu_cell_art::OWNED_POINTER_SIZE.x).val(),
        height: Length::points(super::menu_cell_art::OWNED_POINTER_SIZE.y).val(),
        ..default()
    })
    .with_children(super::menu_cell_art::spawn_owned_pointer_graphic);
}

#[cfg(test)]
impl HelpDeskArt {
    pub(super) fn with_frames(frames: Vec<Vec<UiElementQuad>>) -> Self {
        Self {
            provider: HudCursorArt::ClientDat,
            frames: Some(frames),
            ..default()
        }
    }
}

#[derive(Component)]
struct Surface(u64);

#[derive(Component)]
struct Row {
    index: usize,
    selection: Option<MenuRowSelection>,
}

/// The keyword line under the first row.
#[derive(Component)]
struct Keyword;

#[derive(Component)]
struct Hand;

#[derive(Component)]
struct HandFrame(usize);

pub struct HelpDeskPresentationPlugin;

impl Plugin for HelpDeskPresentationPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HelpDeskPresentationReady>()
            .init_resource::<HelpDeskArt>()
            .add_message::<PointerRelease>()
            .add_message::<MenuRowActivated>()
            .add_message::<MenuProviderHovered>()
            .add_systems(Update, load_art.before(MenuNavigationSet::Providers))
            .add_systems(Update, pointer_intents.in_set(MenuNavigationSet::Pointer))
            .add_systems(
                Update,
                (update_surface, ignore_hand_picking)
                    .after(MenuNavigationSet::Presentation)
                    .before(chrome::apply_panel_chrome),
            );
    }
}

fn same_source(previous: Option<&Arc<DatRoot>>, current: Option<&Arc<DatRoot>>) -> bool {
    match (previous, current) {
        (None, None) => true,
        (Some(previous), Some(current)) => Arc::ptr_eq(previous, current),
        _ => false,
    }
}

fn drawable_frames(frames: &[Vec<UiElementQuad>]) -> bool {
    frames.len() == list_view::POINTER_FRAMES
        && frames
            .iter()
            .all(|frame| !frame.is_empty() && frame.iter().all(|quad| !quad.additive()))
}

fn load_art(
    selection: Option<Res<HudCursorArt>>,
    root: Option<Res<UiElementDatRoot>>,
    atlas: Option<ResMut<UiElementAtlas>>,
    images: Option<ResMut<Assets<Image>>>,
    mut art: ResMut<HelpDeskArt>,
    mut ready: ResMut<HelpDeskPresentationReady>,
) {
    let selection = selection.as_deref().copied().unwrap_or_default();
    if selection == HudCursorArt::Owned {
        // The vector hand needs no installed art, so readiness ignores the DAT source.
        if art.provider != selection || art.frames.is_some() || art.source.is_some() {
            art.provider = selection;
            art.frames = None;
            art.source = None;
            art.epoch = art
                .epoch
                .checked_add(1)
                .expect("Help Desk source epoch exhausted");
        }
        ready.0 = true;
        return;
    }
    let current = root.as_ref().and_then(|root| root.0.as_ref());
    if art.provider != selection {
        art.provider = selection;
        art.source = None;
        art.frames = None;
        art.epoch = art
            .epoch
            .checked_add(1)
            .expect("Help Desk source epoch exhausted");
    }
    if !same_source(art.source.as_ref(), current) {
        art.source = current.cloned();
        art.frames = None;
        art.epoch = art
            .epoch
            .checked_add(1)
            .expect("Help Desk source epoch exhausted");
    }
    let providers_present = atlas.is_some() && images.is_some();
    if art.frames.is_none() {
        if let (Some(mut atlas), Some(root), Some(mut images)) = (atlas, root.as_deref(), images) {
            art.frames = (0..list_view::POINTER_FRAMES)
                .map(|index| {
                    atlas.ensure_element(list_view::POINTER_SIDE, index, root, &mut images)
                })
                .collect::<Option<Vec<_>>>()
                .filter(|frames| drawable_frames(frames));
        }
    }
    ready.0 = art.frames.is_some() && current.is_some() && providers_present;
}

fn text_layout() -> TextLayout {
    TextLayout {
        linebreak: bevy::text::LineBreak::NoWrap,
        ..default()
    }
}

fn spawn_surface(commands: &mut Commands, art: &HelpDeskArt) {
    let (mut node, background, border) = chrome::menu_frame();
    node.width = pt(366.0);
    node.margin = UiRect::top(style::space::WINDOW_TOP_INSET.val());
    node.height = pt(248.0);
    node.flex_direction = FlexDirection::Column;
    node.align_items = AlignItems::FlexStart;
    node.padding = UiRect::top(PANEL_PAD_TOP.val());
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            Surface(art.epoch),
            RowBudget::new(HELP_DESK_ROWS.len(), ROW_HEIGHT.pt()),
            CoversCompassClock,
            HudPlace::at(HudRegion::LeftStack),
            node,
            background,
            border,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|panel| {
            for (index, (label, _)) in HELP_DESK_ROWS.iter().enumerate() {
                panel
                    .spawn((
                        Row {
                            index,
                            selection: None,
                        },
                        Button,
                        Hovered::default(),
                        Node {
                            flex_direction: FlexDirection::Row,
                            align_items: AlignItems::FlexStart,
                            width: ROW_WIDTH.val(),
                            height: ROW_HEIGHT.val(),
                            flex_shrink: 0.0,
                            padding: UiRect::left(BULLET_INDENT.val()),
                            ..default()
                        },
                    ))
                    .with_children(|row| {
                        row.spawn(menu_list::bead(UiRect::top(BULLET_TOP.val())));
                        let drop = if index == 0 {
                            FIRST_LABEL_DROP.val()
                        } else {
                            Val::ZERO
                        };
                        row.spawn((
                            Text::new(*label),
                            text_layout(),
                            style::text_font(14.0),
                            style::text_outline(),
                            TextColor(if index == 0 {
                                style::theme::MUTED
                            } else {
                                style::theme::TEXT
                            }),
                            Node {
                                margin: UiRect {
                                    left: LABEL_GAP.val(),
                                    top: drop,
                                    ..default()
                                },
                                width: pt(310.0),
                                height: ROW_HEIGHT.val(),
                                flex_shrink: 0.0,
                                overflow: Overflow::clip(),
                                ..default()
                            },
                        ));
                        if index == 0 {
                            spawn_hand(row, art);
                        }
                    });
                if index == 0 {
                    panel.spawn((
                        Keyword,
                        BudgetFixed(KEYWORD_GAP_ABOVE.pt() + KEYWORD_GAP_BELOW.pt()),
                        Text::new("Please enter a keyword."),
                        text_layout(),
                        style::text_font(14.0),
                        style::text_outline(),
                        TextColor(style::theme::MUTED),
                        Node {
                            margin: UiRect {
                                left: KEYWORD_INDENT.val(),
                                top: KEYWORD_GAP_ABOVE.val(),
                                bottom: KEYWORD_GAP_BELOW.val(),
                                ..default()
                            },
                            width: pt(302.0),
                            height: ROW_HEIGHT.val(),
                            flex_shrink: 0.0,
                            overflow: Overflow::clip(),
                            ..default()
                        },
                    ));
                }
            }
        });
}

/// The pointer art takes no hover or press from the rows it overlaps. Its
/// shared spawners add no picking mark of their own.
fn ignore_hand_picking(
    mut commands: Commands,
    hands: Query<Entity, With<Hand>>,
    children: Query<&Children>,
    pickable: Query<(), With<Pickable>>,
) {
    for hand in &hands {
        for part in children.iter_descendants(hand) {
            if !pickable.contains(part) {
                commands.entity(part).insert(Pickable::IGNORE);
            }
        }
    }
}

/// The pointer overlays the cursor row, so it takes no room in the row and
/// moves to whichever row holds the cursor.
fn spawn_hand(row: &mut ChildSpawnerCommands, art: &HelpDeskArt) {
    row.spawn((
        Hand,
        Pickable::IGNORE,
        Node {
            position_type: PositionType::Absolute,
            left: HAND_LEFT.val(),
            top: HAND_TOP.val(),
            ..default()
        },
    ))
    .with_children(|hand| {
        if art.provider == HudCursorArt::Owned {
            spawn_owned_hand(hand);
            return;
        }
        for (index, quads) in art
            .frames
            .as_ref()
            .expect("ready cursor art")
            .iter()
            .enumerate()
        {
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

#[allow(clippy::too_many_arguments)]
fn update_surface(
    mut commands: Commands,
    art: Res<HelpDeskArt>,
    ready: Res<HelpDeskPresentationReady>,
    mode: Option<Res<InputMode>>,
    dynamic: Option<Res<DynamicMenu>>,
    time: Option<Res<Time>>,
    surfaces: Query<(Entity, &Surface)>,
    mut panels: Query<(&mut Node, &RowBudget), With<Surface>>,
    mut rows: Query<(Entity, &mut Row, &mut Node), Without<Surface>>,
    mut keywords: Query<&mut Visibility, (With<Keyword>, Without<HandFrame>)>,
    mut viewport: Local<ListViewport>,
    hands: Query<(Entity, &ChildOf), With<Hand>>,
    mut frames: Query<(&HandFrame, &mut Visibility), Without<Keyword>>,
) {
    let selected = mode.as_deref().and_then(|mode| {
        let InputMode::Menu(stack) = mode else {
            return None;
        };
        let level = stack.current()?;
        let kind = MenuKind::Provided {
            route: MenuRoute::HelpDesk,
            page: MenuPageId::ROOT,
        };
        (level.kind == kind).then_some((kind, level.cursor))
    });
    let projection = selected.and_then(|(kind, _)| dynamic.as_ref()?.provider_projection(kind));
    if !ready.0 || projection.is_none() {
        for (entity, _) in &surfaces {
            commands.entity(entity).despawn();
        }
        return;
    }
    if surfaces.is_empty() {
        *viewport = ListViewport::default();
        spawn_surface(&mut commands, &art);
        return;
    }
    if surfaces.iter().any(|(_, surface)| surface.0 != art.epoch) {
        for (entity, _) in &surfaces {
            commands.entity(entity).despawn();
        }
        return;
    }
    let projection = projection.expect("active projection");
    let cursor = selected.expect("active selection").1;
    let mut visible = HELP_DESK_ROWS.len();
    for (mut node, budget) in &mut panels {
        visible = budget.visible();
        let room = budget.max_height();
        if node.max_height != room {
            node.max_height = room;
        }
    }
    viewport.follow_rows(cursor, HELP_DESK_ROWS.len(), visible);
    let drawn = viewport.start..viewport.start + visible;
    // Hidden, not removed, so the budget's fixed room holds still.
    for mut visibility in &mut keywords {
        visibility.set_if_neq(if drawn.contains(&0) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    for (entity, mut row, mut node) in &mut rows {
        let display = if drawn.contains(&row.index) {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
        if row.index == cursor {
            for (hand, parent) in &hands {
                if parent.parent() != entity {
                    commands.entity(hand).insert(ChildOf(entity));
                }
            }
        }
        row.selection = projection
            .rows
            .get(row.index)
            .map(|entry| MenuRowSelection {
                projection: projection.key,
                row: entry.id,
            });
    }
    let frame_index = time.map_or(0, |time| {
        (time.elapsed_secs() / list_view::POINTER_FRAME_SECS) as usize % list_view::POINTER_FRAMES
    });
    for (frame, mut visibility) in &mut frames {
        *visibility = if frame.0 == frame_index {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
}

fn pointer_intents(
    mut releases: MessageReader<PointerRelease>,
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
    let pressed = super::primary_released_rows(&mut releases, &rows, &parents);
    let active = mode.as_deref().is_some_and(|mode| {
        let InputMode::Menu(stack) = mode else {
            return false;
        };
        let kind = MenuKind::Provided {
            route: MenuRoute::HelpDesk,
            page: MenuPageId::ROOT,
        };
        stack.current().is_some_and(|level| level.kind == kind)
            && dynamic
                .as_ref()
                .is_some_and(|dynamic| dynamic.provider_projection(kind).is_some())
    });
    if !active {
        return;
    }
    if let Some((_, row, _)) = pointed.and_then(|row| hovered.get(row).ok()) {
        if let Some(selection) = row.selection {
            hover.write(MenuProviderHovered(selection));
        }
    }
    for row in pressed {
        if let Some(selection) = row.selection {
            activate.write(MenuRowActivated {
                slot: row.index,
                provider: Some(selection),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::menu_navigation::{
        MenuPageContent, MenuPresentation, MenuProviderId, MenuProviderRow, MenuProviders,
        MenuRowAction, MenuRowId, MenuSurface, MenuVerticalPolicy,
    };
    use super::*;

    fn pointer_quad() -> UiElementQuad {
        UiElementQuad {
            image: Handle::default(),
            rect: Rect::new(-32.0, -2.0, 0.0, 18.0),
            color: Color::WHITE,
            blend: ffxi_dat::ui_element::UiQuadBlend::SourceAlphaOver,
            rotation: Rot2::IDENTITY,
        }
    }

    #[test]
    fn cursor_readiness_rejects_missing_empty_and_unsupported_frames() {
        let mut frames = vec![vec![pointer_quad()]; list_view::POINTER_FRAMES];
        assert!(drawable_frames(&frames));
        frames[2][0].rect = Rect::new(-44.0, 5.0, 0.0, 44.0);
        assert!(
            drawable_frames(&frames),
            "source-provider geometry is preserved"
        );
        frames[2][0].blend = ffxi_dat::ui_element::UiQuadBlend::SourceAlphaAdditive;
        assert!(!drawable_frames(&frames));
        frames[2].clear();
        assert!(!drawable_frames(&frames));
        frames[2].push(pointer_quad());
        frames.pop();
        assert!(!drawable_frames(&frames));
        assert!(!drawable_frames(&[]));
    }

    #[test]
    fn owned_pointer_is_ready_without_installed_art_and_swaps_providers() {
        let mut app = App::new();
        app.init_resource::<HudCursorArt>()
            .add_plugins(HelpDeskPresentationPlugin);
        app.update();
        assert!(app.world().resource::<HelpDeskPresentationReady>().0);
        let art = app.world().resource::<HelpDeskArt>();
        assert!(art.drawable() && art.frames.is_none());
        let epoch = art.epoch;
        *app.world_mut().resource_mut::<HudCursorArt>() = HudCursorArt::ClientDat;
        app.update();
        assert!(!app.world().resource::<HelpDeskPresentationReady>().0);
        let art = app.world().resource::<HelpDeskArt>();
        assert!(!art.drawable());
        assert!(art.epoch > epoch, "a provider change rebuilds the surface");
    }

    #[test]
    fn absent_asset_providers_leave_presentation_unavailable() {
        let mut app = App::new();
        app.insert_resource(HudCursorArt::ClientDat)
            .add_plugins(HelpDeskPresentationPlugin);
        app.update();
        assert!(!app.world().resource::<HelpDeskPresentationReady>().0);
        assert_eq!(
            app.world_mut()
                .query::<&Surface>()
                .iter(app.world())
                .count(),
            0
        );
    }

    /// The entry surface draws whole rows clear of the log and keeps the
    /// cursor's row drawn; at scale 1 it keeps its height and every row.
    #[test]
    fn the_entry_stays_clear_of_the_log_at_each_size_and_scale() {
        use crate::hud::row_budget_probe::{app, assert_rows_clear, cases, rects, settle};
        let last = HELP_DESK_ROWS.len() - 1;
        for (window, scale) in cases() {
            let mut laid = app(window, scale);
            laid.insert_resource(HelpDeskPresentationReady(true))
                .init_resource::<HelpDeskArt>()
                .insert_resource(entry_menu())
                .add_systems(Update, update_surface);
            for cursor in [0, last, 0] {
                let mut stack = kuluu_render_ui::input_mode::MenuStack::direct(entry_kind());
                stack.current_mut().expect("a level").cursor = cursor;
                laid.insert_resource(InputMode::Menu(stack));
                settle(&mut laid);
                let case = format!("{window} x{scale} cursor {cursor}");
                let frame = rects::<With<Surface>>(&mut laid)[0];
                let rows = rects::<With<Row>>(&mut laid);
                assert_rows_clear(&mut laid, frame, &rows, ROW_HEIGHT.pt() * scale, &case);
                let drawn: Vec<usize> = laid
                    .world_mut()
                    .query::<(&Row, &Node)>()
                    .iter(laid.world())
                    .filter(|(_, node)| node.display != Display::None)
                    .map(|(row, _)| row.index)
                    .collect();
                assert!(drawn.contains(&cursor), "{case}: {drawn:?}");
                if scale == 1.0 {
                    assert_eq!(rows.len(), HELP_DESK_ROWS.len(), "{case}");
                    assert!((frame.height() - 248.0).abs() <= 1.0, "{case}: {frame:?}");
                }
            }
        }
    }

    fn entry_menu() -> DynamicMenu {
        let mut providers = MenuProviders::default();
        let owner = MenuProviderId("help-desk-presenter-test");
        providers.register(MenuRoute::HelpDesk, owner).unwrap();
        providers
            .publish_presented(
                MenuRoute::HelpDesk,
                owner,
                MenuPageId::ROOT,
                MenuPageContent {
                    title: "Help Desk".into(),
                    rows: HELP_DESK_ROWS
                        .iter()
                        .enumerate()
                        .map(|(index, (label, help))| MenuProviderRow {
                            note: None,
                            id: MenuRowId(index as u64),
                            label: (*label).into(),
                            help: (*help).into(),
                            enabled: true,
                            action: MenuRowAction::ReadOnly,
                        })
                        .collect(),
                    vertical: MenuVerticalPolicy::Clamp,
                    presentation: MenuPresentation {
                        surface: MenuSurface::FeatureOwned,
                        retain_root_backdrop: true,
                        counter: None,
                        underlined_row: None,
                        retain_route_root: false,
                        untitled_list: false,
                        sideways: None,
                    },
                },
            )
            .unwrap();
        DynamicMenu {
            provider: providers
                .projection(MenuRoute::HelpDesk, MenuPageId::ROOT)
                .cloned(),
            ..Default::default()
        }
    }

    fn entry_kind() -> MenuKind {
        MenuKind::Provided {
            route: MenuRoute::HelpDesk,
            page: MenuPageId::ROOT,
        }
    }

    #[test]
    fn entry_owns_one_surface_and_clears_it_when_navigation_or_source_is_lost() {
        let mut app = App::new();
        app.insert_resource(HelpDeskPresentationReady(true))
            .insert_resource(HelpDeskArt {
                provider: HudCursorArt::ClientDat,
                frames: Some(vec![vec![pointer_quad()]; list_view::POINTER_FRAMES]),
                ..default()
            })
            .insert_resource(InputMode::Menu(
                kuluu_render_ui::input_mode::MenuStack::direct(entry_kind()),
            ))
            .insert_resource(entry_menu())
            .add_systems(Update, (update_surface, ignore_hand_picking));
        app.update();
        app.update();
        let world = app.world_mut();
        assert_eq!(world.query::<&Surface>().iter(world).count(), 1);
        let covering = world
            .query_filtered::<(), (With<Surface>, With<CoversCompassClock>)>()
            .iter(world)
            .count();
        assert_eq!(covering, 1, "the root page hides the compass and clock");
        let visible: Vec<_> = world
            .query::<(&HandFrame, &Visibility)>()
            .iter(world)
            .filter(|(_, visibility)| **visibility != Visibility::Hidden)
            .map(|(frame, _)| frame.0)
            .collect();
        assert_eq!(visible, [0]);
        assert_eq!(world.query::<&Row>().iter(world).count(), 6);
        assert!(
            world
                .query_filtered::<&Node, With<Row>>()
                .iter(world)
                .all(|node| node.position_type == PositionType::Relative),
            "rows take their places from the panel's flex column"
        );
        let mut hand_parents = world.query_filtered::<&ChildOf, With<Hand>>();
        let hand_row = hand_parents.single(world).expect("one pointer").parent();
        assert_eq!(world.get::<Row>(hand_row).map(|row| row.index), Some(0));
        let mut hands = world.query_filtered::<Entity, With<Hand>>();
        let hand = hands.single(world).expect("one pointer");
        let mut parts = vec![hand];
        let mut next = 0;
        while next < parts.len() {
            if let Some(children) = world.get::<Children>(parts[next]) {
                parts.extend(children.iter());
            }
            next += 1;
        }
        assert!(parts.len() > 1, "the pointer has art");
        for part in parts {
            assert_eq!(world.get::<Pickable>(part), Some(&Pickable::IGNORE));
        }
        world.resource_mut::<HelpDeskPresentationReady>().0 = false;
        app.update();
        assert_eq!(
            app.world_mut()
                .query::<&Surface>()
                .iter(app.world())
                .count(),
            0
        );
        app.world_mut()
            .resource_mut::<HelpDeskPresentationReady>()
            .0 = true;
        app.update();
        app.insert_resource(InputMode::World);
        app.update();
        assert_eq!(app.world_mut().query::<&Row>().iter(app.world()).count(), 0);
    }
}
