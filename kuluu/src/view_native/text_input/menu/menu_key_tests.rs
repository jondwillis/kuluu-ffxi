use super::*;
use crate::keybinds_store::KeybindsStore;
use bevy::ecs::system::SystemState;
use bevy::ecs::world::World;
use kuluu_render::hud::map_screen::{
    ChangeMapCatalog, MapMarkers, MapScreenState, MapSubMode, MapView,
};
use kuluu_render::hud::party_menu::PartyRoleRows;
use kuluu_render::input_mode::Pane;
use kuluu_render::minimap::MinimapAabb;

struct Harness {
    bindings: Bindings,
    scene_state: SceneState,
    keybinds_state: KeybindsStateRes,
    settings: World,
    hud_panels: kuluu_render::hud::HudPanels,
    net_status: kuluu_render::hud::network_status::NetStatusVisible,
    audio_mute: kuluu_render::audio::AudioMuteState,
    vana_clock: kuluu_render::vana_time::VanaClock,
    vana_clock_visible: kuluu_render::hud::vana_clock::VanaClockVisible,
    host_clock: kuluu_render::vana_time::HostClock,
    sort_options: kuluu_render::hud::item_detail::SortOptions,
    item_menu_focus: kuluu_render::hud::item_detail::ItemMenuFocus,
    item_bag: kuluu_render::hud::item_screen::ItemScreenContainer,
    item_viewport: kuluu_render::hud::item_screen::ItemListViewport,
    dynamic: kuluu_render::hud::menu::DynamicMenu,
    map_state: MapScreenState,
    map_view: MapView,
    change_map_catalog: ChangeMapCatalog,
    cmd_tx: Sender<AgentCommand>,
    _cmd_rx: tokio::sync::mpsc::Receiver<AgentCommand>,
}

/// Every setting domain at its default.
fn settings_world() -> World {
    let mut app = App::new();
    app.add_plugins(kuluu_render::client_settings::ClientSettingsPlugin);
    std::mem::take(app.world_mut())
}

impl Harness {
    fn new() -> Self {
        let (cmd_tx, _cmd_rx) = tokio::sync::mpsc::channel(8);
        Self {
            bindings: Bindings::default(),
            scene_state: SceneState::default(),
            keybinds_state: KeybindsStateRes {
                store: KeybindsStore::new(
                    std::env::temp_dir().join("kuluu-menu-key-tests-unused.json"),
                ),
                persisted: Default::default(),
            },
            settings: settings_world(),
            hud_panels: Default::default(),
            net_status: Default::default(),
            audio_mute: Default::default(),
            vana_clock: kuluu_render::vana_time::VanaClock::anchored_at_hour(12.0),
            vana_clock_visible: Default::default(),
            host_clock: kuluu_render::vana_time::HostClock::pinned(1_800_000_000),
            sort_options: Default::default(),
            item_menu_focus: Default::default(),
            item_bag: Default::default(),
            item_viewport: Default::default(),
            dynamic: Default::default(),
            map_state: MapScreenState::default(),
            map_view: MapView::default(),
            change_map_catalog: ChangeMapCatalog::default(),
            cmd_tx,
            _cmd_rx,
        }
    }

    fn key(
        &mut self,
        key: &Key,
        key_code: KeyCode,
        stack: &mut MenuStack,
        map_markers: Mut<MapMarkers>,
    ) -> Option<InputMode> {
        let mut state = SystemState::<kuluu_render::SettingsWriter>::new(&mut self.settings);
        let mut settings = state.get_mut(&mut self.settings).unwrap();
        // SettingsMenuPlugin runs before the shared menu and claims its keys.
        if let super::super::settings_menu::SettingsKey::Claimed(next) =
            super::super::settings_menu::settings_key(
                key,
                stack,
                &self.dynamic,
                &mut super::super::settings_menu::SettingsTargets {
                    settings: settings.edit(),
                    owners: kuluu_render::EnhancedGraphicsOwners::all(),
                    bindings: &mut self.bindings,
                    keybinds_state: &mut self.keybinds_state,
                    scene_state: &mut self.scene_state,
                },
            )
        {
            return next.map(|next| *next);
        }
        // InventoryMenuPlugin owns the Items window keys.
        if let super::super::inventory_menu::InventoryKey::Claimed(next) =
            super::super::inventory_menu::inventory_key(
                key,
                stack,
                &mut super::super::inventory_menu::InventoryTargets {
                    bindings: &self.bindings,
                    dynamic: &self.dynamic,
                    dlss_supported: settings.graphics.dlss_supported,
                    target_id: None,
                    cmd_tx: &self.cmd_tx,
                    item_boundary: None,
                    scene_state: &mut self.scene_state,
                    item_bag: &mut self.item_bag,
                    item_menu_focus: &mut self.item_menu_focus,
                    sort_options: &mut self.sort_options,
                    item_viewport: &mut self.item_viewport,
                    maze_request: None,
                    synthesis_request: None,
                    drop_data: &Default::default(),
                    retrieve_held: Default::default(),
                },
            )
        {
            return next.map(|next| *next);
        }
        // EquipmentMenuPlugin owns confirm on the Equipment levels.
        if self.bindings.matches_logical(Action::NavConfirm, key)
            && super::super::equipment_menu::confirm_equipment(
                stack,
                &mut super::super::equipment_menu::EquipmentSubmit {
                    dynamic: &self.dynamic,
                    scene_state: &mut self.scene_state,
                    cmd_tx: &self.cmd_tx,
                    target_id: None,
                    item_boundary: None,
                    item_needs: &|_| None,
                    refusal: None,
                    slot_refused: false,
                },
            )
        {
            return None;
        }
        handle_menu_key(
            key,
            key_code,
            &mut self.bindings,
            stack,
            &mut self.scene_state,
            &self.cmd_tx,
            &mut settings.edit(),
            &mut self.hud_panels,
            &mut self.net_status,
            &mut self.audio_mute,
            &mut self.vana_clock,
            &mut self.vana_clock_visible,
            &self.host_clock,
            &mut self.item_bag,
            &self.dynamic,
            None,
            kuluu_snapshot::Vec3::default(),
            &mut self.map_state,
            map_markers,
            &self.map_view,
            &self.change_map_catalog,
            true,
            Some(MapScreenKeys::default()),
            None,
        )
    }
}

#[test]
fn equipment_keys_use_the_observed_viewport_page_and_boundary_contract() {
    let mut harness = Harness::new();
    harness.scene_state.snapshot.containers = vec![kuluu_snapshot::ContainerView {
        id: 0,
        capacity: 30,
        items: (1..=20)
            .map(|index| {
                serde_json::from_value(serde_json::json!({
                    "container": 0, "index": index, "item_no": 13454, "quantity": 1
                }))
                .unwrap()
            })
            .collect(),
    }];
    let mut stack = MenuStack::root();
    stack.push(MenuKind::Equipment);
    stack.push(MenuKind::EquipInventory);
    let mut world = marker_world();
    for expected in [(10, 10), (11, 11), (20, 11)] {
        harness.key(
            &Key::ArrowRight,
            KeyCode::ArrowRight,
            &mut stack,
            world.resource_mut::<MapMarkers>(),
        );
        assert_eq!(
            (
                stack.current().unwrap().cursor,
                stack.equipment_viewport.start
            ),
            expected
        );
    }
    harness.key(
        &Key::ArrowDown,
        KeyCode::ArrowDown,
        &mut stack,
        world.resource_mut::<MapMarkers>(),
    );
    assert_eq!(stack.current().unwrap().cursor, 20);
    for expected in [(10, 1), (9, 0), (0, 0)] {
        harness.key(
            &Key::ArrowLeft,
            KeyCode::ArrowLeft,
            &mut stack,
            world.resource_mut::<MapMarkers>(),
        );
        assert_eq!(
            (
                stack.current().unwrap().cursor,
                stack.equipment_viewport.start
            ),
            expected
        );
    }
    assert!(harness._cmd_rx.try_recv().is_err());
}

fn inventory_first_harness() -> (Harness, MenuStack) {
    use kuluu_render::hud::menu::{DynamicMenuAction, DynamicMenuRow};
    let mut harness = Harness::new();
    harness.scene_state.snapshot.containers = vec![kuluu_snapshot::ContainerView {
        id: 0,
        capacity: 30,
        items: vec![serde_json::from_value(serde_json::json!({
            "container": 0, "index": 10, "item_no": 13454, "quantity": 1,
        }))
        .unwrap()],
    }];
    harness.dynamic.rows = vec![DynamicMenuRow {
        label: "Copper Ring".into(),
        action: DynamicMenuAction::SelectEquipmentItem {
            container: 0,
            container_index: 10,
            item_no: 13454,
        },
    }];
    let mut stack = MenuStack::root();
    stack.push(MenuKind::Equipment);
    stack.push(MenuKind::EquipInventory);
    stack.current_mut().unwrap().cursor = 1;
    (harness, stack)
}

/// The status pane of the Equipment window asks again after each change made there.
fn expect_status_request(harness: &mut Harness) {
    assert_eq!(
        harness._cmd_rx.try_recv().unwrap(),
        AgentCommand::RequestCharacterStatus {
            equipment_opened: false
        }
    );
}

#[test]
fn equipment_inventory_first_selection_and_confirmation_share_one_command_owner() {
    let (mut harness, mut stack) = inventory_first_harness();
    let mut world = marker_world();
    harness.key(
        &Key::Enter,
        KeyCode::Enter,
        &mut stack,
        world.resource_mut::<MapMarkers>(),
    );
    assert_eq!(stack.current().unwrap().kind, MenuKind::Equipment);
    assert_eq!(stack.current().unwrap().cursor, 13);
    assert!(stack.equipment_pending_item.is_some());
    assert!(harness._cmd_rx.try_recv().is_err());
    for (key, code, slot) in [
        (Key::ArrowDown, KeyCode::ArrowDown, 13),
        (Key::ArrowRight, KeyCode::ArrowRight, 14),
        (Key::ArrowRight, KeyCode::ArrowRight, 13),
        (Key::ArrowLeft, KeyCode::ArrowLeft, 14),
    ] {
        harness.key(&key, code, &mut stack, world.resource_mut::<MapMarkers>());
        assert_eq!(stack.current().unwrap().cursor, slot, "{key:?}");
    }
    harness.key(
        &Key::Enter,
        KeyCode::Enter,
        &mut stack,
        world.resource_mut::<MapMarkers>(),
    );
    assert_eq!(stack.current().unwrap().kind, MenuKind::EquipInventory);
    assert_eq!(stack.current().unwrap().cursor, 1);
    assert!(stack.equipment_pending_item.is_none());
    assert!(matches!(
        harness._cmd_rx.try_recv().unwrap(),
        AgentCommand::Equip {
            container: 0,
            container_index: 10,
            equip_slot: 14,
        }
    ));
    expect_status_request(&mut harness);
    assert!(harness._cmd_rx.try_recv().is_err());
    assert_eq!(harness.scene_state.snapshot.equipped[14], None);

    harness.scene_state.snapshot.equipped[14] = Some(13454);
    harness.scene_state.snapshot.equipped_refs[14] = Some(kuluu_snapshot::EquippedRef {
        container: 0,
        container_index: 10,
    });
    harness.key(
        &Key::Enter,
        KeyCode::Enter,
        &mut stack,
        world.resource_mut::<MapMarkers>(),
    );
    assert_eq!(stack.current().unwrap().cursor, 14);
    harness.key(
        &Key::Enter,
        KeyCode::Enter,
        &mut stack,
        world.resource_mut::<MapMarkers>(),
    );
    assert_eq!(stack.current().unwrap().kind, MenuKind::EquipInventory);
    assert!(matches!(
        harness._cmd_rx.try_recv().unwrap(),
        AgentCommand::Equip {
            container: 0,
            container_index: 0,
            equip_slot: 14,
        }
    ));
    expect_status_request(&mut harness);
    assert!(harness._cmd_rx.try_recv().is_err());
}

#[test]
fn equipment_inventory_first_rejects_incompatible_and_stale_choices() {
    for stale in [false, true] {
        let (mut harness, mut stack) = inventory_first_harness();
        let mut world = marker_world();
        harness.key(
            &Key::Enter,
            KeyCode::Enter,
            &mut stack,
            world.resource_mut::<MapMarkers>(),
        );
        if stale {
            harness.scene_state.snapshot.containers[0].items[0].item_no = 13492;
        } else {
            stack.current_mut().unwrap().cursor = 5;
        }
        harness.key(
            &Key::Enter,
            KeyCode::Enter,
            &mut stack,
            world.resource_mut::<MapMarkers>(),
        );
        assert_eq!(stack.current().unwrap().kind, MenuKind::EquipInventory);
        assert!(stack.equipment_pending_item.is_none());
        assert!(harness._cmd_rx.try_recv().is_err());
    }
}

#[test]
fn equipment_stale_rows_cannot_cross_selection_workflows() {
    use kuluu_render::hud::menu::DynamicMenuAction;
    let (mut harness, mut stack) = inventory_first_harness();
    let mut world = marker_world();
    stack.current_mut().unwrap().kind = MenuKind::EquipSlot(14);
    harness.key(
        &Key::Enter,
        KeyCode::Enter,
        &mut stack,
        world.resource_mut::<MapMarkers>(),
    );
    assert!(stack.equipment_pending_item.is_none());
    assert!(harness._cmd_rx.try_recv().is_err());
    stack.current_mut().unwrap().kind = MenuKind::EquipInventory;
    harness.dynamic.rows[0].action = DynamicMenuAction::EquipItem {
        container: 0,
        container_index: 10,
        item_no: 13454,
        equip_slot: 14,
    };
    harness.key(
        &Key::Enter,
        KeyCode::Enter,
        &mut stack,
        world.resource_mut::<MapMarkers>(),
    );
    assert_eq!(stack.current().unwrap().kind, MenuKind::EquipInventory);
    assert!(harness._cmd_rx.try_recv().is_err());
    stack.current_mut().unwrap().kind = MenuKind::EquipSlot(13);
    harness.key(
        &Key::Enter,
        KeyCode::Enter,
        &mut stack,
        world.resource_mut::<MapMarkers>(),
    );
    assert!(harness._cmd_rx.try_recv().is_err());
}

#[test]
fn equipment_inventory_first_auto_focus_uses_the_exact_instance() {
    let (mut harness, mut stack) = inventory_first_harness();
    let mut world = marker_world();
    harness.scene_state.snapshot.equipped[14] = Some(13454);
    harness.scene_state.snapshot.equipped_refs[14] = Some(kuluu_snapshot::EquippedRef {
        container: 0,
        container_index: 11,
    });
    harness.key(
        &Key::Enter,
        KeyCode::Enter,
        &mut stack,
        world.resource_mut::<MapMarkers>(),
    );
    assert_eq!(stack.current().unwrap().cursor, 13);
    assert!(harness._cmd_rx.try_recv().is_err());
}

#[test]
fn equipment_inventory_first_cancel_returns_list_then_closes_equipment() {
    let (mut harness, mut stack) = inventory_first_harness();
    let mut world = marker_world();
    harness.key(
        &Key::Enter,
        KeyCode::Enter,
        &mut stack,
        world.resource_mut::<MapMarkers>(),
    );
    harness.key(
        &Key::Escape,
        KeyCode::Escape,
        &mut stack,
        world.resource_mut::<MapMarkers>(),
    );
    assert_eq!(stack.current().unwrap().kind, MenuKind::EquipInventory);
    assert!(stack.equipment_pending_item.is_none());
    harness.key(
        &Key::Escape,
        KeyCode::Escape,
        &mut stack,
        world.resource_mut::<MapMarkers>(),
    );
    assert_eq!(stack.current().unwrap().kind, MenuKind::Root);
    assert_eq!(stack.equipment_cursor, 0);
    assert!(harness._cmd_rx.try_recv().is_err());
}

#[test]
fn equipment_confirm_returns_grid_before_ack_and_retains_cancel_cursor() {
    use kuluu_render::hud::menu::{DynamicMenuAction, DynamicMenuRow};
    let mut harness = Harness::new();
    harness.dynamic.rows = [16448, 16534, 16535]
        .into_iter()
        .zip([11, 5, 10])
        .map(|(item_no, container_index)| DynamicMenuRow {
            label: item_no.to_string(),
            action: DynamicMenuAction::EquipItem {
                container: 0,
                container_index,
                equip_slot: 0,
                item_no,
            },
        })
        .collect();
    harness.scene_state.snapshot.containers = vec![kuluu_snapshot::ContainerView {
        id: 0,
        capacity: 30,
        items: [(11, 16448), (5, 16534), (10, 16535)]
            .into_iter()
            .map(|(index, item_no)| {
                serde_json::from_value(serde_json::json!({
                    "container": 0, "index": index, "item_no": item_no, "quantity": 1
                }))
                .unwrap()
            })
            .collect(),
    }];
    let mut world = marker_world();
    let mut stack = MenuStack::root();
    stack.push(MenuKind::Equipment);
    let mut press = |harness: &mut Harness, stack: &mut MenuStack, key, code| {
        harness.key(&key, code, stack, world.resource_mut::<MapMarkers>())
    };
    press(&mut harness, &mut stack, Key::Enter, KeyCode::Enter);
    for _ in 0..3 {
        press(&mut harness, &mut stack, Key::ArrowDown, KeyCode::ArrowDown);
    }
    assert!(press(&mut harness, &mut stack, Key::Enter, KeyCode::Enter).is_none());
    assert_eq!(stack.current().unwrap().kind, MenuKind::Equipment);
    assert_eq!(stack.current().unwrap().cursor, 0);
    assert!(matches!(
        harness._cmd_rx.try_recv().unwrap(),
        AgentCommand::Equip {
            container: 0,
            container_index: 10,
            equip_slot: 0
        }
    ));
    expect_status_request(&mut harness);
    assert!(harness._cmd_rx.try_recv().is_err());
    assert_eq!(harness.scene_state.snapshot.equipped[0], None);
    press(&mut harness, &mut stack, Key::Enter, KeyCode::Enter);
    assert_eq!(stack.current().unwrap().cursor, 3);
    for _ in 0..2 {
        press(&mut harness, &mut stack, Key::ArrowUp, KeyCode::ArrowUp);
    }
    press(&mut harness, &mut stack, Key::Escape, KeyCode::Escape);
    press(
        &mut harness,
        &mut stack,
        Key::ArrowRight,
        KeyCode::ArrowRight,
    );
    press(&mut harness, &mut stack, Key::Enter, KeyCode::Enter);
    assert_eq!(stack.current().unwrap().kind, MenuKind::EquipSlot(1));
    assert_eq!(stack.current().unwrap().cursor, 1);
    press(&mut harness, &mut stack, Key::Escape, KeyCode::Escape);
    press(&mut harness, &mut stack, Key::Escape, KeyCode::Escape);
    stack.push(MenuKind::Equipment);
    press(&mut harness, &mut stack, Key::Enter, KeyCode::Enter);
    assert_eq!(stack.current().unwrap().cursor, 0);
    assert!(harness._cmd_rx.try_recv().is_err());
}

#[test]
fn equipment_entry_uses_equipped_source_and_confirmation_keeps_chosen_bag() {
    use kuluu_render::hud::menu::{DynamicMenuAction, DynamicMenuRow};
    use kuluu_snapshot::EquippedRef;
    for reference in [
        None,
        Some(EquippedRef {
            container: 0,
            container_index: 5,
        }),
        Some(EquippedRef {
            container: 8,
            container_index: 1,
        }),
    ] {
        let mut harness = Harness::new();
        harness.scene_state.snapshot.equipped[0] = reference.map(|_| 16535);
        harness.scene_state.snapshot.equipped_refs[0] = reference;
        let mut world = marker_world();
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Equipment);
        stack.equipment_container = 16;
        harness.key(
            &Key::Enter,
            KeyCode::Enter,
            &mut stack,
            world.resource_mut::<MapMarkers>(),
        );
        assert_eq!(
            stack.equipment_container,
            reference.map(|r| r.container).unwrap_or(0)
        );
        stack.equipment_container = 8;
        stack.current_mut().unwrap().cursor = 1;
        harness.dynamic.rows = vec![DynamicMenuRow {
            label: "Bronze Sword".into(),
            action: DynamicMenuAction::EquipItem {
                container: 8,
                container_index: 1,
                equip_slot: 0,
                item_no: 16535,
            },
        }];
        harness.key(
            &Key::Enter,
            KeyCode::Enter,
            &mut stack,
            world.resource_mut::<MapMarkers>(),
        );
        assert_eq!(stack.current().unwrap().kind, MenuKind::Equipment);
        assert_eq!(stack.current().unwrap().cursor, 0);
        assert_eq!(stack.equipment_container, 8);
        let unequipped = reference
            == Some(EquippedRef {
                container: 8,
                container_index: 1,
            });
        assert!(matches!(
            harness._cmd_rx.try_recv().unwrap(),
            AgentCommand::Equip { container, container_index, equip_slot: 0 }
                if (container, container_index) == if unequipped { (0,0) } else { (8,1) }
        ));
        expect_status_request(&mut harness);
        assert!(harness._cmd_rx.try_recv().is_err());
        harness.scene_state.snapshot.equipped[0] = (!unequipped).then_some(16535);
        harness.scene_state.snapshot.equipped_refs[0] = (!unequipped).then_some(EquippedRef {
            container: 8,
            container_index: 1,
        });
        harness.key(
            &Key::Enter,
            KeyCode::Enter,
            &mut stack,
            world.resource_mut::<MapMarkers>(),
        );
        assert_eq!(stack.equipment_container, if unequipped { 0 } else { 8 });
        assert_eq!(stack.current().unwrap().cursor, 1);
        assert!(harness._cmd_rx.try_recv().is_err());
    }
}

#[test]
fn equipment_storage_keys_preserve_cancel_and_reset_on_exit() {
    let mut harness = Harness::new();
    let mut world = marker_world();
    let mut stack = MenuStack::root();
    stack.push(MenuKind::Equipment);
    let mut press = |harness: &mut Harness, stack: &mut MenuStack, key, code| {
        harness.key(&key, code, stack, world.resource_mut::<MapMarkers>())
    };
    press(&mut harness, &mut stack, Key::Enter, KeyCode::Enter);
    assert_eq!(stack.current().unwrap().kind, MenuKind::EquipSlot(0));
    press(&mut harness, &mut stack, Key::ArrowUp, KeyCode::ArrowUp);
    assert_eq!(stack.current().unwrap().cursor, 0);
    press(&mut harness, &mut stack, Key::Enter, KeyCode::Enter);
    assert_eq!(stack.current().unwrap().kind, MenuKind::EquipmentStorage);
    press(&mut harness, &mut stack, Key::ArrowUp, KeyCode::ArrowUp);
    assert_eq!(stack.current().unwrap().cursor, 8);
    press(&mut harness, &mut stack, Key::Enter, KeyCode::Enter);
    assert_eq!(stack.equipment_container, 16);
    assert_eq!(stack.current().unwrap().kind, MenuKind::EquipSlot(0));
    assert_eq!(stack.current().unwrap().cursor, 0);
    press(&mut harness, &mut stack, Key::Enter, KeyCode::Enter);
    assert_eq!(stack.current().unwrap().cursor, 8);
    press(&mut harness, &mut stack, Key::ArrowDown, KeyCode::ArrowDown);
    press(&mut harness, &mut stack, Key::Escape, KeyCode::Escape);
    assert_eq!(stack.equipment_container, 16);
    press(&mut harness, &mut stack, Key::Escape, KeyCode::Escape);
    assert_eq!(stack.equipment_container, 16);
    press(&mut harness, &mut stack, Key::Escape, KeyCode::Escape);
    assert_eq!(stack.equipment_container, 0);
    assert!(harness._cmd_rx.try_recv().is_err());
}

fn marker_world() -> World {
    let mut world = World::new();
    world.insert_resource(MapMarkers::default());
    world.clear_trackers();
    world
}

#[test]
fn the_window_key_reaches_done_in_the_pool_that_passes_on_the_undecided_items() {
    use kuluu_render::hud::item_detail::ItemMenuFocus;
    use kuluu_snapshot::{TreasureEntry, TreasurePoolSlot};
    let mut harness = Harness::new();
    harness.scene_state.snapshot.treasure_pool = [
        TreasureEntry::None,
        TreasureEntry::Lotted,
        TreasureEntry::Passed,
        TreasureEntry::None,
    ]
    .into_iter()
    .zip(0u8..)
    .map(|(own_entry, slot)| TreasurePoolSlot {
        slot,
        item_id: 4096,
        own_entry,
        ..Default::default()
    })
    .collect();
    let mut world = marker_world();
    let mut stack = MenuStack::root();
    stack.push(MenuKind::TreasurePool);
    let mut press = |harness: &mut Harness, stack: &mut MenuStack, key: Key, code| {
        harness.key(&key, code, stack, world.resource_mut::<MapMarkers>());
        harness.item_menu_focus
    };
    let window = || Key::Character("f".into());

    let focus = press(&mut harness, &mut stack, window(), KeyCode::KeyF);
    assert_eq!(focus, ItemMenuFocus::PoolDone);
    let focus = press(&mut harness, &mut stack, window(), KeyCode::KeyF);
    assert_eq!(focus, ItemMenuFocus::List);
    press(&mut harness, &mut stack, window(), KeyCode::KeyF);
    let focus = press(&mut harness, &mut stack, Key::Escape, KeyCode::Escape);
    assert_eq!(focus, ItemMenuFocus::List);
    assert_eq!(
        stack.current().map(|level| level.kind),
        Some(MenuKind::TreasurePool),
        "Escape in the box keeps the pool open"
    );
    assert!(harness._cmd_rx.try_recv().is_err());

    press(&mut harness, &mut stack, window(), KeyCode::KeyF);
    let focus = press(&mut harness, &mut stack, Key::Enter, KeyCode::Enter);
    assert_eq!(focus, ItemMenuFocus::List);
    let passed: Vec<AgentCommand> =
        std::iter::from_fn(|| harness._cmd_rx.try_recv().ok()).collect();
    assert_eq!(
        passed,
        [
            AgentCommand::TreasurePass { slot: 0 },
            AgentCommand::TreasurePass { slot: 3 }
        ]
    );
}

/// Manual move picks with Enter, drops at the
/// cursor row with Enter, stays in move mode and sends nothing.
#[test]
fn items_manual_move_picks_and_inserts_at_the_cursor_row() {
    use kuluu_render::hud::item_detail::{ItemMenuFocus, SortOptionId};
    use kuluu_render::hud::menu::{DynamicMenuAction, DynamicMenuRow};
    let mut harness = Harness::new();
    harness.dynamic.rows = [5u8, 3, 4, 2]
        .into_iter()
        .map(|index| DynamicMenuRow {
            label: format!("#{index}"),
            action: DynamicMenuAction::OpenItemAction {
                container: 0,
                index,
                item_no: 4096,
            },
        })
        .collect();
    harness.item_menu_focus = ItemMenuFocus::Move { picked: None };
    let mut world = marker_world();
    let mut stack = MenuStack::root();
    stack.push(MenuKind::Items);
    let mut press = |harness: &mut Harness, stack: &mut MenuStack, key: Key, code| {
        harness.key(&key, code, stack, world.resource_mut::<MapMarkers>())
    };

    press(&mut harness, &mut stack, Key::Enter, KeyCode::Enter);
    assert_eq!(
        harness.item_menu_focus,
        ItemMenuFocus::Move { picked: Some(5) }
    );
    press(&mut harness, &mut stack, Key::ArrowDown, KeyCode::ArrowDown);
    press(&mut harness, &mut stack, Key::ArrowDown, KeyCode::ArrowDown);
    press(&mut harness, &mut stack, Key::Enter, KeyCode::Enter);
    assert_eq!(harness.sort_options.order, [3, 4, 5, 2]);
    assert_eq!(
        harness.item_menu_focus,
        ItemMenuFocus::Move { picked: None }
    );
    assert_eq!(stack.current().unwrap().cursor, 2);
    assert!(harness._cmd_rx.try_recv().is_err(), "a move sends nothing");

    press(&mut harness, &mut stack, Key::Escape, KeyCode::Escape);
    assert_eq!(
        harness.item_menu_focus,
        ItemMenuFocus::Sort(SortOptionId::Manual)
    );
}

/// Enter on a dim Items row opens nothing. The worn item beside it opens its menu.
#[test]
fn a_dim_items_row_opens_no_item_menu() {
    const NO_DROP: u8 = ffxi_proto::decode::lock_flg::NO_DROP;
    const NO_SELECT: u8 = ffxi_proto::decode::lock_flg::NO_SELECT;
    for (lock_flg, opens) in [(NO_DROP, true), (NO_SELECT, false)] {
        let mut harness = Harness::new();
        let snap = &mut harness.scene_state.snapshot;
        snap.containers = vec![kuluu_snapshot::ContainerView {
            id: 0,
            capacity: 30,
            items: vec![kuluu_snapshot::InventoryItem {
                container: 0,
                index: 5,
                item_no: 14117,
                quantity: 1,
                locked: true,
                unselectable: false,
                lock_flg,
                charges_remaining: None,
                next_use_vana_ts: None,
                use_delay_end_vana_ts: None,
                ready: None,
                bazaar_price: 0,
            }],
        }];
        harness.dynamic.rows = vec![kuluu_render::hud::menu::DynamicMenuRow {
            label: "row".to_string(),
            action: kuluu_render::hud::menu::DynamicMenuAction::OpenItemAction {
                container: 0,
                index: 5,
                item_no: 14117,
            },
        }];
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Items);
        let mut world = marker_world();
        harness.key(
            &Key::Enter,
            KeyCode::Enter,
            &mut stack,
            world.resource_mut::<MapMarkers>(),
        );
        let level = stack.current().unwrap().kind;
        assert_eq!(level != MenuKind::Items, opens, "lock flag {lock_flg}");
    }
}

/// Items > an equipped item > Drop opens no confirm and sends nothing
/// (docs/equipped-item-drop-paired-observations-implement-084c-w53-20261224.json);
/// an unlocked slot opens the confirm with the cursor on No.
#[test]
fn drop_opens_the_confirm_only_for_an_unlocked_slot() {
    for locked in [true, false] {
        let mut harness = Harness::new();
        let snap = &mut harness.scene_state.snapshot;
        snap.containers = vec![kuluu_snapshot::ContainerView {
            id: 0,
            capacity: 30,
            items: vec![kuluu_snapshot::InventoryItem {
                container: 0,
                index: 5,
                item_no: 14117,
                quantity: 1,
                locked,
                unselectable: false,
                lock_flg: 0,
                charges_remaining: None,
                next_use_vana_ts: None,
                use_delay_end_vana_ts: None,
                ready: None,
                bazaar_price: 0,
            }],
        }];
        harness.dynamic.rows = kuluu_render::hud::menu::item_action_rows(snap, 0, 5, 14117);
        let drop_row = harness
            .dynamic
            .rows
            .iter()
            .position(|row| row.label == kuluu_render::hud::menu::ITEM_ACTION_DROP)
            .expect("Drop is listed for a locked and an unlocked slot");
        let item_menu = MenuKind::ItemAction {
            container: 0,
            index: 5,
            item_no: 14117,
        };
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Items);
        stack.push(item_menu);
        stack.current_mut().unwrap().cursor = drop_row;
        let mut world = marker_world();
        let next = harness.key(
            &Key::Enter,
            KeyCode::Enter,
            &mut stack,
            world.resource_mut::<MapMarkers>(),
        );
        assert!(next.is_none(), "locked {locked}: {next:?}");
        let level = stack.current().map(|level| (level.kind, level.cursor));
        if locked {
            assert_eq!(level, Some((item_menu, drop_row)));
        } else {
            assert_eq!(
                level,
                Some((
                    MenuKind::ItemDropConfirm {
                        container: 0,
                        index: 5,
                        item_no: 14117,
                        quantity: 1,
                    },
                    kuluu_render::hud::menu::DROP_CONFIRM_DEFAULT,
                ))
            );
        }
        assert!(harness._cmd_rx.try_recv().is_err(), "locked {locked}");
    }
}

/// Items > Potion > Use: the target step remembers the Items list. The
/// confirm sends the use and returns to that list with its cursor. After a
/// zone change the confirm returns to the world instead.
#[test]
fn item_use_from_the_items_window_returns_to_its_list() {
    const SELF: u32 = 0x0100_0001;
    let mut harness = Harness::new();
    let snap = &mut harness.scene_state.snapshot;
    snap.stage = kuluu_snapshot::Stage::InZone;
    snap.self_char_id = Some(SELF);
    snap.zone_generation = 4;
    let mut me = crate::view_native::text_input::sub_target_pick_tests::ent(
        SELF,
        kuluu_snapshot::EntityKind::Pc,
        0.0,
    );
    me.act_index = 1026;
    snap.entities = vec![me];
    snap.containers = vec![kuluu_snapshot::ContainerView {
        id: 0,
        capacity: 30,
        items: vec![kuluu_snapshot::InventoryItem {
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
    harness.dynamic.rows = kuluu_render::hud::menu::item_action_rows(snap, 0, 5, 4112);
    let mut stack = MenuStack::root();
    stack.push(MenuKind::Items);
    stack.current_mut().unwrap().cursor = 3;
    stack.push(MenuKind::ItemAction {
        container: 0,
        index: 5,
        item_no: 4112,
    });
    let mut world = marker_world();
    let next = harness.key(
        &Key::Enter,
        KeyCode::Enter,
        &mut stack,
        world.resource_mut::<MapMarkers>(),
    );
    let Some(InputMode::SubTarget(mut picker)) = next else {
        panic!("Use opens the target step: {next:?}");
    };
    let origin = picker.item_origin.clone().expect("the Items list origin");
    assert_eq!(
        origin
            .list
            .current()
            .map(|level| (level.kind, level.cursor)),
        Some((MenuKind::Items, 3))
    );
    assert_eq!(picker.candidate, Some(SELF));
    let mut after_zone = picker.clone();
    let mut in_fight = picker.clone();

    let entities = harness.scene_state.snapshot.entities.clone();
    let mut target = Target::default();
    let next = handle_sub_target_key(
        &Key::Enter,
        &harness.bindings,
        &mut picker,
        &mut harness.scene_state,
        &entities,
        &harness.cmd_tx,
        Some(&crate::view_native::slash_commands::ItemSubmissionBoundary::default()),
        &mut target,
        &mut false,
    );
    let Some(InputMode::Menu(list)) = next else {
        panic!("the confirm returns to the Items list: {next:?}");
    };
    assert_eq!(
        target.id,
        Some(SELF),
        "the pick stays the target on the Items list"
    );
    assert_eq!(
        list.current().map(|level| (level.kind, level.cursor)),
        Some((MenuKind::Items, 3))
    );
    assert!(picker.item_origin.is_none(), "the confirm takes the origin");
    assert!(matches!(
        harness._cmd_rx.try_recv(),
        Ok(AgentCommand::UseItem {
            container: 0,
            slot: 5,
            item_no: 4112,
            target_id: SELF,
            ..
        })
    ));

    // In a fight the use leaves the enemy selected.
    const ENEMY: u32 = 0x0200_0001;
    harness.scene_state.snapshot.self_server_status = ffxi_proto::decode::animation::ATTACK;
    let mut target = Target { id: Some(ENEMY) };
    let next = handle_sub_target_key(
        &Key::Enter,
        &harness.bindings,
        &mut in_fight,
        &mut harness.scene_state,
        &entities,
        &harness.cmd_tx,
        Some(&crate::view_native::slash_commands::ItemSubmissionBoundary::default()),
        &mut target,
        &mut false,
    );
    assert!(matches!(next, Some(InputMode::Menu(_))), "{next:?}");
    assert_eq!(target.id, Some(ENEMY));
    assert!(harness._cmd_rx.try_recv().is_ok());
    harness.scene_state.snapshot.self_server_status = 0;

    harness.scene_state.snapshot.zone_generation += 1;
    let next = handle_sub_target_key(
        &Key::Enter,
        &harness.bindings,
        &mut after_zone,
        &mut harness.scene_state,
        &entities,
        &harness.cmd_tx,
        None,
        &mut Target::default(),
        &mut false,
    );
    assert!(matches!(next, Some(InputMode::World)), "{next:?}");
}

/// Reference frames 40-47: Escape from a key item detail returns to the list
/// with its cursor kept. KeyItemsMenuPlugin opens the prompt and the detail
/// (key_items_menu::tests).
#[test]
fn escape_from_a_key_item_detail_keeps_the_list_cursor() {
    let mut harness = Harness::new();
    let mut world = marker_world();
    let mut stack = MenuStack::root();
    stack.push(MenuKind::KeyItems { section: Some(1) });
    stack.current_mut().unwrap().cursor = 1;
    stack.push(MenuKind::KeyItemDetail { id: 1738 });
    harness.key(
        &Key::Escape,
        KeyCode::Escape,
        &mut stack,
        world.resource_mut::<MapMarkers>(),
    );
    assert_eq!(
        stack.current().unwrap().kind,
        MenuKind::KeyItems { section: Some(1) }
    );
    assert_eq!(stack.current().unwrap().cursor, 1, "list cursor kept");
    assert!(harness._cmd_rx.try_recv().is_err(), "nothing is sent");
}

#[test]
fn the_solo_party_rows_send_nothing() {
    use kuluu_render::hud::party_menu::PartyRole;
    let mut harness = Harness::new();
    let mut world = marker_world();
    let mut stack = MenuStack::root();
    stack.current_mut().unwrap().cursor = 6;
    harness.key(
        &Key::Enter,
        KeyCode::Enter,
        &mut stack,
        world.resource_mut::<MapMarkers>(),
    );
    assert_eq!(
        stack.current().unwrap().kind,
        MenuKind::Party(PartyRole::Solo)
    );
    assert_eq!(stack.current().unwrap().cursor, 0, "opens on Seek Party");
    for _ in 0..PartyRole::Solo.rows().len() {
        harness.key(
            &Key::Enter,
            KeyCode::Enter,
            &mut stack,
            world.resource_mut::<MapMarkers>(),
        );
        assert_eq!(
            stack.current().unwrap().kind,
            MenuKind::Party(PartyRole::Solo),
            "rows stay inert"
        );
        harness.key(
            &Key::ArrowDown,
            KeyCode::ArrowDown,
            &mut stack,
            world.resource_mut::<MapMarkers>(),
        );
    }
    assert_eq!(
        stack.current().unwrap().cursor,
        0,
        "Down wraps to Seek Party"
    );
    assert!(
        harness._cmd_rx.try_recv().is_err(),
        "no party command is sent"
    );
    harness.key(
        &Key::Escape,
        KeyCode::Escape,
        &mut stack,
        world.resource_mut::<MapMarkers>(),
    );
    assert_eq!(stack.current().unwrap().kind, MenuKind::Root);
    assert_eq!(stack.current().unwrap().cursor, 6, "back on Party");
}

#[test]
fn a_dim_party_row_does_nothing_on_enter() {
    use kuluu_render::hud::party_menu::PartyRole;
    let mut harness = Harness::new();
    let mut world = marker_world();
    for row in [5, 8, 10] {
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Party(PartyRole::LeaderAlone));
        stack.current_mut().unwrap().cursor = row;
        harness.key(
            &Key::Enter,
            KeyCode::Enter,
            &mut stack,
            world.resource_mut::<MapMarkers>(),
        );
        assert_eq!(stack.party_request, None, "row {row}");
        assert!(stack.party_pick.is_none());
        assert_eq!(
            stack.current().unwrap().kind,
            MenuKind::Party(PartyRole::LeaderAlone)
        );
    }
    assert!(harness.scene_state.local_toasts.is_empty(), "no chat line");
    assert!(harness._cmd_rx.try_recv().is_err());
}

#[test]
fn search_opens_the_observed_rows_and_sends_nothing() {
    let mut harness = Harness::new();
    let mut world = marker_world();
    let mut stack = MenuStack::root();
    stack.current_mut().unwrap().cursor = 8;
    harness.key(
        &Key::Enter,
        KeyCode::Enter,
        &mut stack,
        world.resource_mut::<MapMarkers>(),
    );
    assert_eq!(stack.current().unwrap().kind, MenuKind::Search);
    harness.key(
        &Key::ArrowUp,
        KeyCode::ArrowUp,
        &mut stack,
        world.resource_mut::<MapMarkers>(),
    );
    assert_eq!(
        stack.current().unwrap().cursor,
        16,
        "Up wraps to Edit Comment"
    );
    harness.key(
        &Key::Enter,
        KeyCode::Enter,
        &mut stack,
        world.resource_mut::<MapMarkers>(),
    );
    assert_eq!(
        stack.current().unwrap().kind,
        MenuKind::Search,
        "rows stay inert"
    );
    assert!(
        harness._cmd_rx.try_recv().is_err(),
        "no search request is sent"
    );
    harness.key(
        &Key::Escape,
        KeyCode::Escape,
        &mut stack,
        world.resource_mut::<MapMarkers>(),
    );
    assert_eq!(stack.current().unwrap().cursor, 8, "back on Search");
}

/// In the Currencies
/// lists Up and Down wrap and Escape returns to Status on the opened row.
/// StatusMenuPlugin opens the lists and keeps Enter inert there
/// (status_menu::tests).
#[test]
fn currency_lists_wrap_and_escape_returns_to_status() {
    use kuluu_render::hud::status_panel::{StatusEntryKind, STATUS_ENTRIES};
    let mut harness = Harness::new();
    let mut world = marker_world();
    for (kind, page, rows) in [
        (StatusEntryKind::Currencies, 1, 99),
        (StatusEntryKind::Currencies2, 2, 97),
    ] {
        let row = STATUS_ENTRIES.iter().position(|e| e.kind == kind).unwrap();
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Status);
        stack.current_mut().unwrap().cursor = row;
        stack.push(MenuKind::Currencies { page });
        harness.key(
            &Key::ArrowUp,
            KeyCode::ArrowUp,
            &mut stack,
            world.resource_mut::<MapMarkers>(),
        );
        assert_eq!(
            stack.current().unwrap().cursor,
            rows - 1,
            "Up wraps to the last row"
        );
        harness.key(
            &Key::ArrowDown,
            KeyCode::ArrowDown,
            &mut stack,
            world.resource_mut::<MapMarkers>(),
        );
        assert_eq!(stack.current().unwrap().cursor, 0, "Down wraps to the top");
        harness.key(
            &Key::Escape,
            KeyCode::Escape,
            &mut stack,
            world.resource_mut::<MapMarkers>(),
        );
        assert_eq!(stack.current().unwrap().kind, MenuKind::Status);
        assert_eq!(stack.current().unwrap().cursor, row);
    }
    assert!(harness.scene_state.local_toasts.is_empty(), "no chat line");
}

/// Left and Right move the Currencies cursor by one window of rows.
#[test]
fn currency_lists_page_by_the_window() {
    let mut harness = Harness::new();
    let mut world = marker_world();
    for (page, rows) in [(1, 99), (2, 97)] {
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Status);
        stack.push(MenuKind::Currencies { page });
        let mut press = |stack: &mut MenuStack, key: Key, code: KeyCode| {
            harness.key(&key, code, stack, world.resource_mut::<MapMarkers>());
            stack.current().unwrap().cursor
        };
        for step in 1..=6 {
            let row = press(&mut stack, Key::ArrowRight, KeyCode::ArrowRight);
            assert_eq!(row, step * 8);
        }
        for _ in 0..4 {
            press(&mut stack, Key::ArrowDown, KeyCode::ArrowDown);
        }
        let row = press(&mut stack, Key::ArrowLeft, KeyCode::ArrowLeft);
        assert_eq!(row, 44);
        for _ in 0..20 {
            press(&mut stack, Key::ArrowRight, KeyCode::ArrowRight);
        }
        assert_eq!(stack.current().unwrap().cursor, rows - 1);
        for _ in 0..20 {
            press(&mut stack, Key::ArrowLeft, KeyCode::ArrowLeft);
        }
        assert_eq!(stack.current().unwrap().cursor, 0);
    }
}

/// kuluu-next-rmo.1: root Config opens the observed category list, which
/// wraps; original categories stay inert, Advanced opens the native
/// settings page, and Escape walks back to root on Config.
#[test]
fn config_opens_the_observed_categories_and_advanced_holds_settings() {
    let mut harness = Harness::new();
    let mut world = marker_world();
    let mut stack = MenuStack::root();
    let dynamic = kuluu_render::hud::menu::DynamicMenu::default();
    let config_row = (0..kuluu_render::hud::menu::entry_count(MenuKind::Root, &dynamic, false))
        .find(|&i| kuluu_render::hud::menu::entry_label(MenuKind::Root, i, &dynamic) == "Config")
        .unwrap();
    stack.current_mut().unwrap().cursor = config_row;
    let mut key = |harness: &mut Harness, stack: &mut MenuStack, k: Key, code: KeyCode| {
        harness.key(&k, code, stack, world.resource_mut::<MapMarkers>());
    };
    let top = |stack: &MenuStack| {
        let level = stack.current().unwrap();
        (level.kind, level.cursor)
    };
    key(&mut harness, &mut stack, Key::Enter, KeyCode::Enter);
    assert_eq!(top(&stack), (MenuKind::ConfigCategories, 0));
    key(&mut harness, &mut stack, Key::Enter, KeyCode::Enter);
    assert_eq!(
        top(&stack),
        (MenuKind::ConfigCategories, 0),
        "Gameplay is inert"
    );
    key(&mut harness, &mut stack, Key::ArrowUp, KeyCode::ArrowUp);
    assert_eq!(
        top(&stack),
        (MenuKind::ConfigCategories, 13),
        "Up wraps to Advanced"
    );
    key(&mut harness, &mut stack, Key::Enter, KeyCode::Enter);
    assert_eq!(top(&stack).0, MenuKind::Config);
    key(&mut harness, &mut stack, Key::Escape, KeyCode::Escape);
    assert_eq!(top(&stack), (MenuKind::ConfigCategories, 13));
    key(&mut harness, &mut stack, Key::ArrowDown, KeyCode::ArrowDown);
    assert_eq!(
        top(&stack),
        (MenuKind::ConfigCategories, 0),
        "Down wraps to Gameplay"
    );
    key(&mut harness, &mut stack, Key::Escape, KeyCode::Escape);
    assert_eq!(top(&stack), (MenuKind::Root, config_row));
}

/// kuluu-next-awa: Macros opens the shell, the book list pages and wraps, a book opens its inert
/// Options, and Escape walks back one level at a time.
#[test]
fn macros_open_the_observed_book_shell_and_send_nothing() {
    let mut harness = Harness::new();
    let mut world = marker_world();
    let mut stack = MenuStack::root();
    stack.current_mut().unwrap().cursor = 17;
    let mut key = |harness: &mut Harness, stack: &mut MenuStack, k: Key, code: KeyCode| {
        harness.key(&k, code, stack, world.resource_mut::<MapMarkers>());
    };
    let top = |stack: &MenuStack| {
        let level = stack.current().unwrap();
        (level.kind, level.cursor)
    };
    key(&mut harness, &mut stack, Key::Enter, KeyCode::Enter);
    assert_eq!(top(&stack), (MenuKind::Macros, 0));
    key(&mut harness, &mut stack, Key::Enter, KeyCode::Enter);
    assert_eq!(top(&stack), (MenuKind::MacroBooks { page: 0 }, 0));
    key(&mut harness, &mut stack, Key::ArrowUp, KeyCode::ArrowUp);
    assert_eq!(
        top(&stack),
        (MenuKind::MacroBooks { page: 0 }, 19),
        "Up wraps in the page"
    );
    key(
        &mut harness,
        &mut stack,
        Key::ArrowRight,
        KeyCode::ArrowRight,
    );
    assert_eq!(
        top(&stack),
        (MenuKind::MacroBooks { page: 1 }, 19),
        "Right keeps the row"
    );
    key(
        &mut harness,
        &mut stack,
        Key::ArrowRight,
        KeyCode::ArrowRight,
    );
    assert_eq!(
        top(&stack),
        (MenuKind::MacroBooks { page: 0 }, 19),
        "pages wrap"
    );
    key(&mut harness, &mut stack, Key::ArrowLeft, KeyCode::ArrowLeft);
    // MacroEditingPlugin owns confirm on the lists; the shared menu only moves
    // the cursor in the Options it opens.
    stack.push(MenuKind::MacroBookOptions { book: 39 });
    for _ in 0..5 {
        key(&mut harness, &mut stack, Key::ArrowDown, KeyCode::ArrowDown);
    }
    assert_eq!(
        top(&stack),
        (MenuKind::MacroBookOptions { book: 39 }, 0),
        "five options wrap"
    );
    assert!(harness._cmd_rx.try_recv().is_err(), "nothing is sent");
    key(&mut harness, &mut stack, Key::Escape, KeyCode::Escape);
    assert_eq!(top(&stack), (MenuKind::MacroBooks { page: 1 }, 19));
    key(&mut harness, &mut stack, Key::Escape, KeyCode::Escape);
    assert_eq!(top(&stack), (MenuKind::Macros, 0));
    key(&mut harness, &mut stack, Key::Escape, KeyCode::Escape);
    assert_eq!(top(&stack), (MenuKind::Root, 17), "back on Macros");
}

/// Edit Equip. Set: ten pages wrap both ways. The generic menu keys send
/// nothing on a set row.
#[test]
fn equip_sets_page_through_ten_pages() {
    let mut harness = Harness::new();
    let mut world = marker_world();
    let mut stack = MenuStack::root();
    stack.push(MenuKind::Macros);
    stack.current_mut().unwrap().cursor = 1;
    let mut key = |harness: &mut Harness, stack: &mut MenuStack, k: Key, code: KeyCode| {
        harness.key(&k, code, stack, world.resource_mut::<MapMarkers>());
    };
    key(&mut harness, &mut stack, Key::Enter, KeyCode::Enter);
    assert_eq!(
        stack.current().unwrap().kind,
        MenuKind::EquipSets { page: 0 }
    );
    key(&mut harness, &mut stack, Key::ArrowLeft, KeyCode::ArrowLeft);
    assert_eq!(
        stack.current().unwrap().kind,
        MenuKind::EquipSets { page: 9 }
    );
    // EquipmentSetPlugin opens the set's Options
    // (equip_sets::tests::a_set_row_opens_its_options_and_edit_opens_the_grid).
    key(&mut harness, &mut stack, Key::Enter, KeyCode::Enter);
    assert!(harness._cmd_rx.try_recv().is_err(), "Edit sends nothing");
}

/// kuluu-next-zdd.4: Escape from a section returns to the categories with
/// the cursor kept. KeyItemsMenuPlugin opens the section.
#[test]
fn escape_from_a_key_item_section_keeps_the_category_cursor() {
    let mut harness = Harness::new();
    let mut world = marker_world();
    let mut stack = MenuStack::root();
    stack.push(MenuKind::KeyItemCategories);
    stack.current_mut().unwrap().cursor = 1;
    stack.push(MenuKind::KeyItems { section: Some(1) });
    harness.key(
        &Key::Escape,
        KeyCode::Escape,
        &mut stack,
        world.resource_mut::<MapMarkers>(),
    );
    assert_eq!(stack.current().unwrap().kind, MenuKind::KeyItemCategories);
    assert_eq!(stack.current().unwrap().cursor, 1);
}

#[test]
fn root_input_uses_selected_model_for_paging_and_enhanced_activation() {
    use kuluu_render::hud::command_menu::{
        CommandMenuModelPlugin, CommandMenuPlugins, CommandMenuProfile,
    };
    for profile in [CommandMenuProfile::Baseline, CommandMenuProfile::Enhanced] {
        let mut app = App::new();
        app.add_plugins(
            CommandMenuPlugins
                .build()
                .set(CommandMenuModelPlugin { profile }),
        );
        let mut harness = Harness::new();
        harness.dynamic = app
            .world()
            .resource::<kuluu_render::hud::menu::DynamicMenu>()
            .clone();
        let mut world = marker_world();
        let mut stack = MenuStack::root();
        stack.current_mut().unwrap().cursor = 8;
        harness.key(
            &Key::ArrowRight,
            KeyCode::ArrowRight,
            &mut stack,
            world.resource_mut::<MapMarkers>(),
        );
        assert_eq!(stack.current().unwrap().cursor, 20);
        assert_eq!(
            kuluu_render::hud::menu::entry_label(MenuKind::Root, 20, &harness.dynamic),
            "Current Time"
        );
        harness.key(
            &Key::ArrowLeft,
            KeyCode::ArrowLeft,
            &mut stack,
            world.resource_mut::<MapMarkers>(),
        );
        assert_eq!(stack.current().unwrap().cursor, 8);
        if profile == CommandMenuProfile::Enhanced {
            stack.push(MenuKind::ConfigCategories);
            stack.current_mut().unwrap().cursor = kuluu_render::hud::menu::entries_for(
                MenuKind::ConfigCategories,
                false,
                &harness.dynamic,
            )
            .iter()
            .position(|label| *label == "Graphics")
            .unwrap();
            harness.key(
                &Key::Enter,
                KeyCode::Enter,
                &mut stack,
                world.resource_mut::<MapMarkers>(),
            );
            assert_eq!(stack.current().unwrap().kind, MenuKind::Graphics);
        } else {
            assert_eq!(
                kuluu_render::hud::menu::entry_count(MenuKind::Root, &harness.dynamic, false),
                24
            );
        }
        assert!(harness._cmd_rx.try_recv().is_err());
    }
}

#[test]
fn disabled_root_entries_leave_menu_and_commands_unchanged() {
    use kuluu_render::hud::menu::{root_entries, root_entry_disabled};
    for (cursor, label) in root_entries().iter().enumerate() {
        if !root_entry_disabled(label) {
            continue;
        }
        let mut harness = Harness::new();
        let mut world = marker_world();
        let mut stack = MenuStack::root();
        stack.current_mut().unwrap().cursor = cursor;
        let result = harness.key(
            &Key::Enter,
            KeyCode::Enter,
            &mut stack,
            world.resource_mut::<MapMarkers>(),
        );
        assert!(result.is_none(), "{label}");
        assert_eq!(stack.levels.len(), 1, "{label}");
        assert_eq!(stack.current().unwrap().cursor, cursor, "{label}");
        assert!(harness._cmd_rx.try_recv().is_err(), "{label}");
    }
}

/// Row 0 of Config is the "Interface" section header, so the cursor
/// settles onto the first selectable row below it.
#[test]
fn config_keys_cycle_radar_and_open_controls_without_changing_bindings() {
    use kuluu_render::graphics_settings::config_rows;
    use kuluu_render::graphics_settings::{MenuAction, MenuRow};
    use kuluu_render::hud::menu::settle_cursor;
    use kuluu_render::MinimapRadar;
    let mut harness = Harness::new();
    let mut world = marker_world();
    let mut stack = MenuStack::root();
    stack.push(MenuKind::Config);
    let minimap_slot = settle_cursor(MenuKind::Config, false, 0, true);
    stack.current_mut().unwrap().cursor = minimap_slot;
    for (key, code, expected) in [
        (Key::ArrowRight, KeyCode::ArrowRight, MinimapRadar::Enhanced),
        (Key::ArrowLeft, KeyCode::ArrowLeft, MinimapRadar::Vanilla),
        (Key::Enter, KeyCode::Enter, MinimapRadar::Enhanced),
    ] {
        harness.key(&key, code, &mut stack, world.resource_mut::<MapMarkers>());
        assert_eq!(
            harness
                .settings
                .resource::<kuluu_render::HudSettings>()
                .minimap_radar,
            expected
        );
        assert_eq!(stack.current().unwrap().cursor, minimap_slot);
        assert_eq!(stack.current().unwrap().kind, MenuKind::Config);
    }
    let controls_slot = config_rows()
        .iter()
        .position(|r| *r == MenuRow::Action(MenuAction::Controls))
        .expect("Controls row");
    stack.current_mut().unwrap().cursor = controls_slot;
    harness.key(
        &Key::Enter,
        KeyCode::Enter,
        &mut stack,
        world.resource_mut::<MapMarkers>(),
    );
    assert_eq!(stack.current().unwrap().kind, MenuKind::Controls);
    // Show current bindings lists them and keeps the Controls list open.
    let show = (0..8)
        .find(|&i| {
            kuluu_render::hud::menu::entry_label(MenuKind::Controls, i, &harness.dynamic)
                == "Show current bindings"
        })
        .expect("Show current bindings row");
    stack.current_mut().unwrap().cursor = show;
    let next = harness.key(
        &Key::Enter,
        KeyCode::Enter,
        &mut stack,
        world.resource_mut::<MapMarkers>(),
    );
    assert!(next.is_none());
    assert_eq!(stack.current().unwrap().kind, MenuKind::Controls);
}

/// Config categories: the port's Advanced row opens the native settings
/// list, and Gamepad opens nothing and prints nothing
/// (docs/config-page-observations.md).
#[test]
fn config_categories_route_advanced_and_an_inert_gamepad_row() {
    let mut harness = Harness::new();
    let mut world = marker_world();
    let row = |harness: &Harness, label: &str| {
        (0..32)
            .find(|&i| {
                kuluu_render::hud::menu::entry_label(
                    MenuKind::ConfigCategories,
                    i,
                    &harness.dynamic,
                ) == label
            })
            .unwrap_or_else(|| panic!("{label} row"))
    };
    for (label, opens) in [
        (
            kuluu_render::hud::menu::CONFIG_ADVANCED,
            Some(MenuKind::Config),
        ),
        ("Gamepad", None),
    ] {
        let mut stack = MenuStack::root();
        stack.push(MenuKind::ConfigCategories);
        stack.current_mut().unwrap().cursor = row(&harness, label);
        harness.key(
            &Key::Enter,
            KeyCode::Enter,
            &mut stack,
            world.resource_mut::<MapMarkers>(),
        );
        assert_eq!(
            stack.current().unwrap().kind,
            opens.unwrap_or(MenuKind::ConfigCategories),
            "{label}"
        );
    }
    assert!(harness.scene_state.local_toasts.is_empty(), "no chat line");
}

/// kuluu-ce6z: the cursor is read from `stack.current()`, so writes must go
/// to `current_mut()` too. With `active_pane = Pane::Left` on a depth-2
/// stack, `active_level_mut()` resolves to the PARENT level and a NavDown
/// computed from the top level's state would corrupt the parent's cursor.
#[test]
fn nav_down_writes_the_level_it_read_even_with_left_pane_active() {
    const PARENT_CURSOR_SENTINEL: usize = 3;
    let mut harness = Harness::new();
    let mut world = marker_world();
    let mut stack = MenuStack::root();
    stack.push(MenuKind::Config);
    stack.levels[0].cursor = PARENT_CURSOR_SENTINEL;
    stack.active_pane = Pane::Left;

    let markers = world.resource_mut::<MapMarkers>();
    harness.key(&Key::ArrowDown, KeyCode::ArrowDown, &mut stack, markers);

    assert_eq!(stack.levels[1].cursor, 1, "top level cursor advances");
    assert_eq!(
        stack.levels[0].cursor, PARENT_CURSOR_SENTINEL,
        "parent level cursor is untouched"
    );
    assert_eq!(stack.active_pane, Pane::Left, "pane not altered by nav");
}

/// kuluu-df0x: navigating a non-Map menu must not flag MapMarkers changed
/// (marker_store::persist_markers rewrites markers.json on is_changed).
#[test]
fn non_map_menu_key_does_not_flag_markers_changed() {
    let mut harness = Harness::new();
    let mut world = marker_world();
    let mut stack = MenuStack::root();

    let markers = world.resource_mut::<MapMarkers>();
    harness.key(&Key::ArrowDown, KeyCode::ArrowDown, &mut stack, markers);

    assert!(
        !world.is_resource_changed::<MapMarkers>(),
        "menu navigation must not dirty MapMarkers"
    );
}

#[test]
fn print_pos_reports_to_the_debug_channel() {
    use kuluu_render::hud::menu::DEBUG_PRINT_POS;
    let mut hud_panels = kuluu_render::hud::HudPanels::default();
    let mut net_status = kuluu_render::hud::network_status::NetStatusVisible(false);
    let mut audio_mute = kuluu_render::audio::AudioMuteState::default();
    let mut scene_state = SceneState::default();
    let mut clock = kuluu_render::vana_time::VanaClock::default();
    toggle_debug_panel(
        DEBUG_PRINT_POS,
        &mut hud_panels,
        &mut net_status,
        &mut audio_mute,
        &mut clock,
        kuluu_snapshot::Vec3 {
            x: 1.0,
            y: 2.0,
            z: 3.0,
        },
        &mut scene_state,
    );
    let toasts: Vec<_> = scene_state
        .local_toasts
        .iter()
        .map(|l| (l.text.as_str(), l.channel))
        .collect();
    assert_eq!(
        toasts,
        vec![(
            "[debug] pos: x=1.000 y=2.000 z=3.000",
            kuluu_snapshot::ChatChannel::Debug
        )]
    );
}

/// The clock is the only truth for the Force_18 row: activation freezes
/// with a debug-row origin (taking over another owner's hold), deactivation
/// thaws, and `VanaClock::debug_hold_active` alone drives the row.
#[test]
fn force_18_row_reads_and_writes_only_the_clock() {
    use kuluu_render::hud::menu::DEBUG_FORCE_18;
    use kuluu_render::vana_time::{ClockHoldOrigin, VanaClock};
    let mut hud_panels = kuluu_render::hud::HudPanels::default();
    let mut net_status = kuluu_render::hud::network_status::NetStatusVisible(false);
    let mut audio_mute = kuluu_render::audio::AudioMuteState::default();
    let mut scene_state = SceneState::default();
    let self_pos = kuluu_snapshot::Vec3::default();
    let mut clock = VanaClock::default();

    toggle_debug_panel(
        DEBUG_FORCE_18,
        &mut hud_panels,
        &mut net_status,
        &mut audio_mute,
        &mut clock,
        self_pos,
        &mut scene_state,
    );
    assert!(clock.is_frozen());
    assert_eq!(clock.hold_origin(), Some(ClockHoldOrigin::DebugRow));

    toggle_debug_panel(
        DEBUG_FORCE_18,
        &mut hud_panels,
        &mut net_status,
        &mut audio_mute,
        &mut clock,
        self_pos,
        &mut scene_state,
    );
    assert!(!clock.is_frozen());
    assert_eq!(clock.hold_origin(), None);

    // A foreign hold reads as off and is taken over; toggling then thaws.
    clock.freeze(ClockHoldOrigin::Cutscene);
    assert!(!clock.debug_hold_active());
    toggle_debug_panel(
        DEBUG_FORCE_18,
        &mut hud_panels,
        &mut net_status,
        &mut audio_mute,
        &mut clock,
        self_pos,
        &mut scene_state,
    );
    assert_eq!(clock.hold_origin(), Some(ClockHoldOrigin::DebugRow));
    toggle_debug_panel(
        DEBUG_FORCE_18,
        &mut hud_panels,
        &mut net_status,
        &mut audio_mute,
        &mut clock,
        self_pos,
        &mut scene_state,
    );
    assert!(!clock.is_frozen());
}

#[test]
fn placing_a_marker_flags_markers_changed() {
    const ZONE: u16 = 231;
    let mut harness = Harness::new();
    let mut world = marker_world();
    let mut stack = MenuStack::root();
    stack.push(MenuKind::Map);
    stack.take_absorb_open_minus();

    harness.scene_state.snapshot.zone_id = Some(ZONE);
    harness.map_state.mode = MapSubMode::Markers;
    harness.map_state.map_cursor = Some(bevy::math::Vec2::splat(0.5));
    harness.map_state.marker_entry = Some("Camp".into());
    harness.map_view.visible_aabb = Some(MinimapAabb {
        min: bevy::math::Vec2::new(-100.0, -100.0),
        max: bevy::math::Vec2::new(100.0, 100.0),
    });

    let markers = world.resource_mut::<MapMarkers>();
    harness.key(&Key::Enter, KeyCode::Enter, &mut stack, markers);

    assert!(
        world.is_resource_changed::<MapMarkers>(),
        "confirming a named marker must dirty MapMarkers so it persists"
    );
    let markers = world.resource::<MapMarkers>();
    assert_eq!(markers.for_zone(ZONE).len(), 1);
    assert_eq!(markers.for_zone(ZONE)[0].label, "Camp");
}

/// The Change Map keys step Current Area, region, area and floor, and the
/// map each choice shows has a DLL record. Gated on a retail install
/// (self-skips).
#[test]
fn change_map_keys_step_region_area_then_choose_a_dll_map() {
    const WINDURST_WATERS: u16 = 238;
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let Ok(dll) = ffxi_dat::main_dll::MainDll::load(root.root()) else {
        return;
    };

    let mut harness = Harness::new();
    harness.change_map_catalog = ChangeMapCatalog::from_dll(&dll).with_names(&root);
    let mut world = marker_world();
    let mut stack = MenuStack::root();
    stack.push(MenuKind::Map);
    stack.take_absorb_open_minus();

    harness.scene_state.snapshot.zone_id = Some(WINDURST_WATERS);
    harness.scene_state.snapshot.key_items = (0..0x1000).collect();
    harness.map_state.mode = MapSubMode::ChangeMap;
    harness.map_state.command_cursor = 2;

    // Down to San d'Oria, then into it and on to its first area.
    let markers = world.resource_mut::<MapMarkers>();
    harness.key(&Key::ArrowDown, KeyCode::ArrowDown, &mut stack, markers);
    for _ in 0..2 {
        let markers = world.resource_mut::<MapMarkers>();
        harness.key(&Key::Enter, KeyCode::Enter, &mut stack, markers);
        if harness.map_state.viewed.is_some() {
            break;
        }
    }
    let viewed = harness.map_state.viewed.expect("an area was chosen");
    assert_eq!(viewed, (230, 0), "Southern San d'Oria is the first area");
    assert!(dll.zone_maps(viewed.0).get(usize::from(viewed.1)).is_some());
    assert_eq!(harness.map_state.mode, MapSubMode::Command);
    assert_eq!(harness.map_state.cursor, 2);
}

#[test]
fn a_marker_label_takes_the_zoom_keys_as_text() {
    let mut harness = Harness::new();
    let mut world = marker_world();
    let mut stack = MenuStack::root();
    stack.push(MenuKind::Map);
    stack.take_absorb_open_minus();
    harness.map_state.mode = MapSubMode::Markers;
    harness.map_state.marker_entry = Some("E-8".to_string());

    let markers = world.resource_mut::<MapMarkers>();
    harness.key(
        &Key::Character(",".into()),
        KeyCode::Comma,
        &mut stack,
        markers,
    );
    let markers = world.resource_mut::<MapMarkers>();
    harness.key(
        &Key::Character(".".into()),
        KeyCode::Period,
        &mut stack,
        markers,
    );
    assert_eq!(harness.map_state.marker_entry.as_deref(), Some("E-8,."));
}

#[test]
fn numpad_menu_key_flips_the_root_page_like_the_main_row_key() {
    let mut harness = Harness::new();
    let mut world = marker_world();
    let mut stack = MenuStack::root();
    stack.take_absorb_open_minus();
    stack.current_mut().unwrap().cursor = 3;
    for expected_other_page in [true, false] {
        harness.key(
            &Key::Character("-".into()),
            KeyCode::NumpadSubtract,
            &mut stack,
            world.resource_mut::<MapMarkers>(),
        );
        let (start, _) = harness
            .dynamic
            .root_page_bounds(stack.current().unwrap().cursor);
        assert_eq!(start != 0, expected_other_page);
        assert_eq!(stack.current().unwrap().cursor % 12, 3);
    }
}

/// Items > a tabula > Use: the picker level replaces the item submenu and the
/// request names the slot; without the picker the Use stays an item use.
#[test]
fn item_use_on_a_tabula_opens_the_maze_picker() {
    const TABULA: u16 = 28672;
    for installed in [true, false] {
        let mut harness = Harness::new();
        let snap = &mut harness.scene_state.snapshot;
        snap.stage = kuluu_snapshot::Stage::InZone;
        snap.containers = vec![kuluu_snapshot::ContainerView {
            id: 0,
            capacity: 30,
            items: vec![kuluu_snapshot::InventoryItem {
                container: 0,
                index: 5,
                item_no: TABULA,
                quantity: 1,
                locked: false,
                lock_flg: 0,
                unselectable: false,
                charges_remaining: None,
                next_use_vana_ts: None,
                use_delay_end_vana_ts: None,
                ready: None,
                bazaar_price: 0,
            }],
        }];
        harness.dynamic.rows = kuluu_render::hud::menu::item_action_rows(snap, 0, 5, TABULA);
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Items);
        stack.push(MenuKind::ItemAction {
            container: 0,
            index: 5,
            item_no: TABULA,
        });
        let mut request = super::super::maze_monger::MazePickerRequest::default();
        super::super::inventory_menu::inventory_key(
            &Key::Enter,
            &mut stack,
            &mut super::super::inventory_menu::InventoryTargets {
                bindings: &harness.bindings,
                dynamic: &harness.dynamic,
                dlss_supported: false,
                target_id: None,
                cmd_tx: &harness.cmd_tx,
                item_boundary: None,
                scene_state: &mut harness.scene_state,
                item_bag: &mut harness.item_bag,
                item_menu_focus: &mut harness.item_menu_focus,
                sort_options: &mut harness.sort_options,
                item_viewport: &mut harness.item_viewport,
                maze_request: installed.then_some(&mut request),
                synthesis_request: None,
                drop_data: &Default::default(),
                retrieve_held: Default::default(),
            },
        );
        let opened = stack
            .current()
            .is_some_and(|l| l.kind == MenuKind::MazeTabula);
        assert_eq!(opened, installed);
        assert_eq!(
            request.0.map(|t| (t.index, t.item_no)),
            installed.then_some((5, TABULA))
        );
    }
}
