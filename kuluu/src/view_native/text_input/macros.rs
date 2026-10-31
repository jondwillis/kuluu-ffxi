use super::*;

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use kuluu_render::hud::macro_bar::{MacroBarState, MacroLibrary, MacroRow};
use kuluu_render::hud::macro_editor::{
    edit_field_step, edit_window_on_top, GridKey, MacroEditDraft, FIELD_LAST, FIELD_NAME, LINE_MAX,
    NAME_MAX,
};

/// Owns the Ctrl/Alt macro bar keys and macro execution (kuluu-next-zdd.8.1,
/// artifacts/zdd8-macros-20261031 frames 58-60, 69-74). Holding Ctrl or Alt in
/// world input shows the bar; a digit runs that macro of the active set;
/// Ctrl+Up/Down change the set; Left/Right move the bar cursor. Lines run in
/// order through the typed chat path, and `/wait N` delays the rest.
/// `MacroBarPlugin` draws the bar; `MacroStorePlugin` loads the palette.
/// Without this plugin Ctrl and Alt stay inert.
pub struct MacroInputPlugin;

impl Plugin for MacroInputPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::{input::handle_input_system, AppPhase};
        app.init_resource::<MacroRun>()
            .init_resource::<MacroBarState>()
            .init_resource::<MacroLibrary>()
            .add_systems(
                Update,
                macro_bar_input_system
                    .after(handle_input_system)
                    .before(super::text_input_system)
                    .run_if(in_state(AppPhase::InGame)),
            )
            .init_resource::<MacroEditDraft>()
            .add_systems(
                Update,
                macro_edit_input_system
                    .after(handle_input_system)
                    .before(super::text_input_system)
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(
                Update,
                macro_run_system
                    .after(super::text_input_system)
                    .before(super::mouse_nav_dispatch_system)
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(OnExit(AppPhase::InGame), release_macros);
    }
}

/// The lines of the running macro and when the next may run. A new macro
/// replaces a running one (unobserved).
#[derive(Resource, Debug, Default)]
pub struct MacroRun {
    lines: VecDeque<String>,
    resume_at: Option<Instant>,
}

impl MacroRun {
    pub fn start(&mut self, lines: &[String]) {
        self.lines = lines
            .iter()
            .filter(|l| !l.trim().is_empty())
            .cloned()
            .collect();
        self.resume_at = None;
    }

    /// The next line to run now, or `None` while waiting or done. A `/wait N`
    /// line is consumed here and delays the rest (capped at 60 s).
    fn next_line(&mut self, now: Instant) -> Option<String> {
        if self.resume_at.is_some_and(|at| now < at) {
            return None;
        }
        self.resume_at = None;
        let line = self.lines.pop_front()?;
        match parse_wait(line.trim()) {
            Some(delay) => {
                self.resume_at = Some(now + delay);
                None
            }
            None => Some(line),
        }
    }
}

fn parse_wait(line: &str) -> Option<Duration> {
    let rest = line.strip_prefix("/wait")?;
    if !rest.is_empty() && !rest.starts_with(' ') {
        return None;
    }
    let secs: f32 = rest.trim().parse().unwrap_or(1.0);
    Some(Duration::from_secs_f32(secs.clamp(0.0, 60.0)))
}

fn digit_slot(code: KeyCode) -> Option<u8> {
    Some(match code {
        KeyCode::Digit1 => 0,
        KeyCode::Digit2 => 1,
        KeyCode::Digit3 => 2,
        KeyCode::Digit4 => 3,
        KeyCode::Digit5 => 4,
        KeyCode::Digit6 => 5,
        KeyCode::Digit7 => 6,
        KeyCode::Digit8 => 7,
        KeyCode::Digit9 => 8,
        KeyCode::Digit0 => 9,
        _ => return None,
    })
}

/// The held bar row: exactly one of Ctrl or Alt in world input.
fn held_row(keys: &ButtonInput<KeyCode>) -> Option<MacroRow> {
    let ctrl = keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]);
    let alt = keys.any_pressed([KeyCode::AltLeft, KeyCode::AltRight]);
    match (ctrl, alt) {
        (true, false) => Some(MacroRow::Ctrl),
        (false, true) => Some(MacroRow::Alt),
        _ => None,
    }
}

#[allow(clippy::too_many_arguments)]
fn macro_bar_input_system(
    mut events: KeyEventStreams,
    keys: Res<ButtonInput<KeyCode>>,
    mode: Res<InputMode>,
    cutscene_mode: Res<kuluu_render::cutscene::CutsceneMode>,
    scene_state: Res<SceneState>,
    mut bar: ResMut<MacroBarState>,
    mut library: ResMut<MacroLibrary>,
    mut run: ResMut<MacroRun>,
    mut claims: ResMut<WorldKeyClaims>,
) {
    let row = held_row(&keys).filter(|_| {
        matches!(*mode, InputMode::World)
            && !dialog::cutscene_input_locked(&cutscene_mode, &scene_state)
    });
    match row {
        Some(row) => bar.show(row),
        None if bar.row.is_some() => bar.hide(),
        None => {}
    }
    let pad_synth: Vec<KeyboardInput> = events.pad.read().map(|e| e.0.clone()).collect();
    let pressed = events
        .keyboard
        .read()
        .chain(pad_synth.iter())
        .filter(|ev| ev.state == ButtonState::Pressed);
    let Some(row) = row else {
        return;
    };
    for ev in pressed {
        if let Some(slot) = digit_slot(ev.key_code) {
            if let Some(m) = library.active_macro(row.base() + usize::from(slot)) {
                run.start(&m.lines);
            }
        } else {
            match (ev.key_code, row) {
                (KeyCode::ArrowLeft, _) => bar.step_cursor(false),
                (KeyCode::ArrowRight, _) => bar.step_cursor(true),
                (KeyCode::ArrowUp, MacroRow::Ctrl) => library.step_set(false),
                (KeyCode::ArrowDown, MacroRow::Ctrl) => library.step_set(true),
                _ => continue,
            }
        }
        claims.claim(&ev.logical_key);
    }
}

/// Runs the macro's ready lines as typed chat lines. The player's input mode
/// is kept unless a line opens its own window. Holds while the chat line is
/// open or a cutscene owns input.
#[allow(clippy::too_many_arguments)]
fn macro_run_system(
    cmd_tx: Res<CommandTx>,
    mut bindings: ResMut<Bindings>,
    mut keybinds_state: ResMut<KeybindsStateRes>,
    mut mode: ResMut<InputMode>,
    mut target: ResMut<Target>,
    mut scene_state: ResMut<SceneState>,
    mut navmesh: NavmeshOverlay,
    session_gates: SessionGates,
    mut slash_writers: SlashWriters,
    mut draw_distance: ResMut<kuluu_render::dat_mzb::DrawDistance>,
    cutscene_mode: Res<kuluu_render::cutscene::CutsceneMode>,
    mut run: ResMut<MacroRun>,
) {
    if run.lines.is_empty()
        || matches!(*mode, InputMode::Chat(_))
        || dialog::cutscene_input_locked(&cutscene_mode, &scene_state)
    {
        return;
    }
    while let Some(line) = run.next_line(Instant::now()) {
        let previous = std::mem::replace(
            mode.bypass_change_detection(),
            InputMode::Chat(kuluu_render::input_mode::ChatBuffer::with_prefix(&line)),
        );
        let entities = scene_state.snapshot.entities.clone();
        let self_pos = scene_state.snapshot.self_pos.pos;
        let current_target = target.id;
        let fishing_gate = slash_writers.fishing_spot.0;
        apply_chat_action(
            ChatAction::Submit,
            mode.bypass_change_detection(),
            &entities,
            self_pos,
            current_target,
            &mut target,
            &cmd_tx.0,
            &mut scene_state,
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
        if matches!(*mode, InputMode::World) {
            *mode.bypass_change_detection() = previous;
        } else {
            mode.set_changed();
            run.lines.clear();
            return;
        }
    }
}

/// Edit window keys (kuluu-next-zdd.8.3, frames 21-56). Arrows move between
/// Prev, Next, the name and six lines. Enter edits a field from its text;
/// Enter again commits it and edits the next one. Escape leaves edit mode,
/// and from the window saves the draft and returns to the grid.
fn macro_edit_input_system(
    mut events: KeyEventStreams,
    bindings: Res<Bindings>,
    mut mode: ResMut<InputMode>,
    mut draft: ResMut<MacroEditDraft>,
    mut library: ResMut<MacroLibrary>,
    mut claims: ResMut<WorldKeyClaims>,
) {
    let pad_synth: Vec<KeyboardInput> = events.pad.read().map(|e| e.0.clone()).collect();
    let keys: Vec<Key> = events
        .keyboard
        .read()
        .chain(pad_synth.iter())
        .filter(|ev| ev.state == ButtonState::Pressed)
        .map(|ev| ev.logical_key.clone())
        .collect();
    for key in keys {
        let Some((book, set, slot, field)) = edit_window_on_top(&mode) else {
            return;
        };
        // Claimed so the Escape that closes the window does not also close
        // the grid under it.
        claims.claim(&key);
        if draft.target != Some((book, set, slot)) {
            // The draft opens at the end of the frame that pushed the window.
            continue;
        }
        let move_to = |mode: &mut InputMode, field: usize| {
            if let InputMode::Menu(stack) = mode {
                if let Some(level) = stack.current_mut() {
                    level.cursor = field;
                }
            }
        };
        if draft.editing.is_some() {
            edit_field_key(&key, &bindings, &mut draft, field, |next| {
                move_to(&mut mode, next)
            });
            continue;
        }
        let grid_key = [
            (Action::NavUp, GridKey::Up),
            (Action::NavDown, GridKey::Down),
            (Action::NavLeft, GridKey::Left),
            (Action::NavRight, GridKey::Right),
        ]
        .into_iter()
        .find(|(action, _)| bindings.matches_logical(*action, &key));
        if let Some((_, grid_key)) = grid_key {
            move_to(&mut mode, edit_field_step(field, grid_key));
        } else if bindings.matches_logical(Action::NavConfirm, &key) {
            if field >= FIELD_NAME {
                let text = draft.field_text(field).to_string();
                draft.editing = Some(kuluu_render::input_mode::ChatBuffer::with_prefix(&text));
            }
        } else if bindings.matches_logical(Action::NavCancel, &key) {
            let saved = library
                .sets
                .get(&MacroLibrary::set_index(book, set))
                .and_then(|s| s.get(slot))
                .cloned()
                .unwrap_or_default();
            if saved != draft.draft {
                library.store_macro(book, set, slot, draft.draft.clone());
            }
            if let InputMode::Menu(stack) = &mut *mode {
                stack.pop();
            }
            return;
        }
    }
}

/// One key while a field is under edit. Enter commits and edits the next
/// field (line 6 stops editing); Escape discards the uncommitted text
/// (unobserved). Typed text keeps to Latin-1 and the field limit.
fn edit_field_key(
    key: &Key,
    bindings: &Bindings,
    draft: &mut MacroEditDraft,
    field: usize,
    mut move_to: impl FnMut(usize),
) {
    let Some(buffer) = draft.editing.as_mut() else {
        return;
    };
    if bindings.matches_logical(Action::NavConfirm, key) {
        let text = std::mem::take(&mut buffer.text);
        draft.set_field(field, text);
        draft.editing = None;
        if field < FIELD_LAST {
            let next = field + 1;
            move_to(next);
            let text = draft.field_text(next).to_string();
            draft.editing = Some(kuluu_render::input_mode::ChatBuffer::with_prefix(&text));
        }
        return;
    }
    if bindings.matches_logical(Action::NavCancel, key) {
        draft.editing = None;
        return;
    }
    let max = if field == FIELD_NAME {
        NAME_MAX
    } else {
        LINE_MAX
    };
    match key {
        Key::Backspace => buffer.backspace(),
        Key::Delete => buffer.delete(),
        Key::ArrowLeft => buffer.move_left(),
        Key::ArrowRight => buffer.move_right(),
        Key::Home => buffer.move_home(),
        Key::End => buffer.move_end(),
        Key::Space => insert_limited(buffer, " ", max),
        Key::Character(s) => insert_limited(buffer, s, max),
        _ => {}
    }
}

fn insert_limited(buffer: &mut kuluu_render::input_mode::ChatBuffer, text: &str, max: usize) {
    for c in text
        .chars()
        .filter(|&c| u32::from(c) <= 0xFF && !c.is_control())
    {
        if buffer.text.chars().count() >= max {
            return;
        }
        buffer.insert_text(&c.to_string());
    }
}

/// Logout drops the bar and any running macro.
fn release_macros(mut bar: ResMut<MacroBarState>, mut run: ResMut<MacroRun>) {
    bar.hide();
    *run = MacroRun::default();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn wait_lines_delay_the_rest() {
        let mut run = MacroRun::default();
        run.start(&lines(&["/join", "/wait 3", "", "/cm party"]));
        let t0 = Instant::now();
        assert_eq!(run.next_line(t0).as_deref(), Some("/join"));
        assert_eq!(run.next_line(t0), None);
        assert_eq!(run.next_line(t0 + Duration::from_secs(2)), None);
        assert_eq!(
            run.next_line(t0 + Duration::from_secs(3)).as_deref(),
            Some("/cm party")
        );
        assert_eq!(run.next_line(t0 + Duration::from_secs(3)), None);
    }

    #[test]
    fn wait_parsing_caps_and_defaults() {
        assert_eq!(parse_wait("/wait 2.5"), Some(Duration::from_secs_f32(2.5)));
        assert_eq!(parse_wait("/wait"), Some(Duration::from_secs(1)));
        assert_eq!(parse_wait("/wait 600"), Some(Duration::from_secs(60)));
        assert_eq!(parse_wait("/waitress"), None);
        assert_eq!(parse_wait("/echo hi"), None);
    }

    #[test]
    fn digits_map_to_slots_one_through_zero() {
        assert_eq!(digit_slot(KeyCode::Digit1), Some(0));
        assert_eq!(digit_slot(KeyCode::Digit0), Some(9));
        assert_eq!(digit_slot(KeyCode::KeyA), None);
    }

    /// Frames 31-53: Enter commits the name and edits line 1 from its text.
    #[test]
    fn enter_commits_and_edits_the_next_field() {
        use kuluu_render::hud::macro_editor::FIELD_LINE1;
        use kuluu_render::input_mode::ChatBuffer;
        let bindings = Bindings::default();
        let mut draft = MacroEditDraft::default();
        draft.draft.lines[0] = "/echo kuluu macro".to_string();
        draft.editing = Some(ChatBuffer::with_prefix(""));
        let mut moved = None;
        for c in ["K", "T", "é", "語"] {
            edit_field_key(
                &Key::Character(c.into()),
                &bindings,
                &mut draft,
                FIELD_NAME,
                |_| {},
            );
        }
        assert_eq!(draft.editing.as_ref().unwrap().text, "KTé", "Latin-1 only");
        edit_field_key(&Key::Enter, &bindings, &mut draft, FIELD_NAME, |f| {
            moved = Some(f)
        });
        assert_eq!(draft.draft.name, "KTé");
        assert_eq!(moved, Some(FIELD_LINE1));
        assert_eq!(draft.editing.as_ref().unwrap().text, "/echo kuluu macro");
        edit_field_key(&Key::Escape, &bindings, &mut draft, FIELD_LINE1, |_| {});
        assert!(draft.editing.is_none());
    }

    /// Frames 54-56: Escape from the window saves and returns to the grid on
    /// that slot; the same Escape does not also close the grid.
    #[test]
    fn escape_saves_and_returns_to_the_grid() {
        use kuluu_render::input_mode::MenuStack;
        let (cmd_tx, _cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let mut app = super::super::cs_input_lock_tests::gate_app(cmd_tx);
        app.insert_resource(WorldKeyClaims::default());
        app.init_resource::<MacroLibrary>();
        let mut draft = MacroEditDraft {
            target: Some((0, 9, 14)),
            ..Default::default()
        };
        draft.draft.name = "KT".to_string();
        app.insert_resource(draft);
        let mut stack = MenuStack::root();
        stack.push(MenuKind::MacroEditor { book: 0, set: 9 });
        stack.current_mut().unwrap().cursor = 14;
        stack.push(MenuKind::MacroEdit {
            book: 0,
            set: 9,
            slot: 14,
        });
        app.insert_resource(InputMode::Menu(stack));
        app.add_systems(Update, macro_edit_input_system.before(text_input_system));

        app.world_mut()
            .resource_mut::<Messages<KeyboardInput>>()
            .write(KeyboardInput {
                key_code: KeyCode::Escape,
                logical_key: Key::Escape,
                state: ButtonState::Pressed,
                text: None,
                repeat: false,
                window: Entity::PLACEHOLDER,
            });
        app.update();

        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            panic!("the grid stays open");
        };
        let level = stack.current().unwrap();
        assert_eq!(level.kind, MenuKind::MacroEditor { book: 0, set: 9 });
        assert_eq!(level.cursor, 14);
        let library = app.world().resource::<MacroLibrary>();
        assert_eq!(library.sets[&9][14].name, "KT");
        assert_eq!(library.dirty, vec![9]);
    }

    #[test]
    fn name_stops_at_its_limit() {
        let mut buffer = kuluu_render::input_mode::ChatBuffer::with_prefix("");
        insert_limited(&mut buffer, "ABCDEFGHIJ", NAME_MAX);
        assert_eq!(buffer.text, "ABCDEFGH");
    }

    #[test]
    fn exactly_one_modifier_selects_a_row() {
        let mut keys = ButtonInput::<KeyCode>::default();
        assert_eq!(held_row(&keys), None);
        keys.press(KeyCode::AltLeft);
        assert_eq!(held_row(&keys), Some(MacroRow::Alt));
        keys.press(KeyCode::ControlRight);
        assert_eq!(held_row(&keys), None);
        keys.release(KeyCode::AltLeft);
        assert_eq!(held_row(&keys), Some(MacroRow::Ctrl));
    }
}
