//! Routes Enter and the Yes | No answers of the Records of Eminence branch.
//!
//! Enter on an objective row opens its detail. An available objective asks
//! `Set objective?` with the cursor on Yes; a current one asks `Remove
//! objective?` with the cursor on No (docs/roe-observations.json steps 5 to
//! 7). A completable current objective asks `Receive rewards?` with the cursor
//! on Yes. A completed objective that cannot repeat opens the detail with no
//! question.
//!
//! The prompt is a menu level; the detail is not. Yes sends the request and
//! No sends nothing. No and a Set answer close only the prompt: the detail
//! stays drawn in the list's place, and the list cursor stays on the
//! objective. Yes to `Remove objective?` or `Receive rewards?` also closes the
//! detail, so the list shows with the row until the server's next log
//! (docs/roe-claim-remove-paired-implement-084c-w737-20261226.json). Escape on
//! the prompt closes only the prompt, and a second Escape closes the detail and
//! leaves the list open.
//! Yes to `Remove objective?` on an objective with progress sends nothing yet:
//! the prompt asks again that the progress will be reset, with the cursor on
//! No, and only its Yes removes. No and Escape on that second question close
//! the prompt as on the first; the reference was not observed there.
//! The Vana'Bout detail follows the same levels (`vanabout_removal`).
//!
//! Numpad minus turns a detail with a second description page, with the prompt
//! open or closed
//! (docs/ui-open-questions-reference-implement-084c-w443-20261225.json).

use bevy::input::keyboard::KeyboardInput;
use bevy::input::ButtonState;
use bevy::prelude::*;
use kuluu_render::hud::menu_navigation::{MenuPageId, MenuProviders, MenuRoute, MenuRowId};
use kuluu_render::hud::vanabout_detail::DetailQuestion;
use kuluu_render::keybinds::{Action, Bindings};
use kuluu_render::{InputMode, MenuKind, MenuStack, SceneState};
use kuluu_session::state::AgentCommand;

use super::model::{
    default_cursor, page_category, request, EminenceRequest, ObjectiveStatus, Offer, CURRENT_PAGE,
    DETAIL_PAGE, NO, YES,
};
use super::publish::EminencePages;
use crate::view_native::input::CommandTx;
use crate::view_native::text_input::provider_menu::ProviderMenuAction;
use crate::view_native::text_input::quests_menu::RoeObjectives;
use crate::view_native::text_input::{KeyEventStreams, WorldKeyClaims};

const PROMPT_LEVEL: MenuKind = MenuKind::Provided {
    route: MenuRoute::Quests,
    page: DETAIL_PAGE,
};

fn list_level(page: MenuPageId) -> MenuKind {
    MenuKind::Provided {
        route: MenuRoute::Quests,
        page,
    }
}

fn is_list_page(page: MenuPageId) -> bool {
    page == CURRENT_PAGE || page_category(page).is_some()
}

/// The objective whose detail is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Target {
    pub id: u16,
    pub list_page: MenuPageId,
    /// Stack depth and cursor of the list level the detail stands over.
    list_depth: usize,
    list_cursor: usize,
    /// The open prompt's question; `None` while the detail stands alone.
    pub prompt: Option<DetailQuestion>,
    /// The description shows the record's second page.
    pub second_page: bool,
}

#[derive(Resource, Default, Debug)]
pub struct OpenDetail {
    pub target: Option<Target>,
    /// The s2c 0x111 arrival count when the last request was sent. The
    /// branch takes no input until the next arrival or until the Quests
    /// window closes (docs/roe-data-sources-20261215.md, select rules).
    pub locked_at: Option<u32>,
}

impl OpenDetail {
    /// Releases the request lock once a newer 0x111 arrived or the window closed.
    fn release_lock(&mut self, arrivals: u32, window_open: bool) {
        if self.locked_at.is_some_and(|sent| sent != arrivals) || !window_open {
            self.locked_at = None;
        }
    }
}

fn quests_window_open(mode: &InputMode) -> bool {
    matches!(mode, InputMode::Menu(stack) if stack.levels.iter().any(|level| matches!(
        level.kind,
        MenuKind::Provided {
            route: MenuRoute::Quests,
            ..
        }
    )))
}

fn open_prompt(stack: &mut MenuStack, target: &mut Target, question: DetailQuestion) {
    stack.push(PROMPT_LEVEL);
    if let Some(level) = stack.current_mut() {
        level.cursor = default_cursor(question);
    }
    target.prompt = Some(question);
}

/// Enter on an objective row opens its detail or reopens its prompt. Yes
/// and No answer the prompt.
pub(super) fn apply_actions(
    mut actions: MessageReader<ProviderMenuAction>,
    providers: Res<MenuProviders>,
    scene: Option<Res<SceneState>>,
    objectives: Res<RoeObjectives>,
    mut mode: ResMut<InputMode>,
    mut open: ResMut<OpenDetail>,
    mut requests: MessageWriter<EminenceRequest>,
) {
    let arrivals = scene
        .as_deref()
        .map_or(0, |scene| scene.snapshot.roe_active_log_arrivals);
    open.release_lock(arrivals, quests_window_open(&mode));
    for action in actions.read() {
        let selection = action.selection;
        let page = selection.projection.page;
        if selection.projection.route != MenuRoute::Quests || providers.resolve(selection).is_err()
        {
            continue;
        }
        if open.locked_at.is_some() {
            continue;
        }
        let InputMode::Menu(stack) = &mut *mode else {
            continue;
        };
        let Some(level) = stack.current().map(|level| (level.kind, level.cursor)) else {
            continue;
        };
        if is_list_page(page) && level.0 == list_level(page) {
            let Ok(id) = u16::try_from(action.action.0) else {
                continue;
            };
            let (Some(objective), Some(scene)) = (objectives.0.get(id), scene.as_deref()) else {
                continue;
            };
            let offer = Offer::of(
                ObjectiveStatus::of(&scene.snapshot, objective),
                objective.required,
                page,
            );
            match open.target.as_mut() {
                Some(target) if target.id == id && target.list_page == page => {
                    if let (None, Some(question)) = (target.prompt, offer.question) {
                        open_prompt(stack, target, question);
                    }
                }
                Some(_) => {}
                None => {
                    let mut target = Target {
                        id,
                        list_page: page,
                        list_depth: stack.levels.len(),
                        list_cursor: level.1,
                        prompt: None,
                        second_page: false,
                    };
                    if let Some(question) = offer.question {
                        open_prompt(stack, &mut target, question);
                    }
                    open.target = Some(target);
                }
            }
            continue;
        }
        if page != DETAIL_PAGE || level.0 != PROMPT_LEVEL {
            continue;
        }
        let Some(target) = open.target.as_mut() else {
            continue;
        };
        let Some(question) = target.prompt else {
            continue;
        };
        let resets_progress = question == DetailQuestion::Remove
            && MenuRowId(action.action.0) == YES
            && objectives
                .0
                .get(target.id)
                .zip(scene.as_deref())
                .is_some_and(|(objective, scene)| {
                    matches!(
                        ObjectiveStatus::of(&scene.snapshot, objective),
                        ObjectiveStatus::Current { count, .. } if count > 0
                    )
                });
        if resets_progress {
            target.prompt = Some(DetailQuestion::Reset);
            if let Some(level) = stack.current_mut() {
                level.cursor = default_cursor(DetailQuestion::Reset);
            }
            continue;
        }
        let sent = match MenuRowId(action.action.0) {
            YES => match request(question, target.id) {
                Some(request) => {
                    requests.write(request);
                    true
                }
                None => false,
            },
            NO => false,
            _ => continue,
        };
        target.prompt = None;
        stack.pop();
        if sent {
            if matches!(
                question,
                DetailQuestion::Remove | DetailQuestion::Reset | DetailQuestion::Claim
            ) {
                open.target = None;
            }
            open.locked_at = Some(arrivals);
        }
    }
}

/// Numpad minus turns the open detail between its two description pages. The
/// key is claimed, so the menu does not read it. A detail with one page leaves
/// the key alone.
pub(super) fn turn_detail_page(
    mut events: KeyEventStreams,
    mode: Res<InputMode>,
    bindings: Res<Bindings>,
    objectives: Res<RoeObjectives>,
    mut open: ResMut<OpenDetail>,
    mut claims: ResMut<WorldKeyClaims>,
) {
    let pad: Vec<KeyboardInput> = events.pad.read().map(|event| event.0.clone()).collect();
    let presses: Vec<&KeyboardInput> = events
        .keyboard
        .read()
        .chain(pad.iter())
        .filter(|event| {
            event.state == ButtonState::Pressed
                && !event.repeat
                && event.key_code == KeyCode::NumpadSubtract
                && bindings.matches_keycode(Action::OpenMenu, event.key_code)
        })
        .collect();
    let Some(target) = open.target.as_mut() else {
        return;
    };
    let on_detail = matches!(&*mode, InputMode::Menu(stack)
    if stack.current().is_some_and(|level| {
        level.kind == PROMPT_LEVEL || level.kind == list_level(target.list_page)
    }));
    let two_pages = objectives
        .0
        .get(target.id)
        .is_some_and(|objective| !objective.next_page.is_empty());
    if !on_detail || !two_pages {
        return;
    }
    for event in presses {
        target.second_page = !target.second_page;
        claims.claim(&event.logical_key);
    }
}

fn command(request: EminenceRequest) -> AgentCommand {
    match request {
        EminenceRequest::Set(id) => AgentCommand::SetObjective { id },
        EminenceRequest::Remove(id) => AgentCommand::RemoveObjective { id },
        EminenceRequest::Claim(id) => AgentCommand::ClaimObjective { id },
    }
}

/// Sends c2s 0x10C, 0x10D or 0x10E for each confirmed request.
pub(super) fn send_requests(
    mut requests: MessageReader<EminenceRequest>,
    command_tx: Option<Res<CommandTx>>,
) {
    for request in requests.read() {
        if let Some(command_tx) = command_tx.as_deref() {
            let _ = command_tx.0.try_send(command(*request));
        }
    }
}

/// Keeps the detail in step with the menu stack. A closed prompt leaves the
/// detail over the list with its cursor held. A popped list level closes
/// the detail and puts the list back. Anything else closes the detail: the
/// objective left the list, the route cleared, or the menu closed.
pub(super) fn validate(
    providers: Res<MenuProviders>,
    pages: Res<EminencePages>,
    mut mode: ResMut<InputMode>,
    mut open: ResMut<OpenDetail>,
) {
    let Some(target) = open.target.as_mut() else {
        return;
    };
    let present = providers.root_ready(MenuRoute::Quests)
        && pages
            .page(target.list_page)
            .is_some_and(|page| page.objective(target.id).is_some());
    if let (true, InputMode::Menu(stack)) = (present, &mut *mode) {
        let list = list_level(target.list_page);
        let at_list = stack.levels.len() == target.list_depth
            && stack.current().is_some_and(|level| level.kind == list);
        let prompt_open = stack.levels.iter().any(|level| level.kind == PROMPT_LEVEL);
        if target.prompt.is_some() && prompt_open {
            return;
        }
        if at_list {
            target.prompt = None;
            if let Some(level) = stack.current_mut() {
                level.cursor = target.list_cursor;
            }
            return;
        }
        if target.prompt.is_none() && stack.levels.len() + 1 == target.list_depth {
            stack.push(list);
            if let Some(level) = stack.current_mut() {
                level.cursor = target.list_cursor;
            }
        }
    }
    if let InputMode::Menu(stack) = &mut *mode {
        stack.levels.retain(|level| level.kind != PROMPT_LEVEL);
    }
    open.target = None;
}
