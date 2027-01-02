//! Provider-owned menu projections and stale-input rejection.
//!
//! The selected host input coordinator owns stack mutations; feature owners submit domain commands.

use std::collections::{BTreeMap, BTreeSet};

use bevy::prelude::*;

pub use kuluu_render_core::schedule_sets::MenuNavigationSet;
use kuluu_render_ui::input_mode::{InputMode, MenuKind};
pub use kuluu_render_ui::menu_nav::{
    MenuActionId, MenuPageId, MenuProjectionGeneration, MenuProjectionKey, MenuProviderId,
    MenuRoute, MenuRowId, MenuRowSelection,
};

use super::menu::DynamicMenu;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuVerticalPolicy {
    /// The cursor stops on the first and last row, as in the reference's item and player lists
    /// (docs/charts/ui-menus-cursor-ends.md).
    Clamp,
    /// The cursor goes round and rests on dim rows too, as in the reference's command menus.
    Wrap,
    /// The rows lie side by side. Left and Right move the cursor and wrap;
    /// Up and Down do nothing.
    SideBySide,
    /// A window of this many rows. Up and Down move one row, Left and Right
    /// one window; all clamp. The page's owner sets `DynamicMenu::paged_start`.
    Paged(u8),
    /// Up and Down move one row and wrap; Left and Right move this many rows
    /// and clamp. The page's presenter keeps its own window of rows.
    WrapPaged(u8),
    /// Rows laid out this many wide. Left and Right wrap inside a line, Up and
    /// Down inside a column. The rows fill every line.
    Grid(u8),
    /// Up and Down move to the next enabled row and wrap.
    WrapEnabled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuRowAction {
    ReadOnly,
    OpenPage(MenuPageId),
    /// Return through the current stack origin without submitting a domain action.
    ClosePage,
    /// Pop every page of this route down to its root page. A page that holds
    /// such a row sends Cancel to it instead of popping.
    ReturnToRoot,
    /// The route owner interprets this identifier and validates any domain effects.
    Domain(MenuActionId),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuProviderRow {
    pub id: MenuRowId,
    pub label: String,
    pub help: String,
    pub enabled: bool,
    pub action: MenuRowAction,
    /// A value drawn at the right end of the row.
    pub note: Option<String>,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum MenuSurface {
    #[default]
    Generic,
    /// The route owner draws its surface and must require its presenter before publishing.
    FeatureOwned,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct MenuPresentation {
    pub surface: MenuSurface,
    /// Keep the retained Commands root visible while this page owns input and help.
    pub retain_root_backdrop: bool,
    /// Keep the root list of [`MenuRoute::list_route`] visible, with its cursor
    /// on the row that was opened, instead of the Commands root.
    pub retain_route_root: bool,
    /// Numerator and denominator for the shared header.
    pub counter: Option<(usize, usize)>,
    /// The row drawn with an underline, as Mode Switch marks the active mode.
    pub underlined_row: Option<MenuRowId>,
    /// Name the page in the help bar only: the list draws no title.
    pub untitled_list: bool,
    /// The page that Left or Right shows in place of this one.
    pub sideways: Option<MenuPageId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuPageContent {
    pub title: String,
    pub rows: Vec<MenuProviderRow>,
    pub vertical: MenuVerticalPolicy,
    pub presentation: MenuPresentation,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuProjection {
    pub key: MenuProjectionKey,
    pub title: String,
    pub rows: Vec<MenuProviderRow>,
    pub vertical: MenuVerticalPolicy,
    pub presentation: MenuPresentation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuProviderError {
    DuplicateOwner(MenuRoute),
    MissingProvider(MenuRoute),
    WrongOwner(MenuRoute),
    DuplicateRow(MenuRowId),
    GenerationExhausted,
}

/// The one rule for a catalogue route that is installed: its row is usable
/// once a ROOT projection for that route is published.
pub fn root_projection_ready(route: MenuRoute, root: Option<&MenuProjectionKey>) -> bool {
    root.is_some_and(|key| key.route == route && key.page == MenuPageId::ROOT)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuSelectionError {
    MissingProvider,
    MissingProjection,
    StaleProjection,
    MissingRow,
    DisabledRow,
}

/// Retain this resource across context changes; clearing projections preserves stale-key rejection.
#[derive(Resource, Default)]
pub struct MenuProviders {
    owners: BTreeMap<MenuRoute, MenuProviderId>,
    projections: BTreeMap<(MenuRoute, MenuPageId), MenuProjection>,
    generation: u64,
    /// Bumped by every change to a route's owner or pages. Lets publishers skip
    /// unchanged frames while still noticing another system's clear or replace.
    route_revisions: BTreeMap<MenuRoute, u64>,
}

impl MenuProviders {
    pub fn owner(&self, route: MenuRoute) -> Option<MenuProviderId> {
        self.owners.get(&route).copied()
    }

    /// Changes whenever the route's owner or any of its pages change. Identical
    /// republication keeps the revision.
    pub fn route_revision(&self, route: MenuRoute) -> u64 {
        self.route_revisions.get(&route).copied().unwrap_or(0)
    }

    fn touch(&mut self, route: MenuRoute) {
        let revision = self.route_revisions.entry(route).or_insert(0);
        *revision = revision.wrapping_add(1);
    }

    pub fn register(
        &mut self,
        route: MenuRoute,
        owner: MenuProviderId,
    ) -> Result<(), MenuProviderError> {
        if self.owners.contains_key(&route) {
            return Err(MenuProviderError::DuplicateOwner(route));
        }
        self.owners.insert(route, owner);
        self.touch(route);
        Ok(())
    }

    pub fn unregister(
        &mut self,
        route: MenuRoute,
        owner: MenuProviderId,
    ) -> Result<(), MenuProviderError> {
        self.require_owner(route, owner)?;
        self.owners.remove(&route);
        self.projections
            .retain(|(existing, _), _| *existing != route);
        self.touch(route);
        Ok(())
    }

    /// Publishes a generic page without a header counter.
    pub fn publish(
        &mut self,
        route: MenuRoute,
        owner: MenuProviderId,
        page: MenuPageId,
        vertical: MenuVerticalPolicy,
        title: String,
        rows: Vec<MenuProviderRow>,
    ) -> Result<MenuProjectionKey, MenuProviderError> {
        self.publish_presented(
            route,
            owner,
            page,
            MenuPageContent {
                title,
                rows,
                vertical,
                presentation: MenuPresentation::default(),
            },
        )
    }

    /// Validation failures preserve the previous projection and generation.
    /// Identical content, navigation policy, and presentation retain their key; changes receive a fresh generation.
    pub fn publish_presented(
        &mut self,
        route: MenuRoute,
        owner: MenuProviderId,
        page: MenuPageId,
        content: MenuPageContent,
    ) -> Result<MenuProjectionKey, MenuProviderError> {
        let MenuPageContent {
            title,
            rows,
            vertical,
            presentation,
        } = content;
        self.require_owner(route, owner)?;
        let mut identities = BTreeSet::new();
        for row in &rows {
            if !identities.insert(row.id) {
                return Err(MenuProviderError::DuplicateRow(row.id));
            }
        }
        if let Some(existing) = self.projection(route, page) {
            if existing.title == title
                && existing.rows == rows
                && existing.vertical == vertical
                && existing.presentation == presentation
            {
                return Ok(existing.key);
            }
        }
        let generation = self
            .generation
            .checked_add(1)
            .ok_or(MenuProviderError::GenerationExhausted)?;
        let key = MenuProjectionKey {
            route,
            page,
            generation: MenuProjectionGeneration::new(generation),
        };
        self.projections.insert(
            (route, page),
            MenuProjection {
                key,
                title,
                rows,
                vertical,
                presentation,
            },
        );
        self.generation = generation;
        self.touch(route);
        Ok(key)
    }

    pub fn projection(&self, route: MenuRoute, page: MenuPageId) -> Option<&MenuProjection> {
        self.projections.get(&(route, page))
    }

    /// Whether the route's ROOT page is published. The main menu and the
    /// quick Commands menu both read this for their catalogue rows.
    pub fn root_ready(&self, route: MenuRoute) -> bool {
        root_projection_ready(
            route,
            self.projection(route, MenuPageId::ROOT)
                .map(|projection| &projection.key),
        )
    }

    /// Resolving an enabled read-only row returns its read-only action without creating an effect.
    pub fn resolve(
        &self,
        selection: MenuRowSelection,
    ) -> Result<&MenuProviderRow, MenuSelectionError> {
        let key = selection.projection;
        if !self.owners.contains_key(&key.route) {
            return Err(MenuSelectionError::MissingProvider);
        }
        let projection = self
            .projection(key.route, key.page)
            .ok_or(MenuSelectionError::MissingProjection)?;
        if projection.key != key {
            return Err(MenuSelectionError::StaleProjection);
        }
        let row = projection
            .rows
            .iter()
            .find(|row| row.id == selection.row)
            .ok_or(MenuSelectionError::MissingRow)?;
        if !row.enabled {
            return Err(MenuSelectionError::DisabledRow);
        }
        Ok(row)
    }

    pub fn clear_projections(&mut self) {
        let routes: BTreeSet<MenuRoute> =
            self.projections.keys().map(|(route, _)| *route).collect();
        self.projections.clear();
        for route in routes {
            self.touch(route);
        }
    }

    pub fn clear_route(&mut self, route: MenuRoute) {
        let before = self.projections.len();
        self.projections
            .retain(|(existing, _), _| *existing != route);
        if self.projections.len() != before {
            self.touch(route);
        }
    }

    /// Removes one page while preserving generation monotonicity for republication.
    pub fn clear_page(&mut self, route: MenuRoute, page: MenuPageId) {
        if self.projections.remove(&(route, page)).is_some() {
            self.touch(route);
        }
    }

    fn require_owner(
        &self,
        route: MenuRoute,
        owner: MenuProviderId,
    ) -> Result<(), MenuProviderError> {
        match self.owner(route) {
            None => Err(MenuProviderError::MissingProvider(route)),
            Some(existing) if existing != owner => Err(MenuProviderError::WrongOwner(route)),
            Some(_) => Ok(()),
        }
    }
}

/// Installed by the selected host input owner, rather than by presentation or feature providers.
#[derive(Resource, Default)]
pub struct ProviderMenuInputAvailable;

#[derive(Message, Debug, Clone, Copy)]
pub struct MenuProviderHovered(pub MenuRowSelection);

pub struct MenuNavigationPlugin;

impl Plugin for MenuNavigationPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MenuProviders>()
            .init_resource::<DynamicMenu>()
            .add_message::<MenuProviderHovered>()
            .configure_sets(
                Update,
                (
                    MenuNavigationSet::Context,
                    MenuNavigationSet::Providers,
                    MenuNavigationSet::Projection,
                    MenuNavigationSet::Input,
                    MenuNavigationSet::Pointer,
                    MenuNavigationSet::Presentation,
                )
                    .chain(),
            )
            .add_systems(
                Update,
                invalidate_provider_context.in_set(MenuNavigationSet::Context),
            )
            .add_systems(
                Update,
                project_provider_menu
                    .in_set(MenuNavigationSet::Projection)
                    .before(super::menu::menu_mouse_hover_system)
                    .before(super::menu::menu_mouse_click_system),
            )
            .add_systems(
                Update,
                project_provider_menu
                    .in_set(MenuNavigationSet::Presentation)
                    .before(super::menu::update_main_menu)
                    .before(super::menu_help_bar::MenuHelpContentSet),
            );
    }
}

fn invalidate_provider_context(
    scene: Option<Res<kuluu_render_core::snapshot::SceneState>>,
    mut previous: Local<Option<(Option<u32>, u64)>>,
    mut providers: ResMut<MenuProviders>,
) {
    let context = scene.map(|scene| (scene.snapshot.self_char_id, scene.snapshot.zone_generation));
    if previous.is_some() && *previous != context {
        providers.clear_projections();
    }
    *previous = context;
}

fn project_provider_menu(
    mode: Option<Res<InputMode>>,
    input: Option<Res<ProviderMenuInputAvailable>>,
    providers: Res<MenuProviders>,
    mut dynamic: ResMut<DynamicMenu>,
) {
    let owners = if input.is_some() {
        providers.owners.clone()
    } else {
        BTreeMap::new()
    };
    let roots: BTreeMap<_, _> = if input.is_some() {
        MenuRoute::ALL
            .into_iter()
            .filter_map(|route| {
                providers
                    .projection(route, MenuPageId::ROOT)
                    .map(|projection| (route, projection.key))
            })
            .collect()
    } else {
        BTreeMap::new()
    };
    let projection = if input.is_some() {
        mode.as_deref().and_then(|mode| {
            let parked = mode.ability_target_parent();
            let stack = match mode.menu_presentation() {
                InputMode::Menu(stack) => stack,
                _ => parked.as_ref()?,
            };
            let MenuKind::Provided { route, page } = stack.current()?.kind else {
                return None;
            };
            providers.projection(route, page).cloned()
        })
    } else {
        None
    };
    let parent = projection
        .as_ref()
        .filter(|projection| projection.presentation.retain_route_root)
        .and_then(|projection| {
            let list = projection.key.route.list_route();
            providers
                .projection(list, MenuPageId::ROOT)
                .filter(|list| list.key != projection.key)
        })
        .cloned();
    if dynamic.provider_parent != parent {
        dynamic.provider_parent = parent;
    }
    if dynamic.provider_owners != owners {
        dynamic.provider_owners = owners;
    }
    if dynamic.provider_roots != roots {
        dynamic.provider_roots = roots;
    }
    if dynamic.provider != projection {
        dynamic.provider = projection;
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn context_commands_route_cannot_claim_an_ordinary_root_label() {
        assert_eq!(super::MenuRoute::from_root_label("Commands"), None);
        for route in super::MenuRoute::ALL
            .into_iter()
            .filter(|route| *route != super::MenuRoute::WorldCommands)
        {
            assert_eq!(
                super::MenuRoute::from_root_label(route.root_label()),
                Some(route)
            );
        }
    }

    use super::*;

    const OWNER: MenuProviderId = MenuProviderId("missions");
    const PAGE: MenuPageId = MenuPageId(0);

    fn row(id: u64, enabled: bool) -> MenuProviderRow {
        MenuProviderRow {
            note: None,
            id: MenuRowId(id),
            label: format!("Row {id}"),
            help: "Browse".into(),
            enabled,
            action: MenuRowAction::ReadOnly,
        }
    }

    fn publish(providers: &mut MenuProviders, rows: Vec<MenuProviderRow>) -> MenuProjectionKey {
        providers
            .publish(
                MenuRoute::Missions,
                OWNER,
                PAGE,
                MenuVerticalPolicy::Wrap,
                "Missions".into(),
                rows,
            )
            .unwrap()
    }

    #[test]
    fn root_ready_needs_a_published_root_and_ignores_other_pages() {
        let mut providers = MenuProviders::default();
        assert!(!providers.root_ready(MenuRoute::Missions), "omitted");
        providers.register(MenuRoute::Missions, OWNER).unwrap();
        assert!(!providers.root_ready(MenuRoute::Missions), "unready");
        let other = MenuPageId(1);
        providers
            .publish(
                MenuRoute::Missions,
                OWNER,
                other,
                MenuVerticalPolicy::Wrap,
                "Missions".into(),
                vec![row(1, true)],
            )
            .unwrap();
        assert!(!providers.root_ready(MenuRoute::Missions), "non-root page");
        providers
            .publish(
                MenuRoute::Missions,
                OWNER,
                MenuPageId::ROOT,
                MenuVerticalPolicy::Wrap,
                "Missions".into(),
                Vec::new(),
            )
            .unwrap();
        assert!(providers.root_ready(MenuRoute::Missions), "empty list");
        providers.clear_route(MenuRoute::Missions);
        assert!(!providers.root_ready(MenuRoute::Missions), "cleared");
    }

    #[test]
    fn route_revision_tracks_changes_to_one_route_only() {
        let mut providers = MenuProviders::default();
        providers.register(MenuRoute::Missions, OWNER).unwrap();
        providers
            .register(MenuRoute::Quests, MenuProviderId("quests"))
            .unwrap();
        let quests = providers.route_revision(MenuRoute::Quests);
        let mut revision = providers.route_revision(MenuRoute::Missions);
        let mut changed = |providers: &MenuProviders, expected: bool| {
            let now = providers.route_revision(MenuRoute::Missions);
            assert_eq!(now != revision, expected);
            revision = now;
        };
        publish(&mut providers, vec![row(1, true)]);
        changed(&providers, true);
        publish(&mut providers, vec![row(1, true)]);
        changed(&providers, false);
        publish(&mut providers, vec![row(1, false)]);
        changed(&providers, true);
        providers.clear_page(MenuRoute::Missions, MenuPageId(9));
        changed(&providers, false);
        providers.clear_page(MenuRoute::Missions, PAGE);
        changed(&providers, true);
        providers.clear_route(MenuRoute::Missions);
        changed(&providers, false);
        publish(&mut providers, vec![row(1, true)]);
        providers.clear_route(MenuRoute::Missions);
        changed(&providers, true);
        publish(&mut providers, vec![row(1, true)]);
        providers.clear_projections();
        changed(&providers, true);
        providers.unregister(MenuRoute::Missions, OWNER).unwrap();
        changed(&providers, true);
        assert_eq!(providers.route_revision(MenuRoute::Quests), quests);
    }

    fn selection(projection: MenuProjectionKey, row: u64) -> MenuRowSelection {
        MenuRowSelection {
            projection,
            row: MenuRowId(row),
        }
    }

    #[test]
    fn ownership_rejects_duplicates_and_unauthorized_changes() {
        let mut providers = MenuProviders::default();
        providers.register(MenuRoute::Missions, OWNER).unwrap();
        let key = publish(&mut providers, vec![row(1, true)]);
        assert_eq!(
            providers.register(MenuRoute::Missions, OWNER),
            Err(MenuProviderError::DuplicateOwner(MenuRoute::Missions))
        );
        let other = MenuProviderId("other");
        assert_eq!(
            providers.publish(
                MenuRoute::Missions,
                other,
                PAGE,
                MenuVerticalPolicy::Wrap,
                "Missions".into(),
                vec![row(1, true)]
            ),
            Err(MenuProviderError::WrongOwner(MenuRoute::Missions))
        );
        assert_eq!(
            providers.unregister(MenuRoute::Missions, other),
            Err(MenuProviderError::WrongOwner(MenuRoute::Missions))
        );
        assert!(providers.resolve(selection(key, 1)).is_ok());
    }

    #[test]
    fn rejected_publications_preserve_existing_projection() {
        let mut providers = MenuProviders::default();
        assert_eq!(
            providers.publish(
                MenuRoute::Missions,
                OWNER,
                PAGE,
                MenuVerticalPolicy::Wrap,
                String::new(),
                vec![]
            ),
            Err(MenuProviderError::MissingProvider(MenuRoute::Missions))
        );
        assert!(providers.projection(MenuRoute::Missions, PAGE).is_none());
        providers.register(MenuRoute::Missions, OWNER).unwrap();
        let key = publish(&mut providers, vec![row(1, true)]);
        let previous = providers
            .projection(MenuRoute::Missions, PAGE)
            .unwrap()
            .clone();
        assert_eq!(
            providers.publish(
                MenuRoute::Missions,
                OWNER,
                PAGE,
                MenuVerticalPolicy::Wrap,
                "Invalid".into(),
                vec![row(2, true), row(2, false)]
            ),
            Err(MenuProviderError::DuplicateRow(MenuRowId(2)))
        );
        assert_eq!(
            providers.projection(MenuRoute::Missions, PAGE),
            Some(&previous)
        );
        assert!(providers.resolve(selection(key, 1)).is_ok());
    }

    #[test]
    fn resolution_requires_exact_projection_identity_and_enabled_row() {
        let mut providers = MenuProviders::default();
        providers.register(MenuRoute::Missions, OWNER).unwrap();
        let key = publish(&mut providers, vec![row(1, true), row(2, false)]);
        assert_eq!(
            providers.resolve(selection(key, 1)).unwrap().action,
            MenuRowAction::ReadOnly
        );
        assert_eq!(
            providers.resolve(selection(key, 2)),
            Err(MenuSelectionError::DisabledRow)
        );
        assert_eq!(
            providers.resolve(selection(key, 3)),
            Err(MenuSelectionError::MissingRow)
        );
        let wrong_page = MenuProjectionKey {
            page: MenuPageId(1),
            ..key
        };
        assert_eq!(
            providers.resolve(selection(wrong_page, 1)),
            Err(MenuSelectionError::MissingProjection)
        );
        let wrong_route = MenuProjectionKey {
            route: MenuRoute::Quests,
            ..key
        };
        assert_eq!(
            providers.resolve(selection(wrong_route, 1)),
            Err(MenuSelectionError::MissingProvider)
        );
        publish(&mut providers, vec![row(1, true), row(3, true)]);
        assert_eq!(
            providers.resolve(selection(key, 1)),
            Err(MenuSelectionError::StaleProjection)
        );
    }

    #[test]
    fn unchanged_publication_preserves_queued_selection_and_generation() {
        let mut providers = MenuProviders::default();
        providers.register(MenuRoute::Missions, OWNER).unwrap();
        let key = publish(&mut providers, vec![row(1, true)]);
        assert_eq!(
            providers
                .projection(MenuRoute::Missions, PAGE)
                .unwrap()
                .presentation,
            MenuPresentation {
                surface: MenuSurface::Generic,
                retain_root_backdrop: false,
                counter: None,
                underlined_row: None,
                retain_route_root: false,
                untitled_list: false,
                sideways: None,
            }
        );
        let generation = providers.generation;
        assert_eq!(publish(&mut providers, vec![row(1, true)]), key);
        assert_eq!(providers.generation, generation);
        assert!(providers.resolve(selection(key, 1)).is_ok());
        let changed = providers
            .publish(
                MenuRoute::Missions,
                OWNER,
                PAGE,
                MenuVerticalPolicy::Wrap,
                "Changed title".into(),
                vec![row(1, true)],
            )
            .unwrap();
        assert_ne!(changed, key);
        assert_eq!(
            providers.resolve(selection(key, 1)),
            Err(MenuSelectionError::StaleProjection)
        );
        let changed_rows = providers
            .publish(
                MenuRoute::Missions,
                OWNER,
                PAGE,
                MenuVerticalPolicy::Wrap,
                "Changed title".into(),
                vec![row(1, false)],
            )
            .unwrap();
        assert_ne!(changed_rows, changed);
        assert_eq!(
            providers.resolve(selection(changed, 1)),
            Err(MenuSelectionError::StaleProjection)
        );
    }

    #[test]
    fn clearing_and_provider_replacement_never_reuse_projection_keys() {
        let mut providers = MenuProviders::default();
        providers.register(MenuRoute::Missions, OWNER).unwrap();
        let old = publish(&mut providers, vec![row(1, true)]);
        providers.clear_projections();
        assert_eq!(
            providers.resolve(selection(old, 1)),
            Err(MenuSelectionError::MissingProjection)
        );
        let after_clear = publish(&mut providers, vec![row(1, true)]);
        assert_ne!(old, after_clear);
        providers.clear_route(MenuRoute::Missions);
        let after_route_clear = publish(&mut providers, vec![row(1, true)]);
        assert_ne!(after_clear, after_route_clear);
        providers.unregister(MenuRoute::Missions, OWNER).unwrap();
        assert_eq!(
            providers.resolve(selection(after_route_clear, 1)),
            Err(MenuSelectionError::MissingProvider)
        );
        providers.register(MenuRoute::Missions, OWNER).unwrap();
        let replacement = publish(&mut providers, vec![row(1, true)]);
        assert_ne!(after_route_clear, replacement);
        assert_eq!(
            providers.resolve(selection(old, 1)),
            Err(MenuSelectionError::StaleProjection)
        );
    }

    #[test]
    fn route_removal_preserves_other_providers_and_pages() {
        let mut providers = MenuProviders::default();
        providers.register(MenuRoute::Missions, OWNER).unwrap();
        providers
            .register(MenuRoute::ViewHouse, MenuProviderId("storage"))
            .unwrap();
        let mission = publish(&mut providers, vec![row(1, true)]);
        let house = providers
            .publish(
                MenuRoute::ViewHouse,
                MenuProviderId("storage"),
                PAGE,
                MenuVerticalPolicy::Wrap,
                "Storage".into(),
                vec![row(1, true)],
            )
            .unwrap();
        providers.clear_route(MenuRoute::Missions);
        assert_eq!(
            providers.resolve(selection(mission, 1)),
            Err(MenuSelectionError::MissingProjection)
        );
        assert!(providers.resolve(selection(house, 1)).is_ok());
    }

    #[test]
    fn identity_changes_cannot_redirect_a_selection_to_another_published_page() {
        let mut providers = MenuProviders::default();
        providers.register(MenuRoute::Missions, OWNER).unwrap();
        providers
            .register(MenuRoute::Quests, MenuProviderId("quests"))
            .unwrap();
        let first = publish(&mut providers, vec![row(1, true)]);
        let mut next_row = row(1, true);
        next_row.action = MenuRowAction::OpenPage(MenuPageId(2));
        let next = providers
            .publish(
                MenuRoute::Missions,
                OWNER,
                MenuPageId(1),
                MenuVerticalPolicy::Wrap,
                "Next".into(),
                vec![next_row],
            )
            .unwrap();
        let mut quest_row = row(1, true);
        quest_row.action = MenuRowAction::Domain(MenuActionId(7));
        let quest = providers
            .publish(
                MenuRoute::Quests,
                MenuProviderId("quests"),
                PAGE,
                MenuVerticalPolicy::Wrap,
                "Quests".into(),
                vec![quest_row],
            )
            .unwrap();
        assert_eq!(
            providers.resolve(selection(
                MenuProjectionKey {
                    page: next.page,
                    ..first
                },
                1
            )),
            Err(MenuSelectionError::StaleProjection)
        );
        assert_eq!(
            providers.resolve(selection(
                MenuProjectionKey {
                    route: quest.route,
                    ..first
                },
                1
            )),
            Err(MenuSelectionError::StaleProjection)
        );
        assert_eq!(
            providers.resolve(selection(next, 1)).unwrap().action,
            MenuRowAction::OpenPage(MenuPageId(2))
        );
        assert_eq!(
            providers.resolve(selection(quest, 1)).unwrap().action,
            MenuRowAction::Domain(MenuActionId(7))
        );
        assert!(providers.resolve(selection(first, 1)).is_ok());
    }

    #[test]
    fn generation_exhaustion_preserves_previous_projection() {
        let mut providers = MenuProviders::default();
        providers.register(MenuRoute::Missions, OWNER).unwrap();
        let key = publish(&mut providers, vec![row(1, true)]);
        providers.generation = u64::MAX;
        assert_eq!(publish(&mut providers, vec![row(1, true)]), key);
        assert_eq!(
            providers.publish(
                MenuRoute::Missions,
                OWNER,
                PAGE,
                MenuVerticalPolicy::Wrap,
                String::new(),
                vec![]
            ),
            Err(MenuProviderError::GenerationExhausted)
        );
        assert!(providers.resolve(selection(key, 1)).is_ok());
    }

    #[test]
    fn policy_changes_invalidate_previous_input() {
        let mut providers = MenuProviders::default();
        providers.register(MenuRoute::Missions, OWNER).unwrap();
        let key = publish(&mut providers, vec![row(1, true)]);
        let clamped = providers
            .publish(
                MenuRoute::Missions,
                OWNER,
                PAGE,
                MenuVerticalPolicy::Clamp,
                "Missions".into(),
                vec![row(1, true)],
            )
            .unwrap();
        assert_ne!(key, clamped);
        assert_eq!(
            providers.resolve(selection(key, 1)),
            Err(MenuSelectionError::StaleProjection)
        );
    }

    #[test]
    fn presentation_and_counter_changes_invalidate_previous_input() {
        let mut providers = MenuProviders::default();
        providers.register(MenuRoute::Missions, OWNER).unwrap();
        let generic = publish(&mut providers, vec![row(1, true)]);
        let mut content = MenuPageContent {
            title: "Missions".into(),
            rows: vec![row(1, true)],
            vertical: MenuVerticalPolicy::Wrap,
            presentation: MenuPresentation {
                surface: MenuSurface::FeatureOwned,
                retain_root_backdrop: false,
                counter: None,
                underlined_row: None,
                retain_route_root: false,
                untitled_list: false,
                sideways: None,
            },
        };
        let custom = providers
            .publish_presented(MenuRoute::Missions, OWNER, PAGE, content.clone())
            .unwrap();
        assert_ne!(generic, custom);
        assert_eq!(
            providers.resolve(selection(generic, 1)),
            Err(MenuSelectionError::StaleProjection)
        );
        assert_eq!(
            providers
                .publish_presented(MenuRoute::Missions, OWNER, PAGE, content.clone())
                .unwrap(),
            custom
        );
        content.presentation.counter = Some((0, 50));
        let counted = providers
            .publish_presented(MenuRoute::Missions, OWNER, PAGE, content.clone())
            .unwrap();
        assert_ne!(custom, counted);
        content.presentation.counter = Some((1, 50));
        let changed_count = providers
            .publish_presented(MenuRoute::Missions, OWNER, PAGE, content)
            .unwrap();
        assert_ne!(counted, changed_count);
        assert_eq!(
            providers.resolve(selection(counted, 1)),
            Err(MenuSelectionError::StaleProjection)
        );
        let reset = publish(&mut providers, vec![row(1, true)]);
        assert_ne!(reset, changed_count);
        assert_eq!(
            providers
                .projection(MenuRoute::Missions, PAGE)
                .unwrap()
                .presentation,
            MenuPresentation::default()
        );
    }

    #[test]
    fn custom_surface_suppression_is_specific_to_the_projected_page() {
        let mut providers = MenuProviders::default();
        providers.register(MenuRoute::Missions, OWNER).unwrap();
        providers
            .publish_presented(
                MenuRoute::Missions,
                OWNER,
                PAGE,
                MenuPageContent {
                    title: "Custom".into(),
                    rows: Vec::new(),
                    vertical: MenuVerticalPolicy::Clamp,
                    presentation: MenuPresentation {
                        surface: MenuSurface::FeatureOwned,
                        retain_root_backdrop: false,
                        counter: None,
                        underlined_row: None,
                        retain_route_root: false,
                        untitled_list: false,
                        sideways: None,
                    },
                },
            )
            .unwrap();
        let mut dynamic = DynamicMenu {
            provider: providers.projection(MenuRoute::Missions, PAGE).cloned(),
            ..Default::default()
        };
        let kind = MenuKind::Provided {
            route: MenuRoute::Missions,
            page: PAGE,
        };
        assert!(super::super::menu::generic_menu_suppressed(kind, &dynamic));
        assert!(!super::super::menu::generic_menu_suppressed(
            MenuKind::Root,
            &dynamic
        ));
        assert!(!super::super::menu::generic_menu_suppressed(
            MenuKind::Provided {
                route: MenuRoute::Missions,
                page: MenuPageId(1),
            },
            &dynamic
        ));
        assert!(!super::super::menu::generic_menu_suppressed(
            MenuKind::Provided {
                route: MenuRoute::Quests,
                page: PAGE,
            },
            &dynamic
        ));
        dynamic.provider.as_mut().unwrap().presentation = MenuPresentation::default();
        assert!(!super::super::menu::generic_menu_suppressed(kind, &dynamic));
    }

    fn projection_app() -> App {
        let mut app = App::new();
        app.add_plugins((
            super::super::command_menu::CommandMenuModelPlugin::default(),
            MenuNavigationPlugin,
        ));
        app.insert_resource(InputMode::Menu(
            kuluu_render_ui::input_mode::MenuStack::root(),
        ));
        app.world_mut()
            .resource_mut::<MenuProviders>()
            .register(MenuRoute::Missions, OWNER)
            .unwrap();
        publish(
            &mut app.world_mut().resource_mut::<MenuProviders>(),
            vec![row(7, true)],
        );
        app
    }

    #[test]
    fn presentation_requires_provider_and_input_owner_and_preserves_legacy_roots() {
        let mut app = projection_app();
        app.update();
        let dynamic = app.world().resource::<DynamicMenu>();
        assert!(dynamic.root_entry_disabled_at(12));
        assert!(dynamic.root_provider_route(12).is_none());
        assert_eq!(
            super::super::menu::entry_label(MenuKind::Root, 8, dynamic),
            "Search"
        );
        app.insert_resource(ProviderMenuInputAvailable);
        app.update();
        let dynamic = app.world().resource::<DynamicMenu>();
        assert_eq!(dynamic.root_provider_route(12), Some(MenuRoute::Missions));
        assert!(!dynamic.root_entry_disabled_at(12));
        assert!(dynamic.root_entry_disabled_at(13));
        app.world_mut()
            .remove_resource::<ProviderMenuInputAvailable>();
        app.update();
        assert!(app
            .world()
            .resource::<DynamicMenu>()
            .root_entry_disabled_at(12));
    }

    #[test]
    fn installed_root_ownership_survives_unready_pages_until_unregister_or_input_omission() {
        let mut app = projection_app();
        app.insert_resource(ProviderMenuInputAvailable);
        app.update();
        let old = app.world().resource::<DynamicMenu>().provider_roots[&MenuRoute::Missions];
        assert!(!app
            .world()
            .resource::<DynamicMenu>()
            .root_entry_disabled_at(12));
        app.world_mut()
            .resource_mut::<MenuProviders>()
            .clear_route(MenuRoute::Missions);
        app.update();
        let dynamic = app.world().resource::<DynamicMenu>();
        assert_eq!(dynamic.root_provider_route(12), Some(MenuRoute::Missions));
        assert_eq!(
            dynamic.provider_owners.get(&MenuRoute::Missions),
            Some(&OWNER)
        );
        assert!(dynamic.provider_roots.is_empty());
        assert!(dynamic.root_entry_disabled_at(12));
        assert!(!dynamic.root_entry_disabled_at(8));
        app.world_mut()
            .resource_mut::<MenuProviders>()
            .publish(
                MenuRoute::Missions,
                OWNER,
                MenuPageId(9),
                MenuVerticalPolicy::Clamp,
                "Child only".into(),
                vec![row(9, true)],
            )
            .unwrap();
        app.update();
        assert!(app
            .world()
            .resource::<DynamicMenu>()
            .root_entry_disabled_at(12));
        let new = publish(
            &mut app.world_mut().resource_mut::<MenuProviders>(),
            vec![row(7, true)],
        );
        app.update();
        let dynamic = app.world().resource::<DynamicMenu>();
        assert_ne!(old, new);
        assert_eq!(dynamic.provider_roots.get(&MenuRoute::Missions), Some(&new));
        assert!(!dynamic.root_entry_disabled_at(12));
        app.world_mut()
            .resource_mut::<MenuProviders>()
            .unregister(MenuRoute::Missions, OWNER)
            .unwrap();
        app.update();
        let dynamic = app.world().resource::<DynamicMenu>();
        assert_eq!(dynamic.root_provider_route(12), None);
        assert!(dynamic.provider_roots.is_empty());
        assert!(dynamic.root_entry_disabled_at(12));
        app.world_mut()
            .resource_mut::<MenuProviders>()
            .register(MenuRoute::Missions, OWNER)
            .unwrap();
        app.update();
        let dynamic = app.world().resource::<DynamicMenu>();
        assert_eq!(dynamic.root_provider_route(12), Some(MenuRoute::Missions));
        assert!(dynamic.root_entry_disabled_at(12));
        app.world_mut()
            .remove_resource::<ProviderMenuInputAvailable>();
        app.update();
        let dynamic = app.world().resource::<DynamicMenu>();
        assert_eq!(dynamic.root_provider_route(12), None);
        assert!(dynamic.provider_owners.is_empty() && dynamic.provider_roots.is_empty());
        assert_eq!(
            app.world()
                .resource::<MenuProviders>()
                .owner(MenuRoute::Missions),
            Some(OWNER)
        );
        assert_eq!(
            super::super::menu::entry_label(MenuKind::Root, 8, dynamic),
            "Search"
        );
    }

    #[test]
    fn provided_presentation_uses_exact_active_route_and_page() {
        let mut app = projection_app();
        app.insert_resource(ProviderMenuInputAvailable);
        let kind = MenuKind::Provided {
            route: MenuRoute::Missions,
            page: PAGE,
        };
        {
            let mut mode = app.world_mut().resource_mut::<InputMode>();
            let InputMode::Menu(stack) = &mut *mode else {
                unreachable!()
            };
            stack.push(kind);
        }
        app.update();
        let dynamic = app.world().resource::<DynamicMenu>();
        assert_eq!(super::super::menu::entry_count(kind, dynamic, false), 1);
        assert_eq!(super::super::menu::entry_label(kind, 0, dynamic), "Row 7");
        assert!(dynamic
            .provider_projection(MenuKind::Provided {
                route: MenuRoute::Missions,
                page: MenuPageId(1)
            })
            .is_none());
        app.world_mut()
            .resource_mut::<MenuProviders>()
            .clear_route(MenuRoute::Missions);
        app.update();
        assert!(app
            .world()
            .resource::<DynamicMenu>()
            .provider_projection(kind)
            .is_none());
    }

    #[test]
    fn context_loss_clears_projections_without_reusing_generations() {
        let mut app = projection_app();
        app.insert_resource(ProviderMenuInputAvailable);
        let mut scene = kuluu_render_core::snapshot::SceneState::default();
        scene.snapshot.self_char_id = Some(1);
        app.insert_resource(scene);
        app.update();
        let old = app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Missions, PAGE)
            .unwrap()
            .key;
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot
            .zone_generation += 1;
        app.update();
        assert!(app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Missions, PAGE)
            .is_none());
        let dynamic = app.world().resource::<DynamicMenu>();
        assert_eq!(dynamic.root_provider_route(12), Some(MenuRoute::Missions));
        assert!(dynamic.root_entry_disabled_at(12));
        let new = publish(
            &mut app.world_mut().resource_mut::<MenuProviders>(),
            vec![row(7, true)],
        );
        assert_ne!(old, new);
        app.update();
        assert!(!app
            .world()
            .resource::<DynamicMenu>()
            .root_entry_disabled_at(12));
        app.world_mut()
            .remove_resource::<kuluu_render_core::snapshot::SceneState>();
        app.update();
        assert!(app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Missions, PAGE)
            .is_none());
        let dynamic = app.world().resource::<DynamicMenu>();
        assert_eq!(dynamic.root_provider_route(12), Some(MenuRoute::Missions));
        assert!(dynamic.root_entry_disabled_at(12));
    }

    #[test]
    fn provided_hover_emits_drawn_identity_without_writing_the_stack() {
        let mut app = projection_app();
        app.insert_resource(ProviderMenuInputAvailable)
            .add_message::<bevy::picking::pointer::PointerInput>()
            .init_resource::<kuluu_render_core::graphics_settings::GraphicsSettings>()
            .add_systems(Update, super::super::menu::menu_mouse_hover_system);
        let kind = MenuKind::Provided {
            route: MenuRoute::Missions,
            page: PAGE,
        };
        {
            let mut mode = app.world_mut().resource_mut::<InputMode>();
            let InputMode::Menu(stack) = &mut *mode else {
                unreachable!()
            };
            stack.push(kind);
        }
        let key = app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Missions, PAGE)
            .unwrap()
            .key;
        let drawn = selection(key, 7);
        app.world_mut().spawn((
            super::super::menu::MainMenuRow { slot: 1 },
            super::super::menu::ProviderMenuRow {
                slot: 1,
                selection: Some(drawn),
            },
            bevy::picking::hover::Hovered(true),
        ));
        app.update();
        assert!(
            app.world()
                .resource::<Messages<MenuProviderHovered>>()
                .is_empty(),
            "a list that opens under a resting pointer keeps its row"
        );
        crate::hud::list_hover::test_pointer::move_mouse(&mut app);
        app.update();
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            unreachable!()
        };
        assert_eq!(stack.current().unwrap().cursor, 0);
        let hovers: Vec<_> = app
            .world_mut()
            .resource_mut::<Messages<MenuProviderHovered>>()
            .drain()
            .map(|event| event.0)
            .collect();
        assert_eq!(hovers, vec![drawn]);
    }
}

#[cfg(test)]
mod catalogue_page_tests {
    use super::*;
    #[test]
    fn unavailable_catalogue_page_does_not_drop_its_owner_or_category_root() {
        let mut providers = MenuProviders::default();
        let owner = MenuProviderId("catalogue-page-test");
        providers.register(MenuRoute::Magic, owner).unwrap();
        providers
            .publish(
                MenuRoute::Magic,
                owner,
                MenuPageId::ROOT,
                MenuVerticalPolicy::Wrap,
                "Categories".into(),
                vec![],
            )
            .unwrap();
        let publish = |providers: &mut MenuProviders| {
            providers
                .publish(
                    MenuRoute::Magic,
                    owner,
                    MenuPageId(1),
                    MenuVerticalPolicy::Wrap,
                    "Spells".into(),
                    vec![MenuProviderRow {
                        note: None,
                        id: MenuRowId(1),
                        label: "Cure".into(),
                        help: String::new(),
                        enabled: true,
                        action: MenuRowAction::Domain(MenuActionId(1)),
                    }],
                )
                .unwrap()
        };
        let first = publish(&mut providers);
        let selection = MenuRowSelection {
            projection: first,
            row: MenuRowId(1),
        };
        providers.clear_page(MenuRoute::Magic, MenuPageId(1));
        assert_eq!(providers.owner(MenuRoute::Magic), Some(owner));
        assert!(providers
            .projection(MenuRoute::Magic, MenuPageId::ROOT)
            .is_some());
        assert_eq!(
            providers.resolve(selection),
            Err(MenuSelectionError::MissingProjection)
        );
        assert_ne!(publish(&mut providers), first);
        assert_eq!(
            providers.resolve(selection),
            Err(MenuSelectionError::StaleProjection)
        );
    }
}
