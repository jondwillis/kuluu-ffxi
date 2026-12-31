//! The second destination list of the Mog House door.

use kuluu_snapshot::ChoiceColorRun;

use super::{
    district_rows, Action, Menu, MenuView, MogHouseExit, DIALOG_COLOR_UNAVAILABLE,
    MH_DOOR_ENTITY_ID, MH_DOOR_NAME, MOG_GARDEN_ROW, WHERE_TO_PROMPT,
};

/// The errors entry of the dim Mog Garden row
/// (docs/charts/chat-client-side-lines.md#refusals-of-other-menus).
pub(super) const NOT_READY_FOR_MOG_GARDENS: usize = 190;

/// The second destination list. The reference keeps the first list's prompt
/// and help bar, lists the districts and ends on a dim Mog Garden row; it has
/// no Cancel row, so Escape goes back (docs/mog-house-exit-destinations-
/// observations-20261215.json).
pub(super) fn areas_menu(exit_bit: u8) -> Menu {
    let mut rows: Vec<(String, Action)> = district_rows(exit_bit)
        .iter()
        .map(|&(label, slot)| {
            (
                label.to_string(),
                Action::Exit(MogHouseExit::from_bit_slot(exit_bit, slot)),
            )
        })
        .collect();
    rows.push((
        MOG_GARDEN_ROW.to_string(),
        Action::Refused(NOT_READY_FOR_MOG_GARDENS),
    ));
    let mut colors = vec![Vec::new(); rows.len() - 1];
    colors.push(vec![ChoiceColorRun {
        start: 0,
        end: MOG_GARDEN_ROW.len() as u32,
        code: DIALOG_COLOR_UNAVAILABLE,
    }]);
    Menu {
        view: MenuView {
            colors,
            ..MenuView::default()
        },
        level: None,
        npc_id: MH_DOOR_ENTITY_ID,
        npc_name: MH_DOOR_NAME,
        prompt: WHERE_TO_PROMPT.to_string(),
        rows,
    }
}
