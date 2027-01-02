use super::phrase_picker::PhrasePicker;
use super::window_cues::{macro_option_cue, LevelCues};
use super::*;
use crate::view_native::gamepad_input::NavDir;
use kuluu_render::hud::software_keyboard::TextEntryAction;

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use kuluu_render::audio_state::MenuCue;
use kuluu_render::hud::macro_bar::{
    Macro, MacroBarState, MacroLibrary, MacroRow, BOOK_NAME_MAX, MACROS_PER_SET,
};
use kuluu_render::hud::macro_editor::{
    edit_field_step, edit_window_on_top, editor_on_top, option_step, set_confirm_on_top, GridKey,
    MacroBookAsk, MacroClipboard, MacroEditDraft, MacroEditorMemory, MacroOptionsFocus, FIELD_LAST,
    FIELD_LINE1, FIELD_NAME, FIELD_NEXT, FIELD_PREV, LINE_MAX, NAME_MAX, OPTION_COPY, OPTION_PASTE,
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
            .init_resource::<SubTargetPicks>()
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

/// The edit window's keys and text actions. The auto-translate list it drives
/// reads the line after it.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct MacroEditInputSet;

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
            .init_resource::<MacroEditorMemory>()
            .add_systems(
                Update,
                (whole_set_hold_system, macro_grid_options_system)
                    .chain()
                    .after(handle_input_system)
                    .after(macro_edit_input_system)
                    .before(super::text_input_system)
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_message::<TextEntryAction>()
            .add_systems(
                Update,
                macro_edit_input_system
                    .in_set(MacroEditInputSet)
                    .after(super::software_keyboard::SoftwareKeyboardInputSet)
                    .after(handle_input_system)
                    .before(super::text_input_system)
                    .run_if(in_state(AppPhase::InGame)),
            )
            .init_resource::<MenuConfirmOwners>()
            .add_message::<kuluu_render::hud::menu::MenuRowActivated>()
            .add_systems(
                Update,
                (macro_list_confirm_system, forget_closed_macro_editor)
                    .chain()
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

/// The book list, its Options, and the Yes/No questions on a book or a set,
/// whose confirm this plugin owns.
fn owns_macro_list(kind: MenuKind) -> bool {
    matches!(
        kind,
        MenuKind::MacroBooks { .. }
            | MenuKind::MacroBookOptions { .. }
            | MenuKind::MacroBookConfirm { .. }
            | MenuKind::MacroSetConfirm { .. }
    )
}

/// What one key did, for the caller to claim it.
#[derive(Debug, PartialEq, Eq)]
enum MacroKey {
    Claimed,
    Passed,
}

/// Book Options rows, in the order the reference lists them.
const BOOK_CONFIRM: usize = 0;
const BOOK_CHANGE_NAME: usize = 1;
const BOOK_COPY: usize = 2;
const BOOK_PASTE: usize = 3;
const BOOK_DELETE: usize = 4;

/// Book list keys and clicks: Confirm opens Options, Change Name types on the
/// row, Copy fills the book clipboard, Paste and Delete ask Yes/No with the
/// cursor on No (survey-8409-c r71-r90).
fn macro_list_confirm_system(
    mut events: KeyEventStreams,
    mut clicks: MessageReader<kuluu_render::hud::menu::MenuRowActivated>,
    bindings: Res<Bindings>,
    dynamic: Res<kuluu_render::hud::menu::DynamicMenu>,
    mut mode: ResMut<InputMode>,
    mut claims: ResMut<WorldKeyClaims>,
    mut library: ResMut<MacroLibrary>,
) {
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
    for key in keys {
        if !stack.current().is_some_and(|l| owns_macro_list(l.kind)) {
            break;
        }
        // The grid's Options took this key, possibly opening the set question
        // in the same frame.
        if claims.contains(&key) {
            continue;
        }
        if macro_list_key(
            &key,
            &bindings,
            stack,
            &dynamic,
            &mut library,
            super::chord_text_suppressed(events.held.as_deref(), &key),
        ) == MacroKey::Claimed
        {
            claims.claim(&key);
        }
    }
    for slot in clicked {
        let Some(level) = stack.current_mut().filter(|l| owns_macro_list(l.kind)) else {
            continue;
        };
        level.cursor = slot;
        confirm_macro_list(stack, &dynamic, &mut library);
    }
}

/// The book and set clipboards and a name edit last while the book list is open.
fn forget_closed_macro_editor(mode: Res<InputMode>, mut library: ResMut<MacroLibrary>) {
    let open = matches!(&*mode, InputMode::Menu(stack)
        if stack.levels.iter().any(|l| matches!(l.kind, MenuKind::MacroBooks { .. })));
    let kept = library.book_clipboard.is_some()
        || library.set_clipboard.is_some()
        || library.naming.is_some();
    if !open && kept {
        library.book_clipboard = None;
        library.set_clipboard = None;
        library.naming = None;
    }
}

fn macro_list_key(
    key: &Key,
    bindings: &Bindings,
    stack: &mut MenuStack,
    dynamic: &kuluu_render::hud::menu::DynamicMenu,
    library: &mut MacroLibrary,
    chord_text_suppressed: bool,
) -> MacroKey {
    let Some((kind, _)) = stack.current().map(|l| (l.kind, l.cursor)) else {
        return MacroKey::Passed;
    };
    if library.naming.is_some() && matches!(kind, MenuKind::MacroBooks { .. }) {
        macro_book_name_key(key, bindings, library, chord_text_suppressed);
        return MacroKey::Claimed;
    }
    let confirm_key = bindings.matches_logical(Action::NavConfirm, key);
    let (dx, dy) = macro_list_nav_step(key, bindings);
    match kind {
        MenuKind::MacroBooks { .. } | MenuKind::MacroBookOptions { .. } if confirm_key => {
            confirm_macro_list(stack, dynamic, library);
            MacroKey::Claimed
        }
        MenuKind::MacroBookConfirm { .. } | MenuKind::MacroSetConfirm { .. }
            if dx != 0 || dy != 0 =>
        {
            if let Some(level) = stack.current_mut() {
                level.cursor = ConfirmShape::SideBySide.after_key(level.cursor, bindings, key);
            }
            MacroKey::Claimed
        }
        MenuKind::MacroBookConfirm { .. } | MenuKind::MacroSetConfirm { .. } if confirm_key => {
            confirm_macro_list(stack, dynamic, library);
            MacroKey::Claimed
        }
        _ => MacroKey::Passed,
    }
}

fn macro_list_nav_step(key: &Key, bindings: &Bindings) -> (i32, i32) {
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

/// Typing into a book row, after its old name as the reference showed it
/// (frames r83, r84). Enter and Escape both store the text, or "BookNN" when it is empty
/// (docs/charts/ui-menus-equipment-set-editor.md).
fn macro_book_name_key(
    key: &Key,
    bindings: &Bindings,
    library: &mut MacroLibrary,
    chord_text_suppressed: bool,
) {
    let Some((book, mut text)) = library.naming.take() else {
        return;
    };
    if bindings.matches_logical_outside_text(Action::NavConfirm, key)
        || bindings.matches_logical_outside_text(Action::NavCancel, key)
    {
        library.rename_book(book, text);
        return;
    }
    if chord_text_suppressed && matches!(key, Key::Space | Key::Character(_)) {
        library.naming = Some((book, text));
        return;
    }
    match key {
        // A stored double-byte pair or auto-translate tag goes as one unit.
        Key::Backspace => {
            let unit = ffxi_proto::text::last_unit_len(&text);
            text.truncate(text.len() - unit);
        }
        Key::Space if text.len() < BOOK_NAME_MAX => text.push(' '),
        Key::Character(s) => {
            for c in s.chars().filter(|c| c.is_ascii_graphic() || *c == ' ') {
                if text.len() < BOOK_NAME_MAX {
                    text.push(c);
                }
            }
        }
        _ => {}
    }
    library.naming = Some((book, text));
}

fn confirm_macro_list(
    stack: &mut MenuStack,
    dynamic: &kuluu_render::hud::menu::DynamicMenu,
    library: &mut MacroLibrary,
) {
    use kuluu_render::hud::macro_menu::list_index;
    let Some((kind, cursor)) = stack.current().map(|l| (l.kind, l.cursor)) else {
        return;
    };
    match kind {
        MenuKind::MacroBooks { page } => {
            let book = list_index(page, cursor);
            if library.naming.as_ref().is_some_and(|(b, _)| *b == book) {
                return;
            }
            library.naming = None;
            stack.push(MenuKind::MacroBookOptions { book });
        }
        MenuKind::MacroBookOptions { book } => {
            let ask = |stack: &mut MenuStack, ask: MacroBookAsk| {
                stack.pop();
                stack.push(MenuKind::MacroBookConfirm { book, ask });
                if let Some(level) = stack.current_mut() {
                    level.cursor = 1;
                }
            };
            match cursor {
                BOOK_CONFIRM => {
                    if let Some(level) = stack.current_mut() {
                        level.kind = MenuKind::MacroEditor { book, set: 0 };
                        level.cursor = 0;
                    }
                }
                BOOK_CHANGE_NAME => {
                    stack.pop();
                    let name = library.book_name(book);
                    library.naming = Some((book, name));
                }
                BOOK_COPY => {
                    library.copy_book(book);
                    stack.pop();
                }
                BOOK_PASTE if library.book_clipboard.is_some() => ask(stack, MacroBookAsk::Paste),
                BOOK_PASTE => {}
                BOOK_DELETE => ask(stack, MacroBookAsk::Delete),
                _ => {
                    let label = kuluu_render::hud::menu::entry_label(kind, cursor, dynamic);
                    kuluu_session::unimplemented::note(label);
                }
            }
        }
        MenuKind::MacroBookConfirm { book, ask } => {
            stack.pop();
            if cursor == 0 {
                match ask {
                    MacroBookAsk::Paste => library.paste_book(book),
                    MacroBookAsk::Delete => library.delete_book(book),
                }
            }
        }
        MenuKind::MacroSetConfirm { book, set, ask } => {
            stack.pop();
            if cursor == 0 {
                match ask {
                    MacroBookAsk::Paste => library.paste_set(book, set),
                    MacroBookAsk::Delete => library.delete_set(book, set),
                }
            }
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
    /// The pick count when a line opened a sub-target cursor. The later lines
    /// wait for that cursor.
    held_at_pick: Option<u64>,
}

impl MacroRun {
    pub fn start(&mut self, lines: &[String]) {
        self.lines = lines
            .iter()
            .filter(|l| !l.trim().is_empty())
            .cloned()
            .collect();
        self.resume_at = None;
        self.held_at_pick = None;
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

/// Counts the sub-target picks confirmed, so that a macro held at a cursor can
/// tell a pick from a cancel.
#[derive(Resource, Debug, Default)]
pub struct SubTargetPicks(u64);

impl SubTargetPicks {
    pub(super) fn record(&mut self) {
        self.0 += 1;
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

/// The held bar row: exactly one of Ctrl or Alt.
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
    bindings: Res<Bindings>,
    mode: Res<InputMode>,
    cutscene_mode: Res<kuluu_render::cutscene::CutsceneMode>,
    mut scene_state: ResMut<SceneState>,
    item_root: Option<Res<kuluu_render::hud::item_dat_root::ItemDatRoot>>,
    mut bar: ResMut<MacroBarState>,
    mut library: ResMut<MacroLibrary>,
    mut run: ResMut<MacroRun>,
    mut claims: ResMut<WorldKeyClaims>,
    pad: Option<Res<crate::view_native::gamepad_input::PadPressed>>,
) {
    let allowed = crate::view_native::gamepad_input::palette_scope(&mode)
        && !dialog::cutscene_input_locked(&cutscene_mode, &scene_state)
        && !cutscene_mode.holds_player();
    if let Some(pad) = pad.filter(|_| allowed) {
        if let Some(open) = bar.latched {
            match pad.macro_step() {
                Some(NavDir::Left) => bar.step_cursor(false),
                Some(NavDir::Right) => bar.step_cursor(true),
                Some(dir) => step_macro_set(
                    &mut library,
                    &mut scene_state,
                    item_root.as_deref(),
                    dir == NavDir::Down,
                ),
                None => {}
            }
            if pad.macro_confirm() {
                if let Some(m) = library.active_macro(open.base() + usize::from(bar.cursor)) {
                    run.start(&m.lines);
                }
                bar.latched = None;
            }
        }
        if let Some(toggled) = pad.macro_toggle() {
            bar.toggle_latch(toggled);
        }
        if pad.macro_dismiss() {
            bar.latched = None;
        }
    }
    if !allowed && bar.latched.is_some() {
        bar.latched = None;
    }
    let row = held_row(&keys).or(bar.latched).filter(|_| allowed);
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
    // What the keyboard does to a palette the pad opened is unobserved.
    let Some(row) = row.filter(|_| held_row(&keys).is_some()) else {
        return;
    };
    for ev in pressed {
        let confirmed = bindings.matches_logical(Action::NavConfirm, &ev.logical_key);
        if let Some(slot) = digit_slot(ev.key_code).or(confirmed.then_some(bar.cursor)) {
            // The reference runs a held key's macro once; a repeat restarts nothing.
            if let Some(m) = library
                .active_macro(row.base() + usize::from(slot))
                .filter(|_| !ev.repeat)
            {
                run.start(&m.lines);
            }
        } else {
            match (ev.key_code, row) {
                (KeyCode::ArrowLeft, _) => bar.step_cursor(false),
                (KeyCode::ArrowRight, _) => bar.step_cursor(true),
                (KeyCode::ArrowUp, MacroRow::Ctrl) => {
                    step_macro_set(&mut library, &mut scene_state, item_root.as_deref(), false)
                }
                (KeyCode::ArrowDown, MacroRow::Ctrl) => {
                    step_macro_set(&mut library, &mut scene_state, item_root.as_deref(), true)
                }
                _ => continue,
            }
        }
        claims.claim(&ev.logical_key);
    }
}

/// Ctrl+Up/Down change the active set: save the old set, then read the new
/// set's file (survey-485f-h23).
fn step_macro_set(
    library: &mut MacroLibrary,
    scene_state: &mut SceneState,
    item_root: Option<&kuluu_render::hud::item_dat_root::ItemDatRoot>,
    forward: bool,
) {
    let count = kuluu_render::hud::macro_bar::SETS_PER_BOOK;
    let next = if forward {
        (library.set + 1) % count
    } else {
        (library.set + count - 1) % count
    };
    let Some((root, id)) = item_root.and_then(|r| r.0.as_deref()).zip(library.char_id) else {
        library.set = next;
        return;
    };
    let dir = crate::macro_store::user_dir(root.root(), id);
    crate::macro_store::switch_macro_set(&dir, Some(root), library, scene_state, None, Some(next));
}

/// Whether a macro's later lines run at once over what a line opened. A chat
/// line takes input the later lines would override, also when a menu is open
/// under it; no reference reading covers a macro past one. A sub-target cursor
/// holds them instead.
fn macro_runs_over(opened: &InputMode) -> bool {
    matches!(opened, InputMode::Menu(_))
}

/// Whether some command refuses to run over the screen that `mode` has open.
fn refusing_screen(mode: &InputMode) -> bool {
    refusal_by_screen(mode).is_some() || emote_or_mount_list_open(mode)
}

/// Runs the macro's ready lines as typed chat lines. A submitted line returns to
/// the mode it ran from, an open event dialogue and its cursor included, unless
/// it opens its own window. That window stays open and the later lines run over
/// it, as `/echo` after `/map` does in the reference. Holds while the chat line
/// is open; an event dialogue does not hold it. A line that opens a sub-target
/// cursor holds the later lines until the pick is confirmed, and a cursor closed
/// without a pick drops them, as in the reference.
#[allow(clippy::too_many_arguments)]
pub(super) fn macro_run_system(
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
    mut run: ResMut<MacroRun>,
) {
    if run.lines.is_empty() || matches!(*mode, InputMode::Chat(_)) {
        return;
    }
    let picks = slash_writers.sub_target_picks.as_deref().map_or(0, |p| p.0);
    if let Some(held_at) = run.held_at_pick {
        if matches!(*mode, InputMode::SubTarget(_)) {
            return;
        }
        run.held_at_pick = None;
        if picks == held_at {
            run.lines.clear();
            return;
        }
    } else if matches!(*mode, InputMode::SubTarget(_)) {
        // A macro pressed over a sub-target cursor runs no line and prints none.
        run.lines.clear();
        return;
    }
    while let Some(line) = run.next_line(Instant::now()) {
        // The line runs over an open screen that some commands refuse.
        let window_open = refusing_screen(&mode);
        let mut typed = kuluu_render::input_mode::ChatBuffer::with_prefix(&line);
        typed.under_menu = window_open.then(|| Box::new(mode.clone()));
        let previous = std::mem::replace(mode.bypass_change_detection(), InputMode::Chat(typed));
        let entities = scene_state.snapshot.entities.clone();
        let self_pos = scene_state.snapshot.self_pos.pos;
        // The draft carries the target that an earlier line of this frame asked for.
        let mut picked = assigner.draft(&target);
        let current_target = picked.id;
        let fishing_gate = slash_writers.fishing_spot.0;
        apply_chat_action(
            ChatAction::Submit,
            mode.bypass_change_detection(),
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
        assigner.commit(&target, &picked);
        // A closed line answers Dialog while an event frame is up, on a fresh cursor.
        let closed = matches!(*mode, InputMode::World | InputMode::Dialog(_));
        if closed || (window_open && refusing_screen(&mode)) {
            *mode.bypass_change_detection() = previous;
        } else {
            mode.set_changed();
            if matches!(*mode, InputMode::SubTarget(_)) {
                run.held_at_pick = Some(picks);
                return;
            }
            if !macro_runs_over(&mode) {
                run.lines.clear();
                return;
            }
        }
    }
}

/// The edit window button of a trigger pull: Prev for the left trigger and Next for the right one
/// (docs/charts/input-window-gamepad.md, "Macro windows").
fn pulled_button(was: [bool; 2], down: [bool; 2]) -> Option<usize> {
    let pulled = |i: usize| down[i] && !was[i];
    if pulled(0) {
        Some(FIELD_PREV)
    } else {
        pulled(1).then_some(FIELD_NEXT)
    }
}

/// Edit window keys (kuluu-next-zdd.8.3, frames 21-56). Arrows move between
/// Prev, Next, the name and six lines. Enter edits a field from its text;
/// Enter again commits it and edits the next one. Escape leaves edit mode,
/// and from the window saves the draft and returns to the grid. While the
/// auto-translate list is open on a line, it takes that line's keys.
fn macro_edit_input_system(
    mut events: KeyEventStreams,
    bindings: Res<Bindings>,
    mut mode: ResMut<InputMode>,
    mut draft: ResMut<MacroEditDraft>,
    mut library: ResMut<MacroLibrary>,
    mut claims: ResMut<WorldKeyClaims>,
    mut focus: ResMut<MacroOptionsFocus>,
    mut clipboard: ResMut<MacroClipboard>,
    mut text_actions: MessageReader<TextEntryAction>,
    mut picker: Option<ResMut<PhrasePicker>>,
    mut cues: LevelCues,
    pad: Option<Res<crate::view_native::gamepad_input::PadPressed>>,
    mut triggers: Local<[bool; 2]>,
) {
    let down = pad.map_or([false; 2], |pad| pad.triggers_held());
    let pulled = pulled_button(std::mem::replace(&mut *triggers, down), down);
    if let (Some(button), Some((book, set, slot, _))) = (
        pulled.filter(|_| focus.line.is_none()),
        edit_window_on_top(&mode),
    ) {
        if draft.target == Some((book, set, slot)) {
            draft.editing = None;
            if let Some(picker) = picker.as_deref_mut() {
                picker.close();
            }
            step_edit_slot(&mut mode, &mut library, &draft, button);
            let stayed = edit_window_on_top(&mode).is_some_and(|window| window.2 == slot);
            cues.report(stayed.then_some(MenuCue::Refuse));
        }
    }
    for action in text_actions.read() {
        let Some((_, _, _, field)) = edit_window_on_top(&mode) else {
            continue;
        };
        edit_field_action(
            action,
            &mut draft,
            field,
            picker.as_deref_mut(),
            &bindings,
            |next| move_to_field(&mut mode, next),
        );
    }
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
        if focus.line.is_some() {
            let focus = &mut *focus;
            let before = focus.line;
            let option = option_key(&key, &bindings, &mut focus.line, &mut focus.line_last);
            let cue = macro_option_cue(
                &key,
                &bindings,
                before,
                focus.line,
                clipboard.line.is_some(),
            );
            cues.report(cue.iter().copied());
            match option {
                // A dim Paste keeps the box.
                Some(_) if cue == [MenuCue::Refuse] => focus.line = before,
                Some(option) => run_line_option(option, field, &mut draft, &mut clipboard),
                None => {}
            }
            continue;
        }
        if draft.editing.is_some() {
            if let (Some(picker), Some(buffer)) = (
                picker.as_deref_mut().filter(|_| field >= FIELD_LINE1),
                draft.editing.as_mut(),
            ) {
                let shift = super::shift_held(events.held.as_deref());
                if phrase_key(picker, &key, &bindings, buffer, shift) {
                    continue;
                }
            }
            edit_field_key(
                &key,
                &bindings,
                &mut draft,
                field,
                super::chord_text_suppressed(events.held.as_deref(), &key),
                |next| move_to_field(&mut mode, next),
            );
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
            move_to_field(&mut mode, edit_field_step(field, grid_key));
        } else if bindings.matches_logical(Action::NavConfirm, &key) {
            if field < FIELD_NAME {
                step_edit_slot(&mut mode, &mut library, &draft, field);
                // The window sounds the confirm first. Prev on the first button and Next on the
                // last one refuse after it.
                let stayed = edit_window_on_top(&mode).is_some_and(|window| window.2 == slot);
                cues.report([MenuCue::Confirm]);
                cues.report(stayed.then_some(MenuCue::Refuse));
            } else {
                cues.report([MenuCue::Confirm]);
                let text = draft.field_text(field).to_string();
                draft.editing = Some(kuluu_render::input_mode::ChatBuffer::with_prefix(&text));
            }
        } else if bindings.matches_logical(Action::NavCancel, &key) {
            store_draft(&mut library, &draft);
            if let InputMode::Menu(stack) = &mut *mode {
                stack.pop();
            }
            return;
        }
    }
}

/// Writes the draft to its button when it differs from the stored one.
fn store_draft(library: &mut MacroLibrary, draft: &MacroEditDraft) {
    let Some((book, set, slot)) = draft.target else {
        return;
    };
    let saved = library
        .sets
        .get(&MacroLibrary::set_index(book, set))
        .and_then(|s| s.get(slot))
        .cloned()
        .unwrap_or_default();
    if saved != draft.draft {
        library.store_macro(book, set, slot, draft.draft.clone());
    }
}

/// Enter on Prev or Next saves the draft and opens the neighbouring button,
/// Ctrl1 to Alt0 with no wrap. The grid cursor under the window follows.
fn step_edit_slot(
    mode: &mut InputMode,
    library: &mut MacroLibrary,
    draft: &MacroEditDraft,
    field: usize,
) {
    let Some((book, set, slot, _)) = edit_window_on_top(mode) else {
        return;
    };
    let next = if field == FIELD_PREV {
        slot.checked_sub(1)
    } else {
        Some(slot + 1).filter(|n| *n < MACROS_PER_SET)
    };
    let Some(next) = next else {
        return;
    };
    store_draft(library, draft);
    let InputMode::Menu(stack) = mode else {
        return;
    };
    let below = stack.levels.len().checked_sub(2);
    if let Some(grid) = below.and_then(|i| stack.levels.get_mut(i)) {
        grid.cursor = next;
    }
    if let Some(level) = stack.current_mut() {
        level.kind = MenuKind::MacroEdit {
            book,
            set,
            slot: next as u8,
        };
    }
}

fn move_to_field(mode: &mut InputMode, field: usize) {
    if let InputMode::Menu(stack) = mode {
        if let Some(level) = stack.current_mut() {
            level.cursor = field;
        }
    }
}

/// How long Ctrl, Alt or a pad palette trigger stays down before the grid's
/// Options act on the whole set: 30 ticks at the reference's 30 per second.
const WHOLE_SET_HOLD: Duration = Duration::from_secs(1);

/// Switches the grid's Options between the cursor button and the whole set
/// (docs/charts/chat-client-side-lines.md, "Macro sets").
fn whole_set_hold_system(
    time: If<Res<Time<Real>>>,
    keys: Res<ButtonInput<KeyCode>>,
    pad: Option<Res<crate::view_native::gamepad_input::PadPressed>>,
    mode: Res<InputMode>,
    mut focus: ResMut<MacroOptionsFocus>,
    mut held: Local<Duration>,
) {
    let open = editor_on_top(&mode).is_some() || set_confirm_on_top(&mode).is_some();
    let down = keys.any_pressed([
        KeyCode::ControlLeft,
        KeyCode::ControlRight,
        KeyCode::AltLeft,
        KeyCode::AltRight,
    ]) || pad.is_some_and(|pad| pad.macro_held());
    *held = if open && down {
        *held + time.delta()
    } else {
        Duration::ZERO
    };
    let whole_set = *held > WHOLE_SET_HOLD;
    if focus.whole_set != whole_set {
        focus.whole_set = whole_set;
    }
}

/// Owns the grid's "+ : Button Edit" Options. The Select active window key (Numpad +)
/// focuses the box on its reopen row; Enter runs the option and returns to
/// the grid. Keys are claimed while the box has the cursor.
fn macro_grid_options_system(
    mut events: KeyEventStreams,
    bindings: Res<Bindings>,
    mut mode: ResMut<InputMode>,
    (mut focus, memory): (ResMut<MacroOptionsFocus>, Res<MacroEditorMemory>),
    mut clipboard: ResMut<MacroClipboard>,
    mut library: ResMut<MacroLibrary>,
    mut claims: ResMut<WorldKeyClaims>,
    mut cues: LevelCues,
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
                if edit_window_on_top(&mode).is_some() {
                    move_to_field(&mut mode, memory.field);
                }
                claims.claim(&key);
            }
            continue;
        }
        claims.claim(&key);
        let focus = &mut *focus;
        let before = focus.button;
        let option = option_key(&key, &bindings, &mut focus.button, &mut focus.button_last);
        let copied = if focus.whole_set {
            library.set_clipboard.is_some()
        } else {
            clipboard.button.is_some()
        };
        let cue = macro_option_cue(&key, &bindings, before, focus.button, copied);
        cues.report(cue.iter().copied());
        match option {
            // A dim Paste keeps the box.
            Some(_) if cue == [MenuCue::Refuse] => focus.button = before,
            Some(option) if focus.whole_set => {
                run_set_option(option, book, set, &mut mode, &mut library);
            }
            Some(option) => {
                run_button_option(option, book, set, cursor, &mut library, &mut clipboard);
            }
            None => {}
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

/// Copy keeps the whole set at once; Paste and Delete ask first, with the
/// cursor on No. Paste does nothing while no set is copied.
fn run_set_option(
    option: usize,
    book: u8,
    set: u8,
    mode: &mut InputMode,
    library: &mut MacroLibrary,
) {
    let ask = match option {
        OPTION_COPY => return library.copy_set(book, set),
        OPTION_PASTE if library.set_clipboard.is_none() => return,
        OPTION_PASTE => MacroBookAsk::Paste,
        _ => MacroBookAsk::Delete,
    };
    if let InputMode::Menu(stack) = mode {
        stack.push(MenuKind::MacroSetConfirm { book, set, ask });
        if let Some(level) = stack.current_mut() {
            level.cursor = 1;
        }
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
/// (unobserved). Typed text takes the game's coding and keeps to the field limit.
fn edit_field_key(
    key: &Key,
    bindings: &Bindings,
    draft: &mut MacroEditDraft,
    field: usize,
    chord_text_suppressed: bool,
    move_to: impl FnMut(usize),
) {
    let Some(buffer) = draft.editing.as_mut() else {
        return;
    };
    if bindings.matches_logical_outside_text(Action::NavConfirm, key) {
        commit_field(draft, field, move_to);
        return;
    }
    if bindings.matches_logical_outside_text(Action::NavCancel, key) {
        draft.editing = None;
        return;
    }
    if chord_text_suppressed && matches!(key, Key::Space | Key::Character(_)) {
        return;
    }
    let max = field_max(field);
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

fn field_max(field: usize) -> usize {
    if field == FIELD_NAME {
        NAME_MAX
    } else {
        LINE_MAX
    }
}

/// Commits the field under edit and edits the next one; line 6 stops editing.
fn commit_field(draft: &mut MacroEditDraft, field: usize, mut move_to: impl FnMut(usize)) {
    let Some(buffer) = draft.editing.take() else {
        return;
    };
    // The line takes its stored form, the form a reload gives.
    let stored = ffxi_proto::text::encode(&buffer.text);
    draft.set_field(field, ffxi_proto::text::decode_stored(&stored));
    if field < FIELD_LAST {
        let next = field + 1;
        move_to(next);
        let text = draft.field_text(next).to_string();
        draft.editing = Some(kuluu_render::input_mode::ChatBuffer::with_prefix(&text));
    }
}

/// One software keyboard action on the field under edit. The auto-translate
/// action opens the list on a line; the name takes no phrase.
fn edit_field_action(
    action: &TextEntryAction,
    draft: &mut MacroEditDraft,
    field: usize,
    mut picker: Option<&mut PhrasePicker>,
    bindings: &Bindings,
    move_to: impl FnMut(usize),
) {
    let Some(buffer) = draft.editing.as_mut() else {
        return;
    };
    if matches!(action, TextEntryAction::Commit | TextEntryAction::Cancel) {
        if let Some(picker) = picker.as_deref_mut() {
            picker.close();
        }
    }
    match action {
        TextEntryAction::Insert(text) => insert_limited(buffer, text, field_max(field)),
        TextEntryAction::Backspace => buffer.backspace(),
        TextEntryAction::CursorLeft => buffer.move_left(),
        TextEntryAction::CursorRight => buffer.move_right(),
        TextEntryAction::AutoTranslate => {
            if let Some(picker) = picker.filter(|_| field >= FIELD_LINE1) {
                phrase_key(picker, &Key::Tab, bindings, buffer, false);
            }
        }
        TextEntryAction::Commit => commit_field(draft, field, move_to),
        TextEntryAction::Cancel => draft.editing = None,
    }
}

/// Gives a line key to the auto-translate list; `false` leaves it to the field.
/// A phrase that does not fit the stored line is refused, as a typed character
/// is.
fn phrase_key(
    picker: &mut PhrasePicker,
    key: &Key,
    bindings: &Bindings,
    buffer: &mut kuluu_render::input_mode::ChatBuffer,
    shift: bool,
) -> bool {
    let before = buffer.clone();
    if !picker.handle_key(key, bindings, buffer, shift) {
        return false;
    }
    let coded = ffxi_proto::text::encode(&buffer.text).len();
    if coded > LINE_MAX && coded > ffxi_proto::text::encode(&before.text).len() {
        *buffer = before;
    }
    true
}

/// Stores each typed character as the reference codes it, up to `max` coded bytes.
fn insert_limited(buffer: &mut kuluu_render::input_mode::ChatBuffer, text: &str, max: usize) {
    use ffxi_proto::text::{decode, encode};
    for c in text.chars().filter(|c| !c.is_control()) {
        let coded = encode(&c.to_string());
        if encode(&buffer.text).len() + coded.len() > max {
            return;
        }
        buffer.insert_text(&decode(&coded));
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
    use kuluu_render::hud::macro_editor::OPTION_DELETE;
    use kuluu_render::hud::software_keyboard::TextEntryAction;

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
    fn text_entry_actions_edit_commit_and_discard_a_macro_line() {
        use kuluu_render::hud::macro_editor::FIELD_LINE1;
        use kuluu_render::input_mode::ChatBuffer;
        let mut draft = MacroEditDraft {
            editing: Some(ChatBuffer::with_prefix("/wave")),
            ..Default::default()
        };
        let mut moved = None;
        for action in [
            TextEntryAction::Backspace,
            TextEntryAction::CursorLeft,
            TextEntryAction::Insert("y".into()),
            TextEntryAction::AutoTranslate,
            TextEntryAction::Commit,
        ] {
            edit_field_action(
                &action,
                &mut draft,
                FIELD_LINE1,
                None,
                &Bindings::default(),
                |f| moved = Some(f),
            );
        }
        assert_eq!(draft.draft.lines[0], "/wayv");
        assert_eq!(moved, Some(FIELD_LINE1 + 1));
        assert!(draft.editing.is_some());
        edit_field_action(
            &TextEntryAction::Cancel,
            &mut draft,
            FIELD_LINE1 + 1,
            None,
            &Bindings::default(),
            |_| {},
        );
        assert!(draft.editing.is_none());
    }

    fn one_phrase_picker() -> PhrasePicker {
        use ffxi_dat::phrase_dictionary::{Phrase, PhraseGroup};
        PhrasePicker::with_groups(vec![PhraseGroup {
            id: 1,
            name: "Greetings".into(),
            entries: vec![Phrase {
                index: 0x11,
                text: "All right!".into(),
            }],
        }])
    }

    /// The keyboard's menu key opens the categories, two confirms put the
    /// phrase in the line, and Enter commits it in the stored form.
    #[test]
    fn a_picked_phrase_survives_commit_store_and_reload() {
        use kuluu_render::input_mode::ChatBuffer;
        let bindings = Bindings::default();
        let mut picker = one_phrase_picker();
        let mut draft = MacroEditDraft {
            editing: Some(ChatBuffer::with_prefix("/s ")),
            ..Default::default()
        };
        edit_field_action(
            &TextEntryAction::AutoTranslate,
            &mut draft,
            FIELD_LINE1,
            Some(&mut picker),
            &bindings,
            |_| {},
        );
        let buffer = draft.editing.as_mut().unwrap();
        assert!(phrase_key(
            &mut picker,
            &Key::Enter,
            &bindings,
            buffer,
            false
        ));
        assert!(phrase_key(
            &mut picker,
            &Key::Enter,
            &bindings,
            buffer,
            false
        ));
        assert_eq!(ffxi_proto::text::display(&buffer.text), "/s {All right!}");
        commit_field(&mut draft, FIELD_LINE1, |_| {});

        let mut set = vec![Macro::default(); 20];
        set[0] = draft.draft.clone();
        let bytes = crate::macro_store::encode_set(&set);
        let reloaded = crate::macro_store::decode_set(&bytes).unwrap();
        assert_eq!(reloaded[0], draft.draft);
        assert_eq!(
            ffxi_proto::text::encode(&reloaded[0].lines[0]),
            b"/s \xFD\x02\x02\x01\x11\xFD"
        );
    }

    /// A phrase that would pass the stored line's length is refused and the
    /// line keeps its text.
    #[test]
    fn a_phrase_that_does_not_fit_leaves_the_line() {
        use kuluu_render::input_mode::ChatBuffer;
        let bindings = Bindings::default();
        let mut picker = one_phrase_picker();
        let line = format!("{} ", "a".repeat(LINE_MAX - 4));
        let mut buffer = ChatBuffer::with_prefix(&line);
        for key in [Key::Tab, Key::Enter, Key::Enter] {
            assert!(phrase_key(&mut picker, &key, &bindings, &mut buffer, false));
        }
        assert_eq!(buffer.text, line);
    }

    /// The list takes no word out of a stored tag it follows.
    #[test]
    fn opening_the_list_after_a_stored_phrase_keeps_it() {
        use kuluu_render::input_mode::ChatBuffer;
        let line = ffxi_proto::text::decode_stored(b"/s \xFD\x02\x02\x01\x11\xFD");
        let mut picker = one_phrase_picker();
        let mut buffer = ChatBuffer::with_prefix(&line);
        assert!(phrase_key(
            &mut picker,
            &Key::Tab,
            &Bindings::default(),
            &mut buffer,
            false
        ));
        assert_eq!(buffer.text, line);
    }

    /// Consecutive macro lines run in one frame. The reference printed a
    /// command's lines before a following `/echo`
    /// (docs/command-sweep-magic-trust-equipment-paired-observations-implement-0e8f-w78-20261225.json).
    #[test]
    fn a_macro_echo_prints_after_the_lines_of_the_command_before_it() {
        use super::super::ChatInputPlugin;
        use crate::view_native::AppPhase;
        let (cmd_tx, _cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(8);
        let mut app = super::super::cs_input_lock_tests::gate_app(cmd_tx);
        app.insert_resource(InputMode::World)
            .add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<AppPhase>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_plugins((ChatInputPlugin, MacroPlugins));
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::InGame);
        app.update();

        app.world_mut()
            .resource_mut::<MacroRun>()
            .start(&["/equip nose \"x\"".to_string(), "/echo a".to_string()]);
        app.update();

        let scene = app.world().resource::<SceneState>();
        let printed: Vec<&str> = scene.local_toasts.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(
            printed,
            [">> /equip nose \"x\"", "...A command error occurred.", "a"]
        );
    }

    /// A macro line with a stored phrase sends the same tag bytes as the chat
    /// line with that phrase picked.
    #[test]
    fn a_macro_run_sends_the_tag_bytes_of_chat() {
        use super::super::ChatInputPlugin;
        use crate::view_native::AppPhase;
        let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(8);
        let mut app = super::super::cs_input_lock_tests::gate_app(cmd_tx);
        app.insert_resource(InputMode::World)
            .add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<AppPhase>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_plugins((ChatInputPlugin, MacroPlugins));
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::InGame);
        app.update();
        let mut sent = |app: &mut App| -> Vec<Vec<u8>> {
            app.update();
            std::iter::from_fn(|| cmd_rx.try_recv().ok())
                .filter_map(|command| match command {
                    AgentCommand::Chat { text, .. } => Some(ffxi_proto::text::encode(&text)),
                    _ => None,
                })
                .collect()
        };

        let stored = ffxi_proto::text::decode_stored(b"/say \xFD\x02\x02\x01\x11\xFD");
        app.world_mut().resource_mut::<MacroRun>().start(&[stored]);
        let from_macro = sent(&mut app);

        let drafted = format!("/say {}", ffxi_proto::autotranslate::draft_token(1, 0x11));
        app.insert_resource(InputMode::Chat(
            kuluu_render::input_mode::ChatBuffer::with_prefix(&drafted),
        ));
        tap(&mut app, Key::Enter);
        let from_chat = sent(&mut app);
        assert_eq!(from_chat, [b"\xFD\x02\x02\x01\x11\xFD".to_vec()]);
        assert_eq!(from_macro, from_chat);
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
                false,
                |_| {},
            );
        }
        assert_eq!(
            draft.editing.as_ref().unwrap().text,
            "KTé?",
            "a character without a code is stored as '?'"
        );
        edit_field_key(&Key::Enter, &bindings, &mut draft, FIELD_NAME, false, |f| {
            moved = Some(f)
        });
        assert_eq!(draft.draft.name, "KTé?");
        assert_eq!(moved, Some(FIELD_LINE1));
        assert_eq!(draft.editing.as_ref().unwrap().text, "/echo kuluu macro");
        edit_field_key(
            &Key::Escape,
            &bindings,
            &mut draft,
            FIELD_LINE1,
            false,
            |_| {},
        );
        assert!(draft.editing.is_none());
    }

    /// A Ctrl chord types no letter into the macro line editor, as the
    /// reference showed for Ctrl+V (docs/macro-chat-draft-survey-8d0c-w135-20261209.json).
    #[test]
    fn chord_text_does_not_insert_into_the_line_editor() {
        use kuluu_render::hud::macro_editor::FIELD_LINE1;
        use kuluu_render::input_mode::ChatBuffer;
        let bindings = Bindings::default();
        let mut draft = MacroEditDraft {
            editing: Some(ChatBuffer::with_prefix("abc")),
            ..MacroEditDraft::default()
        };
        edit_field_key(
            &Key::Character("v".into()),
            &bindings,
            &mut draft,
            FIELD_LINE1,
            true,
            |_| {},
        );
        edit_field_key(
            &Key::Space,
            &bindings,
            &mut draft,
            FIELD_LINE1,
            true,
            |_| {},
        );
        assert_eq!(draft.editing.as_ref().unwrap().text, "abc");
        edit_field_key(
            &Key::Character("v".into()),
            &bindings,
            &mut draft,
            FIELD_LINE1,
            false,
            |_| {},
        );
        assert_eq!(draft.editing.as_ref().unwrap().text, "abcv");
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
                false,
                |_| {},
            );
            let mut moved = None;
            edit_field_key(&Key::Enter, &bindings, &mut draft, field, false, |f| {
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
        app.add_message::<TextEntryAction>();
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
        app.init_resource::<MacroLibrary>();
        app.add_message::<kuluu_render::hud::menu::MenuRowActivated>();
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Macros);
        if matches!(
            kind,
            MenuKind::MacroBookOptions { .. } | MenuKind::MacroBookConfirm { .. }
        ) {
            stack.push(MenuKind::MacroBooks { page: 0 });
        }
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
        assert_eq!(top(&app), (MenuKind::MacroBooks { page: 1 }, 19));
        tap(&mut app, Key::Enter);
        if let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() {
            stack.current_mut().unwrap().cursor = 0;
        }
        tap(&mut app, Key::Enter);
        assert_eq!(top(&app), (MenuKind::MacroEditor { book: 39, set: 0 }, 0));
    }

    fn set_cursor(app: &mut App, cursor: usize) {
        if let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() {
            stack.current_mut().unwrap().cursor = cursor;
        }
    }

    fn library(app: &App) -> &MacroLibrary {
        app.world().resource::<MacroLibrary>()
    }

    /// Book Options Copy closes Options; Paste on another book asks Yes/No
    /// with the cursor on No, and Yes copies the macros and name (r75-r82).
    #[test]
    fn copy_and_paste_copy_a_book_after_yes() {
        let mut app = list_app(MenuKind::MacroBooks { page: 0 });
        let set = MacroLibrary::default_set();
        app.world_mut()
            .resource_mut::<MacroLibrary>()
            .sets
            .insert(0, set.clone());
        tap(&mut app, Key::Enter);
        assert_eq!(top(&app).0, MenuKind::MacroBookOptions { book: 0 });
        set_cursor(&mut app, 2);
        tap(&mut app, Key::Enter);
        assert_eq!(top(&app), (MenuKind::MacroBooks { page: 0 }, 0));
        assert_eq!(
            library(&app).book_clipboard.as_ref().unwrap().name,
            "Book01"
        );

        set_cursor(&mut app, 2);
        tap(&mut app, Key::Enter);
        assert_eq!(top(&app).0, MenuKind::MacroBookOptions { book: 2 });
        set_cursor(&mut app, 3);
        tap(&mut app, Key::Enter);
        assert_eq!(
            top(&app),
            (
                MenuKind::MacroBookConfirm {
                    book: 2,
                    ask: MacroBookAsk::Paste
                },
                1
            )
        );
        assert_eq!(
            MacroBookAsk::Paste.question(),
            "This macro book will be overwritten. Do you still wish to paste?"
        );
        tap(&mut app, Key::ArrowUp);
        tap(&mut app, Key::ArrowDown);
        assert_eq!(top(&app).1, 1, "Up and Down do nothing");
        tap(&mut app, Key::ArrowLeft);
        assert_eq!(top(&app).1, 0);
        tap(&mut app, Key::Enter);
        assert_eq!(top(&app), (MenuKind::MacroBooks { page: 0 }, 2));
        let library = library(&app);
        assert_eq!(library.book_name(2), "Book01");
        assert_eq!(library.sets.get(&20), Some(&set));
        assert!((20..30).all(|index| library.dirty.contains(&index)));
    }

    /// Paste stays dim and inert until a book is copied (r76).
    #[test]
    fn paste_without_a_copy_does_nothing() {
        let mut app = list_app(MenuKind::MacroBookOptions { book: 2 });
        set_cursor(&mut app, 3);
        tap(&mut app, Key::Enter);
        assert_eq!(top(&app), (MenuKind::MacroBookOptions { book: 2 }, 3));
        assert!(library(&app).book_clipboard.is_none());
    }

    /// Change Name opens a text field on the book row and appends typed text;
    /// Enter (r83-r85) and Escape both store it.
    #[test]
    fn change_name_appends_to_the_book_name() {
        for end in [Key::Enter, Key::Escape] {
            let mut app = list_app(MenuKind::MacroBookOptions { book: 2 });
            set_cursor(&mut app, 1);
            tap(&mut app, Key::Enter);
            assert_eq!(top(&app), (MenuKind::MacroBooks { page: 0 }, 0));
            assert_eq!(library(&app).row_label(2), "Book03_");
            for c in "Test".chars() {
                tap(&mut app, Key::Character(c.to_string().into()));
            }
            assert_eq!(library(&app).row_label(2), "Book03Test_");
            tap(&mut app, end);
            assert_eq!(library(&app).row_label(2), "Book03Test");
            assert!(library(&app).book_names_dirty);
            assert_eq!(top(&app), (MenuKind::MacroBooks { page: 0 }, 0));
        }
    }

    /// Delete asks Yes/No with the cursor on No; Yes clears the ten sets and
    /// returns the name to "Book03" (r87-r90).
    #[test]
    fn delete_asks_then_clears_the_book() {
        let mut app = list_app(MenuKind::MacroBookOptions { book: 2 });
        app.world_mut()
            .resource_mut::<MacroLibrary>()
            .rename_book(2, "Melee".into());
        set_cursor(&mut app, 4);
        tap(&mut app, Key::Enter);
        assert_eq!(
            top(&app),
            (
                MenuKind::MacroBookConfirm {
                    book: 2,
                    ask: MacroBookAsk::Delete
                },
                1
            )
        );
        assert_eq!(
            MacroBookAsk::Delete.question(),
            "Do you really wish to delete this macro book?"
        );
        tap(&mut app, Key::ArrowLeft);
        tap(&mut app, Key::Enter);
        assert_eq!(top(&app), (MenuKind::MacroBooks { page: 0 }, 0));
        let library = library(&app);
        assert_eq!(library.book_name(2), "Book03");
        assert!((20..30).all(|index| library
            .sets
            .get(&index)
            .is_some_and(|set| set.iter().all(Macro::is_empty))));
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
        assert_eq!(roots(&mut app), (5, 0), "all five roots spawn hidden");
        enter(&mut app, AppPhase::Launcher);
        assert_eq!(roots(&mut app), (0, 0), "logout despawns the roots");
        enter(&mut app, AppPhase::InGame);
        assert_eq!(roots(&mut app), (5, 0), "relogin spawns them again");

        let mut stack = MenuStack::root();
        stack.push(MenuKind::MacroBooks { page: 0 });
        stack.push(MenuKind::MacroEditor { book: 0, set: 0 });
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(stack);
        app.update();
        assert_eq!(roots(&mut app), (5, 2), "the grid and its Options draw");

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
            (5, 2),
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
        app.init_resource::<MacroEditorMemory>();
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

    fn hold(app: &mut App, key: KeyCode, seconds: f32) {
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(key);
        app.world_mut()
            .resource_mut::<Time<Real>>()
            .update_with_duration(Duration::from_secs_f32(seconds));
        app.update();
    }

    fn whole_set_app(cursor: usize) -> App {
        let mut app = grid_app(cursor);
        app.init_resource::<kuluu_render::hud::menu::DynamicMenu>()
            .add_message::<kuluu_render::hud::menu::MenuRowActivated>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<Time<Real>>()
            .add_systems(
                Update,
                (
                    whole_set_hold_system.before(macro_grid_options_system),
                    macro_list_confirm_system
                        .after(macro_grid_options_system)
                        .before(text_input_system),
                ),
            );
        // The first update of the real clock advances nothing.
        app.world_mut()
            .resource_mut::<Time<Real>>()
            .update_with_duration(Duration::ZERO);
        app
    }

    fn run_option(app: &mut App, option: usize) {
        app.world_mut().resource_mut::<MacroOptionsFocus>().button = Some(option);
        tap(app, Key::Enter);
    }

    /// The Options act on the whole set only past 30 ticks of a held Ctrl or
    /// Alt, and act on the button again as soon as the key is up.
    #[test]
    fn a_long_hold_of_ctrl_or_alt_turns_the_options_to_the_whole_set() {
        let whole = |app: &App| app.world().resource::<MacroOptionsFocus>().whole_set;
        for key in [KeyCode::ControlLeft, KeyCode::AltRight] {
            let mut app = whole_set_app(0);
            hold(&mut app, key, 1.0);
            assert!(!whole(&app));
            hold(&mut app, key, 0.1);
            assert!(whole(&app));
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .release(key);
            app.update();
            assert!(!whole(&app));
        }
    }

    /// Copy asks nothing; Paste and Delete ask with the cursor on No, and only
    /// Yes changes the set. The Enter that opens a question does not answer it.
    #[test]
    fn whole_set_options_copy_then_ask_before_paste_and_delete() {
        let mut app = whole_set_app(3);
        let grid = |set| MenuKind::MacroEditor { book: 0, set };
        let ask = |set, ask| MenuKind::MacroSetConfirm { book: 0, set, ask };
        hold(&mut app, KeyCode::ControlLeft, 1.1);
        run_option(&mut app, OPTION_PASTE);
        assert_eq!(top_kind(&app), grid(0), "nothing is copied yet");
        run_option(&mut app, OPTION_COPY);
        assert_eq!(top_kind(&app), grid(0));
        assert_eq!(
            library(&app).set_clipboard.as_ref().unwrap()[0].name,
            "Find"
        );

        if let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() {
            stack.current_mut().unwrap().kind = grid(1);
        }
        run_option(&mut app, OPTION_PASTE);
        assert_eq!(top(&app), (ask(1, MacroBookAsk::Paste), 1));
        tap(&mut app, Key::Enter);
        assert_eq!(top(&app), (grid(1), 3));
        assert!(!library(&app).sets.contains_key(&1), "No keeps the set");
        run_option(&mut app, OPTION_PASTE);
        tap(&mut app, Key::ArrowLeft);
        tap(&mut app, Key::Enter);
        assert_eq!(library(&app).sets[&1], library(&app).sets[&0]);
        assert_eq!(library(&app).dirty, vec![1]);

        run_option(&mut app, OPTION_DELETE);
        assert_eq!(top(&app), (ask(1, MacroBookAsk::Delete), 1));
        tap(&mut app, Key::ArrowLeft);
        tap(&mut app, Key::Enter);
        assert_eq!(top_kind(&app), grid(1));
        assert!(library(&app).sets[&1].iter().all(Macro::is_empty));
        assert_eq!(library(&app).sets[&0][0].name, "Find");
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
    fn option_keys_wrap_run_and_cancel() {
        let bindings = Bindings::default();
        let (mut row, mut last) = (Some(0), 0);
        option_key(&Key::ArrowUp, &bindings, &mut row, &mut last);
        assert_eq!(row, Some(OPTION_DELETE));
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

    fn in_game_app() -> App {
        use super::super::ChatInputPlugin;
        use crate::view_native::AppPhase;
        let (cmd_tx, _cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(8);
        let mut app = super::super::cs_input_lock_tests::gate_app(cmd_tx);
        app.insert_resource(InputMode::World)
            .add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<AppPhase>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_plugins((ChatInputPlugin, MacroPlugins));
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::InGame);
        app.update();
        app
    }

    fn printed(app: &App) -> Vec<String> {
        let scene = app.world().resource::<SceneState>();
        scene.local_toasts.iter().map(|l| l.text.clone()).collect()
    }

    fn send(app: &mut App, key_code: KeyCode, logical_key: Key) {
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
    }

    /// Enter on the held palette runs the button under its cursor.
    #[test]
    fn enter_on_the_held_palette_runs_the_cursor_button() {
        let mut app = in_game_app();
        let mut set = vec![Macro::default(); MACROS_PER_SET];
        set[1].lines[0] = "/echo second".to_string();
        app.world_mut()
            .resource_mut::<MacroLibrary>()
            .sets
            .insert(0, set);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::ControlLeft);

        send(&mut app, KeyCode::ArrowRight, Key::ArrowRight);
        send(&mut app, KeyCode::Enter, Key::Enter);
        app.update();

        assert_eq!(printed(&app), ["second"]);
    }

    /// docs/pad-combat-reference-20261228.json, `palette_in_combat`.
    #[test]
    fn the_palette_opens_over_the_combat_list_and_not_over_the_main_menu() {
        use kuluu_render::hud::menu_navigation::{MenuPageId, MenuRoute};
        let list = MenuStack::direct(MenuKind::Provided {
            route: MenuRoute::WorldCommands,
            page: MenuPageId::ROOT,
        });
        for (mode, shown) in [
            (InputMode::Menu(list), Some(MacroRow::Ctrl)),
            (InputMode::Menu(MenuStack::root()), None),
        ] {
            let mut app = in_game_app();
            app.insert_resource(mode);
            app.world_mut().resource_mut::<MacroBarState>().latched = Some(MacroRow::Ctrl);
            app.update();
            assert_eq!(app.world().resource::<MacroBarState>().row, shown);
        }
    }

    #[test]
    fn a_line_after_one_that_opens_a_window_runs_over_it() {
        let mut app = in_game_app();
        app.world_mut()
            .resource_mut::<MacroRun>()
            .start(&["/echo a", "/map", "/echo b"].map(str::to_string));
        app.update();

        assert_eq!(printed(&app), ["a", "b"]);
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::Menu(_)
        ));
    }

    #[test]
    fn a_macro_does_not_run_over_a_sub_target_cursor_on_a_menu() {
        use kuluu_render::input_mode::{SubTargetAction, SubTargetState};
        let menu = InputMode::Menu(MenuStack::root());
        assert!(macro_runs_over(&menu));
        let cursor = SubTargetState::open(SubTargetAction::TypedAttack, 0, menu);
        assert!(!macro_runs_over(&InputMode::SubTarget(cursor)));
    }

    #[test]
    fn a_key_repeat_does_not_restart_a_held_macro() {
        let mut app = in_game_app();
        let mut set = vec![Macro::default(); MACROS_PER_SET];
        set[0].lines[0] = "/echo once".to_string();
        app.world_mut()
            .resource_mut::<MacroLibrary>()
            .sets
            .insert(0, set);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::ControlLeft);

        for (key_code, logical_key) in [
            (KeyCode::Enter, Key::Enter),
            (KeyCode::Digit1, Key::Character("1".into())),
        ] {
            app.world_mut()
                .resource_mut::<Messages<KeyboardInput>>()
                .write(KeyboardInput {
                    key_code,
                    logical_key,
                    state: ButtonState::Pressed,
                    text: None,
                    repeat: true,
                    window: Entity::PLACEHOLDER,
                });
            app.update();
        }
        app.update();

        assert!(printed(&app).is_empty(), "{:?}", printed(&app));
    }

    #[test]
    fn a_macro_runs_on_while_an_event_dialogue_is_open() {
        let mut app = in_game_app();
        app.insert_resource(kuluu_render::cutscene::CutsceneMode::active_locked());
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog =
            Some(kuluu_snapshot::DialogState {
                npc_id: 17,
                prompt: Some("Choose".into()),
                choices: vec!["Yes".into(), "No".into()],
                ..Default::default()
            });
        app.update();
        app.insert_resource(InputMode::Dialog(kuluu_render::input_mode::DialogCursor {
            cursor: 1,
            ..Default::default()
        }));
        app.world_mut()
            .resource_mut::<MacroRun>()
            .start(&lines(&["/echo a1", "/echo a2", "/wait 0", "/echo a3"]));
        let on_second_row = |app: &App| {
            matches!(
                app.world().resource::<InputMode>(),
                InputMode::Dialog(cursor) if cursor.cursor == 1
            )
        };
        app.update();

        assert_eq!(printed(&app), ["a1", "a2"]);
        assert!(on_second_row(&app));

        app.update();

        assert_eq!(printed(&app), ["a1", "a2", "a3"]);
        assert!(on_second_row(&app));
    }

    /// Enter on Prev or Next saves the draft and opens the neighbour; the
    /// ends of the twenty buttons do not wrap.
    #[test]
    fn enter_on_prev_and_next_steps_the_edit_window() {
        use kuluu_render::input_mode::MenuStack;
        let (cmd_tx, _cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let mut app = super::super::cs_input_lock_tests::gate_app(cmd_tx);
        app.insert_resource(WorldKeyClaims::default());
        app.init_resource::<MacroLibrary>();
        app.init_resource::<MacroOptionsFocus>();
        app.init_resource::<MacroClipboard>();
        let mut draft = MacroEditDraft {
            target: Some((0, 0, 0)),
            ..Default::default()
        };
        draft.draft.name = "KT".to_string();
        app.insert_resource(draft);
        let mut stack = MenuStack::root();
        stack.push(MenuKind::MacroEditor { book: 0, set: 0 });
        stack.push(MenuKind::MacroEdit {
            book: 0,
            set: 0,
            slot: 0,
        });
        stack.current_mut().unwrap().cursor = FIELD_PREV;
        app.insert_resource(InputMode::Menu(stack));
        app.add_message::<TextEntryAction>();
        app.add_systems(Update, macro_edit_input_system.before(text_input_system));
        let window = |app: &App| match app.world().resource::<InputMode>() {
            InputMode::Menu(stack) => {
                let top = stack.current().unwrap();
                (top.kind, stack.levels[stack.levels.len() - 2].cursor)
            }
            _ => panic!("the window stays open"),
        };
        let slot = |slot| MenuKind::MacroEdit {
            book: 0,
            set: 0,
            slot,
        };

        tap(&mut app, Key::Enter);
        assert_eq!(window(&app), (slot(0), 0), "Prev stops at Ctrl1");

        move_to_field(
            &mut app.world_mut().resource_mut::<InputMode>(),
            kuluu_render::hud::macro_editor::FIELD_NEXT,
        );
        tap(&mut app, Key::Enter);
        assert_eq!(window(&app), (slot(1), 1));
        assert_eq!(
            app.world().resource::<MacroLibrary>().sets[&0][0].name,
            "KT"
        );
    }

    #[test]
    fn a_trigger_pull_steps_the_edit_window_once() {
        assert_eq!(pulled_button([false; 2], [true, false]), Some(FIELD_PREV));
        assert_eq!(pulled_button([false; 2], [false, true]), Some(FIELD_NEXT));
        assert_eq!(pulled_button([true, false], [true, false]), None, "held");
        assert_eq!(pulled_button([true, false], [false; 2]), None, "released");
    }

    /// The edit window reopens on the field the cursor was last on.
    #[test]
    fn the_edit_window_reopens_on_its_last_field() {
        let mut app = grid_app(0);
        app.world_mut().resource_mut::<MacroEditorMemory>().field =
            kuluu_render::hud::macro_editor::FIELD_NEXT;
        tap(&mut app, Key::Enter);

        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            panic!("the window opens");
        };
        assert_eq!(
            stack.current().unwrap().cursor,
            kuluu_render::hud::macro_editor::FIELD_NEXT
        );
    }
}
