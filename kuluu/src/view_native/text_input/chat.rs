use super::*;
use bevy::window::Ime;
use kuluu_render::hud::software_keyboard::TextEntryAction;

/// Owns chat line input (kuluu-next-7m8.7): editing keys, history recall,
/// submission through slash dispatch or chat send, the mode change that
/// follows, and logout cleanup. Opening chat stays with the world handlers
/// that choose a prefix; the session keeps text encoding and packet limits.
/// It is the only reader of input-method events for the chat line.
/// Without this plugin chat mode takes no keys.
pub struct ChatInputPlugin;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct ChatInputDispatchSet;

impl Plugin for ChatInputPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::AppPhase;
        app.configure_sets(
            Update,
            crate::view_native::slash_commands::SlashSystems::Apply
                .after(crate::view_native::slash_commands::SlashSystems::Parse)
                .before(crate::view_native::client_options::OptionCommandSet)
                .before(crate::view_native::command_feedback::CommandFeedbackSet),
        )
        .add_message::<crate::view_native::slash_commands::DiagnosticsOutcome>()
        .add_message::<super::CoreOutcome>()
        .add_message::<crate::view_native::slash_commands::MovementOutcome>()
        .add_message::<crate::view_native::slash_commands::StatusMenuOutcome>()
        .init_resource::<ChatKeyHandoff>()
        .init_resource::<kuluu_render::input_mode::DefaultChatMode>()
        .add_message::<TextEntryAction>()
        .add_message::<Ime>()
        .add_systems(
            Update,
            chat_ime_system
                .after(super::text_input_system)
                .after(super::software_keyboard::SoftwareKeyboardInputSet)
                .before(ChatInputDispatchSet)
                .run_if(in_state(AppPhase::InGame)),
        )
        .add_systems(
            Update,
            chat_input_system
                .in_set(ChatInputDispatchSet)
                .in_set(crate::view_native::slash_commands::SlashSystems::Parse)
                .after(super::text_input_system)
                .after(super::software_keyboard::SoftwareKeyboardInputSet)
                .after(super::chat_availability::ChatAvailabilitySet)
                .before(super::mouse_nav_dispatch_system)
                .before(crate::view_native::client_options::OptionCommandSet)
                .before(crate::view_native::command_feedback::CommandFeedbackSet)
                .run_if(in_state(AppPhase::InGame)),
        )
        .add_systems(
            Update,
            super::apply_core_outcomes
                .in_set(crate::view_native::slash_commands::SlashSystems::Apply)
                .run_if(on_message::<super::CoreOutcome>)
                .run_if(in_state(AppPhase::InGame)),
        )
        .add_systems(OnExit(AppPhase::InGame), release_chat_input);
    }
}

/// Coordinates synchronous opening keys and one qualified deferred remainder with the sole editor reader.
#[derive(Resource, Debug, Default)]
pub struct ChatKeyHandoff {
    pub(super) consumed: Option<usize>,
    candidate: Option<ChatCandidate>,
    ready: Option<ChatTransfer>,
    next_token: u64,
}
#[derive(Debug)]
struct ChatCandidate {
    selection: kuluu_render::hud::menu_navigation::MenuRowSelection,
    after: usize,
    keys: Vec<KeyboardInput>,
    captured: bool,
}
#[derive(Debug)]
struct ChatTransfer {
    token: u64,
    selection: kuluu_render::hud::menu_navigation::MenuRowSelection,
    entry: kuluu_render::input_mode::WorldCommandsEntry,
    keys: Vec<KeyboardInput>,
}
impl ChatKeyHandoff {
    pub(super) fn begin_frame(&mut self) {
        self.candidate = None;
    }
    pub(super) fn defer(
        &mut self,
        selection: kuluu_render::hud::menu_navigation::MenuRowSelection,
        after: usize,
    ) {
        self.candidate = Some(ChatCandidate {
            selection,
            after,
            keys: Vec::new(),
            captured: false,
        });
    }
    pub(super) fn commit(
        &mut self,
        selection: kuluu_render::hud::menu_navigation::MenuRowSelection,
        entry: kuluu_render::input_mode::WorldCommandsEntry,
        buffer: &mut ChatBuffer,
    ) {
        let Some(candidate) = self
            .candidate
            .take()
            .filter(|candidate| candidate.selection == selection && candidate.captured)
        else {
            return;
        };
        self.next_token = self
            .next_token
            .checked_add(1)
            .expect("chat transfer token exhausted");
        buffer.key_transfer = Some(self.next_token);
        self.ready = Some(ChatTransfer {
            token: self.next_token,
            selection,
            entry,
            keys: candidate.keys,
        });
    }
    fn cancel(&mut self) {
        self.candidate = None;
        self.ready = None;
        self.consumed = None;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ChatSendUnavailable {
    Source,
    Slot,
}

/// Resolve dynamic Linkshell routing at submission, independently of the selected default.
pub(super) fn compose_kind(
    channel: kuluu_render::input_mode::ChatComposeChannel,
    source: Option<&super::chat_availability::SelfChatAvailability>,
    snapshot: &kuluu_snapshot::SceneSnapshot,
) -> Result<u8, ChatSendUnavailable> {
    use kuluu_render::input_mode::ChatComposeChannel as Channel;
    match channel {
        Channel::Say => Ok(0),
        Channel::Party => Ok(4),
        Channel::Shout => Ok(1),
        Channel::Unity => Ok(33),
        // A Tell is its own command with a recipient, not a chat kind.
        Channel::Tell => Err(ChatSendUnavailable::Source),
        Channel::Linkshell1 | Channel::Linkshell2 => {
            let source = source.ok_or(ChatSendUnavailable::Source)?;
            let current = snapshot
                .self_chat_sources
                .as_ref()
                .ok_or(ChatSendUnavailable::Source)?;
            if snapshot.stage != kuluu_snapshot::Stage::InZone
                || snapshot.self_char_id != Some(current.self_id)
                || snapshot.zone_generation != current.zone_generation
                || source.identity()
                    != Some((current.self_id, current.zone_generation, current.epoch))
                || source.revision() != Some(current.revision)
            {
                return Err(ChatSendUnavailable::Source);
            }
            match source.linkshell_bypass() {
                Some(true) => Ok(24),
                Some(false) => {
                    let slot = usize::from(channel == Channel::Linkshell2);
                    match source.linkshell(slot) {
                        Some(true) => Ok(if slot == 0 { 5 } else { 27 }),
                        Some(false) => Err(ChatSendUnavailable::Slot),
                        None => Err(ChatSendUnavailable::Source),
                    }
                }
                None => Err(ChatSendUnavailable::Source),
            }
        }
    }
}

/// One key, or one action of the software keyboard.
enum LineInput {
    Key(KeyboardInput),
    Action(TextEntryAction),
}

fn apply_text_entry(
    action: TextEntryAction,
    buffer: &mut ChatBuffer,
    picker: Option<&mut super::phrase_picker::PhrasePicker>,
    bindings: &Bindings,
) -> ChatAction {
    match action {
        TextEntryAction::Insert(text) => buffer.insert_text(&text),
        TextEntryAction::Backspace => buffer.backspace(),
        TextEntryAction::CursorLeft => buffer.move_left(),
        TextEntryAction::CursorRight => buffer.move_right(),
        TextEntryAction::AutoTranslate => {
            if let Some(picker) = picker {
                picker.handle_key(&Key::Tab, bindings, buffer, false);
            }
        }
        TextEntryAction::Commit => return ChatAction::Submit,
        // The reference's cancel closes the line with its draft.
        TextEntryAction::Cancel => {
            buffer.text.clear();
            return ChatAction::Exit;
        }
    }
    ChatAction::Stay
}

/// Holds the composition apart from the draft and inserts committed text. It
/// runs ahead of the keys, so an Enter in the same frame sends the commit.
fn chat_ime_system(
    mut events: MessageReader<Ime>,
    mut mode: ResMut<InputMode>,
    picker: Option<Res<super::phrase_picker::PhrasePicker>>,
) {
    for event in events.read() {
        if !matches!(*mode, InputMode::Chat(_)) {
            continue;
        }
        let InputMode::Chat(buffer) = &mut *mode else {
            continue;
        };
        match event {
            Ime::Preedit { value, .. } => buffer.composition.clone_from(value),
            Ime::Commit { value, .. } => {
                buffer.composition.clear();
                if !picker.as_deref().is_some_and(|picker| picker.is_open()) {
                    buffer.insert_composed(&ffxi_proto::text::compose_ime(value));
                }
            }
            Ime::Disabled { .. } => buffer.composition.clear(),
            Ime::Enabled { .. } => {}
        }
    }
}

fn chat_input_system(
    mut events: KeyEventStreams,
    cmd_tx: Res<CommandTx>,
    mut bindings: ResMut<Bindings>,
    mut keybinds_state: ResMut<KeybindsStateRes>,
    mut mode: ResMut<InputMode>,
    target: Res<Target>,
    mut assigner: kuluu_render::target_request::TargetAssigner,
    mut scene_state: ResMut<SceneState>,
    session_gates: SessionGates,
    mut slash_writers: SlashWriters,
    mut outcomes: FeatureOutcomes,
    mut picker: Option<ResMut<super::phrase_picker::PhrasePicker>>,
    mut text_actions: MessageReader<TextEntryAction>,
) {
    let skip = slash_writers
        .chat_handoff
        .as_mut()
        .and_then(|handoff| handoff.consumed.take())
        .unwrap_or(0);
    let pad_synth: Vec<KeyboardInput> = events.pad.read().map(|e| e.0.clone()).collect();
    let current: Vec<KeyboardInput> = events
        .keyboard
        .read()
        .chain(pad_synth.iter())
        .cloned()
        .collect();
    if let Some(handoff) = slash_writers.chat_handoff.as_deref_mut() {
        if let Some(candidate) = handoff.candidate.as_mut() {
            candidate.keys = current.iter().skip(candidate.after).cloned().collect();
            candidate.captured = true;
            handoff.ready = None;
            return;
        }
    }
    let transfer = slash_writers
        .chat_handoff
        .as_deref_mut()
        .and_then(|handoff| handoff.ready.take());
    let mut keys = Vec::new();
    if let Some(transfer) = transfer {
        let matching = matches!(&*mode, InputMode::Chat(buffer) if buffer.key_transfer == Some(transfer.token));
        if matching {
            if assigner.draft(&target).id.is_none()
                && slash_writers.provider_menu.chat_transfer_valid(
                    transfer.selection,
                    transfer.entry,
                    &scene_state.snapshot,
                )
            {
                keys = transfer.keys;
            }
            if let InputMode::Chat(buffer) = &mut *mode {
                buffer.key_transfer = None;
            }
        }
    }
    keys.extend(current.into_iter().skip(skip));
    if let InputMode::Chat(buffer) = &mut *mode {
        if buffer.channel.is_none() {
            buffer.channel = slash_writers.default_chat_mode.as_ref().map(|mode| mode.0);
        }
    }
    let inputs = keys
        .into_iter()
        .map(LineInput::Key)
        .chain(text_actions.read().cloned().map(LineInput::Action));
    for input in inputs {
        if matches!(&input, LineInput::Key(ev) if ev.state != ButtonState::Pressed) {
            continue;
        }
        // An open chat line over an event frame keeps its keys: the line
        // opened over the frame or the event started under the line. Closing
        // the line returns to the event frame.
        if let (InputMode::Chat(buffer), LineInput::Key(ev)) = (&mut *mode, &input) {
            if buffer.swallow_key == Some(ev.key_code) {
                buffer.swallow_key = None;
                continue;
            }
        }
        // Keys after the one that ends the line are dropped for this frame.
        let InputMode::Chat(buffer) = &mut *mode else {
            return;
        };
        // Escape sounds both when it empties the line and when it closes it.
        let cancelled = match &input {
            LineInput::Key(ev) => {
                buffer.composition.is_empty()
                    && bindings.matches_logical(Action::ChatExit, &ev.logical_key)
            }
            LineInput::Action(action) => matches!(action, TextEntryAction::Cancel),
        };
        let action = match input {
            LineInput::Key(ev) => {
                // The input method owns the keys while it composes.
                if !buffer.composition.is_empty() {
                    continue;
                }
                let shift = super::shift_held(events.held.as_deref());
                if picker.as_deref_mut().is_some_and(|picker| {
                    picker.handle_key(&ev.logical_key, &bindings, buffer, shift)
                }) {
                    continue;
                }
                handle_chat_key(
                    &ev.logical_key,
                    &bindings,
                    buffer,
                    &slash_writers.chat_history,
                    super::chord_text_suppressed(events.held.as_deref(), &ev.logical_key),
                )
            }
            LineInput::Action(action) => {
                apply_text_entry(action, buffer, picker.as_deref_mut(), &bindings)
            }
        };
        let written = !buffer.text.is_empty();
        let submitted = matches!(action, ChatAction::Submit);
        if cancelled {
            super::play_cue(&mut slash_writers, |table| table.ui_chat_cancel);
        }
        let entities = scene_state.snapshot.entities.clone();
        let self_pos = scene_state.snapshot.self_pos.pos;
        let mut picked = assigner.draft(&target);
        let current_target = picked.id;
        let fishing_gate = slash_writers.fishing_spot.0;
        apply_chat_action(
            action,
            &mut mode,
            &entities,
            self_pos,
            current_target,
            &mut picked,
            &cmd_tx.0,
            &mut scene_state,
            &mut bindings,
            &mut keybinds_state,
            #[cfg(unix)]
            session_gates.agent_paused.as_deref(),
            session_gates.session_event_tx.as_deref(),
            fishing_gate,
            &mut slash_writers,
            &mut outcomes,
        );
        // The sound tests the length of the line, not what its command does: a refused or
        // unknown command sounds as an accepted one, and an empty line is silent
        // (docs/charts/audio-system-sound-triggers.md).
        if submitted && written && !matches!(*mode, InputMode::Chat(_)) {
            super::play_cue(&mut slash_writers, |table| table.ui_chat_send);
        }
        // Editing or submitting chat asks for nothing when the selection stays unchanged.
        assigner.commit(&target, &picked);
    }
    if let InputMode::Chat(buffer) = &mut *mode {
        buffer.swallow_key = None;
    }
}

/// A line open at logout is discarded; history is kept.
fn release_chat_input(
    mut mode: ResMut<InputMode>,
    mut handoff: ResMut<ChatKeyHandoff>,
    mut default_mode: ResMut<kuluu_render::input_mode::DefaultChatMode>,
) {
    if matches!(*mode, InputMode::Chat(_)) {
        *mode = InputMode::World;
    }
    handoff.cancel();
    *default_mode = default();
}

#[cfg(test)]
mod plugin_tests {
    use super::*;
    use crate::view_native::command_feedback::CommandFeedbackEmitted;
    use crate::view_native::command_surface::{
        error_message, system_message, CommandFeedback, MessageResource,
    };
    use crate::view_native::AppPhase;

    fn app(with_plugin: bool) -> (App, tokio::sync::mpsc::Receiver<AgentCommand>) {
        let (cmd_tx, cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(8);
        let mut app = super::super::cs_input_lock_tests::gate_app(cmd_tx);
        app.insert_resource(InputMode::World);
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<AppPhase>();
        if with_plugin {
            app.add_plugins(ChatInputPlugin);
        }
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::InGame);
        app.update();
        (app, cmd_rx)
    }

    fn write(app: &mut App, key: Key) {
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
    }

    fn sent(rx: &mut tokio::sync::mpsc::Receiver<AgentCommand>) -> Vec<AgentCommand> {
        std::iter::from_fn(|| rx.try_recv().ok()).collect()
    }

    fn chat_text(app: &App) -> Option<String> {
        match app.world().resource::<InputMode>() {
            InputMode::Chat(buffer) => Some(buffer.text.clone()),
            _ => None,
        }
    }

    /// The chat input system reads the held modifiers, so a Ctrl chord keeps the draft.
    #[test]
    fn a_ctrl_chord_keeps_the_chat_draft_unchanged() {
        use bevy::input::keyboard::KeyCode;
        let (mut app, _rx) = app(true);
        *app.world_mut().resource_mut::<InputMode>() =
            InputMode::Chat(ChatBuffer::with_prefix("abc"));
        app.world_mut()
            .insert_resource(ButtonInput::<KeyCode>::default());
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::ControlLeft);
        write(&mut app, Key::Character("v".into()));
        app.update();
        assert_eq!(chat_text(&app).as_deref(), Some("abc"));
    }

    #[test]
    fn a_left_alt_chord_keeps_the_draft_and_composed_text_types() {
        use bevy::input::keyboard::KeyCode;
        let (mut app, _rx) = app(true);
        *app.world_mut().resource_mut::<InputMode>() =
            InputMode::Chat(ChatBuffer::with_prefix("abc"));
        app.world_mut()
            .insert_resource(ButtonInput::<KeyCode>::default());
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::AltLeft);
        write(&mut app, Key::Character("v".into()));
        app.update();
        assert_eq!(chat_text(&app).as_deref(), Some("abc"));
        write(&mut app, Key::Character("\u{e9}".into()));
        app.update();
        assert_eq!(chat_text(&app).as_deref(), Some("abc\u{e9}"));
    }

    #[test]
    fn a_chord_opened_line_does_not_type_the_chord_letter() {
        let (mut app, _rx) = app(true);
        let mut buffer = ChatBuffer::with_prefix("/say ");
        buffer.swallow_key = Some(bevy::input::keyboard::KeyCode::KeyA);
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Chat(buffer);
        write(&mut app, Key::Character("a".into()));
        app.update();
        assert_eq!(chat_text(&app).as_deref(), Some("/say "));
        write(&mut app, Key::Character("a".into()));
        app.update();
        assert_eq!(chat_text(&app).as_deref(), Some("/say a"));
    }

    /// The software keyboard's actions edit, send and close the line with no
    /// key event.
    #[test]
    fn text_entry_actions_drive_the_chat_line() {
        let (mut app, mut rx) = app(true);
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Chat(ChatBuffer::from_world());
        for action in [
            TextEntryAction::Insert("h".into()),
            TextEntryAction::Insert("x".into()),
            TextEntryAction::Backspace,
            TextEntryAction::Insert("i".into()),
            TextEntryAction::CursorLeft,
            TextEntryAction::Insert("o".into()),
            TextEntryAction::CursorRight,
        ] {
            app.world_mut().write_message(action);
        }
        app.update();
        assert_eq!(chat_text(&app).as_deref(), Some("hoi"));
        app.world_mut().write_message(TextEntryAction::Commit);
        app.update();
        assert!(matches!(
            sent(&mut rx).as_slice(),
            [AgentCommand::Chat { text, .. }] if text == "hoi"
        ));
        assert!(chat_text(&app).is_none());

        *app.world_mut().resource_mut::<InputMode>() =
            InputMode::Chat(ChatBuffer::with_prefix("abc"));
        app.world_mut().write_message(TextEntryAction::Cancel);
        app.update();
        assert!(chat_text(&app).is_none());
        assert!(sent(&mut rx).is_empty());
    }

    fn commit(app: &mut App, value: &str) {
        app.world_mut().write_message(Ime::Commit {
            window: Entity::PLACEHOLDER,
            value: value.into(),
        });
    }

    fn preedit(app: &mut App, value: &str) {
        app.world_mut().write_message(Ime::Preedit {
            window: Entity::PLACEHOLDER,
            value: value.into(),
            cursor: None,
        });
    }

    fn sent_bytes(rx: &mut tokio::sync::mpsc::Receiver<AgentCommand>) -> Vec<Vec<u8>> {
        sent(rx)
            .into_iter()
            .filter_map(|command| match command {
                AgentCommand::Chat { text, .. } => Some(ffxi_proto::text::encode(&text)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_kana_commit_enters_at_the_caret_and_is_sent_as_shift_jis() {
        let (mut app, mut rx) = app(true);
        let mut buffer = ChatBuffer::with_prefix("ab");
        buffer.move_left();
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Chat(buffer);
        commit(&mut app, "\u{304b}\u{3000}\u{ff76}");
        app.update();
        write(&mut app, Key::Enter);
        app.update();
        assert_eq!(sent_bytes(&mut rx), [b"a\x82\xA9 \x83\x4Ab".to_vec()]);
    }

    #[test]
    fn a_commit_past_the_line_limit_adds_nothing() {
        let (mut app, _rx) = app(true);
        let full = "a".repeat(119);
        *app.world_mut().resource_mut::<InputMode>() =
            InputMode::Chat(ChatBuffer::with_prefix(&full));
        commit(&mut app, "\u{304b}");
        app.update();
        assert_eq!(chat_text(&app), Some(full.clone()));
        commit(&mut app, "b");
        app.update();
        assert_eq!(chat_text(&app), Some(format!("{full}b")));
    }

    #[test]
    fn a_composition_is_held_apart_and_is_never_sent() {
        let (mut app, mut rx) = app(true);
        *app.world_mut().resource_mut::<InputMode>() =
            InputMode::Chat(ChatBuffer::with_prefix("hi"));
        preedit(&mut app, "\u{304b}");
        app.update();
        let composing = |app: &App| match app.world().resource::<InputMode>() {
            InputMode::Chat(buffer) => Some(buffer.composition.clone()),
            _ => None,
        };
        assert_eq!(composing(&app).as_deref(), Some("\u{304b}"));
        assert_eq!(chat_text(&app).as_deref(), Some("hi"));
        write(&mut app, Key::Enter);
        app.update();
        assert_eq!(chat_text(&app).as_deref(), Some("hi"));
        assert!(sent(&mut rx).is_empty());
        preedit(&mut app, "");
        commit(&mut app, "!");
        app.update();
        assert_eq!(composing(&app).as_deref(), Some(""));
        assert_eq!(chat_text(&app).as_deref(), Some("hi!"));

        preedit(&mut app, "\u{304b}");
        app.update();
        app.world_mut().write_message(TextEntryAction::Cancel);
        app.update();
        assert!(chat_text(&app).is_none());
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Chat(ChatBuffer::from_world());
        app.update();
        assert_eq!(composing(&app).as_deref(), Some(""));
    }

    #[test]
    fn typed_kana_is_still_sent_as_a_question_mark() {
        let (mut app, mut rx) = app(true);
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Chat(ChatBuffer::from_world());
        write(&mut app, Key::Character("\u{304b}".into()));
        app.update();
        write(&mut app, Key::Enter);
        app.update();
        assert_eq!(sent_bytes(&mut rx), [b"?".to_vec()]);
    }

    #[test]
    fn party_default_uses_existing_editor_and_sender_without_a_text_prefix() {
        use kuluu_render::input_mode::{ChatComposeChannel, DefaultChatMode};
        let (mut app, mut rx) = app(true);
        app.world_mut().resource_mut::<DefaultChatMode>().0 = ChatComposeChannel::Party;
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Chat(ChatBuffer::from_world());
        write(&mut app, Key::Character("hello".into()));
        app.update();
        assert_eq!(chat_text(&app).as_deref(), Some("hello"));
        assert!(sent(&mut rx).is_empty());
        write(&mut app, Key::Enter);
        app.update();
        let commands = sent(&mut rx);
        assert!(
            matches!(commands.as_slice(), [AgentCommand::Chat { kind: 4, text }] if text == "hello")
        );
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::World
        ));
    }

    #[test]
    fn empty_party_editor_escape_sends_nothing_and_logout_resets_default() {
        use kuluu_render::input_mode::{ChatComposeChannel, DefaultChatMode};
        let (mut app, mut rx) = app(true);
        app.world_mut().resource_mut::<DefaultChatMode>().0 = ChatComposeChannel::Party;
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Chat(ChatBuffer::empty());
        write(&mut app, Key::Escape);
        app.update();
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::World
        ));
        assert!(sent(&mut rx).is_empty());
        // The owner reset is exercised directly without depending on the default app phase.
        use bevy::ecs::system::RunSystemOnce;
        app.world_mut().run_system_once(release_chat_input).unwrap();
        assert_eq!(
            app.world().resource::<DefaultChatMode>().0,
            ChatComposeChannel::Say
        );
    }

    fn current_source() -> kuluu_snapshot::SelfChatSources {
        use kuluu_snapshot::{
            ChatLinkshellItem, ChatLinkshellReference, ChatLinkshellSource, ChatSourceValue,
        };
        kuluu_snapshot::SelfChatSources {
            self_id: 7,
            zone_generation: 3,
            epoch: 1,
            revision: 1,
            linkshells: std::array::from_fn(|_| ChatLinkshellSource {
                reference: ChatSourceValue::received(ChatLinkshellReference::default()),
                item: ChatSourceValue::received(ChatLinkshellItem::default()),
            }),
            linkshell_bypass: ChatSourceValue::received(0),
            unity_affiliation: ChatSourceValue::received(0),
            unity_ready: ChatSourceValue::received(false),
            unity_chat_preference: ChatSourceValue::initialized(0),
        }
    }
    fn compose(app: &mut App, channel: kuluu_render::input_mode::ChatComposeChannel, text: &str) {
        let mut buffer = ChatBuffer::with_prefix(text);
        buffer.channel = Some(channel);
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Chat(buffer);
    }
    #[test]
    fn linkshell_submission_rechecks_the_current_slot_and_bypass_without_caching_a_kind() {
        use kuluu_render::input_mode::ChatComposeChannel as Channel;
        for (channel, slot, normal) in [(Channel::Linkshell1, 0, 5), (Channel::Linkshell2, 1, 27)] {
            let (mut app, mut rx) = app(true);
            app.add_plugins(super::super::chat_availability::ChatAvailabilityPlugin);
            {
                let mut scene = app.world_mut().resource_mut::<SceneState>();
                scene.snapshot.stage = kuluu_snapshot::Stage::InZone;
                scene.snapshot.self_char_id = Some(7);
                scene.snapshot.zone_generation = 3;
                let mut source = current_source();
                source.linkshells[slot].reference.value.index = 1;
                source.linkshells[slot].item.value.item_number = 513;
                scene.snapshot.self_chat_sources = Some(source);
            }
            compose(&mut app, channel, "normal");
            write(&mut app, Key::Enter);
            app.update();
            assert!(
                matches!(sent(&mut rx).as_slice(), [AgentCommand::Chat { kind, text }] if *kind == normal && text == "normal")
            );
            compose(&mut app, channel, "bypass");
            {
                let mut scene = app.world_mut().resource_mut::<SceneState>();
                let source = scene.snapshot.self_chat_sources.as_mut().unwrap();
                source.linkshell_bypass.value = 256;
                source.linkshells[slot].reference.value.index = 0;
                source.revision += 1;
            }
            write(&mut app, Key::Enter);
            app.update();
            assert!(
                matches!(sent(&mut rx).as_slice(), [AgentCommand::Chat { kind: 24, text }] if text == "bypass")
            );
            compose(&mut app, channel, "retained");
            {
                let mut scene = app.world_mut().resource_mut::<SceneState>();
                let source = scene.snapshot.self_chat_sources.as_mut().unwrap();
                source.linkshell_bypass.value = 0;
                source.linkshells[1 - slot].reference.value.index = 1;
                source.linkshells[1 - slot].item.value.item_number = 513;
                source.revision += 1;
            }
            write(&mut app, Key::Enter);
            app.update();
            assert!(sent(&mut rx).is_empty());
            assert_eq!(chat_text(&app).as_deref(), Some("retained"));
            app.world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .self_chat_sources = None;
            write(&mut app, Key::Enter);
            app.update();
            assert!(sent(&mut rx).is_empty());
            assert_eq!(chat_text(&app).as_deref(), Some("retained"));
        }
    }
    #[test]
    fn unity_and_shout_submit_through_the_existing_sender_without_a_slot_source() {
        use kuluu_render::input_mode::ChatComposeChannel as Channel;
        for (channel, expected) in [(Channel::Unity, 33), (Channel::Shout, 1)] {
            let (mut app, mut rx) = app(true);
            compose(&mut app, channel, "body");
            write(&mut app, Key::Enter);
            app.update();
            assert!(
                matches!(sent(&mut rx).as_slice(), [AgentCommand::Chat { kind, text }] if *kind == expected && text == "body")
            );
        }
    }

    #[test]
    fn typed_literals_share_send_time_routing_and_keep_unavailable_source_text() {
        let (mut app, mut rx) = app(true);
        app.add_plugins(super::super::chat_availability::ChatAvailabilityPlugin);
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.stage = kuluu_snapshot::Stage::InZone;
            scene.snapshot.self_char_id = Some(7);
            scene.snapshot.zone_generation = 3;
            let mut source = current_source();
            source.linkshells[1].reference.value.index = 1;
            source.linkshells[1].item.value.item_number = 513;
            scene.snapshot.self_chat_sources = Some(source);
        }
        for (line, kind) in [("/linkshell2 hello", 27), ("/unity hello", 33)] {
            *app.world_mut().resource_mut::<InputMode>() =
                InputMode::Chat(ChatBuffer::with_prefix(line));
            write(&mut app, Key::Enter);
            app.update();
            assert!(
                matches!(sent(&mut rx).as_slice(), [AgentCommand::Chat { kind: actual, text }] if *actual == kind && text == "hello")
            );
        }
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_chat_sources = None;
        *app.world_mut().resource_mut::<InputMode>() =
            InputMode::Chat(ChatBuffer::with_prefix("/linkshell2 retained"));
        write(&mut app, Key::Enter);
        app.update();
        assert!(sent(&mut rx).is_empty());
        assert_eq!(chat_text(&app).as_deref(), Some("/linkshell2 retained"));
    }
    #[test]
    fn new_empty_literals_use_diagnostics_without_sending_or_changing_the_default() {
        use kuluu_render::input_mode::{ChatComposeChannel, DefaultChatMode};
        let (mut app, mut rx) = app(true);
        app.world_mut().resource_mut::<DefaultChatMode>().0 = ChatComposeChannel::Party;
        for text in ["/linkshell2", "/linkshell2   ", "/unity", "/unity   "] {
            *app.world_mut().resource_mut::<InputMode>() =
                InputMode::Chat(ChatBuffer::with_prefix(text));
            write(&mut app, Key::Enter);
            app.update();
            assert!(sent(&mut rx).is_empty());
            assert_eq!(
                app.world().resource::<DefaultChatMode>().0,
                ChatComposeChannel::Party
            );
            assert!(!matches!(
                app.world().resource::<InputMode>(),
                InputMode::Chat(_)
            ));
        }
    }

    #[test]
    fn linkshell_send_requires_a_current_projection_stamp_but_unity_and_shout_do_not_query_it() {
        use kuluu_render::input_mode::ChatComposeChannel as Channel;
        let (mut app, _) = app(true);
        app.add_plugins(super::super::chat_availability::ChatAvailabilityPlugin);
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.stage = kuluu_snapshot::Stage::InZone;
            scene.snapshot.self_char_id = Some(7);
            scene.snapshot.zone_generation = 3;
            let mut source = current_source();
            source.linkshells[0].reference.value.index = 1;
            source.linkshells[0].item.value.item_number = 513;
            scene.snapshot.self_chat_sources = Some(source);
        }
        app.update();
        let facade = app
            .world()
            .resource::<super::super::chat_availability::SelfChatAvailability>();
        let snapshot = &app.world().resource::<SceneState>().snapshot;
        assert_eq!(
            compose_kind(Channel::Linkshell1, Some(facade), snapshot),
            Ok(5)
        );
        for changed in 0..5 {
            let mut current = snapshot.clone();
            match changed {
                0 => current.self_char_id = Some(8),
                1 => current.zone_generation += 1,
                2 => current.self_chat_sources.as_mut().unwrap().epoch += 1,
                3 => current.self_chat_sources.as_mut().unwrap().revision += 1,
                _ => current.stage = kuluu_snapshot::Stage::Disconnected,
            }
            assert_eq!(
                compose_kind(Channel::Linkshell1, Some(facade), &current),
                Err(ChatSendUnavailable::Source)
            );
            assert_eq!(compose_kind(Channel::Unity, Some(facade), &current), Ok(33));
            assert_eq!(compose_kind(Channel::Shout, Some(facade), &current), Ok(1));
        }
    }

    /// Escape sounds when it empties a line and when it closes one; Enter sounds for a line
    /// with text, whatever its command does.
    #[test]
    fn the_chat_line_plays_the_confirm_and_cancel_cues() {
        use kuluu_render::audio::{SfxEvent, SystemSfxTable};
        let (mut app, _rx) = app(true);
        app.insert_resource(SystemSfxTable::reference_baseline());
        let heard = |app: &mut App| -> Vec<u32> {
            app.world_mut()
                .resource_mut::<Messages<SfxEvent>>()
                .drain()
                .map(|event| event.se_id)
                .collect()
        };
        for line in ["/say hello", "/zzzqq", "/tell", " "] {
            submit_line(&mut app, line);
            assert_eq!(heard(&mut app), [2], "{line:?}");
        }
        submit_line(&mut app, "");
        assert!(heard(&mut app).is_empty(), "an empty line");
        *app.world_mut().resource_mut::<InputMode>() =
            InputMode::Chat(ChatBuffer::with_prefix("draft"));
        write(&mut app, Key::Escape);
        app.update();
        assert_eq!(heard(&mut app), [3]);
        write(&mut app, Key::Escape);
        app.update();
        assert_eq!(heard(&mut app), [3]);
    }

    fn submit_line(app: &mut App, line: &str) {
        *app.world_mut().resource_mut::<InputMode>() =
            InputMode::Chat(ChatBuffer::with_prefix(line));
        write(app, Key::Enter);
        app.update();
    }

    fn emitted_feedback(app: &mut App) -> Vec<CommandFeedback> {
        app.world_mut()
            .resource_mut::<Messages<CommandFeedbackEmitted>>()
            .drain()
            .map(|CommandFeedbackEmitted(feedback)| feedback)
            .collect()
    }

    /// The refusal reads the worn costume model, so it holds without the Costume effect.
    #[test]
    fn rest_under_a_costume_is_refused_and_sends_nothing() {
        const OWN_ID: u32 = 7;
        let (mut app, mut rx) = app(true);
        let mut own = super::super::text_tokens::tests::named_entity(OWN_ID, "Me");
        own.costume = Some(1);
        let mut scene = app.world_mut().resource_mut::<SceneState>();
        scene.snapshot.self_char_id = Some(OWN_ID);
        scene.snapshot.entities = vec![own];
        for line in ["/heal", "/sit"] {
            submit_line(&mut app, line);
            assert_eq!(
                emitted_feedback(&mut app),
                [CommandFeedback::game_message(
                    MessageResource::Errors,
                    error_message::WHILE_IN_COSTUME
                )],
                "{line}"
            );
            assert!(sent(&mut rx).is_empty(), "{line}");
        }
    }

    /// `/chatmode shout` sets the default; the next plain line is a shout
    /// (kuluu-next-1yjl.58).
    #[test]
    fn chatmode_shout_sends_the_next_plain_line_as_a_shout() {
        use kuluu_render::input_mode::{ChatComposeChannel, DefaultChatMode};
        let (mut app, mut rx) = app(true);
        submit_line(&mut app, "/chatmode shout");
        assert_eq!(
            app.world().resource::<DefaultChatMode>().0,
            ChatComposeChannel::Shout
        );
        assert!(sent(&mut rx).is_empty());
        submit_line(&mut app, "shoutline");
        let commands = sent(&mut rx);
        assert!(
            matches!(commands.as_slice(), [AgentCommand::Chat { kind: 1, text }] if text == "shoutline"),
            "{commands:?}"
        );
        submit_line(&mut app, "/chatmode say");
        assert_eq!(
            app.world().resource::<DefaultChatMode>().0,
            ChatComposeChannel::Say
        );
    }

    /// `/yell hello` sends chat kind 26 once and echoes a yell line locally
    /// (kuluu-next-1yjl.19).
    #[test]
    fn yell_sends_kind_26_once_and_echoes_a_yell_line() {
        let (mut app, mut rx) = app(true);
        submit_line(&mut app, "/yell hello");
        let commands = sent(&mut rx);
        assert!(
            matches!(commands.as_slice(), [AgentCommand::Chat { kind: 26, text }] if text == "hello"),
            "{commands:?}"
        );
        let scene = app.world().resource::<SceneState>();
        let echoed = scene
            .local_toasts
            .iter()
            .any(|line| line.channel == kuluu_snapshot::ChatChannel::Yell && line.text == "hello");
        assert!(echoed);
    }

    #[test]
    fn rest_from_a_sit_is_refused_and_the_character_stays_seated() {
        use kuluu_render::combat_stance::{RestKind, RestStance};
        let (mut app, mut rx) = app(true);
        app.world_mut().resource_mut::<RestStance>().kind = RestKind::Sit;
        submit_line(&mut app, "/heal");
        assert_eq!(
            emitted_feedback(&mut app),
            [CommandFeedback::game_message(
                MessageResource::Errors,
                error_message::WHILE_SITTING
            )]
        );
        assert!(sent(&mut rx).is_empty());
        assert_eq!(app.world().resource::<RestStance>().kind, RestKind::Sit);
    }

    /// A defeated player's refused commands, say text and shout text print the
    /// unconscious refusal and send nothing. Party chat still sends.
    #[test]
    fn a_defeated_player_is_refused_heal_magic_and_say() {
        use crate::test_support::SELF_ID;
        let (mut app, mut rx) = app(true);
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.self_char_id = Some(SELF_ID);
            scene.snapshot.party = vec![kuluu_snapshot::PartyMember {
                id: SELF_ID,
                act_index: 0,
                name: None,
                hp: 0,
                mp: 0,
                tp: 0,
                hp_pct: 0,
                mp_pct: 0,
                zone_no: 0,
                main_job: 0,
                main_job_lv: 0,
                sub_job: 0,
                sub_job_lv: 0,
                is_party_leader: false,
                is_alliance_leader: false,
                party_no: 0,
                is_level_sync: false,
                in_mog_house: false,
            }];
        }
        for line in ["/heal", "/say hello", "hello", "/echo hi", "/shout hello"] {
            submit_line(&mut app, line);
            assert_eq!(
                emitted_feedback(&mut app),
                [CommandFeedback::game_message(
                    MessageResource::Errors,
                    error_message::WHILE_UNCONSCIOUS
                )],
                "{line}"
            );
        }
        assert!(sent(&mut rx).is_empty());

        let mut shout_buffer = ChatBuffer::with_prefix("hello");
        shout_buffer.channel = Some(kuluu_render::input_mode::ChatComposeChannel::Shout);
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Chat(shout_buffer);
        write(&mut app, Key::Enter);
        app.update();
        assert_eq!(
            emitted_feedback(&mut app),
            [CommandFeedback::game_message(
                MessageResource::Errors,
                error_message::WHILE_UNCONSCIOUS
            )]
        );
        assert!(sent(&mut rx).is_empty());

        submit_line(&mut app, "/party hello");
        let party = ffxi_proto::map::chat_kind::PARTY;
        let commands = sent(&mut rx);
        assert!(
            matches!(
                commands.as_slice(),
                [AgentCommand::Chat { kind, text }] if *kind == party && text == "hello"
            ),
            "{commands:?}"
        );
        assert!(
            !emitted_feedback(&mut app).contains(&CommandFeedback::game_message(
                MessageResource::Errors,
                error_message::WHILE_UNCONSCIOUS
            ))
        );
    }

    #[test]
    fn a_typed_spell_is_refused_in_the_mog_house_and_cast_outside() {
        use crate::test_support::SELF_ID;
        let (mut app, mut rx) = app(true);
        app.insert_resource(crate::view_native::slash_commands::all_plugin_commands());
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.self_char_id = Some(SELF_ID);
            scene.snapshot.entities = vec![super::super::sub_target_pick_tests::ent(
                SELF_ID,
                kuluu_snapshot::EntityKind::Pc,
                0.0,
            )];
            scene.snapshot.myroom = Some(kuluu_snapshot::MyRoom {
                model: 257,
                sub_map: 0,
            });
        }
        for line in ["/magic \"Cure\" <me>", "/magic \"Cure\" <st>"] {
            submit_line(&mut app, line);
            assert_eq!(
                emitted_feedback(&mut app),
                [CommandFeedback::game_message(
                    MessageResource::Errors,
                    error_message::CANNOT_USE_HERE
                )],
                "{line}"
            );
            assert!(matches!(
                app.world().resource::<InputMode>(),
                InputMode::World
            ));
        }
        assert!(sent(&mut rx).is_empty());

        app.world_mut().resource_mut::<SceneState>().snapshot.myroom = None;
        submit_line(&mut app, "/magic \"Cure\" <me>");
        let commands = sent(&mut rx);
        assert!(
            matches!(
                commands.as_slice(),
                [AgentCommand::Action {
                    kind: kuluu_session::state::ActionKind::CastMagic { .. },
                    ..
                }]
            ),
            "{commands:?}"
        );
    }

    #[test]
    fn sit_while_resting_is_refused_and_the_character_keeps_resting() {
        use kuluu_render::combat_stance::{RestKind, RestStance};
        let (mut app, mut rx) = app(true);
        app.world_mut().resource_mut::<RestStance>().kind = RestKind::Heal;
        submit_line(&mut app, "/sit");
        assert_eq!(
            emitted_feedback(&mut app),
            [CommandFeedback::game_message(
                MessageResource::Errors,
                error_message::WHILE_HEALING
            )]
        );
        assert!(sent(&mut rx).is_empty());
        assert_eq!(app.world().resource::<RestStance>().kind, RestKind::Heal);
    }

    /// The reference poses at the server status and never at the send
    /// (docs/play-clip-sequences-paired-implement-084c-w316-20261224.json).
    #[test]
    fn a_typed_rest_poses_once_when_the_late_server_status_arrives() {
        use ffxi_proto::decode::animation;
        use kuluu_render::combat_stance::{
            reconcile_self_rest_stance_system, RestKind, RestStance,
        };
        const FRAME: std::time::Duration = std::time::Duration::from_millis(33);
        const IN_FLIGHT_FRAMES: usize = 90;

        for (line, status, rest) in [
            ("/heal", animation::HEALING, RestKind::Heal),
            ("/sit", animation::SIT, RestKind::Sit),
        ] {
            let (mut app, mut rx) = app(true);
            app.init_resource::<Time>()
                .add_systems(Update, reconcile_self_rest_stance_system);
            app.world_mut().resource_mut::<SceneState>().snapshot.stage =
                kuluu_snapshot::Stage::InZone;

            let mut poses = vec![RestKind::None];
            for (before, after) in [(animation::NONE, status), (status, animation::NONE)] {
                submit_line(&mut app, line);
                for answer in [before, after] {
                    app.world_mut()
                        .resource_mut::<SceneState>()
                        .snapshot
                        .self_server_status = answer;
                    for _ in 0..IN_FLIGHT_FRAMES {
                        app.world_mut().resource_mut::<Time>().advance_by(FRAME);
                        app.update();
                        let pose = app.world().resource::<RestStance>().kind;
                        if poses.last() != Some(&pose) {
                            poses.push(pose);
                        }
                    }
                }
            }
            assert_eq!(poses, [RestKind::None, rest, RestKind::None], "{line}");
            assert_eq!(sent(&mut rx).len(), 2, "{line}: one request for each line");
        }
    }

    /// The reference sent mode 0 for `/sit`, 1 for `/sit on` and 2 for
    /// `/sit off`, and sent it again when the pose did not change.
    #[test]
    fn each_sit_command_asks_the_server_for_the_pose() {
        use kuluu_session::state::HealMode;
        let (mut app, mut rx) = app(true);
        for (line, mode) in [
            ("/sit", HealMode::Toggle),
            ("/sit on", HealMode::On),
            ("/sit on", HealMode::On),
            ("/sit off", HealMode::Off),
            ("/sit off", HealMode::Off),
        ] {
            submit_line(&mut app, line);
            let commands = sent(&mut rx);
            assert!(
                matches!(commands[..], [AgentCommand::Sit { mode: got }] if got == mode),
                "{line}: {commands:?}"
            );
        }
    }

    #[test]
    fn sit_and_stand_add_no_chat_line() {
        let (mut app, _rx) = app(true);
        for _ in 0..2 {
            submit_line(&mut app, "/sit");
            assert!(emitted_feedback(&mut app).is_empty());
        }
        assert!(app.world().resource::<SceneState>().local_toasts.is_empty());
    }

    #[test]
    fn names_hides_overhead_names_and_prints_nothing() {
        use kuluu_render::nameplate_billboard::OverheadNames;
        let (mut app, mut rx) = app(true);
        app.init_resource::<OverheadNames>();
        submit_line(&mut app, "/names");
        assert!(!app.world().resource::<OverheadNames>().shown);
        submit_line(&mut app, "/names on");
        assert!(app.world().resource::<OverheadNames>().shown);
        assert!(app.world().resource::<SceneState>().local_toasts.is_empty());
        assert!(sent(&mut rx).is_empty());
    }

    #[test]
    fn timestamp_stamps_the_talk_lines_that_follow_and_not_its_own_report() {
        let (mut app, _rx) = app(true);
        submit_line(&mut app, "/timestamp");
        submit_line(&mut app, "/say hello");
        submit_line(&mut app, "/item");
        submit_line(&mut app, "/timestamp off");
        submit_line(&mut app, "/say bye");
        let scene = app.world().resource::<SceneState>();
        let stamped: Vec<(&str, bool)> = scene
            .local_toasts
            .iter()
            .map(|line| (line.text.as_str(), !line.stamp.is_empty()))
            .collect();
        // The option lines need the install's table, which this app lacks.
        assert_eq!(
            stamped,
            [
                ("hello", true),
                (">> /item", false),
                ("...A command error occurred.", false),
                ("bye", false),
            ]
        );
    }

    #[test]
    fn party_chat_outside_a_party_sends_the_line_and_adds_the_no_members_message() {
        let (mut app, mut rx) = app(true);
        submit_line(&mut app, "/party hello");
        assert!(matches!(
            sent(&mut rx).as_slice(),
            [AgentCommand::Chat { kind: 4, text }] if text == "hello"
        ));
        assert_eq!(
            emitted_feedback(&mut app),
            [CommandFeedback::game_message(
                MessageResource::System,
                system_message::NO_PARTY_MEMBERS
            )]
        );

        let member = |id| kuluu_snapshot::PartyMember {
            id,
            act_index: 0,
            name: None,
            hp: 1,
            mp: 0,
            tp: 0,
            hp_pct: 100,
            mp_pct: 100,
            zone_no: 231,
            main_job: 1,
            main_job_lv: 1,
            sub_job: 0,
            sub_job_lv: 0,
            is_party_leader: false,
            is_alliance_leader: false,
            party_no: 0,
            is_level_sync: false,
            in_mog_house: false,
        };
        app.world_mut().resource_mut::<SceneState>().snapshot.party = vec![member(3), member(4)];
        submit_line(&mut app, "/party hello");
        assert_eq!(sent(&mut rx).len(), 1);
        assert!(emitted_feedback(&mut app).is_empty());
    }

    #[test]
    fn text_dispatch_works_without_minimap_widget_or_topdown_backend() {
        use kuluu_render::minimap::{MinimapView, MinimapVisible, MinimapZoom};
        use kuluu_render::minimap_bake::TopdownCullPolicy;
        let (mut app, mut rx) = app(true);
        app.world_mut().remove_resource::<MinimapView>();
        app.world_mut().remove_resource::<MinimapVisible>();
        app.world_mut().remove_resource::<MinimapZoom>();
        app.world_mut().remove_resource::<TopdownCullPolicy>();
        for (line, expected) in [
            ("//minimap", "visible=unavailable cull=unavailable"),
            ("//minimap zoom in", "minimap widget unavailable"),
            ("//minimap cull 7", "top-down backend unavailable"),
            ("//minimap mode auto", "mode=auto"),
        ] {
            submit_line(&mut app, line);
            assert!(
                app.world()
                    .resource::<SceneState>()
                    .local_toasts
                    .iter()
                    .any(|msg| msg.text.contains(expected)),
                "{line}"
            );
        }
        submit_line(&mut app, "/map");
        assert_eq!(menu_kinds(&app), [MenuKind::Map]);
        assert!(sent(&mut rx).is_empty());
    }

    fn map_app() -> (App, tokio::sync::mpsc::Receiver<AgentCommand>) {
        use crate::view_native::input::{AutoRun, WorldInputClaim};
        let (mut app, rx) = app(true);
        app.init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<crate::view_native::gamepad_input::PadPressed>()
            .init_resource::<WorldInputClaim>()
            .init_resource::<AutoRun>()
            .init_resource::<kuluu_render::CameraMode>()
            .init_resource::<kuluu_render::CameraTransition>()
            .init_resource::<kuluu_render::ChaseCamera>()
            .init_resource::<kuluu_render::CursorLockRequest>()
            .init_resource::<kuluu_render::combat_stance::WalkMode>()
            .init_resource::<kuluu_render::hud_hide::HudHidden>()
            .add_message::<bevy::window::WindowCloseRequested>()
            .add_systems(
                Update,
                crate::view_native::input::handle_input_system
                    .before(super::super::text_input_system),
            );
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.stage = kuluu_snapshot::Stage::InZone;
            scene.snapshot.self_char_id = Some(3);
            scene.snapshot.zone_id = Some(231);
        }
        app.update();
        (app, rx)
    }

    fn map_key(app: &mut App, key_code: KeyCode, logical_key: Key) {
        {
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.clear();
            keys.press(key_code);
        }
        app.world_mut()
            .resource_mut::<Messages<KeyboardInput>>()
            .write(KeyboardInput {
                key_code,
                logical_key,
                state: ButtonState::Pressed,
                text: None,
                repeat: false,
                window: Entity::PLACEHOLDER,
            });
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset_all();
    }

    fn type_menu_command(app: &mut App, command: &str) {
        map_key(app, KeyCode::Slash, Key::Character("/".into()));
        assert_eq!(chat_text(app).as_deref(), Some("/"));
        for c in command.chars() {
            let code = match c {
                'a' => KeyCode::KeyA,
                'e' => KeyCode::KeyE,
                'i' => KeyCode::KeyI,
                'm' => KeyCode::KeyM,
                'p' => KeyCode::KeyP,
                'q' => KeyCode::KeyQ,
                's' => KeyCode::KeyS,
                'o' => KeyCode::KeyO,
                'r' => KeyCode::KeyR,
                't' => KeyCode::KeyT,
                'd' => KeyCode::KeyD,
                'k' => KeyCode::KeyK,
                'h' => KeyCode::KeyH,
                'l' => KeyCode::KeyL,
                'u' => KeyCode::KeyU,
                'g' => KeyCode::KeyG,
                _ => panic!("test command key not specified: {c}"),
            };
            map_key(app, code, Key::Character(c.to_string().into()));
        }
        assert_eq!(chat_text(app), Some(format!("/{command}")));
        map_key(app, KeyCode::Enter, Key::Enter);
    }

    fn menu_kinds(app: &App) -> Vec<MenuKind> {
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            panic!("expected an open menu");
        };
        stack.levels.iter().map(|level| level.kind).collect()
    }

    fn help_desk_app() -> (App, tokio::sync::mpsc::Receiver<AgentCommand>) {
        use kuluu_render::hud::menu_navigation::MenuNavigationPlugin;
        let (mut app, rx) = map_app();
        app.insert_resource(crate::view_native::slash_commands::SlashCommandRegistry::default())
            .insert_resource(kuluu_render::hud::help_desk::HelpDeskPresentationReady(
                true,
            ))
            .add_plugins(crate::view_native::slash_commands::StatusMenuCommandsPlugin)
            .add_plugins((
                MenuNavigationPlugin,
                super::super::provider_menu::NativeProviderMenuInputPlugin,
                super::super::help_desk::HelpDeskMenuPlugin,
            ));
        // Synthetic family identity exercises alias dispatch without asserting an original command ID.
        let entries = ["supportdesk", "sd", "helpdesk"]
            .into_iter()
            .map(|name| ffxi_dat::main_dll::ClientCommand {
                name: name.into(),
                id: 42,
                flags: 0,
            })
            .collect();
        app.insert_resource(crate::view_native::command_surface::CommandSurface::new(
            ffxi_dat::main_dll::CommandTable::from_entries(entries),
        ));
        app.update();
        (app, rx)
    }

    fn help_desk_cursor(app: &App) -> usize {
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            panic!("expected Help Desk menu");
        };
        stack.current().unwrap().cursor
    }

    #[test]
    fn ordinary_help_desk_aliases_open_silently_and_escape_to_world() {
        use kuluu_render::hud::menu_navigation::{MenuPageId, MenuRoute};
        for word in ["supportdesk", "sd", "helpdesk"] {
            let (mut app, mut rx) = help_desk_app();
            type_menu_command(&mut app, word);
            assert_eq!(
                menu_kinds(&app),
                [MenuKind::Provided {
                    route: MenuRoute::HelpDesk,
                    page: MenuPageId::ROOT
                }]
            );
            assert_eq!(help_desk_cursor(&app), 0);
            map_key(&mut app, KeyCode::Enter, Key::Enter);
            assert_eq!(help_desk_cursor(&app), 0);
            map_key(&mut app, KeyCode::ArrowUp, Key::ArrowUp);
            assert_eq!(help_desk_cursor(&app), 0);
            map_key(&mut app, KeyCode::ArrowDown, Key::ArrowDown);
            assert_eq!(help_desk_cursor(&app), 1);
            map_key(&mut app, KeyCode::Escape, Key::Escape);
            assert!(matches!(
                app.world().resource::<InputMode>(),
                InputMode::World
            ));
            assert!(
                app.world().resource::<SceneState>().local_toasts.is_empty(),
                "{word}"
            );
            assert!(sent(&mut rx).is_empty(), "{word}");
        }
    }

    #[test]
    fn guide_and_primer_open_the_primer_directly_and_escape_to_world() {
        use ffxi_dat::primer::{PrimerEntry, PrimerTables, PrimerTopic};
        use kuluu_render::hud::menu_navigation::MenuRoute;
        for word in ["guide", "primer"] {
            let (mut app, mut rx) = help_desk_app();
            let entry = PrimerEntry {
                id: 1,
                label: "Movement".into(),
                titles: vec!["Movement".into(); 3],
                description: String::new(),
                page_index: 1,
                page_count: 3,
            };
            let topic = PrimerTopic {
                label: "Basics".into(),
                description: String::new(),
                entries: vec![1],
            };
            let data = super::super::help_desk_pages::HelpDeskData {
                primer: Some(PrimerTables::from_parts(vec![topic], vec![entry])),
                ..Default::default()
            };
            app.init_resource::<Time>()
                .add_plugins(super::super::help_desk_pages::HelpDeskPagesPlugin);
            // The plugin's first frame reloads the data from the absent install.
            app.update();
            app.insert_resource(data);
            let entries = [word]
                .into_iter()
                .map(|name| ffxi_dat::main_dll::ClientCommand {
                    name: name.into(),
                    id: 43,
                    flags: 0,
                })
                .collect();
            app.insert_resource(crate::view_native::command_surface::CommandSurface::new(
                ffxi_dat::main_dll::CommandTable::from_entries(entries),
            ));
            app.update();
            app.update();
            assert!(app
                .world()
                .resource::<kuluu_render::hud::menu_navigation::MenuProviders>()
                .projection(
                    MenuRoute::HelpDesk,
                    super::super::help_desk_pages::PRIMER_TOPICS
                )
                .is_some());
            type_menu_command(&mut app, word);
            assert_eq!(
                menu_kinds(&app),
                [MenuKind::Provided {
                    route: MenuRoute::HelpDesk,
                    page: super::super::help_desk_pages::PRIMER_TOPICS
                }],
                "{word}"
            );
            map_key(&mut app, KeyCode::Escape, Key::Escape);
            assert!(
                matches!(app.world().resource::<InputMode>(), InputMode::World),
                "{word}"
            );
            assert!(app.world().resource::<SceneState>().local_toasts.is_empty());
            assert!(sent(&mut rx).is_empty());
        }
    }

    #[test]
    fn help_desk_back_preserves_root_origin_and_direct_back_reaches_world() {
        for direct in [false, true] {
            let (mut app, mut rx) = help_desk_app();
            if direct {
                type_menu_command(&mut app, "supportdesk");
            } else {
                let mut stack = MenuStack::root();
                stack.current_mut().unwrap().cursor = 19;
                app.insert_resource(InputMode::Menu(stack));
                map_key(&mut app, KeyCode::Enter, Key::Enter);
            }
            assert_eq!(help_desk_cursor(&app), 0);
            for _ in 0..6 {
                map_key(&mut app, KeyCode::ArrowDown, Key::ArrowDown);
            }
            assert_eq!(help_desk_cursor(&app), 5);
            map_key(&mut app, KeyCode::Enter, Key::Enter);
            if direct {
                assert!(matches!(
                    app.world().resource::<InputMode>(),
                    InputMode::World
                ));
            } else {
                assert_eq!(menu_kinds(&app), [MenuKind::Root]);
                assert_eq!(help_desk_cursor(&app), 19);
                map_key(&mut app, KeyCode::Enter, Key::Enter);
                assert_eq!(help_desk_cursor(&app), 0);
                map_key(&mut app, KeyCode::Escape, Key::Escape);
                assert_eq!(help_desk_cursor(&app), 19);
                map_key(&mut app, KeyCode::Escape, Key::Escape);
                assert!(matches!(
                    app.world().resource::<InputMode>(),
                    InputMode::World
                ));
            }
            assert!(app.world().resource::<SceneState>().local_toasts.is_empty());
            assert!(sent(&mut rx).is_empty());
        }
    }

    #[test]
    fn unavailable_help_desk_presentation_cannot_open_a_dangling_direct_stack() {
        let (mut app, mut rx) = help_desk_app();
        app.world_mut()
            .resource_mut::<kuluu_render::hud::help_desk::HelpDeskPresentationReady>()
            .0 = false;
        app.update();
        type_menu_command(&mut app, "supportdesk");
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::World
        ));
        assert!(app.world().resource::<SceneState>().local_toasts.is_empty());
        type_menu_command(&mut app, "map");
        assert_eq!(menu_kinds(&app), [MenuKind::Map]);
        assert!(sent(&mut rx).is_empty());
    }

    #[test]
    fn direct_provider_chat_entry_requires_current_owner_input_and_projection() {
        use kuluu_render::hud::menu_navigation::{
            MenuProviders, MenuRoute, ProviderMenuInputAvailable,
        };
        for missing in ["owner", "input", "projection"] {
            let (mut app, mut rx) = help_desk_app();
            match missing {
                "owner" => {
                    app.world_mut()
                        .resource_mut::<kuluu_render::hud::help_desk::HelpDeskPresentationReady>()
                        .0 = false;
                    let owner = app
                        .world()
                        .resource::<MenuProviders>()
                        .owner(MenuRoute::HelpDesk)
                        .unwrap();
                    app.world_mut()
                        .resource_mut::<MenuProviders>()
                        .unregister(MenuRoute::HelpDesk, owner)
                        .unwrap();
                }
                "input" => {
                    app.world_mut()
                        .remove_resource::<ProviderMenuInputAvailable>();
                }
                "projection" => {
                    app.world_mut()
                        .resource_mut::<kuluu_render::hud::help_desk::HelpDeskPresentationReady>()
                        .0 = false;
                }
                _ => unreachable!(),
            }
            app.update();
            type_menu_command(&mut app, "sd");
            assert!(
                matches!(app.world().resource::<InputMode>(), InputMode::World),
                "{missing}"
            );
            assert!(
                app.world().resource::<SceneState>().local_toasts.is_empty(),
                "{missing}"
            );
            assert!(sent(&mut rx).is_empty(), "{missing}");
        }
    }

    #[test]
    fn direct_provider_submit_drops_buffered_keys_and_retains_lifecycle_cleanup() {
        use kuluu_render::hud::menu_navigation::{MenuPageId, MenuRoute};
        let (mut app, mut rx) = help_desk_app();
        app.insert_resource(InputMode::Chat(ChatBuffer::with_prefix("/supportdesk")));
        write(&mut app, Key::Enter);
        write(&mut app, Key::Enter);
        write(&mut app, Key::ArrowDown);
        write(&mut app, Key::Escape);
        app.update();
        assert_eq!(
            menu_kinds(&app),
            [MenuKind::Provided {
                route: MenuRoute::HelpDesk,
                page: MenuPageId::ROOT
            }]
        );
        assert_eq!(help_desk_cursor(&app), 0);
        map_key(&mut app, KeyCode::Escape, Key::Escape);
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::World
        ));
        type_menu_command(&mut app, "helpdesk");
        assert_eq!(help_desk_cursor(&app), 0);
        app.world_mut().resource_mut::<SceneState>().snapshot.stage =
            kuluu_snapshot::Stage::Disconnected;
        app.update();
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::World
        ));
        assert!(app.world().resource::<SceneState>().local_toasts.is_empty());
        assert!(sent(&mut rx).is_empty());
    }

    #[test]
    fn ordinary_map_command_opens_silently_and_closes_directly_to_world() {
        use kuluu_render::hud::map_screen::{MapScreenState, MapSubMode};
        let (mut app, mut rx) = map_app();
        app.world_mut().resource_mut::<Target>().id = Some(77);
        let before_chat = app.world().resource::<SceneState>().snapshot.chat.len();
        let before_toasts = app.world().resource::<SceneState>().local_toasts.len();
        type_menu_command(&mut app, "map");
        assert_eq!(menu_kinds(&app), [MenuKind::Map]);
        let map = app.world().resource::<MapScreenState>();
        assert_eq!(map.mode, MapSubMode::Command);
        assert_eq!(map.cursor, 0);
        assert_eq!(app.world().resource::<Target>().id, Some(77));
        assert_eq!(
            app.world().resource::<SceneState>().snapshot.chat.len(),
            before_chat
        );
        assert_eq!(
            app.world().resource::<SceneState>().local_toasts.len(),
            before_toasts
        );
        assert!(sent(&mut rx).is_empty());
        map_key(&mut app, KeyCode::Escape, Key::Escape);
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::World
        ));
        assert_eq!(app.world().resource::<Target>().id, Some(77));
        assert_eq!(
            app.world().resource::<SceneState>().local_toasts.len(),
            before_toasts
        );
        assert!(sent(&mut rx).is_empty());
    }

    #[test]
    fn root_map_cancel_retains_its_parent_row() {
        let (mut app, mut rx) = map_app();
        let mut stack = MenuStack::root();
        stack.current_mut().unwrap().cursor = 11;
        app.insert_resource(InputMode::Menu(stack));
        map_key(&mut app, KeyCode::Enter, Key::Enter);
        assert_eq!(menu_kinds(&app), [MenuKind::Root, MenuKind::Map]);
        map_key(&mut app, KeyCode::Escape, Key::Escape);
        assert_eq!(menu_kinds(&app), [MenuKind::Root]);
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            unreachable!()
        };
        assert_eq!(stack.current().unwrap().cursor, 11);
        assert!(sent(&mut rx).is_empty());
    }

    #[test]
    fn direct_map_nested_cancel_returns_to_map_before_world() {
        use kuluu_render::hud::map_screen::{MapScreenState, MapSubMode};
        let (mut app, mut rx) = map_app();
        type_menu_command(&mut app, "map");
        map_key(&mut app, KeyCode::Enter, Key::Enter);
        assert_eq!(
            app.world().resource::<MapScreenState>().mode,
            MapSubMode::Markers
        );
        map_key(&mut app, KeyCode::Escape, Key::Escape);
        assert_eq!(menu_kinds(&app), [MenuKind::Map]);
        assert_eq!(
            app.world().resource::<MapScreenState>().mode,
            MapSubMode::Command
        );
        assert_eq!(app.world().resource::<MapScreenState>().cursor, 0);
        map_key(&mut app, KeyCode::Escape, Key::Escape);
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::World
        ));
        assert!(sent(&mut rx).is_empty());
        assert!(app.world().resource::<SceneState>().local_toasts.is_empty());
    }

    /// The reference refuses a bare `/equip` in chat and opens no menu.
    #[test]
    fn equip_without_arguments_prints_the_command_error_and_opens_no_menu() {
        let (mut app, mut rx) = map_app();
        type_menu_command(&mut app, "equip");
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::World
        ));
        let scene = app.world().resource::<SceneState>();
        let lines: Vec<&str> = scene.local_toasts.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(lines, [">> /equip", "...A command error occurred."]);
        assert!(sent(&mut rx).is_empty());
    }

    /// Space opens the line in the shared world handler; letters typed in the
    /// same frame land in the line, and the opening Space does not.
    #[test]
    fn keys_after_the_opening_key_in_one_frame_reach_the_line() {
        let (mut app, _rx) = app(true);
        write(&mut app, Key::Space);
        write(&mut app, Key::Character("h".into()));
        write(&mut app, Key::Character("i".into()));
        app.update();
        assert_eq!(chat_text(&app).as_deref(), Some("hi"));
        assert!(
            matches!(app.world().resource::<InputMode>(), InputMode::Chat(buffer) if buffer.key_transfer.is_none())
        );
        assert!(app.world().resource::<ChatKeyHandoff>().ready.is_none());
    }

    #[test]
    fn enter_submits_once_and_returns_to_the_world() {
        let (mut app, mut rx) = app(true);
        app.insert_resource(InputMode::Chat(ChatBuffer::with_prefix("hello")));
        write(&mut app, Key::Enter);
        write(&mut app, Key::Enter);
        app.update();
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::World
        ));
        let chats: Vec<_> = sent(&mut rx)
            .into_iter()
            .filter(|c| matches!(c, AgentCommand::Chat { .. }))
            .collect();
        assert_eq!(
            chats,
            [AgentCommand::Chat {
                kind: 0,
                text: "hello".into()
            }],
            "the second Enter is dropped with the frame, not sent again"
        );
        assert_eq!(app.world().resource::<ChatHistory>().len(), 1);
    }

    /// The first Escape clears a typed line; the next one closes it.
    #[test]
    fn escape_clears_then_closes_the_line() {
        let (mut app, mut rx) = app(true);
        app.insert_resource(InputMode::Chat(ChatBuffer::with_prefix("draft")));
        write(&mut app, Key::Escape);
        app.update();
        assert_eq!(chat_text(&app).as_deref(), Some(""));
        write(&mut app, Key::Escape);
        app.update();
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::World
        ));
        assert!(sent(&mut rx).is_empty());
    }

    #[test]
    fn logout_closes_an_open_line() {
        let (mut app, _rx) = app(true);
        app.insert_resource(InputMode::Chat(ChatBuffer::with_prefix("draft")));
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::Launcher);
        app.update();
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::World
        ));
    }

    /// Without the plugin, chat mode takes no keys and world input still
    /// opens it.
    #[test]
    fn omitting_the_plugin_leaves_the_line_unedited() {
        let (mut app, mut rx) = app(false);
        write(&mut app, Key::Space);
        write(&mut app, Key::Character("h".into()));
        app.update();
        assert_eq!(chat_text(&app).as_deref(), Some(""));
        write(&mut app, Key::Enter);
        app.update();
        assert!(sent(&mut rx).is_empty());
    }
}
