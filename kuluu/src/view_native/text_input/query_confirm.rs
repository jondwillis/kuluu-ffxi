//! The event selection window that answers itself.
//!
//! A script turns this on to end a timed menu, and the window then confirms
//! the row under its cursor
//! (docs/event-timer-observations-implement-3417-20261223.json).

use kuluu_render::EventLog;
use kuluu_snapshot::{DialogState, QueryConfirm, ViewerEvent};

use super::*;

pub(super) struct QueryConfirmPlugin;

impl Plugin for QueryConfirmPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            confirm_query
                .run_if(resource_exists::<EventLog>)
                .run_if(in_state(crate::view_native::AppPhase::InGame))
                .after(dialog_mode_sync_system)
                .before(super::dialog::dialog_input_system),
        );
    }
}

#[derive(Default)]
struct SelfConfirm {
    mode: QueryConfirm,
    /// The selection window on screen, and whether it answered itself.
    window: Option<(u64, bool)>,
}

impl SelfConfirm {
    /// Track the window on screen. A close ends [`QueryConfirm::Once`].
    fn show(&mut self, window: Option<u64>) {
        let before = self.window.map(|(id, _)| id);
        if before == window {
            return;
        }
        if before.is_some() && self.mode == QueryConfirm::Once {
            self.mode = QueryConfirm::Off;
        }
        self.window = window.map(|id| (id, false));
    }

    fn apply(&mut self, event: &ViewerEvent) {
        match event {
            ViewerEvent::EventQueryConfirmSet(mode) => self.mode = *mode,
            ViewerEvent::CutsceneEnded | ViewerEvent::ZoneChanged { .. } => {
                self.mode = QueryConfirm::Off;
            }
            _ => {}
        }
    }

    /// Whether the window answers now. Each window answers one time.
    fn take_answer(&mut self) -> bool {
        match &mut self.window {
            Some((_, answered)) if self.mode != QueryConfirm::Off => {
                !std::mem::replace(answered, true)
            }
            _ => false,
        }
    }
}

fn is_selection(dialog: &DialogState) -> bool {
    !dialog.text_entry && !dialog.choices.is_empty()
}

fn confirm_query(
    events: Res<EventLog>,
    mode: Res<InputMode>,
    cmd_tx: Res<CommandTx>,
    mut scene_state: ResMut<SceneState>,
    mut read: Local<u64>,
    mut state: Local<SelfConfirm>,
) {
    let dialog = scene_state.snapshot.dialog.as_ref();
    let selection = dialog.filter(|dialog| is_selection(dialog));
    let authored = selection.and_then(|dialog| dialog.default_choice);
    // The close comes first: a script can arm the next window as it closes one.
    state.show(selection.map(frame_id));

    let total = events.pushed_total;
    let first = total - events.recent.len() as u64;
    let seen = ((*read).max(first) - first) as usize;
    *read = total;
    for event in events.recent.iter().skip(seen) {
        state.apply(event);
    }

    if state.take_answer() {
        let row = mode.dialog_cursor().map(|cursor| cursor.cursor);
        let choice = row.or(authored).unwrap_or_default();
        confirm_dialog_choice(choice, &mut scene_state, &cmd_tx.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SET: fn(QueryConfirm) -> ViewerEvent = ViewerEvent::EventQueryConfirmSet;

    #[test]
    fn an_open_window_answers_once_when_the_script_turns_it_on() {
        let mut state = SelfConfirm::default();
        state.show(Some(1));
        assert!(!state.take_answer());
        state.apply(&SET(QueryConfirm::Once));
        assert!(state.take_answer());
        assert!(
            !state.take_answer(),
            "the answered window is still on screen"
        );
        state.show(None);
        state.show(Some(2));
        assert!(!state.take_answer(), "the close turned it off");
    }

    #[test]
    fn a_mode_set_before_the_window_opens_answers_it() {
        let mut state = SelfConfirm::default();
        state.apply(&SET(QueryConfirm::Once));
        state.show(Some(1));
        assert!(state.take_answer());
    }

    #[test]
    fn the_held_mode_answers_each_window_until_the_event_ends() {
        let mut state = SelfConfirm::default();
        state.apply(&SET(QueryConfirm::Held));
        for window in [1, 2] {
            state.show(Some(window));
            assert!(state.take_answer());
        }
        state.apply(&ViewerEvent::CutsceneEnded);
        state.show(Some(3));
        assert!(!state.take_answer());
    }

    #[test]
    fn the_answer_is_the_row_under_the_cursor() {
        let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(8);
        let mut app = cs_input_lock_tests::gate_app(cmd_tx);
        app.init_resource::<EventLog>()
            .insert_resource(InputMode::Dialog(DialogCursor {
                cursor: 1,
                ..Default::default()
            }))
            .add_systems(Update, confirm_query);
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = Some(DialogState {
            choices: vec!["Now!".into(), "Wait.".into()],
            ..Default::default()
        });
        app.update();
        assert!(cmd_rx.try_recv().is_err());
        let mut log = app.world_mut().resource_mut::<EventLog>();
        log.recent.push_back(SET(QueryConfirm::Once));
        log.pushed_total += 1;
        app.update();
        app.update();
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(AgentCommand::EndEventChoice { choice: 1, .. })
        ));
        assert!(cmd_rx.try_recv().is_err());
    }
}
