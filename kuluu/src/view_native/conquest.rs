use std::time::Duration;

use bevy::prelude::*;
use kuluu_render::hud::conquest_map::{
    ConquestHelp, ConquestPresentationReady, CONQUEST_PAGE, ROOT_HELP,
};
use kuluu_render::hud::menu_navigation::{
    MenuNavigationSet, MenuPageContent, MenuPageId, MenuPresentation, MenuProviderId,
    MenuProviderRow, MenuProviders, MenuRoute, MenuRowAction, MenuRowId, MenuSurface,
    MenuVerticalPolicy, ProviderMenuInputAvailable,
};
use kuluu_render::hud::region_maps::{RegionInfoRequested, RegionMap, RegionMapsPresentationReady};
use kuluu_render::input_mode::{InputMode, MenuKind};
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

/// The presenters that the selected composition provides.
#[derive(bevy::ecs::system::SystemParam)]
struct RegionInfoPresenters<'w> {
    conquest: Option<Res<'w, ConquestPresentationReady>>,
    maps: Option<Res<'w, RegionMapsPresentationReady>>,
}

/// Publishes the selector and one page for each available presenter. A row
/// whose presenter is absent stays in the selector, disabled.
fn publish_region_info(
    scene: Option<Res<SceneState>>,
    input: Option<Res<ProviderMenuInputAvailable>>,
    presenters: RegionInfoPresenters,
    cursor_help: Option<Res<ConquestHelp>>,
    mut providers: ResMut<MenuProviders>,
) {
    let conquest = presenters.conquest.is_some_and(|value| value.0);
    let maps = presenters.maps.is_some();
    let snapshot = scene
        .as_deref()
        .map(|scene| &scene.snapshot)
        .filter(|snapshot| {
            snapshot.stage == Stage::InZone && snapshot.self_char_id.is_some_and(|id| id != 0)
        });
    let ready = input.is_some() && (conquest || maps);
    let (true, Some(snapshot)) = (ready, snapshot) else {
        providers.clear_route(MenuRoute::RegionInfo);
        return;
    };
    let row = |index: u64, label: &str, page: Option<MenuPageId>| MenuProviderRow {
        note: None,
        id: MenuRowId(index),
        label: label.into(),
        help: ROOT_HELP.into(),
        enabled: page.is_some(),
        action: page.map_or(MenuRowAction::ReadOnly, MenuRowAction::OpenPage),
    };
    let rows = std::iter::once(row(0, "Conquest", conquest.then_some(CONQUEST_PAGE)))
        .chain(
            RegionMap::ALL
                .iter()
                .zip(1..)
                .map(|(map, index)| row(index, map.title(), maps.then_some(map.page()))),
        )
        .collect();
    providers
        .publish(
            MenuRoute::RegionInfo,
            OWNER,
            MenuPageId::ROOT,
            MenuVerticalPolicy::Wrap,
            "Region Info".into(),
            rows,
        )
        .expect("Region Info owns its entry page");
    if !conquest {
        providers.clear_page(MenuRoute::RegionInfo, CONQUEST_PAGE);
    }
    let conquest_help = cursor_help.map(|help| help.0.clone()).unwrap_or_default();
    let pages = conquest
        .then_some((CONQUEST_PAGE, "Conquest", conquest_help))
        .into_iter()
        .chain(
            RegionMap::ALL
                .into_iter()
                .filter(|_| maps)
                .map(|map| (map.page(), map.title(), map.help(snapshot).to_owned())),
        );
    for (page, title, help) in pages {
        providers
            .publish_presented(MenuRoute::RegionInfo, OWNER, page, map_page(title, help))
            .expect("Region Info owns its map pages");
    }
}

/// A full-screen map page. Its presenter draws the map; the menu frame
/// shows the title and the help line.
fn map_page(title: &str, help: String) -> MenuPageContent {
    MenuPageContent {
        title: title.into(),
        rows: vec![MenuProviderRow {
            note: None,
            id: MenuRowId(0),
            label: String::new(),
            help,
            enabled: true,
            action: MenuRowAction::ReadOnly,
        }],
        vertical: MenuVerticalPolicy::Clamp,
        presentation: MenuPresentation {
            surface: MenuSurface::FeatureOwned,
            ..default()
        },
    }
}

/// The reference skips a map open's request while the last answer is this
/// young (measured 2026-12-23: a reopen at 30 s sent nothing, one at 135 s sent).
const ANSWER_HOLD: Duration = Duration::from_secs(120);

#[derive(Resource, Default)]
struct ConquestRequestState {
    context: Option<(u32, u64)>,
    pending: bool,
    /// The receipt of the data last seen, and when it arrived.
    answered: Option<(u64, Duration)>,
    /// The Region Info map page on top of the menu.
    open: Option<MenuPageId>,
    /// A map open whose request has not gone out yet.
    open_requested: bool,
}

/// Owns Conquest requests while the Region Info feature is selected.
pub struct ConquestProviderPlugin;

impl Plugin for ConquestProviderPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ConquestRequestState>()
            .add_message::<RegionInfoRequested>()
            .add_systems(Update, request_conquest.run_if(in_state(AppPhase::InGame)))
            .add_systems(OnExit(AppPhase::InGame), clear_request);
    }
}

fn clear_request(mut state: ResMut<ConquestRequestState>) {
    *state = ConquestRequestState::default();
}

fn open_map_page(mode: &InputMode) -> Option<MenuPageId> {
    let InputMode::Menu(stack) = mode else {
        return None;
    };
    match stack.current()?.kind {
        MenuKind::Provided {
            route: MenuRoute::RegionInfo,
            page,
        } => (page == CONQUEST_PAGE || RegionMap::from_page(page).is_some()).then_some(page),
        _ => None,
    }
}

/// Requests Region Info (c2s 0x05A) once per zone and again when a map opens on
/// an answer older than [`ANSWER_HOLD`].
fn request_conquest(
    scene: Res<SceneState>,
    command: Res<CommandTx>,
    mode: Option<Res<InputMode>>,
    time: Res<Time<Real>>,
    mut requested: MessageWriter<RegionInfoRequested>,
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
    let receipt = snapshot.conquest_world.as_ref().map(|world| world.receipt);
    if let Some(receipt) = receipt {
        if state.answered.is_none_or(|(seen, _)| seen != receipt) {
            state.answered = Some((receipt, time.elapsed()));
            state.pending = false;
        }
    }
    let open = mode.as_deref().and_then(open_map_page);
    if open != state.open {
        state.open = open;
        let fresh = state
            .answered
            .is_some_and(|(_, at)| time.elapsed().saturating_sub(at) <= ANSWER_HOLD);
        state.open_requested = open.is_some() && !fresh;
    }
    let missing = snapshot.conquest_world.is_none() || snapshot.conquest_points.is_none();
    if (missing || state.open_requested)
        && !state.pending
        && command.0.try_send(AgentCommand::RequestConquest).is_ok()
    {
        state.pending = true;
        state.open_requested = false;
        requested.write(RegionInfoRequested);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    use kuluu_render::hud::region_maps::AWAITING_HELP;
    use kuluu_snapshot::{ConquestControl, ConquestPoints, ConquestWorld};

    /// An in-zone app with the Region Info provider and the given presenters.
    fn region_info_app(conquest: Option<bool>, maps: bool) -> App {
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
            .add_plugins(RegionInfoMenuPlugin);
        if let Some(ready) = conquest {
            app.insert_resource(ConquestPresentationReady(ready));
        }
        if maps {
            app.insert_resource(RegionMapsPresentationReady);
        }
        app.update();
        app
    }

    fn selector_actions(app: &App) -> Vec<(String, bool, MenuRowAction)> {
        app.world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::RegionInfo, MenuPageId::ROOT)
            .expect("Region Info selector")
            .rows
            .iter()
            .map(|row| (row.label.clone(), row.enabled, row.action))
            .collect()
    }

    #[test]
    fn region_info_menu_plugin_registers_the_map_commands_once() {
        let mut app = App::new();
        app.add_plugins(RegionInfoMenuPlugin);
        let mut registry = app.world_mut().resource_mut::<SlashCommandRegistry>();
        assert!(registry
            .register("Region Info", REGION_INFO_COMMANDS)
            .is_err());
    }

    #[test]
    fn each_map_row_opens_its_titled_page_with_its_help() {
        let app = region_info_app(Some(true), true);
        let row = |label: &str, page| (label.to_owned(), true, MenuRowAction::OpenPage(page));
        assert_eq!(
            selector_actions(&app),
            [
                row("Conquest", CONQUEST_PAGE),
                row("Besieged", RegionMap::Besieged.page()),
                row("Campaign", RegionMap::Campaign.page()),
                row("Colonization", RegionMap::Colonization.page()),
            ]
        );
        let providers = app.world().resource::<MenuProviders>();
        let selector = providers
            .projection(MenuRoute::RegionInfo, MenuPageId::ROOT)
            .expect("the map selector");
        assert_eq!(selector.vertical, MenuVerticalPolicy::Wrap);
        for (map, help) in [
            (RegionMap::Besieged, AWAITING_HELP),
            (RegionMap::Campaign, AWAITING_HELP),
            (RegionMap::Colonization, ""),
        ] {
            let page = providers
                .projection(MenuRoute::RegionInfo, map.page())
                .expect("published map page");
            assert_eq!(page.title, map.title());
            assert_eq!(page.rows[0].help, help);
            assert_eq!(page.presentation.surface, MenuSurface::FeatureOwned);
        }
    }

    #[test]
    fn omitting_the_map_presenter_keeps_conquest_and_disables_the_map_rows() {
        let app = region_info_app(Some(true), false);
        let actions = selector_actions(&app);
        assert_eq!(
            actions[0],
            (
                "Conquest".into(),
                true,
                MenuRowAction::OpenPage(CONQUEST_PAGE)
            )
        );
        for (action, map) in actions[1..].iter().zip(RegionMap::ALL) {
            assert_eq!(
                action,
                &(map.title().to_owned(), false, MenuRowAction::ReadOnly)
            );
            assert!(app
                .world()
                .resource::<MenuProviders>()
                .projection(MenuRoute::RegionInfo, map.page())
                .is_none());
        }
    }

    #[test]
    fn omitting_the_conquest_presenter_keeps_the_map_pages() {
        for conquest in [None, Some(false)] {
            let app = region_info_app(conquest, true);
            let actions = selector_actions(&app);
            assert_eq!(
                actions[0],
                ("Conquest".into(), false, MenuRowAction::ReadOnly)
            );
            assert!(actions[1..].iter().all(|(_, enabled, _)| *enabled));
            let providers = app.world().resource::<MenuProviders>();
            assert!(providers
                .projection(MenuRoute::RegionInfo, CONQUEST_PAGE)
                .is_none());
            assert!(providers
                .projection(MenuRoute::RegionInfo, RegionMap::Campaign.page())
                .is_some());
        }
    }

    #[test]
    fn map_pages_clear_on_disconnect() {
        let mut app = region_info_app(None, true);
        app.world_mut().resource_mut::<SceneState>().snapshot.stage = Stage::Disconnected;
        app.update();
        let providers = app.world().resource::<MenuProviders>();
        for map in RegionMap::ALL {
            assert!(providers
                .projection(MenuRoute::RegionInfo, map.page())
                .is_none());
        }
    }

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
        world.init_resource::<Time<Real>>();
        world.init_resource::<Messages<RegionInfoRequested>>();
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
        world.init_resource::<Time<Real>>();
        world.init_resource::<Messages<RegionInfoRequested>>();

        world.run_system_once(request_conquest).unwrap();
        world.run_system_once(request_conquest).unwrap();
        assert!(matches!(rx.try_recv(), Ok(AgentCommand::RequestConquest)));
        assert!(rx.try_recv().is_err());

        world.resource_mut::<SceneState>().snapshot.conquest_world = Some(ConquestWorld {
            besieged: None,
            ranks: [1, 1, 1],
            controls: [ConquestControl::Neutral; 19],
            influence: [0; 19],
            current_shares: [0; 4],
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
        assert_eq!(snapshot.zone_id, Some(232), "an arrival into the same zone");
        world.run_system_once(request_conquest).unwrap();
        assert!(matches!(rx.try_recv(), Ok(AgentCommand::RequestConquest)));
        // A second arrival before the answer drops the pending request and asks again.
        world.resource_mut::<SceneState>().snapshot.zone_generation += 1;
        world.run_system_once(request_conquest).unwrap();
        assert!(matches!(rx.try_recv(), Ok(AgentCommand::RequestConquest)));
    }

    fn received(receipt: u64) -> (ConquestWorld, ConquestPoints) {
        let world = ConquestWorld {
            besieged: None,
            ranks: [1, 1, 1],
            controls: [ConquestControl::Neutral; 19],
            influence: [0; 19],
            current_shares: [0; 4],
            tally_days: 146,
            receipt,
        };
        (world, ConquestPoints { value: 0, receipt })
    }

    fn open(world: &mut World, page: Option<MenuPageId>) {
        let mode = match page {
            None => InputMode::World,
            Some(page) => {
                let mut stack = kuluu_render::input_mode::MenuStack::root();
                stack.push(MenuKind::Provided {
                    route: MenuRoute::RegionInfo,
                    page,
                });
                InputMode::Menu(stack)
            }
        };
        world.insert_resource(mode);
        world.run_system_once(request_conquest).unwrap();
    }

    #[test]
    fn each_map_open_requests_again_once_the_answer_is_old() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        let mut world = World::new();
        let mut scene = SceneState::default();
        scene.snapshot.stage = Stage::InZone;
        scene.snapshot.self_char_id = Some(7);
        scene.snapshot.zone_id = Some(232);
        let (data, points) = received(1);
        scene.snapshot.conquest_world = Some(data);
        scene.snapshot.conquest_points = Some(points);
        world.insert_resource(scene);
        world.insert_resource(CommandTx(tx));
        world.init_resource::<ConquestRequestState>();
        world.init_resource::<Time<Real>>();
        world.init_resource::<Messages<RegionInfoRequested>>();
        let mut sent = move || std::iter::from_fn(|| rx.try_recv().ok()).count();
        let mut receipt = 1;

        for page in std::iter::once(CONQUEST_PAGE).chain(RegionMap::ALL.map(RegionMap::page)) {
            open(&mut world, Some(page));
            assert_eq!(sent(), 0, "a young answer holds the request");
            open(&mut world, None);
            world
                .resource_mut::<Time<Real>>()
                .advance_by(ANSWER_HOLD + Duration::from_secs(1));
            open(&mut world, Some(page));
            assert_eq!(sent(), 1, "an old answer is asked for again");
            open(&mut world, Some(page));
            assert_eq!(sent(), 0, "a map that stays open asks once");
            open(&mut world, None);
            open(&mut world, Some(page));
            assert_eq!(sent(), 0, "a reopen waits for the pending answer");
            receipt += 1;
            let (data, points) = received(receipt);
            let mut scene = world.resource_mut::<SceneState>();
            scene.snapshot.conquest_world = Some(data);
            scene.snapshot.conquest_points = Some(points);
            open(&mut world, None);
        }
        assert_eq!(world.resource::<Messages<RegionInfoRequested>>().len(), 4);
    }
}
