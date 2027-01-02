use super::window_cues::{delivery_cues, WindowCues};
use super::*;
use kuluu_render::audio::{SfxEvent, SystemSfxTable};

/// Owns the delivery screen's mode synchronization, key routing, and logout
/// cleanup (kuluu-next-7m8.1). The session keeps box state and packet
/// sequencing; the HUD keeps presentation. Without this plugin the client
/// never enters `InputMode::DeliveryBox`.
pub struct DeliveryUiPlugin;

impl Plugin for DeliveryUiPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::AppPhase;
        app.init_resource::<kuluu_render::hud::delivery::DeliveryScreenState>()
            .init_resource::<kuluu_render::hud::delivery::DeliveryInventory>()
            .add_systems(
                Update,
                (
                    delivery_mode_sync_system
                        .after(super::dialog_mode_sync_system)
                        .before(super::bazaar_mode_sync_system),
                    delivery_input_system
                        .after(crate::view_native::input::handle_input_system)
                        .before(super::text_input_system),
                    follow_recipient_check_system.after(delivery_input_system),
                    sound_refusals_system,
                    publish_parcel_question.after(delivery_input_system),
                )
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_message::<crate::view_native::slash_commands::DeliveryBoxCommandIssued>()
            .add_message::<SfxEvent>()
            .add_message::<crate::view_native::command_feedback::CommandFeedbackEmitted>()
            .add_systems(
                Update,
                open_from_command
                    .after(super::text_input_system)
                    .before(crate::view_native::command_feedback::CommandFeedbackSet)
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(OnExit(AppPhase::InGame), close_delivery_screen);
    }
}

/// What a typed `/mailbox` or `/deliverybox` does.
#[derive(Debug, PartialEq)]
enum MailboxAnswer {
    /// Open the Delivery Box's receive window.
    Open,
    /// Print these lines in order.
    Refuse(Vec<crate::view_native::command_surface::CommandFeedback>),
}

/// The reference opened the receive window in the player's own Mog House,
/// printed the other-house line and then the command error in another
/// character's, and printed the command error elsewhere
/// (docs/storage-command-observations.json, section mog_house). A job choice
/// refuses the command for a time
/// (docs/charts/packet-request-bytes.md, Hold after a job choice).
fn mailbox_answer(
    snapshot: &kuluu_snapshot::SceneSnapshot,
    world_input: bool,
    line: &str,
) -> MailboxAnswer {
    use crate::view_native::command_surface::{error_message, CommandFeedback, MessageResource};
    if !world_input {
        return MailboxAnswer::Refuse(vec![CommandFeedback::game_message(
            MessageResource::Errors,
            error_message::CLOSE_OPEN_WINDOW,
        )]);
    }
    let error = CommandFeedback::CommandError {
        echo: line.to_owned(),
    };
    if snapshot.self_house_record_pending() {
        return MailboxAnswer::Refuse(vec![error]);
    }
    if snapshot.self_in_another_mog_house() {
        return MailboxAnswer::Refuse(vec![
            CommandFeedback::game_message(
                MessageResource::Errors,
                error_message::ANOTHER_MOG_HOUSE,
            ),
            error,
        ]);
    }
    if snapshot.self_in_mog_house() && !snapshot.moogle_menu_held {
        MailboxAnswer::Open
    } else {
        MailboxAnswer::Refuse(vec![error])
    }
}

/// Answers a typed Delivery Box command by asking the server to open the
/// receive box; the server-owned box then drives the delivery screen.
fn open_from_command(
    mut issued: MessageReader<crate::view_native::slash_commands::DeliveryBoxCommandIssued>,
    scene: Res<SceneState>,
    mode: Res<InputMode>,
    cmd_tx: Res<CommandTx>,
    mut feedback: MessageWriter<crate::view_native::command_feedback::CommandFeedbackEmitted>,
) {
    for request in issued.read() {
        match mailbox_answer(&scene.snapshot, mode.at_base(), &request.line) {
            MailboxAnswer::Open => {
                let _ = cmd_tx.0.try_send(AgentCommand::DeliveryBox {
                    op: kuluu_session::state::DeliveryBoxOp::PostOpen,
                });
            }
            MailboxAnswer::Refuse(lines) => {
                for line in lines {
                    feedback
                        .write(crate::view_native::command_feedback::CommandFeedbackEmitted(line));
                }
            }
        }
    }
}

/// Shows the open Return or Drop question in the shared Yes | No window, and
/// clears only a parcel question when it closes.
fn publish_parcel_question(
    screen: Res<kuluu_render::hud::delivery::DeliveryScreenState>,
    prompt: Option<ResMut<kuluu_render::hud::yes_no_prompt::YesNoPrompt>>,
    mut published: Local<bool>,
) {
    use kuluu_render::hud::delivery::ParcelQuestion;
    let Some(mut prompt) = prompt else {
        return;
    };
    let want = screen
        .parcel_prompt
        .map(|open| (open.question.text().to_owned(), open.choice));
    match want {
        Some(want) => {
            if prompt.0.as_ref() != Some(&want) {
                prompt.0 = Some(want);
            }
            *published = true;
        }
        // Linkshell asks "Dispose of this item?" too, so only a prompt this
        // system published is cleared.
        None if *published => {
            *published = false;
            if prompt
                .0
                .as_ref()
                .is_some_and(|(text, _)| ParcelQuestion::owns_text(text))
            {
                prompt.0 = None;
            }
        }
        None => {}
    }
}

/// Routes keys to the delivery screen while its mode is active. The cutscene
/// input lock keeps priority: those keys belong to `DialogUiPlugin`.
#[allow(clippy::too_many_arguments)]
fn delivery_input_system(
    mut events: KeyEventStreams,
    mode: Res<InputMode>,
    cutscene_mode: Res<kuluu_render::cutscene::CutsceneMode>,
    bindings: Res<Bindings>,
    cmd_tx: Res<CommandTx>,
    mut scene_state: ResMut<SceneState>,
    mut screen: ResMut<kuluu_render::hud::delivery::DeliveryScreenState>,
    inv: Res<kuluu_render::hud::delivery::DeliveryInventory>,
    mut cues: WindowCues,
) {
    let pad_synth: Vec<KeyboardInput> = events.pad.read().map(|e| e.0.clone()).collect();
    let keys = events.keyboard.read().chain(pad_synth.iter());
    if !matches!(*mode, InputMode::DeliveryBox)
        || (cutscene_mode.active && scene_state.snapshot.dialog.is_some())
    {
        return;
    }
    for ev in keys {
        if ev.state != ButtonState::Pressed {
            continue;
        }
        let before = screen.clone();
        let parcels = scene_state.snapshot.delivery_box.clone();
        let answer = handle_delivery_key(
            &ev.logical_key,
            &bindings,
            &mut screen,
            &mut scene_state,
            &inv,
            &cmd_tx.0,
        );
        if let Some(parcels) = parcels {
            cues.report(delivery_cues(
                &ev.logical_key,
                &bindings,
                &before,
                &screen,
                &parcels,
                &inv,
                answer == DeliveryKeyAnswer::Refused,
            ));
        }
    }
}

fn follow_recipient_check_system(
    state: Res<SceneState>,
    mut screen: ResMut<kuluu_render::hud::delivery::DeliveryScreenState>,
) {
    if screen.recipient_check.is_none() {
        return;
    }
    if let Some(d) = state.snapshot.delivery_box.as_ref() {
        screen.follow_recipient_check(d);
    }
}

/// Plays the menu error sound for each new refusal from the server.
fn sound_refusals_system(
    state: Res<SceneState>,
    sounds: Option<Res<SystemSfxTable>>,
    mut heard: Local<u32>,
    mut sfx: MessageWriter<SfxEvent>,
) {
    let sent = state
        .snapshot
        .delivery_box
        .as_ref()
        .map_or(0, |d| d.audible_refusals);
    if sent > *heard {
        play_error_sound(sounds.as_deref(), &mut sfx);
    }
    *heard = sent;
}

fn play_error_sound(table: Option<&SystemSfxTable>, sfx: &mut MessageWriter<SfxEvent>) {
    if let Some(se_id) = table.and_then(|table| table.ui_menu_error) {
        sfx.write(SfxEvent::new(se_id));
    }
}

/// Whether the delivery screen took a key or refused the name it was asked to check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DeliveryKeyAnswer {
    Handled,
    Refused,
}

/// A box left open across logout must not carry its screen into the next session.
fn close_delivery_screen(
    mut mode: ResMut<InputMode>,
    mut screen: ResMut<kuluu_render::hud::delivery::DeliveryScreenState>,
) {
    if matches!(*mode, InputMode::DeliveryBox) {
        *mode = InputMode::World;
    }
    screen.close();
}

/// Drive `InputMode` in lock-step with the server-owned delivery box: enter
/// `DeliveryBox` once the box is open (and no dialog is mid-transition), leave
/// on PostClose ack. Resets the transient screen state on each edge. A
/// Receive/Send switch keeps the mode, so the focus reset keys off the box as
/// well: the panels do not draw the same regions.
pub fn delivery_mode_sync_system(
    state: Res<SceneState>,
    mut mode: ResMut<InputMode>,
    mut screen: ResMut<kuluu_render::hud::delivery::DeliveryScreenState>,
) {
    let box_no = state.snapshot.delivery_box.as_ref().map(|d| d.box_no);
    let open = box_no.is_some();
    match (&*mode, open) {
        (InputMode::DeliveryBox, false) => {
            *mode = InputMode::World;
            screen.close();
        }
        // Enter the modal delivery mode whenever the server has a box open,
        // regardless of any dialog still settling — the box owns the screen and
        // suppresses world movement. The dialog panel hides itself when the box
        // is open (see `update_dialog_panel_system`).
        (m, true) if !matches!(m, InputMode::DeliveryBox) => {
            *mode = InputMode::DeliveryBox;
            screen.open(box_no.expect("open"));
        }
        _ => {}
    }
    if let (InputMode::DeliveryBox, Some(box_no)) = (&*mode, box_no) {
        if screen.box_no != Some(box_no) {
            screen.open(box_no);
        }
    }
}

fn wire_to_client_box(
    box_no: kuluu_snapshot::DeliveryBoxNo,
) -> kuluu_session::state::DeliveryBoxNo {
    match box_no {
        kuluu_snapshot::DeliveryBoxNo::Incoming => kuluu_session::state::DeliveryBoxNo::Incoming,
        kuluu_snapshot::DeliveryBoxNo::Outgoing => kuluu_session::state::DeliveryBoxNo::Outgoing,
    }
}

const RECIPIENT_NAME_MAX: usize = *kuluu_session::delivery_box::RECIPIENT_NAME_LENGTH.end();

/// The reference's log mode for the take line.
const TAKE_LINE_LOG_MODE: u8 = 121;

/// The system line for a staged item taken back out; `slot` is 0-based. The
/// reference colours an item's name and not a gil amount.
fn take_out_line(name: &str, gil: bool, slot: usize) -> kuluu_snapshot::ChatLine {
    use kuluu_snapshot::{ChatSpan, ChatSpanKind};
    let span = |text: String, kind| ChatSpan { text, kind };
    let spans = vec![
        span("You take the ".into(), ChatSpanKind::Text),
        span(
            name.to_string(),
            if gil {
                ChatSpanKind::Text
            } else {
                ChatSpanKind::Item
            },
        ),
        span(
            format!(" out of delivery slot {}.", slot + 1),
            ChatSpanKind::Text,
        ),
    ];
    let mut line =
        kuluu_render::snapshot::system_chat_line(spans.iter().map(|s| s.text.as_str()).collect());
    line.channel = kuluu_snapshot::ChatChannel::GameMessage {
        log_mode: Some(TAKE_LINE_LOG_MODE),
    };
    line.sender.clear();
    line.spans = spans;
    line
}

/// Keys for the quantity/gil spinner: Enter places the staged amount, Escape
/// returns to the grid slot the item list was entered from.
fn handle_spinner_key(
    key: &Key,
    bindings: &Bindings,
    screen: &mut kuluu_render::hud::delivery::DeliveryScreenState,
    send: &dyn Fn(kuluu_session::state::DeliveryBoxOp),
) {
    use kuluu_render::hud::delivery::DeliveryFocus;
    if bindings.matches_logical(Action::NavConfirm, key) {
        let binding = screen.selector.take().expect("selector present");
        let qty = binding.spinner.confirm();
        let inv_slot = binding.target.inventory_slot();
        let out_slot = binding.target.out_slot();
        screen.leave_item_list();
        screen.focus = DeliveryFocus::Slot(out_slot as usize);
        if qty > 0 {
            send(kuluu_session::state::DeliveryBoxOp::Set {
                slot: out_slot,
                inventory_slot: inv_slot,
                quantity: qty,
                recipient: String::new(),
            });
        }
    } else if bindings.matches_logical(Action::NavCancel, key) {
        // The reference returns from the quantity control to the grid slot,
        // not to the item list.
        screen.selector = None;
        screen.leave_item_list();
    } else if let Some(b) = screen.selector.as_mut() {
        // The item count steps by one. Left takes the whole stack and Right
        // goes back to 1
        // (docs/title-track-vanabout-cursor-delivery-count-observations-implement-084c-w248-20261225.json).
        let count = matches!(
            b.target,
            kuluu_render::hud::delivery::SpinnerTarget::ItemQty { .. }
        );
        if count && bindings.matches_logical(Action::NavLeft, key) {
            b.spinner.set_all();
        } else if count && bindings.matches_logical(Action::NavRight, key) {
            b.spinner.set_min();
        } else {
            spinner_nav(&mut b.spinner, key, bindings);
        }
    }
}

/// Keys for a Return or Drop question, the side-by-side `comyn` box: it moves
/// between Yes and No. Yes sends the action for that question; No and Escape
/// close it.
fn handle_parcel_question_key(
    key: &Key,
    bindings: &Bindings,
    screen: &mut kuluu_render::hud::delivery::DeliveryScreenState,
    send: &dyn Fn(kuluu_session::state::DeliveryBoxOp),
) {
    use kuluu_render::hud::delivery::{ParcelQuestion, QUESTION_NO, QUESTION_YES};
    let Some(mut open) = screen.parcel_prompt else {
        return;
    };
    let yes = open.choice == QUESTION_YES;
    let to = ConfirmShape::SideBySide.yes_after_key(yes, bindings, key);
    if to != yes {
        open.choice = if to { QUESTION_YES } else { QUESTION_NO };
        screen.parcel_prompt = Some(open);
    } else if bindings.matches_logical(Action::NavConfirm, key) {
        if open.choice == QUESTION_YES {
            let slot = screen.last_in_slot as u8;
            let op = match open.question {
                ParcelQuestion::Return => kuluu_session::state::DeliveryBoxOp::Reject { slot },
                ParcelQuestion::Drop => kuluu_session::state::DeliveryBoxOp::Clear {
                    box_no: kuluu_session::state::DeliveryBoxNo::Incoming,
                    slot,
                },
            };
            send(op);
            screen.leave_parcel_actions();
        } else {
            screen.parcel_prompt = None;
        }
    } else if bindings.matches_logical(Action::NavCancel, key) {
        screen.parcel_prompt = None;
    }
}

/// Keys for the recipient name entry. Enter and Escape end the edit and keep
/// the text; the OK button under the field checks the name.
fn handle_recipient_entry_key(
    key: &Key,
    bindings: &Bindings,
    screen: &mut kuluu_render::hud::delivery::DeliveryScreenState,
) {
    if bindings.matches_logical_outside_text(Action::NavConfirm, key)
        || bindings.matches_logical_outside_text(Action::NavCancel, key)
    {
        let name = screen
            .recipient_buf
            .take()
            .unwrap_or_default()
            .trim()
            .to_string();
        screen.recipient_draft = (!name.is_empty()).then_some(name);
        screen.recipient_check = None;
        return;
    }
    let Some(buf) = screen.recipient_buf.as_mut() else {
        return;
    };
    if matches!(key, Key::Backspace) {
        buf.pop();
    } else if matches!(key, Key::Space) {
        if buf.len() < RECIPIENT_NAME_MAX {
            buf.push(' ');
        }
    } else if let Key::Character(s) = key {
        for c in s.chars() {
            if !c.is_control() && buf.len() < RECIPIENT_NAME_MAX {
                buf.push(c);
            }
        }
    }
}

/// OK under the Recipient field. Observed: with a committed name it checks the
/// name, and the result moves the cursor (`follow_recipient_check`). With an
/// empty name, or one the reference would not send, it returns the cursor to
/// the field and keeps the text.
fn press_recipient_ok(
    screen: &mut kuluu_render::hud::delivery::DeliveryScreenState,
    recipient_ok: bool,
    recipient_checks: u32,
    send: &dyn Fn(kuluu_session::state::DeliveryBoxOp),
) -> DeliveryKeyAnswer {
    use kuluu_render::hud::delivery::DeliveryFocus;
    match screen.recipient_draft.clone() {
        Some(typed) => {
            let Some(name) = kuluu_session::delivery_box::recipient_name(&typed) else {
                screen.focus = DeliveryFocus::Recipient;
                return DeliveryKeyAnswer::Refused;
            };
            screen.begin_recipient_check(name.clone(), recipient_checks);
            send(kuluu_session::state::DeliveryBoxOp::Query { recipient: name });
        }
        // Not observed: OK again after a confirmed check.
        None if recipient_ok => screen.focus = DeliveryFocus::Slot(0),
        None => screen.focus = DeliveryFocus::Recipient,
    }
    DeliveryKeyAnswer::Handled
}

/// Keyboard handling for the dedicated delivery screen. Reads the snapshot +
/// `DeliveryScreenState` + deliverable inventory, drives focus/spinner/recipient
/// entry, and emits delivery `AgentCommand`s. Mode transitions are owned by
/// `delivery_mode_sync_system`, so this never changes `InputMode` directly.
pub(super) fn handle_delivery_key(
    key: &Key,
    bindings: &Bindings,
    screen: &mut kuluu_render::hud::delivery::DeliveryScreenState,
    scene_state: &mut SceneState,
    inv: &kuluu_render::hud::delivery::DeliveryInventory,
    cmd_tx: &Sender<AgentCommand>,
) -> DeliveryKeyAnswer {
    use kuluu_render::hud::delivery::{self, DeliveryCtx, DeliveryFocus};
    use kuluu_snapshot::{DeliveryBoxNo as WireBox, RecipientStatus};
    use DeliveryKeyAnswer::Handled;

    let Some(d) = scene_state.snapshot.delivery_box.clone() else {
        return Handled;
    };
    let gil = delivery::current_gil(&scene_state.snapshot);
    let outgoing = d.box_no == WireBox::Outgoing;
    let recipient_ok = matches!(d.recipient_status, RecipientStatus::Ok { .. });
    let recipient_checks = d.recipient_checks;
    screen.reclamp(inv.rows.len());
    let ctx = DeliveryCtx {
        box_no: d.box_no,
        inv_len: inv.rows.len(),
        recipient_ok,
    };
    let sent = ffxi_proto::map::pbx::stat::SENT;
    let send = |op: kuluu_session::state::DeliveryBoxOp| {
        let _ = cmd_tx.try_send(AgentCommand::DeliveryBox { op });
    };
    let close = || {
        let _ = cmd_tx.try_send(AgentCommand::DeliveryBox {
            op: kuluu_session::state::DeliveryBoxOp::PostClose {
                box_no: wire_to_client_box(d.box_no),
            },
        });
    };

    // 1. Active quantity/gil spinner.
    if screen.selector.is_some() {
        handle_spinner_key(key, bindings, screen, &send);
        return Handled;
    }

    // 2. Recipient text entry.
    if screen.recipient_buf.is_some() {
        handle_recipient_entry_key(key, bindings, screen);
        return Handled;
    }

    // 2a. A Return or Drop question owns every key while it is open.
    if screen.parcel_prompt.is_some() {
        handle_parcel_question_key(key, bindings, screen, &send);
        return Handled;
    }

    // 2b. Toggle Received/Send box (retail's in-window switch; same key as the
    // item-window bag tabs). Closes the current box and opens the other.
    // The retail switch is unverified here.
    if bindings.matches_logical(Action::SelectActiveWindow, key) {
        let _ = cmd_tx.try_send(AgentCommand::DeliveryBox {
            op: kuluu_session::state::DeliveryBoxOp::PostClose {
                box_no: wire_to_client_box(d.box_no),
            },
        });
        let other = if outgoing {
            kuluu_session::state::DeliveryBoxOp::PostOpen
        } else {
            kuluu_session::state::DeliveryBoxOp::DeliOpen
        };
        let _ = cmd_tx.try_send(AgentCommand::DeliveryBox { op: other });
        return Handled;
    }

    if bindings.matches_logical(Action::NavUp, key) {
        let from_recipient = screen.focus == DeliveryFocus::Recipient;
        delivery::focus_up(screen, &ctx);
        // The reference prints this on each entry into the grid while no
        // recipient is set.
        if from_recipient && !recipient_ok {
            push_system_chat_line(scene_state, delivery::CANCEL_DELIVERY_MODE_LINE.to_string());
        }
        return Handled;
    }
    if bindings.matches_logical(Action::NavDown, key) {
        delivery::focus_down(screen, &ctx);
        return Handled;
    }
    if bindings.matches_logical(Action::NavLeft, key) {
        delivery::focus_left(screen, &ctx);
        return Handled;
    }
    if bindings.matches_logical(Action::NavRight, key) {
        delivery::focus_right(screen, &ctx);
        return Handled;
    }
    // Esc unwinds one level: the item list to the slot it was entered from,
    // Take/Drop/Return to the grid. The Send grid
    // returns to the Recipient field, and the Recipient pane closes the box.
    // The Receive grid closes it.
    if bindings.matches_logical(Action::NavCancel, key) {
        match screen.focus {
            DeliveryFocus::TakeBtn | DeliveryFocus::DropBtn | DeliveryFocus::RejectBtn => {
                screen.leave_parcel_actions()
            }
            DeliveryFocus::CancelSentBtn => screen.leave_cancel_button(),
            DeliveryFocus::InvRow(_) => screen.leave_item_list(),
            DeliveryFocus::Slot(_)
            | DeliveryFocus::Gil
            | DeliveryFocus::SendOk
            | DeliveryFocus::GridCancel
                if outgoing =>
            {
                screen.leave_send_grid();
            }
            _ => close(),
        }
        return Handled;
    }
    if !bindings.matches_logical(Action::NavConfirm, key) {
        return Handled;
    }

    // NavConfirm dispatch by focused region.
    // While a check waits the reference reads no name entry.
    let checking = screen.recipient_check.is_some();
    let notice = |scene: &mut SceneState, msg: &str| {
        push_debug_chat_line(scene, format!("[delivery] {msg}"));
    };
    match screen.focus {
        DeliveryFocus::Recipient if checking => {}
        DeliveryFocus::Recipient => {
            let current = screen
                .recipient_draft
                .clone()
                .or_else(|| d.recipient.clone());
            screen.recipient_buf = Some(current.unwrap_or_default());
        }
        DeliveryFocus::Slot(i) if outgoing => match d.slots.get(i).and_then(|c| c.as_ref()) {
            // With no recipient the reference shows no change.
            None if !recipient_ok => {}
            None => {
                if inv.rows.is_empty() {
                    notice(scene_state, "No deliverable items.");
                } else {
                    screen.enter_item_list(i, inv.rows.len());
                }
            }
            Some(item) if item.stat == sent => screen.offer_cancel(i),
            // The reference takes a staged item back at once, with no prompt.
            // The server's Get reply prints no line for the Send box, so the
            // client prints it here.
            Some(item) => {
                send(kuluu_session::state::DeliveryBoxOp::Get {
                    box_no: kuluu_session::state::DeliveryBoxNo::Outgoing,
                    slot: i as u8,
                });
                let name = if item.item_no == delivery::GIL_ITEM_NO {
                    format!("{} gil", ffxi_vocab::gil::group_digits(item.quantity))
                } else {
                    inv.slot_log_names
                        .get(i)
                        .cloned()
                        .flatten()
                        .unwrap_or_else(|| format!("item #{}", item.item_no))
                };
                let gil = item.item_no == delivery::GIL_ITEM_NO;
                scene_state.push_local_toast(take_out_line(&name, gil, i));
            }
        },
        DeliveryFocus::Slot(i) => {
            if d.slots.get(i).and_then(|c| c.as_ref()).is_some() {
                screen.last_in_slot = i;
                screen.focus = DeliveryFocus::TakeBtn;
            }
        }
        DeliveryFocus::Gil => {
            if !recipient_ok {
                notice(scene_state, "Specify a recipient first.");
            } else {
                match delivery::first_free_slot(&d) {
                    Some(free) => screen.selector = delivery::begin_gil_stage(gil, Some(free)),
                    None => notice(scene_state, "The delivery box is full."),
                }
            }
        }
        DeliveryFocus::InvRow(i) => {
            // The slot the list was entered from may have filled from a server
            // update while it was open, and LSB drops a Set into an occupied
            // cell with no packet back.
            let target = screen
                .pick_slot
                .filter(|slot| d.slots.get(*slot).is_some_and(Option::is_none))
                .or_else(|| delivery::first_free_slot(&d));
            if !recipient_ok {
                notice(scene_state, "Specify a recipient first.");
            } else if let Some(row) = inv.rows.get(i).cloned() {
                // A dim (Ex) row takes Enter without a reply. A bright row
                // the server contract refuses, such as an equipped item,
                // still says why.
                match target {
                    _ if row.dim => {}
                    None => notice(scene_state, "The delivery box is full."),
                    Some(slot) if row.quantity <= 1 => {
                        screen.leave_item_list();
                        send(kuluu_session::state::DeliveryBoxOp::Set {
                            slot: slot as u8,
                            inventory_slot: row.inv_slot,
                            quantity: 1,
                            recipient: String::new(),
                        });
                    }
                    Some(slot) => {
                        screen.selector = delivery::begin_item_stage(&row, Some(slot));
                    }
                }
            }
        }
        // With no recipient the reference shows no change.
        DeliveryFocus::SendOk if !recipient_ok => {}
        DeliveryFocus::SendOk => {
            let staged: Vec<u8> = d
                .slots
                .iter()
                .enumerate()
                .filter_map(|(i, cell)| cell.as_ref().filter(|it| it.stat != sent).map(|_| i as u8))
                .collect();
            if staged.is_empty() {
                notice(scene_state, "Place an item in the delivery box first.");
            } else {
                for slot in staged {
                    send(kuluu_session::state::DeliveryBoxOp::Send { slot });
                }
                screen.focus = DeliveryFocus::Recipient;
                screen.resting_send_ok = true;
            }
        }
        DeliveryFocus::RecipientOk if checking => {}
        DeliveryFocus::RecipientOk => {
            return press_recipient_ok(screen, recipient_ok, recipient_checks, &send)
        }
        // The grid's Cancel has no observed action.
        DeliveryFocus::GridCancel => {}
        DeliveryFocus::CancelSentBtn => {
            let slot = screen.last_out_slot;
            // The recipient can take the parcel while the button is offered.
            if d.slots
                .get(slot)
                .and_then(Option::as_ref)
                .is_some_and(|item| item.stat == sent)
            {
                send(kuluu_session::state::DeliveryBoxOp::Cancel { slot: slot as u8 });
            }
            screen.leave_cancel_button();
        }
        DeliveryFocus::Exit => close(),
        DeliveryFocus::TakeBtn => {
            let _ = cmd_tx.try_send(AgentCommand::DeliveryTake {
                slot: screen.last_in_slot as u8,
            });
            screen.leave_parcel_actions();
        }
        // The reference asks "Dispose of this item?" before it disposes.
        DeliveryFocus::DropBtn => screen.ask_drop(),
        // The reference asks before it returns the parcel. A dimmed Return
        // (an auction-house parcel) consumes Enter as a no-op.
        DeliveryFocus::RejectBtn => {
            if !delivery::return_dimmed(&d, screen) {
                screen.ask_return();
            }
        }
    }
    Handled
}

#[cfg(test)]
mod plugin_tests {
    use super::*;
    use crate::view_native::AppPhase;
    use kuluu_render::hud::delivery::DeliveryScreenState;

    fn app(with_plugin: bool) -> (App, tokio::sync::mpsc::Receiver<AgentCommand>) {
        let (cmd_tx, cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(8);
        let mut app = super::super::cs_input_lock_tests::gate_app(cmd_tx);
        app.insert_resource(InputMode::World);
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<AppPhase>();
        if with_plugin {
            app.add_plugins(DeliveryUiPlugin);
        }
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::InGame);
        app.update();
        (app, cmd_rx)
    }

    fn open_outgoing_box(app: &mut App) {
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .delivery_box = Some(kuluu_snapshot::DeliveryBoxState {
            box_no: kuluu_snapshot::DeliveryBoxNo::Outgoing,
            ..Default::default()
        });
        app.update();
    }

    fn press(app: &mut App, key: Key) {
        app.world_mut()
            .resource_mut::<Messages<KeyboardInput>>()
            .write(KeyboardInput {
                key_code: bevy::input::keyboard::KeyCode::KeyA,
                logical_key: key,
                state: ButtonState::Pressed,
                text: None,
                repeat: false,
                window: Entity::PLACEHOLDER,
            });
        app.update();
    }

    fn drain(rx: &mut tokio::sync::mpsc::Receiver<AgentCommand>) -> Vec<AgentCommand> {
        std::iter::from_fn(|| rx.try_recv().ok()).collect()
    }

    /// One key reaches the delivery screen once: the plugin's system handles it
    /// and the shared text input dispatcher leaves it alone.
    #[test]
    fn plugin_is_the_single_delivery_key_owner() {
        let (mut app, mut rx) = app(true);
        open_outgoing_box(&mut app);
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::DeliveryBox
        ));
        app.world_mut()
            .resource_mut::<DeliveryScreenState>()
            .recipient_buf = Some(String::new());

        press(&mut app, Key::Character("abc".into()));
        assert_eq!(
            app.world()
                .resource::<DeliveryScreenState>()
                .recipient_buf
                .as_deref(),
            Some("abc")
        );
        press(&mut app, Key::Enter);
        assert!(drain(&mut rx).is_empty(), "Enter only commits the name");
        press(&mut app, Key::ArrowDown);
        press(&mut app, Key::Enter);
        let sent = drain(&mut rx);
        assert_eq!(sent.len(), 1, "one recipient query, got {sent:?}");
        assert!(matches!(
            &sent[0],
            AgentCommand::DeliveryBox {
                op: kuluu_session::state::DeliveryBoxOp::Query { recipient }
            } if recipient == "Abc"
        ));
    }

    /// The reference words no line for a refusal of the client's own, so it
    /// stays out of the baseline log.
    #[test]
    fn a_client_refusal_goes_to_the_debug_channel() {
        use kuluu_render::hud::delivery::DeliveryFocus;
        let (mut app, _rx) = app(true);
        open_outgoing_box(&mut app);
        app.world_mut().resource_mut::<DeliveryScreenState>().focus = DeliveryFocus::Gil;

        press(&mut app, Key::Enter);

        let toasts = &app.world().resource::<SceneState>().local_toasts;
        assert_eq!(
            toasts.last().map(|line| (line.text.as_str(), line.channel)),
            Some((
                "[delivery] Specify a recipient first.",
                kuluu_snapshot::ChatChannel::Debug
            ))
        );
    }

    /// Send box with no recipient: Up from the Recipient field enters the
    /// grid at slot 5 and prints the cancel-mode line; Escape returns to the
    /// field without closing, and Escape there closes the box.
    #[test]
    fn the_send_grid_is_entered_from_and_left_to_the_recipient_field() {
        use kuluu_render::hud::delivery::{DeliveryFocus, CANCEL_DELIVERY_MODE_LINE};
        let (mut app, mut rx) = app(true);
        open_outgoing_box(&mut app);
        let focus = |app: &App| app.world().resource::<DeliveryScreenState>().focus;
        assert_eq!(focus(&app), DeliveryFocus::Recipient);

        press(&mut app, Key::ArrowUp);
        assert_eq!(focus(&app), DeliveryFocus::Slot(4));
        let toasts = &app.world().resource::<SceneState>().local_toasts;
        assert_eq!(
            toasts.last().map(|line| line.text.as_str()),
            Some(CANCEL_DELIVERY_MODE_LINE)
        );

        press(&mut app, Key::Enter);
        assert_eq!(focus(&app), DeliveryFocus::Slot(4));
        press(&mut app, Key::Escape);
        assert_eq!(focus(&app), DeliveryFocus::Recipient);
        assert!(drain(&mut rx).is_empty());

        press(&mut app, Key::Escape);
        assert!(matches!(
            drain(&mut rx).as_slice(),
            [AgentCommand::DeliveryBox {
                op: kuluu_session::state::DeliveryBoxOp::PostClose { .. }
            }]
        ));
    }

    /// OK moves the cursor to slot 1 and sends the Query. The answer to that
    /// Query moves it again, also when no Pending snapshot came between: a
    /// refusal takes it back to the field with the typed name and the screen
    /// prints nothing. A confirmed name leaves the cursor on slot 1.
    #[test]
    fn the_recipient_check_result_moves_the_cursor() {
        use kuluu_render::hud::delivery::DeliveryFocus;
        use kuluu_snapshot::RecipientStatus;
        let (mut app, mut rx) = app(true);
        open_outgoing_box(&mut app);
        let focus = |app: &App| app.world().resource::<DeliveryScreenState>().focus;
        let publish = |app: &mut App, name: Option<&str>, status: RecipientStatus, answers| {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            let d = scene.snapshot.delivery_box.as_mut().unwrap();
            d.recipient = name.map(str::to_string);
            d.recipient_status = status;
            d.recipient_checks = answers;
            app.update();
        };
        let toasts = |app: &App| app.world().resource::<SceneState>().local_toasts.len();
        publish(&mut app, None, RecipientStatus::NoSuchChar, 1);
        press(&mut app, Key::Enter);
        press(&mut app, Key::Character("Bob".into()));
        press(&mut app, Key::Enter);
        press(&mut app, Key::ArrowDown);
        press(&mut app, Key::Enter);
        assert_eq!(drain(&mut rx).len(), 1);
        assert_eq!(focus(&app), DeliveryFocus::Slot(0), "OK moves to slot 1");
        let before = toasts(&app);

        // The earlier refusal does not count; the next answer does.
        publish(&mut app, None, RecipientStatus::NoSuchChar, 1);
        assert_eq!(focus(&app), DeliveryFocus::Slot(0));
        publish(&mut app, None, RecipientStatus::NoSuchChar, 2);
        assert_eq!(focus(&app), DeliveryFocus::Recipient);
        assert_eq!(toasts(&app), before, "a refusal prints no chat line");
        assert_eq!(
            app.world()
                .resource::<DeliveryScreenState>()
                .recipient_draft
                .as_deref(),
            Some("Bob"),
            "the typed name stays"
        );

        assert_eq!(
            app.world().resource::<DeliveryScreenState>().recipient_buf,
            None,
            "the name entry stays closed"
        );

        // OK again re-checks the kept name.
        press(&mut app, Key::ArrowDown);
        press(&mut app, Key::Enter);
        assert_eq!(drain(&mut rx).len(), 1);
        publish(&mut app, Some("Bob"), RecipientStatus::Pending, 2);
        publish(
            &mut app,
            Some("Bob"),
            RecipientStatus::Ok {
                same_account: false,
            },
            3,
        );
        assert_eq!(focus(&app), DeliveryFocus::Slot(0));
    }

    #[test]
    fn each_new_refusal_plays_the_menu_error_sound_once() {
        let (mut app, _rx) = app(true);
        app.insert_resource(SystemSfxTable {
            ui_menu_error: Some(4),
            ..Default::default()
        });
        open_outgoing_box(&mut app);
        let refuse = |app: &mut App, count| {
            app.world_mut().resource_mut::<Messages<SfxEvent>>().clear();
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene
                .snapshot
                .delivery_box
                .as_mut()
                .unwrap()
                .audible_refusals = count;
            app.update();
            app.update();
            app.world().resource::<Messages<SfxEvent>>().len()
        };
        assert_eq!(refuse(&mut app, 0), 0);
        assert_eq!(refuse(&mut app, 1), 1);
        assert_eq!(refuse(&mut app, 1), 0, "an old refusal is silent");
        assert_eq!(refuse(&mut app, 2), 1);
        // The next box counts from zero.
        open_outgoing_box(&mut app);
        assert_eq!(refuse(&mut app, 1), 1);
    }

    /// A name the reference would not send goes nowhere, and while a check
    /// waits neither the name entry nor OK is read.
    #[test]
    fn ok_refuses_a_bad_name_and_a_second_check() {
        use kuluu_render::hud::delivery::DeliveryFocus;
        let (mut app, mut rx) = app(true);
        open_outgoing_box(&mut app);
        let screen = |app: &App| app.world().resource::<DeliveryScreenState>().clone();
        press(&mut app, Key::Enter);
        press(&mut app, Key::Character("B0b".into()));
        press(&mut app, Key::Enter);
        press(&mut app, Key::ArrowDown);
        press(&mut app, Key::Enter);
        assert!(drain(&mut rx).is_empty());
        assert_eq!(screen(&app).focus, DeliveryFocus::Recipient);
        assert_eq!(screen(&app).recipient_buf, None);
        assert_eq!(screen(&app).recipient_draft.as_deref(), Some("B0b"));

        app.world_mut()
            .resource_mut::<DeliveryScreenState>()
            .recipient_draft = Some("bOB".into());
        press(&mut app, Key::ArrowDown);
        press(&mut app, Key::Enter);
        assert_eq!(drain(&mut rx).len(), 1);
        for focus in [DeliveryFocus::Recipient, DeliveryFocus::RecipientOk] {
            app.world_mut().resource_mut::<DeliveryScreenState>().focus = focus;
            press(&mut app, Key::Enter);
            assert_eq!(screen(&app).recipient_buf, None);
            assert_eq!(screen(&app).focus, focus);
        }
        assert!(drain(&mut rx).is_empty());
    }

    /// An empty name plus OK leaves the cursor on the field and prints nothing.
    #[test]
    fn ok_with_an_empty_name_stays_on_the_field() {
        use kuluu_render::hud::delivery::DeliveryFocus;
        let (mut app, mut rx) = app(true);
        open_outgoing_box(&mut app);
        press(&mut app, Key::ArrowDown);
        press(&mut app, Key::Enter);
        assert_eq!(
            app.world().resource::<DeliveryScreenState>().focus,
            DeliveryFocus::Recipient
        );
        assert!(drain(&mut rx).is_empty());
        assert!(app.world().resource::<SceneState>().local_toasts.is_empty());
    }

    fn stage_one_item_and_open_the_box(app: &mut App, qty: u32, ex: bool) {
        use kuluu_snapshot::{ContainerView, DeliverySlot, RecipientStatus};
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.containers.push(ContainerView {
                id: 0,
                capacity: 80,
                items: vec![kuluu_snapshot::InventoryItem {
                    container: 0,
                    index: 1,
                    item_no: 4096,
                    quantity: qty,
                    locked: false,
                    unselectable: false,
                    lock_flg: 0,
                    charges_remaining: None,
                    next_use_vana_ts: None,
                    use_delay_end_vana_ts: None,
                    ready: None,
                    bazaar_price: 0,
                }],
            });
            let d = scene.snapshot.delivery_box.as_mut().unwrap();
            d.recipient = Some("Bob".into());
            d.recipient_status = RecipientStatus::Ok {
                same_account: false,
            };
            d.slots = vec![None; 8];
        }
        let mut inv = app
            .world_mut()
            .resource_mut::<kuluu_render::hud::delivery::DeliveryInventory>();
        inv.rows = vec![kuluu_render::hud::delivery::InvRow {
            inv_slot: 1,
            item_no: 4096,
            quantity: qty,
            dim: ex,
            name: "Fire Crystal".into(),
        }];
        inv.slot_log_names = vec![Some("fire crystal".into()); 8];
        let _ = DeliverySlot::default();
        app.update();
    }

    /// Enter on a dim (Ex) row sends nothing and prints nothing. A count-1
    /// item places at once; a larger stack opens the quantity control.
    #[test]
    fn the_item_list_blocks_dim_rows_and_places_singletons_at_once() {
        use kuluu_render::hud::delivery::DeliveryFocus;
        let (mut app, mut rx) = app(true);
        open_outgoing_box(&mut app);
        stage_one_item_and_open_the_box(&mut app, 1, true);
        {
            let mut screen = app.world_mut().resource_mut::<DeliveryScreenState>();
            screen.focus = DeliveryFocus::Slot(0);
        }
        press(&mut app, Key::Enter);
        assert_eq!(
            app.world().resource::<DeliveryScreenState>().focus,
            DeliveryFocus::InvRow(0)
        );
        press(&mut app, Key::Enter);
        assert!(drain(&mut rx).is_empty());
        assert!(app.world().resource::<SceneState>().local_toasts.is_empty());

        app.world_mut()
            .resource_mut::<kuluu_render::hud::delivery::DeliveryInventory>()
            .rows[0]
            .dim = false;
        press(&mut app, Key::Enter);
        assert!(matches!(
            drain(&mut rx).as_slice(),
            [AgentCommand::DeliveryBox {
                op: kuluu_session::state::DeliveryBoxOp::Set { quantity: 1, .. }
            }]
        ));
        assert_eq!(
            app.world().resource::<DeliveryScreenState>().focus,
            DeliveryFocus::Slot(0)
        );

        press(&mut app, Key::Enter);
        app.world_mut()
            .resource_mut::<kuluu_render::hud::delivery::DeliveryInventory>()
            .rows[0]
            .quantity = 12;
        press(&mut app, Key::Enter);
        assert!(app
            .world()
            .resource::<DeliveryScreenState>()
            .selector
            .is_some());
    }

    /// The count opens at 1. Up and Down step by one and stop at the ends,
    /// Left takes the stack and Right goes back to 1.
    #[test]
    fn the_item_count_keys_step_by_one_and_jump_to_the_ends() {
        let (mut app, mut rx) = app(true);
        open_outgoing_box(&mut app);
        stage_one_item_and_open_the_box(&mut app, 12, false);
        app.world_mut().resource_mut::<DeliveryScreenState>().focus =
            kuluu_render::hud::delivery::DeliveryFocus::Slot(0);
        press(&mut app, Key::Enter);
        press(&mut app, Key::Enter);
        let count = |app: &App| {
            let screen = app.world().resource::<DeliveryScreenState>();
            screen.selector.as_ref().expect("count open").spinner.value
        };
        assert_eq!(count(&app), 1);
        for (key, want) in [
            (Key::ArrowDown, 1),
            (Key::ArrowUp, 2),
            (Key::ArrowUp, 3),
            (Key::ArrowDown, 2),
            (Key::ArrowLeft, 12),
            (Key::ArrowUp, 12),
            (Key::ArrowDown, 11),
            (Key::ArrowRight, 1),
            (Key::ArrowRight, 1),
            (Key::ArrowUp, 2),
            (Key::ArrowLeft, 12),
            (Key::ArrowLeft, 12),
        ] {
            press(&mut app, key.clone());
            assert_eq!(count(&app), want, "after {key:?}");
        }
        assert!(drain(&mut rx).is_empty(), "the keys send nothing");
    }

    /// Escape ladder: quantity control -> grid slot, grid -> field with the
    /// name kept, edit -> ends the edit and keeps the text, idle field -> closes.
    #[test]
    fn escape_unwinds_one_level_at_a_time() {
        use kuluu_render::hud::delivery::DeliveryFocus;
        let (mut app, mut rx) = app(true);
        open_outgoing_box(&mut app);
        stage_one_item_and_open_the_box(&mut app, 12, false);
        let screen = |app: &App| app.world().resource::<DeliveryScreenState>().clone();
        app.world_mut().resource_mut::<DeliveryScreenState>().focus = DeliveryFocus::Slot(2);
        press(&mut app, Key::Enter);
        press(&mut app, Key::Enter);
        assert!(screen(&app).selector.is_some());
        press(&mut app, Key::Escape);
        assert!(screen(&app).selector.is_none());
        assert_eq!(screen(&app).focus, DeliveryFocus::Slot(2));

        press(&mut app, Key::Enter);
        assert_eq!(screen(&app).focus, DeliveryFocus::InvRow(0));
        press(&mut app, Key::Escape);
        assert_eq!(screen(&app).focus, DeliveryFocus::Slot(2));
        press(&mut app, Key::Escape);
        assert_eq!(screen(&app).focus, DeliveryFocus::Recipient);
        assert!(drain(&mut rx).is_empty());

        press(&mut app, Key::Enter);
        press(&mut app, Key::Character("Zed".into()));
        press(&mut app, Key::Escape);
        assert_eq!(screen(&app).recipient_buf, None);
        assert_eq!(screen(&app).recipient_draft.as_deref(), Some("BobZed"));
        assert!(drain(&mut rx).is_empty(), "the window stays");

        press(&mut app, Key::Enter);
        for _ in 0..6 {
            press(&mut app, Key::Backspace);
        }
        press(&mut app, Key::Character("Zed".into()));
        press(&mut app, Key::Escape);
        assert_eq!(screen(&app).recipient_draft.as_deref(), Some("Zed"));

        press(&mut app, Key::Escape);
        assert!(matches!(
            drain(&mut rx).as_slice(),
            [AgentCommand::DeliveryBox {
                op: kuluu_session::state::DeliveryBoxOp::PostClose { .. }
            }]
        ));
    }

    /// Enter on a staged slot takes the item back at once, with no prompt,
    /// and prints the log-name line.
    #[test]
    fn enter_on_a_staged_slot_takes_the_item_out_and_says_so() {
        use kuluu_render::hud::delivery::DeliveryFocus;
        let (mut app, mut rx) = app(true);
        open_outgoing_box(&mut app);
        stage_one_item_and_open_the_box(&mut app, 1, false);
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.delivery_box.as_mut().unwrap().slots[0] =
                Some(kuluu_snapshot::DeliverySlot {
                    item_no: 4096,
                    quantity: 1,
                    ..Default::default()
                });
        }
        app.world_mut().resource_mut::<DeliveryScreenState>().focus = DeliveryFocus::Slot(0);
        press(&mut app, Key::Enter);
        assert!(matches!(
            drain(&mut rx).as_slice(),
            [AgentCommand::DeliveryBox {
                op: kuluu_session::state::DeliveryBoxOp::Get { slot: 0, .. }
            }]
        ));
        let toasts = &app.world().resource::<SceneState>().local_toasts;
        assert_eq!(
            toasts.last().map(|line| line.text.as_str()),
            Some("You take the fire crystal out of delivery slot 1.")
        );
        let line = toasts.last().unwrap();
        assert_eq!(
            line.spans
                .iter()
                .map(|s| (s.text.as_str(), s.kind))
                .collect::<Vec<_>>(),
            vec![
                ("You take the ", kuluu_snapshot::ChatSpanKind::Text),
                ("fire crystal", kuluu_snapshot::ChatSpanKind::Item),
                (
                    " out of delivery slot 1.",
                    kuluu_snapshot::ChatSpanKind::Text
                ),
            ]
        );
        assert_eq!(
            take_out_line("adventurer coupon", false, 2).text,
            "You take the adventurer coupon out of delivery slot 3."
        );
    }

    /// Enter on a sent parcel moves to the red Cancel button, Escape returns
    /// to the parcel, and only Enter on the button sends the cancel.
    #[test]
    fn a_sent_parcel_cancels_through_the_cancel_button() {
        use kuluu_render::hud::delivery::DeliveryFocus;
        let (mut app, mut rx) = app(true);
        open_outgoing_box(&mut app);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .delivery_box
            .as_mut()
            .unwrap()
            .slots = vec![
            None,
            Some(kuluu_snapshot::DeliverySlot {
                item_no: 4096,
                quantity: 1,
                stat: ffxi_proto::map::pbx::stat::SENT,
                ..Default::default()
            }),
        ];
        app.world_mut().resource_mut::<DeliveryScreenState>().focus = DeliveryFocus::Slot(1);
        let focus = |app: &App| app.world().resource::<DeliveryScreenState>().focus;

        press(&mut app, Key::Enter);
        assert_eq!(focus(&app), DeliveryFocus::CancelSentBtn);
        press(&mut app, Key::Escape);
        assert_eq!(focus(&app), DeliveryFocus::Slot(1));
        assert!(drain(&mut rx).is_empty(), "nothing is cancelled yet");

        press(&mut app, Key::Enter);
        press(&mut app, Key::Enter);
        let sent = drain(&mut rx);
        assert!(
            matches!(
                sent.as_slice(),
                [AgentCommand::DeliveryBox {
                    op: kuluu_session::state::DeliveryBoxOp::Cancel { slot: 1 }
                }]
            ),
            "got {sent:?}"
        );
        assert_eq!(focus(&app), DeliveryFocus::Slot(1));
    }

    /// Enter on the grid OK sends every staged slot at once, with no prompt,
    /// and returns the cursor to the Recipient field with the name kept.
    #[test]
    fn ok_sends_the_staged_slots_with_one_enter() {
        use kuluu_render::hud::delivery::DeliveryFocus;
        let (mut app, mut rx) = app(true);
        open_outgoing_box(&mut app);
        stage_one_item_and_open_the_box(&mut app, 1, false);
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            let slots = &mut scene.snapshot.delivery_box.as_mut().unwrap().slots;
            for i in [0, 2] {
                slots[i] = Some(kuluu_snapshot::DeliverySlot {
                    item_no: 4096,
                    quantity: 1,
                    ..Default::default()
                });
            }
        }
        app.world_mut().resource_mut::<DeliveryScreenState>().focus = DeliveryFocus::SendOk;
        press(&mut app, Key::Enter);
        let sent: Vec<u8> = drain(&mut rx)
            .into_iter()
            .filter_map(|c| match c {
                AgentCommand::DeliveryBox {
                    op: kuluu_session::state::DeliveryBoxOp::Send { slot },
                } => Some(slot),
                _ => None,
            })
            .collect();
        assert_eq!(sent, vec![0, 2], "one Send per staged slot");
        let screen = app.world().resource::<DeliveryScreenState>();
        assert_eq!(screen.focus, DeliveryFocus::Recipient);
        assert!(screen.recipient_buf.is_none(), "the name is not reopened");
    }

    fn open_incoming_box_with_a_parcel(app: &mut App) {
        let mut slots = vec![None; 8];
        slots[2] = Some(kuluu_snapshot::DeliverySlot {
            item_no: 4148,
            quantity: 1,
            counterpart: Some("Shadecheck".into()),
            ..Default::default()
        });
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .delivery_box = Some(kuluu_snapshot::DeliveryBoxState {
            box_no: kuluu_snapshot::DeliveryBoxNo::Incoming,
            slots,
            ..Default::default()
        });
        app.update();
    }

    /// The Receive buttons: Right steps Take, Drop, Return and wraps; Up and
    /// Down stay; Enter on Drop opens its question; Escape unwinds the
    /// question and then returns to the slot.
    #[test]
    fn the_receive_buttons_cycle_without_an_exit() {
        use kuluu_render::hud::delivery::DeliveryFocus;
        let (mut app, mut rx) = app(true);
        open_incoming_box_with_a_parcel(&mut app);
        let focus = |app: &App| app.world().resource::<DeliveryScreenState>().focus;
        app.world_mut().resource_mut::<DeliveryScreenState>().focus = DeliveryFocus::Slot(2);
        press(&mut app, Key::Enter);
        assert_eq!(focus(&app), DeliveryFocus::TakeBtn);
        for want in [
            DeliveryFocus::DropBtn,
            DeliveryFocus::RejectBtn,
            DeliveryFocus::TakeBtn,
            DeliveryFocus::DropBtn,
        ] {
            press(&mut app, Key::ArrowRight);
            assert_eq!(focus(&app), want);
        }
        press(&mut app, Key::ArrowUp);
        press(&mut app, Key::ArrowDown);
        assert_eq!(focus(&app), DeliveryFocus::DropBtn);
        press(&mut app, Key::Enter);
        assert!(drain(&mut rx).is_empty(), "Drop only opens its question");
        assert_eq!(
            app.world().resource::<DeliveryScreenState>().parcel_prompt,
            Some(kuluu_render::hud::delivery::ParcelPrompt {
                question: kuluu_render::hud::delivery::ParcelQuestion::Drop,
                choice: kuluu_render::hud::delivery::QUESTION_NO,
            })
        );
        press(&mut app, Key::Escape);
        assert_eq!(focus(&app), DeliveryFocus::DropBtn);
        press(&mut app, Key::Escape);
        assert_eq!(focus(&app), DeliveryFocus::Slot(2));
    }

    /// Enter on Return asks with No highlighted; No sends nothing, Yes sends
    /// the Reject and returns the cursor to the slot. The question shows in
    /// the shared Yes | No window only while it is open.
    #[test]
    fn return_asks_before_it_sends() {
        use kuluu_render::hud::delivery::{
            DeliveryFocus, ParcelPrompt, ParcelQuestion, QUESTION_NO, QUESTION_YES, RETURN_QUESTION,
        };
        use kuluu_render::hud::yes_no_prompt::YesNoPrompt;
        let (mut app, mut rx) = app(true);
        app.init_resource::<YesNoPrompt>();
        open_incoming_box_with_a_parcel(&mut app);
        let screen = |app: &App| app.world().resource::<DeliveryScreenState>().clone();
        let prompt = |app: &App| app.world().resource::<YesNoPrompt>().0.clone();
        {
            let mut s = app.world_mut().resource_mut::<DeliveryScreenState>();
            s.last_in_slot = 2;
            s.focus = DeliveryFocus::RejectBtn;
        }
        press(&mut app, Key::Enter);
        let asked = |choice| {
            Some(ParcelPrompt {
                question: ParcelQuestion::Return,
                choice,
            })
        };
        assert_eq!(screen(&app).parcel_prompt, asked(QUESTION_NO));
        assert_eq!(
            prompt(&app),
            Some((RETURN_QUESTION.to_owned(), QUESTION_NO))
        );
        press(&mut app, Key::Enter);
        assert!(drain(&mut rx).is_empty(), "No returns nothing");
        assert_eq!(screen(&app).parcel_prompt, None);
        assert_eq!(screen(&app).focus, DeliveryFocus::RejectBtn);
        assert_eq!(prompt(&app), None);

        press(&mut app, Key::Enter);
        press(&mut app, Key::ArrowLeft);
        assert_eq!(screen(&app).parcel_prompt, asked(QUESTION_YES));
        press(&mut app, Key::Enter);
        assert!(matches!(
            drain(&mut rx).as_slice(),
            [AgentCommand::DeliveryBox {
                op: kuluu_session::state::DeliveryBoxOp::Reject { slot: 2 }
            }]
        ));
        assert_eq!(screen(&app).focus, DeliveryFocus::Slot(2));
        assert_eq!(prompt(&app), None);
    }

    /// Enter on Drop asks "Dispose of this item?" with No highlighted. No
    /// keeps the parcel and returns to Drop; Yes sends the Clear and returns
    /// the cursor to the slot.
    #[test]
    fn drop_asks_before_it_disposes() {
        use kuluu_render::hud::delivery::{
            DeliveryFocus, ParcelPrompt, ParcelQuestion, DROP_QUESTION, QUESTION_NO, QUESTION_YES,
        };
        use kuluu_render::hud::yes_no_prompt::YesNoPrompt;
        let (mut app, mut rx) = app(true);
        app.init_resource::<YesNoPrompt>();
        open_incoming_box_with_a_parcel(&mut app);
        let screen = |app: &App| app.world().resource::<DeliveryScreenState>().clone();
        let prompt = |app: &App| app.world().resource::<YesNoPrompt>().0.clone();
        {
            let mut s = app.world_mut().resource_mut::<DeliveryScreenState>();
            s.last_in_slot = 2;
            s.focus = DeliveryFocus::DropBtn;
        }
        press(&mut app, Key::Enter);
        let asked = |choice| {
            Some(ParcelPrompt {
                question: ParcelQuestion::Drop,
                choice,
            })
        };
        assert_eq!(screen(&app).parcel_prompt, asked(QUESTION_NO));
        assert_eq!(prompt(&app), Some((DROP_QUESTION.to_owned(), QUESTION_NO)));
        press(&mut app, Key::Enter);
        assert!(drain(&mut rx).is_empty(), "No keeps the parcel");
        assert_eq!(screen(&app).parcel_prompt, None);
        assert_eq!(screen(&app).focus, DeliveryFocus::DropBtn);
        assert_eq!(prompt(&app), None);

        press(&mut app, Key::Enter);
        press(&mut app, Key::ArrowLeft);
        assert_eq!(screen(&app).parcel_prompt, asked(QUESTION_YES));
        press(&mut app, Key::Enter);
        assert!(matches!(
            drain(&mut rx).as_slice(),
            [AgentCommand::DeliveryBox {
                op: kuluu_session::state::DeliveryBoxOp::Clear {
                    box_no: kuluu_session::state::DeliveryBoxNo::Incoming,
                    slot: 2
                }
            }]
        ));
        assert_eq!(screen(&app).focus, DeliveryFocus::Slot(2));
        assert_eq!(prompt(&app), None);
    }

    /// Enter on a dimmed Return (an auction-house parcel) is a no-op: no
    /// question opens and nothing is sent.
    #[test]
    fn dimmed_return_ignores_enter() {
        use kuluu_render::hud::delivery::DeliveryFocus;
        use kuluu_render::hud::yes_no_prompt::YesNoPrompt;
        let (mut app, mut rx) = app(true);
        app.init_resource::<YesNoPrompt>();
        open_incoming_box_with_a_parcel(&mut app);
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.delivery_box.as_mut().unwrap().slots[2] =
                Some(kuluu_snapshot::DeliverySlot {
                    item_no: 65535,
                    quantity: 5,
                    counterpart: Some("AH-Jeuno".into()),
                    ..Default::default()
                });
        }
        {
            let mut s = app.world_mut().resource_mut::<DeliveryScreenState>();
            s.last_in_slot = 2;
            s.focus = DeliveryFocus::RejectBtn;
        }
        press(&mut app, Key::Enter);
        assert_eq!(
            app.world().resource::<DeliveryScreenState>().parcel_prompt,
            None
        );
        assert_eq!(
            app.world()
                .resource::<YesNoPrompt>()
                .0
                .as_ref()
                .map(|(text, _)| text.as_str()),
            None
        );
        assert!(drain(&mut rx).is_empty());
        assert_eq!(
            app.world().resource::<DeliveryScreenState>().focus,
            DeliveryFocus::RejectBtn
        );
    }

    #[test]
    fn closing_the_box_and_logout_release_the_mode() {
        let (mut app, _rx) = app(true);
        open_outgoing_box(&mut app);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .delivery_box = None;
        app.update();
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::World
        ));
        assert_eq!(app.world().resource::<DeliveryScreenState>().box_no, None);

        open_outgoing_box(&mut app);
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::Launcher);
        app.update();
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::World
        ));
        assert_eq!(app.world().resource::<DeliveryScreenState>().box_no, None);
    }

    /// Without the plugin an open box neither captures input nor sends delivery
    /// commands; input stays in world mode.
    #[test]
    fn omitting_the_plugin_leaves_world_input_in_control() {
        let (mut app, mut rx) = app(false);
        open_outgoing_box(&mut app);
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::World
        ));
        press(&mut app, Key::Character("a".into()));
        press(&mut app, Key::Enter);
        assert!(!drain(&mut rx)
            .iter()
            .any(|c| matches!(c, AgentCommand::DeliveryBox { .. })));
        assert!(!matches!(
            *app.world().resource::<InputMode>(),
            InputMode::DeliveryBox
        ));
    }
}

#[cfg(test)]
mod return_question_tests {
    use super::*;
    use kuluu_render::hud::delivery::{
        DeliveryScreenState, ParcelPrompt, ParcelQuestion, QUESTION_NO, QUESTION_YES,
    };

    #[test]
    fn left_and_right_move_the_return_question_and_up_and_down_do_not() {
        let bindings = Bindings::default();
        let mut screen = DeliveryScreenState {
            parcel_prompt: Some(ParcelPrompt {
                question: ParcelQuestion::Return,
                choice: QUESTION_NO,
            }),
            ..Default::default()
        };
        for (key, want) in [
            (Key::ArrowUp, QUESTION_NO),
            (Key::ArrowDown, QUESTION_NO),
            (Key::ArrowLeft, QUESTION_YES),
            (Key::ArrowLeft, QUESTION_NO),
            (Key::ArrowRight, QUESTION_YES),
        ] {
            handle_parcel_question_key(&key, &bindings, &mut screen, &|_| panic!("no request"));
            assert_eq!(
                screen.parcel_prompt.map(|p| p.choice),
                Some(want),
                "{key:?}"
            );
        }
    }
}

#[cfg(test)]
mod mailbox_tests {
    use super::*;
    use crate::view_native::command_surface::CommandFeedback;

    fn snapshot(myroom: bool, guest: Option<bool>) -> kuluu_snapshot::SceneSnapshot {
        let mut snap = kuluu_snapshot::SceneSnapshot::default();
        if myroom {
            snap.myroom = Some(kuluu_snapshot::MyRoom {
                model: 0,
                sub_map: 0,
            });
        }
        snap.mh_guest = guest;
        snap
    }

    #[test]
    fn own_house_opens_other_house_and_outdoors_refuse() {
        assert_eq!(
            mailbox_answer(&snapshot(true, Some(false)), true, "/mailbox"),
            MailboxAnswer::Open
        );
        let MailboxAnswer::Refuse(guest) =
            mailbox_answer(&snapshot(true, Some(true)), true, "/mailbox")
        else {
            panic!("a guest house refuses");
        };
        assert_eq!(guest.len(), 2);
        assert!(matches!(guest[1], CommandFeedback::CommandError { .. }));
        let MailboxAnswer::Refuse(outdoors) =
            mailbox_answer(&snapshot(false, None), true, "/mailbox")
        else {
            panic!("outdoors refuses");
        };
        assert_eq!(outdoors.len(), 1);
    }

    #[test]
    fn a_gated_city_house_refuses_until_its_record_arrives() {
        let mut waiting = snapshot(true, None);
        waiting.zone_id = Some(230);
        let MailboxAnswer::Refuse(lines) = mailbox_answer(&waiting, true, "/mailbox") else {
            panic!("no record yet");
        };
        assert!(matches!(
            lines.as_slice(),
            [CommandFeedback::CommandError { echo }] if echo == "/mailbox"
        ));
        waiting.mh_guest = Some(false);
        assert_eq!(
            mailbox_answer(&waiting, true, "/mailbox"),
            MailboxAnswer::Open
        );
    }

    #[test]
    fn a_job_choice_refuses_the_own_box_for_a_time() {
        let mut held = snapshot(true, Some(false));
        held.moogle_menu_held = true;
        let MailboxAnswer::Refuse(lines) = mailbox_answer(&held, true, "/mailbox") else {
            panic!("the hold refuses");
        };
        assert!(matches!(
            lines.as_slice(),
            [CommandFeedback::CommandError { echo }] if echo == "/mailbox"
        ));
    }
}
