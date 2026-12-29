use super::*;
use crate::view_native::slash_commands::{ItemActionDispatchPlugin, SlashCommandRegistry};
use kuluu_snapshot::{ContainerView, EntityKind, InventoryItem, Stage};
use tokio::sync::mpsc::{channel, Receiver};

const SELF: u32 = 0x0100_0001;

fn app(enabled: bool, capacity: usize) -> (App, Receiver<AgentCommand>) {
    let (tx, rx) = channel(capacity);
    let mut app = cs_input_lock_tests::gate_app(tx);
    app.insert_resource(SlashCommandRegistry::default());
    app.add_plugins(crate::view_native::slash_commands::CombatCommandsPlugin);
    app.add_plugins(bevy::state::app::StatesPlugin)
        .init_state::<crate::view_native::AppPhase>()
        .add_plugins(chat::ChatInputPlugin);
    if enabled {
        app.add_plugins(ItemActionDispatchPlugin);
    }
    let mut me = sub_target_pick_tests::ent(SELF, EntityKind::Pc, 0.0);
    me.act_index = 1026;
    {
        let mut scene = app.world_mut().resource_mut::<SceneState>();
        scene.snapshot.stage = Stage::InZone;
        scene.snapshot.zone_generation = 4;
        scene.snapshot.self_char_id = Some(SELF);
        scene.snapshot.entities = vec![me];
        scene.snapshot.containers = vec![ContainerView {
            id: 0,
            capacity: 30,
            items: vec![InventoryItem {
                container: 0,
                index: 5,
                item_no: 4112,
                quantity: 1,
                locked: false,
                unselectable: false,
                lock_flg: 0,
                charges_remaining: None,
                next_use_vana_ts: None,
                use_delay_end_vana_ts: None,
                ready: None,
                bazaar_price: 0,
            }],
        }];
    }
    app.world_mut()
        .resource_mut::<NextState<crate::view_native::AppPhase>>()
        .set(crate::view_native::AppPhase::InGame);
    app.insert_resource(InputMode::World);
    app.update();
    (app, rx)
}

fn enter(key: Key) -> KeyboardInput {
    KeyboardInput {
        key_code: KeyCode::Enter,
        logical_key: key,
        state: ButtonState::Pressed,
        text: None,
        repeat: false,
        window: Entity::PLACEHOLDER,
    }
}

fn press(app: &mut App, key: Key) {
    app.world_mut()
        .resource_mut::<Messages<KeyboardInput>>()
        .write(enter(key));
    app.update();
}

fn slash(app: &mut App, line: &str) {
    app.insert_resource(InputMode::Chat(ChatBuffer::with_prefix(line)));
    press(app, Key::Enter);
}

fn item(command: AgentCommand) {
    assert!(matches!(
        command,
        AgentCommand::UseItem {
            container: 0,
            slot: 5,
            item_no: 4112,
            target_id: SELF,
            target_index: 1026,
        }
    ));
}

fn open_item(app: &mut App) {
    open_item_with(app, |app| press(app, Key::Enter));
}

/// Opens the Use row of the Potion's submenu and confirms it with `confirm`.
fn open_item_with(app: &mut App, confirm: impl Fn(&mut App)) {
    let rows = {
        let scene = app.world().resource::<SceneState>();
        kuluu_render::hud::menu::item_action_rows(&scene.snapshot, 0, 5, 4112)
    };
    app.world_mut()
        .resource_mut::<kuluu_render::hud::menu::DynamicMenu>()
        .rows = rows;
    let mut stack = MenuStack::root();
    stack.push(MenuKind::Items);
    stack.push(MenuKind::ItemAction {
        container: 0,
        index: 5,
        item_no: 4112,
    });
    app.insert_resource(InputMode::Menu(stack));
    confirm(app);
    assert!(matches!(
        app.world().resource::<InputMode>(),
        InputMode::SubTarget(_)
    ));
}

#[test]
fn item_native_routes_send_once_through_selected_plugin() {
    let (mut app, mut rx) = app(true, 8);
    for line in [
        "/item Potion <me>",
        "/item 0 5 4112 <me>",
        "//useitem 0 5 4112 <me>",
    ] {
        slash(&mut app, line);
        item(rx.try_recv().unwrap());
        assert!(rx.try_recv().is_err());
        app.update();
        assert!(rx.try_recv().is_err());
    }
    open_item(&mut app);
    assert!(rx.try_recv().is_err());
    press(&mut app, Key::Enter);
    item(rx.try_recv().unwrap());
    assert!(rx.try_recv().is_err());
    app.update();
    assert!(rx.try_recv().is_err());
}

/// The Items owner claims the Enter that opens the target cursor, so one press
/// of Use shows the cursor and only the next press sends the item.
#[test]
fn one_enter_on_use_from_the_items_owner_waits_for_a_second_enter() {
    for pad in [false, true] {
        let (mut app, mut rx) = app(true, 8);
        app.add_plugins(InventoryMenuPlugin);
        let confirm = |app: &mut App| {
            if pad {
                app.world_mut()
                    .resource_mut::<Messages<crate::view_native::gamepad_input::PadKeyEvent>>()
                    .write(crate::view_native::gamepad_input::PadKeyEvent(enter(
                        Key::Enter,
                    )));
                app.update();
            } else {
                press(app, Key::Enter);
            }
        };
        open_item_with(&mut app, confirm);
        assert!(rx.try_recv().is_err(), "pad {pad}");
        confirm(&mut app);
        item(rx.try_recv().unwrap());
        assert!(rx.try_recv().is_err());
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            panic!("the Items list returns after the use");
        };
        assert_eq!(stack.current().map(|l| l.kind), Some(MenuKind::Items));
    }
}

#[test]
fn item_plugin_omission_rejects_all_routes_and_preserves_cancel() {
    let (mut app, mut rx) = app(false, 8);
    for line in [
        "/item Potion <me>",
        "/item 0 5 4112 <me>",
        "//useitem 0 5 4112 <me>",
    ] {
        slash(&mut app, line);
        assert!(rx.try_recv().is_err());
    }
    open_item(&mut app);
    press(&mut app, Key::Enter);
    assert!(rx.try_recv().is_err());
    slash(&mut app, "//cancel");
    assert!(matches!(rx.try_recv(), Ok(AgentCommand::Cancel)));
    assert!(rx.try_recv().is_err());
}

#[test]
fn item_cancel_zone_and_disconnect_do_not_replay_picker_requests() {
    for change in [0, 1, 2] {
        let (mut app, mut rx) = app(true, 8);
        open_item(&mut app);
        match change {
            0 => press(&mut app, Key::Escape),
            1 => {
                app.world_mut()
                    .resource_mut::<SceneState>()
                    .snapshot
                    .zone_generation += 1;
                press(&mut app, Key::Enter);
            }
            _ => {
                app.world_mut().resource_mut::<SceneState>().snapshot.stage = Stage::Disconnected;
                press(&mut app, Key::Enter);
            }
        }
        assert!(rx.try_recv().is_err());
        app.update();
        assert!(rx.try_recv().is_err());
    }
}

#[test]
fn item_full_and_closed_transport_preserve_route_outcomes() {
    for closed in [false, true] {
        let (mut app, mut rx) = app(true, 1);
        let sender = app.world().resource::<CommandTx>().0.clone();
        if closed {
            rx.close();
        } else {
            sender.try_send(AgentCommand::Cancel).unwrap();
        }
        slash(&mut app, "/item Potion <me>");
        assert!(app
            .world()
            .resource::<SceneState>()
            .local_toasts
            .iter()
            .any(|line| line.channel == kuluu_snapshot::ChatChannel::Debug
                && line.text.starts_with("command dropped (channel issue):")));
        if !closed {
            assert!(matches!(rx.try_recv(), Ok(AgentCommand::Cancel)));
            sender.try_send(AgentCommand::Cancel).unwrap();
        }
        let toasts = app.world().resource::<SceneState>().local_toasts.len();
        open_item(&mut app);
        press(&mut app, Key::Enter);
        assert_eq!(
            app.world().resource::<SceneState>().local_toasts.len(),
            toasts
        );
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::Menu(_)
        ));
        if !closed {
            assert!(matches!(rx.try_recv(), Ok(AgentCommand::Cancel)));
        }
        assert!(rx.try_recv().is_err());
        app.update();
        assert!(rx.try_recv().is_err());
    }
}

#[test]
fn item_missing_inputs_and_removed_owner_cannot_submit() {
    let (mut app, mut rx) = app(true, 8);
    for line in [
        "/item",
        "/item Missing <me>",
        "//useitem",
        "/item Potion 999999",
    ] {
        slash(&mut app, line);
        assert!(rx.try_recv().is_err());
    }
    open_item(&mut app);
    app.world_mut()
        .remove_resource::<crate::view_native::slash_commands::ItemSubmissionBoundary>();
    press(&mut app, Key::Enter);
    assert!(rx.try_recv().is_err());
    app.update();
    assert!(rx.try_recv().is_err());
}
