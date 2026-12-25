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
use kuluu_render::hud::player_search::ListFocus;
use kuluu_render::hud::search_criteria::{
    self as view, CriteriaKey, CriteriaKind, CriteriaOutcome, NameFocus, RangeField,
    SearchCriteriaNav, SearchPickKind, SearchPickNav, MASTER_LEVEL_MAX, MASTER_LEVEL_MIN,
    UNITY_PICK_ROWS,
};
use kuluu_snapshot::PlayerSearchScope;

use super::chat_availability::SelfChatAvailability;
use super::player_search::{
    PlayerSearchQueries, PlayerSearchSubmit, SearchFilter, SearchList, SearchOrigin,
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
    /// The refine row last chosen, which the refine menu reopens on.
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
                ..SearchFilter::default()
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
                ..SearchFilter::default()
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

/// The search a picked list row sends, how far it asks, and whether the list
/// stays open.
/// `own_unity` is the player's Unity leader id, zero for none.
fn pick_confirm(
    kind: SearchPickKind,
    cursor: usize,
    own_unity: Option<u8>,
) -> Option<(SearchCriterion, PlayerSearchScope, bool)> {
    match kind {
        SearchPickKind::Unity => {
            let leader = match cursor {
                0 => own_unity.filter(|id| *id != 0)?,
                row => u8::try_from(row).ok().filter(|_| row < UNITY_PICK_ROWS)?,
            };
            Some((
                SearchCriterion::Unity(leader),
                PlayerSearchScope::CurrentArea,
                false,
            ))
        }
        SearchPickKind::Monstrosity => {
            let scope = match cursor {
                0 => PlayerSearchScope::CurrentArea,
                1 => PlayerSearchScope::Region,
                2 => PlayerSearchScope::AllAreas,
                _ => return None,
            };
            Some((SearchCriterion::Monstrosity, scope, true))
        }
        SearchPickKind::Comment => {
            let criterion = SearchCriterion::Comment(Genre::from_index(cursor)?);
            Some((criterion, PlayerSearchScope::CurrentArea, false))
        }
    }
}

/// The refine row Up or Down moves to; both ends wrap.
fn refine_step(cursor: usize, down: bool) -> usize {
    let rows = view::REFINE_ROWS.len();
    let step = if down { 1 } else { rows - 1 };
    (cursor.min(rows - 1) + step) % rows
}

/// True when a refine row label opens a criteria window.
fn refine_kind(label: &str) -> Option<CriteriaKind> {
    CriteriaKind::from_search_label(label)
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

    if let Some(mut nav) = stack.search_pick {
        let own_unity = availability
            .as_deref()
            .and_then(SelfChatAvailability::unity_affiliation);
        let mut open = true;
        for key in keys {
            claims.claim(&key);
            if matches_action(bindings, Action::NavCancel, &key) {
                open = false;
                break;
            } else if matches_action(bindings, Action::NavDown, &key) {
                nav.step(true);
            } else if matches_action(bindings, Action::NavUp, &key) {
                nav.step(false);
            } else if matches_action(bindings, Action::NavConfirm, &key) {
                if let Some((criterion, scope, stays)) =
                    pick_confirm(nav.kind, nav.focus.cursor, own_unity)
                {
                    memory.remember_pick(&nav);
                    submits.write(PlayerSearchSubmit {
                        origin,
                        scope,
                        ..criterion_submit(criterion)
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
                let kept = queries.as_deref().and_then(PlayerSearchQueries::conditions);
                submits.write(match kept {
                    Some(kept) if refining => kept.refined(choice),
                    _ => choice,
                });
            }
        }
        return;
    }

    let Some(cursor) = stack.search_refine else {
        return;
    };
    let mut close_refine = false;
    let mut open_kind = None;
    let mut open_area = false;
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
            if label == "Area" {
                open_area = true;
            } else {
                open_kind = refine_kind(label);
            }
            if open_area || open_kind.is_some() {
                memory.refine_row = cursor;
            }
            break;
        } else if matches_action(bindings, Action::NavCancel, &key) {
            claims.claim(&key);
            close_refine = true;
            break;
        }
    }
    if let Some(next) = moved {
        stack.search_refine = Some(next);
    } else if close_refine {
        stack.search_refine = None;
    } else if open_area {
        stack.search_refine = None;
        stack.search_area = Some(ListFocus::default());
    } else if let Some(kind) = open_kind {
        let nav = memory.open(kind, main_level);
        stack.search_criteria = Some(Box::new(nav));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_native::text_input::player_search::SearchConditions;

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
                ..SearchFilter::default()
            }
        );
        assert_eq!(job.name, None);

        let levels = submit_for(&CriteriaOutcome::SubmitLevels(99, 99)).unwrap();
        assert_eq!(levels.scope, PlayerSearchScope::CurrentArea);
        assert_eq!(
            levels.filter,
            SearchFilter {
                levels: Some((99, 99)),
                ..SearchFilter::default()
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
    fn refine_rows_map_to_the_observed_criteria_and_inert_rows() {
        assert_eq!(refine_kind("Area"), None);
        assert_eq!(refine_kind("Name"), Some(CriteriaKind::Name));
        assert_eq!(refine_kind("Job"), Some(CriteriaKind::Job));
        assert_eq!(refine_kind("Country"), Some(CriteriaKind::Country));
        assert_eq!(refine_kind("Race"), Some(CriteriaKind::Race));
        assert_eq!(refine_kind("Level"), Some(CriteriaKind::Level));
        assert_eq!(refine_kind("Master Level"), Some(CriteriaKind::MasterLevel));
        assert_eq!(refine_kind("Rank"), Some(CriteriaKind::Rank));
        for inert in [
            "Request",
            "Unity",
            "Friend",
            "Linkshell",
            "Ballista",
            "Comment",
        ] {
            assert_eq!(refine_kind(inert), None, "{inert}");
        }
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
        let unity = |cursor, own| pick_confirm(SearchPickKind::Unity, cursor, own);
        let leader = |id| Some((SearchCriterion::Unity(id), CurrentArea, false));
        assert_eq!(unity(0, Some(1)), leader(1));
        assert_eq!(unity(2, Some(1)), leader(2));
        assert_eq!(unity(11, None), leader(11));
        assert_eq!(unity(0, Some(0)), None);
        assert_eq!(unity(0, None), None);
        let monstrosity = |cursor| pick_confirm(SearchPickKind::Monstrosity, cursor, None);
        for (cursor, scope) in [(0, CurrentArea), (1, Region), (2, AllAreas)] {
            assert_eq!(
                monstrosity(cursor),
                Some((SearchCriterion::Monstrosity, scope, true)),
                "the list stays open"
            );
        }
        assert_eq!(monstrosity(3), None);
        for (cursor, genre) in Genre::ALL.into_iter().enumerate() {
            assert_eq!(
                pick_confirm(SearchPickKind::Comment, cursor, None),
                Some((SearchCriterion::Comment(genre), CurrentArea, false))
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

    fn kept_area() -> SearchConditions {
        SearchConditions {
            scope: PlayerSearchScope::CurrentArea,
            zone: None,
            filter: SearchFilter::default(),
        }
    }

    fn refine(kept: &SearchConditions, outcome: CriteriaOutcome) -> PlayerSearchSubmit {
        kept.refined(submit_for(&outcome).unwrap())
    }

    #[test]
    fn a_refine_choice_adds_to_the_kept_conditions() {
        let job = refine(&kept_area(), CriteriaOutcome::SubmitJob(1));
        let kept = SearchConditions::of(&job).unwrap();
        let master = refine(&kept, CriteriaOutcome::SubmitMasterLevels(0, 0));
        let kept = SearchConditions::of(&master).unwrap();
        let race = refine(&kept, CriteriaOutcome::SubmitRace(2));
        assert_eq!(race.scope, PlayerSearchScope::CurrentArea);
        assert_eq!(race.list, SearchList::Query);
        assert_eq!(
            race.filter,
            SearchFilter {
                job: Some(1),
                master_levels: Some((0, 0)),
                race: Some(2),
                ..SearchFilter::default()
            }
        );

        let kept = SearchConditions::of(&race).unwrap();
        let name = refine(&kept, CriteriaOutcome::SubmitName("Lobbyrtwo".into()));
        assert_eq!(name.scope, PlayerSearchScope::CurrentArea, "the area stays");
        assert_eq!(name.name, None);
        assert_eq!(name.filter.name.as_deref(), Some("Lobbyrtwo"));
        let second = refine(
            &SearchConditions::of(&name).unwrap(),
            CriteriaOutcome::SubmitJob(7),
        );
        assert_eq!(second.filter.job, Some(7), "a second value replaces");
        assert_eq!(second.filter.name.as_deref(), Some("Lobbyrtwo"));
        assert_eq!(second.filter.race, Some(2));
    }

    #[test]
    fn a_refine_area_choice_keeps_the_other_conditions() {
        let job = refine(&kept_area(), CriteriaOutcome::SubmitJob(1));
        let kept = SearchConditions::of(&job).unwrap();
        let area = PlayerSearchSubmit {
            scope: PlayerSearchScope::CurrentArea,
            origin: SearchOrigin::Menu,
            filter: SearchFilter::default(),
            zone: None,
            name: None,
            list: SearchList::Query,
        };
        assert_eq!(kept.refined_area(area.clone()), job);
        let all = kept.refined_area(PlayerSearchSubmit {
            scope: PlayerSearchScope::AllAreas,
            ..area
        });
        assert_eq!(all.scope, PlayerSearchScope::World);
        assert_eq!(all.filter.job, Some(1));
    }

    #[test]
    fn a_name_search_keeps_its_name_for_the_next_choice() {
        let name = submit_for(&CriteriaOutcome::SubmitName("Lobbyrtwo".into())).unwrap();
        let kept = SearchConditions::of(&name).unwrap();
        let job = refine(&kept, CriteriaOutcome::SubmitJob(2));
        assert_eq!(job.scope, PlayerSearchScope::World);
        assert_eq!(job.name, None);
        assert_eq!(job.filter.name.as_deref(), Some("Lobbyrtwo"));
        assert_eq!(job.filter.job, Some(2));
    }

    #[test]
    fn a_criterion_with_no_combined_form_is_sent_alone() {
        let job = refine(&kept_area(), CriteriaOutcome::SubmitJob(1));
        let kept = SearchConditions::of(&job).unwrap();
        let country = refine(&kept, CriteriaOutcome::SubmitCountry(2));
        assert_eq!(
            country.list,
            SearchList::Criterion(SearchCriterion::Country(2))
        );
        assert_eq!(country.filter, SearchFilter::default());
    }

    #[test]
    fn the_refine_menu_wraps_and_reopens_on_the_last_chosen_row() {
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
