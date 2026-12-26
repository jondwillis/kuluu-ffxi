//! The menus of the Mog House Layout view: its root, the furnishings of one
//! safe, the placement grid, a placed furnishing's menu and the Remove All
//! question.

use kuluu_snapshot::{
    ChoiceColorRun, FurnishingPlacement, LayoutCell, LayoutEdit, MogHouseMenuLevel,
};

use super::{
    mannequin, mog_level, Action, Menu, BACK_ROW, CONFIRM_NO_ROW, CONFIRM_YES_ROW,
    DIALOG_COLOR_UNAVAILABLE, EQUIP_ROW, LAYOUT_ROW, REARRANGE_ROW, REMOVE_ALL_ROW, REMOVE_ROW,
};
use crate::delivery_box::item_name;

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
    let Some(row) = menu
        .rows
        .iter()
        .position(|(label, _)| label == REMOVE_ALL_ROW)
    else {
        return;
    };
    menu.rows[row].1 = Action::Inert;
    menu.view.colors = vec![Vec::new(); menu.rows.len()];
    menu.view.colors[row] = vec![ChoiceColorRun {
        start: 0,
        end: REMOVE_ALL_ROW.len() as u32,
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
/// Rearrange for any other furnishing.
pub(super) fn placed_item_menu(placed: FurnishingPlacement, storage_holds_items: bool) -> Menu {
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
