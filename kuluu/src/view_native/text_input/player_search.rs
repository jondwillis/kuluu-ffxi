//! Player search: Search > Area, `/search` and `/sea all`.
//!
//! The Search shell reports a confirmed Area row; this owner opens the area
//! list, submits one typed query per request and opens the results window
//! when the session publishes the answer for that query's revision. The log
//! line prints with the answer, never before
//! (docs/slash-command-november-followup-observations.json `player_search`).
//!
//! Only Current Area acts in the area list. Current Region and All Areas are
//! drawn but inert until their menu requests are observed; `/sea all` is the
//! observed route to a World search. A zone change, a disconnect or leaving
//! the game drops the pending query and closes the window.

use super::*;

use kuluu_render::hud::player_search::{self as view, SearchArea, SearchResultsFocus};
use kuluu_snapshot::{PlayerSearchScope, PlayerSearchState};

use crate::view_native::command_feedback::{CommandFeedbackEmitted, CommandFeedbackSet};
use crate::view_native::command_surface::{CommandFeedback, MessageResource};

/// One player search request, from the area list or a command.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerSearchSubmit {
    pub scope: PlayerSearchScope,
    pub origin: SearchOrigin,
    /// Job and level conditions of `/sea <job> <levels>`. The area list
    /// sends none.
    pub filter: SearchFilter,
}

/// The job and level conditions of one Current Area search.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SearchFilter {
    /// A job id from 1 (WAR) through 22 (RUN).
    pub job: Option<u8>,
    /// The level range as typed, minimum first.
    pub levels: Option<(u8, u8)>,
}

/// Where the results window opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchOrigin {
    /// Over the Search rows, which stay drawn. Escape returns to them.
    Menu,
    /// On its own from the world. Escape returns to the world.
    Command,
}

/// A Search row the shell confirmed. The shell sends nothing itself; an
/// owner of the row acts on it.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct SearchRowConfirmed {
    pub label: String,
}

/// The query this client waits for. Each submit takes a new revision, so a
/// late answer to an earlier query is never shown.
#[derive(Resource, Debug, Default)]
pub struct PlayerSearchQueries {
    last_revision: u64,
    pending: Option<PendingSearch>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PendingSearch {
    revision: u64,
    scope: PlayerSearchScope,
    origin: SearchOrigin,
    /// The zone the query was sent from. Leaving it drops the query.
    zone: Option<u16>,
}

/// Owns Search > Area, the area list, the results window and the player
/// search requests. Without it the Area row stays inert and the search
/// commands have no effect.
pub struct PlayerSearchUiPlugin;

impl Plugin for PlayerSearchUiPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::{input::handle_input_system, AppPhase};
        app.init_resource::<PlayerSearchQueries>()
            .add_message::<PlayerSearchSubmit>()
            .add_message::<SearchRowConfirmed>()
            .add_message::<CommandFeedbackEmitted>()
            .add_systems(
                Update,
                (
                    // After the shell, so the key that confirms Area or
                    // closes the list is used once.
                    player_search_input_system
                        .after(handle_input_system)
                        .after(super::search_menu::search_menu_input_system)
                        .before(super::text_input_system)
                        .before(super::mouse_nav_dispatch_system),
                    (submit_player_search, reconcile_player_search)
                        .chain()
                        .after(super::text_input_system)
                        .after(super::mouse_nav_dispatch_system)
                        .before(CommandFeedbackSet),
                )
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(OnExit(AppPhase::InGame), reset_player_search);
    }
}

fn reset_player_search(mut queries: ResMut<PlayerSearchQueries>) {
    queries.pending = None;
}

fn player_search_input_system(
    mut events: KeyEventStreams,
    mut confirmed: MessageReader<SearchRowConfirmed>,
    bindings: Res<Bindings>,
    scene: Res<SceneState>,
    mut mode: ResMut<InputMode>,
    mut submits: MessageWriter<PlayerSearchSubmit>,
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
    let opened_area = confirmed.read().any(|row| row.label == "Area");
    let rows = view::row_count(&scene.snapshot.player_search);
    let mut close_to_world = false;
    if let InputMode::Menu(stack) = &mut *mode {
        for key in keys {
            match search_key(&key, &bindings, stack, rows) {
                KeyOutcome::Unused => {}
                KeyOutcome::Used => claims.claim(&key),
                KeyOutcome::Submit(scope) => {
                    claims.claim(&key);
                    submits.write(PlayerSearchSubmit {
                        scope,
                        origin: SearchOrigin::Menu,
                        filter: SearchFilter::default(),
                    });
                }
                KeyOutcome::CloseToWorld => {
                    claims.claim(&key);
                    close_to_world = true;
                }
            }
        }
        // The key that confirmed Area opens the list; it does not act in it.
        if opened_area && stack.current().is_some_and(|l| l.kind == MenuKind::Search) {
            stack.search_area = Some(0);
        }
    }
    if close_to_world {
        *mode = InputMode::World;
    }
}

#[derive(Debug, PartialEq, Eq)]
enum KeyOutcome {
    Unused,
    Used,
    Submit(PlayerSearchScope),
    CloseToWorld,
}

/// One key while the area list or the results window is open. `rows` is the
/// number of player rows the window draws. Escape's targets follow the menu
/// stack: the list and a window opened from the list return to the Search
/// rows, a window opened by a command returns to the world. The reference's
/// Escape here is unobserved.
fn search_key(key: &Key, bindings: &Bindings, stack: &mut MenuStack, rows: usize) -> KeyOutcome {
    if !stack.current().is_some_and(|l| l.kind == MenuKind::Search) {
        return KeyOutcome::Unused;
    }
    if let Some(cursor) = stack.search_area.as_mut() {
        if bindings.matches_logical(Action::NavCancel, key) {
            stack.search_area = None;
        } else if bindings.matches_logical(Action::NavDown, key) {
            *cursor = (*cursor + 1).min(SearchArea::ROWS.len() - 1);
        } else if bindings.matches_logical(Action::NavUp, key) {
            *cursor = cursor.saturating_sub(1);
        } else if bindings.matches_logical(Action::NavConfirm, key)
            && SearchArea::at(*cursor) == Some(SearchArea::CurrentArea)
        {
            stack.search_area = None;
            return KeyOutcome::Submit(PlayerSearchScope::CurrentArea);
        }
        return KeyOutcome::Used;
    }
    if let Some(focus) = stack.search_results.as_mut() {
        if bindings.matches_logical(Action::NavCancel, key) {
            if focus.direct {
                return KeyOutcome::CloseToWorld;
            }
            stack.search_results = None;
        } else if bindings.matches_logical(Action::NavDown, key) {
            focus.cursor = (focus.cursor + 1).min(rows);
        } else if bindings.matches_logical(Action::NavUp, key) {
            focus.cursor = focus.cursor.saturating_sub(1);
        }
        // Enter on the title or a row opens unobserved pages, so it stays inert.
        return KeyOutcome::Used;
    }
    KeyOutcome::Unused
}

fn submit_player_search(
    mut submits: MessageReader<PlayerSearchSubmit>,
    mut queries: ResMut<PlayerSearchQueries>,
    scene: Res<SceneState>,
    cmd_tx: Option<Res<CommandTx>>,
) {
    for submit in submits.read() {
        let revision = queries.last_revision + 1;
        let command = AgentCommand::PlayerSearch {
            revision,
            scope: submit.scope,
            job: submit.filter.job,
            levels: submit.filter.levels,
        };
        if !cmd_tx
            .as_ref()
            .is_some_and(|tx| tx.0.try_send(command).is_ok())
        {
            tracing::warn!(?submit, "player search: the session took no command");
            continue;
        }
        queries.last_revision = revision;
        queries.pending = Some(PendingSearch {
            revision,
            scope: submit.scope,
            origin: submit.origin,
            zone: scene.snapshot.zone_id,
        });
    }
}

/// The format entry of the result line for `scope`.
fn result_line(scope: PlayerSearchScope, total: u16) -> CommandFeedback {
    use ffxi_dat::xistring::format_text;
    let index = match scope {
        PlayerSearchScope::CurrentArea => format_text::SEARCH_RESULT_AREA,
        PlayerSearchScope::World => format_text::SEARCH_RESULT_WORLD,
    };
    CommandFeedback::numbered_message(MessageResource::Formats, index as u16, u32::from(total))
}

/// What one frame of reconciliation does.
#[derive(Debug, PartialEq, Eq)]
enum Reconciled {
    Wait,
    /// Print the line and open the window as the query's origin asks.
    Answered {
        scope: PlayerSearchScope,
        total: u16,
        origin: SearchOrigin,
    },
    /// Drop the query without output.
    Dropped,
}

fn reconcile(pending: PendingSearch, snapshot: &kuluu_snapshot::SceneSnapshot) -> Reconciled {
    if snapshot.zone_id != pending.zone {
        return Reconciled::Dropped;
    }
    let answer = &snapshot.player_search;
    if answer.revision != pending.revision || answer.scope != pending.scope {
        return Reconciled::Wait;
    }
    match answer.state {
        PlayerSearchState::Rows => Reconciled::Answered {
            scope: answer.scope,
            total: answer.total,
            origin: pending.origin,
        },
        PlayerSearchState::Unavailable => Reconciled::Dropped,
        PlayerSearchState::Idle | PlayerSearchState::Pending => Reconciled::Wait,
    }
}

fn reconcile_player_search(
    mut queries: ResMut<PlayerSearchQueries>,
    scene: Res<SceneState>,
    mut mode: ResMut<InputMode>,
    mut feedback: MessageWriter<CommandFeedbackEmitted>,
) {
    if let Some(pending) = queries.pending {
        match reconcile(pending, &scene.snapshot) {
            Reconciled::Wait => {}
            Reconciled::Dropped => {
                tracing::info!(revision = pending.revision, "player search dropped");
                queries.pending = None;
            }
            Reconciled::Answered {
                scope,
                total,
                origin,
            } => {
                queries.pending = None;
                feedback.write(CommandFeedbackEmitted(result_line(scope, total)));
                open_results(&mut mode, origin);
            }
        }
    }
    // A window whose answer is gone, after a zone change or a newer query,
    // closes as Escape would.
    if scene.snapshot.player_search.state != PlayerSearchState::Rows {
        close_results(&mut mode);
    }
}

/// Opens the window where the query came from, unless the player has since
/// moved to another menu.
fn open_results(mode: &mut InputMode, origin: SearchOrigin) {
    match (origin, &mut *mode) {
        (SearchOrigin::Menu, InputMode::Menu(stack))
            if stack.current().is_some_and(|l| l.kind == MenuKind::Search)
                && stack.search_area.is_none() =>
        {
            stack.search_results = Some(SearchResultsFocus::default());
        }
        (SearchOrigin::Command, InputMode::World) => {
            let mut stack = MenuStack::direct(MenuKind::Search);
            stack.search_results = Some(SearchResultsFocus {
                cursor: 0,
                direct: true,
            });
            *mode = InputMode::Menu(stack);
        }
        _ => {}
    }
}

fn close_results(mode: &mut InputMode) {
    let InputMode::Menu(stack) = &mut *mode else {
        return;
    };
    match stack.search_results {
        Some(focus) if focus.direct => *mode = InputMode::World,
        Some(_) => stack.search_results = None,
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_snapshot::{PlayerSearchView, SceneSnapshot};

    fn search_stack() -> MenuStack {
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Search);
        stack
    }

    #[test]
    fn current_area_submits_and_the_other_rows_stay_inert() {
        let bindings = Bindings::default();
        let mut stack = search_stack();
        stack.search_area = Some(0);
        let down = Key::ArrowDown;
        let confirm = Key::Enter;
        assert_eq!(
            search_key(&down, &bindings, &mut stack, 0),
            KeyOutcome::Used
        );
        assert_eq!(
            search_key(&confirm, &bindings, &mut stack, 0),
            KeyOutcome::Used
        );
        assert_eq!(stack.search_area, Some(1), "Current Region stays open");
        search_key(&Key::ArrowUp, &bindings, &mut stack, 0);
        assert_eq!(
            search_key(&confirm, &bindings, &mut stack, 0),
            KeyOutcome::Submit(PlayerSearchScope::CurrentArea)
        );
        assert_eq!(stack.search_area, None);
    }

    #[test]
    fn escape_returns_where_the_window_came_from() {
        let bindings = Bindings::default();
        let cancel = Key::Escape;
        let mut menu = search_stack();
        menu.search_results = Some(SearchResultsFocus::default());
        assert_eq!(
            search_key(&cancel, &bindings, &mut menu, 2),
            KeyOutcome::Used
        );
        assert_eq!(menu.search_results, None);
        assert_eq!(menu.current().unwrap().kind, MenuKind::Search);

        let mut direct = MenuStack::direct(MenuKind::Search);
        direct.search_results = Some(SearchResultsFocus {
            cursor: 0,
            direct: true,
        });
        assert_eq!(
            search_key(&cancel, &bindings, &mut direct, 2),
            KeyOutcome::CloseToWorld
        );
    }

    #[test]
    fn the_results_cursor_runs_from_the_title_over_the_rows() {
        let bindings = Bindings::default();
        let mut stack = search_stack();
        stack.search_results = Some(SearchResultsFocus::default());
        for _ in 0..4 {
            search_key(&Key::ArrowDown, &bindings, &mut stack, 2);
        }
        assert_eq!(stack.search_results.unwrap().cursor, 2);
        assert_eq!(
            search_key(&Key::Enter, &bindings, &mut stack, 2),
            KeyOutcome::Used
        );
        assert!(stack.search_results.is_some(), "Enter stays inert");
    }

    fn pending(scope: PlayerSearchScope) -> PendingSearch {
        PendingSearch {
            revision: 3,
            scope,
            origin: SearchOrigin::Command,
            zone: Some(107),
        }
    }

    fn snapshot(state: PlayerSearchState, revision: u64) -> SceneSnapshot {
        SceneSnapshot {
            zone_id: Some(107),
            player_search: PlayerSearchView {
                state,
                revision,
                total: 2,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    #[test]
    fn only_the_pending_revision_answers() {
        let query = pending(PlayerSearchScope::CurrentArea);
        assert_eq!(
            reconcile(query, &snapshot(PlayerSearchState::Rows, 2)),
            Reconciled::Wait,
            "an earlier query's rows"
        );
        assert_eq!(
            reconcile(query, &snapshot(PlayerSearchState::Pending, 3)),
            Reconciled::Wait
        );
        assert_eq!(
            reconcile(query, &snapshot(PlayerSearchState::Rows, 3)),
            Reconciled::Answered {
                scope: PlayerSearchScope::CurrentArea,
                total: 2,
                origin: SearchOrigin::Command,
            }
        );
        assert_eq!(
            reconcile(query, &snapshot(PlayerSearchState::Unavailable, 3)),
            Reconciled::Dropped
        );
        let mut moved = snapshot(PlayerSearchState::Rows, 3);
        moved.zone_id = Some(230);
        assert_eq!(reconcile(query, &moved), Reconciled::Dropped);
    }

    #[test]
    fn the_result_line_reads_the_entry_for_its_scope() {
        use ffxi_dat::xistring::format_text;
        let line = |scope| match result_line(scope, 2) {
            CommandFeedback::GameMessage {
                resource,
                index,
                number,
                ..
            } => (resource, index as usize, number),
            other => panic!("{other:?}"),
        };
        assert_eq!(
            line(PlayerSearchScope::CurrentArea),
            (
                MessageResource::Formats,
                format_text::SEARCH_RESULT_AREA,
                Some(2)
            )
        );
        assert_eq!(
            line(PlayerSearchScope::World),
            (
                MessageResource::Formats,
                format_text::SEARCH_RESULT_WORLD,
                Some(2)
            )
        );
    }

    #[test]
    fn a_command_answer_opens_from_the_world_only() {
        let mut mode = InputMode::World;
        open_results(&mut mode, SearchOrigin::Command);
        let InputMode::Menu(stack) = &mode else {
            panic!("menu expected");
        };
        assert!(view::hides_search_rows(stack));
        close_results(&mut mode);
        assert!(matches!(mode, InputMode::World));

        let mut busy = InputMode::Menu(MenuStack::root());
        open_results(&mut busy, SearchOrigin::Command);
        let InputMode::Menu(stack) = &busy else {
            panic!("menu expected");
        };
        assert_eq!(stack.search_results, None);

        let mut menu = InputMode::Menu(search_stack());
        open_results(&mut menu, SearchOrigin::Menu);
        let InputMode::Menu(stack) = &menu else {
            panic!("menu expected");
        };
        assert_eq!(stack.search_results, Some(SearchResultsFocus::default()));
    }
}
