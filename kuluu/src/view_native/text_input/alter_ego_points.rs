//! Owns the Alter Ego Points windows behind the first row of Status > Trust
//! Ascension (`fp_cat`, `fp_cat2`, the Yes | No question and `fp_info`). The
//! Trust Ascension owner asks for them with [`OpenAlterEgoPoints`].
//!
//! The reference flows are in docs/trust-ascension-spend-research-20261202.md
//! and docs/survey-131d-w109-lock-trials-20261205.json. Names, descriptions,
//! caps, the NEXT label, the help lines and the question come from the install;
//! the balance, levels and costs from s2c 0x08E.

use bevy::prelude::*;
use ffxi_dat::alter_ego::{spend_question, AlterEgoCategory, AlterEgoGroup, AlterEgoTables};
use kuluu_render::audio_state::{SfxEvent, SystemSfxTable};
use kuluu_render::dat_root::SharedDatRoot;
use kuluu_render::hud::alter_ego_panel::{
    AlterEgoPanelSystems, AlterEgoPanelView, AlterEgoRow, Cell, CellTone, RowDetail,
};
use kuluu_render::hud::menu_navigation::{
    MenuActionId, MenuNavigationSet, MenuPageContent, MenuPageId, MenuPresentation, MenuProviderId,
    MenuProviderRow, MenuProviders, MenuRoute, MenuRowAction, MenuRowId, MenuSurface,
    MenuVerticalPolicy, ProviderMenuInputAvailable,
};
use kuluu_render::hud::status_panel::trust_ascension_open;
use kuluu_render::hud::status_text::StatusText;
use kuluu_render::hud::yes_no_prompt::YesNoPrompt;
use kuluu_render::{InputMode, MenuKind, MenuStack, SceneState};
use kuluu_session::state::AgentCommand;
use kuluu_snapshot::{AlterEgoValues, SceneSnapshot, Stage};

use super::provider_menu::{NativeProviderMenuSet, ProviderMenuAction};
use super::trust_ascension::{edit_allowed, OpenAlterEgoPoints};
use crate::view_native::command_feedback::CommandFeedbackEmitted;
use crate::view_native::command_surface::{CommandFeedback, MessageResource};
use crate::view_native::input::CommandTx;
use crate::view_native::AppPhase;

const OWNER: MenuProviderId = MenuProviderId("native-alter-ego");

/// The group list, `fp_cat`.
pub const ALTER_EGO_GROUPS: MenuPageId = MenuPageId(2);
const CATEGORY_PAGE_BASE: u64 = 10;
const PROMPT_PAGE_BASE: u64 = 100;

/// The help bar's title on both lists.
const LISTS_TITLE: &str = "Categories";
/// The title of the category list and of the balance box.
const POINTS_TITLE: &str = "Alter Ego Points";
/// 75.DAT help lines of the group list and of a category list.
const GROUPS_HELP: u16 = 1097;
const CATEGORIES_HELP: u16 = 1098;

/// The balance's fixed denominator, and the balance that highlights it.
const POINTS_MAX: u16 = 1000;

/// Entry of [`MessageResource::Errors`]: "That command cannot be used outside
/// of your Mog House."
const OUTSIDE_MOG_HOUSE: u16 = 178;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    /// Enter on the Alter Ego Points row.
    OpenGroups,
    /// Enter on a group row.
    OpenGroup(usize),
    /// Enter on a category row.
    Select(u16),
    Yes(u16),
    No,
}

impl Action {
    fn id(self) -> MenuActionId {
        MenuActionId(match self {
            Self::OpenGroups => 1,
            Self::No => 2,
            Self::OpenGroup(group) => 100 + group as u64,
            Self::Select(category) => 1000 + u64::from(category),
            Self::Yes(category) => 100_000 + u64::from(category),
        })
    }

    fn of(id: MenuActionId) -> Option<Self> {
        Some(match id.0 {
            1 => Self::OpenGroups,
            2 => Self::No,
            n @ 100..1000 => Self::OpenGroup((n - 100) as usize),
            n @ 1000..100_000 => Self::Select(u16::try_from(n - 1000).ok()?),
            n => Self::Yes(u16::try_from(n.checked_sub(100_000)?).ok()?),
        })
    }
}

fn category_page(group: usize) -> MenuPageId {
    MenuPageId(CATEGORY_PAGE_BASE + group as u64)
}

fn prompt_page(category: u16) -> MenuPageId {
    MenuPageId(PROMPT_PAGE_BASE + u64::from(category))
}

fn kind(page: MenuPageId) -> MenuKind {
    MenuKind::Provided {
        route: MenuRoute::AlterEgo,
        page,
    }
}

/// The install's tables; None until an install with them is chosen.
#[derive(Resource, Default)]
struct Tables(Option<AlterEgoTables>);

/// The question of the open Yes | No window. The reference keeps its text when
/// a new s2c 0x08E arrives under it.
#[derive(Resource, Default)]
struct OpenQuestion(Option<String>);

pub struct AlterEgoPointsPlugin;

impl Plugin for AlterEgoPointsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MenuProviders>();
        app.world_mut()
            .resource_mut::<MenuProviders>()
            .register(MenuRoute::AlterEgo, OWNER)
            .expect("Alter Ego Points requires one route owner");
        app.init_resource::<Tables>()
            .init_resource::<OpenQuestion>()
            .init_resource::<AlterEgoPanelView>()
            .add_message::<ProviderMenuAction>()
            .add_message::<CommandFeedbackEmitted>()
            .add_message::<SfxEvent>()
            .add_message::<OpenAlterEgoPoints>()
            .add_systems(
                Update,
                load_tables.run_if(resource_exists_and_changed::<SharedDatRoot>),
            )
            .add_systems(
                Update,
                (
                    publish.in_set(MenuNavigationSet::Providers),
                    (open_points, apply_actions)
                        .chain()
                        .in_set(NativeProviderMenuSet::Effects),
                    update_panel
                        .after(NativeProviderMenuSet::Effects)
                        .before(AlterEgoPanelSystems),
                    publish_prompt.after(NativeProviderMenuSet::Effects),
                )
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(OnExit(AppPhase::InGame), reset);
    }
}

fn load_tables(root: Res<SharedDatRoot>, mut tables: ResMut<Tables>) {
    tables.0 = root.get().and_then(|root| AlterEgoTables::load(root));
}

fn reset(
    mut providers: ResMut<MenuProviders>,
    mut view: ResMut<AlterEgoPanelView>,
    mut question: ResMut<OpenQuestion>,
    prompt: Option<ResMut<YesNoPrompt>>,
) {
    providers.clear_route(MenuRoute::AlterEgo);
    view.set_if_neq(AlterEgoPanelView::default());
    if let Some(mut prompt) = prompt.filter(|prompt| shows(prompt, &question)) {
        prompt.0 = None;
    }
    question.0 = None;
}

/// Whether the Yes | No window shows this owner's question.
fn shows(prompt: &YesNoPrompt, question: &OpenQuestion) -> bool {
    matches!((&prompt.0, &question.0), (Some((shown, _)), Some(own)) if shown == own)
}

/// What one category looks like and whether Enter spends on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CategoryState {
    /// None until an s2c 0x08E arrives.
    table: Option<(u8, u16, u16)>,
    edit_allowed: bool,
    cap: u8,
}

impl CategoryState {
    fn of(snap: &SceneSnapshot, category: &AlterEgoCategory) -> Self {
        let id = usize::from(category.id);
        let table = snap.progression.alter_ego.and_then(|values| {
            Some((
                *values.upgrades.get(id)?,
                *values.costs.get(id)?,
                values.points,
            ))
        });
        Self {
            table,
            edit_allowed: edit_allowed(snap),
            cap: category.cap,
        }
    }

    fn level(self) -> u8 {
        self.table.map_or(0, |(level, _, _)| level)
    }

    fn maxed(self) -> bool {
        self.table.is_some_and(|_| self.level() >= self.cap)
    }

    /// Enter asks the question: a received, unmaxed, affordable category.
    fn allows_spend(self) -> bool {
        !self.maxed() && self.table.is_some_and(|(_, cost, points)| points >= cost)
    }

    fn row(self, category: &AlterEgoCategory, next_label: &str) -> AlterEgoRow {
        let cell = |text: String, tone| Cell { text, tone };
        let live = self.edit_allowed && self.table.is_some();
        let base = if live {
            CellTone::Normal
        } else {
            CellTone::Dim
        };
        let value = if live && self.maxed() {
            CellTone::Highlight
        } else {
            base
        };
        let cost = self
            .table
            .filter(|_| live && !self.maxed())
            .map(|(_, cost, points)| {
                let tone = if points >= cost {
                    CellTone::Normal
                } else {
                    CellTone::Dim
                };
                cell(format!("{next_label} {cost} P"), tone)
            });
        AlterEgoRow {
            name: cell(category.name.clone(), base),
            level: Some(cell(self.level().to_string(), value)),
            cap: Some(cell(format!("/{}", self.cap), value)),
            cost,
        }
    }
}

fn balance(values: Option<AlterEgoValues>) -> Cell {
    let points = values.map_or(0, |values| values.points);
    Cell {
        text: format!("{points}/{POINTS_MAX}"),
        tone: if points >= POINTS_MAX {
            CellTone::Highlight
        } else {
            CellTone::Normal
        },
    }
}

fn row(
    id: u64,
    label: impl Into<String>,
    help: impl Into<String>,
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

/// A page whose list the alter ego panel draws.
fn owned_page(rows: Vec<MenuProviderRow>) -> MenuPageContent {
    MenuPageContent {
        title: LISTS_TITLE.into(),
        rows,
        vertical: MenuVerticalPolicy::Clamp,
        presentation: MenuPresentation {
            surface: MenuSurface::FeatureOwned,
            // Trust Ascension's rows stay drawn beside these windows.
            retain_route_root: true,
            ..default()
        },
    }
}

/// One help line serves every row of a list; the description box names the row.
fn group_page(tables: &AlterEgoTables, help: &str) -> MenuPageContent {
    owned_page(
        tables
            .groups
            .iter()
            .enumerate()
            .map(|(i, group)| {
                row(
                    u64::from(group.id),
                    group.name.as_str(),
                    help,
                    true,
                    MenuRowAction::Domain(Action::OpenGroup(i).id()),
                )
            })
            .collect(),
    )
}

/// Every category row takes Enter; [`step`] decides what it does.
fn categories_page(group: &AlterEgoGroup, help: &str) -> MenuPageContent {
    owned_page(
        group
            .categories
            .iter()
            .map(|category| {
                row(
                    u64::from(category.id),
                    category.name.as_str(),
                    help,
                    true,
                    MenuRowAction::Domain(Action::Select(category.id).id()),
                )
            })
            .collect(),
    )
}

/// The Yes | No page of one category. `prompt_drawn` tells that the shared
/// window draws the question.
fn question_page(category: u16, question: &str, prompt_drawn: bool) -> MenuPageContent {
    let rows = vec![
        row(
            1,
            "Yes",
            "",
            true,
            MenuRowAction::Domain(Action::Yes(category).id()),
        ),
        row(2, "No", "", true, MenuRowAction::Domain(Action::No.id())),
    ];
    if prompt_drawn {
        MenuPageContent {
            title: String::new(),
            vertical: MenuVerticalPolicy::SideBySide,
            ..owned_page(rows)
        }
    } else {
        MenuPageContent {
            title: question.into(),
            rows,
            vertical: MenuVerticalPolicy::Wrap,
            presentation: MenuPresentation::default(),
        }
    }
}

fn publish(
    scene: Option<Res<SceneState>>,
    input: Option<Res<ProviderMenuInputAvailable>>,
    tables: Res<Tables>,
    question: Res<OpenQuestion>,
    prompt: Option<Res<YesNoPrompt>>,
    status_text: Option<Res<StatusText>>,
    mut providers: ResMut<MenuProviders>,
) {
    let open = scene.as_deref().is_some_and(|scene| {
        let snap = &scene.snapshot;
        input.is_some() && snap.stage == Stage::InZone && trust_ascension_open(snap)
    });
    if !open {
        providers.clear_route(MenuRoute::AlterEgo);
        return;
    }
    let help = |line| {
        status_text
            .as_deref()
            .and_then(|text| text.help.get(line))
            .unwrap_or_default()
    };
    let mut pages = Vec::new();
    if let Some(tables) = &tables.0 {
        pages.push((ALTER_EGO_GROUPS, group_page(tables, help(GROUPS_HELP))));
        for (i, group) in tables.groups.iter().enumerate() {
            pages.push((
                category_page(i),
                categories_page(group, help(CATEGORIES_HELP)),
            ));
            for category in &group.categories {
                let text = question.0.as_deref().unwrap_or_default();
                pages.push((
                    prompt_page(category.id),
                    question_page(category.id, text, prompt.is_some()),
                ));
            }
        }
    }
    for (id, content) in pages {
        providers
            .publish_presented(MenuRoute::AlterEgo, OWNER, id, content)
            .expect("Alter Ego Points owns its pages");
    }
}

/// What one action asks of the world beyond the menu stack.
#[derive(Debug, PartialEq)]
enum Effect {
    None,
    /// Enter on a category where nothing can be changed.
    Refuse,
    Send(AgentCommand),
}

/// Applies one action to the menu stack.
fn step(
    stack: &mut MenuStack,
    action: Action,
    snap: &SceneSnapshot,
    tables: &AlterEgoTables,
    question: &mut OpenQuestion,
) -> Effect {
    // Each list asks for the table when it opens and none has arrived.
    let request = || match snap.progression.alter_ego {
        None => Effect::Send(AgentCommand::RequestAlterEgoPoints),
        Some(_) => Effect::None,
    };
    match action {
        Action::OpenGroups => {
            stack.push(kind(ALTER_EGO_GROUPS));
            return request();
        }
        Action::OpenGroup(group) => {
            stack.push(kind(category_page(group)));
            return request();
        }
        Action::Select(_) if !edit_allowed(snap) => return Effect::Refuse,
        Action::Select(id) => {
            let Some(category) = tables.category(id) else {
                return Effect::None;
            };
            let state = CategoryState::of(snap, category);
            let cost = state.table.map(|(_, cost, _)| cost);
            let Some(text) = cost
                .filter(|_| state.allows_spend())
                .and_then(|cost| spend_question(&tables.question, cost, &category.name))
            else {
                return Effect::None;
            };
            question.0 = Some(text);
            stack.push(kind(prompt_page(id)));
            // The question opens on No.
            if let Some(level) = stack.current_mut() {
                level.cursor = 1;
            }
        }
        Action::Yes(category) => {
            stack.pop();
            return Effect::Send(AgentCommand::SpendAlterEgoPoint { category });
        }
        Action::No => {
            stack.pop();
        }
    }
    Effect::None
}

/// Row 1 of Trust Ascension: the group list, and the table it needs.
fn open_points(
    mut opens: MessageReader<OpenAlterEgoPoints>,
    scene: Option<Res<SceneState>>,
    (tables, mut question): (Res<Tables>, ResMut<OpenQuestion>),
    command: Option<Res<CommandTx>>,
    mut mode: Option<ResMut<InputMode>>,
) {
    for _ in opens.read() {
        let (Some(scene), Some(tables), Some(InputMode::Menu(stack))) =
            (scene.as_deref(), tables.0.as_ref(), mode.as_deref_mut())
        else {
            continue;
        };
        if let Effect::Send(request) = step(
            stack,
            Action::OpenGroups,
            &scene.snapshot,
            tables,
            &mut question,
        ) {
            send(command.as_deref(), request);
        }
    }
}

fn send(command: Option<&CommandTx>, request: AgentCommand) {
    if let Some(command) = command {
        if let Err(error) = command.0.try_send(request) {
            tracing::warn!(%error, "alter ego request not queued");
        }
    }
}

fn apply_actions(
    mut actions: MessageReader<ProviderMenuAction>,
    providers: Res<MenuProviders>,
    scene: Option<Res<SceneState>>,
    (tables, mut question): (Res<Tables>, ResMut<OpenQuestion>),
    command: Option<Res<CommandTx>>,
    mut mode: Option<ResMut<InputMode>>,
    sounds: Option<Res<SystemSfxTable>>,
    (mut sfx, mut feedback): (
        MessageWriter<SfxEvent>,
        MessageWriter<CommandFeedbackEmitted>,
    ),
) {
    for action in actions.read() {
        if action.selection.projection.route != MenuRoute::AlterEgo
            || providers.resolve(action.selection).is_err()
        {
            continue;
        }
        let (Some(action), Some(scene), Some(tables), Some(InputMode::Menu(stack))) = (
            Action::of(action.action),
            scene.as_deref(),
            tables.0.as_ref(),
            mode.as_deref_mut(),
        ) else {
            continue;
        };
        match step(stack, action, &scene.snapshot, tables, &mut question) {
            Effect::None => {}
            Effect::Refuse => {
                feedback.write(CommandFeedbackEmitted(CommandFeedback::game_message(
                    MessageResource::Errors,
                    OUTSIDE_MOG_HOUSE,
                )));
                if let Some(se_id) = sounds.as_deref().and_then(|table| table.ui_menu_error) {
                    sfx.write(SfxEvent::new(se_id));
                }
            }
            Effect::Send(request) => send(command.as_deref(), request),
        }
    }
}

/// Shows the open question in the shared Yes | No window.
fn publish_prompt(
    mode: Option<Res<InputMode>>,
    question: Res<OpenQuestion>,
    prompt: Option<ResMut<YesNoPrompt>>,
) {
    let Some(mut prompt) = prompt else {
        return;
    };
    let open = mode.as_deref().and_then(|mode| {
        let InputMode::Menu(stack) = mode else {
            return None;
        };
        let level = stack.current()?;
        let MenuKind::Provided {
            route: MenuRoute::AlterEgo,
            page,
        } = level.kind
        else {
            return None;
        };
        (page.0 >= PROMPT_PAGE_BASE).then_some(level.cursor.min(1))
    });
    match open.zip(question.0.clone()) {
        Some((cursor, text)) => {
            let want = Some((text, cursor));
            if prompt.0 != want {
                prompt.0 = want;
            }
        }
        None => {
            if shows(&prompt, &question) {
                prompt.0 = None;
            }
        }
    }
}

/// The list the open menu levels show: the topmost group or category list.
fn view_for(stack: &MenuStack, snap: &SceneSnapshot, tables: &AlterEgoTables) -> AlterEgoPanelView {
    let list = stack.levels.iter().rev().find_map(|level| {
        let MenuKind::Provided {
            route: MenuRoute::AlterEgo,
            page,
        } = level.kind
        else {
            return None;
        };
        let detail = |name: &str, description: &str| RowDetail {
            name: name.into(),
            description: description.into(),
        };
        let view = if page == ALTER_EGO_GROUPS {
            AlterEgoPanelView {
                rows: tables
                    .groups
                    .iter()
                    .map(|group| AlterEgoRow {
                        name: Cell {
                            text: group.name.clone(),
                            tone: CellTone::Normal,
                        },
                        ..default()
                    })
                    .collect(),
                detail: tables
                    .groups
                    .get(level.cursor)
                    .map(|group| detail(&group.name, &group.description))
                    .unwrap_or_default(),
                ..default()
            }
        } else {
            let group = page.0.checked_sub(CATEGORY_PAGE_BASE)?;
            let group = tables.groups.get(usize::try_from(group).ok()?)?;
            AlterEgoPanelView {
                rows: group
                    .categories
                    .iter()
                    .map(|category| {
                        CategoryState::of(snap, category).row(category, &tables.next_label)
                    })
                    .collect(),
                heading: Some(POINTS_TITLE.into()),
                detail: group
                    .categories
                    .get(level.cursor)
                    .map(|category| detail(&category.name, &category.description))
                    .unwrap_or_default(),
                ..default()
            }
        };
        Some(AlterEgoPanelView {
            cursor: level.cursor,
            ..view
        })
    });
    let Some(view) = list else {
        return AlterEgoPanelView::default();
    };
    AlterEgoPanelView {
        balance_heading: POINTS_TITLE.into(),
        balance: balance(snap.progression.alter_ego),
        ..view
    }
}

fn update_panel(
    mode: Option<Res<InputMode>>,
    scene: Option<Res<SceneState>>,
    tables: Res<Tables>,
    mut view: ResMut<AlterEgoPanelView>,
) {
    let next = match (mode.as_deref(), scene.as_deref(), tables.0.as_ref()) {
        (Some(InputMode::Menu(stack)), Some(scene), Some(tables))
            if scene.snapshot.stage == Stage::InZone =>
        {
            view_for(stack, &scene.snapshot, tables)
        }
        _ => AlterEgoPanelView::default(),
    };
    view.set_if_neq(next);
}

#[cfg(test)]
mod tests;
