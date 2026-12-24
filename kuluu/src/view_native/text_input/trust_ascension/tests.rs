use super::*;
use ffxi_dat::item_dat::CelestiteGate;
use ffxi_proto::trust_ascension::TYPES;
use kuluu_snapshot::CelestiteValues;

/// Indexes 1 to 6 are usable by every type, as on the measured install; 7 and
/// up carry no gate data.
fn catalogue() -> CelestiteCatalogue {
    CelestiteCatalogue(
        (0..=CELESTITE_COUNT)
            .map(|n| CelestiteInfo {
                name: format!("Celestite {n}"),
                description: String::new(),
                gate: Some(if (1..=6).contains(&n) {
                    CelestiteGate {
                        level: 99,
                        types: 0xfe,
                    }
                } else {
                    CelestiteGate { level: 0, types: 0 }
                }),
            })
            .collect(),
    )
}

/// The fixture `trust-ascension-celestite-0x08f`: indexes 1 to 6 owned, two
/// open tank slots holding 1 and 4.
fn table() -> CelestiteValues {
    let mut table = CelestiteValues::default();
    table.owned[0] = 0x7e;
    table.kind[0][..2].copy_from_slice(&[1, 1]);
    table.equipped[0][..2].copy_from_slice(&[1, 4]);
    table
}

struct Rig {
    table: Option<CelestiteValues>,
    catalogue: CelestiteCatalogue,
    editor: Editor,
}

impl Rig {
    fn new(editable: bool) -> Self {
        Self {
            table: Some(table()),
            catalogue: catalogue(),
            editor: Editor::new(0, editable),
        }
    }

    fn press(&mut self, input: EditorInput) -> Vec<EditorEffect> {
        let context = EditorContext {
            table: self.table.as_ref(),
            main_level: 99,
            catalogue: &self.catalogue,
        };
        self.editor.input(input, &context)
    }

    fn state(&self, index: u8) -> RowState {
        let context = EditorContext {
            table: self.table.as_ref(),
            main_level: 99,
            catalogue: &self.catalogue,
        };
        self.editor.row_state(&context, index)
    }
}

fn register(slots: &[u8]) -> EditorEffect {
    let mut all = [0; SLOTS];
    all[..slots.len()].copy_from_slice(slots);
    EditorEffect::Register {
        kind: 0,
        slots: all,
    }
}

use EditorEffect::{CancelSound, Close, ConfirmSound, ErrorSound, RefuseOutside};
use EditorInput::{Cancel, Confirm, Down, Left, NextType, PrevType, Right, SwitchWindow, Up};

/// The recorded pick: slot 1, Celestite (Defense), which moves out of slot 2.
#[test]
fn a_slot_then_a_pick_registers_and_moves_the_celestite() {
    let mut rig = Rig::new(true);
    assert_eq!(rig.press(Confirm), [ConfirmSound]);
    assert_eq!((rig.editor.focus, rig.editor.row), (Focus::List, 0));
    for _ in 0..3 {
        rig.press(Down);
    }
    assert_eq!(rig.press(Confirm), [register(&[4]), ConfirmSound]);
    assert_eq!(rig.editor.focus, Focus::Slots);
    assert_eq!(rig.editor.recorded, None);
}

#[test]
fn the_same_pick_clears_and_another_replaces() {
    let mut rig = Rig::new(true);
    rig.press(Confirm);
    assert_eq!(rig.press(Confirm), [register(&[0, 4]), ConfirmSound]);
    rig.press(Confirm);
    rig.press(Down);
    assert_eq!(rig.press(Confirm), [register(&[2, 4]), ConfirmSound]);
}

#[test]
fn a_pick_then_a_slot_registers_and_returns_to_the_list() {
    let mut rig = Rig::new(true);
    assert_eq!(rig.press(SwitchWindow), [EditorEffect::SwitchSound]);
    rig.press(Down);
    assert_eq!(rig.press(Confirm), [ConfirmSound]);
    assert_eq!(rig.editor.focus, Focus::Slots);
    assert_eq!(rig.state(2), RowState::Pending);
    assert_eq!(rig.press(SwitchWindow), []);
    assert_eq!(rig.press(Confirm), [register(&[2, 4]), ConfirmSound]);
    assert_eq!((rig.editor.focus, rig.editor.pending), (Focus::List, None));
}

#[test]
fn the_slot_cursor_stops_at_the_open_slots() {
    let mut rig = Rig::new(true);
    assert_eq!(rig.press(Up), []);
    rig.press(Down);
    assert_eq!(rig.press(Down), []);
    assert_eq!(rig.editor.slot, 1);
    rig.press(NextType);
    assert_eq!(rig.editor.slot, 0);
}

#[test]
fn an_open_empty_slot_starts_the_list_at_its_first_row() {
    let mut rig = Rig::new(true);
    rig.table.as_mut().unwrap().equipped[0][1] = 0;
    rig.press(SwitchWindow);
    rig.press(Down);
    rig.press(SwitchWindow);
    rig.press(Down);
    rig.press(Confirm);
    assert_eq!((rig.editor.focus, rig.editor.row), (Focus::List, 0));
}

#[test]
fn the_list_stops_at_its_ends_and_pages_by_a_window() {
    let mut rig = Rig::new(true);
    rig.table.as_mut().unwrap().owned[..2].copy_from_slice(&[0xfe, 0x1f]);
    rig.press(SwitchWindow);
    assert_eq!(rig.press(Up), []);
    rig.press(Right);
    assert_eq!((rig.editor.top, rig.editor.row), (1, 1));
    assert_eq!(rig.press(Right), []);
    rig.press(Left);
    assert_eq!((rig.editor.top, rig.editor.row), (0, 0));
    for _ in 0..20 {
        rig.press(Down);
    }
    assert_eq!(rig.editor.row, 11);
}

#[test]
fn outside_the_mog_house_the_pick_is_refused_and_nothing_is_sent() {
    let mut rig = Rig::new(false);
    assert_eq!(rig.press(Confirm), [ConfirmSound]);
    assert_eq!(rig.press(Confirm), [RefuseOutside, ErrorSound]);
    assert_eq!(rig.state(1), RowState::Equipped);
    assert_eq!(rig.state(2), RowState::Usable);
}

#[test]
fn cancel_clears_the_waiting_pick_and_then_closes() {
    let mut rig = Rig::new(true);
    rig.press(Confirm);
    assert_eq!(rig.press(Cancel), [CancelSound]);
    assert_eq!(
        (rig.editor.focus, rig.editor.recorded),
        (Focus::Slots, None)
    );
    assert_eq!(rig.press(Cancel), [Close]);

    let mut rig = Rig::new(true);
    rig.press(SwitchWindow);
    rig.press(Confirm);
    assert_eq!(rig.press(Cancel), [CancelSound]);
    assert_eq!((rig.editor.focus, rig.editor.pending), (Focus::List, None));
    assert_eq!(rig.press(Cancel), [Close]);
}

#[test]
fn the_type_keys_wrap_from_the_slots_only() {
    let mut rig = Rig::new(true);
    rig.press(PrevType);
    assert_eq!(rig.editor.kind, TYPES - 1);
    rig.press(NextType);
    assert_eq!(rig.editor.kind, 0);
    assert_eq!(rig.press(Right), []);
    rig.press(NextType);
    assert_eq!(rig.editor.kind, 1);
    rig.press(SwitchWindow);
    assert_eq!(rig.press(NextType), []);
    assert_eq!(rig.editor.kind, 1);
}

#[test]
fn only_ctrl_alt_turns_the_arrows_into_type_keys() {
    let mut held = ButtonInput::<KeyCode>::default();
    held.press(KeyCode::ControlLeft);
    assert_eq!(chorded(Left, Some(&held)), Left);
    held.press(KeyCode::AltLeft);
    assert_eq!(chorded(Left, Some(&held)), PrevType);
    assert_eq!(chorded(Right, Some(&held)), NextType);
    assert_eq!(chorded(Up, Some(&held)), Up);
}

#[test]
fn a_row_is_usable_only_when_its_gate_admits_the_type() {
    let mut rig = Rig::new(true);
    rig.table.as_mut().unwrap().owned[..2].copy_from_slice(&[0xfe, 0x1f]);
    assert_eq!(rig.state(1), RowState::Equipped);
    assert_eq!(rig.state(2), RowState::Usable);
    assert_eq!(rig.state(7), RowState::Unusable);
    rig.press(Confirm);
    for _ in 0..6 {
        rig.press(Down);
    }
    assert_eq!(rig.press(Confirm), [ErrorSound]);
}

#[test]
fn without_a_table_every_slot_is_locked_and_the_list_is_empty() {
    let mut rig = Rig::new(true);
    rig.table = None;
    assert_eq!(rig.press(Down), []);
    assert_eq!(rig.press(Confirm), [ErrorSound]);
    rig.press(SwitchWindow);
    assert_eq!(rig.press(Confirm), []);
}

#[test]
fn the_case_enables_the_types_and_row_1_also_needs_its_owner() {
    let enabled = |key_items: Vec<u16>, points_owner: bool| -> Vec<bool> {
        let snap = SceneSnapshot {
            key_items,
            ..Default::default()
        };
        trust_page(&snap, None, points_owner)
            .rows
            .iter()
            .map(|row| row.enabled)
            .collect()
    };
    let both = vec![CIPHER_BRACELET_KEY_ITEM, CELESTITE_CASE_KEY_ITEM];
    assert_eq!(enabled(both.clone(), true), [true; 7]);
    assert_eq!(
        enabled(both, false),
        [false, true, true, true, true, true, true]
    );
    assert_eq!(
        enabled(vec![CIPHER_BRACELET_KEY_ITEM], true),
        [true, false, false, false, false, false, false]
    );
}

#[test]
fn a_kind_above_the_top_badge_level_draws_no_badge() {
    let mut table = table();
    table.kind[0][..3].copy_from_slice(&[TOP_BADGE_LEVEL, TOP_BADGE_LEVEL + 1, 31]);
    let catalogue = catalogue();
    let context = EditorContext {
        table: Some(&table),
        main_level: 99,
        catalogue: &catalogue,
    };
    let view = view_for(&Editor::new(0, true), &context);
    let badges: Vec<Option<u8>> = view.slots[..3].iter().map(|slot| slot.level).collect();
    assert_eq!(badges, [Some(TOP_BADGE_LEVEL), None, None]);
    assert_eq!(view.slots[1].name, "Celestite 4", "the slot stays open");
    assert_eq!(view.slot_cursor, Some(0));
}
