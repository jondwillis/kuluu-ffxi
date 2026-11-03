use bevy::prelude::*;
use kuluu_render::input_mode::{InputMode, MenuKind};
use kuluu_render::snapshot::SceneState;
use kuluu_session::state::AgentCommand;
use kuluu_snapshot::Stage;
use tokio::sync::mpsc::error::TrySendError;

use super::input::CommandTx;

/// Requests authoritative stats once when Equipment opens, without polling its submenus.
pub struct EquipmentStatusPlugin;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EquipmentStatusSystems {
    Request,
}

impl Plugin for EquipmentStatusPlugin {
    fn build(&self, app: &mut App) {
        app.configure_sets(
            Update,
            EquipmentStatusSystems::Request
                .after(super::text_input::text_input_system)
                .after(super::text_input::mouse_nav_dispatch_system)
                .after(kuluu_render::hud::menu::refresh_dynamic_menu_rows),
        )
        .add_systems(
            Update,
            request_status_on_open.in_set(EquipmentStatusSystems::Request),
        );
    }
}

fn request_status_on_open(
    mode: Res<InputMode>,
    scene: Res<SceneState>,
    commands: Option<Res<CommandTx>>,
    mut requested: Local<bool>,
) {
    let Some(commands) = commands else {
        *requested = false;
        return;
    };
    let open = scene.snapshot.stage == Stage::InZone
        && matches!(&*mode, InputMode::Menu(stack) if stack.levels.iter().any(|level| level.kind == MenuKind::Equipment));
    if !open {
        *requested = false;
        return;
    }
    if *requested {
        return;
    }
    match commands.0.try_send(AgentCommand::RequestCharacterStatus) {
        Ok(()) | Err(TrySendError::Closed(_)) => *requested = true,
        Err(TrySendError::Full(_)) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render::input_mode::MenuStack;
    use tokio::sync::mpsc;

    fn app(plugin: bool, capacity: usize) -> (App, mpsc::Receiver<AgentCommand>) {
        let (tx, rx) = mpsc::channel(capacity);
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<SceneState>()
            .init_resource::<InputMode>()
            .insert_resource(CommandTx(tx));
        app.world_mut().resource_mut::<SceneState>().snapshot.stage = Stage::InZone;
        if plugin {
            app.add_plugins(EquipmentStatusPlugin);
        }
        (app, rx)
    }

    fn open(app: &mut App) {
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Equipment);
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(stack);
    }

    #[test]
    fn equipment_status_requests_once_per_open_without_polling_candidates() {
        let (mut app, mut rx) = app(true, 8);
        open(&mut app);
        app.update();
        assert_eq!(rx.try_recv().unwrap(), AgentCommand::RequestCharacterStatus);
        let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() else {
            panic!("equipment menu");
        };
        stack.push(MenuKind::EquipSlot(0));
        app.update();
        let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() else {
            panic!("candidate menu");
        };
        stack.push(MenuKind::EquipmentStorage);
        app.update();
        assert!(rx.try_recv().is_err());
        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
        app.update();
        open(&mut app);
        app.update();
        assert_eq!(rx.try_recv().unwrap(), AgentCommand::RequestCharacterStatus);
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn equipment_status_pending_request_retries_but_cannot_leak_after_close() {
        let (mut app, mut rx) = app(true, 1);
        app.world()
            .resource::<CommandTx>()
            .0
            .try_send(AgentCommand::Snapshot)
            .unwrap();
        open(&mut app);
        app.update();
        assert_eq!(rx.try_recv().unwrap(), AgentCommand::Snapshot);
        app.update();
        assert_eq!(rx.try_recv().unwrap(), AgentCommand::RequestCharacterStatus);
        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
        app.update();
        app.world()
            .resource::<CommandTx>()
            .0
            .try_send(AgentCommand::Snapshot)
            .unwrap();
        open(&mut app);
        app.update();
        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
        assert_eq!(rx.try_recv().unwrap(), AgentCommand::Snapshot);
        app.update();
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn equipment_status_channel_can_appear_and_disappear_across_sessions() {
        let (mut app, _) = app(true, 8);
        open(&mut app);
        app.world_mut().remove_resource::<CommandTx>();
        app.update();
        for _ in 0..2 {
            let (tx, mut rx) = mpsc::channel(8);
            app.insert_resource(CommandTx(tx));
            app.update();
            assert_eq!(rx.try_recv().unwrap(), AgentCommand::RequestCharacterStatus);
            assert!(rx.try_recv().is_err());
            app.world_mut().remove_resource::<CommandTx>();
            app.update();
        }
    }

    #[test]
    fn equipment_status_disconnect_resets_entry_and_omission_sends_nothing() {
        for installed in [false, true] {
            let (mut app, mut rx) = app(installed, 8);
            open(&mut app);
            app.update();
            assert_eq!(
                rx.try_recv().ok(),
                installed.then_some(AgentCommand::RequestCharacterStatus)
            );
            app.world_mut().resource_mut::<SceneState>().snapshot.stage = Stage::Disconnected;
            app.update();
            assert!(rx.try_recv().is_err());
            app.world_mut().resource_mut::<SceneState>().snapshot.stage = Stage::InZone;
            app.update();
            assert_eq!(
                rx.try_recv().ok(),
                installed.then_some(AgentCommand::RequestCharacterStatus)
            );
            assert!(rx.try_recv().is_err());
        }
    }
}
