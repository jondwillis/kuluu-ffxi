//! Publishes the observed empty Linkshell page through shared menu navigation.

use bevy::prelude::*;
use kuluu_render::hud::linkshell::LinkshellPresentationReady;
use kuluu_render::hud::menu_navigation::{
    MenuNavigationSet, MenuPageContent, MenuPageId, MenuPresentation, MenuProviderId,
    MenuProviders, MenuRoute, MenuSurface, MenuVerticalPolicy, ProviderMenuInputAvailable,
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

fn publish(
    scene: Option<Res<SceneState>>,
    input: Option<Res<ProviderMenuInputAvailable>>,
    presenter: Option<Res<LinkshellPresentationReady>>,
    mut providers: ResMut<MenuProviders>,
) {
    if input.is_none()
        || presenter.is_none()
        || !scene.is_some_and(|scene| empty_inventory_ready(&scene.snapshot))
    {
        providers.clear_route(MenuRoute::Linkshell);
        return;
    }
    providers
        .publish_presented(
            MenuRoute::Linkshell,
            OWNER,
            MenuPageId::ROOT,
            MenuPageContent {
                title: "Linkshell".into(),
                rows: Vec::new(),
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
        app.insert_resource(LinkshellPresentationReady);
        app.update();
        let page = app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Linkshell, MenuPageId::ROOT)
            .unwrap();
        assert!(page.rows.is_empty());
        assert_eq!(page.presentation.surface, MenuSurface::FeatureOwned);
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
