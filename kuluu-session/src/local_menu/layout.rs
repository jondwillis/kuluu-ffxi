//! The menus of the Mog House Layout view: its root, the furnishings of one
//! safe, the placement grid, a placed furnishing's menu and the Remove All
//! question.

use kuluu_snapshot::{
    ChoiceColorRun, FurnishingPlacement, LayoutCell, LayoutEdit, MogHouseMenuLevel,
};

use super::{
    frame, mannequin, mog_level, Action, Advance, LocalMenuSession, Menu, MoogleLine, BACK_ROW,
    CONFIRM_NO_ROW, CONFIRM_YES_ROW, DIALOG_COLOR_UNAVAILABLE, EQUIP_ROW, LAYOUT_ROW,
    REARRANGE_ROW, REMOVE_ALL_ROW, REMOVE_ROW,
};
use crate::delivery_box::item_name;
use crate::furnishing::LayoutPlacement;
use crate::state::DialogState;

/// Printed when a flowerpot is chosen in the Layout list at [`PLACED_POT_LIMIT`]
/// (docs/charts/mog-house-moogle-lines.md, "Limits of the Layout list").
const POT_LIMIT_LINE: MoogleLine = MoogleLine::Entry(98);
/// Printed when a mannequin is chosen in the Layout list at [`PLACED_MANNEQUIN_LIMIT`].
const MANNEQUIN_LIMIT_LINE: MoogleLine = MoogleLine::Entry(99);
/// The placed flowerpots of both safes at which the Moogle refuses another.
const PLACED_POT_LIMIT: usize = 10;
/// The placed mannequins of both safes at which the Moogle refuses another.
const PLACED_MANNEQUIN_LIMIT: usize = 8;

pub(super) fn layout_menu(storage_holds_items: bool) -> Menu {
    let mut menu = mog_level(
        MogHouseMenuLevel::Layout,
        vec![
            (
                LAYOUT_ROW.to_string(),
                Action::OpenSafeChooser(MogHouseMenuLevel::LayoutSafe),
            ),
            (REMOVE_ALL_ROW.to_string(), Action::AskRemoveAll),
            (BACK_ROW.to_string(), Action::LeaveLayout),
        ],
    );
    if storage_holds_items {
        dim_remove_all(&mut menu);
    }
    menu
}

/// The reference drew Remove All dim while Storage held items, and Enter did
/// nothing (docs/mog-house-mannequin-dress-paired-implement-1462-w84-20261223.json).
/// Removing every furnishing takes the Storage capacity with it, and the server
/// refuses (vendor/server/src/map/packets/c2s/0x0fb_myroom_remove.cpp).
fn dim_remove_all(menu: &mut Menu) {
    dim_row(menu, REMOVE_ALL_ROW);
}

/// Draws the row `name` dim, where Enter does nothing.
fn dim_row(menu: &mut Menu, name: &str) {
    let Some(row) = menu.rows.iter().position(|(label, _)| label == name) else {
        return;
    };
    menu.rows[row].1 = Action::Inert;
    menu.view.colors.resize(menu.rows.len(), Vec::new());
    menu.view.colors[row] = vec![ChoiceColorRun {
        start: 0,
        end: name.len() as u32,
        code: DIALOG_COLOR_UNAVAILABLE,
    }];
}

/// The Layout view with no menu drawn. Its one row has no label.
pub(super) fn layout_place_menu() -> Menu {
    mog_level(
        MogHouseMenuLevel::LayoutPlace,
        vec![(String::new(), Action::SelectPlaced)],
    )
}

/// The furnishings of `container` in slot order, as (slot, item). The viewer
/// draws each row's name and icon from [`DialogState::item_rows`], and finds
/// the placed ones by the slots in [`DialogState::nums`].
pub(super) fn layout_list_menu(container: u8, rows: &[(u8, u16)]) -> Menu {
    let mut menu = mog_level(
        MogHouseMenuLevel::LayoutList,
        rows.iter()
            .map(|&(slot, item)| {
                (
                    item_name(item),
                    Action::StartPlacing(LayoutEdit {
                        container,
                        slot,
                        item,
                        from: None,
                        mannequin: None,
                    }),
                )
            })
            .collect(),
    );
    menu.view.nums = std::iter::once(i32::from(container))
        .chain(rows.iter().map(|&(slot, _)| i32::from(slot)))
        .collect();
    menu.view.item_rows = rows.iter().map(|&(_, item)| Some(item)).collect();
    menu
}

/// The placement grid, with no menu. The viewer moves the cell and answers
/// with [`LocalMenuSession::place`].
fn placing_menu(edit: LayoutEdit) -> Menu {
    let mut menu = mog_level(MogHouseMenuLevel::LayoutPlacing, Vec::new());
    menu.view.nums = edit.to_nums();
    menu
}

/// The menu of a placed furnishing. Its first row is Equip for a mannequin and
/// Rearrange for any other furnishing. While `carrying` other furnishings,
/// Remove is dim, as the reference drew it
/// (docs/mog-house-stacking-reference-implement-084c-w764-20261226.json).
pub(super) fn placed_item_menu(
    placed: FurnishingPlacement,
    storage_holds_items: bool,
    carrying: bool,
) -> Menu {
    let edit = LayoutEdit {
        container: placed.container,
        slot: placed.slot,
        item: placed.item,
        from: Some(LayoutCell {
            column: placed.column,
            row: placed.row,
            rotation: placed.rotation,
        }),
        mannequin: None,
    };
    let mut rows = vec![
        (REARRANGE_ROW.to_string(), Action::StartPlacing(edit)),
        (REMOVE_ROW.to_string(), Action::RemovePlaced(placed)),
        (
            LAYOUT_ROW.to_string(),
            Action::OpenSafeChooser(MogHouseMenuLevel::LayoutSafe),
        ),
        (REMOVE_ALL_ROW.to_string(), Action::AskRemoveAll),
    ];
    if let Some(look) = placed.mannequin {
        let doll = mannequin::Doll {
            container: placed.container,
            slot: placed.slot,
            item: placed.item,
            race: look.race,
        };
        rows.insert(
            0,
            (
                EQUIP_ROW.to_string(),
                Action::Mannequin(mannequin::MannequinAction::Open(doll)),
            ),
        );
    }
    let mut menu = mog_level(MogHouseMenuLevel::LayoutItem, rows);
    // The view looks at the furnishing the menu belongs to.
    menu.view.nums = edit.to_nums();
    if storage_holds_items {
        dim_remove_all(&mut menu);
    }
    if carrying {
        dim_row(&mut menu, REMOVE_ROW);
    }
    menu
}

/// Remove All's question. The cursor starts on No, and Escape is No.
pub(super) fn remove_all_menu() -> Menu {
    question(MogHouseMenuLevel::LayoutRemoveAll, Action::RemoveAll)
}

/// The question that follows Yes while a plant is growing. With No the
/// reference removed nothing and sent nothing. With Yes it removed the pot and
/// left the bed beside it placed
/// (docs/shared-server-leftovers-paired-observations-survey-b64a-w36-20261227.json).
fn dispose_growing_menu() -> Menu {
    question(
        MogHouseMenuLevel::LayoutDisposeGrowing,
        Action::DisposeGrowing,
    )
}

fn question(level: MogHouseMenuLevel, yes: Action) -> Menu {
    let mut menu = mog_level(
        level,
        vec![
            (CONFIRM_YES_ROW.to_string(), yes),
            (CONFIRM_NO_ROW.to_string(), Action::ObjectSelect),
        ],
    );
    menu.view.default_choice = Some(1);
    menu
}

impl LocalMenuSession {
    /// Picks up the furnishing `edit` of row `choice`, or prints the line of
    /// the Moogle and keeps the Layout list open on that row.
    pub(super) fn start_placing(&mut self, mut edit: LayoutEdit, choice: Option<u32>) -> Advance {
        if let Some(line) = self.limit_line(&edit) {
            let mut list = frame(self.levels.last().expect("menu still active"));
            list.default_choice = choice;
            return Advance::LayoutRefused { line, frame: list };
        }
        edit.mannequin = self.furniture.mannequin(edit.container, edit.slot);
        Advance::Frame(self.push(placing_menu(edit)))
    }

    /// The line that refuses the furnishing `edit` of the Layout list, or
    /// `None` when the player can pick it up. A placed furnishing of the list
    /// is refused too. Rearrange, which has a start cell, has no limit.
    fn limit_line(&self, edit: &LayoutEdit) -> Option<MoogleLine> {
        if edit.from.is_some() {
            return None;
        }
        let (pots, mannequins) = self.furniture.placed_pots_and_mannequins();
        if self.furniture.is_flowerpot(edit.item) {
            (pots >= PLACED_POT_LIMIT).then_some(POT_LIMIT_LINE)
        } else if ffxi_dat::furnishing::is_mannequin(edit.item) {
            (mannequins >= PLACED_MANNEQUIN_LIMIT).then_some(MANNEQUIN_LIMIT_LINE)
        } else {
            None
        }
    }

    /// Yes to Remove All: the second question while a plant is growing, else
    /// the removal.
    pub(super) fn confirm_remove_all(&mut self) -> Advance {
        if self.furniture.growing_pots(self.layout_floor).is_empty() {
            return self.remove_floor();
        }
        self.object_select();
        Advance::Frame(self.push(dispose_growing_menu()))
    }

    /// Removes every furnishing of this floor.
    pub(super) fn remove_floor(&mut self) -> Advance {
        Advance::LayoutRemoved {
            removed: self.furniture.placed(self.layout_floor),
            frame: self.object_select(),
        }
    }

    /// Yes to the second question: removes only the pots that hold a plant.
    /// The other furnishings stay, and Remove All does not resume.
    pub(super) fn dispose_growing(&mut self) -> Advance {
        Advance::LayoutRemoved {
            removed: self.furniture.growing_pots(self.layout_floor),
            frame: self.object_select(),
        }
    }

    /// The new cells of the furnishings standing on one that moves from
    /// `from` to `cell`: each keeps its place on it.
    pub(super) fn rider_placements(
        &self,
        from: Option<LayoutCell>,
        cell: LayoutCell,
        riders: &[(u8, u8)],
    ) -> Vec<LayoutPlacement> {
        let Some(from) = from else {
            return Vec::new();
        };
        // The agent's cell is not range-checked here, so an extreme one must not overflow.
        let (dc, dr) = (
            cell.column.saturating_sub(from.column),
            cell.row.saturating_sub(from.row),
        );
        let standing = self.furniture.placed(self.layout_floor);
        riders
            .iter()
            .filter_map(|&rider| {
                standing
                    .iter()
                    .find(|placed| (placed.container, placed.slot) == rider)
            })
            .map(|placed| LayoutPlacement {
                floor: self.layout_floor,
                container: placed.container,
                slot: placed.slot,
                item: placed.item,
                column: placed.column.saturating_add(dc),
                level: placed.level,
                row: placed.row.saturating_add(dr),
                rotation: placed.rotation,
            })
            .collect()
    }

    /// Unwinds to the Mog Menu, which the reference reopened on Layout. After
    /// `/layout` it opens on the row it was last closed on.
    pub(super) fn leave_layout(&mut self) -> DialogState {
        self.return_to_root_row(LAYOUT_ROW)
    }

    /// Unwinds to the Mog Menu on `taken`, the row that opened the levels above
    /// it. A typed command opens them without a row of the menu, so the frame
    /// then names none and the viewer uses the row the menu was closed on
    /// (docs/charts/ui-menus-remembered-row.md).
    pub(super) fn return_to_root_row(&mut self, taken: &str) -> DialogState {
        self.levels.truncate(1);
        let mut dialog = frame(self.levels.last().expect("the Mog Menu is the root"));
        if !std::mem::take(&mut self.opened_by_command) {
            dialog.default_choice = dialog
                .choices
                .iter()
                .position(|label| label == taken)
                .map(|row| row as u32);
        }
        dialog
    }
}

#[cfg(test)]
mod tests {
    use ffxi_dat::furnishing::FurnishingTable;
    use kuluu_snapshot::{LayoutCell, MogHouseMenuLevel};

    use super::super::tests::{job_info, layout_safe_chooser, pick};
    use super::super::{
        Advance, Back, LocalMenuSession, MogMenuRow, BACK_ROW, CONFIRM_NO_ROW, CONFIRM_YES_ROW,
        LAYOUT_ROW, MOG_SAFE_ROW, REARRANGE_ROW, REMOVE_ALL_ROW, REMOVE_ROW,
    };
    use super::{MANNEQUIN_LIMIT_LINE, POT_LIMIT_LINE};
    use crate::furnishing::tests::{attr, BED};
    use crate::state::DialogState;

    fn level(frame: &DialogState) -> Option<MogHouseMenuLevel> {
        MogHouseMenuLevel::ALL
            .into_iter()
            .find(|level| frame.prompt.as_deref() == Some(level.prompt()))
    }

    /// The reference sent the furnishings on a moved desk before the desk,
    /// each at its new cell and unchanged level, and drew the desk's Remove
    /// dim while they stood on it
    /// (docs/mog-house-stacking-reference-implement-084c-w764-20261226.json).
    #[test]
    fn a_moved_surface_sends_what_stands_on_it_first() {
        let (mut s, _) = layout_safe_chooser();
        // The furnishing in slot 1 stands at column 0, row 6, and the one in
        // slot 3 on it at level 5.
        let mut riding = BED.to_vec();
        riding[7] = 5;
        s.furnishings_mut().apply_attr(&attr(1, 1, 21, BED));
        s.furnishings_mut().apply_attr(&attr(1, 3, 91, &riding));
        s.back();
        s.back();
        let menu = s.select_placed(1, 1, true).expect("the desk stands");
        let remove = menu
            .choices
            .iter()
            .position(|row| row == REMOVE_ROW)
            .expect("a Remove row");
        assert!(!menu.choice_colors[remove].is_empty(), "Remove is dim");
        assert!(matches!(pick(&mut s, &menu, REMOVE_ROW), Advance::Frame(_)));
        assert!(matches!(
            pick(&mut s, &menu, REARRANGE_ROW),
            Advance::Frame(_)
        ));
        let cell = LayoutCell {
            column: 4,
            row: 4,
            rotation: 0,
        };
        let (placements, _) = s.place(cell, 0, &[(1, 3)]).expect("the grid is open");
        let sent: Vec<_> = placements
            .iter()
            .map(|p| (p.slot, p.column, p.level, p.row))
            .collect();
        assert_eq!(sent, [(3, 4, 5, 4), (1, 4, 0, 4)]);
    }

    /// The desk, a three by three surface, and the pitcher, a single stackable cell, as the
    /// install's table has them.
    fn stacking_table() -> FurnishingTable {
        let mut body = vec![0u8; 0x400 * 8];
        for row in [[2, 0, 21, 0, 3, 3, 50, 0], [4, 0, 91, 0, 1, 1, 50, 0]] {
            let at = usize::from(row[2]) * 8;
            body[at..at + 8].copy_from_slice(&row);
        }
        let mut dat = b"furn".to_vec();
        let units = (16 + body.len()) / 16;
        dat.extend_from_slice(&(0x59u32 | (units as u32) << 7).to_le_bytes());
        dat.extend_from_slice(&[0; 8]);
        dat.extend_from_slice(&body);
        FurnishingTable::parse(&dat).unwrap()
    }

    #[test]
    fn without_a_viewer_remove_is_dim_on_a_surface_that_carries_something() {
        // The desk is on columns 0 to 2 and rows 6 to 8, and the pitcher above row 6.
        for (column, level, dim) in [(0, 5, true), (8, 5, false), (0, 0, false)] {
            let (mut s, _) = layout_safe_chooser();
            let mut pitcher = BED.to_vec();
            pitcher[6] = column;
            pitcher[7] = level;
            let safe = s.furnishings_mut();
            safe.apply_attr(&attr(1, 1, 21, BED));
            safe.apply_attr(&attr(1, 3, 91, &pitcher));
            safe.read_table(|| Some(stacking_table()));
            s.back();
            let Back::Frame(view) = s.back() else {
                panic!("the view with no menu");
            };
            let menu = match pick(&mut s, &view, "") {
                Advance::Frame(frame) => frame,
                other => panic!("{other:?}"),
            };
            let remove = menu
                .choices
                .iter()
                .position(|row| row == REMOVE_ROW)
                .expect("a Remove row");
            let runs = menu.choice_colors.get(remove);
            assert_eq!(
                runs.is_some_and(|runs| !runs.is_empty()),
                dim,
                "column {column}, level {level}"
            );
        }
    }

    /// The count takes both safes, and the refused list keeps its row.
    #[test]
    fn the_moogle_refuses_a_furnishing_over_its_limit_and_the_list_stays_open() {
        const FLOWERPOT: u16 = 217;
        const MANNEQUIN: u16 = 0x100;
        const PLACED_FLAG_AT: usize = 1;
        for (item, limit, line) in [
            (FLOWERPOT, 10, POT_LIMIT_LINE),
            (MANNEQUIN, 8, MANNEQUIN_LIMIT_LINE),
        ] {
            for placed in [limit - 1, limit] {
                let (mut s, chooser) = layout_safe_chooser();
                let safe = s.furnishings_mut();
                let mut stored = BED.to_vec();
                stored[PLACED_FLAG_AT] = 0;
                safe.apply_attr(&attr(1, 1, item, &stored));
                safe.apply_attr(&attr(1, 2, 2, &stored));
                for slot in 0..placed {
                    let container = if slot % 2 == 0 { 1 } else { 9 };
                    safe.apply_attr(&attr(container, 10 + slot, item, BED));
                }
                safe.classify(|item| Some(if item == FLOWERPOT { 12 } else { 10 }));
                let list = match pick(&mut s, &chooser, MOG_SAFE_ROW) {
                    Advance::Frame(frame) => frame,
                    other => panic!("{other:?}"),
                };
                match s.advance(Some(0)) {
                    Advance::LayoutRefused { line: said, frame } if placed == limit => {
                        assert_eq!(said, line);
                        assert_eq!(frame.nums, list.nums, "the same list");
                        assert_eq!(frame.default_choice, Some(0));
                    }
                    Advance::Frame(grid) if placed < limit => {
                        assert_eq!(level(&grid), Some(MogHouseMenuLevel::LayoutPlacing));
                        continue;
                    }
                    other => panic!("item {item}, {placed} placed: {other:?}"),
                }
                // Another kind of furnishing has no limit.
                assert!(matches!(
                    s.advance(Some(1)),
                    Advance::Frame(grid) if level(&grid) == Some(MogHouseMenuLevel::LayoutPlacing)
                ));
            }
        }
    }

    #[test]
    fn remove_all_asks_again_while_a_plant_is_growing() {
        // Brass Flowerpot extdata: stage, placed flag, then the placement.
        let empty: [u8; 9] = [0, 0x40, 0, 0, 0, 0, 8, 0, 9];
        let sown: [u8; 9] = [1, 0x40, 0, 0, 2, 0x19, 8, 0, 9];
        for (extdata, asks) in [(empty, false), (sown, true)] {
            let (mut s, _) = layout_safe_chooser();
            let safe = s.furnishings_mut();
            safe.apply_attr(&attr(1, 1, 2, BED));
            safe.apply_attr(&attr(1, 3, 217, &extdata));
            safe.classify(|item| if item == 217 { Some(12) } else { Some(10) });
            let layout = match s.back() {
                Back::Frame(frame) => frame,
                other => panic!("{other:?}"),
            };
            let first = match pick(&mut s, &layout, REMOVE_ALL_ROW) {
                Advance::Frame(frame) => frame,
                other => panic!("{other:?}"),
            };
            let second = match pick(&mut s, &first, CONFIRM_YES_ROW) {
                Advance::Frame(frame) if asks => frame,
                Advance::LayoutRemoved { removed, .. } if !asks => {
                    assert_eq!(removed.len(), 2);
                    continue;
                }
                other => panic!("{other:?}"),
            };
            assert_eq!(
                level(&second),
                Some(MogHouseMenuLevel::LayoutDisposeGrowing)
            );
            assert_eq!(second.choices, [CONFIRM_YES_ROW, CONFIRM_NO_ROW]);
            assert_eq!(second.default_choice, Some(1), "the cursor starts on No");

            // No and Escape both remove nothing.
            assert!(matches!(
                pick(&mut s, &second, CONFIRM_NO_ROW),
                Advance::Frame(frame) if level(&frame) == Some(MogHouseMenuLevel::LayoutPlace)
            ));
            let reask = |s: &mut LocalMenuSession| {
                s.advance(Some(0));
                s.advance(Some(3));
                s.advance(Some(0));
            };
            reask(&mut s);
            assert!(matches!(
                s.back(),
                Back::Frame(frame) if level(&frame) == Some(MogHouseMenuLevel::LayoutPlace)
            ));
            reask(&mut s);
            match pick(&mut s, &second, CONFIRM_YES_ROW) {
                Advance::LayoutRemoved { removed, .. } => {
                    assert_eq!(
                        removed.iter().map(|p| p.slot).collect::<Vec<_>>(),
                        [3],
                        "the pot goes, the bed stays"
                    );
                }
                other => panic!("{other:?}"),
            }
        }
    }

    /// After `/layout` the Mog Menu names no row, so it opens on the row it was
    /// last closed on. The Layout row of the menu itself is named again.
    #[test]
    fn the_mog_menu_after_a_layout_command_names_no_row() {
        let mut s = LocalMenuSession::new();
        s.set_house(true, false);
        s.open_mog_menu(Some(job_info()));
        let Some(Advance::LayoutEntered { frame: layout }) = s.take_root_row(MogMenuRow::Layout)
        else {
            panic!("/layout opens the view");
        };
        let root = match pick(&mut s, &layout, BACK_ROW) {
            Advance::LayoutLeft { frame } => frame,
            other => panic!("{other:?}"),
        };
        assert_eq!(root.default_choice, None);

        let layout = match pick(&mut s, &root, LAYOUT_ROW) {
            Advance::LayoutEntered { frame } => frame,
            other => panic!("{other:?}"),
        };
        match pick(&mut s, &layout, BACK_ROW) {
            Advance::LayoutLeft { frame } => assert_eq!(frame.default_choice, Some(4)),
            other => panic!("{other:?}"),
        }
    }
}
