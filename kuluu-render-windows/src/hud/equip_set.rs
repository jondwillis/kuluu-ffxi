//! Equipment sets of Macros > Edit Equip. Set.
//!
//! The reference keeps 200 sets of 16 slots per character on the client.
//! Each slot keeps the worn piece, removes it, or names one item instance
//! by its bag and index. This module owns the typed sets, the apply plan
//! that turns a set into equip requests, and the editor view
//! ([`view::EquipSetViewPlugin`]). The input owner lives in the client.

mod view;

use std::collections::BTreeSet;
use std::time::Duration;

use bevy::prelude::*;

pub use view::{EquipSetViewPlugin, PIECE_ROWS};

use kuluu_render_ui::input_mode::{InputMode, MenuKind};

use super::equipment_screen::{EquipmentItemOrder, EQUIP_GRID};
use super::list_view::ListViewport;
pub use kuluu_render_ui::menu_nav::EquipSetAsk;
pub use kuluu_snapshot::EquipSetPiece as SetPiece;

/// Pages of 20 sets, as the set list turns them.
pub const SET_COUNT: usize = super::macro_menu::SET_PAGES as usize * super::macro_menu::PAGE_ROWS;
pub const SLOT_COUNT: usize = kuluu_snapshot::EQUIP_SET_SLOTS;
/// A name is at most 15 bytes (docs/charts/ui-menus-equipment-set-editor.md).
/// One reference trial stopped at ten characters; the reason is unverified.
pub const NAME_MAX: usize = 15;
/// The reference ignored an Equip that came within this long of the last one
/// (docs/charts/ui-menus-equipment-set-editor.md).
pub const EQUIP_HOLD: Duration = Duration::from_millis(900);

/// The editor ignored a piece chosen this soon after the last one
/// (docs/charts/ui-menus-equipment-set-editor.md, "Choosing a piece").
pub const CHOICE_HOLD: Duration = Duration::from_millis(700);
/// The client refuses a second check request this soon after the last one.
pub const CHECK_INTERVAL: Duration = Duration::from_secs(1);

/// A piece the server must check before the set takes it. `pieces` is the set
/// without the chosen piece.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PieceCheck {
    pub slot: u8,
    pub piece: SetPiece,
    pub pieces: [SetPiece; SLOT_COUNT],
}

/// What a piece choice did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PieceChoice {
    /// The set changed at once.
    Stored,
    /// The server must check the piece first.
    Check(PieceCheck),
    /// The choice came too early. The reference plays its error sound.
    Refused,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EquipSet {
    pub name: String,
    /// In equipment index order: Main, Sub, Range, Ammo, Head, Body, ...
    pub pieces: [SetPiece; SLOT_COUNT],
}

impl EquipSet {
    /// The empty set the reference lists for a zero-based set number.
    pub fn blank(set: usize) -> Self {
        Self {
            name: default_name(set),
            pieces: [SetPiece::Keep; SLOT_COUNT],
        }
    }

    /// A set whose every slot keeps the worn piece changes nothing.
    pub fn is_empty(&self) -> bool {
        self.pieces.iter().all(|p| *p == SetPiece::Keep)
    }

    /// Use Current: the worn instances, and Remove for each empty slot
    /// (the reference then drew a red X on every slot with nothing worn).
    pub fn from_worn(name: String, snapshot: &kuluu_snapshot::SceneSnapshot) -> Self {
        let mut pieces = [SetPiece::Remove; SLOT_COUNT];
        for (slot, piece) in pieces.iter_mut().enumerate() {
            if let (Some(item_no), Some(reference)) =
                (snapshot.equipped[slot], snapshot.equipped_refs[slot])
            {
                *piece = SetPiece::Item {
                    item_no,
                    container: reference.container,
                    index: reference.container_index,
                };
            }
        }
        Self { name, pieces }
    }
}

pub fn default_name(set: usize) -> String {
    format!("Set{:03}", set + 1)
}

/// What the open Edit window last listed. Closing the window resets it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EditList {
    /// The storage container both lists show; 0 is Inventory.
    pub container: u8,
    /// A slot list was opened, so the list beside the grid takes its order.
    pub sorted: bool,
    /// The row the list stood on when the grid took the keys, counted from the Storage Options
    /// row. The piece-first order starts there.
    pub list_row: usize,
    /// The piece-first order, or `None` while a slot is chosen first. The window key switches it
    /// (docs/charts/ui-menus-equipment-set-editor.md, The two orders).
    pub piece_first: Option<PieceFirst>,
}

/// The piece-first order: the list beside the grid takes the keys until a piece is chosen, and
/// the grid takes them until that piece has a slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PieceFirst {
    /// The list's row, counted from the Storage Options row.
    pub cursor: usize,
    /// The chosen piece that waits for its slot.
    pub waiting: Option<SetPiece>,
}

impl EditList {
    /// The cursor of the list beside the grid while that list takes the keys.
    pub fn list_cursor(&self) -> Option<usize> {
        self.piece_first
            .filter(|order| order.waiting.is_none())
            .map(|order| order.cursor)
    }
}

/// The slots that the grid cursor may stand on while `piece` waits for one, in the grid's
/// reading order. An instance that `set` holds has only its own slot. `None` means every slot.
pub fn waiting_slots(set: &EquipSet, piece: SetPiece) -> Option<Vec<u8>> {
    let SetPiece::Item { item_no, .. } = piece else {
        return None;
    };
    if let Some(held) = set.pieces.iter().position(|p| *p == piece) {
        return Some(vec![held as u8]);
    }
    let info = ffxi_vocab::equip_info::lookup(item_no)?;
    Some(
        EQUIP_GRID
            .iter()
            .flatten()
            .map(|slot| *slot as u8)
            .filter(|&slot| ffxi_vocab::equip_info::fits_slot(&info, slot))
            .collect(),
    )
}

/// The character's sets, the copied set, the inline name edit and the Edit
/// window's list.
#[derive(Resource, Debug, Clone)]
pub struct EquipmentSets {
    /// The character the sets belong to. A new character id reloads them.
    pub char_id: Option<u32>,
    sets: Vec<EquipSet>,
    /// Copy keeps a set here until Paste; it is not saved.
    pub clipboard: Option<EquipSet>,
    /// The set row being renamed and its text.
    pub naming: Option<(u8, String)>,
    /// Pages of 20 sets changed since the last save.
    pub dirty_pages: BTreeSet<u8>,
    /// Pages read from or written to the page files.
    pub stored_pages: BTreeSet<u8>,
    /// Real time of the last admitted Equip.
    pub last_equip: Option<Duration>,
    /// Real time of the last piece choice the editor took up.
    last_choice: Option<Duration>,
    /// Real time of the last check request.
    last_check: Option<Duration>,
    pub editor: EditList,
    /// The open slot list's first drawn entry; entry 0 is [`STORAGE_ROW`].
    pub piece_view: ListViewport,
}

impl Default for EquipmentSets {
    fn default() -> Self {
        Self {
            char_id: None,
            sets: (0..SET_COUNT).map(EquipSet::blank).collect(),
            clipboard: None,
            naming: None,
            dirty_pages: BTreeSet::new(),
            stored_pages: BTreeSet::new(),
            last_equip: None,
            last_choice: None,
            last_check: None,
            editor: EditList::default(),
            piece_view: ListViewport::default(),
        }
    }
}

impl EquipmentSets {
    pub fn for_char(char_id: u32) -> Self {
        Self {
            char_id: Some(char_id),
            ..Default::default()
        }
    }

    pub fn get(&self, set: u8) -> Option<&EquipSet> {
        self.sets.get(usize::from(set))
    }

    /// Replaces a set and marks its page for saving.
    pub fn store(&mut self, set: u8, value: EquipSet) {
        if let Some(slot) = self.sets.get_mut(usize::from(set)) {
            *slot = value;
            self.dirty_pages
                .insert((usize::from(set) / super::macro_menu::PAGE_ROWS) as u8);
        }
    }

    /// Loads a set without marking it changed.
    pub fn load(&mut self, set: usize, value: EquipSet) {
        if let Some(slot) = self.sets.get_mut(set) {
            *slot = value;
        }
    }

    pub fn set_piece(&mut self, set: u8, slot: usize, piece: SetPiece) {
        if let Some(mut value) = self.get(set).cloned() {
            if let Some(p) = value.pieces.get_mut(slot) {
                *p = piece;
                self.store(set, value);
            }
        }
    }

    /// Chooses `piece` for a slot in the open editor at real time `now`. Keep
    /// and Remove change the set at once. An item does not: the returned check
    /// goes to the server, and [`Self::take_checked`] stores the answer. The
    /// instance the slot already holds turns the slot back to Keep, and an
    /// instance that another slot holds leaves that slot first. Without a
    /// clock no choice is held off. A choice inside the hold-off or the check interval is refused.
    pub fn choose_piece(
        &mut self,
        set: u8,
        slot: usize,
        piece: SetPiece,
        now: Option<Duration>,
    ) -> PieceChoice {
        if within(self.last_choice, now, CHOICE_HOLD) {
            return PieceChoice::Refused;
        }
        self.last_choice = now.or(self.last_choice);
        let (Some(pieces), Ok(equip_slot)) = (self.get(set).map(|s| s.pieces), u8::try_from(slot))
        else {
            return PieceChoice::Refused;
        };
        if !matches!(piece, SetPiece::Item { .. }) {
            self.set_piece(set, slot, piece);
            return PieceChoice::Stored;
        }
        if pieces.get(slot) == Some(&piece) {
            self.set_piece(set, slot, SetPiece::Keep);
            return PieceChoice::Stored;
        }
        if let Some(other) = pieces.iter().position(|held| *held == piece) {
            self.set_piece(set, other, SetPiece::Keep);
        }
        if within(self.last_check, now, CHECK_INTERVAL) {
            return PieceChoice::Refused;
        }
        self.last_check = now.or(self.last_check);
        PieceChoice::Check(PieceCheck {
            slot: equip_slot,
            piece,
            pieces: self.get(set).map_or(pieces, |s| s.pieces),
        })
    }

    /// The server's answer to a check replaces every piece of the set.
    pub fn take_checked(&mut self, set: u8, pieces: [SetPiece; SLOT_COUNT]) {
        if let Some(mut value) = self.get(set).cloned() {
            value.pieces = pieces;
            self.store(set, value);
        }
    }

    /// Delete restores the numbered empty set.
    pub fn delete(&mut self, set: u8) {
        self.store(set, EquipSet::blank(usize::from(set)));
    }

    pub fn rename(&mut self, set: u8, name: String) {
        if let Some(mut value) = self.get(set).cloned() {
            value.name = name;
            self.store(set, value);
        }
    }

    /// Paste copies the name and the pieces.
    pub fn paste(&mut self, set: u8) -> bool {
        let Some(copied) = self.clipboard.clone() else {
            return false;
        };
        self.store(set, copied);
        true
    }

    /// Whether `/equipset` can read the set: its page has a page file, or holds
    /// edits the open set list has not written yet.
    pub fn page_stored(&self, set: u8) -> bool {
        let page = (usize::from(set) / super::macro_menu::PAGE_ROWS) as u8;
        self.stored_pages.contains(&page) || self.dirty_pages.contains(&page)
    }

    /// Admits an Equip at real time `now` and starts the hold-off. A refused
    /// one leaves the hold-off where it was. Without a clock all are admitted.
    pub fn admit_equip(&mut self, now: Option<Duration>) -> bool {
        if within(self.last_equip, now, EQUIP_HOLD) {
            return false;
        }
        self.last_equip = now.or(self.last_equip);
        true
    }

    /// The set list row: the stored name, or the name being typed with a caret.
    pub fn row_label(&self, set: usize) -> String {
        match &self.naming {
            Some((naming, text)) if usize::from(*naming) == set => format!("{text}_"),
            _ => self
                .sets
                .get(set)
                .map(|s| s.name.clone())
                .unwrap_or_else(|| default_name(set)),
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = &EquipSet> {
        self.sets.iter()
    }
}

/// Whether `now` is `hold` or less after `last`. False without a clock.
fn within(last: Option<Duration>, now: Option<Duration>, hold: Duration) -> bool {
    last.zip(now)
        .is_some_and(|(last, now)| now.saturating_sub(last) <= hold)
}

/// One equip request of an applied set: the instance to wear in a slot, or
/// index 0 of bag 0 to empty it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EquipEntry {
    pub equip_slot: u8,
    pub container: u8,
    pub index: u8,
}

/// The requests that apply a set, and the items it could not find.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ApplyPlan {
    pub entries: Vec<EquipEntry>,
    pub missing: Vec<u16>,
}

/// Turns a set into the entries of its equip request. An item is looked up at
/// its saved bag and index first, then by id in the equipment bags; a missing
/// item leaves the slot as worn. Only Keep is omitted: a worn instance and an
/// already empty Remove slot are still listed
/// (docs/equipment-set-file-static-research-implement-ad37-w49-r-20261216.md).
pub fn apply_plan(set: &EquipSet, snapshot: &kuluu_snapshot::SceneSnapshot) -> ApplyPlan {
    let mut plan = ApplyPlan::default();
    let mut taken: Vec<(u8, u8)> = Vec::new();
    for (slot, piece) in set.pieces.iter().enumerate() {
        match *piece {
            SetPiece::Keep => {}
            SetPiece::Remove => plan.entries.push(EquipEntry {
                equip_slot: slot as u8,
                container: 0,
                index: 0,
            }),
            SetPiece::Item {
                item_no,
                container,
                index,
            } => {
                let holds = |c: u8, i: u8| {
                    snapshot.container(c).is_some_and(|bag| {
                        bag.items
                            .iter()
                            .any(|it| it.index == i && it.item_no == item_no)
                    })
                };
                let found = if holds(container, index) && !taken.contains(&(container, index)) {
                    Some((container, index))
                } else {
                    super::menu::EQUIPMENT_STORAGE_IDS.iter().find_map(|&c| {
                        snapshot.container(c).and_then(|bag| {
                            bag.items
                                .iter()
                                .find(|it| it.item_no == item_no && !taken.contains(&(c, it.index)))
                                .map(|it| (c, it.index))
                        })
                    })
                };
                let Some((c, i)) = found else {
                    plan.missing.push(item_no);
                    continue;
                };
                taken.push((c, i));
                plan.entries.push(EquipEntry {
                    equip_slot: slot as u8,
                    container: c,
                    index: i,
                });
            }
        }
    }
    plan
}

/// The piece list's header row, above the pieces. The reference opened the
/// list with its cursor on it. Enter on it opens the [`STORAGE_CHOICES`] list.
pub const STORAGE_ROW: &str = "Storage Options";

/// The containers behind [`STORAGE_ROW`], in the order the reference listed
/// them
/// (docs/equip-set-and-macro-list-observation-implement-084c-w260-20261225.json).
/// Whether it leaves out a container the character lacks is unobserved, apart
/// from a Mog Sack of size 0, which it listed.
pub const STORAGE_CHOICES: [u8; 16] = {
    use ffxi_proto::map::container::*;
    [
        LOC_INVENTORY,
        LOC_MOGSAFE,
        LOC_MOGSAFE2,
        LOC_STORAGE,
        LOC_MOGLOCKER,
        LOC_MOGSATCHEL,
        LOC_MOGSACK,
        LOC_MOGCASE,
        LOC_WARDROBE,
        LOC_WARDROBE2,
        LOC_WARDROBE3,
        LOC_WARDROBE4,
        LOC_WARDROBE5,
        LOC_WARDROBE6,
        LOC_WARDROBE7,
        LOC_WARDROBE8,
    ]
};

/// The index in [`piece_rows`] of the list cursor's row. Cursor 0 is
/// [`STORAGE_ROW`], which names no piece.
pub fn piece_row_index(cursor: usize) -> Option<usize> {
    cursor.checked_sub(1)
}

/// The first two rows of a slot's piece list.
pub const REMOVE_ROW: &str = "Remove piece.";
pub const KEEP_ROW: &str = "Keep same piece.";

/// One row of a slot's piece list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PieceRow {
    pub label: String,
    pub piece: SetPiece,
    /// Drawn green: the instance is worn now.
    pub worn: bool,
}

/// Remove, Keep, then every item of `container` whose slot mask has `slot`.
/// The reference applied no job, level or race filter and kept an item already
/// chosen for a set slot
/// (docs/ui-check-components-delivery-equipset-implement-084c-w222-20261224.json).
/// Items run by DAT sort value, then id, as in the Equipment window. That is
/// inferred: it gives the order of every list one fixture recorded.
pub fn piece_rows(
    snapshot: &kuluu_snapshot::SceneSnapshot,
    slot: u8,
    container: u8,
    order: &EquipmentItemOrder,
) -> Vec<PieceRow> {
    let mut items = held_pieces(snapshot, container, order, |info| {
        ffxi_vocab::equip_info::fits_slot(info, slot)
    });
    sort_as_slot_list(&mut items, order);
    under_actions(items)
}

/// The list beside the slot grid: Remove, Keep, then every item of the listed
/// container that fits any slot, whatever slot the grid cursor is on. A fresh
/// Edit window ran them in bag slot order, worn ones in place, and after a
/// slot list in that list's order
/// (docs/equip-set-and-macro-list-observation-implement-084c-w260-20261225.json).
pub fn grid_rows(
    snapshot: &kuluu_snapshot::SceneSnapshot,
    listed: EditList,
    order: &EquipmentItemOrder,
) -> Vec<PieceRow> {
    let mut items = held_pieces(snapshot, listed.container, order, |info| {
        (0..SLOT_COUNT as u8).any(|slot| ffxi_vocab::equip_info::fits_slot(info, slot))
    });
    if listed.sorted {
        sort_as_slot_list(&mut items, order);
    }
    under_actions(items)
}

fn sort_as_slot_list(items: &mut [PieceRow], order: &EquipmentItemOrder) {
    items.sort_by_key(|row| match row.piece {
        SetPiece::Item { item_no, .. } => order.key(item_no),
        SetPiece::Keep | SetPiece::Remove => (0, 0),
    });
}

/// The named items of `container` that `listed` takes, in bag slot order.
fn held_pieces(
    snapshot: &kuluu_snapshot::SceneSnapshot,
    container: u8,
    order: &EquipmentItemOrder,
    listed: impl Fn(&ffxi_vocab::equip_info::EquipInfo) -> bool,
) -> Vec<PieceRow> {
    let mut held: Vec<_> = snapshot
        .container(container)
        .map(|bag| bag.items.iter().collect())
        .unwrap_or_default();
    held.sort_by_key(|item| item.index);
    let mut items: Vec<PieceRow> = Vec::new();
    for item in held {
        if !ffxi_vocab::equip_info::lookup(item.item_no).is_some_and(|info| listed(&info)) {
            continue;
        }
        let Some(label) = order
            .name(item.item_no)
            .or_else(|| ffxi_vocab::item_names::lookup(item.item_no))
        else {
            continue;
        };
        let worn = snapshot
            .equipped_refs
            .iter()
            .flatten()
            .any(|r| r.container == container && r.container_index == item.index);
        items.push(PieceRow {
            label: label.to_owned(),
            piece: SetPiece::Item {
                item_no: item.item_no,
                container,
                index: item.index,
            },
            worn,
        });
    }
    items
}

fn under_actions(mut items: Vec<PieceRow>) -> Vec<PieceRow> {
    let action = |label: &str, piece| PieceRow {
        label: label.into(),
        piece,
        worn: false,
    };
    let mut rows = vec![
        action(REMOVE_ROW, SetPiece::Remove),
        action(KEEP_ROW, SetPiece::Keep),
    ];
    rows.append(&mut items);
    rows
}

/// The question on top and its cursor (0 Yes, 1 No).
pub fn confirm_on_top(mode: &InputMode) -> Option<(u8, EquipSetAsk, usize)> {
    let InputMode::Menu(stack) = mode else {
        return None;
    };
    let level = stack.current()?;
    match level.kind {
        MenuKind::EquipSetConfirm { set, ask } => Some((set, ask, level.cursor.min(1))),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_snapshot::{ContainerView, EquippedRef, InventoryItem, SceneSnapshot};

    fn item(container: u8, index: u8, item_no: u16) -> InventoryItem {
        serde_json::from_value(serde_json::json!({
            "container": container, "index": index, "item_no": item_no, "quantity": 1
        }))
        .unwrap()
    }

    const DAGGER: SetPiece = SetPiece::Item {
        item_no: 16448,
        container: 0,
        index: 1,
    };

    fn at(ms: u64) -> Option<Duration> {
        Some(Duration::from_millis(ms))
    }

    #[track_caller]
    fn asked(choice: PieceChoice) -> PieceCheck {
        match choice {
            PieceChoice::Check(check) => check,
            other => panic!("no check: {other:?}"),
        }
    }

    #[test]
    fn an_item_choice_asks_and_leaves_the_slot() {
        let mut sets = EquipmentSets::default();
        sets.set_piece(4, 1, SetPiece::Remove);
        let check = asked(sets.choose_piece(4, 0, DAGGER, at(5000)));
        assert_eq!((check.slot, check.piece), (0, DAGGER));
        assert_eq!(check.pieces, sets.get(4).unwrap().pieces);
        assert_eq!(check.pieces[0], SetPiece::Keep);
        assert_eq!(check.pieces[1], SetPiece::Remove);
    }

    #[test]
    fn the_instance_in_its_own_slot_goes_back_to_keep() {
        let mut sets = EquipmentSets::default();
        sets.set_piece(0, 0, DAGGER);
        let choice = sets.choose_piece(0, 0, DAGGER, at(5000));
        assert_eq!(choice, PieceChoice::Stored);
        assert_eq!(sets.get(0).unwrap().pieces[0], SetPiece::Keep);
    }

    #[test]
    fn an_instance_leaves_its_other_slot_before_the_check() {
        let mut sets = EquipmentSets::default();
        sets.set_piece(0, 1, DAGGER);
        let check = asked(sets.choose_piece(0, 0, DAGGER, at(5000)));
        assert_eq!(check.pieces, [SetPiece::Keep; SLOT_COUNT]);
        assert_eq!(sets.get(0).unwrap().pieces[1], SetPiece::Keep);
    }

    #[test]
    fn choices_are_held_off_and_checks_wait_longer() {
        let mut sets = EquipmentSets::default();
        asked(sets.choose_piece(0, 0, DAGGER, at(5000)));
        let held = sets.choose_piece(0, 2, SetPiece::Remove, at(5700));
        assert_eq!(held, PieceChoice::Refused);
        assert_eq!(sets.get(0).unwrap().pieces[2], SetPiece::Keep, "held off");
        let early = sets.choose_piece(0, 0, DAGGER, at(5701));
        assert_eq!(early, PieceChoice::Refused, "asked under 1 s ago");
        sets.choose_piece(0, 2, SetPiece::Remove, at(6402));
        assert_eq!(sets.get(0).unwrap().pieces[2], SetPiece::Remove);
        asked(sets.choose_piece(0, 0, DAGGER, at(7103)));
    }

    #[test]
    fn a_waiting_piece_has_its_own_slot_or_every_fitting_one() {
        let mut set = EquipSet::blank(0);
        assert_eq!(waiting_slots(&set, SetPiece::Remove), None);
        assert_eq!(waiting_slots(&set, SetPiece::Keep), None);
        assert_eq!(waiting_slots(&set, DAGGER), Some(vec![0, 1]));
        set.pieces[1] = DAGGER;
        assert_eq!(waiting_slots(&set, DAGGER), Some(vec![1]));
    }

    #[test]
    fn a_slot_lists_every_fitting_item_by_sort_value_with_dat_names() {
        // Held out of order: a bronze dagger, two brass daggers, brass
        // knuckles and a body piece, which the main slot does not list.
        let mut snap = snapshot_with(vec![
            item(0, 1, 16448),
            item(0, 2, 16449),
            item(0, 3, 16391),
            item(0, 4, 16449),
            item(0, 5, 12631),
        ]);
        snap.equipped_refs[0] = Some(EquippedRef {
            container: 0,
            container_index: 4,
        });
        let mut order = EquipmentItemOrder::default();
        order.insert(16391, 10091, "Brass Knuckles");
        order.insert(16449, 10191, "Brass Dagger");
        order.insert(16448, 10199, "Bronze Dagger");
        let rows = piece_rows(&snap, 0, 0, &order);
        let labels: Vec<&str> = rows.iter().map(|row| row.label.as_str()).collect();
        assert_eq!(
            labels,
            [
                REMOVE_ROW,
                KEEP_ROW,
                "Brass Knuckles",
                "Brass Dagger",
                "Brass Dagger",
                "Bronze Dagger",
            ]
        );
        let worn: Vec<bool> = rows.iter().map(|row| row.worn).collect();
        assert_eq!(worn, [false, false, false, false, true, false]);
    }

    /// The bag index and green mark of each item row.
    fn listed(rows: &[PieceRow]) -> Vec<(u8, bool)> {
        rows.iter()
            .filter_map(|row| match row.piece {
                SetPiece::Item { index, .. } => Some((index, row.worn)),
                SetPiece::Keep | SetPiece::Remove => None,
            })
            .collect()
    }

    #[test]
    fn the_grid_lists_bag_order_until_a_slot_list_was_opened() {
        // A bronze dagger, a body piece, brass knuckles and a worn brass
        // dagger. Item 4112 is a potion, which fits no slot.
        let mut snap = snapshot_with(vec![
            item(0, 4, 16449),
            item(0, 1, 16448),
            item(0, 5, 4112),
            item(0, 2, 12631),
            item(0, 3, 16391),
        ]);
        snap.equipped_refs[0] = Some(EquippedRef {
            container: 0,
            container_index: 4,
        });
        let mut order = EquipmentItemOrder::default();
        order.insert(16391, 10091, "Brass Knuckles");
        order.insert(16449, 10191, "Brass Dagger");
        order.insert(16448, 10199, "Bronze Dagger");
        order.insert(12631, 20000, "Hume Tunic");
        let fresh = grid_rows(&snap, EditList::default(), &order);
        assert_eq!(
            listed(&fresh),
            [(1, false), (2, false), (3, false), (4, true)],
            "the worn piece keeps its bag place"
        );
        assert_eq!(fresh[0].label, REMOVE_ROW);
        assert_eq!(fresh[1].label, KEEP_ROW);
        let sorted = EditList {
            sorted: true,
            ..Default::default()
        };
        assert_eq!(
            listed(&grid_rows(&snap, sorted, &order)),
            [(3, false), (4, true), (1, false), (2, false)]
        );
    }

    #[test]
    fn both_lists_show_one_container() {
        let wardrobe = ffxi_proto::map::container::LOC_WARDROBE;
        let mut snap = snapshot_with(vec![item(0, 1, 16448)]);
        snap.containers.push(ContainerView {
            id: wardrobe,
            items: vec![item(wardrobe, 2, 16449)],
            ..Default::default()
        });
        let order = EquipmentItemOrder::default();
        assert_eq!(listed(&piece_rows(&snap, 0, 0, &order)), [(1, false)]);
        assert_eq!(
            listed(&piece_rows(&snap, 0, wardrobe, &order)),
            [(2, false)]
        );
        let chosen = EditList {
            container: wardrobe,
            sorted: true,
            ..Default::default()
        };
        assert_eq!(listed(&grid_rows(&snap, chosen, &order)), [(2, false)]);
    }

    #[test]
    fn the_container_list_runs_inventory_safes_lockers_bags_wardrobes() {
        let names: Vec<&str> = STORAGE_CHOICES
            .iter()
            .filter_map(|&id| ffxi_proto::map::container::name(id))
            .collect();
        assert_eq!(
            names,
            [
                "Inventory",
                "Mog Safe",
                "Mog Safe 2",
                "Storage",
                "Mog Locker",
                "Mog Satchel",
                "Mog Sack",
                "Mog Case",
                "Mog Wardrobe",
                "Mog Wardrobe 2",
                "Mog Wardrobe 3",
                "Mog Wardrobe 4",
                "Mog Wardrobe 5",
                "Mog Wardrobe 6",
                "Mog Wardrobe 7",
                "Mog Wardrobe 8",
            ]
        );
    }

    fn snapshot_with(items: Vec<InventoryItem>) -> SceneSnapshot {
        let mut snap = SceneSnapshot::default();
        snap.containers.push(ContainerView {
            id: 0,
            items,
            ..Default::default()
        });
        snap
    }

    #[test]
    fn use_current_stores_worn_items_and_remove_elsewhere() {
        let mut snap = snapshot_with(vec![item(0, 3, 12631)]);
        snap.equipped[5] = Some(12631);
        snap.equipped_refs[5] = Some(EquippedRef {
            container: 0,
            container_index: 3,
        });
        let set = EquipSet::from_worn("Set001".into(), &snap);
        assert_eq!(
            set.pieces[5],
            SetPiece::Item {
                item_no: 12631,
                container: 0,
                index: 3
            }
        );
        assert!(set
            .pieces
            .iter()
            .enumerate()
            .all(|(slot, p)| slot == 5 || *p == SetPiece::Remove));
    }

    /// A moved item is found by id; a missing one leaves its slot as worn.
    #[test]
    fn apply_finds_moved_items_and_skips_missing_ones() {
        let mut snap = snapshot_with(vec![item(0, 9, 12754)]);
        snap.equipped[0] = Some(16465);
        let mut set = EquipSet::blank(0);
        set.pieces[0] = SetPiece::Remove;
        set.pieces[5] = SetPiece::Item {
            item_no: 12631,
            container: 0,
            index: 3,
        };
        set.pieces[6] = SetPiece::Item {
            item_no: 12754,
            container: 0,
            index: 4,
        };
        let plan = apply_plan(&set, &snap);
        assert_eq!(
            plan.entries,
            vec![
                EquipEntry {
                    equip_slot: 0,
                    container: 0,
                    index: 0
                },
                EquipEntry {
                    equip_slot: 6,
                    container: 0,
                    index: 9
                },
            ]
        );
        assert_eq!(plan.missing, vec![12631]);
        assert!(apply_plan(&EquipSet::blank(5), &snap).entries.is_empty());
    }

    #[test]
    fn apply_lists_every_slot_but_keep_even_when_nothing_changes() {
        let mut snap = snapshot_with(vec![item(0, 3, 12631)]);
        snap.equipped[5] = Some(12631);
        snap.equipped_refs[5] = Some(EquippedRef {
            container: 0,
            container_index: 3,
        });
        let entries = apply_plan(&EquipSet::from_worn("Set001".into(), &snap), &snap).entries;
        assert_eq!(entries.len(), SLOT_COUNT);
        assert_eq!(
            entries[5],
            EquipEntry {
                equip_slot: 5,
                container: 0,
                index: 3
            }
        );
        assert_eq!(
            entries[0],
            EquipEntry {
                equip_slot: 0,
                container: 0,
                index: 0
            }
        );
    }

    #[test]
    fn equip_is_refused_up_to_the_hold_off_and_a_refusal_keeps_the_stamp() {
        let mut sets = EquipmentSets::default();
        let start = Duration::from_secs(5);
        assert!(sets.admit_equip(Some(start)));
        assert!(!sets.admit_equip(Some(start + Duration::from_millis(500))));
        assert!(!sets.admit_equip(Some(start + EQUIP_HOLD)));
        assert!(sets.admit_equip(Some(start + EQUIP_HOLD + Duration::from_millis(1))));
        assert!(sets.admit_equip(None));
    }

    #[test]
    fn copy_paste_delete_and_rename_mark_the_page() {
        let mut sets = EquipmentSets::for_char(9);
        assert_eq!(sets.row_label(199), "Set200");
        let mut filled = EquipSet::blank(0);
        filled.pieces[3] = SetPiece::Remove;
        sets.store(0, filled.clone());
        sets.clipboard = sets.get(0).cloned();
        assert!(sets.paste(25));
        assert_eq!(sets.get(25), Some(&filled));
        assert_eq!(sets.dirty_pages, BTreeSet::from([0, 1]));
        assert!(sets.page_stored(25) && !sets.page_stored(40));
        sets.stored_pages.insert(2);
        assert!(sets.page_stored(40));
        sets.rename(25, "Set026Heal".into());
        sets.naming = Some((25, "Set026Hea".into()));
        assert_eq!(sets.row_label(25), "Set026Hea_");
        sets.naming = None;
        assert_eq!(sets.row_label(25), "Set026Heal");
        sets.delete(25);
        assert_eq!(sets.get(25), Some(&EquipSet::blank(25)));
    }
}
