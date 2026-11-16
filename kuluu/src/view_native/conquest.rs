use bevy::prelude::*;
use kuluu_render::hud::conquest_map::{
    ConquestHelp, ConquestPresentationReady, CONQUEST_PAGE, ROOT_HELP,
};
use kuluu_render::hud::menu_navigation::{
    MenuNavigationSet, MenuPageContent, MenuPageId, MenuPresentation, MenuProviderId,
    MenuProviderRow, MenuProviders, MenuRoute, MenuRowAction, MenuRowId, MenuSurface,
    MenuVerticalPolicy, ProviderMenuInputAvailable,
};
use kuluu_render::snapshot::SceneState;
use kuluu_session::state::AgentCommand;
use kuluu_snapshot::Stage;

use super::input::CommandTx;
use super::slash_commands::{SlashCommandRegistry, REGION_INFO_COMMANDS};
use super::AppPhase;

const OWNER: MenuProviderId = MenuProviderId("region-info");

pub struct RegionInfoMenuPlugin;

impl Plugin for RegionInfoMenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MenuProviders>()
            .init_resource::<SlashCommandRegistry>();
        app.world_mut()
            .resource_mut::<MenuProviders>()
            .register(MenuRoute::RegionInfo, OWNER)
            .expect("Region Info requires one route owner");
        app.world_mut()
            .resource_mut::<SlashCommandRegistry>()
            .register("Region Info", REGION_INFO_COMMANDS)
            .expect("Region Info requires one slash command owner");
        app.add_systems(
            Update,
            publish_region_info
                .in_set(MenuNavigationSet::Providers)
                .run_if(in_state(AppPhase::InGame)),
        )
        .add_systems(OnExit(AppPhase::InGame), clear_region_info);
    }
}

fn clear_region_info(mut providers: ResMut<MenuProviders>) {
    providers.clear_route(MenuRoute::RegionInfo);
}

fn publish_region_info(
    scene: Option<Res<SceneState>>,
    input: Option<Res<ProviderMenuInputAvailable>>,
    presenter: Option<Res<ConquestPresentationReady>>,
    cursor_help: Option<Res<ConquestHelp>>,
    mut providers: ResMut<MenuProviders>,
) {
    let ready = input.is_some()
        && presenter.is_some_and(|value| value.0)
        && scene.is_some_and(|scene| {
            scene.snapshot.stage == Stage::InZone
                && scene.snapshot.self_char_id.is_some_and(|id| id != 0)
        });
    if !ready {
        providers.clear_route(MenuRoute::RegionInfo);
        return;
    }
    let rows = ["Conquest", "Besieged", "Campaign", "Colonization"]
        .iter()
        .enumerate()
        .map(|(index, label)| MenuProviderRow {
            id: MenuRowId(index as u64),
            label: (*label).into(),
            help: ROOT_HELP.into(),
            enabled: index == 0,
            action: if index == 0 {
                MenuRowAction::OpenPage(CONQUEST_PAGE)
            } else {
                MenuRowAction::ReadOnly
            },
        })
        .collect();
    providers
        .publish(
            MenuRoute::RegionInfo,
            OWNER,
            MenuPageId::ROOT,
            MenuVerticalPolicy::Clamp,
            "Region Info".into(),
            rows,
        )
        .expect("Region Info owns its entry page");
    providers
        .publish_presented(
            MenuRoute::RegionInfo,
            OWNER,
            CONQUEST_PAGE,
            MenuPageContent {
                title: "Conquest".into(),
                rows: vec![MenuProviderRow {
                    id: MenuRowId(0),
                    label: String::new(),
                    help: cursor_help.map(|help| help.0.clone()).unwrap_or_default(),
                    enabled: true,
                    action: MenuRowAction::ReadOnly,
                }],
                vertical: MenuVerticalPolicy::Clamp,
                presentation: MenuPresentation {
                    surface: MenuSurface::FeatureOwned,
                    ..default()
                },
            },
        )
        .expect("Region Info owns its Conquest page");
}

#[derive(Resource, Default)]
struct ConquestRequestState {
    context: Option<(u32, u64)>,
    pending: bool,
}

/// Owns Conquest requests while the Region Info feature is selected.
pub struct ConquestProviderPlugin;

impl Plugin for ConquestProviderPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ConquestRequestState>()
            .add_systems(Update, request_conquest.run_if(in_state(AppPhase::InGame)))
            .add_systems(OnExit(AppPhase::InGame), clear_request);
    }
}

fn clear_request(mut state: ResMut<ConquestRequestState>) {
    *state = ConquestRequestState::default();
}

fn request_conquest(
    scene: Res<SceneState>,
    command: Res<CommandTx>,
    mut state: ResMut<ConquestRequestState>,
) {
    let snapshot = &scene.snapshot;
    let Some(character) = snapshot.self_char_id.filter(|id| *id != 0) else {
        *state = ConquestRequestState::default();
        return;
    };
    if snapshot.stage != Stage::InZone || snapshot.zone_id.is_none() {
        *state = ConquestRequestState::default();
        return;
    }
    let context = (character, snapshot.zone_generation);
    if state.context != Some(context) {
        state.context = Some(context);
        state.pending = false;
    }
    if snapshot.conquest_world.is_some() && snapshot.conquest_points.is_some() {
        state.pending = false;
        return;
    }
    if !state.pending && command.0.try_send(AgentCommand::RequestConquest).is_ok() {
        state.pending = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    use kuluu_snapshot::{ConquestControl, ConquestPoints, ConquestWorld};

    #[test]
    fn region_info_projection_requires_the_presenter_and_clears_on_disconnect() {
        let mut app = App::new();
        let mut scene = SceneState::default();
        scene.snapshot.stage = Stage::InZone;
        scene.snapshot.self_char_id = Some(7);
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<AppPhase>();
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::InGame);
        app.insert_resource(scene)
            .insert_resource(ProviderMenuInputAvailable)
            .insert_resource(ConquestPresentationReady(false))
            .add_plugins(RegionInfoMenuPlugin);
        app.update();
        assert!(app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::RegionInfo, MenuPageId::ROOT)
            .is_none());
        app.world_mut()
            .resource_mut::<ConquestPresentationReady>()
            .0 = true;
        app.update();
        let providers = app.world().resource::<MenuProviders>();
        let root = providers
            .projection(MenuRoute::RegionInfo, MenuPageId::ROOT)
            .unwrap();
        assert_eq!(
            root.rows
                .iter()
                .map(|row| row.label.as_str())
                .collect::<Vec<_>>(),
            ["Conquest", "Besieged", "Campaign", "Colonization"]
        );
        assert_eq!(root.rows[0].action, MenuRowAction::OpenPage(CONQUEST_PAGE));
        assert_eq!(
            providers
                .projection(MenuRoute::RegionInfo, CONQUEST_PAGE)
                .unwrap()
                .presentation
                .surface,
            MenuSurface::FeatureOwned
        );
        assert_eq!(root.rows[1].help, ROOT_HELP);
        app.insert_resource(ConquestHelp(
            "This region is under the control of the beastmen.".into(),
        ));
        app.update();
        assert_eq!(
            app.world()
                .resource::<MenuProviders>()
                .projection(MenuRoute::RegionInfo, CONQUEST_PAGE)
                .unwrap()
                .rows[0]
                .help,
            "This region is under the control of the beastmen."
        );
        app.world_mut().resource_mut::<SceneState>().snapshot.stage = Stage::Disconnected;
        app.update();
        assert!(app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::RegionInfo, CONQUEST_PAGE)
            .is_none());
    }

    #[test]
    fn full_channel_retries_until_the_request_is_queued() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(1);
        tx.try_send(AgentCommand::RequestConquest).unwrap();
        let mut world = World::new();
        let mut scene = SceneState::default();
        scene.snapshot.stage = Stage::InZone;
        scene.snapshot.self_char_id = Some(7);
        scene.snapshot.zone_id = Some(232);
        world.insert_resource(scene);
        world.insert_resource(CommandTx(tx));
        world.init_resource::<ConquestRequestState>();
        world.run_system_once(request_conquest).unwrap();
        assert!(!world.resource::<ConquestRequestState>().pending);
        rx.try_recv().unwrap();
        world.run_system_once(request_conquest).unwrap();
        assert!(world.resource::<ConquestRequestState>().pending);
        assert!(matches!(rx.try_recv(), Ok(AgentCommand::RequestConquest)));
    }

    #[test]
    fn requests_once_per_context_and_preserves_received_zero() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(2);
        let mut world = World::new();
        let mut scene = SceneState::default();
        scene.snapshot.stage = Stage::InZone;
        scene.snapshot.self_char_id = Some(7);
        scene.snapshot.zone_id = Some(232);
        world.insert_resource(scene);
        world.insert_resource(CommandTx(tx));
        world.init_resource::<ConquestRequestState>();

        world.run_system_once(request_conquest).unwrap();
        world.run_system_once(request_conquest).unwrap();
        assert!(matches!(rx.try_recv(), Ok(AgentCommand::RequestConquest)));
        assert!(rx.try_recv().is_err());

        world.resource_mut::<SceneState>().snapshot.conquest_world = Some(ConquestWorld {
            ranks: [1, 1, 1],
            controls: [ConquestControl::Neutral; 19],
            influence: [0; 19],
            tally_days: 146,
            receipt: 1,
        });
        world.resource_mut::<SceneState>().snapshot.conquest_points = Some(ConquestPoints {
            value: 0,
            receipt: 1,
        });
        world.run_system_once(request_conquest).unwrap();
        assert!(rx.try_recv().is_err());
        let snapshot = &mut world.resource_mut::<SceneState>().snapshot;
        snapshot.zone_generation += 1;
        snapshot.conquest_world = None;
        snapshot.conquest_points = None;
        world.run_system_once(request_conquest).unwrap();
        assert!(matches!(rx.try_recv(), Ok(AgentCommand::RequestConquest)));
    }
}
