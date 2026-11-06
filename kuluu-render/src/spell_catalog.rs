//! Passive original spell categories and text scoped to the selected DAT source.

use std::sync::Arc;

use bevy::app::PluginGroupBuilder;
use bevy::prelude::*;
use ffxi_dat::spell_catalog::{
    OriginalSpellCatalog as SpellCatalog, SpellCatalogEntry, SpellCatalogError,
    SpellCatalogLookupError, SpellId,
};
use ffxi_dat::DatRoot;

use crate::hud::item_dat_root::ItemDatRoot;
use crate::hud::menu_navigation::MenuNavigationSet;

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input_mode::{InputMode, MenuStack};
    use ffxi_dat::command_text::CommandTextError;
    use ffxi_dat::spell_catalog::SPELL_HELP_FILE_ID;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct SyntheticRoot(PathBuf);

    impl SyntheticRoot {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "kuluu-spell-catalog-{}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos(),
                NEXT.fetch_add(1, Ordering::Relaxed),
            ));
            std::fs::create_dir(&path).unwrap();
            let count = SPELL_HELP_FILE_ID as usize + 1;
            std::fs::write(path.join("VTABLE.DAT"), vec![1; count]).unwrap();
            std::fs::write(path.join("FTABLE.DAT"), vec![0; count * 2]).unwrap();
            Self(path)
        }

        fn open(&self) -> Arc<DatRoot> {
            Arc::new(DatRoot::open(&self.0).unwrap().with_overlays(Vec::new()))
        }
    }

    impl Drop for SyntheticRoot {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn app() -> App {
        let mut app = App::new();
        let mut stack = MenuStack::root();
        stack.current_mut().unwrap().cursor = 8;
        app.insert_resource(InputMode::Menu(stack))
            .add_plugins(OriginalSpellCatalogPlugins);
        app
    }

    fn assert_input_unchanged(app: &App) {
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            panic!("input mode changed")
        };
        assert_eq!(stack.levels.len(), 1);
        assert_eq!(stack.current().unwrap().cursor, 8);
    }

    #[test]
    fn missing_source_and_independent_plugin_omission_preserve_input() {
        let mut app = app();
        app.update();
        let cache = app.world().resource::<OriginalSpellCatalog>();
        assert_eq!(cache.generation(), 0);
        assert!(matches!(
            cache.entry(SpellId(1)),
            Err(OriginalSpellCatalogUnavailable::MissingSource)
        ));
        assert_input_unchanged(&app);
        let mut omitted = App::new();
        omitted.insert_resource(InputMode::World).add_plugins(
            OriginalSpellCatalogPlugins
                .build()
                .disable::<OriginalSpellCatalogPlugin>(),
        );
        omitted.update();
        assert!(!omitted.world().contains_resource::<OriginalSpellCatalog>());
        assert!(matches!(
            omitted.world().resource::<InputMode>(),
            InputMode::World
        ));
    }

    #[test]
    fn same_arc_caches_error_and_new_arc_retries_even_at_same_path() {
        let fixture = SyntheticRoot::new();
        let source = fixture.open();
        let mut app = app();
        app.insert_resource(ItemDatRoot(Some(source.clone())));
        app.update();
        assert_eq!(
            app.world().resource::<OriginalSpellCatalog>().generation(),
            1
        );
        assert!(matches!(
            app.world().resource::<OriginalSpellCatalog>().catalog(),
            Err(OriginalSpellCatalogUnavailable::Resource(
                SpellCatalogError::Resource(CommandTextError::Read { .. })
            ))
        ));
        std::fs::create_dir_all(fixture.0.join("ROM/0")).unwrap();
        std::fs::write(
            fixture.0.join("ROM/0/0.DAT"),
            b"synthetic unqualified table",
        )
        .unwrap();
        app.insert_resource(ItemDatRoot(Some(source)));
        app.update();
        assert_eq!(
            app.world().resource::<OriginalSpellCatalog>().generation(),
            1
        );
        assert!(matches!(
            app.world().resource::<OriginalSpellCatalog>().catalog(),
            Err(OriginalSpellCatalogUnavailable::Resource(
                SpellCatalogError::Resource(CommandTextError::Read { .. })
            ))
        ));
        app.insert_resource(ItemDatRoot(Some(fixture.open())));
        app.update();
        assert_eq!(
            app.world().resource::<OriginalSpellCatalog>().generation(),
            2
        );
        assert!(matches!(
            app.world()
                .resource::<OriginalSpellCatalog>()
                .entry(SpellId(1)),
            Err(OriginalSpellCatalogUnavailable::Resource(
                SpellCatalogError::Resource(CommandTextError::WrongResource { .. })
            ))
        ));
        assert_input_unchanged(&app);
    }

    #[test]
    fn source_loss_clears_catalog_and_generation_does_not_follow_session() {
        let fixture = SyntheticRoot::new();
        let mut app = app();
        app.insert_resource(ItemDatRoot(Some(fixture.open())))
            .init_resource::<crate::snapshot::SceneState>();
        app.update();
        {
            let mut scene = app
                .world_mut()
                .resource_mut::<crate::snapshot::SceneState>();
            scene.snapshot.stage = kuluu_snapshot::Stage::Disconnected;
            scene.snapshot.zone_generation += 1;
        }
        app.update();
        assert_eq!(
            app.world().resource::<OriginalSpellCatalog>().generation(),
            1
        );
        app.world_mut().remove_resource::<ItemDatRoot>();
        app.update();
        let cache = app.world().resource::<OriginalSpellCatalog>();
        assert_eq!(cache.generation(), 2);
        assert!(cache.source.is_none() && cache.catalog.is_none());
        assert!(matches!(
            cache.catalog(),
            Err(OriginalSpellCatalogUnavailable::MissingSource)
        ));
        app.insert_resource(ItemDatRoot(None));
        app.update();
        assert_eq!(
            app.world().resource::<OriginalSpellCatalog>().generation(),
            2
        );
        app.insert_resource(ItemDatRoot(Some(fixture.open())));
        app.update();
        assert_eq!(
            app.world().resource::<OriginalSpellCatalog>().generation(),
            3
        );
        assert_input_unchanged(&app);
    }

    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with the qualified October spell assets"]
    fn canonical_spell_catalog_is_ready_before_providers_and_replacement_is_atomic() {
        let source = Arc::new(
            DatRoot::open(std::env::var_os("FFXI_DAT_PATH").expect("set FFXI_DAT_PATH"))
                .unwrap()
                .with_overlays(Vec::new()),
        );
        let mut app = app();
        app.insert_resource(ItemDatRoot(Some(source.clone())));
        app.add_systems(
            Update,
            (|cache: Res<OriginalSpellCatalog>| {
                let entry = cache.entry(SpellId(1)).unwrap();
                assert_eq!(entry.name, "Cure");
                assert_eq!((entry.base_mp_cost, entry.cost_restriction_flags), (8, 1));
            })
            .in_set(MenuNavigationSet::Providers),
        );
        app.update();
        assert!(matches!(
            app.world()
                .resource::<OriginalSpellCatalog>()
                .entry(SpellId(u16::MAX)),
            Err(OriginalSpellCatalogUnavailable::Lookup(
                SpellCatalogLookupError::MissingMetadata(SpellId(u16::MAX))
            ))
        ));
        let mut cache_app = App::new();
        cache_app
            .add_plugins(OriginalSpellCatalogPlugins)
            .insert_resource(ItemDatRoot(Some(source.clone())));
        cache_app.update();
        cache_app.insert_resource(ItemDatRoot(Some(source.clone())));
        cache_app.update();
        assert_eq!(
            cache_app
                .world()
                .resource::<OriginalSpellCatalog>()
                .generation(),
            1
        );
        assert_eq!(
            cache_app
                .world()
                .resource::<OriginalSpellCatalog>()
                .entry(SpellId(1))
                .unwrap()
                .name,
            "Cure"
        );
        let fixture = SyntheticRoot::new();
        cache_app.insert_resource(ItemDatRoot(Some(fixture.open())));
        cache_app.update();
        assert_eq!(
            cache_app
                .world()
                .resource::<OriginalSpellCatalog>()
                .generation(),
            2
        );
        assert!(matches!(
            cache_app
                .world()
                .resource::<OriginalSpellCatalog>()
                .entry(SpellId(1)),
            Err(OriginalSpellCatalogUnavailable::Resource(_))
        ));
        cache_app.insert_resource(ItemDatRoot(Some(source)));
        cache_app.update();
        assert_eq!(
            cache_app
                .world()
                .resource::<OriginalSpellCatalog>()
                .generation(),
            3
        );
        assert_eq!(
            cache_app
                .world()
                .resource::<OriginalSpellCatalog>()
                .entry(SpellId(144))
                .unwrap()
                .name,
            "Fire"
        );
        let entry = cache_app
            .world()
            .resource::<OriginalSpellCatalog>()
            .entry(SpellId(144))
            .unwrap();
        assert_eq!((entry.base_mp_cost, entry.cost_restriction_flags), (7, 0));
        cache_app.world_mut().remove_resource::<ItemDatRoot>();
        cache_app.update();
        assert!(matches!(
            cache_app
                .world()
                .resource::<OriginalSpellCatalog>()
                .catalog(),
            Err(OriginalSpellCatalogUnavailable::MissingSource)
        ));
        assert_input_unchanged(&app);
    }
}
