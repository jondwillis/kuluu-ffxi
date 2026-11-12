//! The quick Commands panel.
//!
//! One panel draws the Commands list in every context: no target, a selected
//! target, engaged and mounted. It also draws the lists that open beside it or
//! in its place, and the Dismount question. The arrangement follows the reference
//! (docs/quick-commands-observations.json):
//! the panel sits at the left margin on the chat log's top edge, rows are 16 px
//! apart, the focused label is orange with the side pointer, and a child list
//! opens to the right of its parent. A question opens there too, with its
//! answers side by side. The frame is the shared menu frame and the
//! labels are font text; the reference's caption bitmaps are not used.
//!
//! The panel owns no menu state. `world_commands` describes the open lists
//! as [`PaneView`]s; shared menu navigation owns the cursor and activation.

use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui_widgets::Button;

use super::catalogue_layout::{CatalogueChatAnchor, CataloguePanel};
use super::catalogue_menu::Row;
use super::chrome::menu_frame;
use super::menu_cell_art::{self, MenuCellCursor, FOCUS_TINT};
use super::menu_navigation::MenuRowSelection;
use super::style::{self, theme};
use crate::InputMode;

/// A parent list and one child list.
pub(super) const PANES: usize = 2;
/// The game's `playermo` menu definition has ten rows.
pub(super) const PANE_ROWS: usize = 10;

const ROW_HEIGHT_PX: f32 = 16.0;
const PANE_GAP_PX: f32 = 2.0;
/// Room at each row's left for the side pointer.
const POINTER_ROOM_PX: f32 = 20.0;
const ROW_END_PX: f32 = 6.0;
const PANE_PADDING_PX: f32 = 4.0;
const LABEL_PX: f32 = 12.0;
const NOTE_PX: f32 = 10.0;
/// Room between a question and its answers.
const QUESTION_GAP_PX: f32 = 24.0;
/// Marks a row that opens a list with the right key.
const SIDEWAYS_MARK: &str = ">";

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

#[derive(Component)]
struct QuickQuestion(usize);

#[derive(Component, Clone, Copy)]
struct QuickRow {
    pane: usize,
    slot: usize,
}

#[derive(Component, Clone, Copy)]
enum QuickRowPart {
    Label,
    Note,
    Mark,
}

/// Spawns and updates the quick Commands panel.
pub(super) struct QuickCommandsPanelPlugin;

impl Plugin for QuickCommandsPanelPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<menu_cell_art::MenuCellArtPlugin>() {
            app.add_plugins(menu_cell_art::MenuCellArtPlugin);
        }
        app.add_systems(
            Update,
            present.after(super::menu_navigation::MenuNavigationSet::Presentation),
        );
    }
}

/// The panel, hidden until a list is open.
pub(super) fn spawn_quick_commands(mut commands: Commands) {
    commands
        .spawn((
            crate::components::InGameEntity,
            QuickCommandsRoot,
            // The panel must not take the chat space its place comes from.
            CataloguePanel,
            Pickable::IGNORE,
            Node {
                position_type: PositionType::Absolute,
                left: style::space::MARGIN.val(),
                bottom: Val::Px(0.0),
                display: Display::None,
                align_items: AlignItems::FlexEnd,
                column_gap: Val::Px(PANE_GAP_PX),
                ..default()
            },
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|root| {
            for pane in 0..PANES {
                let (mut node, fill, border) = menu_frame();
                node.display = Display::None;
                node.flex_direction = FlexDirection::Column;
                node.min_width = style::space::PANEL_WIDTH.val();
                node.padding = UiRect::vertical(Val::Px(PANE_PADDING_PX));
                root.spawn((QuickPane(pane), node, fill, border))
                    .with_children(|list| spawn_pane_rows(list, pane));
            }
        });
}

fn spawn_pane_rows(list: &mut ChildSpawnerCommands, pane: usize) {
    list.spawn((
        QuickQuestion(pane),
        Node {
            display: Display::None,
            // The full width puts the answers on the next line.
            width: Val::Percent(100.0),
            margin: UiRect::horizontal(Val::Px(ROW_END_PX)),
            ..default()
        },
        Text::new(""),
        style::text_font(LABEL_PX),
        TextColor(theme::TEXT),
        TextLayout::no_wrap(),
        style::text_outline(),
    ));
    for slot in 0..PANE_ROWS {
        list.spawn((
            QuickRow { pane, slot },
            Button,
            Hovered::default(),
            Node {
                display: Display::None,
                align_items: AlignItems::Center,
                column_gap: Val::Px(ROW_END_PX),
                height: Val::Px(ROW_HEIGHT_PX),
                padding: UiRect::new(
                    Val::Px(POINTER_ROOM_PX),
                    Val::Px(ROW_END_PX),
                    Val::ZERO,
                    Val::ZERO,
                ),
                ..default()
            },
        ))
        .with_children(|row| {
            // The pointer hangs from the label's left edge.
            row.spawn((MenuCellCursor::Hidden, Node::default()))
                .with_children(|cell| {
                    menu_cell_art::spawn_pointer_anchor(cell);
                    cell.spawn((
                        QuickRowPart::Label,
                        Text::new(""),
                        style::text_font(LABEL_PX),
                        TextColor(theme::TEXT),
                        TextLayout::no_wrap(),
                        style::text_outline(),
                    ));
                });
            row.spawn((
                QuickRowPart::Note,
                Node {
                    display: Display::None,
                    ..default()
                },
                Text::new(""),
                style::text_font(NOTE_PX),
                TextColor(theme::FAINT),
                TextLayout::no_wrap(),
            ));
            row.spawn((
                QuickRowPart::Mark,
                Node {
                    display: Display::None,
                    margin: UiRect::left(Val::Auto),
                    ..default()
                },
                Text::new(SIDEWAYS_MARK),
                style::text_font(NOTE_PX),
                TextColor(theme::MUTED),
            ));
        });
    }
}

fn label_color(view: &PaneView, slot: usize, row: &RowView) -> Color {
    if !row.enabled {
        theme::FAINT
    } else if slot == view.cursor {
        FOCUS_TINT
    } else {
        theme::TEXT
    }
}

fn set_display(node: &mut Node, want: Display) {
    if node.display != want {
        node.display = want;
    }
}

fn set_text(text: &mut Text, want: &str) {
    if text.0 != want {
        text.0 = want.into();
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn present(
    mut commands: Commands,
    mode: Option<Res<InputMode>>,
    providers: Option<Res<super::menu_navigation::MenuProviders>>,
    anchor: Option<Res<CatalogueChatAnchor>>,
    mut root: Query<
        &mut Node,
        (
            With<QuickCommandsRoot>,
            Without<QuickPane>,
            Without<QuickQuestion>,
            Without<QuickRow>,
            Without<QuickRowPart>,
        ),
    >,
    mut pane_nodes: Query<
        (&QuickPane, &mut Node),
        (Without<QuickQuestion>, Without<QuickRow>, Without<QuickRowPart>),
    >,
    mut questions: Query<
        (&QuickQuestion, &mut Node, &mut Text),
        (Without<QuickRow>, Without<QuickRowPart>),
    >,
    mut rows: Query<
        (Entity, &QuickRow, &mut Node, Option<&Row>, &Children),
        Without<QuickRowPart>,
    >,
    mut cells: Query<(&mut MenuCellCursor, &Children)>,
    mut parts: Query<(&QuickRowPart, &mut Node, &mut Text, &mut TextColor)>,
) {
    let Ok(mut root) = root.single_mut() else {
        return;
    };
    let views: [Option<PaneView>; PANES] = mode
        .as_deref()
        .and_then(|mode| super::world_commands::panes(mode, providers.as_deref()))
        .unwrap_or_default();
    let open = views.iter().any(Option::is_some);
    set_display(
        &mut root,
        if open { Display::Flex } else { Display::None },
    );
    if let Some(geometry) = anchor.as_deref().and_then(|anchor| anchor.geometry) {
        let chat_top = geometry.exposed_top.unwrap_or(geometry.collapsed_bottom);
        let bottom = Val::Px((geometry.viewport.y - chat_top).max(0.0));
        if root.bottom != bottom {
            root.bottom = bottom;
        }
    }
    for (pane, mut node) in &mut pane_nodes {
        let view = views[pane.0].as_ref();
        set_display(
            &mut node,
            if view.is_some() {
                Display::Flex
            } else {
                Display::None
            },
        );
        let asks = view.is_some_and(|view| view.question.is_some());
        let (direction, wrap, justify, gap, width) = if asks {
            (
                FlexDirection::Row,
                FlexWrap::Wrap,
                JustifyContent::Center,
                Val::Px(QUESTION_GAP_PX),
                style::space::PANEL_WIDTH.times(2.0).val(),
            )
        } else {
            (
                FlexDirection::Column,
                FlexWrap::NoWrap,
                JustifyContent::FlexStart,
                Val::ZERO,
                style::space::PANEL_WIDTH.val(),
            )
        };
        if node.flex_direction != direction {
            node.flex_direction = direction;
            node.flex_wrap = wrap;
            node.justify_content = justify;
            node.row_gap = gap;
            node.min_width = width;
        }
    }
    for (question, mut node, mut text) in &mut questions {
        match views[question.0]
            .as_ref()
            .and_then(|view| view.question.as_deref())
        {
            Some(asked) => {
                set_display(&mut node, Display::Flex);
                set_text(&mut text, asked);
            }
            None => set_display(&mut node, Display::None),
        }
    }
    for (entity, at, mut node, hit, children) in &mut rows {
        let view = views[at.pane].as_ref();
        let Some((view, row)) = view.and_then(|view| Some((view, view.rows.get(at.slot)?)))
        else {
            set_display(&mut node, Display::None);
            if hit.is_some() {
                commands.entity(entity).remove::<Row>();
            }
            hide_pointer(children, &mut cells);
            continue;
        };
        set_display(&mut node, Display::Flex);
        match (row.selection, hit) {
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
        let pointer = if view.focused && at.slot == view.cursor {
            MenuCellCursor::Side
        } else {
            MenuCellCursor::Hidden
        };
        for &child in children {
            if let Ok((mut cursor, cell_children)) = cells.get_mut(child) {
                if *cursor != pointer {
                    *cursor = pointer;
                }
                for &label in cell_children {
                    if let Ok((QuickRowPart::Label, _, mut text, mut color)) = parts.get_mut(label)
                    {
                        set_text(&mut text, &row.label);
                        let want = label_color(view, at.slot, row);
                        if color.0 != want {
                            color.0 = want;
                        }
                    }
                }
                continue;
            }
            let Ok((part, mut node, mut text, _)) = parts.get_mut(child) else {
                continue;
            };
            match part {
                QuickRowPart::Note => match row.note.as_deref() {
                    Some(note) => {
                        set_display(&mut node, Display::Flex);
                        set_text(&mut text, note);
                    }
                    None => set_display(&mut node, Display::None),
                },
                QuickRowPart::Mark => set_display(
                    &mut node,
                    if row.sideways {
                        Display::Flex
                    } else {
                        Display::None
                    },
                ),
                QuickRowPart::Label => {}
            }
        }
    }
}

fn hide_pointer(children: &Children, cells: &mut Query<(&mut MenuCellCursor, &Children)>) {
    for &child in children {
        if let Ok((mut cursor, _)) = cells.get_mut(child) {
            if *cursor != MenuCellCursor::Hidden {
                *cursor = MenuCellCursor::Hidden;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::commands_context::{CommandsContext, CommandsTargetKind};
    use crate::hud::menu_navigation::{
        MenuActionId, MenuPageContent, MenuPageId, MenuPresentation, MenuProviderId,
        MenuProviderRow, MenuProviders, MenuRoute, MenuRowAction, MenuSurface, MenuVerticalPolicy,
    };
    use crate::hud::world_commands::{command_rows, DismountAnswer, DISMOUNT_CONFIRM};
    use crate::{MenuKind, MenuStack};

    const OWNER: MenuProviderId = MenuProviderId("fixture-commands");

    fn context(target_kind: CommandsTargetKind) -> CommandsContext {
        CommandsContext {
            entry: crate::input_mode::WorldCommandsEntry {
                self_id: 3,
                zone_generation: 7,
            },
            target: (target_kind != CommandsTargetKind::None).then_some(9),
            target_kind,
            in_range: true,
            engaged: false,
            can_fish: false,
            mounted: false,
            chocobo: false,
            engaged_menu: None,
        }
    }

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<InputMode>()
            .init_resource::<MenuProviders>()
            .add_systems(Startup, spawn_quick_commands)
            .add_systems(Update, present);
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
        let mut rows = app
            .world_mut()
            .query::<(&QuickRow, &Node, &Children, Option<&Row>)>()
            .iter(app.world())
            .filter(|(row, node, _, _)| row.pane == pane && node.display != Display::None)
            .map(|(row, _, children, hit)| {
                (
                    row.slot,
                    children.to_vec(),
                    hit.map(|hit| (hit.slot, hit.selection.row)),
                )
            })
            .collect::<Vec<_>>();
        rows.sort_by_key(|(slot, _, _)| *slot);
        let world = app.world();
        let part = |entity: Entity, want: fn(&QuickRowPart) -> bool| {
            world.get::<QuickRowPart>(entity).is_some_and(want)
        };
        rows.into_iter()
            .map(|(_, children, hit)| {
                let cell = children
                    .iter()
                    .copied()
                    .find(|child| world.get::<MenuCellCursor>(*child).is_some())
                    .unwrap();
                let label = world
                    .get::<Children>(cell)
                    .unwrap()
                    .iter()
                    .find(|child| part(*child, |part| matches!(part, QuickRowPart::Label)))
                    .unwrap();
                let note = children
                    .iter()
                    .copied()
                    .find(|child| part(*child, |part| matches!(part, QuickRowPart::Note)))
                    .filter(|note| world.get::<Node>(*note).unwrap().display != Display::None)
                    .map(|note| world.get::<Text>(note).unwrap().0.clone());
                Shown {
                    label: world.get::<Text>(label).unwrap().0.clone(),
                    color: world.get::<TextColor>(label).unwrap().0,
                    note,
                    hit,
                }
            })
            .collect()
    }

    fn labels(app: &mut App, pane: usize) -> Vec<String> {
        shown(app, pane).into_iter().map(|row| row.label).collect()
    }

    fn pointers(app: &mut App) -> usize {
        app.world_mut()
            .query::<&MenuCellCursor>()
            .iter(app.world())
            .filter(|cursor| **cursor == MenuCellCursor::Side)
            .count()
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
            assert_eq!(rows[1].color, theme::TEXT);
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
    fn a_row_out_of_reach_is_faint_and_says_why() {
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
        assert_eq!(trade.color, theme::FAINT);
        assert_eq!(trade.note.as_deref(), Some("Target out of range."));
        let check = rows.iter().find(|row| row.label == "Check").unwrap();
        assert_eq!(check.color, theme::TEXT);
        assert_eq!(check.note, None);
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
        assert_eq!(answers[1].color, FOCUS_TINT);
        assert_eq!(pointers(&mut app), 1);
        let asked: Vec<_> = app
            .world_mut()
            .query::<(&QuickQuestion, &Node, &Text)>()
            .iter(app.world())
            .filter(|(_, node, _)| node.display != Display::None)
            .map(|(question, _, text)| (question.0, text.0.clone()))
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
    }
}
