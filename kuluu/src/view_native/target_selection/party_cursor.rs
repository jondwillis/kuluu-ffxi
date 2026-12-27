//! The kuluu side of the party-row cursor of `<stpt>` and `<stal>`: opening it,
//! publishing the drawn rows into it, and its keys.

use bevy::prelude::*;
use ffxi_vocab::valid_target::TargetFlags;
use kuluu_render::hud::party_frame::party_cursor_rows;
use kuluu_render::hud::party_menu::PartyRowOrder;
use kuluu_render::input_mode::{
    PartyRowCursor, PartyRowList, SubTargetAction, SubTargetState, ALLIANCE_ROWS, PARTY_ROWS,
};
use kuluu_render::{Action, Bindings, InputMode, SceneState};

use crate::view_native::slash_commands::{STAL_FLAGS, STPT_FLAGS};

/// How many party-row picks were confirmed. A held macro reads it to tell a
/// confirm from any other close.
#[derive(Resource, Default)]
pub(crate) struct PartyCursorConfirms(pub u32);

pub(crate) fn confirms(writers: &crate::view_native::text_input::SlashWriters) -> u32 {
    writers.party_confirms.as_deref().map_or(0, |count| count.0)
}

/// The mask and row count of a token that opens the party-row cursor.
pub(crate) fn span_of(narrow: Option<TargetFlags>) -> Option<(TargetFlags, usize)> {
    let narrow = narrow?;
    match narrow.0 {
        flags if flags == STPT_FLAGS.0 => Some((narrow, PARTY_ROWS)),
        flags if flags == STAL_FLAGS.0 => Some((narrow, ALLIANCE_ROWS)),
        _ => None,
    }
}

/// The cursor opens with no rows; [`party_cursor_rows_system`] publishes them.
pub(crate) fn open(
    action: SubTargetAction,
    narrow: TargetFlags,
    span: usize,
    current_target: Option<u32>,
    return_to: InputMode,
) -> InputMode {
    let mut st = SubTargetState::open(action, narrow.0, return_to);
    st.candidate_filter = Some(narrow.0);
    st.party = Some(PartyRowCursor::new(span, current_target));
    InputMode::SubTarget(st)
}

fn cursor_of(mode: &InputMode) -> Option<&PartyRowCursor> {
    match mode {
        InputMode::SubTarget(st) => st.party.as_ref(),
        InputMode::Chat(buffer) => buffer.under_sub_target.as_ref()?.party.as_ref(),
        _ => None,
    }
}

/// Whether a party-row cursor is up, also under a chat line.
pub(crate) fn is_up(mode: &InputMode) -> bool {
    cursor_of(mode).is_some()
}

/// Keeps an open cursor on the rows the party windows draw.
pub(crate) fn party_cursor_rows_system(
    scene: Res<SceneState>,
    order: Option<Res<PartyRowOrder>>,
    mut mode: ResMut<InputMode>,
) {
    let Some(cursor) = cursor_of(&mode) else {
        return;
    };
    let snap = &scene.snapshot;
    let pet = snap.self_pet_targid.and_then(|targid| {
        snap.entities
            .iter()
            .find(|e| e.act_index == targid)
            .map(|e| e.id)
    });
    let mut next = cursor.clone();
    next.publish(PartyRowList {
        rows: party_cursor_rows(&snap.party, snap.self_char_id, order.as_deref()),
        pet,
    });
    if next == *cursor {
        return;
    }
    let slot = match &mut *mode {
        InputMode::SubTarget(st) => Some(&mut st.party),
        InputMode::Chat(buffer) => buffer.under_sub_target.as_mut().map(|st| &mut st.party),
        _ => None,
    };
    if let Some(slot) = slot {
        *slot = Some(next);
    }
}

/// One key on the open cursor. Up and Down, and Tab with or without Shift, walk
/// the rows. Left and Right are taken and do nothing, as the reference's list
/// does. Returns whether the key was taken.
pub(crate) fn row_key(
    key: &bevy::input::keyboard::Key,
    shift: bool,
    bindings: &Bindings,
    cursor: &mut PartyRowCursor,
) -> bool {
    let tab = bindings.matches_logical(Action::CycleTarget, key);
    let back = bindings.matches_logical(Action::NavUp, key) || (tab && shift);
    if back || tab || bindings.matches_logical(Action::NavDown, key) {
        cursor.step(back);
        return true;
    }
    bindings.matches_logical(Action::NavLeft, key)
        || bindings.matches_logical(Action::NavRight, key)
}
