use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::ButtonState;
use bevy::prelude::*;
use ffxi_dat::roe_category::{
    RoeCategory, RoeCategoryTree, RoeChild, RoeChildKey, RoeCondition, ROE_ROOT_KEY,
};
use ffxi_dat::roe_objective::{RoeObjective, RoeObjectiveTable};
use kuluu_render::hud::menu_navigation::{
    MenuActionId, MenuNavigationPlugin, MenuPageId, MenuProjection, MenuProviders, MenuRoute,
    MenuRowAction, MenuRowId, MenuRowSelection, MenuSurface, ProviderMenuInputAvailable,
};
use kuluu_render::hud::vanabout_detail::{
    DetailQuestion, DetailState, QuestsDetailOverlay, VanaboutDetailPresentationAvailable,
};
use kuluu_render::hud::vanabout_list::{
    QuestsListPages, VanaboutListPresentationAvailable, VanaboutRowClass,
};
use kuluu_render::{InputMode, MenuKind, MenuStack, SceneState};
use kuluu_snapshot::{RoeActiveLog, RoeLogSlot, RoeState, Stage};

use super::model::{
    category_page, rewards_text, EminenceRequest, ObjectiveStatus, CURRENT_PAGE, DETAIL_PAGE, NO,
    NO_CURRENT, NO_CURSOR, YES, YES_CURSOR,
};
use super::EminencePlugin;
use crate::view_native::text_input::provider_menu::ProviderMenuAction;
use crate::view_native::text_input::quests_menu::{QuestsMenuPlugin, RoeObjectives};
use crate::view_native::text_input::WorldKeyClaims;
use crate::view_native::AppPhase;

const FIRST_STEP: u16 = 1;
const BASICS: u16 = ROE_ROOT_KEY + 1;
const OTHER: u16 = ROE_ROOT_KEY + 2;
const TUTORIAL: u16 = ROE_ROOT_KEY + 3;
const LATER: u16 = 2;

fn objective(id: u16, name: &str, required: u32) -> RoeObjective {
    RoeObjective {
        id,
        date: 0,
        repeatable: false,
        name: name.into(),
        description: "Open the main menu.".into(),
        next_page: String::new(),
        required,
        sparks: 100,
        exp: 300,
        capacity_points: 0,
        accolades: 0,
    }
}

fn child(key: RoeChildKey, first: RoeCondition) -> RoeChild {
    RoeChild {
        key,
        conditions: [
            first,
            RoeCondition::Always,
            RoeCondition::Always,
            RoeCondition::Always,
        ],
    }
}

fn category(key: u16, name: &str, children: Vec<RoeChild>) -> RoeCategory {
    RoeCategory {
        key,
        name: name.into(),
        children,
    }
}

/// Root > Tutorial, Other; Tutorial > Basics; Basics > First Step Forward
/// and an objective that shows only after First Step Forward is completed.
fn tree() -> RoeCategoryTree {
    let always = RoeCondition::Always;
    RoeCategoryTree::from_categories([
        category(
            ROE_ROOT_KEY,
            "",
            vec![
                child(RoeChildKey::Category(TUTORIAL), always),
                child(RoeChildKey::Category(OTHER), always),
            ],
        ),
        category(
            TUTORIAL,
            "Tutorial",
            vec![child(RoeChildKey::Category(BASICS), always)],
        ),
        category(OTHER, "Other", Vec::new()),
        category(
            BASICS,
            "Basics",
            vec![
                child(RoeChildKey::Objective(FIRST_STEP), always),
                child(
                    RoeChildKey::Objective(LATER),
                    RoeCondition::ObjectiveCompleted(FIRST_STEP),
                ),
            ],
        ),
    ])
}

fn log(records: &[(usize, u16, u32)]) -> RoeActiveLog {
    let mut slots = vec![RoeLogSlot::default(); 64];
    for &(slot, id, count) in records {
        slots[slot] = RoeLogSlot { id, count };
    }
    RoeActiveLog { slots }
}

fn base_app(eminence: bool) -> App {
    let mut app = App::new();
    app.add_plugins(bevy::state::app::StatesPlugin)
        .init_state::<AppPhase>()
        .insert_resource(ProviderMenuInputAvailable)
        .insert_resource(SceneState::default())
        .insert_resource(InputMode::World)
        .insert_resource(VanaboutListPresentationAvailable)
        .insert_resource(VanaboutDetailPresentationAvailable)
        .add_message::<ProviderMenuAction>()
        .add_plugins((MenuNavigationPlugin, QuestsMenuPlugin));
    if eminence {
        app.add_plugins(EminencePlugin);
        app.world_mut()
            .resource_mut::<super::model::RoeCategories>()
            .0 = tree();
    }
    {
        let mut scene = app.world_mut().resource_mut::<SceneState>();
        scene.snapshot.stage = Stage::InZone;
        scene.snapshot.self_char_id = Some(7);
        scene.snapshot.roe_active_log = Some(log(&[]));
        scene.snapshot.roe.ready = true;
    }
    app.world_mut().resource_mut::<RoeObjectives>().0 = RoeObjectiveTable::from_objectives([
        objective(FIRST_STEP, "First Step Forward", 1),
        objective(LATER, "Later Step", 1),
    ]);
    app.world_mut()
        .resource_mut::<NextState<AppPhase>>()
        .set(AppPhase::InGame);
    for _ in 0..3 {
        app.update();
    }
    app
}

fn projection(app: &App, page: MenuPageId) -> Option<MenuProjection> {
    app.world()
        .resource::<MenuProviders>()
        .projection(MenuRoute::Quests, page)
        .cloned()
}

fn labels(app: &App, page: MenuPageId) -> Vec<String> {
    projection(app, page)
        .unwrap()
        .rows
        .iter()
        .map(|row| row.label.clone())
        .collect()
}

fn root_action(app: &App, index: usize) -> MenuRowAction {
    projection(app, MenuPageId::ROOT).unwrap().rows[index].action
}

fn set_log(app: &mut App, records: &[(usize, u16, u32)]) {
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .roe_active_log = Some(log(records));
    app.update();
}

fn open(app: &mut App, pages: &[MenuPageId]) {
    let mut stack = MenuStack::root();
    stack.push(MenuKind::Provided {
        route: MenuRoute::Quests,
        page: MenuPageId::ROOT,
    });
    for &page in pages {
        stack.push(MenuKind::Provided {
            route: MenuRoute::Quests,
            page,
        });
    }
    *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(stack);
    app.update();
}

fn select(app: &mut App, page: MenuPageId, row: MenuRowId) {
    let projection = projection(app, page).unwrap();
    let action = match projection.rows.iter().find(|r| r.id == row).unwrap().action {
        MenuRowAction::Domain(action) => action,
        other => panic!("row {row:?} is {other:?}"),
    };
    app.world_mut().write_message(ProviderMenuAction {
        selection: MenuRowSelection {
            projection: projection.key,
            row,
        },
        action,
    });
    app.update();
}

fn top(app: &App) -> (MenuKind, usize, usize) {
    let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
        panic!("menu");
    };
    let level = stack.current().unwrap();
    (level.kind, level.cursor, stack.levels.len())
}

fn pop(app: &mut App) {
    if let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() {
        stack.pop();
    }
    app.update();
}

fn requests(app: &mut App) -> Vec<EminenceRequest> {
    app.world_mut()
        .resource_mut::<Messages<EminenceRequest>>()
        .drain()
        .collect()
}

fn prompt_kind() -> MenuKind {
    MenuKind::Provided {
        route: MenuRoute::Quests,
        page: DETAIL_PAGE,
    }
}

fn overlay_question(app: &App) -> Option<(bool, DetailQuestion)> {
    app.world()
        .resource::<QuestsDetailOverlay>()
        .0
        .as_ref()
        .map(|view| (view.detail.prompt, view.detail.question))
}

const FIRST_STEP_ROW: MenuRowId = MenuRowId(FIRST_STEP as u64);

#[test]
fn without_the_plugin_the_quests_root_keeps_its_rows_and_opens_nothing() {
    let app = base_app(false);
    assert!(app
        .world()
        .resource::<MenuProviders>()
        .root_ready(MenuRoute::Quests));
    assert_eq!(
        labels(&app, MenuPageId::ROOT),
        [
            "Current",
            "Completed",
            "Current",
            "Objective List",
            "Vana'Bout"
        ]
    );
    assert_eq!(root_action(&app, 2), MenuRowAction::ReadOnly);
    assert_eq!(root_action(&app, 3), MenuRowAction::ReadOnly);
    assert!(projection(&app, CURRENT_PAGE).is_none());
}

#[test]
fn the_root_rows_open_current_and_the_objective_list_once_ready() {
    let mut app = base_app(true);
    assert_eq!(root_action(&app, 2), MenuRowAction::OpenPage(CURRENT_PAGE));
    let surface = projection(&app, CURRENT_PAGE).unwrap().presentation.surface;
    assert_eq!(surface, MenuSurface::FeatureOwned);
    assert_eq!(
        root_action(&app, 3),
        MenuRowAction::OpenPage(category_page(ROE_ROOT_KEY))
    );
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .roe
        .ready = false;
    app.update();
    assert_eq!(root_action(&app, 2), MenuRowAction::OpenPage(CURRENT_PAGE));
    assert_eq!(root_action(&app, 3), MenuRowAction::ReadOnly);
    assert!(projection(&app, category_page(ROE_ROOT_KEY)).is_none());
}

#[test]
fn every_list_window_keeps_the_commands_column_drawn() {
    let app = base_app(true);
    let lists: Vec<MenuPageId> = app
        .world()
        .resource::<QuestsListPages>()
        .0
        .iter()
        .map(|(page, _)| *page)
        .collect();
    assert!(lists.contains(&CURRENT_PAGE));
    assert!(lists.contains(&category_page(ROE_ROOT_KEY)));
    for page in lists {
        let presentation = projection(&app, page).unwrap().presentation;
        assert!(presentation.retain_root_backdrop, "{page:?}");
    }
    let prompt = projection(&app, DETAIL_PAGE).unwrap().presentation;
    assert!(prompt.retain_root_backdrop, "the question page");
}

#[test]
fn an_empty_current_list_reads_no_current_objectives_and_0_of_30() {
    let app = base_app(true);
    let page = projection(&app, CURRENT_PAGE).unwrap();
    assert_eq!(page.title, "RoE");
    assert!(page.rows.is_empty());
    let lists = app.world().resource::<QuestsListPages>();
    let current = lists.get(CURRENT_PAGE).unwrap();
    assert_eq!(current.heading, "Current");
    assert_eq!(current.count.as_deref(), Some("0/30"));
    assert_eq!(current.empty.as_deref(), Some(NO_CURRENT));
}

#[test]
fn an_empty_category_reads_no_objectives_are_available() {
    let app = base_app(true);
    assert!(projection(&app, category_page(OTHER))
        .unwrap()
        .rows
        .is_empty());
    let lists = app.world().resource::<QuestsListPages>();
    let other = lists.get(category_page(OTHER)).unwrap();
    assert_eq!(other.heading, "Other");
    assert_eq!(
        other.empty.as_deref(),
        Some("No objectives are available at this time.")
    );
}

#[test]
fn the_current_list_counts_and_orders_slots_63_42_then_0_to_29() {
    let mut app = base_app(true);
    set_log(
        &mut app,
        &[(5, LATER, 0), (63, FIRST_STEP, 1), (44, 3106, 0)],
    );
    let lists = app.world().resource::<QuestsListPages>();
    let current = lists.get(CURRENT_PAGE).unwrap();
    assert_eq!(current.heading, "Current");
    assert_eq!(
        current.count.as_deref(),
        Some("2/30"),
        "every listed slot counts, as the Quests root does"
    );
    let rows: Vec<_> = current
        .rows
        .iter()
        .map(|row| (row.name.clone().unwrap(), row.progress_text().unwrap()))
        .collect();
    assert_eq!(
        rows,
        [
            ("First Step Forward".to_owned(), "1/1".to_owned()),
            ("Later Step".to_owned(), "0/1".to_owned())
        ]
    );
}

#[test]
fn the_objective_list_follows_the_category_tree_for_a_new_character() {
    let app = base_app(true);
    assert_eq!(
        labels(&app, category_page(ROE_ROOT_KEY)),
        ["Tutorial", "Other"]
    );
    assert_eq!(labels(&app, category_page(TUTORIAL)), ["Basics"]);
    assert_eq!(labels(&app, category_page(BASICS)), ["First Step Forward"]);
    let lists = app.world().resource::<QuestsListPages>();
    let basics = lists.get(category_page(BASICS)).unwrap();
    assert_eq!(basics.heading, "Basics");
    assert_eq!(basics.rows[0].progress_text().as_deref(), Some("0/1"));
    let root = lists.get(category_page(ROE_ROOT_KEY)).unwrap();
    assert_eq!(
        root.heading, "Objective List",
        "an unnamed root takes the label"
    );
    assert_eq!(
        root.rows[0].progress_text(),
        None,
        "a category has no gauge"
    );
    assert_eq!(root.rows[0].class, VanaboutRowClass::Category);
    let root_rows = projection(&app, category_page(ROE_ROOT_KEY)).unwrap().rows;
    assert_eq!(
        root_rows[0].action,
        MenuRowAction::OpenPage(category_page(TUTORIAL))
    );
}

#[test]
fn a_completed_objective_reveals_its_follower() {
    let mut app = base_app(true);
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .roe
        .completed = {
        let mut bytes = vec![0; 512];
        bytes[0] = 1 << FIRST_STEP;
        bytes
    };
    app.update();
    assert_eq!(
        labels(&app, category_page(BASICS)),
        ["First Step Forward", "Later Step"]
    );
    let lists = app.world().resource::<QuestsListPages>();
    let basics = lists.get(category_page(BASICS)).unwrap();
    assert_eq!(basics.rows[0].progress_text().as_deref(), Some("1/1"));
    assert_eq!(basics.rows[0].class, VanaboutRowClass::Done);
}

/// A completed or claimable record draws the small dot in the Current and
/// Objective lists
/// (docs/ui-open-questions-reference-implement-084c-w443-20261225.json).
#[test]
fn a_completed_or_claimable_record_takes_the_dot_in_both_lists() {
    for (completed, count, dot) in [(true, 0, true), (false, 1, true), (false, 0, false)] {
        let mut app = base_app(true);
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.roe_active_log = Some(log(&[(0, FIRST_STEP, count)]));
            let mut bytes = vec![0; 512];
            bytes[0] = u8::from(completed) << FIRST_STEP;
            scene.snapshot.roe.completed = bytes;
        }
        app.update();
        let lists = app.world().resource::<QuestsListPages>();
        for page in [CURRENT_PAGE, category_page(BASICS)] {
            let row = &lists.get(page).unwrap().rows[0];
            assert_eq!(row.record_dot, dot, "{completed} {count} {page:?}");
        }
    }
}

#[test]
fn set_opens_on_yes_and_yes_sends_one_request_and_keeps_the_detail() {
    let mut app = base_app(true);
    let basics = category_page(BASICS);
    open(
        &mut app,
        &[category_page(ROE_ROOT_KEY), category_page(TUTORIAL), basics],
    );
    select(&mut app, basics, FIRST_STEP_ROW);
    let (kind, cursor, depth) = top(&app);
    assert_eq!((kind, cursor, depth), (prompt_kind(), YES_CURSOR, 6));
    app.update();
    assert_eq!(overlay_question(&app), Some((true, DetailQuestion::Set)));
    let detail = app
        .world()
        .resource::<QuestsDetailOverlay>()
        .0
        .clone()
        .unwrap();
    assert_eq!(detail.detail.required_line(), "Number Required :  0/1");
    assert_eq!(detail.detail.rewards, "100 Spa. 300 EXP");
    assert!(!detail.detail.repeatable);
    select(&mut app, DETAIL_PAGE, YES);
    assert_eq!(requests(&mut app), [EminenceRequest::Set(FIRST_STEP)]);
    let (kind, cursor, _) = top(&app);
    assert_eq!(
        kind,
        MenuKind::Provided {
            route: MenuRoute::Quests,
            page: basics
        }
    );
    assert_eq!(cursor, 0);
    app.update();
    assert_eq!(overlay_question(&app), Some((false, DetailQuestion::Set)));
    set_log(&mut app, &[(0, FIRST_STEP, 0)]);
    let current = app
        .world()
        .resource::<QuestsListPages>()
        .get(CURRENT_PAGE)
        .unwrap()
        .count
        .clone();
    assert_eq!(current.as_deref(), Some("1/30"));
}

#[test]
fn remove_opens_on_no_and_no_sends_nothing_and_keeps_the_selection() {
    let mut app = base_app(true);
    set_log(&mut app, &[(0, FIRST_STEP, 0)]);
    open(&mut app, &[CURRENT_PAGE]);
    select(&mut app, CURRENT_PAGE, FIRST_STEP_ROW);
    assert_eq!(top(&app).0, prompt_kind());
    assert_eq!(top(&app).1, NO_CURSOR);
    app.update();
    assert_eq!(overlay_question(&app), Some((true, DetailQuestion::Remove)));
    select(&mut app, DETAIL_PAGE, NO);
    assert!(requests(&mut app).is_empty());
    let (kind, cursor, depth) = top(&app);
    assert_eq!(
        kind,
        MenuKind::Provided {
            route: MenuRoute::Quests,
            page: CURRENT_PAGE
        }
    );
    assert_eq!((cursor, depth), (0, 3));
    select(&mut app, CURRENT_PAGE, FIRST_STEP_ROW);
    assert_eq!(top(&app).0, prompt_kind(), "Enter reopens the prompt");
    select(&mut app, DETAIL_PAGE, YES);
    assert_eq!(requests(&mut app), [EminenceRequest::Remove(FIRST_STEP)]);
    app.update();
    assert_eq!(overlay_question(&app), None, "Yes closes the detail");
    assert_eq!(top(&app).2, 3);
    set_log(&mut app, &[]);
    app.update();
    let current = app
        .world()
        .resource::<QuestsListPages>()
        .get(CURRENT_PAGE)
        .cloned()
        .unwrap();
    assert!(current.rows.is_empty());
    assert_eq!(current.count.as_deref(), Some("0/30"));
}

#[test]
fn removing_an_objective_with_progress_asks_again_and_opens_on_no() {
    let mut app = base_app(true);
    app.world_mut().resource_mut::<RoeObjectives>().0 =
        RoeObjectiveTable::from_objectives([objective(FIRST_STEP, "First Step Forward", 200)]);
    set_log(&mut app, &[(0, FIRST_STEP, 1)]);
    open(&mut app, &[CURRENT_PAGE]);
    select(&mut app, CURRENT_PAGE, FIRST_STEP_ROW);
    for _ in 0..2 {
        select(&mut app, DETAIL_PAGE, YES);
        assert!(requests(&mut app).is_empty(), "the first Yes sends nothing");
        assert_eq!((top(&app).0, top(&app).1), (prompt_kind(), NO_CURSOR));
        app.update();
        assert_eq!(overlay_question(&app), Some((true, DetailQuestion::Reset)));
        select(&mut app, DETAIL_PAGE, NO);
        assert!(requests(&mut app).is_empty());
        assert_ne!(top(&app).0, prompt_kind(), "No closes the prompt");
        select(&mut app, CURRENT_PAGE, FIRST_STEP_ROW);
        app.update();
        assert_eq!(overlay_question(&app), Some((true, DetailQuestion::Remove)));
    }
    select(&mut app, DETAIL_PAGE, YES);
    select(&mut app, DETAIL_PAGE, YES);
    assert_eq!(requests(&mut app), [EminenceRequest::Remove(FIRST_STEP)]);
    app.update();
    assert_eq!(overlay_question(&app), None, "Yes closes the detail");
}

#[test]
fn a_completable_objective_asks_to_claim_and_yes_closes_the_detail() {
    let mut app = base_app(true);
    set_log(&mut app, &[(0, FIRST_STEP, 1)]);
    open(&mut app, &[CURRENT_PAGE]);
    select(&mut app, CURRENT_PAGE, FIRST_STEP_ROW);
    assert_eq!((top(&app).0, top(&app).1), (prompt_kind(), YES_CURSOR));
    app.update();
    assert_eq!(overlay_question(&app), Some((true, DetailQuestion::Claim)));
    select(&mut app, DETAIL_PAGE, YES);
    assert_eq!(requests(&mut app), [EminenceRequest::Claim(FIRST_STEP)]);
    app.update();
    assert_eq!(overlay_question(&app), None, "Yes closes the detail");
    assert_eq!(top(&app).2, 3);
}

#[test]
fn escape_closes_the_prompt_then_the_detail_one_level_at_a_time() {
    let mut app = base_app(true);
    let basics = category_page(BASICS);
    open(
        &mut app,
        &[category_page(ROE_ROOT_KEY), category_page(TUTORIAL), basics],
    );
    select(&mut app, basics, FIRST_STEP_ROW);
    pop(&mut app);
    let (kind, _, depth) = top(&app);
    assert_eq!(
        (kind, depth),
        (
            MenuKind::Provided {
                route: MenuRoute::Quests,
                page: basics
            },
            5
        )
    );
    app.update();
    assert_eq!(
        overlay_question(&app).map(|(prompt, _)| prompt),
        Some(false)
    );
    pop(&mut app);
    let (kind, _, depth) = top(&app);
    assert_eq!(
        (kind, depth),
        (
            MenuKind::Provided {
                route: MenuRoute::Quests,
                page: basics
            },
            5
        ),
        "the second Escape closes the detail and leaves the list"
    );
    app.update();
    assert_eq!(overlay_question(&app), None);
    pop(&mut app);
    assert_eq!(
        top(&app).0,
        MenuKind::Provided {
            route: MenuRoute::Quests,
            page: category_page(TUTORIAL)
        }
    );
    assert!(requests(&mut app).is_empty());
}

#[test]
fn leaving_the_zone_closes_the_detail_and_clears_the_pages() {
    let mut app = base_app(true);
    open(&mut app, &[CURRENT_PAGE]);
    set_log(&mut app, &[(0, FIRST_STEP, 0)]);
    select(&mut app, CURRENT_PAGE, FIRST_STEP_ROW);
    app.world_mut().resource_mut::<SceneState>().snapshot.stage = Stage::Zoning;
    app.update();
    app.update();
    assert_eq!(overlay_question(&app), None);
    assert!(projection(&app, CURRENT_PAGE).is_none());
    assert!(app.world().resource::<QuestsListPages>().0.is_empty());
}

#[test]
fn the_detail_state_follows_the_log_and_the_count() {
    let current = |count| ObjectiveStatus::Current {
        count,
        fixed: false,
    };
    assert_eq!(current(0).detail_state(1), DetailState::InLog);
    assert_eq!(current(1).detail_state(1), DetailState::Claimable);
    assert_eq!(ObjectiveStatus::Done.detail_state(1), DetailState::Done);
    assert_eq!(
        ObjectiveStatus::Available { full: false }.detail_state(1),
        DetailState::Plain
    );
}

#[test]
fn the_reward_line_lists_each_nonzero_reward() {
    let mut record = objective(9, "X", 1);
    assert_eq!(rewards_text(&record), "100 Spa. 300 EXP");
    record.capacity_points = 500;
    record.accolades = 10;
    record.exp = 0;
    assert_eq!(rewards_text(&record), "100 Spa. 500 CAP 10 Acc.");
}

#[test]
fn an_action_for_a_row_not_on_the_page_is_ignored() {
    let mut app = base_app(true);
    open(&mut app, &[CURRENT_PAGE]);
    let projection = projection(&app, CURRENT_PAGE).unwrap();
    app.world_mut().write_message(ProviderMenuAction {
        selection: MenuRowSelection {
            projection: projection.key,
            row: FIRST_STEP_ROW,
        },
        action: MenuActionId(u64::from(FIRST_STEP)),
    });
    app.update();
    assert_eq!(top(&app).2, 3);
    assert_eq!(overlay_question(&app), None);
}

#[test]
fn slot_63_and_42_objectives_and_a_full_log_open_no_prompt() {
    let mut app = base_app(true);
    set_log(&mut app, &[(63, FIRST_STEP, 0)]);
    open(&mut app, &[CURRENT_PAGE]);
    select(&mut app, CURRENT_PAGE, FIRST_STEP_ROW);
    assert_eq!(top(&app).2, 3, "a fixed slot asks nothing");
    app.update();
    assert_eq!(
        overlay_question(&app).map(|(prompt, _)| prompt),
        Some(false)
    );

    let full: Vec<_> = (0..30).map(|slot| (slot, 100 + slot as u16, 0)).collect();
    set_log(&mut app, &full);
    let basics = category_page(BASICS);
    open(
        &mut app,
        &[category_page(ROE_ROOT_KEY), category_page(TUTORIAL), basics],
    );
    select(&mut app, basics, FIRST_STEP_ROW);
    assert_eq!(top(&app).2, 5, "a full log asks nothing");
    assert!(requests(&mut app).is_empty());
}

#[test]
fn the_objective_list_offers_no_remove_or_claim_for_a_current_objective() {
    let mut app = base_app(true);
    let basics = category_page(BASICS);
    for count in [0, 1] {
        set_log(&mut app, &[(0, FIRST_STEP, count)]);
        open(
            &mut app,
            &[category_page(ROE_ROOT_KEY), category_page(TUTORIAL), basics],
        );
        for _ in 0..2 {
            select(&mut app, basics, FIRST_STEP_ROW);
            assert_eq!(top(&app).2, 5, "count {count}: no prompt opens");
        }
        app.update();
        assert_eq!(
            overlay_question(&app).map(|(prompt, _)| prompt),
            Some(false),
            "count {count}: the detail opens alone"
        );
        assert!(requests(&mut app).is_empty());
        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
        app.update();
    }
}

fn bump_arrivals(app: &mut App) {
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .roe_active_log_arrivals += 1;
    app.update();
}

#[test]
fn a_sent_request_locks_input_until_the_next_log_or_the_window_closes() {
    let mut app = base_app(true);
    let basics = category_page(BASICS);
    let pages = [category_page(ROE_ROOT_KEY), category_page(TUTORIAL), basics];
    open(&mut app, &pages);
    select(&mut app, basics, FIRST_STEP_ROW);
    select(&mut app, DETAIL_PAGE, YES);
    assert_eq!(requests(&mut app), [EminenceRequest::Set(FIRST_STEP)]);
    select(&mut app, basics, FIRST_STEP_ROW);
    assert_eq!(top(&app).2, 5, "the lock holds the prompt shut");

    bump_arrivals(&mut app);
    select(&mut app, basics, FIRST_STEP_ROW);
    assert_eq!(top(&app).0, prompt_kind(), "a new 0x111 releases the lock");
    select(&mut app, DETAIL_PAGE, YES);
    assert_eq!(requests(&mut app), [EminenceRequest::Set(FIRST_STEP)]);

    *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
    app.update();
    open(&mut app, &pages);
    select(&mut app, basics, FIRST_STEP_ROW);
    assert_eq!(top(&app).0, prompt_kind(), "closing the window releases it");
}

/// A record completed before and set again reads as completed, which draws the
/// small mark.
#[test]
fn a_record_completed_before_marks_its_detail_completed() {
    for completed in [false, true] {
        let mut app = base_app(true);
        if completed {
            let mut bits = vec![0; RoeState::COMPLETED_BYTES];
            bits[usize::from(FIRST_STEP >> 3)] |= 1 << (FIRST_STEP & 7);
            app.world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .roe
                .completed = bits;
        }
        open(&mut app, &[CURRENT_PAGE]);
        set_log(&mut app, &[(0, FIRST_STEP, 0)]);
        select(&mut app, CURRENT_PAGE, FIRST_STEP_ROW);
        app.update();
        let view = app
            .world()
            .resource::<QuestsDetailOverlay>()
            .0
            .clone()
            .unwrap();
        assert_eq!(view.detail.state, DetailState::InLog);
        assert_eq!(view.detail.completed, completed);
    }
}

fn press_numpad_minus(app: &mut App) {
    app.world_mut().write_message(KeyboardInput {
        key_code: KeyCode::NumpadSubtract,
        logical_key: Key::Character("-".into()),
        state: ButtonState::Pressed,
        text: None,
        repeat: false,
        window: Entity::PLACEHOLDER,
    });
    // One frame turns the page, the next publishes it.
    app.update();
    app.update();
}

fn drawn_page(app: &App) -> (String, bool) {
    let view = app
        .world()
        .resource::<QuestsDetailOverlay>()
        .0
        .clone()
        .unwrap();
    (view.detail.description, view.detail.has_next_page)
}

fn current_detail(next_page: &str) -> App {
    let mut app = base_app(true);
    let mut record = objective(FIRST_STEP, "First Step Forward", 1);
    record.next_page = next_page.into();
    app.world_mut().resource_mut::<RoeObjectives>().0 =
        RoeObjectiveTable::from_objectives([record, objective(LATER, "Later Step", 1)]);
    open(&mut app, &[CURRENT_PAGE]);
    set_log(&mut app, &[(0, FIRST_STEP, 0)]);
    select(&mut app, CURRENT_PAGE, FIRST_STEP_ROW);
    app.update();
    app
}

fn minus_claimed(app: &App) -> bool {
    app.world()
        .resource::<WorldKeyClaims>()
        .contains(&Key::Character("-".into()))
}

/// Numpad minus turns a two-page detail, with the question open or closed, and
/// the triangle stays on both pages
/// (docs/ui-open-questions-reference-implement-084c-w443-20261225.json).
#[test]
fn numpad_minus_turns_the_detail_between_its_two_pages() {
    let mut app = current_detail("Where.");
    let first = ("Open the main menu.".to_string(), true);
    let second = ("Where.".to_string(), true);
    assert_eq!(drawn_page(&app), first);
    press_numpad_minus(&mut app);
    assert_eq!(drawn_page(&app), second);
    assert!(minus_claimed(&app), "the menu must not read the key");
    assert_eq!(top(&app).0, prompt_kind(), "the question stays open");

    pop(&mut app);
    assert_eq!(drawn_page(&app), second);
    press_numpad_minus(&mut app);
    assert_eq!(drawn_page(&app), first);
}

#[test]
fn a_detail_with_one_page_leaves_numpad_minus_alone() {
    let mut app = current_detail("");
    press_numpad_minus(&mut app);
    assert_eq!(drawn_page(&app), ("Open the main menu.".to_string(), false));
    assert!(!minus_claimed(&app));
}
