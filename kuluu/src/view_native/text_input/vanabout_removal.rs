//! Owns the Vana'Bout objective detail and removal prompt of the Quests route.
//!
//! Enter on a removable list row opens the detail page: the objective's
//! title, count and required count, description, rewards and repeatable flag,
//! under a `Remove objective?` Yes | No prompt with the cursor on Yes. Yes
//! moves to the hold prompt, whose cursor opens on No. The reference needs
//! Yes to stay pressed for the hold; a tap resets the gauge and removes
//! nothing (results V4 and V6 of
//! docs/lock-bundle-ak76-paired-observations-20261204-w46.json, and the w103
//! observation). No on the hold prompt returns to `Remove objective?` and
//! keeps the detail. Rows that cannot be removed (slots 53 to 62, Domain
//! Invasion among them) open a detail without a prompt.
//!
//! A completed hold writes [`RemoveObjectiveRequested`], and
//! [`send_removal`] turns it into c2s 0x10D. The reference sends the packet
//! only for a row whose count is below its required count; a completed row
//! opens and closes the prompt and sends nothing. [`HOLD_TO_REMOVE`] follows the reference full hold in
//! docs/vanabout-detail-hold-paired-observations-20261206-7bb2-p2.json.
//!
//! This owner holds the removal state. The list page, the root and the
//! objective table stay with `quests_menu`.

use std::time::Duration;

use bevy::prelude::*;
use kuluu_render::hud::menu_navigation::{
    MenuActionId, MenuNavigationSet, MenuPageContent, MenuPresentation, MenuProviderRow,
    MenuProviders, MenuRoute, MenuRowAction, MenuRowId, MenuSurface, MenuVerticalPolicy,
};
use kuluu_render::hud::vanabout_detail::{
    VanaboutDetail, VanaboutDetailPresentationAvailable, VanaboutDetailView, HOLD_QUESTION,
    REMOVE_QUESTION, VANABOUT_DETAIL_PAGE,
};
use kuluu_render::hud::vanabout_list::{
    VanaboutListRow, VanaboutListView, VanaboutRowClass, VANABOUT_PAGE,
};
use kuluu_render::{InputMode, MenuKind};

use super::provider_menu::{NativeProviderMenuSet, ProviderMenuAction};
use super::quests_menu::{RoeObjectives, OWNER};
use crate::view_native::input::CommandTx;
use crate::view_native::AppPhase;
use kuluu_session::state::AgentCommand;

/// How long Yes must stay pressed: the reference gauge fills in about 2.6 s
/// (plus or minus 0.2 s of driver latency).
pub const HOLD_TO_REMOVE: Duration = Duration::from_millis(2600);

const YES: MenuRowId = MenuRowId(301);
const NO: MenuRowId = MenuRowId(302);
const CLOSE: MenuRowId = MenuRowId(303);
const YES_CURSOR: usize = 0;
const NO_CURSOR: usize = 1;

const DETAIL_LEVEL: MenuKind = MenuKind::Provided {
    route: MenuRoute::Quests,
    page: VANABOUT_DETAIL_PAGE,
};
const LIST_LEVEL: MenuKind = MenuKind::Provided {
    route: MenuRoute::Quests,
    page: VANABOUT_PAGE,
};

/// A completed hold on Yes: the player asked to remove the objective in
/// `slot`. [`send_removal`] consumes this.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct RemoveObjectiveRequested {
    pub slot: u8,
    pub id: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Target {
    slot: u8,
    id: u16,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// `Remove objective?`, cursor on Yes.
    #[default]
    Confirm,
    /// The hold prompt, cursor on No.
    Hold,
    /// A fixed row: the detail alone, no prompt.
    Fixed,
}

#[derive(Resource, Default, Debug)]
struct Removal {
    target: Option<Target>,
    stage: Stage,
    /// How long the current hold on Yes has lasted. `None` when Yes is not held.
    held: Option<Duration>,
}

impl Removal {
    fn clear(&mut self) {
        *self = Self::default();
    }

    fn hold_fraction(&self) -> f32 {
        self.held
            .map_or(0.0, |held| (held.as_secs_f32() / HOLD_TO_REMOVE.as_secs_f32()).min(1.0))
    }
}

pub struct VanaboutRemovalPlugin;

impl Plugin for VanaboutRemovalPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Removal>()
            .init_resource::<VanaboutDetailView>()
            .add_message::<ProviderMenuAction>()
            .add_message::<RemoveObjectiveRequested>()
            .add_systems(
                Update,
                (
                    publish_detail.in_set(MenuNavigationSet::Providers),
                    (apply_actions, tick_hold, send_removal, validate)
                        .chain()
                        .in_set(NativeProviderMenuSet::Effects),
                )
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(OnExit(AppPhase::InGame), reset);
    }
}

fn reset(mut removal: ResMut<Removal>, mut view: ResMut<VanaboutDetailView>) {
    removal.clear();
    view.0 = None;
}

fn row_of(view: &VanaboutListView, slot: u8) -> Option<&VanaboutListRow> {
    view.rows.iter().find(|row| row.slot == slot)
}

/// Enter on a removable list row opens the detail. Yes and No answer it.
fn apply_actions(
    mut actions: MessageReader<ProviderMenuAction>,
    providers: Res<MenuProviders>,
    list: Res<VanaboutListView>,
    mut mode: ResMut<InputMode>,
    mut removal: ResMut<Removal>,
) {
    for action in actions.read() {
        let selection = action.selection;
        if selection.projection.route != MenuRoute::Quests || providers.resolve(selection).is_err()
        {
            continue;
        }
        let InputMode::Menu(stack) = &mut *mode else {
            continue;
        };
        let Some(level) = stack.current().map(|level| level.kind) else {
            continue;
        };
        match (selection.projection.page, level) {
            (VANABOUT_PAGE, LIST_LEVEL) => {
                let Ok(slot) = u8::try_from(action.action.0) else {
                    continue;
                };
                let Some(row) = row_of(&list, slot).filter(|row| row.name.is_some()) else {
                    continue;
                };
                removal.target = Some(Target { slot, id: row.id });
                removal.stage = if row.removable {
                    Stage::Confirm
                } else {
                    Stage::Fixed
                };
                removal.held = None;
                stack.push(DETAIL_LEVEL);
                if let Some(level) = stack.current_mut() {
                    level.cursor = YES_CURSOR;
                }
            }
            (VANABOUT_DETAIL_PAGE, DETAIL_LEVEL) if removal.target.is_some() => {
                match (MenuRowId(action.action.0), removal.stage) {
                    (YES, Stage::Confirm) => {
                        removal.stage = Stage::Hold;
                        if let Some(level) = stack.current_mut() {
                            level.cursor = NO_CURSOR;
                        }
                    }
                    (YES, Stage::Hold) => removal.held = Some(Duration::ZERO),
                    (NO, Stage::Hold) => {
                        removal.stage = Stage::Confirm;
                        removal.held = None;
                        if let Some(level) = stack.current_mut() {
                            level.cursor = YES_CURSOR;
                        }
                    }
                    (NO, Stage::Confirm) | (CLOSE, Stage::Fixed) => {
                        stack.pop();
                        removal.clear();
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

/// The keys and button that hold Yes. The pressed state, not a press event,
/// decides whether the hold continues.
#[derive(bevy::ecs::system::SystemParam)]
struct HoldInput<'w> {
    keys: Option<Res<'w, ButtonInput<KeyCode>>>,
    mouse: Option<Res<'w, ButtonInput<MouseButton>>>,
}

impl HoldInput<'_> {
    fn held(&self) -> bool {
        self.keys.as_deref().is_some_and(|keys| {
            keys.pressed(KeyCode::Enter) || keys.pressed(KeyCode::NumpadEnter)
        }) || self
            .mouse
            .as_deref()
            .is_some_and(|mouse| mouse.pressed(MouseButton::Left))
    }
}

/// Grows the hold while Yes stays pressed. An early release resets it and
/// sends nothing; a full hold requests the removal and closes the detail.
fn tick_hold(
    time: Res<Time>,
    input: HoldInput,
    mut mode: ResMut<InputMode>,
    mut removal: ResMut<Removal>,
    mut requests: MessageWriter<RemoveObjectiveRequested>,
) {
    let Some(held) = removal.held else {
        return;
    };
    if !input.held() {
        removal.held = None;
        return;
    }
    let held = held + time.delta();
    if held < HOLD_TO_REMOVE {
        removal.held = Some(held);
        return;
    }
    if let Some(target) = removal.target {
        requests.write(RemoveObjectiveRequested {
            slot: target.slot,
            id: target.id,
        });
    }
    if let InputMode::Menu(stack) = &mut *mode {
        stack.levels.retain(|level| level.kind != DETAIL_LEVEL);
    }
    removal.clear();
}

/// The packet for a removal request: none when the row is complete, that is
/// its count has reached the required count.
fn removal_command(row: &VanaboutListRow) -> Option<AgentCommand> {
    if row.required.is_some_and(|required| row.count >= required) {
        return None;
    }
    Some(AgentCommand::RemoveObjective { id: row.id })
}

/// Sends c2s 0x10D for each completed hold on an incomplete objective.
fn send_removal(
    mut requests: MessageReader<RemoveObjectiveRequested>,
    list: Res<VanaboutListView>,
    command: Option<Res<CommandTx>>,
) {
    for request in requests.read() {
        let Some(row) = row_of(&list, request.slot).filter(|row| row.id == request.id) else {
            continue;
        };
        if let (Some(command), Some(command_tx)) = (removal_command(row), command.as_deref()) {
            let _ = command_tx.0.try_send(command);
        }
    }
}

/// Drops the detail when its objective leaves the log, the route clears, or
/// the player backs out of the page.
fn validate(
    providers: Res<MenuProviders>,
    list: Res<VanaboutListView>,
    mut mode: ResMut<InputMode>,
    mut removal: ResMut<Removal>,
    mut view: ResMut<VanaboutDetailView>,
) {
    let Some(target) = removal.target else {
        return;
    };
    let open = matches!(&*mode, InputMode::Menu(stack)
        if stack.levels.iter().any(|level| level.kind == DETAIL_LEVEL));
    let present = row_of(&list, target.slot)
        .is_some_and(|row| row.id == target.id && row.name.is_some());
    if open && present && providers.root_ready(MenuRoute::Quests) {
        return;
    }
    if let InputMode::Menu(stack) = &mut *mode {
        stack.levels.retain(|level| level.kind != DETAIL_LEVEL);
    }
    removal.clear();
    view.set_if_neq(VanaboutDetailView(None));
}

fn rewards_text(sparks: u32, exp: u32) -> String {
    format!("{sparks} Spa. {exp} EXP")
}

/// The detail of the open objective. Unity accolades are left out of the
/// reward line: the reference abbreviation is not recorded.
fn detail_of(
    removal: &Removal,
    list: &VanaboutListView,
    objectives: &RoeObjectives,
) -> Option<VanaboutDetail> {
    let target = removal.target?;
    let row = row_of(list, target.slot)?;
    let objective = objectives.0.get(target.id)?;
    Some(VanaboutDetail {
        title: objective.name.clone(),
        description: objective.description.clone(),
        count: row.count,
        required: objective.required,
        rewards: rewards_text(objective.sparks, objective.exp),
        // Every Vana'Bout objective observed so far is not repeatable.
        repeatable: false,
        prompt: removal.stage != Stage::Fixed,
        question_hold: removal.stage == Stage::Hold,
        hold: removal.hold_fraction(),
    })
}

fn answer_row(id: MenuRowId, label: &str) -> MenuProviderRow {
    MenuProviderRow {
        id,
        label: label.into(),
        help: String::new(),
        enabled: true,
        action: MenuRowAction::Domain(MenuActionId(id.0)),
    }
}

fn detail_page(stage: Stage, owned: bool) -> MenuPageContent {
    MenuPageContent {
        title: match stage {
            Stage::Confirm => REMOVE_QUESTION,
            Stage::Hold => HOLD_QUESTION,
            Stage::Fixed => "",
        }
        .into(),
        rows: if stage == Stage::Fixed {
            vec![answer_row(CLOSE, "")]
        } else {
            vec![answer_row(YES, "Yes"), answer_row(NO, "No")]
        },
        vertical: MenuVerticalPolicy::SideBySide,
        presentation: MenuPresentation {
            surface: if owned {
                MenuSurface::FeatureOwned
            } else {
                MenuSurface::Generic
            },
            ..default()
        },
    }
}

fn publish_detail(
    removal: Res<Removal>,
    list: Res<VanaboutListView>,
    objectives: Res<RoeObjectives>,
    presenter: Option<Res<VanaboutDetailPresentationAvailable>>,
    mut view: ResMut<VanaboutDetailView>,
    mut providers: ResMut<MenuProviders>,
) {
    let detail = detail_of(&removal, &list, &objectives);
    view.set_if_neq(VanaboutDetailView(detail.clone()));
    if detail.is_none() || !providers.root_ready(MenuRoute::Quests) {
        providers.clear_page(MenuRoute::Quests, VANABOUT_DETAIL_PAGE);
        return;
    }
    providers
        .publish_presented(
            MenuRoute::Quests,
            OWNER,
            VANABOUT_DETAIL_PAGE,
            detail_page(removal.stage, presenter.is_some()),
        )
        .expect("Quests owns its pages");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_native::text_input::quests_menu::QuestsMenuPlugin;
    use bevy::time::TimeUpdateStrategy;
    use kuluu_render::hud::menu_navigation::{
        MenuNavigationPlugin, MenuRowSelection, ProviderMenuInputAvailable,
    };
    use kuluu_render::MenuStack;
    use kuluu_render::SceneState;
    use kuluu_snapshot::{RoeActiveLog, RoeLogSlot, Stage as ZoneStage};

    const FRAME: Duration = Duration::from_millis(100);

    fn log(records: &[(usize, u16, u32)]) -> RoeActiveLog {
        let mut slots = vec![RoeLogSlot::default(); 64];
        for &(slot, id, count) in records {
            slots[slot] = RoeLogSlot { id, count };
        }
        RoeActiveLog { slots }
    }

    fn objective(id: u16, name: &str, required: u32) -> ffxi_dat::roe_objective::RoeObjective {
        ffxi_dat::roe_objective::RoeObjective {
            id,
            name: name.into(),
            description: "Special Reward: 30 plaudits.".into(),
            required,
            sparks: 1000,
            exp: 5000,
            accolades: 0,
        }
    }

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins((bevy::state::app::StatesPlugin, MinimalPlugins))
            .init_state::<AppPhase>()
            .insert_resource(ProviderMenuInputAvailable)
            .insert_resource(SceneState::default())
            .insert_resource(InputMode::World)
            .insert_resource(ButtonInput::<KeyCode>::default())
            .insert_resource(TimeUpdateStrategy::ManualDuration(FRAME))
            .add_plugins((MenuNavigationPlugin, QuestsMenuPlugin, VanaboutRemovalPlugin));
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.stage = ZoneStage::InZone;
            scene.snapshot.self_char_id = Some(7);
            scene.snapshot.zone_generation = 3;
            scene.snapshot.roe_active_log =
                Some(log(&[(44, 2988, 2), (53, 3064, 1), (62, 3106, 0)]));
        }
        app.world_mut().resource_mut::<RoeObjectives>().0 =
            ffxi_dat::roe_objective::RoeObjectiveTable::from_objectives([
                objective(2988, "Here We Go Again (VB)", 1),
                objective(3064, "Domain Invasion (VBD)", 80),
                objective(3106, "Lizard Skins (VBD)", 1),
            ]);
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::InGame);
        for _ in 0..3 {
            app.update();
        }
        let mut stack = MenuStack::root();
        stack.push(LIST_LEVEL);
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(stack);
        app.update();
        app
    }

    /// Presses Enter on the list row of `slot` as the navigation core would.
    fn enter_list_row(app: &mut App, slot: u8) {
        let projection = app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Quests, VANABOUT_PAGE)
            .unwrap()
            .clone();
        let row = projection
            .rows
            .iter()
            .find(|row| row.id == MenuRowId(u64::from(slot)))
            .unwrap();
        app.world_mut().write_message(ProviderMenuAction {
            selection: MenuRowSelection {
                projection: projection.key,
                row: row.id,
            },
            action: match row.action {
                MenuRowAction::Domain(action) => action,
                _ => MenuActionId(u64::from(slot)),
            },
        });
        app.update();
    }

    fn answer(app: &mut App, id: MenuRowId) {
        let projection = app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Quests, VANABOUT_DETAIL_PAGE)
            .unwrap()
            .clone();
        app.world_mut().write_message(ProviderMenuAction {
            selection: MenuRowSelection {
                projection: projection.key,
                row: id,
            },
            action: MenuActionId(id.0),
        });
        app.update();
    }

    fn top(app: &App) -> (MenuKind, usize) {
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            panic!("menu");
        };
        let level = stack.current().unwrap();
        (level.kind, level.cursor)
    }

    fn requests(app: &mut App) -> Vec<RemoveObjectiveRequested> {
        app.world_mut()
            .resource_mut::<Messages<RemoveObjectiveRequested>>()
            .drain()
            .collect()
    }

    fn hold_enter(app: &mut App, frames: usize) {
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Enter);
        for _ in 0..frames {
            app.update();
        }
    }

    fn release_enter(app: &mut App) {
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .release(KeyCode::Enter);
        app.update();
    }

    #[test]
    fn enter_on_a_removable_row_opens_the_detail_with_the_cursor_on_yes() {
        let mut app = app();
        enter_list_row(&mut app, 44);
        app.update();
        assert_eq!(top(&app), (DETAIL_LEVEL, YES_CURSOR));
        let view = app.world().resource::<VanaboutDetailView>().0.clone().unwrap();
        assert_eq!(view.title, "Here We Go Again (VB)");
        assert_eq!((view.count, view.required), (2, 1));
        assert_eq!(view.rewards, "1000 Spa. 5000 EXP");
        assert!(!view.repeatable);
        assert_eq!(view.question(), REMOVE_QUESTION);
        let page = app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Quests, VANABOUT_DETAIL_PAGE)
            .unwrap();
        assert_eq!(page.title, "Remove objective?");
        let labels: Vec<_> = page.rows.iter().map(|row| row.label.as_str()).collect();
        assert_eq!(labels, ["Yes", "No"]);
    }

    #[test]
    fn a_fixed_vbd_row_opens_a_detail_without_a_prompt() {
        let mut app = app();
        enter_list_row(&mut app, 53);
        app.update();
        assert_eq!(top(&app), (DETAIL_LEVEL, 0));
        let view = app.world().resource::<VanaboutDetailView>().0.clone().unwrap();
        assert_eq!(view.title, "Domain Invasion (VBD)");
        assert!(!view.prompt);
        answer(&mut app, CLOSE);
        assert_eq!(top(&app).0, LIST_LEVEL);
        assert!(requests(&mut app).is_empty());
    }

    #[test]
    fn no_on_the_hold_prompt_returns_to_the_remove_prompt() {
        let mut app = app();
        enter_list_row(&mut app, 44);
        answer(&mut app, YES);
        answer(&mut app, NO);
        assert_eq!(top(&app), (DETAIL_LEVEL, YES_CURSOR));
        let view = app.world().resource::<VanaboutDetailView>().0.clone().unwrap();
        assert_eq!(view.question(), REMOVE_QUESTION);
        assert!(view.prompt);
        assert!(requests(&mut app).is_empty());
    }

    #[test]
    fn the_list_rows_follow_the_removable_flag() {
        let app = app();
        let list = app.world().resource::<VanaboutListView>();
        let removable: Vec<_> = list.rows.iter().map(|row| (row.slot, row.removable)).collect();
        assert_eq!(removable, [(44, true), (53, false), (62, false)]);
    }

    #[test]
    fn yes_opens_the_hold_prompt_with_the_cursor_on_no() {
        let mut app = app();
        enter_list_row(&mut app, 44);
        answer(&mut app, YES);
        assert_eq!(top(&app), (DETAIL_LEVEL, NO_CURSOR));
        let view = app.world().resource::<VanaboutDetailView>().0.clone().unwrap();
        assert_eq!(view.question(), HOLD_QUESTION);
        assert_eq!(view.hold, 0.0);
    }

    #[test]
    fn no_on_the_remove_prompt_closes_the_detail_without_a_request() {
        let mut app = app();
        enter_list_row(&mut app, 44);
        answer(&mut app, NO);
        assert_eq!(top(&app).0, LIST_LEVEL);
        assert!(app.world().resource::<VanaboutDetailView>().0.is_none());
        assert!(requests(&mut app).is_empty());
    }

    #[test]
    fn a_tap_on_yes_sends_nothing_and_resets_the_gauge() {
        let mut app = app();
        enter_list_row(&mut app, 44);
        answer(&mut app, YES);
        hold_enter(&mut app, 0);
        answer(&mut app, YES);
        app.update();
        let gauge = app.world().resource::<VanaboutDetailView>().0.clone().unwrap().hold;
        assert!(gauge > 0.0 && gauge < 1.0, "the gauge fills while held");
        release_enter(&mut app);
        let view = app.world().resource::<VanaboutDetailView>().0.clone().unwrap();
        assert_eq!(view.hold, 0.0);
        assert!(requests(&mut app).is_empty());
        assert_eq!(top(&app), (DETAIL_LEVEL, NO_CURSOR));
    }

    #[test]
    fn a_hold_under_400_ms_sends_nothing() {
        let mut app = app();
        enter_list_row(&mut app, 44);
        answer(&mut app, YES);
        hold_enter(&mut app, 0);
        answer(&mut app, YES);
        app.update();
        app.update();
        release_enter(&mut app);
        assert!(requests(&mut app).is_empty());
    }

    #[test]
    fn a_full_hold_requests_the_removal_and_closes_the_detail() {
        let mut app = app();
        enter_list_row(&mut app, 44);
        answer(&mut app, YES);
        hold_enter(&mut app, 0);
        answer(&mut app, YES);
        let frames = (HOLD_TO_REMOVE.as_millis() / FRAME.as_millis()) as usize + 2;
        let mut sent = Vec::new();
        for _ in 0..frames {
            app.update();
            sent.extend(requests(&mut app));
        }
        assert_eq!(sent, [RemoveObjectiveRequested { slot: 44, id: 2988 }]);
        assert_eq!(top(&app).0, LIST_LEVEL);
        assert!(app.world().resource::<VanaboutDetailView>().0.is_none());
    }

    #[test]
    fn backing_out_clears_the_detail() {
        let mut app = app();
        enter_list_row(&mut app, 44);
        if let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() {
            stack.pop();
        }
        app.update();
        assert!(app.world().resource::<VanaboutDetailView>().0.is_none());
        assert_eq!(app.world().resource::<Removal>().target, None);
    }

    #[test]
    fn a_log_that_loses_the_objective_closes_the_detail() {
        let mut app = app();
        enter_list_row(&mut app, 44);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .roe_active_log = Some(log(&[(53, 3064, 1)]));
        app.update();
        app.update();
        assert_eq!(top(&app).0, LIST_LEVEL);
        assert!(app.world().resource::<VanaboutDetailView>().0.is_none());
    }

    fn send_app(count: u32, required: Option<u32>) -> (App, tokio::sync::mpsc::Receiver<AgentCommand>) {
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        let mut app = App::new();
        app.add_message::<RemoveObjectiveRequested>()
            .insert_resource(CommandTx(tx))
            .insert_resource(VanaboutListView {
                rows: vec![VanaboutListRow {
                    slot: 43,
                    id: 2987,
                    name: None,
                    count,
                    required,
                    removable: true,
                    class: VanaboutRowClass::InLog,
                }],
            })
            .add_systems(Update, send_removal);
        app.world_mut()
            .write_message(RemoveObjectiveRequested { slot: 43, id: 2987 });
        app.update();
        (app, rx)
    }

    #[test]
    fn an_incomplete_objective_sends_one_removal() {
        let (_app, mut rx) = send_app(1, Some(3));
        assert!(matches!(
            rx.try_recv(),
            Ok(AgentCommand::RemoveObjective { id: 2987 })
        ));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn a_complete_objective_sends_nothing() {
        let (_app, mut rx) = send_app(2, Some(1));
        assert!(rx.try_recv().is_err());
        let (_app, mut rx) = send_app(1, Some(1));
        assert!(rx.try_recv().is_err());
    }
}
