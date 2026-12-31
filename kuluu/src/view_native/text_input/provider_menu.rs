use super::*;
use bevy::app::PluginGroupBuilder;
use kuluu_render::hud::menu_navigation::{
    MenuActionId, MenuNavigationSet, MenuPageId, MenuProviderHovered, MenuProviderRow,
    MenuProviders, MenuRoute, MenuRowAction, MenuRowSelection, MenuVerticalPolicy,
    ProviderMenuInputAvailable,
};

/// Feature owners validate domain effects after navigation resolves a current enabled row.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProviderMenuAction {
    pub selection: MenuRowSelection,
    pub action: MenuActionId,
}

pub struct NativeCommandMenuPlugins;

impl PluginGroup for NativeCommandMenuPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>()
            .add_group(kuluu_render::hud::command_menu::CommandMenuPlugins)
            .add_group(kuluu_render::journal_metadata::JournalMetadataPlugins)
            .add_group(kuluu_render::command_text::OriginalCommandTextPlugins)
            .add_group(kuluu_render::catalogue_text::OriginalCatalogueTextPlugins)
            .add(kuluu_render::hud::catalogue_menu::CatalogueAppearancePlugin::matched_october())
            .add(kuluu_render::hud::catalogue_menu::CatalogueOrdinaryTypographyPlugin)
            .add_group(kuluu_render::catalogue_art::CatalogueArtPlugins)
            .add(kuluu_render::catalogue_panel_gate::CataloguePanelGatePlugin)
            .add_group(kuluu_render::spell_catalog::OriginalSpellCatalogPlugins)
            .add(NativeProviderMenuInputPlugin)
            .add(super::engaged_action_menu::EngagedActionMenuPlugin)
            .add(super::AttackKeyPlugin)
            .add(super::party_menu::PartyMenuActionsPlugin)
            .add(super::party_menu_input::PartyMenuInputPlugin)
            .add(super::search_menu::SearchMenuPlugin)
            .add(super::search_comment::SearchCommentPlugin)
            .add(super::search_criteria::SearchCriteriaPlugin)
            .add(super::friend_list_menu::FriendListMenuPlugin)
            .add(super::blacklist_menu::BlacklistMenuPlugin)
            .add(super::player_search::PlayerSearchUiPlugin)
            .add(super::party_requests::PartyRequestsPlugin)
            .add(super::player_comment::PlayerCommentPlugin)
            .add(super::link_menu_session::LinkMenuSessionPlugin)
            .add(super::assist_moderation::AssistModerationPlugin)
            .add(crate::view_native::slash_commands::SearchCommandsPlugin)
            .add(super::settings_menu::SettingsMenuPlugin)
            .add(super::commands_row_memory::CommandsRowMemoryPlugin)
            .add(super::equipment_menu::EquipmentMenuPlugin)
            .add(super::equipment_compare::EquipmentComparePlugin)
            .add(super::monstrosity_menu::MonstrosityCustomizationPlugin)
            .add(super::monstrosity_edit::MonstrosityEditPlugin)
            .add(
                kuluu_render::hud::monster_filter::MonsterFilterPresentationPlugin::new(OnEnter(
                    crate::view_native::AppPhase::InGame,
                )),
            )
            .add(
                kuluu_render::hud::monster_list::MonsterListPresentationPlugin::new(OnEnter(
                    crate::view_native::AppPhase::InGame,
                )),
            )
            .add(super::automaton_menu::AutomatonEquipmentMenuPlugin)
            .add(super::inventory_menu::InventoryMenuPlugin)
            .add(super::window_card_page::WindowCardPagePlugin)
            .add(super::maze_monger::MazeMongerPlugin)
            .add(kuluu_render::hud::world_commands::WorldCommandsPresentationPlugin)
            .add(super::world_commands::WorldCommandsPlugin)
            .add(super::world_commands::conflict_rows::ConflictSelfCommandsPlugin)
            .add(super::chat_availability::ChatAvailabilityPlugin)
            .add(super::combat_vitals::CombatVitalsProjectionPlugin)
            .add(kuluu_render::hud::combat_vitals_driver::CombatVitalsPulseDriverPlugin)
            .add(kuluu_render::byte_space_ui::ByteSpaceUiPlugin)
            .add(kuluu_render::original_numeric_art::OriginalNumericArtPlugin)
            .add(kuluu_render::hud::combat_vitals_presentation::CombatVitalsPresentationPlugin)
            .add(
                kuluu_render::hud::view_house::ViewHousePresentationPlugin::new(OnEnter(
                    crate::view_native::AppPhase::InGame,
                )),
            )
            .add(super::view_house::ViewHouseMenuPlugin)
            .add(kuluu_render::hud::help_desk::HelpDeskPresentationPlugin)
            .add(super::help_desk::HelpDeskMenuPlugin)
            .add(kuluu_render::hud::help_desk_list::HelpDeskListPlugin)
            .add(kuluu_render::hud::help_desk_page::PrimerPagePresentationPlugin)
            .add(super::help_desk_pages::HelpDeskPagesPlugin)
            .add(super::help_desk_support::HelpDeskSupportPlugin)
            .add(kuluu_render::hud::linkshell::LinkshellPresentationPlugin)
            .add(super::linkshell::LinkshellMenuPlugin)
            .add(kuluu_render::hud::unity_info::UnityInfoPresentationPlugin)
            .add(super::unity::UnityMenuPlugin)
            .add(kuluu_render::hud::progression_panel::ProgressionPresentationPlugin)
            .add(super::progression::ProgressionMenuPlugin)
            .add(kuluu_render::hud::alter_ego_panel::AlterEgoPanelPlugin)
            .add(super::alter_ego_points::AlterEgoPointsPlugin)
            .add(kuluu_render::hud::trust_ascension_panel::TrustAscensionPanelPlugin)
            .add(super::trust_ascension::TrustAscensionPlugin)
            .add(kuluu_render::hud::vanabout_list::VanaboutListPresentationPlugin)
            .add(super::quests_menu::QuestsMenuPlugin)
            .add(kuluu_render::hud::quest_journal::QuestJournalPresentationPlugin)
            .add(super::quest_journal::QuestJournalPlugin)
            .add(super::mission_journal::MissionJournalPlugin)
            .add(kuluu_render::hud::vanabout_detail::VanaboutDetailPresentationPlugin)
            .add(super::vanabout_removal::VanaboutRemovalPlugin)
            .add(super::eminence::EminencePlugin)
            .add(kuluu_render::hud::own_bazaar::OwnBazaarPresentationPlugin)
            .add(super::bazaar::BazaarPlugin)
            .add(kuluu_render::hud::synthesis::SynthesisPresentationPlugin)
            .add(super::synthesis::SynthesisPlugin)
            .add(kuluu_render::hud::conquest_map::ConquestMapContentPlugin)
            .add(kuluu_render::hud::conquest_presenter::ConquestPresentationPlugin)
            .add(kuluu_render::hud::region_maps::RegionMapsPresentationPlugin)
            .add(crate::view_native::conquest::RegionInfoMenuPlugin)
            .add(crate::view_native::conquest::ConquestProviderPlugin)
            .add(kuluu_render::hud::catalogue_menu::MagicMenuPresentationPlugin)
            .add(kuluu_render::hud::catalogue_menu::AbilityMenuPresentationPlugin)
            .add(super::catalogue_menu::MagicMenuPlugin)
            .add(super::catalogue_menu::AbilityMenuPlugin)
    }
}

/// The serial legacy input readers call this owner's coordinator before legacy dispatch.
pub struct NativeProviderMenuInputPlugin;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NativeProviderMenuSet {
    Dispatch,
    Handoff,
    /// Feature owners consume semantic actions and publish resulting page data here.
    Effects,
    Settle,
}

#[derive(Resource, Default)]
struct ProviderMenuBoundary {
    close: bool,
}

impl Plugin for NativeProviderMenuInputPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::{input::handle_input_system, AppPhase};
        app.insert_resource(ProviderMenuInputAvailable)
            .init_resource::<ProviderMenuBoundary>()
            .add_message::<ProviderMenuAction>()
            .configure_sets(
                Update,
                MenuNavigationSet::Input
                    .before(handle_input_system)
                    .before(super::text_input_system),
            )
            .configure_sets(
                Update,
                (
                    NativeProviderMenuSet::Dispatch,
                    NativeProviderMenuSet::Handoff,
                    NativeProviderMenuSet::Effects,
                    NativeProviderMenuSet::Settle,
                )
                    .chain(),
            )
            .configure_sets(
                Update,
                MenuNavigationSet::Presentation.after(NativeProviderMenuSet::Settle),
            )
            .configure_sets(
                Update,
                MenuNavigationSet::Pointer.before(super::mouse_nav_dispatch_system),
            )
            .add_systems(
                Update,
                reconcile_provider_navigation
                    .in_set(MenuNavigationSet::Input)
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(
                Update,
                finish_provider_handoff.in_set(NativeProviderMenuSet::Handoff),
            )
            .add_systems(
                Update,
                settle_provider_cursor.in_set(NativeProviderMenuSet::Settle),
            )
            .add_systems(OnExit(AppPhase::InGame), reset_provider_navigation);
    }
}

#[derive(SystemParam)]
pub struct ProviderMenuBridge<'w> {
    catalogue_memory: Option<ResMut<'w, super::catalogue_menu::CatalogueCategoryMemory>>,
    providers: Option<Res<'w, MenuProviders>>,
    boundary: Option<ResMut<'w, ProviderMenuBoundary>>,
    available: Option<Res<'w, ProviderMenuInputAvailable>>,
    actions: Option<ResMut<'w, Messages<ProviderMenuAction>>>,
    sort_requests:
        Option<ResMut<'w, Messages<kuluu_render::hud::catalogue_menu::CatalogueSortRequested>>>,
    page_steps: Option<ResMut<'w, Messages<kuluu_render::hud::catalogue_menu::CataloguePageStep>>>,
    world_right:
        Option<ResMut<'w, Messages<kuluu_render::hud::world_commands::WorldCommandsRight>>>,
    trust_keys: Option<ResMut<'w, Messages<super::trust_ascension::TrustEditorKey>>>,
    job_point_side: Option<ResMut<'w, super::progression::SideCursor>>,
    help_desk: Option<Res<'w, super::help_desk_pages::HelpDeskData>>,
    primer_page: Option<ResMut<'w, kuluu_render::hud::help_desk_page::PrimerPageView>>,
    config: Option<ResMut<'w, super::help_desk_pages::HelpDeskConfig>>,
    instinct_filter: Option<ResMut<'w, super::monstrosity_filter::InstinctFilter>>,
    journal_top: Option<ResMut<'w, kuluu_render::hud::quest_journal::QuestJournalTop>>,
    page_turns: Option<ResMut<'w, Messages<kuluu_render::hud::list_page_turn::ListPageTurn>>>,
    modifiers: super::held_modifiers::HeldModifiers<'w>,
}

#[derive(Clone, Copy)]
enum NavigationInput {
    Up,
    Down,
    Left,
    Right,
    Cancel,
    Confirm,
    Hover(MenuRowSelection),
    Activate(MenuRowSelection),
    Other,
}

#[derive(Default, Debug, PartialEq, Eq)]
struct NavigationResult {
    action: Option<ProviderMenuAction>,
    close: bool,
    page_step: Option<kuluu_render::hud::catalogue_menu::CataloguePageStep>,
}

fn filter_key(key: &Key, bindings: &Bindings) -> Option<super::monstrosity_filter::FilterKey> {
    use super::monstrosity_filter::FilterKey;
    [
        (Action::NavUp, FilterKey::Up),
        (Action::NavDown, FilterKey::Down),
        (Action::NavLeft, FilterKey::Left),
        (Action::NavRight, FilterKey::Right),
        (Action::NavConfirm, FilterKey::Confirm),
        (Action::NavCancel, FilterKey::Cancel),
    ]
    .into_iter()
    .find_map(|(action, input)| bindings.matches_logical(action, key).then_some(input))
}

fn active_selection(providers: &MenuProviders, stack: &MenuStack) -> Option<MenuRowSelection> {
    let level = stack.current()?;
    let MenuKind::Provided { route, page } = level.kind else {
        return None;
    };
    let projection = providers.projection(route, page)?;
    Some(MenuRowSelection {
        projection: projection.key,
        row: projection.rows.get(level.cursor)?.id,
    })
}

fn activate(
    providers: &MenuProviders,
    stack: &mut MenuStack,
    selection: MenuRowSelection,
) -> NavigationResult {
    let mut result = NavigationResult::default();
    let Some(level) = stack.current() else {
        return result;
    };
    if level.kind
        != (MenuKind::Provided {
            route: selection.projection.route,
            page: selection.projection.page,
        })
    {
        return result;
    }
    let Ok(row) = providers.resolve(selection) else {
        return result;
    };
    let Some(projection) =
        providers.projection(selection.projection.route, selection.projection.page)
    else {
        return result;
    };
    let Some(cursor) = projection
        .rows
        .iter()
        .position(|row| row.id == selection.row)
    else {
        return result;
    };
    stack.current_mut().expect("active provided page").cursor = cursor;
    match row.action {
        MenuRowAction::ReadOnly => {}
        MenuRowAction::OpenPage(page) => {
            let route = selection.projection.route;
            if providers.projection(route, page).is_some() {
                if route == MenuRoute::Magic
                    && selection.projection.page
                        == kuluu_render::hud::world_commands::MAGIC_CATEGORIES
                    && stack.world_commands_caller
                        == Some(kuluu_render::input_mode::WorldCommandsCaller::MagicCategories)
                {
                    stack.pop();
                }
                stack.push(MenuKind::Provided { route, page });
            }
        }
        MenuRowAction::ClosePage => result.close = !stack.pop(),
        MenuRowAction::ReturnToRoot => {
            let route = selection.projection.route;
            while stack.current().is_some_and(|level| {
                matches!(level.kind, MenuKind::Provided { route: at, page }
                    if at == route && page != MenuPageId::ROOT)
            }) {
                if !stack.pop() {
                    result.close = true;
                    break;
                }
            }
        }
        MenuRowAction::Domain(action) => {
            result.action = Some(ProviderMenuAction { selection, action })
        }
    }
    result
}

/// The next enabled row after `cursor` in the pressed direction, wrapping.
/// The cursor stays when no other row is enabled.
fn wrap_enabled_step(rows: &[MenuProviderRow], cursor: usize, back: bool) -> usize {
    let count = rows.len();
    (1..count)
        .map(|offset| {
            if back {
                (cursor + count - offset) % count
            } else {
                (cursor + offset) % count
            }
        })
        .find(|&next| rows[next].enabled)
        .unwrap_or(cursor)
}

/// One arrow press on a [`MenuVerticalPolicy::Grid`] page of `count` rows.
fn grid_step(cursor: usize, count: usize, columns: usize, input: NavigationInput) -> usize {
    if count == 0 || columns == 0 {
        return 0;
    }
    let cursor = cursor.min(count - 1);
    let (line, column) = (cursor - cursor % columns, cursor % columns);
    match input {
        NavigationInput::Up => (cursor + count - columns) % count,
        NavigationInput::Down => (cursor + columns) % count,
        NavigationInput::Left => line + (column + columns - 1) % columns,
        NavigationInput::Right => line + (column + 1) % columns,
        _ => cursor,
    }
}

/// Replaces the current page with `page`, from its first row. The parent
/// list's cursor moves to the row that opens `page`, so Cancel lands there.
fn show_sideways(
    providers: &MenuProviders,
    stack: &mut MenuStack,
    route: MenuRoute,
    page: MenuPageId,
) {
    let depth = stack.levels.len();
    if let Some(parent) = depth.checked_sub(2).and_then(|i| stack.levels.get_mut(i)) {
        if let MenuKind::Provided {
            page: parent_page, ..
        } = parent.kind
        {
            let opener = providers.projection(route, parent_page).and_then(|list| {
                list.rows
                    .iter()
                    .position(|row| row.action == MenuRowAction::OpenPage(page))
            });
            if let Some(row) = opener {
                parent.cursor = row;
            }
        }
    }
    if let Some(level) = stack.current_mut() {
        level.kind = MenuKind::Provided { route, page };
        level.cursor = 0;
    }
}

fn navigate(
    providers: &MenuProviders,
    stack: &mut MenuStack,
    input: NavigationInput,
) -> NavigationResult {
    let mut result = NavigationResult::default();
    let Some(level) = stack.current() else {
        return result;
    };
    let MenuKind::Provided { route, page } = level.kind else {
        return result;
    };
    let side_back = matches!(input, NavigationInput::Left) && stack.current_is_side();
    if matches!(input, NavigationInput::Cancel) {
        let return_row = providers.projection(route, page).and_then(|projection| {
            projection
                .rows
                .iter()
                .position(|row| row.action == MenuRowAction::ReturnToRoot)
        });
        if let Some(index) = return_row {
            if let Some(level) = stack.current_mut() {
                level.cursor = index;
            }
            return result;
        }
    }
    if side_back || matches!(input, NavigationInput::Cancel) {
        let closes_parent = matches!(input, NavigationInput::Cancel)
            && super::linkshell::cancel_closes_parent(MenuKind::Provided { route, page });
        result.close = !stack.pop();
        if closes_parent && !result.close {
            result.close = !stack.pop();
        }
        return result;
    }
    let Some(projection) = providers.projection(route, page) else {
        return result;
    };
    if let (NavigationInput::Left | NavigationInput::Right, Some(sideways)) =
        (&input, projection.presentation.sideways)
    {
        show_sideways(providers, stack, route, sideways);
        return result;
    }
    match input {
        NavigationInput::Up
        | NavigationInput::Down
        | NavigationInput::Left
        | NavigationInput::Right => {
            let count = projection.rows.len();
            if let MenuVerticalPolicy::Grid(columns) = projection.vertical {
                let next = grid_step(level.cursor, count, usize::from(columns), input);
                if let Some(level) = stack.current_mut() {
                    level.cursor = next;
                }
                return result;
            }
            let side_by_side = projection.vertical == MenuVerticalPolicy::SideBySide;
            let along =
                side_by_side == matches!(input, NavigationInput::Left | NavigationInput::Right);
            if let (MenuVerticalPolicy::Paged(rows) | MenuVerticalPolicy::WrapPaged(rows), false) =
                (projection.vertical, along)
            {
                let forward = !matches!(input, NavigationInput::Left);
                let next = kuluu_render::hud::menu::page_cursor(
                    level.cursor,
                    count,
                    usize::from(rows),
                    forward,
                );
                if matches!(projection.vertical, MenuVerticalPolicy::WrapPaged(_)) {
                    result.page_step = Some(kuluu_render::hud::catalogue_menu::CataloguePageStep {
                        route,
                        page,
                        forward,
                    });
                }
                if let Some(level) = stack.current_mut() {
                    level.cursor = next;
                }
            } else if count > 0 && along {
                let cursor = level.cursor.min(count - 1);
                let back = matches!(input, NavigationInput::Up | NavigationInput::Left);
                let next = match (back, projection.vertical) {
                    (true, MenuVerticalPolicy::Clamp | MenuVerticalPolicy::Paged(_)) => {
                        cursor.saturating_sub(1)
                    }
                    (false, MenuVerticalPolicy::Clamp | MenuVerticalPolicy::Paged(_)) => {
                        (cursor + 1).min(count - 1)
                    }
                    (_, MenuVerticalPolicy::WrapEnabled) => {
                        wrap_enabled_step(&projection.rows, cursor, back)
                    }
                    (true, _) => (cursor + count - 1) % count,
                    (false, _) => (cursor + 1) % count,
                };
                if let Some(level) = stack.current_mut() {
                    level.cursor = next;
                }
            }
        }
        NavigationInput::Confirm => {
            if let Some(selection) = active_selection(providers, stack) {
                result = activate(providers, stack, selection);
            }
        }
        NavigationInput::Activate(selection) => {
            result = activate(providers, stack, selection);
        }
        NavigationInput::Hover(selection) => {
            if selection.projection == projection.key && providers.resolve(selection).is_ok() {
                if let Some(cursor) = projection
                    .rows
                    .iter()
                    .position(|row| row.id == selection.row)
                {
                    if let Some(level) = stack.current_mut() {
                        level.cursor = cursor;
                    }
                }
            }
        }
        NavigationInput::Cancel | NavigationInput::Other => {}
    }
    result
}

/// Step the title arrows of a quest region list or a mission page with wrap.
/// The new page opens with its cursor on the first row.
fn step_quest_region(stack: &mut MenuStack, step: i64) -> bool {
    let Some(level) = stack.current_mut() else {
        return false;
    };
    let MenuKind::Provided { route, page } = level.kind else {
        return false;
    };
    let next = match route {
        MenuRoute::Quests => kuluu_render::hud::quest_journal::step_region(page, step),
        MenuRoute::Missions => kuluu_render::hud::quest_journal::step_mission(page, step),
        _ => None,
    };
    let Some(next) = next else {
        return false;
    };
    level.kind = MenuKind::Provided { route, page: next };
    level.cursor = 0;
    true
}

/// Step the title arrows on a primer topic's entries page with wrap. The new
/// topic opens with its cursor on the first row.
fn step_help_desk_topic(stack: &mut MenuStack, count: usize, step: i64) -> bool {
    let Some(level) = stack.current() else {
        return false;
    };
    let MenuKind::Provided {
        route: MenuRoute::HelpDesk,
        page,
    } = level.kind
    else {
        return false;
    };
    let Some(index) = super::help_desk_pages::topic_index(page) else {
        return false;
    };
    if count == 0 {
        return false;
    }
    let next = (index as i64 + step).rem_euclid(count as i64) as usize;
    if let Some(level) = stack.current_mut() {
        level.kind = MenuKind::Provided {
            route: MenuRoute::HelpDesk,
            page: super::help_desk_pages::topic_page(next),
        };
        level.cursor = 0;
    }
    true
}

impl ProviderMenuBridge<'_> {
    /// Pages a quest or mission list while a modifier is held; without one Left and Right turn its
    /// title (docs/charts/input-window-gamepad.md). Returns whether it took the key.
    fn page_journal(&mut self, stack: &mut MenuStack, forward: bool) -> bool {
        use kuluu_render::hud::quest_journal::{step_mission, step_region};
        if !self.modifiers.sideways().pages() {
            return false;
        }
        let (Some(top), Some(providers)) =
            (self.journal_top.as_deref_mut(), self.providers.as_deref())
        else {
            return false;
        };
        let Some(level) = stack.current_mut() else {
            return false;
        };
        let MenuKind::Provided { route, page } = level.kind else {
            return false;
        };
        let titled = match route {
            MenuRoute::Quests => step_region(page, 0).is_some(),
            MenuRoute::Missions => step_mission(page, 0).is_some(),
            _ => false,
        };
        let Some(list) = providers.projection(route, page).filter(|_| titled) else {
            return false;
        };
        level.cursor = top.page(page, level.cursor, list.rows.len(), forward);
        true
    }

    /// Pages the other provider lists that give bare Left and Right another use or none: the
    /// support pages, the primer entries, the Records of Eminence lists, a job's Job Points and the
    /// Alter Ego Points. The support pages and the two merit lists page without a modifier.
    /// Returns whether it took the key.
    fn page_list(&mut self, stack: &mut MenuStack, forward: bool) -> bool {
        use super::progression::{MERIT_CATEGORIES, MERIT_HP_MP};
        let (Some(turns), Some(providers)) =
            (self.page_turns.as_deref_mut(), self.providers.as_deref())
        else {
            return false;
        };
        let Some(level) = stack.current_mut() else {
            return false;
        };
        let MenuKind::Provided { route, page } = level.kind else {
            return false;
        };
        let bare =
            route == MenuRoute::Progression && [MERIT_CATEGORIES, MERIT_HP_MP].contains(&page);
        // A support page scrolls with bare Left and Right.
        let scrolls = route == MenuRoute::HelpDesk && super::help_desk_pages::is_support_page(page);
        if !bare && !scrolls && !self.modifiers.sideways().pages() {
            return false;
        }
        let Some(list) = providers
            .projection(route, page)
            .filter(|list| list.vertical != MenuVerticalPolicy::SideBySide)
        else {
            return false;
        };
        match route {
            MenuRoute::HelpDesk
                if scrolls || super::help_desk_pages::topic_index(page).is_some() => {}
            MenuRoute::Quests | MenuRoute::Progression => {}
            // The panel draws every row, so a turn goes to an end.
            MenuRoute::AlterEgo => {
                level.cursor = if forward {
                    list.rows.len().saturating_sub(1)
                } else {
                    0
                };
                return true;
            }
            _ => return false,
        }
        turns.write(kuluu_render::hud::list_page_turn::ListPageTurn { forward });
        true
    }

    pub(super) fn chat_return_valid(
        &self,
        checkpoint: &kuluu_render::input_mode::CommandsChatReturn,
        snapshot: &kuluu_snapshot::SceneSnapshot,
    ) -> bool {
        self.available.is_some()
            && checkpoint.selection.projection.route == MenuRoute::WorldCommands
            && checkpoint.selection.projection.page == MenuPageId::ROOT
            && checkpoint.selection.row
                == kuluu_render::hud::world_commands::WorldCommand::Chat.id()
            && checkpoint.stack.current().is_some_and(|level| {
                level.kind
                    == MenuKind::Provided {
                        route: MenuRoute::WorldCommands,
                        page: MenuPageId::ROOT,
                    }
            })
            && snapshot.stage == kuluu_snapshot::Stage::InZone
            && snapshot.self_char_id == Some(checkpoint.entry.self_id)
            && snapshot.zone_generation == checkpoint.entry.zone_generation
            && self.providers.as_ref().is_some_and(|providers| {
                providers.resolve(checkpoint.selection).is_ok()
                    && providers
                        .projection(checkpoint.source.route, checkpoint.source.page)
                        .is_some_and(|page| page.key == checkpoint.source)
            })
    }

    pub(super) fn chat_transfer_valid(
        &self,
        selection: MenuRowSelection,
        entry: kuluu_render::input_mode::WorldCommandsEntry,
        snapshot: &kuluu_snapshot::SceneSnapshot,
    ) -> bool {
        self.available.is_some()
            && selection.projection.route == MenuRoute::WorldCommands
            && snapshot.stage == kuluu_snapshot::Stage::InZone
            && snapshot.self_char_id == Some(entry.self_id)
            && snapshot.zone_generation == entry.zone_generation
            && self
                .providers
                .as_deref()
                .is_some_and(|providers| providers.resolve(selection).is_ok())
    }

    pub(super) fn target_origin_valid(
        &self,
        origin: Option<&kuluu_render::input_mode::ProviderTargetOrigin>,
        snapshot: &kuluu_snapshot::SceneSnapshot,
    ) -> bool {
        let Some(origin) = origin else {
            return true;
        };
        self.available.is_some()
            && snapshot.stage == kuluu_snapshot::Stage::InZone
            && snapshot.self_char_id == Some(origin.self_id)
            && snapshot.zone_generation == origin.zone_generation
            && self
                .providers
                .as_deref()
                .is_some_and(|providers| providers.resolve(origin.selection).is_ok())
    }

    fn remember_catalogue(&mut self, stack: &MenuStack) {
        if let Some(memory) = self.catalogue_memory.as_deref_mut() {
            if let Some(level) = stack.current() {
                if let MenuKind::Provided {
                    route: MenuRoute::Magic,
                    page,
                } = level.kind
                {
                    if let Some(focus_page) = super::catalogue_menu::magic_focus_page(page) {
                        if let Some(row) = self
                            .providers
                            .as_deref()
                            .and_then(|providers| providers.projection(MenuRoute::Magic, page))
                            .and_then(|projection| projection.rows.get(level.cursor))
                        {
                            memory.magic.insert(focus_page, row.id);
                        }
                    }
                }
            }
            if let Some(level) = stack.levels.iter().find(|level| {
                level.kind
                    == (MenuKind::Provided {
                        route: MenuRoute::Abilities,
                        page: MenuPageId::ROOT,
                    })
            }) {
                memory.abilities = level.cursor;
            }
            if let Some((page, focus_page, cursor)) =
                stack.current().and_then(|level| match level.kind {
                    MenuKind::Provided {
                        route: MenuRoute::Abilities,
                        page,
                    } => super::catalogue_menu::sort_focus_page(MenuRoute::Abilities, page)
                        // A group list opens on its first row each time.
                        .filter(|focus| super::ability_groups::group_of_page(*focus).is_none())
                        .map(|focus| (page, focus, level.cursor)),
                    _ => None,
                })
            {
                if let Some(row) = self
                    .providers
                    .as_deref()
                    .and_then(|providers| providers.projection(MenuRoute::Abilities, page))
                    .and_then(|projection| projection.rows.get(cursor))
                {
                    memory.ability_rows.insert(focus_page, row.id);
                }
            }
        }
    }

    fn restore_catalogue_child(&self, stack: &mut MenuStack, previous: Option<MenuKind>) {
        let Some(level) = stack.current_mut() else {
            return;
        };
        let MenuKind::Provided {
            route: route @ (MenuRoute::Magic | MenuRoute::Abilities),
            page,
        } = level.kind
        else {
            return;
        };
        if super::catalogue_menu::is_sort_page(route, page)
            || page == MenuPageId::ROOT
            || Some(level.kind) == previous
        {
            return;
        }
        let remembered = self.catalogue_memory.as_deref().and_then(|memory| {
            if route == MenuRoute::Magic {
                memory.magic.get(&page)
            } else {
                memory.ability_rows.get(&page)
            }
        });
        if let Some(index) = remembered.and_then(|id| {
            self.providers
                .as_deref()
                .and_then(|providers| providers.projection(route, page))
                .and_then(|projection| projection.rows.iter().position(|row| row.id == *id))
        }) {
            level.cursor = index;
        }
    }

    fn closing(&self) -> bool {
        self.boundary
            .as_ref()
            .is_some_and(|boundary| boundary.close)
    }
    fn emit(&mut self, action: Option<ProviderMenuAction>) {
        if let (Some(actions), Some(action)) = (&mut self.actions, action) {
            actions.write(action);
        }
    }

    pub(super) fn open_direct(&self, kind: MenuKind) -> Option<InputMode> {
        let MenuKind::Provided { route, page } = kind else {
            return None;
        };
        if self.closing() || self.available.is_none() {
            return None;
        }
        let providers = self.providers.as_deref()?;
        providers.owner(route)?;
        providers.projection(route, page)?;
        Some(InputMode::Menu(MenuStack::direct(kind)))
    }

    pub(super) fn confirm_root(
        &self,
        stack: &mut MenuStack,
        dynamic: &kuluu_render::hud::menu::DynamicMenu,
    ) -> bool {
        if self.closing() {
            return true;
        }
        let Some(level) = stack.current() else {
            return false;
        };
        if level.kind != MenuKind::Root {
            return false;
        }
        if dynamic.has_monipulator_root() && dynamic.root_entry_disabled_at(level.cursor) {
            return true;
        }
        let Some(route) = dynamic.root_provider_route(level.cursor) else {
            return false;
        };
        let Some(providers) = self
            .providers
            .as_deref()
            .filter(|_| self.available.is_some())
        else {
            return true;
        };
        if providers.owner(route).is_some()
            && providers.projection(route, MenuPageId::ROOT).is_some()
        {
            stack.push(MenuKind::Provided {
                route,
                page: MenuPageId::ROOT,
            });
            if route == MenuRoute::Abilities {
                if let Some(memory) = self.catalogue_memory.as_deref() {
                    stack.current_mut().expect("opened category page").cursor = memory.abilities;
                }
            }
        }
        true
    }

    pub(super) fn chat_opener_candidate(
        &self,
        key: &Key,
        bindings: &Bindings,
        stack: &MenuStack,
    ) -> Option<MenuRowSelection> {
        use kuluu_render::hud::world_commands::{WorldChatMode, WorldCommand, CHAT_MODES};
        if self.closing()
            || self.available.is_none()
            || !bindings.matches_logical(Action::NavConfirm, key)
        {
            return None;
        }
        let providers = self.providers.as_deref()?;
        let selection = active_selection(providers, stack)?;
        if selection.projection.route != MenuRoute::WorldCommands {
            return None;
        }
        let row = providers.resolve(selection).ok()?;
        if row.action != MenuRowAction::Domain(MenuActionId(row.id.0)) {
            return None;
        }
        ((selection.projection.page == MenuPageId::ROOT
            && WorldCommand::from_id(row.id) == Some(WorldCommand::Chat))
            || (selection.projection.page == CHAT_MODES
                && WorldChatMode::from_id(row.id).is_some()))
        .then_some(selection)
    }

    /// Some means this owner consumed the key, even when it produces no transition.
    pub(super) fn key(
        &mut self,
        key: &Key,
        bindings: &Bindings,
        stack: &mut MenuStack,
        dynamic: &kuluu_render::hud::menu::DynamicMenu,
    ) -> Option<Option<InputMode>> {
        if self.closing() {
            return Some(None);
        }
        if let Some(config) = self.config.as_deref_mut() {
            if config.prompt_cursor().is_some() {
                if bindings.matches_logical(Action::NavLeft, key)
                    || bindings.matches_logical(Action::NavRight, key)
                {
                    config.prompt_sideways();
                } else if bindings.matches_logical(Action::NavConfirm, key) {
                    config.confirm_prompt();
                } else if bindings.matches_logical(Action::NavCancel, key) {
                    config.close_prompt();
                }
                return Some(None);
            }
        }
        if self
            .primer_page
            .as_deref()
            .is_some_and(|view| view.is_open())
        {
            if bindings.matches_logical(Action::NavConfirm, key) {
                if let Some(view) = self.primer_page.as_deref_mut() {
                    view.advance();
                }
            } else if bindings.matches_logical(Action::NavCancel, key) {
                if let Some(view) = self.primer_page.as_deref_mut() {
                    view.close();
                }
            }
            return Some(None);
        }
        if let Some(filter) = self.instinct_filter.as_deref_mut() {
            if super::monstrosity_filter::takes_keys(filter, stack) {
                if let Some(input) = filter_key(key, bindings) {
                    filter.key(input);
                }
                return Some(None);
            }
        }
        // The Celestite editor holds two windows on one page, so it reads its
        // own keys.
        if let Some(input) = super::trust_ascension::editor_key(key, bindings, stack) {
            if let Some(keys) = self.trust_keys.as_deref_mut() {
                keys.write(input);
                return Some(None);
            }
        }
        if bindings.matches_logical(Action::NavConfirm, key) && self.confirm_root(stack, dynamic) {
            return Some(None);
        }
        if !stack
            .current()
            .is_some_and(|level| matches!(level.kind, MenuKind::Provided { .. }))
        {
            return None;
        }
        if let Some(level) = stack.current() {
            if let MenuKind::Provided {
                route: route @ (MenuRoute::Magic | MenuRoute::Abilities),
                page,
            } = level.kind
            {
                let rows = self
                    .providers
                    .as_deref()
                    .and_then(|providers| providers.projection(route, page))
                    .map_or(0, |projection| projection.rows.len());
                let asked = super::catalogue_menu::sort_box_key(
                    route,
                    page,
                    bindings.matches_logical(Action::NavCancel, key),
                    bindings.matches_logical(Action::SelectActiveWindow, key),
                    rows,
                );
                if asked == Some(super::catalogue_menu::SortBoxKey::Ignored) {
                    return Some(None);
                }
                let cancel = asked == Some(super::catalogue_menu::SortBoxKey::Cancel);
                let opens = asked == Some(super::catalogue_menu::SortBoxKey::Open)
                    && super::catalogue_menu::group_sort_published(
                        self.providers.as_deref(),
                        route,
                        page,
                    );
                if cancel || opens {
                    if let (Some(events), Some(projection), Some(_)) = (
                        self.sort_requests.as_deref_mut(),
                        self.providers
                            .as_deref()
                            .and_then(|providers| providers.projection(route, page)),
                        self.available.as_deref(),
                    ) {
                        events.write(kuluu_render::hud::catalogue_menu::CatalogueSortRequested {
                            projection: projection.key,
                            cancel,
                            window: bindings.matches_logical(Action::SelectActiveWindow, key),
                        });
                    }
                    return Some(None);
                }
            }
        }
        let topic_step = if bindings.matches_logical(Action::NavLeft, key) {
            Some(-1i64)
        } else if bindings.matches_logical(Action::NavRight, key) {
            Some(1)
        } else {
            None
        };
        if let Some(step) = topic_step {
            if self.page_journal(stack, step > 0) || self.page_list(stack, step > 0) {
                return Some(None);
            }
            let count = self
                .help_desk
                .as_deref()
                .and_then(|data| data.primer.as_ref())
                .map_or(0, |primer| primer.topics().len());
            let swapped = self
                .job_point_side
                .as_deref_mut()
                .is_some_and(|memory| super::progression::swap_side(stack, memory));
            if swapped || step_help_desk_topic(stack, count, step) || step_quest_region(stack, step)
            {
                return Some(None);
            }
        }
        if bindings.matches_logical(Action::NavRight, key)
            && stack.current().is_some_and(|level| {
                matches!(
                    level.kind,
                    MenuKind::Provided {
                        route: MenuRoute::WorldCommands,
                        page,
                    } if page == MenuPageId::ROOT
                        || page == kuluu_render::hud::world_commands::CHAT_MODES
                )
            })
        {
            if let (Some(events), Some(providers), Some(_)) = (
                &mut self.world_right,
                self.providers.as_deref(),
                self.available.as_deref(),
            ) {
                if let Some(selection) = active_selection(providers, stack) {
                    events.write(kuluu_render::hud::world_commands::WorldCommandsRight(
                        selection,
                    ));
                }
            }
            return Some(None);
        }
        let input = if bindings.matches_logical(Action::NavUp, key) {
            NavigationInput::Up
        } else if bindings.matches_logical(Action::NavDown, key) {
            NavigationInput::Down
        } else if bindings.matches_logical(Action::NavLeft, key) {
            NavigationInput::Left
        } else if bindings.matches_logical(Action::NavRight, key) {
            NavigationInput::Right
        } else if bindings.matches_logical(Action::NavCancel, key) {
            NavigationInput::Cancel
        } else if bindings.matches_logical(Action::NavConfirm, key) {
            NavigationInput::Confirm
        } else {
            NavigationInput::Other
        };
        self.remember_catalogue(stack);
        let previous = stack.current().map(|level| level.kind);
        let result = self
            .providers
            .as_deref()
            .filter(|_| self.available.is_some())
            .map(|providers| navigate(providers, stack, input))
            .unwrap_or_default();
        self.restore_catalogue_child(stack, previous);
        self.remember_catalogue(stack);
        self.emit(result.action);
        if let (Some(steps), Some(step)) = (&mut self.page_steps, result.page_step) {
            steps.write(step);
        }
        Some(result.close.then_some(InputMode::World))
    }

    pub(super) fn pointer(
        &mut self,
        stack: &mut MenuStack,
        selection: Option<MenuRowSelection>,
    ) -> bool {
        if self.closing() {
            return true;
        }
        if self.filter_open(stack) {
            return true;
        }
        if self
            .config
            .as_deref()
            .is_some_and(|config| config.prompt_cursor().is_some())
        {
            return true;
        }
        if self
            .primer_page
            .as_deref()
            .is_some_and(|view| view.is_open())
        {
            return true;
        }
        let provided = stack
            .current()
            .is_some_and(|level| matches!(level.kind, MenuKind::Provided { .. }));
        if provided {
            self.remember_catalogue(stack);
            let previous = stack.current().map(|level| level.kind);
            if let (Some(providers), Some(selection), Some(_)) = (
                self.providers.as_deref(),
                selection,
                self.available.as_deref(),
            ) {
                let result = navigate(providers, stack, NavigationInput::Activate(selection));
                self.restore_catalogue_child(stack, previous);
                self.remember_catalogue(stack);
                self.emit(result.action);
                if result.close {
                    if let Some(boundary) = self.boundary.as_deref_mut() {
                        boundary.close = true;
                    }
                }
            }
        }
        provided || selection.is_some()
    }

    /// An instinct filter window covers the pointer's rows.
    fn filter_open(&self, stack: &MenuStack) -> bool {
        self.instinct_filter
            .as_deref()
            .is_some_and(|filter| super::monstrosity_filter::takes_keys(filter, stack))
    }

    pub(super) fn hover(&mut self, stack: &mut MenuStack, event: &MenuProviderHovered) {
        if self.closing() || self.filter_open(stack) {
            return;
        }
        if let Some(providers) = self
            .providers
            .as_deref()
            .filter(|_| self.available.is_some())
        {
            navigate(providers, stack, NavigationInput::Hover(event.0));
        }
        self.remember_catalogue(stack);
    }
}

fn reconcile_provider_navigation(
    mut mode: ResMut<InputMode>,
    providers: Option<Res<MenuProviders>>,
    available: Option<Res<ProviderMenuInputAvailable>>,
    scene: Option<Res<SceneState>>,
    mut previous: Local<Option<(Option<u32>, u64)>>,
    mut boundary: ResMut<ProviderMenuBoundary>,
    mut catalogue_memory: Option<ResMut<super::catalogue_menu::CatalogueCategoryMemory>>,
    mut primer_page: Option<ResMut<kuluu_render::hud::help_desk_page::PrimerPageView>>,
    mut config: Option<ResMut<super::help_desk_pages::HelpDeskConfig>>,
) {
    boundary.close = false;
    let context = scene
        .as_ref()
        .map(|scene| (scene.snapshot.self_char_id, scene.snapshot.zone_generation));
    let changed = previous.is_some() && *previous != context;
    *previous = context;
    let page_view_valid = !changed
        && match &*mode {
            InputMode::Menu(stack) => stack.current().is_some_and(|level| {
                matches!(
                    level.kind,
                    MenuKind::Provided {
                        route: MenuRoute::HelpDesk,
                        page,
                    } if super::help_desk_pages::topic_index(page).is_some()
                )
            }),
            _ => false,
        };
    if !page_view_valid {
        if let Some(view) = primer_page.as_deref_mut() {
            view.close();
        }
    }
    let config_valid = !changed
        && match &*mode {
            InputMode::Menu(stack) => stack.current().is_some_and(|level| {
                level.kind
                    == (MenuKind::Provided {
                        route: MenuRoute::HelpDesk,
                        page: super::help_desk_pages::CONFIG_PAGE,
                    })
            }),
            _ => false,
        };
    if !config_valid {
        if let Some(config) = config.as_deref_mut() {
            config.close_prompt();
        }
    }
    if changed {
        if let Some(memory) = catalogue_memory.as_deref_mut() {
            memory.focus = None;
        }
    }
    if let InputMode::SubTarget(state) = &*mode {
        if let Some(origin) = &state.provider_origin {
            let valid = !changed
                && available.is_some()
                && scene.as_ref().is_some_and(|scene| {
                    scene.snapshot.stage == kuluu_snapshot::Stage::InZone
                        && scene.snapshot.self_char_id == Some(origin.self_id)
                        && scene.snapshot.zone_generation == origin.zone_generation
                })
                && providers
                    .as_ref()
                    .is_some_and(|providers| providers.resolve(origin.selection).is_ok());
            if !valid {
                *mode = InputMode::World;
            }
        }
        return;
    }
    let InputMode::Menu(stack) = &mut *mode else {
        return;
    };
    if changed
        && stack
            .levels
            .iter()
            .any(|level| matches!(level.kind, MenuKind::Provided { .. }))
    {
        boundary.close = true;
        return;
    }
    if let Some(level) = stack.current() {
        if let MenuKind::Provided { route, page } = level.kind {
            let valid = available.is_some()
                && providers.as_ref().is_some_and(|providers| {
                    providers.owner(route).is_some() && providers.projection(route, page).is_some()
                });
            if !valid {
                boundary.close = true;
            } else if let Some(projection) =
                providers.as_ref().and_then(|p| p.projection(route, page))
            {
                if let Some(level) = stack.current_mut() {
                    if let Some(focus) = catalogue_memory.as_deref().and_then(|memory| memory.focus)
                    {
                        if focus.projection.route == route
                            && focus.projection.page == page
                            && focus.projection != projection.key
                        {
                            if let Some(index) =
                                projection.rows.iter().position(|row| row.id == focus.row)
                            {
                                level.cursor = index;
                            }
                        }
                    }
                    level.cursor = level.cursor.min(projection.rows.len().saturating_sub(1));
                }
            }
        }
    }
}

fn finish_provider_handoff(
    mut mode: ResMut<InputMode>,
    mut boundary: ResMut<ProviderMenuBoundary>,
) {
    if std::mem::take(&mut boundary.close) {
        if let InputMode::Menu(stack) = &*mode {
            if stack
                .levels
                .iter()
                .any(|level| matches!(level.kind, MenuKind::Provided { .. }))
            {
                *mode = InputMode::World;
            }
        }
    }
}

fn settle_provider_cursor(
    mut mode: ResMut<InputMode>,
    providers: Option<Res<MenuProviders>>,
    mut catalogue_memory: Option<ResMut<super::catalogue_menu::CatalogueCategoryMemory>>,
) {
    let InputMode::Menu(stack) = &mut *mode else {
        return;
    };
    let Some(level) = stack.current_mut() else {
        return;
    };
    if let MenuKind::Provided { route, page } = level.kind {
        if let Some(projection) = providers.as_ref().and_then(|p| p.projection(route, page)) {
            level.cursor = level.cursor.min(projection.rows.len().saturating_sub(1));
            if matches!(route, MenuRoute::Magic | MenuRoute::Abilities) {
                if let Some(memory) = catalogue_memory.as_deref_mut() {
                    if route == MenuRoute::Magic {
                        if let (Some(focus_page), Some(row)) = (
                            super::catalogue_menu::magic_focus_page(page),
                            projection.rows.get(level.cursor),
                        ) {
                            memory.magic.insert(focus_page, row.id);
                        }
                    }
                    memory.focus = projection
                        .rows
                        .get(level.cursor)
                        .map(|row| MenuRowSelection {
                            projection: projection.key,
                            row: row.id,
                        });
                }
            }
        }
    }
}

/// Whether the root page of `route` came to the front since the last call. `open`
/// holds whether it was there.
pub(super) fn root_opened(mode: Option<&InputMode>, route: MenuRoute, open: &mut bool) -> bool {
    let root = MenuKind::Provided {
        route,
        page: MenuPageId::ROOT,
    };
    let now = matches!(
        mode,
        Some(InputMode::Menu(stack)) if stack.current().is_some_and(|level| level.kind == root)
    );
    let was_open = std::mem::replace(open, now);
    now && !was_open
}

#[cfg(test)]
mod root_opened_tests {
    use super::*;

    #[test]
    fn a_root_page_opens_once_until_it_leaves_the_front() {
        let at = |page| {
            InputMode::Menu(MenuStack::direct(MenuKind::Provided {
                route: MenuRoute::Unity,
                page,
            }))
        };
        let (root, child) = (at(MenuPageId::ROOT), at(MenuPageId(2)));
        let mut open = false;
        let mut opened = |mode: &InputMode| root_opened(Some(mode), MenuRoute::Unity, &mut open);
        assert!(opened(&root));
        assert!(!opened(&root));
        assert!(!opened(&child));
        assert!(opened(&root));
        assert!(!root_opened(Some(&root), MenuRoute::Quests, &mut false));
    }
}

pub(super) fn apply_sort_navigation(
    mut requests: MessageReader<super::catalogue_menu::CatalogueSortNavigation>,
    mut mode: ResMut<InputMode>,
    providers: Res<MenuProviders>,
    available: Option<Res<ProviderMenuInputAvailable>>,
    mut cues: super::window_cues::LevelCues,
) {
    for request in requests.read() {
        let InputMode::Menu(stack) = &mut *mode else {
            continue;
        };
        if available.is_none()
            || !stack.current().is_some_and(|level| {
                level.kind
                    == MenuKind::Provided {
                        route: request.route,
                        page: request.origin.page,
                    }
            })
            || !providers
                .projection(request.route, request.origin.page)
                .is_some_and(|page| page.key == request.origin)
        {
            continue;
        }
        if !providers
            .projection(request.route, request.origin.page)
            .is_some_and(|origin| {
                stack
                    .current()
                    .is_some_and(|level| level.cursor <= origin.rows.len().saturating_sub(1))
            })
        {
            continue;
        }
        if request.sync_list
            && !providers
                .projection(request.route, request.list_page)
                .is_some_and(|base| request.list_cursor <= base.rows.len().saturating_sub(1))
        {
            continue;
        }
        let Some(retained) = stack
            .levels
            .len()
            .checked_sub(request.pop)
            .filter(|count| *count > 0)
        else {
            continue;
        };
        let destination_kind = request
            .push
            .map_or(stack.levels[retained - 1].kind, |page| MenuKind::Provided {
                route: request.route,
                page,
            });
        if destination_kind
            != (MenuKind::Provided {
                route: request.route,
                page: request.destination.page,
            })
        {
            continue;
        }
        let Some(destination) = providers
            .projection(request.route, request.destination.page)
            .filter(|page| page.key == request.destination)
        else {
            continue;
        };
        if request.cursor > destination.rows.len().saturating_sub(1) {
            continue;
        }
        if request.sync_list
            && stack.levels.iter().any(|level| {
                if let MenuKind::Provided { route, page } = level.kind {
                    if route == request.route
                        && super::catalogue_menu::sort_focus_page(route, page)
                            == Some(request.list_page)
                    {
                        return !providers.projection(request.route, page).is_some_and(
                            |projection| {
                                request.list_cursor <= projection.rows.len().saturating_sub(1)
                            },
                        );
                    }
                }
                false
            })
        {
            continue;
        }
        if request.window {
            cues.report([kuluu_render::audio_state::MenuCue::Switch]);
        }
        if request.sync_list {
            for level in &mut stack.levels {
                if matches!(level.kind,MenuKind::Provided {route,page} if route==request.route && super::catalogue_menu::sort_focus_page(route,page)==Some(request.list_page))
                {
                    level.cursor = request.list_cursor;
                }
            }
        }
        for _ in 0..request.pop {
            stack.pop();
        }
        if let Some(page) = request.push {
            stack.push(MenuKind::Provided {
                route: request.route,
                page,
            });
        }
        if let Some(level) = stack.current_mut() {
            level.cursor = request.cursor;
        }
    }
}

fn reset_provider_navigation(
    mut mode: ResMut<InputMode>,
    providers: Option<ResMut<MenuProviders>>,
    mut primer_page: Option<ResMut<kuluu_render::hud::help_desk_page::PrimerPageView>>,
    mut config: Option<ResMut<super::help_desk_pages::HelpDeskConfig>>,
) {
    if let Some(mut providers) = providers {
        providers.clear_projections();
    }
    if let Some(view) = primer_page.as_deref_mut() {
        view.close();
    }
    if let Some(config) = config.as_deref_mut() {
        config.close_prompt();
    }
    let owned = match &*mode {
        InputMode::Menu(stack) => stack
            .levels
            .iter()
            .any(|level| matches!(level.kind, MenuKind::Provided { .. })),
        InputMode::SubTarget(state) => state.provider_origin.is_some(),
        _ => false,
    };
    if owned {
        *mode = InputMode::World;
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use kuluu_render::hud::menu_navigation::{MenuProviderId, MenuRoute, MenuRowId};

    const OWNER: MenuProviderId = MenuProviderId("navigation-test");
    const ROUTE: MenuRoute = MenuRoute::Missions;

    fn row(id: u64, enabled: bool, action: MenuRowAction) -> MenuProviderRow {
        MenuProviderRow {
            note: None,
            id: MenuRowId(id),
            label: format!("Row {id}"),
            help: String::new(),
            enabled,
            action,
        }
    }

    #[test]
    fn wrap_enabled_steps_past_disabled_rows_and_wraps() {
        let rows = [
            row(0, true, MenuRowAction::ReadOnly),
            row(1, true, MenuRowAction::ReadOnly),
            row(2, false, MenuRowAction::ReadOnly),
        ];
        assert_eq!(wrap_enabled_step(&rows, 1, false), 0);
        assert_eq!(wrap_enabled_step(&rows, 0, true), 1);
        assert_eq!(wrap_enabled_step(&rows, 2, false), 0);
    }

    fn fixture() -> (MenuProviders, MenuStack) {
        let mut providers = MenuProviders::default();
        providers.register(ROUTE, OWNER).unwrap();
        providers
            .publish(
                ROUTE,
                OWNER,
                MenuPageId::ROOT,
                MenuVerticalPolicy::Clamp,
                "Root".into(),
                vec![
                    row(10, true, MenuRowAction::OpenPage(MenuPageId(1))),
                    row(20, false, MenuRowAction::Domain(MenuActionId(20))),
                    row(30, true, MenuRowAction::Domain(MenuActionId(30))),
                ],
            )
            .unwrap();
        providers
            .publish(
                ROUTE,
                OWNER,
                MenuPageId(1),
                MenuVerticalPolicy::Wrap,
                "Child".into(),
                vec![
                    row(40, true, MenuRowAction::Domain(MenuActionId(40))),
                    row(50, true, MenuRowAction::ReadOnly),
                ],
            )
            .unwrap();
        let mut stack = MenuStack::root();
        stack.current_mut().unwrap().cursor = 12;
        stack.push(MenuKind::Provided {
            route: ROUTE,
            page: MenuPageId::ROOT,
        });
        (providers, stack)
    }

    #[test]
    fn quest_region_arrows_replace_the_list_and_reset_the_cursor() {
        use kuluu_render::hud::quest_journal::{detail_page, list_page};
        let kind = |page| MenuKind::Provided {
            route: MenuRoute::Quests,
            page,
        };
        let mut stack = MenuStack::root();
        stack.push(kind(list_page(true, 0)));
        stack.current_mut().unwrap().cursor = 3;
        assert!(step_quest_region(&mut stack, -1));
        assert_eq!(stack.current().unwrap().kind, kind(list_page(true, 10)));
        assert_eq!(stack.current().unwrap().cursor, 0);
        stack.current_mut().unwrap().kind = kind(detail_page(0, 4));
        assert!(!step_quest_region(&mut stack, 1), "a card has no arrows");
    }

    #[test]
    fn primer_title_arrows_step_topics_with_wrap_and_reset_the_cursor() {
        let kind = |index| MenuKind::Provided {
            route: MenuRoute::HelpDesk,
            page: super::super::help_desk_pages::topic_page(index),
        };
        let mut stack = MenuStack::root();
        stack.push(kind(0));
        stack.current_mut().unwrap().cursor = 5;
        assert!(step_help_desk_topic(&mut stack, 6, -1));
        assert_eq!(stack.current().unwrap().kind, kind(5));
        assert_eq!(stack.current().unwrap().cursor, 0);
        stack.current_mut().unwrap().cursor = 3;
        assert!(step_help_desk_topic(&mut stack, 6, 1));
        assert_eq!(stack.current().unwrap().kind, kind(0));
        assert_eq!(stack.current().unwrap().cursor, 0);
        stack.push(MenuKind::Provided {
            route: MenuRoute::HelpDesk,
            page: super::super::help_desk_pages::PRIMER_TOPICS,
        });
        assert!(!step_help_desk_topic(&mut stack, 6, 1));
    }

    #[test]
    fn left_and_right_swap_sibling_pages_and_move_the_parent_cursor() {
        let (parent, first, second) = (MenuPageId::ROOT, MenuPageId(1), MenuPageId(2));
        use kuluu_render::hud::menu_navigation::{MenuPageContent, MenuPresentation};
        let mut providers = MenuProviders::default();
        providers.register(ROUTE, OWNER).unwrap();
        let content = |rows, sideways| MenuPageContent {
            title: "Lists".into(),
            rows,
            vertical: MenuVerticalPolicy::Wrap,
            presentation: MenuPresentation {
                sideways,
                ..default()
            },
        };
        let pages = [
            (
                parent,
                content(
                    vec![
                        row(1, true, MenuRowAction::OpenPage(first)),
                        row(2, true, MenuRowAction::OpenPage(second)),
                    ],
                    None,
                ),
            ),
            (
                first,
                content(vec![row(3, true, MenuRowAction::ReadOnly)], Some(second)),
            ),
            (
                second,
                content(vec![row(4, true, MenuRowAction::ReadOnly)], Some(first)),
            ),
        ];
        for (page, content) in pages {
            providers
                .publish_presented(ROUTE, OWNER, page, content)
                .unwrap();
        }
        let kind = |page| MenuKind::Provided { route: ROUTE, page };
        let (_, mut stack) = fixture();
        stack.push(kind(first));
        let opener = stack.levels.len() - 2;
        navigate(&providers, &mut stack, NavigationInput::Right);
        assert_eq!(stack.current().unwrap().kind, kind(second));
        assert_eq!(stack.levels[opener].cursor, 1);
        navigate(&providers, &mut stack, NavigationInput::Left);
        assert_eq!(stack.current().unwrap().kind, kind(first));
        assert_eq!(stack.levels[opener].cursor, 0);
    }

    #[test]
    fn a_spell_list_steps_a_window_with_left_and_right_and_wraps_with_up_and_down() {
        let page = MenuPageId(1);
        let mut providers = MenuProviders::default();
        providers.register(ROUTE, OWNER).unwrap();
        let rows = (0..30)
            .map(|id| row(id, true, MenuRowAction::ReadOnly))
            .collect();
        providers
            .publish_presented(
                ROUTE,
                OWNER,
                page,
                kuluu_render::hud::menu_navigation::MenuPageContent {
                    title: "list".into(),
                    rows,
                    vertical: MenuVerticalPolicy::WrapPaged(12),
                    presentation: default(),
                },
            )
            .unwrap();
        let (_, mut stack) = fixture();
        stack.push(MenuKind::Provided { route: ROUTE, page });
        let mut at = |input| {
            let step = navigate(&providers, &mut stack, input).page_step;
            (
                stack.current().unwrap().cursor,
                step.map(|step| step.forward),
            )
        };
        assert_eq!(at(NavigationInput::Right), (12, Some(true)));
        assert_eq!(at(NavigationInput::Right), (24, Some(true)));
        assert_eq!(at(NavigationInput::Right), (29, Some(true)));
        assert_eq!(at(NavigationInput::Down), (0, None));
        assert_eq!(at(NavigationInput::Up), (29, None));
        assert_eq!(at(NavigationInput::Left), (17, Some(false)));
    }

    #[test]
    fn left_goes_back_only_from_a_level_opened_to_the_side() {
        let child = MenuKind::Provided {
            route: ROUTE,
            page: MenuPageId(1),
        };
        let root = MenuKind::Provided {
            route: ROUTE,
            page: MenuPageId::ROOT,
        };

        let (providers, mut stack) = fixture();
        stack.current_mut().unwrap().cursor = 2;
        let result = navigate(&providers, &mut stack, NavigationInput::Left);
        assert_eq!(result, NavigationResult::default());
        assert_eq!(stack.current().unwrap().kind, root);
        assert_eq!(stack.current().unwrap().cursor, 2);

        stack.push_side(child);
        stack.current_mut().unwrap().cursor = 1;
        assert!(stack.current_is_side());
        let result = navigate(&providers, &mut stack, NavigationInput::Left);
        assert_eq!(result, NavigationResult::default());
        assert_eq!(stack.current().unwrap().kind, root);
        assert_eq!(stack.current().unwrap().cursor, 2);
        assert!(!stack.current_is_side());

        // A level that replaced its parent keeps Left for its own use.
        stack.push(child);
        stack.current_mut().unwrap().cursor = 1;
        navigate(&providers, &mut stack, NavigationInput::Left);
        assert_eq!(stack.current().unwrap().kind, child);
        assert_eq!(stack.current().unwrap().cursor, 1);
    }

    #[test]
    fn installed_sort_bridge_validates_full_transition_before_any_stack_or_cursor_mutation() {
        use super::super::catalogue_menu::CatalogueSortNavigation;
        use kuluu_render::hud::catalogue_menu::MagicCategory;
        for invalid in 0..9 {
            let mut providers = MenuProviders::default();
            let owner = MenuProviderId("atomic-sort-test");
            providers.register(MenuRoute::Magic, owner).unwrap();
            let base = MagicCategory::White.page();
            let options = MenuPageId(0x101);
            let target = MenuPageId(0x401);
            for page in [base, options, target] {
                providers
                    .publish(
                        MenuRoute::Magic,
                        owner,
                        page,
                        MenuVerticalPolicy::Clamp,
                        "Sort".into(),
                        vec![
                            row(1, true, MenuRowAction::ReadOnly),
                            row(2, true, MenuRowAction::ReadOnly),
                        ],
                    )
                    .unwrap();
            }
            let mut request = CatalogueSortNavigation {
                origin: providers.projection(MenuRoute::Magic, options).unwrap().key,
                destination: providers.projection(MenuRoute::Magic, target).unwrap().key,
                route: MenuRoute::Magic,
                list_page: MagicCategory::White.page(),
                pop: 1,
                push: Some(target),
                cursor: 0,
                sync_list: true,
                list_cursor: 0,
                window: false,
            };
            let mut stack = MenuStack::root();
            stack.current_mut().unwrap().cursor = 12;
            stack.push(MenuKind::Provided {
                route: MenuRoute::Magic,
                page: base,
            });
            stack.current_mut().unwrap().cursor = 1;
            stack.push(MenuKind::Provided {
                route: MenuRoute::Magic,
                page: options,
            });
            stack.current_mut().unwrap().cursor = 1;
            match invalid {
                0 => {
                    providers.clear_page(MenuRoute::Magic, target);
                }
                1 => {
                    providers
                        .publish(
                            MenuRoute::Magic,
                            owner,
                            target,
                            MenuVerticalPolicy::Clamp,
                            "New target".into(),
                            vec![row(1, true, MenuRowAction::ReadOnly)],
                        )
                        .unwrap();
                }
                2 => request.cursor = 2,
                3 => request.list_cursor = 2,
                4 => request.pop = usize::MAX,
                5 => {
                    providers
                        .publish(
                            MenuRoute::Magic,
                            owner,
                            options,
                            MenuVerticalPolicy::Clamp,
                            "New origin".into(),
                            vec![
                                row(1, true, MenuRowAction::ReadOnly),
                                row(2, true, MenuRowAction::ReadOnly),
                            ],
                        )
                        .unwrap();
                }
                6 => {
                    request.destination = providers.projection(MenuRoute::Magic, base).unwrap().key
                }
                7 => stack.current_mut().unwrap().cursor = 2,
                _ => {}
            }
            let before = format!("{stack:?}");
            let (tx, mut rx) = tokio::sync::mpsc::channel::<AgentCommand>(1);
            let mut app = App::new();
            app.insert_resource(providers)
                .insert_resource(InputMode::Menu(stack))
                .insert_resource(ProviderMenuInputAvailable)
                .insert_resource(CommandTx(tx))
                .add_message::<CatalogueSortNavigation>()
                .add_message::<ProviderMenuAction>()
                .add_systems(Update, apply_sort_navigation);
            app.world_mut()
                .resource_mut::<Messages<CatalogueSortNavigation>>()
                .write(request);
            app.update();
            let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
                panic!("mode changed");
            };
            if invalid < 8 {
                assert_eq!(format!("{stack:?}"), before, "invalid case {invalid}");
            } else {
                assert_eq!(stack.levels.len(), 3);
                assert_eq!(stack.levels[1].cursor, 0);
                assert_eq!(
                    stack.current().unwrap().kind,
                    MenuKind::Provided {
                        route: MenuRoute::Magic,
                        page: target
                    }
                );
                assert_eq!(stack.current().unwrap().cursor, 0);
            }
            assert!(rx.try_recv().is_err());
            assert!(app
                .world()
                .resource::<Messages<ProviderMenuAction>>()
                .is_empty());
        }
    }

    #[test]
    fn close_page_pointer_uses_the_current_generation_and_stack_origin() {
        for direct in [false, true] {
            let (mut providers, mut stack) = fixture();
            providers
                .publish(
                    ROUTE,
                    OWNER,
                    MenuPageId::ROOT,
                    MenuVerticalPolicy::Clamp,
                    "Back".into(),
                    vec![row(1, true, MenuRowAction::ClosePage)],
                )
                .unwrap();
            if direct {
                stack = MenuStack::direct(MenuKind::Provided {
                    route: ROUTE,
                    page: MenuPageId::ROOT,
                });
            }
            let selection = active_selection(&providers, &stack).unwrap();
            let result = navigate(&providers, &mut stack, NavigationInput::Activate(selection));
            assert_eq!(result.close, direct);
            assert!(result.action.is_none());
            if !direct {
                assert_eq!(stack.current().unwrap().cursor, 12);
            }
            let mut reopened = MenuStack::direct(MenuKind::Provided {
                route: ROUTE,
                page: MenuPageId::ROOT,
            });
            providers.clear_route(ROUTE);
            assert_eq!(
                navigate(
                    &providers,
                    &mut reopened,
                    NavigationInput::Activate(selection)
                ),
                NavigationResult::default()
            );
            assert_eq!(reopened.levels.len(), 1);
        }
    }

    #[test]
    fn cancel_on_the_link_list_returns_to_the_item_list() {
        use kuluu_render::hud::linkshell::LinkshellPage;
        let providers = MenuProviders::default();
        let kind = |page: LinkshellPage| page.kind();
        let mut stack = MenuStack::direct(kind(LinkshellPage::Root));
        stack.push(kind(LinkshellPage::Actions(6)));
        stack.push(kind(LinkshellPage::Members(6)));
        stack.push(kind(LinkshellPage::MemberActions(6, 11)));

        assert!(!navigate(&providers, &mut stack, NavigationInput::Cancel).close);
        assert_eq!(
            stack.current().map(|level| level.kind),
            Some(kind(LinkshellPage::Members(6)))
        );
        assert!(!navigate(&providers, &mut stack, NavigationInput::Cancel).close);
        assert_eq!(
            stack.current().map(|level| level.kind),
            Some(kind(LinkshellPage::Root))
        );
    }

    #[test]
    fn cancel_moves_to_the_return_row_which_leaves_every_page() {
        let (mut providers, _) = fixture();
        const ROUTE: MenuRoute = MenuRoute::HelpDesk;
        providers.register(ROUTE, MenuProviderId("test")).unwrap();
        let pages = [
            (MenuPageId::ROOT, MenuRowAction::ReadOnly),
            (MenuPageId(2), MenuRowAction::OpenPage(MenuPageId(3))),
            (MenuPageId(3), MenuRowAction::ReadOnly),
        ];
        for (page, first) in pages {
            let mut rows = vec![row(1, true, first)];
            if page != MenuPageId::ROOT {
                rows.push(row(2, true, MenuRowAction::ReturnToRoot));
            }
            providers
                .publish(
                    ROUTE,
                    MenuProviderId("test"),
                    page,
                    MenuVerticalPolicy::Clamp,
                    "Help".into(),
                    rows,
                )
                .unwrap();
        }
        let provided = |page| MenuKind::Provided { route: ROUTE, page };
        let mut stack = MenuStack::direct(provided(MenuPageId::ROOT));
        stack.push(provided(MenuPageId(2)));
        stack.push(provided(MenuPageId(3)));
        assert!(!navigate(&providers, &mut stack, NavigationInput::Cancel).close);
        assert_eq!(stack.current().unwrap().kind, provided(MenuPageId(3)));
        assert_eq!(stack.current().unwrap().cursor, 1);
        assert!(!navigate(&providers, &mut stack, NavigationInput::Confirm).close);
        assert_eq!(stack.current().unwrap().kind, provided(MenuPageId::ROOT));
    }

    #[test]
    fn nested_cancel_preserves_parent_and_root_cursor() {
        let (providers, mut stack) = fixture();
        navigate(&providers, &mut stack, NavigationInput::Confirm);
        assert_eq!(
            stack.current().unwrap().kind,
            MenuKind::Provided {
                route: ROUTE,
                page: MenuPageId(1)
            }
        );
        navigate(&providers, &mut stack, NavigationInput::Down);
        assert!(!navigate(&providers, &mut stack, NavigationInput::Cancel).close);
        assert_eq!(stack.current().unwrap().cursor, 0);
        assert!(!navigate(&providers, &mut stack, NavigationInput::Cancel).close);
        assert_eq!(stack.current().unwrap().kind, MenuKind::Root);
        assert_eq!(stack.current().unwrap().cursor, 12);
    }

    #[test]
    fn disabled_and_read_only_rows_submit_no_domain_action() {
        let (providers, mut stack) = fixture();
        navigate(&providers, &mut stack, NavigationInput::Down);
        assert_eq!(
            navigate(&providers, &mut stack, NavigationInput::Confirm).action,
            None
        );
        navigate(&providers, &mut stack, NavigationInput::Up);
        navigate(&providers, &mut stack, NavigationInput::Confirm);
        navigate(&providers, &mut stack, NavigationInput::Down);
        assert_eq!(
            navigate(&providers, &mut stack, NavigationInput::Confirm).action,
            None
        );
    }

    #[test]
    fn keyboard_and_pointer_resolve_the_same_single_semantic_effect() {
        let (providers, mut keyboard) = fixture();
        keyboard.current_mut().unwrap().cursor = 2;
        let mut pointer = keyboard.clone();
        let selection = active_selection(&providers, &keyboard).unwrap();
        let key = navigate(&providers, &mut keyboard, NavigationInput::Confirm);
        let click = navigate(
            &providers,
            &mut pointer,
            NavigationInput::Activate(selection),
        );
        assert_eq!(key, click);
        assert_eq!(
            key.action,
            Some(ProviderMenuAction {
                selection,
                action: MenuActionId(30)
            })
        );
    }

    #[test]
    fn cached_inactive_page_and_replaced_projection_cannot_activate() {
        let (mut providers, mut stack) = fixture();
        let root = active_selection(&providers, &stack).unwrap();
        navigate(&providers, &mut stack, NavigationInput::Confirm);
        let child = active_selection(&providers, &stack).unwrap();
        navigate(&providers, &mut stack, NavigationInput::Cancel);
        assert_eq!(
            navigate(&providers, &mut stack, NavigationInput::Activate(child)).action,
            None
        );
        assert_eq!(
            stack.current().unwrap().kind,
            MenuKind::Provided {
                route: ROUTE,
                page: MenuPageId::ROOT
            }
        );
        providers.clear_projections();
        providers
            .publish(
                ROUTE,
                OWNER,
                MenuPageId::ROOT,
                MenuVerticalPolicy::Clamp,
                "Replacement".into(),
                vec![row(10, true, MenuRowAction::Domain(MenuActionId(99)))],
            )
            .unwrap();
        assert_eq!(
            navigate(&providers, &mut stack, NavigationInput::Activate(root)).action,
            None
        );
    }

    #[test]
    fn vertical_boundary_policy_is_supplied_by_provider() {
        let (providers, mut stack) = fixture();
        navigate(&providers, &mut stack, NavigationInput::Up);
        assert_eq!(stack.current().unwrap().cursor, 0);
        navigate(&providers, &mut stack, NavigationInput::Confirm);
        navigate(&providers, &mut stack, NavigationInput::Up);
        assert_eq!(stack.current().unwrap().cursor, 1);
    }

    #[test]
    fn missing_projection_closes_owned_mode_without_erasing_legacy_modes() {
        let (mut providers, stack) = fixture();
        providers.clear_projections();
        let mut app = App::new();
        app.insert_resource(providers)
            .insert_resource(ProviderMenuInputAvailable)
            .insert_resource(InputMode::Menu(stack))
            .init_resource::<ProviderMenuBoundary>()
            .add_systems(
                Update,
                (reconcile_provider_navigation, finish_provider_handoff).chain(),
            );
        app.update();
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::World
        ));
        app.world_mut()
            .insert_resource(InputMode::Menu(MenuStack::root()));
        app.update();
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::Menu(_)
        ));
    }
    #[test]
    fn legacy_slot_only_pointer_event_cannot_activate_provider_page() {
        use bevy::ecs::system::SystemState;
        let (providers, mut stack) = fixture();
        let before = stack.current().unwrap().kind;
        let mut world = World::new();
        world.insert_resource(providers);
        world.insert_resource(ProviderMenuInputAvailable);
        world.init_resource::<Messages<ProviderMenuAction>>();
        let mut state = SystemState::<ProviderMenuBridge>::new(&mut world);
        {
            let mut bridge = state.get_mut(&mut world).unwrap();
            assert!(bridge.pointer(&mut stack, None));
            assert_eq!(stack.current().unwrap().kind, before);
        }
        assert!(world.resource::<Messages<ProviderMenuAction>>().is_empty());
    }

    #[test]
    fn omitted_input_capability_rejects_provider_effects_without_panicking() {
        use bevy::ecs::system::SystemState;
        let (providers, mut stack) = fixture();
        stack.current_mut().unwrap().cursor = 2;
        let selection = active_selection(&providers, &stack).unwrap();
        let mut world = World::new();
        world.insert_resource(providers);
        let mut state = SystemState::<ProviderMenuBridge>::new(&mut world);
        let mut bridge = state.get_mut(&mut world).unwrap();
        assert!(bridge.pointer(&mut stack, Some(selection)));
        assert!(bridge
            .key(
                &Key::Enter,
                &Bindings::default(),
                &mut stack,
                &kuluu_render::hud::menu::DynamicMenu::default()
            )
            .is_some());
    }
    #[test]
    fn direct_provider_bridge_validates_arbitrary_page_without_taking_legacy_menu_ownership() {
        use bevy::ecs::system::SystemState;
        for missing in [
            "none",
            "owner",
            "input",
            "projection",
            "route",
            "page",
            "closing",
        ] {
            let (mut providers, _) = fixture();
            if missing == "owner" {
                providers.unregister(ROUTE, OWNER).unwrap();
            }
            if missing == "projection" {
                providers.clear_route(ROUTE);
            }
            let mut world = World::new();
            world.insert_resource(providers);
            world.insert_resource(ProviderMenuBoundary {
                close: missing == "closing",
            });
            world.init_resource::<Messages<ProviderMenuAction>>();
            if missing != "input" {
                world.insert_resource(ProviderMenuInputAvailable);
            }
            let kind = MenuKind::Provided {
                route: if missing == "route" {
                    MenuRoute::Quests
                } else {
                    ROUTE
                },
                page: if missing == "page" {
                    MenuPageId(99)
                } else {
                    MenuPageId(1)
                },
            };
            {
                let mut state = SystemState::<ProviderMenuBridge>::new(&mut world);
                let bridge = state.get_mut(&mut world).unwrap();
                let opened = bridge.open_direct(kind);
                if missing == "none" {
                    let Some(InputMode::Menu(stack)) = opened else {
                        panic!("ready non-root provider page did not open");
                    };
                    assert_eq!(stack.levels.len(), 1);
                    assert_eq!(stack.current().unwrap().kind, kind);
                    assert_eq!(stack.current().unwrap().cursor, 0);
                } else {
                    assert!(opened.is_none(), "{missing}");
                }
                assert!(bridge.open_direct(MenuKind::Map).is_none());
            }
            assert!(world.resource::<Messages<ProviderMenuAction>>().is_empty());
        }
    }

    pub(in crate::view_native::text_input) fn dispatch_app(
        providers: MenuProviders,
        stack: MenuStack,
    ) -> App {
        use crate::view_native::gamepad_input::PadPressed;
        use crate::view_native::input::{handle_input_system, AutoRun, WorldInputClaim};
        use crate::view_native::AppPhase;
        use bevy::state::app::StatesPlugin;
        use kuluu_render::{CameraMode, CameraTransition, ChaseCamera, CursorLockRequest};
        let (tx, _rx) = tokio::sync::mpsc::channel(16);
        let mut app = super::super::cs_input_lock_tests::gate_app(tx);
        app.add_plugins((MinimalPlugins, StatesPlugin))
            .init_state::<AppPhase>()
            .insert_resource(providers)
            .insert_resource(InputMode::Menu(stack))
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<PadPressed>()
            .init_resource::<WorldInputClaim>()
            .init_resource::<AutoRun>()
            .init_resource::<CameraMode>()
            .init_resource::<CameraTransition>()
            .init_resource::<ChaseCamera>()
            .init_resource::<CursorLockRequest>()
            .init_resource::<kuluu_render::combat_stance::WalkMode>()
            .init_resource::<kuluu_render::hud_hide::HudHidden>()
            .add_message::<bevy::window::WindowCloseRequested>()
            .add_plugins((
                kuluu_render::hud::menu_navigation::MenuNavigationPlugin,
                NativeProviderMenuInputPlugin,
            ))
            .add_systems(
                Update,
                handle_input_system.before(super::super::text_input_system),
            );
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::InGame);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_char_id = Some(3);
        app.update();
        app
    }

    pub(in crate::view_native::text_input) fn enter(app: &mut App, key: Key, key_code: KeyCode) {
        app.world_mut()
            .resource_mut::<Messages<KeyboardInput>>()
            .write(KeyboardInput {
                key_code,
                logical_key: key,
                state: ButtonState::Pressed,
                text: None,
                repeat: false,
                window: Entity::PLACEHOLDER,
            });
    }

    #[derive(Clone, Copy)]
    enum RootProbeInput {
        ConfirmRoot,
        Enter,
        Escape,
    }

    #[derive(Resource, Default)]
    struct RootProbe {
        next: Option<RootProbeInput>,
        consumed: Option<bool>,
        legacy_handoffs: usize,
    }

    fn probe_root_bridge(
        mut probe: ResMut<RootProbe>,
        mut bridge: ProviderMenuBridge,
        mut mode: ResMut<InputMode>,
        dynamic: Res<kuluu_render::hud::menu::DynamicMenu>,
    ) {
        let Some(input) = probe.next.take() else {
            return;
        };
        let InputMode::Menu(stack) = &mut *mode else {
            panic!("expected retained menu");
        };
        let consumed = match input {
            RootProbeInput::ConfirmRoot => bridge.confirm_root(stack, &dynamic),
            RootProbeInput::Enter | RootProbeInput::Escape => {
                let key = if matches!(input, RootProbeInput::Enter) {
                    Key::Enter
                } else {
                    Key::Escape
                };
                let result = bridge.key(&key, &Bindings::default(), stack, &dynamic);
                let consumed = result.is_some();
                if let Some(Some(next)) = result {
                    *mode = next;
                }
                consumed
            }
        };
        probe.consumed = Some(consumed);
        if !consumed {
            probe.legacy_handoffs += 1;
        }
    }

    fn root_probe(
        app: &mut App,
        input: RootProbeInput,
        consumed: bool,
        levels: usize,
        legacy_handoffs: usize,
    ) {
        app.world_mut().resource_mut::<RootProbe>().next = Some(input);
        app.update();
        let probe = app.world().resource::<RootProbe>();
        assert_eq!(probe.consumed, Some(consumed));
        assert_eq!(probe.legacy_handoffs, legacy_handoffs);
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            panic!("root mode lost");
        };
        assert_eq!(stack.levels.len(), levels);
        assert_eq!(stack.levels[0].kind, MenuKind::Root);
        assert_eq!(stack.levels[0].cursor, 12);
        assert_eq!(
            stack.current().unwrap().kind,
            if levels == 1 {
                MenuKind::Root
            } else {
                MenuKind::Provided {
                    route: ROUTE,
                    page: MenuPageId::ROOT,
                }
            }
        );
        assert!(app
            .world()
            .resource::<Messages<ProviderMenuAction>>()
            .is_empty());
    }

    #[test]
    fn actual_projector_keeps_unready_root_exclusive_and_omission_restores_bridge_handoff() {
        use bevy::state::app::StatesPlugin;
        use kuluu_render::hud::command_menu::CommandMenuModelPlugin;
        use kuluu_render::hud::menu_navigation::MenuNavigationPlugin;

        for confirm in [RootProbeInput::ConfirmRoot, RootProbeInput::Enter] {
            let mut app = App::new();
            let mut stack = MenuStack::root();
            stack.current_mut().unwrap().cursor = 12;
            let mut scene = SceneState::default();
            scene.snapshot.self_char_id = Some(7);
            app.add_plugins(StatesPlugin)
                .init_state::<crate::view_native::AppPhase>()
                .insert_resource(InputMode::Menu(stack))
                .insert_resource(scene)
                .init_resource::<RootProbe>()
                .add_plugins((
                    CommandMenuModelPlugin::default(),
                    MenuNavigationPlugin,
                    NativeProviderMenuInputPlugin,
                ))
                .add_systems(
                    Update,
                    probe_root_bridge
                        .in_set(NativeProviderMenuSet::Dispatch)
                        .after(MenuNavigationSet::Projection),
                );
            app.world_mut()
                .resource_mut::<MenuProviders>()
                .register(ROUTE, OWNER)
                .unwrap();
            root_probe(&mut app, confirm, true, 1, 0);
            assert!(app
                .world()
                .resource::<kuluu_render::hud::menu::DynamicMenu>()
                .root_entry_disabled_at(12));

            let publish = |app: &mut App| {
                app.world_mut()
                    .resource_mut::<MenuProviders>()
                    .publish(
                        ROUTE,
                        OWNER,
                        MenuPageId::ROOT,
                        MenuVerticalPolicy::Clamp,
                        "Ready".into(),
                        vec![row(1, true, MenuRowAction::Domain(MenuActionId(99)))],
                    )
                    .unwrap()
            };
            let old = publish(&mut app);
            root_probe(&mut app, confirm, true, 2, 0);
            root_probe(&mut app, RootProbeInput::Escape, true, 1, 0);
            app.world_mut()
                .resource_mut::<MenuProviders>()
                .clear_route(ROUTE);
            root_probe(&mut app, confirm, true, 1, 0);
            let new = publish(&mut app);
            assert_ne!(old, new);
            root_probe(&mut app, confirm, true, 2, 0);
            root_probe(&mut app, RootProbeInput::Escape, true, 1, 0);
            app.world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .zone_generation += 1;
            root_probe(&mut app, confirm, true, 1, 0);
            assert!(app
                .world()
                .resource::<MenuProviders>()
                .projection(ROUTE, MenuPageId::ROOT)
                .is_none());
            publish(&mut app);
            root_probe(&mut app, confirm, true, 2, 0);
            root_probe(&mut app, RootProbeInput::Escape, true, 1, 0);
            app.world_mut()
                .resource_mut::<MenuProviders>()
                .unregister(ROUTE, OWNER)
                .unwrap();
            root_probe(&mut app, confirm, false, 1, 1);
            app.world_mut()
                .resource_mut::<MenuProviders>()
                .register(ROUTE, OWNER)
                .unwrap();
            publish(&mut app);
            app.world_mut()
                .remove_resource::<ProviderMenuInputAvailable>();
            root_probe(&mut app, confirm, false, 1, 2);
            assert!(app
                .world()
                .resource::<MenuProviders>()
                .projection(ROUTE, MenuPageId::ROOT)
                .is_some());
            app.insert_resource(ProviderMenuInputAvailable);
            root_probe(&mut app, confirm, true, 2, 2);
        }
    }

    #[test]
    fn forced_handoff_consumes_physical_and_logical_input_before_world_reentry() {
        for context_change in [false, true] {
            let (providers, stack) = fixture();
            let mut app = dispatch_app(providers, stack);
            // The confirm key opens Commands only for a player in a zone.
            app.world_mut().resource_mut::<SceneState>().snapshot.stage =
                kuluu_snapshot::Stage::InZone;
            if context_change {
                app.world_mut()
                    .resource_mut::<SceneState>()
                    .snapshot
                    .zone_generation += 1;
                app.add_systems(
                    Update,
                    (|mut providers: ResMut<MenuProviders>| {
                        providers
                            .publish(
                                ROUTE,
                                OWNER,
                                MenuPageId::ROOT,
                                MenuVerticalPolicy::Clamp,
                                "New zone".into(),
                                vec![row(99, true, MenuRowAction::Domain(MenuActionId(99)))],
                            )
                            .unwrap();
                    })
                    .in_set(MenuNavigationSet::Providers),
                );
            } else {
                app.world_mut()
                    .resource_mut::<MenuProviders>()
                    .unregister(ROUTE, OWNER)
                    .unwrap();
            }
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(KeyCode::Slash);
            enter(&mut app, Key::Character("/".into()), KeyCode::Slash);
            enter(&mut app, Key::Enter, KeyCode::Enter);
            app.update();
            assert!(matches!(
                app.world().resource::<InputMode>(),
                InputMode::World
            ));
            assert!(app
                .world()
                .resource::<Messages<ProviderMenuAction>>()
                .is_empty());
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .clear();
            enter(&mut app, Key::Enter, KeyCode::Enter);
            app.update();
            assert!(matches!(
                app.world().resource::<InputMode>(),
                InputMode::Menu(stack) if stack.commands.is_some()
            ));
        }
    }

    #[test]
    fn semantic_effects_run_after_dispatch_and_before_final_projection() {
        let (providers, mut stack) = fixture();
        stack.current_mut().unwrap().cursor = 2;
        let mut app = dispatch_app(providers, stack);
        app.add_systems(
            Update,
            (|mut actions: MessageReader<ProviderMenuAction>,
              mut providers: ResMut<MenuProviders>| {
                for action in actions.read() {
                    assert_eq!(action.action, MenuActionId(30));
                    providers
                        .publish(
                            ROUTE,
                            OWNER,
                            MenuPageId::ROOT,
                            MenuVerticalPolicy::Clamp,
                            "Activated".into(),
                            vec![row(30, true, MenuRowAction::ReadOnly)],
                        )
                        .unwrap();
                }
            })
            .in_set(NativeProviderMenuSet::Effects),
        );
        enter(&mut app, Key::Enter, KeyCode::Enter);
        app.update();
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            panic!("menu closed")
        };
        assert_eq!(stack.current().unwrap().cursor, 0);
        let dynamic = app
            .world()
            .resource::<kuluu_render::hud::menu::DynamicMenu>();
        assert_eq!(
            dynamic
                .provider_projection(MenuKind::Provided {
                    route: ROUTE,
                    page: MenuPageId::ROOT
                })
                .unwrap()
                .title,
            "Activated"
        );
    }
    #[test]
    fn selectable_native_groups_preserve_roots_when_a_provider_or_renderer_is_omitted() {
        use bevy::state::app::StatesPlugin;
        use kuluu_render::hud::command_menu::{CommandMenuModelPlugin, CommandMenuProfile};
        use kuluu_render::hud::menu_navigation::MenuNavigationPlugin;
        for profile in [CommandMenuProfile::Baseline, CommandMenuProfile::Enhanced] {
            for omitted in 0..17 {
                let mut app = App::new();
                app.add_plugins((StatesPlugin, bevy::time::TimePlugin))
                    .init_state::<crate::view_native::AppPhase>()
                    .init_resource::<Assets<Image>>();
                app.insert_resource(InputMode::Menu(MenuStack::root()));
                let mut group = NativeCommandMenuPlugins
                    .build()
                    .set(CommandMenuModelPlugin { profile });
                if omitted == 1 {
                    group = group.disable::<NativeProviderMenuInputPlugin>();
                }
                if omitted == 2 {
                    group = group.disable::<MenuNavigationPlugin>();
                }
                if omitted == 3 {
                    group = group.disable::<kuluu_render::byte_space_ui::ByteSpaceUiPlugin>();
                }
                if omitted == 4 {
                    group = group
                        .disable::<kuluu_render::original_numeric_art::OriginalNumericArtPlugin>();
                }
                if omitted == 5 {
                    group = group.disable::<kuluu_render::hud::combat_vitals_driver::CombatVitalsPulseDriverPlugin>();
                }
                if omitted == 6 {
                    group = group.disable::<kuluu_render::hud::combat_vitals_presentation::CombatVitalsPresentationPlugin>();
                }
                if omitted == 7 {
                    group =
                        group.disable::<kuluu_render::command_text::OriginalCommandTextPlugin>();
                }
                if omitted == 8 {
                    group =
                        group.disable::<kuluu_render::spell_catalog::OriginalSpellCatalogPlugin>();
                }
                if omitted == 9 {
                    group = group
                        .disable::<kuluu_render::catalogue_text::OriginalCatalogueTextPlugin>();
                }
                if omitted == 10 {
                    group = group
                        .disable::<kuluu_render::hud::catalogue_menu::CatalogueAppearancePlugin>();
                }
                if omitted == 11 {
                    group = group.disable::<kuluu_render::catalogue_art::CatalogueArtPlugin>();
                }
                if omitted == 12 {
                    group = group
                        .disable::<kuluu_render::catalogue_panel_gate::CataloguePanelGatePlugin>();
                }
                if omitted == 13 {
                    group = group.disable::<kuluu_render::hud::catalogue_menu::CatalogueOrdinaryTypographyPlugin>();
                }
                if omitted == 14 {
                    group = group.disable::<super::super::world_commands::WorldCommandsPlugin>();
                }
                if omitted == 15 {
                    group = group.disable::<kuluu_render::hud::world_commands::WorldCommandsPresentationPlugin>();
                }
                if omitted == 16 {
                    group =
                        group.disable::<super::super::chat_availability::ChatAvailabilityPlugin>();
                }
                app.add_plugins(group);
                assert_eq!(
                    app.world()
                        .contains_resource::<super::super::chat_availability::SelfChatAvailability>(
                        ),
                    omitted != 16
                );
                assert_eq!(app.world().contains_resource::<kuluu_render::hud::world_commands::WorldCommandsPresentationAvailable>(), omitted != 15);
                assert_eq!(
                    app.is_plugin_added::<super::super::world_commands::WorldCommandsPlugin>(),
                    omitted != 14
                );
                assert_eq!(app.world().contains_resource::<kuluu_render::catalogue_art::CatalogueOrdinaryFaceSelection>(), omitted != 13);
                assert_eq!(app.world().contains_resource::<kuluu_render::hud::catalogue_menu::CatalogueAppearance>(), omitted != 10);
                assert_eq!(
                    app.world()
                        .contains_resource::<kuluu_render::catalogue_art::CatalogueArt>(),
                    omitted != 11
                );
                assert_eq!(app.is_plugin_added::<kuluu_render::catalogue_panel_gate::CataloguePanelGatePlugin>(), omitted != 12);
                assert!(!app.world().contains_resource::<kuluu_render::catalogue_panel_gate::CataloguePanelGateAvailable>());
                assert_eq!(
                    app.world()
                        .contains_resource::<kuluu_render::catalogue_text::OriginalCatalogueText>(),
                    omitted != 9
                );
                assert_eq!(
                    app.world()
                        .contains_resource::<kuluu_render::spell_catalog::OriginalSpellCatalog>(),
                    omitted != 8
                );
                assert_eq!(
                    app.world()
                        .contains_resource::<kuluu_render::command_text::OriginalCommandText>(),
                    omitted != 7
                );
                assert_eq!(
                    app.is_plugin_added::<kuluu_render::hud::combat_vitals_presentation::CombatVitalsPresentationPlugin>(),
                    omitted != 6
                );
                assert_eq!(
                    app.world().contains_resource::<kuluu_render::hud::combat_vitals_driver::CombatVitalsPulseFrame>(),
                    omitted != 5
                );
                assert_eq!(
                    app.world().contains_resource::<kuluu_render::original_numeric_art::OriginalNumericArt>(),
                    omitted != 4
                );
                assert_eq!(
                    app.is_plugin_added::<kuluu_render::byte_space_ui::ByteSpaceUiPlugin>(),
                    omitted != 3
                );
                assert!(app
                    .is_plugin_added::<super::super::combat_vitals::CombatVitalsProjectionPlugin>(
                    ));
                if omitted != 2 {
                    let (providers, _) = fixture();
                    app.insert_resource(providers);
                }
                app.update();
                let dynamic = app
                    .world()
                    .resource::<kuluu_render::hud::menu::DynamicMenu>();
                assert_eq!(
                    dynamic.root_provider_route(12).is_some(),
                    !matches!(omitted, 1 | 2)
                );
                assert_eq!(
                    kuluu_render::hud::menu::entry_label(MenuKind::Root, 8, dynamic),
                    "Search"
                );
                assert_eq!(
                    kuluu_render::hud::menu::entry_label(MenuKind::Root, 11, dynamic),
                    "Map"
                );
            }
        }
    }
    /// Without the Search Results provider the party menu still sends its
    /// command and the chat and party words still dispatch.
    #[test]
    fn omitting_the_search_provider_keeps_chat_and_party() {
        use super::super::player_search::PlayerSearchUiPlugin;
        use crate::view_native::slash_commands::tests::parse_with_registry;
        use crate::view_native::slash_commands::{
            ChatCommandsPlugin, PartyInteractionPlugin, SlashCommandRegistry, SlashOutcome,
        };
        use bevy::state::app::StatesPlugin;
        use kuluu_render::hud::party_menu::{PartyIntent, PartyRole};

        let (tx, mut rx) = tokio::sync::mpsc::channel(4);
        let mut app = App::new();
        app.add_plugins((StatesPlugin, bevy::time::TimePlugin))
            .init_state::<crate::view_native::AppPhase>()
            .init_resource::<SceneState>()
            .init_resource::<InputMode>()
            .init_resource::<Assets<Image>>()
            .init_resource::<Bindings>()
            .init_resource::<WorldKeyClaims>()
            .add_message::<KeyboardInput>()
            .add_message::<crate::view_native::gamepad_input::PadKeyEvent>()
            .insert_resource(CommandTx(tx))
            .add_plugins((
                NativeCommandMenuPlugins
                    .build()
                    .disable::<PlayerSearchUiPlugin>(),
                ChatCommandsPlugin,
                PartyInteractionPlugin,
            ));
        assert!(!app.is_plugin_added::<PlayerSearchUiPlugin>());

        let member = |id, name: &str, leader| kuluu_snapshot::PartyMember {
            id,
            name: Some(name.into()),
            act_index: 0,
            hp: 0,
            mp: 0,
            tp: 0,
            hp_pct: 0,
            mp_pct: 0,
            zone_no: 0,
            main_job: 0,
            main_job_lv: 0,
            sub_job: 0,
            sub_job_lv: 0,
            is_party_leader: leader,
            is_alliance_leader: false,
            party_no: 0,
            is_level_sync: false,
            in_mog_house: false,
        };
        let mut scene = SceneState::default();
        scene.snapshot.self_char_id = Some(1);
        scene.snapshot.party = vec![member(1, "One", false), member(2, "Two", true)];
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Party(PartyRole::of(&scene.snapshot)));
        stack.party_request = Some(PartyIntent::Leave);
        app.insert_resource(scene)
            .insert_resource(InputMode::Menu(stack));
        app.update();
        assert!(matches!(rx.try_recv(), Ok(AgentCommand::PartyLeave)));

        let registry = app.world().resource::<SlashCommandRegistry>();
        assert!(matches!(
            parse_with_registry("/s hello", registry),
            SlashOutcome::Command(AgentCommand::Chat { .. })
        ));
        assert!(matches!(
            parse_with_registry("/join", registry),
            SlashOutcome::Command(AgentCommand::PartyRespond { accept: true })
        ));
    }

    #[test]
    fn forced_handoff_cannot_replace_a_new_modal_owner() {
        let mut app = App::new();
        app.insert_resource(ProviderMenuBoundary { close: true })
            .insert_resource(InputMode::Chat(ChatBuffer::empty()))
            .add_systems(Update, finish_provider_handoff);
        app.update();
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::Chat(_)
        ));
        assert!(!app.world().resource::<ProviderMenuBoundary>().close);
    }
}
