//! Spell catalog tests that assert the menu input mode is untouched.

use bevy::prelude::*;
use ffxi_dat::command_text::CommandTextError;
use ffxi_dat::spell_catalog::SPELL_HELP_FILE_ID;
use ffxi_dat::spell_catalog::{SpellCatalogError, SpellCatalogLookupError, SpellId};
use ffxi_dat::DatRoot;
use kuluu_render_core::dat_root::ItemDatRoot;
use kuluu_render_core::schedule_sets::MenuNavigationSet;
use kuluu_render_core::spell_catalog::{
    OriginalSpellCatalog, OriginalSpellCatalogPlugin, OriginalSpellCatalogPlugins,
    OriginalSpellCatalogUnavailable,
};
use kuluu_render_ui::input_mode::{InputMode, MenuStack};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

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
            SpellCatalogError::Metadata(_)
        ))
    ));
    assert_input_unchanged(&app);
}

#[test]
fn source_loss_clears_catalog_and_generation_does_not_follow_session() {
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
        app.world().resource::<OriginalSpellCatalog>().generation(),
        1
    );
    app.world_mut().remove_resource::<ItemDatRoot>();
    app.update();
    let cache = app.world().resource::<OriginalSpellCatalog>();
    assert_eq!(cache.generation(), 2);
    assert!(cache.source().is_none());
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
#[ignore = "requires explicit FFXI_DAT_PATH with retail spell assets (October 2026 or later)"]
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
