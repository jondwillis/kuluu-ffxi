//! The quick Commands panel.
//!
//! One panel draws the Commands list in every context: no target, a selected
//! target, engaged and mounted. It also draws the child lists that open beside
//! it. The arrangement follows the reference (docs/quick-commands-observations.json):
//! the panel sits at the left margin on the chat log's top edge, rows are 16 px
//! apart, the focused label is orange with the side pointer, and a child list
//! opens to the right of its parent. The frame is the shared menu frame and the
//! labels are font text; the reference's caption bitmaps are not used.
//!
//! The panel owns no menu state. `world_commands` and `target_action_menu`
//! each describe their open lists as [`PaneView`]s, and those modules keep
//! navigation and activation.

use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui_widgets::Button;

use super::catalogue_layout::{CatalogueChatAnchor, CataloguePanel};
use super::catalogue_menu::Row;
use super::chrome::menu_frame;
use super::menu_cell_art::{self, MenuCellCursor, FOCUS_TINT};
use super::menu_navigation::MenuRowSelection;
use super::style::{self, theme};
use super::target_action_menu::{TargetActionMenu, TargetActionRow};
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
/// Marks a row that opens a list with the right key.
const SIDEWAYS_MARK: &str = ">";

/// One list of the panel, as its owner wants it drawn.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct PaneView {
    /// A line over the rows that names what the rows belong to.
    pub header: Option<String>,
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
    /// The provider row a press or hover addresses. Rows of the legacy list
    /// are addressed by slot.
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
struct QuickHeader(usize);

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
            present
                .after(super::menu_navigation::MenuNavigationSet::Presentation)
                .after(super::target_action_menu::update_target_action_menu),
        );
    }
}

/// The panel, hidden until a list is open. It carries [`TargetActionMenu`]
/// because the engaged menu checks that exactly one Commands pane exists.
pub(super) fn spawn_quick_commands(mut commands: Commands) {
    commands
        .spawn((
            crate::components::InGameEntity,
            QuickCommandsRoot,
            TargetActionMenu,
            // The panel must not take the chat space its place comes from.
            CataloguePanel,
            Pickable::IGNORE,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(style::HUD_MARGIN_PX),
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
                node.min_width = Val::Px(style::PANEL_WIDTH_PX);
                node.padding = UiRect::vertical(Val::Px(PANE_PADDING_PX));
                root.spawn((QuickPane(pane), node, fill, border))
                    .with_children(|list| spawn_pane_rows(list, pane));
            }
        });
}

fn spawn_pane_rows(list: &mut ChildSpawnerCommands, pane: usize) {
    list.spawn((
        QuickHeader(pane),
        Node {
            display: Display::None,
            margin: UiRect::horizontal(Val::Px(ROW_END_PX)),
            ..default()
        },
        Text::new(""),
        style::text_font(NOTE_PX),
        TextColor(theme::TITLE),
        TextLayout::no_wrap(),
    ));
    for slot in 0..PANE_ROWS {
        let mut row = list.spawn((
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
        ));
        // The legacy list addresses its rows by slot, in the first pane only.
        if pane == 0 {
            row.insert(TargetActionRow { slot });
        }
        row.with_children(|row| {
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

/// The lists to draw for the current input mode: provider pages first, then
/// the legacy target list.
fn panes(
    mode: &InputMode,
    providers: Option<&super::menu_navigation::MenuProviders>,
    overlay: Option<&super::overlay::ActiveOverlay>,
    scene: Option<&crate::snapshot::SceneState>,
    trade_open: bool,
) -> [Option<PaneView>; PANES] {
    if let Some(panes) = super::world_commands::panes(mode, providers) {
        return panes;
    }
    let legacy = (!trade_open)
        .then(|| super::target_action_menu::pane(mode, overlay?, scene?))
        .flatten();
    [legacy, None]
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
    overlay: Option<Res<super::overlay::ActiveOverlay>>,
    scene: Option<Res<crate::snapshot::SceneState>>,
    trade: Option<Res<super::trade::TradeState>>,
    anchor: Option<Res<CatalogueChatAnchor>>,
    mut root: Query<
        &mut Node,
        (
            With<QuickCommandsRoot>,
            Without<QuickPane>,
            Without<QuickHeader>,
            Without<QuickRow>,
            Without<QuickRowPart>,
        ),
    >,
    mut pane_nodes: Query<
        (&QuickPane, &mut Node),
        (Without<QuickHeader>, Without<QuickRow>, Without<QuickRowPart>),
    >,
    mut headers: Query<
        (&QuickHeader, &mut Node, &mut Text),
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
    let views = mode.as_deref().map_or_else(Default::default, |mode| {
        panes(
            mode,
            providers.as_deref(),
            overlay.as_deref(),
            scene.as_deref(),
            trade.is_some_and(|trade| trade.open),
        )
    });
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
        let shown = views[pane.0].is_some();
        set_display(&mut node, if shown { Display::Flex } else { Display::None });
    }
    for (header, mut node, mut text) in &mut headers {
        match views[header.0].as_ref().and_then(|view| view.header.as_deref()) {
            Some(title) => {
                set_display(&mut node, Display::Flex);
                set_text(&mut text, title);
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
    use crate::hud::action_model::{TargetActionContext, TargetKindLite};
    use crate::input_mode::TargetActionState;

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<InputMode>()
            .init_resource::<super::super::overlay::ActiveOverlay>()
            .init_resource::<crate::snapshot::SceneState>()
            .add_systems(Startup, spawn_quick_commands)
            .add_systems(Update, present);
        app.update();
        app
    }

    fn shown_labels(app: &mut App, pane: usize) -> Vec<(String, Color)> {
        let mut rows = app
            .world_mut()
            .query::<(&QuickRow, &Node, &Children)>()
            .iter(app.world())
            .filter(|(row, node, _)| row.pane == pane && node.display != Display::None)
            .map(|(row, _, children)| (row.slot, children.to_vec()))
            .collect::<Vec<_>>();
        rows.sort_by_key(|(slot, _)| *slot);
        rows.into_iter()
            .map(|(_, children)| {
                let cell = children
                    .into_iter()
                    .find(|child| app.world().get::<MenuCellCursor>(*child).is_some())
                    .unwrap();
                let label = app
                    .world()
                    .get::<Children>(cell)
                    .unwrap()
                    .iter()
                    .find(|child| {
                        matches!(
                            app.world().get::<QuickRowPart>(*child),
                            Some(QuickRowPart::Label)
                        )
                    })
                    .unwrap();
                (
                    app.world().get::<Text>(label).unwrap().0.clone(),
                    app.world().get::<TextColor>(label).unwrap().0,
                )
            })
            .collect()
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

    /// The engaged menu needs exactly one Commands pane, in every mode.
    #[test]
    fn one_panel_exists_and_hides_in_the_world() {
        let mut app = app();
        assert_eq!(
            app.world_mut()
                .query_filtered::<(), With<TargetActionMenu>>()
                .iter(app.world())
                .count(),
            1
        );
        assert_eq!(root_display(&mut app), Display::None);
        assert_eq!(pointers(&mut app), 0);
    }

    #[test]
    fn a_selected_target_draws_its_rows_in_the_same_panel() {
        let mut app = app();
        let mut state = TargetActionState::open(TargetActionContext {
            has_target: true,
            target_kind: TargetKindLite::SelfPc,
            in_range: true,
            usable_items_available: true,
            ..default()
        });
        state.cursor = 1;
        app.insert_resource(InputMode::TargetAction(state));
        app.update();
        assert_eq!(root_display(&mut app), Display::Flex);
        let rows = shown_labels(&mut app, 0);
        assert!(rows.len() > 1);
        assert_eq!(rows[1].1, FOCUS_TINT);
        assert_eq!(rows[0].1, theme::TEXT);
        assert_eq!(pointers(&mut app), 1);
        assert!(shown_labels(&mut app, 1).is_empty());

        app.insert_resource(InputMode::World);
        app.update();
        assert_eq!(root_display(&mut app), Display::None);
        assert_eq!(pointers(&mut app), 0);
    }

    /// The open trade pane replaces the target list instead of stacking on it.
    #[test]
    fn an_open_trade_pane_hides_the_target_list() {
        let mut app = app();
        app.insert_resource(super::super::trade::TradeState::open(7))
            .insert_resource(InputMode::TargetAction(TargetActionState::open(
                TargetActionContext {
                    has_target: true,
                    target_kind: TargetKindLite::Pc,
                    in_range: true,
                    ..default()
                },
            )));
        app.update();
        assert_eq!(root_display(&mut app), Display::None);

        app.world_mut()
            .resource_mut::<super::super::trade::TradeState>()
            .reset();
        app.update();
        assert_eq!(root_display(&mut app), Display::Flex);
    }
}
