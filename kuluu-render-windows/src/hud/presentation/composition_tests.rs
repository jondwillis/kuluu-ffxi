//! Runs the composed HUD headless: omission, shared skin ownership and
//! session cleanup.

use bevy::app::PluginGroupBuilder;
use bevy::ecs::schedule::{ScheduleLabel, Schedules};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use super::HudPresentationPlugins;
use crate::hud::layout::{HudLayoutPlugin, HudPlace};
use crate::hud::{spawn_bottom_left_stack, HudArtPlugins, HudPlugins};
use kuluu_render_core::components::InGameEntity;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::input_mode::InputMode;
use kuluu_render_ui::ui_element_atlas::{
    UiAdditiveMaterial, UiAlphaMaterial, UiElementAtlas, UiElementDatRoot,
    UiLayeredAdditiveMaterial,
};

/// Stands in for the host's entry into the world.
#[derive(ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
struct EnterHud;

const FRAMES: usize = 4;

type Edit = fn(PluginGroupBuilder) -> PluginGroupBuilder;
type Count = fn(&mut World) -> usize;

/// One group member, and the marker of its panel root where it spawns one on
/// entry.
struct Member {
    name: &'static str,
    disable: Edit,
    panel: Option<Count>,
}

fn count<C: Component>(world: &mut World) -> usize {
    world.query_filtered::<(), With<C>>().iter(world).count()
}

macro_rules! member {
    ($plugin:ty) => {
        Member {
            name: stringify!($plugin),
            disable: |group| group.disable::<$plugin>(),
            panel: None,
        }
    };
    ($plugin:ty, $panel:ty) => {
        Member {
            panel: Some(count::<$panel>),
            ..member!($plugin)
        }
    };
}

/// Every member of [`HudPresentationPlugins`].
/// `the_table_names_every_member` fails when one is missing.
#[allow(unused_mut)] // Only the enhanced features add members.
fn members() -> Vec<Member> {
    use crate::hud::*;
    let mut members = vec![
        member!(
            equipment_screen::EquipmentUiPlugin,
            equipment_screen::EquipScreenRoot
        ),
        member!(automaton_equipment::AutomatonEquipmentUiPlugin),
        member!(maze_monger::MazeMongerUiPlugin),
        member!(blue_spell_editor::BlueSpellEditorUiPlugin),
        member!(menu_help_bar::MenuHelpBarPlugin, menu_help_bar::MenuHelpBar),
        member!(chat_mode_label::ChatModeLabelPlugin),
        member!(status_sidebar::StatusSidebarPlugin),
        member!(
            network_status::NetworkStatusPlugin,
            network_status::NetworkStatusPanel
        ),
        member!(death_prompt::DeathPresentationPlugin),
        member!(delivery::DeliveryPresentationPlugin),
        member!(
            key_item_window::KeyItemWindowPlugin,
            key_item_window::KeyItemWindow
        ),
        member!(party_member_list::PartyMemberListWindowPlugin),
        member!(row_options::RowOptionsPlugin),
        member!(
            player_search::PlayerSearchPresentationPlugin,
            player_search::ResultsWindow
        ),
        member!(search_comment::SearchCommentPresentationPlugin),
        member!(search_criteria::SearchCriteriaPresentationPlugin),
        member!(yes_no_prompt::YesNoPromptPlugin),
        member!(
            auction::AuctionPresentationPlugin,
            auction::AuctionScreenRoot
        ),
        member!(menu::MainMenuPresentationPlugin, menu::MainMenu),
        member!(item_drop_confirm::ItemDropConfirmPlugin),
        member!(emote_list::EmoteListUiPlugin),
        member!(equip_set::EquipSetViewPlugin),
        member!(item_grid::StackCountArtPlugin),
        member!(status_panel::StatusUiPlugin, status_panel::StatusPagePanel),
        member!(
            currencies::CurrencyPresentationPlugin,
            currencies::CurrencyPanel
        ),
        member!(
            friend_list::FriendListPresentationPlugin,
            friend_list::FriendPanel
        ),
        member!(
            blacklist::BlacklistPresentationPlugin,
            blacklist::BlacklistPanel
        ),
        member!(linkshell_concierge::LinkshellConciergePlugin),
        member!(
            check_view::CheckViewPresentationPlugin,
            check_view::CheckView
        ),
        member!(
            bazaar_view::BazaarViewPresentationPlugin,
            bazaar_view::BazaarPanel
        ),
        member!(
            self_fishing::FishingPresentationPlugin,
            self_fishing::FishingHudGauge
        ),
        member!(item_screen::ItemsWindowPlugin, item_screen::ItemWindowRoot),
        member!(detail_badges::DetailBadgesPlugin),
        member!(synthesis_result_card::SynthesisResultCardPlugin),
        member!(navigation_hud::NavigationHudPlugin, compass::CompassPanel),
        member!(shop::ShopPresentationPlugin, shop::ShopPanel),
        member!(dialog::DialogPresentationPlugin, dialog::DialogPanel),
        member!(target_panel::TargetPanelPlugin, target_panel::TargetPanel),
        member!(party_frame::PartyFramePlugin, party_frame::PartyFrameRoot),
        member!(selected_party_icons::SelectedPartyIconsPlugin),
        member!(pet_gauge::PetGaugePlugin),
        member!(treasure_window::TreasureWindowPlugin),
        member!(treasure_roll::TreasureRollPlugin),
        member!(objective_utility::ObjectiveCountdownPlugin),
        member!(objective_utility::ObjectiveProgressPlugin),
        member!(objective_utility::ObjectiveHelpPlugin),
        member!(conflict_scoreboard::ConflictScoreboardPlugin),
        member!(
            status_ribbon::StatusRibbonPlugin,
            status_ribbon::StatusRibbon
        ),
        member!(chat_panel::ChatPanelPlugin, chat_panel::ChatPanelGroup),
        member!(log_view::LogViewPlugin),
        member!(link_menu::LinkMenuPlugin),
        member!(phrase_picker::PhrasePickerWindowPlugin),
        member!(
            map_screen::MapScreenPresentationPlugin,
            map_screen::MapScreenRoot
        ),
        member!(event_area_picker::EventAreaPickerPlugin),
    ];
    #[cfg(feature = "enhanced-buff-tooltips")]
    members.push(member!(status_ribbon::tooltip::BuffTooltipPlugin));
    #[cfg(feature = "enhanced-cast-bar")]
    members.push(member!(cast_bar::CastBarPlugin));
    #[cfg(feature = "enhanced-treasure-list")]
    members.push(member!(treasure_pool::TreasurePoolListPlugin));
    #[cfg(feature = "enhanced-entity-hover-card")]
    members.push(member!(entity_hover_card::EntityHoverCardPlugin));
    members
}

/// The HUD without its presentation group.
fn bare_app() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        bevy::asset::AssetPlugin::default(),
        bevy::image::ImagePlugin::default(),
        bevy::input::InputPlugin,
    ));
    // Presenters that need host plugins this harness lacks skip their frame.
    app.set_error_handler(bevy::ecs::error::warn);
    app.init_asset::<bevy::text::Font>()
        .init_asset::<UiAdditiveMaterial>()
        .init_asset::<UiAlphaMaterial>()
        .init_asset::<UiLayeredAdditiveMaterial>()
        .init_resource::<UiElementAtlas>()
        .init_resource::<UiElementDatRoot>()
        .init_resource::<SceneState>()
        .init_resource::<InputMode>();
    app.add_plugins((HudPlugins, HudArtPlugins, HudLayoutPlugin::new(EnterHud)));
    app.add_systems(
        EnterHud,
        (
            crate::hud::quick_commands::spawn_quick_commands,
            spawn_bottom_left_stack,
        ),
    );
    app
}

fn frames(app: &mut App) {
    for _ in 0..FRAMES {
        app.update();
    }
}

fn enter_world(app: &mut App) {
    app.world_mut().resource_mut::<SceneState>().snapshot.stage = kuluu_snapshot::Stage::InZone;
    app.world_mut().run_schedule(EnterHud);
    frames(app);
}

fn hud(edit: impl FnOnce(PluginGroupBuilder) -> PluginGroupBuilder) -> App {
    let mut app = bare_app();
    app.add_plugins(edit(HudPresentationPlugins::new(EnterHud).build()));
    app.update();
    enter_world(&mut app);
    app
}

fn panel_counts(app: &mut App, members: &[Member]) -> Vec<(&'static str, usize)> {
    members
        .iter()
        .filter_map(|member| {
            let count = member.panel?;
            Some((member.name, count(app.world_mut())))
        })
        .collect()
}

/// Nodes that stand on the screen or in a layout region, not inside a panel.
fn panel_roots(world: &mut World) -> usize {
    world
        .query_filtered::<(), (With<Node>, Or<(Without<ChildOf>, With<HudPlace>)>)>()
        .iter(world)
        .count()
}

fn systems_in(app: &mut App, schedule: impl ScheduleLabel, name: &str) -> usize {
    app.world_mut().schedule_scope(schedule, |world, schedule| {
        schedule.initialize(world).unwrap();
        schedule
            .systems()
            .unwrap()
            .filter(|(_, system)| system.name().as_string().ends_with(name))
            .count()
    })
}

fn system_total(app: &App) -> usize {
    app.world()
        .resource::<Schedules>()
        .iter()
        .map(|(_, schedule)| schedule.graph().systems.len())
        .sum()
}

#[test]
fn the_table_names_every_member() {
    let mut without_any = bare_app();
    let group = members().iter().fold(
        HudPresentationPlugins::new(EnterHud).build(),
        |group, member| (member.disable)(group),
    );
    without_any.add_plugins(group);
    assert_eq!(system_total(&without_any), system_total(&bare_app()));
}

/// Each member left out alone: the HUD runs, the other panels spawn, and the
/// shared chrome stays registered once.
#[test]
fn every_member_can_be_left_out_of_a_running_hud() {
    let members = members();
    let full = panel_counts(&mut hud(|group| group), &members);
    for (name, spawned) in &full {
        assert!(*spawned > 0, "{name} spawns no panel");
    }
    for omitted in &members {
        let mut app = hud(omitted.disable);
        let mut want = full.clone();
        for (name, spawned) in &mut want {
            if *name == omitted.name {
                *spawned = 0;
            }
        }
        assert_eq!(
            panel_counts(&mut app, &members),
            want,
            "without {}",
            omitted.name
        );
        for system in ["apply_panel_chrome", "sync_title_strokes"] {
            assert_eq!(
                systems_in(&mut app, Update, system),
                1,
                "{system} without {}",
                omitted.name
            );
        }
    }
}

#[test]
fn zone_change_and_resize_keep_one_of_each_panel() {
    let members = members();
    let mut app = hud(|group| group);
    let window = app
        .world_mut()
        .spawn((Window::default(), PrimaryWindow))
        .id();
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .zone_id = Some(230);
    frames(&mut app);
    let panels = panel_counts(&mut app, &members);
    let roots = panel_roots(app.world_mut());

    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .zone_id = Some(231);
    frames(&mut app);
    assert_eq!(panel_counts(&mut app, &members), panels);
    assert_eq!(panel_roots(app.world_mut()), roots);

    app.world_mut()
        .get_mut::<Window>(window)
        .unwrap()
        .resolution
        .set(800.0, 600.0);
    frames(&mut app);
    assert_eq!(panel_counts(&mut app, &members), panels);
    assert_eq!(panel_roots(app.world_mut()), roots);
}

/// The host ends a session by resetting the snapshot and despawning
/// `InGameEntity` roots. The next entry builds the same HUD again.
#[test]
fn leaving_the_world_leaves_no_panel_and_reentry_rebuilds_one_hud() {
    let members = members();
    let mut app = hud(|group| group);
    let panels = panel_counts(&mut app, &members);
    let roots = panel_roots(app.world_mut());

    let world = app.world_mut();
    world.resource_mut::<SceneState>().end_session();
    let owned: Vec<Entity> = world
        .query_filtered::<Entity, With<InGameEntity>>()
        .iter(world)
        .collect();
    for entity in owned {
        if world.get_entity(entity).is_ok() {
            world.despawn(entity);
        }
    }
    frames(&mut app);
    for (name, left) in panel_counts(&mut app, &members) {
        assert_eq!(left, 0, "{name} outlives the session");
    }
    // The list cursor's side pointer is one hidden node that the whole
    // process shares, not part of a panel.
    let pointers = count::<crate::hud::list_view::ListPointer>(app.world_mut());
    assert!(pointers <= 1);
    assert_eq!(panel_roots(app.world_mut()), pointers);

    enter_world(&mut app);
    assert_eq!(panel_counts(&mut app, &members), panels);
    assert_eq!(panel_roots(app.world_mut()), roots);
}
