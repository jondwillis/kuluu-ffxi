//! Agent commands that answer or dismiss an event or local menu frame.

use super::*;

/// The time from the Enter that answers an event menu to the moment the
/// choice reaches the event VM: 3 frames of 1/30 s.
///
/// Reference observation (docs/survival-guide-departure-vm-wait-20261214.json):
/// in four runs the VM left the menu wait and parked on the next one 3 frames
/// after the Enter key-down, while the menu still played its 12-frame close.
/// The c2s 0x05B answer left 3 to 13 frames after the key-down, because the
/// reference queues it for its periodic datagram. Kuluu sends it at once.
pub(super) const MENU_ANSWER_DELAY: std::time::Duration =
    std::time::Duration::from_micros(3 * 1_000_000 / 30);

/// A menu choice held until [`MENU_ANSWER_DELAY`] has run.
pub(super) struct DeferredChoice {
    due: std::time::Instant,
    event_id: u32,
    act_index: u16,
    event_num: u16,
    choice: u32,
}

impl Keepalive<'_> {
    /// Event and local-menu dismissal and choices.
    pub(super) async fn event_command(&mut self, cmd: AgentCommand) -> Result<Flow> {
        match cmd {
            AgentCommand::EndEventBack if self.local_menu.active() => {
                match self.local_menu.back() {
                    crate::local_menu::Back::Frame(dialog) => {
                        let _ = self.event_tx.send(AgentEvent::EventDialog { dialog });
                    }
                    crate::local_menu::Back::LayoutLeft(dialog) => {
                        let payload = build_subpacket_layout_end(self.sub_seq);
                        self.sub_seq = self.sub_seq.wrapping_add(1);
                        if let Err(e) = self
                            .map
                            .send_encrypted(
                                &payload,
                                datagram_header_id(self.sub_seq),
                                self.server_last_seq,
                            )
                            .await
                        {
                            tracing::warn!(error = %e, "layout end send failed");
                        }
                        let _ = self.event_tx.send(AgentEvent::EventDialog { dialog });
                    }
                    crate::local_menu::Back::Gardening(step) => self.gardening_step(step).await,
                    crate::local_menu::Back::Close => {
                        self.local_menu.clear();
                        let _ = self.event_tx.send(AgentEvent::EventEnded);
                    }
                }
            }
            AgentCommand::PlaceFurniture {
                column,
                row,
                rotation,
                level,
                riders,
            } => {
                let cell = kuluu_snapshot::LayoutCell {
                    column,
                    row,
                    rotation,
                };
                if let Some((placements, dialog)) = self.local_menu.place(cell, level, &riders) {
                    let payload = layout_place_bundle(self.sub_seq, &placements);
                    self.send_layout_request(&payload).await;
                    let _ = self.event_tx.send(AgentEvent::EventDialog { dialog });
                }
            }
            AgentCommand::SelectFurniture {
                container,
                slot,
                carrying,
            } => {
                if let Some(dialog) = self.local_menu.select_placed(container, slot, carrying) {
                    let _ = self.event_tx.send(AgentEvent::EventDialog { dialog });
                }
            }
            AgentCommand::SwitchMannequinPane { cursor } => {
                if let Some(dialog) = self.local_menu.switch_mannequin_pane(cursor) {
                    let _ = self.event_tx.send(AgentEvent::EventDialog { dialog });
                }
            }
            // A client-local menu is not an event, so the press has no reader.
            AgentCommand::EventCancelInput => {
                if !self.local_menu.active() {
                    let accepted = self.dialog_session.press_cancel_input();
                    let latched = accepted && !self.dialog_session.has_pending_tag();
                    tracing::debug!(accepted, latched, "event cancel input");
                }
            }
            command @ (AgentCommand::EndEvent | AgentCommand::EndEventBack) => {
                // Local menus first: dismissing one never involves the server.
                if self.local_menu.active() {
                    self.local_menu.clear();
                    let _ = self.event_tx.send(AgentEvent::EventEnded);
                // VM-driven event: cancel — the VM reports the frame's
                // cancel result and EVENT_END carries the cancel
                // EndPara; the server script decides what it means
                // (OnEventFinish result, vendor/server/src/map/packets/
                // c2s/0x05b_eventend.cpp GP_CLI_COMMAND_EVENTEND::process).
                } else if let Some(step) = event_transport::prepare(
                    &mut self.dialog_session,
                    if matches!(command, AgentCommand::EndEventBack) {
                        event_transport::Drive::BackCancel
                    } else {
                        event_transport::Drive::Cancel
                    },
                    self.ctx.current_zone_id,
                    &self.ctx.pending_event_end,
                    &mut self.sub_seq,
                    &mut self.ctx.self_pos,
                    &self.event_tx,
                ) {
                    let (advance, cues, dialogs) = step
                        .send(
                            self.map,
                            self.server_last_seq,
                            &mut self.dialog_session,
                            &mut self.ctx.pending_event_end,
                        )
                        .await?;
                    for cue in cues {
                        self.ctx.cutscene.push(cue, &self.event_tx);
                    }
                    publish_event_dialogs(
                        dialogs,
                        &self.event_tx,
                        &self.ctx.cutscene,
                        &self.ctx.target_cache,
                        &self.ctx.name_cache,
                        self.dialog_session.item_wording(),
                    );
                    if self.dialog_session.take_frame_closed() {
                        let _ = self.event_tx.send(AgentEvent::DialogDismissed);
                    }
                    match advance {
                        crate::event_dialog::Advance::Frame(mut dialog) => {
                            attribute_event_speaker(
                                &mut dialog,
                                &self.ctx.cutscene,
                                &self.ctx.target_cache,
                                &self.ctx.name_cache,
                            );
                            emit_event_speech_to_chat(
                                &self.event_tx,
                                &dialog,
                                self.dialog_session.item_wording(),
                            );
                            let _ = self
                                .event_tx
                                .send(AgentEvent::EventDialog { dialog: *dialog });
                        }
                        crate::event_dialog::Advance::Ended { error, .. } => {
                            if let Some(line) = error {
                                let _ = self.event_tx.send(AgentEvent::Error { message: line });
                            }
                            self.ctx.cutscene.end(
                                crate::event_dialog::EventSessionExit::Cancelled,
                                &self.event_tx,
                            );
                            let _ = self.event_tx.send(AgentEvent::EventEnded);
                        }
                        // Esc mid-wait: the VM defers the cancel to the
                        // next message wait; if none follows, the scene
                        // just plays out (kuluu-bxts: cancel latch).
                        crate::event_dialog::Advance::Waiting => {}
                    }
                } else if !self.ctx.pending_event_end.is_empty() {
                    self.send_event_sub_area_reports().await;
                    let mut payload = Vec::new();
                    for (unique_no, act_index, event_num) in self.ctx.pending_event_end.drain(..) {
                        payload.extend(build_subpacket_event_end(
                            self.sub_seq,
                            unique_no,
                            act_index,
                            self.ctx.current_zone_id,
                            event_num,
                            0,
                            ffxi_proto::map::c2s::event_end_mode::END,
                        ));
                        self.sub_seq = self.sub_seq.wrapping_add(1);
                    }
                    if let Err(e) = self
                        .map
                        .send_encrypted(
                            &payload,
                            datagram_header_id(self.sub_seq),
                            self.server_last_seq,
                        )
                        .await
                    {
                        tracing::warn!(error = %e, "EVENT_END send failed");
                    }
                    self.ctx.cutscene.end(
                        crate::event_dialog::EventSessionExit::ScriptEnded,
                        &self.event_tx,
                    );
                    let _ = self.event_tx.send(AgentEvent::EventEnded);
                } else {
                    // Nothing outstanding server-side: every tracked
                    // event lives in dialog_session or
                    // ctx.pending_event_end, and LSB drops a 0x05B whose
                    // EventPara doesn't match currentEvent->eventId
                    // (vendor/server/src/map/packets/c2s/
                    // validation.cpp PacketValidator::isInEvent), so there is no valid
                    // event-finish to fabricate here.
                    self.ctx.cutscene.end(
                        crate::event_dialog::EventSessionExit::ScriptEnded,
                        &self.event_tx,
                    );
                    let _ = self.event_tx.send(AgentEvent::EventEnded);
                }
            }
            AgentCommand::EndEventChoice {
                event_id,
                act_index,
                event_num,
                choice,
            } => {
                self.end_event_choice(event_id, act_index, event_num, choice)
                    .await?
            }
            _ => unreachable!("on_command routes no other command here"),
        }
        Ok(Flow::Next)
    }

    /// Answers an event frame. A menu of the event VM closes at once, and
    /// its choice reaches the VM a moment later (see [`DeferredChoice`]).
    /// Any other answer goes through at once.
    async fn end_event_choice(
        &mut self,
        event_id: u32,
        act_index: u16,
        event_num: u16,
        choice: u32,
    ) -> Result<()> {
        if self.event_text_reply.is_none()
            && !self.local_menu.active()
            && self.dialog_session.menu_displayed()
        {
            // A repeat answer while the first one waits is dropped: the
            // menu is already closed for the player.
            if self.deferred_choice.is_none() {
                let _ = self.event_tx.send(AgentEvent::DialogDismissed);
                self.deferred_choice = Some(DeferredChoice {
                    due: std::time::Instant::now() + MENU_ANSWER_DELAY,
                    event_id,
                    act_index,
                    event_num,
                    choice,
                });
            }
            return Ok(());
        }
        self.feed_event_choice(event_id, act_index, event_num, choice, false)
            .await
    }

    /// Feeds a deferred menu choice to the VM once its delay has run. The
    /// choice is dropped when the menu is no longer up, for example after
    /// the event ended or the zone changed.
    pub(super) async fn feed_due_choice(&mut self, now: std::time::Instant) -> Result<()> {
        if self.deferred_choice.as_ref().is_none_or(|d| now < d.due) {
            return Ok(());
        }
        let Some(d) = self.deferred_choice.take() else {
            return Ok(());
        };
        if !self.dialog_session.menu_displayed() {
            return Ok(());
        }
        // The answer already sent the dismissal when it closed the menu.
        self.feed_event_choice(d.event_id, d.act_index, d.event_num, d.choice, true)
            .await
    }

    /// Feeds an event choice to the open local menu, or else to the event VM;
    /// with neither, ends the server event at once. With `dismissed`, the
    /// closed frame sends no second `DialogDismissed`.
    async fn feed_event_choice(
        &mut self,
        event_id: u32,
        act_index: u16,
        event_num: u16,
        choice: u32,
        dismissed: bool,
    ) -> Result<()> {
        let text_reply = self.event_text_reply.take();
        // Local menus consume choices before the event VM.
        if self.local_menu.active() {
            self.local_menu_choice(choice).await;
        // VM-driven event: feed the selection to the script and
        // advance; only send EVENT_END once it ends.
        } else if let Some(step) = event_transport::prepare(
            &mut self.dialog_session,
            text_reply.map_or(
                event_transport::Drive::Choice(choice),
                event_transport::Drive::Text,
            ),
            self.ctx.current_zone_id,
            &self.ctx.pending_event_end,
            &mut self.sub_seq,
            &mut self.ctx.self_pos,
            &self.event_tx,
        ) {
            let (advance, cues, dialogs) = step
                .send(
                    self.map,
                    self.server_last_seq,
                    &mut self.dialog_session,
                    &mut self.ctx.pending_event_end,
                )
                .await?;
            for cue in cues {
                self.ctx.cutscene.push(cue, &self.event_tx);
            }
            publish_event_dialogs(
                dialogs,
                &self.event_tx,
                &self.ctx.cutscene,
                &self.ctx.target_cache,
                &self.ctx.name_cache,
                self.dialog_session.item_wording(),
            );
            if self.dialog_session.take_frame_closed() && !dismissed {
                let _ = self.event_tx.send(AgentEvent::DialogDismissed);
            }
            match advance {
                crate::event_dialog::Advance::Frame(mut dialog) => {
                    attribute_event_speaker(
                        &mut dialog,
                        &self.ctx.cutscene,
                        &self.ctx.target_cache,
                        &self.ctx.name_cache,
                    );
                    emit_event_speech_to_chat(
                        &self.event_tx,
                        &dialog,
                        self.dialog_session.item_wording(),
                    );
                    let _ = self
                        .event_tx
                        .send(AgentEvent::EventDialog { dialog: *dialog });
                }
                crate::event_dialog::Advance::Ended { error, .. } => {
                    let stalled = error.is_some();
                    if let Some(line) = error {
                        let _ = self.event_tx.send(AgentEvent::Error { message: line });
                    }
                    self.ctx.cutscene.end(
                        if stalled {
                            crate::event_dialog::EventSessionExit::Cancelled
                        } else {
                            crate::event_dialog::EventSessionExit::ScriptEnded
                        },
                        &self.event_tx,
                    );
                    let _ = self.event_tx.send(AgentEvent::EventEnded);
                }
                crate::event_dialog::Advance::Waiting => {}
            }
        } else {
            self.send_event_sub_area_reports().await;
            let payload = build_subpacket_event_end(
                self.sub_seq,
                event_id,
                act_index,
                self.ctx.current_zone_id,
                event_num,
                choice,
                ffxi_proto::map::c2s::event_end_mode::END,
            );
            self.sub_seq = self.sub_seq.wrapping_add(1);
            if let Err(e) = self
                .map
                .send_encrypted(
                    &payload,
                    datagram_header_id(self.sub_seq),
                    self.server_last_seq,
                )
                .await
            {
                tracing::warn!(error = %e, "EVENT_END (choice) send failed");
            }

            take_pending_event_end(&mut self.ctx.pending_event_end, event_id, event_num);
            self.ctx.cutscene.end(
                crate::event_dialog::EventSessionExit::ScriptEnded,
                &self.event_tx,
            );
            let _ = self.event_tx.send(AgentEvent::EventEnded);
        }
        Ok(())
    }

    /// Sends one Layout request and advances the sub-packet sequence.
    async fn send_layout_request(&mut self, payload: &[u8]) {
        self.sub_seq = self.sub_seq.wrapping_add(1);
        if let Err(e) = self
            .map
            .send_encrypted(
                payload,
                datagram_header_id(self.sub_seq),
                self.server_last_seq,
            )
            .await
        {
            tracing::warn!(error = %e, "layout request send failed");
        }
    }

    /// Advances the open local menu with the selected choice.
    async fn local_menu_choice(&mut self, choice: u32) {
        // A job change the server confirmed reached `ctx.mog` after the menu
        // opened; the next job grid shows it.
        self.local_menu.set_job_info(self.ctx.mog.job_info);
        let held = self
            .moogle_hold
            .held()
            .then(|| self.local_menu.held_row(choice))
            .flatten();
        let advance = held.unwrap_or_else(|| self.local_menu.advance(Some(choice)));
        self.apply_local_menu(advance).await;
    }

    /// Sends and shows what one local menu step asked for.
    pub(super) async fn apply_local_menu(&mut self, advance: crate::local_menu::Advance) {
        match advance {
            crate::local_menu::Advance::Frame(dialog) => {
                let _ = self.event_tx.send(AgentEvent::EventDialog { dialog });
            }
            crate::local_menu::Advance::Remodel { style, frame } => {
                let payload = build_subpacket_house_remodel(self.sub_seq, style);
                self.sub_seq = self.sub_seq.wrapping_add(1);
                if let Err(e) = self
                    .map
                    .send_encrypted(
                        &payload,
                        datagram_header_id(self.sub_seq),
                        self.server_last_seq,
                    )
                    .await
                {
                    tracing::warn!(error = %e, style, "remodel send failed");
                }
                let _ = self.event_tx.send(match frame {
                    Some(dialog) => AgentEvent::EventDialog { dialog },
                    None => AgentEvent::EventEnded,
                });
            }
            crate::local_menu::Advance::HouseOpen { open, frame } => {
                let payload = build_subpacket_house_open(self.sub_seq, open);
                self.sub_seq = self.sub_seq.wrapping_add(1);
                if let Err(e) = self
                    .map
                    .send_encrypted(
                        &payload,
                        datagram_header_id(self.sub_seq),
                        self.server_last_seq,
                    )
                    .await
                {
                    tracing::warn!(error = %e, open, "house open send failed");
                } else {
                    self.ctx.mog.house_open = open;
                    let _ = self.event_tx.send(AgentEvent::MogHouseOpenUpdated { open });
                }
                let _ = self
                    .event_tx
                    .send(AgentEvent::EventDialog { dialog: frame });
            }
            crate::local_menu::Advance::LayoutEntered { frame } => {
                self.print_moogle_line(crate::local_menu::LAYOUT_LINE);
                let _ = self
                    .event_tx
                    .send(AgentEvent::EventDialog { dialog: frame });
            }
            crate::local_menu::Advance::LayoutRefused { line, frame } => {
                self.print_moogle_line(line);
                let _ = self
                    .event_tx
                    .send(AgentEvent::EventDialog { dialog: frame });
            }
            crate::local_menu::Advance::LayoutLeft { frame } => {
                let payload = build_subpacket_layout_end(self.sub_seq);
                self.sub_seq = self.sub_seq.wrapping_add(1);
                if let Err(e) = self
                    .map
                    .send_encrypted(
                        &payload,
                        datagram_header_id(self.sub_seq),
                        self.server_last_seq,
                    )
                    .await
                {
                    tracing::warn!(error = %e, "layout end send failed");
                }
                let _ = self
                    .event_tx
                    .send(AgentEvent::EventDialog { dialog: frame });
            }
            crate::local_menu::Advance::Dress { dress, frame } => {
                hold_dress(&mut self.held_packets, dress);
                let _ = self
                    .event_tx
                    .send(AgentEvent::EventDialog { dialog: frame });
            }
            crate::local_menu::Advance::LayoutRemoved { removed, frame } => {
                for placed in removed {
                    let payload = build_subpacket_layout_remove(
                        self.sub_seq,
                        placed.item,
                        placed.slot,
                        placed.container,
                    );
                    self.send_layout_request(&payload).await;
                }
                let _ = self
                    .event_tx
                    .send(AgentEvent::EventDialog { dialog: frame });
            }
            crate::local_menu::Advance::Stub { notice, frame } => {
                // The reference prints nothing for these rows.
                tracing::debug!(%notice, "ctx.mog menu stub row");
                let _ = self
                    .event_tx
                    .send(AgentEvent::EventDialog { dialog: frame });
            }
            crate::local_menu::Advance::Refused { entry, frame } => {
                let table = crate::delivery_box::RefusalTable::Errors;
                if let Some(line) = self.ctx.sysmes_resolver.table_line(table, entry) {
                    let _ = self.event_tx.send(AgentEvent::ChatLine { line });
                }
                let _ = self
                    .event_tx
                    .send(AgentEvent::EventDialog { dialog: frame });
            }
            crate::local_menu::Advance::Exit(kind) => {
                if kind.fades_out() {
                    // The reference keeps the door menu drawn until the HUD
                    // closes. A task sends the close, because the zone change
                    // can hold this loop past that time.
                    let event_tx = self.event_tx.clone();
                    tokio::spawn(async move {
                        tokio::time::sleep(std::time::Duration::from_secs_f32(
                            kuluu_snapshot::MOG_HOUSE_EXIT_HUD_CLOSE_SECS,
                        ))
                        .await;
                        let _ = event_tx.send(AgentEvent::EventEnded);
                    });
                } else {
                    let _ = self.event_tx.send(AgentEvent::EventEnded);
                }
                self.confirm_mog_house_exit(kind).await;
            }
            crate::local_menu::Advance::JobsOpened { line, frame } => {
                if let Some(text) = line {
                    let _ = self.event_tx.send(AgentEvent::ChatLine {
                        line: ChatLine {
                            spans: Vec::new(),
                            channel: ChatChannel::GameMessage {
                                log_mode: Some(LAYOUT_LINE_LOG_MODE),
                            },
                            sender: String::new(),
                            text: text.into(),
                            server_ts: 0,
                            relation: None,
                            result: None,
                            battle: None,
                        },
                    });
                    let _ = self.event_tx.send(AgentEvent::MoogleJobMenuOpened);
                }
                let _ = self
                    .event_tx
                    .send(AgentEvent::EventDialog { dialog: frame });
            }
            crate::local_menu::Advance::ChangeJob {
                main_job,
                sub_job,
                frame,
            } => {
                let _ = self
                    .event_tx
                    .send(AgentEvent::EventDialog { dialog: frame });
                self.hold_moogle_menu();
                if !self.last_job_choice.admit(main_job, sub_job) {
                    self.show_refusal(ffxi_proto::map::c2s::MYROOM_JOB);
                    return;
                }
                let _ = self.event_tx.send(AgentEvent::JobChangeEffectStart {
                    player_id: self.self_char_id,
                });
                self.change_job(main_job, sub_job).await;
            }
            crate::local_menu::Advance::JobRefused { frame } => {
                self.show_refusal(ffxi_proto::map::c2s::MYROOM_JOB);
                let _ = self
                    .event_tx
                    .send(AgentEvent::EventDialog { dialog: frame });
            }
            // Storage bags are browsed client-side (the server
            // already streamed every container); the native
            // viewer opens its Storage list from the same choice.
            crate::local_menu::Advance::OpenStorageList => {
                let _ = self.event_tx.send(AgentEvent::EventEnded);
            }
            crate::local_menu::Advance::DeliveryOpen { box_no } => {
                // The dedicated screen (gated on the snapshot's
                // delivery_box) takes the display; the menu
                // levels beneath it stay so PostClose lands back
                // on the Receive/Send submenu rather than the
                // world.
                self.local_menu.suspend();
                let _ = self.event_tx.send(AgentEvent::EventEnded);
                let op = self.dbox.request_open(box_no, false);
                self.dbox.queue(vec![vec![op]]);
            }
            crate::local_menu::Advance::DeliveryTake { box_no: _, slot } => {
                let _ = self.event_tx.send(AgentEvent::EventEnded);
                match self.dbox.request_take(slot, std::time::Instant::now()) {
                    Some(op) => self.dbox.queue(vec![vec![op]]),
                    None => {
                        tracing::debug!(slot, "delivery take refused: another take is in flight")
                    }
                }
            }
            crate::local_menu::Advance::Delivery { op } => {
                let _ = self.event_tx.send(AgentEvent::EventEnded);
                if matches!(op, crate::state::DeliveryBoxOp::PostClose { .. }) {
                    self.dbox.request_close();
                    self.recipient_lookup.cancel();
                }
                send_pbx(
                    self.map,
                    &op,
                    &mut self.sub_seq,
                    self.server_last_seq,
                    &self.event_tx,
                )
                .await;
            }
            crate::local_menu::Advance::DeliveryRecipient { frame } => {
                // The next TextInput answers this frame.
                self.awaiting_recipient = true;
                let _ = self
                    .event_tx
                    .send(AgentEvent::EventDialog { dialog: frame });
            }
            crate::local_menu::Advance::DeliveryPut { slot } => {
                // Offer sendable LOC_INVENTORY stacks: skip Gil
                // (index 0), empty slots, equipped/locked gear,
                // and NoDelivery items without CanSendAccount
                // (dboxutils.cpp AddItemsToBeSent).
                let items: Vec<crate::local_menu::PickableItem> = self
                    .inv_mirror
                    .iter()
                    .filter(|&(&inv_slot, &(item_no, quantity, locked))| {
                        inv_slot != 0
                            && item_no != 0
                            && quantity != 0
                            && !locked
                            && ffxi_vocab::item_flags::deliverable(item_no)
                    })
                    .map(
                        |(&inv_slot, &(item_no, quantity, _))| crate::local_menu::PickableItem {
                            inventory_slot: inv_slot,
                            item_no,
                            quantity,
                        },
                    )
                    .collect();
                let dialog = self.local_menu.open_delivery_pick(slot, &items);
                let _ = self.event_tx.send(AgentEvent::EventDialog { dialog });
            }
            crate::local_menu::Advance::Gardening(step) => self.gardening_step(step).await,
            crate::local_menu::Advance::Close => {
                let _ = self.event_tx.send(AgentEvent::EventEnded);
            }
        }
    }

    /// Prints a line of the house Moogle and starts the motion it carries.
    fn print_moogle_line(&mut self, line: crate::local_menu::MoogleLine) {
        let Some((line, motion)) = self.ctx.sysmes_resolver.moogle_line(line) else {
            return;
        };
        let _ = self.event_tx.send(AgentEvent::ChatLine { line });
        if let (Some(key), Some(moogle)) = (motion, self.ctx.house_moogle_id()) {
            let _ = self.event_tx.send(AgentEvent::ActorRoutineStart {
                caster_id: moogle,
                target_id: moogle,
                key,
                zone_id: self.ctx.current_zone_id,
                zone_dat: false,
            });
        }
    }

    /// Prints the step's Moogle lines, sends its request and shows its frame.
    async fn gardening_step(&mut self, step: crate::local_menu::GardeningStep) {
        for line in step.lines {
            self.print_moogle_line(line);
        }
        if let Some(request) = step.request {
            let payload = build_subpacket_gardening(self.sub_seq, request);
            self.send_layout_request(&payload).await;
        }
        let _ = self
            .event_tx
            .send(AgentEvent::EventDialog { dialog: step.frame });
    }
}

/// The c2s 0x0FA requests of one Enter as the subpackets of one datagram, in
/// the order given. The reference gave the riders and the moved surface one
/// sync (docs/mog-house-stacking-reference-implement-084c-w764-20261226.json).
fn layout_place_bundle(sync: u16, edits: &[crate::furnishing::LayoutPlacement]) -> Vec<u8> {
    edits
        .iter()
        .flat_map(|&edit| build_subpacket_layout_place(sync, edit))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A desk carried with a pitcher and a bowl on it left the reference as
    /// one bundle, the two riders first.
    #[test]
    fn a_carry_bundle_matches_the_observed_bytes() {
        let edit = |slot, item, column, level| crate::furnishing::LayoutPlacement {
            floor: 1,
            container: 1,
            slot,
            item,
            column,
            level,
            row: 11,
            rotation: 0,
        };
        let bytes = layout_place_bundle(
            0x050f,
            &[edit(12, 91, 7, 5), edit(13, 103, 8, 5), edit(16, 21, 7, 0)],
        );
        let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(
            hex,
            concat!(
                "fa080f055b000c010107050b00000000",
                "fa080f0567000d010108050b00000000",
                "fa080f05150010010107000b00000000",
            )
        );
    }
}
