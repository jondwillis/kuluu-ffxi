//! The roll column left of the party list while the Treasure Pool window is
//! open. Each member row shows that member's decision on the highlighted pool
//! item: the lot value, "---" after a pass, or "?" before any decision.
//!
//! Observed on the reference with one solo member only. Other members' rows
//! follow the same rule from the s2c 0x0D3 decisions the session records.

use bevy::prelude::*;
use kuluu_snapshot::{SceneSnapshot, TreasureEntry, TreasurePoolSlot};

use crate::hud::item_screen::item_list_level;
use crate::hud::menu::{treasure_pool_rows, DynamicMenuAction};
use crate::hud::party_frame::PartyRowTarget;
use crate::hud::style;
use crate::input_mode::{InputMode, MenuKind};
use crate::snapshot::SceneState;

/// Adds a roll cell beside each party row and fills it while the pool is open.
pub struct TreasureRollPlugin;

impl Plugin for TreasureRollPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (attach_roll_cells, update_roll_cells).chain());
    }
}

/// The text left of one party row. Its parent row carries the member id.
#[derive(Component)]
pub struct TreasureRollCell;

const NO_DECISION: &str = "?";
const PASSED: &str = "---";

/// Party rows are rebuilt when their content changes, so each new row gets a
/// new cell.
fn attach_roll_cells(mut commands: Commands, rows: Query<Entity, Added<PartyRowTarget>>) {
    for row in &rows {
        commands.entity(row).with_children(|row| {
            row.spawn((
                TreasureRollCell,
                Node {
                    position_type: PositionType::Absolute,
                    right: Val::Percent(100.0),
                    top: Val::Px(0.0),
                    margin: UiRect::right(Val::Rem(0.75)),
                    ..default()
                },
                Text::new(""),
                style::text_font(style::text_size::NAME.pt()),
                TextColor(Color::WHITE),
                TextShadow::default(),
                TextLayout::no_wrap(),
                Visibility::Hidden,
            ));
        });
    }
}

fn update_roll_cells(
    mode: Res<InputMode>,
    state: Res<SceneState>,
    rows: Query<&PartyRowTarget>,
    mut cells: Query<(&ChildOf, &mut Text, &mut Visibility), With<TreasureRollCell>>,
) {
    let snap = &state.snapshot;
    let slot = highlighted_slot(&mode, snap)
        .and_then(|slot| snap.treasure_pool.iter().find(|s| s.slot == slot));
    for (parent, mut text, mut visibility) in &mut cells {
        let value = slot
            .zip(rows.get(parent.parent()).ok())
            .map(|(slot, row)| roll_text(slot, snap, row.0));
        let want = if value.is_some() {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        visibility.set_if_neq(want);
        if let Some(value) = value {
            if text.0 != value {
                text.0 = value;
            }
        }
    }
}

/// The pool slot under the Treasure Pool cursor, or the slot whose Cast Lot /
/// Pass submenu is open. `None` when the window is closed.
fn highlighted_slot(mode: &InputMode, snap: &SceneSnapshot) -> Option<u8> {
    let InputMode::Menu(stack) = mode else {
        return None;
    };
    if let Some(MenuKind::TreasureAction { slot, .. }) = stack.current().map(|l| l.kind) {
        return Some(slot);
    }
    let level = item_list_level(stack).filter(|l| l.kind == MenuKind::TreasurePool)?;
    match treasure_pool_rows(snap).get(level.cursor)?.action {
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
        Some(d) => d.lot.map_or_else(|| PASSED.to_string(), |lot| lot.to_string()),
        None => NO_DECISION.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_snapshot::{PartyMember, TreasureDecision};

    fn snapshot() -> SceneSnapshot {
        let mut snap = SceneSnapshot {
            self_char_id: Some(1),
            char_name: Some("Self".into()),
            ..Default::default()
        };
        snap.party.push(PartyMember {
            id: 2,
            act_index: 0,
            name: Some("Ally".into()),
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
            in_mog_house: false,
        });
        snap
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
}
