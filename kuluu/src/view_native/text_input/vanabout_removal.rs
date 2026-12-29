//! Owns the Vana'Bout objective detail and removal prompt of the Quests route.
//!
//! Enter on a removable list row opens the detail page: the objective's
//! title, count and required count, description, rewards and repeatable flag,
//! under a `Remove objective?` Yes | No prompt with the cursor on Yes. Yes
//! moves to the hold prompt, whose cursor opens on No. The reference needs
//! Yes to stay pressed for the hold; a tap resets the gauge and removes
//! nothing (results V4 and V6 of
//! docs/lock-bundle-ak76-paired-observations-20261204-w46.json, and the w103
//! observation). This owner also plays the answer cues, and a mouse hold
//! starts the gauge after [`MOUSE_LEAD`]
//! (docs/charts/quests-roe-hold-to-confirm.md#objective-remove-hold).
//!
//! The prompt is a menu level; the detail text is not. No on either prompt
//! and Escape on either prompt close only the prompt. The detail stays drawn
//! and the list level has focus with its cursor frozen. Enter then reopens
//! the prompt, and a second Escape closes the detail and leaves the list open
//! (docs/retrial-fk50110-f6s0214-7-implement-cc5-p12-20261207.json). Rows that
//! cannot be removed (slots 53 to 62, Domain Invasion among them) open the
//! detail with no prompt and no level; Enter on them does nothing.
//!
//! The start of an interaction lock closes the detail and sends nothing
//! (docs/stage45-reference-readings-implement-d433-w272-20261227.json). When a
//! lock ends with the hold prompt open, the reference closes only the gauge
//! bar: the prompt stays, a held or new Enter on Yes does nothing, and a later
//! cursor move on to Yes opens a new empty bar
//! (docs/charts/hud-hold-confirm-lock.md#lock-while-the-bar-is-open).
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

use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::window::WindowFocused;
use kuluu_render::audio_state::{MenuCueClaimed, SfxEvent, SystemSfxTable};
use kuluu_render::hud::interaction_lock::{
    InteractionLock, InteractionLockPlugin, InteractionLockSet,
};
use kuluu_render::hud::menu_navigation::{
    MenuActionId, MenuNavigationSet, MenuPageContent, MenuPresentation, MenuProviderRow,
    MenuProviders, MenuRoute, MenuRowAction, MenuRowId, MenuSurface, MenuVerticalPolicy,
};
use kuluu_render::hud::vanabout_detail::{
    DetailQuestion, DetailState, VanaboutDetail, VanaboutDetailPresentationAvailable,
    VanaboutDetailView, VanaboutYesAnswer, VANABOUT_DETAIL_PAGE,
};
use kuluu_render::hud::vanabout_list::{VanaboutListRow, VanaboutListView, VANABOUT_PAGE};
use kuluu_render::{InputMode, MenuKind, MenuStack};

use super::provider_menu::{NativeProviderMenuSet, ProviderMenuAction};
use super::quests_menu::{RoeObjectives, OWNER};
use crate::view_native::input::CommandTx;
use crate::view_native::AppPhase;
use kuluu_session::state::AgentCommand;

/// How long Yes must stay pressed: the reference gauge fills in about 2.6 s
/// (plus or minus 0.2 s of driver latency).
pub const HOLD_TO_REMOVE: Duration = Duration::from_millis(2600);

/// How long the mouse button must stay down on Yes before the gauge fills.
const MOUSE_LEAD: Duration = Duration::from_millis(500);

/// Frames in a row without the pointer on Yes that end a mouse hold. A redrawn
/// Yes pill reports no hover until picking has seen it.
const OFF_YES_FRAMES: u8 = 3;

const YES: MenuRowId = MenuRowId(301);
const NO: MenuRowId = MenuRowId(302);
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
    /// The hold prompt after a lock end closed its gauge bar. The prompt stays
    /// without the bar, and Yes does nothing until the cursor moves on to Yes.
    HoldClosed,
    /// The detail alone with the list level focused: a fixed row, or a
    /// closed prompt.
    Detail,
}

#[derive(Resource, Default, Debug)]
struct Removal {
    target: Option<Target>,
    stage: Stage,
    /// Stack depth and cursor of the list level the detail stands over.
    list_depth: usize,
    list_cursor: usize,
    /// How long the current hold on Yes has lasted. `None` when Yes is not held.
    held: Option<Duration>,
    /// How long the mouse button has been down on Yes, before the gauge fills.
    mouse_lead: Option<Duration>,
    /// The current hold is the mouse button's, not the confirm key's.
    held_by_mouse: bool,
    /// Frames in a row the pointer has been off Yes during a mouse hold.
    off_yes: u8,
    /// The prompt cursor last seen while the lock end has closed the bar.
    bar_closed_cursor: usize,
}

impl Removal {
    fn clear(&mut self) {
        *self = Self::default();
    }

    fn hold_fraction(&self) -> f32 {
        self.held.map_or(0.0, |held| {
            (held.as_secs_f32() / HOLD_TO_REMOVE.as_secs_f32()).min(1.0)
        })
    }
}

pub struct VanaboutRemovalPlugin;

impl Plugin for VanaboutRemovalPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<InteractionLockPlugin>() {
            app.add_plugins(InteractionLockPlugin);
        }
        app.init_resource::<Removal>()
            .init_resource::<VanaboutDetailView>()
            .add_message::<ProviderMenuAction>()
            .add_message::<RemoveObjectiveRequested>()
            .add_message::<SfxEvent>()
            .add_message::<WindowFocused>()
            .init_resource::<MenuCueClaimed>()
            .add_systems(
                Update,
                (
                    publish_detail.in_set(MenuNavigationSet::Providers),
                    (apply_actions, tick_hold, send_removal, validate)
                        .chain()
                        .after(InteractionLockSet)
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

fn open_prompt(stack: &mut MenuStack) {
    stack.push(DETAIL_LEVEL);
    if let Some(level) = stack.current_mut() {
        level.cursor = YES_CURSOR;
    }
}

/// The system sounds of the prompt.
#[derive(bevy::ecs::system::SystemParam)]
struct Cues<'w> {
    table: Option<Res<'w, SystemSfxTable>>,
    sfx: MessageWriter<'w, SfxEvent>,
    claim: ResMut<'w, MenuCueClaimed>,
}

impl Cues<'_> {
    /// An answer closes a level: the confirm sound replaces the cancel sound
    /// the menu cues would play for it.
    fn answer(&mut self) {
        self.claim.0 = true;
        if let Some(se_id) = self.table.as_ref().and_then(|table| table.ui_menu_confirm) {
            self.sfx.write(SfxEvent::new(se_id));
        }
    }

    /// Yes was let go before the gauge filled.
    fn release(&mut self) {
        if let Some(se_id) = self.table.as_ref().and_then(|table| table.ui_menu_cancel) {
            self.sfx.write(SfxEvent::new(se_id));
        }
    }
}

/// Enter on a list row opens the detail, or reopens its prompt. Yes and No
/// answer the prompt.
fn apply_actions(
    mut actions: MessageReader<ProviderMenuAction>,
    providers: Res<MenuProviders>,
    list: Res<VanaboutListView>,
    mut mode: ResMut<InputMode>,
    mut removal: ResMut<Removal>,
    mut cues: Cues,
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
                if let Some(target) = removal.target {
                    if target.slot == slot && row.removable {
                        removal.stage = Stage::Confirm;
                        open_prompt(stack);
                    }
                    continue;
                }
                removal.target = Some(Target { slot, id: row.id });
                removal.list_depth = stack.levels.len();
                removal.list_cursor = stack.current().map_or(0, |level| level.cursor);
                removal.held = None;
                if row.removable {
                    removal.stage = Stage::Confirm;
                    open_prompt(stack);
                } else {
                    removal.stage = Stage::Detail;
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
                    (YES, Stage::Hold) => {
                        removal.held = Some(Duration::ZERO);
                        removal.held_by_mouse = false;
                    }
                    (YES, Stage::HoldClosed) => {}
                    (NO, Stage::Hold | Stage::HoldClosed | Stage::Confirm) => {
                        removal.stage = Stage::Detail;
                        removal.held = None;
                        stack.pop();
                        cues.answer();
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
struct HoldInput<'w, 's> {
    keys: Option<Res<'w, ButtonInput<KeyCode>>>,
    mouse: Option<Res<'w, ButtonInput<MouseButton>>>,
    yes: Query<'w, 's, &'static Hovered, With<VanaboutYesAnswer>>,
    focus: MessageReader<'w, 's, WindowFocused>,
}

impl HoldInput<'_, '_> {
    fn key_held(&self) -> bool {
        self.keys
            .as_deref()
            .is_some_and(|keys| keys.pressed(KeyCode::Enter) || keys.pressed(KeyCode::NumpadEnter))
    }

    fn mouse_held(&self) -> bool {
        self.mouse
            .as_deref()
            .is_some_and(|mouse| mouse.pressed(MouseButton::Left))
    }

    fn pressed_on_yes(&self) -> bool {
        self.mouse
            .as_deref()
            .is_some_and(|mouse| mouse.just_pressed(MouseButton::Left))
            && self.pointer_on_yes()
    }

    fn pointer_on_yes(&self) -> bool {
        self.yes.iter().any(|hovered| hovered.0)
    }

    /// Whether the window lost the focus since the last tick. A window that never had it, as
    /// in a remote-driven client, still takes a hold.
    fn focus_lost(&mut self) -> bool {
        self.focus
            .read()
            .fold(false, |lost, event| lost | !event.focused)
    }
}

/// The cursor row of the focused menu level.
fn prompt_cursor(mode: &InputMode) -> Option<usize> {
    match mode {
        InputMode::Menu(stack) => stack.current().map(|level| level.cursor),
        _ => None,
    }
}

/// Grows the hold while Yes stays pressed. A mouse press on Yes waits
/// [`MOUSE_LEAD`] first. An early release, or a hold that loses Yes, resets it
/// and sends nothing; a full hold requests the removal and closes the detail.
fn tick_hold(
    time: Res<Time>,
    lock: Res<InteractionLock>,
    mut input: HoldInput,
    mut mode: ResMut<InputMode>,
    mut removal: ResMut<Removal>,
    mut requests: MessageWriter<RemoveObjectiveRequested>,
    mut cues: Cues,
) {
    let focus_lost = input.focus_lost();
    if lock.started && removal.target.is_some() {
        if let InputMode::Menu(stack) = &mut *mode {
            stack.levels.retain(|level| level.kind != DETAIL_LEVEL);
        }
        removal.clear();
        return;
    }
    if lock.ended && removal.stage == Stage::Hold {
        removal.stage = Stage::HoldClosed;
        removal.held = None;
        removal.mouse_lead = None;
        removal.off_yes = 0;
        removal.held_by_mouse = false;
        removal.bar_closed_cursor = prompt_cursor(&mode).unwrap_or(NO_CURSOR);
        return;
    }
    if removal.stage == Stage::HoldClosed {
        if let Some(cursor) = prompt_cursor(&mode) {
            if cursor == YES_CURSOR && removal.bar_closed_cursor != YES_CURSOR {
                removal.stage = Stage::Hold;
            }
            removal.bar_closed_cursor = cursor;
        }
        return;
    }
    if removal.stage != Stage::Hold {
        removal.mouse_lead = None;
    } else if removal.held.is_none() && input.pressed_on_yes() {
        removal.mouse_lead = Some(Duration::ZERO);
        removal.off_yes = 0;
        if let InputMode::Menu(stack) = &mut *mode {
            if let Some(level) = stack.current_mut() {
                level.cursor = YES_CURSOR;
            }
        }
        return;
    }
    let by_mouse =
        removal.mouse_lead.is_some() || (removal.held.is_some() && removal.held_by_mouse);
    if by_mouse {
        removal.off_yes = if input.pointer_on_yes() {
            0
        } else {
            removal.off_yes.saturating_add(1)
        };
    }
    let cursor_left = matches!(&*mode, InputMode::Menu(stack)
        if stack.current().is_some_and(|level| level.cursor != YES_CURSOR));
    let lost = (by_mouse && removal.off_yes >= OFF_YES_FRAMES) || focus_lost || cursor_left;
    if let Some(lead) = removal.mouse_lead {
        if !input.mouse_held() || lost {
            removal.mouse_lead = None;
            cues.release();
            return;
        }
        let lead = lead + time.delta();
        if lead > MOUSE_LEAD {
            removal.mouse_lead = None;
            removal.held = Some(Duration::ZERO);
            removal.held_by_mouse = true;
        } else {
            removal.mouse_lead = Some(lead);
        }
        return;
    }
    let Some(held) = removal.held else {
        return;
    };
    let down = if removal.held_by_mouse {
        input.mouse_held()
    } else {
        input.key_held()
    };
    if !down || lost {
        removal.held = None;
        cues.release();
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
    cues.answer();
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

/// Keeps the detail in step with the menu stack. A popped prompt leaves the
/// detail over the list level with its cursor frozen. A popped list level
/// (a second Escape) closes the detail and puts the list back. Anything else
/// closes the detail: the objective left the log, the route cleared, or the
/// menu closed.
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
    let present = row_of(&list, target.slot)
        .is_some_and(|row| row.id == target.id && row.name.is_some())
        && providers.root_ready(MenuRoute::Quests);
    if let (true, InputMode::Menu(stack)) = (present, &mut *mode) {
        let at_list = stack.levels.len() == removal.list_depth
            && stack
                .current()
                .is_some_and(|level| level.kind == LIST_LEVEL);
        let prompt = stack.levels.iter().any(|level| level.kind == DETAIL_LEVEL);
        if removal.stage == Stage::Detail && at_list {
            if let Some(level) = stack.current_mut() {
                level.cursor = removal.list_cursor;
            }
            return;
        }
        if removal.stage != Stage::Detail && prompt {
            return;
        }
        if removal.stage != Stage::Detail && at_list {
            removal.stage = Stage::Detail;
            removal.held = None;
            if let Some(level) = stack.current_mut() {
                level.cursor = removal.list_cursor;
            }
            return;
        }
        if removal.stage == Stage::Detail && stack.levels.len() + 1 == removal.list_depth {
            stack.push(LIST_LEVEL);
            if let Some(level) = stack.current_mut() {
                level.cursor = removal.list_cursor;
            }
        }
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
        state: DetailState::Plain,
        completed: false,
        // Every Vana'Bout objective observed so far is not repeatable.
        repeatable: false,
        has_next_page: false,
        prompt: removal.stage != Stage::Detail,
        question: if matches!(removal.stage, Stage::Hold | Stage::HoldClosed) {
            DetailQuestion::Hold
        } else {
            DetailQuestion::Remove
        },
        hold: removal.hold_fraction(),
        hold_bar: removal.stage != Stage::HoldClosed,
    })
}

fn answer_row(id: MenuRowId, label: &str) -> MenuProviderRow {
    MenuProviderRow {
        note: None,
        id,
        label: label.into(),
        help: String::new(),
        enabled: true,
        action: MenuRowAction::Domain(MenuActionId(id.0)),
    }
}

fn detail_page(owned: bool) -> MenuPageContent {
    MenuPageContent {
        // The header strip reads `RoE`; the question is drawn in the pane.
        title: "RoE".into(),
        rows: vec![answer_row(YES, "Yes"), answer_row(NO, "No")],
        vertical: MenuVerticalPolicy::SideBySide,
        presentation: MenuPresentation {
            surface: if owned {
                MenuSurface::FeatureOwned
            } else {
                MenuSurface::Generic
            },
            // The reference keeps Commands drawn behind the question.
            retain_root_backdrop: owned,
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
            detail_page(presenter.is_some()),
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
    use kuluu_render::hud::vanabout_detail::{HOLD_QUESTION, REMOVE_QUESTION};
    use kuluu_render::hud::vanabout_list::VanaboutRowClass;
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
            date: 0,
            repeatable: false,
            name: name.into(),
            description: "Special Reward: 30 plaudits.".into(),
            next_page: String::new(),
            required,
            sparks: 1000,
            exp: 5000,
            capacity_points: 0,
            accolades: 0,
        }
    }

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins((bevy::state::app::StatesPlugin, MinimalPlugins))
            .init_state::<AppPhase>()
            .insert_resource(ProviderMenuInputAvailable)
            .insert_resource(SceneState::default())
            .insert_resource(kuluu_render::EventLog::default())
            .insert_resource(InputMode::World)
            .insert_resource(ButtonInput::<KeyCode>::default())
            .insert_resource(ButtonInput::<MouseButton>::default())
            .insert_resource(SystemSfxTable::reference_baseline())
            .insert_resource(TimeUpdateStrategy::ManualDuration(FRAME))
            .add_plugins((
                MenuNavigationPlugin,
                QuestsMenuPlugin,
                VanaboutRemovalPlugin,
            ))
            // As under the provider menu input owner: a frame draws the page it
            // published before the feature owners act.
            .configure_sets(
                Update,
                NativeProviderMenuSet::Effects.after(MenuNavigationSet::Providers),
            );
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

    /// Publishes what the last frame's action changed, without advancing time.
    fn settle(app: &mut App) {
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO));
        app.update();
        app.insert_resource(TimeUpdateStrategy::ManualDuration(FRAME));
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
        settle(app);
    }

    fn set_cursor(app: &mut App, cursor: usize) {
        if let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() {
            stack.current_mut().unwrap().cursor = cursor;
        }
    }

    /// Answers `id` as the navigation core would, with the cursor on its row.
    fn answer(app: &mut App, id: MenuRowId) {
        set_cursor(app, if id == YES { YES_CURSOR } else { NO_CURSOR });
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
        settle(app);
    }

    fn top(app: &App) -> (MenuKind, usize) {
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            panic!("menu");
        };
        let level = stack.current().unwrap();
        (level.kind, level.cursor)
    }

    fn depth(app: &App) -> usize {
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            panic!("menu");
        };
        stack.levels.len()
    }

    fn requests(app: &mut App) -> Vec<RemoveObjectiveRequested> {
        app.world_mut()
            .resource_mut::<Messages<RemoveObjectiveRequested>>()
            .drain()
            .collect()
    }

    fn cues(app: &mut App) -> Vec<u32> {
        app.world_mut()
            .resource_mut::<Messages<SfxEvent>>()
            .drain()
            .map(|event| event.se_id)
            .collect()
    }

    /// The Hold prompt open, its earlier cues drained.
    fn hold_prompt() -> App {
        let mut app = app();
        enter_list_row(&mut app, 44);
        answer(&mut app, YES);
        cues(&mut app);
        app
    }

    fn press_mouse_on_yes(app: &mut App) {
        app.world_mut().spawn((VanaboutYesAnswer, Hovered(true)));
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .clear_just_pressed(MouseButton::Left);
    }

    fn gauge(app: &App) -> f32 {
        app.world()
            .resource::<VanaboutDetailView>()
            .0
            .as_ref()
            .unwrap()
            .hold
    }

    #[test]
    fn no_plays_the_confirm_sound_once_and_claims_the_menu_cue() {
        let mut app = hold_prompt();
        answer(&mut app, NO);
        assert_eq!(cues(&mut app), [2]);
        assert!(app.world().resource::<MenuCueClaimed>().0);
    }

    #[test]
    fn an_early_release_plays_the_cancel_sound_and_keeps_the_prompt() {
        let mut app = hold_prompt();
        hold_enter(&mut app, 0);
        answer(&mut app, YES);
        app.update();
        release_enter(&mut app);
        assert_eq!(cues(&mut app), [3]);
        assert_eq!(top(&app).0, DETAIL_LEVEL);
    }

    #[test]
    fn a_full_hold_plays_the_confirm_sound_once() {
        let mut app = hold_prompt();
        hold_enter(&mut app, 0);
        answer(&mut app, YES);
        let frames = (HOLD_TO_REMOVE.as_millis() / FRAME.as_millis()) as usize + 2;
        let mut heard = Vec::new();
        for _ in 0..frames {
            app.update();
            heard.extend(cues(&mut app));
        }
        assert_eq!(heard, [2]);
        assert!(app.world().resource::<MenuCueClaimed>().0);
    }

    #[test]
    fn a_mouse_hold_on_yes_fills_the_gauge_after_half_a_second() {
        let mut app = hold_prompt();
        press_mouse_on_yes(&mut app);
        for _ in 0..5 {
            app.update();
        }
        assert_eq!(gauge(&app), 0.0);
        for _ in 0..3 {
            app.update();
        }
        assert!(gauge(&app) > 0.0);
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .release(MouseButton::Left);
        app.update();
        app.update();
        assert_eq!(gauge(&app), 0.0);
        assert_eq!(cues(&mut app), [3]);
        assert!(requests(&mut app).is_empty());
    }

    #[test]
    fn a_mouse_hold_that_leaves_yes_cancels() {
        let mut app = hold_prompt();
        press_mouse_on_yes(&mut app);
        for _ in 0..8 {
            app.update();
        }
        assert!(gauge(&app) > 0.0);
        let world = app.world_mut();
        let yes = world
            .query_filtered::<Entity, With<VanaboutYesAnswer>>()
            .single(world)
            .unwrap();
        app.world_mut().entity_mut(yes).insert(Hovered(false));
        for _ in 0..=OFF_YES_FRAMES {
            app.update();
        }
        assert_eq!(gauge(&app), 0.0);
        assert_eq!(cues(&mut app), [3]);
        assert_eq!(top(&app).0, DETAIL_LEVEL);
        assert!(requests(&mut app).is_empty());
    }

    #[test]
    fn a_hold_cancels_when_the_window_loses_the_focus() {
        let mut app = hold_prompt();
        let window = app
            .world_mut()
            .spawn(Window {
                focused: false,
                ..default()
            })
            .id();
        hold_enter(&mut app, 0);
        answer(&mut app, YES);
        app.update();
        assert!(gauge(&app) > 0.0, "a window without the focus takes a hold");
        app.world_mut().write_message(WindowFocused {
            window,
            focused: false,
        });
        app.update();
        app.update();
        assert_eq!(gauge(&app), 0.0);
        assert_eq!(cues(&mut app), [3]);
        assert!(requests(&mut app).is_empty());
    }

    #[test]
    fn a_key_hold_cancels_when_the_cursor_moves_to_no() {
        let mut app = hold_prompt();
        hold_enter(&mut app, 0);
        answer(&mut app, YES);
        app.update();
        assert!(gauge(&app) > 0.0);
        set_cursor(&mut app, NO_CURSOR);
        app.update();
        app.update();
        assert_eq!(gauge(&app), 0.0);
        assert_eq!(cues(&mut app), [3]);
        assert_eq!(top(&app), (DETAIL_LEVEL, NO_CURSOR));
        assert!(requests(&mut app).is_empty());
    }

    #[test]
    fn a_lock_start_drops_a_held_yes_and_closes_the_prompt() {
        let locks: [fn(&mut App); 4] = [
            |app| {
                app.world_mut()
                    .resource_mut::<kuluu_render::EventLog>()
                    .push(kuluu_snapshot::ViewerEvent::CutsceneStarted { event_id: 1 });
            },
            |app| scene(app).self_frozen = true,
            |app| scene(app).self_charmed = true,
            |app| scene(app).self_server_status = 6,
        ];
        for lock in locks {
            let mut app = hold_prompt();
            hold_enter(&mut app, 0);
            answer(&mut app, YES);
            app.update();
            assert!(gauge(&app) > 0.0);
            lock(&mut app);
            assert!(run_frames(&mut app, 40).is_empty());
            assert_eq!(top(&app).0, LIST_LEVEL);
            assert!(app.world().resource::<VanaboutDetailView>().0.is_none());
        }
    }

    #[test]
    fn a_lock_end_closes_the_hold_bar_and_keeps_the_prompt_until_the_cursor_moves_onto_yes() {
        let mut app = app();
        scene(&mut app).self_frozen = true;
        app.update();
        enter_list_row(&mut app, 44);
        answer(&mut app, YES);
        hold_enter(&mut app, 0);
        answer(&mut app, YES);
        app.update();
        assert!(gauge(&app) > 0.0);
        scene(&mut app).self_frozen = false;
        app.update();
        app.update();
        assert_eq!(top(&app), (DETAIL_LEVEL, YES_CURSOR));
        let detail = app
            .world()
            .resource::<VanaboutDetailView>()
            .0
            .clone()
            .unwrap();
        assert_eq!(detail.question, DetailQuestion::Hold);
        assert!(!detail.hold_bar, "the lock end closes the gauge bar");
        assert_eq!(gauge(&app), 0.0);
        assert!(
            run_frames(&mut app, 40).is_empty(),
            "a held Enter sends nothing"
        );
        answer(&mut app, YES);
        assert_eq!(top(&app), (DETAIL_LEVEL, YES_CURSOR));
        assert!(
            !app.world()
                .resource::<VanaboutDetailView>()
                .0
                .as_ref()
                .unwrap()
                .hold_bar,
            "a new Enter on Yes does not open the bar"
        );
        assert!(run_frames(&mut app, 40).is_empty());
        set_cursor(&mut app, NO_CURSOR);
        app.update();
        set_cursor(&mut app, YES_CURSOR);
        app.update();
        app.update();
        let detail = app
            .world()
            .resource::<VanaboutDetailView>()
            .0
            .clone()
            .unwrap();
        assert!(detail.hold_bar, "the cursor move onto Yes opens a new bar");
        assert_eq!(gauge(&app), 0.0);
        answer(&mut app, YES);
        let frames = (HOLD_TO_REMOVE.as_millis() / FRAME.as_millis()) as usize + 2;
        assert_eq!(run_frames(&mut app, frames).len(), 1);
    }

    #[test]
    fn no_answers_at_once_when_a_lock_end_has_closed_the_bar() {
        let mut app = app();
        scene(&mut app).self_frozen = true;
        app.update();
        enter_list_row(&mut app, 44);
        answer(&mut app, YES);
        scene(&mut app).self_frozen = false;
        app.update();
        app.update();
        assert!(
            !app.world()
                .resource::<VanaboutDetailView>()
                .0
                .as_ref()
                .unwrap()
                .hold_bar
        );
        answer(&mut app, NO);
        assert_eq!(top(&app).0, LIST_LEVEL);
        assert!(requests(&mut app).is_empty());
    }

    /// The removal requests of `frames` updates, read each frame before the
    /// message buffer drops them.
    fn run_frames(app: &mut App, frames: usize) -> Vec<RemoveObjectiveRequested> {
        let mut sent = Vec::new();
        for _ in 0..frames {
            app.update();
            sent.extend(requests(app));
        }
        sent
    }

    fn scene(app: &mut App) -> &mut kuluu_snapshot::SceneSnapshot {
        &mut app
            .world_mut()
            .resource_mut::<SceneState>()
            .into_inner()
            .snapshot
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
        settle(app);
    }

    #[test]
    fn the_question_page_keeps_the_commands_column_drawn() {
        assert!(detail_page(true).presentation.retain_root_backdrop);
        assert!(!detail_page(false).presentation.retain_root_backdrop);
    }

    #[test]
    fn enter_on_a_removable_row_opens_the_detail_with_the_cursor_on_yes() {
        let mut app = app();
        enter_list_row(&mut app, 44);
        app.update();
        assert_eq!(top(&app), (DETAIL_LEVEL, YES_CURSOR));
        let view = app
            .world()
            .resource::<VanaboutDetailView>()
            .0
            .clone()
            .unwrap();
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
        assert_eq!(page.title, "RoE");
        let labels: Vec<_> = page.rows.iter().map(|row| row.label.as_str()).collect();
        assert_eq!(labels, ["Yes", "No"]);
    }

    #[test]
    fn a_fixed_vbd_row_opens_a_detail_without_a_prompt_or_level() {
        let mut app = app();
        let depth = depth(&app);
        enter_list_row(&mut app, 53);
        app.update();
        assert_eq!(top(&app).0, LIST_LEVEL);
        assert_eq!(self::depth(&app), depth);
        let view = app
            .world()
            .resource::<VanaboutDetailView>()
            .0
            .clone()
            .unwrap();
        assert_eq!(view.title, "Domain Invasion (VBD)");
        assert!(!view.prompt);
        assert!(requests(&mut app).is_empty());
    }

    #[test]
    fn enter_on_a_promptless_detail_does_nothing() {
        let mut app = app();
        enter_list_row(&mut app, 53);
        let before = (top(&app), depth(&app));
        enter_list_row(&mut app, 53);
        assert_eq!((top(&app), depth(&app)), before);
        assert!(app.world().resource::<VanaboutDetailView>().0.is_some());
    }

    #[test]
    fn no_on_the_hold_prompt_closes_the_prompt_and_keeps_the_detail() {
        let mut app = app();
        enter_list_row(&mut app, 44);
        let list_depth = depth(&app) - 1;
        answer(&mut app, YES);
        answer(&mut app, NO);
        assert_eq!(top(&app).0, LIST_LEVEL);
        assert_eq!(depth(&app), list_depth);
        let view = app
            .world()
            .resource::<VanaboutDetailView>()
            .0
            .clone()
            .unwrap();
        assert!(!view.prompt);
        assert!(requests(&mut app).is_empty());
        enter_list_row(&mut app, 44);
        assert_eq!(top(&app), (DETAIL_LEVEL, YES_CURSOR));
        let view = app
            .world()
            .resource::<VanaboutDetailView>()
            .0
            .clone()
            .unwrap();
        assert_eq!(view.question(), REMOVE_QUESTION);
        assert!(view.prompt);
    }

    #[test]
    fn the_detail_page_header_reads_roe() {
        let mut app = app();
        enter_list_row(&mut app, 44);
        let page = app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Quests, VANABOUT_DETAIL_PAGE)
            .unwrap();
        assert_eq!(page.title, "RoE");
    }

    #[test]
    fn the_list_rows_follow_the_removable_flag() {
        let app = app();
        let list = app.world().resource::<VanaboutListView>();
        let removable: Vec<_> = list
            .rows
            .iter()
            .map(|row| (row.slot, row.removable))
            .collect();
        assert_eq!(removable, [(44, true), (53, false), (62, false)]);
    }

    #[test]
    fn yes_opens_the_hold_prompt_with_the_cursor_on_no() {
        let mut app = app();
        enter_list_row(&mut app, 44);
        answer(&mut app, YES);
        assert_eq!(top(&app), (DETAIL_LEVEL, NO_CURSOR));
        let view = app
            .world()
            .resource::<VanaboutDetailView>()
            .0
            .clone()
            .unwrap();
        assert_eq!(view.question(), HOLD_QUESTION);
        assert_eq!(view.hold, 0.0);
    }

    #[test]
    fn no_on_the_remove_prompt_closes_only_the_prompt_and_enter_reopens_it() {
        let mut app = app();
        enter_list_row(&mut app, 44);
        let list_depth = depth(&app) - 1;
        answer(&mut app, NO);
        assert_eq!((top(&app).0, depth(&app)), (LIST_LEVEL, list_depth));
        let view = app
            .world()
            .resource::<VanaboutDetailView>()
            .0
            .clone()
            .unwrap();
        assert!(!view.prompt);
        assert!(requests(&mut app).is_empty());
        enter_list_row(&mut app, 44);
        assert_eq!(top(&app), (DETAIL_LEVEL, YES_CURSOR));
    }

    #[test]
    fn a_tap_on_yes_sends_nothing_and_resets_the_gauge() {
        let mut app = app();
        enter_list_row(&mut app, 44);
        answer(&mut app, YES);
        hold_enter(&mut app, 0);
        answer(&mut app, YES);
        app.update();
        let gauge = app
            .world()
            .resource::<VanaboutDetailView>()
            .0
            .clone()
            .unwrap()
            .hold;
        assert!(gauge > 0.0 && gauge < 1.0, "the gauge fills while held");
        release_enter(&mut app);
        let view = app
            .world()
            .resource::<VanaboutDetailView>()
            .0
            .clone()
            .unwrap();
        assert_eq!(view.hold, 0.0);
        assert!(requests(&mut app).is_empty());
        assert_eq!(top(&app), (DETAIL_LEVEL, YES_CURSOR));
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
    fn escape_closes_the_prompt_then_the_detail() {
        let mut app = app();
        enter_list_row(&mut app, 44);
        let list_depth = depth(&app) - 1;
        if let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() {
            stack.pop();
        }
        app.update();
        assert!(app.world().resource::<VanaboutDetailView>().0.is_some());
        assert_eq!(top(&app).0, LIST_LEVEL);
        if let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() {
            stack.pop();
        }
        app.update();
        assert!(app.world().resource::<VanaboutDetailView>().0.is_none());
        assert_eq!(app.world().resource::<Removal>().target, None);
        assert_eq!((top(&app).0, depth(&app)), (LIST_LEVEL, list_depth));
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

    fn send_app(
        count: u32,
        required: Option<u32>,
    ) -> (App, tokio::sync::mpsc::Receiver<AgentCommand>) {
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
                    record_dot: false,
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
