//! Provider-owned menu projections and stale-input rejection.
//!
//! This module does not navigate menus or submit feature commands.

use std::collections::{BTreeMap, BTreeSet};

use bevy::prelude::Resource;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MenuRoute {
    Missions,
    Quests,
    ViewHouse,
}

/// Identifies a feature owner without storing executable provider callbacks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuProviderId(pub &'static str);

/// Page and row identifiers are local to their owning route.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct MenuPageId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct MenuRowId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuActionId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuRowAction {
    ReadOnly,
    OpenPage(MenuPageId),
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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuProjectionGeneration(u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuProjectionKey {
    pub route: MenuRoute,
    pub page: MenuPageId,
    pub generation: MenuProjectionGeneration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuRowSelection {
    pub projection: MenuProjectionKey,
    pub row: MenuRowId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuProjection {
    pub key: MenuProjectionKey,
    pub title: String,
    pub rows: Vec<MenuProviderRow>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuProviderError {
    DuplicateOwner(MenuRoute),
    MissingProvider(MenuRoute),
    WrongOwner(MenuRoute),
    DuplicateRow(MenuRowId),
    GenerationExhausted,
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
}

impl MenuProviders {
    pub fn owner(&self, route: MenuRoute) -> Option<MenuProviderId> {
        self.owners.get(&route).copied()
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
        Ok(())
    }

    /// Validation failures preserve the previous projection and generation.
    /// Identical content retains its key; changed content receives a fresh generation.
    pub fn publish(
        &mut self,
        route: MenuRoute,
        owner: MenuProviderId,
        page: MenuPageId,
        title: String,
        rows: Vec<MenuProviderRow>,
    ) -> Result<MenuProjectionKey, MenuProviderError> {
        self.require_owner(route, owner)?;
        let mut identities = BTreeSet::new();
        for row in &rows {
            if !identities.insert(row.id) {
                return Err(MenuProviderError::DuplicateRow(row.id));
            }
        }
        if let Some(existing) = self.projection(route, page) {
            if existing.title == title && existing.rows == rows {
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
            generation: MenuProjectionGeneration(generation),
        };
        self.projections
            .insert((route, page), MenuProjection { key, title, rows });
        self.generation = generation;
        Ok(key)
    }

    pub fn projection(&self, route: MenuRoute, page: MenuPageId) -> Option<&MenuProjection> {
        self.projections.get(&(route, page))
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
        self.projections.clear();
    }

    pub fn clear_route(&mut self, route: MenuRoute) {
        self.projections
            .retain(|(existing, _), _| *existing != route);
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

#[cfg(test)]
mod tests {
    use super::*;

    const OWNER: MenuProviderId = MenuProviderId("missions");
    const PAGE: MenuPageId = MenuPageId(0);

    fn row(id: u64, enabled: bool) -> MenuProviderRow {
        MenuProviderRow {
            id: MenuRowId(id),
            label: format!("Row {id}"),
            help: "Browse".into(),
            enabled,
            action: MenuRowAction::ReadOnly,
        }
    }

    fn publish(providers: &mut MenuProviders, rows: Vec<MenuProviderRow>) -> MenuProjectionKey {
        providers
            .publish(MenuRoute::Missions, OWNER, PAGE, "Missions".into(), rows)
            .unwrap()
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
            providers.publish(MenuRoute::Missions, OWNER, PAGE, String::new(), vec![]),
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
        let generation = providers.generation;
        assert_eq!(publish(&mut providers, vec![row(1, true)]), key);
        assert_eq!(providers.generation, generation);
        assert!(providers.resolve(selection(key, 1)).is_ok());
        let changed = providers
            .publish(
                MenuRoute::Missions,
                OWNER,
                PAGE,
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
            providers.publish(MenuRoute::Missions, OWNER, PAGE, String::new(), vec![]),
            Err(MenuProviderError::GenerationExhausted)
        );
        assert!(providers.resolve(selection(key, 1)).is_ok());
    }
}
