//! The Equip row of a placed mannequin: the slot grid, the items of one slot
//! and the Unequip All question
//! (docs/mog-house-mannequin-dress-paired-implement-1462-w84-20261223.json).
//!
//! The mannequin wears items of the character's Storage. The reference listed
//! every Storage item that some mannequin slot takes beside the grid, and the
//! items of one slot after Enter on that slot. It drew an item that another
//! mannequin wears, or that this race cannot wear, dim. Enter on the worn item
//! takes it off. A cell that is no mannequin slot refuses the confirm, and so
//! does Unequip All while nothing is worn. In the item-first order the list
//! comes first and the slot after it
//! (docs/charts/mog-house-mannequin-equip.md).
//!
//! The worn marks and the item card show the server's item state, never the
//! request just sent: a request the server ignores leaves them unchanged
//! (docs/mog-house-mannequin-rapid-change-paired-implement-d433-w211-20261227.json).

use kuluu_snapshot::{
    MannequinFrame, MannequinRow, MannequinRowState, MogHouseMenuLevel, MANNEQUIN_CELLS as CELLS,
    MANNEQUIN_UNEQUIP_ALL as UNEQUIP_ALL_CHOICE,
};

use super::{mog_level, Action, Advance, LocalMenuSession, Menu, CONFIRM_NO_ROW, CONFIRM_YES_ROW};
use crate::delivery_box::item_name;
use crate::furnishing::{DressKind, MannequinDress, MANNEQUIN_SLOTS};
use crate::state::{DialogGrid, DialogGridCell, DialogState};

pub const UNEQUIP_ALL_ROW: &str = "Unequip All";

const GRID_COLUMNS: u8 = 4;

/// The mannequin being dressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Doll {
    pub container: u8,
    pub slot: u8,
    pub item: u16,
    pub race: u8,
}

#[derive(Debug, Clone, Copy)]
pub(super) enum MannequinAction {
    /// The Equip row.
    Open(Doll),
    /// A grid cell of a slot the mannequin has: its item list.
    OpenSlot {
        doll: Doll,
        cell: u8,
    },
    /// An item of the list that the mannequin can wear.
    PickItem {
        doll: Doll,
        cell: u8,
        storage_slot: u8,
    },
    /// An item of the item-first list: it waits for its slot.
    HoldItem {
        doll: Doll,
        storage_slot: u8,
    },
    /// A grid cell while the item in `storage_slot` waits.
    PlaceItem {
        doll: Doll,
        cell: u8,
        storage_slot: u8,
    },
    AskUnequipAll(Doll),
    /// Yes to Unequip All.
    UnequipAll(Doll),
    /// No to Unequip All.
    BackToGrid(Doll),
}

fn cell_slot(cell: u8) -> Option<u8> {
    CELLS.get(usize::from(cell)).and_then(|&(_, slot)| slot)
}

impl LocalMenuSession {
    pub(super) fn mannequin(&mut self, action: MannequinAction) -> Advance {
        match action {
            MannequinAction::Open(doll) => {
                self.mannequin_row = 0;
                let mut menu = self.equip_menu(doll);
                menu.view.default_choice = Some(0);
                Advance::Frame(self.push(menu))
            }
            MannequinAction::OpenSlot { doll, cell } => {
                let menu = self.pick_menu(doll, cell);
                if menu.rows.is_empty() {
                    return self.redraw();
                }
                // Escape returns to the grid on this cell.
                if let Some(grid) = self.levels.last_mut() {
                    grid.view.default_choice = Some(u32::from(cell));
                }
                Advance::Frame(self.push(menu))
            }
            MannequinAction::PickItem {
                doll,
                cell,
                storage_slot,
            } => {
                let Some(equip_slot) = cell_slot(cell) else {
                    return self.redraw();
                };
                self.levels.pop();
                let dress = self.change(doll, equip_slot, storage_slot);
                self.dress(dress, self.equip_menu(doll), u32::from(cell))
            }
            MannequinAction::HoldItem { doll, storage_slot } => {
                let gear = self.furniture.gear();
                let Some(row) = gear.map(|(slot, ..)| slot).position(|s| s == storage_slot) else {
                    return self.redraw();
                };
                self.mannequin_row = row as u32;
                let menu = self.place_menu(doll, storage_slot);
                // The grid cursor stays where the item is put when the window key returns to it.
                let first = menu.view.default_choice;
                if let [.., grid, list] = &mut self.levels[..] {
                    grid.view.default_choice = first;
                    list.view.default_choice = Some(row as u32);
                }
                Advance::Frame(self.push(menu))
            }
            MannequinAction::PlaceItem {
                doll,
                cell,
                storage_slot,
            } => {
                self.levels.pop();
                let list = self.list_menu(doll);
                let equip_slot = cell_slot(cell)
                    .filter(|&slot| self.takes_held(doll, storage_slot).contains(&slot));
                let Some(equip_slot) = equip_slot else {
                    return Advance::Frame(self.replace_top(list));
                };
                if let [.., grid, _] = &mut self.levels[..] {
                    grid.view.default_choice = Some(u32::from(cell));
                }
                let dress = self.change(doll, equip_slot, storage_slot);
                self.dress(dress, list, self.mannequin_row)
            }
            MannequinAction::AskUnequipAll(doll) => {
                let mut ask = unequip_all_menu(doll);
                if let Some(grid) = self.levels.last_mut() {
                    grid.view.default_choice = Some(UNEQUIP_ALL_CHOICE);
                    // The grid and its list stay drawn behind the question.
                    ask.view.nums = grid.view.nums.clone();
                }
                Advance::Frame(self.push(ask))
            }
            MannequinAction::UnequipAll(doll) => {
                self.levels.pop();
                let dress = MannequinDress {
                    kind: DressKind::UnequipAll,
                    container: doll.container,
                    slot: doll.slot,
                    equip_slot: 0,
                    storage_slot: 0,
                };
                self.dress(dress, self.equip_menu(doll), UNEQUIP_ALL_CHOICE)
            }
            MannequinAction::BackToGrid(doll) => {
                self.levels.pop();
                let mut menu = self.equip_menu(doll);
                menu.view.default_choice = Some(UNEQUIP_ALL_CHOICE);
                Advance::Frame(self.replace_top(menu))
            }
        }
    }

    /// The window key on the grid or on the item-first list, with the cursor of that pane. The
    /// other pane takes the keys where its cursor was. `None` on another level
    /// (docs/charts/mog-house-mannequin-equip.md, "The two orders").
    pub fn switch_mannequin_pane(&mut self, cursor: u32) -> Option<DialogState> {
        if self.suspended {
            return None;
        }
        let open = self.levels.last_mut()?;
        match open.level? {
            MogHouseMenuLevel::MannequinEquip => {
                open.view.default_choice = Some(cursor);
                let doll = self.open_doll()?;
                let list = self.list_menu(doll);
                Some(self.push(list))
            }
            MogHouseMenuLevel::MannequinList => {
                self.mannequin_row = cursor;
                self.pop()
            }
            _ => None,
        }
    }

    /// The mannequin of the level that is drawn.
    fn open_doll(&self) -> Option<Doll> {
        let shown = MannequinFrame::from_nums(&self.levels.last()?.view.nums)?;
        let (race, _) = self.furniture.mannequin(shown.container, shown.slot)?;
        Some(Doll {
            container: shown.container,
            slot: shown.slot,
            item: shown.item,
            race,
        })
    }

    /// The request that puts the item on, or takes it off when the mannequin wears it.
    fn change(&self, doll: Doll, equip_slot: u8, storage_slot: u8) -> MannequinDress {
        let worn = self.furniture.worn_by(doll.container, doll.slot);
        MannequinDress {
            kind: if worn.contains(&storage_slot) {
                DressKind::Unequip
            } else {
                DressKind::Equip
            },
            container: doll.container,
            slot: doll.slot,
            equip_slot,
            storage_slot,
        }
    }

    /// The mannequin slots that take the item in `storage_slot`. A worn item has only its own.
    fn takes_held(&self, doll: Doll, storage_slot: u8) -> Vec<u8> {
        let worn = self.furniture.worn_by(doll.container, doll.slot);
        if let Some(own) = worn.iter().position(|&slot| slot == storage_slot) {
            return vec![own as u8];
        }
        let fit = self
            .furniture
            .gear()
            .find(|&(slot, ..)| slot == storage_slot)
            .map(|(.., fit)| fit)
            .unwrap_or_default();
        (0..MANNEQUIN_SLOTS as u8)
            .filter(|&slot| fit.takes_slot(usize::from(slot)))
            .collect()
    }

    /// Sends `dress` and draws `menu` in place of the top level, on `choice`. The menu keeps the
    /// gear it had until [`Self::refresh_mannequin`] sees the server's answer.
    fn dress(&mut self, dress: MannequinDress, mut menu: Menu, choice: u32) -> Advance {
        menu.view.default_choice = Some(choice);
        Advance::Dress {
            dress,
            frame: self.replace_top(menu),
        }
    }

    /// Draws the open mannequin level again from the server's item state.
    /// `None` when no such level is drawn or it shows that state already.
    pub fn refresh_mannequin(&mut self) -> Option<DialogState> {
        if self.suspended {
            return None;
        }
        let depth = self.levels.len().checked_sub(1)?;
        let open = &self.levels[depth];
        let level = open.level?;
        if !matches!(
            level,
            MogHouseMenuLevel::MannequinEquip
                | MogHouseMenuLevel::MannequinPick
                | MogHouseMenuLevel::MannequinList
                | MogHouseMenuLevel::MannequinPlace
                | MogHouseMenuLevel::MannequinUnequipAll
        ) {
            return None;
        }
        let shown = MannequinFrame::from_nums(&open.view.nums)?;
        let doll = self.open_doll()?;
        let mut menu = match level {
            MogHouseMenuLevel::MannequinPick => {
                let cell = CELLS
                    .iter()
                    .position(|&(_, slot)| slot.is_some() && slot == shown.focus)?;
                self.pick_menu(doll, cell as u8)
            }
            MogHouseMenuLevel::MannequinEquip => self.equip_menu(doll),
            MogHouseMenuLevel::MannequinList => self.list_menu(doll),
            MogHouseMenuLevel::MannequinPlace => match open.rows.first()?.1 {
                Action::Mannequin(MannequinAction::PlaceItem { storage_slot, .. }) => {
                    self.place_menu(doll, storage_slot)
                }
                _ => return None,
            },
            // The question keeps the grid and list drawn behind it.
            _ => {
                let mut ask = unequip_all_menu(doll);
                ask.view.nums = self.equip_menu(doll).view.nums;
                ask
            }
        };
        if menu.view.nums == open.view.nums {
            return None;
        }
        menu.view.default_choice = open.view.default_choice;
        self.levels[depth] = menu;
        let mut frame = super::frame(&self.levels[depth]);
        frame.query_serial = depth as u32;
        Some(frame)
    }

    fn redraw(&self) -> Advance {
        Advance::Frame(super::frame(self.levels.last().expect("menu still active")))
    }

    /// The row of `storage_slot` in the list of `doll`.
    fn row(&self, doll: Doll, storage_slot: u8, item: u16, races: bool) -> MannequinRow {
        let worn = self.furniture.worn_by(doll.container, doll.slot);
        let state = if worn.contains(&storage_slot) {
            MannequinRowState::Worn
        } else if !races
            || self
                .furniture
                .worn_elsewhere(doll.container, doll.slot, storage_slot)
        {
            MannequinRowState::Unavailable
        } else {
            MannequinRowState::Free
        };
        MannequinRow { item, state }
    }

    fn worn_items(&self, doll: Doll) -> [Option<u16>; MANNEQUIN_SLOTS] {
        self.furniture
            .worn_by(doll.container, doll.slot)
            .map(|slot| self.furniture.stored(slot))
    }

    fn frame(&self, doll: Doll, focus: Option<u8>, rows: Vec<MannequinRow>) -> MannequinFrame {
        MannequinFrame {
            container: doll.container,
            slot: doll.slot,
            item: doll.item,
            focus,
            held: None,
            worn: self.worn_items(doll),
            rows,
        }
    }

    /// The gear that some slot takes, with the state of each item.
    fn all_gear(&self, doll: Doll) -> Vec<(u8, MannequinRow)> {
        self.furniture
            .gear()
            .map(|(slot, item, fit)| (slot, self.row(doll, slot, item, fit.takes_race(doll.race))))
            .collect()
    }

    /// The slot grid, with the list of all the gear beside it.
    fn equip_menu(&self, doll: Doll) -> Menu {
        let preview = self
            .all_gear(doll)
            .into_iter()
            .map(|(_, row)| row)
            .collect();
        let worn = self.worn_items(doll);
        let mut rows: Vec<(String, Action)> = CELLS
            .iter()
            .zip(0u8..)
            .map(|(&(label, slot), cell)| {
                let action = match slot {
                    Some(_) => Action::Mannequin(MannequinAction::OpenSlot { doll, cell }),
                    None => Action::Inert,
                };
                (label.to_string(), action)
            })
            .collect();
        let unequip_all = if worn.iter().any(Option::is_some) {
            Action::Mannequin(MannequinAction::AskUnequipAll(doll))
        } else {
            Action::Inert
        };
        rows.push((UNEQUIP_ALL_ROW.to_string(), unequip_all));
        let mut menu = mog_level(MogHouseMenuLevel::MannequinEquip, rows);
        menu.view.grid = Some(slot_grid(&worn, |_| true));
        menu.view.nums = self.frame(doll, None, preview).to_nums();
        menu
    }

    /// The items of every slot, in the item-first order.
    fn list_menu(&self, doll: Doll) -> Menu {
        let listed = self.all_gear(doll);
        let mut menu = item_list(MogHouseMenuLevel::MannequinList, &listed, |storage_slot| {
            MannequinAction::HoldItem { doll, storage_slot }
        });
        menu.view.default_choice = Some(self.mannequin_row);
        let rows = listed.into_iter().map(|(_, row)| row).collect();
        menu.view.nums = self.frame(doll, None, rows).to_nums();
        menu
    }

    /// The slot grid while the item in `storage_slot` waits. The cursor starts on the first slot
    /// in reading order that takes it.
    fn place_menu(&self, doll: Doll, storage_slot: u8) -> Menu {
        let takes = self.takes_held(doll, storage_slot);
        let labels = CELLS.iter().map(|&(label, _)| label);
        let rows = labels
            .chain([UNEQUIP_ALL_ROW])
            .zip(0u8..)
            .map(|(label, cell)| {
                let place = MannequinAction::PlaceItem {
                    doll,
                    cell,
                    storage_slot,
                };
                (label.to_string(), Action::Mannequin(place))
            })
            .collect();
        let mut menu = mog_level(MogHouseMenuLevel::MannequinPlace, rows);
        let grid = slot_grid(&self.worn_items(doll), |slot| {
            slot.is_some_and(|slot| takes.contains(&slot))
        });
        menu.view.default_choice = grid.cells.iter().find_map(|cell| cell.choice);
        menu.view.grid = Some(grid);
        let listed = self.all_gear(doll);
        let held = listed.iter().position(|&(slot, _)| slot == storage_slot);
        let rows = listed.into_iter().map(|(_, row)| row).collect();
        menu.view.nums = MannequinFrame {
            held: held.and_then(|row| u8::try_from(row).ok()),
            ..self.frame(doll, None, rows)
        }
        .to_nums();
        menu
    }

    /// The items that the slot of `cell` takes. The cursor starts on the worn
    /// item.
    fn pick_menu(&self, doll: Doll, cell: u8) -> Menu {
        let listed: Vec<(u8, MannequinRow)> = cell_slot(cell)
            .map(|equip_slot| {
                self.furniture
                    .gear()
                    .filter(|(_, _, fit)| fit.takes_slot(usize::from(equip_slot)))
                    .map(|(slot, item, fit)| {
                        (slot, self.row(doll, slot, item, fit.takes_race(doll.race)))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let mut menu = item_list(MogHouseMenuLevel::MannequinPick, &listed, |storage_slot| {
            MannequinAction::PickItem {
                doll,
                cell,
                storage_slot,
            }
        });
        menu.view.default_choice = listed
            .iter()
            .position(|(_, row)| row.state == MannequinRowState::Worn)
            .map(|row| row as u32)
            .or(Some(0));
        let rows = listed.into_iter().map(|(_, row)| row).collect();
        menu.view.nums = self.frame(doll, cell_slot(cell), rows).to_nums();
        menu
    }
}

/// The slot grid with the items in `worn`. The cursor can stand on the cells that `open` accepts.
fn slot_grid(
    worn: &[Option<u16>; MANNEQUIN_SLOTS],
    open: impl Fn(Option<u8>) -> bool,
) -> DialogGrid {
    DialogGrid {
        cols: GRID_COLUMNS,
        rows: CELLS.len() as u8 / GRID_COLUMNS,
        cells: CELLS
            .iter()
            .zip(0u32..)
            .map(|(&(_, slot), choice)| DialogGridCell {
                choice: open(slot).then_some(choice),
                item_no: slot.and_then(|slot| worn[usize::from(slot)]),
                quantity: 0,
                sent: false,
            })
            .collect(),
    }
}

/// A list of `listed`. An item that the mannequin cannot take refuses the confirm; `pick` answers
/// another one.
fn item_list(
    level: MogHouseMenuLevel,
    listed: &[(u8, MannequinRow)],
    pick: impl Fn(u8) -> MannequinAction,
) -> Menu {
    let rows = listed
        .iter()
        .map(|&(storage_slot, row)| {
            let action = if row.state == MannequinRowState::Unavailable {
                Action::Inert
            } else {
                Action::Mannequin(pick(storage_slot))
            };
            (item_name(row.item), action)
        })
        .collect();
    let mut menu = mog_level(level, rows);
    menu.view.item_rows = listed.iter().map(|(_, row)| Some(row.item)).collect();
    menu
}

/// Unequip All's question. The cursor starts on No, and Escape is No.
fn unequip_all_menu(doll: Doll) -> Menu {
    let mut menu = mog_level(
        MogHouseMenuLevel::MannequinUnequipAll,
        vec![
            (
                CONFIRM_YES_ROW.to_string(),
                Action::Mannequin(MannequinAction::UnequipAll(doll)),
            ),
            (
                CONFIRM_NO_ROW.to_string(),
                Action::Mannequin(MannequinAction::BackToGrid(doll)),
            ),
        ],
    );
    menu.view.default_choice = Some(1);
    menu
}

#[cfg(test)]
mod tests {
    use crate::state::DialogState as Frame;
    use ffxi_proto::decode::{ItemAttr, ItemList};
    use ffxi_proto::map::container::{LOC_MOGSAFE, LOC_STORAGE};
    use kuluu_snapshot::MannequinRowState as State;

    use super::super::{Back, EQUIP_ROW, LAYOUT_ROW, REMOVE_ALL_ROW};
    use super::*;
    use crate::furnishing::GearFit;
    use crate::wire_translate::dialog_to_wire;

    const MANNEQUIN: u16 = 256;
    const SWORD: u16 = 16806;
    const CLUB: u16 = 17024;
    const MASK: u16 = 12455;
    const TARU_TOP: u16 = 14471;
    const EARRING: u16 = 13327;
    const HUME_M: u8 = 1;

    fn refuses(frame: &Frame, choice: usize) -> bool {
        dialog_to_wire(frame).refuses_choice(choice)
    }

    fn fit(item: u16) -> Option<GearFit> {
        let slot_mask = match item {
            SWORD | CLUB => 0b11,
            MASK => 1 << 4,
            TARU_TOP => 1 << 5,
            EARRING => 0x1800,
            _ => return None,
        };
        let races_mask = if item == TARU_TOP {
            (1 << 5) | (1 << 6)
        } else {
            0x1FE
        };
        Some(GearFit {
            slot_mask,
            races_mask,
        })
    }

    fn mannequin(slot: u8, worn_head: u8, worn_main: u8) -> ItemAttr {
        let mut extdata = [0; 24];
        extdata[1] = 0x40;
        extdata[10] = worn_main;
        extdata[13] = worn_head;
        extdata[18] = HUME_M;
        ItemAttr {
            quantity: 1,
            price: 0,
            item_no: MANNEQUIN,
            category: LOC_MOGSAFE,
            index: slot,
            lock_flg: 0,
            extdata,
        }
    }

    /// Two placed mannequins, the second wearing the sword, and gear in
    /// Storage slots 1 to 5.
    fn session() -> LocalMenuSession {
        let mut s = LocalMenuSession::new();
        let furniture = s.furnishings_mut();
        furniture.apply_attr(&mannequin(11, 0, 0));
        furniture.apply_attr(&mannequin(12, 0, 1));
        for (slot, item_no) in [
            (1, SWORD),
            (2, CLUB),
            (3, MASK),
            (4, TARU_TOP),
            (5, EARRING),
        ] {
            furniture.apply_list(&ItemList {
                quantity: 1,
                item_no,
                category: LOC_STORAGE,
                index: slot,
                lock_flg: 0,
            });
        }
        furniture.classify_gear(fit);
        s
    }

    /// The server's item state of the mannequin in slot 11, with `head` and
    /// `main` as the Storage slots it wears, and the redraw it causes.
    fn server_wears(s: &mut LocalMenuSession, head: u8, main: u8) -> Option<Frame> {
        s.furnishings_mut().apply_attr(&mannequin(11, head, main));
        s.refresh_mannequin()
    }

    fn pick(s: &mut LocalMenuSession, frame: &Frame, label: &str) -> Advance {
        let row = frame
            .choices
            .iter()
            .position(|choice| choice == label)
            .unwrap_or_else(|| panic!("no row {label} in {:?}", frame.choices));
        s.advance(Some(row as u32))
    }

    fn drawn(advance: Advance) -> Frame {
        match advance {
            Advance::Frame(frame) | Advance::LayoutEntered { frame } => frame,
            other => panic!("{other:?}"),
        }
    }

    fn dressed(advance: Advance) -> (MannequinDress, Frame) {
        match advance {
            Advance::Dress { dress, frame } => (dress, frame),
            other => panic!("{other:?}"),
        }
    }

    fn level(frame: &Frame) -> Option<MogHouseMenuLevel> {
        MogHouseMenuLevel::ALL
            .into_iter()
            .find(|level| Some(level.prompt()) == frame.prompt.as_deref())
    }

    fn rows(frame: &Frame) -> Vec<(u16, State)> {
        MannequinFrame::from_nums(&frame.nums)
            .expect("the frame carries the mannequin")
            .rows
            .into_iter()
            .map(|row| (row.item, row.state))
            .collect()
    }

    /// The placed menu of the mannequin in slot 11.
    fn menu(s: &mut LocalMenuSession) -> Frame {
        s.set_house(true, false);
        let root = s.open_mog_menu(None);
        let view = drawn(pick(s, &root, LAYOUT_ROW));
        drawn(s.advance(Some(0))).tap(|menu| {
            assert_eq!(level(menu), Some(MogHouseMenuLevel::LayoutItem));
            assert_eq!(level(&view), Some(MogHouseMenuLevel::LayoutPlace));
        })
    }

    trait Tap: Sized {
        fn tap(self, check: impl FnOnce(&Self)) -> Self {
            check(&self);
            self
        }
    }
    impl Tap for Frame {}

    fn grid(s: &mut LocalMenuSession) -> Frame {
        let menu = menu(s);
        drawn(pick(s, &menu, EQUIP_ROW))
    }

    #[test]
    fn a_placed_mannequin_menu_starts_with_equip_and_dims_remove_all() {
        let mut s = session();
        let menu = menu(&mut s);
        assert_eq!(
            menu.choices,
            ["Equip", "Rearrange", "Remove", "Layout", "Remove All"]
        );
        let remove_all = menu
            .choices
            .iter()
            .position(|choice| choice == REMOVE_ALL_ROW)
            .unwrap();
        assert!(
            !menu.choice_colors[remove_all].is_empty(),
            "Storage holds items"
        );
        assert_eq!(
            drawn(s.advance(Some(remove_all as u32))).choices,
            menu.choices,
            "the dim row does nothing"
        );
    }

    /// The mannequin's menu and another furnishing's keep their own rows.
    #[test]
    fn a_row_chosen_in_a_beds_menu_does_not_move_the_mannequins() {
        use crate::furnishing::tests::{attr, BED};
        let mut s = session();
        s.furnishings_mut().apply_attr(&attr(1, 1, 2, BED));
        s.set_house(true, false);
        let root = s.open_mog_menu(None);
        let view = drawn(pick(&mut s, &root, LAYOUT_ROW));
        assert_eq!(level(&view), Some(MogHouseMenuLevel::LayoutPlace));
        let bed = s.select_placed(1, 1, false).expect("the bed's menu");
        drawn(pick(&mut s, &bed, LAYOUT_ROW));
        // Out of the safe chooser, then out of the bed's menu.
        s.back();
        s.back();
        let doll = s.select_placed(1, 11, false).expect("the mannequin's menu");
        assert_eq!(doll.default_choice, None, "it starts on Equip");
        s.back();
        let bed = s.select_placed(1, 1, false).expect("the bed's menu");
        assert_eq!(
            bed.choices[bed.default_choice.unwrap() as usize],
            LAYOUT_ROW
        );
    }

    #[test]
    fn the_grid_lists_the_gear_of_every_slot() {
        let mut s = session();
        let grid = grid(&mut s);
        assert_eq!(level(&grid), Some(MogHouseMenuLevel::MannequinEquip));
        assert_eq!(grid.choices.len(), 17);
        assert_eq!(grid.default_choice, Some(0));
        assert_eq!(
            rows(&grid),
            [
                (SWORD, State::Unavailable),
                (CLUB, State::Free),
                (MASK, State::Free),
                (TARU_TOP, State::Unavailable),
            ]
        );
        let cells = grid.grid.expect("a grid").cells;
        assert_eq!(cells.len(), 16);
        assert!(cells.iter().all(|cell| cell.item_no.is_none()));
    }

    #[test]
    fn a_slot_lists_its_items_and_wears_then_takes_off_one() {
        let mut s = session();
        let grid = grid(&mut s);
        let list = drawn(pick(&mut s, &grid, "Main"));
        assert_eq!(level(&list), Some(MogHouseMenuLevel::MannequinPick));
        assert_eq!(
            rows(&list),
            [(SWORD, State::Unavailable), (CLUB, State::Free)]
        );
        assert_eq!(
            drawn(s.advance(Some(0))).choices,
            list.choices,
            "another mannequin wears the sword"
        );

        let (dress, grid) = dressed(s.advance(Some(1)));
        assert_eq!(rows(&grid)[1], (CLUB, State::Free), "not answered yet");
        assert_eq!(
            dress,
            MannequinDress {
                kind: DressKind::Equip,
                container: LOC_MOGSAFE,
                slot: 11,
                equip_slot: 0,
                storage_slot: 2,
            }
        );
        assert_eq!(grid.default_choice, Some(0));
        assert_eq!(grid.grid.as_ref().unwrap().cells[0].item_no, None);
        let grid = server_wears(&mut s, 0, 2).expect("the answer redraws the grid");
        assert_eq!(grid.default_choice, Some(0));
        assert_eq!(grid.grid.as_ref().unwrap().cells[0].item_no, Some(CLUB));
        assert_eq!(rows(&grid)[1], (CLUB, State::Worn));
        assert!(server_wears(&mut s, 0, 2).is_none(), "nothing changed");

        let list = drawn(s.advance(Some(0)));
        assert_eq!(list.default_choice, Some(1), "on the worn item");
        let (dress, grid) = dressed(s.advance(Some(1)));
        assert_eq!(dress.kind, DressKind::Unequip);
        assert_eq!(dress.storage_slot, 2);
        assert_eq!(grid.grid.unwrap().cells[0].item_no, Some(CLUB));
        let grid = server_wears(&mut s, 0, 0).expect("the answer redraws the grid");
        assert_eq!(grid.grid.unwrap().cells[0].item_no, None);
    }

    /// The server drops a second change that comes too soon. The request still
    /// leaves, and the menu keeps what the server stored.
    #[test]
    fn a_second_change_the_server_drops_never_shows_as_worn() {
        let mut s = session();
        let grid = grid(&mut s);
        drawn(pick(&mut s, &grid, "Main"));
        let (first, grid) = dressed(s.advance(Some(1)));
        drawn(pick(&mut s, &grid, "Head"));
        let (second, _) = dressed(s.advance(Some(0)));
        assert_eq!((first.storage_slot, second.storage_slot), (2, 3));
        assert_eq!(second.kind, DressKind::Equip);

        let grid = server_wears(&mut s, 0, 2).expect("only the first is stored");
        let cells = &grid.grid.as_ref().unwrap().cells;
        assert_eq!(cells[0].item_no, Some(CLUB));
        assert_eq!(cells[4].item_no, None);
        assert_eq!(rows(&grid)[2], (MASK, State::Free));
    }

    #[test]
    fn the_window_key_takes_the_item_first_and_then_its_slot() {
        let mut s = session();
        grid(&mut s);
        let list = s.switch_mannequin_pane(6).expect("the list takes the keys");
        assert_eq!(level(&list), Some(MogHouseMenuLevel::MannequinList));
        assert_eq!(list.default_choice, Some(0));
        assert_eq!(list.choices.len(), 4);
        assert!(refuses(&list, 0), "another mannequin wears the sword");
        let back = s.switch_mannequin_pane(3).expect("the grid takes the keys");
        assert_eq!(level(&back), Some(MogHouseMenuLevel::MannequinEquip));
        assert_eq!(back.default_choice, Some(6), "neither cursor moved");
        let list = s.switch_mannequin_pane(6).expect("the list again");
        assert_eq!(list.default_choice, Some(3));

        let place = drawn(s.advance(Some(1)));
        assert_eq!(level(&place), Some(MogHouseMenuLevel::MannequinPlace));
        assert_eq!(
            place.default_choice,
            Some(0),
            "the first slot of the club is Main"
        );
        assert_eq!(
            dialog_to_wire(&place).mannequin_frame().unwrap().held,
            Some(1)
        );
        let open = (0..17)
            .filter(|&cell| !refuses(&place, cell))
            .collect::<Vec<_>>();
        assert_eq!(open, [0, 1], "Main and Sub");
        assert!(
            s.switch_mannequin_pane(0).is_none(),
            "the key does nothing while an item waits"
        );

        let (dress, list) = dressed(s.advance(Some(1)));
        assert_eq!(
            (dress.kind, dress.equip_slot, dress.storage_slot),
            (DressKind::Equip, 1, 2)
        );
        assert_eq!(level(&list), Some(MogHouseMenuLevel::MannequinList));
        assert_eq!(list.default_choice, Some(1));
        let back = s.switch_mannequin_pane(1).expect("the grid");
        assert_eq!(back.default_choice, Some(1), "on the slot just used");
    }

    #[test]
    fn a_held_item_is_dropped_by_escape_and_by_a_slot_that_refuses_it() {
        let mut s = session();
        grid(&mut s);
        s.switch_mannequin_pane(0).expect("the list");
        drawn(s.advance(Some(2)));
        let list = drawn(s.advance(Some(0)));
        assert_eq!(level(&list), Some(MogHouseMenuLevel::MannequinList));
        assert_eq!(list.default_choice, Some(2), "Main takes no mask");

        drawn(s.advance(Some(2)));
        let list = match s.back() {
            Back::Frame(frame) => frame,
            other => panic!("{other:?}"),
        };
        assert_eq!(level(&list), Some(MogHouseMenuLevel::MannequinList));
        assert_eq!(list.default_choice, Some(2));
        let view = match s.back() {
            Back::Frame(frame) => frame,
            other => panic!("{other:?}"),
        };
        assert_eq!(
            level(&view),
            Some(MogHouseMenuLevel::LayoutPlace),
            "Escape on the list closes the window"
        );
    }

    #[test]
    fn a_worn_item_waits_for_its_own_slot_and_comes_off() {
        let mut s = session();
        grid(&mut s);
        server_wears(&mut s, 0, 2).expect("the club shows as worn");
        s.switch_mannequin_pane(0).expect("the list");
        let place = drawn(s.advance(Some(1)));
        let open = (0..17)
            .filter(|&cell| !refuses(&place, cell))
            .collect::<Vec<_>>();
        assert_eq!(open, [0]);
        let (dress, _) = dressed(s.advance(Some(0)));
        assert_eq!((dress.kind, dress.storage_slot), (DressKind::Unequip, 2));
    }

    #[test]
    fn a_bare_mannequin_refuses_unequip_all_and_every_grid_refuses_the_other_cells() {
        let mut s = session();
        let grid = grid(&mut s);
        let same = drawn(pick(&mut s, &grid, UNEQUIP_ALL_ROW));
        assert_eq!(level(&same), Some(MogHouseMenuLevel::MannequinEquip));
        assert!(refuses(&same, UNEQUIP_ALL_CHOICE as usize));
        for (cell, (label, slot)) in CELLS.iter().enumerate() {
            assert_eq!(refuses(&grid, cell), slot.is_none(), "{label}");
            if slot.is_none() {
                let same = drawn(s.advance(Some(cell as u32)));
                assert_eq!(level(&same), Some(MogHouseMenuLevel::MannequinEquip));
            }
        }
        let list = drawn(pick(&mut s, &grid, "Main"));
        assert!(refuses(&list, 0), "another mannequin wears the sword");
        assert!(!refuses(&list, 1));
        s.back();

        let dressed = server_wears(&mut s, 0, 2).expect("the club shows as worn");
        assert!(!refuses(&dressed, UNEQUIP_ALL_CHOICE as usize));
    }

    #[test]
    fn unequip_all_asks_and_escape_steps_back() {
        let mut s = session();
        grid(&mut s);
        let grid = server_wears(&mut s, 0, 2).expect("the club shows as worn");
        let ask = drawn(pick(&mut s, &grid, UNEQUIP_ALL_ROW));
        assert_eq!(level(&ask), Some(MogHouseMenuLevel::MannequinUnequipAll));
        assert_eq!(ask.default_choice, Some(1));
        let grid = drawn(s.advance(Some(1)));
        assert_eq!(grid.default_choice, Some(16));
        drawn(s.advance(Some(16)));
        let (dress, grid) = dressed(s.advance(Some(0)));
        assert_eq!(dress.kind, DressKind::UnequipAll);
        assert_eq!(grid.default_choice, Some(16));

        // Escape from a slot list returns to the grid on its cell, and from
        // the grid to the view with no menu.
        let head = drawn(pick(&mut s, &grid, "Head"));
        assert_eq!(level(&head), Some(MogHouseMenuLevel::MannequinPick));
        let grid = match s.back() {
            Back::Frame(frame) => frame,
            other => panic!("{other:?}"),
        };
        assert_eq!(grid.default_choice, Some(4));
        let view = match s.back() {
            Back::Frame(frame) => frame,
            other => panic!("{other:?}"),
        };
        assert_eq!(level(&view), Some(MogHouseMenuLevel::LayoutPlace));
    }
}
