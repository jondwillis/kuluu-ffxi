//! Passive original spell categories and text scoped to the selected DAT source.

use std::sync::Arc;

use bevy::app::PluginGroupBuilder;
use bevy::prelude::*;
use ffxi_dat::spell_catalog::{
    OriginalSpellCatalog as SpellCatalog, SpellCatalogEntry, SpellCatalogError,
    SpellCatalogLookupError, SpellId,
};
use ffxi_dat::DatRoot;

use crate::dat_root::ItemDatRoot;
use crate::schedule_sets::MenuNavigationSet;

#[derive(Debug)]
pub enum OriginalSpellCatalogUnavailable<'a> {
    MissingSource,
    Resource(&'a SpellCatalogError),
    Lookup(SpellCatalogLookupError),
}

#[derive(Resource, Default)]
pub struct OriginalSpellCatalog {
    source: Option<Arc<DatRoot>>,
    generation: u64,
    catalog: Option<Result<SpellCatalog, SpellCatalogError>>,
}

impl OriginalSpellCatalog {
    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn source(&self) -> Option<&Arc<DatRoot>> {
        self.source.as_ref()
    }

    pub fn catalog(&self) -> Result<&SpellCatalog, OriginalSpellCatalogUnavailable<'_>> {
        match self.catalog.as_ref() {
            None => Err(OriginalSpellCatalogUnavailable::MissingSource),
            Some(Ok(table)) => Ok(table),
            Some(Err(error)) => Err(OriginalSpellCatalogUnavailable::Resource(error)),
        }
    }

    pub fn entry(
        &self,
        id: SpellId,
    ) -> Result<SpellCatalogEntry<'_>, OriginalSpellCatalogUnavailable<'_>> {
        self.catalog()?
            .entry(id)
            .map_err(OriginalSpellCatalogUnavailable::Lookup)
    }
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct OriginalSpellCatalogSet;

pub struct OriginalSpellCatalogPlugins;

impl PluginGroup for OriginalSpellCatalogPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>().add(OriginalSpellCatalogPlugin)
    }
}

/// Replace ItemDatRoot's Arc when install resources or overlays change, including changes at the same path.
/// The same Arc retains cached success or failure across session and zone changes.
pub struct OriginalSpellCatalogPlugin;

impl Plugin for OriginalSpellCatalogPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<OriginalSpellCatalog>()
            .configure_sets(
                Update,
                OriginalSpellCatalogSet.before(MenuNavigationSet::Providers),
            )
            .add_systems(
                Update,
                refresh_spell_catalog.in_set(OriginalSpellCatalogSet),
            );
    }
}

fn refresh_spell_catalog(root: Option<Res<ItemDatRoot>>, mut cache: ResMut<OriginalSpellCatalog>) {
    let source = root.as_ref().and_then(|root| root.0.as_ref());
    let unchanged = match (cache.source.as_ref(), source) {
        (None, None) => true,
        (Some(previous), Some(current)) => Arc::ptr_eq(previous, current),
        _ => false,
    };
    if unchanged {
        return;
    }
    let catalog = source.map(|root| SpellCatalog::open(root));
    let generation = cache
        .generation
        .checked_add(1)
        .expect("original spell catalog source generation exhausted");
    *cache = OriginalSpellCatalog {
        source: source.cloned(),
        generation,
        catalog,
    };
}
