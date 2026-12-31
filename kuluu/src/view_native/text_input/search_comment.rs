//! Search > Edit Comment: the genre list, subtype list and three-line editor.
//!
//! The Search shell reports a confirmed Edit Comment row; this owner opens the
//! Options genre list. Enter on a genre opens the Search subtype list; Enter on a
//! subtype opens the editor with the stored comment. Looking for Friends and
//! Others have no subtype list and open the editor at once. The editor takes
//! printable ASCII, moves the caret to the next line on Enter and stops on the
//! last line. Escape submits once and returns to the list below it.
//!
//! The EXP Party flow follows the recorded reference observations, the other
//! genres docs/charts/packet-requests-not-sent.md#search-comment-types. Filtered
//! text is unobserved and stays inert. A zone change,
//! disconnect or character change drops the open flow and any unsent draft.

use super::*;

use kuluu_render::hud::search_comment::{self as view, SearchCommentNav, SearchCommentStage};

use super::player_search::SearchRowConfirmed;
use crate::view_native::input::{CommandTx, MenuTextFocus};

/// The pending submission and the session it belongs to.
#[derive(Resource, Debug, Default)]
pub struct SearchCommentSession {
    /// The character and zone generation the pending lines and open flow belong to.
    owner: Option<(u32, u64)>,
    /// Lines sent by Escape and not yet echoed by the session snapshot.
    pending: Option<[String; 3]>,
}

/// Owns the edit-comment flow while its menu is open.
pub struct SearchCommentPlugin;

impl Plugin for SearchCommentPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::{input::handle_input_system, AppPhase};
        app.init_resource::<SearchCommentSession>()
            .init_resource::<MenuTextFocus>()
            .add_message::<SearchRowConfirmed>()
            .add_systems(
                Update,
                (
                    search_comment_input_system
                        .after(handle_input_system)
                        .after(super::search_menu::search_menu_input_system)
                        .after(super::player_search::player_search_input_system)
                        .before(super::text_input_system)
                        .before(super::mouse_nav_dispatch_system),
                    hold_search_comment_focus
                        .after(search_comment_input_system)
                        .before(super::text_input_system),
                )
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(OnExit(AppPhase::InGame), reset_search_comment);
    }
}

fn reset_search_comment(
    mut session: ResMut<SearchCommentSession>,
    mut focus: ResMut<MenuTextFocus>,
) {
    *session = SearchCommentSession::default();
    focus.0 = false;
}

/// The character and zone generation the snapshot describes, while in a zone.
fn owner_of(snapshot: &kuluu_snapshot::SceneSnapshot) -> Option<(u32, u64)> {
    if snapshot.stage != kuluu_snapshot::Stage::InZone {
        return None;
    }
    snapshot
        .self_char_id
        .filter(|id| *id != 0)
        .map(|id| (id, snapshot.zone_generation))
}

fn matches_action(bindings: Option<&Bindings>, action: Action, key: &Key) -> bool {
    match bindings {
        Some(bindings) => bindings.matches_logical(action, key),
        None => match action {
            Action::NavUp => matches!(key, Key::ArrowUp),
            Action::NavDown => matches!(key, Key::ArrowDown),
            Action::NavConfirm => matches!(key, Key::Enter),
            Action::NavCancel => matches!(key, Key::Escape),
            _ => false,
        },
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EditorKey {
    Letter(char),
    Erase,
    NextLine,
    Close,
}

fn editor_key(key: &Key, bindings: Option<&Bindings>) -> Option<EditorKey> {
    match key {
        Key::Character(text) => {
            let mut letters = text.chars();
            match (letters.next(), letters.next()) {
                (Some(letter), None) => Some(EditorKey::Letter(letter)),
                _ => None,
            }
        }
        Key::Space => Some(EditorKey::Letter(' ')),
        Key::Backspace => Some(EditorKey::Erase),
        Key::Enter => Some(EditorKey::NextLine),
        Key::Escape => Some(EditorKey::Close),
        _ => {
            if matches_action(bindings, Action::NavCancel, key) {
                Some(EditorKey::Close)
            } else if matches_action(bindings, Action::NavConfirm, key) {
                Some(EditorKey::NextLine)
            } else {
                None
            }
        }
    }
}

/// Reconciles the flow and pending submission with the snapshot's session,
/// then consumes every key while the flow is open.
fn search_comment_input_system(
    mut events: KeyEventStreams,
    mut confirmed: MessageReader<SearchRowConfirmed>,
    bindings: Option<Res<Bindings>>,
    scene: Res<SceneState>,
    mut mode: ResMut<InputMode>,
    command: Option<Res<CommandTx>>,
    mut claims: ResMut<WorldKeyClaims>,
    mut session: ResMut<SearchCommentSession>,
) {
    let pad_synth: Vec<KeyboardInput> = events.pad.read().map(|e| e.0.clone()).collect();
    let keys: Vec<Key> = events
        .keyboard
        .read()
        .chain(pad_synth.iter())
        .filter(|ev| ev.state == ButtonState::Pressed)
        .map(|ev| ev.logical_key.clone())
        .collect();
    let opened = confirmed.read().any(|row| row.label == "Edit Comment");
    let current_owner = owner_of(&scene.snapshot);

    if session.owner.is_none() && session.pending.is_none() {
        session.owner = current_owner;
    } else if session.owner != current_owner {
        session.owner = current_owner;
        session.pending = None;
        if let InputMode::Menu(stack) = &mut *mode {
            stack.search_comment = None;
        }
    }
    if let Some(pending) = &session.pending {
        if scene.snapshot.own_search_comment == *pending {
            session.pending = None;
        }
    }
    if current_owner.is_none() {
        if let InputMode::Menu(stack) = &mut *mode {
            stack.search_comment = None;
        }
        return;
    }

    let mut opened_flow = false;
    if opened {
        if let InputMode::Menu(stack) = &mut *mode {
            if stack.current().is_some_and(|l| l.kind == MenuKind::Search) {
                stack.search_comment = Some(Box::new(SearchCommentNav::default()));
                session.owner = current_owner;
                opened_flow = true;
            }
        }
    }
    if opened_flow {
        return;
    }

    let bindings = bindings.as_deref();
    if let InputMode::Menu(stack) = &mut *mode {
        let Some(nav) = stack.search_comment.as_mut() else {
            return;
        };
        let mut close_flow = false;
        for key in keys {
            claims.claim(&key);
            match nav.stage {
                SearchCommentStage::Genres | SearchCommentStage::Subtypes => {
                    if matches_action(bindings, Action::NavDown, &key) {
                        nav.step(true);
                    } else if matches_action(bindings, Action::NavUp, &key) {
                        nav.step(false);
                    } else if matches_action(bindings, Action::NavConfirm, &key) {
                        let stored = session
                            .pending
                            .clone()
                            .unwrap_or_else(|| scene.snapshot.own_search_comment.clone());
                        let _ = nav.confirm(stored);
                    } else if matches_action(bindings, Action::NavCancel, &key) && nav.back() {
                        close_flow = true;
                    }
                }
                SearchCommentStage::Editor => match editor_key(&key, bindings) {
                    Some(EditorKey::Letter(letter)) => nav.draft.type_letter(letter),
                    Some(EditorKey::Erase) => nav.draft.erase(),
                    Some(EditorKey::NextLine) => nav.draft.next_line(),
                    Some(EditorKey::Close) => {
                        let origin = nav.origin();
                        let lines = nav.draft.lines.clone();
                        let sent = match command.as_deref() {
                            Some(command) => {
                                match command.0.try_send(AgentCommand::SubmitSearchComment {
                                    origin,
                                    lines: lines.clone(),
                                }) {
                                    Ok(()) => true,
                                    Err(e) => {
                                        tracing::warn!(
                                            error = %e,
                                            ?origin,
                                            "search comment submit dropped (channel)"
                                        );
                                        false
                                    }
                                }
                            }
                            None => {
                                tracing::warn!(?origin, "search comment submit has no channel");
                                false
                            }
                        };
                        if sent {
                            session.pending = Some(lines);
                            session.owner = current_owner;
                            nav.close_editor();
                        }
                    }
                    None => {}
                },
            }
            if close_flow {
                break;
            }
        }
        if close_flow {
            stack.search_comment = None;
        }
    }
}

/// Keeps keyboard movement off while the editor takes letters.
fn hold_search_comment_focus(mode: Option<Res<InputMode>>, mut focus: ResMut<MenuTextFocus>) {
    let typing = mode
        .as_deref()
        .and_then(view::open)
        .is_some_and(SearchCommentNav::in_editor);
    if focus.0 != typing {
        focus.0 = typing;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::input::keyboard::{Key, KeyCode, KeyboardInput};
    use bevy::input::ButtonState;
    use kuluu_render::input_mode::{InputMode, MenuKind, MenuStack};
    use kuluu_render::SceneState;
    use kuluu_session::state::AgentCommand;
    use kuluu_snapshot::Stage;

    use crate::view_native::gamepad_input::PadKeyEvent;
    use crate::view_native::AppPhase;
    use ffxi_proto::map::search_comment::Origin;

    fn fixture(
        stored: [String; 3],
    ) -> (
        App,
        tokio::sync::mpsc::Receiver<AgentCommand>,
        tokio::sync::mpsc::Sender<AgentCommand>,
    ) {
        let mut scene = SceneState::default();
        scene.snapshot.stage = Stage::InZone;
        scene.snapshot.self_char_id = Some(9);
        scene.snapshot.zone_generation = 1;
        scene.snapshot.own_search_comment = stored;
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Search);
        stack.current_mut().unwrap().cursor = 16;
        let (tx, rx) = tokio::sync::mpsc::channel(32);
        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<AppPhase>();
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::InGame);
        app.insert_resource(scene)
            .insert_resource(InputMode::Menu(stack))
            .insert_resource(CommandTx(tx.clone()))
            .init_resource::<WorldKeyClaims>()
            .add_message::<KeyboardInput>()
            .add_message::<PadKeyEvent>()
            .add_plugins(SearchCommentPlugin);
        app.update();
        app.update();
        (app, rx, tx)
    }

    fn open_edit_comment(app: &mut App) {
        app.world_mut().write_message(SearchRowConfirmed {
            label: "Edit Comment".into(),
        });
        app.update();
    }

    fn press(app: &mut App, key: Key) {
        app.world_mut().write_message(KeyboardInput {
            key_code: KeyCode::KeyA,
            logical_key: key,
            state: ButtonState::Pressed,
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
        app.update();
    }

    fn nav(app: &App) -> Option<SearchCommentNav> {
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            return None;
        };
        stack.search_comment.as_deref().cloned()
    }

    fn drain(rx: &mut tokio::sync::mpsc::Receiver<AgentCommand>) -> Vec<AgentCommand> {
        std::iter::from_fn(|| rx.try_recv().ok()).collect()
    }

    #[test]
    fn the_flow_opens_on_options_and_reaches_the_editor_with_the_stored_comment() {
        let stored = [String::new(), String::new(), "three".to_owned()];
        let (mut app, mut rx, _) = fixture(stored.clone());
        assert_eq!(nav(&app), None);
        open_edit_comment(&mut app);
        let flow = nav(&app).expect("the genre list opens");
        assert_eq!(flow.stage, SearchCommentStage::Genres);
        assert_eq!(flow.genre_cursor, 0);
        assert!(!app.world().resource::<MenuTextFocus>().0);

        press(&mut app, Key::Enter);
        assert_eq!(nav(&app).unwrap().stage, SearchCommentStage::Subtypes);
        press(&mut app, Key::Enter);
        let flow = nav(&app).unwrap();
        assert_eq!(flow.stage, SearchCommentStage::Editor);
        assert_eq!(flow.draft.lines, stored);
        assert_eq!(flow.draft.caret_line, 0);
        assert!(app.world().resource::<MenuTextFocus>().0);
        assert!(drain(&mut rx).is_empty());
    }

    #[test]
    fn typing_advances_three_lines_and_escape_sends_one_typed_submit() {
        let (mut app, mut rx, _) = fixture(Default::default());
        open_edit_comment(&mut app);
        press(&mut app, Key::Enter);
        press(&mut app, Key::Enter);
        for letter in ["a", "b"] {
            press(&mut app, Key::Character(letter.into()));
        }
        press(&mut app, Key::Enter);
        press(&mut app, Key::Character("c".into()));
        press(&mut app, Key::Enter);
        press(&mut app, Key::Character("d".into()));
        press(&mut app, Key::Enter);
        let flow = nav(&app).unwrap();
        assert_eq!(flow.draft.lines, ["ab", "c", "d"]);
        assert_eq!(flow.draft.caret_line, 2, "Enter on line three stays");
        assert!(drain(&mut rx).is_empty(), "nothing is sent before Escape");

        press(&mut app, Key::Escape);
        let commands = drain(&mut rx);
        assert_eq!(commands.len(), 1);
        let Some(AgentCommand::SubmitSearchComment { origin, lines }) = commands.first() else {
            panic!("one typed submit expected");
        };
        assert_eq!(
            *origin,
            Origin::Menu {
                genre: ffxi_proto::map::search_comment::Genre::ExpParty,
                subtype: ffxi_proto::map::search_comment::Subtype::SeekParty,
            }
        );
        assert_eq!(lines, &["ab".to_owned(), "c".to_owned(), "d".to_owned()]);
        let flow = nav(&app).unwrap();
        assert_eq!(flow.stage, SearchCommentStage::Subtypes);
        assert!(!app.world().resource::<MenuTextFocus>().0);

        press(&mut app, Key::Escape);
        assert_eq!(nav(&app).unwrap().stage, SearchCommentStage::Genres);
        press(&mut app, Key::Escape);
        assert_eq!(nav(&app), None);
        assert!(drain(&mut rx).is_empty(), "closing sends nothing more");
    }

    #[test]
    fn an_empty_reopen_and_close_submits_zero_lines() {
        let (mut app, mut rx, _) = fixture(Default::default());
        open_edit_comment(&mut app);
        press(&mut app, Key::Enter);
        press(&mut app, Key::Enter);
        press(&mut app, Key::Escape);
        let commands = drain(&mut rx);
        assert_eq!(commands.len(), 1);
        let Some(AgentCommand::SubmitSearchComment { origin, lines }) = commands.first() else {
            panic!("one typed submit expected");
        };
        assert_eq!(
            *origin,
            Origin::Menu {
                genre: ffxi_proto::map::search_comment::Genre::ExpParty,
                subtype: ffxi_proto::map::search_comment::Subtype::SeekParty,
            }
        );
        assert_eq!(lines, &[String::new(), String::new(), String::new()]);
    }

    #[test]
    fn letters_cap_at_forty_ignore_non_ascii_and_backspace_erases() {
        let (mut app, _, _) = fixture(Default::default());
        open_edit_comment(&mut app);
        press(&mut app, Key::Enter);
        press(&mut app, Key::Enter);
        for _ in 0..45 {
            press(&mut app, Key::Character("a".into()));
        }
        press(&mut app, Key::Character("\u{00e9}".into()));
        assert_eq!(nav(&app).unwrap().draft.lines[0].len(), 40);
        press(&mut app, Key::Backspace);
        assert_eq!(nav(&app).unwrap().draft.lines[0].len(), 39);
    }

    #[test]
    fn a_pending_submit_seeds_the_next_editor_until_the_snapshot_echoes_it() {
        let (mut app, mut rx, _) = fixture([String::new(), String::new(), "three".to_owned()]);
        open_edit_comment(&mut app);
        press(&mut app, Key::Enter);
        press(&mut app, Key::Enter);
        press(&mut app, Key::Character("x".into()));
        press(&mut app, Key::Escape);
        let _ = drain(&mut rx);
        assert_eq!(
            app.world().resource::<SearchCommentSession>().pending,
            Some(["x".to_owned(), String::new(), "three".to_owned()])
        );
        press(&mut app, Key::Enter);
        assert_eq!(
            nav(&app).unwrap().draft.lines,
            ["x", "", "three"],
            "the pending submission wins until the snapshot catches up"
        );

        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .own_search_comment = ["x".to_owned(), String::new(), "three".to_owned()];
        app.update();
        assert_eq!(app.world().resource::<SearchCommentSession>().pending, None);
    }

    #[test]
    fn a_zone_or_character_change_drops_the_editor_draft_and_pending_submit() {
        let (mut app, mut rx, _) = fixture(Default::default());
        open_edit_comment(&mut app);
        press(&mut app, Key::Enter);
        press(&mut app, Key::Enter);
        press(&mut app, Key::Character("d".into()));
        assert!(app.world().resource::<MenuTextFocus>().0);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .zone_generation = 2;
        app.update();
        assert_eq!(nav(&app), None);
        assert!(!app.world().resource::<MenuTextFocus>().0);

        open_edit_comment(&mut app);
        press(&mut app, Key::Enter);
        press(&mut app, Key::Enter);
        press(&mut app, Key::Escape);
        assert_eq!(
            app.world().resource::<SearchCommentSession>().pending,
            Some(Default::default())
        );
        let _ = drain(&mut rx);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_char_id = Some(10);
        app.update();
        assert_eq!(app.world().resource::<SearchCommentSession>().pending, None);
        assert_eq!(nav(&app), None);
    }

    #[test]
    fn a_full_channel_keeps_the_editor_and_its_unsent_draft() {
        let (mut app, mut rx, tx) = fixture(Default::default());
        open_edit_comment(&mut app);
        press(&mut app, Key::Enter);
        press(&mut app, Key::Enter);
        press(&mut app, Key::Character("z".into()));
        while tx.try_send(AgentCommand::Snapshot).is_ok() {}
        press(&mut app, Key::Escape);
        assert_eq!(nav(&app).unwrap().stage, SearchCommentStage::Editor);
        assert_eq!(nav(&app).unwrap().draft.lines[0], "z");
        assert_eq!(app.world().resource::<SearchCommentSession>().pending, None);
        let _ = drain(&mut rx);
    }
}
