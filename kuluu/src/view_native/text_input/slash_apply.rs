pub(super) mod features;
mod game;
pub(super) mod tooling;
use super::*;
use crate::view_native::client_options::OptionCommandIssued;
use crate::view_native::command_feedback::CommandFeedbackEmitted;
use crate::view_native::command_surface::{error_message, CommandFeedback, MessageResource};
use crate::view_native::slash_commands::{DiagnosticsOutcome, MovementOutcome, StatusMenuOutcome};
use ffxi_proto::map::style_lock::ITEM_COUNT;
use kuluu_render::hud::equip_set::{EquipSet, SetPiece};
use kuluu_render::ParityValue;
use kuluu_session::state::{LinkshellPostLevel, StyleLockItem, StyleLockMode};

/// Writers for the typed outcome messages that feature plugins apply in
/// `SlashSystems::Apply`.
#[derive(bevy::ecs::system::SystemParam)]
pub struct FeatureOutcomes<'w> {
    diagnostics: MessageWriter<'w, DiagnosticsOutcome>,
    core: MessageWriter<'w, CoreOutcome>,
    movement: MessageWriter<'w, MovementOutcome>,
    status_menus: MessageWriter<'w, StatusMenuOutcome>,
}

#[derive(Default)]
pub(super) struct SlashApplyReceipt {
    pub chat_retained: bool,
}

/// The mode a typed style lock request leaves the client with, or `None` when
/// the wait refuses it. An admitted change restarts the wait and updates the
/// client's style lock state.
fn admit_style_lock(
    slash_writers: &mut SlashWriters,
    mode: kuluu_session::state::StyleLockMode,
) -> Option<kuluu_session::state::StyleLockMode> {
    let mode = slash_writers
        .style_lock_state
        .as_deref()
        .map_or(mode, |state| state.resolve(mode));
    let admitted = match (
        slash_writers.style_lock_wait.as_deref_mut(),
        slash_writers.real_time.as_deref(),
    ) {
        (Some(wait), Some(time)) => wait.admit(mode, time.elapsed()),
        _ => true,
    };
    if !admitted {
        return None;
    }
    if let Some(state) = slash_writers.style_lock_state.as_deref_mut() {
        state.note_sent(mode);
    }
    Some(mode)
}

/// The style set request's entries for a saved set, main to feet. A kept or
/// removed slot is all zero. The server reads only the item number and equip
/// kind, so the saved container and index go out unchecked.
pub(super) fn style_items(set: &EquipSet) -> [StyleLockItem; ITEM_COUNT] {
    std::array::from_fn(|slot| match set.pieces[slot] {
        SetPiece::Item {
            item_no,
            container,
            index,
        } => StyleLockItem {
            container,
            index,
            item_no,
        },
        SetPiece::Keep | SetPiece::Remove => StyleLockItem::default(),
    })
}

/// Apply a parsed slash-command outcome. Disengage (/disengage, /cancel)
/// releases the camera lock like the H toggle; the lock is a client-side
/// latch the wire cancel does not touch. Quit hands `/exit` to the logout flow,
/// which sends the final requests and owns the exit.
/// The receipt reports chat text retained for an unavailable route.
#[allow(clippy::too_many_arguments)]
pub(super) fn apply_slash_outcome(
    outcome: SlashOutcome,
    target: &mut Target,
    cmd_tx: &Sender<AgentCommand>,
    scene_state: &mut SceneState,
    bindings: &mut Bindings,
    keybinds_state: &mut KeybindsStateRes,
    #[cfg(unix)] agent_paused: Option<&crate::view_native::AgentPaused>,
    session_event_tx: Option<&crate::view_native::SessionEventTx>,
    slash_writers: &mut SlashWriters,
    outcomes: &mut FeatureOutcomes,
) -> SlashApplyReceipt {
    #[cfg(not(unix))]
    let _ = session_event_tx;
    let outcome = match outcome {
        SlashOutcome::SendChatChannel { channel, text } => {
            if text.is_empty() {
                return SlashApplyReceipt::default();
            }
            let kind = match super::chat::compose_kind(
                channel,
                slash_writers.chat_availability.as_deref(),
                &scene_state.snapshot,
            ) {
                Ok(kind) => kind,
                Err(super::chat::ChatSendUnavailable::Slot) => {
                    // The reference echoes the line, then refuses it, and
                    // consumes the input (docs/command-sweep-20261111-b.json).
                    let slot2 = channel == kuluu_render::input_mode::ChatComposeChannel::Linkshell2;
                    let name = scene_state.snapshot.char_name.clone().unwrap_or_default();
                    let tag = if slot2 { 2 } else { 1 };
                    for feedback in [
                        CommandFeedback::ModeLine {
                            log_mode: if slot2 { 213 } else { 6 },
                            text: format!("[{tag}]<{name}> {text}"),
                        },
                        CommandFeedback::ModeLine {
                            log_mode: 123,
                            text: "You do not have a linkshell item equipped.".into(),
                        },
                    ] {
                        slash_writers.feedback.write(
                            crate::view_native::command_feedback::CommandFeedbackEmitted(feedback),
                        );
                    }
                    return SlashApplyReceipt::default();
                }
                Err(reason) => {
                    tracing::warn!(
                        prefix = channel.command_prefix(),
                        ?reason,
                        "chat route unavailable; editor retained"
                    );
                    return SlashApplyReceipt {
                        chat_retained: true,
                    };
                }
            };
            let area = super::own_area_short_name(scene_state, slash_writers);
            echo_sent_chat(
                scene_state,
                &mut slash_writers.feedback,
                area,
                kind,
                text.clone(),
            );
            SlashOutcome::Command(AgentCommand::Chat { kind, text })
        }
        // An empty slot answers with a mode 123 line. A held item sends the
        // message request, and the server reply prints the lines.
        SlashOutcome::LinkshellMessage { slot, line } => {
            let source = slash_writers.chat_availability.as_deref();
            if source.is_some_and(|source| source.linkshell(slot) == Some(false)) {
                SlashOutcome::Feedback(CommandFeedback::ModeLine {
                    log_mode: 123,
                    text: "No linkshell items equipped.".into(),
                })
            } else if let Some(index) = source.and_then(|source| source.linkshell_index(slot)) {
                match linkshell_message_command(index, slot == 1, &line) {
                    Some(command) => SlashOutcome::Command(command),
                    None => return SlashApplyReceipt::default(),
                }
            } else {
                return SlashApplyReceipt::default();
            }
        }
        SlashOutcome::EquipSet { set, echo, line } => {
            let chosen = slash_writers
                .equip_sets
                .as_deref()
                .filter(|sets| sets.page_stored(set))
                .and_then(|sets| sets.get(set))
                .cloned();
            let Some(chosen) = chosen else {
                return apply_slash_outcome_feedback(
                    slash_writers,
                    CommandFeedback::CommandError { echo: line },
                );
            };
            let now = slash_writers.real_time.as_deref().map(Time::elapsed);
            let admitted = slash_writers
                .equip_sets
                .as_deref_mut()
                .is_some_and(|sets| sets.admit_equip(now));
            if !admitted {
                return apply_slash_outcome_feedback(
                    slash_writers,
                    CommandFeedback::CommandError { echo: line },
                );
            }
            let send = |command| {
                let _ = cmd_tx.try_send(command);
            };
            let items = match (
                slash_writers.item_icons.as_deref_mut(),
                slash_writers.item_root.as_deref(),
            ) {
                (Some(icons), Some(root)) if echo => icons.table(root),
                _ => None,
            };
            let wear = super::equip_sets::Wear {
                send: &send,
                items: items.as_deref(),
                now,
            };
            super::equip_sets::equip_set(&chosen, set, scene_state, &wear, echo);
            return SlashApplyReceipt::default();
        }
        SlashOutcome::LockStyleSet { set, line } => {
            let items = slash_writers
                .equip_sets
                .as_deref()
                .filter(|sets| sets.page_stored(set))
                .and_then(|sets| sets.get(set))
                .map(style_items);
            let Some(items) = items else {
                return apply_slash_outcome_feedback(
                    slash_writers,
                    CommandFeedback::CommandError { echo: line },
                );
            };
            if admit_style_lock(slash_writers, StyleLockMode::Set).is_none() {
                return apply_slash_outcome_feedback(
                    slash_writers,
                    CommandFeedback::game_message(
                        MessageResource::Errors,
                        error_message::WAIT_BEFORE_REPEATING,
                    ),
                );
            }
            SlashOutcome::Command(AgentCommand::StyleLockSet {
                items,
                from_menu: false,
            })
        }
        SlashOutcome::MacroPalette { book, set } => {
            let Some(root) = slash_writers
                .item_root
                .as_deref()
                .and_then(|r| r.0.as_deref())
            else {
                return SlashApplyReceipt::default();
            };
            let Some(library) = slash_writers.macro_library.as_deref_mut() else {
                return SlashApplyReceipt::default();
            };
            let Some(id) = library.char_id else {
                return SlashApplyReceipt::default();
            };
            let dir = crate::macro_store::user_dir(root.root(), id);
            crate::macro_store::switch_macro_set(&dir, Some(root), library, scene_state, book, set);
            return SlashApplyReceipt::default();
        }
        SlashOutcome::LinkshellMake { slot, number } => {
            let held = slash_writers
                .chat_availability
                .as_deref()
                .is_some_and(|source| source.linkshell(slot) == Some(true));
            if held {
                SlashOutcome::Command(AgentCommand::LinkshellCreatePearl {
                    second: slot == 1,
                    number,
                })
            } else {
                SlashOutcome::Feedback(CommandFeedback::Silent)
            }
        }
        outcome => outcome,
    };
    let at_once = matches!(
        outcome,
        SlashOutcome::AttackOnCurrentTarget { .. } | SlashOutcome::SetTarget(_)
    );
    let outcome = match outcome {
        SlashOutcome::AttackOnCurrentTarget { target_id } => {
            SlashOutcome::Command(AgentCommand::Engage { target_id })
        }
        outcome => outcome,
    };
    let Some(outcome) = features::route_feature_outcome(outcome, outcomes) else {
        return SlashApplyReceipt::default();
    };
    if tooling::is_tooling_outcome(&outcome) {
        outcomes.diagnostics.write(DiagnosticsOutcome(outcome));
        return SlashApplyReceipt::default();
    }
    if at_once {
        // A macro's later `<t>` lines read the target that its `/target` line set.
        apply_core_outcome(
            outcome,
            CoreCtx {
                target,
                cmd_tx,
                scene_state,
                bindings,
                keybinds_state,
                #[cfg(unix)]
                agent_paused,
                session_event_tx,
                slash_writers,
            },
        );
        return SlashApplyReceipt::default();
    }
    outcomes.core.write(CoreOutcome(outcome));
    SlashApplyReceipt::default()
}

/// A parsed outcome the chat editor leaves for [`apply_core_outcomes`].
#[derive(Message, Debug)]
pub struct CoreOutcome(pub SlashOutcome);

/// Applies the outcomes written this frame, after the chat editor parsed its line.
pub(crate) fn apply_core_outcomes(
    mut messages: ResMut<Messages<CoreOutcome>>,
    cmd_tx: Res<CommandTx>,
    target: Res<Target>,
    mut assigner: kuluu_render::target_request::TargetAssigner,
    mut scene_state: ResMut<SceneState>,
    mut bindings: ResMut<Bindings>,
    mut keybinds_state: ResMut<KeybindsStateRes>,
    session_gates: SessionGates,
    mut slash_writers: SlashWriters,
) {
    let mut picked = assigner.draft(&target);
    for CoreOutcome(outcome) in messages.drain() {
        apply_core_outcome(
            outcome,
            CoreCtx {
                target: &mut picked,
                cmd_tx: &cmd_tx.0,
                scene_state: &mut scene_state,
                bindings: &mut bindings,
                keybinds_state: &mut keybinds_state,
                #[cfg(unix)]
                agent_paused: session_gates.agent_paused.as_deref(),
                session_event_tx: session_gates.session_event_tx.as_deref(),
                slash_writers: &mut slash_writers,
            },
        );
    }
    assigner.commit(&target, &picked);
}

/// The state a core outcome reads and writes.
struct CoreCtx<'a, 'w, 's> {
    target: &'a mut Target,
    cmd_tx: &'a Sender<AgentCommand>,
    scene_state: &'a mut SceneState,
    bindings: &'a mut Bindings,
    keybinds_state: &'a mut KeybindsStateRes,
    #[cfg(unix)]
    agent_paused: Option<&'a crate::view_native::AgentPaused>,
    session_event_tx: Option<&'a crate::view_native::SessionEventTx>,
    slash_writers: &'a mut SlashWriters<'w, 's>,
}

fn apply_core_outcome(outcome: SlashOutcome, ctx: CoreCtx) {
    let CoreCtx {
        target,
        cmd_tx,
        scene_state,
        bindings,
        keybinds_state,
        #[cfg(unix)]
        agent_paused,
        session_event_tx,
        slash_writers,
    } = ctx;
    #[cfg(not(unix))]
    let _ = session_event_tx;
    let Some(outcome) =
        game::apply_game_outcome(outcome, target, cmd_tx, scene_state, slash_writers)
    else {
        return;
    };
    match outcome {
        SlashOutcome::AttackOnCurrentTarget { .. } | SlashOutcome::SendChatChannel { .. } => {
            unreachable!("semantic submissions lowered before dispatch")
        }
        SlashOutcome::SetTarget(id) => {
            target.id = id;
        }
        SlashOutcome::TradeRequest { target_id } => {
            if let Some(requests) = slash_writers.trade_requests.as_deref_mut() {
                requests.write(kuluu_render::hud::trade::TradeRequest::Typed { target_id });
            }
        }
        // No target stays silent and leaves the lock alone; unlike the H key it never rests.
        SlashOutcome::ToggleLockOn => {
            slash_writers.lock_on.toggle(target.id);
        }
        SlashOutcome::SetChatMode(channel) => {
            if let Some(mode) = slash_writers.default_chat_mode.as_deref_mut() {
                mode.0 = channel;
            }
        }
        SlashOutcome::FocusTarget { change, feedback } => {
            if let (Some(change), Some(focus)) = (change, slash_writers.focus_target.as_deref_mut())
            {
                focus.apply(change);
                slash_writers
                    .feedback
                    .write(CommandFeedbackEmitted(feedback));
            } else if matches!(feedback, CommandFeedback::ModeLine { log_mode: 123, .. }) {
                slash_writers
                    .feedback
                    .write(CommandFeedbackEmitted(feedback));
            }
        }
        SlashOutcome::Quit => {
            slash_writers
                .exit_now
                .write(crate::view_native::logout_flow::ExitNowRequested);
        }
        SlashOutcome::Feedback(feedback) => {
            slash_writers
                .feedback
                .write(CommandFeedbackEmitted(feedback));
        }
        // An empty /echo is unobserved in the reference; it prints nothing.
        SlashOutcome::Echo(text) if text.is_empty() => {}
        SlashOutcome::Echo(text) => {
            slash_writers
                .feedback
                .write(CommandFeedbackEmitted(CommandFeedback::Echo(
                    ffxi_proto::text::as_sent(&text),
                )));
        }
        SlashOutcome::SetWeatherClient(w) => {
            scene_state.snapshot.weather = Some(w);
            push_system_chat_line(scene_state, format!("weather override: {w:?}"));
        }
        SlashOutcome::ClientOption(request) => {
            slash_writers
                .option_commands
                .write(OptionCommandIssued(request));
        }
        SlashOutcome::OpenStorage(request) => {
            slash_writers.storage_commands.write(request);
        }
        SlashOutcome::OpenDeliveryBox(request) => {
            slash_writers.delivery_commands.write(request);
        }
        SlashOutcome::PlayerSearch(submit) => {
            if let Some(searches) = slash_writers.player_searches.as_deref_mut() {
                searches.write(submit);
            }
        }
        SlashOutcome::ApplyKeybinds(update) => {
            apply_keybind_update(update, bindings, keybinds_state, scene_state);
        }
        SlashOutcome::AgentControl(op) => {
            #[cfg(unix)]
            apply_agent_control(op, agent_paused, session_event_tx, scene_state);
            #[cfg(not(unix))]
            {
                let _ = op;
                push_system_chat_line(
                    scene_state,
                    "/agent: requires Unix-domain-socket build (non-Unix target)".into(),
                );
            }
        }
        SlashOutcome::OpenProviderDirect { .. }
        | SlashOutcome::OpenMap
        | SlashOutcome::OpenFriendList
        | SlashOutcome::OpenBlacklist
        | SlashOutcome::OpenKeyItems
        | SlashOutcome::OpenOwnNationMissions => {}
        SlashOutcome::OpenSubTarget { .. } | SlashOutcome::HoldForSubTarget { .. } => {
            // The caller's mode override opens the sub-target cursor; there is
            // no command to apply until it is confirmed.
        }
        _ => unreachable!("tooling outcomes are applied before this match"),
    }
}

fn apply_slash_outcome_feedback(
    slash_writers: &mut SlashWriters,
    feedback: CommandFeedback,
) -> SlashApplyReceipt {
    slash_writers
        .feedback
        .write(crate::view_native::command_feedback::CommandFeedbackEmitted(feedback));
    SlashApplyReceipt::default()
}

fn apply_sub_area(
    op: SubAreaOp,
    self_pos: kuluu_snapshot::Vec3,
    scene_state: &mut SceneState,
    root: Option<&ffxi_dat::DatRoot>,
    set_sub_area: &mut MessageWriter<kuluu_render::sub_area_activation::SetSubArea>,
) {
    let Some(root) = root else {
        push_system_chat_line(scene_state, "/subarea: no DAT install loaded".into());
        return;
    };
    let Some(zone_file_id) = kuluu_render::snapshot::effective_zone_file_id(&scene_state.snapshot)
    else {
        push_system_chat_line(
            scene_state,
            "/subarea: no zone DAT for the current zone".into(),
        );
        return;
    };
    let subs = match kuluu_render::dat_mzb::zone_sub_areas(root, zone_file_id) {
        Ok(s) => s,
        Err(e) => {
            push_system_chat_line(scene_state, format!("/subarea: {e}"));
            return;
        }
    };
    if subs.is_empty() {
        push_system_chat_line(
            scene_state,
            format!("/subarea: zone DAT {zone_file_id} declares no sub-areas"),
        );
        return;
    }

    // Snapshot order is (x, ground depth, height); the RID rects keep the DAT's
    // (x, height, ground depth). Same remap as `reactor::is_inside_dat_obb`.
    let here = [self_pos.x, self_pos.z, self_pos.y];
    let wanted = match op {
        SubAreaOp::List => {
            let mut lines = vec![format!(
                "/subarea: zone DAT {zone_file_id} declares {} interior(s)",
                subs.len()
            )];
            for s in &subs {
                lines.push(format!(
                    "  {:#x} -> DAT {}{} · {} trigger(s){}",
                    s.sub_area.id,
                    s.sub_area.file_id,
                    if s.resolves { "" } else { " (MISSING)" },
                    s.sub_area.triggers.len(),
                    if s.sub_area.contains(here) {
                        " · you are inside"
                    } else {
                        ""
                    },
                ));
            }
            for line in lines {
                push_system_chat_line(scene_state, line);
            }
            return;
        }
        SubAreaOp::Here => match subs.iter().find(|s| s.sub_area.contains(here)) {
            Some(s) => s.sub_area.id,
            None => {
                push_system_chat_line(
                    scene_state,
                    "/subarea here: no sub-area trigger holds you (you are outdoors)".into(),
                );
                return;
            }
        },
        SubAreaOp::Load(id) => id,
    };

    let Some(s) = subs.iter().find(|s| s.sub_area.id == wanted) else {
        push_system_chat_line(
            scene_state,
            format!("/subarea: zone DAT {zone_file_id} declares no sub-area {wanted:#x}"),
        );
        return;
    };
    if !s.resolves {
        push_system_chat_line(
            scene_state,
            format!(
                "/subarea {:#x}: interior DAT {} is not in this install",
                s.sub_area.id, s.sub_area.file_id
            ),
        );
        return;
    }

    // Handing the id to the latch rather than loading the DAT here keeps one
    // owner of the sub-area block, so a manual load cannot stack a second
    // interior on top of the one the player walked into. The latch governs from
    // there: it keeps this one until a trigger that contains the player says otherwise.
    set_sub_area.write(kuluu_render::sub_area_activation::SetSubArea {
        sub_area: Some(s.sub_area.id),
    });
    push_system_chat_line(
        scene_state,
        format!(
            "/subarea {:#x}: activating interior DAT {}…",
            s.sub_area.id, s.sub_area.file_id
        ),
    );
}

fn apply_copy_toasts(n: usize, scene_state: &mut SceneState) {
    let toasts = &scene_state.local_toasts;
    if toasts.is_empty() {
        push_system_chat_line(scene_state, "/copy: no toasts to copy".into());
        return;
    }
    let take = n.min(toasts.len());
    let start = toasts.len() - take;

    let payload: String = toasts[start..]
        .iter()
        .map(|line| line.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");

    match arboard::Clipboard::new() {
        Ok(mut cb) => match cb.set_text(payload) {
            Ok(()) => {
                push_system_chat_line(scene_state, format!("/copy: {take} toast(s) on clipboard"));
            }
            Err(e) => {
                push_system_chat_line(scene_state, format!("/copy: clipboard write failed: {e}"));
            }
        },
        Err(e) => {
            push_system_chat_line(scene_state, format!("/copy: clipboard unavailable: {e}"));
        }
    }
}

#[cfg(unix)]
fn apply_agent_control(
    op: crate::view_native::slash_commands::AgentControlOp,
    agent_paused: Option<&crate::view_native::AgentPaused>,
    session_event_tx: Option<&crate::view_native::SessionEventTx>,
    scene_state: &mut SceneState,
) {
    use crate::view_native::slash_commands::AgentControlOp;
    use std::sync::atomic::Ordering;
    let Some(paused) = agent_paused else {
        push_system_chat_line(
            scene_state,
            "/agent: no agent attached (set --agent-listen to enable)".into(),
        );
        return;
    };
    match op {
        AgentControlOp::Pause => {
            let was_paused = paused.0.swap(true, Ordering::AcqRel);
            if was_paused {
                push_system_chat_line(scene_state, "/agent: already paused".into());
            } else {
                push_system_chat_line(scene_state, "/agent: paused (human in control)".into());
                if let Some(tx) = session_event_tx {
                    let _ = tx.0.send(AgentEvent::HumanInControl {
                        reason: "operator /agent pause".into(),
                    });
                }
            }
        }
        AgentControlOp::Resume => {
            let was_paused = paused.0.swap(false, Ordering::AcqRel);
            if !was_paused {
                push_system_chat_line(scene_state, "/agent: not currently paused".into());
            } else {
                push_system_chat_line(scene_state, "/agent: resumed".into());
                if let Some(tx) = session_event_tx {
                    let _ = tx.0.send(AgentEvent::HumanReleased);
                }
            }
        }
        AgentControlOp::Status => {
            let state = if paused.0.load(Ordering::Acquire) {
                "PAUSED (human in control)"
            } else {
                "RUNNING (agent in control)"
            };
            push_system_chat_line(scene_state, format!("/agent: {state}"));
        }
    }
}

pub(super) fn report_nav_info(
    navmesh_state: &crate::view_native::navmesh::NavmeshState,
    self_pos: kuluu_snapshot::Vec3,
    scene_state: &mut SceneState,
) {
    let zone_id = scene_state.snapshot.zone_id;
    push_system_chat_line(
        scene_state,
        format!(
            "navinfo: self=(x={:.2} y={:.2} z={:.2}) zone={}",
            self_pos.x,
            self_pos.y,
            self_pos.z,
            zone_id.map_or("?".into(), |z| z.to_string()),
        ),
    );
    let Some(nav_arc) = navmesh_state.nav.as_ref() else {
        push_system_chat_line(
            scene_state,
            "navinfo: no navmesh loaded for current zone".into(),
        );
        return;
    };

    let nav = match nav_arc.lock() {
        Ok(g) => g,
        Err(_) => {
            push_system_chat_line(
                scene_state,
                "navinfo: navmesh mutex poisoned — bailing".into(),
            );
            return;
        }
    };
    let snap = nav.nearest_height_at(self_pos.x, self_pos.y, self_pos.z);
    match snap {
        Some(snapped_z) => {
            let delta_z = snapped_z - self_pos.z;
            push_system_chat_line(
                scene_state,
                format!(
                    "navinfo: nearest-poly z={:.2} (delta z={:+.2} yalms)",
                    snapped_z, delta_z
                ),
            );
        }
        None => push_system_chat_line(
            scene_state,
            "navinfo: NO walkable polygon within 100-yalm vertical search — self_pos appears off-mesh".into(),
        ),
    }

    if let Some(z) = zone_id {
        let lines = ffxi_zone::zone_lines_for(z);
        if lines.is_empty() {
            push_system_chat_line(scene_state, format!("navinfo: zone {z} has no zone-lines"));
            return;
        }
        let from = kuluu_nav::glam::Vec3::new(self_pos.x, self_pos.y, self_pos.z);
        for line in lines.iter().take(6) {
            let dx = line.from_pos[0] - self_pos.x;
            let dy = line.from_pos[1] - self_pos.y;
            let dz = line.from_pos[2] - self_pos.z;
            let dist_2d = (dx * dx + dy * dy).sqrt();
            let to =
                kuluu_nav::glam::Vec3::new(line.from_pos[0], line.from_pos[1], line.from_pos[2]);
            let path_status = match kuluu_nav::NavMesh::path(&*nav, from, to) {
                Some(p) => format!("path={}wp", p.len()),
                None => "path=NONE".into(),
            };
            let name = ffxi_zone::zone_name(line.to_zone).unwrap_or("?");
            push_system_chat_line(
                scene_state,
                format!(
                    "navinfo: →zone{:3} {:<20} dist={:.1}y dz={:+.1} {}",
                    line.to_zone, name, dist_2d, dz, path_status
                ),
            );
        }
    }
}

pub(super) fn apply_keybind_update(
    update: KeybindUpdate,
    bindings: &mut Bindings,
    keybinds_state: &mut KeybindsStateRes,
    scene_state: &mut SceneState,
) {
    match update {
        KeybindUpdate::Preset(preset) => {
            *bindings = keybinds_state.apply_preset(preset);
            push_system_chat_line(
                scene_state,
                format!("/keybinds: preset → {}", preset.slug()),
            );
        }
        KeybindUpdate::Reset => {
            let preset = keybinds_state.persisted.preset;
            *bindings = keybinds_state.apply_reset();
            push_system_chat_line(
                scene_state,
                format!("/keybinds: reset to {} defaults", preset.slug()),
            );
        }
        KeybindUpdate::List => {
            push_system_chat_line(
                scene_state,
                format!(
                    "/keybinds: preset = {}",
                    keybinds_state.persisted.preset.slug()
                ),
            );

            for (action, bind) in bindings.iter() {
                let mods = format_modifiers(bind.mods);
                push_system_chat_line(scene_state, format!("  {action:?} → {mods}{:?}", bind.key));
            }
        }
    }
}

fn format_modifiers(mods: kuluu_render::Modifiers) -> &'static str {
    match (mods.ctrl, mods.alt, mods.shift, mods.super_) {
        (false, false, false, false) => "",
        (true, false, false, false) => "Ctrl+",
        (false, true, false, false) => "Alt+",
        (false, false, true, false) => "Shift+",
        (false, false, false, true) => "Super+",

        _ => "Mod+",
    }
}

fn format_zoom_status(zoom: &kuluu_render::minimap::MinimapZoom) -> String {
    match zoom.radius_yalms {
        Some(r) => format!("/minimap zoom: radius={r:.0} yalms"),
        None => "/minimap zoom: fit-to-zone".into(),
    }
}

/// The logout-flow intent for a `/logout` or `/shutdown` start; cancels carry none.
fn logout_request(cmd: &AgentCommand) -> Option<kuluu_render::logout_flow::LogoutRequested> {
    let AgentCommand::ReqLogout { kind } = cmd else {
        return None;
    };
    let shutdown = match kind {
        ReqLogoutKind::LogoutToggle | ReqLogoutKind::LogoutOn => false,
        ReqLogoutKind::ShutdownToggle | ReqLogoutKind::ShutdownOn => true,
        ReqLogoutKind::LogoutOff | ReqLogoutKind::ShutdownOff => return None,
    };
    Some(kuluu_render::logout_flow::LogoutRequested { shutdown })
}

/// The request for one message command
/// (docs/charts/packet-requests-not-sent.md#linkshell-message-level). No.2 has
/// only the bare form, so `/linkshell2mes` with a word sends nothing.
fn linkshell_message_command(index: u8, second: bool, line: &str) -> Option<AgentCommand> {
    let (_, rest) = line
        .trim()
        .split_once(char::is_whitespace)
        .unwrap_or_default();
    let (word, after) = rest
        .trim()
        .split_once(char::is_whitespace)
        .unwrap_or((rest.trim(), ""));
    if word.is_empty() {
        return Some(AgentCommand::LinkshellMessage { index, second });
    }
    if second {
        tracing::warn!("no No.2 linkshell set-message request; nothing sent");
        return None;
    }
    if word.eq_ignore_ascii_case("level") {
        let level = match after.split_whitespace().next() {
            None => None,
            Some(word) => Some(linkshell_post_level(word)?),
        };
        return Some(AgentCommand::LinkshellMessageLevel { index, level });
    }
    let text = if word.eq_ignore_ascii_case("clear") {
        ""
    } else if word.eq_ignore_ascii_case("set") {
        after
    } else {
        rest
    };
    Some(AgentCommand::LinkshellSetMessage {
        index,
        text: text.trim().to_owned(),
    })
}

fn linkshell_post_level(word: &str) -> Option<LinkshellPostLevel> {
    [
        ("ls", LinkshellPostLevel::Linkshell),
        ("ps", LinkshellPostLevel::Pearlsack),
        ("all", LinkshellPostLevel::Linkpearl),
    ]
    .into_iter()
    .find_map(|(known, level)| word.eq_ignore_ascii_case(known).then_some(level))
}

#[cfg(test)]
mod reqlogout_ack_tests {
    use super::*;

    #[test]
    fn the_message_words_store_a_text() {
        for (line, wanted) in [
            ("/lsmes set hi there", "hi there"),
            ("/lsmes SET x", "x"),
            ("/lsmes set", ""),
            ("/lsmes clear", ""),
            ("/lsmes clear x", ""),
            ("/lsmes other", "other"),
            ("/lsmes hi there", "hi there"),
        ] {
            match linkshell_message_command(9, false, line) {
                Some(AgentCommand::LinkshellSetMessage { index: 9, text }) => {
                    assert_eq!(text, wanted, "{line}");
                }
                other => panic!("{line}: {other:?}"),
            }
        }
    }

    #[test]
    fn the_level_word_asks_or_stores_and_refuses_an_unknown_level() {
        let level = |line: &str| match linkshell_message_command(9, false, line) {
            Some(AgentCommand::LinkshellMessageLevel { index: 9, level }) => Some(level),
            None => None,
            other => panic!("{line}: {other:?}"),
        };
        assert_eq!(level("/lsmes level"), Some(None));
        for (word, wanted) in [
            ("ls", LinkshellPostLevel::Linkshell),
            ("ps", LinkshellPostLevel::Pearlsack),
            ("all", LinkshellPostLevel::Linkpearl),
        ] {
            assert_eq!(level(&format!("/lsmes level {word}")), Some(Some(wanted)));
        }
        assert_eq!(level("/lsmes level any"), None);
        assert!(linkshell_message_command(12, true, "/ls2mes level").is_none());
    }

    #[test]
    fn linkshell2mes_asks_for_no2_and_sends_no_set_form() {
        assert!(matches!(
            linkshell_message_command(12, true, "/linkshell2mes"),
            Some(AgentCommand::LinkshellMessage {
                index: 12,
                second: true
            })
        ));
        assert!(matches!(
            linkshell_message_command(9, false, "/lsmes"),
            Some(AgentCommand::LinkshellMessage {
                index: 9,
                second: false
            })
        ));
        assert!(linkshell_message_command(12, true, "/linkshell2mes set hi").is_none());
        assert!(matches!(
            linkshell_message_command(9, false, "/lsmes set hi"),
            Some(AgentCommand::LinkshellSetMessage { index: 9, .. })
        ));
    }

    /// Starts write one logout-flow intent with their flavor; cancels and
    /// unrelated commands write none.
    #[test]
    fn only_starts_write_a_logout_intent() {
        use kuluu_render::logout_flow::LogoutRequested;
        let req = |kind| logout_request(&AgentCommand::ReqLogout { kind });
        assert_eq!(
            req(ReqLogoutKind::LogoutToggle),
            Some(LogoutRequested { shutdown: false })
        );
        assert_eq!(
            req(ReqLogoutKind::LogoutOn),
            Some(LogoutRequested { shutdown: false })
        );
        assert_eq!(
            req(ReqLogoutKind::ShutdownToggle),
            Some(LogoutRequested { shutdown: true })
        );
        assert_eq!(
            req(ReqLogoutKind::ShutdownOn),
            Some(LogoutRequested { shutdown: true })
        );
        assert_eq!(req(ReqLogoutKind::LogoutOff), None);
        assert_eq!(req(ReqLogoutKind::ShutdownOff), None);
    }
}

#[cfg(test)]
mod screenshot_feedback_tests {
    use super::*;
    use crate::view_native::screenshot::{ScreenshotFeedback, ScreenshotRequest};
    use crate::view_native::{text_input::ChatInputPlugin, AppPhase};

    #[test]
    fn chat_screenshot_submit_retains_user_feedback_and_submits_no_game_command() {
        for explicit in [false, true] {
            let (tx, mut rx) = tokio::sync::mpsc::channel(4);
            let mut app = super::super::cs_input_lock_tests::gate_app(tx);
            app.insert_resource(InputMode::World)
                .add_plugins(bevy::state::app::StatesPlugin)
                .init_state::<AppPhase>()
                .add_plugins(ChatInputPlugin);
            app.world_mut()
                .resource_mut::<NextState<AppPhase>>()
                .set(AppPhase::InGame);
            app.update();
            let command = if explicit {
                "//screenshot manual.png"
            } else {
                "//screenshot"
            };
            app.insert_resource(InputMode::Chat(ChatBuffer::with_prefix(command)));
            app.world_mut()
                .resource_mut::<Messages<KeyboardInput>>()
                .write(KeyboardInput {
                    key_code: KeyCode::Enter,
                    logical_key: Key::Enter,
                    state: ButtonState::Pressed,
                    text: None,
                    repeat: false,
                    window: Entity::PLACEHOLDER,
                });
            app.update();
            let messages = app.world().resource::<Messages<ScreenshotRequest>>();
            let mut cursor = messages.get_cursor();
            let requests: Vec<_> = cursor.read(messages).collect();
            assert_eq!(requests.len(), 1);
            assert_eq!(requests[0].feedback, ScreenshotFeedback::NotifyUser);
            if explicit {
                assert_eq!(requests[0].path, std::path::PathBuf::from("manual.png"));
            } else {
                let name = requests[0].path.file_name().unwrap().to_str().unwrap();
                assert!(name.starts_with("screenshot-") && name.ends_with(".png"));
            }
            assert!(matches!(
                app.world().resource::<InputMode>(),
                InputMode::World
            ));
            assert!(app.world().resource::<SceneState>().local_toasts.is_empty());
            assert!(rx.try_recv().is_err());
        }
    }
}
