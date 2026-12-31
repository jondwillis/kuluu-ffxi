//! The Treasure Pool window's own behaviour beyond the shared item window.
//!
//! - The Cast Lot / Pass window hangs from the right end of the selected pool
//!   row and overlaps it, with no title, as on the reference. The generic menu pane does not draw
//!   it (see `menu::generic_menu_suppressed`).
//! - The pool window closes when the pool becomes empty or after a zone
//!   change. The session empties the pool when the player leaves the party, so
//!   that case closes it too. Another member who leaves does not close it. The
//!   Commands list it came from comes back, without its Treasure row once the
//!   pool is empty.

use crate::hud::list_hover::ListHover;
use bevy::picking::events::PointerRelease;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use kuluu_snapshot::SceneSnapshot;

use super::item_screen::{item_list_level, ItemListViewport, ItemRowAnchor};
use super::list_view::LIST_ROWS;
use super::menu::{self, MenuRowActivated};
use super::menu_list::{self, MenuList, MenuListRow, MenuListSet};
use super::menu_navigation::{MenuPageId, MenuRoute};
use super::style::{self, Length};
use super::world_commands::command_rows;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::input_mode::{InputMode, MenuKind, MenuStack};

pub struct TreasureWindowPlugin;

impl Plugin for TreasureWindowPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PoolWindowSession>().add_systems(
            Update,
            (
                close_pool_window.before(menu::refresh_dynamic_menu_rows),
                present_decision_window
                    .after(close_pool_window)
                    .before(MenuListSet),
                (decision_hover, decision_click),
            ),
        );
    }
}

/// How far the Cast Lot / Pass window reaches back over the pool row. At
/// 1280x720 the reference window starts 50 pixels inside the pool panel's right
/// edge, about 0.4 of its own width (docs/ui-check-round2-runsheet-implement-084c-w143-20261224.md,
/// section G).
const DECISION_OVERLAP: Length = style::space::PANEL_WIDTH.times(0.4);

/// The Cast Lot / Pass window.
#[derive(Component)]
pub struct TreasureDecisionWindow;

#[derive(Component, Clone, Copy)]
struct TreasureDecisionRow(usize);

/// The zone generation when the pool window opened. `None` while it is closed.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
struct PoolWindowSession(Option<u64>);

const COMMANDS_ROOT: MenuKind = MenuKind::Provided {
    route: MenuRoute::WorldCommands,
    page: MenuPageId::ROOT,
};

fn close_pool_window(
    mut mode: ResMut<InputMode>,
    state: Res<SceneState>,
    mut session: ResMut<PoolWindowSession>,
) {
    let snap = &state.snapshot;
    let InputMode::Menu(stack) = mode.bypass_change_detection() else {
        session.0 = None;
        return;
    };
    let outcome = settle_pool_window(stack, snap, &mut session.0);
    match outcome {
        Settled::Unchanged => {}
        Settled::Changed => mode.set_changed(),
        Settled::Closed => *mode = InputMode::World,
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Settled {
    Unchanged,
    Changed,
    /// The pool window was the whole menu.
    Closed,
}

/// Closes the pool window when the pool empties or the zone changes, and drops
/// the Treasure row from the Commands list once the pool is empty. `opened`
/// tracks the window across frames.
fn settle_pool_window(
    stack: &mut MenuStack,
    snap: &SceneSnapshot,
    opened: &mut Option<u64>,
) -> Settled {
    let mut changed = false;
    match stack
        .levels
        .iter()
        .position(|level| level.kind == MenuKind::TreasurePool)
    {
        None => *opened = None,
        Some(at) => {
            let was = *opened.get_or_insert(snap.zone_generation);
            let close = snap.treasure_pool.is_empty() || snap.zone_generation != was;
            if close {
                *opened = None;
                if at == 0 {
                    return Settled::Closed;
                }
                while stack.levels.len() > at {
                    stack.pop();
                }
                changed = true;
            }
        }
    }
    if snap.treasure_pool.is_empty() {
        if let Some(context) = stack.commands.as_mut().filter(|context| context.treasure) {
            context.treasure = false;
            let last = command_rows(context).len().saturating_sub(1);
            if let Some(root) = stack
                .levels
                .iter_mut()
                .find(|level| level.kind == COMMANDS_ROOT)
            {
                root.cursor = root.cursor.min(last);
            }
            changed = true;
        }
    }
    if changed {
        Settled::Changed
    } else {
        Settled::Unchanged
    }
}

/// The items of the pool rows the Treasure Pool window draws.
pub fn drawn_pool_items(
    stack: &MenuStack,
    viewport_start: usize,
    snap: &SceneSnapshot,
) -> Vec<u16> {
    if item_list_level(stack).is_none_or(|level| level.kind != MenuKind::TreasurePool) {
        return Vec::new();
    }
    menu::treasure_pool_rows(snap)
        .into_iter()
        .skip(viewport_start)
        .take(LIST_ROWS)
        .filter_map(|row| match row.action {
            menu::DynamicMenuAction::TreasureSlot { item_no, .. } => Some(item_no),
            _ => None,
        })
        .collect()
}

/// The visible pool row the decision window hangs from, and its cursor.
fn decision_place(stack: &MenuStack, viewport_start: usize) -> Option<(usize, usize)> {
    let current = stack.current()?;
    if !matches!(current.kind, MenuKind::TreasureAction { .. }) {
        return None;
    }
    let list = item_list_level(stack).filter(|level| level.kind == MenuKind::TreasurePool)?;
    let row = list
        .cursor
        .checked_sub(viewport_start)
        .filter(|row| *row < LIST_ROWS)?;
    Some((row, current.cursor))
}

fn spawn_decision_window(commands: &mut Commands, anchor: Entity) {
    let (list, mut node, fill, border) = menu_list::frame();
    node.position_type = PositionType::Absolute;
    node.left = Val::Percent(100.0);
    node.margin.left = (-DECISION_OVERLAP).val();
    node.top = Val::ZERO;
    commands
        .spawn((
            TreasureDecisionWindow,
            list,
            node,
            fill,
            border,
            GlobalZIndex(style::WINDOW_Z + 1),
            ChildOf(anchor),
        ))
        .with_children(|window| {
            menu_list::spawn_slots(window, menu::TREASURE_ACTION_ENTRIES.len(), |row, slot| {
                row.insert(TreasureDecisionRow(slot));
            });
        });
}

fn present_decision_window(
    mut commands: Commands,
    mode: Res<InputMode>,
    viewport: Res<ItemListViewport>,
    anchors: Query<(Entity, &ItemRowAnchor)>,
    mut windows: Query<(Entity, &ChildOf, &mut Node, &mut MenuList), With<TreasureDecisionWindow>>,
) {
    let place = match &*mode {
        InputMode::Menu(stack) => decision_place(stack, viewport.start),
        _ => None,
    };
    let anchor = place.and_then(|(row, _)| {
        anchors
            .iter()
            .find(|(_, anchor)| anchor.0 == row)
            .map(|(entity, _)| entity)
    });
    let Ok((window, parent, mut node, mut list)) = windows.single_mut() else {
        if let Some(anchor) = anchor {
            spawn_decision_window(&mut commands, anchor);
        }
        return;
    };
    if let Some(anchor) = anchor.filter(|anchor| *anchor != parent.parent()) {
        commands.entity(window).insert(ChildOf(anchor));
    }
    let want = place
        .filter(|_| anchor.is_some())
        .map(|(_, cursor)| MenuList {
            rows: menu::TREASURE_ACTION_ENTRIES
                .iter()
                .map(|label| MenuListRow::pill(*label))
                .collect(),
            cursor: Some(cursor),
            focused: true,
            ..default()
        });
    menu_list::present(&mut node, &mut list, want);
}

fn decision_hover(
    mut mode: ResMut<InputMode>,
    mut hover: ListHover,
    rows: Query<(Entity, &Hovered, &TreasureDecisionRow)>,
) {
    let pointed = hover.take(rows.iter().map(|(row, hovered, _)| (row, hovered.0)));
    let Some((_, _, row)) = pointed.and_then(|row| rows.get(row).ok()) else {
        return;
    };
    let InputMode::Menu(stack) = &mut *mode else {
        return;
    };
    if let Some(level) = stack
        .current_mut()
        .filter(|level| matches!(level.kind, MenuKind::TreasureAction { .. }))
    {
        if level.cursor != row.0 {
            level.cursor = row.0;
        }
    }
}

fn decision_click(
    mode: Res<InputMode>,
    rows: Query<&TreasureDecisionRow>,
    parents: Query<&ChildOf>,
    mut releases: MessageReader<PointerRelease>,
    mut out: MessageWriter<MenuRowActivated>,
) {
    let pressed = super::primary_released_rows(&mut releases, &rows, &parents);
    let deciding = matches!(
        &*mode,
        InputMode::Menu(stack)
            if matches!(stack.current().map(|l| l.kind), Some(MenuKind::TreasureAction { .. }))
    );
    if !deciding {
        return;
    }
    for row in pressed {
        out.write(MenuRowActivated {
            slot: row.0,
            provider: None,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::commands_context::{CommandsContext, CommandsTargetKind};
    use kuluu_snapshot::{PartyMember, TreasurePoolSlot};

    fn snapshot(pool: usize) -> SceneSnapshot {
        let mut snap = SceneSnapshot {
            self_char_id: Some(1),
            zone_generation: 4,
            ..Default::default()
        };
        for id in [1, 2] {
            snap.party.push(PartyMember {
                id,
                act_index: id as u16,
                name: None,
                hp: 0,
                mp: 0,
                tp: 0,
                hp_pct: 100,
                mp_pct: 0,
                zone_no: 0,
                main_job: 1,
                main_job_lv: 1,
                sub_job: 0,
                sub_job_lv: 0,
                is_party_leader: false,
                is_alliance_leader: false,
                party_no: 0,
                is_level_sync: false,
                in_mog_house: false,
            });
        }
        snap.treasure_pool = (0..pool as u8)
            .map(|slot| TreasurePoolSlot {
                slot,
                item_id: 4096 + u16::from(slot),
                ..Default::default()
            })
            .collect();
        snap
    }

    /// Commands on another member, with the cursor on Treasure, then the pool
    /// window and its Cast Lot / Pass window.
    fn pool_stack() -> MenuStack {
        let context = CommandsContext {
            entry: kuluu_render_ui::input_mode::WorldCommandsEntry {
                self_id: 1,
                zone_generation: 4,
            },
            target: Some(2),
            target_kind: CommandsTargetKind::Pc,
            in_range: true,
            engaged: false,
            can_fish: false,
            treasure: true,
            mounted: false,
            chocobo: false,
            dig_refused: false,
            monipulator: false,
            call_for_help: false,
            conflict: None,
            engaged_menu: None,
        };
        let mut stack = MenuStack::commands(context);
        // Chat, Magic, Abilities, Trust, Items, Trade, Treasure, Check.
        stack.current_mut().unwrap().cursor = 6;
        stack.push(MenuKind::TreasurePool);
        stack.push(MenuKind::TreasureAction {
            slot: 0,
            item_no: 4096,
        });
        stack
    }

    #[test]
    fn decision_window_overlaps_the_pool_row_from_its_right_edge() {
        let mut app = App::new();
        app.add_systems(Startup, |mut commands: Commands| {
            let anchor = commands.spawn(Node::default()).id();
            spawn_decision_window(&mut commands, anchor);
        });
        app.update();
        let node = app
            .world_mut()
            .query_filtered::<&Node, With<TreasureDecisionWindow>>()
            .single(app.world())
            .unwrap();
        assert_eq!(node.left, Val::Percent(100.0));
        assert_eq!(node.margin.left, (-DECISION_OVERLAP).val());
        assert!(DECISION_OVERLAP.pt() > 0.0);
        assert!(DECISION_OVERLAP.pt() < style::space::PANEL_WIDTH.pt());
    }

    fn kinds(stack: &MenuStack) -> Vec<MenuKind> {
        stack.levels.iter().map(|level| level.kind).collect()
    }

    #[test]
    fn an_empty_pool_closes_the_window_and_drops_the_treasure_row() {
        let mut stack = pool_stack();
        let mut opened = None;
        assert_eq!(
            settle_pool_window(&mut stack, &snapshot(2), &mut opened),
            Settled::Unchanged
        );
        assert!(opened.is_some());
        // One item goes; the window stays.
        assert_eq!(
            settle_pool_window(&mut stack, &snapshot(1), &mut opened),
            Settled::Unchanged
        );
        assert_eq!(stack.levels.len(), 3);

        assert_eq!(
            settle_pool_window(&mut stack, &snapshot(0), &mut opened),
            Settled::Changed
        );
        assert_eq!(kinds(&stack), [COMMANDS_ROOT]);
        let context = stack.commands.unwrap();
        assert!(!context.treasure);
        let rows: Vec<_> = command_rows(&context).iter().map(|r| r.command).collect();
        assert!(!rows.contains(&crate::hud::world_commands::WorldCommand::Treasure));
        // The cursor stays on the same row, which is now Check.
        assert_eq!(
            rows[stack.current().unwrap().cursor],
            crate::hud::world_commands::WorldCommand::Check
        );
        assert_eq!(opened, None);
    }

    #[test]
    fn another_member_leaving_keeps_the_window_but_zoning_closes_it() {
        let mut stack = pool_stack();
        let mut opened = None;
        settle_pool_window(&mut stack, &snapshot(2), &mut opened);
        let mut alone = snapshot(2);
        alone.party.retain(|member| member.id == 1);
        assert_eq!(
            settle_pool_window(&mut stack, &alone, &mut opened),
            Settled::Unchanged
        );
        assert_eq!(stack.levels.len(), 3);

        let mut stack = pool_stack();
        let mut opened = None;
        settle_pool_window(&mut stack, &snapshot(2), &mut opened);
        let mut zoned = snapshot(2);
        zoned.zone_generation += 1;
        assert_eq!(
            settle_pool_window(&mut stack, &zoned, &mut opened),
            Settled::Changed
        );
        assert_eq!(kinds(&stack), [COMMANDS_ROOT]);
        // The pool still holds items, so the Treasure row stays.
        assert!(stack.commands.unwrap().treasure);
    }

    #[test]
    fn a_pool_window_without_a_parent_closes_the_menu() {
        let mut stack = MenuStack::direct(MenuKind::TreasurePool);
        let mut opened = None;
        assert_eq!(
            settle_pool_window(&mut stack, &snapshot(0), &mut opened),
            Settled::Closed
        );
    }

    #[test]
    fn the_decision_window_hangs_from_the_selected_visible_row() {
        let mut stack = pool_stack();
        assert_eq!(decision_place(&stack, 0), Some((0, 0)));
        stack.levels[1].cursor = 3;
        stack.levels[2].cursor = 1;
        assert_eq!(decision_place(&stack, 0), Some((3, 1)));
        assert_eq!(decision_place(&stack, 2), Some((1, 1)));
        stack.pop();
        assert_eq!(decision_place(&stack, 0), None, "no decision open");
    }

    #[test]
    fn the_window_is_drawn_beside_its_row_and_hidden_when_done() {
        let mut app = App::new();
        app.init_resource::<ItemListViewport>()
            .insert_resource(InputMode::Menu(pool_stack()))
            .add_systems(Update, present_decision_window);
        let anchors: Vec<Entity> = (0..LIST_ROWS)
            .map(|i| {
                app.world_mut()
                    .spawn((ItemRowAnchor(i), Node::default()))
                    .id()
            })
            .collect();
        app.update();
        app.update();
        let window = |app: &mut App| {
            let world = app.world_mut();
            let (parent, node, list) = world
                .query_filtered::<(&ChildOf, &Node, &MenuList), With<TreasureDecisionWindow>>()
                .single(world)
                .unwrap();
            (parent.parent(), node.display, list.clone())
        };
        let (parent, display, list) = window(&mut app);
        assert_eq!(parent, anchors[0]);
        assert_eq!(display, Display::Flex);
        let labels: Vec<_> = list.rows.iter().map(|row| row.label.as_str()).collect();
        assert_eq!(labels, ["Cast Lot", "Pass"]);
        assert_eq!(list.question, None, "no title");
        assert!(list.rows.iter().all(|row| row.pill), "pill rows");
        assert_eq!(list.cursor, Some(0), "the selected row");

        let mut stack = pool_stack();
        stack.pop();
        stack.current_mut().unwrap().cursor = 1;
        stack.push(MenuKind::TreasureAction {
            slot: 1,
            item_no: 4097,
        });
        app.insert_resource(InputMode::Menu(stack));
        app.update();
        app.update();
        assert_eq!(window(&mut app).0, anchors[1]);

        app.insert_resource(InputMode::World);
        app.update();
        assert_eq!(window(&mut app).1, Display::None);
    }
}
