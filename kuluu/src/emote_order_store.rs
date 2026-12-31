//! Keeps the Emote List Manual order per character across client runs. The
//! reference kept a moved row after a relaunch (kuluu-next-9c7g); whether it
//! shares the order between characters is not observed.

use bevy::prelude::{App, Plugin, Res, ResMut, Resource, Update};
use kuluu_render::hud::emote_list::EmoteListState;
use kuluu_render::snapshot::SceneState;

use crate::deferred_write::DeferredWrite;
use crate::item_order_store::ItemOrderStoreRes;

const EMOTE_ORDER_FILE: &str = "emote-order.json";

#[derive(Resource)]
pub(crate) struct EmoteOrderStoreRes(ItemOrderStoreRes);

impl DeferredWrite for EmoteOrderStoreRes {
    fn write_pending(&mut self) {
        self.0.write_pending();
    }
}

fn sync_emote_order(
    scene_state: Res<SceneState>,
    list: Option<ResMut<EmoteListState>>,
    mut res: ResMut<EmoteOrderStoreRes>,
) {
    let (Some(id), Some(mut list)) = (scene_state.snapshot.self_char_id, list) else {
        return;
    };
    if let Some(order) = res.0.sync(id, &list.order) {
        list.order = order;
    }
}

/// Loads the reference's client-side emote order from host-side storage. Omit its
/// persistence member to keep edits session-only.
pub struct EmoteOrderStorePlugin;

impl Plugin for EmoteOrderStorePlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(EmoteOrderStoreRes(ItemOrderStoreRes::in_config_dir(
            EMOTE_ORDER_FILE,
            "emote order",
        )))
        .add_systems(Update, sync_emote_order);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deferred_write::StorePersistencePlugin;
    use crate::item_order_store::ItemOrderStore;
    use bevy::prelude::*;
    use kuluu_snapshot::SceneSnapshot;
    use std::path::Path;

    /// One client run of character 7 against the order file at `path`.
    fn client_run(path: &Path) -> App {
        let mut app = loading_run(path);
        app.add_plugins(StorePersistencePlugin::<EmoteOrderStoreRes>::default());
        app
    }

    fn loading_run(path: &Path) -> App {
        let mut app = App::new();
        app.insert_resource(SceneState {
            snapshot: SceneSnapshot {
                self_char_id: Some(7),
                ..default()
            },
            ..default()
        });
        app.init_resource::<EmoteListState>();
        app.insert_resource(EmoteOrderStoreRes(ItemOrderStoreRes::new(Some(
            ItemOrderStore::new(path),
        ))));
        app.add_systems(Update, sync_emote_order);
        app.update();
        app
    }

    #[test]
    fn a_manual_order_outlives_the_client() {
        let path = std::env::temp_dir().join(format!(
            "kuluu-emote-order-{}-{:?}.json",
            std::process::id(),
            std::thread::current().id(),
        ));
        std::fs::remove_file(&path).ok();

        let mut first = client_run(&path);
        first.world_mut().resource_mut::<EmoteListState>().order = vec![2, 3, 1];
        first.update();
        drop(first);

        let second = client_run(&path);
        assert_eq!(second.world().resource::<EmoteListState>().order, [2, 3, 1]);
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn without_the_persistence_member_a_move_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("emote-order.json");
        let mut app = loading_run(&path);
        app.world_mut().resource_mut::<EmoteListState>().order = vec![2, 1];
        app.update();
        assert!(!path.exists());
    }
}
