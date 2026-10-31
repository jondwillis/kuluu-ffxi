use super::*;

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use kuluu_render::hud::macro_bar::{MacroBarState, MacroLibrary, MacroRow};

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
