//! The kuluu side of the party-row cursor of `<stpt>` and `<stal>`: opening it,
//! publishing the drawn rows into it, and its keys.

use bevy::prelude::*;
use ffxi_vocab::valid_target::TargetFlags;
use kuluu_render::hud::party_frame::party_cursor_rows;
use kuluu_render::hud::party_menu::PartyRowOrder;
use kuluu_render::input_mode::{
    PartyRowCursor, SubTargetAction, SubTargetState, ALLIANCE_ROWS, PARTY_ROWS,
};
use kuluu_render::{Action, Bindings, InputMode, SceneState};

use crate::view_native::slash_commands::{STAL_FLAGS, STPT_FLAGS};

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
    let mut next = cursor.clone();
    next.publish(party_cursor_rows(
        &snap.party,
        snap.self_char_id,
        order.as_deref(),
    ));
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

/// One key on the open cursor. Up and Down walk the rows. Left, Right and Tab
/// are taken and do nothing: the reference's list ignores the Left and Right
/// codes, and no menu code is bound to Tab (`f_101acdf0`, game 30261102_0;
/// docs/stage45-checks-implement-d433-w299-20261227.json). Returns whether the
/// key was taken.
pub(crate) fn row_key(
    key: &bevy::input::keyboard::Key,
    bindings: &Bindings,
    cursor: &mut PartyRowCursor,
) -> bool {
    let back = bindings.matches_logical(Action::NavUp, key);
    if back || bindings.matches_logical(Action::NavDown, key) {
        cursor.step(back);
        return true;
    }
    [Action::NavLeft, Action::NavRight, Action::CycleTarget]
        .into_iter()
        .any(|action| bindings.matches_logical(action, key))
}
