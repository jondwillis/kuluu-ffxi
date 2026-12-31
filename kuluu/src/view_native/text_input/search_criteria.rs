//! Search criteria windows: Name, Job, Country, Race, Level, Master Level and
//! Rank, the Unity, Monstrosity and Comment pick lists, and the refine menu
//! shown over an open result window.
//!
//! The Search shell reports a confirmed criterion row; this owner opens the
//! matching window or list and takes its keys, or sends the Request and
//! Linkshell searches at once. Everything submits through the player-search
//! path. A refine
//! confirmation reuses the criteria windows, adds its choice to the last
//! query's conditions and closes the refine menu. A zone change, disconnect or
//! character change drops the open windows and their retained values
//! (docs/menu-observations-party-search-concierge-gamepad-implement-084c-w261-20261225.json).

use super::*;

use ffxi_proto::map::search_comment::Genre;
use ffxi_proto::search::SearchCriterion;
use kuluu_render::hud::player_search::{
    monstrosity_rows, AreaRow, ListFocus, PassageTable, SearchArea, SearchAreaTable,
};
use kuluu_render::hud::search_criteria::{
    self as view, CriteriaKey, CriteriaKind, CriteriaOutcome, NameFocus, RangeField,
    SearchCriteriaNav, SearchPickKind, SearchPickNav, MASTER_LEVEL_MAX, MASTER_LEVEL_MIN,
    UNITY_PICK_ROWS,
};
use kuluu_snapshot::PlayerSearchScope;

use super::chat_availability::SelfChatAvailability;
use super::player_search::{
    refined, PlayerSearchQueries, PlayerSearchSubmit, SearchFilter, SearchList, SearchOrigin,
    SearchRowConfirmed,
};

/// Values the criteria windows keep across openings and submissions.
#[derive(Resource, Debug, Default)]
pub struct SearchCriteriaMemory {
    owner: Option<(u32, u64)>,
    name_text: String,
    name_focus: NameFocus,
    job_cursor: usize,
    country_cursor: usize,
    race_cursor: usize,
    rank_cursor: usize,
    level_min: u8,
    level_max: u8,
    level_field: RangeField,
    level_ready: bool,
    master_min: u8,
    master_max: u8,
    master_field: RangeField,
    comment_cursor: usize,
    /// The row the cursor was left on, which the refine menu reopens on.
    refine_row: usize,
    refine_shown: bool,
}

impl SearchCriteriaMemory {
    /// The row to put the cursor on when the refine menu was just opened.
    /// `open` is the menu's cursor, `None` while it is closed.
    fn refine_opened(&mut self, open: Option<usize>) -> Option<usize> {
        let was_shown = std::mem::replace(&mut self.refine_shown, open.is_some());
        (open.is_some() && !was_shown).then_some(self.refine_row)
    }

    fn remember(&mut self, nav: &SearchCriteriaNav) {
        match nav.kind {
            CriteriaKind::Name => {
                self.name_text = nav.name_text.clone();
                self.name_focus = nav.name_focus;
            }
            CriteriaKind::Job => self.job_cursor = nav.list_cursor,
            CriteriaKind::Country => self.country_cursor = nav.list_cursor,
            CriteriaKind::Race => self.race_cursor = nav.list_cursor,
            CriteriaKind::Rank => self.rank_cursor = nav.list_cursor,
            CriteriaKind::Level => {
                self.level_min = nav.range_min;
                self.level_max = nav.range_max;
                self.level_field = nav.range_field;
                self.level_ready = true;
            }
            CriteriaKind::MasterLevel => {
                self.master_min = nav.range_min;
                self.master_max = nav.range_max;
                self.master_field = nav.range_field;
            }
        }
    }

    /// The comment list reopens on the last category picked.
    fn remember_pick(&mut self, nav: &SearchPickNav) {
        if nav.kind == SearchPickKind::Comment {
            self.comment_cursor = nav.focus.cursor;
        }
    }

    fn open_pick(&self, kind: SearchPickKind) -> SearchPickNav {
        let mut nav = SearchPickNav::new(kind);
        if kind == SearchPickKind::Comment {
            for _ in 0..self.comment_cursor {
                nav.step(true);
            }
        }
        nav
    }

    fn open(&mut self, kind: CriteriaKind, main_level: u8) -> SearchCriteriaNav {
        match kind {
            CriteriaKind::Name => SearchCriteriaNav::name(self.name_text.clone(), self.name_focus),
            CriteriaKind::Job => SearchCriteriaNav::list(kind, self.job_cursor),
            CriteriaKind::Country => SearchCriteriaNav::list(kind, self.country_cursor),
            CriteriaKind::Race => SearchCriteriaNav::list(kind, self.race_cursor),
            CriteriaKind::Rank => SearchCriteriaNav::list(kind, self.rank_cursor),
            CriteriaKind::Level => {
                if !self.level_ready {
                    let level = main_level.clamp(view::LEVEL_MIN, view::LEVEL_MAX);
                    self.level_min = level;
                    self.level_max = level;
                    self.level_ready = true;
                }
                SearchCriteriaNav::range(kind, self.level_min, self.level_max, self.level_field)
            }
            CriteriaKind::MasterLevel => {
                let min = self.master_min.clamp(MASTER_LEVEL_MIN, MASTER_LEVEL_MAX);
                let max = self.master_max.clamp(MASTER_LEVEL_MIN, MASTER_LEVEL_MAX);
                SearchCriteriaNav::range(kind, min, max, self.master_field)
            }
        }
    }
}

/// Owns the Search criteria windows, the pick lists and the refine menu.
pub struct SearchCriteriaPlugin;

impl Plugin for SearchCriteriaPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::{input::handle_input_system, AppPhase};
        app.init_resource::<SearchCriteriaMemory>()
            .add_message::<SearchRowConfirmed>()
            .add_systems(
                Update,
                search_criteria_input_system
                    .after(handle_input_system)
                    .before(super::search_menu::search_menu_input_system)
                    .before(super::player_search::player_search_input_system)
                    .before(super::text_input_system)
                    .before(super::mouse_nav_dispatch_system)
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(OnExit(AppPhase::InGame), reset_search_criteria);
    }
}

fn reset_search_criteria(mut memory: ResMut<SearchCriteriaMemory>) {
    *memory = SearchCriteriaMemory::default();
}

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

fn criteria_key(key: &Key, bindings: Option<&Bindings>) -> Option<CriteriaKey> {
    match key {
        Key::Character(text) => {
            let mut letters = text.chars();
            match (letters.next(), letters.next()) {
                (Some(letter), None) => Some(CriteriaKey::Text(letter)),
                _ => None,
            }
        }
        Key::Space => Some(CriteriaKey::Text(' ')),
        Key::Backspace => Some(CriteriaKey::Backspace),
        Key::ArrowUp => Some(CriteriaKey::Up),
        Key::ArrowDown => Some(CriteriaKey::Down),
        Key::ArrowLeft => Some(CriteriaKey::Left),
        Key::ArrowRight => Some(CriteriaKey::Right),
        Key::Enter => Some(CriteriaKey::Confirm),
        Key::Escape => Some(CriteriaKey::Cancel),
        _ => {
            if matches_action(bindings, Action::NavUp, key) {
                Some(CriteriaKey::Up)
            } else if matches_action(bindings, Action::NavDown, key) {
                Some(CriteriaKey::Down)
            } else if matches_action(bindings, Action::NavLeft, key) {
                Some(CriteriaKey::Left)
            } else if matches_action(bindings, Action::NavRight, key) {
                Some(CriteriaKey::Right)
            } else if matches_action(bindings, Action::NavConfirm, key) {
                Some(CriteriaKey::Confirm)
            } else if matches_action(bindings, Action::NavCancel, key) {
                Some(CriteriaKey::Cancel)
            } else {
                None
            }
        }
    }
}

/// The submit a criteria outcome sends, if any.
fn submit_for(outcome: &CriteriaOutcome) -> Option<PlayerSearchSubmit> {
    match outcome {
        CriteriaOutcome::SubmitName(name) => Some(PlayerSearchSubmit {
            scope: PlayerSearchScope::World,
            origin: SearchOrigin::Menu,
            filter: SearchFilter::default(),
            zone: None,
            name: Some(name.clone()),
            list: crate::view_native::text_input::SearchList::Query,
        }),
        CriteriaOutcome::SubmitJob(job) => Some(PlayerSearchSubmit {
            scope: PlayerSearchScope::CurrentArea,
            origin: SearchOrigin::Menu,
            filter: SearchFilter {
                job: Some(*job),
                levels: None,
                name: None,
            },
            zone: None,
            name: None,
            list: crate::view_native::text_input::SearchList::Query,
        }),
        CriteriaOutcome::SubmitLevels(min, max) => Some(PlayerSearchSubmit {
            scope: PlayerSearchScope::CurrentArea,
            origin: SearchOrigin::Menu,
            filter: SearchFilter {
                job: None,
                levels: Some((*min, *max)),
                name: None,
            },
            zone: None,
            name: None,
            list: crate::view_native::text_input::SearchList::Query,
        }),
        CriteriaOutcome::SubmitCountry(nation) => {
            Some(criterion_submit(SearchCriterion::Country(*nation)))
        }
        CriteriaOutcome::SubmitRace(race) => Some(criterion_submit(SearchCriterion::Race(*race))),
        CriteriaOutcome::SubmitRank(rank) => Some(criterion_submit(SearchCriterion::Rank(*rank))),
        CriteriaOutcome::SubmitMasterLevels(min, max) => {
            Some(criterion_submit(SearchCriterion::MasterLevels(*min, *max)))
        }
        CriteriaOutcome::None | CriteriaOutcome::Close => None,
    }
}

/// The submit of a criterion search, which asks of the current area.
fn criterion_submit(criterion: SearchCriterion) -> PlayerSearchSubmit {
    PlayerSearchSubmit {
        scope: PlayerSearchScope::CurrentArea,
        origin: SearchOrigin::Menu,
        filter: SearchFilter::default(),
        zone: None,
        name: None,
        list: SearchList::Criterion(criterion),
    }
}

/// What a confirmed Search row does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RowStart {
    Window(CriteriaKind),
    List(SearchPickKind),
    Send(SearchCriterion),
    /// The row has no request here: another owner takes it, or nothing does.
    Inert,
}

/// `shells` are the ids of the linkshells in the two slots.
fn row_start(label: &str, shells: [Option<u32>; 2]) -> RowStart {
    if let Some(kind) = CriteriaKind::from_search_label(label) {
        return RowStart::Window(kind);
    }
    if let Some(kind) = SearchPickKind::from_search_label(label) {
        return RowStart::List(kind);
    }
    match (label, shells) {
        ("Request", _) => RowStart::Send(SearchCriterion::Request),
        ("Linkshell", [Some(shell), _]) => RowStart::Send(SearchCriterion::Linkshell(shell)),
        ("Linkshell 2", [_, Some(shell)]) => RowStart::Send(SearchCriterion::Linkshell2(shell)),
        _ => RowStart::Inert,
    }
}

/// The search a picked list row sends, how far it asks, the zone a zone row names, and whether
/// the list stays open.
/// `own_unity` is the player's Unity leader id, zero for none. `areas` are the rows of the
/// Monstrosity list.
fn pick_confirm(
    kind: SearchPickKind,
    cursor: usize,
    own_unity: Option<u8>,
    areas: &[AreaRow],
) -> Option<(SearchCriterion, PlayerSearchScope, Option<u16>, bool)> {
    match kind {
        SearchPickKind::Unity => {
            let leader = match cursor {
                0 => own_unity.filter(|id| *id != 0)?,
                row => u8::try_from(row).ok().filter(|_| row < UNITY_PICK_ROWS)?,
            };
            Some((
                SearchCriterion::Unity(leader),
                PlayerSearchScope::CurrentArea,
                None,
                false,
            ))
        }
        SearchPickKind::Monstrosity => {
            let (scope, zone) = match *areas.get(cursor)? {
                AreaRow::Scope(SearchArea::CurrentArea) => (PlayerSearchScope::CurrentArea, None),
                AreaRow::Scope(SearchArea::CurrentRegion) => (PlayerSearchScope::Region, None),
                AreaRow::Scope(SearchArea::AllAreas) => (PlayerSearchScope::AllAreas, None),
                AreaRow::Zone(zone) => (PlayerSearchScope::CurrentArea, Some(zone)),
                AreaRow::Region { .. } => return None,
            };
            Some((SearchCriterion::Monstrosity, scope, zone, true))
        }
        SearchPickKind::Comment => {
            let criterion = SearchCriterion::Comment(Genre::from_index(cursor)?);
            Some((criterion, PlayerSearchScope::CurrentArea, None, false))
        }
    }
}

/// The refine row Up or Down moves to; both ends wrap.
fn refine_step(cursor: usize, down: bool) -> usize {
    let rows = view::REFINE_ROWS.len();
    let step = if down { 1 } else { rows - 1 };
    (cursor.min(rows - 1) + step) % rows
}

/// What a confirmed refine row does. It acts as the Search row of its name,
/// except that Area opens the area list, a Unity list needs a Unity leader and
/// Request is dim under a Find Member list and the Mute List
/// (docs/search-refine-request-bytes-reference-implement-084c-w484-20261225.json).
fn refine_start(
    label: &str,
    shells: [Option<u32>; 2],
    own_unity: Option<u8>,
    member_list: bool,
) -> RowStart {
    let start = row_start(label, shells);
    match start {
        RowStart::List(SearchPickKind::Unity) if own_unity.unwrap_or(0) == 0 => RowStart::Inert,
        RowStart::List(SearchPickKind::Monstrosity) => RowStart::Inert,
        RowStart::Send(SearchCriterion::Request) if member_list => RowStart::Inert,
        _ => start,
    }
}

fn search_criteria_input_system(
    mut events: KeyEventStreams,
    mut confirmed: MessageReader<SearchRowConfirmed>,
    bindings: Option<Res<Bindings>>,
    scene: Res<SceneState>,
    mut mode: ResMut<InputMode>,
    mut submits: MessageWriter<PlayerSearchSubmit>,
    mut claims: ResMut<WorldKeyClaims>,
    mut memory: ResMut<SearchCriteriaMemory>,
    availability: Option<Res<SelfChatAvailability>>,
    queries: Option<Res<PlayerSearchQueries>>,
    table: Option<Res<SearchAreaTable>>,
    passage: Option<Res<PassageTable>>,
) {
    let pad_synth: Vec<KeyboardInput> = events.pad.read().map(|e| e.0.clone()).collect();
    let keys: Vec<Key> = events
        .keyboard
        .read()
        .chain(pad_synth.iter())
        .filter(|ev| ev.state == ButtonState::Pressed)
        .map(|ev| ev.logical_key.clone())
        .collect();
    let shells = [0, 1].map(|slot| super::linkshell::equipped_shell_id(&scene.snapshot, slot));
    let own_unity = availability
        .as_deref()
        .and_then(SelfChatAvailability::unity_affiliation);
    let opened: Option<RowStart> = confirmed
        .read()
        .map(|row| row_start(&row.label, shells))
        .find(|start| *start != RowStart::Inert);
    let current_owner = owner_of(&scene.snapshot);

    if memory.owner != current_owner {
        memory.owner = current_owner;
        if current_owner.is_none() {
            *memory = SearchCriteriaMemory::default();
        }
        if let InputMode::Menu(stack) = &mut *mode {
            stack.search_criteria = None;
            stack.search_refine = None;
            stack.search_pick = None;
        }
    }
    if current_owner.is_none() {
        if let InputMode::Menu(stack) = &mut *mode {
            stack.search_criteria = None;
            stack.search_refine = None;
            stack.search_pick = None;
        }
        return;
    }

    // The menu is opened by other owners, so its row is restored here.
    let refine_open = match &*mode {
        InputMode::Menu(stack) => stack.search_refine,
        _ => None,
    };
    if let Some(row) = memory.refine_opened(refine_open) {
        if let InputMode::Menu(stack) = &mut *mode {
            stack.search_refine = Some(row);
        }
    }

    let main_level = scene
        .snapshot
        .received_clistatus_jobs
        .as_ref()
        .map_or(1, |jobs| jobs.main_level);
    let bindings = bindings.as_deref();

    let InputMode::Menu(stack) = &mut *mode else {
        return;
    };
    if !stack.current().is_some_and(|l| l.kind == MenuKind::Search)
        && !kuluu_render::hud::player_search::holds_results_level(stack)
    {
        return;
    }
    let origin = super::player_search::menu_origin(stack);

    if let Some(start) = opened {
        match start {
            RowStart::Window(kind) => {
                if stack.search_criteria.is_none() {
                    let nav = memory.open(kind, main_level);
                    stack.search_criteria = Some(Box::new(nav));
                }
            }
            RowStart::List(kind) => {
                if stack.search_pick.is_none() {
                    stack.search_pick = Some(memory.open_pick(kind));
                }
            }
            RowStart::Send(criterion) => {
                submits.write(PlayerSearchSubmit {
                    origin,
                    ..criterion_submit(criterion)
                });
            }
            RowStart::Inert => {}
        }
        return;
    }

    let kept = queries.as_deref().and_then(PlayerSearchQueries::conditions);

    if let Some(mut nav) = stack.search_pick {
        let areas = match nav.kind {
            SearchPickKind::Monstrosity => monstrosity_rows(
                table.as_deref().and_then(|table| table.0.as_ref()),
                passage
                    .as_deref()
                    .map_or(&[][..], |passage| passage.0.as_slice()),
                &scene.snapshot,
            ),
            _ => Vec::new(),
        };
        let rows = match nav.kind {
            SearchPickKind::Monstrosity => areas.len(),
            kind => kind.rows(),
        };
        let mut open = true;
        for key in keys {
            claims.claim(&key);
            if matches_action(bindings, Action::NavCancel, &key) {
                open = false;
                break;
            } else if matches_action(bindings, Action::NavDown, &key) {
                nav.step_of(true, rows);
            } else if matches_action(bindings, Action::NavUp, &key) {
                nav.step_of(false, rows);
            } else if matches_action(bindings, Action::NavConfirm, &key) {
                if let Some((criterion, scope, zone, stays)) =
                    pick_confirm(nav.kind, nav.focus.cursor, own_unity, &areas)
                {
                    memory.remember_pick(&nav);
                    let choice = PlayerSearchSubmit {
                        origin,
                        scope,
                        zone,
                        ..criterion_submit(criterion)
                    };
                    let refining = stack.search_refine.take().is_some();
                    submits.write(match kept {
                        Some(kept) if refining => refined(kept, choice),
                        _ => choice,
                    });
                    open = stays;
                    break;
                }
            }
        }
        stack.search_pick = open.then_some(nav);
        return;
    }

    if let Some(nav) = stack.search_criteria.as_mut() {
        let mut closed = false;
        let mut outcomes = Vec::new();
        for key in keys {
            claims.claim(&key);
            let Some(mapped) = criteria_key(&key, bindings) else {
                continue;
            };
            let outcome = nav.apply_key(mapped);
            match outcome {
                CriteriaOutcome::None => {}
                CriteriaOutcome::Close => {
                    closed = true;
                    break;
                }
                other => {
                    outcomes.push(other);
                    break;
                }
            }
        }
        memory.remember(nav);
        if closed {
            stack.search_criteria = None;
        }
        for outcome in outcomes {
            stack.search_criteria = None;
            // A window opened from the refine menu adds to the last query and
            // closes the menu.
            let refining = stack.search_refine.take().is_some();
            if let Some(submit) = submit_for(&outcome) {
                let choice = PlayerSearchSubmit { origin, ..submit };
                submits.write(match kept {
                    Some(kept) if refining => refined(kept, choice),
                    _ => choice,
                });
            }
        }
        return;
    }

    let Some(cursor) = stack.search_refine else {
        return;
    };
    let member_list = stack
        .search_results
        .is_some_and(|focus| focus.seekers || focus.mute_list);
    let mut close_refine = false;
    let mut open_area = false;
    let mut start = RowStart::Inert;
    let mut moved = None;
    for key in keys {
        if matches_action(bindings, Action::NavUp, &key) {
            claims.claim(&key);
            moved = Some(refine_step(cursor, false));
            break;
        } else if matches_action(bindings, Action::NavDown, &key) {
            claims.claim(&key);
            moved = Some(refine_step(cursor, true));
            break;
        } else if matches_action(bindings, Action::NavConfirm, &key) {
            claims.claim(&key);
            let label = view::REFINE_ROWS[cursor.min(view::REFINE_ROWS.len() - 1)];
            memory.refine_row = cursor;
            open_area = label == "Area";
            start = refine_start(label, shells, own_unity, member_list);
            break;
        } else if matches_action(bindings, Action::NavCancel, &key) {
            claims.claim(&key);
            close_refine = true;
            break;
        }
    }
    if let Some(next) = moved {
        stack.search_refine = Some(next);
        memory.refine_row = next;
    } else if close_refine {
        stack.search_refine = None;
    } else if open_area {
        stack.search_refine = None;
        stack.search_area = Some(ListFocus::default());
    } else {
        match start {
            RowStart::Window(kind) => {
                let nav = memory.open(kind, main_level);
                stack.search_criteria = Some(Box::new(nav));
            }
            RowStart::List(kind) => stack.search_pick = Some(memory.open_pick(kind)),
            RowStart::Send(criterion) => {
                stack.search_refine = None;
                let choice = PlayerSearchSubmit {
                    origin,
                    ..criterion_submit(criterion)
                };
                submits.write(match kept {
                    Some(kept) => refined(kept, choice),
                    None => choice,
                });
            }
            RowStart::Inert => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_native::text_input::player_search::conditions_of;
    use ffxi_proto::search::{SearchConditionSet, SearchReach};

    #[test]
    fn each_submitting_editor_builds_its_search_request() {
        let name = submit_for(&CriteriaOutcome::SubmitName("Readability".into())).unwrap();
        assert_eq!(name.scope, PlayerSearchScope::World);
        assert_eq!(name.origin, SearchOrigin::Menu);
        assert_eq!(name.name.as_deref(), Some("Readability"));
        assert_eq!(name.filter, SearchFilter::default());

        let job = submit_for(&CriteriaOutcome::SubmitJob(1)).unwrap();
        assert_eq!(job.scope, PlayerSearchScope::CurrentArea);
        assert_eq!(
            job.filter,
            SearchFilter {
                job: Some(1),
                levels: None,
                name: None
            }
        );
        assert_eq!(job.name, None);

        let levels = submit_for(&CriteriaOutcome::SubmitLevels(99, 99)).unwrap();
        assert_eq!(levels.scope, PlayerSearchScope::CurrentArea);
        assert_eq!(
            levels.filter,
            SearchFilter {
                job: None,
                levels: Some((99, 99)),
                name: None
            }
        );
        assert!(submit_for(&CriteriaOutcome::None).is_none());
        assert!(submit_for(&CriteriaOutcome::Close).is_none());
    }

    #[test]
    fn level_defaults_to_the_main_level_once_and_is_retained() {
        let mut memory = SearchCriteriaMemory::default();
        let nav = memory.open(CriteriaKind::Level, 99);
        assert_eq!((nav.range_min, nav.range_max), (99, 99));
        let mut edited = nav.clone();
        edited.range_min = 12;
        edited.range_max = 40;
        edited.range_field = RangeField::Ok;
        memory.remember(&edited);
        let reopened = memory.open(CriteriaKind::Level, 75);
        assert_eq!((reopened.range_min, reopened.range_max), (12, 40));
        assert_eq!(reopened.range_field, RangeField::Ok);
    }

    #[test]
    fn name_text_and_ok_focus_are_retained_after_a_query() {
        let mut memory = SearchCriteriaMemory::default();
        let mut nav = memory.open(CriteriaKind::Name, 99);
        nav.apply_key(CriteriaKey::Confirm);
        for letter in "Readability".chars() {
            nav.apply_key(CriteriaKey::Text(letter));
        }
        nav.apply_key(CriteriaKey::Confirm);
        nav.apply_key(CriteriaKey::Down);
        let outcome = nav.apply_key(CriteriaKey::Confirm);
        assert_eq!(outcome, CriteriaOutcome::SubmitName("Readability".into()));
        memory.remember(&nav);
        let reopened = memory.open(CriteriaKind::Name, 99);
        assert_eq!(reopened.name_text, "Readability");
        assert_eq!(reopened.name_focus, NameFocus::Ok);
    }

    #[test]
    fn master_level_starts_at_zero_and_rank_opens_at_rank_one() {
        let mut memory = SearchCriteriaMemory::default();
        let master = memory.open(CriteriaKind::MasterLevel, 99);
        assert_eq!((master.range_min, master.range_max), (0, 0));
        assert_eq!(master.kind.form_title(), "Master Level");
        let rank = memory.open(CriteriaKind::Rank, 99);
        assert_eq!(rank.list_cursor, 0);
    }

    #[test]
    fn refine_rows_open_a_window_or_list_or_send_at_once() {
        let start = |label| refine_start(label, [Some(5), Some(7)], Some(1), false);
        for (label, kind) in [
            ("Name", CriteriaKind::Name),
            ("Job", CriteriaKind::Job),
            ("Country", CriteriaKind::Country),
            ("Race", CriteriaKind::Race),
            ("Level", CriteriaKind::Level),
            ("Master Level", CriteriaKind::MasterLevel),
            ("Rank", CriteriaKind::Rank),
        ] {
            assert_eq!(start(label), RowStart::Window(kind), "{label}");
        }
        for (label, criterion) in [
            ("Request", SearchCriterion::Request),
            ("Linkshell", SearchCriterion::Linkshell(5)),
            ("Linkshell 2", SearchCriterion::Linkshell2(7)),
        ] {
            assert_eq!(start(label), RowStart::Send(criterion), "{label}");
        }
        for (label, kind) in [
            ("Unity", SearchPickKind::Unity),
            ("Comment", SearchPickKind::Comment),
        ] {
            assert_eq!(start(label), RowStart::List(kind), "{label}");
        }
        for inert in ["Area", "Friend", "Ballista"] {
            assert_eq!(start(inert), RowStart::Inert, "{inert}");
        }
        for no_leader in [None, Some(0)] {
            let unity = refine_start("Unity", [None, None], no_leader, false);
            assert_eq!(unity, RowStart::Inert);
        }
        assert_eq!(
            refine_start("Request", [None, None], None, true),
            RowStart::Inert
        );
    }

    #[test]
    fn request_and_linkshell_send_at_once_and_the_pick_rows_open_a_list() {
        assert_eq!(
            row_start("Request", [None, None]),
            RowStart::Send(SearchCriterion::Request)
        );
        assert_eq!(
            row_start("Linkshell", [Some(5), None]),
            RowStart::Send(SearchCriterion::Linkshell(5))
        );
        assert_eq!(
            row_start("Linkshell 2", [None, Some(7)]),
            RowStart::Send(SearchCriterion::Linkshell2(7))
        );
        assert_eq!(row_start("Linkshell", [None, Some(7)]), RowStart::Inert);
        assert_eq!(row_start("Linkshell 2", [Some(5), None]), RowStart::Inert);
        for (label, kind) in [
            ("Unity", SearchPickKind::Unity),
            ("Monstrosity", SearchPickKind::Monstrosity),
            ("Comment", SearchPickKind::Comment),
        ] {
            assert_eq!(
                row_start(label, [Some(5), None]),
                RowStart::List(kind),
                "{label}"
            );
        }
        for inert in ["Area", "Friend", "Ballista", "Edit Comment"] {
            assert_eq!(
                row_start(inert, [Some(5), None]),
                RowStart::Inert,
                "{inert}"
            );
        }
    }

    #[test]
    fn a_picked_list_row_sends_its_criterion() {
        use PlayerSearchScope::{AllAreas, CurrentArea, Region};
        let unity = |cursor, own| pick_confirm(SearchPickKind::Unity, cursor, own, &[]);
        let leader = |id| Some((SearchCriterion::Unity(id), CurrentArea, None, false));
        assert_eq!(unity(0, Some(1)), leader(1));
        assert_eq!(unity(2, Some(1)), leader(2));
        assert_eq!(unity(11, None), leader(11));
        assert_eq!(unity(0, Some(0)), None);
        assert_eq!(unity(0, None), None);
        let areas = [
            AreaRow::Scope(SearchArea::CurrentArea),
            AreaRow::Scope(SearchArea::AllAreas),
            AreaRow::Zone(5),
        ];
        let monstrosity = |cursor| pick_confirm(SearchPickKind::Monstrosity, cursor, None, &areas);
        for (cursor, scope, zone) in [
            (0, CurrentArea, None),
            (1, AllAreas, None),
            (2, CurrentArea, Some(5)),
        ] {
            assert_eq!(
                monstrosity(cursor),
                Some((SearchCriterion::Monstrosity, scope, zone, true)),
                "the list stays open"
            );
        }
        assert_eq!(monstrosity(3), None);
        assert_eq!(
            pick_confirm(
                SearchPickKind::Monstrosity,
                0,
                None,
                &[AreaRow::Scope(SearchArea::CurrentRegion)]
            ),
            Some((SearchCriterion::Monstrosity, Region, None, true))
        );
        for (cursor, genre) in Genre::ALL.into_iter().enumerate() {
            assert_eq!(
                pick_confirm(SearchPickKind::Comment, cursor, None, &[]),
                Some((SearchCriterion::Comment(genre), CurrentArea, None, false))
            );
        }
    }

    #[test]
    fn the_comment_list_reopens_on_the_last_category() {
        let mut memory = SearchCriteriaMemory::default();
        let mut nav = memory.open_pick(SearchPickKind::Comment);
        for _ in 0..3 {
            nav.step(true);
        }
        memory.remember_pick(&nav);
        assert_eq!(memory.open_pick(SearchPickKind::Comment).focus.cursor, 3);
        assert_eq!(memory.open_pick(SearchPickKind::Unity).focus.cursor, 0);
    }

    const ZONE: u16 = 230;

    fn current_area() -> PlayerSearchSubmit {
        PlayerSearchSubmit {
            scope: PlayerSearchScope::CurrentArea,
            origin: SearchOrigin::Menu,
            filter: SearchFilter::default(),
            zone: None,
            name: None,
            list: SearchList::Query,
        }
    }

    fn kept_by(submit: &PlayerSearchSubmit) -> SearchConditionSet {
        conditions_of(submit, &[233, 230], Some(ZONE), |_| vec!["Held".into()]).unwrap()
    }

    fn refine(kept: &SearchConditionSet, choice: PlayerSearchSubmit) -> SearchConditionSet {
        kept_by(&refined(kept, choice))
    }

    fn chosen(kept: &SearchConditionSet, outcome: CriteriaOutcome) -> SearchConditionSet {
        refine(kept, submit_for(&outcome).unwrap())
    }

    #[test]
    fn a_refine_choice_adds_to_the_kept_conditions() {
        let kept = kept_by(&current_area());
        assert_eq!(kept.reach, SearchReach::Zone(ZONE));
        assert!(!kept.end_tag);
        let kept = chosen(&kept, CriteriaOutcome::SubmitJob(1));
        let kept = chosen(&kept, CriteriaOutcome::SubmitCountry(0));
        let kept = chosen(&kept, CriteriaOutcome::SubmitRank(2));
        assert_eq!(
            (kept.job, kept.country, kept.rank),
            (Some(1), Some(0), Some(2))
        );
        let kept = chosen(&kept, CriteriaOutcome::SubmitLevels(5, 10));
        let kept = chosen(&kept, CriteriaOutcome::SubmitMasterLevels(0, 0));
        assert_eq!(
            (kept.levels, kept.master_levels),
            (Some((0, 0)), Some((0, 0))),
            "one range serves both"
        );
        let kept = chosen(&kept, CriteriaOutcome::SubmitName("Lobbyrtwo".into()));
        let kept = chosen(&kept, CriteriaOutcome::SubmitJob(7));
        assert_eq!(kept.reach, SearchReach::Zone(ZONE), "the area stays");
        assert_eq!(kept.name.as_deref(), Some("Lobbyrtwo"));
        assert_eq!(kept.job, Some(7), "a second value replaces");
        assert_eq!(kept.rank, Some(2));
    }

    #[test]
    fn a_refined_search_is_sent_under_its_areas_scope() {
        let job = submit_for(&CriteriaOutcome::SubmitJob(1)).unwrap();
        for (scope, sent) in [
            (
                PlayerSearchScope::CurrentArea,
                PlayerSearchScope::CurrentArea,
            ),
            (PlayerSearchScope::Region, PlayerSearchScope::Region),
            (PlayerSearchScope::AllAreas, PlayerSearchScope::World),
        ] {
            let kept = kept_by(&PlayerSearchSubmit {
                scope,
                ..current_area()
            });
            let submit = refined(&kept, job.clone());
            assert_eq!(submit.scope, sent, "{scope:?}");
            assert!(matches!(submit.list, SearchList::Refined(_)));
        }
    }

    #[test]
    fn region_mute_find_member_and_request_lists_keep_their_conditions() {
        let job = |kept: &SearchConditionSet| chosen(kept, CriteriaOutcome::SubmitJob(1));
        let region = job(&kept_by(&PlayerSearchSubmit {
            scope: PlayerSearchScope::Region,
            ..current_area()
        }));
        assert_eq!(region.reach, SearchReach::Zones(vec![233, 230]));
        let list = |list| {
            job(&kept_by(&PlayerSearchSubmit {
                scope: PlayerSearchScope::World,
                list,
                ..current_area()
            }))
        };
        assert!(list(SearchList::Mute).asks_muted());
        let seekers = list(SearchList::Seekers);
        assert!(seekers.asks_seekers());
        assert_eq!(seekers.reach, SearchReach::Zones(vec![233, 230]));
        let requests = list(SearchList::Requests(Default::default()));
        assert_eq!(requests.held_requests, Some(vec!["Held".to_string()]));
    }

    #[test]
    fn the_refine_menu_wraps_and_reopens_on_the_row_it_was_left_on() {
        let last = view::REFINE_ROWS.len() - 1;
        assert_eq!(refine_step(0, false), last);
        assert_eq!(refine_step(last, true), 0);
        assert_eq!(refine_step(3, true), 4);
        let mut memory = SearchCriteriaMemory::default();
        assert_eq!(memory.refine_opened(Some(0)), Some(0));
        assert_eq!(memory.refine_opened(Some(1)), None, "already open");
        memory.refine_row = 2;
        assert_eq!(memory.refine_opened(None), None);
        assert_eq!(memory.refine_opened(Some(0)), Some(2));
    }

    #[test]
    fn country_race_rank_and_master_level_submit_their_criterion() {
        for (outcome, criterion) in [
            (
                CriteriaOutcome::SubmitCountry(2),
                SearchCriterion::Country(2),
            ),
            (CriteriaOutcome::SubmitRace(1), SearchCriterion::Race(1)),
            (CriteriaOutcome::SubmitRank(5), SearchCriterion::Rank(5)),
            (
                CriteriaOutcome::SubmitMasterLevels(3, 3),
                SearchCriterion::MasterLevels(3, 3),
            ),
        ] {
            let submit = submit_for(&outcome).unwrap();
            assert_eq!(submit.scope, PlayerSearchScope::CurrentArea);
            assert_eq!(submit.list, SearchList::Criterion(criterion));
        }
    }
}
