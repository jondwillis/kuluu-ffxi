//! Shared passive catalogue hints and headers, scoped to the selected DAT source.

use crate::hud::item_dat_root::ItemDatRoot;
use crate::hud::menu_navigation::MenuNavigationSet;
use bevy::app::PluginGroupBuilder;
use bevy::prelude::*;
pub use ffxi_dat::catalogue_text::{
    CatalogueCategoryHelp, CatalogueHeaderLiteral, WorldCommandsHelp,
};
use ffxi_dat::catalogue_text::{CatalogueTextLookupError, OriginalCatalogueTextResources};
use ffxi_dat::DatRoot;
use std::sync::Arc;

#[derive(Debug)]
pub enum OriginalCatalogueTextUnavailable<'a> {
    MissingSource,
    Lookup(CatalogueTextLookupError<'a>),
}
#[derive(Resource, Default)]
pub struct OriginalCatalogueText {
    source: Option<Arc<DatRoot>>,
    generation: u64,
    resources: Option<OriginalCatalogueTextResources>,
}
impl OriginalCatalogueText {
    pub fn generation(&self) -> u64 {
        self.generation
    }
    pub fn help(
        &self,
        category: CatalogueCategoryHelp,
    ) -> Result<&str, OriginalCatalogueTextUnavailable<'_>> {
        self.resources
            .as_ref()
            .ok_or(OriginalCatalogueTextUnavailable::MissingSource)?
            .help(category)
            .map_err(OriginalCatalogueTextUnavailable::Lookup)
    }
    pub fn world_commands_help(
        &self,
        row: WorldCommandsHelp,
    ) -> Result<&str, OriginalCatalogueTextUnavailable<'_>> {
        self.resources
            .as_ref()
            .ok_or(OriginalCatalogueTextUnavailable::MissingSource)?
            .world_commands_help(row)
            .map_err(OriginalCatalogueTextUnavailable::Lookup)
    }
    pub fn header(
        &self,
        header: CatalogueHeaderLiteral,
    ) -> Result<&str, OriginalCatalogueTextUnavailable<'_>> {
        self.resources
            .as_ref()
            .ok_or(OriginalCatalogueTextUnavailable::MissingSource)?
            .header(header)
            .map_err(OriginalCatalogueTextUnavailable::Lookup)
    }
}
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct OriginalCatalogueTextSet;
pub struct OriginalCatalogueTextPlugins;
impl PluginGroup for OriginalCatalogueTextPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>().add(OriginalCatalogueTextPlugin)
    }
}

/// Replace ItemDatRoot's Arc after resource or overlay changes, including changes at the same path.
/// The same Arc retains both table results across session and zone changes.
pub struct OriginalCatalogueTextPlugin;
impl Plugin for OriginalCatalogueTextPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<OriginalCatalogueText>()
            .configure_sets(
                Update,
                OriginalCatalogueTextSet.before(MenuNavigationSet::Providers),
            )
            .add_systems(Update, refresh.in_set(OriginalCatalogueTextSet));
    }
}
fn refresh(root: Option<Res<ItemDatRoot>>, mut cache: ResMut<OriginalCatalogueText>) {
    let source = root.as_ref().and_then(|root| root.0.as_ref());
    let same = match (cache.source.as_ref(), source) {
        (None, None) => true,
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        _ => false,
    };
    if same {
        return;
    }
    let resources = source.map(|root| OriginalCatalogueTextResources::open(root));
    let generation = cache
        .generation
        .checked_add(1)
        .expect("catalogue text generation exhausted");
    *cache = OriginalCatalogueText {
        source: source.cloned(),
        generation,
        resources,
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffxi_dat::catalogue_text::CatalogueTextError;
    use kuluu_render_ui::input_mode::{InputMode, MenuStack};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct SyntheticRoot(PathBuf);
    impl SyntheticRoot {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "kuluu-catalogue-text-{}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir(&path).unwrap();
            let count = ffxi_dat::catalogue_text::CATALOGUE_HEADERS_FILE_ID as usize + 1;
            std::fs::write(path.join("VTABLE.DAT"), vec![1; count]).unwrap();
            std::fs::write(path.join("FTABLE.DAT"), vec![0; count * 2]).unwrap();
            Self(path)
        }
        fn open(&self) -> Arc<DatRoot> {
            Arc::new(DatRoot::open(&self.0).unwrap().with_overlays(Vec::new()))
        }
        fn write(&self, bytes: &[u8]) {
            std::fs::create_dir_all(self.0.join("ROM/0")).unwrap();
            std::fs::write(self.0.join("ROM/0/0.DAT"), bytes).unwrap();
        }
    }
    impl Drop for SyntheticRoot {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn cache_app() -> App {
        let mut app = App::new();
        let mut stack = MenuStack::root();
        stack.current_mut().unwrap().cursor = 8;
        app.insert_resource(InputMode::Menu(stack))
            .add_plugins(OriginalCatalogueTextPlugins);
        app
    }
    fn input_unchanged(app: &App) {
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            panic!("catalogue text changed input mode");
        };
        assert_eq!(stack.levels.len(), 1);
        assert_eq!(stack.current().unwrap().cursor, 8);
    }
    #[test]
    fn missing_source_and_provider_omission_preserve_unrelated_command_text_and_input() {
        let mut app = cache_app();
        app.add_plugins(crate::command_text::OriginalCommandTextPlugins);
        app.update();
        let cache = app.world().resource::<OriginalCatalogueText>();
        assert_eq!(cache.generation(), 0);
        assert!(matches!(
            cache.help(CatalogueCategoryHelp::WhiteMagic),
            Err(OriginalCatalogueTextUnavailable::MissingSource)
        ));
        assert!(matches!(
            cache.header(CatalogueHeaderLiteral::MagicList),
            Err(OriginalCatalogueTextUnavailable::MissingSource)
        ));
        input_unchanged(&app);
        let mut omitted = App::new();
        omitted.insert_resource(InputMode::World).add_plugins((
            OriginalCatalogueTextPlugins
                .build()
                .disable::<OriginalCatalogueTextPlugin>(),
            crate::command_text::OriginalCommandTextPlugins,
        ));
        omitted.update();
        assert!(!omitted.world().contains_resource::<OriginalCatalogueText>());
        assert!(omitted
            .world()
            .contains_resource::<crate::command_text::OriginalCommandText>());
        assert!(matches!(
            omitted.world().resource::<InputMode>(),
            InputMode::World
        ));
    }
    #[test]
    fn same_arc_retains_both_errors_and_new_arc_retries_at_the_same_path() {
        let fixture = SyntheticRoot::new();
        let source = fixture.open();
        let mut app = cache_app();
        app.insert_resource(ItemDatRoot(Some(source.clone())));
        app.update();
        let assert_read = |cache: &OriginalCatalogueText| {
            assert!(matches!(
                cache.help(CatalogueCategoryHelp::BlueMagic),
                Err(OriginalCatalogueTextUnavailable::Lookup(
                    CatalogueTextLookupError::Resource(CatalogueTextError::Read { .. })
                ))
            ));
            assert!(matches!(
                cache.header(CatalogueHeaderLiteral::MagicList),
                Err(OriginalCatalogueTextUnavailable::Lookup(
                    CatalogueTextLookupError::Resource(CatalogueTextError::Read { .. })
                ))
            ));
        };
        assert_read(app.world().resource::<OriginalCatalogueText>());
        assert_eq!(
            app.world().resource::<OriginalCatalogueText>().generation(),
            1
        );
        fixture.write(b"unqualified first source");
        app.insert_resource(ItemDatRoot(Some(source)));
        app.update();
        assert_read(app.world().resource::<OriginalCatalogueText>());
        assert_eq!(
            app.world().resource::<OriginalCatalogueText>().generation(),
            1
        );
        app.insert_resource(ItemDatRoot(Some(fixture.open())));
        app.update();
        let cache = app.world().resource::<OriginalCatalogueText>();
        assert_eq!(cache.generation(), 2);
        assert!(matches!(
            cache.help(CatalogueCategoryHelp::WhiteMagic),
            Err(OriginalCatalogueTextUnavailable::Lookup(
                CatalogueTextLookupError::Resource(CatalogueTextError::Parse {
                    file_id: 55651,
                    ..
                })
            ))
        ));
        assert!(matches!(
            cache.header(CatalogueHeaderLiteral::Abilities),
            Err(OriginalCatalogueTextUnavailable::Lookup(
                CatalogueTextLookupError::Resource(CatalogueTextError::Parse {
                    file_id: 55652,
                    ..
                })
            ))
        ));
        let before = format!("{:?}", cache.header(CatalogueHeaderLiteral::MagicList));
        // Removing the file changes the error a fresh read would produce.
        std::fs::remove_file(fixture.0.join("ROM/0/0.DAT")).unwrap();
        app.update();
        assert_eq!(
            format!(
                "{:?}",
                app.world()
                    .resource::<OriginalCatalogueText>()
                    .header(CatalogueHeaderLiteral::MagicList)
            ),
            before
        );
        app.insert_resource(ItemDatRoot(Some(fixture.open())));
        app.update();
        assert_eq!(
            app.world().resource::<OriginalCatalogueText>().generation(),
            3
        );
        assert_ne!(
            format!(
                "{:?}",
                app.world()
                    .resource::<OriginalCatalogueText>()
                    .header(CatalogueHeaderLiteral::MagicList)
            ),
            before
        );
        input_unchanged(&app);
    }
    #[test]
    fn loss_retires_both_tables_and_session_changes_do_not_replace_the_arc() {
        let fixture = SyntheticRoot::new();
        let mut app = cache_app();
        app.init_resource::<kuluu_render_core::snapshot::SceneState>()
            .insert_resource(ItemDatRoot(Some(fixture.open())));
        app.update();
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot
            .zone_generation += 1;
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot
            .stage = kuluu_snapshot::Stage::Disconnected;
        app.update();
        assert_eq!(
            app.world().resource::<OriginalCatalogueText>().generation(),
            1
        );
        app.world_mut().resource_mut::<ItemDatRoot>().0 = None;
        app.update();
        let cache = app.world().resource::<OriginalCatalogueText>();
        assert_eq!(cache.generation(), 2);
        assert!(cache.resources.is_none());
        assert!(matches!(
            cache.help(CatalogueCategoryHelp::Trust),
            Err(OriginalCatalogueTextUnavailable::MissingSource)
        ));
        assert!(matches!(
            cache.header(CatalogueHeaderLiteral::Abilities),
            Err(OriginalCatalogueTextUnavailable::MissingSource)
        ));
        app.world_mut().remove_resource::<ItemDatRoot>();
        app.update();
        assert_eq!(
            app.world().resource::<OriginalCatalogueText>().generation(),
            2
        );
        app.insert_resource(ItemDatRoot(Some(fixture.open())));
        app.update();
        assert_eq!(
            app.world().resource::<OriginalCatalogueText>().generation(),
            3
        );
        input_unchanged(&app);
    }
    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with the qualified catalogue and command text assets"]
    fn canonical_text_is_ready_before_providers_and_independent_from_the_command_pair() {
        #[derive(Resource, Default)]
        struct Seen(bool);
        let root = Arc::new(
            DatRoot::open(std::env::var_os("FFXI_DAT_PATH").expect("set FFXI_DAT_PATH"))
                .unwrap()
                .with_overlays(Vec::new()),
        );
        let mut app = cache_app();
        app.insert_resource(ItemDatRoot(Some(root)))
            .add_plugins(crate::command_text::OriginalCommandTextPlugins)
            .init_resource::<Seen>();
        app.add_systems(
            Update,
            (|cache: Res<OriginalCatalogueText>, mut seen: ResMut<Seen>| {
                seen.0 = matches!(
                    cache.help(CatalogueCategoryHelp::WhiteMagic),
                    Ok("View list of white magic.")
                ) && matches!(
                    cache.header(CatalogueHeaderLiteral::MagicList),
                    Ok("Magic List")
                );
            })
            .in_set(MenuNavigationSet::Providers),
        );
        app.update();
        assert!(app.world().resource::<Seen>().0);
        app.update();
        assert_eq!(
            app.world().resource::<OriginalCatalogueText>().generation(),
            1
        );
        let replacement = Arc::new(
            DatRoot::open(std::env::var_os("FFXI_DAT_PATH").unwrap())
                .unwrap()
                .with_overlays(Vec::new()),
        );
        app.world_mut().resource_mut::<ItemDatRoot>().0 = Some(replacement);
        app.update();
        assert_eq!(
            app.world().resource::<OriginalCatalogueText>().generation(),
            2
        );
        assert!(app.world().resource::<Seen>().0);
        assert_eq!(
            app.world()
                .resource::<crate::command_text::OriginalCommandText>()
                .entry(ffxi_dat::command_text::CommandOrdinal(32))
                .unwrap()
                .name,
            "Fast Blade"
        );
        app.world_mut()
            .resource_mut::<OriginalCatalogueText>()
            .resources = Some(OriginalCatalogueTextResources::from_bytes(
            b"bad catalogue help",
            b"bad catalogue header",
        ));
        // The unchanged source Arc retains this fixture's rejected catalogue results.
        app.update();
        assert!(!app.world().resource::<Seen>().0);
        assert_eq!(
            app.world().resource::<OriginalCatalogueText>().generation(),
            2
        );
        assert!(app
            .world()
            .resource::<OriginalCatalogueText>()
            .help(CatalogueCategoryHelp::WhiteMagic)
            .is_err());
        assert_eq!(
            app.world()
                .resource::<crate::command_text::OriginalCommandText>()
                .entry(ffxi_dat::command_text::CommandOrdinal(32))
                .unwrap()
                .name,
            "Fast Blade"
        );
        input_unchanged(&app);
    }
}
