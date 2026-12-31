//! The Help Desk's Adventuring Primer browser, support request list and
//! Config menu.
//!
//! Every text comes from the installed client's data: the primer topics and
//! entries (`ffxi_dat::primer`), the support request tree
//! (`ffxi_dat::support_desk`) and the notice table's `Go back.`, `Return.`,
//! Config rows and mentor notices. Without that data the root rows stay
//! inert, as before. The pages are the observed ones: the six topics, a
//! topic's entries, the four support requests, the first question and the
//! Config menu. Enter on an entry with pages opens its illustrated page in the viewer
//! (`kuluu_render::hud::help_desk_page::PrimerPageView`); the pages are the install's `cg_e` page
//! images (see `ffxi_dat::primer`). While a page is open the held movement keys or left pad stick pan it,
//! PageUp, PageDown or the right pad stick zoom it, and the movement owner holds the character
//! (docs/adventurer-search-mount-orb-paired-observations-survey-b64a-w72-20261227.json). A support row with no child node stays read-only, because its
//! reference result was not observed. Cancel in the support tree moves the cursor to Return, and
//! Return leaves the tree in one step (docs/help-desk-paired-observations-20261201.json).
//!
//! The mentor rows follow the config word the page showed when it opened: they
//! stay as they were until the menu is entered again
//! (docs/help-desk-mentor-primer-observations-20261221.json). The Cancel row
//! follows the live word, so it greys on the open page when the server's answer
//! arrives
//! (docs/adventurer-search-mount-orb-paired-observations-survey-b64a-w72-20261227.json).
//! Enable and
//! Disable send c2s 0x0DC for the mentor flag; Cancel asks its question in the
//! shared Yes | No window and sends 0x0DC only on Yes. Mentor Search pushes
//! the shared Search window and sends a World player search.

use bevy::prelude::*;
use ffxi_dat::menu_text::NOTICE_MESSAGE_FILE_ID;
use ffxi_dat::primer::PrimerTables;
use ffxi_dat::support_desk::{SupportTree, ROOT_NODE};
use ffxi_dat::MenuTextTable;
use kuluu_render::hud::help_desk_list::{HelpDeskListPage, HelpDeskListPages, ListLayout};
use kuluu_render::hud::help_desk_page::PrimerPageView;
use kuluu_render::hud::menu_navigation::{
    MenuActionId, MenuNavigationSet, MenuPageContent, MenuPageId, MenuPresentation, MenuProviderId,
    MenuProviderRow, MenuProviders, MenuRoute, MenuRowAction, MenuRowId, MenuSurface,
    MenuVerticalPolicy,
};
use kuluu_render::hud::yes_no_prompt::YesNoPrompt;
use kuluu_render::input_mode::{InputMode, MenuKind};
use kuluu_render::{Action, Bindings, SceneState};
use kuluu_session::state::{AgentCommand, ConfigFlag, FlagChange};
use kuluu_snapshot::PlayerSearchScope;

use super::confirm_box::ConfirmShape;
use super::player_search::{PlayerSearchSubmit, SearchFilter, SearchOrigin};
use super::provider_menu::{NativeProviderMenuSet, ProviderMenuAction};

use crate::view_native::gamepad_input::PadStickIntent;
use crate::view_native::input::CommandTx;
use crate::view_native::slash_commands::{SlashCommandRegistry, PRIMER_COMMANDS};
use crate::view_native::{AppPhase, DatRootRes};

const OWNER: MenuProviderId = MenuProviderId("native-help-desk");

/// How fast a held key or stick pans a primer page, in surface widths a second:
/// about 460 pixels a second at 1280 wide
/// (docs/stage45-reference-readings-implement-d433-w272-20261227.json).
const PRIMER_PAN_SPEED: f32 = 460.0 / 1280.0;
/// How fast the page's side grows or shrinks, in surface widths a second.
const PRIMER_ZOOM_SPEED: f32 = 1.0;
/// The stick deflection that counts as held. The reference ignores 0.3 and
/// moves at full deflection; nothing between was read.
const PRIMER_STICK_HELD: f32 = 0.5;

/// Notice table entries `Go back.` and `Return.` (ROM/165/72.DAT, game
/// 30261102_0).
const NOTICE_GO_BACK: u16 = 121;
const NOTICE_RETURN: u16 = 122;

/// Notice table entries of the Config title, its rows, the mentor terms and
/// the Cancel New Adventurer question (ROM/165/72.DAT, game 30261102_0).
const NOTICE_CONFIG_TITLE: u16 = 198;
const NOTICE_ENABLE_MENTOR: u16 = 204;
const NOTICE_DISABLE_MENTOR: u16 = 205;
const NOTICE_CANCEL_NEW_ADVENTURER: u16 = 206;
const NOTICE_MENTOR_TERMS: u16 = 209;
const NOTICE_CANCEL_QUESTION: u16 = 212;

/// Config word bits of the mentor and New Adventurer settings.
const MENTOR_UNLOCKED: u32 = 0x0100_0000;
const MENTOR_ACTIVE: u32 = 0x0200_0000;
const NEW_ADVENTURER_CANCELED: u32 = 0x0400_0000;

/// The page of the six topics.
pub const PRIMER_TOPICS: MenuPageId = MenuPageId(1);
/// The page of the support requests.
pub const SUPPORT_LIST: MenuPageId = MenuPageId(2);
/// The Config menu page.
pub const CONFIG_PAGE: MenuPageId = MenuPageId(3);

/// The root row action that opens Mentor Search.
pub const MENTOR_SEARCH_ACTION: u64 = 0x200;
const CONFIG_ENABLE_ACTION: u64 = 0x201;
const CONFIG_DISABLE_ACTION: u64 = 0x202;
const CONFIG_CANCEL_ACTION: u64 = 0x203;

const TOPIC_PAGE_BASE: u64 = 0x100;
const SUPPORT_NODE_PAGE_BASE: u64 = 0x1000;

/// The page of the topic at `index`, in the topic table's order.
pub fn topic_page(index: usize) -> MenuPageId {
    MenuPageId(TOPIC_PAGE_BASE + index as u64)
}

/// The topic index of a topic's entries page, or `None` for another page.
pub fn topic_index(page: MenuPageId) -> Option<usize> {
    (TOPIC_PAGE_BASE..SUPPORT_NODE_PAGE_BASE)
        .contains(&page.0)
        .then(|| (page.0 - TOPIC_PAGE_BASE) as usize)
}

fn support_page(node: u32) -> MenuPageId {
    MenuPageId(SUPPORT_NODE_PAGE_BASE + u64::from(node))
}

/// The data the pages draw from, read again when the install changes.
#[derive(Resource, Default)]
pub struct HelpDeskData {
    pub primer: Option<PrimerTables>,
    pub support: Option<SupportTree>,
    go_back: Option<String>,
    return_: Option<String>,
    config_title: Option<String>,
    enable_label: Option<String>,
    disable_label: Option<String>,
    cancel_label: Option<String>,
    mentor_notice: Option<String>,
    cancel_question: Option<String>,
}

impl HelpDeskData {
    /// The support list needs the tree and both command row labels.
    pub fn has_support_list(&self) -> bool {
        self.support.is_some() && self.go_back.is_some() && self.return_.is_some()
    }

    /// The Config menu needs its title, three row labels, notice and question.
    pub fn has_config(&self) -> bool {
        self.config_title.is_some()
            && self.enable_label.is_some()
            && self.disable_label.is_some()
            && self.cancel_label.is_some()
            && self.mentor_notice.is_some()
            && self.cancel_question.is_some()
    }

    fn load(root: &ffxi_dat::DatRoot) -> Self {
        let notices = MenuTextTable::open_from_root(root, NOTICE_MESSAGE_FILE_ID);
        let text = |index| {
            notices
                .get(index)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        };
        Self {
            primer: PrimerTables::open(root),
            support: SupportTree::open(root),
            go_back: text(NOTICE_GO_BACK),
            return_: text(NOTICE_RETURN),
            config_title: text(NOTICE_CONFIG_TITLE),
            enable_label: text(NOTICE_ENABLE_MENTOR),
            disable_label: text(NOTICE_DISABLE_MENTOR),
            cancel_label: text(NOTICE_CANCEL_NEW_ADVENTURER),
            mentor_notice: text(NOTICE_MENTOR_TERMS),
            cancel_question: text(NOTICE_CANCEL_QUESTION),
        }
    }
}

/// The Config menu's view of the config word and its Cancel question cursor
/// (0 Yes, 1 No). The word is read when the page opens; only its New
/// Adventurer bit follows the server afterwards. The shared Yes | No window
/// draws the open question.
#[derive(Resource, Default)]
pub struct HelpDeskConfig {
    word: Option<u32>,
    on_page: bool,
    prompt: Option<usize>,
    cancel_requested: bool,
}

impl HelpDeskConfig {
    /// The Cancel question's cursor while the Yes | No window is open.
    pub fn prompt_cursor(&self) -> Option<usize> {
        self.prompt
    }

    /// Left or Right: the side-by-side `comyn` box wraps either way.
    pub fn prompt_sideways(&mut self) {
        self.prompt = self
            .prompt
            .map(|row| ConfirmShape::SideBySide.step(row, false, true));
    }

    /// Enter on Yes requests the cancel; Enter on No closes the question.
    pub fn confirm_prompt(&mut self) {
        if let Some(cursor) = self.prompt.take() {
            if cursor == 0 {
                self.cancel_requested = true;
            }
        }
    }

    pub fn close_prompt(&mut self) {
        self.prompt = None;
    }
}

/// Owns the pages below the Help Desk entry page. Without it the Adventuring
/// Primer and Help Desk rows stay inert.
pub struct HelpDeskPagesPlugin;

impl Plugin for HelpDeskPagesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HelpDeskData>()
            .init_resource::<HelpDeskListPages>()
            .init_resource::<PrimerPageView>()
            .init_resource::<HelpDeskConfig>()
            .init_resource::<SlashCommandRegistry>()
            .add_message::<PlayerSearchSubmit>()
            .add_systems(
                Update,
                (reload_data, publish_pages.after(super::help_desk::publish))
                    .chain()
                    .in_set(MenuNavigationSet::Providers)
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(
                Update,
                (
                    open_primer_page,
                    open_mentor_search,
                    apply_config_action,
                    send_cancel_request,
                    publish_config_prompt,
                )
                    .chain()
                    .in_set(NativeProviderMenuSet::Effects)
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(
                Update,
                report_support_open.run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(Update, pan_primer_page.run_if(in_state(AppPhase::InGame)))
            .add_systems(OnExit(AppPhase::InGame), reset);
        app.world_mut()
            .resource_mut::<SlashCommandRegistry>()
            .register("Adventuring Primer", PRIMER_COMMANDS)
            .expect("Adventuring Primer requires one slash command owner");
    }
}

fn reset(
    mut pages: ResMut<HelpDeskListPages>,
    mut page_view: ResMut<PrimerPageView>,
    mut config: ResMut<HelpDeskConfig>,
) {
    pages.clear();
    *page_view = PrimerPageView::default();
    *config = HelpDeskConfig::default();
}

fn reload_data(root: Option<Res<DatRootRes>>, mut data: ResMut<HelpDeskData>) {
    let Some(root) = root.filter(|root| root.is_changed()) else {
        return;
    };
    *data = root
        .0
        .as_deref()
        .map(HelpDeskData::load)
        .unwrap_or_default();
}

fn row(id: usize, label: &str, action: MenuRowAction) -> MenuProviderRow {
    row_with(id, label, String::new(), true, action)
}

fn row_with(
    id: usize,
    label: &str,
    help: String,
    enabled: bool,
    action: MenuRowAction,
) -> MenuProviderRow {
    MenuProviderRow {
        note: None,
        id: MenuRowId(id as u64),
        label: label.into(),
        help,
        enabled,
        action,
    }
}

fn content(rows: Vec<MenuProviderRow>) -> MenuPageContent {
    MenuPageContent {
        title: "Help Desk".into(),
        rows,
        vertical: MenuVerticalPolicy::Clamp,
        presentation: MenuPresentation {
            surface: MenuSurface::FeatureOwned,
            // The reference hides the Commands window under these lists.
            retain_root_backdrop: false,
            counter: None,
            underlined_row: None,
            retain_route_root: false,
            untitled_list: false,
            sideways: None,
        },
    }
}

/// One page of the route with its drawing.
struct Page {
    id: MenuPageId,
    content: MenuPageContent,
    drawing: HelpDeskListPage,
}

fn primer_pages(primer: &PrimerTables) -> Vec<Page> {
    let mut pages = vec![Page {
        id: PRIMER_TOPICS,
        content: content(
            primer
                .topics()
                .iter()
                .enumerate()
                .map(|(index, topic)| {
                    row(
                        index,
                        &topic.label,
                        MenuRowAction::OpenPage(topic_page(index)),
                    )
                })
                .collect(),
        ),
        drawing: HelpDeskListPage {
            layout: ListLayout::Topics,
            header: None,
            intro: None,
            notice: None,
            bullets: Vec::new(),
        },
    }];
    for (index, topic) in primer.topics().iter().enumerate() {
        let rows = topic
            .entries
            .iter()
            .filter_map(|id| primer.entry(*id))
            .enumerate()
            .map(|(position, entry)| {
                let action = if entry.page_count > 0 {
                    MenuRowAction::Domain(MenuActionId(u64::from(entry.id)))
                } else {
                    MenuRowAction::ReadOnly
                };
                row(position, &entry.label, action)
            })
            .collect();
        pages.push(Page {
            id: topic_page(index),
            content: content(rows),
            drawing: HelpDeskListPage {
                layout: ListLayout::Entries,
                header: Some(topic.label.clone()),
                intro: None,
                notice: None,
                bullets: Vec::new(),
            },
        });
    }
    pages
}

fn support_pages(tree: &SupportTree, go_back: &str, return_: &str) -> Vec<Page> {
    let mut pages = Vec::new();
    if tree.node(ROOT_NODE).is_none() {
        return pages;
    }
    let mut queue = vec![ROOT_NODE];
    let mut seen = std::collections::BTreeSet::from([ROOT_NODE]);
    while let Some(id) = queue.pop() {
        let Some(node) = tree.node(id) else {
            continue;
        };
        let is_root = id == ROOT_NODE;
        let mut rows: Vec<MenuProviderRow> = node
            .slots
            .iter()
            .enumerate()
            .map(|(index, slot)| {
                // What Confirm on a row without a child node does is unobserved.
                let action = match slot.target.filter(|target| tree.node(*target).is_some()) {
                    Some(target) => {
                        if seen.insert(target) {
                            queue.push(target);
                        }
                        MenuRowAction::OpenPage(support_page(target))
                    }
                    None => MenuRowAction::ReadOnly,
                };
                row(index, &slot.text, action)
            })
            .collect();
        let mut bullets = vec![true; rows.len()];
        if !is_root {
            rows.push(row(rows.len(), go_back, MenuRowAction::ClosePage));
            bullets.push(false);
        }
        rows.push(row(rows.len(), return_, MenuRowAction::ReturnToRoot));
        bullets.push(false);
        pages.push(Page {
            id: if is_root {
                SUPPORT_LIST
            } else {
                support_page(id)
            },
            content: content(rows),
            drawing: HelpDeskListPage {
                layout: ListLayout::Wrapped,
                header: None,
                intro: (!is_root).then(|| node.header.clone()),
                notice: None,
                bullets,
            },
        });
    }
    pages
}

fn config_page(data: &HelpDeskData, word: u32) -> Option<Page> {
    let title = data.config_title.as_ref()?;
    let enable = data.enable_label.as_ref()?;
    let disable = data.disable_label.as_ref()?;
    let cancel = data.cancel_label.as_ref()?;
    let notice = data.mentor_notice.as_ref()?;
    let enabled = [
        word & MENTOR_UNLOCKED != 0 && word & MENTOR_ACTIVE == 0,
        word & MENTOR_ACTIVE != 0,
        word & NEW_ADVENTURER_CANCELED == 0,
    ];
    let rows = [enable, disable, cancel]
        .into_iter()
        .zip(enabled)
        .zip([
            CONFIG_ENABLE_ACTION,
            CONFIG_DISABLE_ACTION,
            CONFIG_CANCEL_ACTION,
        ])
        .enumerate()
        .map(|(index, ((label, enabled), action))| {
            row_with(
                index,
                label,
                label.clone(),
                enabled,
                MenuRowAction::Domain(MenuActionId(action)),
            )
        })
        .collect();
    Some(Page {
        id: CONFIG_PAGE,
        content: content(rows),
        drawing: HelpDeskListPage {
            layout: ListLayout::Config,
            header: Some(title.clone()),
            intro: None,
            notice: Some(notice.clone()),
            bullets: vec![true; 3],
        },
    })
}

/// Enter on an entry with pages opens its first page in the viewer.
fn open_primer_page(
    mut actions: MessageReader<ProviderMenuAction>,
    mode: Res<InputMode>,
    data: Res<HelpDeskData>,
    providers: Res<MenuProviders>,
    mut page_view: ResMut<PrimerPageView>,
) {
    for action in actions.read() {
        let selection = action.selection;
        if selection.projection.route != MenuRoute::HelpDesk {
            continue;
        }
        let Some(topic) = topic_index(selection.projection.page) else {
            continue;
        };
        let InputMode::Menu(stack) = &*mode else {
            continue;
        };
        let Some(level) = stack.current() else {
            continue;
        };
        if level.kind
            != (MenuKind::Provided {
                route: MenuRoute::HelpDesk,
                page: selection.projection.page,
            })
        {
            continue;
        }
        if !providers
            .resolve(selection)
            .is_ok_and(|row| row.action == MenuRowAction::Domain(action.action))
        {
            continue;
        }
        let Some(primer) = data.primer.as_ref() else {
            continue;
        };
        let Some(entry_id) = primer
            .topics()
            .get(topic)
            .and_then(|topic| topic.entries.get(selection.row.0 as usize))
        else {
            continue;
        };
        if u64::from(*entry_id) != action.action.0 {
            continue;
        }
        if let Some(entry) = primer.entry(*entry_id) {
            page_view.show(entry.page_index, entry.page_count);
        }
    }
}

/// Enter on the root's Mentor Search row opens the shared Search window and
/// sends one World player search.
fn open_mentor_search(
    mut actions: MessageReader<ProviderMenuAction>,
    mut mode: ResMut<InputMode>,
    providers: Res<MenuProviders>,
    mut submits: MessageWriter<PlayerSearchSubmit>,
) {
    for action in actions.read() {
        let selection = action.selection;
        if selection.projection.route != MenuRoute::HelpDesk
            || selection.projection.page != MenuPageId::ROOT
            || action.action.0 != MENTOR_SEARCH_ACTION
        {
            continue;
        }
        let InputMode::Menu(stack) = &mut *mode else {
            continue;
        };
        if !stack.current().is_some_and(|level| {
            level.kind
                == (MenuKind::Provided {
                    route: MenuRoute::HelpDesk,
                    page: MenuPageId::ROOT,
                })
        }) {
            continue;
        }
        if !providers
            .resolve(selection)
            .is_ok_and(|row| row.action == MenuRowAction::Domain(action.action))
        {
            continue;
        }
        stack.push(MenuKind::Search);
        stack.search_mentor = true;
        submits.write(PlayerSearchSubmit {
            scope: PlayerSearchScope::World,
            origin: SearchOrigin::Menu,
            filter: SearchFilter::default(),
            zone: None,
            name: None,
            list: crate::view_native::text_input::SearchList::Query,
        });
    }
}

/// Pans and zooms the open primer page from the held keys and pad sticks.
/// Forward and left show the page's top and left.
fn pan_primer_page(
    time: Res<Time>,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    bindings: Option<Res<Bindings>>,
    stick: Option<Res<PadStickIntent>>,
    mut page_view: ResMut<PrimerPageView>,
) {
    let (Some(keys), Some(bindings)) = (keys, bindings) else {
        return;
    };
    if !page_view.is_open() {
        return;
    }
    let stick = stick.map(|stick| *stick).unwrap_or_default();
    let pushed = |axis: f32| {
        if axis.abs() > PRIMER_STICK_HELD {
            axis.signum()
        } else {
            0.0
        }
    };
    let held = |action| f32::from(u8::from(bindings.pressed(action, &keys)));
    let left = held(Action::TurnLeft).max(held(Action::StrafeLeft));
    let right = held(Action::TurnRight).max(held(Action::StrafeRight));
    let pan = Vec2::new(
        right - left + pushed(stick.movement.x),
        held(Action::MoveBackward) - held(Action::MoveForward) - pushed(stick.movement.y),
    )
    .clamp(Vec2::NEG_ONE, Vec2::ONE);
    let zoom =
        (held(Action::PageUp) - held(Action::PageDown) + pushed(stick.camera.y)).clamp(-1.0, 1.0);
    if zoom != 0.0 {
        page_view.zoom_by(zoom * PRIMER_ZOOM_SPEED * time.delta_secs());
    }
    if pan != Vec2::ZERO {
        page_view.pan_by(pan * PRIMER_PAN_SPEED * time.delta_secs());
    }
}

/// Whether the front page belongs to the support request window. The reference
/// draws the list and every question in one window.
fn support_window_open(mode: &InputMode) -> bool {
    matches!(
        mode,
        InputMode::Menu(stack) if stack.current().is_some_and(|level| matches!(
            level.kind,
            MenuKind::Provided { route: MenuRoute::HelpDesk, page }
                if page == SUPPORT_LIST || page.0 >= SUPPORT_NODE_PAGE_BASE
        ))
    )
}

/// Reports each opening of the support request window once
/// (docs/charts/packet-requests-not-sent.md#help-desk).
fn report_support_open(
    mode: Option<Res<InputMode>>,
    cmd_tx: Option<Res<CommandTx>>,
    mut open: Local<bool>,
) {
    let now = mode.as_deref().is_some_and(support_window_open);
    if now && !*open {
        send(cmd_tx.as_deref(), AgentCommand::ReportSupportOpened);
    }
    *open = now;
}

fn send(cmd_tx: Option<&CommandTx>, command: AgentCommand) -> bool {
    cmd_tx.is_some_and(|tx| tx.0.try_send(command).is_ok())
}

/// Enter on an enabled Config row sends its config-flag request or opens the
/// Cancel question. A dim row sends nothing.
fn apply_config_action(
    mut actions: MessageReader<ProviderMenuAction>,
    mode: Res<InputMode>,
    providers: Res<MenuProviders>,
    mut config: ResMut<HelpDeskConfig>,
    cmd_tx: Option<Res<CommandTx>>,
) {
    for action in actions.read() {
        let selection = action.selection;
        if selection.projection.route != MenuRoute::HelpDesk
            || selection.projection.page != CONFIG_PAGE
        {
            continue;
        }
        let InputMode::Menu(stack) = &*mode else {
            continue;
        };
        if !stack.current().is_some_and(|level| {
            level.kind
                == (MenuKind::Provided {
                    route: MenuRoute::HelpDesk,
                    page: CONFIG_PAGE,
                })
        }) {
            continue;
        }
        if !providers
            .resolve(selection)
            .is_ok_and(|row| row.action == MenuRowAction::Domain(action.action))
        {
            continue;
        }
        let word = config.word.unwrap_or(0);
        match action.action.0 {
            CONFIG_ENABLE_ACTION if word & MENTOR_UNLOCKED != 0 && word & MENTOR_ACTIVE == 0 => {
                send(
                    cmd_tx.as_deref(),
                    AgentCommand::SetConfigFlag {
                        flag: ConfigFlag::Mentor,
                        change: FlagChange::Raise,
                    },
                );
            }
            CONFIG_DISABLE_ACTION if word & MENTOR_ACTIVE != 0 => {
                send(
                    cmd_tx.as_deref(),
                    AgentCommand::SetConfigFlag {
                        flag: ConfigFlag::Mentor,
                        change: FlagChange::Lower,
                    },
                );
            }
            CONFIG_CANCEL_ACTION if word & NEW_ADVENTURER_CANCELED == 0 => {
                config.prompt = Some(1);
            }
            _ => {}
        }
    }
}

/// Enter on Yes in the Cancel question sends the cancel flag.
fn send_cancel_request(mut config: ResMut<HelpDeskConfig>, cmd_tx: Option<Res<CommandTx>>) {
    if !config.cancel_requested {
        return;
    }
    config.cancel_requested = false;
    send(
        cmd_tx.as_deref(),
        AgentCommand::SetConfigFlag {
            flag: ConfigFlag::CancelNewAdventurer,
            change: FlagChange::Raise,
        },
    );
}

/// Shows the Cancel question in the shared Yes | No window while it is open.
fn publish_config_prompt(
    data: Res<HelpDeskData>,
    config: Res<HelpDeskConfig>,
    prompt: Option<ResMut<YesNoPrompt>>,
) {
    let Some(mut prompt) = prompt else {
        return;
    };
    let Some(question) = data.cancel_question.as_ref() else {
        return;
    };
    if let Some(cursor) = config.prompt {
        let want = (question.clone(), cursor.min(1));
        if prompt.0.as_ref() != Some(&want) {
            prompt.0 = Some(want);
        }
    } else if prompt.0.as_ref().is_some_and(|(text, _)| text == question) {
        prompt.0 = None;
    }
}

fn publish_pages(
    data: Res<HelpDeskData>,
    mode: Option<Res<InputMode>>,
    scene: Option<Res<SceneState>>,
    mut config: ResMut<HelpDeskConfig>,
    mut providers: ResMut<MenuProviders>,
    mut drawings: ResMut<HelpDeskListPages>,
) {
    if providers
        .projection(MenuRoute::HelpDesk, MenuPageId::ROOT)
        .is_none()
    {
        drawings.clear();
        *config = HelpDeskConfig::default();
        return;
    }
    let on_config = mode.as_deref().is_some_and(|mode| {
        matches!(mode, InputMode::Menu(stack) if stack.current().is_some_and(|level| {
            level.kind == (MenuKind::Provided { route: MenuRoute::HelpDesk, page: CONFIG_PAGE })
        }))
    });
    if on_config && !config.on_page {
        config.on_page = true;
        config.word = Some(
            scene
                .as_deref()
                .and_then(|scene| scene.snapshot.config_word)
                .unwrap_or(0),
        );
        config.prompt = None;
        config.cancel_requested = false;
    } else if !on_config && config.on_page {
        *config = HelpDeskConfig::default();
    }
    let live = scene
        .as_deref()
        .and_then(|scene| scene.snapshot.config_word);
    if let (Some(word), Some(live)) = (config.word, live) {
        let followed = (word & !NEW_ADVENTURER_CANCELED) | (live & NEW_ADVENTURER_CANCELED);
        if followed != word {
            config.word = Some(followed);
        }
    }
    let mut pages = data.primer.as_ref().map(primer_pages).unwrap_or_default();
    if let (Some(tree), Some(go_back), Some(return_)) =
        (&data.support, &data.go_back, &data.return_)
    {
        pages.extend(support_pages(tree, go_back, return_));
    }
    if data.has_config() {
        if let Some(page) = config_page(&data, config.word.unwrap_or(0)) {
            pages.push(page);
        }
    }
    for page in pages {
        drawings.set(page.id, page.drawing);
        providers
            .publish_presented(MenuRoute::HelpDesk, OWNER, page.id, page.content)
            .expect("Help Desk owns its page rows");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffxi_dat::primer::{PrimerEntry, PrimerTopic};
    use kuluu_render::hud::menu_navigation::MenuRowSelection;
    use kuluu_render::input_mode::MenuStack;
    use tokio::sync::mpsc;

    const TREE: &str = "DEF DATASET 1\n  DEF SELECTNODE 0\n    HEADER \"\" \"\" \"\" \"\"\n    SLOT 1 \"j\" \"First request.\" \"d\" \"f\"\n    SLOT 2 \"j\" \"Second request.\" \"d\" \"f\"\n  END NODE\n  DEF SELECTNODE 1\n    HEADER \"j\" \"Have you read it?\" \"d\" \"f\"\n    SLOT 1 \"j\" \"Yes.\" \"d\" \"f\"\n  END NODE\n  DEF LINK 1\n    UP 1 0 1\n  END LINK\n  DEF LINK 2\n    UP 2 0 1\n  END LINK\n  DEF LINK 3\n    UP 1 1 9\n  END LINK\nEND DATASET\n";

    fn primer() -> PrimerTables {
        let entry = |id, label: &str, page_index: u8, page_count: u8| PrimerEntry {
            id,
            label: label.into(),
            titles: vec![label.into(); 3],
            description: String::new(),
            page_index,
            page_count,
        };
        PrimerTables::from_parts(
            vec![
                PrimerTopic {
                    label: "Basics".into(),
                    description: String::new(),
                    entries: vec![1, 2],
                },
                PrimerTopic {
                    label: "Story Content".into(),
                    description: String::new(),
                    entries: vec![3],
                },
            ],
            vec![
                entry(1, "Movement", 1, 3),
                entry(2, "Camera", 5, 1),
                entry(3, "Missions", 0, 0),
            ],
        )
    }

    fn labels(page: &Page) -> Vec<&str> {
        page.content.rows.iter().map(|r| r.label.as_str()).collect()
    }

    #[test]
    fn the_support_window_reports_one_opening_across_its_questions() {
        let at = |page| {
            InputMode::Menu(MenuStack::direct(MenuKind::Provided {
                route: MenuRoute::HelpDesk,
                page,
            }))
        };
        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        let mut app = App::new();
        app.insert_resource(at(MenuPageId::ROOT))
            .insert_resource(CommandTx(tx))
            .add_systems(Update, report_support_open);
        let mut count = |page: MenuPageId| {
            app.insert_resource(at(page));
            app.update();
            std::iter::from_fn(|| rx.try_recv().ok()).count()
        };
        assert_eq!(count(MenuPageId::ROOT), 0);
        assert_eq!(count(PRIMER_TOPICS), 0);
        assert_eq!(count(SUPPORT_LIST), 1);
        assert_eq!(count(support_page(1)), 0);
        assert_eq!(count(SUPPORT_LIST), 0);
        assert_eq!(count(MenuPageId::ROOT), 0);
        assert_eq!(count(SUPPORT_LIST), 1);
    }

    #[test]
    fn topics_open_their_entry_lists_under_a_header() {
        let pages = primer_pages(&primer());
        assert_eq!(pages.len(), 3);
        assert_eq!(labels(&pages[0]), ["Basics", "Story Content"]);
        assert_eq!(
            pages[0].content.rows[1].action,
            MenuRowAction::OpenPage(topic_page(1))
        );
        assert_eq!(labels(&pages[1]), ["Movement", "Camera"]);
        assert_eq!(pages[1].drawing.header.as_deref(), Some("Basics"));
        assert_eq!(pages[1].drawing.layout, ListLayout::Entries);
        assert_eq!(
            pages[1].content.rows[0].action,
            MenuRowAction::Domain(MenuActionId(1))
        );
        assert_eq!(
            pages[1].content.rows[1].action,
            MenuRowAction::Domain(MenuActionId(2))
        );
        assert_eq!(pages[2].content.rows[0].action, MenuRowAction::ReadOnly);
        assert_eq!(topic_index(PRIMER_TOPICS), None);
        assert_eq!(topic_index(topic_page(4)), Some(4));
        assert_eq!(topic_index(SUPPORT_LIST), None);
        for page in &pages {
            assert_eq!(page.content.presentation.surface, MenuSurface::FeatureOwned);
            assert!(!page.content.presentation.retain_root_backdrop);
            assert!(page.content.rows.iter().all(|row| row.help.is_empty()));
        }
    }

    #[test]
    fn every_linked_row_opens_and_every_list_ends_with_return() {
        let tree = SupportTree::parse(TREE.as_bytes()).unwrap();
        let pages = support_pages(&tree, "Go back.", "Return.");
        assert_eq!(pages.len(), 2);
        let list = &pages[0];
        assert_eq!(list.id, SUPPORT_LIST);
        assert_eq!(
            labels(list),
            ["First request.", "Second request.", "Return."]
        );
        for row in &list.content.rows[..2] {
            assert_eq!(row.action, MenuRowAction::OpenPage(support_page(1)));
        }
        assert_eq!(list.content.rows[2].action, MenuRowAction::ReturnToRoot);
        assert_eq!(list.drawing.bullets, [true, true, false]);
        let question = &pages[1];
        assert_eq!(labels(question), ["Yes.", "Go back.", "Return."]);
        assert_eq!(question.drawing.intro.as_deref(), Some("Have you read it?"));
        assert_eq!(question.content.rows[0].action, MenuRowAction::ReadOnly);
        assert_eq!(question.content.rows[1].action, MenuRowAction::ClosePage);
        assert_eq!(question.content.rows[2].action, MenuRowAction::ReturnToRoot);
    }

    #[test]
    fn entering_an_entry_with_pages_opens_its_first_page() {
        let primer = primer();
        let mut app = App::new();
        app.insert_resource(HelpDeskData {
            primer: Some(primer.clone()),
            ..Default::default()
        })
        .init_resource::<MenuProviders>()
        .init_resource::<PrimerPageView>()
        .insert_resource(InputMode::Menu(
            kuluu_render::input_mode::MenuStack::direct(MenuKind::Provided {
                route: MenuRoute::HelpDesk,
                page: topic_page(0),
            }),
        ))
        .add_message::<ProviderMenuAction>()
        .add_systems(Update, open_primer_page);
        let pages = primer_pages(&primer);
        let mut providers = app.world_mut().resource_mut::<MenuProviders>();
        providers.register(MenuRoute::HelpDesk, OWNER).unwrap();
        providers
            .publish_presented(
                MenuRoute::HelpDesk,
                OWNER,
                topic_page(0),
                pages[1].content.clone(),
            )
            .unwrap();
        let selection = MenuRowSelection {
            projection: providers
                .projection(MenuRoute::HelpDesk, topic_page(0))
                .unwrap()
                .key,
            row: MenuRowId(0),
        };
        app.world_mut()
            .resource_mut::<Messages<ProviderMenuAction>>()
            .write(ProviderMenuAction {
                selection,
                action: MenuActionId(1),
            });
        app.update();
        assert_eq!(
            app.world().resource::<PrimerPageView>().open(),
            Some(kuluu_render::hud::help_desk_page::OpenPrimerPage {
                entry_index: 1,
                page_count: 3,
                page: 0,
            })
        );
        // A stale action id does not open another entry's page.
        app.world_mut().resource_mut::<PrimerPageView>().close();
        app.world_mut()
            .resource_mut::<Messages<ProviderMenuAction>>()
            .write(ProviderMenuAction {
                selection,
                action: MenuActionId(2),
            });
        app.update();
        assert!(!app.world().resource::<PrimerPageView>().is_open());
    }

    #[test]
    fn held_keys_and_sticks_pan_and_zoom_the_open_primer_page() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_millis(100),
            ))
            .insert_resource(kuluu_render::keybinds::Preset::Standard.bindings())
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<PadStickIntent>()
            .init_resource::<PrimerPageView>()
            .add_systems(Update, pan_primer_page);
        fn view(app: &App) -> (Vec2, f32) {
            let view = app.world().resource::<PrimerPageView>();
            (view.corner(), view.zoom())
        }
        let step = |app: &mut App, key: Option<KeyCode>, stick: PadStickIntent| {
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.reset_all();
            if let Some(key) = key {
                keys.press(key);
            }
            app.insert_resource(stick);
            let before = view(app);
            app.update();
            let after = view(app);
            (after.0 - before.0, after.1 - before.1)
        };
        let still = PadStickIntent::default();
        app.update();
        app.update();
        let (moved, _) = step(&mut app, Some(KeyCode::Numpad2), still);
        assert_eq!(moved, Vec2::ZERO, "no page is open");
        app.world_mut().resource_mut::<PrimerPageView>().show(1, 1);

        let (moved, _) = step(&mut app, Some(KeyCode::Numpad2), still);
        assert!(moved.y > 0.0 && moved.x == 0.0, "back shows the foot");
        let (moved, _) = step(&mut app, Some(KeyCode::Numpad4), still);
        assert!(moved.x < 0.0 && moved.y == 0.0);
        let weak = PadStickIntent {
            movement: Vec2::new(0.3, 0.3),
            camera: Vec2::new(0.0, 0.3),
        };
        assert_eq!(step(&mut app, None, weak), (Vec2::ZERO, 0.0));
        let (moved, _) = step(
            &mut app,
            None,
            PadStickIntent {
                movement: Vec2::Y,
                camera: Vec2::X,
            },
        );
        assert!(moved.y < 0.0, "stick up shows the top");
        let (_, grown) = step(&mut app, Some(KeyCode::PageUp), still);
        assert!(grown > 0.0);
        let (_, shrunk) = step(&mut app, Some(KeyCode::PageDown), still);
        assert!(shrunk < 0.0);
        let (_, grown) = step(
            &mut app,
            None,
            PadStickIntent {
                movement: Vec2::ZERO,
                camera: Vec2::Y,
            },
        );
        assert!(grown > 0.0);
    }

    #[test]
    fn pages_follow_the_root_projection_and_the_data() {
        let mut app = App::new();
        app.insert_resource(HelpDeskData {
            primer: Some(primer()),
            support: SupportTree::parse(TREE.as_bytes()),
            go_back: Some("Go back.".into()),
            return_: Some("Return.".into()),
            ..Default::default()
        })
        .init_resource::<MenuProviders>()
        .init_resource::<HelpDeskListPages>()
        .init_resource::<HelpDeskConfig>()
        .add_systems(Update, publish_pages);
        app.world_mut()
            .resource_mut::<MenuProviders>()
            .register(MenuRoute::HelpDesk, OWNER)
            .unwrap();
        app.update();
        assert!(app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::HelpDesk, PRIMER_TOPICS)
            .is_none());
        app.world_mut()
            .resource_mut::<MenuProviders>()
            .publish_presented(
                MenuRoute::HelpDesk,
                OWNER,
                MenuPageId::ROOT,
                content(vec![row(0, "Q&A", MenuRowAction::ReadOnly)]),
            )
            .unwrap();
        app.update();
        let providers = app.world().resource::<MenuProviders>();
        for page in [PRIMER_TOPICS, topic_page(0), SUPPORT_LIST, support_page(1)] {
            assert!(providers.projection(MenuRoute::HelpDesk, page).is_some());
        }
        providers
            .projection(MenuRoute::HelpDesk, SUPPORT_LIST)
            .unwrap();
        app.world_mut()
            .resource_mut::<MenuProviders>()
            .clear_route(MenuRoute::HelpDesk);
        app.update();
        assert!(app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::HelpDesk, SUPPORT_LIST)
            .is_none());
    }

    fn config_data() -> HelpDeskData {
        HelpDeskData {
            config_title: Some("Config".into()),
            enable_label: Some("Enable Mentor Status.".into()),
            disable_label: Some("Disable Mentor Status.".into()),
            cancel_label: Some("Cancel New Adventurer Status.".into()),
            mentor_notice: Some("Please note that registering and serving as a mentor.".into()),
            cancel_question: Some(
                "Once New Adventurer Status has been canceled, it cannot be reinstated. Are you sure you want to cancel?".into(),
            ),
            ..Default::default()
        }
    }

    fn config_rows(word: u32) -> Vec<(String, String, bool, MenuRowAction)> {
        let page = config_page(&config_data(), word).unwrap();
        assert_eq!(page.id, CONFIG_PAGE);
        assert_eq!(page.drawing.layout, ListLayout::Config);
        assert_eq!(page.drawing.header.as_deref(), Some("Config"));
        assert!(page.drawing.notice.is_some());
        page.content
            .rows
            .into_iter()
            .map(|row| (row.label, row.help, row.enabled, row.action))
            .collect()
    }

    #[test]
    fn config_rows_follow_the_config_word_and_repeat_their_labels_as_help() {
        let rows = config_rows(0x0900_8004);
        assert_eq!(
            rows.iter().map(|r| r.0.as_str()).collect::<Vec<_>>(),
            [
                "Enable Mentor Status.",
                "Disable Mentor Status.",
                "Cancel New Adventurer Status."
            ]
        );
        assert_eq!(
            rows.iter().map(|r| r.2).collect::<Vec<_>>(),
            [true, false, true]
        );
        for row in &rows {
            assert_eq!(row.0, row.1);
        }
        assert_eq!(
            rows[0].3,
            MenuRowAction::Domain(MenuActionId(CONFIG_ENABLE_ACTION))
        );
        // Active mentor: Enable dims and Disable lights.
        let rows = config_rows(0x0B00_8004);
        assert_eq!(
            rows.iter().map(|r| r.2).collect::<Vec<_>>(),
            [false, true, true]
        );
        // No mentor unlock: both mentor rows dim; a canceled New Adventurer dims Cancel.
        let rows = config_rows(0x0800_0004);
        assert_eq!(
            rows.iter().map(|r| r.2).collect::<Vec<_>>(),
            [false, false, true]
        );
        let rows = config_rows(0x0C00_0004);
        assert_eq!(
            rows.iter().map(|r| r.2).collect::<Vec<_>>(),
            [false, false, false]
        );
        // Bit 27 is the headgear display flag, so it leaves the Cancel row alone.
        let rows = config_rows(0x0000_0004);
        assert_eq!(
            rows.iter().map(|r| r.2).collect::<Vec<_>>(),
            [false, false, true]
        );
    }

    fn config_app(word: u32) -> (App, mpsc::Receiver<AgentCommand>) {
        let data = config_data();
        let page = config_page(&data, word).unwrap();
        let mut app = App::new();
        let (tx, rx) = mpsc::channel(8);
        app.insert_resource(data)
            .init_resource::<MenuProviders>()
            .insert_resource(HelpDeskConfig {
                word: Some(word),
                on_page: true,
                ..Default::default()
            })
            .insert_resource(InputMode::Menu(
                kuluu_render::input_mode::MenuStack::direct(MenuKind::Provided {
                    route: MenuRoute::HelpDesk,
                    page: CONFIG_PAGE,
                }),
            ))
            .insert_resource(CommandTx(tx))
            .init_resource::<YesNoPrompt>()
            .add_message::<ProviderMenuAction>()
            .add_systems(
                Update,
                (
                    apply_config_action,
                    send_cancel_request,
                    publish_config_prompt,
                )
                    .chain(),
            );
        let mut providers = app.world_mut().resource_mut::<MenuProviders>();
        providers.register(MenuRoute::HelpDesk, OWNER).unwrap();
        providers
            .publish_presented(MenuRoute::HelpDesk, OWNER, CONFIG_PAGE, page.content)
            .unwrap();
        (app, rx)
    }

    fn press(app: &mut App, row: u64) {
        let selection = MenuRowSelection {
            projection: app
                .world()
                .resource::<MenuProviders>()
                .projection(MenuRoute::HelpDesk, CONFIG_PAGE)
                .unwrap()
                .key,
            row: MenuRowId(row),
        };
        let action = match row {
            0 => CONFIG_ENABLE_ACTION,
            1 => CONFIG_DISABLE_ACTION,
            _ => CONFIG_CANCEL_ACTION,
        };
        app.world_mut()
            .resource_mut::<Messages<ProviderMenuAction>>()
            .write(ProviderMenuAction {
                selection,
                action: MenuActionId(action),
            });
        app.update();
    }

    #[test]
    fn enabled_config_rows_send_their_flag_and_dim_rows_send_nothing() {
        let (mut app, mut rx) = config_app(0x0900_8004);
        press(&mut app, 0);
        assert_eq!(
            rx.try_recv(),
            Ok(AgentCommand::SetConfigFlag {
                flag: ConfigFlag::Mentor,
                change: FlagChange::Raise,
            })
        );
        press(&mut app, 1);
        assert!(rx.try_recv().is_err());
        let (mut app, mut rx) = config_app(0x0B00_8004);
        press(&mut app, 0);
        assert!(rx.try_recv().is_err());
        press(&mut app, 1);
        assert_eq!(
            rx.try_recv(),
            Ok(AgentCommand::SetConfigFlag {
                flag: ConfigFlag::Mentor,
                change: FlagChange::Lower,
            })
        );
    }

    #[test]
    fn cancel_asks_in_the_shared_prompt_and_sends_only_on_yes() {
        let (mut app, mut rx) = config_app(0x0800_0004);
        press(&mut app, 2);
        assert_eq!(
            app.world().resource::<YesNoPrompt>().0,
            Some((
                "Once New Adventurer Status has been canceled, it cannot be reinstated. Are you sure you want to cancel?".into(),
                1
            ))
        );
        let mut config = app.world_mut().resource_mut::<HelpDeskConfig>();
        config.prompt_sideways();
        config.prompt_sideways();
        assert_eq!(config.prompt_cursor(), Some(1), "wraps back to No");
        config.prompt_sideways();
        config.confirm_prompt();
        app.update();
        assert_eq!(
            rx.try_recv(),
            Ok(AgentCommand::SetConfigFlag {
                flag: ConfigFlag::CancelNewAdventurer,
                change: FlagChange::Raise,
            })
        );
        assert_eq!(app.world().resource::<YesNoPrompt>().0, None);
        // No closes the question and sends nothing.
        press(&mut app, 2);
        app.world_mut()
            .resource_mut::<HelpDeskConfig>()
            .confirm_prompt();
        app.update();
        assert!(rx.try_recv().is_err());
        assert_eq!(app.world().resource::<YesNoPrompt>().0, None);
        // A canceled New Adventurer row is dim and sends nothing.
        let (mut app, mut rx) = config_app(0x0C00_0004);
        press(&mut app, 2);
        assert!(rx.try_recv().is_err());
        assert_eq!(app.world().resource::<YesNoPrompt>().0, None);
    }

    #[test]
    fn the_cancel_row_greys_on_the_open_page_when_the_server_word_arrives() {
        let (mut app, mut rx) = config_app(0x0900_8004);
        app.init_resource::<HelpDeskListPages>()
            .init_resource::<SceneState>()
            .add_systems(
                Update,
                publish_pages
                    .before(apply_config_action)
                    .before(send_cancel_request),
            );
        app.world_mut()
            .resource_mut::<MenuProviders>()
            .publish_presented(
                MenuRoute::HelpDesk,
                OWNER,
                MenuPageId::ROOT,
                content(vec![row(0, "Q&A", MenuRowAction::ReadOnly)]),
            )
            .unwrap();
        let enabled = |app: &App| {
            app.world()
                .resource::<MenuProviders>()
                .projection(MenuRoute::HelpDesk, CONFIG_PAGE)
                .unwrap()
                .rows
                .iter()
                .map(|row| row.enabled)
                .collect::<Vec<_>>()
        };
        app.update();
        assert_eq!(enabled(&app), [true, false, true]);
        // The server's word after Yes: canceled, with an active mentor bit that
        // the open page does not take.
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .config_word = Some(0x0F00_8004);
        app.update();
        assert_eq!(enabled(&app), [true, false, false]);
        press(&mut app, 2);
        assert_eq!(app.world().resource::<YesNoPrompt>().0, None);
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn mentor_search_opens_the_search_level_and_submits_a_world_query() {
        let mut app = App::new();
        let mut providers = MenuProviders::default();
        providers.register(MenuRoute::HelpDesk, OWNER).unwrap();
        providers
            .publish_presented(
                MenuRoute::HelpDesk,
                OWNER,
                MenuPageId::ROOT,
                content(vec![row_with(
                    0,
                    "Mentor Search",
                    "Transferring to the Mentor Search.".into(),
                    true,
                    MenuRowAction::Domain(MenuActionId(MENTOR_SEARCH_ACTION)),
                )]),
            )
            .unwrap();
        let selection = MenuRowSelection {
            projection: providers
                .projection(MenuRoute::HelpDesk, MenuPageId::ROOT)
                .unwrap()
                .key,
            row: MenuRowId(0),
        };
        app.insert_resource(providers)
            .insert_resource(InputMode::Menu(
                kuluu_render::input_mode::MenuStack::direct(MenuKind::Provided {
                    route: MenuRoute::HelpDesk,
                    page: MenuPageId::ROOT,
                }),
            ))
            .add_message::<ProviderMenuAction>()
            .add_message::<PlayerSearchSubmit>()
            .add_systems(Update, open_mentor_search);
        app.world_mut()
            .resource_mut::<Messages<ProviderMenuAction>>()
            .write(ProviderMenuAction {
                selection,
                action: MenuActionId(MENTOR_SEARCH_ACTION),
            });
        app.update();
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            panic!("expected a menu stack");
        };
        assert_eq!(stack.current().unwrap().kind, MenuKind::Search);
        assert!(stack.search_mentor);
        let submits: Vec<_> = app
            .world()
            .resource::<Messages<PlayerSearchSubmit>>()
            .iter_current_update_messages()
            .cloned()
            .collect();
        assert_eq!(
            submits,
            vec![PlayerSearchSubmit {
                scope: PlayerSearchScope::World,
                origin: SearchOrigin::Menu,
                filter: SearchFilter::default(),
                zone: None,
                name: None,
                list: crate::view_native::text_input::SearchList::Query,
            }]
        );
    }
}
