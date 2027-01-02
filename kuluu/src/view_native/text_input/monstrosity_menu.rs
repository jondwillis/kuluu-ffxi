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
//! The species question, the list paging and the grid focus are in
//! docs/monstrosity-species-faculties-camera-reference-implement-084c-w137-20261224.json.
//! The instinct list's paging, its opening row, a refused pick and the focus
//! after Remove All are in
//! docs/monstrosity-species-faculties-open-points-reference-implement-084c-w162-20261224.json.

use bevy::prelude::*;
use ffxi_dat::instinct::instinct_list_key;
use ffxi_dat::monipulator::{
    monster_name, open_name_words, open_species_order, MonipulatorSpecies, MonipulatorTable,
    VARIANT_BASE,
};
use ffxi_proto::monstrosity::{INSTINCT_ITEM_BASE, SPECIES_ITEM_BASE};
use kuluu_render::hud::command_menu::CommandMenuContextSet;
use kuluu_render::hud::list_view::ScrollGripDrag;
use kuluu_render::hud::menu::DynamicMenu;
use kuluu_render::hud::menu_navigation::{
    MenuActionId, MenuNavigationSet, MenuPageContent, MenuPageId, MenuPresentation, MenuProviderId,
    MenuProviderRow, MenuProviders, MenuRoute, MenuRowAction, MenuRowId, MenuSurface,
    MenuVerticalPolicy, ProviderMenuInputAvailable,
};
use kuluu_render::hud::monster_grid::{MonsterCombat, MonsterGrid, MonsterGridModel, GRID_SLOTS};
use kuluu_render::hud::monster_list::{
    scrolled_by_pointer, MonsterDetail, MonsterList, MonsterListModel, MonsterListPage,
    MonsterListRow, MonsterRowKind, MONSTER_LIST_ROWS,
};
use kuluu_render::hud::status_text::StatusText;
use kuluu_render::hud::yes_no_prompt::YesNoPrompt;
use kuluu_render::nameplate_marker::{MonsterNameplateText, OwnNameplateText};
use kuluu_render::{InputMode, MenuKind, SceneState};
use kuluu_snapshot::{MonsterRoster, SceneSnapshot, Stage};

use super::monstrosity_edit::{
    cost_limit, InstinctData, MonsterEdit, FERETORY_ZONE, REMOVE_ALL_ACTION, SPECIES_CONFIRM_ACTION,
};
use super::monstrosity_filter::InstinctFilter;
use super::monstrosity_order::InstinctOrder;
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
/// The instinct grid of the status panel, which Faculties focuses first.
pub const FACULTIES_GRID_PAGE: MenuPageId = MenuPageId(7);
/// The question asked before a change of species family.
pub const SPECIES_CONFIRM_PAGE: MenuPageId = MenuPageId(8);
/// The width of the status panel's instinct grid.
const GRID_COLUMNS: u8 = 4;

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
/// DAT 55651 entry of the species question.
const SPECIES_RESET_QUESTION: u16 = 709;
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
            .init_resource::<MonsterListPage>()
            .init_resource::<OwnNameplateText>()
            .init_resource::<MonsterNameplateText>()
            .init_resource::<YesNoPrompt>()
            .add_systems(
                Update,
                load_species.run_if(resource_exists_and_changed::<DatRootRes>),
            )
            .add_systems(
                Update,
                (
                    (latch_window_variants, project_root_rows)
                        .chain()
                        .in_set(CommandMenuContextSet),
                    publish.in_set(MenuNavigationSet::Providers),
                    (
                        project_grid,
                        sync_set_rows,
                        scroll_list.before(sync_word_cursor).before(sync_page_open),
                        sync_word_cursor,
                        sync_page_open,
                        project_list
                            .after(sync_set_rows)
                            .after(sync_word_cursor)
                            .after(sync_page_open),
                        project_nameplate,
                        project_monster_nameplates,
                        publish_question.after(sync_page_open),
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
    fn follow(&mut self, cursor: usize, total: usize, rows: usize) {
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

    /// Follows a list whose Left and Right page the window, and returns the row
    /// the cursor takes. A page moves the window as far as the list allows with
    /// the cursor on the same screen row; with the window already at that end,
    /// the cursor goes to the end row.
    fn follow_paged(&mut self, cursor: usize, total: usize, rows: usize) -> usize {
        // A step of one row scrolls; a longer move out of the window is a page.
        let paged =
            cursor.abs_diff(self.cursor) > 1 && !(self.start..self.start + rows).contains(&cursor);
        if paged {
            let start = if cursor > self.cursor {
                (self.start + rows).min(total.saturating_sub(rows))
            } else {
                self.start.saturating_sub(rows)
            };
            if start != self.start {
                self.cursor = (self.cursor + start).saturating_sub(self.start);
                self.start = start;
                return self.cursor;
            }
        }
        self.follow(cursor, total, rows);
        cursor
    }
}

/// The rows the list windows show, which is also their page step.
fn page_rows(page: Option<Res<MonsterListPage>>) -> usize {
    page.map_or_else(MonsterListPage::default, |page| *page).0
}

/// Scrolls the list on top by the pointer. A list that opened this frame waits for the systems
/// that place its first cursor.
fn scroll_list(
    providers: Res<MenuProviders>,
    mode: Option<ResMut<InputMode>>,
    page_size: Option<Res<MonsterListPage>>,
    drag: Option<ResMut<ScrollGripDrag>>,
    mut words: ResMut<WordCursor>,
    mut open: ResMut<PageOpen>,
) {
    let (Some(mut mode), Some(mut drag)) = (mode, drag) else {
        return;
    };
    let InputMode::Menu(stack) = mode.bypass_change_detection() else {
        return;
    };
    let Some(level) = stack.current_mut() else {
        return;
    };
    let MenuKind::Provided {
        route: MenuRoute::Customization,
        page,
    } = level.kind
    else {
        return;
    };
    let list = if DESCRIPTOR_PAGES.contains(&page) && words.page == Some(page) {
        &mut *words
    } else if page == SPECIES_PAGE && open.page == Some(page) {
        &mut open.species
    } else if page == FACULTIES_PAGE && open.page == Some(page) {
        &mut open.faculties
    } else {
        return;
    };
    let total = providers
        .projection(MenuRoute::Customization, page)
        .map_or(0, |projection| projection.rows.len());
    let at = (list.start, level.cursor);
    if let Some((start, cursor)) = scrolled_by_pointer(&mut drag, at, total, page_rows(page_size)) {
        (list.start, list.cursor) = (start, cursor);
        level.cursor = cursor;
        mode.set_changed();
    }
}

fn sync_word_cursor(
    providers: Res<MenuProviders>,
    mode: Option<ResMut<InputMode>>,
    dynamic: Option<ResMut<DynamicMenu>>,
    page_size: Option<Res<MonsterListPage>>,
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
    } else {
        // Also keeps the cursor in view when the window loses rows.
        words.follow(cursor, total, page_rows(page_size));
    }
    if dynamic.paged_start != words.start {
        dynamic.paged_start = words.start;
    }
}

/// The page on top that sets its own first cursor, the Species and instinct
/// lists' scroll positions, the grid cursor kept between visits, and the
/// instinct list row last under the cursor. The instinct list's position and row
/// are kept while Faculties is open.
#[derive(Resource, Default, Debug, PartialEq, Eq)]
struct PageOpen {
    page: Option<MenuPageId>,
    species: WordCursor,
    faculties: WordCursor,
    /// Whether the Species and Faculties lists are on the stack, so a return
    /// from a question above one is not a new opening.
    listed: [bool; 2],
    grid: usize,
    faculties_row: Option<MenuRowId>,
}

/// The pages whose first cursor [`sync_page_open`] sets.
const OPENING_PAGES: [MenuPageId; 5] = [
    SPECIES_PAGE,
    SPECIES_CONFIRM_PAGE,
    FACULTIES_GRID_PAGE,
    FACULTIES_PAGE,
    REMOVE_ALL_PAGE,
];

fn page_on_stack(mode: &InputMode, want: MenuPageId) -> bool {
    let InputMode::Menu(stack) = mode else {
        return false;
    };
    stack.levels.iter().any(|level| {
        level.kind
            == MenuKind::Provided {
                route: MenuRoute::Customization,
                page: want,
            }
    })
}

/// The instinct value in the grid slot, unsent choices included.
fn slot_value(scene: Option<&SceneState>, edit: &MonsterEdit, slot: usize) -> Option<u16> {
    let roster = scene?.snapshot.monster_roster.as_ref()?;
    let value = *edit.effective(&roster.instincts).get(slot)?;
    (value != 0).then_some(value)
}

/// The Species list opens on the current species as its first row, and each
/// question on No. The grid opens where it was left. The instinct list opens on
/// the instinct of the grid cell, or else on the row last under its cursor. The window key opens
/// it as it was left.
fn sync_page_open(
    scene: Option<Res<SceneState>>,
    providers: Res<MenuProviders>,
    edit: Option<Res<MonsterEdit>>,
    page_size: Option<Res<MonsterListPage>>,
    mode: Option<ResMut<InputMode>>,
    dynamic: Option<ResMut<DynamicMenu>>,
    order: Option<Res<InstinctOrder>>,
    mut open: ResMut<PageOpen>,
) {
    let instinct_first = order.is_some_and(|order| order.instinct_first);
    let (Some(mut mode), Some(mut dynamic)) = (mode, dynamic) else {
        return;
    };
    let top = match &*mode {
        InputMode::Menu(stack) => stack.current().and_then(|level| match level.kind {
            MenuKind::Provided {
                route: MenuRoute::Customization,
                page,
            } if OPENING_PAGES.contains(&page) => Some((page, level.cursor)),
            _ => None,
        }),
        _ => None,
    };
    if !page_on_stack(&mode, FACULTIES_GRID_PAGE) {
        open.faculties_row = None;
        // A list opened without the grid under it keeps its own window.
        if !page_on_stack(&mode, FACULTIES_PAGE) {
            open.faculties = WordCursor::default();
        }
    }
    for (index, page) in [SPECIES_PAGE, FACULTIES_PAGE].into_iter().enumerate() {
        if !page_on_stack(&mode, page) {
            open.listed[index] = false;
        }
    }
    let Some((page, mut cursor)) = top else {
        open.page = None;
        return;
    };
    let Some(projection) = providers.projection(MenuRoute::Customization, page) else {
        return;
    };
    let changed = open.page != Some(page);
    open.page = Some(page);
    let opened = match page {
        SPECIES_PAGE => !std::mem::replace(&mut open.listed[0], true),
        FACULTIES_PAGE => !std::mem::replace(&mut open.listed[1], true),
        _ => changed,
    };
    let row_of = |id: MenuRowId| projection.rows.iter().position(|row| row.id == id);
    let slot = level_cursor(&mode, FACULTIES_GRID_PAGE);
    let first = if opened {
        match page {
            REMOVE_ALL_PAGE | SPECIES_CONFIRM_PAGE => row_of(NO_ROW),
            SPECIES_PAGE => scene
                .as_deref()
                .and_then(|scene| scene.snapshot.monster_roster.as_ref())
                .and_then(|roster| row_of(MenuRowId(u64::from(roster.species)))),
            FACULTIES_GRID_PAGE => Some(open.grid.min(GRID_SLOTS - 1)),
            // From an empty cell, or with the instinct filtered out, the list
            // falls back to the row last under its cursor, then to its first.
            FACULTIES_PAGE => slot.zip(edit.as_deref()).map(|(slot, edit)| {
                slot_value(scene.as_deref(), edit, slot)
                    .filter(|_| !instinct_first)
                    .and_then(|value| row_of(MenuRowId(u64::from(value))))
                    .or_else(|| open.faculties_row.and_then(row_of))
                    .unwrap_or(0)
            }),
            _ => None,
        }
    } else {
        None
    };
    if let (Some(index), InputMode::Menu(stack)) = (first, &mut *mode) {
        if let Some(level) = stack.current_mut() {
            level.cursor = index;
            cursor = index;
        }
    }
    let total = projection.rows.len();
    let rows = page_rows(page_size);
    let last_start = total.saturating_sub(rows);
    let from_cursor = WordCursor {
        cursor,
        start: cursor.min(last_start),
        page: None,
    };
    match page {
        FACULTIES_GRID_PAGE => open.grid = cursor,
        SPECIES_PAGE | FACULTIES_PAGE => {
            let list = if page == SPECIES_PAGE {
                &mut open.species
            } else {
                &mut open.faculties
            };
            if opened && !instinct_first {
                *list = from_cursor;
            } else {
                // Also follows a filter that shortens the list under the cursor.
                let paged = list.follow_paged(cursor, total, rows);
                if let (true, InputMode::Menu(stack)) = (paged != cursor, &mut *mode) {
                    if let Some(level) = stack.current_mut() {
                        level.cursor = paged;
                        cursor = paged;
                    }
                }
            }
            let start = list.start;
            if dynamic.paged_start != start {
                dynamic.paged_start = start;
            }
            if page == FACULTIES_PAGE {
                open.faculties_row = projection.rows.get(cursor).map(|row| row.id);
            }
        }
        _ => {}
    }
}

/// The question of the Remove All page.
const REMOVE_ALL_QUESTION: &str = "Remove all?";

/// Asks the species or the Remove All question in the shared Yes | No window
/// while its page is on top, and clears only those questions.
fn publish_question(
    mode: Option<Res<InputMode>>,
    text: Option<Res<StatusText>>,
    prompt: Option<ResMut<YesNoPrompt>>,
) {
    let (Some(mut prompt), Some(text)) = (prompt, text) else {
        return;
    };
    let species = text.help.get(SPECIES_RESET_QUESTION);
    let want = mode.as_deref().and_then(|mode| {
        let InputMode::Menu(stack) = mode else {
            return None;
        };
        let level = stack.current()?;
        let MenuKind::Provided {
            route: MenuRoute::Customization,
            page,
        } = level.kind
        else {
            return None;
        };
        let question = match page {
            SPECIES_CONFIRM_PAGE => species?,
            REMOVE_ALL_PAGE => REMOVE_ALL_QUESTION,
            _ => return None,
        };
        Some((question.to_owned(), level.cursor))
    });
    let owned = prompt
        .0
        .as_ref()
        .is_some_and(|(text, _)| text == REMOVE_ALL_QUESTION || species == Some(text.as_str()));
    if (want.is_some() || owned) && prompt.0 != want {
        prompt.0 = want;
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
        // The instinct list is drawn beside the focused grid.
        FACULTIES_GRID_PAGE => Some((FACULTIES_PAGE, None, None)),
        // The list stays drawn under its question.
        REMOVE_ALL_PAGE | SPECIES_CONFIRM_PAGE => Some((level(1)?.0, None, None)),
        // The submenu previews the list of the row under its cursor.
        NAMING_PAGE => Some((*DESCRIPTOR_PAGES.get(cursor)?, None, None)),
        page if DESCRIPTOR_PAGES.contains(&page) => {
            Some((page, Some(cursor), level(1).map(|(_, opened)| opened)))
        }
        _ => None,
    }
}

/// The panel under the instinct list: the instinct of `value`, else empty.
fn instinct_detail(records: &InstinctData, value: Option<u64>) -> MonsterDetail {
    value
        .and_then(|value| {
            records
                .records
                .iter()
                .find(|record| u64::from(record.value) == value)
        })
        .map_or_else(MonsterDetail::default, |record| MonsterDetail {
            item: INSTINCT_ITEM_BASE.checked_add(record.value),
            text: record.panel_text(),
        })
}

/// How the list window draws row `id` of `page`.
fn row_kind(page: MenuPageId, id: MenuRowId) -> MonsterRowKind {
    match page {
        SPECIES_PAGE if id == FILTER_ROW => MonsterRowKind::Header,
        FACULTIES_PAGE if id == TYPE_ROW || id == COST_ROW => MonsterRowKind::Header,
        FACULTIES_PAGE if id == REMOVE_ALL_ROW => MonsterRowKind::RemoveAll,
        _ => MonsterRowKind::Item,
    }
}

/// The rows in view of `page`, from `start`.
fn list_model(
    providers: &MenuProviders,
    dynamic: &DynamicMenu,
    records: &InstinctData,
    (page, cursor, opened): (MenuPageId, Option<usize>, Option<usize>),
    start: usize,
    page_size: usize,
) -> Option<MonsterListModel> {
    let route = MenuRoute::Customization;
    let projection = providers.projection(route, page)?;
    let at = |id| (route, page, id);
    let rows = projection
        .rows
        .iter()
        .skip(start)
        .take(page_size)
        .map(|row| MonsterListRow {
            kind: row_kind(page, row.id),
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
        let row = cursor.and_then(|cursor| projection.rows.get(cursor));
        instinct_detail(records, row.map(|row| row.id.0))
    });
    let submenu = opened.and_then(|opened| {
        let rows = &providers.projection(route, NAMING_PAGE)?.rows;
        Some((rows.iter().map(|row| row.label.clone()).collect(), opened))
    });
    Some(MonsterListModel {
        projection: projection.key,
        rows,
        start,
        total: projection.rows.len(),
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
    scene: Option<Res<SceneState>>,
    edit: Option<Res<MonsterEdit>>,
    page_size: Option<Res<MonsterListPage>>,
    order: Option<Res<InstinctOrder>>,
    mut list: ResMut<MonsterList>,
) {
    let instinct_first = order.is_some_and(|order| order.instinct_first);
    let rows = page_rows(page_size);
    let model = mode.zip(dynamic).and_then(|(mode, dynamic)| {
        let shown = shown_list(&mode)?;
        let grid = match &*mode {
            InputMode::Menu(stack) => stack.current().filter(|level| {
                level.kind
                    == MenuKind::Provided {
                        route: MenuRoute::Customization,
                        page: FACULTIES_GRID_PAGE,
                    }
            }),
            _ => None,
        };
        let start = match shown.0 {
            SPECIES_PAGE => open.species.start,
            // Beside the grid the list keeps the window it was left at.
            FACULTIES_PAGE => open.faculties.start,
            _ => words.start,
        };
        let mut model = list_model(&providers, &dynamic, &records, shown, start, rows)?;
        if let (FACULTIES_PAGE, Some(scene), Some(edit)) =
            (shown.0, scene.as_deref(), edit.as_deref())
        {
            let slot = level_cursor(&mode, FACULTIES_GRID_PAGE).filter(|_| !instinct_first);
            dim_unaffordable(&mut model.rows, slot, &scene.snapshot, edit, &records);
        }
        if let (Some(grid), Some(edit)) = (grid, edit.as_deref()) {
            let value = slot_value(scene.as_deref(), edit, grid.cursor);
            model.detail = Some(instinct_detail(&records, value.map(u64::from)));
        }
        Some(model)
    });
    if list.0 != model {
        list.0 = model;
    }
}

/// Draws grey each instinct row whose cost does not fit the grid slot `slot`.
/// The row stays enabled for Enter, which returns to the grid. The reference
/// was observed with empty slots only; for a filled one, the cost it holds
/// counts as free.
fn dim_unaffordable(
    rows: &mut [MonsterListRow],
    slot: Option<usize>,
    snapshot: &SceneSnapshot,
    edit: &MonsterEdit,
    data: &InstinctData,
) {
    let Some(roster) = snapshot.monster_roster.as_ref() else {
        return;
    };
    let level = kuluu_render::snapshot::self_jobs(snapshot).map_or(0, |jobs| jobs.main_level);
    let limit = cost_limit(level, roster.tier);
    for row in rows.iter_mut().filter(|row| row.id.0 < TYPE_ROW.0) {
        let fits = u16::try_from(row.id.0).is_ok_and(|value| {
            edit.affords(value, slot, &roster.instincts, limit, |held| {
                data.cost(held)
            })
        });
        row.enabled &= fits;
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
        let monster = snapshot.self_monster.filter(|_| {
            kuluu_snapshot::shows_monster_plate(snapshot.received_clistatus_main_job)
        })?;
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

/// Other players' monipulators read their words and species too
/// (docs/monstrosity-remote-plate-name-source-implement-084c-w576-20261225.json).
fn project_monster_nameplates(
    scene: Option<Res<SceneState>>,
    data: Res<SpeciesData>,
    mut plates: ResMut<MonsterNameplateText>,
) {
    let texts = scene
        .map(|scene| {
            other_monster_names(&scene.snapshot, &data.words, |species| {
                Some(data.table.species(species)?.name)
            })
        })
        .unwrap_or_default();
    if plates.0 != texts {
        plates.0 = texts;
    }
}

fn other_monster_names(
    snapshot: &SceneSnapshot,
    words: &[String],
    species_name: impl Fn(u16) -> Option<String>,
) -> std::collections::HashMap<u32, String> {
    snapshot
        .entities
        .iter()
        .filter(|entity| Some(entity.id) != snapshot.self_char_id)
        .filter_map(|entity| {
            let monster = entity.monster_name?;
            let species = species_name(monster.species)?;
            Some((entity.id, monster_name(words, monster.words, &species)))
        })
        .collect()
}

fn reset(
    mut providers: ResMut<MenuProviders>,
    mut grid: ResMut<MonsterGrid>,
    mut plate: ResMut<OwnNameplateText>,
    mut monster_plates: ResMut<MonsterNameplateText>,
    mut words: ResMut<WordCursor>,
    mut open: ResMut<PageOpen>,
    mut list: ResMut<MonsterList>,
    dynamic: Option<ResMut<DynamicMenu>>,
) {
    providers.clear_route(MenuRoute::Customization);
    list.0 = None;
    grid.0 = None;
    plate.0 = None;
    monster_plates.0.clear();
    *words = WordCursor::default();
    *open = PageOpen::default();
    if let Some(mut dynamic) = dynamic {
        dynamic.set_monipulator_root(false);
        dynamic.set_rows.clear();
        dynamic.row_icons.clear();
    }
}

/// Fixes each open menu window on the variant it opened with.
fn latch_window_variants(scene: Option<Res<SceneState>>, mode: Option<ResMut<InputMode>>) {
    let (Some(scene), Some(mut mode)) = (scene, mode) else {
        return;
    };
    // The record is not shown state, so it must not wake change detection.
    if let InputMode::Menu(stack) = mode.bypass_change_detection() {
        stack.latch_monipulator(scene.snapshot.is_monipulator());
    }
}

fn project_root_rows(
    scene: Option<Res<SceneState>>,
    mode: Option<Res<InputMode>>,
    mut dynamic: ResMut<DynamicMenu>,
) {
    let live = scene.is_some_and(|scene| scene.snapshot.is_monipulator());
    let monipulator = mode.map_or(live, |mode| mode.window_monipulator(MenuKind::Root, live));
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
        vertical: MenuVerticalPolicy::Wrap,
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
                MenuRowAction::OpenPage(FACULTIES_GRID_PAGE),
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

/// The family a species belongs to: itself, or the base species its variant
/// follows in the list order.
fn family_of(order: &[u16], code: u16) -> u16 {
    let at = order.iter().position(|&held| held == code);
    at.and_then(|at| {
        order[..=at]
            .iter()
            .rev()
            .find(|&&held| held < VARIANT_BASE)
            .copied()
    })
    .unwrap_or(code)
}

/// The Species list: the family filter row, then one row per owned species with
/// the help line of its record. Another species of the current family is taken
/// at once, and any other asks first. The current species refuses in
/// [`super::monstrosity_edit::apply_choices`]. The rows are dim outside the Feretory.
fn species_page(
    species: &[(u16, u8)],
    order: &[u16],
    current: Option<u16>,
    record: impl Fn(u16) -> Option<MonipulatorSpecies>,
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
    let family = current.map(|code| family_of(order, code));
    rows.extend(species.iter().filter_map(|&(code, level)| {
        let record = record(code)?;
        let action = if family == Some(family_of(order, code)) {
            MenuRowAction::Domain(MenuActionId(u64::from(code)))
        } else {
            MenuRowAction::OpenPage(SPECIES_CONFIRM_PAGE)
        };
        let help = if record.help.is_empty() {
            record.name.clone()
        } else {
            record.help
        };
        let mut entry = row(
            MenuRowId(u64::from(code)),
            record.name,
            help,
            in_feretory,
            action,
        );
        entry.note = Some(format!("Lv{level}"));
        Some(entry)
    }));
    list_page(MenuVerticalPolicy::Paged(MONSTER_LIST_ROWS), rows)
}

/// The help of the Species list row under the cursor, empty off that list.
fn species_row_help(mode: Option<&InputMode>, list: &MenuPageContent) -> String {
    mode.and_then(|mode| level_cursor(mode, SPECIES_PAGE))
        .and_then(|cursor| list.rows.get(cursor))
        .map_or_else(String::new, |row| row.help.clone())
}

/// The species question's answers. The shared Yes | No window draws them. The
/// help line keeps `help`, the asked species', and the title box is blank.
fn species_question(help: String) -> MenuPageContent {
    yes_no_page(help, MenuRowAction::Domain(SPECIES_CONFIRM_ACTION))
}

/// A question whose two answers stand side by side.
fn yes_no_page(help: String, yes: MenuRowAction) -> MenuPageContent {
    let answer = |id, label: &str, action| row(id, label.into(), help.clone(), true, action);
    let mut question = list_page(
        MenuVerticalPolicy::SideBySide,
        vec![
            answer(YES_ROW, "Yes", yes),
            answer(NO_ROW, "No", MenuRowAction::ClosePage),
        ],
    );
    question.title = String::new();
    question
}

/// The twelve slots of the instinct grid. Each opens the list.
fn grid_page(help: String) -> MenuPageContent {
    let rows = (0..GRID_SLOTS as u64)
        .map(|slot| {
            row(
                MenuRowId(slot),
                format!("Slot {}", slot + 1),
                help.clone(),
                true,
                MenuRowAction::OpenPage(FACULTIES_PAGE),
            )
        })
        .collect();
    list_page(MenuVerticalPolicy::Grid(GRID_COLUMNS), rows)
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
/// the filters keep, in [`instinct_list_key`] order. Remove All and the
/// instincts are dim outside the Feretory.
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
    let mut listed: Vec<_> = data
        .records
        .iter()
        .filter(|record| roster.is_some_and(|roster| roster.owns_instinct(record.value)))
        .filter(|record| filters.matches(record, &data.families))
        .collect();
    listed.sort_by_key(|record| instinct_list_key(record.value));
    rows.extend(listed.into_iter().map(|record| {
        row(
            MenuRowId(u64::from(record.value)),
            record.name.clone(),
            instinct_help.clone(),
            in_feretory,
            MenuRowAction::Domain(MenuActionId(u64::from(record.value))),
        )
    }));
    list_page(MenuVerticalPolicy::Paged(MONSTER_LIST_ROWS), rows)
}

/// The Remove All answers. The shared Yes | No window draws them. The help
/// line keeps `help`, and the title box is blank.
fn remove_all_question(help: String) -> MenuPageContent {
    yes_no_page(help, MenuRowAction::Domain(REMOVE_ALL_ACTION))
}

/// The grid and cost line of the monster status panel, unsent choices included.
fn grid_model(
    mode: Option<&InputMode>,
    snapshot: &SceneSnapshot,
    edit: &MonsterEdit,
    data: &InstinctData,
) -> Option<MonsterGridModel> {
    let roster = snapshot
        .monster_roster
        .as_ref()
        .filter(|_| snapshot.is_monipulator())?;
    let level = kuluu_render::snapshot::self_jobs(snapshot).map_or(0, |jobs| jobs.main_level);
    let cursor = mode.and_then(|mode| level_cursor(mode, FACULTIES_GRID_PAGE));
    let focused = mode.is_some_and(|mode| {
        matches!(mode, InputMode::Menu(stack) if stack.current().is_some_and(|level| {
            level.kind
                == MenuKind::Provided {
                    route: MenuRoute::Customization,
                    page: FACULTIES_GRID_PAGE,
                }
        }))
    });
    Some(MonsterGridModel {
        species: SPECIES_ITEM_BASE.checked_add(roster.species),
        show_cost: mode.is_some_and(|mode| page_on_stack(mode, FACULTIES_GRID_PAGE)),
        combat: snapshot.stats.as_ref().map(|stats| MonsterCombat {
            attack: stats.attack,
            defense: stats.defense,
            resist: stats.resist,
        }),
        cursor,
        focused,
        items: edit
            .effective(&roster.instincts)
            .map(|value| (value != 0).then(|| INSTINCT_ITEM_BASE.wrapping_add(value))),
        cost: edit.total_cost(&roster.instincts, |value| data.cost(value)),
        limit: cost_limit(level, roster.tier),
    })
}

/// The cursor of the topmost open level of `page`.
pub fn level_cursor(mode: &InputMode, page: MenuPageId) -> Option<usize> {
    let InputMode::Menu(stack) = mode else {
        return None;
    };
    stack.levels.iter().rev().find_map(|level| {
        let kind = MenuKind::Provided {
            route: MenuRoute::Customization,
            page,
        };
        (level.kind == kind).then_some(level.cursor)
    })
}

fn project_grid(
    mode: Option<Res<InputMode>>,
    scene: Option<Res<SceneState>>,
    edit: Res<MonsterEdit>,
    data: Res<InstinctData>,
    mut grid: ResMut<MonsterGrid>,
) {
    let model = scene.and_then(|scene| grid_model(mode.as_deref(), &scene.snapshot, &edit, &data));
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
    page_size: Option<Res<MonsterListPage>>,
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
    let species_list = species_page(
        &species,
        &data.order,
        snapshot
            .monster_roster
            .as_ref()
            .map(|roster| roster.species),
        |code| data.table.species(code),
        help(FILTER_HELP),
        snapshot.zone_id == Some(FERETORY_ZONE),
    );
    let asked_help = species_row_help(mode.as_deref(), &species_list);
    let pages = [
        (MenuPageId::ROOT, root_page(help)),
        (SPECIES_PAGE, species_list),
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
        (REMOVE_ALL_PAGE, remove_all_question(help(FACULTIES_HELP))),
        (SPECIES_CONFIRM_PAGE, species_question(asked_help)),
        (FACULTIES_GRID_PAGE, grid_page(help(FACULTIES_HELP))),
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
    let rows = page_rows(page_size);
    for (page, content) in pages.into_iter().chain(word_lists) {
        let content = paged_by(content, rows);
        providers
            .publish_presented(MenuRoute::Customization, OWNER, page, content)
            .expect("Customization owns its pages");
    }
}

/// `content` with its Left and Right page step set to the `rows` shown.
fn paged_by(mut content: MenuPageContent, rows: usize) -> MenuPageContent {
    if let MenuVerticalPolicy::Paged(step) = &mut content.vertical {
        *step = u8::try_from(rows).unwrap_or(*step);
    }
    content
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
    use kuluu_snapshot::Entity;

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

    /// Each Main Menu row and whether it is dim, in an app composed with or
    /// without the Customization plugin.
    fn main_menu(customization: bool, snapshot: SceneSnapshot) -> Vec<(&'static str, bool)> {
        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .insert_state(AppPhase::InGame)
            .init_resource::<DynamicMenu>()
            .insert_resource(SceneState {
                snapshot,
                ..Default::default()
            })
            .insert_resource(InputMode::World)
            .insert_resource(ProviderMenuInputAvailable);
        if customization {
            app.add_plugins(MonstrosityCustomizationPlugin);
        }
        app.update();
        app.update();
        let dynamic = app.world().resource::<DynamicMenu>();
        (0..)
            .map_while(|row| {
                dynamic
                    .root_entry_at(row)
                    .map(|label| (label, dynamic.root_entry_disabled_at(row)))
            })
            .collect()
    }

    fn player(id: u32, monster_name: Option<kuluu_snapshot::MonsterPartyName>) -> Entity {
        Entity {
            id,
            act_index: 0,
            kind: kuluu_snapshot::EntityKind::Pc,
            name: Some("Tester".into()),
            pos: kuluu_snapshot::Vec3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            heading: 0,
            hp_pct: Some(100),
            bt_target_id: 0,
            name_vis: None,
            face_target: 0,
            position_update: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            look: None,
            animation: 0,
            animationsub: 0,
            mount: None,
            status: 0,
            char_flags: Default::default(),
            monstrosity: monster_name.is_some(),
            monster_name,
            costume: None,
        }
    }

    #[test]
    fn another_monipulator_reads_its_words_and_species() {
        const SELF_ID: u32 = 7;
        let rabbit = kuluu_snapshot::MonsterPartyName {
            species: 1,
            words: [0; 2],
        };
        let snapshot = SceneSnapshot {
            self_char_id: Some(SELF_ID),
            entities: vec![
                player(SELF_ID, Some(rabbit)),
                player(8, Some(rabbit)),
                player(9, None),
            ],
            ..Default::default()
        };
        let names = other_monster_names(&snapshot, &[], |species| {
            (species == 1).then(|| "Rabbit".into())
        });
        assert_eq!(
            names,
            std::collections::HashMap::from([(8, "Rabbit".to_string())])
        );
    }

    #[test]
    fn omitting_the_plugin_leaves_the_main_menu_of_another_job_unchanged() {
        let other_job = SceneSnapshot {
            stage: Stage::InZone,
            main_job: 1,
            ..Default::default()
        };
        let without = main_menu(false, other_job.clone());
        assert!(without.iter().any(|(label, _)| *label == "Equipment"));
        assert_eq!(main_menu(true, other_job), without);

        // The same composition does change a monipulator's menu.
        let monster = SceneSnapshot {
            stage: Stage::InZone,
            ..monipulator(FERETORY_ZONE)
        };
        assert_ne!(main_menu(true, monster), without);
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
        assert_eq!(page.vertical, MenuVerticalPolicy::Wrap);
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
        words.follow(3, 249, 11);
        words.follow(14, 249, 11);
        assert_eq!((words.cursor, words.start), (14, 11));
        words.follow(3, 249, 11);
        assert_eq!((words.cursor, words.start), (3, 0));
        words.follow(0, 249, 11);
        assert_eq!(words.start, 0);
        for cursor in 1..=11 {
            words.follow(cursor, 249, 11);
        }
        assert_eq!(words.start, 1);
        words = WordCursor {
            cursor: 240,
            start: 238,
            page: None,
        };
        words.follow(248, 249, 11);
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
            &[1, 0x100, 0x101, 0x102, 2, 3],
            None,
            |code| table.species(code),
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
        assert_eq!(page.vertical, MenuVerticalPolicy::Paged(11));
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
                        &[],
                        Some(current),
                        |code| Some(record(&format!("s{code}"))),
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
            (REMOVE_ALL_PAGE, remove_all_question(String::new())),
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
    fn racial_instincts_list_both_tiers_of_a_race_together() {
        let data = InstinctData {
            records: (0x300..0x30C)
                .map(|value| ffxi_dat::instinct::Instinct {
                    value,
                    name: format!("{value:x}"),
                    log_name: String::new(),
                    description: String::new(),
                    cost: 3,
                })
                .collect(),
            remove_all_label: None,
            families: Vec::new(),
        };
        let owned = MonsterRoster {
            special_instincts: vec![0xFF, 0x0F],
            ..roster()
        };
        let page = faculties_page(
            Some(&owned),
            &data,
            &InstinctFilter::default(),
            std::array::from_fn(|_| String::new()),
            true,
        );
        let labels: Vec<_> = page.rows.iter().skip(3).map(|row| &row.label[..]).collect();
        // Hume, Elvaan, Tarutaru, Mithra and Galka, I then II, then the jobs.
        assert_eq!(
            labels,
            ["300", "305", "301", "306", "302", "307", "303", "308", "304", "309", "30a", "30b"]
        );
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
        assert_eq!(page.vertical, MenuVerticalPolicy::Paged(11));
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
                11,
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
        let model = grid_model(
            None,
            &snapshot,
            &MonsterEdit::default(),
            &InstinctData::default(),
        )
        .expect("grid");
        assert_eq!(model.items[..2], [Some(0x7403), None]);
        assert_eq!(model.cost_value(), "255/50");
        let species = snapshot.monster_roster.as_ref().unwrap().species;
        assert_eq!(model.species, SPECIES_ITEM_BASE.checked_add(species));
        assert!(!model.show_cost);
        assert_eq!(model.combat, None);
        snapshot.stats = Some(kuluu_snapshot::CharStats {
            attack: 564,
            defense: 725,
            resist: [1, 2, 3, 4, 5, 6, 7, 8],
            ..Default::default()
        });
        let grid = stack_of(&[(FACULTIES_GRID_PAGE, 0)]);
        let model = grid_model(
            Some(&grid),
            &snapshot,
            &MonsterEdit::default(),
            &InstinctData::default(),
        )
        .expect("grid");
        assert!(model.show_cost);
        assert_eq!(
            model.combat,
            Some(MonsterCombat {
                attack: 564,
                defense: 725,
                resist: [1, 2, 3, 4, 5, 6, 7, 8],
            })
        );
        assert_eq!(
            grid_model(
                None,
                &SceneSnapshot::default(),
                &MonsterEdit::default(),
                &InstinctData::default()
            ),
            None
        );
    }

    fn record(name: &str) -> MonipulatorSpecies {
        MonipulatorSpecies {
            name: name.into(),
            skills: Vec::new(),
            help: String::new(),
        }
    }

    /// Species 1 with its variant 0x100, then species 2 to 30.
    fn order() -> Vec<u16> {
        [1, 0x100].into_iter().chain(2..=30).collect()
    }

    fn species_list(current: u16) -> MenuPageContent {
        let species: Vec<_> = order().into_iter().map(|code| (code, 99)).collect();
        species_page(
            &species,
            &order(),
            Some(current),
            |code| Some(record(&format!("s{code}"))),
            String::new(),
            true,
        )
    }

    const RESET_QUESTION: &str = "Proceed?";

    /// The input, choice and page-opening systems over the Customization pages,
    /// opened on `page` from the submenu.
    fn menu_app(page: MenuPageId) -> App {
        use super::super::provider_menu::tests::dispatch_app;
        use super::super::provider_menu::NativeProviderMenuSet;

        let providers = published(vec![
            (MenuPageId::ROOT, root_page(|index| index.to_string())),
            (SPECIES_PAGE, species_list(1)),
            (SPECIES_CONFIRM_PAGE, species_question(String::new())),
            (REMOVE_ALL_PAGE, remove_all_question(String::new())),
            (FACULTIES_GRID_PAGE, grid_page("Select faculties.".into())),
            (
                FACULTIES_PAGE,
                faculties_page(
                    Some(&roster()),
                    &instinct_data(),
                    &InstinctFilter::default(),
                    std::array::from_fn(|_| String::new()),
                    true,
                ),
            ),
        ]);
        let kind = |page| MenuKind::Provided {
            route: MenuRoute::Customization,
            page,
        };
        let mut stack = kuluu_render::MenuStack::direct(kind(MenuPageId::ROOT));
        stack.push(kind(page));
        let mut app = dispatch_app(providers, stack);
        let mut help = vec![String::new(); usize::from(SPECIES_RESET_QUESTION)];
        help.push(RESET_QUESTION.into());
        // The character the harness logged in, so the menu is not reset.
        app.world_mut().resource_mut::<SceneState>().snapshot = SceneSnapshot {
            self_char_id: Some(3),
            ..monipulator(FERETORY_ZONE)
        };
        app.insert_resource(StatusText {
            help: ffxi_dat::menu_text::MenuTextTable::from_entries(help),
            ..Default::default()
        })
        .insert_resource(instinct_data())
        .init_resource::<DynamicMenu>()
        .init_resource::<PageOpen>()
        .init_resource::<MonsterEdit>()
        .init_resource::<InstinctFilter>()
        .init_resource::<YesNoPrompt>()
        .add_systems(
            Update,
            (
                super::super::monstrosity_edit::apply_choices
                    .in_set(NativeProviderMenuSet::Effects),
                sync_page_open.after(NativeProviderMenuSet::Effects),
                publish_question.after(sync_page_open),
            ),
        );
        app.update();
        app
    }

    fn instinct_data() -> InstinctData {
        InstinctData {
            records: [3, 4]
                .map(|value| ffxi_dat::instinct::Instinct {
                    value,
                    name: format!("i{value}"),
                    log_name: format!("i{value}"),
                    description: "Cost:2".into(),
                    cost: 2,
                })
                .into(),
            remove_all_label: None,
            families: Vec::new(),
        }
    }

    fn press(app: &mut App, key: bevy::input::keyboard::Key, code: KeyCode) {
        super::super::provider_menu::tests::enter(app, key, code);
        // The second frame applies what the key's action asked for.
        app.update();
        app.update();
    }

    fn confirm(app: &mut App) {
        press(app, bevy::input::keyboard::Key::Enter, KeyCode::Enter);
    }

    fn cancel(app: &mut App) {
        press(app, bevy::input::keyboard::Key::Escape, KeyCode::Escape);
    }

    fn left(app: &mut App) {
        press(
            app,
            bevy::input::keyboard::Key::ArrowLeft,
            KeyCode::ArrowLeft,
        );
    }

    fn right(app: &mut App) {
        press(
            app,
            bevy::input::keyboard::Key::ArrowRight,
            KeyCode::ArrowRight,
        );
    }

    fn up(app: &mut App) {
        press(app, bevy::input::keyboard::Key::ArrowUp, KeyCode::ArrowUp);
    }

    fn down(app: &mut App) {
        press(
            app,
            bevy::input::keyboard::Key::ArrowDown,
            KeyCode::ArrowDown,
        );
    }

    /// The page on top and its cursor.
    fn at(app: &App) -> (MenuPageId, usize) {
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            panic!("menu");
        };
        let level = stack.current().unwrap();
        let MenuKind::Provided { page, .. } = level.kind else {
            panic!("provided page");
        };
        (page, level.cursor)
    }

    fn chosen_species(app: &App) -> Option<u16> {
        app.world().resource::<MonsterEdit>().species()
    }

    fn question(app: &App) -> Option<(String, usize)> {
        app.world().resource::<YesNoPrompt>().0.clone()
    }

    #[test]
    fn another_family_asks_first_with_no_selected_and_yes_takes_it() {
        let mut app = menu_app(SPECIES_PAGE);
        // Row 3 is species 2, two below the current species.
        down(&mut app);
        down(&mut app);
        confirm(&mut app);
        assert_eq!(at(&app), (SPECIES_CONFIRM_PAGE, 1));
        assert_eq!(question(&app), Some((RESET_QUESTION.into(), 1)));
        assert_eq!(chosen_species(&app), None);
        left(&mut app);
        assert_eq!(question(&app), Some((RESET_QUESTION.into(), 0)));
        confirm(&mut app);
        assert_eq!(chosen_species(&app), Some(2));
        assert_eq!(at(&app).0, MenuPageId::ROOT);
        assert_eq!(question(&app), None);
    }

    #[test]
    fn no_and_escape_keep_the_species_and_the_list_position() {
        let mut app = menu_app(SPECIES_PAGE);
        down(&mut app);
        down(&mut app);
        for close in [confirm, cancel] {
            confirm(&mut app);
            close(&mut app);
            assert_eq!(at(&app), (SPECIES_PAGE, 3));
            assert_eq!(chosen_species(&app), None);
            assert_eq!(question(&app), None);
        }
        assert_eq!(app.world().resource::<DynamicMenu>().paged_start, 1);
    }

    #[test]
    fn the_current_species_refuses_and_its_family_is_taken_at_once() {
        use kuluu_render::audio_state::MenuCue;
        let mut app = menu_app(SPECIES_PAGE);
        app.add_message::<MenuCue>();
        assert_eq!(at(&app), (SPECIES_PAGE, 1));
        confirm(&mut app);
        assert_eq!(at(&app), (SPECIES_PAGE, 1));
        assert_eq!(chosen_species(&app), None);
        let mut cues = app.world_mut().resource_mut::<Messages<MenuCue>>();
        assert_eq!(cues.drain().collect::<Vec<_>>(), [MenuCue::Refuse]);
        down(&mut app);
        confirm(&mut app);
        assert_eq!(chosen_species(&app), Some(0x100));
        assert_eq!(at(&app).0, MenuPageId::ROOT);
    }

    #[test]
    fn left_and_right_page_the_species_list_keeping_the_screen_row() {
        // 32 rows: the filter row and 31 species. The last window starts at 21.
        let mut app = menu_app(SPECIES_PAGE);
        let shown = |app: &App| (at(app).1, app.world().resource::<DynamicMenu>().paged_start);
        down(&mut app);
        down(&mut app);
        assert_eq!(shown(&app), (3, 1));
        right(&mut app);
        assert_eq!(shown(&app), (14, 12));
        right(&mut app);
        assert_eq!(shown(&app), (23, 21));
        right(&mut app);
        assert_eq!(shown(&app), (31, 21));
        right(&mut app);
        down(&mut app);
        assert_eq!(shown(&app), (31, 21));
        left(&mut app);
        assert_eq!(shown(&app), (20, 10));
        left(&mut app);
        assert_eq!(shown(&app), (10, 0));
        left(&mut app);
        assert_eq!(shown(&app), (0, 0));
        up(&mut app);
        assert_eq!(shown(&app), (0, 0));
    }

    #[test]
    fn the_grid_opens_top_left_and_its_arrows_wrap() {
        let mut app = menu_app(FACULTIES_GRID_PAGE);
        assert_eq!(at(&app), (FACULTIES_GRID_PAGE, 0));
        left(&mut app);
        assert_eq!(at(&app).1, 3);
        up(&mut app);
        assert_eq!(at(&app).1, 11);
        right(&mut app);
        assert_eq!(at(&app).1, 8);
        for _ in 0..3 {
            right(&mut app);
        }
        down(&mut app);
        assert_eq!(at(&app).1, 3);
    }

    #[test]
    fn escape_steps_from_the_list_to_the_grid_cell_then_to_the_submenu() {
        let mut app = menu_app(FACULTIES_GRID_PAGE);
        right(&mut app);
        confirm(&mut app);
        assert_eq!(at(&app), (FACULTIES_PAGE, 0));
        cancel(&mut app);
        assert_eq!(at(&app), (FACULTIES_GRID_PAGE, 1));
        cancel(&mut app);
        assert_eq!(at(&app).0, MenuPageId::ROOT);
        let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() else {
            panic!("menu");
        };
        stack.push(MenuKind::Provided {
            route: MenuRoute::Customization,
            page: FACULTIES_GRID_PAGE,
        });
        app.update();
        assert_eq!(at(&app), (FACULTIES_GRID_PAGE, 1));
    }

    #[test]
    fn an_equip_fills_the_grid_cell_and_the_list_opens_on_it_again() {
        let mut app = menu_app(FACULTIES_GRID_PAGE);
        right(&mut app);
        confirm(&mut app);
        // Past Refine by cost and Remove All to the second instinct.
        for _ in 0..4 {
            down(&mut app);
        }
        confirm(&mut app);
        assert_eq!(at(&app), (FACULTIES_GRID_PAGE, 1));
        let edit = app.world().resource::<MonsterEdit>();
        assert_eq!(edit.effective(&roster().instincts)[..2], [0, 4]);
        confirm(&mut app);
        assert_eq!(at(&app), (FACULTIES_PAGE, 4));
        cancel(&mut app);
        // An empty cell opens on the row last under the cursor.
        right(&mut app);
        confirm(&mut app);
        assert_eq!(at(&app), (FACULTIES_PAGE, 4));
    }

    #[test]
    fn the_window_key_picks_the_instinct_before_its_slot() {
        use bevy::input::keyboard::Key;
        use kuluu_render::audio_state::MenuCue;
        use kuluu_render::keybinds::KeyBind;
        use kuluu_render::{Action, Bindings};
        let mut app = menu_app(FACULTIES_GRID_PAGE);
        app.add_message::<MenuCue>()
            .insert_resource(Bindings::from_pairs([
                (Action::SelectActiveWindow, KeyBind::new(KeyCode::KeyF)),
                (Action::NavConfirm, KeyBind::new(KeyCode::Enter)),
                (Action::NavCancel, KeyBind::new(KeyCode::Escape)),
                (Action::NavDown, KeyBind::new(KeyCode::ArrowDown)),
                (Action::NavRight, KeyBind::new(KeyCode::ArrowRight)),
            ]));
        super::super::monstrosity_order::build(&mut app);
        let window = |app: &mut App| press(app, Key::Character("f".into()), KeyCode::KeyF);
        let heard = |app: &mut App| {
            let mut cues = app.world_mut().resource_mut::<Messages<MenuCue>>();
            cues.drain().collect::<Vec<_>>()
        };
        let held = |app: &App| {
            let edit = app.world().resource::<MonsterEdit>();
            edit.effective(&roster().instincts)[..3].to_vec()
        };
        right(&mut app);
        window(&mut app);
        assert_eq!(at(&app), (FACULTIES_PAGE, 0));
        assert_eq!(heard(&mut app), [MenuCue::Switch]);
        for _ in 0..4 {
            down(&mut app);
        }
        confirm(&mut app);
        assert_eq!(at(&app), (FACULTIES_GRID_PAGE, 1));
        assert_eq!(heard(&mut app), [MenuCue::Confirm]);
        assert_eq!(held(&app), [0, 0, 0], "it waits");
        right(&mut app);
        confirm(&mut app);
        assert_eq!(held(&app), [0, 0, 4]);
        assert_eq!(at(&app), (FACULTIES_GRID_PAGE, 2));
        assert!(heard(&mut app).is_empty(), "a placed instinct is silent");

        // The list keeps its row, and the way back drops the wait.
        window(&mut app);
        assert_eq!(at(&app), (FACULTIES_PAGE, 4));
        confirm(&mut app);
        assert_eq!(at(&app), (FACULTIES_GRID_PAGE, 2), "the slot that has it");
        window(&mut app);
        window(&mut app);
        assert_eq!(at(&app), (FACULTIES_GRID_PAGE, 2));
        // Nothing waits, so the slot opens its list.
        confirm(&mut app);
        assert_eq!(at(&app), (FACULTIES_PAGE, 4));
        assert_eq!(held(&app), [0, 0, 4]);
    }

    /// Publishes an instinct list of the three fixed rows and 30 instincts.
    /// Scale 1 shows the full page of 11 rows; scale 2 over the log shows fewer.
    #[test]
    fn left_and_right_page_by_the_rows_the_window_shows() {
        for rows in [usize::from(MONSTER_LIST_ROWS), 6] {
            let mut app = menu_app(FACULTIES_GRID_PAGE);
            app.insert_resource(MonsterListPage(rows));
            publish_long_instinct_list(&mut app);
            let mut providers = app.world_mut().resource_mut::<MenuProviders>();
            let projection = providers
                .projection(MenuRoute::Customization, FACULTIES_PAGE)
                .unwrap();
            let content = MenuPageContent {
                title: projection.title.clone(),
                rows: projection.rows.clone(),
                vertical: projection.vertical,
                presentation: projection.presentation,
            };
            providers
                .publish_presented(
                    MenuRoute::Customization,
                    OWNER,
                    FACULTIES_PAGE,
                    paged_by(content, rows),
                )
                .unwrap();
            confirm(&mut app);
            let shown = |app: &App| (at(app).1, app.world().resource::<DynamicMenu>().paged_start);
            right(&mut app);
            assert_eq!(shown(&app), (rows, rows));
            left(&mut app);
            assert_eq!(shown(&app), (0, 0));
        }
    }

    fn publish_long_instinct_list(app: &mut App) {
        let data = InstinctData {
            records: (3..33)
                .map(|value| ffxi_dat::instinct::Instinct {
                    value,
                    name: format!("i{value}"),
                    log_name: format!("i{value}"),
                    description: String::new(),
                    cost: 1,
                })
                .collect(),
            remove_all_label: None,
            families: Vec::new(),
        };
        let owned = MonsterRoster {
            instinct_tiers: vec![0xFF; 16],
            ..roster()
        };
        app.world_mut()
            .resource_mut::<MenuProviders>()
            .publish_presented(
                MenuRoute::Customization,
                OWNER,
                FACULTIES_PAGE,
                faculties_page(
                    Some(&owned),
                    &data,
                    &InstinctFilter::default(),
                    std::array::from_fn(|_| String::new()),
                    true,
                ),
            )
            .unwrap();
    }

    #[test]
    fn the_type_submenu_enables_families_whose_instincts_are_not_owned() {
        let mut app = menu_app(FACULTIES_PAGE);
        // Species 1 (owned) is a beast and species 2 (not owned) an aquan.
        app.insert_resource(InstinctData {
            families: vec![0, 13, 1],
            records: [3, 6]
                .map(|value| ffxi_dat::instinct::Instinct {
                    value,
                    name: format!("i{value}"),
                    log_name: String::new(),
                    description: String::new(),
                    cost: 2,
                })
                .into(),
            remove_all_label: None,
        });
        confirm(&mut app);
        assert_eq!(
            app.world().resource::<InstinctFilter>().view(),
            Some(kuluu_render::hud::monster_filter::MonsterFilterView::Type {
                cursor: 0,
                enabled: 1 | 1 << 12,
            })
        );
    }

    #[test]
    fn remove_all_leaves_the_list_beside_the_grid_scrolled() {
        let mut app = menu_app(FACULTIES_GRID_PAGE);
        app.init_resource::<WordCursor>()
            .init_resource::<MonsterList>()
            .add_systems(Update, project_list.after(sync_page_open));
        publish_long_instinct_list(&mut app);
        confirm(&mut app);
        for _ in 0..12 {
            down(&mut app);
        }
        // Back up to Remove All, which is then the first row in view.
        for _ in 0..10 {
            up(&mut app);
        }
        let start = |app: &App| {
            app.world()
                .resource::<MonsterList>()
                .0
                .as_ref()
                .unwrap()
                .start
        };
        assert_eq!((at(&app), start(&app)), ((FACULTIES_PAGE, 2), 2));
        confirm(&mut app);
        let asked = |app: &App| {
            let prompt = &app.world().resource::<YesNoPrompt>().0;
            prompt.as_ref().map(|(question, _)| question.clone())
        };
        assert_eq!(asked(&app).as_deref(), Some(REMOVE_ALL_QUESTION));
        left(&mut app);
        confirm(&mut app);
        assert_eq!(at(&app).0, FACULTIES_GRID_PAGE);
        assert_eq!(start(&app), 2);
        assert_eq!(asked(&app), None);
    }

    #[test]
    fn left_and_right_page_the_instinct_list_by_eleven_and_clamp() {
        let mut app = menu_app(FACULTIES_GRID_PAGE);
        // The last window of the 33 rows starts at 22.
        publish_long_instinct_list(&mut app);
        confirm(&mut app);
        let shown = |app: &App| (at(app).1, app.world().resource::<DynamicMenu>().paged_start);
        for _ in 0..4 {
            down(&mut app);
        }
        assert_eq!(shown(&app), (4, 0));
        right(&mut app);
        assert_eq!(shown(&app), (15, 11));
        right(&mut app);
        assert_eq!(shown(&app), (26, 22));
        right(&mut app);
        assert_eq!(shown(&app), (32, 22));
        right(&mut app);
        assert_eq!(shown(&app), (32, 22));
        left(&mut app);
        assert_eq!(shown(&app), (21, 11));
        left(&mut app);
        assert_eq!(shown(&app), (10, 0));
        left(&mut app);
        assert_eq!(shown(&app), (0, 0));
        left(&mut app);
        assert_eq!(shown(&app), (0, 0));
    }

    fn equipped(app: &App) -> [u16; 2] {
        let stored = app
            .world()
            .resource::<SceneState>()
            .snapshot
            .monster_roster
            .as_ref()
            .unwrap()
            .instincts;
        let slots = app.world().resource::<MonsterEdit>().effective(&stored);
        [slots[0], slots[1]]
    }

    fn store_in_first_cell(app: &mut App, value: u16) {
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .monster_roster
            .as_mut()
            .unwrap()
            .instincts[0] = value;
        app.update();
    }

    #[test]
    fn the_equipped_row_from_its_own_cell_removes_and_returns_to_the_grid() {
        let mut app = menu_app(FACULTIES_GRID_PAGE);
        store_in_first_cell(&mut app, 3);
        confirm(&mut app);
        assert_eq!(at(&app), (FACULTIES_PAGE, 3));
        confirm(&mut app);
        assert_eq!(at(&app), (FACULTIES_GRID_PAGE, 0));
        assert_eq!(equipped(&app), [0, 0]);
    }

    #[test]
    fn an_instinct_another_cell_holds_changes_nothing_and_returns_to_the_grid() {
        let mut app = menu_app(FACULTIES_GRID_PAGE);
        store_in_first_cell(&mut app, 3);
        right(&mut app);
        confirm(&mut app);
        for _ in 0..3 {
            down(&mut app);
        }
        confirm(&mut app);
        assert_eq!(at(&app), (FACULTIES_GRID_PAGE, 1));
        assert_eq!(equipped(&app), [3, 0]);
    }

    #[test]
    fn a_too_costly_instinct_returns_to_the_grid_and_equips_nothing() {
        let mut app = menu_app(FACULTIES_GRID_PAGE);
        app.world_mut().resource_mut::<InstinctData>().records[1].cost = 200;
        confirm(&mut app);
        for _ in 0..4 {
            down(&mut app);
        }
        confirm(&mut app);
        assert_eq!(at(&app), (FACULTIES_GRID_PAGE, 0));
        assert_eq!(equipped(&app), [0, 0]);
    }

    #[test]
    fn a_too_costly_instinct_row_is_dim() {
        let mut data = instinct_data();
        // The limit of the harness character is 50.
        for record in &mut data.records {
            record.cost = 30;
        }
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
        let mut snapshot = monipulator(FERETORY_ZONE);
        snapshot.monster_roster.as_mut().unwrap().instincts[0] = 3;
        let enabled = |slot| {
            let mut model = list_model(
                &providers,
                &DynamicMenu::default(),
                &data,
                (FACULTIES_PAGE, Some(0), None),
                0,
                11,
            )
            .expect("list");
            dim_unaffordable(
                &mut model.rows,
                Some(slot),
                &snapshot,
                &MonsterEdit::default(),
                &data,
            );
            model.rows.iter().map(|row| row.enabled).collect::<Vec<_>>()
        };
        // Filled cell, then an empty one.
        assert_eq!(enabled(0), [true, true, true, true, true]);
        assert_eq!(enabled(1), [true, true, true, true, false]);
    }

    #[test]
    fn remove_all_returns_to_the_grid_on_yes_and_stays_in_the_list_on_no() {
        let mut app = menu_app(FACULTIES_GRID_PAGE);
        store_in_first_cell(&mut app, 3);
        right(&mut app);
        confirm(&mut app);
        down(&mut app);
        down(&mut app);
        confirm(&mut app);
        assert_eq!(at(&app), (REMOVE_ALL_PAGE, 1));
        assert_eq!(question(&app), Some((REMOVE_ALL_QUESTION.into(), 1)));
        confirm(&mut app);
        assert_eq!(at(&app), (FACULTIES_PAGE, 2));
        assert_eq!(question(&app), None);
        assert_eq!(equipped(&app), [3, 0]);
        confirm(&mut app);
        up(&mut app);
        assert_eq!(at(&app), (REMOVE_ALL_PAGE, 1));
        left(&mut app);
        assert_eq!(question(&app), Some((REMOVE_ALL_QUESTION.into(), 0)));
        confirm(&mut app);
        assert_eq!(at(&app), (FACULTIES_GRID_PAGE, 1));
        assert_eq!(equipped(&app), [0, 0]);
        confirm(&mut app);
        assert_eq!(at(&app), (FACULTIES_PAGE, 2));
    }

    #[test]
    fn an_empty_cell_reopens_on_the_last_cursor_row_while_faculties_is_open() {
        let mut app = menu_app(FACULTIES_GRID_PAGE);
        confirm(&mut app);
        for _ in 0..4 {
            down(&mut app);
        }
        cancel(&mut app);
        confirm(&mut app);
        assert_eq!(at(&app), (FACULTIES_PAGE, 4));
        cancel(&mut app);
        cancel(&mut app);
        let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() else {
            panic!("menu");
        };
        stack.push(MenuKind::Provided {
            route: MenuRoute::Customization,
            page: FACULTIES_GRID_PAGE,
        });
        app.update();
        confirm(&mut app);
        assert_eq!(at(&app), (FACULTIES_PAGE, 0));
    }

    #[test]
    fn the_species_question_keeps_the_row_help_and_blanks_the_title() {
        let mut list = species_list(1);
        list.rows[3].help = "Behemoth".into();
        let open = stack_of(&[(SPECIES_PAGE, 3), (SPECIES_CONFIRM_PAGE, 1)]);
        let question = species_question(species_row_help(Some(&open), &list));
        assert!(question.title.is_empty());
        assert!(question.rows.iter().all(|row| row.help == "Behemoth"));
    }

    #[test]
    fn the_filter_rows_are_headers_and_remove_all_warns() {
        assert_eq!(row_kind(SPECIES_PAGE, FILTER_ROW), MonsterRowKind::Header);
        assert_eq!(row_kind(FACULTIES_PAGE, TYPE_ROW), MonsterRowKind::Header);
        assert_eq!(row_kind(FACULTIES_PAGE, COST_ROW), MonsterRowKind::Header);
        assert_eq!(
            row_kind(FACULTIES_PAGE, REMOVE_ALL_ROW),
            MonsterRowKind::RemoveAll
        );
        assert_eq!(row_kind(FACULTIES_PAGE, MenuRowId(3)), MonsterRowKind::Item);
        assert_eq!(
            row_kind(DESCRIPTOR_PAGES[0], FILTER_ROW),
            MonsterRowKind::Item
        );
    }

    #[test]
    fn a_grid_cell_reads_select_faculties() {
        let page = grid_page("Select faculties.".into());
        assert_eq!(page.rows.len(), GRID_SLOTS);
        assert!(page.rows.iter().all(|row| row.help == "Select faculties."));
    }
}
