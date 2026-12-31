use bevy::prelude::*;
use kuluu_render::input_mode::{InputMode, MenuKind};
use kuluu_render::snapshot::SceneState;
use kuluu_session::state::AgentCommand;
use kuluu_snapshot::Stage;
use tokio::sync::mpsc::error::TrySendError;

use super::input::CommandTx;

/// Requests authoritative stats once when Equipment or Status opens, without polling submenus.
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

/// The open window that shows the character's status pane, if one is.
fn status_pane_window(mode: &InputMode) -> Option<MenuKind> {
    if mode.equipment_window_open() {
        return Some(MenuKind::Equipment);
    }
    match mode.menu_presentation() {
        InputMode::Menu(stack) => stack
            .levels
            .iter()
            .map(|level| level.kind)
            .find(|kind| *kind == MenuKind::Status),
        _ => None,
    }
}

fn request_status_on_open(
    mode: Res<InputMode>,
    scene: Res<SceneState>,
    commands: Option<Res<CommandTx>>,
    mut requested: Local<Option<MenuKind>>,
) {
    let open = status_pane_window(&mode).filter(|_| scene.snapshot.stage == Stage::InZone);
    let (Some(commands), Some(window)) = (commands, open) else {
        *requested = None;
        return;
    };
    if *requested == Some(window) {
        return;
    }
    let request = AgentCommand::RequestCharacterStatus {
        equipment_opened: window == MenuKind::Equipment,
    };
    match commands.0.try_send(request) {
        Ok(()) | Err(TrySendError::Closed(_)) => *requested = Some(window),
        Err(TrySendError::Full(_)) => *requested = None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render::input_mode::MenuStack;
    use tokio::sync::mpsc;

    const EQUIPMENT_OPENED: AgentCommand = AgentCommand::RequestCharacterStatus {
        equipment_opened: true,
    };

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
        assert_eq!(rx.try_recv().unwrap(), EQUIPMENT_OPENED);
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
        assert_eq!(rx.try_recv().unwrap(), EQUIPMENT_OPENED);
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn the_status_window_asks_once_without_the_equipment_flag() {
        let (mut app, mut rx) = app(true, 8);
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Status);
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(stack);
        app.update();
        app.update();
        assert_eq!(
            rx.try_recv().unwrap(),
            AgentCommand::RequestCharacterStatus {
                equipment_opened: false
            }
        );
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
        assert_eq!(rx.try_recv().unwrap(), EQUIPMENT_OPENED);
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
            assert_eq!(rx.try_recv().unwrap(), EQUIPMENT_OPENED);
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
            assert_eq!(rx.try_recv().ok(), installed.then_some(EQUIPMENT_OPENED));
            app.world_mut().resource_mut::<SceneState>().snapshot.stage = Stage::Disconnected;
            app.update();
            assert!(rx.try_recv().is_err());
            app.world_mut().resource_mut::<SceneState>().snapshot.stage = Stage::InZone;
            app.update();
            assert_eq!(rx.try_recv().ok(), installed.then_some(EQUIPMENT_OPENED));
            assert!(rx.try_recv().is_err());
        }
    }
}
