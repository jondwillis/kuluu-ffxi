//! Publishes the observed empty Linkshell page through shared menu navigation.

use bevy::prelude::*;
use kuluu_render::hud::linkshell::{
    LinkshellItemView, LinkshellPresentationReady, LinkshellScreen,
};
use kuluu_render::hud::menu_navigation::{
    MenuNavigationSet, MenuPageContent, MenuPageId, MenuPresentation, MenuProviderId,
    MenuProviderRow, MenuProviders, MenuRoute, MenuRowAction, MenuRowId, MenuSurface,
    MenuVerticalPolicy, ProviderMenuInputAvailable,
};
use kuluu_render::SceneState;
use kuluu_snapshot::{SceneSnapshot, Stage};

use crate::view_native::AppPhase;

const OWNER: MenuProviderId = MenuProviderId("native-linkshell");

pub struct LinkshellMenuPlugin;

impl Plugin for LinkshellMenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MenuProviders>();
        app.world_mut()
            .resource_mut::<MenuProviders>()
            .register(MenuRoute::Linkshell, OWNER)
            .expect("Linkshell requires one route owner");
        app.add_systems(
            Update,
            publish
                .in_set(MenuNavigationSet::Providers)
                .run_if(in_state(AppPhase::InGame)),
        )
        .add_systems(OnExit(AppPhase::InGame), reset);
    }
}

fn reset(mut providers: ResMut<MenuProviders>) {
    providers.clear_route(MenuRoute::Linkshell);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HeldKind {
    New,
    Shell,
    Sack,
    Pearl,
}

impl HeldKind {
    fn label(self) -> &'static str {
        match self {
            Self::New => "New Linkshell",
            Self::Shell => "Linkshell",
            Self::Sack => "Pearlsack",
            Self::Pearl => "Linkpearl",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct HeldRow {
    index: u8,
    kind: HeldKind,
    name: Option<String>,
    metadata: Option<[u8; 24]>,
    equipped: Option<usize>,
}

fn held_rows(snapshot: &SceneSnapshot) -> Option<Vec<HeldRow>> {
    let self_id = snapshot.self_char_id.filter(|id| *id != 0)?;
    let receipts = snapshot.held_linkshell_items.as_ref()?;
    let chat = snapshot.self_chat_sources.as_ref()?;
    let inventory = snapshot
        .containers
        .iter()
        .find(|container| container.id == 0)?;
    if snapshot.stage != Stage::InZone
        || !snapshot.inventory_initial_load_complete
        || receipts.self_id != self_id
        || chat.self_id != self_id
        || receipts.zone_generation != snapshot.zone_generation
        || chat.zone_generation != snapshot.zone_generation
        || receipts.epoch != chat.epoch
    {
        return None;
    }
    let mut rows = Vec::new();
    for item in inventory
        .items
        .iter()
        .filter(|item| (512..=515).contains(&item.item_no))
    {
        let kind = match item.item_no {
            512 => HeldKind::New,
            513 => HeldKind::Shell,
            514 => HeldKind::Sack,
            515 => HeldKind::Pearl,
            _ => unreachable!(),
        };
        let (name, metadata) = if item.item_no == 512 {
            (None, None)
        } else {
            let receipt = receipts.items.iter().find(|receipt| {
                receipt.container == item.container
                    && receipt.index == item.index
                    && receipt.item.value.item_number == item.item_no
            })?;
            let bytes = *receipt.item.value.metadata.current_bytes()?;
            (Some(receipt.item.value.name.clone()?), Some(bytes))
        };
        let equipped = chat.linkshells.iter().position(|slot| {
            slot.reference.value.container == item.container
                && slot.reference.value.index == item.index
                && item.index != 0
        });
        rows.push(HeldRow {
            index: item.index,
            kind,
            name,
            metadata,
            equipped,
        });
    }
    rows.sort_by_key(|row| row.index);
    Some(rows)
}

fn empty_inventory_ready(snapshot: &SceneSnapshot) -> bool {
    let Some(self_id) = snapshot.self_char_id.filter(|id| *id != 0) else {
        return false;
    };
    let Some(receipts) = &snapshot.held_linkshell_items else {
        return false;
    };
    let Some(chat) = &snapshot.self_chat_sources else {
        return false;
    };
    let Some(inventory) = snapshot
        .containers
        .iter()
        .find(|container| container.id == 0)
    else {
        return false;
    };
    snapshot.stage == Stage::InZone
        && snapshot.inventory_initial_load_complete
        && receipts.self_id == self_id
        && receipts.zone_generation == snapshot.zone_generation
        && receipts.epoch == chat.epoch
        && receipts.items.iter().all(|item| item.container != 0)
        && chat.self_id == self_id
        && chat.zone_generation == snapshot.zone_generation
        && chat
            .linkshells
            .iter()
            .all(|slot| slot.reference.value.index == 0)
        && inventory
            .items
            .iter()
            .all(|item| !(512..=515).contains(&item.item_no))
}

fn supported_single(rows: &[HeldRow], snapshot: &SceneSnapshot) -> bool {
    let ([row], Some(chat)) = (rows, snapshot.self_chat_sources.as_ref()) else {
        return false;
    };
    match (row.kind, row.equipped) {
        (HeldKind::New, None) => chat
            .linkshells
            .iter()
            .all(|slot| slot.reference.value.index == 0),
        (HeldKind::Shell, Some(0)) => chat.linkshells[1].reference.value.index == 0,
        _ => false,
    }
}

fn supported_pair(rows: &[HeldRow], snapshot: &SceneSnapshot) -> bool {
    let ([shell, pearl], Some(chat)) = (rows, snapshot.self_chat_sources.as_ref()) else {
        return false;
    };
    let (Some(shell_bytes), Some(pearl_bytes)) = (&shell.metadata, &pearl.metadata) else {
        return false;
    };
    let slot_is_exclusive = match shell.equipped {
        Some(0) => {
            chat.linkshells[0].reference.value.index == shell.index
                && chat.linkshells[0].reference.value.container == 0
                && chat.linkshells[1].reference.value.index == 0
        }
        Some(1) => {
            chat.linkshells[1].reference.value.index == shell.index
                && chat.linkshells[1].reference.value.container == 0
                && chat.linkshells[0].reference.value.index == 0
        }
        _ => false,
    };
    shell.kind == HeldKind::Shell
        && slot_is_exclusive
        && pearl.kind == HeldKind::Pearl
        && pearl.equipped.is_none()
        && shell_bytes[..8] == pearl_bytes[..8]
        && shell_bytes[8] == 1
        && pearl_bytes[8] == 3
        && shell_bytes[9..] == pearl_bytes[9..]
}

fn publish(
    scene: Option<Res<SceneState>>,
    input: Option<Res<ProviderMenuInputAvailable>>,
    presenter: Option<Res<LinkshellPresentationReady>>,
    mut screen: Option<ResMut<LinkshellScreen>>,
    mut providers: ResMut<MenuProviders>,
) {
    let Some(rows) = scene.as_ref().and_then(|scene| held_rows(&scene.snapshot)) else {
        providers.clear_route(MenuRoute::Linkshell);
        return;
    };
    if input.is_none()
        || presenter.is_none()
        || screen.is_none()
        || (rows.is_empty()
            && !scene
                .as_ref()
                .is_some_and(|scene| empty_inventory_ready(&scene.snapshot)))
        || (!rows.is_empty()
            && !scene.as_ref().is_some_and(|scene| {
                supported_single(&rows, &scene.snapshot) || supported_pair(&rows, &scene.snapshot)
            }))
    {
        providers.clear_route(MenuRoute::Linkshell);
        return;
    }
    let views: Vec<_> = rows
        .iter()
        .map(|row| LinkshellItemView {
            kind: row.kind.label().to_owned(),
            name: row.name.clone(),
            equipped: row.equipped,
        })
        .collect();
    if let Some(screen) = screen.as_deref_mut() {
        if screen.items != views {
            screen.items = views;
        }
    }
    let menu_rows = rows
        .iter()
        .map(|row| MenuProviderRow {
            id: MenuRowId(row.index.into()),
            label: row.kind.label().into(),
            help: "Select a Linkshell, Pearlsack, or Linkpearl.".into(),
            enabled: row.kind != HeldKind::Pearl,
            action: MenuRowAction::ReadOnly,
        })
        .collect();
    providers
        .publish_presented(
            MenuRoute::Linkshell,
            OWNER,
            MenuPageId::ROOT,
            MenuPageContent {
                title: "Linkshell".into(),
                rows: menu_rows,
                vertical: MenuVerticalPolicy::Clamp,
                presentation: MenuPresentation {
                    surface: MenuSurface::FeatureOwned,
                    retain_root_backdrop: true,
                    counter: None,
                },
            },
        )
        .expect("Linkshell owns its empty page");
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_snapshot::{
        ChatLinkshellItem, ChatLinkshellReference, ChatLinkshellSource, ChatSourceValue,
        ContainerView, HeldLinkshellItems, InventoryItem, SelfChatSources,
    };

    fn snapshot() -> SceneSnapshot {
        SceneSnapshot {
            stage: Stage::InZone,
            self_char_id: Some(7),
            zone_generation: 3,
            inventory_initial_load_complete: true,
            containers: vec![ContainerView {
                id: 0,
                capacity: 30,
                items: Vec::new(),
            }],
            self_chat_sources: Some(SelfChatSources {
                self_id: 7,
                zone_generation: 3,
                epoch: 4,
                revision: 0,
                linkshells: std::array::from_fn(|_| ChatLinkshellSource {
                    reference: ChatSourceValue::initialized(ChatLinkshellReference::default()),
                    item: ChatSourceValue::initialized(ChatLinkshellItem::default()),
                }),
                linkshell_bypass: ChatSourceValue::initialized(0),
                unity_affiliation: ChatSourceValue::initialized(0),
                unity_ready: ChatSourceValue::initialized(false),
            }),
            held_linkshell_items: Some(HeldLinkshellItems {
                self_id: 7,
                zone_generation: 3,
                epoch: 4,
                revision: 0,
                items: Vec::new(),
            }),
            ..Default::default()
        }
    }

    #[test]
    fn empty_page_requires_complete_current_inventory_and_receipts() {
        let mut value = snapshot();
        assert!(empty_inventory_ready(&value));
        value.inventory_initial_load_complete = false;
        assert!(!empty_inventory_ready(&value));
        value.inventory_initial_load_complete = true;
        value.held_linkshell_items.as_mut().unwrap().epoch += 1;
        assert!(!empty_inventory_ready(&value));
        value.held_linkshell_items.as_mut().unwrap().epoch -= 1;
        value.containers[0].items.push(InventoryItem {
            container: 0,
            index: 1,
            item_no: 512,
            quantity: 1,
            locked: false,
            unselectable: false,
            charges_remaining: None,
            next_use_vana_ts: None,
            use_delay_end_vana_ts: None,
            ready: None,
        });
        assert!(!empty_inventory_ready(&value));
    }
    #[test]
    fn unopened_shell_is_projected_from_current_main_inventory() {
        let mut value = snapshot();
        value.containers[0].items.push(InventoryItem {
            container: 0,
            index: 6,
            item_no: 512,
            quantity: 1,
            locked: false,
            unselectable: false,
            charges_remaining: None,
            next_use_vana_ts: None,
            use_delay_end_vana_ts: None,
            ready: None,
        });
        assert_eq!(
            held_rows(&value),
            Some(vec![HeldRow {
                index: 6,
                kind: HeldKind::New,
                name: None,
                metadata: None,
                equipped: None,
            }])
        );
        value.held_linkshell_items.as_mut().unwrap().epoch += 1;
        assert_eq!(held_rows(&value), None);
    }

    #[test]
    fn held_projection_requires_matching_current_named_receipt() {
        let mut value = snapshot();
        value.containers[0].items.push(InventoryItem {
            container: 0,
            index: 7,
            item_no: 513,
            quantity: 1,
            locked: false,
            unselectable: false,
            charges_remaining: None,
            next_use_vana_ts: None,
            use_delay_end_vana_ts: None,
            ready: None,
        });
        assert!(held_rows(&value).is_none());
        value.held_linkshell_items.as_mut().unwrap().items.push(
            kuluu_snapshot::HeldLinkshellItem {
                container: 0,
                index: 7,
                item: ChatSourceValue::received(ChatLinkshellItem {
                    item_number: 513,
                    name: Some("Example".into()),
                    metadata: kuluu_snapshot::ChatItemMetadata::Received([1; 24]),
                }),
            },
        );
        assert_eq!(
            held_rows(&value).unwrap()[0].name.as_deref(),
            Some("Example")
        );
        assert!(!supported_single(&held_rows(&value).unwrap(), &value));
        value.self_chat_sources.as_mut().unwrap().linkshells[0]
            .reference
            .value
            .index = 7;
        assert!(supported_single(&held_rows(&value).unwrap(), &value));
        value.self_chat_sources.as_mut().unwrap().linkshells[1]
            .reference
            .value
            .index = 8;
        assert!(!supported_single(&held_rows(&value).unwrap(), &value));
        value.self_chat_sources.as_mut().unwrap().linkshells[1]
            .reference
            .value
            .index = 0;
        value.held_linkshell_items.as_mut().unwrap().items[0]
            .item
            .value
            .item_number = 515;
        assert!(held_rows(&value).is_none());
        value.held_linkshell_items.as_mut().unwrap().items[0]
            .item
            .value
            .item_number = 513;
        value.zone_generation += 1;
        assert!(held_rows(&value).is_none());
    }

    #[test]
    fn observed_pair_requires_current_matching_item_metadata() {
        let mut value = snapshot();
        value.self_chat_sources.as_mut().unwrap().linkshells[0]
            .reference
            .value
            .index = 9;
        let mut shell_bytes = [0u8; 24];
        shell_bytes[0] = 5;
        shell_bytes[8] = 1;
        shell_bytes[9] = 42;
        let mut pearl_bytes = shell_bytes;
        pearl_bytes[8] = 3;
        let mut rows = vec![
            HeldRow {
                index: 9,
                kind: HeldKind::Shell,
                name: Some("Group".into()),
                metadata: Some(shell_bytes),
                equipped: Some(0),
            },
            HeldRow {
                index: 14,
                kind: HeldKind::Pearl,
                name: Some("Group".into()),
                metadata: Some(pearl_bytes),
                equipped: None,
            },
        ];
        assert!(supported_pair(&rows, &value));
        rows[0].equipped = Some(1);
        value.self_chat_sources.as_mut().unwrap().linkshells[0]
            .reference
            .value
            .index = 0;
        value.self_chat_sources.as_mut().unwrap().linkshells[1]
            .reference
            .value
            .index = 9;
        assert!(supported_pair(&rows, &value));
        let mut conflicting = value.clone();
        conflicting.self_chat_sources.as_mut().unwrap().linkshells[0]
            .reference
            .value
            .index = 9;
        assert!(!supported_pair(&rows, &conflicting));
        rows[0].equipped = Some(0);
        value.self_chat_sources.as_mut().unwrap().linkshells[0]
            .reference
            .value
            .index = 9;
        value.self_chat_sources.as_mut().unwrap().linkshells[1]
            .reference
            .value
            .index = 0;
        rows[1].metadata.as_mut().unwrap()[2] = 1;
        assert!(!supported_pair(&rows, &value));
        rows[1].metadata = None;
        assert!(!supported_pair(&rows, &value));
        rows[1].metadata = Some(pearl_bytes);
        rows[1].equipped = Some(1);
        assert!(!supported_pair(&rows, &value));
    }

    #[test]
    fn plugin_publishes_only_with_dependencies_and_clears_on_exit() {
        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<AppPhase>();
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::InGame);
        let mut scene = SceneState::default();
        scene.snapshot = snapshot();
        app.insert_resource(scene)
            .insert_resource(ProviderMenuInputAvailable)
            .add_plugins(LinkshellMenuPlugin);
        app.update();
        assert!(app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Linkshell, MenuPageId::ROOT)
            .is_none());
        app.insert_resource(LinkshellPresentationReady)
            .init_resource::<LinkshellScreen>();
        app.update();
        let page = app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Linkshell, MenuPageId::ROOT)
            .unwrap();
        assert!(page.rows.is_empty());
        assert_eq!(page.presentation.surface, MenuSurface::FeatureOwned);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .containers[0]
            .items
            .push(InventoryItem {
                container: 0,
                index: 6,
                item_no: 512,
                quantity: 1,
                locked: false,
                unselectable: false,
                charges_remaining: None,
                next_use_vana_ts: None,
                use_delay_end_vana_ts: None,
                ready: None,
            });
        app.update();
        let page = app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Linkshell, MenuPageId::ROOT)
            .unwrap();
        assert_eq!(page.rows[0].label, "New Linkshell");
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_chat_sources
            .as_mut()
            .unwrap()
            .linkshells[0]
            .reference
            .value
            .index = 6;
        app.update();
        assert!(app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Linkshell, MenuPageId::ROOT)
            .is_none());
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::Launcher);
        app.update();
        assert!(app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Linkshell, MenuPageId::ROOT)
            .is_none());
    }
}
