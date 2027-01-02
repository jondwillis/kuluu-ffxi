//! Player search: Search > Area, `/search` and `/sea all`.
//!
//! The Search shell reports a confirmed Area row; this owner opens the area
//! list, submits one typed query per request and opens the results window
//! when the session publishes the answer for that query's revision. The log
//! line prints with the answer, never before
//! (docs/slash-command-november-followup-observations.json `player_search`).
//!
//! Every row of the area list acts. Current Area, and a zone row of a region's
//! zone list, send an area query; Current Region sends the zones of the
//! player's region in one query; All Areas sends the bare world query that
//! `/sea all` differs from by its end tag. A region row opens its zone list.
//! A pointer press on a row acts as Enter on it. The window key swaps the
//! region rows for the zones of every region and back.
//! A zone change, a disconnect or leaving the game drops the pending query
//! and closes the window.

use super::search_link::SearchLink;
use super::*;

use ffxi_dat::search_regions::SearchAreas;
use ffxi_proto::search::{SearchConditionSet, SearchCriterion, SearchReach};
use kuluu_render::audio::{SfxEvent, SystemSfxTable};
use kuluu_render::audio_state::MenuCue;
use kuluu_render::hud::menu_navigation::MenuRoute;
use kuluu_render::hud::player_search::{
    self as view, AreaListView, AreaRow, AreaRowPressed, ListFocus, MuteRemoval, MuteRemoveGate,
    SearchArea, SearchAreaTable, SearchResultsFocus, ZoneListFocus,
};
use kuluu_render::hud::row_options::{
    self, BoxKey, OptionsAbout, RowAction, RowOption, RowOptions,
};
use kuluu_snapshot::{PlayerSearchScope, PlayerSearchState};

use crate::view_native::command_feedback::{CommandFeedbackEmitted, CommandFeedbackSet};
use crate::view_native::command_surface::{notice_message, CommandFeedback, MessageResource};

/// One player search request, from the area list or a command.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct PlayerSearchSubmit {
    pub scope: PlayerSearchScope,
    pub origin: SearchOrigin,
    /// Job and level conditions of `/sea <job> <levels>`. The area list
    /// sends none.
    pub filter: SearchFilter,
    /// The zone a Current Area search asks for when it is not the player's
    /// own: a zone row of a region's zone list.
    pub zone: Option<u16>,
    /// A player name condition of a World search: the Link menu's Search row.
    pub name: Option<String>,
    pub list: SearchList,
}

/// Which list the request fills.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum SearchList {
    /// A player search.
    #[default]
    Query,
    /// The View Request list, which `/recruitlist` also opens: the characters
    /// whose requests are held.
    Requests(RequestRows),
    /// The Mute List: a query for the muted characters.
    Mute,
    /// Party > Find Member: the characters of the region who are seeking
    /// parties.
    Seekers,
    /// The players of the current area who match a Search row's criterion.
    Criterion(SearchCriterion),
    /// A refine choice: the last query's conditions with the choice's own.
    Refined(Box<SearchConditionSet>),
}

/// The conditions `submit` asks for, which a later refine choice adds to
/// (docs/search-refine-request-bytes-reference-implement-084c-w484-20261225.json).
/// `zones` are a region query's, `own_zone` the player's and `held` the names a
/// View Request query sends. `None` without the zone a current-area query needs.
pub(super) fn conditions_of(
    submit: &PlayerSearchSubmit,
    zones: &[u16],
    own_zone: Option<u16>,
    held: impl FnOnce(RequestRows) -> Vec<String>,
) -> Option<SearchConditionSet> {
    if let SearchList::Refined(set) = &submit.list {
        return Some((**set).clone());
    }
    let mut set = SearchConditionSet {
        reach: match submit.scope {
            PlayerSearchScope::CurrentArea => SearchReach::Zone(submit.zone.or(own_zone)?),
            PlayerSearchScope::Region => SearchReach::Zones(zones.to_vec()),
            PlayerSearchScope::World | PlayerSearchScope::AllAreas => SearchReach::Everywhere,
        },
        ..Default::default()
    };
    match &submit.list {
        SearchList::Query => {
            // Only a typed world search ends a query that names no zone.
            set.end_tag = submit.scope == PlayerSearchScope::World && submit.name.is_none();
            set.name = submit.name.clone().or_else(|| submit.filter.name.clone());
            set.job = submit.filter.job;
            set.levels = submit.filter.levels;
        }
        SearchList::Criterion(criterion) => set.add(*criterion),
        SearchList::Mute => {
            set.reach = SearchReach::Everywhere;
            set.ask_muted();
        }
        SearchList::Seekers => {
            set.reach = SearchReach::Zones(zones.to_vec());
            set.ask_seekers();
        }
        SearchList::Requests(rows) => {
            set.reach = SearchReach::Everywhere;
            set.held_requests = Some(held(*rows));
        }
        SearchList::Refined(_) => {}
    }
    Some(set)
}

/// The submit that asks for `set`.
fn refined_submit(set: SearchConditionSet, origin: SearchOrigin) -> PlayerSearchSubmit {
    PlayerSearchSubmit {
        scope: match set.reach {
            SearchReach::Zone(_) => PlayerSearchScope::CurrentArea,
            SearchReach::Zones(_) => PlayerSearchScope::Region,
            SearchReach::Everywhere => PlayerSearchScope::World,
        },
        origin,
        filter: SearchFilter::default(),
        zone: None,
        name: None,
        list: SearchList::Refined(Box::new(set)),
    }
}

/// What a refine choice from a criteria window, a pick list or a send-at-once
/// row sends: `kept` with the choice's condition added, a second value of one
/// condition replacing the first.
pub(super) fn refined(kept: &SearchConditionSet, choice: PlayerSearchSubmit) -> PlayerSearchSubmit {
    let mut set = kept.clone();
    match &choice.list {
        SearchList::Query => {
            if let Some(name) = &choice.name {
                set.name = Some(name.clone());
            }
            if let Some(job) = choice.filter.job {
                set.job = Some(job);
            }
            if let Some(levels) = choice.filter.levels {
                set.set_levels(levels);
            }
        }
        SearchList::Criterion(criterion) => set.add(*criterion),
        _ => return choice,
    }
    refined_submit(set, choice.origin)
}

/// What a refine choice from the area list sends: the new area with the other
/// conditions kept.
fn refined_area(
    kept: &SearchConditionSet,
    reach: SearchReach,
    origin: SearchOrigin,
) -> PlayerSearchSubmit {
    let set = SearchConditionSet {
        reach,
        end_tag: false,
        ..kept.clone()
    };
    refined_submit(set, origin)
}

/// Which held requests a [`SearchList::Requests`] query asks for. A removal
/// the session has not applied yet is left out here.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RequestRows {
    #[default]
    All,
    Without(u32),
}

/// A Delete the player answered Yes to on the Mute List. The owner of the
/// removal sends it.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct MuteRemovalRequest {
    pub name: String,
}

/// The job, level and name words of one Current Area or World search.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchFilter {
    /// A job id from 1 (WAR) through 22 (RUN).
    pub job: Option<u8>,
    /// The level range as typed, minimum first.
    pub levels: Option<(u8, u8)>,
    /// A player name or the start of one, as typed.
    pub name: Option<String>,
}

/// Where the results window opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchOrigin {
    /// Over the Search rows, which stay drawn. Escape returns to them.
    Menu,
    /// On its own from the world. Escape returns to the world.
    Command,
    /// Over the Party rows, from View Request. Escape returns to them.
    PartyMenu,
    /// In place of the Unity Lists page. Escape returns to the Unity menu.
    UnityLists,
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
    /// Kept while the query is out or its window is open.
    conditions: Option<SearchConditionSet>,
}

impl PlayerSearchQueries {
    pub(super) fn conditions(&self) -> Option<&SearchConditionSet> {
        self.conditions.as_ref()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PendingSearch {
    revision: u64,
    scope: PlayerSearchScope,
    origin: SearchOrigin,
    /// The zone the query was sent from. Leaving it drops the query.
    zone: Option<u16>,
    /// The result line's format entry. A menu Name query asks by name but
    /// prints the area wording the reference shows.
    line_scope: PlayerSearchScope,
    mute_list: bool,
    requests: bool,
    seekers: bool,
    /// The results window was opened for this query. One the player closes
    /// while it waits stays closed; whether the reference reopens it is
    /// unobserved.
    opened: bool,
}

impl PendingSearch {
    fn window(&self) -> SearchResultsFocus {
        SearchResultsFocus {
            mute_list: self.mute_list,
            requests: self.requests,
            seekers: self.seekers,
            ..Default::default()
        }
    }
}

/// Owns Search > Area, the area list, the results window and the player
/// search requests. Without it the Area row stays inert and the search
/// commands have no effect.
pub struct PlayerSearchUiPlugin;

impl Plugin for PlayerSearchUiPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::{input::handle_input_system, AppPhase};
        app.init_resource::<PlayerSearchQueries>()
            .init_resource::<SearchLink>()
            .add_message::<SfxEvent>()
            .add_message::<PlayerSearchSubmit>()
            .add_message::<SearchRowConfirmed>()
            .add_message::<MuteRemovalRequest>()
            .add_message::<AreaRowPressed>()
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

fn reset_player_search(mut queries: ResMut<PlayerSearchQueries>, mut link: ResMut<SearchLink>) {
    link.search = false;
    queries.pending = None;
    queries.conditions = None;
}

pub(super) fn player_search_input_system(
    mut events: KeyEventStreams,
    mut confirmed: MessageReader<SearchRowConfirmed>,
    bindings: Res<Bindings>,
    scene: Res<SceneState>,
    table: Option<Res<SearchAreaTable>>,
    mut mode: ResMut<InputMode>,
    mut submits: MessageWriter<PlayerSearchSubmit>,
    mut claims: ResMut<WorldKeyClaims>,
    gate: Option<Res<MuteRemoveGate>>,
    mut removals: MessageWriter<MuteRemovalRequest>,
    queries: Option<Res<PlayerSearchQueries>>,
    mut pressed: MessageReader<AreaRowPressed>,
    mut area_view: Option<ResMut<AreaListView>>,
    mut cues: super::window_cues::LevelCues,
) {
    let may_remove = gate.is_some_and(|gate| gate.0);
    let table = table.as_deref().and_then(|table| table.0.as_ref());
    let pad_synth: Vec<KeyboardInput> = events.pad.read().map(|e| e.0.clone()).collect();
    let keys: Vec<Key> = events
        .keyboard
        .read()
        .chain(pad_synth.iter())
        .filter(|ev| ev.state == ButtonState::Pressed)
        .map(|ev| ev.logical_key.clone())
        .collect();
    let inputs: Vec<ListInput> = keys
        .into_iter()
        .map(ListInput::Key)
        .chain(pressed.read().map(|row| ListInput::Row(row.index)))
        .collect();
    let opened_area = confirmed.read().any(|row| row.label == "Area");
    let answered_rows = view::row_count(&scene.snapshot.player_search);
    let mut close_to_world = false;
    if let InputMode::Menu(stack) = &mut *mode {
        for input in inputs {
            let key = match &input {
                ListInput::Key(key) if claims.contains(key) => continue,
                ListInput::Key(key) => Some(key),
                ListInput::Row(_) => None,
            };
            let mut claim = || {
                if let Some(key) = key {
                    claims.claim(key);
                }
            };
            // A waiting window holds no rows, whatever the last answer left.
            let waiting = stack
                .search_results
                .is_some_and(|focus| focus.awaiting.is_some());
            let shown = area_view.as_deref().copied().unwrap_or_default();
            let outcome = match &input {
                ListInput::Key(key) => search_key(
                    key,
                    &bindings,
                    stack,
                    if waiting { 0 } else { answered_rows },
                    table,
                    &scene.snapshot,
                    shown,
                    may_remove,
                ),
                ListInput::Row(index) => {
                    press_area_row(stack, *index, table, &scene.snapshot, shown)
                }
            };
            match outcome {
                KeyOutcome::Unused => {}
                KeyOutcome::Used => claim(),
                KeyOutcome::Switched => {
                    claim();
                    if let Some(area_view) = area_view.as_deref_mut() {
                        *area_view = shown.other();
                    }
                    cues.report([MenuCue::Switch]);
                }
                KeyOutcome::Submit(scope, zone) => {
                    claim();
                    let choice = PlayerSearchSubmit {
                        scope,
                        origin: menu_origin(stack),
                        filter: SearchFilter::default(),
                        zone,
                        name: None,
                        list: SearchList::Query,
                    };
                    // An area list open over the results came from the refine
                    // menu; one over the Search rows starts a new query.
                    let kept = queries.as_deref().and_then(PlayerSearchQueries::conditions);
                    let reach = match scope {
                        PlayerSearchScope::CurrentArea => {
                            zone.or(scene.snapshot.zone_id).map(SearchReach::Zone)
                        }
                        PlayerSearchScope::Region => {
                            own_region(table, &scene.snapshot).map(SearchReach::Zones)
                        }
                        PlayerSearchScope::World | PlayerSearchScope::AllAreas => {
                            Some(SearchReach::Everywhere)
                        }
                    };
                    submits.write(match (stack.search_results, kept, reach) {
                        (Some(_), Some(kept), Some(reach)) => {
                            refined_area(kept, reach, choice.origin)
                        }
                        _ => choice,
                    });
                }
                KeyOutcome::RemoveMute(row) => {
                    claim();
                    if let Some(row) = scene.snapshot.player_search.rows.get(row) {
                        removals.write(MuteRemovalRequest {
                            name: row.name.clone(),
                        });
                    }
                    close_to_world = true;
                }
                KeyOutcome::Act(action, row) => {
                    claim();
                    if let Some(row) = scene.snapshot.player_search.rows.get(row) {
                        stack.row_action = Some(Box::new((action, row.name.clone())));
                    } else if action == RowAction::ClearHistory {
                        stack.row_action = Some(Box::new((action, String::new())));
                    }
                }
                KeyOutcome::CloseToWorld => {
                    claim();
                    close_to_world = true;
                }
            }
        }
        // The key that confirmed Area opens the list; it does not act in it.
        if opened_area && stack.current().is_some_and(|l| l.kind == MenuKind::Search) {
            stack.search_area = Some(ListFocus::default());
        }
    }
    if close_to_world {
        *mode = InputMode::World;
    }
}

/// Where a search sent from a menu window answers: the Party level the
/// window stands on, or the Search level.
pub(super) fn menu_origin(stack: &MenuStack) -> SearchOrigin {
    if stack
        .current()
        .is_some_and(|level| matches!(level.kind, MenuKind::Party(_)))
    {
        SearchOrigin::PartyMenu
    } else {
        SearchOrigin::Menu
    }
}

/// A key, or a pointer press on a row of the area or zone list.
enum ListInput {
    Key(Key),
    Row(usize),
}

/// Enter on the row at `index` of the open zone list, else of the area list.
fn press_area_row(
    stack: &mut MenuStack,
    index: usize,
    table: Option<&SearchAreas>,
    snapshot: &kuluu_snapshot::SceneSnapshot,
    shown: AreaListView,
) -> KeyOutcome {
    if let (Some(zones), Some(table)) = (stack.search_zones, table) {
        let Some(zone) = view::zone_rows(table, zones.region, snapshot)
            .get(index)
            .copied()
        else {
            return KeyOutcome::Used;
        };
        stack.search_zones = None;
        stack.search_area = None;
        return KeyOutcome::Submit(PlayerSearchScope::CurrentArea, Some(zone));
    }
    let Some(focus) = stack.search_area else {
        return KeyOutcome::Unused;
    };
    // Escape from a zone list returns to the region row that opened it.
    stack.search_area = Some(ListFocus {
        cursor: index,
        ..focus
    });
    let row = view::area_rows(table, snapshot, shown).get(index).copied();
    confirm_area_row(stack, row, table, snapshot)
}

#[derive(Debug, PartialEq, Eq)]
enum KeyOutcome {
    Unused,
    Used,
    /// The area list changed to its other view.
    Switched,
    /// Send a search, for the zone row's zone when there is one.
    Submit(PlayerSearchScope, Option<u16>),
    /// Remove the player of this row and close the Mute List.
    RemoveMute(usize),
    /// A picked Options row, for the player of this row.
    Act(RowAction, usize),
    CloseToWorld,
}

/// One key while the area list, a zone list or the results window is open.
/// `rows` is the number of player rows the window draws. Escape's targets
/// follow the menu stack: a zone list returns to the area list, the area list
/// and a window opened from it return to the Search rows, and a window opened
/// by a command returns to the world. The reference's Escape from the results
/// window is unobserved.
fn search_key(
    key: &Key,
    bindings: &Bindings,
    stack: &mut MenuStack,
    rows: usize,
    table: Option<&SearchAreas>,
    snapshot: &kuluu_snapshot::SceneSnapshot,
    shown: AreaListView,
    may_remove: bool,
) -> KeyOutcome {
    if !view::holds_results_level(stack) {
        return KeyOutcome::Unused;
    }
    if stack.search_criteria.is_some()
        || stack.search_refine.is_some()
        || stack.search_pick.is_some()
    {
        return KeyOutcome::Unused;
    }
    if stack.search_area.is_some() && bindings.matches_logical(Action::SelectActiveWindow, key) {
        stack.search_zones = None;
        stack.search_area = Some(ListFocus::default());
        return KeyOutcome::Switched;
    }
    if let (Some(zones), Some(table)) = (stack.search_zones, table) {
        let listed = view::zone_rows(table, zones.region, snapshot);
        if bindings.matches_logical(Action::NavCancel, key) {
            stack.search_zones = None;
            // The reference draws the area list again with the region row
            // on its first line.
            let region_rows = view::area_rows(Some(table), snapshot, shown).len();
            stack.search_area = stack.search_area.map(|focus| ListFocus {
                top: focus
                    .cursor
                    .min(region_rows.saturating_sub(view::AREA_VISIBLE_ROWS)),
                ..focus
            });
        } else if bindings.matches_logical(Action::NavDown, key) {
            stack.search_zones = Some(step_zones(zones, true, listed.len()));
        } else if bindings.matches_logical(Action::NavUp, key) {
            stack.search_zones = Some(step_zones(zones, false, listed.len()));
        } else if bindings.matches_logical(Action::NavConfirm, key) {
            if let Some(zone) = listed.get(zones.list.cursor) {
                stack.search_zones = None;
                stack.search_area = None;
                return KeyOutcome::Submit(PlayerSearchScope::CurrentArea, Some(*zone));
            }
        }
        return KeyOutcome::Used;
    }
    // Without the tables a zone list cannot draw; drop it.
    stack.search_zones = None;
    if let Some(focus) = stack.search_area {
        let rows = view::area_rows(table, snapshot, shown);
        if bindings.matches_logical(Action::NavCancel, key) {
            stack.search_area = None;
        } else if bindings.matches_logical(Action::NavDown, key) {
            stack.search_area = Some(focus.step(true, rows.len()));
        } else if bindings.matches_logical(Action::NavUp, key) {
            stack.search_area = Some(focus.step(false, rows.len()));
        } else if bindings.matches_logical(Action::NavConfirm, key) {
            return confirm_area_row(stack, rows.get(focus.cursor).copied(), table, snapshot);
        }
        return KeyOutcome::Used;
    }
    if let Some(focus) = stack.search_results {
        if let Some(removal) = focus.removal {
            return removal_key(key, bindings, stack, focus, removal, may_remove);
        }
        if let Some(option) = focus.row_option {
            return row_option_key(key, bindings, stack, focus, option);
        }
        if bindings.matches_logical(Action::NavCancel, key) {
            if focus.direct {
                if stack.levels.len() > 1 {
                    stack.pop();
                    return KeyOutcome::Used;
                }
                return KeyOutcome::CloseToWorld;
            }
            stack.search_results = None;
            return KeyOutcome::Used;
        }
        if let Some(focus) = stack.search_results.as_mut() {
            if bindings.matches_logical(Action::NavDown, key) {
                focus.cursor = (focus.cursor + 1).min(rows);
            } else if bindings.matches_logical(Action::NavUp, key) {
                focus.cursor = focus.cursor.saturating_sub(1);
            } else if bindings.matches_logical(Action::NavConfirm, key)
                && focus.mute_list
                && focus.cursor > 0
            {
                focus.removal = Some(MuteRemoval::Options);
            } else if bindings.matches_logical(Action::NavConfirm, key) && focus.cursor > 0 {
                let row = snapshot.player_search.rows.get(focus.cursor - 1);
                focus.row_option = row.map(|row| {
                    RowOption::Rows(RowOptions {
                        about: if focus.requests {
                            OptionsAbout::Requester
                        } else {
                            row_options::about_player(snapshot, &row.name)
                        },
                        cursor: 0,
                    })
                });
            }
        }
        return KeyOutcome::Used;
    }
    KeyOutcome::Unused
}

/// One key while a player row's Options box or the Clear History question is
/// up. Escape goes back one step, and a picked row returns to the list.
fn row_option_key(
    key: &Key,
    bindings: &Bindings,
    stack: &mut MenuStack,
    mut focus: SearchResultsFocus,
    option: RowOption,
) -> KeyOutcome {
    let row = focus.cursor.saturating_sub(1);
    let back = RowOption::Rows(RowOptions {
        about: OptionsAbout::Requester,
        cursor: 1,
    });
    let mut chosen = None;
    focus.row_option = match option {
        RowOption::Rows(options) => match row_options::box_key(options, key, bindings) {
            BoxKey::Open(options) => Some(RowOption::Rows(options)),
            BoxKey::Closed => None,
            BoxKey::Picked(RowAction::ClearHistory) => Some(RowOption::ClearHistory { yes: false }),
            BoxKey::Picked(action) => {
                chosen = Some(action);
                None
            }
        },
        RowOption::ClearHistory { .. } if bindings.matches_logical(Action::NavCancel, key) => {
            Some(back)
        }
        RowOption::ClearHistory { yes } if bindings.matches_logical(Action::NavConfirm, key) => {
            if yes {
                chosen = Some(RowAction::ClearHistory);
                None
            } else {
                Some(back)
            }
        }
        RowOption::ClearHistory { yes } => Some(RowOption::ClearHistory {
            yes: ConfirmShape::SideBySide.yes_after_key(yes, bindings, key),
        }),
    };
    stack.search_results = Some(focus);
    match chosen {
        Some(action) => KeyOutcome::Act(action, row),
        None => KeyOutcome::Used,
    }
}

/// One key while the Mute List's Delete option or its question is up.
/// Escape goes back one step. A dimmed Delete ignores Enter.
fn removal_key(
    key: &Key,
    bindings: &Bindings,
    stack: &mut MenuStack,
    mut focus: SearchResultsFocus,
    removal: MuteRemoval,
    may_remove: bool,
) -> KeyOutcome {
    let confirm = bindings.matches_logical(Action::NavConfirm, key);
    let cancel = bindings.matches_logical(Action::NavCancel, key);
    match removal {
        MuteRemoval::Options if cancel => focus.removal = None,
        MuteRemoval::Options if confirm && may_remove => {
            focus.removal = Some(MuteRemoval::Confirm { yes: false });
        }
        MuteRemoval::Confirm { .. } if cancel => focus.removal = Some(MuteRemoval::Options),
        MuteRemoval::Confirm { yes: true } if confirm => {
            return KeyOutcome::RemoveMute(focus.cursor.saturating_sub(1));
        }
        MuteRemoval::Confirm { yes: false } if confirm => {
            focus.removal = Some(MuteRemoval::Options);
        }
        MuteRemoval::Confirm { yes } => {
            focus.removal = Some(MuteRemoval::Confirm {
                yes: ConfirmShape::SideBySide.yes_after_key(yes, bindings, key),
            });
        }
        _ => {}
    }
    stack.search_results = Some(focus);
    KeyOutcome::Used
}

fn step_zones(zones: ZoneListFocus, down: bool, len: usize) -> ZoneListFocus {
    ZoneListFocus {
        list: zones.list.step(down, len),
        ..zones
    }
}

/// Enter on an area row. A region row opens its zone list; the scope rows
/// send. Current Region has no query without the tables, so it stays inert then.
fn confirm_area_row(
    stack: &mut MenuStack,
    row: Option<AreaRow>,
    table: Option<&SearchAreas>,
    snapshot: &kuluu_snapshot::SceneSnapshot,
) -> KeyOutcome {
    match row {
        Some(AreaRow::Scope(SearchArea::CurrentArea)) => {
            stack.search_area = None;
            KeyOutcome::Submit(PlayerSearchScope::CurrentArea, None)
        }
        Some(AreaRow::Scope(SearchArea::AllAreas)) => {
            stack.search_area = None;
            KeyOutcome::Submit(PlayerSearchScope::AllAreas, None)
        }
        Some(AreaRow::Scope(SearchArea::CurrentRegion)) => {
            if own_region(table, snapshot).is_some() {
                stack.search_area = None;
                KeyOutcome::Submit(PlayerSearchScope::Region, None)
            } else {
                KeyOutcome::Used
            }
        }
        Some(AreaRow::Region { region, .. }) => {
            stack.search_zones = Some(ZoneListFocus {
                region,
                list: ListFocus::default(),
            });
            KeyOutcome::Used
        }
        Some(AreaRow::Zone(zone)) => {
            stack.search_area = None;
            KeyOutcome::Submit(PlayerSearchScope::CurrentArea, Some(zone))
        }
        None => KeyOutcome::Used,
    }
}

/// The region holding the player's zone, with the zones its query sends.
fn own_region(
    table: Option<&SearchAreas>,
    snapshot: &kuluu_snapshot::SceneSnapshot,
) -> Option<Vec<u16>> {
    let table = table?;
    let region = table.region_of(snapshot.zone_id?)?;
    Some(table.query_zones(region))
}

pub(super) fn submit_player_search(
    mut submits: MessageReader<PlayerSearchSubmit>,
    mut queries: ResMut<PlayerSearchQueries>,
    scene: Res<SceneState>,
    table: Option<Res<SearchAreaTable>>,
    cmd_tx: Option<Res<CommandTx>>,
    mut mode: ResMut<InputMode>,
    mut link: ResMut<SearchLink>,
    sounds: Option<Res<SystemSfxTable>>,
    mut sfx: MessageWriter<SfxEvent>,
) {
    let table = table.as_deref().and_then(|table| table.0.as_ref());
    for submit in submits.read() {
        // A search started while the link is busy is dropped, not queued. A
        // choice made on the result list is refused aloud.
        if link.busy() {
            let from_results = submit.origin != SearchOrigin::Command
                && matches!(&*mode, InputMode::Menu(stack) if stack.search_results.is_some());
            if let Some(se_id) = sounds
                .as_deref()
                .and_then(|table| table.ui_menu_error)
                .filter(|_| from_results)
            {
                sfx.write(SfxEvent::new(se_id));
            }
            tracing::info!(?submit, "player search: the search server link is busy");
            continue;
        }
        let zones = match submit.scope {
            PlayerSearchScope::Region => {
                let Some(zones) = own_region(table, &scene.snapshot) else {
                    tracing::info!("player search: the zone is in no region");
                    continue;
                };
                zones
            }
            _ => submit.zone.into_iter().collect(),
        };
        let revision = queries.last_revision + 1;
        let conditions = conditions_of(submit, &zones, scene.snapshot.zone_id, |rows| {
            request_names(&scene.snapshot, rows)
        });
        let command = search_command(submit, revision, zones, &scene.snapshot);
        if !cmd_tx
            .as_ref()
            .is_some_and(|tx| tx.0.try_send(command).is_ok())
        {
            tracing::warn!(?submit, "player search: the session took no command");
            continue;
        }
        let line_scope = if submit.name.is_some() && submit.origin == SearchOrigin::Menu {
            PlayerSearchScope::CurrentArea
        } else {
            submit.scope
        };
        if submit.origin == SearchOrigin::Menu {
            if let InputMode::Menu(stack) = &mut *mode {
                stack.search_sent = true;
            }
        }
        link.search = true;
        queries.last_revision = revision;
        queries.conditions = conditions;
        queries.pending = Some(PendingSearch {
            revision,
            scope: submit.scope,
            origin: submit.origin,
            zone: scene.snapshot.zone_id,
            line_scope,
            // A refined list is the same kind of window its conditions came from.
            mute_list: queries
                .conditions
                .as_ref()
                .is_some_and(SearchConditionSet::asks_muted),
            requests: queries
                .conditions
                .as_ref()
                .is_some_and(|set| set.held_requests.is_some()),
            seekers: queries
                .conditions
                .as_ref()
                .is_some_and(SearchConditionSet::asks_seekers),
            opened: false,
        });
    }
}

fn search_command(
    submit: &PlayerSearchSubmit,
    revision: u64,
    zones: Vec<u16>,
    snapshot: &kuluu_snapshot::SceneSnapshot,
) -> AgentCommand {
    match &submit.list {
        &SearchList::Requests(rows) => AgentCommand::PartyRequestSearch {
            revision,
            names: request_names(snapshot, rows),
        },
        SearchList::Mute => AgentCommand::MuteListSearch { revision },
        SearchList::Seekers => AgentCommand::PartySeekerSearch { revision, zones },
        SearchList::Refined(set) => AgentCommand::PlayerRefinedSearch {
            revision,
            scope: submit.scope,
            conditions: set.clone(),
        },
        SearchList::Criterion(SearchCriterion::Monstrosity)
            if submit.scope != PlayerSearchScope::CurrentArea || submit.zone.is_some() =>
        {
            AgentCommand::PlayerMonstrositySearch {
                revision,
                scope: submit.scope,
                // A zone row asks about its own zone.
                zones: submit.zone.map_or(zones, |zone| vec![zone]),
            }
        }
        &SearchList::Criterion(criterion) => AgentCommand::PlayerCriterionSearch {
            revision,
            criterion,
        },
        SearchList::Query => AgentCommand::PlayerSearch {
            revision,
            scope: submit.scope,
            job: submit.filter.job,
            levels: submit.filter.levels,
            zones,
            name: submit.name.clone(),
            name_word: submit.filter.name.clone(),
        },
    }
}

fn request_names(snapshot: &kuluu_snapshot::SceneSnapshot, rows: RequestRows) -> Vec<String> {
    snapshot
        .party_requests
        .iter()
        .filter(|request| match rows {
            RequestRows::All => true,
            RequestRows::Without(gone) => request.id != gone,
        })
        .map(|request| request.name.clone())
        .collect()
}

/// The format entry of the result line for `scope`.
fn result_line(scope: PlayerSearchScope, total: u16) -> CommandFeedback {
    use ffxi_dat::xistring::format_text;
    let index = match scope {
        PlayerSearchScope::CurrentArea => format_text::SEARCH_RESULT_AREA,
        PlayerSearchScope::World | PlayerSearchScope::AllAreas => format_text::SEARCH_RESULT_WORLD,
        PlayerSearchScope::Region => format_text::SEARCH_RESULT_REGION,
    };
    CommandFeedback::numbered_message(MessageResource::Formats, index as u16, u32::from(total))
}

/// The line after the result line when the list holds fewer people than the
/// server found.
fn truncated_line(answer: &kuluu_snapshot::PlayerSearchView) -> Option<CommandFeedback> {
    (answer.rows.len() < usize::from(answer.total)).then(|| {
        CommandFeedback::game_message(
            MessageResource::Notices,
            notice_message::SEARCH_LIST_TRUNCATED,
        )
    })
}

/// What one frame of reconciliation does.
#[derive(Debug, PartialEq, Eq)]
enum Reconciled {
    Wait,
    /// Print the line and fill the query's window.
    Answered {
        scope: PlayerSearchScope,
        total: u16,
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
            scope: pending.line_scope,
            total: answer.total,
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
    mut link: ResMut<SearchLink>,
) {
    if let Some(mut pending) = queries.pending {
        match reconcile(pending, &scene.snapshot) {
            // The reference opens the window on the send, before the answer.
            Reconciled::Wait => {
                if !pending.opened {
                    let window = SearchResultsFocus {
                        awaiting: Some(pending.revision),
                        ..pending.window()
                    };
                    if open_results(&mut mode, pending.origin, window) {
                        pending.opened = true;
                        queries.pending = Some(pending);
                    }
                }
            }
            // A refused, failed or timed-out query closes its window below.
            Reconciled::Dropped => {
                tracing::info!(revision = pending.revision, "player search dropped");
                queries.pending = None;
            }
            Reconciled::Answered { scope, total } => {
                queries.pending = None;
                feedback.write(CommandFeedbackEmitted(result_line(scope, total)));
                if let Some(line) = truncated_line(&scene.snapshot.player_search) {
                    feedback.write(CommandFeedbackEmitted(line));
                }
                if pending.opened {
                    fill_results(&mut mode, pending.revision);
                } else {
                    open_results(&mut mode, pending.origin, pending.window());
                }
            }
        }
    }
    link.search = queries.pending.is_some();
    // A window whose answer is gone, after a zone change or a newer query,
    // closes as Escape would. A window that waits for its query stays.
    if queries.pending.is_none() && scene.snapshot.player_search.state != PlayerSearchState::Rows {
        close_results(&mut mode);
    }
    let window_open = matches!(&*mode, InputMode::Menu(stack) if stack.search_results.is_some());
    if queries.pending.is_none() && !window_open && queries.conditions.is_some() {
        queries.conditions = None;
    }
}

/// Ends the wait of the window that was opened for `revision`, if it is still
/// open.
fn fill_results(mode: &mut InputMode, revision: u64) {
    if let InputMode::Menu(stack) = mode {
        if let Some(focus) = stack.search_results.as_mut() {
            if focus.awaiting == Some(revision) {
                focus.awaiting = None;
            }
        }
    }
}

/// Opens the window where the query came from, unless the player has since
/// moved to another menu. An open results window takes the new query where it
/// stands. True when a window took it.
fn open_results(mode: &mut InputMode, origin: SearchOrigin, window: SearchResultsFocus) -> bool {
    if let InputMode::Menu(stack) = &mut *mode {
        if let Some(open) = stack.search_results {
            stack.search_results = Some(SearchResultsFocus {
                direct: open.direct,
                over_party: open.over_party,
                unity: open.unity,
                ..window
            });
            return true;
        }
    }
    match (origin, &mut *mode) {
        (SearchOrigin::Menu, InputMode::Menu(stack))
            if stack.current().is_some_and(|l| l.kind == MenuKind::Search)
                && stack.search_area.is_none()
                && stack.search_pick.is_none() =>
        {
            let direct = stack.search_mentor;
            stack.search_results = Some(SearchResultsFocus { direct, ..window });
        }
        (SearchOrigin::PartyMenu, InputMode::Menu(stack))
            if stack
                .current()
                .is_some_and(|l| matches!(l.kind, MenuKind::Party(_))) =>
        {
            stack.search_results = Some(SearchResultsFocus {
                over_party: true,
                ..window
            });
        }
        (SearchOrigin::UnityLists, InputMode::Menu(stack))
            if stack.current().is_some_and(|level| {
                level.kind
                    == MenuKind::Provided {
                        route: MenuRoute::Unity,
                        page: super::unity::LISTS_PAGE,
                    }
            }) =>
        {
            stack.pop();
            stack.push(MenuKind::Search);
            stack.search_results = Some(SearchResultsFocus {
                direct: true,
                unity: true,
                ..window
            });
        }
        (SearchOrigin::Command, base) if base.at_base() => {
            let mut stack = MenuStack::direct(MenuKind::Search);
            stack.search_results = Some(SearchResultsFocus {
                direct: true,
                ..window
            });
            *base = InputMode::Menu(stack);
        }
        _ => return false,
    }
    true
}

pub(super) fn close_results(mode: &mut InputMode) {
    let InputMode::Menu(stack) = &mut *mode else {
        return;
    };
    match stack.search_results {
        Some(focus) if focus.direct && stack.levels.len() > 1 => {
            stack.pop();
        }
        Some(focus) if focus.direct => *mode = InputMode::World,
        Some(_) => stack.search_results = None,
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_snapshot::PlayerSearchView;

    fn search_stack() -> MenuStack {
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Search);
        stack
    }

    use kuluu_snapshot::SceneSnapshot;

    /// Two regions over zones 230 to 233 and 106 to 107, the rest one zone
    /// each; the player stands in 107 and has visited 230, 232 and 107.
    fn areas() -> (SearchAreas, SceneSnapshot) {
        let rows: Vec<Vec<u16>> = (0..ffxi_dat::search_regions::REGION_COUNT)
            .map(|row| match row {
                0 => vec![230, 231, 232, 233],
                7 => vec![106, 107],
                _ => vec![300 + row as u16],
            })
            .collect();
        let table = SearchAreas::from_rows(rows, |zone| {
            Some(ffxi_dat::search_regions::ZoneLabel {
                name: format!("Zone {zone}"),
                short: format!("Z{zone}"),
            })
        });
        let mut bits = vec![0u8; 38];
        for zone in [230u16, 232, 107] {
            bits[usize::from(zone) / 8] |= 1 << (zone % 8);
        }
        let snapshot = SceneSnapshot {
            zone_id: Some(107),
            zones_visited: bits,
            ..Default::default()
        };
        (table, snapshot)
    }

    fn press(
        key: Key,
        stack: &mut MenuStack,
        table: &SearchAreas,
        snapshot: &SceneSnapshot,
    ) -> KeyOutcome {
        press_in(AreaListView::Regions, key, stack, table, snapshot)
    }

    fn press_in(
        shown: AreaListView,
        key: Key,
        stack: &mut MenuStack,
        table: &SearchAreas,
        snapshot: &SceneSnapshot,
    ) -> KeyOutcome {
        search_key(
            &key,
            &Bindings::default(),
            stack,
            0,
            Some(table),
            snapshot,
            shown,
            false,
        )
    }

    #[test]
    fn a_menu_search_marks_the_search_session_as_sent() {
        let sent_after = |origin| {
            let (tx, _rx) = tokio::sync::mpsc::channel(4);
            let mut app = App::new();
            app.add_message::<PlayerSearchSubmit>()
                .init_resource::<PlayerSearchQueries>()
                .init_resource::<SceneState>()
                .init_resource::<SearchLink>()
                .add_message::<SfxEvent>()
                .insert_resource(CommandTx(tx))
                .insert_resource(InputMode::Menu(search_stack()))
                .add_systems(Update, submit_player_search);
            app.world_mut().write_message(PlayerSearchSubmit {
                scope: PlayerSearchScope::AllAreas,
                origin,
                filter: SearchFilter::default(),
                zone: None,
                name: None,
                list: SearchList::Criterion(SearchCriterion::Monstrosity),
            });
            app.update();
            let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
                panic!("menu mode");
            };
            stack.search_sent
        };
        assert!(sent_after(SearchOrigin::Menu));
        assert!(!sent_after(SearchOrigin::Command));
    }

    #[test]
    fn a_monstrosity_region_or_all_areas_pick_asks_beyond_the_zone() {
        let command = |scope, zones: Vec<u16>| {
            let submit = PlayerSearchSubmit {
                scope,
                origin: SearchOrigin::Menu,
                filter: SearchFilter::default(),
                zone: None,
                name: None,
                list: SearchList::Criterion(SearchCriterion::Monstrosity),
            };
            search_command(&submit, 1, zones, &SceneSnapshot::default())
        };
        for (scope, zones) in [
            (PlayerSearchScope::Region, vec![233, 232, 231, 230]),
            (PlayerSearchScope::AllAreas, Vec::new()),
        ] {
            assert!(matches!(
                command(scope, zones.clone()),
                AgentCommand::PlayerMonstrositySearch { scope: s, zones: z, .. }
                    if s == scope && z == zones
            ));
        }
        assert!(matches!(
            command(PlayerSearchScope::CurrentArea, Vec::new()),
            AgentCommand::PlayerCriterionSearch {
                criterion: SearchCriterion::Monstrosity,
                ..
            }
        ));
    }

    #[test]
    fn the_scope_rows_send_their_queries() {
        let (table, snapshot) = areas();
        let mut stack = search_stack();
        stack.search_area = Some(ListFocus::default());
        assert_eq!(
            press(Key::ArrowDown, &mut stack, &table, &snapshot),
            KeyOutcome::Used
        );
        assert_eq!(
            press(Key::Enter, &mut stack, &table, &snapshot),
            KeyOutcome::Submit(PlayerSearchScope::Region, None),
            "Current Region"
        );
        assert_eq!(stack.search_area, None);

        stack.search_area = Some(ListFocus { cursor: 2, top: 0 });
        assert_eq!(
            press(Key::Enter, &mut stack, &table, &snapshot),
            KeyOutcome::Submit(PlayerSearchScope::AllAreas, None)
        );
        stack.search_area = Some(ListFocus::default());
        assert_eq!(
            press(Key::Enter, &mut stack, &table, &snapshot),
            KeyOutcome::Submit(PlayerSearchScope::CurrentArea, None)
        );
        assert_eq!(stack.search_area, None);
    }

    #[test]
    fn a_region_row_opens_its_zone_list_and_a_zone_row_sends_that_zone() {
        let (table, snapshot) = areas();
        let mut stack = search_stack();
        // Rows: three scopes, San d'Oria (230, 232 visited), Gustaberg row 7.
        stack.search_area = Some(ListFocus { cursor: 3, top: 0 });
        assert_eq!(
            press(Key::Enter, &mut stack, &table, &snapshot),
            KeyOutcome::Used
        );
        assert_eq!(
            stack.search_zones,
            Some(ZoneListFocus {
                region: 0,
                list: ListFocus::default()
            })
        );
        assert!(stack.search_area.is_some(), "the area list stays behind");
        press(Key::ArrowDown, &mut stack, &table, &snapshot);
        press(Key::ArrowDown, &mut stack, &table, &snapshot);
        assert_eq!(stack.search_zones.unwrap().list.cursor, 1, "stops on 232");
        assert_eq!(
            press(Key::Enter, &mut stack, &table, &snapshot),
            KeyOutcome::Submit(PlayerSearchScope::CurrentArea, Some(232))
        );
        assert_eq!((stack.search_zones, stack.search_area), (None, None));
    }

    #[test]
    fn a_zone_row_of_the_flat_area_list_sends_that_zone() {
        let (table, snapshot) = areas();
        let mut stack = search_stack();
        stack.search_area = Some(ListFocus { cursor: 3, top: 0 });
        let flat = AreaListView::Zones;
        press_in(flat, Key::ArrowDown, &mut stack, &table, &snapshot);
        press_in(flat, Key::ArrowDown, &mut stack, &table, &snapshot);
        press_in(flat, Key::ArrowDown, &mut stack, &table, &snapshot);
        assert_eq!(
            stack.search_area.unwrap().cursor,
            5,
            "stops on the last zone"
        );
        assert_eq!(
            press_in(flat, Key::Enter, &mut stack, &table, &snapshot),
            KeyOutcome::Submit(PlayerSearchScope::CurrentArea, Some(107))
        );
        assert_eq!((stack.search_zones, stack.search_area), (None, None));
    }

    #[test]
    fn the_window_key_swaps_the_area_rows_and_goes_to_the_first() {
        let (table, snapshot) = areas();
        let mut stack = search_stack();
        stack.search_area = Some(ListFocus { cursor: 3, top: 0 });
        stack.search_zones = Some(ZoneListFocus {
            region: 0,
            list: ListFocus { cursor: 1, top: 0 },
        });
        let mut app = area_app(table, snapshot, stack);
        for shown in [AreaListView::Zones, AreaListView::Regions] {
            app.world_mut().write_message(KeyboardInput {
                key_code: KeyCode::KeyF,
                logical_key: Key::Character("f".into()),
                state: ButtonState::Pressed,
                text: None,
                repeat: false,
                window: Entity::PLACEHOLDER,
            });
            app.update();
            assert_eq!(*app.world().resource::<AreaListView>(), shown);
            let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
                panic!("menu");
            };
            assert_eq!(stack.search_zones, None);
            assert_eq!(stack.search_area, Some(ListFocus::default()));
            let cues: Vec<MenuCue> = app
                .world_mut()
                .resource_mut::<Messages<MenuCue>>()
                .drain()
                .collect();
            assert_eq!(cues, [MenuCue::Switch]);
            app.insert_resource(WorldKeyClaims::default());
        }
    }

    #[test]
    fn the_window_key_is_free_over_the_search_rows() {
        let (table, snapshot) = areas();
        let bindings = Bindings::from_pairs([(
            Action::SelectActiveWindow,
            kuluu_render::KeyBind::new(KeyCode::KeyF),
        )]);
        let outcome = search_key(
            &Key::Character("f".into()),
            &bindings,
            &mut search_stack(),
            0,
            Some(&table),
            &snapshot,
            AreaListView::Regions,
            false,
        );
        assert_eq!(outcome, KeyOutcome::Unused);
    }

    fn area_app(table: SearchAreas, snapshot: SceneSnapshot, stack: MenuStack) -> App {
        let mut app = App::new();
        app.add_message::<KeyboardInput>()
            .add_message::<crate::view_native::gamepad_input::PadKeyEvent>()
            .add_message::<SearchRowConfirmed>()
            .add_message::<PlayerSearchSubmit>()
            .add_message::<MuteRemovalRequest>()
            .add_message::<AreaRowPressed>()
            .add_message::<MenuCue>()
            .init_resource::<AreaListView>()
            .insert_resource(Bindings::from_pairs([(
                Action::SelectActiveWindow,
                kuluu_render::KeyBind::new(KeyCode::KeyF),
            )]))
            .init_resource::<WorldKeyClaims>()
            .insert_resource(SceneState {
                snapshot,
                ..Default::default()
            })
            .insert_resource(SearchAreaTable(Some(table)))
            .insert_resource(InputMode::Menu(stack))
            .add_systems(Update, player_search_input_system);
        app
    }

    #[test]
    fn a_press_on_a_region_row_and_then_a_zone_row_sends_that_zone() {
        let (table, snapshot) = areas();
        let mut stack = search_stack();
        stack.search_area = Some(ListFocus::default());
        let mut app = area_app(table, snapshot, stack);
        app.world_mut().write_message(AreaRowPressed { index: 3 });
        app.update();
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            panic!("menu");
        };
        assert_eq!(stack.search_area.map(|focus| focus.cursor), Some(3));
        assert_eq!(stack.search_zones.map(|zones| zones.region), Some(0));
        app.world_mut().write_message(AreaRowPressed { index: 1 });
        app.update();
        let sent: Vec<(PlayerSearchScope, Option<u16>)> = app
            .world_mut()
            .resource_mut::<Messages<PlayerSearchSubmit>>()
            .drain()
            .map(|submit| (submit.scope, submit.zone))
            .collect();
        assert_eq!(sent, [(PlayerSearchScope::CurrentArea, Some(232))]);
    }

    #[test]
    fn escape_leaves_a_zone_list_before_the_area_list() {
        let (table, snapshot) = areas();
        let mut stack = search_stack();
        stack.search_area = Some(ListFocus { cursor: 3, top: 0 });
        press(Key::Enter, &mut stack, &table, &snapshot);
        press(Key::Escape, &mut stack, &table, &snapshot);
        assert_eq!(stack.search_zones, None);
        assert_eq!(
            stack.search_area,
            Some(ListFocus { cursor: 3, top: 0 }),
            "five rows only: the region row cannot reach the first line"
        );
        press(Key::Escape, &mut stack, &table, &snapshot);
        assert_eq!(stack.search_area, None);
        assert_eq!(stack.current().unwrap().kind, MenuKind::Search);
    }

    #[test]
    fn leaving_a_zone_list_puts_the_region_row_on_the_first_line() {
        let (table, mut snapshot) = areas();
        for zone in [301u16, 302, 303] {
            snapshot.zones_visited[usize::from(zone) / 8] |= 1 << (zone % 8);
        }
        // Rows: three scopes, then regions 0, 1, 2, 3 and 9 (eight rows).
        let mut stack = search_stack();
        stack.search_area = Some(ListFocus { cursor: 6, top: 2 });
        press(Key::Enter, &mut stack, &table, &snapshot);
        press(Key::Escape, &mut stack, &table, &snapshot);
        assert_eq!(
            stack.search_area,
            Some(ListFocus { cursor: 6, top: 3 }),
            "the top stops where the last row still fills the list"
        );
    }

    #[test]
    fn the_second_row_is_all_areas_when_no_region_holds_the_zone() {
        let (table, mut snapshot) = areas();
        snapshot.zone_id = Some(5);
        let mut stack = search_stack();
        stack.search_area = Some(ListFocus { cursor: 1, top: 0 });
        assert_eq!(
            press(Key::Enter, &mut stack, &table, &snapshot),
            KeyOutcome::Submit(PlayerSearchScope::AllAreas, None)
        );
        assert_eq!(own_region(Some(&table), &snapshot), None);
        snapshot.zone_id = Some(107);
        assert_eq!(own_region(Some(&table), &snapshot), Some(vec![107, 106]));
    }

    #[test]
    fn escape_returns_where_the_window_came_from() {
        let bindings = Bindings::default();
        let cancel = Key::Escape;
        let mut menu = search_stack();
        menu.search_results = Some(SearchResultsFocus::default());
        assert_eq!(
            search_key(
                &cancel,
                &bindings,
                &mut menu,
                2,
                None,
                &SceneSnapshot::default(),
                AreaListView::Regions,
                false,
            ),
            KeyOutcome::Used
        );
        assert_eq!(menu.search_results, None);
        assert_eq!(menu.current().unwrap().kind, MenuKind::Search);

        let mut direct = MenuStack::direct(MenuKind::Search);
        direct.search_results = Some(SearchResultsFocus {
            cursor: 0,
            direct: true,
            ..Default::default()
        });
        assert_eq!(
            search_key(
                &cancel,
                &bindings,
                &mut direct,
                2,
                None,
                &SceneSnapshot::default(),
                AreaListView::Regions,
                false,
            ),
            KeyOutcome::CloseToWorld
        );

        let mut mentor = search_stack();
        mentor.search_mentor = true;
        mentor.search_results = Some(SearchResultsFocus {
            cursor: 0,
            direct: true,
            ..Default::default()
        });
        assert_eq!(
            search_key(
                &cancel,
                &bindings,
                &mut mentor,
                2,
                None,
                &SceneSnapshot::default(),
                AreaListView::Regions,
                false,
            ),
            KeyOutcome::Used
        );
        assert_eq!(mentor.current().unwrap().kind, MenuKind::Root);
        assert_eq!(mentor.search_results, None);
        assert!(!mentor.search_mentor);
    }

    #[test]
    fn the_results_cursor_runs_from_the_title_over_the_rows() {
        let bindings = Bindings::default();
        let mut stack = search_stack();
        stack.search_results = Some(SearchResultsFocus::default());
        for _ in 0..4 {
            search_key(
                &Key::ArrowDown,
                &bindings,
                &mut stack,
                2,
                None,
                &SceneSnapshot::default(),
                AreaListView::Regions,
                false,
            );
        }
        assert_eq!(stack.search_results.unwrap().cursor, 2);
        assert_eq!(
            search_key(
                &Key::Enter,
                &bindings,
                &mut stack,
                2,
                None,
                &SceneSnapshot::default(),
                AreaListView::Regions,
                false,
            ),
            KeyOutcome::Used
        );
        assert!(stack.search_results.is_some(), "Enter stays inert");
    }

    fn mute_list_stack() -> MenuStack {
        let mut stack = MenuStack::direct(MenuKind::Search);
        stack.search_results = Some(SearchResultsFocus {
            direct: true,
            mute_list: true,
            requests: false,
            ..Default::default()
        });
        stack
    }

    fn mute_press(key: Key, stack: &mut MenuStack, may_remove: bool) -> KeyOutcome {
        search_key(
            &key,
            &Bindings::default(),
            stack,
            2,
            None,
            &SceneSnapshot::default(),
            AreaListView::Regions,
            may_remove,
        )
    }

    fn removal(stack: &MenuStack) -> Option<MuteRemoval> {
        stack.search_results.unwrap().removal
    }

    #[test]
    fn a_mute_list_row_asks_before_it_removes() {
        let mut stack = mute_list_stack();
        mute_press(Key::ArrowDown, &mut stack, true);
        mute_press(Key::ArrowDown, &mut stack, true);
        mute_press(Key::Enter, &mut stack, true);
        assert_eq!(removal(&stack), Some(MuteRemoval::Options));
        mute_press(Key::Enter, &mut stack, true);
        assert_eq!(removal(&stack), Some(MuteRemoval::Confirm { yes: false }));
        mute_press(Key::Enter, &mut stack, true);
        assert_eq!(removal(&stack), Some(MuteRemoval::Options), "No goes back");
        mute_press(Key::Enter, &mut stack, true);
        mute_press(Key::ArrowUp, &mut stack, true);
        mute_press(Key::ArrowDown, &mut stack, true);
        assert_eq!(removal(&stack), Some(MuteRemoval::Confirm { yes: false }));
        mute_press(Key::ArrowLeft, &mut stack, true);
        assert_eq!(
            mute_press(Key::Enter, &mut stack, true),
            KeyOutcome::RemoveMute(1)
        );
    }

    #[test]
    fn a_dimmed_delete_ignores_enter_and_escape_goes_back_a_step() {
        let mut stack = mute_list_stack();
        mute_press(Key::ArrowDown, &mut stack, false);
        mute_press(Key::Enter, &mut stack, false);
        mute_press(Key::Enter, &mut stack, false);
        assert_eq!(removal(&stack), Some(MuteRemoval::Options));
        mute_press(Key::Escape, &mut stack, false);
        assert_eq!(removal(&stack), None);
        assert_eq!(
            mute_press(Key::Escape, &mut stack, false),
            KeyOutcome::CloseToWorld
        );
    }

    #[test]
    fn a_shortened_result_list_is_noted_after_the_count() {
        let mut view = PlayerSearchView {
            total: 1,
            ..Default::default()
        };
        assert!(matches!(
            truncated_line(&view),
            Some(CommandFeedback::GameMessage {
                resource: MessageResource::Notices,
                index: notice_message::SEARCH_LIST_TRUNCATED,
                ..
            })
        ));
        view.rows.push(Default::default());
        assert!(truncated_line(&view).is_none());
    }

    fn pending(scope: PlayerSearchScope) -> PendingSearch {
        PendingSearch {
            revision: 3,
            scope,
            origin: SearchOrigin::Command,
            zone: Some(107),
            line_scope: scope,
            mute_list: false,
            requests: false,
            seekers: false,
            opened: false,
        }
    }

    fn snapshot(state: PlayerSearchState, revision: u64) -> SceneSnapshot {
        SceneSnapshot {
            zone_id: Some(107),
            player_search: PlayerSearchView {
                state,
                revision,
                total: 2,
                rows: vec![Default::default(); 2],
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

    /// A `/sea` query in flight, stepped by the reconcile system alone.
    fn waiting_app() -> App {
        let mut app = App::new();
        let queries = PlayerSearchQueries {
            pending: Some(pending(PlayerSearchScope::CurrentArea)),
            ..Default::default()
        };
        let scene = SceneState {
            snapshot: snapshot(PlayerSearchState::Rows, 2),
            ..Default::default()
        };
        app.add_message::<CommandFeedbackEmitted>()
            .init_resource::<SearchLink>()
            .insert_resource(queries)
            .insert_resource(scene)
            .insert_resource(InputMode::World)
            .add_systems(Update, reconcile_player_search);
        app.update();
        app
    }

    fn window(app: &App) -> Option<SearchResultsFocus> {
        match app.world().resource::<InputMode>() {
            InputMode::Menu(stack) => stack.search_results,
            _ => None,
        }
    }

    fn answer(app: &mut App, state: PlayerSearchState) {
        app.world_mut().resource_mut::<SceneState>().snapshot = snapshot(state, 3);
        app.update();
    }

    fn lines(app: &App) -> usize {
        app.world()
            .resource::<Messages<CommandFeedbackEmitted>>()
            .len()
    }

    #[test]
    fn a_sent_search_opens_the_window_before_its_answer() {
        let mut app = waiting_app();
        assert_eq!(window(&app).and_then(|focus| focus.awaiting), Some(3));
        answer(&mut app, PlayerSearchState::Pending);
        assert_eq!(window(&app).and_then(|focus| focus.awaiting), Some(3));
        assert_eq!(lines(&app), 0);
        answer(&mut app, PlayerSearchState::Rows);
        let focus = window(&app).expect("the answered window stays");
        assert_eq!(focus.awaiting, None);
        assert_eq!(lines(&app), 1);
    }

    #[test]
    fn a_failed_search_closes_its_waiting_window() {
        let mut app = waiting_app();
        answer(&mut app, PlayerSearchState::Unavailable);
        assert_eq!(window(&app), None);
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::World
        ));
        assert_eq!(lines(&app), 0);
    }

    #[test]
    fn a_window_closed_while_it_waits_stays_closed() {
        let mut app = waiting_app();
        app.insert_resource(InputMode::World);
        answer(&mut app, PlayerSearchState::Rows);
        assert_eq!(window(&app), None);
        assert_eq!(lines(&app), 1);
    }

    #[test]
    fn a_newer_search_keeps_the_open_window_where_it_stands() {
        let mut stack = MenuStack::direct(MenuKind::Search);
        stack.search_results = Some(SearchResultsFocus {
            cursor: 2,
            direct: true,
            ..Default::default()
        });
        let mut mode = InputMode::Menu(stack);
        assert!(open_results(
            &mut mode,
            SearchOrigin::Menu,
            SearchResultsFocus {
                awaiting: Some(4),
                ..Default::default()
            },
        ));
        let InputMode::Menu(stack) = &mode else {
            panic!("menu expected");
        };
        assert_eq!(
            stack.search_results,
            Some(SearchResultsFocus {
                direct: true,
                awaiting: Some(4),
                ..Default::default()
            })
        );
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
        assert_eq!(
            line(PlayerSearchScope::AllAreas),
            line(PlayerSearchScope::World)
        );
        assert_eq!(
            line(PlayerSearchScope::Region),
            (
                MessageResource::Formats,
                format_text::SEARCH_RESULT_REGION,
                Some(2)
            )
        );
    }

    #[test]
    fn a_unity_lists_answer_replaces_the_page_and_escape_returns_to_the_unity_menu() {
        let kind = |page| MenuKind::Provided {
            route: MenuRoute::Unity,
            page,
        };
        let mut stack = MenuStack::root();
        stack.push(kind(kuluu_render::hud::menu_navigation::MenuPageId::ROOT));
        let unity_menu = stack.current().unwrap().kind;
        stack.push(kind(super::super::unity::LISTS_PAGE));
        let mut mode = InputMode::Menu(stack);
        open_results(
            &mut mode,
            SearchOrigin::UnityLists,
            SearchResultsFocus::default(),
        );
        let InputMode::Menu(stack) = &mode else {
            panic!("menu");
        };
        assert_eq!(stack.current().unwrap().kind, MenuKind::Search);
        assert!(stack
            .search_results
            .is_some_and(|focus| focus.direct && focus.unity));
        close_results(&mut mode);
        let InputMode::Menu(stack) = &mode else {
            panic!("menu");
        };
        assert_eq!(stack.current().unwrap().kind, unity_menu);
        assert_eq!(stack.search_results, None);
    }

    #[test]
    fn a_command_answer_opens_over_the_engaged_list_of_a_fight() {
        let mut mode = super::super::world_commands::fixture::engaged_list();
        assert!(open_results(
            &mut mode,
            SearchOrigin::Command,
            SearchResultsFocus::default(),
        ));
        let InputMode::Menu(stack) = &mode else {
            panic!("menu expected");
        };
        assert!(stack.search_results.is_some_and(|focus| focus.direct));
        assert!(view::hides_search_rows(stack));
        // The fight then opens its list again from the world.
        close_results(&mut mode);
        assert!(matches!(mode, InputMode::World));

        let mut paged = super::super::world_commands::fixture::engaged_list();
        if let InputMode::Menu(stack) = &mut paged {
            stack.push(MenuKind::UsableItems);
        }
        assert!(!open_results(
            &mut paged,
            SearchOrigin::Command,
            SearchResultsFocus::default(),
        ));
    }

    #[test]
    fn a_command_answer_opens_from_the_world_only() {
        let mut mode = InputMode::World;
        open_results(
            &mut mode,
            SearchOrigin::Command,
            SearchResultsFocus::default(),
        );
        let InputMode::Menu(stack) = &mode else {
            panic!("menu expected");
        };
        assert!(view::hides_search_rows(stack));
        close_results(&mut mode);
        assert!(matches!(mode, InputMode::World));

        let mut busy = InputMode::Menu(MenuStack::root());
        open_results(
            &mut busy,
            SearchOrigin::Command,
            SearchResultsFocus::default(),
        );
        let InputMode::Menu(stack) = &busy else {
            panic!("menu expected");
        };
        assert_eq!(stack.search_results, None);

        let mut menu = InputMode::Menu(search_stack());
        open_results(&mut menu, SearchOrigin::Menu, SearchResultsFocus::default());
        let InputMode::Menu(stack) = &menu else {
            panic!("menu expected");
        };
        assert_eq!(stack.search_results, Some(SearchResultsFocus::default()));
    }

    #[test]
    fn a_mentor_search_hides_the_rows_and_closes_to_help_desk() {
        let mut stack = search_stack();
        stack.search_mentor = true;
        assert!(view::hides_search_rows(&stack));
        let mut mode = InputMode::Menu(stack);
        open_results(&mut mode, SearchOrigin::Menu, SearchResultsFocus::default());
        let InputMode::Menu(stack) = &mode else {
            panic!("menu expected");
        };
        assert_eq!(
            stack.search_results,
            Some(SearchResultsFocus {
                cursor: 0,
                direct: true,
                ..Default::default()
            })
        );
        assert!(view::hides_search_rows(stack));
        close_results(&mut mode);
        let InputMode::Menu(stack) = &mode else {
            panic!("menu expected");
        };
        assert_eq!(stack.current().unwrap().kind, MenuKind::Root);
        assert_eq!(stack.search_results, None);
    }

    /// View Request: Enter on a row opens Options, Clear History asks with No
    /// first, and each confirmed row names the player row.
    #[test]
    fn request_rows_open_options_and_clear_history_asks_with_no() {
        let (table, mut snapshot) = areas();
        snapshot.player_search.rows = vec![Default::default()];
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Party(
            kuluu_render::hud::party_menu::PartyRole::Solo,
        ));
        stack.search_results = Some(SearchResultsFocus {
            requests: true,
            over_party: true,
            cursor: 1,
            ..Default::default()
        });
        let key = |key: Key, stack: &mut MenuStack| {
            search_key(
                &key,
                &Bindings::default(),
                stack,
                1,
                Some(&table),
                &snapshot,
                AreaListView::Regions,
                false,
            )
        };
        let option = |stack: &MenuStack| stack.search_results.unwrap().row_option;
        let rows = |cursor| {
            Some(RowOption::Rows(RowOptions {
                about: OptionsAbout::Requester,
                cursor,
            }))
        };
        key(Key::Enter, &mut stack);
        assert_eq!(option(&stack), rows(0));
        key(Key::ArrowDown, &mut stack);
        key(Key::Enter, &mut stack);
        assert_eq!(option(&stack), Some(RowOption::ClearHistory { yes: false }));
        key(Key::Enter, &mut stack);
        assert_eq!(option(&stack), rows(1));
        key(Key::Enter, &mut stack);
        key(Key::ArrowUp, &mut stack);
        key(Key::ArrowDown, &mut stack);
        assert_eq!(option(&stack), Some(RowOption::ClearHistory { yes: false }));
        key(Key::ArrowLeft, &mut stack);
        assert_eq!(
            key(Key::Enter, &mut stack),
            KeyOutcome::Act(RowAction::ClearHistory, 0)
        );
        key(Key::Enter, &mut stack);
        key(Key::ArrowDown, &mut stack);
        key(Key::ArrowDown, &mut stack);
        assert_eq!(
            key(Key::Enter, &mut stack),
            KeyOutcome::Act(RowAction::DeleteRequest, 0)
        );
        // Escape leaves the box, then the window, and keeps the Party rows.
        key(Key::Enter, &mut stack);
        key(Key::Escape, &mut stack);
        assert_eq!(option(&stack), None);
        key(Key::Escape, &mut stack);
        assert!(stack.search_results.is_none());
        assert!(matches!(stack.current().unwrap().kind, MenuKind::Party(_)));
    }
}
