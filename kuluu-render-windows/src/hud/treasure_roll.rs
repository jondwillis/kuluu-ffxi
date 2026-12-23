//! The roll column left of the party list while the Treasure Pool window is
//! open. A "roll" header stands above the first member row, and each member
//! row has a boxed cell with that member's decision on the highlighted pool
//! item: the lot value, "---" after a pass, or "?" before any decision. The
//! column stays while the window is open, through lots and resolved items.
//!
//! The reference was observed with two-member parties. Alliance windows show
//! the same cells; that layout is not observed.

use bevy::prelude::*;
use kuluu_snapshot::{SceneSnapshot, TreasureEntry, TreasurePoolSlot};

use crate::hud::item_screen::item_list_level;
use crate::hud::menu::{treasure_pool_rows, DynamicMenuAction};
use crate::hud::party_frame::PartyRowTarget;
use crate::hud::style::{self, bar, theme, Length};
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::input_mode::{InputMode, MenuKind};

/// Fills the roll cells that the party frame spawns on each member row.
pub struct TreasureRollPlugin;

impl Plugin for TreasureRollPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            update_roll_cells.after(crate::hud::party_frame::update_party_frame_system),
        );
    }
}

/// The column part of one party row. Its parent row carries the member id.
#[derive(Component)]
pub struct TreasureRollSlot;

/// The "roll" header. Only the first row of a window shows it.
#[derive(Component)]
pub struct TreasureRollHeader;

/// The text in a row's boxed cell.
#[derive(Component)]
pub struct TreasureRollCell;

const HEADER: &str = "roll";
const NO_DECISION: &str = "?";
const PASSED: &str = "---";
/// Room for a three-digit lot.
const CELL_WIDTH: Length = style::text_size::VALUE.times(2.0);
const CELL_GAP: Length = Length::points(3.0);
const CELL_EDGE: Length = Length::points(1.0);

/// Spawns the hidden roll cell beside a party row. The party frame calls this
/// while it builds the row, so the cell lives and dies with its row.
pub fn spawn_roll_slot(row: &mut ChildSpawnerCommands) {
    row.spawn((
        TreasureRollSlot,
        Pickable::IGNORE,
        Node {
            position_type: PositionType::Absolute,
            right: Val::Percent(100.0),
            top: Val::ZERO,
            margin: UiRect::right(CELL_GAP.val()),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::FlexEnd,
            ..default()
        },
        Visibility::Hidden,
    ))
    .with_children(|slot| {
        slot.spawn((
            TreasureRollHeader,
            Node {
                position_type: PositionType::Absolute,
                bottom: Val::Percent(100.0),
                right: Val::ZERO,
                display: Display::None,
                ..default()
            },
            Text::new(HEADER),
            style::text_font(style::text_size::VALUE),
            TextColor(theme::CURSOR),
            style::text_outline(),
            TextLayout::no_wrap(),
        ));
        slot.spawn((
            Node {
                min_width: CELL_WIDTH.val(),
                justify_content: JustifyContent::Center,
                border: UiRect::all(CELL_EDGE.val()),
                ..default()
            },
            BackgroundColor(bar::HP_FILL.with_alpha(0.75)),
            BorderColor::all(style::OUTLINE_STROKE),
        ))
        .with_children(|cell| {
            cell.spawn((
                TreasureRollCell,
                Text::new(NO_DECISION),
                style::text_font(style::text_size::VALUE),
                TextColor(Color::WHITE),
                style::text_outline(),
                TextLayout::no_wrap(),
            ));
        });
    });
}

fn update_roll_cells(
    mode: Res<InputMode>,
    state: Res<SceneState>,
    rows: Query<(&PartyRowTarget, &ChildOf)>,
    hosts: Query<&Children>,
    mut slots: Query<(&ChildOf, &Children, &mut Visibility), With<TreasureRollSlot>>,
    mut headers: Query<&mut Node, With<TreasureRollHeader>>,
    mut texts: Query<&mut Text, With<TreasureRollCell>>,
    cells: Query<&Children, Without<TreasureRollSlot>>,
) {
    let snap = &state.snapshot;
    let slot = highlighted_slot(&mode, snap)
        .and_then(|slot| snap.treasure_pool.iter().find(|s| s.slot == slot));
    for (parent, children, mut visibility) in &mut slots {
        let row = parent.parent();
        let member = rows.get(row).ok();
        let value = slot
            .zip(member)
            .map(|(slot, (target, _))| roll_text(slot, snap, target.0));
        visibility.set_if_neq(if value.is_some() {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        let Some(value) = value else {
            continue;
        };
        let first = member
            .and_then(|(_, host)| hosts.get(host.parent()).ok())
            .and_then(|siblings| siblings.iter().find(|e| rows.contains(*e)))
            == Some(row);
        for child in children.iter() {
            if let Ok(mut node) = headers.get_mut(child) {
                let want = if first { Display::Flex } else { Display::None };
                if node.display != want {
                    node.display = want;
                }
            }
            for text_entity in cells.get(child).into_iter().flat_map(|c| c.iter()) {
                if let Ok(mut text) = texts.get_mut(text_entity) {
                    if text.0 != value {
                        text.0.clone_from(&value);
                    }
                }
            }
        }
    }
}

/// The pool slot under the Treasure Pool cursor, or the slot whose Cast Lot /
/// Pass submenu is open. `None` when the window is closed or the pool is
/// empty. A cursor past the last row reads the last row.
fn highlighted_slot(mode: &InputMode, snap: &SceneSnapshot) -> Option<u8> {
    let InputMode::Menu(stack) = mode else {
        return None;
    };
    if let Some(MenuKind::TreasureAction { slot, .. }) = stack.current().map(|l| l.kind) {
        return Some(slot);
    }
    let level = item_list_level(stack).filter(|l| l.kind == MenuKind::TreasurePool)?;
    let rows = treasure_pool_rows(snap);
    let row = rows.get(level.cursor).or(rows.last())?;
    match row.action {
        DynamicMenuAction::TreasureSlot { slot, .. } => Some(slot),
        _ => None,
    }
}

/// One member's cell. The local entry from 0x0D2 covers decisions made
/// before this connection saw any 0x0D3.
fn roll_text(slot: &TreasurePoolSlot, snap: &SceneSnapshot, member_id: u32) -> String {
    let is_self = snap.self_char_id == Some(member_id);
    if is_self {
        match (slot.own_entry, slot.own_lot) {
            (TreasureEntry::Lotted, Some(lot)) => return lot.to_string(),
            (TreasureEntry::Passed, _) => return PASSED.to_string(),
            _ => {}
        }
    }
    let name = if is_self {
        snap.char_name.as_deref()
    } else {
        snap.party
            .iter()
            .find(|m| m.id == member_id)
            .and_then(|m| m.name.as_deref())
    };
    let decision = name.and_then(|name| slot.decisions.iter().find(|d| d.name == name));
    match decision {
        Some(d) => d
            .lot
            .map_or_else(|| PASSED.to_string(), |lot| lot.to_string()),
        None => NO_DECISION.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render_ui::input_mode::MenuStack;
    use kuluu_snapshot::{PartyMember, TreasureDecision};

    fn member(id: u32, name: &str) -> PartyMember {
        PartyMember {
            id,
            act_index: id as u16,
            name: Some(name.into()),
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
        }
    }

    fn snapshot() -> SceneSnapshot {
        let mut snap = SceneSnapshot {
            self_char_id: Some(1),
            char_name: Some("Self".into()),
            ..Default::default()
        };
        snap.party.push(member(2, "Ally"));
        snap
    }

    fn pool_slot(slot: u8, item_id: u16) -> TreasurePoolSlot {
        TreasurePoolSlot {
            slot,
            item_id,
            item_name: format!("item {item_id}"),
            ..Default::default()
        }
    }

    #[test]
    fn a_cell_reads_the_lot_a_pass_or_no_decision() {
        let snap = snapshot();
        let mut slot = TreasurePoolSlot {
            own_entry: TreasureEntry::Lotted,
            own_lot: Some(546),
            ..Default::default()
        };
        assert_eq!(roll_text(&slot, &snap, 1), "546");
        assert_eq!(roll_text(&slot, &snap, 2), NO_DECISION);
        slot.decisions.push(TreasureDecision {
            name: "Ally".into(),
            lot: None,
        });
        assert_eq!(roll_text(&slot, &snap, 2), PASSED);
        slot.own_entry = TreasureEntry::Passed;
        assert_eq!(roll_text(&slot, &snap, 1), PASSED);
    }

    fn pool_open(cursor: usize) -> InputMode {
        let mut stack = MenuStack::direct(MenuKind::TreasurePool);
        stack.current_mut().unwrap().cursor = cursor;
        InputMode::Menu(stack)
    }

    #[test]
    fn the_column_follows_the_window_and_survives_a_resolved_item() {
        let mut snap = snapshot();
        snap.treasure_pool = vec![pool_slot(0, 4096), pool_slot(1, 4097)];
        assert_eq!(highlighted_slot(&pool_open(1), &snap), Some(1));
        // The first item goes to a member; the cursor row is now past the end.
        snap.treasure_pool.remove(0);
        assert_eq!(highlighted_slot(&pool_open(1), &snap), Some(1));
        assert_eq!(highlighted_slot(&pool_open(0), &snap), Some(1));
        assert_eq!(highlighted_slot(&InputMode::World, &snap), None);
        snap.treasure_pool.clear();
        assert_eq!(highlighted_slot(&pool_open(0), &snap), None);
    }

    /// Two rows with cells, as the party frame builds them.
    fn party_app(snap: SceneSnapshot) -> (App, Entity, Entity) {
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .insert_resource(pool_open(0))
            .add_systems(Update, update_roll_cells);
        app.world_mut().resource_mut::<SceneState>().snapshot = snap;
        let world = app.world_mut();
        let host = world.spawn(Node::default()).id();
        let rows: Vec<Entity> = [1, 2]
            .into_iter()
            .map(|id| {
                let entity = world
                    .commands()
                    .spawn((Node::default(), PartyRowTarget(id), ChildOf(host)))
                    .with_children(spawn_roll_slot)
                    .id();
                world.flush();
                entity
            })
            .collect();
        (app, rows[0], rows[1])
    }

    fn cell(app: &mut App, row: Entity) -> (Visibility, bool, String) {
        let world = app.world_mut();
        let slot = world
            .query_filtered::<(Entity, &ChildOf), With<TreasureRollSlot>>()
            .iter(world)
            .find(|(_, parent)| parent.parent() == row)
            .map(|(entity, _)| entity)
            .unwrap();
        let visibility = *world.get::<Visibility>(slot).unwrap();
        let mut header = false;
        let mut value = String::new();
        let mut pending = vec![slot];
        while let Some(entity) = pending.pop() {
            if world.get::<TreasureRollHeader>(entity).is_some() {
                header = world.get::<Node>(entity).unwrap().display == Display::Flex;
            }
            if world.get::<TreasureRollCell>(entity).is_some() {
                value = world.get::<Text>(entity).unwrap().0.clone();
            }
            if let Some(children) = world.get::<Children>(entity) {
                pending.extend(children.iter());
            }
        }
        (visibility, header, value)
    }

    #[test]
    fn every_member_keeps_a_boxed_cell_and_the_first_row_has_the_header() {
        let mut snap = snapshot();
        let mut fire = pool_slot(0, 4096);
        fire.own_entry = TreasureEntry::Lotted;
        fire.own_lot = Some(99);
        snap.treasure_pool = vec![fire, pool_slot(1, 4097)];
        let (mut app, first, second) = party_app(snap);
        app.update();
        assert_eq!(
            cell(&mut app, first),
            (Visibility::Inherited, true, "99".into())
        );
        assert_eq!(
            cell(&mut app, second),
            (Visibility::Inherited, false, NO_DECISION.into())
        );

        // The lotted item goes to a member; the cells stay for the next one.
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .treasure_pool
            .remove(0);
        app.update();
        assert_eq!(
            cell(&mut app, first),
            (Visibility::Inherited, true, NO_DECISION.into())
        );
        assert_eq!(
            cell(&mut app, second),
            (Visibility::Inherited, false, NO_DECISION.into())
        );

        app.insert_resource(InputMode::World);
        app.update();
        assert_eq!(cell(&mut app, first).0, Visibility::Hidden);
        assert_eq!(cell(&mut app, second).0, Visibility::Hidden);
    }
}
