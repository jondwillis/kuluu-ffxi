//! Owns the Quests route that the main menu's Quests row opens: the Quests
//! root and its Vana'Bout objective list.
//!
//! The root lists the quest log rows and the Records of Eminence rows. The
//! Vana'Bout row is enabled only after an s2c 0x111 that holds an objective
//! in log slots 43 to 62; the list shows those objectives in slot order and
//! follows every new 0x111. The reference rules are in
//! docs/vanabout-row-unlock-research-20261202.md. The paired trials in
//! docs/9mxi-lock-bundle-paired-observations-zz67-20261202.json and
//! docs/lock-bundle-ak76-paired-observations-20261204-w46.json showed the
//! root cursor on Current in both row states. That overrides the static
//! prediction of a cursor on Vana'Bout or Objective List.
//!
//! Enter on a removable list row opens the detail and removal prompt, which
//! `vanabout_removal` owns.
//!
//! The Records of Eminence Current and Objective List rows open the pages
//! of `eminence` when its plugin publishes an [`EminenceEntry`]; without it
//! they open nothing. Objective List opens only once the session's RoE state
//! is ready.
//!
//! The root has one row per selectable entry. Up and Down wrap over the
//! enabled rows, as the reference did on 2026-12-26
//! (docs/roe-claim-remove-paired-implement-084c-w737-20261226.json).
//! The Records of Eminence
//! heading, the Current count out of 30 and the Plaudits, Sparks, Deeds and
//! Number Completed values from the session's RoE state go to the quest
//! journal presentation through [`QuestJournalView`]. The reference shows 0
//! for every value before s2c 0x110 arrives. Unity Accolades is the Unity
//! word of s2c 0x061, shown as 0 until the first s2c 0x119
//! (docs/roe-data-sources-20261215.md, "Header values").
//!
//! The quest Current and Completed rows open the region lists that
//! `quest_journal` publishes; they open nothing until those pages exist.

use std::ops::RangeInclusive;

use bevy::prelude::*;
use ffxi_dat::roe_objective::RoeObjectiveTable;
use kuluu_render::hud::menu_navigation::{
    MenuActionId, MenuNavigationSet, MenuPageContent, MenuPageId, MenuPresentation, MenuProviderId,
    MenuProviderRow, MenuProviders, MenuRoute, MenuRowAction, MenuRowId, MenuSurface,
    MenuVerticalPolicy, ProviderMenuInputAvailable,
};
use kuluu_render::hud::quest_journal::{
    list_page, QuestJournalPresentationAvailable, QuestJournalView, QuestsRootView,
};
use kuluu_render::hud::vanabout_list::{
    VanaboutListPresentationAvailable, VanaboutListRow, VanaboutListView, VanaboutRowClass,
};
use kuluu_render::{InputMode, MenuKind, MenuLevel, SceneState};
use kuluu_session::state::AgentCommand;
use kuluu_snapshot::{RoeActiveLog, RoeState, Stage};

use super::eminence::EminenceEntry;
use crate::view_native::input::CommandTx;
use crate::view_native::{AppPhase, DatRootRes};

pub(super) const OWNER: MenuProviderId = MenuProviderId("native-quests");

/// The Vana'Bout objective list.
pub const VANABOUT_PAGE: MenuPageId = kuluu_render::hud::vanabout_list::VANABOUT_PAGE;

/// The log slots that hold Vana'Bout objectives.
const VANABOUT_SLOTS: RangeInclusive<usize> = 43..=62;
/// The Vana'Bout slots whose objectives the player can remove.
const REMOVABLE_SLOTS: RangeInclusive<usize> = 43..=52;
/// A list row whose id is also in one of these slots is pinned.
const PINNED_SLOTS: [usize; 2] = [63, 42];

/// The root rows, labelled as 77.DAT entries 59, 60, 109, 110 and 520.
const CURRENT_QUESTS: MenuRowId = MenuRowId(1);
const COMPLETED_QUESTS: MenuRowId = MenuRowId(2);
const CURRENT_OBJECTIVES: MenuRowId = MenuRowId(3);
const OBJECTIVE_LIST: MenuRowId = MenuRowId(4);
const VANABOUT: MenuRowId = MenuRowId(5);
const OBJECTIVE_LIST_ROW: usize = 3;
const VANABOUT_ROW: usize = 4;

/// The install's Records of Eminence objectives. Empty when the install's
/// table is unavailable.
#[derive(Resource, Default)]
pub struct RoeObjectives(pub RoeObjectiveTable);

pub struct QuestsMenuPlugin;

impl Plugin for QuestsMenuPlugin {
    fn build(&self, app: &mut App) {
        crate::view_native::slash_commands::register_quest_commands(app);
        app.init_resource::<MenuProviders>();
        app.world_mut()
            .resource_mut::<MenuProviders>()
            .register(MenuRoute::Quests, OWNER)
            .expect("Quests requires one route owner");
        app.init_resource::<RoeObjectives>()
            .init_resource::<VanaboutListView>()
            .init_resource::<QuestJournalView>()
            .add_systems(
                Update,
                load_objectives.run_if(resource_exists_and_changed::<DatRootRes>),
            )
            .add_systems(
                Update,
                (publish, leave_dim_vanabout_row)
                    .chain()
                    .in_set(MenuNavigationSet::Providers)
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(Update, request_totals.run_if(in_state(AppPhase::InGame)))
            .add_systems(OnExit(AppPhase::InGame), reset);
    }
}

/// Asks for new Records of Eminence totals each time the Quests root comes to the
/// front (docs/charts/packet-requests-not-sent.md#unity-and-records). The session
/// sends nothing while the last answer is outstanding.
fn request_totals(
    mode: Option<Res<InputMode>>,
    cmd_tx: Option<Res<CommandTx>>,
    mut open: Local<bool>,
) {
    if super::provider_menu::root_opened(mode.as_deref(), MenuRoute::Quests, &mut open) {
        if let Some(cmd_tx) = cmd_tx {
            let _ = cmd_tx.0.try_send(AgentCommand::RequestRoeTotals);
        }
    }
}

fn load_objectives(root: Res<DatRootRes>, mut objectives: ResMut<RoeObjectives>) {
    objectives.0 = root
        .get()
        .map(|root| RoeObjectiveTable::open_from_root(root))
        .unwrap_or_default();
}

fn reset(
    mut providers: ResMut<MenuProviders>,
    mut view: ResMut<VanaboutListView>,
    mut journal_view: ResMut<QuestJournalView>,
) {
    providers.clear_route(MenuRoute::Quests);
    view.rows.clear();
    journal_view.root = None;
}

/// The Vana'Bout objectives of the log: each non-empty slot 43 to 62 with
/// its slot number. A slot is empty when its record id is zero; its count
/// does not matter.
fn vanabout_slots(
    log: &RoeActiveLog,
) -> impl Iterator<Item = (usize, kuluu_snapshot::RoeLogSlot)> + '_ {
    log.slots
        .iter()
        .copied()
        .enumerate()
        .filter(|(slot, record)| VANABOUT_SLOTS.contains(slot) && record.id != 0)
}

/// Whether the Quests root enables its Vana'Bout row. `None` means no
/// s2c 0x111 has arrived. Other RoE packets do not matter.
pub fn vanabout_available(log: Option<&RoeActiveLog>) -> bool {
    log.is_some_and(|log| vanabout_slots(log).next().is_some())
}

/// The Vana'Bout list: one row per non-empty slot 43 to 62, in slot order.
pub fn vanabout_rows(log: &RoeActiveLog, objectives: &RoeObjectiveTable) -> Vec<VanaboutListRow> {
    let pinned_ids: Vec<u16> = PINNED_SLOTS
        .iter()
        .filter_map(|&slot| log.slots.get(slot).map(|record| record.id))
        .filter(|&id| id != 0)
        .collect();
    vanabout_slots(log)
        .map(|(slot, record)| {
            let objective = objectives.get(record.id);
            let required = objective.map(|objective| objective.required);
            let class = if required.is_some_and(|required| record.count >= required) {
                VanaboutRowClass::Completable
            } else if pinned_ids.contains(&record.id) {
                VanaboutRowClass::Pinned
            } else {
                VanaboutRowClass::InLog
            };
            VanaboutListRow {
                slot: slot as u8,
                id: record.id,
                name: objective.map(|objective| objective.name.clone()),
                count: record.count,
                required,
                removable: REMOVABLE_SLOTS.contains(&slot) && objective.is_some(),
                class,
                record_dot: false,
            }
        })
        .collect()
}

fn row(id: MenuRowId, label: &str, enabled: bool, action: MenuRowAction) -> MenuProviderRow {
    MenuProviderRow {
        note: None,
        id,
        label: label.into(),
        help: String::new(),
        enabled,
        action,
    }
}

fn page(title: &str, rows: Vec<MenuProviderRow>, surface: MenuSurface) -> MenuPageContent {
    MenuPageContent {
        title: title.into(),
        rows,
        vertical: MenuVerticalPolicy::Clamp,
        presentation: MenuPresentation {
            surface,
            ..default()
        },
    }
}

/// The Quests root. The Vana'Bout row is dim until [`vanabout_available`].
/// `eminence` gives the pages the Records of Eminence rows open, with the
/// Objective List page only once the session's RoE state is ready. With
/// `owned` the quest journal presentation draws the page.
fn root_page(
    vanabout: bool,
    eminence: (Option<MenuPageId>, Option<MenuPageId>),
    current: usize,
    owned: bool,
    home: usize,
) -> MenuPageContent {
    let open =
        |page: Option<MenuPageId>| page.map_or(MenuRowAction::ReadOnly, MenuRowAction::OpenPage);
    let mut current_objectives = row(CURRENT_OBJECTIVES, "Current", true, open(eminence.0));
    current_objectives.note = Some(format!("{current}/{}", RoeActiveLog::SET_SLOTS));
    let surface = if owned {
        MenuSurface::FeatureOwned
    } else {
        MenuSurface::Generic
    };
    let mut content = page(
        "Quests",
        vec![
            row(
                CURRENT_QUESTS,
                "Current",
                true,
                MenuRowAction::OpenPage(list_page(false, home)),
            ),
            row(
                COMPLETED_QUESTS,
                "Completed",
                true,
                MenuRowAction::OpenPage(list_page(true, home)),
            ),
            current_objectives,
            row(OBJECTIVE_LIST, "Objective List", true, open(eminence.1)),
            row(
                VANABOUT,
                "Vana'Bout",
                vanabout,
                MenuRowAction::OpenPage(VANABOUT_PAGE),
            ),
        ],
        surface,
    );
    content.presentation.retain_root_backdrop = owned;
    content.vertical = MenuVerticalPolicy::WrapEnabled;
    content
}

/// The Unity Accolades total of the root's block: 0 until a complete s2c
/// 0x119 has arrived, then the value of the last s2c 0x061.
fn unity_accolades(snapshot: &kuluu_snapshot::SceneSnapshot) -> u32 {
    if !snapshot.ability_recasts_received {
        return 0;
    }
    snapshot.unity_info.unity_points.unwrap_or(0)
}

/// The leading bytes of the completed set that Number Completed counts, so
/// objective ids from 2968 up are left out (docs/roe-data-sources-20261215.md,
/// "Header values").
const COUNTED_COMPLETED_BYTES: usize = 371;

/// The Records of Eminence block beside the root rows.
fn root_view(roe: &RoeState, current: usize, unity_accolades: u32) -> QuestsRootView {
    let currencies = roe.currencies.unwrap_or_default();
    let completed: u32 = roe
        .completed
        .iter()
        .take(COUNTED_COMPLETED_BYTES)
        .map(|byte| byte.count_ones())
        .sum();
    let counters = [
        ("Plaudits", currencies.plaudits.into()),
        ("Sparks", currencies.sparks),
        ("Unity Accolades", unity_accolades),
        ("Deeds", currencies.deeds.into()),
        ("Number Completed", completed),
    ];
    QuestsRootView {
        heading: "Records of Eminence".into(),
        current_count: format!("{current}/{}", RoeActiveLog::SET_SLOTS),
        counters: counters
            .into_iter()
            .map(|(label, value): (&str, u32)| (label.to_owned(), value.to_string()))
            .collect(),
    }
}

/// The Vana'Bout list page. With `owned` the list window draws the names,
/// gauges and counts from [`VanaboutListView`]. Without it the generic list
/// puts the count in each label.
fn vanabout_page(rows: &[VanaboutListRow], owned: bool) -> MenuPageContent {
    let rows = rows
        .iter()
        .map(|view| {
            let name = view.name.clone().unwrap_or_default();
            let label = match (owned, view.progress_text()) {
                (false, Some(progress)) => format!("{name}  {progress}"),
                _ => name,
            };
            MenuProviderRow {
                note: None,
                id: MenuRowId(u64::from(view.slot)),
                label,
                help: String::new(),
                enabled: true,
                action: if view.name.is_some() {
                    MenuRowAction::Domain(MenuActionId(u64::from(view.slot)))
                } else {
                    MenuRowAction::ReadOnly
                },
            }
        })
        .collect();
    let surface = if owned {
        MenuSurface::FeatureOwned
    } else {
        MenuSurface::Generic
    };
    let mut content = page("RoE", rows, surface);
    content.vertical = MenuVerticalPolicy::Wrap;
    // The reference keeps Commands drawn while the list is open.
    content.presentation.retain_root_backdrop = owned;
    content
}

/// The region the quest lists open on: the own nation's, which the region
/// order puts at the nation's index. San d'Oria until the nation arrives.
fn home_region(snapshot: &kuluu_snapshot::SceneSnapshot) -> usize {
    snapshot
        .mission_log
        .current
        .map_or(0, |current| usize::from(current.nation.min(2)))
}

fn publish(
    scene: Option<Res<SceneState>>,
    input: Option<Res<ProviderMenuInputAvailable>>,
    objectives: Res<RoeObjectives>,
    presenter: Option<Res<VanaboutListPresentationAvailable>>,
    eminence: Option<Res<EminenceEntry>>,
    mut view: ResMut<VanaboutListView>,
    mut providers: ResMut<MenuProviders>,
    journal: Option<Res<QuestJournalPresentationAvailable>>,
    mut journal_view: ResMut<QuestJournalView>,
) {
    let snapshot = scene
        .as_deref()
        .map(|scene| &scene.snapshot)
        .filter(|snapshot| {
            input.is_some()
                && snapshot.stage == Stage::InZone
                && snapshot.self_char_id.is_some_and(|id| id != 0)
        });
    let Some(snapshot) = snapshot else {
        providers.clear_route(MenuRoute::Quests);
        if journal_view.root.is_some() {
            journal_view.root = None;
        }
        return;
    };
    let log = snapshot.roe_active_log.as_ref();
    let rows = log
        .map(|log| vanabout_rows(log, &objectives.0))
        .unwrap_or_default();
    view.set_if_neq(VanaboutListView { rows });
    let current = log.map_or(0, |log| log.current_slots().len());
    let block = Some(root_view(&snapshot.roe, current, unity_accolades(snapshot)));
    if journal_view.root != block {
        journal_view.root = block;
    }
    let pages = [
        (
            MenuPageId::ROOT,
            root_page(
                vanabout_available(log),
                (
                    eminence.as_deref().map(|entry| entry.current),
                    eminence
                        .as_deref()
                        .filter(|_| snapshot.roe.ready)
                        .map(|entry| entry.objective_list),
                ),
                current,
                journal.is_some(),
                home_region(snapshot),
            ),
        ),
        (
            VANABOUT_PAGE,
            vanabout_page(&view.rows, presenter.is_some()),
        ),
    ];
    for (page, content) in pages {
        providers
            .publish_presented(MenuRoute::Quests, OWNER, page, content)
            .expect("Quests owns its pages");
    }
}

/// When the Vana'Bout row turns dim under the root cursor, the cursor moves
/// to Objective List. The reference did this after a live empty 0x111 with
/// its list open (result V5 of
/// docs/lock-bundle-ak76-paired-observations-20261204-w46.json). A new open
/// still starts on Current.
fn leave_dim_vanabout_row(scene: Option<Res<SceneState>>, mode: Option<ResMut<InputMode>>) {
    let Some(mut mode) = mode else {
        return;
    };
    let available = scene
        .as_deref()
        .is_some_and(|scene| vanabout_available(scene.snapshot.roe_active_log.as_ref()));
    let root = MenuKind::Provided {
        route: MenuRoute::Quests,
        page: MenuPageId::ROOT,
    };
    let stranded = |level: &MenuLevel| level.kind == root && level.cursor == VANABOUT_ROW;
    let InputMode::Menu(stack) = &*mode else {
        return;
    };
    if available || !stack.levels.iter().any(stranded) {
        return;
    }
    let InputMode::Menu(stack) = &mut *mode else {
        return;
    };
    for level in stack.levels.iter_mut().filter(|level| stranded(level)) {
        level.cursor = OBJECTIVE_LIST_ROW;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render::hud::menu_navigation::{MenuNavigationPlugin, MenuProjection};
    use kuluu_render::MenuStack;
    use kuluu_snapshot::RoeLogSlot;

    const SLOTS: usize = 64;

    fn log(records: &[(usize, u16, u32)]) -> RoeActiveLog {
        let mut slots = vec![RoeLogSlot::default(); SLOTS];
        for &(slot, id, count) in records {
            slots[slot] = RoeLogSlot { id, count };
        }
        RoeActiveLog { slots }
    }

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<AppPhase>()
            .insert_resource(ProviderMenuInputAvailable)
            .insert_resource(SceneState::default())
            .insert_resource(InputMode::World)
            .add_plugins((MenuNavigationPlugin, QuestsMenuPlugin));
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.stage = Stage::InZone;
            scene.snapshot.self_char_id = Some(7);
            scene.snapshot.zone_generation = 3;
        }
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::InGame);
        app.update();
        app.update();
        app
    }

    fn set_log(app: &mut App, log: Option<RoeActiveLog>) {
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .roe_active_log = log;
        app.update();
    }

    fn projection(app: &App, page: MenuPageId) -> MenuProjection {
        app.world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Quests, page)
            .unwrap()
            .clone()
    }

    fn vanabout_enabled(app: &App) -> bool {
        let root = projection(app, MenuPageId::ROOT);
        root.rows
            .iter()
            .find(|row| row.id == VANABOUT)
            .unwrap()
            .enabled
    }

    #[test]
    fn the_row_is_dim_without_an_active_log() {
        assert!(!vanabout_available(None));
        let mut app = app();
        assert!(app
            .world()
            .resource::<MenuProviders>()
            .root_ready(MenuRoute::Quests));
        assert!(!vanabout_enabled(&app));
        set_log(&mut app, Some(log(&[(62, 3106, 0)])));
        assert!(vanabout_enabled(&app));
        set_log(&mut app, None);
        assert!(!vanabout_enabled(&app));
    }

    #[test]
    fn slot_62_with_count_zero_enables_the_row() {
        assert!(vanabout_available(Some(&log(&[(62, 3106, 0)]))));
    }

    #[test]
    fn a_count_without_a_record_id_leaves_the_row_dim() {
        assert!(!vanabout_available(Some(&log(&[(43, 0, 1)]))));
    }

    #[test]
    fn records_outside_slots_43_to_62_leave_the_row_dim() {
        assert!(!vanabout_available(Some(&log(&[]))));
        assert!(!vanabout_available(Some(&log(&[
            (0, 1, 0),
            (42, 2987, 1),
            (63, 2988, 1)
        ]))));
        assert!(vanabout_available(Some(&log(&[(43, 2987, 1)]))));
    }

    /// The predicate reads only the active log. Kuluu keeps no s2c 0x110
    /// state, so Plaudits and other point packets cannot enable the row.
    #[test]
    fn other_packets_without_an_active_log_leave_the_row_dim() {
        let mut app = app();
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.currencies_1 = vec![1; 16];
            scene.snapshot.roe_active_log = None;
        }
        app.update();
        assert!(!vanabout_enabled(&app));
    }

    #[test]
    fn the_vanabout_page_wraps_down_only() {
        let page = vanabout_page(&[], true);
        assert_eq!(page.vertical, MenuVerticalPolicy::Wrap);
    }

    #[test]
    fn the_root_wraps_over_its_enabled_rows() {
        let page = root_page(false, (None, None), 0, true, 0);
        assert_eq!(page.vertical, MenuVerticalPolicy::WrapEnabled);
    }

    #[test]
    fn the_root_opens_on_current_in_both_row_states() {
        let mut app = app();
        for state in [None, Some(log(&[(62, 3106, 0)]))] {
            set_log(&mut app, state);
            let mut stack = MenuStack::root();
            stack.push(MenuKind::Provided {
                route: MenuRoute::Quests,
                page: MenuPageId::ROOT,
            });
            assert_eq!(stack.current().unwrap().cursor, 0);
            let root = projection(&app, MenuPageId::ROOT);
            assert_eq!(root.rows[0].id, CURRENT_QUESTS);
            assert_eq!(root.rows[0].label, "Current");
        }
        let root = projection(&app, MenuPageId::ROOT);
        let labels: Vec<_> = root.rows.iter().map(|row| row.label.as_str()).collect();
        assert_eq!(
            labels,
            [
                "Current",
                "Completed",
                "Current",
                "Objective List",
                "Vana'Bout",
            ]
        );
        assert_eq!(
            root.rows[0].action,
            MenuRowAction::OpenPage(list_page(false, 0))
        );
        assert_eq!(
            root.rows[VANABOUT_ROW].action,
            MenuRowAction::OpenPage(VANABOUT_PAGE)
        );
    }

    #[test]
    fn the_root_shows_the_count_and_the_currency_block() {
        let roe = RoeState {
            currencies: Some(kuluu_snapshot::RoeCurrencies {
                sparks: 1234,
                deeds: 56,
                plaudits: 789,
                ..default()
            }),
            ..default()
        };
        let values = |view: QuestsRootView| {
            let mut values = vec![view.current_count];
            values.extend(view.counters.into_iter().map(|(_, value)| value));
            values
        };
        assert_eq!(
            values(root_view(&RoeState::default(), 0, 0)),
            ["0/30", "0", "0", "0", "0", "0"]
        );
        assert_eq!(
            values(root_view(&roe, 2, 300)),
            ["2/30", "789", "1234", "300", "56", "0"]
        );
    }

    #[test]
    fn number_completed_stops_at_the_counted_bytes() {
        let mut completed = vec![0u8; RoeState::COMPLETED_BYTES];
        for id in [1usize, COUNTED_COMPLETED_BYTES * 8 - 1, 4044] {
            completed[id >> 3] |= 1 << (id & 7);
        }
        let roe = RoeState {
            completed,
            ..default()
        };
        let view = root_view(&roe, 0, 0);
        assert_eq!(
            view.counters.last(),
            Some(&("Number Completed".to_owned(), "2".to_owned()))
        );
    }

    #[test]
    fn unity_accolades_wait_for_the_first_ability_recast_list() {
        let mut snapshot = kuluu_snapshot::SceneSnapshot::default();
        snapshot.unity_info.unity_points = Some(300);
        assert_eq!(unity_accolades(&snapshot), 0);
        snapshot.ability_recasts_received = true;
        assert_eq!(unity_accolades(&snapshot), 300);
        snapshot.unity_info.unity_points = None;
        assert_eq!(unity_accolades(&snapshot), 0);
    }

    #[test]
    fn rows_are_compacted_in_slot_order_with_their_progress() {
        let table = RoeObjectiveTable::default();
        let rows = vanabout_rows(
            &log(&[(43, 2987, 1), (45, 2990, 3), (53, 3064, 1), (62, 3106, 0)]),
            &table,
        );
        let slots: Vec<_> = rows.iter().map(|row| (row.slot, row.id)).collect();
        assert_eq!(slots, [(43, 2987), (45, 2990), (53, 3064), (62, 3106)]);
        assert!(rows
            .iter()
            .all(|row| row.name.is_none() && row.required.is_none()));
        assert!(
            rows.iter().all(|row| !row.removable),
            "a row without a record cannot be removed"
        );
    }

    fn objectives(records: &[(u16, &str, u32)]) -> RoeObjectiveTable {
        RoeObjectiveTable::from_objectives(records.iter().map(|&(id, name, required)| {
            ffxi_dat::roe_objective::RoeObjective {
                id,
                date: 0,
                repeatable: false,
                name: name.into(),
                description: String::new(),
                next_page: String::new(),
                required,
                sparks: 0,
                exp: 0,
                capacity_points: 0,
                accolades: 0,
            }
        }))
    }

    #[test]
    fn slots_43_to_52_are_removable_and_53_to_62_are_fixed() {
        let table = objectives(&[
            (2987, "A", 3),
            (2988, "B", 1),
            (3064, "C", 80),
            (3106, "D", 1),
        ]);
        let rows = vanabout_rows(
            &log(&[(43, 2987, 1), (52, 2988, 1), (53, 3064, 1), (62, 3106, 0)]),
            &table,
        );
        let removable: Vec<_> = rows.iter().map(|row| (row.slot, row.removable)).collect();
        assert_eq!(
            removable,
            [(43, true), (52, true), (53, false), (62, false)]
        );
        assert_eq!(rows[0].name.as_deref(), Some("A"));
        assert_eq!(rows[0].progress_text().as_deref(), Some("1/3"));
    }

    #[test]
    fn colour_classes_follow_the_reference_order() {
        let table = objectives(&[(2987, "A", 3), (2988, "B", 1), (2990, "C", 1)]);
        let rows = vanabout_rows(
            &log(&[
                (43, 2987, 1),
                (44, 2988, 2),
                (45, 2990, 0),
                (63, 2988, 0),
                (42, 2990, 0),
            ]),
            &table,
        );
        let classes: Vec<_> = rows.iter().map(|row| row.class).collect();
        assert_eq!(
            classes,
            [
                VanaboutRowClass::InLog,
                VanaboutRowClass::Completable,
                VanaboutRowClass::Pinned
            ],
            "a reached count wins over a pinned id"
        );
    }

    #[test]
    fn a_new_active_log_rebuilds_the_list() {
        let mut app = app();
        set_log(&mut app, Some(log(&[(43, 2987, 1), (62, 3106, 0)])));
        assert_eq!(projection(&app, VANABOUT_PAGE).rows.len(), 2);
        assert_eq!(app.world().resource::<VanaboutListView>().rows.len(), 2);
        set_log(&mut app, Some(log(&[])));
        assert!(projection(&app, VANABOUT_PAGE).rows.is_empty());
        assert!(app.world().resource::<VanaboutListView>().rows.is_empty());
        assert!(!vanabout_enabled(&app));
    }

    fn root_cursor(app: &App) -> usize {
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            panic!("menu");
        };
        stack.levels[1].cursor
    }

    #[test]
    fn a_row_that_turns_dim_under_the_cursor_sends_it_to_objective_list() {
        let mut app = app();
        set_log(&mut app, Some(log(&[(62, 3106, 0)])));
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Provided {
            route: MenuRoute::Quests,
            page: MenuPageId::ROOT,
        });
        stack.current_mut().unwrap().cursor = VANABOUT_ROW;
        stack.push(MenuKind::Provided {
            route: MenuRoute::Quests,
            page: VANABOUT_PAGE,
        });
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(stack);
        app.update();
        assert_eq!(root_cursor(&app), VANABOUT_ROW);
        set_log(&mut app, Some(log(&[])));
        assert_eq!(root_cursor(&app), OBJECTIVE_LIST_ROW);
        assert_eq!(
            projection(&app, MenuPageId::ROOT).rows[OBJECTIVE_LIST_ROW].id,
            OBJECTIVE_LIST
        );
    }

    #[test]
    fn the_list_window_owns_the_page_when_present() {
        let mut app = app();
        set_log(&mut app, Some(log(&[(62, 3106, 0)])));
        assert_eq!(
            projection(&app, VANABOUT_PAGE).presentation.surface,
            MenuSurface::Generic
        );
        app.insert_resource(VanaboutListPresentationAvailable);
        app.update();
        let page = projection(&app, VANABOUT_PAGE);
        assert_eq!(page.title, "RoE");
        assert_eq!(page.presentation.surface, MenuSurface::FeatureOwned);
        assert!(
            page.presentation.retain_root_backdrop,
            "Commands stays drawn under the list"
        );
    }

    #[test]
    fn the_route_clears_outside_a_zone() {
        let mut app = app();
        app.world_mut().resource_mut::<SceneState>().snapshot.stage = Stage::Zoning;
        app.update();
        assert!(!app
            .world()
            .resource::<MenuProviders>()
            .root_ready(MenuRoute::Quests));
    }

    /// The installed table names and sizes the rows of fixture
    /// `roe-activelog-0x111-vanabout-unlock-slot62-count0`. Self-skips
    /// without a supported install.
    #[test]
    fn installed_objectives_name_the_lizard_skins_row() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        let table = RoeObjectiveTable::open_from_root(&root);
        if table.is_empty() {
            eprintln!("skipping: unsupported client {}", root.profile().name());
            return;
        }
        let rows = vanabout_rows(&log(&[(62, 3106, 0), (43, 2987, 1)]), &table);
        let lizard = &rows[1];
        assert_eq!(lizard.name.as_deref(), Some("Lizard Skins (VBD)"));
        assert_eq!(lizard.progress_text().as_deref(), Some("0/1"));
        assert_eq!(lizard.gauge_fraction(), 0.0);
        assert!(!lizard.removable);
        assert_eq!(rows[0].progress_text().as_deref(), Some("1/3"));
        assert!(rows[0].removable);
        assert_eq!(rows[0].class, VanaboutRowClass::InLog);
    }
}
