//! The quick Commands panel.
//!
//! One panel draws the Commands list in every context: no target, a selected
//! target, engaged and mounted. It also draws the lists that open beside it or
//! in its place, and the Dismount question. The arrangement follows the reference
//! (docs/quick-commands-observations.json):
//! the panel sits at the left margin on the chat log's top edge, rows are 16 px
//! apart, the focused label is orange with the side pointer, and a child list
//! opens to the right of its parent. A question opens there too, with its
//! answers side by side. The frame is the shared menu frame and the rows are
//! a shared [`menu_list`](super::menu_list); the reference's caption bitmaps
//! are not used.
//!
//! The panel owns no menu state. `world_commands` describes the open lists
//! as [`PaneView`]s; shared menu navigation owns the cursor and activation.

use crate::hud::style::pt;
use bevy::prelude::*;

use super::catalogue_layout::{CatalogueChatAnchor, CataloguePanel};
use super::catalogue_menu::Row;
use super::menu_list::{self, MenuList, MenuListRow, MenuListSet, NoteIcon};
use super::menu_navigation::MenuRowSelection;
use super::style;
use kuluu_render_ui::input_mode::InputMode;

/// A parent list and one child list.
pub(super) const PANES: usize = 2;
/// The game's `playermo` menu definition has ten rows.
pub(super) const PANE_ROWS: usize = 10;

const PANE_GAP_PX: f32 = 2.0;

/// One list of the panel, as its owner wants it drawn.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct PaneView {
    /// A question the rows answer. The answers then lie side by side under
    /// it.
    pub question: Option<String>,
    pub rows: Vec<RowView>,
    pub cursor: usize,
    /// The list that takes input. A parent list keeps its cursor colour and
    /// loses the pointer.
    pub focused: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct RowView {
    pub label: String,
    /// Why the row is disabled, or what it is set to.
    pub note: Option<String>,
    /// The note's colour.
    pub note_tint: Option<Color>,
    /// The icon before the note.
    pub note_icon: Option<NoteIcon>,
    pub enabled: bool,
    pub sideways: bool,
    /// The provider row a press or hover addresses.
    pub selection: Option<ProviderHit>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct ProviderHit {
    pub selection: MenuRowSelection,
    pub slot: usize,
    pub inactive: bool,
}

#[derive(Component)]
struct QuickCommandsRoot;

#[derive(Component)]
struct QuickPane(usize);

#[derive(Component, Clone, Copy)]
struct QuickRow {
    pane: usize,
    slot: usize,
}

/// Spawns and updates the quick Commands panel.
pub(super) struct QuickCommandsPanelPlugin;

impl Plugin for QuickCommandsPanelPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<menu_list::MenuListPlugin>() {
            app.add_plugins(menu_list::MenuListPlugin);
        }
        app.add_systems(
            Update,
            present
                .after(super::menu_navigation::MenuNavigationSet::Presentation)
                .before(MenuListSet),
        );
    }
}

/// The panel, hidden until a list is open.
pub(super) fn spawn_quick_commands(mut commands: Commands) {
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            QuickCommandsRoot,
            // The panel must not take the chat space its place comes from.
            CataloguePanel,
            // The reference draws no compass or clock while this panel is open.
            super::item_screen::CoversCompassClock,
            Pickable::IGNORE,
            Node {
                position_type: PositionType::Absolute,
                left: style::space::MARGIN.val(),
                bottom: pt(0.0),
                display: Display::None,
                align_items: AlignItems::FlexEnd,
                column_gap: pt(PANE_GAP_PX),
                ..default()
            },
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|root| {
            for pane in 0..PANES {
                root.spawn((QuickPane(pane), menu_list::frame()))
                    .with_children(|list| spawn_pane_rows(list, pane));
            }
        });
}

fn spawn_pane_rows(list: &mut ChildSpawnerCommands, pane: usize) {
    menu_list::spawn_slots(list, PANE_ROWS, |row, slot| {
        row.insert(QuickRow { pane, slot });
    });
}

fn set_display(node: &mut Mut<Node>, want: Display) {
    if node.display != want {
        node.display = want;
    }
}

/// Room left of each Commands choice bar.
const COMMAND_BAR_INDENT: super::style::Length = super::style::Length::points(18.0);
/// The choice bar of a list that shows details, the Chat modes: the details stand right of bars of
/// one width, as the reference Chat selector draws them.
const DETAIL_BAR_WIDTH: super::style::Length = super::style::Length::points(74.0);

/// Every row of every pane is a choice bar: the reference draws the Commands rows, their
/// submenus and the Dismount answers as capsules.
fn list_of(view: &PaneView) -> MenuList {
    let detailed = view.rows.iter().any(|row| row.note_tint.is_some());
    MenuList {
        question: view.question.clone(),
        rows: view
            .rows
            .iter()
            .map(|row| MenuListRow {
                note: row.note.clone(),
                note_tint: row.note_tint,
                note_icon: row.note_icon,
                label_width: detailed.then_some(DETAIL_BAR_WIDTH),
                enabled: row.enabled,
                sideways: row.sideways,
                // A question's answers stand as the shared Yes | No pills.
                indent: view.question.is_none().then_some(COMMAND_BAR_INDENT),
                ..MenuListRow::pill(row.label.as_str())
            })
            .collect(),
        cursor: Some(view.cursor),
        focused: view.focused,
    }
}

/// A pane that asks a question takes the shared question box, and a list
/// takes its own shape back.
fn shape_pane(node: &mut Mut<Node>, question: bool) {
    let mut want = node.clone();
    if question {
        menu_list::shape_question_box(&mut want);
    } else {
        let list = Node::default();
        want.width = list.width;
        want.min_height = list.min_height;
        want.align_content = list.align_content;
    }
    node.set_if_neq(want);
}

#[allow(clippy::type_complexity)]
fn present(
    mut commands: Commands,
    mode: Option<Res<InputMode>>,
    providers: Option<Res<super::menu_navigation::MenuProviders>>,
    details: Option<Res<super::world_commands::ChatModeDetails>>,
    anchor: Option<Res<CatalogueChatAnchor>>,
    mut root: Query<&mut Node, (With<QuickCommandsRoot>, Without<QuickPane>)>,
    mut pane_nodes: Query<(&QuickPane, &mut Node, &mut MenuList)>,
    rows: Query<(Entity, &QuickRow, Option<&Row>)>,
) {
    let Ok(mut root) = root.single_mut() else {
        return;
    };
    let views: [Option<PaneView>; PANES] = mode
        .as_deref()
        .and_then(|mode| {
            super::world_commands::panes(mode, providers.as_deref(), details.as_deref())
        })
        .unwrap_or_default();
    let open = views.iter().any(Option::is_some);
    set_display(&mut root, if open { Display::Flex } else { Display::None });
    if let Some(geometry) = anchor.as_deref().and_then(|anchor| anchor.geometry) {
        let chat_top = geometry.exposed_top.unwrap_or(geometry.collapsed_bottom);
        let bottom = pt((geometry.viewport.y - chat_top).max(0.0));
        if root.bottom != bottom {
            root.bottom = bottom;
        }
    }
    for (pane, mut node, mut list) in &mut pane_nodes {
        let want = views[pane.0].as_ref().map(list_of);
        let question = want.as_ref().is_some_and(|list| list.question.is_some());
        let width = if question {
            menu_list::QUESTION_BOX_WIDTH
        } else {
            style::space::PANEL_WIDTH
        };
        menu_list::present_with_min_width(&mut node, &mut list, want, width.val());
        shape_pane(&mut node, question);
    }
    // Each drawn row answers the pointer with its provider row.
    for (entity, at, hit) in &rows {
        let want = views[at.pane]
            .as_ref()
            .and_then(|view| view.rows.get(at.slot)?.selection);
        match (want, hit) {
            (Some(want), have)
                if have.is_none_or(|have| {
                    have.selection != want.selection
                        || have.slot != want.slot
                        || have.inactive != want.inactive
                }) =>
            {
                commands.entity(entity).insert(Row {
                    sort: false,
                    inactive: want.inactive,
                    slot: want.slot,
                    selection: want.selection,
                });
            }
            (None, Some(_)) => {
                commands.entity(entity).remove::<Row>();
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::commands_context::{CommandsContext, CommandsTargetKind};
    use crate::hud::menu_cell_art::FOCUS_TINT;
    use crate::hud::menu_navigation::{
        MenuActionId, MenuPageContent, MenuPageId, MenuPresentation, MenuProviderId,
        MenuProviderRow, MenuProviders, MenuRoute, MenuRowAction, MenuSurface, MenuVerticalPolicy,
    };
    use crate::hud::style::theme;
    use crate::hud::world_commands::{command_rows, DismountAnswer, DISMOUNT_CONFIRM};
    use kuluu_render_ui::input_mode::{MenuKind, MenuStack};

    const OWNER: MenuProviderId = MenuProviderId("fixture-commands");

    fn context(target_kind: CommandsTargetKind) -> CommandsContext {
        CommandsContext {
            entry: kuluu_render_ui::input_mode::WorldCommandsEntry {
                self_id: 3,
                zone_generation: 7,
            },
            target: (target_kind != CommandsTargetKind::None).then_some(9),
            target_kind,
            in_range: true,
            engaged: false,
            can_fish: false,
            treasure: false,
            mounted: false,
            chocobo: false,
            dig_refused: false,
            monipulator: false,
            call_for_help: false,
            conflict: None,
            engaged_menu: None,
        }
    }

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<InputMode>()
            .init_resource::<MenuProviders>()
            .add_systems(Startup, spawn_quick_commands)
            .add_systems(Update, present.before(MenuListSet));
        menu_list::probe::add_draw(&mut app);
        app.world_mut()
            .resource_mut::<MenuProviders>()
            .register(MenuRoute::WorldCommands, OWNER)
            .unwrap();
        app.update();
        app
    }

    fn publish(app: &mut App, page: MenuPageId, title: &str, rows: Vec<MenuProviderRow>) {
        app.world_mut()
            .resource_mut::<MenuProviders>()
            .publish_presented(
                MenuRoute::WorldCommands,
                OWNER,
                page,
                MenuPageContent {
                    title: title.into(),
                    rows,
                    vertical: MenuVerticalPolicy::Wrap,
                    presentation: MenuPresentation {
                        surface: MenuSurface::FeatureOwned,
                        ..default()
                    },
                },
            )
            .unwrap();
    }

    /// Publishes the rows of `context` and opens the list on it.
    fn open(app: &mut App, context: CommandsContext) {
        let rows = command_rows(&context)
            .into_iter()
            .map(|row| MenuProviderRow {
                note: None,
                id: row.command.id(),
                label: row.command.label().into(),
                help: String::new(),
                enabled: row.enabled,
                action: MenuRowAction::Domain(MenuActionId(row.command.id().0)),
            })
            .collect();
        publish(app, MenuPageId::ROOT, "Commands", rows);
        app.insert_resource(InputMode::Menu(MenuStack::commands(context)));
        // The second frame applies the row components the first one queued.
        app.update();
        app.update();
    }

    struct Shown {
        label: String,
        color: Color,
        note: Option<String>,
        /// The slot and provider row a press on the row addresses.
        hit: Option<(usize, crate::hud::menu_navigation::MenuRowId)>,
    }

    fn shown(app: &mut App, pane: usize) -> Vec<Shown> {
        let list = app
            .world_mut()
            .query::<(Entity, &QuickPane)>()
            .iter(app.world())
            .find(|(_, at)| at.0 == pane)
            .map(|(entity, _)| entity)
            .unwrap();
        let world = app.world();
        menu_list::probe::shown(world, list)
            .into_iter()
            .map(|row| Shown {
                label: row.label,
                color: row.color,
                note: row.note,
                hit: world
                    .get::<Row>(row.entity)
                    .map(|hit| (hit.slot, hit.selection.row)),
            })
            .collect()
    }

    fn labels(app: &mut App, pane: usize) -> Vec<String> {
        shown(app, pane).into_iter().map(|row| row.label).collect()
    }

    fn pointers(app: &mut App) -> usize {
        use crate::hud::menu_cell_art::MenuCellCursor;
        app.world_mut()
            .query::<&MenuCellCursor>()
            .iter(app.world())
            .filter(|cursor| matches!(cursor, MenuCellCursor::Side | MenuCellCursor::Answer))
            .count()
    }

    fn pane_box(app: &mut App, pane: usize) -> Node {
        app.world_mut()
            .query::<(&QuickPane, &Node)>()
            .iter(app.world())
            .find(|(at, _)| at.0 == pane)
            .map(|(_, node)| node.clone())
            .unwrap()
    }

    fn root_display(app: &mut App) -> Display {
        app.world_mut()
            .query_filtered::<&Node, With<QuickCommandsRoot>>()
            .single(app.world())
            .unwrap()
            .display
    }

    #[test]
    fn one_panel_exists_and_hides_in_the_world() {
        let mut app = app();
        assert_eq!(root_display(&mut app), Display::None);
        assert_eq!(pointers(&mut app), 0);
    }

    #[test]
    fn every_context_draws_its_rows_in_the_one_panel() {
        use CommandsTargetKind as Kind;
        let mut app = app();
        let engaged = CommandsContext {
            engaged: true,
            ..context(Kind::Mob)
        };
        for context in [
            context(Kind::None),
            context(Kind::SelfPc),
            context(Kind::Mob),
            engaged,
        ] {
            open(&mut app, context);
            assert_eq!(root_display(&mut app), Display::Flex);
            let want: Vec<String> = command_rows(&context)
                .iter()
                .map(|row| row.command.label().to_owned())
                .collect();
            let rows = shown(&mut app, 0);
            assert_eq!(
                rows.iter().map(|row| row.label.clone()).collect::<Vec<_>>(),
                want
            );
            assert_eq!(rows[0].color, FOCUS_TINT);
            assert_eq!(rows[1].color, theme::PILL_TEXT);
            assert_eq!(pointers(&mut app), 1);
            assert!(shown(&mut app, 1).is_empty());
            // Each drawn row answers the pointer with its own provider row.
            for (slot, (row, command)) in rows.iter().zip(command_rows(&context)).enumerate() {
                assert_eq!(row.hit, Some((slot, command.command.id())));
            }
        }
        // `single` in `root_display` proves that no second panel was spawned.
        app.insert_resource(InputMode::World);
        app.update();
        assert_eq!(root_display(&mut app), Display::None);
        assert_eq!(pointers(&mut app), 0);
    }

    #[test]
    fn a_row_out_of_reach_is_muted_and_says_why() {
        let mut app = app();
        open(
            &mut app,
            CommandsContext {
                in_range: false,
                ..context(CommandsTargetKind::Pc)
            },
        );
        let rows = shown(&mut app, 0);
        let trade = rows.iter().find(|row| row.label == "Trade").unwrap();
        assert_eq!(trade.color, theme::DISABLED_PILL_TEXT);
        assert_eq!(trade.note.as_deref(), Some("Target out of range."));
        let check = rows.iter().find(|row| row.label == "Check").unwrap();
        assert_eq!(check.color, theme::PILL_TEXT);
        assert_eq!(check.note, None);
    }

    /// A category submenu draws the same choice bars as the list it opens from: a row off the
    /// cursor takes the bar's ink, and the cursor row the focus colour.
    #[test]
    fn magic_categories_draw_choice_bars() {
        let mut app = app();
        let on_self = context(CommandsTargetKind::SelfPc);
        open(&mut app, on_self);
        let page = crate::hud::world_commands::MAGIC_CATEGORIES;
        let rows = ["White Magic", "Black Magic"]
            .into_iter()
            .zip(1..)
            .map(|(label, id)| MenuProviderRow {
                note: None,
                id: crate::hud::menu_navigation::MenuRowId(id),
                label: label.into(),
                help: String::new(),
                enabled: true,
                action: MenuRowAction::Domain(MenuActionId(id)),
            })
            .collect();
        let mut providers = app.world_mut().resource_mut::<MenuProviders>();
        providers.register(MenuRoute::Magic, OWNER).unwrap();
        providers
            .publish_presented(
                MenuRoute::Magic,
                OWNER,
                page,
                MenuPageContent {
                    title: String::new(),
                    rows,
                    vertical: MenuVerticalPolicy::Wrap,
                    presentation: MenuPresentation {
                        surface: MenuSurface::FeatureOwned,
                        ..default()
                    },
                },
            )
            .unwrap();
        let mut stack = MenuStack::commands(on_self);
        stack.push(MenuKind::Provided {
            route: MenuRoute::Magic,
            page,
        });
        app.insert_resource(InputMode::Menu(stack));
        app.update();
        let submenu = shown(&mut app, 1);
        assert_eq!(
            submenu.iter().map(|row| row.color).collect::<Vec<_>>(),
            [FOCUS_TINT, theme::PILL_TEXT]
        );
    }

    #[test]
    fn the_dismount_question_opens_beside_the_kept_list() {
        let mut app = app();
        let mounted = CommandsContext {
            mounted: true,
            ..context(CommandsTargetKind::None)
        };
        open(&mut app, mounted);
        assert_eq!(labels(&mut app, 0), ["Chat", "Dismount"]);
        publish(
            &mut app,
            DISMOUNT_CONFIRM,
            "",
            DismountAnswer::ALL
                .into_iter()
                .map(|answer| MenuProviderRow {
                    note: None,
                    id: answer.id(),
                    label: answer.label().into(),
                    help: String::new(),
                    enabled: true,
                    action: MenuRowAction::Domain(MenuActionId(answer.id().0)),
                })
                .collect(),
        );
        let mut stack = MenuStack::commands(mounted);
        stack.current_mut().unwrap().cursor = 1;
        stack.push(MenuKind::Provided {
            route: MenuRoute::WorldCommands,
            page: DISMOUNT_CONFIRM,
        });
        stack.current_mut().unwrap().cursor = DismountAnswer::No as usize;
        app.insert_resource(InputMode::Menu(stack));
        app.update();
        // The list keeps its cursor colour and gives the pointer away.
        let list = shown(&mut app, 0);
        assert_eq!(labels(&mut app, 0), ["Chat", "Dismount"]);
        assert_eq!(list[1].color, FOCUS_TINT);
        let answers = shown(&mut app, 1);
        assert_eq!(labels(&mut app, 1), ["Yes", "No"]);
        // The answers are the shared pills, and the cursor one takes the focus colour.
        assert_eq!(answers[0].color, theme::PILL_TEXT);
        assert_eq!(answers[1].color, FOCUS_TINT);
        assert_eq!(pointers(&mut app), 1);
        let panes: Vec<(usize, Entity)> = app
            .world_mut()
            .query::<(&QuickPane, Entity)>()
            .iter(app.world())
            .map(|(pane, entity)| (pane.0, entity))
            .collect();
        let asked: Vec<_> = panes
            .iter()
            .filter_map(|(pane, entity)| {
                Some((*pane, menu_list::probe::question(app.world(), *entity)?))
            })
            .collect();
        assert_eq!(asked, [(1, DismountAnswer::QUESTION.to_owned())]);
        let directions: Vec<_> = app
            .world_mut()
            .query::<(&QuickPane, &Node)>()
            .iter(app.world())
            .map(|(pane, node)| (pane.0, node.flex_direction))
            .collect();
        assert!(directions.contains(&(0, FlexDirection::Column)));
        assert!(directions.contains(&(1, FlexDirection::Row)));
        let boxed = pane_box(&mut app, 1);
        assert_eq!(boxed.width, menu_list::QUESTION_BOX_WIDTH.val());
        assert_eq!(boxed.min_height, menu_list::QUESTION_BOX_HEIGHT.val());
        // The second pane is a list again for the next child.
        app.insert_resource(InputMode::Menu(MenuStack::commands(mounted)));
        app.update();
        let pane = app
            .world_mut()
            .query::<(&QuickPane, &Node)>()
            .iter(app.world())
            .find(|(pane, _)| pane.0 == 1)
            .map(|(_, node)| (node.flex_direction, node.display));
        assert_eq!(pane, Some((FlexDirection::Column, Display::None)));
        let closed = pane_box(&mut app, 1);
        assert_eq!(closed.width, Node::default().width);
        assert_eq!(closed.min_height, Node::default().min_height);
    }
}
