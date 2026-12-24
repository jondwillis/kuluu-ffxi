//! The Customization row a monipulator's main menu has in place of Equipment,
//! its submenu, the Species, Faculties and Naming lists, the instinct grid
//! model and the own nameplate.
//! Rows, help lines and order are in docs/monstrosity-research-20261202.md and
//! Bead kuluu-next-f6s0.27.23. The choices are applied by
//! [`super::monstrosity_edit`].
//!
//! The Species, instinct and word lists draw beside the status panel through
//! [`kuluu_render::hud::monster_list`]; the submenus stay in the menu column.
//! The two Faculties filter rows open the windows of
//! [`super::monstrosity_filter`]. The filters and Naming are in
//! docs/monstrosity-naming-and-faculties-filters-reference-implement-084c-w77-20261224.json.

use bevy::prelude::*;
use ffxi_dat::monipulator::{
    monster_name, open_name_words, open_species_order, MonipulatorTable, VARIANT_BASE,
};
use ffxi_proto::monstrosity::{INSTINCT_ITEM_BASE, SPECIES_ITEM_BASE};
use kuluu_render::hud::command_menu::CommandMenuContextSet;
use kuluu_render::hud::menu::DynamicMenu;
use kuluu_render::hud::menu_navigation::{
    MenuActionId, MenuNavigationSet, MenuPageContent, MenuPageId, MenuPresentation, MenuProviderId,
    MenuProviderRow, MenuProviders, MenuRoute, MenuRowAction, MenuRowId, MenuSurface,
    MenuVerticalPolicy, ProviderMenuInputAvailable,
};
use kuluu_render::hud::monster_grid::{MonsterGrid, MonsterGridModel};
use kuluu_render::hud::monster_list::{
    MonsterDetail, MonsterList, MonsterListModel, MonsterListRow, MONSTER_LIST_ROWS,
};
use kuluu_render::hud::status_text::StatusText;
use kuluu_render::nameplate_marker::OwnNameplateText;
use kuluu_render::{InputMode, MenuKind, SceneState};
use kuluu_snapshot::{MonsterRoster, SceneSnapshot, Stage};

use super::monstrosity_edit::{
    cost_limit, InstinctData, MonsterEdit, FERETORY_ZONE, REMOVE_ALL_ACTION,
};
use super::monstrosity_filter::InstinctFilter;
use crate::view_native::{AppPhase, DatRootRes};

const OWNER: MenuProviderId = MenuProviderId("native-monstrosity-customization");

pub const SPECIES_PAGE: MenuPageId = MenuPageId(1);
pub const FACULTIES_PAGE: MenuPageId = MenuPageId(2);
/// The "Remove all?" question of the Faculties list.
pub const REMOVE_ALL_PAGE: MenuPageId = MenuPageId(3);
/// The "Descriptor 1", "Descriptor 2" submenu of Naming.
pub const NAMING_PAGE: MenuPageId = MenuPageId(4);
/// The word list of each descriptor.
pub const DESCRIPTOR_PAGES: [MenuPageId; 2] = [MenuPageId(5), MenuPageId(6)];

const SPECIES_ROW: MenuRowId = MenuRowId(1);
const FACULTIES_ROW: MenuRowId = MenuRowId(2);
const NAMING_ROW: MenuRowId = MenuRowId(3);
/// Instinct rows use their value as row and action id, so the other rows of
/// the Faculties list are above every value.
pub const TYPE_FILTER_ACTION: MenuActionId = MenuActionId(0x1000);
pub const COST_FILTER_ACTION: MenuActionId = MenuActionId(0x1001);
const TYPE_ROW: MenuRowId = MenuRowId(0x1000);
const COST_ROW: MenuRowId = MenuRowId(0x1001);
const REMOVE_ALL_ROW: MenuRowId = MenuRowId(0x1002);
const YES_ROW: MenuRowId = MenuRowId(1);
const NO_ROW: MenuRowId = MenuRowId(2);

/// DAT 55651 entries: the help of Species, Faculties and Naming, and of the
/// family filter row.
const SPECIES_HELP: u16 = 701;
const FACULTIES_HELP: u16 = 702;
const NAMING_HELP: u16 = 703;
const FILTER_HELP: u16 = 707;
const COST_FILTER_HELP: u16 = 808;
/// Species code 0 is never listed, so the filter row can use its id.
const FILTER_ROW: MenuRowId = MenuRowId(0);

pub struct MonstrosityCustomizationPlugin;

impl Plugin for MonstrosityCustomizationPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MenuProviders>();
        app.world_mut()
            .resource_mut::<MenuProviders>()
            .register(MenuRoute::Customization, OWNER)
            .expect("Customization requires one route owner");
        app.init_resource::<SpeciesData>()
            .init_resource::<InstinctData>()
            .init_resource::<MonsterEdit>()
            .init_resource::<InstinctFilter>()
            .init_resource::<MonsterGrid>()
            .init_resource::<WordCursor>()
            .init_resource::<PageOpen>()
            .init_resource::<MonsterList>()
            .init_resource::<OwnNameplateText>()
            .add_systems(
                Update,
                load_species.run_if(resource_exists_and_changed::<DatRootRes>),
            )
            .add_systems(
                Update,
                (
                    project_root_rows.in_set(CommandMenuContextSet),
                    publish.in_set(MenuNavigationSet::Providers),
                    (
                        project_grid,
                        sync_set_rows,
                        sync_word_cursor,
                        sync_page_open,
                        project_list
                            .after(sync_set_rows)
                            .after(sync_word_cursor)
                            .after(sync_page_open),
                        project_nameplate,
                    )
                        .after(super::provider_menu::NativeProviderMenuSet::Effects),
                )
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(OnExit(AppPhase::InGame), reset);
    }
}

/// The install's species records and list order. Empty without an install.
#[derive(Resource, Default)]
struct SpeciesData {
    table: MonipulatorTable,
    order: Vec<u16>,
    words: Vec<String>,
}

fn load_species(root: Res<DatRootRes>, mut data: ResMut<SpeciesData>) {
    let root = root.get().map(|root| &**root);
    data.table = root.and_then(MonipulatorTable::open).unwrap_or_default();
    data.order = root.and_then(open_species_order).unwrap_or_default();
    data.words = root.and_then(open_name_words).unwrap_or_default();
}

/// A cursor and scroll position: the one the two word lists share, or the
/// Species list's.
#[derive(Resource, Default, Debug, PartialEq, Eq)]
struct WordCursor {
    cursor: usize,
    start: usize,
    /// The list on top last frame.
    page: Option<MenuPageId>,
}

impl WordCursor {
    /// Follows the menu cursor. A step past the window scrolls one row; a jump
    /// of a whole window moves the window with it, so the cursor keeps its
    /// screen row.
    fn follow(&mut self, cursor: usize, total: usize) {
        let rows = usize::from(MONSTER_LIST_ROWS);
        let jumped = cursor.abs_diff(self.cursor) == rows
            && !(self.start..self.start + rows).contains(&cursor);
        if jumped {
            self.start = if cursor > self.cursor {
                self.start + rows
            } else {
                self.start.saturating_sub(rows)
            };
        }
        self.start = self
            .start
            .min(cursor)
            .max((cursor + 1).saturating_sub(rows))
            .min(total.saturating_sub(rows));
        self.cursor = cursor;
    }
}

fn sync_word_cursor(
    providers: Res<MenuProviders>,
    mode: Option<ResMut<InputMode>>,
    dynamic: Option<ResMut<DynamicMenu>>,
    mut words: ResMut<WordCursor>,
) {
    let (Some(mut mode), Some(mut dynamic)) = (mode, dynamic) else {
        return;
    };
    let top = match &*mode {
        InputMode::Menu(stack) => stack.current().and_then(|level| match level.kind {
            MenuKind::Provided {
                route: MenuRoute::Customization,
                page,
            } if DESCRIPTOR_PAGES.contains(&page) => Some((page, level.cursor)),
            _ => None,
        }),
        _ => None,
    };
    let Some((page, cursor)) = top else {
        if !customization_on_stack(&mode) {
            *words = WordCursor::default();
        }
        words.page = None;
        return;
    };
    let total = providers
        .projection(MenuRoute::Customization, page)
        .map_or(0, |projection| projection.rows.len());
    if words.page != Some(page) {
        words.page = Some(page);
        if let InputMode::Menu(stack) = &mut *mode {
            if let Some(level) = stack.current_mut() {
                level.cursor = words.cursor;
            }
        }
    } else if words.cursor != cursor {
        words.follow(cursor, total);
    }
    if dynamic.paged_start != words.start {
        dynamic.paged_start = words.start;
    }
}

/// The page on top that sets its own first cursor, and the scroll positions of
/// the Species and instinct lists.
#[derive(Resource, Default, Debug, PartialEq, Eq)]
struct PageOpen {
    page: Option<MenuPageId>,
    species: WordCursor,
    faculties: WordCursor,
}

/// The Species list opens on the current species, drawn as its first row, and
/// "Remove all?" opens on No.
fn sync_page_open(
    scene: Option<Res<SceneState>>,
    providers: Res<MenuProviders>,
    mode: Option<ResMut<InputMode>>,
    dynamic: Option<ResMut<DynamicMenu>>,
    mut open: ResMut<PageOpen>,
) {
    let (Some(mut mode), Some(mut dynamic)) = (mode, dynamic) else {
        return;
    };
    let top = match &*mode {
        InputMode::Menu(stack) => stack.current().and_then(|level| match level.kind {
            MenuKind::Provided {
                route: MenuRoute::Customization,
                page,
            } if [SPECIES_PAGE, FACULTIES_PAGE, REMOVE_ALL_PAGE].contains(&page) => {
                Some((page, level.cursor))
            }
            _ => None,
        }),
        _ => None,
    };
    if !customization_on_stack(&mode) {
        open.faculties = WordCursor::default();
    }
    let Some((page, mut cursor)) = top else {
        open.page = None;
        return;
    };
    let Some(projection) = providers.projection(MenuRoute::Customization, page) else {
        return;
    };
    let opened = open.page != Some(page);
    if opened {
        open.page = Some(page);
        let first = match page {
            REMOVE_ALL_PAGE => Some(NO_ROW),
            SPECIES_PAGE => scene
                .as_deref()
                .and_then(|scene| scene.snapshot.monster_roster.as_ref())
                .map(|roster| MenuRowId(u64::from(roster.species))),
            _ => None,
        };
        let found = first.and_then(|id| projection.rows.iter().position(|row| row.id == id));
        if let (Some(index), InputMode::Menu(stack)) = (found, &mut *mode) {
            if let Some(level) = stack.current_mut() {
                level.cursor = index;
                cursor = index;
            }
        }
    }
    let total = projection.rows.len();
    if page == FACULTIES_PAGE {
        // A filter can shorten the list under an unmoved cursor.
        open.faculties.follow(cursor, total);
    }
    if page != SPECIES_PAGE {
        return;
    }
    if opened {
        open.species = WordCursor {
            cursor,
            start: cursor.min(total.saturating_sub(usize::from(MONSTER_LIST_ROWS))),
            page: None,
        };
    } else if open.species.cursor != cursor {
        open.species.follow(cursor, total);
    }
    if dynamic.paged_start != open.species.start {
        dynamic.paged_start = open.species.start;
    }
}

/// The list beside the status panel: its page, its cursor when it has the
/// focus, and the opened row of the submenu kept beside a word list.
fn shown_list(mode: &InputMode) -> Option<(MenuPageId, Option<usize>, Option<usize>)> {
    let InputMode::Menu(stack) = mode else {
        return None;
    };
    let level = |depth: usize| {
        let level = stack.levels.len().checked_sub(depth + 1)?;
        let level = &stack.levels[level];
        match level.kind {
            MenuKind::Provided {
                route: MenuRoute::Customization,
                page,
            } => Some((page, level.cursor)),
            _ => None,
        }
    };
    let (page, cursor) = level(0)?;
    match page {
        SPECIES_PAGE | FACULTIES_PAGE => Some((page, Some(cursor), None)),
        // The instinct list stays drawn under the question.
        REMOVE_ALL_PAGE => Some((level(1)?.0, None, None)),
        // The submenu previews the list of the row under its cursor.
        NAMING_PAGE => Some((*DESCRIPTOR_PAGES.get(cursor)?, None, None)),
        page if DESCRIPTOR_PAGES.contains(&page) => {
            Some((page, Some(cursor), level(1).map(|(_, opened)| opened)))
        }
        _ => None,
    }
}

/// The rows in view of `page`, from `start`.
fn list_model(
    providers: &MenuProviders,
    dynamic: &DynamicMenu,
    records: &InstinctData,
    (page, cursor, opened): (MenuPageId, Option<usize>, Option<usize>),
    start: usize,
) -> Option<MonsterListModel> {
    let route = MenuRoute::Customization;
    let projection = providers.projection(route, page)?;
    let at = |id| (route, page, id);
    let rows = projection
        .rows
        .iter()
        .skip(start)
        .take(usize::from(MONSTER_LIST_ROWS))
        .map(|row| MonsterListRow {
            id: row.id,
            label: row.label.clone(),
            note: row.note.clone(),
            enabled: row.enabled,
            set: dynamic.set_rows.contains(&at(row.id)),
            icon: dynamic
                .row_icons
                .iter()
                .find(|&&(route, page, id, _)| (route, page, id) == at(row.id))
                .map(|&(.., item)| item),
        })
        .collect();
    let detail = (page == FACULTIES_PAGE).then(|| {
        cursor
            .and_then(|cursor| projection.rows.get(cursor))
            .and_then(|row| {
                records
                    .records
                    .iter()
                    .find(|record| u64::from(record.value) == row.id.0)
            })
            .map_or_else(MonsterDetail::default, |record| MonsterDetail {
                item: INSTINCT_ITEM_BASE.checked_add(record.value),
                text: record.panel_text(),
            })
    });
    let submenu = opened.and_then(|opened| {
        let rows = &providers.projection(route, NAMING_PAGE)?.rows;
        Some((rows.iter().map(|row| row.label.clone()).collect(), opened))
    });
    Some(MonsterListModel {
        projection: projection.key,
        rows,
        cursor: cursor.and_then(|cursor| cursor.checked_sub(start)),
        detail,
        submenu,
    })
}

fn project_list(
    providers: Res<MenuProviders>,
    mode: Option<Res<InputMode>>,
    dynamic: Option<Res<DynamicMenu>>,
    records: Res<InstinctData>,
    words: Res<WordCursor>,
    open: Res<PageOpen>,
    mut list: ResMut<MonsterList>,
) {
    let model = mode.zip(dynamic).and_then(|(mode, dynamic)| {
        let shown = shown_list(&mode)?;
        let start = match shown.0 {
            SPECIES_PAGE => open.species.start,
            FACULTIES_PAGE => open.faculties.start,
            _ => words.start,
        };
        list_model(&providers, &dynamic, &records, shown, start)
    });
    if list.0 != model {
        list.0 = model;
    }
}

/// A monipulator's own nameplate reads its words and species.
fn project_nameplate(
    scene: Option<Res<SceneState>>,
    data: Res<SpeciesData>,
    mut plate: ResMut<OwnNameplateText>,
) {
    let text = scene.and_then(|scene| {
        let snapshot = &scene.snapshot;
        let monster = snapshot
            .self_monster
            .filter(|_| snapshot.is_monipulator())?;
        let species = data.table.species(monster.species)?;
        Some(monster_name(
            &data.words,
            monster.name_tokens,
            &species.name,
        ))
    });
    if plate.0 != text {
        plate.0 = text;
    }
}

fn reset(
    mut providers: ResMut<MenuProviders>,
    mut grid: ResMut<MonsterGrid>,
    mut plate: ResMut<OwnNameplateText>,
    mut words: ResMut<WordCursor>,
    mut open: ResMut<PageOpen>,
    mut list: ResMut<MonsterList>,
    dynamic: Option<ResMut<DynamicMenu>>,
) {
    providers.clear_route(MenuRoute::Customization);
    list.0 = None;
    grid.0 = None;
    plate.0 = None;
    *words = WordCursor::default();
    *open = PageOpen::default();
    if let Some(mut dynamic) = dynamic {
        dynamic.set_monipulator_root(false);
        dynamic.set_rows.clear();
        dynamic.row_icons.clear();
    }
}

fn project_root_rows(scene: Option<Res<SceneState>>, mut dynamic: ResMut<DynamicMenu>) {
    let monipulator = scene.is_some_and(|scene| scene.snapshot.is_monipulator());
    if dynamic.has_monipulator_root() != monipulator {
        dynamic.set_monipulator_root(monipulator);
    }
}

fn row(
    id: MenuRowId,
    label: String,
    help: String,
    enabled: bool,
    action: MenuRowAction,
) -> MenuProviderRow {
    MenuProviderRow {
        note: None,
        id,
        label,
        help,
        enabled,
        action,
    }
}

/// The help bar's window title of every Customization page.
const TITLE: &str = "Customization";

/// A page of the menu column, which draws no title of its own.
fn page(title: &str, rows: Vec<MenuProviderRow>) -> MenuPageContent {
    MenuPageContent {
        title: title.into(),
        rows,
        vertical: MenuVerticalPolicy::Clamp,
        presentation: MenuPresentation {
            untitled_list: true,
            ..default()
        },
    }
}

/// A page whose rows the list window beside the status panel draws.
fn list_page(vertical: MenuVerticalPolicy, rows: Vec<MenuProviderRow>) -> MenuPageContent {
    let mut content = page(TITLE, rows);
    content.vertical = vertical;
    content.presentation.surface = MenuSurface::FeatureOwned;
    content
}

/// The submenu. `help` reads an entry of DAT 55651.
fn root_page(help: impl Fn(u16) -> String) -> MenuPageContent {
    let entry = |id, label: &str, line, action| row(id, label.into(), help(line), true, action);
    page(
        TITLE,
        vec![
            entry(
                SPECIES_ROW,
                "Species",
                SPECIES_HELP,
                MenuRowAction::OpenPage(SPECIES_PAGE),
            ),
            entry(
                FACULTIES_ROW,
                "Faculties",
                FACULTIES_HELP,
                MenuRowAction::OpenPage(FACULTIES_PAGE),
            ),
            entry(
                NAMING_ROW,
                "Naming",
                NAMING_HELP,
                MenuRowAction::OpenPage(NAMING_PAGE),
            ),
        ],
    )
}

fn naming_page(help: String) -> MenuPageContent {
    let rows = ["Descriptor 1", "Descriptor 2"]
        .into_iter()
        .zip(DESCRIPTOR_PAGES)
        .zip([SPECIES_ROW, FACULTIES_ROW])
        .map(|((label, list), id)| {
            row(
                id,
                label.into(),
                help.clone(),
                true,
                MenuRowAction::OpenPage(list),
            )
        })
        .collect();
    page(TITLE, rows)
}

/// A descriptor's word list: the blank row, then every word. A row's action is
/// its index. The rows are dim outside the Feretory.
fn word_page(words: &[String], help: String, in_feretory: bool) -> MenuPageContent {
    let rows = words
        .iter()
        .enumerate()
        .map(|(index, word)| {
            let label = if word.is_empty() { " " } else { word };
            row(
                MenuRowId(index as u64),
                label.into(),
                help.clone(),
                in_feretory,
                MenuRowAction::Domain(MenuActionId(index as u64)),
            )
        })
        .collect();
    list_page(MenuVerticalPolicy::Paged(MONSTER_LIST_ROWS), rows)
}

/// The owned species in list order as `(code, level)`. A variant takes the
/// level of the base species it follows in `order`.
fn owned_species(order: &[u16], roster: &MonsterRoster) -> Vec<(u16, u8)> {
    let mut family_level = 0;
    order
        .iter()
        .filter_map(|&code| {
            let Some(variant) = code.checked_sub(VARIANT_BASE) else {
                family_level = roster.levels.get(usize::from(code)).copied().unwrap_or(0);
                return (family_level > 0).then_some((code, family_level));
            };
            roster.owns_variant(variant).then_some((code, family_level))
        })
        .collect()
}

/// The Species list: the family filter row, then one row per owned species.
/// A species row's help is its name.
/// The rows are dim outside the Feretory.
fn species_page(
    species: &[(u16, u8)],
    name: impl Fn(u16) -> Option<String>,
    filter_help: String,
    in_feretory: bool,
) -> MenuPageContent {
    let mut rows = vec![row(
        FILTER_ROW,
        "Type".into(),
        filter_help,
        true,
        MenuRowAction::ReadOnly,
    )];
    rows.extend(species.iter().filter_map(|&(code, level)| {
        let name = name(code)?;
        let mut entry = row(
            MenuRowId(u64::from(code)),
            name.clone(),
            name,
            in_feretory,
            MenuRowAction::Domain(MenuActionId(u64::from(code))),
        );
        entry.note = Some(format!("Lv{level}"));
        Some(entry)
    }));
    list_page(MenuVerticalPolicy::Scrolled(MONSTER_LIST_ROWS), rows)
}

/// The rows drawn as set: the current species of the Species list, then each
/// active filter and each equipped instinct of the Faculties list.
fn set_rows(
    filter: &InstinctFilter,
    equipped: impl IntoIterator<Item = u16>,
    species: Option<u16>,
) -> Vec<(MenuRoute, MenuPageId, MenuRowId)> {
    let current = species.map(|code| {
        (
            MenuRoute::Customization,
            SPECIES_PAGE,
            MenuRowId(u64::from(code)),
        )
    });
    filter
        .family
        .map(|_| TYPE_ROW)
        .into_iter()
        .chain(filter.cost.is_set().then_some(COST_ROW))
        .chain(
            equipped
                .into_iter()
                .filter(|&value| value != 0)
                .map(|value| MenuRowId(u64::from(value))),
        )
        .map(|row| (MenuRoute::Customization, FACULTIES_PAGE, row))
        .chain(current)
        .collect()
}

/// The species item whose icon each row of the Species list draws.
fn species_icons(rows: &[MenuProviderRow]) -> Vec<(MenuRoute, MenuPageId, MenuRowId, u16)> {
    rows.iter()
        .filter(|row| row.id != FILTER_ROW)
        .filter_map(|row| {
            let item = SPECIES_ITEM_BASE.checked_add(u16::try_from(row.id.0).ok()?)?;
            Some((MenuRoute::Customization, SPECIES_PAGE, row.id, item))
        })
        .collect()
}

/// The instinct item whose icon each instinct row of the Faculties list draws.
fn instinct_icons(rows: &[MenuProviderRow]) -> Vec<(MenuRoute, MenuPageId, MenuRowId, u16)> {
    rows.iter()
        .filter(|row| row.id.0 < TYPE_ROW.0)
        .filter_map(|row| {
            let item = INSTINCT_ITEM_BASE.checked_add(u16::try_from(row.id.0).ok()?)?;
            Some((MenuRoute::Customization, FACULTIES_PAGE, row.id, item))
        })
        .collect()
}

fn sync_set_rows(
    scene: Option<Res<SceneState>>,
    edit: Res<MonsterEdit>,
    filter: Res<InstinctFilter>,
    providers: Res<MenuProviders>,
    dynamic: Option<ResMut<DynamicMenu>>,
) {
    let Some(mut dynamic) = dynamic else {
        return;
    };
    let roster = scene
        .as_deref()
        .and_then(|scene| scene.snapshot.monster_roster.as_ref());
    let equipped = roster.map(|roster| edit.effective(&roster.instincts));
    let want = set_rows(
        &filter,
        equipped.into_iter().flatten(),
        roster.map(|roster| roster.species),
    );
    if dynamic.set_rows != want {
        dynamic.set_rows = want;
    }
    let rows_of = |page| {
        providers
            .projection(MenuRoute::Customization, page)
            .map_or(&[][..], |projection| &projection.rows[..])
    };
    let mut icons = species_icons(rows_of(SPECIES_PAGE));
    icons.extend(instinct_icons(rows_of(FACULTIES_PAGE)));
    if dynamic.row_icons != icons {
        dynamic.row_icons = icons;
    }
}

/// The Faculties list: the two filters, Remove All, then the owned instincts
/// the filters keep, in value order. Remove All and the instincts are dim
/// outside the Feretory.
fn faculties_page(
    roster: Option<&MonsterRoster>,
    data: &InstinctData,
    filters: &InstinctFilter,
    [type_help, cost_help, instinct_help]: [String; 3],
    in_feretory: bool,
) -> MenuPageContent {
    let filter = |id, label: &str, help, action| {
        row(id, label.into(), help, true, MenuRowAction::Domain(action))
    };
    let mut rows = vec![
        filter(TYPE_ROW, "Type", type_help, TYPE_FILTER_ACTION),
        filter(COST_ROW, "Refine by cost", cost_help, COST_FILTER_ACTION),
        row(
            REMOVE_ALL_ROW,
            data.remove_all_label
                .clone()
                .unwrap_or_else(|| "(Remove All)".into()),
            String::new(),
            in_feretory,
            MenuRowAction::OpenPage(REMOVE_ALL_PAGE),
        ),
    ];
    rows.extend(
        data.records
            .iter()
            .filter(|record| roster.is_some_and(|roster| roster.owns_instinct(record.value)))
            .filter(|record| filters.matches(record, &data.families))
            .map(|record| {
                row(
                    MenuRowId(u64::from(record.value)),
                    record.name.clone(),
                    instinct_help.clone(),
                    in_feretory,
                    MenuRowAction::Domain(MenuActionId(u64::from(record.value))),
                )
            }),
    );
    list_page(MenuVerticalPolicy::Scrolled(MONSTER_LIST_ROWS), rows)
}

fn remove_all_question() -> MenuPageContent {
    let answer = |id, label: &str, action| row(id, label.into(), String::new(), true, action);
    let mut question = page(
        "Remove all?",
        vec![
            answer(YES_ROW, "Yes", MenuRowAction::Domain(REMOVE_ALL_ACTION)),
            answer(NO_ROW, "No", MenuRowAction::ClosePage),
        ],
    );
    question.presentation.untitled_list = false;
    question
}

/// The grid and cost line of the monster status panel, unsent choices included.
fn grid_model(
    snapshot: &SceneSnapshot,
    edit: &MonsterEdit,
    data: &InstinctData,
) -> Option<MonsterGridModel> {
    let roster = snapshot
        .monster_roster
        .as_ref()
        .filter(|_| snapshot.is_monipulator())?;
    let level = kuluu_render::snapshot::self_jobs(snapshot).map_or(0, |jobs| jobs.main_level);
    Some(MonsterGridModel {
        items: edit
            .effective(&roster.instincts)
            .map(|value| (value != 0).then(|| INSTINCT_ITEM_BASE.wrapping_add(value))),
        cost: edit.total_cost(&roster.instincts, |value| data.cost(value)),
        limit: cost_limit(level, roster.tier),
    })
}

fn project_grid(
    scene: Option<Res<SceneState>>,
    edit: Res<MonsterEdit>,
    data: Res<InstinctData>,
    mut grid: ResMut<MonsterGrid>,
) {
    let model = scene.and_then(|scene| grid_model(&scene.snapshot, &edit, &data));
    if grid.0 != model {
        grid.0 = model;
    }
}

fn publish(
    scene: Option<Res<SceneState>>,
    input: Option<Res<ProviderMenuInputAvailable>>,
    data: Res<SpeciesData>,
    instincts: Res<InstinctData>,
    filters: Res<InstinctFilter>,
    text: Option<Res<StatusText>>,
    mode: Option<ResMut<InputMode>>,
    mut providers: ResMut<MenuProviders>,
) {
    let snapshot = scene
        .as_deref()
        .map(|scene| &scene.snapshot)
        .filter(|snapshot| {
            input.is_some() && snapshot.stage == Stage::InZone && snapshot.is_monipulator()
        });
    let Some(snapshot) = snapshot else {
        providers.clear_route(MenuRoute::Customization);
        if let Some(mut mode) = mode {
            if customization_on_stack(&mode) {
                *mode = InputMode::World;
            }
        }
        return;
    };
    let help = |index| {
        text.as_deref()
            .and_then(|text| text.help.get(index))
            .unwrap_or_default()
            .to_owned()
    };
    let species = snapshot
        .monster_roster
        .as_ref()
        .map(|roster| owned_species(&data.order, roster))
        .unwrap_or_default();
    let pages = [
        (MenuPageId::ROOT, root_page(help)),
        (
            SPECIES_PAGE,
            species_page(
                &species,
                |code| data.table.species(code).map(|species| species.name),
                help(FILTER_HELP),
                snapshot.zone_id == Some(FERETORY_ZONE),
            ),
        ),
        (
            FACULTIES_PAGE,
            faculties_page(
                snapshot.monster_roster.as_ref(),
                &instincts,
                &filters,
                [
                    help(FILTER_HELP),
                    help(COST_FILTER_HELP),
                    help(FACULTIES_HELP),
                ],
                snapshot.zone_id == Some(FERETORY_ZONE),
            ),
        ),
        (REMOVE_ALL_PAGE, remove_all_question()),
        (NAMING_PAGE, naming_page(help(NAMING_HELP))),
    ];
    let word_lists = DESCRIPTOR_PAGES.map(|list| {
        (
            list,
            word_page(
                &data.words,
                help(NAMING_HELP),
                snapshot.zone_id == Some(FERETORY_ZONE),
            ),
        )
    });
    for (page, content) in pages.into_iter().chain(word_lists) {
        providers
            .publish_presented(MenuRoute::Customization, OWNER, page, content)
            .expect("Customization owns its pages");
    }
}

fn customization_on_stack(mode: &InputMode) -> bool {
    let InputMode::Menu(stack) = mode else {
        return false;
    };
    stack.levels.iter().any(|level| {
        matches!(
            level.kind,
            MenuKind::Provided {
                route: MenuRoute::Customization,
                ..
            }
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roster() -> MonsterRoster {
        let mut levels = vec![0; 256];
        levels[1] = 99;
        levels[3] = 7;
        MonsterRoster {
            sub: false,
            tier: 2,
            species: 1,
            levels,
            variants: vec![0b101],
            // Species 1 owns tiers I and II; special instinct 0x301 is owned.
            instinct_tiers: vec![0b1000],
            special_instincts: vec![0b10],
            ..Default::default()
        }
    }

    fn monipulator(zone: u16) -> SceneSnapshot {
        SceneSnapshot {
            main_job: kuluu_snapshot::MONSTROSITY_JOB,
            zone_id: Some(zone),
            monster_roster: Some(roster()),
            ..Default::default()
        }
    }

    #[test]
    fn the_root_swaps_equipment_only_for_job_23() {
        let mut app = App::new();
        app.init_resource::<DynamicMenu>()
            .init_resource::<SceneState>()
            .add_systems(Update, project_root_rows);
        app.update();
        let entry = |app: &App, row| app.world().resource::<DynamicMenu>().root_entry_at(row);
        assert_eq!(entry(&app, 1), Some("Equipment"));
        app.world_mut().resource_mut::<SceneState>().snapshot = monipulator(FERETORY_ZONE);
        app.update();
        assert_eq!(entry(&app, 1), Some("Customization"));
        let dynamic = app.world().resource::<DynamicMenu>();
        let dim = |label| {
            (0..24).any(|row| {
                dynamic.root_entry_at(row) == Some(label) && dynamic.root_entry_disabled_at(row)
            })
        };
        assert!(dim("Synthesis"));
        assert!(dim("Party"));
        app.world_mut().resource_mut::<SceneState>().snapshot = SceneSnapshot::default();
        app.update();
        assert_eq!(entry(&app, 1), Some("Equipment"));
    }

    #[test]
    fn the_submenu_has_three_rows_with_their_help_entries() {
        let page = root_page(|index| index.to_string());
        let rows: Vec<_> = page
            .rows
            .iter()
            .map(|row| (row.label.as_str(), row.help.as_str()))
            .collect();
        assert_eq!(
            rows,
            [("Species", "701"), ("Faculties", "702"), ("Naming", "703")]
        );
        assert_eq!(page.rows[0].action, MenuRowAction::OpenPage(SPECIES_PAGE));
        assert_eq!(page.rows[2].action, MenuRowAction::OpenPage(NAMING_PAGE));
    }

    #[test]
    fn a_word_list_holds_the_blank_row_and_every_word() {
        let mut words = vec![String::new()];
        words.extend((1..=248).map(|index| format!("w{index}")));
        let page = word_page(&words, "703".into(), true);
        assert_eq!(page.rows.len(), 249);
        assert_eq!(page.vertical, MenuVerticalPolicy::Paged(11));
        assert_eq!(
            page.rows[248].action,
            MenuRowAction::Domain(MenuActionId(248))
        );
        let lists: Vec<_> = naming_page(String::new())
            .rows
            .iter()
            .map(|row| row.action)
            .collect();
        assert_eq!(lists, DESCRIPTOR_PAGES.map(MenuRowAction::OpenPage));
    }

    #[test]
    fn a_page_move_keeps_the_screen_row_and_clamps_without_wrap() {
        let mut words = WordCursor::default();
        words.follow(3, 249);
        words.follow(14, 249);
        assert_eq!((words.cursor, words.start), (14, 11));
        words.follow(3, 249);
        assert_eq!((words.cursor, words.start), (3, 0));
        words.follow(0, 249);
        assert_eq!(words.start, 0);
        for cursor in 1..=11 {
            words.follow(cursor, 249);
        }
        assert_eq!(words.start, 1);
        words = WordCursor {
            cursor: 240,
            start: 238,
            page: None,
        };
        words.follow(248, 249);
        assert_eq!(words.start, 238);
    }

    #[test]
    fn the_second_list_opens_where_the_first_was_left() {
        let mut app = App::new();
        app.init_resource::<MenuProviders>()
            .init_resource::<DynamicMenu>()
            .init_resource::<WordCursor>()
            .add_systems(Update, sync_word_cursor);
        let kind = |page| MenuKind::Provided {
            route: MenuRoute::Customization,
            page,
        };
        let mut stack = kuluu_render::MenuStack::direct(kind(NAMING_PAGE));
        stack.push(kind(DESCRIPTOR_PAGES[0]));
        app.insert_resource(InputMode::Menu(stack));
        app.update();
        let cursor = |app: &mut App| {
            let mut mode = app.world_mut().resource_mut::<InputMode>();
            let InputMode::Menu(stack) = &mut *mode else {
                panic!("menu");
            };
            stack.current_mut().unwrap().cursor = 5;
        };
        cursor(&mut app);
        app.update();
        let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() else {
            panic!("menu");
        };
        stack.pop();
        stack.push(kind(DESCRIPTOR_PAGES[1]));
        app.update();
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            panic!("menu");
        };
        assert_eq!(stack.current().unwrap().cursor, 5);
    }

    #[test]
    fn species_follow_the_order_table_and_read_their_record_names() {
        const RECORD_BYTES: usize = 0x1400;
        const SHIFT: u32 = ffxi_dat::client_profile::ITEM_BYTE_SHIFT;
        let mut bytes = vec![0u8; RECORD_BYTES * 2];
        let record = &mut bytes[RECORD_BYTES..];
        record[..4].copy_from_slice(&0xF001u32.to_le_bytes());
        record[8..14].copy_from_slice(b"Rabbit");
        for byte in &mut bytes {
            *byte = byte.rotate_left(SHIFT);
        }
        let table = MonipulatorTable::parse(bytes);
        let species = owned_species(&[1, 0x100, 0x101, 0x102, 2, 3], &roster());
        assert_eq!(species, [(1, 99), (0x100, 99), (0x102, 99), (3, 7)]);
        let page = species_page(
            &species,
            |code| table.species(code).map(|species| species.name),
            "help".into(),
            false,
        );
        let rows: Vec<_> = page
            .rows
            .iter()
            .map(|row| (row.label.as_str(), row.note.as_deref(), row.enabled))
            .collect();
        assert_eq!(
            rows,
            [("Type", None, true), ("Rabbit", Some("Lv99"), false)]
        );
        assert_eq!(page.rows[1].help, "Rabbit");
        assert_eq!(page.vertical, MenuVerticalPolicy::Scrolled(11));
        assert_eq!(
            species_icons(&page.rows),
            [(MenuRoute::Customization, SPECIES_PAGE, MenuRowId(1), 0xF001)]
        );
    }

    /// The reference opens the list on the current species with the filter row
    /// scrolled above, and tints that row.
    #[test]
    fn the_species_list_opens_on_the_current_species_as_its_first_row() {
        let species: Vec<_> = (1..=30).map(|code| (code, 99)).collect();
        for (current, start) in [(1, 1), (5, 5), (30, 20)] {
            let mut providers = MenuProviders::default();
            providers.register(MenuRoute::Customization, OWNER).unwrap();
            providers
                .publish_presented(
                    MenuRoute::Customization,
                    OWNER,
                    SPECIES_PAGE,
                    species_page(
                        &species,
                        |code| Some(format!("s{code}")),
                        String::new(),
                        true,
                    ),
                )
                .unwrap();
            let mut scene = SceneState {
                snapshot: monipulator(FERETORY_ZONE),
                ..Default::default()
            };
            scene.snapshot.monster_roster.as_mut().unwrap().species = current;
            let mut app = App::new();
            app.insert_resource(providers)
                .insert_resource(scene)
                .insert_resource(InputMode::Menu(kuluu_render::MenuStack::direct(
                    MenuKind::Provided {
                        route: MenuRoute::Customization,
                        page: SPECIES_PAGE,
                    },
                )))
                .init_resource::<DynamicMenu>()
                .init_resource::<PageOpen>()
                .add_systems(Update, sync_page_open);
            app.update();
            let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
                panic!("menu");
            };
            assert_eq!(stack.current().unwrap().cursor, usize::from(current));
            assert_eq!(app.world().resource::<DynamicMenu>().paged_start, start);
        }
        assert_eq!(
            set_rows(&InstinctFilter::default(), [], Some(0x102)),
            [(MenuRoute::Customization, SPECIES_PAGE, MenuRowId(0x102))]
        );
    }

    #[test]
    fn a_plain_enter_on_remove_all_removes_nothing() {
        use super::super::provider_menu::tests::{dispatch_app, enter};
        use bevy::input::keyboard::Key;

        let mut providers = MenuProviders::default();
        providers.register(MenuRoute::Customization, OWNER).unwrap();
        for (page, content) in [
            (
                FACULTIES_PAGE,
                faculties_page(
                    None,
                    &InstinctData::default(),
                    &InstinctFilter::default(),
                    std::array::from_fn(|_| String::new()),
                    true,
                ),
            ),
            (REMOVE_ALL_PAGE, remove_all_question()),
        ] {
            providers
                .publish_presented(MenuRoute::Customization, OWNER, page, content)
                .unwrap();
        }
        let kind = |page| MenuKind::Provided {
            route: MenuRoute::Customization,
            page,
        };
        let mut stack = kuluu_render::MenuStack::direct(kind(FACULTIES_PAGE));
        stack.push(kind(REMOVE_ALL_PAGE));
        let mut app = dispatch_app(providers, stack);
        app.init_resource::<DynamicMenu>()
            .init_resource::<PageOpen>()
            .add_systems(
                Update,
                sync_page_open.after(super::super::provider_menu::NativeProviderMenuSet::Effects),
            );
        app.update();
        enter(&mut app, Key::Enter, KeyCode::Enter);
        app.update();
        assert!(app
            .world()
            .resource::<Messages<super::super::provider_menu::ProviderMenuAction>>()
            .is_empty());
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            panic!("menu");
        };
        assert_eq!(stack.current().unwrap().kind, kind(FACULTIES_PAGE));
    }

    #[test]
    fn faculties_lists_the_fixed_rows_then_the_owned_instincts() {
        let instinct = |value, name: &str| ffxi_dat::instinct::Instinct {
            value,
            name: name.into(),
            log_name: name.to_lowercase(),
            description: "Cost:2".into(),
            cost: 2,
        };
        let data = InstinctData {
            records: vec![
                instinct(3, "I"),
                instinct(4, "II"),
                instinct(5, "III"),
                instinct(0x300, "Unowned"),
                instinct(0x301, "Special"),
            ],
            remove_all_label: None,
            // Species 1 is a beast.
            families: vec![0, 13],
        };
        let help = || ["707".to_owned(), "808".to_owned(), "702".to_owned()];
        let mut filters = InstinctFilter::default();
        let page = faculties_page(Some(&roster()), &data, &filters, help(), false);
        let rows: Vec<_> = page
            .rows
            .iter()
            .map(|row| (row.label.as_str(), row.enabled))
            .collect();
        assert_eq!(
            rows,
            [
                ("Type", true),
                ("Refine by cost", true),
                ("(Remove All)", false),
                ("I", false),
                ("II", false),
                ("Special", false),
            ]
        );
        assert_eq!(page.rows[3].help, "702");
        assert_eq!(page.vertical, MenuVerticalPolicy::Scrolled(11));
        assert_eq!(
            instinct_icons(&page.rows)[0],
            (
                MenuRoute::Customization,
                FACULTIES_PAGE,
                MenuRowId(3),
                INSTINCT_ITEM_BASE + 3
            )
        );
        assert_eq!(instinct_icons(&page.rows).len(), 3);
        assert_eq!(page.rows[0].help, "707");

        let labels = |filters: &InstinctFilter| -> Vec<String> {
            faculties_page(Some(&roster()), &data, filters, help(), false)
                .rows
                .iter()
                .skip(3)
                .map(|row| row.label.clone())
                .collect()
        };
        filters.family = Some(ffxi_dat::monipulator::OTHER_FAMILY);
        assert_eq!(labels(&filters), ["Special"]);
        filters.family = Some(13);
        assert_eq!(labels(&filters), ["I", "II"]);
        filters.cost.min = 3;
        assert!(labels(&filters).is_empty());
        let marked: Vec<_> = set_rows(&filters, [4, 0], None)
            .into_iter()
            .map(|(_, _, row)| row)
            .collect();
        assert_eq!(marked, [TYPE_ROW, COST_ROW, MenuRowId(4)]);
        assert_eq!(labels(&InstinctFilter::default()), ["I", "II", "Special"]);
    }

    fn published(pages: Vec<(MenuPageId, MenuPageContent)>) -> MenuProviders {
        let mut providers = MenuProviders::default();
        providers.register(MenuRoute::Customization, OWNER).unwrap();
        for (page, content) in pages {
            providers
                .publish_presented(MenuRoute::Customization, OWNER, page, content)
                .unwrap();
        }
        providers
    }

    fn stack_of(pages: &[(MenuPageId, usize)]) -> InputMode {
        let kind = |page| MenuKind::Provided {
            route: MenuRoute::Customization,
            page,
        };
        let mut stack = kuluu_render::MenuStack::direct(kind(pages[0].0));
        for &(page, _) in &pages[1..] {
            stack.push(kind(page));
        }
        for (level, &(_, cursor)) in stack.levels.iter_mut().zip(pages) {
            level.cursor = cursor;
        }
        InputMode::Menu(stack)
    }

    /// The reference previews a word list under the focused submenu, then keeps
    /// the submenu beside the focused list.
    #[test]
    fn a_word_list_previews_under_the_submenu_and_keeps_it_when_focused() {
        let preview = stack_of(&[(NAMING_PAGE, 1)]);
        assert_eq!(
            shown_list(&preview),
            Some((DESCRIPTOR_PAGES[1], None, None))
        );
        let focused = stack_of(&[(NAMING_PAGE, 1), (DESCRIPTOR_PAGES[1], 4)]);
        assert_eq!(
            shown_list(&focused),
            Some((DESCRIPTOR_PAGES[1], Some(4), Some(1)))
        );

        let words: Vec<_> = (0..30).map(|index| format!("w{index}")).collect();
        let providers = published(vec![
            (NAMING_PAGE, naming_page(String::new())),
            (DESCRIPTOR_PAGES[1], word_page(&words, String::new(), true)),
        ]);
        let model = list_model(
            &providers,
            &DynamicMenu::default(),
            &InstinctData::default(),
            (DESCRIPTOR_PAGES[1], Some(14), Some(1)),
            11,
        )
        .expect("list");
        assert_eq!(model.rows.len(), 11);
        assert_eq!(model.rows[0].label, "w11");
        assert_eq!(model.cursor, Some(3));
        assert_eq!(model.detail, None);
        assert_eq!(
            model.submenu,
            Some((vec!["Descriptor 1".into(), "Descriptor 2".into()], 1))
        );
    }

    #[test]
    fn the_instinct_panel_stays_blank_without_an_instinct_under_the_cursor() {
        let question = stack_of(&[(FACULTIES_PAGE, 3), (REMOVE_ALL_PAGE, 1)]);
        assert_eq!(shown_list(&question), Some((FACULTIES_PAGE, None, None)));

        let data = InstinctData {
            records: vec![ffxi_dat::instinct::Instinct {
                value: 3,
                name: "I".into(),
                log_name: "i".into(),
                description: "Cost:2".into(),
                cost: 2,
            }],
            remove_all_label: None,
            families: Vec::new(),
        };
        let providers = published(vec![(
            FACULTIES_PAGE,
            faculties_page(
                Some(&roster()),
                &data,
                &InstinctFilter::default(),
                std::array::from_fn(|_| String::new()),
                true,
            ),
        )]);
        let detail = |cursor| {
            list_model(
                &providers,
                &DynamicMenu::default(),
                &data,
                (FACULTIES_PAGE, cursor, None),
                0,
            )
            .expect("list")
            .detail
        };
        assert_eq!(
            detail(Some(3)),
            Some(MonsterDetail {
                item: Some(INSTINCT_ITEM_BASE + 3),
                text: "I\nCost:2".into(),
            })
        );
        assert_eq!(detail(Some(0)), Some(MonsterDetail::default()));
        assert_eq!(detail(None), Some(MonsterDetail::default()));
    }

    #[test]
    fn the_grid_shows_the_equipped_items_and_the_cost_line() {
        let mut snapshot = monipulator(FERETORY_ZONE);
        snapshot.monster_roster.as_mut().unwrap().instincts[0] = 3;
        let model =
            grid_model(&snapshot, &MonsterEdit::default(), &InstinctData::default()).expect("grid");
        assert_eq!(model.items[..2], [Some(0x7403), None]);
        assert_eq!(model.cost_line(), "Cost 255/50");
        assert_eq!(
            grid_model(
                &SceneSnapshot::default(),
                &MonsterEdit::default(),
                &InstinctData::default()
            ),
            None
        );
    }
}
