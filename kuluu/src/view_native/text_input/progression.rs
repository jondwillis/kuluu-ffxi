//! Owns the Progression route that Status > Merit Points and Status > Job
//! Points open: the Merit menu, its category lists, Mode Switch, and the job
//! list of Job Points.
//!
//! The pages and counters come from the balances of s2c 0x063 types 2 and 5,
//! the merit levels of s2c 0x08C. A page is published once its balances
//! arrive; the unlock key items do not gate it. The reference flows are in
//! docs/merit-job-master-level-register-20261213.md,
//! docs/merit-spend-observations-20261122.json and
//! docs/merit-spend-packets-20261214.md.
//!
//! Inside the Mog House, Enter on an HP/MP merit opens Raise and Lower. Each
//! asks twice, first in a vertical Commands list and then in the shared
//! Yes | No window, and only the second Yes sends c2s 0x0BE. The server
//! answers with the new level and balance; Lower refunds nothing.
//!
//!
//! A job at 99 opens its category page; see [`job_points`].
//!
//! Not yet driven: other merit categories.

mod job_points;

use bevy::prelude::*;
use kuluu_render::hud::menu_navigation::{
    MenuActionId, MenuNavigationSet, MenuPageContent, MenuPageId, MenuPresentation, MenuProviderId,
    MenuProviderRow, MenuProviders, MenuRoute, MenuRowAction, MenuRowId, MenuSurface,
    MenuVerticalPolicy, ProviderMenuInputAvailable,
};
use kuluu_render::hud::progression_panel::{
    ProgressionPanelSystems, ProgressionPanelView, JOB_LIST_PAGE,
};
use kuluu_render::hud::status_panel::{job_points_open, merit_points_open};
use kuluu_render::hud::yes_no_prompt::YesNoPrompt;
use kuluu_render::{InputMode, MenuKind, MenuStack, SceneState};
use kuluu_session::state::AgentCommand;
use kuluu_snapshot::{SceneSnapshot, Stage};

pub use self::job_points::SideCursor;
use self::job_points::{JobAction, JobPointText};
use super::provider_menu::{NativeProviderMenuSet, ProviderMenuAction};
use crate::view_native::command_feedback::CommandFeedbackEmitted;
use crate::view_native::command_surface::{CommandFeedback, MessageResource};
use crate::view_native::input::CommandTx;
use crate::view_native::AppPhase;

const OWNER: MenuProviderId = MenuProviderId("native-progression");

pub const MERIT_MENU: MenuPageId = MenuPageId(1);
pub const MERIT_CATEGORIES: MenuPageId = MenuPageId(2);
pub const MERIT_HP_MP: MenuPageId = MenuPageId(3);
pub const MODE_SWITCH: MenuPageId = MenuPageId(4);
pub const JOB_LIST: MenuPageId = JOB_LIST_PAGE;

/// The category rows before the per-job rows.
const CATEGORY_NAMES: [&str; 6] = [
    "HP/MP",
    "Attributes",
    "Combat Skills",
    "Magic Skills",
    "Others",
    "Weapon Skills",
];
/// Jobs 1 to 22 carry per-job merit categories and Job Point lists.
const JOB_COUNT: u8 = 22;
/// The level at which a job takes Job Points.
const JOB_POINT_LEVEL: u8 = 99;

/// Observed limits of the counters: Limit Points per merit, Capacity Points
/// per job, and Job Points held. Combo Total/Max is the observed fixture value.
const LIMIT_POINTS_MAX: u32 = 10_000;
const CAPACITY_POINTS_MAX: u32 = 30_000;
const JOB_POINTS_MAX: u32 = 500;
const COMBO_MAX: u32 = 75;

/// Entry of [`MessageResource::Errors`]: "That command cannot be used outside
/// of your Mog House."
const OUTSIDE_MOG_HOUSE: u16 = 178;
/// The errors entry of Mode Switch under a level restriction.
const UNDER_LEVEL_RESTRICTION: u16 = 187;
/// The status effects that shut off Mode Switch: level restriction, Besieged and
/// Level Sync (server contract: LSB `data/status_effects.yaml`).
const MODE_SWITCH_SHUT_OFF_BY: [u16; 3] = [143, 257, 269];

const MERIT_HELP: &str = "Displays the list of adjustable categories.";
const CATEGORY_HELP: &str = "Select the category you would like to adjust.";
const JOB_HELP: &str = "Select the job for which you wish to expend job points.";
const EXP_HELP: &str = "Defeating enemies will earn you experience points.";
const LIMIT_HELP: &str =
    "Defeating enemies will earn you limit points which are exchanged for merit points.";

const HP_MP_CATEGORY_HELP: &str = "Adjust your maximum HP and MP.";

/// The merit rows of the HP/MP category: the s2c 0x08C merit id, the name,
/// and the reference description.
const HP_MP_ROWS: [(u16, &str, &str); 3] = [
    (0x40, "Max HP", "Adjust your maximum HP by 10 points."),
    (0x42, "Max MP", "Adjust your maximum MP by 10 points."),
    (
        0x44,
        "Maximum Merit Points",
        "Adjust the maximum merit points you can hold.",
    ),
];

const RAISE_HELP: &str = "Use merit points to raise various skills and attributes.";
/// The reference text has no final period.
const LOWER_HELP: &str =
    "Lower previously raised skills and attributes. Merit points will not be reimbursed";

/// A merit Raise or Lower.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Spend {
    Raise,
    Lower,
}

impl Spend {
    const ALL: [Self; 2] = [Self::Raise, Self::Lower];

    fn label(self) -> &'static str {
        match self {
            Self::Raise => "Raise",
            Self::Lower => "Lower",
        }
    }

    fn help(self) -> &'static str {
        match self {
            Self::Raise => RAISE_HELP,
            Self::Lower => LOWER_HELP,
        }
    }

    fn index(self) -> u64 {
        match self {
            Self::Raise => 0,
            Self::Lower => 1,
        }
    }
}

/// The pages above the HP/MP list for one merit row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SpendPage {
    /// Raise and Lower, at the top right in place of the Merit menu.
    Choice(usize),
    /// The first question: a vertical Commands Yes/No.
    Confirm(usize, Spend),
    /// The second question, in the shared Yes | No window.
    Prompt(usize, Spend),
}

impl SpendPage {
    fn id(self) -> MenuPageId {
        let (kind, row, spend) = match self {
            Self::Choice(row) => (1, row, 0),
            Self::Confirm(row, spend) => (2, row, spend.index()),
            Self::Prompt(row, spend) => (3, row, spend.index()),
        };
        MenuPageId(kind * 100 + row as u64 * 2 + spend)
    }

    fn all() -> impl Iterator<Item = Self> {
        (0..HP_MP_ROWS.len()).flat_map(|row| {
            std::iter::once(Self::Choice(row)).chain(
                Spend::ALL
                    .into_iter()
                    .flat_map(move |spend| [Self::Confirm(row, spend), Self::Prompt(row, spend)]),
            )
        })
    }

    fn of(page: MenuPageId) -> Option<Self> {
        Self::all().find(|spend| spend.id() == page)
    }

    fn kind(self) -> MenuKind {
        MenuKind::Provided {
            route: MenuRoute::Progression,
            page: self.id(),
        }
    }
}

/// The domain actions of the merit rows and their spend pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MeritAction {
    /// Enter on an HP/MP merit row.
    Select(usize),
    /// Raise or Lower on the Choice page.
    Ask(usize, Spend),
    ConfirmYes(usize, Spend),
    ConfirmNo(usize, Spend),
    PromptYes(usize, Spend),
    PromptNo(usize, Spend),
    /// Enter on a Mode Switch row: Limit Points when true, else EXP.
    Mode(bool),
    /// Enter on Mode Switch while a status shuts it off.
    ModeShutOff,
}

impl MeritAction {
    fn id(self) -> MenuActionId {
        let (kind, row, spend) = match self {
            Self::Select(row) => (1, row, 0),
            Self::Ask(row, spend) => (2, row, spend.index()),
            Self::ConfirmYes(row, spend) => (3, row, spend.index()),
            Self::ConfirmNo(row, spend) => (4, row, spend.index()),
            Self::PromptYes(row, spend) => (5, row, spend.index()),
            Self::PromptNo(row, spend) => (6, row, spend.index()),
            Self::Mode(limit) => (7, usize::from(limit), 0),
            Self::ModeShutOff => (8, 0, 0),
        };
        MenuActionId(kind * 100 + row as u64 * 2 + spend)
    }

    fn of(id: MenuActionId) -> Option<Self> {
        [Self::Mode(false), Self::Mode(true), Self::ModeShutOff]
            .into_iter()
            .chain((0..HP_MP_ROWS.len()).flat_map(|row| {
                std::iter::once(Self::Select(row)).chain(Spend::ALL.into_iter().flat_map(
                    move |spend| {
                        [
                            Self::Ask(row, spend),
                            Self::ConfirmYes(row, spend),
                            Self::ConfirmNo(row, spend),
                            Self::PromptYes(row, spend),
                            Self::PromptNo(row, spend),
                        ]
                    },
                ))
            }))
            .find(|action| action.id() == id)
    }
}

/// One merit's level and next cost against the held balance. A merit with
/// no s2c 0x08C entry has cost 0 and allows neither Raise nor Lower.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct MeritState {
    level: u8,
    next_cost: u8,
    balance: u8,
}

impl MeritState {
    fn of(snap: &SceneSnapshot, row: usize) -> Self {
        let level = HP_MP_ROWS
            .get(row)
            .and_then(|(id, ..)| snap.progression.merit_level(*id))
            .copied()
            .unwrap_or_default();
        Self {
            level: level.level,
            next_cost: level.next_cost,
            balance: snap.progression.merit.unwrap_or_default().merit_points,
        }
    }

    /// Raise needs the next cost in hand. Lower needs a raised level.
    fn allows(self, spend: Spend) -> bool {
        match spend {
            Spend::Raise => self.next_cost > 0 && self.balance >= self.next_cost,
            Spend::Lower => self.level > 0,
        }
    }
}

/// The second question. The reference showed a cost of 1; the plural for a
/// larger cost is not yet observed.
fn question(row: usize, spend: Spend, cost: u8) -> String {
    let name = HP_MP_ROWS[row.min(HP_MP_ROWS.len() - 1)].1;
    match spend {
        Spend::Raise => {
            let points = if cost == 1 { "point" } else { "points" };
            format!("Use {cost} merit {points} to raise your \"{name}\" by one level?")
        }
        Spend::Lower => format!(
            "Lower your \"{name}\" by one level? The point(s) used to raise it will not be \
             reimbursed."
        ),
    }
}

fn is_own_question(text: &str) -> bool {
    (text.starts_with("Use ") && (text.contains(" merit point") || text.contains(" job point")))
        || text.starts_with("Lower your \"")
}

pub struct ProgressionMenuPlugin;

impl Plugin for ProgressionMenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MenuProviders>();
        app.world_mut()
            .resource_mut::<MenuProviders>()
            .register(MenuRoute::Progression, OWNER)
            .expect("Progression requires one route owner");
        app.init_resource::<ProgressionPanelView>()
            .init_resource::<JobPointText>()
            .init_resource::<SideCursor>()
            .add_systems(
                Update,
                (
                    job_points::load_text
                        .run_if(resource_exists_and_changed::<crate::view_native::DatRootRes>),
                    job_points::request_levels
                        .after(NativeProviderMenuSet::Effects)
                        .run_if(in_state(AppPhase::InGame)),
                ),
            )
            .add_message::<ProviderMenuAction>()
            .add_message::<CommandFeedbackEmitted>()
            .add_systems(
                Update,
                (
                    publish.in_set(MenuNavigationSet::Providers),
                    apply_actions.in_set(NativeProviderMenuSet::Effects),
                    update_panel
                        .after(NativeProviderMenuSet::Effects)
                        .before(ProgressionPanelSystems),
                    publish_prompt.after(NativeProviderMenuSet::Effects),
                )
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(OnExit(AppPhase::InGame), reset);
    }
}

fn reset(
    mut providers: ResMut<MenuProviders>,
    mut panel: ResMut<ProgressionPanelView>,
    prompt: Option<ResMut<YesNoPrompt>>,
) {
    providers.clear_route(MenuRoute::Progression);
    panel.set_if_neq(ProgressionPanelView::default());
    if let Some(mut prompt) = prompt.filter(|prompt| shows_own_question(prompt)) {
        prompt.0 = None;
    }
}

/// Whether the Yes | No window shows a merit question, not another owner's.
fn shows_own_question(prompt: &YesNoPrompt) -> bool {
    prompt
        .0
        .as_ref()
        .is_some_and(|(text, _)| is_own_question(text))
}

fn row(
    id: u64,
    label: impl Into<String>,
    help: &str,
    enabled: bool,
    action: MenuRowAction,
) -> MenuProviderRow {
    MenuProviderRow {
        note: None,
        id: MenuRowId(id),
        label: label.into(),
        help: help.into(),
        enabled,
        action,
    }
}

fn page(title: &str, rows: Vec<MenuProviderRow>) -> MenuPageContent {
    MenuPageContent {
        title: title.into(),
        rows,
        vertical: MenuVerticalPolicy::Wrap,
        presentation: MenuPresentation {
            surface: MenuSurface::Generic,
            ..default()
        },
    }
}

/// A page whose list the progression panel draws in the large left window.
fn list_page(
    title: &str,
    rows: Vec<MenuProviderRow>,
    retain_root_backdrop: bool,
) -> MenuPageContent {
    MenuPageContent {
        presentation: MenuPresentation {
            surface: MenuSurface::FeatureOwned,
            retain_root_backdrop,
            counter: None,
            underlined_row: None,
            retain_route_root: false,
            untitled_list: false,
            sideways: None,
        },
        vertical: MenuVerticalPolicy::Clamp,
        ..page(title, rows)
    }
}

fn job_name(job: u8) -> String {
    ffxi_vocab::job_names::lookup(u16::from(job))
        .unwrap_or_default()
        .to_owned()
}

fn job_level(snap: &SceneSnapshot, job: u8) -> u8 {
    snap.job_levels.get(usize::from(job)).copied().unwrap_or(0)
}

/// The merit pages, published while Limit Breaker is held.
fn merit_pages(snap: &SceneSnapshot) -> Vec<(MenuPageId, MenuPageContent)> {
    let shut_off = snap
        .status_icons
        .iter()
        .any(|icon| MODE_SWITCH_SHUT_OFF_BY.contains(icon));
    let mode_switch = if shut_off {
        MenuRowAction::Domain(MeritAction::ModeShutOff.id())
    } else {
        MenuRowAction::OpenPage(MODE_SWITCH)
    };
    let menu = page(
        "Merit Points",
        vec![
            row(
                1,
                "Categories",
                MERIT_HELP,
                true,
                MenuRowAction::OpenPage(MERIT_CATEGORIES),
            ),
            row(2, "Mode Switch", "", true, mode_switch),
        ],
    );
    let mut categories: Vec<_> = CATEGORY_NAMES
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let action = if i == 0 {
                MenuRowAction::OpenPage(MERIT_HP_MP)
            } else {
                MenuRowAction::ReadOnly
            };
            row(10 + i as u64, *name, CATEGORY_HELP, true, action)
        })
        .collect();
    categories.extend((1..=JOB_COUNT).map(|job| {
        row(
            100 + u64::from(job),
            job_name(job),
            CATEGORY_HELP,
            true,
            MenuRowAction::ReadOnly,
        )
    }));
    let hp_mp = HP_MP_ROWS
        .iter()
        .enumerate()
        .map(|(i, (_, name, _))| {
            row(
                200 + i as u64,
                *name,
                CATEGORY_HELP,
                true,
                MenuRowAction::Domain(MeritAction::Select(i).id()),
            )
        })
        .collect();
    // The server mode underlines its row; it changes only after the 0x063 answer.
    let limit_mode = snap.progression.merit.is_some_and(|merit| merit.limit_mode);
    let mode = MenuPageContent {
        presentation: MenuPresentation {
            underlined_row: Some(MenuRowId(if limit_mode { 301 } else { 300 })),
            retain_route_root: false,
            ..default()
        },
        ..page(
            "Mode Switch",
            vec![
                row(
                    300,
                    "EXP",
                    EXP_HELP,
                    true,
                    MenuRowAction::Domain(MeritAction::Mode(false).id()),
                ),
                row(
                    301,
                    "Limit Points",
                    LIMIT_HELP,
                    true,
                    MenuRowAction::Domain(MeritAction::Mode(true).id()),
                ),
            ],
        )
    };
    vec![
        (MERIT_MENU, menu),
        (MERIT_CATEGORIES, list_page("Categories", categories, false)),
        (MERIT_HP_MP, list_page("Categories", hp_mp, false)),
        (MODE_SWITCH, mode),
    ]
}

/// Raise/Lower and its two questions for each HP/MP merit. `prompt_drawn`
/// tells that the shared Yes | No window draws the second question. Its page
/// is then feature-owned with a blank title, which leaves the help bar empty
/// as in the reference.
fn spend_pages(snap: &SceneSnapshot, prompt_drawn: bool) -> Vec<(MenuPageId, MenuPageContent)> {
    let mut pages = Vec::new();
    for merit in 0..HP_MP_ROWS.len() {
        let state = MeritState::of(snap, merit);
        let choices = Spend::ALL
            .into_iter()
            .map(|spend| {
                row(
                    spend.index() + 1,
                    spend.label(),
                    spend.help(),
                    state.allows(spend),
                    MenuRowAction::Domain(MeritAction::Ask(merit, spend).id()),
                )
            })
            .collect();
        pages.push((SpendPage::Choice(merit).id(), page("", choices)));
        for spend in Spend::ALL {
            let answers = |yes: MeritAction, no: MeritAction, help: &str| {
                vec![
                    row(1, "Yes", help, true, MenuRowAction::Domain(yes.id())),
                    row(2, "No", help, true, MenuRowAction::Domain(no.id())),
                ]
            };
            let confirm = MenuPageContent {
                vertical: MenuVerticalPolicy::Wrap,
                ..page(
                    "Commands",
                    answers(
                        MeritAction::ConfirmYes(merit, spend),
                        MeritAction::ConfirmNo(merit, spend),
                        spend.help(),
                    ),
                )
            };
            pages.push((SpendPage::Confirm(merit, spend).id(), confirm));
            let rows = answers(
                MeritAction::PromptYes(merit, spend),
                MeritAction::PromptNo(merit, spend),
                "",
            );
            let prompt = if prompt_drawn {
                MenuPageContent {
                    vertical: MenuVerticalPolicy::SideBySide,
                    presentation: MenuPresentation {
                        surface: MenuSurface::FeatureOwned,
                        ..default()
                    },
                    ..page("", rows)
                }
            } else {
                MenuPageContent {
                    vertical: MenuVerticalPolicy::Wrap,
                    ..page(&question(merit, spend, state.next_cost), rows)
                }
            };
            pages.push((SpendPage::Prompt(merit, spend).id(), prompt));
        }
    }
    pages
}

/// The job list of Job Points. A job below the Job Point level is dim.
fn job_pages(snap: &SceneSnapshot) -> Vec<(MenuPageId, MenuPageContent)> {
    let rows = (1..=JOB_COUNT)
        .map(|job| {
            row(
                400 + u64::from(job),
                job_name(job),
                JOB_HELP,
                job_level(snap, job) >= JOB_POINT_LEVEL,
                MenuRowAction::Domain(JobAction::Open(job).id()),
            )
        })
        .collect();
    vec![(JOB_LIST, list_page("Categories", rows, false))]
}

/// The side arrows on a Job Points page; see [`job_points::swap_side`].
pub(super) fn swap_side(stack: &mut MenuStack, memory: &mut SideCursor) -> bool {
    job_points::swap_side(stack, memory)
}

fn publish(
    scene: Option<Res<SceneState>>,
    input: Option<Res<ProviderMenuInputAvailable>>,
    prompt: Option<Res<YesNoPrompt>>,
    mode: Option<Res<InputMode>>,
    text: Res<JobPointText>,
    mut providers: ResMut<MenuProviders>,
) {
    let Some(snap) = scene
        .as_deref()
        .map(|scene| &scene.snapshot)
        .filter(|snap| input.is_some() && snap.stage == Stage::InZone)
    else {
        providers.clear_route(MenuRoute::Progression);
        return;
    };
    let mut pages = Vec::new();
    if merit_points_open(snap) {
        pages.extend(merit_pages(snap));
        pages.extend(spend_pages(snap, prompt.is_some()));
    }
    if job_points_open(snap) {
        pages.extend(job_pages(snap));
        pages.extend(job_points::pages(
            snap,
            &text.0,
            |job| job_level(snap, job) >= JOB_POINT_LEVEL,
            open_stack(mode.as_deref()),
            prompt.is_some(),
        ));
    }
    // An unchanged page keeps its key; clearing the route each frame gave every
    // page a new key and respawned the open list before it was drawn.
    let ids = [
        MERIT_MENU,
        MERIT_CATEGORIES,
        MERIT_HP_MP,
        MODE_SWITCH,
        JOB_LIST,
    ];
    for id in ids
        .into_iter()
        .chain(SpendPage::all().map(SpendPage::id))
        .chain(job_points::page_ids())
    {
        if !pages.iter().any(|(page, _)| *page == id) {
            providers.clear_page(MenuRoute::Progression, id);
        }
    }
    for (id, content) in pages {
        providers
            .publish_presented(MenuRoute::Progression, OWNER, id, content)
            .expect("Progression owns its pages");
    }
}

fn open_stack(mode: Option<&InputMode>) -> Option<&MenuStack> {
    match mode? {
        InputMode::Menu(stack) => Some(stack),
        _ => None,
    }
}

/// What one merit or job point action asks of the world beyond the menu stack.
#[derive(Debug, PartialEq)]
enum Effect {
    None,
    /// Print this errors entry.
    Refuse(u16),
    Send(AgentCommand),
}

/// Applies one merit action to the menu stack.
fn step(stack: &mut MenuStack, action: MeritAction, snap: &SceneSnapshot) -> Effect {
    let open = |stack: &mut MenuStack, page: SpendPage, cursor: usize| {
        stack.push(page.kind());
        if let Some(level) = stack.current_mut() {
            level.cursor = cursor;
        }
    };
    match action {
        MeritAction::ModeShutOff => return Effect::Refuse(UNDER_LEVEL_RESTRICTION),
        MeritAction::Select(_) if !snap.self_in_mog_house() => {
            return Effect::Refuse(OUTSIDE_MOG_HOUSE)
        }
        // A merit with neither action open does not open the menu.
        MeritAction::Select(merit) => {
            let state = MeritState::of(snap, merit);
            if Spend::ALL.into_iter().any(|spend| state.allows(spend)) {
                open(stack, SpendPage::Choice(merit), 0);
            }
        }
        // Each question opens on No.
        MeritAction::Ask(merit, spend) => open(stack, SpendPage::Confirm(merit, spend), 1),
        MeritAction::ConfirmYes(merit, spend) => {
            stack.pop();
            open(stack, SpendPage::Prompt(merit, spend), 1);
        }
        MeritAction::ConfirmNo(..) => {
            stack.pop();
        }
        MeritAction::PromptYes(merit, spend) => {
            return_to_list(stack);
            return Effect::Send(AgentCommand::SpendMerit {
                merit_id: HP_MP_ROWS[merit].0,
                raise: spend == Spend::Raise,
            });
        }
        MeritAction::PromptNo(..) => return_to_list(stack),
        MeritAction::Mode(limit) => return Effect::Send(AgentCommand::SetMeritMode { limit }),
    }
    Effect::None
}

/// Closes the spend pages above the merit list. The list keeps its cursor.
fn return_to_list(stack: &mut MenuStack) {
    while stack.current().is_some_and(|level| match level.kind {
        MenuKind::Provided {
            route: MenuRoute::Progression,
            page,
        } => SpendPage::of(page).is_some(),
        _ => false,
    }) {
        if !stack.pop() {
            break;
        }
    }
}

fn apply_actions(
    mut actions: MessageReader<ProviderMenuAction>,
    providers: Res<MenuProviders>,
    scene: Option<Res<SceneState>>,
    command: Option<Res<CommandTx>>,
    mut mode: Option<ResMut<InputMode>>,
    mut side: ResMut<SideCursor>,
    mut feedback: MessageWriter<CommandFeedbackEmitted>,
) {
    for action in actions.read() {
        if action.selection.projection.route != MenuRoute::Progression
            || providers.resolve(action.selection).is_err()
        {
            continue;
        }
        let (Some(scene), Some(InputMode::Menu(stack))) = (scene.as_deref(), mode.as_deref_mut())
        else {
            continue;
        };
        let effect = if let Some(action) = MeritAction::of(action.action) {
            step(stack, action, &scene.snapshot)
        } else if let Some(action) = JobAction::of(action.action) {
            // A job opens with both of its pages at the top.
            if matches!(action, JobAction::Open(_)) {
                side.forget();
            }
            job_points::step(stack, action, &scene.snapshot)
        } else {
            continue;
        };
        match effect {
            Effect::None => {}
            Effect::Refuse(entry) => {
                feedback.write(CommandFeedbackEmitted(CommandFeedback::game_message(
                    MessageResource::Errors,
                    entry,
                )));
            }
            Effect::Send(request) => {
                if let Some(command) = command.as_deref() {
                    if let Err(error) = command.0.try_send(request) {
                        tracing::warn!(%error, "point spend not queued");
                    }
                }
            }
        }
    }
}

/// Shows the open second question in the shared Yes | No window.
fn publish_prompt(
    mode: Option<Res<InputMode>>,
    scene: Option<Res<SceneState>>,
    text: Res<JobPointText>,
    prompt: Option<ResMut<YesNoPrompt>>,
) {
    let Some(mut prompt) = prompt else {
        return;
    };
    let job = open_stack(mode.as_deref())
        .zip(scene.as_deref())
        .and_then(|(stack, scene)| job_points::prompt(stack, &scene.snapshot, &text.0));
    let merit = mode.as_deref().and_then(|mode| {
        let InputMode::Menu(stack) = mode else {
            return None;
        };
        let level = stack.current()?;
        let MenuKind::Provided {
            route: MenuRoute::Progression,
            page,
        } = level.kind
        else {
            return None;
        };
        let SpendPage::Prompt(merit, spend) = SpendPage::of(page)? else {
            return None;
        };
        let state = MeritState::of(&scene.as_deref()?.snapshot, merit);
        Some((question(merit, spend, state.next_cost), level.cursor.min(1)))
    });
    match job.or(merit) {
        Some(want) => {
            if prompt.0.as_ref() != Some(&want) {
                prompt.0 = Some(want);
            }
        }
        None => {
            if shows_own_question(&prompt) {
                prompt.0 = None;
            }
        }
    }
}

fn counter(label: &str, value: String) -> (String, String) {
    (label.to_owned(), value)
}

/// The counters and description under the open page.
fn panel_for(snap: &SceneSnapshot, page: MenuPageId, cursor: usize) -> ProgressionPanelView {
    let merit = snap.progression.merit.unwrap_or_default();
    match page {
        MERIT_MENU | MODE_SWITCH => ProgressionPanelView {
            counters: vec![
                counter(
                    "Limit Points",
                    format!("{}/{LIMIT_POINTS_MAX}", merit.limit_points),
                ),
                counter(
                    "Merit Points",
                    format!("{}/{} P", merit.merit_points, merit.max_merit_points),
                ),
            ],
            description: Vec::new(),
            ..default()
        },
        MERIT_CATEGORIES | MERIT_HP_MP => {
            let description = if page == MERIT_HP_MP {
                let (_, name, help) = HP_MP_ROWS[cursor.min(HP_MP_ROWS.len() - 1)];
                vec![name.to_owned(), help.to_owned()]
            } else if cursor == 0 {
                vec![
                    CATEGORY_NAMES[0].to_owned(),
                    HP_MP_CATEGORY_HELP.to_owned(),
                    format!("Max. total ability increases: {COMBO_MAX}"),
                ]
            } else {
                vec![CATEGORY_NAMES.get(cursor).map_or_else(
                    || job_name(u8::try_from(cursor - CATEGORY_NAMES.len() + 1).unwrap_or(0)),
                    |name| (*name).to_owned(),
                )]
            };
            let states: Vec<_> = (0..HP_MP_ROWS.len())
                .map(|merit| MeritState::of(snap, merit))
                .collect();
            let combo: u32 = states.iter().map(|state| u32::from(state.level)).sum();
            let (values, dim_values) = if page == MERIT_HP_MP {
                states
                    .iter()
                    .map(|state| {
                        (
                            format!("{}  NEXT {} P", state.level, state.next_cost),
                            state.next_cost > state.balance,
                        )
                    })
                    .unzip()
            } else {
                (Vec::new(), Vec::new())
            };
            ProgressionPanelView {
                counters: vec![
                    counter("Merit Points", format!("{} P", merit.merit_points)),
                    counter("Combo Total/Max", format!("{combo}/{COMBO_MAX}")),
                ],
                description,
                list: true,
                menu: vec!["Categories".to_owned(), "Mode Switch".to_owned()],
                menu_cursor: 0,
                values,
                dim_values,
                ..default()
            }
        }
        JOB_LIST => {
            let job = u8::try_from(cursor + 1).unwrap_or(0);
            let points = snap
                .progression
                .job_points
                .as_ref()
                .and_then(|points| points.job(job))
                .copied()
                .unwrap_or_default();
            ProgressionPanelView {
                counters: vec![
                    counter(
                        "Capacity Points",
                        format!("{}/{CAPACITY_POINTS_MAX}", points.capacity_points),
                    ),
                    counter(
                        "Job Points",
                        format!("{}/{JOB_POINTS_MAX} P", points.job_points),
                    ),
                ],
                description: vec![job_name(job)],
                list: true,
                ..default()
            }
        }
        _ => ProgressionPanelView::default(),
    }
}

fn update_panel(
    mode: Option<Res<InputMode>>,
    scene: Option<Res<SceneState>>,
    text: Res<JobPointText>,
    mut panel: ResMut<ProgressionPanelView>,
) {
    let next = match (mode.as_deref(), scene.as_deref()) {
        (Some(InputMode::Menu(stack)), Some(scene)) => {
            job_points::panel(stack, &scene.snapshot, &text.0)
                .unwrap_or_else(|| panel_under(stack, &scene.snapshot))
        }
        _ => ProgressionPanelView::default(),
    };
    panel.set_if_neq(next);
}

/// The panel of the top Progression page. Spend pages above the merit list
/// keep the list drawn and take the place of its Merit menu.
fn panel_under(stack: &MenuStack, snap: &SceneSnapshot) -> ProgressionPanelView {
    for (above, level) in stack.levels.iter().rev().enumerate() {
        let MenuKind::Provided {
            route: MenuRoute::Progression,
            page,
        } = level.kind
        else {
            break;
        };
        if SpendPage::of(page).is_some() {
            continue;
        }
        let mut panel = panel_for(snap, page, level.cursor);
        if above > 0 {
            panel.menu.clear();
            panel.rows = HP_MP_ROWS
                .iter()
                .map(|(_, name, _)| (*name).to_owned())
                .collect();
            panel.levels_above = above;
        }
        return panel;
    }
    ProgressionPanelView::default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_snapshot::{JobPointBalance, JobPointValues, MeritLevel, MeritValues};

    fn snap_progression() -> kuluu_snapshot::ProgressionValues {
        kuluu_snapshot::ProgressionValues {
            merit: Some(MeritValues {
                can_use_merit: true,
                ..Default::default()
            }),
            job_points: Some(JobPointValues::default()),
            ..Default::default()
        }
    }

    fn snap() -> SceneSnapshot {
        let mut snap = SceneSnapshot {
            job_levels: vec![0; 23],
            ..Default::default()
        };
        snap.job_levels[1] = 99;
        snap.progression.merit = Some(MeritValues {
            limit_points: 0,
            merit_points: 30,
            max_merit_points: 30,
            can_use_merit: true,
            ..Default::default()
        });
        let mut jobs = vec![JobPointBalance::default(); 24];
        jobs[1].job_points = 500;
        snap.progression.job_points = Some(JobPointValues { access: true, jobs });
        snap
    }

    #[test]
    fn a_level_restriction_shuts_off_mode_switch() {
        for status in MODE_SWITCH_SHUT_OFF_BY {
            let mut restricted = snap();
            restricted.status_icons = vec![status];
            let pages = merit_pages(&restricted);
            let (_, menu) = pages.iter().find(|(id, _)| *id == MERIT_MENU).unwrap();
            assert_eq!(
                menu.rows[1].action,
                MenuRowAction::Domain(MeritAction::ModeShutOff.id())
            );
        }
        let id = MeritAction::ModeShutOff.id();
        assert_eq!(MeritAction::of(id), Some(MeritAction::ModeShutOff));
    }

    #[test]
    fn merit_pages_follow_the_observed_menu() {
        let pages = merit_pages(&snap());
        let labels = |id| -> Vec<String> {
            pages
                .iter()
                .find(|(page, _)| *page == id)
                .unwrap()
                .1
                .rows
                .iter()
                .map(|row| row.label.clone())
                .collect()
        };
        assert_eq!(labels(MERIT_MENU), ["Categories", "Mode Switch"]);
        assert_eq!(labels(MODE_SWITCH), ["EXP", "Limit Points"]);
        let vertical = |id| {
            pages
                .iter()
                .find(|(page, _)| *page == id)
                .unwrap()
                .1
                .vertical
        };
        for (id, expected) in [
            (MERIT_MENU, MenuVerticalPolicy::Wrap),
            (MODE_SWITCH, MenuVerticalPolicy::Wrap),
            (MERIT_CATEGORIES, MenuVerticalPolicy::Clamp),
            (MERIT_HP_MP, MenuVerticalPolicy::Clamp),
        ] {
            assert_eq!(vertical(id), expected, "{id:?}");
        }
        let categories = labels(MERIT_CATEGORIES);
        assert_eq!(&categories[..6], CATEGORY_NAMES);
        assert_eq!(categories[6], "Warrior");
        assert_eq!(categories.len(), 6 + usize::from(JOB_COUNT));
        assert_eq!(
            labels(MERIT_HP_MP),
            ["Max HP", "Max MP", "Maximum Merit Points"]
        );
    }

    #[test]
    fn leaving_the_game_closes_only_a_merit_question() {
        const OTHER_QUESTION: &str = "Other?";
        let mut app = App::new();
        app.init_resource::<MenuProviders>()
            .init_resource::<ProgressionPanelView>()
            .insert_resource(YesNoPrompt(Some((question(0, Spend::Raise, 1), 0))))
            .add_systems(Update, reset);
        app.update();
        assert_eq!(app.world().resource::<YesNoPrompt>().0, None);
        app.insert_resource(YesNoPrompt(Some((OTHER_QUESTION.to_owned(), 1))));
        app.update();
        assert_eq!(
            app.world().resource::<YesNoPrompt>().0,
            Some((OTHER_QUESTION.to_owned(), 1))
        );
    }

    #[test]
    fn republishing_unchanged_pages_keeps_the_projection_key() {
        let mut app = App::new();
        let mut snapshot = snap();
        snapshot.stage = Stage::InZone;
        let scene = SceneState {
            snapshot,
            ..Default::default()
        };
        app.insert_resource(scene)
            .init_resource::<ProviderMenuInputAvailable>()
            .init_resource::<MenuProviders>()
            .init_resource::<JobPointText>()
            .init_resource::<SideCursor>()
            .add_systems(Update, publish);
        app.world_mut()
            .resource_mut::<MenuProviders>()
            .register(MenuRoute::Progression, OWNER)
            .unwrap();
        let key = |app: &App| {
            app.world()
                .resource::<MenuProviders>()
                .projection(MenuRoute::Progression, MERIT_CATEGORIES)
                .map(|projection| projection.key)
        };
        app.update();
        let first = key(&app);
        assert!(first.is_some());
        app.update();
        assert_eq!(key(&app), first, "a new key each frame respawns the list");
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .progression
            .merit = None;
        app.update();
        assert!(key(&app).is_none(), "a lost unlock removes its pages");
    }

    #[test]
    fn merit_sub_pages_keep_the_categories_title() {
        let titles: Vec<_> = merit_pages(&snap())
            .into_iter()
            .filter(|(id, _)| *id == MERIT_CATEGORIES || *id == MERIT_HP_MP)
            .map(|(_, content)| content.title)
            .collect();
        assert_eq!(titles, ["Categories", "Categories"]);
        let hp_mp = merit_pages(&snap())
            .into_iter()
            .find(|(id, _)| *id == MERIT_HP_MP);
        let rows = hp_mp.unwrap().1.rows;
        assert!(rows.iter().all(|row| row.help == CATEGORY_HELP));
    }

    #[test]
    fn hp_mp_rows_describe_in_the_box_not_the_help_bar() {
        let panel = panel_for(&snap(), MERIT_HP_MP, 0);
        assert_eq!(panel.description[1], "Adjust your maximum HP by 10 points.");
    }

    #[test]
    fn job_list_dims_jobs_below_99() {
        let pages = job_pages(&snap());
        let rows = &pages[0].1.rows;
        assert!(rows[0].enabled && rows[0].label == "Warrior");
        assert!(rows[1..].iter().all(|row| !row.enabled));
    }

    #[test]
    fn counters_show_balances_and_zero_when_unreceived() {
        let panel = panel_for(&snap(), MERIT_MENU, 0);
        assert_eq!(panel.counters[1], ("Merit Points".into(), "30/30 P".into()));
        let panel = panel_for(&SceneSnapshot::default(), MERIT_MENU, 0);
        assert_eq!(panel.counters[0].1, "0/10000");
        let jobs = panel_for(&snap(), JOB_LIST, 0);
        assert_eq!(
            jobs.counters[0],
            ("Capacity Points".into(), "0/30000".into())
        );
        assert_eq!(jobs.counters[1].1, "500/500 P");
        assert_eq!(jobs.description, ["Warrior"]);
    }

    #[test]
    fn merit_lists_keep_the_merit_menu_drawn_and_job_points_does_not() {
        for page in [MERIT_CATEGORIES, MERIT_HP_MP] {
            let panel = panel_for(&snap(), page, 0);
            assert_eq!(panel.menu, ["Categories", "Mode Switch"]);
            assert_eq!(panel.menu_cursor, 0);
        }
        assert!(panel_for(&snap(), JOB_LIST, 0).menu.is_empty());
    }

    /// Inside the Mog House with Max HP at `level` and `balance` merit points.
    fn spend_snap(level: u8, next_cost: u8, balance: u8) -> SceneSnapshot {
        let mut snap = snap();
        snap.myroom = Some(kuluu_snapshot::MyRoom {
            model: 0,
            sub_map: 0,
        });
        snap.progression.merit.as_mut().unwrap().merit_points = balance;
        for (id, ..) in HP_MP_ROWS {
            snap.progression.set_merit_level(MeritLevel {
                id,
                next_cost: 1,
                level: 0,
            });
        }
        snap.progression.set_merit_level(MeritLevel {
            id: 0x40,
            next_cost,
            level,
        });
        snap
    }

    fn list_stack() -> MenuStack {
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Provided {
            route: MenuRoute::Progression,
            page: MERIT_HP_MP,
        });
        stack
    }

    fn top(stack: &MenuStack) -> (Option<SpendPage>, usize) {
        let level = stack.current().unwrap();
        let MenuKind::Provided { page, .. } = level.kind else {
            panic!("not a provided page");
        };
        (SpendPage::of(page), level.cursor)
    }

    #[test]
    fn raise_asks_twice_and_sends_only_after_the_second_yes() {
        let snap = spend_snap(0, 1, 30);
        let mut stack = list_stack();
        stack.current_mut().unwrap().cursor = 0;
        let raise = Spend::Raise;
        assert_eq!(
            step(&mut stack, MeritAction::Select(0), &snap),
            Effect::None
        );
        assert_eq!(top(&stack), (Some(SpendPage::Choice(0)), 0));
        assert_eq!(
            step(&mut stack, MeritAction::Ask(0, raise), &snap),
            Effect::None
        );
        assert_eq!(top(&stack), (Some(SpendPage::Confirm(0, raise)), 1));
        assert_eq!(
            step(&mut stack, MeritAction::ConfirmYes(0, raise), &snap),
            Effect::None
        );
        assert_eq!(top(&stack), (Some(SpendPage::Prompt(0, raise)), 1));
        assert_eq!(
            stack.levels.len(),
            4,
            "the second question replaces the first"
        );
        assert_eq!(
            step(&mut stack, MeritAction::PromptYes(0, raise), &snap),
            Effect::Send(AgentCommand::SpendMerit {
                merit_id: 0x40,
                raise: true
            })
        );
        assert_eq!(top(&stack), (None, 0), "back on the merit list");
    }

    #[test]
    fn no_answers_close_without_a_request() {
        let snap = spend_snap(1, 2, 30);
        let mut stack = list_stack();
        let lower = Spend::Lower;
        step(&mut stack, MeritAction::Select(0), &snap);
        step(&mut stack, MeritAction::Ask(0, lower), &snap);
        assert_eq!(
            step(&mut stack, MeritAction::ConfirmNo(0, lower), &snap),
            Effect::None
        );
        assert_eq!(top(&stack).0, Some(SpendPage::Choice(0)));
        step(&mut stack, MeritAction::Ask(0, lower), &snap);
        step(&mut stack, MeritAction::ConfirmYes(0, lower), &snap);
        assert_eq!(
            step(&mut stack, MeritAction::PromptNo(0, lower), &snap),
            Effect::None
        );
        assert_eq!(top(&stack).0, None);
    }

    #[test]
    fn enter_outside_refuses_and_without_points_does_nothing() {
        let mut snap = spend_snap(0, 1, 30);
        snap.myroom = None;
        let mut stack = list_stack();
        assert_eq!(
            step(&mut stack, MeritAction::Select(0), &snap),
            Effect::Refuse(OUTSIDE_MOG_HOUSE)
        );
        let snap = spend_snap(0, 1, 0);
        assert_eq!(
            step(&mut stack, MeritAction::Select(0), &snap),
            Effect::None
        );
        assert_eq!(stack.levels.len(), 2, "no menu opens at 0 P on level 0");
    }

    #[test]
    fn raise_dims_without_points_and_lower_dims_at_level_zero() {
        let enabled = |snap: &SceneSnapshot| -> Vec<bool> {
            let pages = spend_pages(snap, true);
            let choice = &pages
                .iter()
                .find(|(id, _)| *id == SpendPage::Choice(0).id())
                .unwrap()
                .1;
            choice.rows.iter().map(|row| row.enabled).collect()
        };
        assert_eq!(enabled(&spend_snap(0, 1, 30)), [true, false]);
        assert_eq!(enabled(&spend_snap(1, 2, 0)), [false, true]);
    }

    #[test]
    fn questions_and_help_match_the_reference_text() {
        assert_eq!(
            question(0, Spend::Raise, 1),
            "Use 1 merit point to raise your \"Max HP\" by one level?"
        );
        assert_eq!(
            question(0, Spend::Lower, 1),
            "Lower your \"Max HP\" by one level? The point(s) used to raise it will not be \
             reimbursed."
        );
        assert!(is_own_question(&question(1, Spend::Raise, 1)));
        assert!(is_own_question(&question(1, Spend::Lower, 1)));
        let pages = spend_pages(&spend_snap(0, 1, 30), true);
        let confirm = &pages
            .iter()
            .find(|(id, _)| *id == SpendPage::Confirm(0, Spend::Lower).id())
            .unwrap()
            .1;
        assert_eq!(confirm.title, "Commands");
        assert_eq!(confirm.rows[0].help, LOWER_HELP);
        let prompt = &pages
            .iter()
            .find(|(id, _)| *id == SpendPage::Prompt(0, Spend::Raise).id())
            .unwrap()
            .1;
        assert!(prompt.title.is_empty() && prompt.rows[0].help.is_empty());
    }

    #[test]
    fn page_and_action_ids_round_trip_without_collisions() {
        let pages: Vec<_> = SpendPage::all().collect();
        for page in &pages {
            assert_eq!(SpendPage::of(page.id()), Some(*page));
            assert!(![
                MERIT_MENU,
                MERIT_CATEGORIES,
                MERIT_HP_MP,
                MODE_SWITCH,
                JOB_LIST
            ]
            .contains(&page.id()));
        }
        assert_eq!(pages.len(), HP_MP_ROWS.len() * 5);
        let action = MeritAction::PromptNo(2, Spend::Lower);
        assert_eq!(MeritAction::of(action.id()), Some(action));
    }

    #[test]
    fn merit_values_show_level_and_cost_and_dim_past_the_balance() {
        let panel = panel_for(&spend_snap(1, 2, 0), MERIT_HP_MP, 0);
        assert_eq!(panel.values[0], "1  NEXT 2 P");
        assert_eq!(panel.dim_values, [true, true, true]);
        assert_eq!(panel.counters[1].1, "1/75");
        let panel = panel_for(&spend_snap(0, 1, 30), MERIT_HP_MP, 0);
        assert_eq!(panel.dim_values, [false, false, false]);
    }

    #[test]
    fn spend_pages_keep_the_list_and_replace_the_merit_menu() {
        let snap = spend_snap(0, 1, 30);
        let mut stack = list_stack();
        assert_eq!(panel_under(&stack, &snap).levels_above, 0);
        step(&mut stack, MeritAction::Select(0), &snap);
        step(&mut stack, MeritAction::Ask(0, Spend::Raise), &snap);
        let panel = panel_under(&stack, &snap);
        assert!(panel.list && panel.menu.is_empty());
        assert_eq!(panel.levels_above, 2);
        assert_eq!(panel.rows, ["Max HP", "Max MP", "Maximum Merit Points"]);
        assert_eq!(panel.description[0], "Max HP");
    }

    /// docs/status-gates-and-job-line-colour-paired-implement-1462-w38-20261222.json.
    #[test]
    fn merits_follow_the_merit_word_and_job_points_the_main_level() {
        let mut snap = SceneSnapshot::default();
        assert!(!merit_points_open(&snap) && !job_points_open(&snap));
        snap.progression = snap_progression();
        for (main_level, can_use_merit, job_points) in [
            (21, false, false),
            (75, true, false),
            (99, true, true),
            (99, false, true),
        ] {
            snap.received_clistatus_jobs = Some(kuluu_snapshot::CliStatusJobContext {
                main_job: 1,
                main_level,
                sub_job: 3,
                sub_level: main_level / 2,
            });
            snap.progression.merit.as_mut().unwrap().can_use_merit = can_use_merit;
            assert_eq!(merit_points_open(&snap), can_use_merit, "{main_level}");
            assert_eq!(job_points_open(&snap), job_points, "{main_level}");
        }
    }

    #[test]
    fn mode_switch_underlines_the_server_mode_and_sends_the_choice() {
        let mode_page = |snap: &SceneSnapshot| {
            merit_pages(snap)
                .into_iter()
                .find(|(id, _)| *id == MODE_SWITCH)
                .unwrap()
                .1
        };
        let mut snap = snap();
        let page = mode_page(&snap);
        assert_eq!(page.presentation.underlined_row, Some(MenuRowId(300)));
        snap.progression.merit.as_mut().unwrap().limit_mode = true;
        let page = mode_page(&snap);
        assert_eq!(page.presentation.underlined_row, Some(MenuRowId(301)));
        let MenuRowAction::Domain(id) = page.rows[0].action else {
            panic!("EXP is a domain action");
        };
        let mut stack = MenuStack::root();
        assert!(matches!(
            step(&mut stack, MeritAction::of(id).unwrap(), &snap),
            Effect::Send(AgentCommand::SetMeritMode { limit: false })
        ));
    }
}
