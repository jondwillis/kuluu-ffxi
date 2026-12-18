use super::*;

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use kuluu_render::hud::macro_bar::{Macro, MacroBarState, MacroLibrary, MacroRow};
use kuluu_render::hud::macro_editor::{
    edit_field_step, edit_window_on_top, editor_on_top, option_step, GridKey, MacroClipboard,
    MacroEditDraft, MacroOptionsFocus, FIELD_LAST, FIELD_LINE1, FIELD_NAME, LINE_MAX, NAME_MAX,
    OPTION_COPY, OPTION_PASTE,
};

/// The macro input owners: execution of the Ctrl/Alt bar
/// and editing of books, sets and slots. Holding Ctrl or Alt in world input
/// shows the bar; a digit runs that macro of the active set; Ctrl+Up/Down
/// change the set; Left/Right move the bar cursor. Lines run in order
/// through the typed chat path, and `/wait N` delays the rest.
/// `MacroBarPlugin` draws the bar and `MacroStorePlugin` loads the palette.
/// Each member can be omitted alone.
pub struct MacroPlugins;

impl PluginGroup for MacroPlugins {
    fn build(self) -> bevy::app::PluginGroupBuilder {
        bevy::app::PluginGroupBuilder::start::<Self>()
            .add(MacroExecutionPlugin)
            .add(MacroEditingPlugin)
    }
}

/// Runs macros from the Ctrl/Alt bar: the bar keys, the run queue and
/// `/wait`. Without it the bar keys stay inert and editing still works.
pub struct MacroExecutionPlugin;

impl Plugin for MacroExecutionPlugin {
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
            .add_systems(
                Update,
                macro_run_system
                    .in_set(crate::view_native::slash_commands::SlashSystems::Parse)
                    .after(super::text_input_system)
                    .before(super::mouse_nav_dispatch_system)
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(OnExit(AppPhase::InGame), release_macros);
    }
}

/// Owns the macro book and set lists, the editor grid and the edit window.
/// Without it the lists open from the Macros menu and confirm nothing on
/// their rows, so no Options box is left without its owner.
pub struct MacroEditingPlugin;

impl Plugin for MacroEditingPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::{input::handle_input_system, AppPhase};
        app.init_resource::<MacroLibrary>()
            .init_resource::<MacroEditDraft>()
            .init_resource::<MacroClipboard>()
            .init_resource::<MacroOptionsFocus>()
            .add_systems(
                Update,
                macro_grid_options_system
                    .after(handle_input_system)
                    .after(macro_edit_input_system)
                    .before(super::text_input_system)
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(
                Update,
                macro_edit_input_system
                    .after(handle_input_system)
                    .before(super::text_input_system)
                    .run_if(in_state(AppPhase::InGame)),
            )
            .init_resource::<MenuConfirmOwners>()
            .add_message::<kuluu_render::hud::menu::MenuRowActivated>()
            .add_systems(
                Update,
                macro_list_confirm_system
                    .after(handle_input_system)
                    .before(super::text_input_system)
                    .before(super::mouse_nav_dispatch_system)
                    .run_if(in_state(AppPhase::InGame)),
            );
        app.world_mut()
            .resource_mut::<MenuConfirmOwners>()
            .register(owns_macro_list);
    }
}

/// The book list and its Options, whose confirm this plugin owns.
fn owns_macro_list(kind: MenuKind) -> bool {
    matches!(
        kind,
        MenuKind::MacroBooks { .. } | MenuKind::MacroBookOptions { .. }
    )
}

/// Confirm on the macro book list, by key or by a row click. A book row
/// opens its Options; Book Options Confirm replaces Options with the editor
/// grid, so Escape returns to the book list. Other Book Options rows stay
/// unavailable (kuluu-next-awa).
fn macro_list_confirm_system(
    mut events: KeyEventStreams,
    mut clicks: MessageReader<kuluu_render::hud::menu::MenuRowActivated>,
    bindings: Res<Bindings>,
    dynamic: Res<kuluu_render::hud::menu::DynamicMenu>,
    mut mode: ResMut<InputMode>,
    mut claims: ResMut<WorldKeyClaims>,
) {
    let pad_synth: Vec<KeyboardInput> = events.pad.read().map(|e| e.0.clone()).collect();
    let confirms: Vec<Key> = events
        .keyboard
        .read()
        .chain(pad_synth.iter())
        .filter(|ev| ev.state == ButtonState::Pressed)
        .map(|ev| ev.logical_key.clone())
        .filter(|key| bindings.matches_logical(Action::NavConfirm, key))
        .collect();
    let clicked: Vec<usize> = clicks.read().map(|ev| ev.slot).collect();
    let InputMode::Menu(stack) = &mut *mode else {
        return;
    };
    for key in confirms {
        if stack.current().is_some_and(|l| owns_macro_list(l.kind)) {
            claims.claim(&key);
            confirm_macro_list(stack, &dynamic);
        }
    }
    for slot in clicked {
        let Some(level) = stack.current_mut().filter(|l| owns_macro_list(l.kind)) else {
            continue;
        };
        level.cursor = slot;
        confirm_macro_list(stack, &dynamic);
    }
}

fn confirm_macro_list(stack: &mut MenuStack, dynamic: &kuluu_render::hud::menu::DynamicMenu) {
    use kuluu_render::hud::macro_menu::list_index;
    let Some((kind, cursor)) = stack.current().map(|l| (l.kind, l.cursor)) else {
        return;
    };
    match kind {
        MenuKind::MacroBooks { page } => stack.push(MenuKind::MacroBookOptions {
            book: list_index(page, cursor),
        }),
        MenuKind::MacroBookOptions { book } if cursor == 0 => {
            if let Some(level) = stack.current_mut() {
                level.kind = MenuKind::MacroEditor { book, set: 0 };
                level.cursor = 0;
            }
        }
        MenuKind::MacroBookOptions { .. } => {
            let label = kuluu_render::hud::menu::entry_label(kind, cursor, dynamic);
            kuluu_session::unimplemented::note(label);
        }
        _ => {}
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
            && !cutscene_mode.holds_player()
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
pub(super) fn macro_run_system(
    cmd_tx: Res<CommandTx>,
    mut bindings: ResMut<Bindings>,
    mut keybinds_state: ResMut<KeybindsStateRes>,
    mut mode: ResMut<InputMode>,
    mut target: ResMut<Target>,
    mut scene_state: ResMut<SceneState>,
    session_gates: SessionGates,
    mut slash_writers: SlashWriters,
    mut outcomes: FeatureOutcomes,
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
            &mut bindings,
            &mut keybinds_state,
            #[cfg(unix)]
            session_gates.agent_paused.as_deref(),
            session_gates.session_event_tx.as_deref(),
            fishing_gate,
            &mut slash_writers,
            &mut outcomes,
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
    mut focus: ResMut<MacroOptionsFocus>,
    mut clipboard: ResMut<MacroClipboard>,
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
        if focus.line.is_some() {
            let focus = &mut *focus;
            if let Some(option) = option_key(&key, &bindings, &mut focus.line, &mut focus.line_last)
            {
                run_line_option(option, field, &mut draft, &mut clipboard);
            }
            continue;
        }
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
        if bindings.matches_logical(Action::SelectActiveWindow, &key) {
            // Only a line opens Line Edit; the name and arrows ignore it.
            if field >= FIELD_LINE1 {
                focus.line = Some(focus.line_last);
            }
        } else if let Some((_, grid_key)) = grid_key {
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

/// Owns the grid's "+ : Button Edit" Options. The Select active window key (Numpad +)
/// focuses the box on its reopen row; Enter runs the option and returns to
/// the grid. Keys are claimed while the box has the cursor.
fn macro_grid_options_system(
    mut events: KeyEventStreams,
    bindings: Res<Bindings>,
    mut mode: ResMut<InputMode>,
    mut focus: ResMut<MacroOptionsFocus>,
    mut clipboard: ResMut<MacroClipboard>,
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
        let Some((book, set, cursor)) = editor_on_top(&mode) else {
            return;
        };
        // The edit window already took this key, possibly closing back onto
        // the grid in the same frame.
        if claims.contains(&key) {
            continue;
        }
        if focus.button.is_none() {
            if bindings.matches_logical(Action::SelectActiveWindow, &key) {
                focus.button = Some(focus.button_last);
                claims.claim(&key);
            } else if grid_key_step(&key, &bindings, &mut mode, book, set, cursor) {
                claims.claim(&key);
            }
            continue;
        }
        claims.claim(&key);
        let focus = &mut *focus;
        if let Some(option) = option_key(&key, &bindings, &mut focus.button, &mut focus.button_last)
        {
            run_button_option(option, book, set, cursor, &mut library, &mut clipboard);
        }
    }
}

/// One key on the editor grid: arrows move the
/// slot and page sets, Enter opens the slot's edit window. Escape and the
/// page keys stay with the shared menu, which pops the grid or ignores them.
/// Returns whether the key was used.
fn grid_key_step(
    key: &Key,
    bindings: &Bindings,
    mode: &mut InputMode,
    book: u8,
    set: u8,
    cursor: usize,
) -> bool {
    use kuluu_render::hud::macro_editor::editor_step;
    let InputMode::Menu(stack) = mode else {
        return false;
    };
    let grid_key = [
        (Action::NavUp, GridKey::Up),
        (Action::NavDown, GridKey::Down),
        (Action::NavLeft, GridKey::Left),
        (Action::NavRight, GridKey::Right),
    ]
    .into_iter()
    .find(|(action, _)| bindings.matches_logical(*action, key))
    .map(|(_, grid_key)| grid_key);
    if let Some(grid_key) = grid_key {
        let (set, cursor) = editor_step(set, cursor, grid_key);
        if let Some(level) = stack.current_mut() {
            level.kind = MenuKind::MacroEditor { book, set };
            level.cursor = cursor;
        }
        return true;
    }
    if bindings.matches_logical(Action::NavConfirm, key) {
        stack.push(MenuKind::MacroEdit {
            book,
            set,
            slot: cursor as u8,
        });
        return true;
    }
    false
}

/// One key while an Options box has the cursor; returns the option Enter
/// ran. Escape returns focus with no change; the Select
/// active window key does the same (unobserved).
fn option_key(
    key: &Key,
    bindings: &Bindings,
    row: &mut Option<usize>,
    last: &mut usize,
) -> Option<usize> {
    let current = (*row)?;
    if bindings.matches_logical(Action::NavUp, key) {
        *row = Some(option_step(current, false));
    } else if bindings.matches_logical(Action::NavDown, key) {
        *row = Some(option_step(current, true));
    } else if bindings.matches_logical(Action::NavConfirm, key) {
        *row = None;
        *last = current;
        return Some(current);
    } else if bindings.matches_logical(Action::NavCancel, key)
        || bindings.matches_logical(Action::SelectActiveWindow, key)
    {
        *row = None;
    }
    None
}

/// Copy keeps the slot in memory; Paste writes memory to the slot (empty
/// memory does nothing, unobserved); Delete clears it at once (frames 79-82).
/// A changed slot is saved with its set.
fn run_button_option(
    option: usize,
    book: u8,
    set: u8,
    slot: usize,
    library: &mut MacroLibrary,
    clipboard: &mut MacroClipboard,
) {
    let current = library
        .sets
        .get(&MacroLibrary::set_index(book, set))
        .and_then(|s| s.get(slot))
        .cloned()
        .unwrap_or_default();
    let next = match option {
        OPTION_COPY => {
            clipboard.button = Some(current);
            return;
        }
        OPTION_PASTE => match &clipboard.button {
            Some(copied) => copied.clone(),
            None => return,
        },
        _ => Macro::default(),
    };
    if next != current {
        library.store_macro(book, set, slot, next);
    }
}

/// Copy Line keeps the cursor line; Paste Line writes it there; Delete Line
/// blanks it in place. The window saves on exit.
fn run_line_option(
    option: usize,
    field: usize,
    draft: &mut MacroEditDraft,
    clipboard: &mut MacroClipboard,
) {
    match option {
        OPTION_COPY => clipboard.line = Some(draft.field_text(field).to_string()),
        OPTION_PASTE => {
            if let Some(line) = clipboard.line.clone() {
                draft.set_field(field, line);
            }
        }
        _ => draft.set_field(field, String::new()),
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
    if bindings.matches_logical_outside_text(Action::NavConfirm, key) {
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
    if bindings.matches_logical_outside_text(Action::NavCancel, key) {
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

    /// Enter on each line in turn keeps all six; the sixth ends the edit on
    /// its row. Copy Line and Paste Line reach the sixth line too.
    #[test]
    fn all_six_lines_commit_and_the_last_ends_the_edit() {
        use kuluu_render::hud::macro_editor::FIELD_LINE1;
        use kuluu_render::input_mode::ChatBuffer;
        let bindings = Bindings::default();
        let mut draft = MacroEditDraft {
            editing: Some(ChatBuffer::with_prefix("")),
            ..MacroEditDraft::default()
        };
        let mut field = FIELD_LINE1;
        for n in 1..=6 {
            let text = format!("/echo L{n}");
            edit_field_key(
                &Key::Character(text.as_str().into()),
                &bindings,
                &mut draft,
                field,
                |_| {},
            );
            let mut moved = None;
            edit_field_key(&Key::Enter, &bindings, &mut draft, field, |f| {
                moved = Some(f)
            });
            field = moved.unwrap_or(field);
        }
        assert_eq!(field, FIELD_LAST);
        assert!(draft.editing.is_none());
        let expected: Vec<String> = (1..=6).map(|n| format!("/echo L{n}")).collect();
        assert_eq!(draft.draft.lines.to_vec(), expected);

        let mut clipboard = MacroClipboard::default();
        run_line_option(OPTION_COPY, FIELD_LAST, &mut draft, &mut clipboard);
        run_line_option(2, FIELD_LAST, &mut draft, &mut clipboard);
        assert_eq!(draft.draft.lines[5], "");
        run_line_option(OPTION_PASTE, FIELD_LAST, &mut draft, &mut clipboard);
        assert_eq!(draft.draft.lines[5], "/echo L6");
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
        app.init_resource::<MacroOptionsFocus>();
        app.init_resource::<MacroClipboard>();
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

    /// On the grid, arrows move the slot and page
    /// sets, PageDown does nothing and Enter opens the slot's edit window.
    /// The macro plugin owns these keys, so the shared menu moves nothing
    /// a second time.
    #[test]
    fn grid_keys_move_the_slot_and_open_its_window_once() {
        let mut app = grid_app(0);
        let top = |app: &App| match app.world().resource::<InputMode>() {
            InputMode::Menu(stack) => {
                let level = stack.current().unwrap();
                (level.kind, level.cursor)
            }
            _ => panic!("the grid stays open"),
        };
        tap(&mut app, Key::ArrowUp);
        assert_eq!(top(&app), (MenuKind::MacroEditor { book: 0, set: 9 }, 10));
        tap(&mut app, Key::ArrowLeft);
        assert_eq!(top(&app), (MenuKind::MacroEditor { book: 0, set: 9 }, 19));
        tap(&mut app, Key::PageDown);
        assert_eq!(top(&app), (MenuKind::MacroEditor { book: 0, set: 9 }, 19));
        tap(&mut app, Key::Enter);
        assert_eq!(
            top(&app),
            (
                MenuKind::MacroEdit {
                    book: 0,
                    set: 9,
                    slot: 19
                },
                0
            )
        );
    }

    fn list_app(kind: MenuKind) -> App {
        use kuluu_render::input_mode::MenuStack;
        let (cmd_tx, _cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let mut app = super::super::cs_input_lock_tests::gate_app(cmd_tx);
        app.insert_resource(WorldKeyClaims::default());
        app.init_resource::<kuluu_render::hud::menu::DynamicMenu>();
        app.add_message::<kuluu_render::hud::menu::MenuRowActivated>();
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Macros);
        stack.push(kind);
        app.insert_resource(InputMode::Menu(stack));
        app.add_systems(Update, macro_list_confirm_system.before(text_input_system));
        app
    }

    fn top(app: &App) -> (MenuKind, usize) {
        match app.world().resource::<InputMode>() {
            InputMode::Menu(stack) => {
                let level = stack.current().unwrap();
                (level.kind, level.cursor)
            }
            _ => panic!("the menu stays open"),
        }
    }

    /// A book row opens its Options, other
    /// Options rows stay put, and Options Confirm replaces Options with the
    /// editor grid. The shared menu does not open anything a second time.
    #[test]
    fn book_confirm_opens_options_then_the_editor_once() {
        let mut app = list_app(MenuKind::MacroBooks { page: 1 });
        if let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() {
            stack.current_mut().unwrap().cursor = 19;
        }
        tap(&mut app, Key::Enter);
        assert_eq!(top(&app), (MenuKind::MacroBookOptions { book: 39 }, 0));
        if let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() {
            stack.current_mut().unwrap().cursor = 2;
        }
        tap(&mut app, Key::Enter);
        assert_eq!(top(&app), (MenuKind::MacroBookOptions { book: 39 }, 2));
        if let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() {
            stack.current_mut().unwrap().cursor = 0;
        }
        tap(&mut app, Key::Enter);
        assert_eq!(top(&app), (MenuKind::MacroEditor { book: 39, set: 0 }, 0));
    }

    /// A row click on a set list confirms that row, as Enter does.
    fn composed(group: bevy::app::PluginGroupBuilder) -> App {
        let (cmd_tx, _cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let mut app = super::super::cs_input_lock_tests::gate_app(cmd_tx);
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<crate::view_native::AppPhase>()
            .add_plugins(group);
        app
    }

    /// An in-app logout despawns the session entities; the next login spawns
    /// the editor roots again and opening the editor shows its windows.
    #[test]
    fn editor_spawns_and_shows_after_logout_and_relogin() {
        use crate::view_native::AppPhase;
        use kuluu_render::hud::macro_editor::MacroEditorPlugin;
        let (cmd_tx, _cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let mut app = super::super::cs_input_lock_tests::gate_app(cmd_tx);
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<AppPhase>()
            .add_plugins(MacroEditorPlugin::new(OnEnter(AppPhase::InGame)))
            .add_systems(OnExit(AppPhase::InGame), despawn_ingame_for_test);
        let enter = |app: &mut App, phase: AppPhase| {
            app.world_mut()
                .resource_mut::<NextState<AppPhase>>()
                .set(phase);
            app.update();
        };
        let roots = |app: &mut App| -> (usize, usize) {
            let world = app.world_mut();
            let mut nodes = world.query_filtered::<&Node, With<kuluu_render::InGameEntity>>();
            let nodes: Vec<_> = nodes.iter(world).collect();
            (
                nodes.len(),
                nodes.iter().filter(|n| n.display == Display::Flex).count(),
            )
        };
        enter(&mut app, AppPhase::InGame);
        assert_eq!(roots(&mut app), (4, 0), "all four roots spawn hidden");
        enter(&mut app, AppPhase::Launcher);
        assert_eq!(roots(&mut app), (0, 0), "logout despawns the roots");
        enter(&mut app, AppPhase::InGame);
        assert_eq!(roots(&mut app), (4, 0), "relogin spawns them again");

        let mut stack = MenuStack::root();
        stack.push(MenuKind::MacroBooks { page: 0 });
        stack.push(MenuKind::MacroEditor { book: 0, set: 0 });
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(stack);
        app.update();
        assert_eq!(roots(&mut app), (4, 2), "the grid and its Options draw");

        if let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() {
            stack.push(MenuKind::MacroEdit {
                book: 0,
                set: 0,
                slot: 0,
            });
        }
        app.update();
        assert_eq!(
            roots(&mut app),
            (4, 2),
            "the edit window and its Options draw"
        );
    }

    fn despawn_ingame_for_test(
        mut commands: Commands,
        entities: Query<Entity, With<kuluu_render::InGameEntity>>,
    ) {
        for entity in &entities {
            commands.entity(entity).try_despawn();
        }
    }

    fn has_system(app: &mut App, name: &str) -> bool {
        app.world_mut().schedule_scope(Update, |world, schedule| {
            schedule.initialize(world).unwrap();
            schedule
                .systems()
                .unwrap()
                .any(|(_, system)| system.name().as_string().ends_with(name))
        })
    }

    /// Omitting execution keeps editing; omitting editing keeps the bar and
    /// registers no list confirm owner, so no Options box loses its owner.
    #[test]
    fn execution_and_editing_can_each_be_omitted() {
        let mut app = composed(MacroPlugins.build().disable::<MacroExecutionPlugin>());
        assert!(!has_system(&mut app, "macro_bar_input_system"));
        assert!(has_system(&mut app, "macro_list_confirm_system"));
        assert!(app
            .world()
            .resource::<MenuConfirmOwners>()
            .owns(MenuKind::MacroBooks { page: 0 }));

        let mut app = composed(MacroPlugins.build().disable::<MacroEditingPlugin>());
        assert!(has_system(&mut app, "macro_bar_input_system"));
        assert!(!has_system(&mut app, "macro_list_confirm_system"));
        assert!(!app
            .world()
            .get_resource::<MenuConfirmOwners>()
            .is_some_and(|owners| owners.owns(MenuKind::MacroBooks { page: 0 })));
    }

    /// Without the equipment set plugin, Macros > Edit Macro still opens a
    /// book's Options and its editor, and no set level gains an owner.
    #[test]
    fn edit_macro_works_without_the_equipment_set_plugin() {
        let mut app = composed(MacroPlugins.build());
        assert!(!has_system(&mut app, "equip_set_input_system"));
        assert!(!app
            .world()
            .resource::<MenuConfirmOwners>()
            .owns(MenuKind::EquipSets { page: 0 }));
        let mut app = list_app(MenuKind::MacroBooks { page: 0 });
        tap(&mut app, Key::Enter);
        assert_eq!(top(&app), (MenuKind::MacroBookOptions { book: 0 }, 0));
        tap(&mut app, Key::Enter);
        assert_eq!(top(&app), (MenuKind::MacroEditor { book: 0, set: 0 }, 0));
    }

    fn grid_app(cursor: usize) -> App {
        use kuluu_render::input_mode::MenuStack;
        let (cmd_tx, _cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let mut app = super::super::cs_input_lock_tests::gate_app(cmd_tx);
        app.insert_resource(WorldKeyClaims::default());
        app.init_resource::<MacroLibrary>();
        app.init_resource::<MacroOptionsFocus>();
        app.init_resource::<MacroClipboard>();
        let mut set = vec![Macro::default(); 20];
        set[0].name = "Find".to_string();
        set[0].lines[0] = "/party <t> sighted!".to_string();
        app.world_mut()
            .resource_mut::<MacroLibrary>()
            .sets
            .insert(0, set);
        let mut stack = MenuStack::root();
        stack.push(MenuKind::MacroEditor { book: 0, set: 0 });
        stack.current_mut().unwrap().cursor = cursor;
        app.insert_resource(InputMode::Menu(stack));
        app.add_systems(Update, macro_grid_options_system.before(text_input_system));
        app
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

    fn grid_cursor(app: &mut App, cursor: usize) {
        if let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() {
            stack.current_mut().unwrap().cursor = cursor;
        }
    }

    fn top_kind(app: &App) -> MenuKind {
        match app.world().resource::<InputMode>() {
            InputMode::Menu(stack) => stack.current().unwrap().kind,
            _ => panic!("menu closed"),
        }
    }

    /// Copy, Paste twice, Delete; each returns to
    /// the grid, and the box reopens on the last option.
    #[test]
    fn button_options_copy_paste_and_delete() {
        let plus = Key::Character("+".into());
        let mut app = grid_app(0);
        app.world_mut().resource_mut::<Bindings>().insert(
            Action::SelectActiveWindow,
            kuluu_render::keybinds::KeyBind::new(KeyCode::NumpadAdd),
        );
        tap(&mut app, plus.clone());
        assert_eq!(app.world().resource::<MacroOptionsFocus>().button, Some(0));
        tap(&mut app, Key::Enter);
        assert_eq!(app.world().resource::<MacroOptionsFocus>().button, None);
        assert_eq!(top_kind(&app), MenuKind::MacroEditor { book: 0, set: 0 });
        for slot in [14, 15] {
            grid_cursor(&mut app, slot);
            tap(&mut app, plus.clone());
            if slot == 14 {
                tap(&mut app, Key::ArrowDown);
            }
            assert_eq!(
                app.world().resource::<MacroOptionsFocus>().button,
                Some(OPTION_PASTE)
            );
            tap(&mut app, Key::Enter);
        }
        let library = app.world().resource::<MacroLibrary>();
        assert_eq!(library.sets[&0][14].name, "Find");
        assert_eq!(library.sets[&0][15].lines[0], "/party <t> sighted!");
        assert_eq!(library.dirty, vec![0]);
        tap(&mut app, plus.clone());
        tap(&mut app, Key::ArrowDown);
        tap(&mut app, Key::Enter);
        assert!(app.world().resource::<MacroLibrary>().sets[&0][15].is_empty());
        // Escape in the box returns to the grid and leaves the grid open.
        tap(&mut app, plus);
        tap(&mut app, Key::Escape);
        assert_eq!(app.world().resource::<MacroOptionsFocus>().button, None);
        assert_eq!(top_kind(&app), MenuKind::MacroEditor { book: 0, set: 0 });
    }

    /// Copy Line, Paste Line onto another line, and
    /// Delete Line blanking in place.
    #[test]
    fn line_options_copy_paste_and_delete_in_place() {
        let mut draft = MacroEditDraft::default();
        draft.draft.lines[0] = "/party <t> sighted!".to_string();
        let mut clipboard = MacroClipboard::default();
        run_line_option(OPTION_PASTE, FIELD_LINE1 + 1, &mut draft, &mut clipboard);
        assert_eq!(draft.draft.lines[1], "", "empty memory pastes nothing");
        run_line_option(OPTION_COPY, FIELD_LINE1, &mut draft, &mut clipboard);
        run_line_option(OPTION_PASTE, FIELD_LINE1 + 1, &mut draft, &mut clipboard);
        assert_eq!(draft.draft.lines[1], "/party <t> sighted!");
        run_line_option(2, FIELD_LINE1, &mut draft, &mut clipboard);
        assert_eq!(draft.draft.lines[0], "");
        assert_eq!(draft.draft.lines[1], "/party <t> sighted!");
    }

    #[test]
    fn option_keys_clamp_run_and_cancel() {
        let bindings = Bindings::default();
        let (mut row, mut last) = (Some(0), 0);
        option_key(&Key::ArrowUp, &bindings, &mut row, &mut last);
        assert_eq!(row, Some(0));
        for _ in 0..3 {
            option_key(&Key::ArrowDown, &bindings, &mut row, &mut last);
        }
        assert_eq!(row, Some(2));
        assert_eq!(
            option_key(&Key::Enter, &bindings, &mut row, &mut last),
            Some(2)
        );
        assert_eq!((row, last), (None, 2));
        row = Some(1);
        assert_eq!(
            option_key(&Key::Escape, &bindings, &mut row, &mut last),
            None
        );
        assert_eq!((row, last), (None, 2));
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
