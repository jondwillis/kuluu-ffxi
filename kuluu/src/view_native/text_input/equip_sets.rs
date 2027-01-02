//! Keys for Macros > Edit Equip. Set: the set list, its Options, the Yes/No
//! questions, the slot grid, the item list and its container list.
//! Escape and the list and Options cursors stay with the generic menu keys.

use super::*;

use crate::view_native::command_feedback::CommandFeedbackEmitted;
use crate::view_native::command_surface::{error_message, CommandFeedback, MessageResource};
use crate::view_native::style_lock::{admit_change, StyleLockState, StyleLockWait};
use ffxi_dat::item_dat::ItemTable;
use ffxi_dat::{menu_text::MENU_LABEL_FILE_ID, MenuTextTable};
use kuluu_session::state::{EquipSetEntry, StyleLockMode};

use kuluu_render::audio::{SfxEvent, SystemSfxTable};
use kuluu_render::hud::equip_set::{
    apply_plan, default_name, grid_rows, piece_row_index, piece_rows, waiting_slots, EditList,
    EquipSet, EquipSetAsk, EquipmentSets, PieceChoice, PieceFirst, SetPiece, NAME_MAX,
    STORAGE_CHOICES,
};
use kuluu_render::hud::equipment_screen::EquipmentItemOrder;
use kuluu_render::hud::macro_menu::equip_set_option::{
    CHANGE_NAME, COPY, DELETE, EDIT, EQUIP, PASTE, STYLE_LOCK, USE_CURRENT,
};
use kuluu_render::hud::macro_menu::list_index;
use kuluu_render::EventLog;
use kuluu_snapshot::ViewerEvent;

/// The equipment set editor: the sets, their store-facing resource and its keys.
pub struct EquipmentSetPlugin;

impl Plugin for EquipmentSetPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::{input::handle_input_system, AppPhase};
        app.init_resource::<EquipmentSets>()
            .init_resource::<MenuConfirmOwners>()
            .add_message::<kuluu_render::hud::menu::MenuRowActivated>()
            .add_systems(
                Update,
                (
                    take_checked_pieces,
                    equip_set_input_system,
                    forget_closed_editor,
                )
                    .chain()
                    .after(handle_input_system)
                    .before(super::text_input_system)
                    .before(super::mouse_nav_dispatch_system)
                    .run_if(in_state(AppPhase::InGame)),
            );
        app.world_mut()
            .resource_mut::<MenuConfirmOwners>()
            .register(owns_equip_sets);
    }
}

fn owns_equip_sets(kind: MenuKind) -> bool {
    matches!(
        kind,
        MenuKind::EquipSets { .. }
            | MenuKind::EquipSetOptions { .. }
            | MenuKind::EquipSetEdit { .. }
            | MenuKind::EquipSetPiece { .. }
            | MenuKind::EquipSetStorage { .. }
            | MenuKind::EquipSetConfirm { .. }
    )
}

/// The menu label table entry that reads "Appearance locked to equipment
/// set %d." (docs/macro-style-lock-and-active-set-save-paired-implement-084c-w231-20261224.json).
const STYLE_LOCK_NOTICE_ENTRY: u16 = 456;

/// What one key did, for the caller to claim it.
#[derive(Debug, PartialEq, Eq)]
enum Handled {
    Claimed,
    Passed,
    /// Claimed, and Style Lock was chosen on this filled set.
    LockStyle(u8),
    /// Claimed, and the piece choice was refused.
    Refused,
}

/// The sets and the session an option changes.
#[derive(SystemParam)]
struct SetSession<'w> {
    sets: ResMut<'w, EquipmentSets>,
    scene_state: ResMut<'w, SceneState>,
    cmd_tx: Option<Res<'w, CommandTx>>,
    item_icons: Option<ResMut<'w, kuluu_render::hud::item_dat_root::ItemIconCache>>,
    item_root: Option<Res<'w, kuluu_render::hud::item_dat_root::ItemDatRoot>>,
    style_lock: Option<ResMut<'w, StyleLockState>>,
    style_lock_wait: Option<ResMut<'w, StyleLockWait>>,
    feedback: Option<MessageWriter<'w, CommandFeedbackEmitted>>,
    item_order: Option<Res<'w, EquipmentItemOrder>>,
    real_time: Option<Res<'w, Time<Real>>>,
    sounds: Option<Res<'w, SystemSfxTable>>,
    sfx: Option<MessageWriter<'w, SfxEvent>>,
}

/// How a set is worn: the equip command sink, the item names for the
/// not-found lines and the real time the Equip hold-off is measured by.
pub(super) struct Wear<'a> {
    pub send: &'a dyn Fn(AgentCommand),
    pub items: Option<&'a ItemTable>,
    pub now: Option<std::time::Duration>,
}

/// Stores the server's answer to a chosen piece in the set whose editor is open. An answer that
/// comes after the editor closed is dropped.
fn take_checked_pieces(
    events: Res<EventLog>,
    mode: Res<InputMode>,
    mut sets: ResMut<EquipmentSets>,
    mut last_seen: Local<u64>,
) {
    let new_count = events
        .pushed_total
        .saturating_sub(*last_seen)
        .min(events.recent.len() as u64) as usize;
    *last_seen = events.pushed_total;
    let answer = events
        .recent
        .iter()
        .rev()
        .take(new_count)
        .find_map(|e| match e {
            ViewerEvent::EquipSetChecked { pieces } => Some(*pieces),
            _ => None,
        });
    let InputMode::Menu(stack) = &*mode else {
        return;
    };
    let open = stack.levels.iter().find_map(|level| match level.kind {
        MenuKind::EquipSetEdit { set } => Some(set),
        _ => None,
    });
    if let Some((set, pieces)) = open.zip(answer) {
        sets.take_checked(set, pieces);
    }
}

fn equip_set_input_system(
    mut events: KeyEventStreams,
    mut clicks: MessageReader<kuluu_render::hud::menu::MenuRowActivated>,
    bindings: Res<Bindings>,
    mut mode: ResMut<InputMode>,
    mut claims: ResMut<WorldKeyClaims>,
    session: SetSession,
) {
    let SetSession {
        mut sets,
        mut scene_state,
        cmd_tx,
        mut item_icons,
        item_root,
        mut style_lock,
        mut style_lock_wait,
        mut feedback,
        item_order,
        real_time,
        sounds,
        sfx,
    } = session;
    let no_order = EquipmentItemOrder::default();
    let order = item_order.as_deref().unwrap_or(&no_order);
    let pad_synth: Vec<KeyboardInput> = events.pad.read().map(|e| e.0.clone()).collect();
    let keys: Vec<Key> = events
        .keyboard
        .read()
        .chain(pad_synth.iter())
        .filter(|ev| ev.state == ButtonState::Pressed)
        .map(|ev| ev.logical_key.clone())
        .collect();
    let clicked: Vec<usize> = clicks.read().map(|ev| ev.slot).collect();
    let InputMode::Menu(stack) = &mut *mode else {
        return;
    };
    let send = |command: AgentCommand| {
        if let Some(tx) = cmd_tx.as_deref() {
            let _ = tx.0.try_send(command);
        }
    };
    let items = match (item_icons.as_deref_mut(), item_root.as_deref()) {
        (Some(icons), Some(root)) if !keys.is_empty() || !clicked.is_empty() => icons.table(root),
        _ => None,
    };
    let send = Wear {
        send: &send,
        items: items.as_deref(),
        now: real_time.as_deref().map(Time::elapsed),
    };
    let mut outcomes = Vec::new();
    for key in keys {
        if !stack.current().is_some_and(|l| owns_equip_sets(l.kind)) {
            break;
        }
        let handled = equip_set_key(
            &key,
            &bindings,
            stack,
            &mut sets,
            &mut scene_state,
            &send,
            order,
        );
        if handled != Handled::Passed {
            claims.claim(&key);
        }
        outcomes.push(handled);
    }
    for slot in clicked {
        let Some(level) = stack.current_mut().filter(|l| owns_equip_sets(l.kind)) else {
            continue;
        };
        level.cursor = slot;
        outcomes.push(confirm(stack, &mut sets, &mut scene_state, &send, order));
    }
    // The error cue answers the confirm, so the menu plays no other sound for it.
    if outcomes.contains(&Handled::Refused) {
        let error = sounds.as_deref().and_then(|table| table.ui_menu_error);
        if let (Some(mut sfx), Some(se_id)) = (sfx, error) {
            sfx.write(SfxEvent::new(se_id));
        }
    }
    for handled in outcomes {
        let Handled::LockStyle(set) = handled else {
            continue;
        };
        let Some(chosen) = sets.get(set) else {
            continue;
        };
        let admitted = admit_change(
            style_lock.as_deref_mut(),
            style_lock_wait.as_deref_mut(),
            send.now,
            StyleLockMode::Set,
        );
        if admitted.is_none() {
            if let Some(feedback) = feedback.as_mut() {
                feedback.write(CommandFeedbackEmitted(CommandFeedback::game_message(
                    MessageResource::Errors,
                    error_message::WAIT_BEFORE_REPEATING,
                )));
            }
            continue;
        }
        let notice = item_root
            .as_deref()
            .and_then(|root| root.0.as_deref())
            .and_then(|root| {
                MenuTextTable::open_from_root(root, MENU_LABEL_FILE_ID)
                    .get(STYLE_LOCK_NOTICE_ENTRY)
                    .map(str::to_owned)
            });
        lock_style(chosen, set, notice.as_deref(), &mut scene_state, &send);
    }
}

/// The set list's Style Lock on a filled set: the `/lockstyleset` request
/// with its menu flag, then the client's own line, ahead of the server's
/// status line.
fn lock_style(
    chosen: &EquipSet,
    set: u8,
    notice: Option<&str>,
    scene_state: &mut SceneState,
    send: &Wear,
) {
    (send.send)(AgentCommand::StyleLockSet {
        items: super::slash_apply::style_items(chosen),
        from_menu: true,
    });
    if let Some(template) = notice {
        let text = template.replacen("%d", &(u16::from(set) + 1).to_string(), 1);
        scene_state.push_local_toast(game_line(
            crate::view_native::command_surface::EQUIP_SET_NOTICE_CHAT_MODE,
            text,
        ));
    }
}

/// The clipboard and a name edit last while the set list is open, and the
/// listed container and order while its Edit window is.
fn forget_closed_editor(mode: Res<InputMode>, mut sets: ResMut<EquipmentSets>) {
    let (mut list_open, mut edit_open) = (false, false);
    if let InputMode::Menu(stack) = &*mode {
        for level in &stack.levels {
            list_open |= matches!(level.kind, MenuKind::EquipSets { .. });
            edit_open |= matches!(level.kind, MenuKind::EquipSetEdit { .. });
        }
    }
    if !list_open && (sets.clipboard.is_some() || sets.naming.is_some()) {
        sets.clipboard = None;
        sets.naming = None;
    }
    if !edit_open && sets.editor != EditList::default() {
        sets.editor = EditList::default();
    }
}

fn equip_set_key(
    key: &Key,
    bindings: &Bindings,
    stack: &mut MenuStack,
    sets: &mut EquipmentSets,
    scene_state: &mut SceneState,
    send: &Wear,
    order: &EquipmentItemOrder,
) -> Handled {
    let Some((kind, cursor)) = stack.current().map(|l| (l.kind, l.cursor)) else {
        return Handled::Passed;
    };
    if sets.naming.is_some() && matches!(kind, MenuKind::EquipSets { .. }) {
        name_key(key, bindings, sets);
        return Handled::Claimed;
    }
    let confirm_key = bindings.matches_logical(Action::NavConfirm, key);
    let (dx, dy) = nav_step(key, bindings);
    match kind {
        MenuKind::EquipSetEdit { .. }
            if bindings.matches_logical(Action::SelectActiveWindow, key) =>
        {
            switch_order(sets, &scene_state.snapshot, order);
            Handled::Claimed
        }
        // Cancel gives up the waiting piece before it closes the window.
        MenuKind::EquipSetEdit { .. }
            if bindings.matches_logical(Action::NavCancel, key) && piece_waits(sets) =>
        {
            if let Some(chosen) = &mut sets.editor.piece_first {
                chosen.waiting = None;
            }
            Handled::Claimed
        }
        MenuKind::EquipSetEdit { set }
            if (dx != 0 || dy != 0) && sets.editor.piece_first.is_some() =>
        {
            step_piece_first(stack, sets, &scene_state.snapshot, order, set, (dx, dy));
            Handled::Claimed
        }
        MenuKind::EquipSetConfirm { .. } if dx != 0 || dy != 0 => {
            if let Some(level) = stack.current_mut() {
                level.cursor = ConfirmShape::SideBySide.after_key(level.cursor, bindings, key);
            }
            Handled::Claimed
        }
        MenuKind::EquipSetEdit { .. } if dx != 0 || dy != 0 => {
            let slot = u8::try_from(cursor).unwrap_or(0);
            if let Some(level) = stack.current_mut() {
                level.cursor =
                    usize::from(kuluu_render::hud::equipment_screen::grid_move(slot, dx, dy));
            }
            Handled::Claimed
        }
        MenuKind::EquipSetPiece { slot, .. } if dx != 0 || dy != 0 => {
            let container = sets.editor.container;
            // The pieces and the Storage Options row above them.
            let total = piece_rows(&scene_state.snapshot, slot, container, order).len() + 1;
            if let Some(level) = stack.current_mut() {
                level.cursor = if dx == 0 {
                    step_within(level.cursor, dy, total)
                } else {
                    sets.piece_view
                        .page_keeping_row(level.cursor, total, dx > 0)
                };
                sets.piece_view.follow(level.cursor, total);
                sets.editor.list_row = level.cursor;
            }
            Handled::Claimed
        }
        // Up and Down wrap; Left and Right leave the cursor.
        MenuKind::EquipSetStorage { .. } if dx != 0 || dy != 0 => {
            if let Some(level) = stack.current_mut() {
                let rows = STORAGE_CHOICES.len();
                level.cursor = (level.cursor + rows).saturating_add_signed(dy as isize) % rows;
            }
            Handled::Claimed
        }
        MenuKind::EquipSets { .. }
        | MenuKind::EquipSetOptions { .. }
        | MenuKind::EquipSetConfirm { .. }
        | MenuKind::EquipSetEdit { .. }
        | MenuKind::EquipSetPiece { .. }
        | MenuKind::EquipSetStorage { .. }
            if confirm_key =>
        {
            confirm(stack, sets, scene_state, send, order)
        }
        _ => Handled::Passed,
    }
}

/// Whether a piece chosen first waits for its slot.
fn piece_waits(sets: &EquipmentSets) -> bool {
    let order = sets.editor.piece_first;
    order.is_some_and(|order| order.waiting.is_some())
}

/// The window key in the Edit window. It does nothing while a chosen piece waits for its slot.
/// The list keeps the row and the page it stood on
/// (docs/charts/ui-menus-equipment-set-editor.md, The two orders).
fn switch_order(
    sets: &mut EquipmentSets,
    snapshot: &kuluu_snapshot::SceneSnapshot,
    order: &EquipmentItemOrder,
) {
    if piece_waits(sets) {
        return;
    }
    if let Some(PieceFirst { cursor, .. }) = sets.editor.piece_first.take() {
        sets.editor.list_row = cursor;
        return;
    }
    let last_row = grid_rows(snapshot, sets.editor, order).len();
    let cursor = sets.editor.list_row.min(last_row);
    sets.piece_view.follow(cursor, last_row + 1);
    sets.editor.piece_first = Some(PieceFirst {
        cursor,
        waiting: None,
    });
}

/// A direction key in the piece-first order: it moves the list's row, or the grid cursor among
/// the slots that the waiting piece can take. There Up and Down do nothing.
fn step_piece_first(
    stack: &mut MenuStack,
    sets: &mut EquipmentSets,
    snapshot: &kuluu_snapshot::SceneSnapshot,
    order: &EquipmentItemOrder,
    set: u8,
    (dx, dy): (i32, i32),
) {
    let Some(PieceFirst { cursor, waiting }) = sets.editor.piece_first else {
        return;
    };
    let Some(piece) = waiting else {
        let total = grid_rows(snapshot, sets.editor, order).len() + 1;
        let cursor = if dx == 0 {
            step_within(cursor, dy, total)
        } else {
            sets.piece_view.page_keeping_row(cursor, total, dx > 0)
        };
        sets.piece_view.follow(cursor, total);
        sets.editor.piece_first = Some(PieceFirst { cursor, waiting });
        return;
    };
    let slots = sets.get(set).and_then(|value| waiting_slots(value, piece));
    let Some(level) = stack.current_mut() else {
        return;
    };
    let slot = u8::try_from(level.cursor).unwrap_or(0);
    level.cursor = usize::from(match slots {
        None => kuluu_render::hud::equipment_screen::grid_move(slot, dx, dy),
        Some(slots) => kuluu_render::hud::equipment_screen::step_among(&slots, slot, dx),
    });
}

/// Enter in the piece-first order: on a list row the piece waits and the grid cursor goes to a
/// slot that takes it; on the grid the piece goes to the slot and the list takes the keys again.
fn confirm_piece_first(
    stack: &mut MenuStack,
    sets: &mut EquipmentSets,
    scene_state: &SceneState,
    send: &Wear,
    order: &EquipmentItemOrder,
    (set, slot): (u8, u8),
    chosen: PieceFirst,
) -> Handled {
    if let Some(piece) = chosen.waiting {
        sets.editor.piece_first = Some(PieceFirst {
            waiting: None,
            ..chosen
        });
        return choose(sets, send, set, slot, piece);
    }
    let Some(index) = piece_row_index(chosen.cursor) else {
        open_storage(stack, sets, set, slot);
        return Handled::Claimed;
    };
    let rows = grid_rows(&scene_state.snapshot, sets.editor, order);
    let Some(piece) = rows.get(index).map(|row| row.piece) else {
        return Handled::Claimed;
    };
    sets.editor.piece_first = Some(PieceFirst {
        waiting: Some(piece),
        ..chosen
    });
    let slots = sets.get(set).and_then(|value| waiting_slots(value, piece));
    if let (Some(level), Some(&first)) = (
        stack.current_mut(),
        slots.as_deref().and_then(<[u8]>::first),
    ) {
        level.cursor = usize::from(first);
    }
    Handled::Claimed
}

/// Puts `piece` in a slot, and asks the server about an item.
fn choose(sets: &mut EquipmentSets, send: &Wear, set: u8, slot: u8, piece: SetPiece) -> Handled {
    match sets.choose_piece(set, usize::from(slot), piece, send.now) {
        PieceChoice::Stored => Handled::Claimed,
        PieceChoice::Refused => Handled::Refused,
        PieceChoice::Check(check) => {
            (send.send)(AgentCommand::CheckEquipSetPiece {
                equip_slot: check.slot,
                piece: check.piece,
                pieces: check.pieces,
            });
            Handled::Claimed
        }
    }
}

/// Opens the list of a slot on the container of the piece that the slot holds, or on Inventory.
/// The page starts at the top and the cursor keeps its line in the window
/// (docs/charts/ui-menus-equipment-set-editor.md, The two orders).
fn open_slot_list(
    stack: &mut MenuStack,
    sets: &mut EquipmentSets,
    scene_state: &SceneState,
    order: &EquipmentItemOrder,
    (set, slot): (u8, u8),
) {
    let held = sets
        .get(set)
        .and_then(|value| value.pieces.get(usize::from(slot)).copied());
    let container = match held {
        Some(SetPiece::Item { container, .. }) => container,
        _ => 0,
    };
    let last_row = piece_rows(&scene_state.snapshot, slot, container, order).len();
    let line = sets.editor.list_row.saturating_sub(sets.piece_view.start);
    let cursor = line.min(last_row);
    sets.piece_view = Default::default();
    sets.editor = EditList {
        container,
        sorted: true,
        list_row: cursor,
        ..Default::default()
    };
    stack.push(MenuKind::EquipSetPiece { set, slot });
    if let Some(level) = stack.current_mut() {
        level.cursor = cursor;
    }
}

/// Opens the container list on the container that the piece list shows.
fn open_storage(stack: &mut MenuStack, sets: &EquipmentSets, set: u8, slot: u8) {
    stack.push(MenuKind::EquipSetStorage { set, slot });
    let listed = STORAGE_CHOICES
        .iter()
        .position(|&container| container == sets.editor.container);
    if let Some(level) = stack.current_mut() {
        level.cursor = listed.unwrap_or(0);
    }
}

/// The row `step` rows from `cursor`, stopping at the ends of `rows` rows.
fn step_within(cursor: usize, step: i32, rows: usize) -> usize {
    cursor
        .saturating_add_signed(step as isize)
        .min(rows.saturating_sub(1))
}

fn nav_step(key: &Key, bindings: &Bindings) -> (i32, i32) {
    if bindings.matches_logical(Action::NavUp, key) {
        (0, -1)
    } else if bindings.matches_logical(Action::NavDown, key) {
        (0, 1)
    } else if bindings.matches_logical(Action::NavLeft, key) {
        (-1, 0)
    } else if bindings.matches_logical(Action::NavRight, key) {
        (1, 0)
    } else {
        (0, 0)
    }
}

/// Typing into a set row, after its old name as the reference showed it.
/// Enter and Escape both store the text, or the numbered name when it is empty
/// (docs/charts/ui-menus-equipment-set-editor.md).
fn name_key(key: &Key, bindings: &Bindings, sets: &mut EquipmentSets) {
    let Some((set, mut text)) = sets.naming.take() else {
        return;
    };
    if bindings.matches_logical_outside_text(Action::NavConfirm, key)
        || bindings.matches_logical_outside_text(Action::NavCancel, key)
    {
        let name = if text.is_empty() {
            default_name(usize::from(set))
        } else {
            text
        };
        sets.rename(set, name);
        return;
    }
    match key {
        Key::Backspace => {
            text.pop();
        }
        Key::Space if text.len() < NAME_MAX => text.push(' '),
        Key::Character(s) => {
            for c in s.chars().filter(|c| c.is_ascii_graphic() || *c == ' ') {
                if text.len() < NAME_MAX {
                    text.push(c);
                }
            }
        }
        _ => {}
    }
    sets.naming = Some((set, text));
}

/// Enter on the top level, or a click on one of its rows. Returns the set
/// when the choice was Style Lock on a filled set.
fn confirm(
    stack: &mut MenuStack,
    sets: &mut EquipmentSets,
    scene_state: &mut SceneState,
    send: &Wear,
    order: &EquipmentItemOrder,
) -> Handled {
    let Some((kind, cursor)) = stack.current().map(|l| (l.kind, l.cursor)) else {
        return Handled::Claimed;
    };
    match kind {
        MenuKind::EquipSets { page } => {
            let set = list_index(page, cursor);
            if sets.naming.as_ref().is_some_and(|(s, _)| *s == set) {
                return Handled::Claimed;
            }
            sets.naming = None;
            stack.push(MenuKind::EquipSetOptions { set });
        }
        MenuKind::EquipSetOptions { set } => {
            return option(stack, sets, scene_state, send, set, cursor)
        }
        MenuKind::EquipSetConfirm { set, ask } => {
            stack.pop();
            if cursor == 0 {
                answer_yes(sets, scene_state, set, ask);
            }
        }
        MenuKind::EquipSetEdit { set } => {
            let slot = u8::try_from(cursor).unwrap_or(0);
            if let Some(chosen) = sets.editor.piece_first {
                let at = (set, slot);
                return confirm_piece_first(stack, sets, scene_state, send, order, at, chosen);
            }
            open_slot_list(stack, sets, scene_state, order, (set, slot));
        }
        MenuKind::EquipSetPiece { set, slot } => {
            sets.editor.list_row = cursor;
            let Some(index) = piece_row_index(cursor) else {
                open_storage(stack, sets, set, slot);
                return Handled::Claimed;
            };
            let container = sets.editor.container;
            let rows = piece_rows(&scene_state.snapshot, slot, container, order);
            stack.pop();
            if let Some(row) = rows.get(index) {
                return choose(sets, send, set, slot, row.piece);
            }
        }
        MenuKind::EquipSetStorage { .. } => {
            if let Some(&container) = STORAGE_CHOICES.get(cursor) {
                sets.editor.container = container;
                sets.piece_view = Default::default();
            }
            stack.pop();
        }
        _ => {}
    }
    Handled::Claimed
}

fn option(
    stack: &mut MenuStack,
    sets: &mut EquipmentSets,
    scene_state: &mut SceneState,
    send: &Wear,
    set: u8,
    row: usize,
) -> Handled {
    let ask = |stack: &mut MenuStack, ask: EquipSetAsk| {
        stack.pop();
        stack.push(MenuKind::EquipSetConfirm { set, ask });
        if let Some(level) = stack.current_mut() {
            level.cursor = 1;
        }
    };
    match row {
        EDIT => {
            if let Some(level) = stack.current_mut() {
                level.kind = MenuKind::EquipSetEdit { set };
                level.cursor = 0;
            }
        }
        CHANGE_NAME => {
            stack.pop();
            let name = sets.get(set).map(|s| s.name.clone()).unwrap_or_default();
            sets.naming = Some((set, name));
        }
        COPY => {
            sets.clipboard = sets.get(set).cloned();
            stack.pop();
        }
        PASTE if sets.clipboard.is_some() => ask(stack, EquipSetAsk::Paste),
        PASTE => {}
        DELETE => ask(stack, EquipSetAsk::Delete),
        USE_CURRENT => ask(stack, EquipSetAsk::UseCurrent),
        EQUIP => {
            if let Some(chosen) = sets.get(set).cloned() {
                if sets.admit_equip(send.now) {
                    equip_set(&chosen, set, scene_state, send, true);
                }
            }
            stack.pop();
        }
        // Style Lock: an empty set only returns to the list.
        STYLE_LOCK => {
            stack.pop();
            if sets.get(set).is_some_and(|s| !s.is_empty()) {
                return Handled::LockStyle(set);
            }
        }
        _ => {}
    }
    Handled::Claimed
}

fn answer_yes(sets: &mut EquipmentSets, scene_state: &SceneState, set: u8, ask: EquipSetAsk) {
    match ask {
        EquipSetAsk::Paste => {
            sets.paste(set);
        }
        EquipSetAsk::Delete => sets.delete(set),
        EquipSetAsk::UseCurrent => {
            let name = sets.get(set).map(|s| s.name.clone()).unwrap_or_default();
            sets.store(set, EquipSet::from_worn(name, &scene_state.snapshot));
        }
    }
}

/// Wear a stored set with one request for all its slots, as the reference
/// does. With `echo` it names each item it did not find, then prints the
/// reference's notice.
/// `/equipset N` calls this with `echo` only when the line asks for it.
pub(super) fn equip_set(
    chosen: &EquipSet,
    set: u8,
    scene_state: &mut SceneState,
    send: &Wear,
    echo: bool,
) {
    let plan = apply_plan(chosen, &scene_state.snapshot);
    // LSB rejects a zero count, and what the reference sends for a set with no
    // entry is not recorded.
    if !plan.entries.is_empty() {
        (send.send)(AgentCommand::EquipSet {
            entries: plan
                .entries
                .iter()
                .map(|entry| EquipSetEntry {
                    container_index: entry.index,
                    equip_slot: entry.equip_slot,
                    container: entry.container,
                })
                .collect(),
        });
    }
    if echo {
        for &item_no in &plan.missing {
            let name = send
                .items
                .and_then(|t| t.lookup(item_no))
                .map(|item| item.log_name)
                .filter(|name| !name.is_empty())
                .or_else(|| ffxi_vocab::item_names::lookup(item_no).map(str::to_owned))
                .unwrap_or_else(|| format!("item {item_no}"));
            scene_state.push_local_toast(not_found_line(name));
        }
        let notice = format!("Set #{} equipped.", u16::from(set) + 1);
        scene_state.push_local_toast(game_line(
            crate::view_native::command_surface::EQUIP_SET_NOTICE_CHAT_MODE,
            notice,
        ));
    }
}

/// "Unable to find the <item>." with the item name highlighted.
fn not_found_line(name: String) -> kuluu_snapshot::ChatLine {
    use kuluu_snapshot::{ChatSpan, ChatSpanKind};
    let spans = vec![
        ChatSpan {
            text: "Unable to find the ".into(),
            kind: ChatSpanKind::Text,
        },
        ChatSpan {
            text: name,
            kind: ChatSpanKind::Item,
        },
        ChatSpan {
            text: ".".into(),
            kind: ChatSpanKind::Text,
        },
    ];
    let mut line = game_line(
        crate::view_native::command_surface::ERROR_MESSAGE_CHAT_MODE,
        spans.iter().map(|s| s.text.as_str()).collect(),
    );
    line.spans = spans;
    line
}

fn game_line(log_mode: u8, text: String) -> kuluu_snapshot::ChatLine {
    kuluu_snapshot::ChatLine {
        channel: kuluu_snapshot::ChatChannel::GameMessage {
            log_mode: Some(log_mode),
        },
        text,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app_at(kind: MenuKind) -> App {
        app_with_commands(kind).0
    }

    fn app_with_commands(kind: MenuKind) -> (App, tokio::sync::mpsc::Receiver<AgentCommand>) {
        let (cmd_tx, cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(32);
        let mut app = super::super::cs_input_lock_tests::gate_app(cmd_tx);
        app.insert_resource(WorldKeyClaims::default());
        app.init_resource::<kuluu_render::hud::menu::DynamicMenu>();
        app.add_message::<kuluu_render::hud::menu::MenuRowActivated>();
        app.insert_resource(EquipmentSets::for_char(1));
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Macros);
        stack.push(MenuKind::EquipSets { page: 0 });
        if kind != (MenuKind::EquipSets { page: 0 }) {
            stack.push(kind);
        }
        app.insert_resource(InputMode::Menu(stack));
        app.add_systems(
            Update,
            (
                take_checked_pieces,
                equip_set_input_system,
                forget_closed_editor,
            )
                .chain()
                .before(text_input_system),
        );
        (app, cmd_rx)
    }

    fn tap(app: &mut App, key: Key) {
        app.world_mut()
            .resource_mut::<Messages<KeyboardInput>>()
            .write(KeyboardInput {
                key_code: KeyCode::Enter,
                logical_key: key,
                state: ButtonState::Pressed,
                text: None,
                repeat: false,
                window: Entity::PLACEHOLDER,
            });
        app.update();
    }

    fn top(app: &App) -> (MenuKind, usize) {
        match app.world().resource::<InputMode>() {
            InputMode::Menu(stack) => stack.current().map(|l| (l.kind, l.cursor)).unwrap(),
            other => panic!("{other:?}"),
        }
    }

    fn sets(app: &App) -> &EquipmentSets {
        app.world().resource::<EquipmentSets>()
    }

    fn options_row(app: &mut App, row: usize) {
        if let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() {
            stack.current_mut().unwrap().cursor = row;
        }
    }

    #[test]
    fn a_set_row_opens_its_options_and_edit_opens_the_grid() {
        let mut app = app_at(MenuKind::EquipSets { page: 0 });
        if let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() {
            stack.current_mut().unwrap().cursor = 2;
        }
        tap(&mut app, Key::Enter);
        assert_eq!(top(&app), (MenuKind::EquipSetOptions { set: 2 }, 0));
        tap(&mut app, Key::Enter);
        assert_eq!(top(&app), (MenuKind::EquipSetEdit { set: 2 }, 0));
        tap(&mut app, Key::ArrowRight);
        tap(&mut app, Key::Enter);
        assert_eq!(top(&app), (MenuKind::EquipSetPiece { set: 2, slot: 1 }, 0));
        tap(&mut app, Key::ArrowDown);
        tap(&mut app, Key::Enter);
        assert_eq!(top(&app), (MenuKind::EquipSetEdit { set: 2 }, 1));
        assert_eq!(sets(&app).get(2).unwrap().pieces[1], SetPiece::Remove);
    }

    #[test]
    fn delete_asks_with_the_cursor_on_no() {
        let mut app = app_at(MenuKind::EquipSetOptions { set: 0 });
        app.world_mut()
            .resource_mut::<EquipmentSets>()
            .set_piece(0, 4, SetPiece::Remove);
        options_row(&mut app, DELETE);
        tap(&mut app, Key::Enter);
        assert_eq!(
            top(&app),
            (
                MenuKind::EquipSetConfirm {
                    set: 0,
                    ask: EquipSetAsk::Delete
                },
                1
            )
        );
        tap(&mut app, Key::Enter);
        assert_eq!(top(&app).0, MenuKind::EquipSets { page: 0 });
        assert!(!sets(&app).get(0).unwrap().is_empty());
        options_row(&mut app, 0);
        tap(&mut app, Key::Enter);
        options_row(&mut app, DELETE);
        tap(&mut app, Key::Enter);
        tap(&mut app, Key::ArrowUp);
        tap(&mut app, Key::ArrowDown);
        assert_eq!(top(&app).1, 1, "Up and Down do nothing");
        tap(&mut app, Key::ArrowLeft);
        tap(&mut app, Key::Enter);
        assert!(sets(&app).get(0).unwrap().is_empty());
    }

    #[test]
    fn paste_waits_for_a_copy() {
        let mut app = app_at(MenuKind::EquipSetOptions { set: 1 });
        options_row(&mut app, PASTE);
        tap(&mut app, Key::Enter);
        assert_eq!(top(&app).0, MenuKind::EquipSetOptions { set: 1 });
        options_row(&mut app, COPY);
        tap(&mut app, Key::Enter);
        assert_eq!(top(&app).0, MenuKind::EquipSets { page: 0 });
        assert!(sets(&app).clipboard.is_some());
    }

    #[test]
    fn change_name_types_on_the_row() {
        let mut app = app_at(MenuKind::EquipSetOptions { set: 0 });
        options_row(&mut app, CHANGE_NAME);
        tap(&mut app, Key::Enter);
        assert_eq!(top(&app).0, MenuKind::EquipSets { page: 0 });
        assert_eq!(sets(&app).row_label(0), "Set001_");
        for c in "Heal and more than fits".chars() {
            tap(&mut app, Key::Character(c.to_string().into()));
        }
        assert_eq!(sets(&app).row_label(0), "Set001Heal and _");
        tap(&mut app, Key::Enter);
        assert_eq!(sets(&app).get(0).unwrap().name, "Set001Heal and ");
        assert_eq!(top(&app).0, MenuKind::EquipSets { page: 0 });
    }

    #[test]
    fn escape_stores_the_typed_set_name() {
        let mut app = app_at(MenuKind::EquipSets { page: 0 });
        for (typed, stored) in [("Set001ABC", "Set001ABC"), ("", "Set001")] {
            app.world_mut().resource_mut::<EquipmentSets>().naming = Some((0, typed.into()));
            tap(&mut app, Key::Escape);
            let sets = app.world().resource::<EquipmentSets>();
            assert_eq!(sets.naming, None);
            assert_eq!(sets.get(0).unwrap().name, stored);
            assert_eq!(top(&app).0, MenuKind::EquipSets { page: 0 });
        }
    }

    #[test]
    fn a_row_click_opens_that_sets_options() {
        let mut app = app_at(MenuKind::EquipSets { page: 0 });
        app.world_mut()
            .resource_mut::<Messages<kuluu_render::hud::menu::MenuRowActivated>>()
            .write(kuluu_render::hud::menu::MenuRowActivated {
                slot: 3,
                provider: None,
            });
        app.update();
        assert_eq!(top(&app), (MenuKind::EquipSetOptions { set: 3 }, 0));
    }

    #[test]
    fn equip_on_an_empty_set_prints_the_notice() {
        let mut app = app_at(MenuKind::EquipSetOptions { set: 4 });
        options_row(&mut app, EQUIP);
        tap(&mut app, Key::Enter);
        assert_eq!(top(&app).0, MenuKind::EquipSets { page: 0 });
        let state = app.world().resource::<SceneState>();
        let text = format!("{:?}", state.local_toasts);
        assert!(text.contains("Set #5 equipped."), "{text}");
    }

    #[test]
    fn equip_on_a_two_slot_set_sends_one_request() {
        let (mut app, mut rx) = app_with_commands(MenuKind::EquipSetOptions { set: 0 });
        let mut set = EquipSet::blank(0);
        set.pieces[1] = SetPiece::Remove;
        set.pieces[2] = SetPiece::Remove;
        app.world_mut()
            .resource_mut::<EquipmentSets>()
            .store(0, set);
        options_row(&mut app, EQUIP);
        tap(&mut app, Key::Enter);
        match rx.try_recv() {
            Ok(AgentCommand::EquipSet { entries }) => assert_eq!(
                entries.iter().map(|e| e.equip_slot).collect::<Vec<_>>(),
                [1, 2]
            ),
            other => panic!("{other:?}"),
        }
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn a_second_equip_inside_the_hold_off_is_ignored() {
        let (mut app, mut rx) = app_with_commands(MenuKind::EquipSetOptions { set: 0 });
        app.init_resource::<Time<Real>>();
        app.world_mut()
            .resource_mut::<EquipmentSets>()
            .set_piece(0, 1, SetPiece::Remove);
        options_row(&mut app, EQUIP);
        tap(&mut app, Key::Enter);
        options_row(&mut app, 0);
        tap(&mut app, Key::Enter);
        options_row(&mut app, EQUIP);
        tap(&mut app, Key::Enter);
        assert!(matches!(rx.try_recv(), Ok(AgentCommand::EquipSet { .. })));
        assert!(rx.try_recv().is_err());
        assert_eq!(top(&app).0, MenuKind::EquipSets { page: 0 });
        let state = app.world().resource::<SceneState>();
        assert_eq!(state.local_toasts.len(), 1, "no line for the ignored one");
    }

    #[test]
    fn style_lock_on_a_filled_set_sends_the_set_and_keeps_the_list_open() {
        let (mut app, mut rx) = app_with_commands(MenuKind::EquipSetOptions { set: 0 });
        app.init_resource::<StyleLockState>();
        let mut set = EquipSet::blank(0);
        set.pieces[0] = SetPiece::Item {
            item_no: 18863,
            container: 0,
            index: 17,
        };
        app.world_mut()
            .resource_mut::<EquipmentSets>()
            .store(0, set.clone());
        options_row(&mut app, STYLE_LOCK);
        tap(&mut app, Key::Enter);
        assert_eq!(top(&app).0, MenuKind::EquipSets { page: 0 });
        match rx.try_recv() {
            Ok(AgentCommand::StyleLockSet { items, from_menu }) => {
                assert!(from_menu);
                assert_eq!(items, super::super::slash_apply::style_items(&set));
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(app.world().resource::<StyleLockState>().on(), Some(true));
    }

    #[test]
    fn style_lock_waits_for_the_last_typed_change() {
        let (mut app, mut rx) = app_with_commands(MenuKind::EquipSetOptions { set: 0 });
        let mut wait = StyleLockWait::default();
        assert!(wait.admit(StyleLockMode::Off, std::time::Duration::ZERO));
        app.init_resource::<Time<Real>>()
            .init_resource::<StyleLockState>()
            .insert_resource(wait)
            .add_message::<CommandFeedbackEmitted>();
        app.world_mut()
            .resource_mut::<EquipmentSets>()
            .set_piece(0, 1, SetPiece::Remove);
        options_row(&mut app, STYLE_LOCK);
        tap(&mut app, Key::Enter);
        assert_eq!(top(&app).0, MenuKind::EquipSets { page: 0 });
        assert!(rx.try_recv().is_err());
        assert_eq!(app.world().resource::<StyleLockState>().on(), None);
        assert!(app.world().resource::<SceneState>().local_toasts.is_empty());
        let lines: Vec<_> = app
            .world_mut()
            .resource_mut::<bevy::ecs::message::Messages<CommandFeedbackEmitted>>()
            .drain()
            .map(|emitted| emitted.0)
            .collect();
        assert_eq!(
            lines,
            [CommandFeedback::game_message(
                MessageResource::Errors,
                error_message::WAIT_BEFORE_REPEATING
            )]
        );
    }

    #[test]
    fn style_lock_on_an_empty_set_sends_nothing() {
        let (mut app, mut rx) = app_with_commands(MenuKind::EquipSetOptions { set: 4 });
        options_row(&mut app, STYLE_LOCK);
        tap(&mut app, Key::Enter);
        assert_eq!(top(&app).0, MenuKind::EquipSets { page: 0 });
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn the_style_lock_notice_numbers_the_set_from_one() {
        let mut scene = SceneState::default();
        let send = |_: AgentCommand| {};
        let wear = Wear {
            send: &send,
            items: None,
            now: None,
        };
        lock_style(
            &EquipSet::blank(2),
            2,
            Some("Appearance locked to equipment set %d."),
            &mut scene,
            &wear,
        );
        let line = &scene.local_toasts[0];
        assert_eq!(line.text, "Appearance locked to equipment set 3.");
        assert_eq!(
            line.channel,
            kuluu_snapshot::ChatChannel::GameMessage {
                log_mode: Some(202)
            }
        );
    }

    #[test]
    fn a_missing_piece_is_named_before_the_notice() {
        let mut app = app_at(MenuKind::EquipSetOptions { set: 0 });
        let mut set = EquipSet::blank(0);
        set.pieces[0] = SetPiece::Item {
            item_no: 16534,
            container: 0,
            index: 5,
        };
        app.world_mut()
            .resource_mut::<EquipmentSets>()
            .store(0, set);
        options_row(&mut app, EQUIP);
        tap(&mut app, Key::Enter);
        let state = app.world().resource::<SceneState>();
        let lines: Vec<&str> = state.local_toasts.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(lines[0].starts_with("Unable to find the "), "{lines:?}");
        assert_eq!(lines[1], "Set #1 equipped.");
        let first = &state.local_toasts[0];
        assert_eq!(first.spans[1].kind, kuluu_snapshot::ChatSpanKind::Item);
    }

    /// Holds one item of `item_no` at `index` of bag `container`.
    fn hold(app: &mut App, container: u8, index: u8, item_no: u16) {
        let item = serde_json::from_value(serde_json::json!({
            "container": container, "index": index, "item_no": item_no, "quantity": 1
        }))
        .unwrap();
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .containers
            .push(kuluu_snapshot::ContainerView {
                id: container,
                capacity: 80,
                items: vec![item],
            });
    }

    const BRONZE_DAGGER: u16 = 16448;
    const BRASS_DAGGER: u16 = 16449;
    const MOG_WARDROBE: u8 = ffxi_proto::map::container::LOC_WARDROBE;
    /// The Mog Wardrobe row of the container list, from Inventory at 0.
    const WARDROBE_ROW: usize = 8;

    /// The grid of set 3, its cursor on Main, then Enter: the Main piece list.
    fn main_piece_list(app: &mut App) -> (MenuKind, usize) {
        tap(app, Key::Enter);
        top(app)
    }

    fn downs(app: &mut App, taps: usize) {
        for _ in 0..taps {
            tap(app, Key::ArrowDown);
        }
    }

    fn main_piece(app: &App) -> SetPiece {
        sets(app).get(2).unwrap().pieces[0]
    }

    /// The piece the last check request asked about, with its slot.
    fn asked(rx: &mut tokio::sync::mpsc::Receiver<AgentCommand>) -> Option<(u8, SetPiece)> {
        std::iter::from_fn(|| rx.try_recv().ok())
            .filter_map(|command| match command {
                AgentCommand::CheckEquipSetPiece {
                    equip_slot, piece, ..
                } => Some((equip_slot, piece)),
                _ => None,
            })
            .last()
    }

    fn answer(app: &mut App, pieces: [SetPiece; 16]) {
        app.world_mut()
            .resource_mut::<EventLog>()
            .push(ViewerEvent::EquipSetChecked { pieces });
        app.update();
    }

    /// Asks about the bronze dagger at index 1 for the Main slot of set 3.
    fn ask_about_a_dagger(app: &mut App) -> SetPiece {
        hold(app, 0, 1, BRONZE_DAGGER);
        main_piece_list(app);
        downs(app, 3);
        tap(app, Key::Enter);
        SetPiece::Item {
            item_no: BRONZE_DAGGER,
            container: 0,
            index: 1,
        }
    }

    #[test]
    fn a_chosen_item_enters_the_set_with_the_servers_answer() {
        let (mut app, mut rx) = app_with_commands(MenuKind::EquipSetEdit { set: 2 });
        let dagger = ask_about_a_dagger(&mut app);
        assert_eq!(asked(&mut rx), Some((0, dagger)));
        assert_eq!(main_piece(&app), SetPiece::Keep, "not before the answer");
        let mut pieces = [SetPiece::Keep; 16];
        pieces[0] = dagger;
        answer(&mut app, pieces);
        assert_eq!(main_piece(&app), dagger);
        app.world_mut()
            .resource_mut::<EquipmentSets>()
            .set_piece(2, 0, SetPiece::Remove);
        app.update();
        assert_eq!(main_piece(&app), SetPiece::Remove, "one answer acts once");
    }

    fn window_key(app: &mut App) {
        let key = [Key::Character("f".into()), Key::Character("+".into())]
            .into_iter()
            .find(|key| {
                let bindings = app.world().resource::<Bindings>();
                bindings.matches_logical(Action::SelectActiveWindow, key)
            })
            .expect("the window key is bound");
        tap(app, key);
    }

    fn piece_first(app: &App) -> Option<PieceFirst> {
        sets(app).editor.piece_first
    }

    #[test]
    fn the_window_key_puts_the_piece_before_the_slot() {
        let edit = MenuKind::EquipSetEdit { set: 2 };
        let (mut app, mut rx) = app_with_commands(edit);
        hold(&mut app, 0, 1, BRONZE_DAGGER);
        tap(&mut app, Key::ArrowDown);
        window_key(&mut app);
        assert_eq!(piece_first(&app), Some(PieceFirst::default()));
        downs(&mut app, 3);
        assert_eq!(piece_first(&app).unwrap().cursor, 3);
        assert_ne!(top(&app).1, 0, "the grid cursor stays");
        tap(&mut app, Key::Enter);
        let dagger = SetPiece::Item {
            item_no: BRONZE_DAGGER,
            container: 0,
            index: 1,
        };
        assert_eq!(piece_first(&app).unwrap().waiting, Some(dagger));
        assert_eq!(top(&app), (edit, 0), "the first slot that takes it");
        assert_eq!(asked(&mut rx), None);

        window_key(&mut app);
        assert_eq!(piece_first(&app).unwrap().waiting, Some(dagger));
        tap(&mut app, Key::ArrowDown);
        assert_eq!(top(&app).1, 0);
        tap(&mut app, Key::ArrowRight);
        assert_eq!(top(&app).1, 1);
        tap(&mut app, Key::ArrowRight);
        assert_eq!(top(&app).1, 0, "only Main and Sub take a dagger");
        tap(&mut app, Key::ArrowLeft);
        tap(&mut app, Key::Enter);
        assert_eq!(asked(&mut rx), Some((1, dagger)));
        let after = piece_first(&app).unwrap();
        assert_eq!((after.cursor, after.waiting), (3, None));

        window_key(&mut app);
        assert_eq!(piece_first(&app), None);
        assert_eq!(top(&app).0, edit);

        window_key(&mut app);
        let again = piece_first(&app).unwrap();
        assert_eq!((again.cursor, again.waiting), (3, None), "the row it left");
    }

    #[test]
    fn the_piece_first_order_starts_on_the_row_and_page_of_the_last_slot_list() {
        let mut app = app_at(MenuKind::EquipSetEdit { set: 2 });
        hold_eleven_daggers(&mut app);
        main_piece_list(&mut app);
        downs(&mut app, 10);
        tap(&mut app, Key::Escape);
        window_key(&mut app);
        assert_eq!(piece_first(&app).unwrap().cursor, 10);
        assert_eq!(sets(&app).piece_view.start, 1);
        tap(&mut app, Key::Escape);
        app.update();
        assert_eq!(sets(&app).editor.list_row, 0, "a closed window forgets it");
    }

    #[test]
    fn cancel_gives_up_the_waiting_piece_before_it_closes_the_window() {
        let edit = MenuKind::EquipSetEdit { set: 2 };
        let (mut app, _rx) = app_with_commands(edit);
        window_key(&mut app);
        downs(&mut app, 1);
        tap(&mut app, Key::Enter);
        assert_eq!(piece_first(&app).unwrap().waiting, Some(SetPiece::Remove));
        tap(&mut app, Key::Escape);
        assert_eq!(top(&app).0, edit);
        assert_eq!(piece_first(&app).unwrap().waiting, None);
        tap(&mut app, Key::Escape);
        assert_eq!(top(&app).0, MenuKind::EquipSets { page: 0 });
        app.update();
        assert_eq!(piece_first(&app), None);
    }

    #[test]
    fn a_refused_choice_plays_the_error_sound() {
        let (mut app, mut rx) = app_with_commands(MenuKind::EquipSetEdit { set: 2 });
        app.insert_resource(SystemSfxTable {
            ui_menu_error: Some(4),
            ..Default::default()
        });
        app.init_resource::<Time<Real>>();
        app.world_mut()
            .resource_mut::<Time<Real>>()
            .advance_by(std::time::Duration::from_secs(5));
        let errors = |app: &mut App| {
            app.world_mut()
                .resource_mut::<Messages<SfxEvent>>()
                .drain()
                .filter(|event| event.se_id == 4)
                .count()
        };
        ask_about_a_dagger(&mut app);
        assert!(asked(&mut rx).is_some());
        assert_eq!(errors(&mut app), 0);
        tap(&mut app, Key::Enter);
        downs(&mut app, 3);
        tap(&mut app, Key::Enter);
        assert_eq!(asked(&mut rx), None, "a choice inside the hold-off");
        assert_eq!(errors(&mut app), 1);
    }

    #[test]
    fn an_answer_after_the_editor_closed_changes_no_set() {
        let (mut app, _rx) = app_with_commands(MenuKind::EquipSetEdit { set: 2 });
        ask_about_a_dagger(&mut app);
        tap(&mut app, Key::Escape);
        assert_eq!(top(&app).0, MenuKind::EquipSets { page: 0 });
        answer(&mut app, [SetPiece::Remove; 16]);
        assert!(sets(&app).iter().all(EquipSet::is_empty));
    }

    #[test]
    fn enter_on_storage_options_opens_a_level_and_escape_returns_to_the_row() {
        let mut app = app_at(MenuKind::EquipSetEdit { set: 2 });
        let list = main_piece_list(&mut app);
        assert_eq!(list, (MenuKind::EquipSetPiece { set: 2, slot: 0 }, 0));
        tap(&mut app, Key::Enter);
        assert_ne!(top(&app).0, list.0, "the container list is a level above");
        assert_eq!(top(&app).1, 0, "it opens on Inventory");
        tap(&mut app, Key::Escape);
        assert_eq!(top(&app), list);
    }

    #[test]
    fn choosing_a_container_lists_its_pieces_for_the_slot() {
        let (mut app, mut rx) = app_with_commands(MenuKind::EquipSetEdit { set: 2 });
        hold(&mut app, 0, 1, BRONZE_DAGGER);
        hold(&mut app, MOG_WARDROBE, 2, BRASS_DAGGER);
        let list = main_piece_list(&mut app);
        tap(&mut app, Key::Enter);
        downs(&mut app, WARDROBE_ROW);
        tap(&mut app, Key::Enter);
        assert_eq!(top(&app), list, "back on Storage Options");
        downs(&mut app, 3);
        tap(&mut app, Key::Enter);
        assert_eq!(
            asked(&mut rx).map(|(_, piece)| piece),
            Some(SetPiece::Item {
                item_no: BRASS_DAGGER,
                container: MOG_WARDROBE,
                index: 2
            })
        );
    }

    #[test]
    fn a_slot_list_opened_again_goes_back_to_inventory() {
        let (mut app, mut rx) = app_with_commands(MenuKind::EquipSetEdit { set: 2 });
        hold(&mut app, 0, 1, BRONZE_DAGGER);
        hold(&mut app, MOG_WARDROBE, 2, BRASS_DAGGER);
        main_piece_list(&mut app);
        tap(&mut app, Key::Enter);
        downs(&mut app, WARDROBE_ROW);
        tap(&mut app, Key::Enter);
        tap(&mut app, Key::Escape);
        main_piece_list(&mut app);
        downs(&mut app, 3);
        tap(&mut app, Key::Enter);
        assert_eq!(
            asked(&mut rx).map(|(_, piece)| piece),
            Some(SetPiece::Item {
                item_no: BRONZE_DAGGER,
                container: 0,
                index: 1
            })
        );
    }

    #[test]
    fn right_jumps_to_the_last_row_and_left_to_storage_options() {
        let mut app = app_at(MenuKind::EquipSetEdit { set: 2 });
        hold(&mut app, 0, 1, BRONZE_DAGGER);
        let list = main_piece_list(&mut app);
        tap(&mut app, Key::ArrowRight);
        assert_eq!(top(&app), (list.0, 3), "Right opens no container list");
        tap(&mut app, Key::ArrowLeft);
        assert_eq!(top(&app), list);
    }

    #[test]
    fn the_piece_list_does_not_wrap() {
        let mut app = app_at(MenuKind::EquipSetEdit { set: 2 });
        let list = main_piece_list(&mut app);
        tap(&mut app, Key::ArrowUp);
        assert_eq!(top(&app), list);
        downs(&mut app, 5);
        assert_eq!(top(&app), (list.0, 2), "Keep same piece. is the last row");
    }

    #[test]
    fn a_slot_list_holds_inventory_items_only() {
        let mut app = app_at(MenuKind::EquipSetEdit { set: 2 });
        hold(&mut app, MOG_WARDROBE, 2, BRASS_DAGGER);
        main_piece_list(&mut app);
        downs(&mut app, 3);
        tap(&mut app, Key::Enter);
        assert_eq!(main_piece(&app), SetPiece::Keep);
    }

    #[test]
    fn the_edit_window_forgets_its_container_and_order_when_it_closes() {
        let mut app = app_at(MenuKind::EquipSetEdit { set: 2 });
        main_piece_list(&mut app);
        tap(&mut app, Key::Enter);
        downs(&mut app, WARDROBE_ROW);
        tap(&mut app, Key::Enter);
        tap(&mut app, Key::Escape);
        assert_eq!(
            sets(&app).editor,
            kuluu_render::hud::equip_set::EditList {
                container: MOG_WARDROBE,
                sorted: true,
                ..Default::default()
            },
            "the grid keeps the last list"
        );
        tap(&mut app, Key::Escape);
        app.update();
        assert_eq!(sets(&app).editor, Default::default());
    }

    const MOG_SAFE_ROW: usize = 1;
    const WARDROBE2_ROW: usize = 9;

    fn right(app: &mut App) -> (usize, usize) {
        tap(app, Key::ArrowRight);
        (top(app).1, sets(app).piece_view.start)
    }

    fn left(app: &mut App) -> (usize, usize) {
        tap(app, Key::ArrowLeft);
        (top(app).1, sets(app).piece_view.start)
    }

    /// Eleven daggers, so the Main list has fourteen entries with Storage
    /// Options, Remove and Keep.
    fn hold_eleven_daggers(app: &mut App) {
        let items = (1..=11u8)
            .map(|index| {
                serde_json::from_value(serde_json::json!({
                    "container": 0, "index": index, "item_no": BRONZE_DAGGER, "quantity": 1
                }))
                .unwrap()
            })
            .collect();
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .containers
            .push(kuluu_snapshot::ContainerView {
                id: 0,
                capacity: 80,
                items,
            });
    }

    #[test]
    fn the_container_list_wraps_and_ignores_left_and_right() {
        let mut app = app_at(MenuKind::EquipSetEdit { set: 2 });
        main_piece_list(&mut app);
        tap(&mut app, Key::Enter);
        tap(&mut app, Key::ArrowUp);
        assert_eq!(top(&app).1, STORAGE_CHOICES.len() - 1);
        tap(&mut app, Key::ArrowDown);
        assert_eq!(top(&app).1, 0);
        downs(&mut app, 3);
        let at = top(&app);
        tap(&mut app, Key::ArrowLeft);
        assert_eq!(top(&app), at);
        tap(&mut app, Key::ArrowRight);
        assert_eq!(top(&app), at);
    }

    #[test]
    fn the_container_list_opens_on_the_container_now_listed() {
        let mut app = app_at(MenuKind::EquipSetEdit { set: 2 });
        main_piece_list(&mut app);
        tap(&mut app, Key::Enter);
        downs(&mut app, MOG_SAFE_ROW);
        tap(&mut app, Key::Enter);
        tap(&mut app, Key::Enter);
        assert_eq!(top(&app).1, MOG_SAFE_ROW);
        downs(&mut app, WARDROBE2_ROW - MOG_SAFE_ROW);
        tap(&mut app, Key::Enter);
        tap(&mut app, Key::Enter);
        assert_eq!(top(&app).1, WARDROBE2_ROW);
        downs(&mut app, 1);
        tap(&mut app, Key::Escape);
        tap(&mut app, Key::Enter);
        assert_eq!(top(&app).1, WARDROBE2_ROW, "Escape keeps the container");
    }

    #[test]
    fn left_and_right_page_a_long_piece_list_keeping_the_row() {
        let mut app = app_at(MenuKind::EquipSetEdit { set: 2 });
        hold_eleven_daggers(&mut app);
        main_piece_list(&mut app);
        downs(&mut app, 9);
        assert_eq!(right(&mut app), (13, 4), "one page, clamped to the end");
        assert_eq!(right(&mut app), (13, 4));
        assert_eq!(left(&mut app), (9, 0));
        assert_eq!(left(&mut app), (0, 0), "then the first entry");
        downs(&mut app, 2);
        assert_eq!(right(&mut app), (6, 4), "the cursor keeps its row");
        assert_eq!(right(&mut app), (13, 4), "then the last entry");
    }

    #[test]
    fn a_long_piece_list_scrolls_one_row_past_its_page() {
        let mut app = app_at(MenuKind::EquipSetEdit { set: 2 });
        hold_eleven_daggers(&mut app);
        main_piece_list(&mut app);
        downs(&mut app, 10);
        assert_eq!(sets(&app).piece_view.start, 1);
        tap(&mut app, Key::ArrowUp);
        assert_eq!((top(&app).1, sets(&app).piece_view.start), (9, 1));
        tap(&mut app, Key::Escape);
        main_piece_list(&mut app);
        assert_eq!(
            (top(&app).1, sets(&app).piece_view.start),
            (8, 0),
            "a list opens at its top, with the cursor on the line it had"
        );
        assert_eq!(sets(&app).editor.list_row, 8);
    }

    #[test]
    fn a_shorter_slot_list_takes_the_cursor_to_its_last_row() {
        let mut app = app_at(MenuKind::EquipSetEdit { set: 2 });
        hold(&mut app, 0, 1, BRONZE_DAGGER);
        main_piece_list(&mut app);
        downs(&mut app, 3);
        tap(&mut app, Key::Escape);
        tap(&mut app, Key::ArrowDown);
        tap(&mut app, Key::Enter);
        assert_eq!(top(&app).1, 2, "no dagger fits this slot");
    }

    #[test]
    fn a_slot_list_opens_on_the_container_of_the_piece_in_the_slot() {
        let mut app = app_at(MenuKind::EquipSetEdit { set: 2 });
        let held = SetPiece::Item {
            item_no: BRASS_DAGGER,
            container: MOG_WARDROBE,
            index: 2,
        };
        app.world_mut()
            .resource_mut::<EquipmentSets>()
            .set_piece(2, 0, held);
        main_piece_list(&mut app);
        assert_eq!(sets(&app).editor.container, MOG_WARDROBE);
        tap(&mut app, Key::Escape);
        tap(&mut app, Key::ArrowRight);
        tap(&mut app, Key::Enter);
        assert_eq!(sets(&app).editor.container, 0, "Keep opens Inventory");
    }
}
