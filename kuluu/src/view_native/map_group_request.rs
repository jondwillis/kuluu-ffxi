//! Asks for party and alliance member positions when the Full Map opens
//! (c2s 0x0D2, docs/alliance-map-marker-research-20261202.md, M2). Without a
//! reply the Map keeps the members that have loaded actors.

use bevy::prelude::*;
use kuluu_render::hud::map_screen::map_open;
use kuluu_render::input_mode::InputMode;
use kuluu_session::state::AgentCommand;

use super::input::CommandTx;

pub struct MapGroupRequestPlugin;

impl Plugin for MapGroupRequestPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            request_map_group
                .run_if(resource_exists::<InputMode>)
                .run_if(resource_exists::<CommandTx>),
        );
    }
}

fn request_map_group(mode: Res<InputMode>, commands: Res<CommandTx>, mut was_open: Local<bool>) {
    let open = map_open(&mode);
    if open && !*was_open {
        if let Err(error) = commands.0.try_send(AgentCommand::RequestMapGroup) {
            tracing::warn!(%error, "map member position request dropped");
        }
    }
    *was_open = open;
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render::input_mode::{MenuKind, MenuStack};

    #[test]
    fn each_map_open_asks_once() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(4);
        let mut app = App::new();
        app.insert_resource(InputMode::default())
            .insert_resource(CommandTx(tx))
            .add_plugins(MapGroupRequestPlugin);
        app.update();
        assert!(rx.try_recv().is_err());

        app.insert_resource(InputMode::Menu(MenuStack::direct(MenuKind::Map)));
        app.update();
        app.update();
        assert!(matches!(rx.try_recv(), Ok(AgentCommand::RequestMapGroup)));
        assert!(rx.try_recv().is_err());

        app.insert_resource(InputMode::default());
        app.update();
        app.insert_resource(InputMode::Menu(MenuStack::direct(MenuKind::Map)));
        app.update();
        assert!(matches!(rx.try_recv(), Ok(AgentCommand::RequestMapGroup)));
    }
}
