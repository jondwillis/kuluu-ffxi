//! Owns the Synthesis route of the Commands menu: the side menu, the crystal
//! list, the Synthesis window and History, and the one c2s 0x096 request that
//! OK sends.
//!
//! The server answers with s2c 0x06F and its own inventory updates; this
//! owner changes no inventory. The reference flow, the request layout and
//! their provenance are in docs/synthesis-observations.md.

use bevy::ecs::system::SystemParam;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use kuluu_render::hud::item_detail::SortOptions;
use kuluu_render::hud::menu_navigation::{
    MenuActionId, MenuNavigationSet, MenuPageContent, MenuPageId, MenuPresentation, MenuProviderId,
    MenuProviderRow, MenuProviders, MenuRoute, MenuRowAction, MenuRowId, MenuSurface,
    MenuVerticalPolicy, ProviderMenuInputAvailable,
};
use kuluu_render::hud::synthesis::{
    bag_rows, plan, record_history, sort_bag_rows, BagRow, GridFocus, Recipe, SynthesisGrid,
    SynthesisPage, SynthesisPresentationReady, SynthesisScreen, CRYSTALS_HELP, CRYSTAL_SYNTHESIS,
    CRYSTAL_SYNTHESIS_HELP, HISTORY, HISTORY_HELP, ITEMS_TITLE, MENU_TITLE, OPTION_FAVORITE,
    OPTION_ROWS, SLOTS,
};
use kuluu_render::{Action, Bindings, InputMode, MenuKind, SceneState};
use kuluu_session::state::AgentCommand;
use kuluu_snapshot::{SceneSnapshot, Stage, SynthesisResult};

use super::provider_menu::{NativeProviderMenuSet, ProviderMenuAction};
use super::window_cues::{synthesis_cues, synthesis_history_cues, LevelCues};
use super::{KeyEventStreams, WorldKeyClaims};
use crate::view_native::command_feedback::{CommandFeedbackEmitted, CommandFeedbackSet};
use crate::view_native::command_surface::{error_message, CommandFeedback, MessageResource};
use crate::view_native::gamepad_input::PadKeyEvent;
use crate::view_native::input::{handle_input_system, CommandTx};
use crate::view_native::AppPhase;

const OWNER: MenuProviderId = MenuProviderId("native-synthesis");

/// How long a sent request blocks another one without an answer. The server
/// answers within the synthesis animation; this only frees a lost answer.
const ANSWER_WAIT_SECS: f64 = 30.0;

pub struct SynthesisPlugin;

impl Plugin for SynthesisPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MenuProviders>();
        app.world_mut()
            .resource_mut::<MenuProviders>()
            .register(MenuRoute::Synthesis, OWNER)
            .expect("Synthesis requires one route owner");
        app.init_resource::<WorldKeyClaims>()
            .init_resource::<SynthesisRequests>()
            .init_resource::<SynthesisOpenRequest>()
            .add_message::<ProviderMenuAction>()
            .add_message::<CommandFeedbackEmitted>()
            .add_message::<KeyboardInput>()
            .add_message::<PadKeyEvent>()
            .add_systems(
                Update,
                (
                    publish.in_set(MenuNavigationSet::Providers),
                    (grid_keys, history_keys)
                        .after(handle_input_system)
                        .before(super::text_input_system)
                        .before(CommandFeedbackSet),
                    (apply_actions, open_requested, track)
                        .chain()
                        .in_set(NativeProviderMenuSet::Effects),
                )
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(OnExit(AppPhase::InGame), reset);
    }
}

/// The inventory index of a crystal another window asked to open the grid on.
#[derive(Resource, Default)]
pub(super) struct SynthesisOpenRequest(pub Option<u8>);

/// The request in flight and the session it belongs to.
#[derive(Resource, Default)]
struct SynthesisRequests {
    /// The recipe of the request without an answer, and when it was sent.
    pending: Option<(Recipe, f64)>,
    /// The last result receipt this owner has read.
    receipt: u64,
    /// The character and zone the selections were made in.
    context: Option<(Option<u32>, u64)>,
}

fn reset(
    mut providers: ResMut<MenuProviders>,
    mut requests: ResMut<SynthesisRequests>,
    screen: Option<ResMut<SynthesisScreen>>,
) {
    providers.clear_route(MenuRoute::Synthesis);
    *requests = SynthesisRequests::default();
    if let Some(mut screen) = screen {
        *screen = SynthesisScreen::default();
    }
}

fn ready(snapshot: &SceneSnapshot) -> bool {
    snapshot.stage == Stage::InZone
        && snapshot.self_char_id.is_some_and(|id| id != 0)
        && snapshot.inventory_initial_load_complete
}

fn row(id: u64, label: &str, help: &str, action: MenuRowAction) -> MenuProviderRow {
    MenuProviderRow {
        note: None,
        id: MenuRowId(id),
        label: label.into(),
        help: help.into(),
        enabled: true,
        action,
    }
}

fn page(
    title: &str,
    rows: Vec<MenuProviderRow>,
    vertical: MenuVerticalPolicy,
    surface: MenuSurface,
    counter: Option<(usize, usize)>,
) -> MenuPageContent {
    MenuPageContent {
        title: title.into(),
        rows,
        vertical,
        presentation: MenuPresentation {
            surface,
            retain_root_backdrop: false,
            counter,
            underlined_row: None,
            retain_route_root: false,
            untitled_list: false,
            sideways: None,
        },
    }
}

fn item_name(item_no: u16) -> String {
    ffxi_vocab::item_names::lookup(item_no)
        .map(str::to_string)
        .unwrap_or_else(|| format!("Item #{item_no}"))
}

/// Every page of the route, the side menu first.
fn pages(screen: &SynthesisScreen) -> Vec<(MenuPageId, MenuPageContent)> {
    let side = vec![
        row(
            0,
            CRYSTAL_SYNTHESIS,
            CRYSTAL_SYNTHESIS_HELP,
            MenuRowAction::OpenPage(SynthesisPage::Crystals.id()),
        ),
        row(
            1,
            HISTORY,
            HISTORY_HELP,
            MenuRowAction::OpenPage(SynthesisPage::History.id()),
        ),
    ];
    let crystals: Vec<MenuProviderRow> = screen
        .crystals()
        .iter()
        .map(|crystal| {
            row(
                crystal.index.into(),
                &item_name(crystal.item_no),
                CRYSTALS_HELP,
                MenuRowAction::Domain(MenuActionId(crystal.index.into())),
            )
        })
        .collect();
    let counter = Some((crystals.len(), screen.capacity));
    // The window draws its own cursor; the one row carries the help line.
    let (grid_title, grid_help) = screen.grid.as_ref().map_or(
        (MENU_TITLE, kuluu_render::hud::synthesis::GRID_HELP),
        |grid| grid.help(),
    );
    let grid = vec![row(0, "", grid_help, MenuRowAction::ReadOnly)];
    let history: Vec<MenuProviderRow> = if screen.history.is_empty() {
        vec![row(
            0,
            "",
            &screen.history_help(None),
            MenuRowAction::Domain(MenuActionId(0)),
        )]
    } else {
        screen
            .history
            .iter()
            .enumerate()
            .map(|(slot, recipe)| {
                let product = item_name(recipe.product);
                row(
                    slot as u64,
                    &product,
                    &screen.history_help(Some(&product)),
                    MenuRowAction::Domain(MenuActionId(slot as u64)),
                )
            })
            .collect()
    };
    vec![
        (
            SynthesisPage::Root.id(),
            page(
                MENU_TITLE,
                side,
                MenuVerticalPolicy::Wrap,
                MenuSurface::Generic,
                None,
            ),
        ),
        (
            SynthesisPage::Crystals.id(),
            page(
                ITEMS_TITLE,
                crystals,
                MenuVerticalPolicy::Clamp,
                MenuSurface::FeatureOwned,
                counter,
            ),
        ),
        (
            SynthesisPage::Grid.id(),
            page(
                grid_title,
                grid,
                MenuVerticalPolicy::Clamp,
                MenuSurface::FeatureOwned,
                None,
            ),
        ),
        (
            SynthesisPage::History.id(),
            page(
                MENU_TITLE,
                history,
                MenuVerticalPolicy::Clamp,
                MenuSurface::FeatureOwned,
                None,
            ),
        ),
    ]
}

fn publish(
    scene: Option<Res<SceneState>>,
    input: Option<Res<ProviderMenuInputAvailable>>,
    presenter: Option<Res<SynthesisPresentationReady>>,
    mut screen: Option<ResMut<SynthesisScreen>>,
    sort: Option<Res<SortOptions>>,
    mut providers: ResMut<MenuProviders>,
) {
    let snapshot = scene
        .as_ref()
        .map(|scene| &scene.snapshot)
        .filter(|snapshot| ready(snapshot))
        .filter(|_| input.is_some() && presenter.is_some());
    let (Some(snapshot), Some(screen)) = (snapshot, screen.as_deref_mut()) else {
        providers.clear_route(MenuRoute::Synthesis);
        return;
    };
    let mut rows = bag_rows(snapshot);
    if let Some(sort) = sort.as_deref() {
        sort_bag_rows(&mut rows, &sort.order);
    }
    if screen.rows != rows {
        screen.rows = rows;
    }
    let capacity = snapshot
        .container(0)
        .map_or(0, |bag| usize::from(bag.capacity));
    if screen.capacity != capacity {
        screen.capacity = capacity;
    }
    for (page, content) in pages(screen) {
        providers
            .publish_presented(MenuRoute::Synthesis, OWNER, page, content)
            .expect("Synthesis owns its pages");
    }
}

/// The reference refuses to open the grid while the main bag has no free
/// slot, on both routes, and leaves the menu as it was
/// (docs/synthesis-observations.md).
fn refuse_full_bag(
    screen: &SynthesisScreen,
    feedback: &mut MessageWriter<CommandFeedbackEmitted>,
) -> bool {
    let full = screen.capacity > 0 && screen.rows.len() >= screen.capacity;
    if full {
        feedback.write(CommandFeedbackEmitted(CommandFeedback::game_message(
            MessageResource::Errors,
            error_message::INVENTORY_FULL,
        )));
    }
    full
}

/// Enter on a crystal opens the Synthesis window on it. Enter on a History
/// row moves the cursor to OK, dim or not.
fn apply_actions(
    mut actions: MessageReader<ProviderMenuAction>,
    providers: Res<MenuProviders>,
    mut feedback: MessageWriter<CommandFeedbackEmitted>,
    mut mode: Option<ResMut<InputMode>>,
    mut screen: Option<ResMut<SynthesisScreen>>,
) {
    for action in actions.read() {
        let page = action.selection.projection.page;
        if action.selection.projection.route != MenuRoute::Synthesis
            || providers.resolve(action.selection).is_err()
        {
            continue;
        }
        let Some(screen) = screen.as_deref_mut() else {
            continue;
        };
        if page == SynthesisPage::Crystals.id() {
            let Some(crystal) = screen
                .crystals()
                .into_iter()
                .find(|crystal| u64::from(crystal.index) == action.action.0)
            else {
                continue;
            };
            if refuse_full_bag(screen, &mut feedback) {
                continue;
            }
            screen.grid = Some(SynthesisGrid::open(crystal));
            if let Some(InputMode::Menu(stack)) = mode.as_deref_mut() {
                stack.push(SynthesisPage::Grid.kind());
            }
        } else if page == SynthesisPage::History.id() {
            screen.history_focus = Some(GridFocus::Ok);
        }
    }
}

/// Items > crystal > Use opens the grid on that crystal above the Items list;
/// Cancel returns to the list, as in the reference.
fn open_requested(
    mut request: ResMut<SynthesisOpenRequest>,
    mut mode: Option<ResMut<InputMode>>,
    mut screen: Option<ResMut<SynthesisScreen>>,
    mut feedback: MessageWriter<CommandFeedbackEmitted>,
) {
    let Some(index) = request.0.take() else {
        return;
    };
    let (Some(screen), Some(InputMode::Menu(stack))) = (screen.as_deref_mut(), mode.as_deref_mut())
    else {
        return;
    };
    let Some(crystal) = screen
        .crystals()
        .into_iter()
        .find(|crystal| crystal.index == index && !crystal.locked)
    else {
        return;
    };
    if refuse_full_bag(screen, &mut feedback) {
        return;
    }
    screen.grid = Some(SynthesisGrid::open(crystal));
    if stack
        .current()
        .is_some_and(|level| matches!(level.kind, MenuKind::ItemAction { .. }))
    {
        stack.pop();
    }
    stack.push(SynthesisPage::Grid.kind());
}

/// Result codes that add a History row (docs/synthesis-observations.md
/// "Server results"). The other codes end before a product exists.
const RESULT_SUCCESS: u8 = 0x00;
const RESULT_FAILED: u8 = 0x01;
const RESULT_DESYNTHESIS: u8 = 0x0C;

/// The History row an accepted result adds. A success or a desynthesis
/// success lists its product, and a failure lists the refuse item the server
/// names, Mangled Mess in the reference. The recipe is the crystal and
/// materials the result echoes, else the request that was sent.
fn history_recipe(result: &SynthesisResult, sent: Option<Recipe>) -> Option<Recipe> {
    let recorded = matches!(
        result.result,
        RESULT_SUCCESS | RESULT_FAILED | RESULT_DESYNTHESIS
    );
    if !recorded || result.item_no == 0 {
        return None;
    }
    if result.crystal != 0 {
        return Some(Recipe {
            product: result.item_no,
            grade: result.grade,
            result: result.result,
            crystal: result.crystal,
            materials: result.materials,
            ..Default::default()
        });
    }
    sent.map(|recipe| Recipe {
        product: result.item_no,
        grade: result.grade,
        result: result.result,
        ..recipe
    })
}

/// Clears what no longer applies: a closed window's selections, all
/// selections after a zone change or a new character, and the request lock
/// once its answer arrives. Each new success, desynthesis success or failure
/// adds its recipe to History.
fn track(
    scene: Option<Res<SceneState>>,
    time: Option<Res<Time>>,
    mut mode: Option<ResMut<InputMode>>,
    mut requests: ResMut<SynthesisRequests>,
    mut screen: Option<ResMut<SynthesisScreen>>,
) {
    let Some(screen) = screen.as_deref_mut() else {
        return;
    };
    let snapshot = scene.as_ref().map(|scene| &scene.snapshot);
    let context = snapshot.map(|snapshot| (snapshot.self_char_id, snapshot.zone_generation));
    if requests.context != context {
        let new_character = requests
            .context
            .is_some_and(|(character, _)| context.is_none_or(|(now, _)| now != character));
        requests.context = context;
        requests.pending = None;
        screen.grid = None;
        screen.reset_history_cursor();
        if new_character {
            screen.history.clear();
            screen.history_char = None;
        }
    }
    if let Some(result) = snapshot.and_then(|snapshot| snapshot.synthesis_result) {
        if result.receipt != requests.receipt {
            requests.receipt = result.receipt;
            let sent = requests.pending.take().map(|(recipe, _)| recipe);
            if let Some(recipe) = history_recipe(&result, sent) {
                record_history(&mut screen.history, recipe);
            }
        }
    }
    let now = time.map_or(0.0, |time| time.elapsed_secs_f64());
    if requests
        .pending
        .is_some_and(|(_, sent)| now - sent > ANSWER_WAIT_SECS)
    {
        requests.pending = None;
    }
    let page = SynthesisPage::current(mode.as_deref()).map(|(page, _)| page);
    if page != Some(SynthesisPage::History) {
        screen.reset_history_cursor();
    }
    if page == Some(SynthesisPage::Grid) && screen.grid.is_none() {
        if let Some(InputMode::Menu(stack)) = mode.as_deref_mut() {
            stack.pop();
        }
    } else if page != Some(SynthesisPage::Grid) {
        screen.grid = None;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NavKey {
    Up,
    Down,
    Left,
    Right,
    Confirm,
    Cancel,
}

fn nav_key(key: &Key, bindings: Option<&Bindings>) -> Option<NavKey> {
    let bindings = bindings?;
    [
        (Action::NavUp, NavKey::Up),
        (Action::NavDown, NavKey::Down),
        (Action::NavLeft, NavKey::Left),
        (Action::NavRight, NavKey::Right),
        (Action::NavConfirm, NavKey::Confirm),
        (Action::NavCancel, NavKey::Cancel),
    ]
    .into_iter()
    .find(|(action, _)| bindings.matches_logical(*action, key))
    .map(|(_, nav)| nav)
}

fn pressed_keys(events: &mut KeyEventStreams) -> Vec<Key> {
    events
        .keyboard
        .read()
        .chain(events.pad.read().map(|event| &event.0))
        .filter(|event| event.state == bevy::input::ButtonState::Pressed)
        .map(|event| event.logical_key.clone())
        .collect()
}

/// What one key in the Synthesis window asks of the route owner.
#[derive(Clone, Debug, PartialEq, Eq)]
enum GridOutcome {
    Stay,
    /// Enter on Cancel: back to the crystal list.
    Close,
    /// Enter on OK with nothing placed.
    Empty,
    /// Enter on OK with materials.
    Send {
        crystal: BagRow,
        materials: Vec<(u16, u8)>,
    },
}

/// One key in the Synthesis window (docs/synthesis-observations.md "Menu
/// flow", steps 4 to 8). Escape in the material list returns the hand to its
/// slot; the reference behaviour there is not observed. The count control
/// takes every key while it is open.
fn press_grid(grid: &mut SynthesisGrid, rows: &[BagRow], key: NavKey) -> GridOutcome {
    if let Some(count) = grid.quantity.as_mut() {
        match key {
            NavKey::Up => count.up(),
            NavKey::Down => count.down(),
            NavKey::Left => count.left(),
            NavKey::Right => count.right(),
            NavKey::Confirm => grid.quantity_confirm(rows),
            NavKey::Cancel => grid.quantity_cancel(),
        }
        return GridOutcome::Stay;
    }
    if grid.picker.is_some() {
        match key {
            NavKey::Up | NavKey::Down => grid.picker_step(rows.len(), key == NavKey::Down),
            NavKey::Left | NavKey::Right => grid.picker_page(rows.len(), key == NavKey::Right),
            NavKey::Confirm => grid.picker_confirm(rows),
            NavKey::Cancel => grid.picker = None,
        }
        return GridOutcome::Stay;
    }
    match key {
        NavKey::Up => grid.focus = grid.focus.up(),
        NavKey::Down => grid.focus = grid.focus.down(),
        NavKey::Left => grid.focus = grid.focus.left(),
        NavKey::Right => grid.focus = grid.focus.right(),
        NavKey::Cancel => grid.focus = GridFocus::Cancel,
        NavKey::Confirm => match grid.focus {
            GridFocus::Slot(_) => grid.open_picker(),
            GridFocus::Cancel => return GridOutcome::Close,
            GridFocus::Ok => {
                let materials = grid.materials();
                if materials.is_empty() {
                    return GridOutcome::Empty;
                }
                return GridOutcome::Send {
                    crystal: grid.crystal,
                    materials,
                };
            }
        },
    }
    GridOutcome::Stay
}

/// OK closes every synthesis window to Commands, with Synthesis selected.
fn close_to_commands(mode: Option<&mut InputMode>) {
    if let Some(InputMode::Menu(stack)) = mode {
        while stack.levels.len() > 1 {
            stack.pop();
        }
    }
}

/// Whether a request still waits for its answer. OK then prints the line about a repeat that
/// comes too soon.
fn refuse_waiting(
    requests: &SynthesisRequests,
    feedback: &mut MessageWriter<CommandFeedbackEmitted>,
) -> bool {
    let waiting = requests.pending.is_some();
    if waiting {
        feedback.write(CommandFeedbackEmitted(CommandFeedback::game_message(
            MessageResource::Errors,
            error_message::REPEATED_TOO_SOON,
        )));
    }
    waiting
}

/// Sends one request unless one is waiting for its answer.
fn send(
    command: Option<&CommandTx>,
    requests: &mut SynthesisRequests,
    now: f64,
    crystal: BagRow,
    materials: Vec<(u16, u8)>,
) -> bool {
    if requests.pending.is_some() {
        return false;
    }
    let mut recipe = Recipe {
        crystal: crystal.item_no,
        ..Default::default()
    };
    for (slot, &(item_no, _)) in materials.iter().take(SLOTS).enumerate() {
        recipe.materials[slot] = item_no;
    }
    let Some(command) = command else {
        return false;
    };
    let request = AgentCommand::Synthesize {
        crystal: crystal.item_no,
        crystal_index: crystal.index,
        materials: wire_order(materials),
    };
    if command.0.try_send(request).is_err() {
        return false;
    }
    requests.pending = Some((recipe, now));
    true
}

/// The order the reference sends the materials of c2s 0x096 in: ascending item
/// id, by a selection sort over placement order that moves the first placed of
/// the largest ids last, so equal ids do not keep placement order
/// (docs/equal-id-order-survey-8d0c-w86-20261208.json). The server refuses
/// other item id orders.
fn wire_order(mut materials: Vec<(u16, u8)>) -> Vec<(u16, u8)> {
    for end in (1..materials.len()).rev() {
        let mut largest = end;
        for candidate in 0..end {
            if materials[candidate].0 > materials[largest].0 {
                largest = candidate;
            }
        }
        materials.swap(largest, end);
    }
    materials
}

/// The keys pressed this frame, their bindings and the claims that keep
/// them from the shared handlers.
#[derive(SystemParam)]
struct RouteKeys<'w, 's> {
    events: KeyEventStreams<'w, 's>,
    bindings: Option<Res<'w, Bindings>>,
    claims: ResMut<'w, WorldKeyClaims>,
}

/// What a synthesis request needs: the session channel, the clock and the
/// request lock.
#[derive(SystemParam)]
struct RequestSender<'w> {
    command: Option<Res<'w, CommandTx>>,
    time: Option<Res<'w, Time>>,
    requests: ResMut<'w, SynthesisRequests>,
}

/// Owns every key while the Synthesis window is open.
fn grid_keys(
    keys: RouteKeys,
    sender: RequestSender,
    mut mode: Option<ResMut<InputMode>>,
    mut feedback: MessageWriter<CommandFeedbackEmitted>,
    mut screen: Option<ResMut<SynthesisScreen>>,
    mut cues: LevelCues,
) {
    let RouteKeys {
        mut events,
        bindings,
        mut claims,
    } = keys;
    let RequestSender {
        command,
        time,
        mut requests,
    } = sender;
    let keys = pressed_keys(&mut events);
    let Some(screen) = screen.as_deref_mut() else {
        return;
    };
    let now = time.map_or(0.0, |time| time.elapsed_secs_f64());
    for key in keys {
        if !matches!(
            SynthesisPage::current(mode.as_deref()),
            Some((SynthesisPage::Grid, _))
        ) {
            break;
        }
        let Some(grid) = screen.grid.as_mut() else {
            break;
        };
        claims.claim(&key);
        let Some(nav) = nav_key(&key, bindings.as_deref()) else {
            continue;
        };
        let before = grid.clone();
        let mut refused = false;
        match press_grid(grid, &screen.rows, nav) {
            GridOutcome::Stay => {}
            GridOutcome::Close => {
                screen.grid = None;
                if let Some(InputMode::Menu(stack)) = mode.as_deref_mut() {
                    stack.pop();
                }
            }
            GridOutcome::Empty => {
                refused = true;
                feedback.write(CommandFeedbackEmitted(CommandFeedback::game_message(
                    MessageResource::Refusals,
                    ffxi_dat::xistring::refusal_text::NO_SYNTHESIS_MATERIALS as u16,
                )));
            }
            GridOutcome::Send { crystal, materials } => {
                if !refuse_waiting(&requests, &mut feedback)
                    && send(command.as_deref(), &mut requests, now, crystal, materials)
                {
                    screen.grid = None;
                    close_to_commands(mode.as_deref_mut());
                } else {
                    refused = true;
                }
            }
        }
        if let Some(bindings) = bindings.as_deref() {
            cues.report(synthesis_cues(
                &key,
                bindings,
                &before,
                screen.grid.as_ref(),
                &screen.rows,
                refused,
            ));
        }
    }
}

/// One key in the History window's Options box, for the recipe at `cursor` of the list.
fn press_history_options(screen: &mut SynthesisScreen, cursor: usize, row: usize, nav: NavKey) {
    match nav {
        NavKey::Up => {
            screen.history_options = Some((row + OPTION_ROWS.len() - 1) % OPTION_ROWS.len());
        }
        NavKey::Down => screen.history_options = Some((row + 1) % OPTION_ROWS.len()),
        NavKey::Left | NavKey::Right => {}
        NavKey::Cancel => screen.close_history_options(),
        NavKey::Confirm => {
            if let Some(recipe) = screen.history.get_mut(cursor) {
                recipe.favorite = row == OPTION_FAVORITE;
                screen.close_history_options();
            }
        }
    }
}

/// What Enter on the History window's OK did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HistoryOk {
    /// A part of the recipe is missing, so the button is dim.
    Dim,
    Refused,
    Sent,
}

/// Owns the window key in the History window, and every key while the cursor is on OK or Cancel
/// or in the Options box (docs/charts/ui-menus-window-key-panes.md#synthesis-history-options).
fn history_keys(
    keys: RouteKeys,
    sender: RequestSender,
    mut mode: Option<ResMut<InputMode>>,
    mut feedback: MessageWriter<CommandFeedbackEmitted>,
    mut screen: Option<ResMut<SynthesisScreen>>,
    mut cues: LevelCues,
) {
    let RouteKeys {
        mut events,
        bindings,
        mut claims,
    } = keys;
    let RequestSender {
        command,
        time,
        mut requests,
    } = sender;
    let keys = pressed_keys(&mut events);
    let (Some(screen), Some(bindings)) = (screen.as_deref_mut(), bindings.as_deref()) else {
        return;
    };
    let now = time.map_or(0.0, |time| time.elapsed_secs_f64());
    for key in keys {
        let Some((SynthesisPage::History, cursor)) = SynthesisPage::current(mode.as_deref()) else {
            break;
        };
        let before = (screen.history_focus, screen.history_options);
        let window_key = bindings.matches_logical(Action::SelectActiveWindow, &key);
        let on_list = before == (None, None);
        // The shared menu has the other keys of the list.
        if on_list && !window_key {
            continue;
        }
        claims.claim(&key);
        let nav = nav_key(&key, Some(bindings));
        let mut ok = None;
        match (before, nav) {
            ((None, None), _) => screen.open_history_options(),
            ((None, Some(_)), _) if window_key => screen.close_history_options(),
            ((None, Some(row)), Some(nav)) => press_history_options(screen, cursor, row, nav),
            ((Some(GridFocus::Ok), _), Some(NavKey::Down))
            | ((Some(_), _), Some(NavKey::Cancel)) => {
                screen.history_focus = Some(GridFocus::Cancel);
            }
            ((Some(GridFocus::Cancel), _), Some(NavKey::Up)) => {
                screen.history_focus = Some(GridFocus::Ok);
            }
            ((Some(GridFocus::Cancel), _), Some(NavKey::Confirm)) => screen.history_focus = None,
            ((Some(GridFocus::Ok), _), Some(NavKey::Confirm)) => {
                let supply = screen
                    .history
                    .get(cursor)
                    .map(|recipe| (recipe.crystal, plan(recipe, &screen.rows)))
                    .filter(|(_, supply)| supply.ready());
                ok = Some(match supply {
                    Some((item_no, supply)) => {
                        let sent = supply.crystal.is_some_and(|index| {
                            let crystal = BagRow {
                                index,
                                item_no,
                                quantity: 1,
                                locked: false,
                            };
                            !refuse_full_bag(screen, &mut feedback)
                                && !refuse_waiting(&requests, &mut feedback)
                                && send(
                                    command.as_deref(),
                                    &mut requests,
                                    now,
                                    crystal,
                                    supply.request_materials(),
                                )
                        });
                        if sent {
                            screen.history_focus = None;
                            close_to_commands(mode.as_deref_mut());
                            HistoryOk::Sent
                        } else {
                            HistoryOk::Refused
                        }
                    }
                    None => HistoryOk::Dim,
                });
            }
            _ => {}
        }
        cues.report(synthesis_history_cues(
            &key,
            bindings,
            before,
            (screen.history_focus, screen.history_options),
            !screen.history.is_empty(),
            ok,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render::hud::menu_navigation::MenuRowSelection;
    use kuluu_render::input_mode::MenuStack;
    use kuluu_render::MenuKind;
    use kuluu_snapshot::{ContainerView, InventoryItem, SynthesisResult};

    const WIND: u16 = 4098;
    const LOG: u16 = 688;
    const LUMBER: u16 = 705;

    fn item(index: u8, item_no: u16, locked: bool) -> InventoryItem {
        InventoryItem {
            container: 0,
            index,
            item_no,
            quantity: 1,
            locked,
            unselectable: false,
            lock_flg: 0,
            charges_remaining: None,
            next_use_vana_ts: None,
            use_delay_end_vana_ts: None,
            ready: None,
            bazaar_price: 0,
        }
    }

    fn scene() -> SceneState {
        let mut scene = SceneState::default();
        scene.snapshot.stage = Stage::InZone;
        scene.snapshot.self_char_id = Some(9);
        scene.snapshot.inventory_initial_load_complete = true;
        scene.snapshot.containers = vec![ContainerView {
            id: 0,
            capacity: 30,
            items: vec![
                item(1, 16534, true),
                item(7, WIND, false),
                item(8, LOG, false),
            ],
        }];
        scene
    }

    fn fixture() -> (App, tokio::sync::mpsc::Receiver<AgentCommand>) {
        let (tx, rx) = tokio::sync::mpsc::channel(32);
        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<AppPhase>();
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::InGame);
        app.insert_resource(scene())
            .insert_resource(ProviderMenuInputAvailable)
            .insert_resource(CommandTx(tx))
            .insert_resource(InputMode::World)
            .insert_resource(Bindings::default())
            .insert_resource(SynthesisPresentationReady)
            .init_resource::<SynthesisScreen>()
            .add_plugins(SynthesisPlugin);
        app.update();
        app.update();
        (app, rx)
    }

    fn open(app: &mut App, pages: &[SynthesisPage]) {
        let mut stack = MenuStack::root();
        for page in pages {
            stack.push(page.kind());
        }
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(stack);
    }

    fn a_full_bag() -> ContainerView {
        ContainerView {
            id: 0,
            capacity: 3,
            items: vec![
                item(1, 16534, true),
                item(7, WIND, false),
                item(8, LOG, false),
            ],
        }
    }

    #[test]
    fn a_full_bag_refuses_both_routes_to_the_grid() {
        let (mut app, _rx) = fixture();
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .containers = vec![a_full_bag()];
        app.update();

        choose_crystal(&mut app);
        assert_eq!(page_now(&app), Some(SynthesisPage::Crystals));
        assert!(app.world().resource::<SynthesisScreen>().grid.is_none());

        let mut stack = MenuStack::root();
        stack.push(MenuKind::Items);
        stack.push(MenuKind::ItemAction {
            container: 0,
            index: 7,
            item_no: WIND,
        });
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(stack);
        app.world_mut().resource_mut::<SynthesisOpenRequest>().0 = Some(7);
        app.update();
        assert!(app.world().resource::<SynthesisScreen>().grid.is_none());
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            panic!("menu open");
        };
        assert_eq!(stack.levels.len(), 3, "the item action menu stays open");
    }

    fn page_now(app: &App) -> Option<SynthesisPage> {
        SynthesisPage::current(Some(app.world().resource::<InputMode>())).map(|(page, _)| page)
    }

    fn press(app: &mut App, key: Key) {
        app.world_mut().write_message(KeyboardInput {
            key_code: KeyCode::KeyA,
            logical_key: key,
            state: bevy::input::ButtonState::Pressed,
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
        app.update();
    }

    fn choose_crystal(app: &mut App) {
        open(app, &[SynthesisPage::Root, SynthesisPage::Crystals]);
        app.update();
        let key = app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Synthesis, SynthesisPage::Crystals.id())
            .unwrap()
            .key;
        app.world_mut().write_message(ProviderMenuAction {
            selection: MenuRowSelection {
                projection: key,
                row: MenuRowId(7),
            },
            action: MenuActionId(7),
        });
        app.update();
    }

    #[test]
    fn use_on_a_crystal_opens_the_grid_that_closes_to_commands() {
        let (mut app, _rx) = fixture();
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Items);
        stack.push(MenuKind::ItemAction {
            container: 0,
            index: 7,
            item_no: WIND,
        });
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(stack);
        app.world_mut().resource_mut::<SynthesisOpenRequest>().0 = Some(7);
        app.update();
        assert_eq!(page_now(&app), Some(SynthesisPage::Grid));
        assert!(app.world().resource::<SynthesisScreen>().grid.is_some());
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            panic!("menu open");
        };
        assert_eq!(stack.levels.len(), 3, "Items stays under the grid");
    }

    fn feedback_count(app: &mut App) -> usize {
        let messages = app.world().resource::<Messages<CommandFeedbackEmitted>>();
        messages.iter_current_update_messages().count()
    }

    #[test]
    fn the_side_menu_and_crystal_list_carry_the_observed_rows() {
        let (app, _) = fixture();
        let providers = app.world().resource::<MenuProviders>();
        let root = providers
            .projection(MenuRoute::Synthesis, MenuPageId::ROOT)
            .expect("side menu");
        assert_eq!(root.title, "Synthesis");
        assert_eq!(
            root.rows
                .iter()
                .map(|row| (row.label.as_str(), row.help.as_str()))
                .collect::<Vec<_>>(),
            [
                ("Crystal Synthesis", "Expend crystals and synthesize items."),
                ("History", "View the list of previously synthesized items.")
            ]
        );
        let crystals = providers
            .projection(MenuRoute::Synthesis, SynthesisPage::Crystals.id())
            .expect("crystal list");
        assert_eq!(crystals.title, "Items");
        assert_eq!(crystals.presentation.counter, Some((1, 30)));
        assert_eq!(crystals.rows.len(), 1);
        assert_eq!(crystals.rows[0].help, "Select an item.");
    }

    #[test]
    fn cancel_sends_nothing_and_returns_to_the_crystal_list() {
        let (mut app, mut rx) = fixture();
        choose_crystal(&mut app);
        assert_eq!(page_now(&app), Some(SynthesisPage::Grid));
        press(&mut app, Key::Escape);
        assert_eq!(
            app.world()
                .resource::<SynthesisScreen>()
                .grid
                .as_ref()
                .map(|grid| grid.focus),
            Some(GridFocus::Cancel)
        );
        press(&mut app, Key::Escape);
        assert_eq!(
            page_now(&app),
            Some(SynthesisPage::Grid),
            "Escape keeps Cancel"
        );
        press(&mut app, Key::Enter);
        assert_eq!(page_now(&app), Some(SynthesisPage::Crystals));
        app.update();
        assert!(app.world().resource::<SynthesisScreen>().grid.is_none());
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn an_empty_grid_refuses_locally_and_keeps_the_window_on_ok() {
        let (mut app, mut rx) = fixture();
        choose_crystal(&mut app);
        for _ in 0..4 {
            press(&mut app, Key::ArrowRight);
        }
        app.world_mut().write_message(KeyboardInput {
            key_code: KeyCode::Enter,
            logical_key: Key::Enter,
            state: bevy::input::ButtonState::Pressed,
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
        app.update();
        assert_eq!(feedback_count(&mut app), 1);
        assert_eq!(page_now(&app), Some(SynthesisPage::Grid));
        assert_eq!(
            app.world()
                .resource::<SynthesisScreen>()
                .grid
                .as_ref()
                .map(|grid| grid.focus),
            Some(GridFocus::Ok)
        );
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn an_empty_ok_reports_a_confirm_and_then_a_refusal() {
        use kuluu_render::audio_state::MenuCue;
        let (mut app, _rx) = fixture();
        app.add_message::<MenuCue>();
        choose_crystal(&mut app);
        for _ in 0..4 {
            press(&mut app, Key::ArrowRight);
        }
        app.world_mut().resource_mut::<Messages<MenuCue>>().clear();
        press(&mut app, Key::Enter);
        let mut cues = app.world_mut().resource_mut::<Messages<MenuCue>>();
        assert_eq!(
            cues.drain().collect::<Vec<_>>(),
            [MenuCue::Confirm, MenuCue::Refuse]
        );
    }

    #[test]
    fn ok_sends_one_request_and_closes_to_commands() {
        let (mut app, mut rx) = fixture();
        choose_crystal(&mut app);
        // Slot 1, down the list past the dim sword and crystal to the log.
        press(&mut app, Key::Enter);
        press(&mut app, Key::ArrowDown);
        press(&mut app, Key::ArrowDown);
        press(&mut app, Key::Enter);
        for _ in 0..4 {
            press(&mut app, Key::ArrowRight);
        }
        press(&mut app, Key::Enter);
        assert_eq!(
            rx.try_recv().ok(),
            Some(AgentCommand::Synthesize {
                crystal: WIND,
                crystal_index: 7,
                materials: vec![(LOG, 8)],
            })
        );
        assert!(rx.try_recv().is_err(), "exactly one request");
        let mode = app.world().resource::<InputMode>();
        let InputMode::Menu(stack) = mode else {
            panic!("the menu closed");
        };
        assert_eq!(stack.levels.len(), 1);
        assert_eq!(stack.levels[0].kind, MenuKind::Root);
        app.update();
        assert!(app.world().resource::<SynthesisScreen>().grid.is_none());

        // The success adds the recipe to History; the inventory is untouched.
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .synthesis_result = Some(SynthesisResult {
            result: 0,
            grade: 0,
            count: 1,
            item_no: LUMBER,
            crystal: WIND,
            materials: [LOG, 0, 0, 0, 0, 0, 0, 0],
            receipt: 1,
        });
        app.update();
        let screen = app.world().resource::<SynthesisScreen>();
        assert_eq!(screen.history.len(), 1);
        assert_eq!(screen.history[0].product, LUMBER);
        assert_eq!(screen.rows.len(), 3);
        assert!(app
            .world()
            .resource::<SynthesisRequests>()
            .pending
            .is_none());
    }

    #[test]
    fn history_ok_sends_the_recipe_and_a_zone_change_clears_selections() {
        let (mut app, mut rx) = fixture();
        app.world_mut()
            .resource_mut::<SynthesisScreen>()
            .history
            .push(Recipe {
                product: LUMBER,
                crystal: WIND,
                materials: [LOG, 0, 0, 0, 0, 0, 0, 0],
                ..Default::default()
            });
        open(&mut app, &[SynthesisPage::Root, SynthesisPage::History]);
        app.update();
        let key = app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Synthesis, SynthesisPage::History.id())
            .unwrap()
            .key;
        app.world_mut().write_message(ProviderMenuAction {
            selection: MenuRowSelection {
                projection: key,
                row: MenuRowId(0),
            },
            action: MenuActionId(0),
        });
        app.update();
        assert_eq!(
            app.world().resource::<SynthesisScreen>().history_focus,
            Some(GridFocus::Ok)
        );
        press(&mut app, Key::Escape);
        assert_eq!(
            app.world().resource::<SynthesisScreen>().history_focus,
            Some(GridFocus::Cancel)
        );
        press(&mut app, Key::ArrowUp);
        press(&mut app, Key::Enter);
        assert_eq!(
            rx.try_recv().ok(),
            Some(AgentCommand::Synthesize {
                crystal: WIND,
                crystal_index: 7,
                materials: vec![(LOG, 8)],
            })
        );

        choose_crystal(&mut app);
        assert!(app.world().resource::<SynthesisScreen>().grid.is_some());
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .zone_generation += 1;
        app.update();
        assert!(app.world().resource::<SynthesisScreen>().grid.is_none());
        assert!(app
            .world()
            .resource::<SynthesisRequests>()
            .pending
            .is_none());
        assert_eq!(
            app.world().resource::<SynthesisScreen>().history.len(),
            1,
            "History survives a zone change"
        );
    }

    const MANGLED_MESS: u16 = 29695;
    const BRONZE_DAGGER: u16 = 16448;
    const BRONZE_INGOT: u16 = 649;
    const LIGHTNING: u16 = 4100;

    fn result(
        code: u8,
        item_no: u16,
        crystal: u16,
        material: u16,
        receipt: u64,
    ) -> SynthesisResult {
        SynthesisResult {
            result: code,
            grade: 0,
            count: 1,
            item_no,
            crystal,
            materials: [material, 0, 0, 0, 0, 0, 0, 0],
            receipt,
        }
    }

    #[test]
    fn a_failure_and_a_desynthesis_success_make_history_rows() {
        let broke = history_recipe(&result(RESULT_FAILED, MANGLED_MESS, WIND, LOG, 1), None);
        assert_eq!(
            broke,
            Some(Recipe {
                product: MANGLED_MESS,
                result: RESULT_FAILED,
                crystal: WIND,
                materials: [LOG, 0, 0, 0, 0, 0, 0, 0],
                ..Default::default()
            })
        );
        let split = history_recipe(
            &result(
                RESULT_DESYNTHESIS,
                BRONZE_INGOT,
                LIGHTNING,
                BRONZE_DAGGER,
                2,
            ),
            None,
        );
        assert_eq!(split.map(|recipe| recipe.product), Some(BRONZE_INGOT));
        // Refusals and an answer without a product add nothing.
        assert_eq!(history_recipe(&result(3, 0, 0, 0, 3), None), None);
        assert_eq!(history_recipe(&result(6, 0, 0, 0, 4), None), None);
        assert_eq!(
            history_recipe(&result(RESULT_FAILED, 0, WIND, LOG, 5), None),
            None
        );
        // An answer without the echoed recipe falls back to the sent one.
        let sent = Recipe {
            product: 0,
            crystal: WIND,
            materials: [LOG, 0, 0, 0, 0, 0, 0, 0],
            ..Default::default()
        };
        assert_eq!(
            history_recipe(&result(RESULT_FAILED, MANGLED_MESS, 0, 0, 6), Some(sent))
                .map(|recipe| (recipe.product, recipe.crystal)),
            Some((MANGLED_MESS, WIND))
        );
    }

    #[test]
    fn a_break_then_a_success_leave_one_row_that_changes_to_the_product() {
        let (mut app, _rx) = fixture();
        let latest = |app: &mut App, answer: SynthesisResult| {
            app.world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .synthesis_result = Some(answer);
            app.update();
            app.world().resource::<SynthesisScreen>().history.clone()
        };
        let history = latest(&mut app, result(RESULT_FAILED, MANGLED_MESS, WIND, LOG, 1));
        assert_eq!(
            history.iter().map(|r| r.product).collect::<Vec<_>>(),
            [MANGLED_MESS]
        );
        let history = latest(
            &mut app,
            result(
                RESULT_DESYNTHESIS,
                BRONZE_INGOT,
                LIGHTNING,
                BRONZE_DAGGER,
                2,
            ),
        );
        assert_eq!(
            history.iter().map(|r| r.product).collect::<Vec<_>>(),
            [BRONZE_INGOT, MANGLED_MESS],
            "newest first, one row for each recipe"
        );
        let history = latest(&mut app, result(RESULT_SUCCESS, LUMBER, WIND, LOG, 3));
        assert_eq!(
            history.iter().map(|r| r.product).collect::<Vec<_>>(),
            [LUMBER, BRONZE_INGOT],
            "the success replaces the failure of its recipe and moves to the top"
        );
    }

    #[test]
    fn the_count_control_takes_the_arrow_keys_and_enter_places_the_count() {
        let rows = vec![
            BagRow {
                index: 7,
                item_no: WIND,
                quantity: 1,
                locked: false,
            },
            BagRow {
                index: 9,
                item_no: 4309,
                quantity: 11,
                locked: false,
            },
        ];
        let mut grid = SynthesisGrid::open(rows[0]);
        press_grid(&mut grid, &rows, NavKey::Confirm);
        press_grid(&mut grid, &rows, NavKey::Down);
        press_grid(&mut grid, &rows, NavKey::Confirm);
        assert!(grid.quantity.is_some());
        for key in [NavKey::Up, NavKey::Up, NavKey::Up, NavKey::Down] {
            press_grid(&mut grid, &rows, key);
        }
        assert_eq!(grid.quantity.map(|c| c.value), Some(3));
        press_grid(&mut grid, &rows, NavKey::Left);
        assert_eq!(
            grid.quantity.map(|c| c.value),
            Some(8),
            "All takes the most that fits"
        );
        press_grid(&mut grid, &rows, NavKey::Right);
        assert_eq!(grid.quantity.map(|c| c.value), Some(1));
        press_grid(&mut grid, &rows, NavKey::Cancel);
        assert!(grid.quantity.is_none() && grid.picker.is_none());
        assert!(grid.materials().is_empty());
        press_grid(&mut grid, &rows, NavKey::Confirm);
        press_grid(&mut grid, &rows, NavKey::Down);
        press_grid(&mut grid, &rows, NavKey::Confirm);
        press_grid(&mut grid, &rows, NavKey::Up);
        press_grid(&mut grid, &rows, NavKey::Confirm);
        assert_eq!(grid.materials(), [(4309, 9), (4309, 9)]);
    }

    #[test]
    fn wire_order_sorts_materials_by_item_id_with_their_bag_slots() {
        let grid = vec![(859, 15), (635, 11), (4509, 17)];
        assert_eq!(wire_order(grid), [(635, 11), (859, 15), (4509, 17)]);
    }

    /// Recipe 41514 placements and the TableNo order the reference sent: the first
    /// from docs/synthesis-order-impl-syn-w25-20261205.json, the rest from
    /// docs/equal-id-order-survey-8d0c-w86-20261208.json.
    #[test]
    fn wire_order_of_equal_item_ids_matches_the_recorded_requests() {
        let item_no = |slot| match slot {
            31 => 851,
            42..=44 => 635,
            45..=47 => 859,
            48 => 2129,
            49 => 4509,
            _ => panic!("unrecorded bag slot {slot}"),
        };
        let samples: [(&[u8], &[u8]); 7] = [
            (
                &[46, 43, 47, 44, 48, 45, 42, 49],
                &[42, 43, 44, 47, 46, 45, 48, 49],
            ),
            (
                &[42, 43, 44, 45, 46, 47, 48, 49],
                &[42, 43, 44, 45, 46, 47, 48, 49],
            ),
            (
                &[31, 49, 48, 47, 46, 45, 44, 43],
                &[44, 43, 31, 47, 46, 45, 48, 49],
            ),
            (&[46, 43, 47, 44, 45, 42], &[42, 43, 44, 47, 45, 46]),
            (&[44, 47, 42, 45, 43, 46], &[44, 43, 42, 45, 47, 46]),
            (&[47, 42, 45, 44, 46, 43], &[43, 42, 44, 45, 46, 47]),
            (&[48, 45, 43, 42, 47, 44, 46], &[44, 42, 43, 45, 47, 46, 48]),
        ];
        for (grid, expected) in samples {
            let sent: Vec<u8> = wire_order(grid.iter().map(|&s| (item_no(s), s)).collect())
                .into_iter()
                .map(|(_, slot)| slot)
                .collect();
            assert_eq!(sent, expected, "grid {grid:?}");
        }
    }

    fn history_with(app: &mut App, recipes: Vec<Recipe>) {
        app.insert_resource(Bindings::default());
        app.world_mut().resource_mut::<SynthesisScreen>().history = recipes;
        open(app, &[SynthesisPage::Root, SynthesisPage::History]);
        app.update();
    }

    fn lumber() -> Recipe {
        Recipe {
            product: LUMBER,
            crystal: WIND,
            materials: [LOG, 0, 0, 0, 0, 0, 0, 0],
            ..Default::default()
        }
    }

    fn window_key(app: &App) -> Key {
        [
            Key::Character("+".into()),
            Key::Character("f".into()),
            Key::Tab,
        ]
        .into_iter()
        .find(|key| {
            app.world()
                .resource::<Bindings>()
                .matches_logical(Action::SelectActiveWindow, key)
        })
        .expect("the window key has a logical key")
    }

    #[test]
    fn the_window_key_reaches_the_options_box_that_marks_the_recipe() {
        let (mut app, _rx) = fixture();
        history_with(&mut app, vec![lumber()]);
        let key = window_key(&app);
        let screen = |app: &App| app.world().resource::<SynthesisScreen>().clone();

        press(&mut app, key.clone());
        assert_eq!(screen(&app).history_options, Some(0));
        press(&mut app, Key::Enter);
        assert_eq!(screen(&app).history_options, None);
        assert!(screen(&app).history[0].favorite);

        press(&mut app, key.clone());
        press(&mut app, Key::ArrowDown);
        press(&mut app, key.clone());
        assert_eq!(screen(&app).history_options, None);
        press(&mut app, key);
        assert_eq!(
            screen(&app).history_options,
            Some(1),
            "the box keeps its row"
        );
        press(&mut app, Key::ArrowDown);
        assert_eq!(screen(&app).history_options, Some(0), "down wraps");
        press(&mut app, Key::ArrowUp);
        assert_eq!(screen(&app).history_options, Some(1), "up wraps");
        press(&mut app, Key::Enter);
        assert!(!screen(&app).history[0].favorite);
        assert_eq!(page_now(&app), Some(SynthesisPage::History));
    }

    #[test]
    fn an_empty_history_keeps_the_keys_in_its_options_box() {
        let (mut app, _rx) = fixture();
        history_with(&mut app, Vec::new());
        let key = window_key(&app);
        press(&mut app, key);
        press(&mut app, Key::Enter);
        let options = |app: &App| app.world().resource::<SynthesisScreen>().history_options;
        assert_eq!(options(&app), Some(0));
        press(&mut app, Key::Escape);
        assert_eq!(options(&app), None);
        assert_eq!(page_now(&app), Some(SynthesisPage::History));
    }

    #[test]
    fn a_history_ok_while_a_request_waits_prints_the_line_about_a_repeat() {
        let (mut app, mut rx) = fixture();
        history_with(&mut app, vec![lumber()]);
        app.world_mut()
            .resource_mut::<SynthesisScreen>()
            .history_focus = Some(GridFocus::Ok);
        app.world_mut().resource_mut::<SynthesisRequests>().pending = Some((lumber(), 0.0));
        press(&mut app, Key::Enter);
        assert!(rx.try_recv().is_err());
        assert_eq!(page_now(&app), Some(SynthesisPage::History));
        let lines: Vec<CommandFeedbackEmitted> = app
            .world_mut()
            .resource_mut::<Messages<CommandFeedbackEmitted>>()
            .drain()
            .collect();
        assert_eq!(
            lines.iter().map(|line| &line.0).collect::<Vec<_>>(),
            [&CommandFeedback::game_message(
                MessageResource::Errors,
                error_message::REPEATED_TOO_SOON
            )]
        );
    }
}
