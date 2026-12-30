//! One selectable presentation plugin per HUD panel or window.
//!
//! Each member owns its entities and drawing and reads shared state that
//! [`crate::hud::HudPlugin`] or an input owner provides, so a host can omit a
//! member without breaking unrelated panels. Enhanced members join only when
//! their `enhanced-*` feature is built.

use bevy::app::PluginGroupBuilder;
use bevy::ecs::schedule::{InternedScheduleLabel, ScheduleLabel};
use bevy::prelude::*;

use crate::hud::{
    auction, automaton_equipment, bazaar_view, blue_spell_editor, chat_mode_label, chat_panel,
    check_view, currencies, death_prompt, delivery, dialog, equipment_screen, item_drop_confirm,
    item_grid, item_screen, key_item_window, maze_monger, menu, menu_help_bar, navigation_hud,
    network_status, party_frame, party_member_list, pet_gauge, player_search, row_options,
    self_fishing, shop, status_panel, status_ribbon, status_sidebar, target_panel, treasure_roll,
    treasure_window, yes_no_prompt,
};

/// The HUD's panel and window presentation plugins, each spawning on one
/// host schedule.
///
/// Disable a member to omit its panel, for example
/// `HudPresentationPlugins::new(schedule).build().disable::<TargetPanelPlugin>()`.
pub struct HudPresentationPlugins {
    schedule: InternedScheduleLabel,
}

impl HudPresentationPlugins {
    /// `schedule` spawns every member's entities; it must also run
    /// `spawn_bottom_left_stack`, whose compass slot the navigation readouts
    /// fill.
    pub fn new(schedule: impl ScheduleLabel) -> Self {
        Self {
            schedule: schedule.intern(),
        }
    }
}

impl PluginGroup for HudPresentationPlugins {
    fn build(self) -> PluginGroupBuilder {
        let s = self.schedule;
        let group = PluginGroupBuilder::start::<Self>()
            .add(equipment_screen::EquipmentUiPlugin::new(s))
            .add(automaton_equipment::AutomatonEquipmentUiPlugin::new(s))
            .add(maze_monger::MazeMongerUiPlugin::new(s))
            .add(blue_spell_editor::BlueSpellEditorUiPlugin::new(s))
            .add(menu_help_bar::MenuHelpBarPlugin::new(s))
            .add(chat_mode_label::ChatModeLabelPlugin::new(s))
            .add(status_sidebar::StatusSidebarPlugin::new(s))
            .add(network_status::NetworkStatusPlugin::new(s))
            .add(death_prompt::DeathPresentationPlugin::new(s))
            .add(delivery::DeliveryPresentationPlugin::new(s))
            .add(key_item_window::KeyItemWindowPlugin::new(s))
            .add(party_member_list::PartyMemberListWindowPlugin::new(s))
            .add(row_options::RowOptionsPlugin::new(s))
            .add(player_search::PlayerSearchPresentationPlugin::new(s))
            .add(crate::hud::search_comment::SearchCommentPresentationPlugin::new(s))
            .add(crate::hud::search_criteria::SearchCriteriaPresentationPlugin::new(s))
            .add(yes_no_prompt::YesNoPromptPlugin::new(s))
            .add(auction::AuctionPresentationPlugin::new(s))
            .add(menu::MainMenuPresentationPlugin::new(s))
            .add(item_drop_confirm::ItemDropConfirmPlugin::new(s))
            .add(crate::hud::emote_list::EmoteListUiPlugin::new(s))
            .add(crate::hud::equip_set::EquipSetViewPlugin::new(s))
            .add(item_grid::StackCountArtPlugin)
            .add(status_panel::StatusUiPlugin::new(s))
            .add(currencies::CurrencyPresentationPlugin::new(s))
            .add(crate::hud::friend_list::FriendListPresentationPlugin::new(
                s,
            ))
            .add(crate::hud::blacklist::BlacklistPresentationPlugin::new(s))
            .add(crate::hud::linkshell_concierge::LinkshellConciergePlugin::new(s))
            .add(check_view::CheckViewPresentationPlugin::new(s))
            .add(bazaar_view::BazaarViewPresentationPlugin::new(s))
            .add(self_fishing::FishingPresentationPlugin::new(s))
            .add(item_screen::ItemsWindowPlugin::new(s))
            .add(crate::hud::detail_badges::DetailBadgesPlugin)
            .add(crate::hud::synthesis_result_card::SynthesisResultCardPlugin)
            .add(navigation_hud::NavigationHudPlugin::new(s))
            .add(shop::ShopPresentationPlugin::new(s))
            .add(dialog::DialogPresentationPlugin::new(s))
            .add(target_panel::TargetPanelPlugin::new(s))
            .add(party_frame::PartyFramePlugin::new(s))
            .add(crate::hud::selected_party_icons::SelectedPartyIconsPlugin::new(s))
            .add(pet_gauge::PetGaugePlugin)
            .add(treasure_window::TreasureWindowPlugin)
            .add(treasure_roll::TreasureRollPlugin)
            .add_group(crate::hud::objective_utility::ObjectiveUtilityPlugins)
            .add(crate::hud::conflict_scoreboard::ConflictScoreboardPlugin)
            .add(status_ribbon::StatusRibbonPlugin::new(s))
            .add(chat_panel::ChatPanelPlugin::new(s))
            .add(crate::hud::log_view::LogViewPlugin)
            .add(crate::hud::link_menu::LinkMenuPlugin::new(s))
            .add(crate::hud::phrase_picker::PhrasePickerWindowPlugin);
        #[cfg(not(target_arch = "wasm32"))]
        let group = group.add(crate::hud::map_screen::MapScreenPresentationPlugin::new(s));
        #[cfg(not(target_arch = "wasm32"))]
        let group = group.add(crate::hud::event_area_picker::EventAreaPickerPlugin::new(s));
        #[cfg(feature = "enhanced-buff-tooltips")]
        let group = group.add(crate::hud::status_ribbon::tooltip::BuffTooltipPlugin::new(
            s,
        ));
        #[cfg(feature = "enhanced-cast-bar")]
        let group = group.add(crate::hud::cast_bar::CastBarPlugin::new(s));
        #[cfg(feature = "enhanced-treasure-list")]
        let group = group.add(crate::hud::treasure_pool::TreasurePoolListPlugin::new(s));
        #[cfg(feature = "enhanced-entity-hover-card")]
        let group = group.add(crate::hud::entity_hover_card::EntityHoverCardPlugin::new(s));
        group
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod composition_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::{add_hud_spawners, HudPlugin};

    /// Systems in `schedule` whose name ends with `name`.
    fn systems_named(app: &mut App, schedule: impl ScheduleLabel, name: &str) -> usize {
        app.world_mut().schedule_scope(schedule, |world, schedule| {
            schedule.initialize(world).unwrap();
            schedule
                .systems()
                .unwrap()
                .filter(|(_, system)| system.name().as_string().ends_with(name))
                .count()
        })
    }

    fn hud_app() -> App {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            bevy::asset::AssetPlugin::default(),
            bevy::image::ImagePlugin::default(),
        ));
        app.add_plugins(HudPlugin);
        app
    }

    /// Each member's spawn system, which exists only while it is enabled.
    const SPAWNS: [&str; 21] = [
        "spawn_equipment_screen",
        "spawn_item_screen",
        "spawn_check_view",
        "spawn_bazaar_view",
        "spawn_status_page_panel",
        "spawn_currency_panel",
        "spawn_friend_panels",
        "spawn_main_menu",
        "spawn_fishing_hud",
        "spawn_auction_screen",
        "spawn_shop_panel",
        "spawn_dialog_panel",
        "spawn_target_panel",
        "fill_compass_clock_cluster",
        "spawn_party_frames",
        "spawn_status_ribbon",
        "fill_chat_stack",
        "spawn_map_screen",
        "spawn_network_status",
        "spawn_results_window",
        "spawn_key_item_window",
    ];

    /// The centred panel and the baseline selection window share one set of
    /// pointer answers, with or without the panel.
    #[test]
    fn choice_pointer_answers_have_one_owner_with_or_without_the_panel() {
        use crate::hud::event_query::BaselineEventDialogPlugin;
        for with_panel in [true, false] {
            let mut app = hud_app();
            app.add_plugins(BaselineEventDialogPlugin::new(Startup));
            let group = HudPresentationPlugins::new(Startup).build();
            let group = if with_panel {
                group
            } else {
                group.disable::<dialog::DialogPresentationPlugin>()
            };
            app.add_plugins(group);
            for name in ["dialog_mouse_hover_system", "dialog_mouse_click_system"] {
                assert_eq!(systems_named(&mut app, Update, name), 1, "{name}");
            }
        }
    }

    /// Disabling one member removes its panel and keeps every other one.
    #[test]
    fn each_member_can_be_omitted_alone() {
        fn without<T: Plugin>(omitted: &str) {
            let mut app = hud_app();
            app.add_plugins(HudPresentationPlugins::new(Startup).build().disable::<T>());
            for name in SPAWNS {
                let want = usize::from(name != omitted);
                assert_eq!(
                    systems_named(&mut app, Startup, name),
                    want,
                    "{name} without {omitted}"
                );
            }
        }
        without::<equipment_screen::EquipmentUiPlugin>("spawn_equipment_screen");
        without::<item_screen::ItemsWindowPlugin>("spawn_item_screen");
        without::<check_view::CheckViewPresentationPlugin>("spawn_check_view");
        without::<bazaar_view::BazaarViewPresentationPlugin>("spawn_bazaar_view");
        without::<status_panel::StatusUiPlugin>("spawn_status_page_panel");
        without::<currencies::CurrencyPresentationPlugin>("spawn_currency_panel");
        without::<crate::hud::friend_list::FriendListPresentationPlugin>("spawn_friend_panels");
        without::<crate::hud::blacklist::BlacklistPresentationPlugin>("spawn_blacklist_panels");
        without::<menu::MainMenuPresentationPlugin>("spawn_main_menu");
        without::<auction::AuctionPresentationPlugin>("spawn_auction_screen");
        without::<self_fishing::FishingPresentationPlugin>("spawn_fishing_hud");
        without::<shop::ShopPresentationPlugin>("spawn_shop_panel");
        without::<dialog::DialogPresentationPlugin>("spawn_dialog_panel");
        without::<target_panel::TargetPanelPlugin>("spawn_target_panel");
        without::<navigation_hud::NavigationHudPlugin>("fill_compass_clock_cluster");
        without::<party_frame::PartyFramePlugin>("spawn_party_frames");
        without::<status_ribbon::StatusRibbonPlugin>("spawn_status_ribbon");
        without::<chat_panel::ChatPanelPlugin>("fill_chat_stack");
        without::<crate::hud::map_screen::MapScreenPresentationPlugin>("spawn_map_screen");
        without::<network_status::NetworkStatusPlugin>("spawn_network_status");
        without::<player_search::PlayerSearchPresentationPlugin>("spawn_results_window");
        without::<key_item_window::KeyItemWindowPlugin>("spawn_key_item_window");
    }

    /// The Status page selection, its cleanup and its panel come only from
    /// their plugin; the party frames that show HP and MP stay without it.
    #[test]
    fn the_status_pages_come_only_from_their_plugin() {
        use status_panel::{StatusPageOpen, StatusUiPlugin};
        fn status_systems(app: &mut App) -> [usize; 3] {
            [
                systems_named(app, Startup, "spawn_status_page_panel"),
                systems_named(app, Update, "close_status_page_outside_status"),
                systems_named(app, Update, "update_status_page_panel"),
            ]
        }

        let mut app = hud_app();
        app.add_plugins(
            HudPresentationPlugins::new(Startup)
                .build()
                .disable::<StatusUiPlugin>(),
        );
        assert_eq!(status_systems(&mut app), [0; 3]);
        assert!(!app.world().contains_resource::<StatusPageOpen>());
        assert_eq!(systems_named(&mut app, Startup, "spawn_party_frames"), 1);
        assert_eq!(
            systems_named(&mut app, Update, "update_party_frame_system"),
            1
        );

        let mut app = hud_app();
        assert!(!app.world().contains_resource::<StatusPageOpen>());
        app.add_plugins(HudPresentationPlugins::new(Startup));
        assert_eq!(status_systems(&mut app), [1; 3]);
        assert!(app.world().contains_resource::<StatusPageOpen>());
    }

    /// Omitting the Map window keeps the map state systems that input and
    /// marker persistence rely on, and drops only its drawing.
    #[test]
    fn omitting_the_map_window_keeps_the_map_state() {
        let mut app = hud_app();
        app.add_plugins(
            HudPresentationPlugins::new(Startup)
                .build()
                .disable::<crate::hud::map_screen::MapScreenPresentationPlugin>(),
        );
        assert_eq!(
            systems_named(&mut app, Update, "reset_map_screen_on_open"),
            1
        );
        assert_eq!(
            systems_named(&mut app, Update, "refresh_change_map_catalog"),
            1
        );
        assert_eq!(
            systems_named(&mut app, Update, "update_map_screen_image"),
            0
        );

        let mut app = hud_app();
        app.add_plugins(HudPresentationPlugins::new(Startup));
        assert_eq!(
            systems_named(&mut app, Update, "update_map_screen_image"),
            1
        );
    }

    /// The treasure decision window and the roll column are members too and
    /// can be omitted alone.
    #[test]
    fn the_treasure_members_can_be_omitted_alone() {
        let mut app = hud_app();
        app.add_plugins(HudPresentationPlugins::new(Startup));
        assert_eq!(
            systems_named(&mut app, Update, "present_decision_window"),
            1
        );
        assert_eq!(systems_named(&mut app, Update, "update_roll_cells"), 1);

        let mut app = hud_app();
        app.add_plugins(
            HudPresentationPlugins::new(Startup)
                .build()
                .disable::<treasure_window::TreasureWindowPlugin>(),
        );
        assert_eq!(
            systems_named(&mut app, Update, "present_decision_window"),
            0
        );
        assert_eq!(systems_named(&mut app, Update, "update_roll_cells"), 1);
    }

    /// The authored stack digits are a member too. Omitting them keeps the
    /// fallback count outlines that HudPlugin owns.
    #[test]
    fn omitting_stack_count_art_keeps_the_fallback_outlines() {
        let mut app = hud_app();
        app.add_plugins(HudPresentationPlugins::new(Startup));
        assert_eq!(systems_named(&mut app, PostUpdate, "project_counts"), 1);
        assert_eq!(
            systems_named(&mut app, PostUpdate, "sync_count_outlines"),
            1
        );

        let mut app = hud_app();
        app.add_plugins(
            HudPresentationPlugins::new(Startup)
                .build()
                .disable::<item_grid::StackCountArtPlugin>(),
        );
        assert_eq!(systems_named(&mut app, PostUpdate, "project_counts"), 0);
        assert_eq!(
            systems_named(&mut app, PostUpdate, "sync_count_outlines"),
            1
        );
    }

    /// The help toolbar and its marquee come only from their plugin, one of
    /// each; without it the ribbon and the chat log still spawn.
    #[test]
    fn the_help_toolbar_comes_only_from_its_plugin() {
        use crate::hud::menu_help_bar::MenuHelpBarPlugin;
        fn toolbar_systems(app: &mut App) -> [usize; 8] {
            [
                systems_named(app, Startup, "spawn_menu_help_bar"),
                systems_named(app, Update, "update_menu_help_bar"),
                systems_named(app, Update, "sync_repeat"),
                systems_named(app, Update, "advance_empty_fade"),
                systems_named(app, Update, "paint_empty_fade"),
                systems_named(app, PostUpdate, "scroll_lanes"),
                systems_named(app, PostUpdate, "show_downloading"),
                systems_named(app, PostUpdate, "exclude_covered_name_box"),
            ]
        }

        let mut app = hud_app();
        app.add_plugins(
            HudPresentationPlugins::new(Startup)
                .build()
                .disable::<MenuHelpBarPlugin>(),
        );
        assert_eq!(toolbar_systems(&mut app), [0; 8]);
        assert_eq!(systems_named(&mut app, Startup, "spawn_status_ribbon"), 1);
        assert_eq!(systems_named(&mut app, Startup, "fill_chat_stack"), 1);

        let mut app = hud_app();
        app.add_plugins(HudPresentationPlugins::new(Startup));
        assert_eq!(toolbar_systems(&mut app), [1; 8]);
    }

    /// The badge row is a presentation member that can be omitted alone.
    #[test]
    fn the_badge_row_can_be_omitted_alone() {
        let mut app = hud_app();
        app.add_plugins(HudPresentationPlugins::new(Startup));
        assert_eq!(systems_named(&mut app, Update, "draw_detail_badges"), 1);

        let mut app = hud_app();
        app.add_plugins(
            HudPresentationPlugins::new(Startup)
                .build()
                .disable::<crate::hud::detail_badges::DetailBadgesPlugin>(),
        );
        assert_eq!(systems_named(&mut app, Update, "draw_detail_badges"), 0);
        assert_eq!(systems_named(&mut app, Startup, "spawn_item_screen"), 1);
    }

    /// The baseline spawners add the whole group once.
    #[test]
    fn the_spawners_add_every_member_once() {
        let mut app = hud_app();
        add_hud_spawners(&mut app, Startup);
        for name in SPAWNS {
            assert_eq!(systems_named(&mut app, Startup, name), 1, "{name}");
        }
        assert!(app.is_plugin_added::<death_prompt::DeathPresentationPlugin>());
        assert!(app.is_plugin_added::<delivery::DeliveryPresentationPlugin>());
        assert!(app.is_plugin_added::<auction::AuctionPresentationPlugin>());
    }
}
