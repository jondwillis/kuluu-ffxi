//! Passive original command text scoped to the selected DAT source.

use std::sync::Arc;

use bevy::app::PluginGroupBuilder;
use bevy::prelude::*;
use ffxi_dat::command_text::{
    CommandOrdinal, CommandTextEntry, CommandTextError, OriginalCommandTextTable,
};
use ffxi_dat::menu_text::{MOUNT_HELP_FILE_ID, MOUNT_NAME_FILE_ID};
use ffxi_dat::monipulator::{MonipulatorSpecies, MonipulatorTable};
use ffxi_dat::{DatRoot, MenuTextTable};

use crate::hud::item_dat_root::ItemDatRoot;
use crate::hud::menu_navigation::MenuNavigationSet;

#[derive(Debug)]
pub enum OriginalCommandTextUnavailable<'a> {
    MissingSource,
    Resource(&'a CommandTextError),
    MissingEntry(CommandOrdinal),
}

#[derive(Resource, Default)]
pub struct OriginalCommandText {
    source: Option<Arc<DatRoot>>,
    generation: u64,
    pair: Option<Result<OriginalCommandTextTable, CommandTextError>>,
    mounts: MountText,
    monsters: MonipulatorTable,
    monster_words: Vec<String>,
}

/// The mount names and help lines of the same source, indexed by mount number.
/// Empty tables are an unsupported build or an unreadable resource.
#[derive(Default)]
struct MountText {
    names: MenuTextTable,
    help: MenuTextTable,
}

impl OriginalCommandText {
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// The name and help line of one mount, or None while either is unavailable.
    pub fn mount_text(&self, mount_id: u8) -> Option<(&str, &str)> {
        let name = self.mounts.names.get(u16::from(mount_id))?;
        let help = self.mounts.help.get(u16::from(mount_id))?;
        (!name.is_empty()).then_some((name, help))
    }

    /// The icon frame of one mount's list row, from the integer field of its
    /// name entry. None while the table or the field is missing.
    pub fn mount_icon(&self, mount_id: u8) -> Option<u16> {
        let icon = self.mounts.names.number(u16::from(mount_id))?;
        u16::try_from(icon).ok()
    }

    /// The monipulator record of one species, or None while the table is
    /// missing or holds no such species.
    pub fn monster_species(&self, species: u16) -> Option<MonipulatorSpecies> {
        self.monsters.species(species)
    }

    /// The Naming words by index; empty without an install.
    pub fn monster_name_words(&self) -> &[String] {
        &self.monster_words
    }

    pub fn table(&self) -> Result<&OriginalCommandTextTable, OriginalCommandTextUnavailable<'_>> {
        match self.pair.as_ref() {
            None => Err(OriginalCommandTextUnavailable::MissingSource),
            Some(Ok(table)) => Ok(table),
            Some(Err(error)) => Err(OriginalCommandTextUnavailable::Resource(error)),
        }
    }

    pub fn entry(
        &self,
        ordinal: CommandOrdinal,
    ) -> Result<CommandTextEntry<'_>, OriginalCommandTextUnavailable<'_>> {
        self.table()?
            .entry(ordinal)
            .ok_or(OriginalCommandTextUnavailable::MissingEntry(ordinal))
    }
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct OriginalCommandTextSet;

pub struct OriginalCommandTextPlugins;

impl PluginGroup for OriginalCommandTextPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>().add(OriginalCommandTextPlugin)
    }
}

/// Replace ItemDatRoot's Arc when install resources or overlays change, including changes at the same path.
/// The same Arc retains cached success or failure across session and zone changes.
pub struct OriginalCommandTextPlugin;

impl Plugin for OriginalCommandTextPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<OriginalCommandText>()
            .configure_sets(
                Update,
                OriginalCommandTextSet.before(MenuNavigationSet::Providers),
            )
            .add_systems(Update, refresh_command_text.in_set(OriginalCommandTextSet));
    }
}

fn refresh_command_text(root: Option<Res<ItemDatRoot>>, mut cache: ResMut<OriginalCommandText>) {
    let source = root.as_ref().and_then(|root| root.0.as_ref());
    let unchanged = match (cache.source.as_ref(), source) {
        (None, None) => true,
        (Some(previous), Some(current)) => Arc::ptr_eq(previous, current),
        _ => false,
    };
    if unchanged {
        return;
    }
    let pair = source.map(|root| OriginalCommandTextTable::open(root));
    let mounts = source.map_or_else(MountText::default, |root| MountText {
        names: MenuTextTable::open_from_root(root, MOUNT_NAME_FILE_ID),
        help: MenuTextTable::open_from_root(root, MOUNT_HELP_FILE_ID),
    });
    let generation = cache
        .generation
        .checked_add(1)
        .expect("original command text source generation exhausted");
    *cache = OriginalCommandText {
        source: source.cloned(),
        generation,
        pair,
        mounts,
        monsters: source
            .and_then(|root| MonipulatorTable::open(root))
            .unwrap_or_default(),
        monster_words: source
            .and_then(|root| ffxi_dat::monipulator::open_name_words(root))
            .unwrap_or_default(),
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffxi_dat::command_text::COMMAND_HELP_FILE_ID;
    use kuluu_render_ui::input_mode::{InputMode, MenuStack};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct SyntheticRoot(PathBuf);

    impl SyntheticRoot {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "kuluu-command-text-{}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos(),
                NEXT.fetch_add(1, Ordering::Relaxed),
            ));
            std::fs::create_dir(&path).unwrap();
            let count = COMMAND_HELP_FILE_ID as usize + 1;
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
            .add_plugins(OriginalCommandTextPlugins);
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
        let cache = app.world().resource::<OriginalCommandText>();
        assert_eq!(cache.generation(), 0);
        assert!(matches!(
            cache.entry(CommandOrdinal(32)),
            Err(OriginalCommandTextUnavailable::MissingSource)
        ));
        assert_input_unchanged(&app);
        let mut omitted = App::new();
        omitted.insert_resource(InputMode::World).add_plugins(
            OriginalCommandTextPlugins
                .build()
                .disable::<OriginalCommandTextPlugin>(),
        );
        omitted.update();
        assert!(!omitted.world().contains_resource::<OriginalCommandText>());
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
            app.world().resource::<OriginalCommandText>().generation(),
            1
        );
        assert!(matches!(
            app.world().resource::<OriginalCommandText>().table(),
            Err(OriginalCommandTextUnavailable::Resource(
                CommandTextError::Read { .. }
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
            app.world().resource::<OriginalCommandText>().generation(),
            1
        );
        assert!(matches!(
            app.world().resource::<OriginalCommandText>().table(),
            Err(OriginalCommandTextUnavailable::Resource(
                CommandTextError::Read { .. }
            ))
        ));
        app.insert_resource(ItemDatRoot(Some(fixture.open())));
        app.update();
        assert_eq!(
            app.world().resource::<OriginalCommandText>().generation(),
            2
        );
        assert!(matches!(
            app.world()
                .resource::<OriginalCommandText>()
                .entry(CommandOrdinal(32)),
            Err(OriginalCommandTextUnavailable::Resource(
                CommandTextError::Shape { .. }
            ))
        ));
        assert_input_unchanged(&app);
    }

    #[test]
    fn source_loss_clears_pair_and_generation_does_not_follow_session() {
        let fixture = SyntheticRoot::new();
        let mut app = app();
        app.insert_resource(ItemDatRoot(Some(fixture.open())))
            .init_resource::<kuluu_render_core::snapshot::SceneState>();
        app.update();
        {
            let mut scene = app
                .world_mut()
                .resource_mut::<kuluu_render_core::snapshot::SceneState>();
            scene.snapshot.stage = kuluu_snapshot::Stage::Disconnected;
            scene.snapshot.zone_generation += 1;
        }
        app.update();
        assert_eq!(
            app.world().resource::<OriginalCommandText>().generation(),
            1
        );
        app.world_mut().remove_resource::<ItemDatRoot>();
        app.update();
        let cache = app.world().resource::<OriginalCommandText>();
        assert_eq!(cache.generation(), 2);
        assert!(cache.source.is_none() && cache.pair.is_none());
        assert!(matches!(
            cache.table(),
            Err(OriginalCommandTextUnavailable::MissingSource)
        ));
        app.insert_resource(ItemDatRoot(None));
        app.update();
        assert_eq!(
            app.world().resource::<OriginalCommandText>().generation(),
            2
        );
        app.insert_resource(ItemDatRoot(Some(fixture.open())));
        app.update();
        assert_eq!(
            app.world().resource::<OriginalCommandText>().generation(),
            3
        );
        assert_input_unchanged(&app);
    }

    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with the qualified A2 assets"]
    fn canonical_pair_is_ready_before_providers_and_replacement_is_atomic() {
        let source = Arc::new(
            DatRoot::open(std::env::var_os("FFXI_DAT_PATH").expect("set FFXI_DAT_PATH"))
                .unwrap()
                .with_overlays(Vec::new()),
        );
        let mut app = app();
        app.insert_resource(ItemDatRoot(Some(source.clone())));
        app.add_systems(
            Update,
            (|cache: Res<OriginalCommandText>| {
                assert_eq!(
                    cache.entry(CommandOrdinal(1559)).unwrap().name,
                    "Martial Arts"
                );
            })
            .in_set(MenuNavigationSet::Providers),
        );
        app.update();
        assert!(matches!(
            app.world()
                .resource::<OriginalCommandText>()
                .entry(CommandOrdinal(u16::MAX)),
            Err(OriginalCommandTextUnavailable::MissingEntry(
                CommandOrdinal(u16::MAX)
            ))
        ));
        let mut cache_app = App::new();
        cache_app
            .add_plugins(OriginalCommandTextPlugins)
            .insert_resource(ItemDatRoot(Some(source.clone())));
        cache_app.update();
        cache_app.insert_resource(ItemDatRoot(Some(source.clone())));
        cache_app.update();
        assert_eq!(
            cache_app
                .world()
                .resource::<OriginalCommandText>()
                .generation(),
            1
        );
        assert_eq!(
            cache_app
                .world()
                .resource::<OriginalCommandText>()
                .entry(CommandOrdinal(32))
                .unwrap()
                .name,
            "Fast Blade"
        );
        let fixture = SyntheticRoot::new();
        cache_app.insert_resource(ItemDatRoot(Some(fixture.open())));
        cache_app.update();
        assert_eq!(
            cache_app
                .world()
                .resource::<OriginalCommandText>()
                .generation(),
            2
        );
        assert!(matches!(
            cache_app
                .world()
                .resource::<OriginalCommandText>()
                .entry(CommandOrdinal(1559)),
            Err(OriginalCommandTextUnavailable::Resource(_))
        ));
        cache_app.insert_resource(ItemDatRoot(Some(source)));
        cache_app.update();
        assert_eq!(
            cache_app
                .world()
                .resource::<OriginalCommandText>()
                .generation(),
            3
        );
        assert_eq!(
            cache_app
                .world()
                .resource::<OriginalCommandText>()
                .entry(CommandOrdinal(528))
                .unwrap()
                .name,
            "Mighty Strikes"
        );
        cache_app.world_mut().remove_resource::<ItemDatRoot>();
        cache_app.update();
        assert!(matches!(
            cache_app.world().resource::<OriginalCommandText>().table(),
            Err(OriginalCommandTextUnavailable::MissingSource)
        ));
        assert_input_unchanged(&app);
    }
}
