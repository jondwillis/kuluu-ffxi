//! Key Items examine ownership (kuluu-next-zdd.3): the retail key-item text
//! table behind [`KeyItemDescriptions`], and mark-seen tracking. A row becomes
//! seen only when its detail pane opens (Examine -> Yes); hovering and No leave
//! it unseen, as in the reference (artifacts/zdd-menus-20261029 frames 44-47).
//! Leaving the detail pane flushes one [`AgentCommand::MarkKeyItemsSeen`] per
//! 512-id table (c2s 0x064).

use bevy::prelude::*;
use kuluu_render::hud::key_item_detail::KeyItemDescriptions;
use kuluu_render::input_mode::{InputMode, MenuKind};
use kuluu_render::snapshot::SceneState;

use super::input::CommandTx;
use super::{AppPhase, DatRootRes};
use kuluu_session::state::{AgentCommand, KEY_ITEMS_PER_TABLE};

/// Owns the key-item text table, viewed-row tracking, mark-seen submission and
/// retry, and logout cleanup. Omitting it leaves the Key Items list, confirm
/// and detail pane usable (names from the LSB table, empty bodies) without
/// sending 0x064.
pub struct KeyItemsUiPlugin;

impl Plugin for KeyItemsUiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<KeyItemsViewed>()
            .init_resource::<KeyItemDescriptions>()
            .add_systems(
                Update,
                load_key_item_descriptions.run_if(resource_exists_and_changed::<DatRootRes>),
            )
            .add_systems(
                Update,
                key_items_mark_seen_system
                    .after(super::text_input::text_input_system)
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(
                Update,
                close_key_item_panes_on_zone_change
                    .after(key_items_mark_seen_system)
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(
                OnExit(AppPhase::InGame),
                (drain_key_items_viewed, close_key_item_navigation),
            );
    }
}

fn is_key_item_pane(kind: MenuKind) -> bool {
    matches!(
        kind,
        MenuKind::KeyItemExamine { .. } | MenuKind::KeyItemDetail { .. }
    )
}

/// Ends key-item navigation with its character session, including category and list parents.
pub fn close_key_item_navigation(mut mode: ResMut<InputMode>) {
    let InputMode::Menu(stack) = &*mode else {
        return;
    };
    if stack.levels.iter().any(|level| {
        matches!(
            level.kind,
            MenuKind::KeyItemCategories
                | MenuKind::KeyItems { .. }
                | MenuKind::KeyItemExamine { .. }
                | MenuKind::KeyItemDetail { .. }
        )
    }) {
        *mode = InputMode::World;
    }
}

fn close_key_item_panes_on_zone_change(
    scene: Res<SceneState>,
    mut generation: Local<Option<u64>>,
    mut mode: ResMut<InputMode>,
) {
    let now = scene.snapshot.zone_generation;
    if generation.replace(now).is_some_and(|before| before != now)
        && matches!(&*mode, InputMode::Menu(stack) if stack.levels.iter().any(|level| is_key_item_pane(level.kind)))
    {
        *mode = InputMode::World;
    }
}

/// Re-reads the table whenever the launcher swaps the install.
fn load_key_item_descriptions(root: Res<DatRootRes>, mut texts: ResMut<KeyItemDescriptions>) {
    texts.0 = match root.get() {
        Some(root) => ffxi_dat::KeyItemTextTable::open_from_root(root),
        None => Default::default(),
    };
}

#[derive(Resource, Default)]
pub struct KeyItemsViewed(pub std::collections::BTreeSet<u16>);

pub fn key_items_mark_seen_system(
    mode: Res<InputMode>,
    scene: Res<SceneState>,
    cmd_tx: Res<CommandTx>,
    texts: Option<Res<KeyItemDescriptions>>,
    mut viewed: ResMut<KeyItemsViewed>,
    mut logged_missing: Local<std::collections::BTreeSet<u16>>,
) {
    let examined = match &*mode {
        InputMode::Menu(stack) => stack.current().and_then(|l| match l.kind {
            MenuKind::KeyItemDetail { id } => Some(id),
            _ => None,
        }),
        _ => None,
    };
    match examined {
        Some(id) => {
            let missing =
                texts.is_some_and(|t| t.0.get(id).is_none_or(|t| t.description.is_empty()));
            if missing && logged_missing.insert(id) {
                tracing::info!(
                    id,
                    "key item has no retail description; showing the name only"
                );
            }
            if scene.snapshot.key_items_seen.binary_search(&id).is_err() {
                viewed.0.insert(id);
            }
        }
        None => {
            if viewed.0.is_empty() {
                return;
            }
            let seen = &scene.snapshot.key_items_seen;
            viewed.0.retain(|id| seen.binary_search(id).is_err());
            let mut by_table: std::collections::BTreeMap<u16, Vec<u16>> = Default::default();
            for &id in &viewed.0 {
                let table_index = (id as usize / KEY_ITEMS_PER_TABLE) as u16;
                by_table.entry(table_index).or_default().push(id);
            }
            // Retire a table's ids only after the queue accepts its command. A
            // full queue keeps them for the next frame; a closed queue means the
            // session ended, and logout drains the set for the next character.
            for (table_index, ids) in by_table {
                let sent = ids.clone();
                match cmd_tx
                    .0
                    .try_send(AgentCommand::MarkKeyItemsSeen { table_index, ids })
                {
                    Ok(()) => viewed.0.retain(|id| !sent.contains(id)),
                    Err(tokio::sync::mpsc::error::TrySendError::Full(_)) => {}
                    Err(tokio::sync::mpsc::error::TrySendError::Closed(_)) => {
                        tracing::debug!(table_index, "key-item mark-seen kept: session closed");
                    }
                }
            }
        }
    }
}

/// A menu left open across logout must not flush into the next session's
/// channel (the ids belong to the previous character).
pub fn drain_key_items_viewed(mut viewed: ResMut<KeyItemsViewed>) {
    viewed.0.clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_partition_at_512_id_boundaries() {
        let ids = [5u16, 511, 512, 1024];
        let tables: Vec<u16> = ids
            .iter()
            .map(|&id| (id as usize / KEY_ITEMS_PER_TABLE) as u16)
            .collect();
        assert_eq!(tables, [0, 0, 1, 2]);
    }

    fn app_with_queue(capacity: usize) -> (App, tokio::sync::mpsc::Receiver<AgentCommand>) {
        let (tx, rx) = tokio::sync::mpsc::channel(capacity);
        let mut app = App::new();
        app.insert_resource(InputMode::default())
            .insert_resource(SceneState::default())
            .insert_resource(CommandTx(tx))
            .init_resource::<KeyItemsViewed>()
            .add_systems(Update, key_items_mark_seen_system);
        (app, rx)
    }

    fn view(app: &mut App, ids: &[u16]) {
        app.world_mut()
            .resource_mut::<KeyItemsViewed>()
            .0
            .extend(ids.iter().copied());
    }

    fn pending(app: &App) -> Vec<u16> {
        app.world()
            .resource::<KeyItemsViewed>()
            .0
            .iter()
            .copied()
            .collect()
    }

    fn sent(rx: &mut tokio::sync::mpsc::Receiver<AgentCommand>) -> Vec<(u16, Vec<u16>)> {
        let mut out = Vec::new();
        while let Ok(cmd) = rx.try_recv() {
            match cmd {
                AgentCommand::MarkKeyItemsSeen { table_index, ids } => out.push((table_index, ids)),
                other => panic!("unexpected {other:?}"),
            }
        }
        out
    }

    #[test]
    fn full_queue_keeps_ids_and_retries_until_accepted() {
        let (mut app, mut rx) = app_with_queue(1);
        let CommandTx(tx) = app.world().resource::<CommandTx>();
        tx.try_send(AgentCommand::Cancel).unwrap();
        view(&mut app, &[5]);
        app.update();
        assert_eq!(pending(&app), [5], "id survives a full queue");
        assert!(matches!(rx.try_recv(), Ok(AgentCommand::Cancel)));
        app.update();
        assert_eq!(sent(&mut rx), [(0, vec![5])]);
        assert!(pending(&app).is_empty(), "accepted ids retire");
    }

    #[test]
    fn multiple_tables_retire_independently() {
        let (mut app, mut rx) = app_with_queue(1);
        view(&mut app, &[5, 600]);
        app.update();
        assert_eq!(sent(&mut rx), [(0, vec![5])]);
        assert_eq!(pending(&app), [600], "second table waits for capacity");
        app.update();
        assert_eq!(sent(&mut rx), [(1, vec![600])]);
        assert!(pending(&app).is_empty());
    }

    #[test]
    fn closed_queue_keeps_ids_until_logout_drains_them() {
        let (mut app, rx) = app_with_queue(4);
        drop(rx);
        view(&mut app, &[5]);
        app.update();
        assert_eq!(pending(&app), [5], "no silent loss on a closed queue");
        app.world_mut()
            .run_system_cached(drain_key_items_viewed)
            .unwrap();
        let (tx, mut next_rx) = tokio::sync::mpsc::channel(4);
        app.insert_resource(CommandTx(tx));
        app.update();
        assert!(
            sent(&mut next_rx).is_empty(),
            "prior character ids never replay"
        );
    }

    #[test]
    fn already_seen_ids_are_not_sent() {
        let (mut app, mut rx) = app_with_queue(4);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .key_items_seen = vec![5];
        view(&mut app, &[5, 6]);
        app.update();
        assert_eq!(sent(&mut rx), [(0, vec![6])]);
        assert!(pending(&app).is_empty());
    }

    fn phased_app(with_plugin: bool) -> (App, tokio::sync::mpsc::Receiver<AgentCommand>) {
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<AppPhase>()
            .insert_resource(InputMode::default())
            .insert_resource(SceneState::default())
            .insert_resource(CommandTx(tx));
        if with_plugin {
            app.add_plugins(KeyItemsUiPlugin);
        }
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::InGame);
        app.update();
        (app, rx)
    }

    fn set_menu(app: &mut App, kinds: &[MenuKind]) {
        let mut stack = kuluu_render::input_mode::MenuStack::default();
        for &kind in kinds {
            stack.push(kind);
        }
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(stack);
    }

    #[test]
    fn hovering_or_declining_does_not_mark_seen() {
        let (mut app, mut rx) = app_with_queue(4);
        set_menu(
            &mut app,
            &[MenuKind::Root, MenuKind::KeyItems { section: None }],
        );
        app.update();
        set_menu(
            &mut app,
            &[
                MenuKind::Root,
                MenuKind::KeyItems { section: None },
                MenuKind::KeyItemExamine { id: 5 },
            ],
        );
        app.update();
        set_menu(
            &mut app,
            &[MenuKind::Root, MenuKind::KeyItems { section: None }],
        );
        app.update();
        assert!(pending(&app).is_empty());
        assert!(sent(&mut rx).is_empty());
    }

    #[test]
    fn opening_the_detail_marks_seen_when_it_closes() {
        let (mut app, mut rx) = app_with_queue(4);
        set_menu(
            &mut app,
            &[
                MenuKind::Root,
                MenuKind::KeyItems { section: None },
                MenuKind::KeyItemDetail { id: 5 },
            ],
        );
        app.update();
        assert_eq!(pending(&app), [5]);
        assert!(sent(&mut rx).is_empty(), "held while the detail is open");
        set_menu(
            &mut app,
            &[MenuKind::Root, MenuKind::KeyItems { section: None }],
        );
        app.update();
        assert_eq!(sent(&mut rx), [(0, vec![5])]);
    }

    #[test]
    fn zone_change_and_logout_close_key_item_navigation() {
        let (mut app, _rx) = phased_app(true);
        let detail = [
            MenuKind::Root,
            MenuKind::KeyItems { section: None },
            MenuKind::KeyItemDetail { id: 5 },
        ];
        let kinds = |app: &App| match app.world().resource::<InputMode>() {
            InputMode::Menu(stack) => stack.levels.iter().map(|l| l.kind).collect::<Vec<_>>(),
            _ => Vec::new(),
        };
        set_menu(&mut app, &detail);
        app.update();
        assert_eq!(kinds(&app), detail, "no zone change keeps the pane");
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .zone_generation += 1;
        app.update();
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::World
        ));

        set_menu(
            &mut app,
            &[
                MenuKind::Root,
                MenuKind::KeyItems { section: None },
                MenuKind::KeyItemExamine { id: 5 },
            ],
        );
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::Launcher);
        app.update();
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::World
        ));
    }

    #[test]
    fn terminal_cleanup_covers_key_item_parents_and_respects_plugin_omission() {
        for with_plugin in [false, true] {
            for (kind, key_items) in [
                (MenuKind::KeyItemCategories, true),
                (MenuKind::KeyItems { section: None }, true),
                (MenuKind::KeyItems { section: Some(1) }, true),
                (MenuKind::KeyItemExamine { id: 1738 }, true),
                (MenuKind::KeyItemDetail { id: 1738 }, true),
                (MenuKind::Root, false),
                (MenuKind::Items, false),
            ] {
                let (mut app, mut rx) = phased_app(with_plugin);
                let levels = [MenuKind::Root, kind];
                set_menu(&mut app, &levels);
                app.update();
                app.world_mut()
                    .resource_mut::<NextState<AppPhase>>()
                    .set(AppPhase::Launcher);
                app.update();
                let cleared = with_plugin && key_items;
                assert_eq!(
                    matches!(app.world().resource::<InputMode>(), InputMode::World),
                    cleared,
                    "with_plugin={with_plugin}, kind={kind:?}",
                );
                if !cleared {
                    let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
                        panic!("unowned navigation must remain unchanged");
                    };
                    assert_eq!(
                        stack
                            .levels
                            .iter()
                            .map(|level| level.kind)
                            .collect::<Vec<_>>(),
                        levels,
                    );
                }
                assert!(sent(&mut rx).is_empty());
                if with_plugin {
                    assert!(pending(&app).is_empty());
                }
            }
        }
    }

    #[test]
    fn zone_cleanup_cancels_confirmation_without_tracking_and_preserves_other_menus() {
        for with_plugin in [false, true] {
            let (mut app, mut rx) = phased_app(with_plugin);
            let confirm = [
                MenuKind::Root,
                MenuKind::KeyItems { section: None },
                MenuKind::KeyItemExamine { id: 5 },
            ];
            set_menu(&mut app, &confirm);
            app.update();
            app.world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .zone_generation += 1;
            app.update();
            assert!(sent(&mut rx).is_empty());
            assert_eq!(
                matches!(app.world().resource::<InputMode>(), InputMode::World),
                with_plugin
            );

            set_menu(&mut app, &[MenuKind::Root]);
            app.world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .zone_generation += 1;
            app.update();
            let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
                panic!("key-item cleanup must preserve unrelated navigation");
            };
            assert_eq!(stack.levels.len(), 1);
            assert_eq!(stack.levels[0].kind, MenuKind::Root);
            assert!(sent(&mut rx).is_empty());
        }
    }

    #[test]
    fn plugin_loads_no_text_without_an_install() {
        let (mut app, _rx) = phased_app(true);
        app.insert_resource(DatRootRes(None));
        app.update();
        assert!(app.world().resource::<KeyItemDescriptions>().0.is_empty());
    }

    #[test]
    fn plugin_flushes_in_game_and_drains_on_logout() {
        let (mut app, mut rx) = phased_app(true);
        view(&mut app, &[5]);
        app.update();
        assert_eq!(sent(&mut rx), [(0, vec![5])]);

        drop(rx);
        view(&mut app, &[6]);
        app.update();
        assert_eq!(pending(&app), [6], "closed session keeps ids");
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::Launcher);
        app.update();
        assert!(
            pending(&app).is_empty(),
            "leaving InGame drains the previous character's ids"
        );
    }

    #[test]
    fn installed_plugin_isolates_viewed_ids_across_character_reentry() {
        let (mut app, old_rx) = phased_app(true);
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.self_char_id = Some(3);
            scene.snapshot.key_items = vec![1739];
        }
        set_menu(
            &mut app,
            &[
                MenuKind::Root,
                MenuKind::KeyItems { section: None },
                MenuKind::KeyItemDetail { id: 1739 },
            ],
        );
        app.update();
        assert_eq!(pending(&app), [1739]);
        drop(old_rx);
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::Launcher);
        app.update();
        assert!(pending(&app).is_empty());
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::World
        ));

        let (tx, mut new_rx) = tokio::sync::mpsc::channel(4);
        app.insert_resource(CommandTx(tx));
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.self_char_id = Some(6);
            scene.snapshot.key_items = vec![1740];
            scene.snapshot.key_items_seen.clear();
        }
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::InGame);
        app.update();
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::World
        ));
        assert!(sent(&mut new_rx).is_empty());
        assert!(pending(&app).is_empty());

        set_menu(
            &mut app,
            &[
                MenuKind::Root,
                MenuKind::KeyItems { section: None },
                MenuKind::KeyItemDetail { id: 1740 },
            ],
        );
        app.update();
        assert_eq!(pending(&app), [1740]);
        assert!(sent(&mut new_rx).is_empty());
        set_menu(
            &mut app,
            &[MenuKind::Root, MenuKind::KeyItems { section: None }],
        );
        app.update();
        assert_eq!(sent(&mut new_rx), [(3, vec![1740])]);
        assert!(pending(&app).is_empty());
    }

    #[test]
    fn plugin_is_idle_outside_the_game() {
        let (mut app, mut rx) = phased_app(true);
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::Launcher);
        app.update();
        view(&mut app, &[5]);
        app.update();
        assert!(sent(&mut rx).is_empty());
        assert_eq!(pending(&app), [5]);
    }

    #[test]
    fn omitting_the_plugin_sends_nothing() {
        let (mut app, mut rx) = phased_app(false);
        app.update();
        assert!(app.world().get_resource::<KeyItemsViewed>().is_none());
        assert!(sent(&mut rx).is_empty());
    }
}
