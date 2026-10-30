use super::*;

/// Owns chat line input (kuluu-next-7m8.7): editing keys, history recall,
/// submission through slash dispatch or chat send, the mode change that
/// follows, and logout cleanup. Opening chat stays with the world handlers
/// that choose a prefix; the session keeps text encoding and packet limits.
/// Without this plugin chat mode takes no keys.
pub struct ChatInputPlugin;

impl Plugin for ChatInputPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::AppPhase;
        app.init_resource::<ChatKeyHandoff>()
            .add_systems(
                Update,
                chat_input_system
                    .after(super::text_input_system)
                    .before(super::mouse_nav_dispatch_system)
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(OnExit(AppPhase::InGame), release_chat_input);
    }
}

/// How many of this frame's key events `text_input_system` handled before
/// chat mode began. A world key that opens chat must not also reach the chat
/// line, and keys typed after it in the same frame still belong to the line.
#[derive(Resource, Debug, Default)]
pub struct ChatKeyHandoff {
    pub(super) consumed: Option<usize>,
}

fn chat_input_system(
    mut events: KeyEventStreams,
    cmd_tx: Res<CommandTx>,
    mut bindings: ResMut<Bindings>,
    mut keybinds_state: ResMut<KeybindsStateRes>,
    mut mode: ResMut<InputMode>,
    mut target: ResMut<Target>,
    mut scene_state: ResMut<SceneState>,
    mut exit: MessageWriter<AppExit>,
    mut navmesh: NavmeshOverlay,
    session_gates: SessionGates,
    mut slash_writers: SlashWriters,
    mut draw_distance: ResMut<kuluu_render::dat_mzb::DrawDistance>,
    cutscene_mode: Res<kuluu_render::cutscene::CutsceneMode>,
) {
    let skip = slash_writers
        .chat_handoff
        .as_mut()
        .and_then(|handoff| handoff.consumed.take())
        .unwrap_or(0);
    let pad_synth: Vec<KeyboardInput> = events.pad.read().map(|e| e.0.clone()).collect();
    let keys: Vec<KeyboardInput> = events
        .keyboard
        .read()
        .chain(pad_synth.iter())
        .skip(skip)
        .cloned()
        .collect();
    for ev in keys {
        if ev.state != ButtonState::Pressed {
            continue;
        }
        if dialog::cutscene_input_locked(&cutscene_mode, &scene_state) {
            continue;
        }
        // Keys after the one that ends the line are dropped for this frame.
        let InputMode::Chat(buffer) = &mut *mode else {
            return;
        };
        let action = handle_chat_key(
            &ev.logical_key,
            &bindings,
            buffer,
            &slash_writers.chat_history,
        );
        let entities = scene_state.snapshot.entities.clone();
        let self_pos = scene_state.snapshot.self_pos.pos;
        let current_target = target.id;
        let fishing_gate = slash_writers.fishing_spot.0;
        apply_chat_action(
            action,
            &mut mode,
            &entities,
            self_pos,
            current_target,
            &mut target,
            &cmd_tx.0,
            &mut scene_state,
            &mut exit,
            &mut navmesh.visible,
            &navmesh.state,
            &mut bindings,
            &mut keybinds_state,
            #[cfg(unix)]
            session_gates.agent_paused.as_deref(),
            session_gates.session_event_tx.as_deref(),
            fishing_gate,
            &mut slash_writers,
            &mut draw_distance,
        );
    }
}

/// A line open at logout is discarded; history is kept.
fn release_chat_input(mut mode: ResMut<InputMode>, mut handoff: ResMut<ChatKeyHandoff>) {
    if matches!(*mode, InputMode::Chat(_)) {
        *mode = InputMode::World;
    }
    handoff.consumed = None;
}

#[cfg(test)]
mod plugin_tests {
    use super::*;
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
