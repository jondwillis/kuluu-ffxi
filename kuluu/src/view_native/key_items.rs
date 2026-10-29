//! Key Items menu mark-seen tracking: rows the cursor visits while the menu is
//! open accumulate here, and closing the menu flushes them as one
//! [`AgentCommand::MarkKeyItemsSeen`] per 512-id table (c2s 0x064; the exact
//! retail send moment is unverified, bead kuluu-h7x retail_unknowns).

use bevy::prelude::*;
use kuluu_render::hud::menu::{entry_action, DynamicMenu, DynamicMenuAction};
use kuluu_render::input_mode::{InputMode, MenuKind};
use kuluu_render::snapshot::SceneState;

use super::input::CommandTx;
use super::AppPhase;
use kuluu_session::state::{AgentCommand, KEY_ITEMS_PER_TABLE};

/// Owns viewed-row tracking, mark-seen submission and retry, and logout cleanup.
/// Omitting it leaves the Key Items menu browsable without sending 0x064.
pub struct KeyItemsUiPlugin;

impl Plugin for KeyItemsUiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<KeyItemsViewed>()
            .add_systems(
                Update,
                key_items_mark_seen_system
                    .after(super::text_input::text_input_system)
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(OnExit(AppPhase::InGame), drain_key_items_viewed);
    }
}

#[derive(Resource, Default)]
pub struct KeyItemsViewed(pub std::collections::BTreeSet<u16>);

pub fn key_items_mark_seen_system(
    mode: Res<InputMode>,
    dynamic: Res<DynamicMenu>,
    scene: Res<SceneState>,
    cmd_tx: Res<CommandTx>,
    mut viewed: ResMut<KeyItemsViewed>,
) {
    let cursor_in_key_items = match &*mode {
        InputMode::Menu(stack) => stack
            .current()
            .filter(|l| l.kind == MenuKind::KeyItems)
            .map(|l| l.cursor),
        _ => None,
    };
    match cursor_in_key_items {
        Some(cursor) => {
            if let Some(DynamicMenuAction::KeyItem { id }) =
                entry_action(MenuKind::KeyItems, cursor, &dynamic)
            {
                if scene.snapshot.key_items_seen.binary_search(&id).is_err() {
                    viewed.0.insert(id);
                }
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
            .insert_resource(DynamicMenu::default())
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
            .insert_resource(DynamicMenu::default())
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
