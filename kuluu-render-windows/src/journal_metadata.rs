//! Immutable mission and quest metadata scoped to the host's selected resource source.

use std::collections::BTreeMap;
use std::sync::Arc;

use bevy::app::PluginGroupBuilder;
use bevy::prelude::*;
use ffxi_dat::journal_metadata::{
    JournalMetadataError, MissionMetadataTable, MISSION_METADATA_ASSETS, QUEST_METADATA_ASSETS,
};
use ffxi_dat::DatRoot;

use crate::hud::item_dat_root::ItemDatRoot;
use crate::hud::menu_navigation::MenuNavigationSet;

#[derive(Debug)]
pub enum JournalMetadataUnavailable<'a> {
    MissingSource,
    UnsupportedTable(u32),
    Resource(&'a JournalMetadataError),
}

#[derive(Resource, Default)]
pub struct JournalMetadataCache {
    source: Option<Arc<DatRoot>>,
    generation: u64,
    tables: BTreeMap<u32, Result<MissionMetadataTable, JournalMetadataError>>,
}

impl JournalMetadataCache {
    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn has_source(&self) -> bool {
        self.source.is_some()
    }

    pub fn table(
        &self,
        file_id: u32,
    ) -> Result<&MissionMetadataTable, JournalMetadataUnavailable<'_>> {
        if self.source.is_none() {
            return Err(JournalMetadataUnavailable::MissingSource);
        }
        match self.tables.get(&file_id) {
            None => Err(JournalMetadataUnavailable::UnsupportedTable(file_id)),
            Some(Ok(table)) => Ok(table),
            Some(Err(error)) => Err(JournalMetadataUnavailable::Resource(error)),
        }
    }
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct JournalMetadataSet;

pub struct JournalMetadataPlugins;

impl PluginGroup for JournalMetadataPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>().add(JournalMetadataPlugin)
    }
}

/// Replace the ItemDatRoot Arc when its install, build, or resource overlays change, including replacements at the same path.
/// The same Arc retains cached successes and errors across session and zone changes.
pub struct JournalMetadataPlugin;

impl Plugin for JournalMetadataPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<JournalMetadataCache>()
            .configure_sets(
                Update,
                JournalMetadataSet.before(MenuNavigationSet::Providers),
            )
            .add_systems(Update, refresh_journal_metadata.in_set(JournalMetadataSet));
    }
}

fn refresh_journal_metadata(
    root: Option<Res<ItemDatRoot>>,
    mut cache: ResMut<JournalMetadataCache>,
) {
    let source = root.as_ref().and_then(|root| root.0.as_ref());
    let unchanged = match (cache.source.as_ref(), source) {
        (None, None) => true,
        (Some(previous), Some(current)) => Arc::ptr_eq(previous, current),
        _ => false,
    };
    if unchanged {
        return;
    }
    let tables = source
        .map(|root| {
            MISSION_METADATA_ASSETS
                .iter()
                .chain(&QUEST_METADATA_ASSETS)
                .map(|asset| {
                    (
                        asset.file_id,
                        MissionMetadataTable::open(root, asset.file_id),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    let generation = cache
        .generation
        .checked_add(1)
        .expect("journal metadata source generation exhausted");
    cache.source = source.cloned();
    cache.tables = tables;
    cache.generation = generation;
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render_ui::input_mode::{InputMode, MenuStack};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct SyntheticRoot(PathBuf);

    impl SyntheticRoot {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "kuluu-journal-metadata-{}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos(),
                NEXT.fetch_add(1, Ordering::Relaxed),
            ));
            std::fs::create_dir(&path).unwrap();
            let count = MISSION_METADATA_ASSETS
                .iter()
                .map(|asset| asset.file_id)
                .max()
                .unwrap() as usize
                + 1;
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
            .add_plugins(JournalMetadataPlugins);
        app
    }

    fn assert_input_unchanged(app: &App) {
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            panic!("menu input changed")
        };
        assert_eq!(stack.levels.len(), 1);
        assert_eq!(stack.current().unwrap().cursor, 8);
    }

    #[test]
    fn missing_source_and_plugin_omission_preserve_unrelated_input() {
        let mut app = app();
        app.update();
        let cache = app.world().resource::<JournalMetadataCache>();
        assert_eq!(cache.generation(), 0);
        assert!(!cache.has_source());
        assert!(matches!(
            cache.table(55719),
            Err(JournalMetadataUnavailable::MissingSource)
        ));
        assert_input_unchanged(&app);
        let mut omitted = App::new();
        omitted.insert_resource(InputMode::World).add_plugins(
            JournalMetadataPlugins
                .build()
                .disable::<JournalMetadataPlugin>(),
        );
        omitted.update();
        assert!(omitted
            .world()
            .get_resource::<JournalMetadataCache>()
            .is_none());
        assert!(matches!(
            omitted.world().resource::<InputMode>(),
            InputMode::World
        ));
    }

    #[test]
    fn only_arc_replacement_reloads_errors_even_at_the_same_path() {
        let fixture = SyntheticRoot::new();
        let source = fixture.open();
        let mut app = app();
        app.insert_resource(ItemDatRoot(Some(source.clone())));
        app.update();
        let first = app.world().resource::<JournalMetadataCache>().generation();
        assert!(matches!(
            app.world().resource::<JournalMetadataCache>().table(55719),
            Err(JournalMetadataUnavailable::Resource(
                JournalMetadataError::Read { .. }
            ))
        ));
        std::fs::create_dir_all(fixture.0.join("ROM/0")).unwrap();
        std::fs::write(fixture.0.join("ROM/0/0.DAT"), b"synthetic resource").unwrap();
        app.insert_resource(ItemDatRoot(Some(source)));
        app.update();
        assert_eq!(
            app.world().resource::<JournalMetadataCache>().generation(),
            first
        );
        assert!(matches!(
            app.world().resource::<JournalMetadataCache>().table(55719),
            Err(JournalMetadataUnavailable::Resource(
                JournalMetadataError::Read { .. }
            ))
        ));
        app.insert_resource(ItemDatRoot(Some(fixture.open())));
        app.update();
        let cache = app.world().resource::<JournalMetadataCache>();
        assert_eq!(cache.generation(), first + 1);
        assert_eq!(
            cache.tables.len(),
            MISSION_METADATA_ASSETS.len() + QUEST_METADATA_ASSETS.len()
        );
        for asset in MISSION_METADATA_ASSETS {
            assert!(matches!(
                cache.table(asset.file_id),
                Err(JournalMetadataUnavailable::Resource(
                    JournalMetadataError::InvalidTable
                ))
            ));
        }
        assert!(matches!(
            cache.table(55672),
            Err(JournalMetadataUnavailable::UnsupportedTable(55672))
        ));
        assert_input_unchanged(&app);
    }

    #[test]
    fn source_loss_invalidates_tables_while_session_changes_do_not() {
        let fixture = SyntheticRoot::new();
        let mut app = app();
        app.insert_resource(ItemDatRoot(Some(fixture.open())))
            .init_resource::<kuluu_render_core::snapshot::SceneState>();
        app.update();
        let first = app.world().resource::<JournalMetadataCache>().generation();
        {
            let mut scene = app
                .world_mut()
                .resource_mut::<kuluu_render_core::snapshot::SceneState>();
            scene.snapshot.zone_generation += 1;
            scene.snapshot.self_char_id = Some(9);
            scene.snapshot.stage = kuluu_snapshot::Stage::Disconnected;
        }
        app.update();
        assert_eq!(
            app.world().resource::<JournalMetadataCache>().generation(),
            first
        );
        app.world_mut().remove_resource::<ItemDatRoot>();
        app.update();
        let cache = app.world().resource::<JournalMetadataCache>();
        assert_eq!(cache.generation(), first + 1);
        assert!(!cache.has_source());
        assert!(cache.tables.is_empty());
        assert!(matches!(
            cache.table(55719),
            Err(JournalMetadataUnavailable::MissingSource)
        ));
        app.insert_resource(ItemDatRoot(None));
        app.update();
        assert_eq!(
            app.world().resource::<JournalMetadataCache>().generation(),
            first + 1
        );
        app.insert_resource(ItemDatRoot(Some(fixture.open())));
        app.update();
        assert_eq!(
            app.world().resource::<JournalMetadataCache>().generation(),
            first + 2
        );
        assert_input_unchanged(&app);
    }

    #[test]
    fn explicit_canonical_source_loads_all_fifteen_tables_before_providers() {
        let Some(path) = std::env::var_os(ffxi_dat::archive::DAT_PATH_ENV) else {
            eprintln!("SKIP canonical journal cache: set FFXI_DAT_PATH to the observed resources");
            return;
        };
        let source =
            Arc::new(DatRoot::open(PathBuf::from(path)).expect("explicit canonical source opens"));
        let mut app = app();
        app.insert_resource(ItemDatRoot(Some(source)))
            .init_resource::<ProviderSawMetadata>()
            .add_systems(
                Update,
                observe_metadata.in_set(MenuNavigationSet::Providers),
            );
        app.update();
        let cache = app.world().resource::<JournalMetadataCache>();
        for asset in MISSION_METADATA_ASSETS {
            let table = cache
                .table(asset.file_id)
                .expect("each observed resource validates and parses");
            assert!(!table.rows().is_empty());
        }
        let adoulin = cache.table(55738).unwrap();
        assert_eq!(adoulin.rows()[0].progress_id, adoulin.rows()[1].progress_id);
        assert_eq!(adoulin.rows()[1].title, "__Rumors from the West");
        assert_eq!(app.world().resource::<ProviderSawMetadata>().0, 15);
        assert_input_unchanged(&app);
    }

    #[derive(Resource, Default)]
    struct ProviderSawMetadata(usize);

    fn observe_metadata(cache: Res<JournalMetadataCache>, mut seen: ResMut<ProviderSawMetadata>) {
        seen.0 = MISSION_METADATA_ASSETS
            .iter()
            .filter(|asset| cache.table(asset.file_id).is_ok())
            .count();
    }
}
