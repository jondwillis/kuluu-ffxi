//! The Help Desk's support request window: the question page with its text row,
//! the GM answer page and what each sends
//! (docs/charts/packet-requests-not-sent.md#help-desk).
//!
//! The pages are published by `HelpDeskPagesPlugin`. This owner keeps their
//! state: the visited questions, the typed text and the waiting GM answer. All
//! of it lasts until the zone session ends; the server sends the answer again at
//! the next zone-in.

use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use ffxi_dat::support_desk::{SupportQuestion, SupportTree, ROOT_NODE};
use ffxi_proto::map::support_report;
use kuluu_render::hud::help_desk_list::{HelpDeskListPage, ListLayout};
use kuluu_render::hud::menu_navigation::{
    MenuActionId, MenuPageId, MenuProviders, MenuRoute, MenuRowAction,
};
use kuluu_render::input_mode::{InputMode, MenuKind};
use kuluu_render::snapshot::EventLog;
use kuluu_render::{Action, Bindings};
use kuluu_session::state::AgentCommand;
use kuluu_snapshot::ViewerEvent;

use super::help_desk_pages::{
    content, row, send, support_page, HelpDeskData, Page, SUPPORT_LIST, SUPPORT_NODE_PAGE_BASE,
};
use super::provider_menu::{NativeProviderMenuSet, ProviderMenuAction};
use super::{KeyEventStreams, WorldKeyClaims};
use crate::view_native::gamepad_input::PadKeyEvent;
use crate::view_native::input::{handle_input_system, CommandTx, MenuTextFocus};
use crate::view_native::AppPhase;

const INPUT_ACTION: u64 = 0x210;
const EXECUTE_ACTION: u64 = 0x211;
const DELETE_ANSWER_ACTION: u64 = 0x212;

/// The typed bytes that fit one report block after `GMCALL.INPUT:`. The
/// reference's limit was not read.
const INPUT_MAX: usize = 235;

const EVAL_CALL: &str = "GMREPORT.GMCALL";
const EVAL_NOTICE: &str = "GMREPORT.NOTICE";
const EVAL_RESCUE: &str = "EXEC.RESCUE";

/// What the front menu page is to the support request window.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum SupportFront {
    #[default]
    Outside,
    /// The Help Desk menu, under the window.
    Menu,
    Node(u32),
    Answer,
}

impl SupportFront {
    fn in_window(self) -> bool {
        matches!(self, Self::Node(_) | Self::Answer)
    }
}

#[derive(Resource, Default)]
pub struct HelpDeskSupport {
    answer: Option<String>,
    events_read: u64,
    front: SupportFront,
    /// The nodes from the root to the open page.
    path: Vec<u32>,
    draft: String,
    typing: bool,
}

impl HelpDeskSupport {
    fn front_of(&self, mode: Option<&InputMode>) -> SupportFront {
        let Some(InputMode::Menu(stack)) = mode else {
            return SupportFront::Outside;
        };
        let Some(MenuKind::Provided {
            route: MenuRoute::HelpDesk,
            page,
        }) = stack.current().map(|level| level.kind)
        else {
            return SupportFront::Outside;
        };
        match page {
            MenuPageId::ROOT => SupportFront::Menu,
            SUPPORT_LIST if self.answer.is_some() => SupportFront::Answer,
            SUPPORT_LIST => SupportFront::Node(ROOT_NODE),
            MenuPageId(id) if id >= SUPPORT_NODE_PAGE_BASE => {
                u32::try_from(id - SUPPORT_NODE_PAGE_BASE)
                    .map_or(SupportFront::Outside, SupportFront::Node)
            }
            _ => SupportFront::Outside,
        }
    }

    fn visit(&mut self, node: u32) {
        if let Some(at) = self.path.iter().position(|&seen| seen == node) {
            self.path.truncate(at);
        }
        self.path.push(node);
    }

    fn leave_page(&mut self) {
        self.draft.clear();
        self.typing = false;
    }

    /// Drops what belongs to the zone session.
    fn clear(&mut self) {
        *self = Self {
            events_read: self.events_read,
            ..Default::default()
        };
    }
}

/// The report type of Execute on `question`, or `None` when it has no call.
fn call_type(question: &SupportQuestion) -> Option<u8> {
    let has = |key| question.evals.iter().any(|eval| eval == key);
    if has(EVAL_CALL) {
        Some(support_report::CALL)
    } else {
        has(EVAL_NOTICE).then_some(support_report::NOTICE)
    }
}

/// Whether Return on the page of `node` reports the visit: a page without child
/// questions, or a question without a call.
fn return_reports(tree: &SupportTree, node: u32) -> bool {
    tree.node(node).is_some_and(|node| node.slots.is_empty())
        || tree
            .question(node)
            .is_some_and(|question| call_type(question).is_none())
}

/// The question pages: a text row, Execute, Go back and Return. The cursor
/// starts on the text row.
pub(super) fn question_pages(data: &HelpDeskData, support: Option<&HelpDeskSupport>) -> Vec<Page> {
    let (Some(tree), Some(execute), Some(go_back), Some(return_)) =
        (&data.support, &data.execute, &data.go_back, &data.return_)
    else {
        return Vec::new();
    };
    tree.questions()
        .map(|question| {
            let front = support.filter(|support| support.front == SupportFront::Node(question.id));
            let text = match front {
                Some(support) if support.typing => format!("{}_", support.draft),
                Some(support) if !support.draft.is_empty() => support.draft.clone(),
                _ => question.prompt.clone(),
            };
            let rows = vec![
                row(0, &text, MenuRowAction::Domain(MenuActionId(INPUT_ACTION))),
                row(
                    1,
                    execute,
                    MenuRowAction::Domain(MenuActionId(EXECUTE_ACTION)),
                ),
                row(2, go_back, MenuRowAction::ClosePage),
                row(3, return_, MenuRowAction::ReturnToRoot),
            ];
            Page {
                id: support_page(question.id),
                content: content(rows),
                drawing: HelpDeskListPage {
                    layout: ListLayout::Wrapped,
                    header: None,
                    intro: Some(question.header.clone()),
                    notice: None,
                    bullets: vec![false; 4],
                },
            }
        })
        .collect()
}

/// The page the support window opens on while a GM answer waits. It takes the
/// support list's place.
pub(super) fn answer_page(data: &HelpDeskData, support: Option<&HelpDeskSupport>) -> Option<Page> {
    let message = support?.answer.as_ref()?;
    let delete = data.delete_message.as_ref()?;
    let return_ = data.return_.as_ref()?;
    Some(Page {
        id: SUPPORT_LIST,
        content: content(vec![
            row(
                0,
                delete,
                MenuRowAction::Domain(MenuActionId(DELETE_ANSWER_ACTION)),
            ),
            row(1, return_, MenuRowAction::ReturnToRoot),
        ]),
        drawing: HelpDeskListPage {
            layout: ListLayout::Wrapped,
            header: None,
            intro: Some(message.clone()),
            notice: None,
            bullets: vec![false; 2],
        },
    })
}

/// Keeps the waiting GM answer from the server's events.
fn read_gm_answer(events: Option<Res<EventLog>>, mut support: ResMut<HelpDeskSupport>) {
    let Some(events) = events else {
        return;
    };
    let first = events
        .pushed_total
        .saturating_sub(events.recent.len() as u64);
    let start = support.events_read.max(first);
    if start >= events.pushed_total {
        return;
    }
    for event in events.recent.iter().skip((start - first) as usize) {
        match event {
            ViewerEvent::GmAnswer { text } => support.answer = Some(text.clone()),
            ViewerEvent::ZoneChanged { .. } | ViewerEvent::Disconnected { .. } => support.clear(),
            _ => {}
        }
    }
    support.events_read = events.pushed_total;
}

/// Follows the front page: reports the window's opening and a Return from a page
/// that ends a path, and keeps the visited nodes.
fn track_support_window(
    mode: Option<Res<InputMode>>,
    data: Option<Res<HelpDeskData>>,
    cmd_tx: Option<Res<CommandTx>>,
    mut support: ResMut<HelpDeskSupport>,
) {
    let now = support.front_of(mode.as_deref());
    let before = support.front;
    if now == before {
        return;
    }
    support.front = now;
    support.leave_page();
    if now.in_window() && !before.in_window() {
        send(cmd_tx.as_deref(), AgentCommand::ReportSupportOpened);
        support.path.clear();
    }
    if let SupportFront::Node(node) = now {
        support.visit(node);
    }
    if let (SupportFront::Node(node), SupportFront::Menu) = (before, now) {
        let tree = data.as_ref().and_then(|data| data.support.as_ref());
        if let Some(tree) = tree.filter(|tree| return_reports(tree, node)) {
            send(
                cmd_tx.as_deref(),
                AgentCommand::ReportSupport {
                    report_type: support_report::VISIT,
                    data_set: tree.data_set(),
                    visited: support.path.clone(),
                    page_keys: Vec::new(),
                    input: String::new(),
                },
            );
        }
    }
}

/// Returns to the Help Desk menu, as the window closes.
fn close_window(mode: &mut InputMode) {
    let InputMode::Menu(stack) = mode else {
        return;
    };
    while stack.current().is_some_and(|level| {
        matches!(level.kind, MenuKind::Provided { route: MenuRoute::HelpDesk, page }
            if page != MenuPageId::ROOT)
    }) {
        if !stack.pop() {
            *mode = InputMode::World;
            return;
        }
    }
}

/// Enter on the text row, Execute or the answer's delete row.
fn apply_support_actions(
    mut actions: MessageReader<ProviderMenuAction>,
    mut mode: ResMut<InputMode>,
    data: Res<HelpDeskData>,
    providers: Res<MenuProviders>,
    cmd_tx: Option<Res<CommandTx>>,
    mut support: ResMut<HelpDeskSupport>,
) {
    for action in actions.read() {
        let selection = action.selection;
        if selection.projection.route != MenuRoute::HelpDesk
            || !providers
                .resolve(selection)
                .is_ok_and(|row| row.action == MenuRowAction::Domain(action.action))
        {
            continue;
        }
        let front = support.front_of(Some(&*mode));
        let Some(tree) = data.support.as_ref() else {
            continue;
        };
        match (action.action.0, front) {
            (INPUT_ACTION, SupportFront::Node(_)) => support.typing = true,
            (EXECUTE_ACTION, SupportFront::Node(node)) => {
                let Some(question) = tree.question(node) else {
                    continue;
                };
                let Some(report_type) = call_type(question) else {
                    continue;
                };
                // `Input:REQUIRE`: what the reference shows for empty text is unobserved.
                if !question.prompt.is_empty() && support.draft.trim().is_empty() {
                    continue;
                }
                send(
                    cmd_tx.as_deref(),
                    AgentCommand::ReportSupport {
                        report_type,
                        data_set: tree.data_set(),
                        visited: support.path.clone(),
                        page_keys: question.evals.clone(),
                        input: support.draft.clone(),
                    },
                );
                if question.evals.iter().any(|eval| eval == EVAL_RESCUE) {
                    send(cmd_tx.as_deref(), AgentCommand::RequestRescue);
                }
                support.leave_page();
                close_window(&mut mode);
            }
            (DELETE_ANSWER_ACTION, SupportFront::Answer) => {
                send(cmd_tx.as_deref(), AgentCommand::DeleteGmAnswer);
                send(
                    cmd_tx.as_deref(),
                    AgentCommand::ReportSupport {
                        report_type: support_report::VISIT,
                        data_set: tree.data_set(),
                        visited: Vec::new(),
                        page_keys: Vec::new(),
                        input: String::new(),
                    },
                );
                support.answer = None;
                close_window(&mut mode);
            }
            _ => {}
        }
    }
}

/// The text row's keys while it takes text. Enter or Cancel ends the entry.
fn support_text_input(
    mut events: KeyEventStreams,
    bindings: Option<Res<Bindings>>,
    mut claims: ResMut<WorldKeyClaims>,
    mut support: ResMut<HelpDeskSupport>,
) {
    let pad: Vec<_> = events.pad.read().map(|event| event.0.clone()).collect();
    for event in events.keyboard.read().chain(pad.iter()) {
        if !support.typing || !event.state.is_pressed() {
            continue;
        }
        let key = &event.logical_key;
        claims.claim(key);
        match key {
            Key::Character(text) => {
                for letter in text.chars().filter(|c| c.is_ascii_graphic()) {
                    if support.draft.len() < INPUT_MAX {
                        support.draft.push(letter);
                    }
                }
            }
            Key::Space if support.draft.len() < INPUT_MAX => support.draft.push(' '),
            Key::Backspace => {
                support.draft.pop();
            }
            Key::Enter | Key::Escape => support.typing = false,
            _ => {
                if bindings.as_deref().is_some_and(|bindings| {
                    bindings.matches_logical(Action::NavConfirm, key)
                        || bindings.matches_logical(Action::NavCancel, key)
                }) {
                    support.typing = false;
                }
            }
        }
    }
}

/// Keeps keyboard movement off while the text row takes letters. It runs after
/// the other text fields wrote their state, and releases only its own hold.
fn hold_support_focus(
    support: Res<HelpDeskSupport>,
    mut focus: ResMut<MenuTextFocus>,
    mut held: Local<bool>,
) {
    if support.typing {
        focus.0 = true;
    } else if *held {
        focus.0 = false;
    }
    *held = support.typing;
}

fn reset(mut support: ResMut<HelpDeskSupport>) {
    support.clear();
}

/// Owns the support window's state and requests. The pages themselves come from
/// `HelpDeskPagesPlugin`.
pub struct HelpDeskSupportPlugin;

impl Plugin for HelpDeskSupportPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HelpDeskSupport>()
            .init_resource::<MenuTextFocus>()
            .init_resource::<WorldKeyClaims>()
            .add_message::<KeyboardInput>()
            .add_message::<PadKeyEvent>()
            .add_message::<ProviderMenuAction>()
            .add_systems(
                Update,
                (
                    read_gm_answer
                        .before(kuluu_render::hud::menu_navigation::MenuNavigationSet::Providers),
                    support_text_input
                        .after(handle_input_system)
                        .before(super::text_input_system)
                        .before(super::mouse_nav_dispatch_system),
                    (track_support_window, apply_support_actions)
                        .chain()
                        .in_set(NativeProviderMenuSet::Effects),
                )
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(
                PostUpdate,
                hold_support_focus.run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(OnExit(AppPhase::InGame), reset);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::input::keyboard::KeyCode;
    use bevy::input::ButtonState;
    use kuluu_render::hud::menu_navigation::{MenuProviderId, MenuRowId, MenuRowSelection};
    use kuluu_render::input_mode::MenuStack;
    use tokio::sync::mpsc;

    /// Node 0 leads to the answer page 9 and the rescue question 4.
    const TREE: &str = "DEF DATASET 77\n  DEF SELECTNODE 0\n    SLOT 1 \"j\" \"Read.\"\n    SLOT 2 \"j\" \"Stuck.\"\n  END NODE\n  DEF SELECTNODE 9\n  END NODE\n  DEF QUESTIONNODE 4\n    HEADER \"j\" \"A GM will be called.\"\n    EVAL \"GMREPORT.GMCALL\"\n    EVAL \"EXEC.RESCUE\"\n    SLOT 1 \"Input:REQUIRE\" \"GMCALL.INPUT\" \"j\" \"Describe it.\"\n  END NODE\n  DEF LINK 1\n    UP 1 0 9\n    UP 2 0 4\n  END LINK\nEND DATASET\n";

    const OWNER: MenuProviderId = MenuProviderId("test-help-desk");

    fn data() -> HelpDeskData {
        HelpDeskData {
            support: SupportTree::parse(TREE.as_bytes()),
            go_back: Some("Go back.".into()),
            return_: Some("Return.".into()),
            execute: Some("Execute.".into()),
            delete_message: Some("Delete this message.".into()),
            ..Default::default()
        }
    }

    fn menu(page: MenuPageId) -> InputMode {
        let mut stack = MenuStack::direct(MenuKind::Provided {
            route: MenuRoute::HelpDesk,
            page: MenuPageId::ROOT,
        });
        if page != MenuPageId::ROOT {
            stack.push(MenuKind::Provided {
                route: MenuRoute::HelpDesk,
                page,
            });
        }
        InputMode::Menu(stack)
    }

    fn app() -> (App, mpsc::Receiver<AgentCommand>) {
        let (tx, rx) = mpsc::channel(16);
        let mut app = App::new();
        app.insert_resource(data())
            .insert_resource(menu(MenuPageId::ROOT))
            .insert_resource(CommandTx(tx))
            .init_resource::<HelpDeskSupport>()
            .init_resource::<MenuProviders>()
            .add_message::<ProviderMenuAction>()
            .add_systems(
                Update,
                (track_support_window, apply_support_actions).chain(),
            );
        app.world_mut()
            .resource_mut::<MenuProviders>()
            .register(MenuRoute::HelpDesk, OWNER)
            .unwrap();
        (app, rx)
    }

    fn go(app: &mut App, page: MenuPageId) {
        app.insert_resource(menu(page));
        app.update();
    }

    fn sent(rx: &mut mpsc::Receiver<AgentCommand>) -> Vec<AgentCommand> {
        std::iter::from_fn(|| rx.try_recv().ok()).collect()
    }

    fn press(app: &mut App, page: Page, row: u64) {
        let id = page.id;
        let action = match page.content.rows[row as usize].action {
            MenuRowAction::Domain(action) => action,
            other => panic!("row {row} is {other:?}"),
        };
        let mut providers = app.world_mut().resource_mut::<MenuProviders>();
        providers
            .publish_presented(MenuRoute::HelpDesk, OWNER, id, page.content)
            .unwrap();
        let selection = MenuRowSelection {
            projection: providers.projection(MenuRoute::HelpDesk, id).unwrap().key,
            row: MenuRowId(row),
        };
        app.world_mut()
            .resource_mut::<Messages<ProviderMenuAction>>()
            .write(ProviderMenuAction { selection, action });
        app.update();
    }

    fn visit_report(visited: Vec<u32>) -> AgentCommand {
        AgentCommand::ReportSupport {
            report_type: support_report::VISIT,
            data_set: 77,
            visited,
            page_keys: Vec::new(),
            input: String::new(),
        }
    }

    #[test]
    fn the_window_reports_one_opening_and_a_return_from_an_answer_page() {
        let (mut app, mut rx) = app();
        app.update();
        go(&mut app, SUPPORT_LIST);
        assert_eq!(sent(&mut rx), [AgentCommand::ReportSupportOpened]);
        go(&mut app, support_page(9));
        go(&mut app, SUPPORT_LIST);
        go(&mut app, support_page(9));
        assert!(sent(&mut rx).is_empty());
        go(&mut app, MenuPageId::ROOT);
        assert_eq!(sent(&mut rx), [visit_report(vec![0, 9])]);
        go(&mut app, SUPPORT_LIST);
        go(&mut app, MenuPageId::ROOT);
        assert_eq!(sent(&mut rx), [AgentCommand::ReportSupportOpened]);
    }

    #[test]
    fn execute_calls_with_the_typed_text_then_asks_for_the_rescue() {
        let (mut app, mut rx) = app();
        go(&mut app, SUPPORT_LIST);
        go(&mut app, support_page(4));
        sent(&mut rx);
        let page = |app: &App| {
            question_pages(&data(), Some(app.world().resource::<HelpDeskSupport>())).remove(0)
        };
        let empty = page(&app);
        assert_eq!(empty.content.rows[0].label, "Describe it.");
        press(&mut app, empty, 1);
        assert!(sent(&mut rx).is_empty(), "the text is required");
        app.world_mut().resource_mut::<HelpDeskSupport>().draft = "plain test words".into();
        let filled = page(&app);
        assert_eq!(filled.content.rows[0].label, "plain test words");
        press(&mut app, filled, 1);
        assert_eq!(
            sent(&mut rx),
            [
                AgentCommand::ReportSupport {
                    report_type: support_report::CALL,
                    data_set: 77,
                    visited: vec![0, 4],
                    page_keys: vec![EVAL_CALL.into(), EVAL_RESCUE.into()],
                    input: "plain test words".into(),
                },
                AgentCommand::RequestRescue,
            ]
        );
        app.update();
        assert!(sent(&mut rx).is_empty(), "no visit report after a call");
    }

    #[test]
    fn a_waiting_answer_takes_the_list_and_deletes_from_its_first_row() {
        let (mut app, mut rx) = app();
        app.world_mut().resource_mut::<HelpDeskSupport>().answer = Some("Plain words.".into());
        go(&mut app, SUPPORT_LIST);
        assert_eq!(sent(&mut rx), [AgentCommand::ReportSupportOpened]);
        let page = answer_page(&data(), Some(app.world().resource::<HelpDeskSupport>())).unwrap();
        assert_eq!(page.drawing.intro.as_deref(), Some("Plain words."));
        press(&mut app, page, 0);
        assert_eq!(
            sent(&mut rx),
            [AgentCommand::DeleteGmAnswer, visit_report(Vec::new())]
        );
        assert_eq!(app.world().resource::<HelpDeskSupport>().answer, None);
    }

    #[test]
    fn the_text_row_takes_letters_until_enter_and_holds_focus() {
        let mut app = App::new();
        app.init_resource::<HelpDeskSupport>()
            .init_resource::<WorldKeyClaims>()
            .init_resource::<MenuTextFocus>()
            .add_message::<KeyboardInput>()
            .add_message::<PadKeyEvent>()
            .add_systems(Update, (support_text_input, hold_support_focus).chain());
        app.world_mut().resource_mut::<HelpDeskSupport>().typing = true;
        let window = app.world_mut().spawn_empty().id();
        let key = |app: &mut App, logical_key: Key| {
            app.world_mut()
                .resource_mut::<Messages<KeyboardInput>>()
                .write(KeyboardInput {
                    key_code: KeyCode::KeyA,
                    logical_key,
                    state: ButtonState::Pressed,
                    text: None,
                    repeat: false,
                    window,
                });
            app.update();
        };
        for letter in [
            Key::Character("o".into()),
            Key::Space,
            Key::Character("k".into()),
            Key::Character("x".into()),
            Key::Backspace,
        ] {
            key(&mut app, letter);
        }
        assert_eq!(app.world().resource::<HelpDeskSupport>().draft, "o k");
        assert!(app.world().resource::<MenuTextFocus>().0);
        key(&mut app, Key::Enter);
        key(&mut app, Key::Character("z".into()));
        assert_eq!(app.world().resource::<HelpDeskSupport>().draft, "o k");
        assert!(!app.world().resource::<MenuTextFocus>().0);
    }
}
