//! The menus of the Mog House Layout view: its root, the furnishings of one
//! safe, the placement grid, a placed furnishing's menu and the Remove All
//! question.

use kuluu_snapshot::{
    ChoiceColorRun, FurnishingPlacement, LayoutCell, LayoutEdit, MogHouseMenuLevel,
};

use super::{
    mannequin, mog_level, Action, LocalMenuSession, Menu, BACK_ROW, CONFIRM_NO_ROW,
    CONFIRM_YES_ROW, DIALOG_COLOR_UNAVAILABLE, EQUIP_ROW, LAYOUT_ROW, REARRANGE_ROW,
    REMOVE_ALL_ROW, REMOVE_ROW,
};
use crate::delivery_box::item_name;
use crate::furnishing::LayoutPlacement;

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
pub(super) fn placing_menu(edit: LayoutEdit) -> Menu {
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
    let mut menu = mog_level(
        MogHouseMenuLevel::LayoutRemoveAll,
        vec![
            (CONFIRM_YES_ROW.to_string(), Action::RemoveAll),
            (CONFIRM_NO_ROW.to_string(), Action::ObjectSelect),
        ],
    );
    menu.view.default_choice = Some(1);
    menu
}

impl LocalMenuSession {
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
}

#[cfg(test)]
mod tests {
    use kuluu_snapshot::LayoutCell;

    use super::super::tests::{layout_safe_chooser, pick};
    use super::super::{Advance, REARRANGE_ROW, REMOVE_ROW};

    /// The reference sent the furnishings on a moved desk before the desk,
    /// each at its new cell and unchanged level, and drew the desk's Remove
    /// dim while they stood on it
    /// (docs/mog-house-stacking-reference-implement-084c-w764-20261226.json).
    #[test]
    fn a_moved_surface_sends_what_stands_on_it_first() {
        use crate::furnishing::tests::{attr, BED};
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
}
