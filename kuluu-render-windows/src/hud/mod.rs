pub mod action_names;
pub mod alter_ego_panel;
mod art;
pub mod auction;
pub mod automaton_equipment;
pub mod bazaar_view;
pub mod blue_spell_editor;
#[cfg(test)]
mod capture_harness;
#[cfg(feature = "enhanced-cast-bar")]
pub mod cast_bar;
pub mod casting_time;
pub mod casting_time_pane;
pub mod catalogue_layout;
pub mod catalogue_menu;
pub mod character_summary;
pub mod chat_input;
pub mod chat_log_settings;
pub mod chat_mode_label;
pub mod chat_panel;
pub mod check_view;
pub mod chocobet;
pub mod chrome;
#[cfg(test)]
mod chrome_audit;
mod combat_readout;
pub mod combat_vitals;
pub mod combat_vitals_driver;
pub mod combat_vitals_presentation;
pub mod command_menu;
#[cfg(test)]
mod row_budget_probe;
pub use kuluu_render_ui::commands_context;
pub mod compass;
pub mod config_page;
pub mod config_submenu;
pub mod conflict_scoreboard;
pub mod conquest_cursor;
pub mod conquest_map;
pub mod conquest_presenter;
pub mod death_prompt;
pub mod delivery;
pub mod detail_badges;
mod detail_line_fit;
pub mod diagnostics;
pub mod dialog;
pub mod digit_spinner;
pub mod downloading_indicator;
mod element_art;
pub mod entity_hover_card;
pub mod equipment_screen;
// Its rows come from `map_change`, which is itself gated off wasm.
#[cfg(not(target_arch = "wasm32"))]
pub mod event_area_picker;
pub mod event_input_bar;
pub mod event_item_card;
pub mod event_item_help;
pub mod event_query;
pub mod event_subtitle;
pub mod event_text_roll;
pub mod event_timer;
mod exchange_panes;
pub mod fish_ranking;
mod gil_panel;
pub mod help_desk;
pub mod help_desk_list;
pub mod help_desk_page;
pub mod icon_cell;
pub mod info_icon;
pub mod item_bag_tabs;
pub mod item_container_access;
pub mod item_dat_root;
pub mod item_detail;
pub mod item_drop_confirm;
pub mod item_grid;
pub mod item_meta;
pub mod item_name_tone;
pub mod item_screen;
pub mod item_ui;
pub mod key_item_detail;
pub mod key_item_window;
#[cfg(test)]
mod layout_features_tests;
#[cfg(test)]
mod left_stack_table;
pub mod linkshell_concierge;
pub mod rank_icon;
pub use kuluu_render_ui::ui_layout as layout;
pub mod link_menu;
pub mod linkshell;
pub mod list_hover;
pub mod list_page_turn;
pub mod list_view;
pub mod log_view;
pub mod own_bazaar;
pub mod phrase_picker;
mod region_map_markers;
pub mod region_maps;
pub mod search_comment;
pub mod search_criteria;
pub mod software_keyboard;
pub mod speaker_panel;
#[cfg(test)]
mod spell_catalog_input_tests;
pub mod state_mark;
pub mod synthesis;
pub mod synthesis_result_card;
pub mod tinted_text;
pub mod widescan_tracking;
pub use art::{
    client_dat_lettering, hud_text_font, owned_font, ClientDatArtPlugin, FontRole, HudArtPlugins,
    HudCursorArt, HudFonts, HudLettering, OwnedVectorArtPlugin,
};
mod menu_cell_art;
pub use menu_cell_art::MenuListCursorArt;
pub mod emote_list;
pub mod equip_set;
pub mod gauge;
#[cfg(feature = "enhanced-shutdown-counter")]
pub mod logout_countdown;
pub mod macro_bar;
pub mod macro_editor;
pub mod macro_menu;
pub mod maze_monger;
mod menu_field;
mod menu_list;
mod name_face;
mod pixel_shape;
// Depends on `crate::minimap`, which is itself gated off wasm (lib.rs).
#[cfg(not(target_arch = "wasm32"))]
pub mod event_map_preview;
#[cfg(not(target_arch = "wasm32"))]
pub mod event_picture;
pub mod graphics_debug;
pub mod interaction_lock;
pub mod item_preparation;
#[cfg(not(target_arch = "wasm32"))]
pub mod map_change;
#[cfg(not(target_arch = "wasm32"))]
pub mod map_party_markers;
#[cfg(not(target_arch = "wasm32"))]
pub mod map_screen;
#[cfg(not(target_arch = "wasm32"))]
pub mod map_teleport_markers;
pub mod menu;
pub mod menu_help_bar;
pub mod menu_navigation;
pub mod mesh_debug;
pub mod mog_house_menu;
pub mod mog_layout_list;
pub mod mog_mannequin;
pub mod navigation_hud;
pub mod network_status;
pub mod objective_utility;
pub mod overlay;
pub mod preparation_admission;
#[cfg(not(target_arch = "wasm32"))]
pub mod preparation_clock;
pub mod preparation_gauge;
pub mod preparation_lifecycle;
pub mod presentation;
mod quick_commands;
pub mod session_exit_prompt;
pub mod stair_debug;
pub mod yes_no_prompt;
// (roster mockup deleted — real party/self HUD is party_frame.rs)
pub mod blacklist;
pub mod currencies;
pub mod friend_list;
pub mod gm_tell;
pub mod monster_filter;
pub mod monster_grid;
pub mod monster_list;
mod monster_sidebar;
pub mod party_frame;
pub mod party_member_list;
pub mod party_menu;
pub mod pet_gauge;
pub mod player_search;
pub mod pool_marker;
pub mod progression_panel;
pub mod row_options;
pub mod self_fishing;
pub mod shop;
pub mod stack_count;
pub mod stage_bar;
pub mod status_panel;
pub mod status_ribbon;
pub mod status_sidebar;
pub mod status_text;
pub use kuluu_render_ui::ui_style as style;
pub mod quest_journal;
pub mod selected_party_icons;
pub mod target_panel;
pub mod trade;
#[cfg(feature = "enhanced-treasure-list")]
pub mod treasure_pool;
pub mod treasure_roll;
pub mod treasure_window;
pub mod trust_ascension_panel;
pub mod typography;
pub mod unity_info;
pub mod vana_clock;
pub mod vanabout_detail;
pub mod vanabout_list;
pub mod view_house;
pub mod weather_icon;
pub mod window_effect;
pub mod window_pane;
pub mod window_pattern;
pub mod world_commands;
pub mod zone_flash;

use crate::hud::style::pt;
use bevy::picking::{
    events::{PointerClick, PointerPress, PointerRelease},
    pointer::PointerButton,
};
use bevy::prelude::*;

pub(crate) fn primary_pressed_rows<'a, T: Component>(
    presses: &mut MessageReader<PointerPress>,
    rows: &'a Query<&T>,
    parents: &Query<&ChildOf>,
) -> Vec<&'a T> {
    let mut seen = bevy::platform::collections::HashSet::<Entity>::default();
    presses
        .read()
        .filter(|press| press.button == PointerButton::Primary)
        .filter_map(|press| {
            std::iter::once(press.entity)
                .chain(parents.iter_ancestors(press.entity))
                .find_map(|entity| rows.get(entity).ok().map(|row| (entity, row)))
        })
        .filter_map(|(entity, row)| seen.insert(entity).then_some(row))
        .collect()
}

/// Rows on which the primary button came up. The reference confirms the row under the pointer at
/// the release, wherever the press was (docs/charts/input-window-pointer.md#every-window). A
/// release that ends a press on a scroll bar never gets here.
pub(crate) fn primary_released_rows<'a, T: Component>(
    releases: &mut MessageReader<PointerRelease>,
    rows: &'a Query<&T>,
    parents: &Query<&ChildOf>,
) -> Vec<&'a T> {
    let mut seen = bevy::platform::collections::HashSet::<Entity>::default();
    releases
        .read()
        .filter(|release| release.button == PointerButton::Primary)
        .filter_map(|release| {
            std::iter::once(release.entity)
                .chain(parents.iter_ancestors(release.entity))
                .find_map(|entity| rows.get(entity).ok().map(|row| (entity, row)))
        })
        .filter_map(|(entity, row)| seen.insert(entity).then_some(row))
        .collect()
}

/// Rows whose primary button press and release both landed on them. A press that drags off the
/// row and releases elsewhere is no click, so it activates nothing.
pub(crate) fn primary_clicked_rows<'a, T: Component>(
    clicks: &mut MessageReader<PointerClick>,
    rows: &'a Query<&T>,
    parents: &Query<&ChildOf>,
) -> Vec<&'a T> {
    let mut seen = bevy::platform::collections::HashSet::<Entity>::default();
    clicks
        .read()
        .filter(|click| click.button == PointerButton::Primary)
        .filter_map(|click| {
            std::iter::once(click.entity)
                .chain(parents.iter_ancestors(click.entity))
                .find_map(|entity| rows.get(entity).ok().map(|row| (entity, row)))
        })
        .filter_map(|(entity, row)| seen.insert(entity).then_some(row))
        .collect()
}

#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct HudVerbosity {
    pub dev_hud: bool,
}

pub use kuluu_render_core::debug_panels::HudPanels;

#[derive(Component)]
pub struct DevHud;

#[derive(Component)]
#[require(kuluu_render_ui::row_budget::ListFloor)]
pub struct BottomLeftStack;

#[derive(Component)]
pub struct ChatTools;

pub const BOTTOM_LEFT_INSET_PX: f32 = style::space::BOTTOM.pt();
pub const BOTTOM_LEFT_ROW_GAP_PX: f32 = 4.0;

pub fn spawn_bottom_left_stack(
    mut commands: Commands,
    mut images: ResMut<Assets<bevy::image::Image>>,
    #[cfg(not(target_arch = "wasm32"))] minimap: Option<Res<crate::minimap::MinimapVisible>>,
) {
    let icon_placeholder = item_ui::transparent_placeholder(&mut images);
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            BottomLeftStack,
            layout::HudPlace::at(layout::HudRegion::LowerLeft),
            Node {
                width: Val::Percent(50.0),

                height: Val::Auto,
                flex_direction: FlexDirection::ColumnReverse,

                align_items: AlignItems::FlexStart,
                row_gap: pt(BOTTOM_LEFT_ROW_GAP_PX),
                ..default()
            },
        ))
        .with_children(|p| {
            // ColumnReverse: the first child is the bottom row.
            // ChatPanelPlugin adds the log windows and tab bar above it.
            chat_input::spawn_chat_input_as_child(p);
        });

    // The tools stand on the chat log. A window on the log's top edge covers
    // them, so they are a surface of their own.
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            ChatTools,
            layout::HudPlace::at(layout::HudRegion::LowerLeft)
                .order(layout::HudRegion::OVER_CHAT_ORDER),
            Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::FlexStart,
                column_gap: pt(4.0),
                margin: UiRect::bottom(pt(BOTTOM_LEFT_ROW_GAP_PX)),
                ..default()
            },
        ))
        .with_children(|row| {
            row.spawn(Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexStart,
                row_gap: pt(4.0),
                ..default()
            })
            .with_children(|col| {
                #[cfg(not(target_arch = "wasm32"))]
                if minimap.is_some() {
                    crate::minimap::spawn_minimap_as_child(col, &mut images);
                }

                item_screen::spawn_item_detail_card_as_child(col, icon_placeholder.clone());
                event_item_card::spawn_event_item_card_as_child(col, icon_placeholder.clone());
                synthesis_result_card::spawn_synthesis_result_card_as_child(col, icon_placeholder);

                // NavigationHudPlugin fills this slot with the compass,
                // clock and weather icon.
                col.spawn((
                    item_screen::CompassClockCluster,
                    // The insets place the cluster while it leaves out of the flow.
                    Node {
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::FlexStart,
                        row_gap: pt(4.0),
                        left: pt(0.0),
                        bottom: pt(0.0),
                        ..default()
                    },
                    // A window that takes the place draws over the leaving compass.
                    ZIndex(-1),
                ));
            });
        });
}

/// Run condition: the developer HUD is shown. Its readouts skip updates
/// while hidden, so hidden text does not relayout every frame.
pub fn dev_hud_shown(verbosity: Option<Res<HudVerbosity>>) -> bool {
    verbosity.is_some_and(|verbosity| verbosity.dev_hud)
}

pub fn apply_dev_hud_visibility(
    verbosity: Res<HudVerbosity>,
    mut q: Query<&mut Visibility, With<DevHud>>,
) {
    if !verbosity.is_changed() {
        return;
    }
    let want = if verbosity.dev_hud {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for mut v in q.iter_mut() {
        if *v != want {
            *v = want;
        }
    }
}

pub fn format_timer(secs: u32) -> String {
    let (h, m, s) = (secs / 3600, (secs % 3600) / 60, secs % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// Group a HUD counter into three-digit groups with commas.
pub(crate) fn format_grouped_u32(value: u32) -> String {
    let digits = value.to_string();
    let mut grouped = String::with_capacity(digits.len() + digits.len().saturating_sub(1) / 3);
    for (index, digit) in digits.bytes().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(char::from(digit));
    }
    grouped
}

/// The HUD composition: [`HudPlugin`] and the faces of the observed HUD roles.
/// `set` the [`typography::HudTypographyPlugin`] member to change the face, or
/// disable it to keep the body face.
pub struct HudPlugins;

impl PluginGroup for HudPlugins {
    fn build(self) -> bevy::app::PluginGroupBuilder {
        bevy::app::PluginGroupBuilder::start::<Self>()
            .add(HudPlugin)
            .add(typography::HudTypographyPlugin::default())
    }
}

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        // The HUD scale resolves against this root size.
        app.insert_resource(bevy::text::RemSize(style::ROOT_SIZE));
        app.init_resource::<HudVerbosity>();
        app.init_resource::<HudPanels>();
        app.add_plugins((
            gil_panel::CurrentGilPlugin,
            // The list cursor row's slot focus and side pointer.
            list_view::ListCursorPlugin,
            vana_clock::HostClockPlugin,
        ));
        // The menu toggles this preference with or without the indicator plugin.
        app.init_resource::<network_status::NetStatusVisible>();
        app.init_resource::<vana_clock::VanaClockVisible>();

        app.init_resource::<menu::DynamicMenu>();

        app.init_resource::<overlay::ActiveOverlay>();
        app.add_plugins(window_effect::WindowEffectPlugin);
        // The chat input owner writes these with or without the log windows.
        app.init_resource::<chat_panel::ActiveChatTab>()
            .init_resource::<chat_panel::ChatScroll>()
            .init_resource::<chat_panel::BattleScroll>();
        // One owner for panel fill, frame, and chrome layers (kuluu-next-q7y.6).
        app.init_resource::<chrome::ScanlineTexture>();
        app.add_systems(
            Update,
            (
                chrome::apply_panel_chrome,
                chrome::sync_top_rule_gap.after(chrome::apply_panel_chrome),
                style::sync_title_strokes,
            ),
        );
        app.add_systems(
            PostUpdate,
            (
                chrome::sync_additive_body.after(bevy::ui::UiSystems::Layout),
                chrome::sync_alpha_body
                    .after(chrome::sync_additive_body)
                    .run_if(resource_exists::<Assets<kuluu_render_ui::ui_element_atlas::UiAlphaMaterial>>),
            ),
        );
        app.init_resource::<mesh_debug::MeshHoverDebug>();
        app.init_resource::<stair_debug::StairDebugSnapshot>();
        app.init_resource::<graphics_debug::GraphicsDebugState>();

        // The options menu and the host write these with or without the ribbon.
        app.init_resource::<status_ribbon::StatusTimerDisplay>();
        app.init_resource::<status_ribbon::StatusIconDatRoot>();

        app.init_resource::<item_dat_root::ItemDatRoot>();
        app.init_resource::<item_dat_root::ItemIconCache>();
        app.init_resource::<item_detail::SortOptions>();
        app.add_plugins(item_detail::ItemAutoSortPlugin);
        app.init_resource::<item_detail::ItemMenuFocus>();
        app.init_resource::<item_screen::ItemScreenContainer>();
        app.init_resource::<item_screen::ItemListViewport>();
        #[cfg(not(target_arch = "wasm32"))]
        {
            app.init_resource::<map_screen::MapScreenDots>();
            app.init_resource::<map_screen::MapWidescanDots>();
            app.init_resource::<map_screen::MapScreenState>();
            app.init_resource::<map_screen::MapMarkers>();
            app.init_resource::<map_screen::ViewedMap>();
            app.init_resource::<map_screen::MapView>();
            app.init_resource::<map_screen::ChangeMapCatalog>();
        }

        app.init_resource::<check_view::CheckTarget>();
        app.init_resource::<bazaar_view::BazaarScreenState>();
        app.init_resource::<party_frame::PartyFrameSettings>();

        app.add_systems(
            PostUpdate,
            item_grid::sync_count_outlines.before(bevy::ui::UiSystems::Content),
        );

        app.init_resource::<shop::ShopScreenState>();
        app.add_message::<shop::ShopRowActivated>();

        if !app.is_plugin_added::<menu_list::MenuListPlugin>() {
            app.add_plugins(menu_list::MenuListPlugin);
        }
        app.add_plugins(quick_commands::QuickCommandsPanelPlugin);

        app.add_message::<menu::MenuRowActivated>();
        app.add_message::<menu_navigation::MenuProviderHovered>();
        app.add_message::<item_detail::InventorySortRequested>();

        app.add_systems(
            Update,
            (
                chat_input::update_chat_input,
                chat_input::place_ime_candidates,
                shop::record_shop_appraisals,
            ),
        );

        // The linkshell window reads zone short names too.
        app.init_resource::<party_frame::ZoneShortNames>()
            .add_systems(Update, party_frame::load_zone_short_names_system);

        // The input owner and the help bar read these rows with or without
        // the drawn menu.
        app.add_systems(Update, menu::refresh_dynamic_menu_rows);

        // The Map window's state systems; its drawing is
        // `map_screen::MapScreenPresentationPlugin`. Both depend on
        // `crate::minimap` (wasm-gated).
        #[cfg(not(target_arch = "wasm32"))]
        app.add_systems(
            Update,
            (
                map_screen::reset_map_screen_on_open,
                map_screen::publish_map_route_chart
                    .after(map_screen::reset_map_screen_on_open)
                    .after(crate::minimap::retail::CurrentMapCellSet)
                    .in_set(map_screen::MapRouteChartSet),
                map_screen::refresh_change_map_catalog,
            ),
        );

        // The performance HUD reads frame time with or without the developer HUD.
        if !app.is_plugin_added::<bevy::diagnostic::FrameTimeDiagnosticsPlugin>() {
            app.add_plugins(bevy::diagnostic::FrameTimeDiagnosticsPlugin::default());
        }
    }
}

/// Adds the baseline HUD surfaces, each spawned on `schedule`.
///
/// The developer HUD is not one of them: hosts add
/// [`diagnostics::HudDiagnosticsPlugin`] where they want it.
pub fn add_hud_spawners<L: bevy::ecs::schedule::ScheduleLabel + Clone>(app: &mut App, schedule: L) {
    app.add_plugins(layout::HudLayoutPlugin::new(schedule.clone()));
    app.add_plugins(presentation::HudPresentationPlugins::new(schedule.clone()));
    app.add_systems(schedule.clone(), quick_commands::spawn_quick_commands);
    app.add_systems(schedule, spawn_bottom_left_stack);
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    #[test]
    fn groups_hud_counters_in_threes() {
        assert_eq!(format_grouped_u32(999), "999");
        assert_eq!(format_grouped_u32(1_000), "1,000");
        assert_eq!(format_grouped_u32(7_799), "7,799");
        assert_eq!(format_grouped_u32(43_000), "43,000");
    }

    /// Systems in `schedule` whose name ends with `name`.
    fn systems_named(
        app: &mut App,
        schedule: impl bevy::ecs::schedule::ScheduleLabel,
        name: &str,
    ) -> usize {
        let world = app.world_mut();
        world.schedule_scope(schedule, |world, schedule| {
            schedule.initialize(world).unwrap();
            schedule
                .systems()
                .unwrap()
                .filter(|(_, system)| system.name().as_string().ends_with(name))
                .count()
        })
    }

    #[test]
    fn the_hud_group_exposes_its_typography_as_a_member() {
        use typography::HudTypographyPlugin;
        let group = HudPlugins.build();
        assert!(group.enabled::<HudPlugin>());
        assert!(group.enabled::<HudTypographyPlugin>());
        let group = group.disable::<HudTypographyPlugin>();
        assert!(!group.enabled::<HudTypographyPlugin>());
        assert!(group.enabled::<HudPlugin>());
    }

    /// The HUD composes one Items window owner whose stages order without a
    /// cycle against the menu rows and list sets around them.
    #[test]
    fn the_hud_composes_one_items_window_owner() {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            bevy::asset::AssetPlugin::default(),
            bevy::image::ImagePlugin::default(),
        ));
        app.add_plugins(HudPlugin);
        add_hud_spawners(&mut app, Startup);

        assert!(app.is_plugin_added::<item_screen::ItemsWindowPlugin>());
        assert_eq!(systems_named(&mut app, Startup, "spawn_item_screen"), 1);
        assert_eq!(systems_named(&mut app, Update, "update_item_screen"), 1);
        assert_eq!(
            systems_named(&mut app, Update, "item_row_mouse_click_system"),
            1
        );
        assert_eq!(
            systems_named(&mut app, Update, "refresh_dynamic_menu_rows"),
            1
        );
    }

    /// The shop window, the centred event panel and the target panel each
    /// have one presentation owner. Shop appraisals stay with the HUD's
    /// shared state.
    #[test]
    fn the_hud_composes_one_owner_per_extracted_window() {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            bevy::asset::AssetPlugin::default(),
            bevy::image::ImagePlugin::default(),
        ));
        app.add_plugins(HudPlugin);
        assert_eq!(systems_named(&mut app, Update, "record_shop_appraisals"), 1);
        assert_eq!(
            systems_named(&mut app, Update, "update_shop_panel_system"),
            0
        );
        assert!(app.world().contains_resource::<shop::ShopScreenState>());

        add_hud_spawners(&mut app, Startup);
        assert!(app.is_plugin_added::<shop::ShopPresentationPlugin>());
        assert!(app.is_plugin_added::<dialog::DialogPresentationPlugin>());
        assert!(app.is_plugin_added::<target_panel::TargetPanelPlugin>());
        assert!(app.is_plugin_added::<navigation_hud::NavigationHudPlugin>());
        for (schedule, name) in [
            ("startup", "spawn_shop_panel"),
            ("startup", "spawn_dialog_panel"),
            ("update", "update_shop_panel_system"),
            ("update", "shop_mouse_click_system"),
            ("update", "update_dialog_panel_system"),
            ("update", "dialog_mouse_click_system"),
            ("update", "record_shop_appraisals"),
            ("startup", "spawn_target_panel"),
            ("update", "update_target_panel_system"),
            ("update", "update_target_lock_art_system"),
            ("startup", "fill_compass_clock_cluster"),
            ("update", "update_compass"),
            ("update", "update_vana_clock"),
            ("update", "update_weather_icon"),
            ("startup", "spawn_party_frames"),
            ("update", "update_party_frame_system"),
            ("update", "party_row_click_system"),
            ("update", "load_zone_short_names_system"),
        ] {
            let count = match schedule {
                "startup" => systems_named(&mut app, Startup, name),
                _ => systems_named(&mut app, Update, name),
            };
            assert_eq!(count, 1, "{name}");
        }
        // The hover card has no reference counterpart, so baseline omits it.
        #[cfg(not(feature = "enhanced-entity-hover-card"))]
        {
            assert_eq!(
                systems_named(&mut app, Startup, "spawn_entity_hover_card"),
                0
            );
            assert_eq!(
                systems_named(&mut app, Update, "update_entity_hover_card_system"),
                0
            );
        }
    }

    /// The HUD and its spawners add no developer readout; the diagnostics
    /// plugin adds each one once.
    #[test]
    fn the_developer_hud_comes_only_from_its_plugin() {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            bevy::asset::AssetPlugin::default(),
            bevy::image::ImagePlugin::default(),
        ));
        app.add_plugins(HudPlugin);
        add_hud_spawners(&mut app, Startup);
        let developer = [
            ("startup", "spawn_diagnostics"),
            ("startup", "spawn_graphics_debug_hud"),
            ("update", "update_stage_bar"),
            ("update", "update_graphics_debug_hud"),
            ("postupdate", "count_visible_meshes_system"),
        ];
        let count = |app: &mut App, schedule: &str, name: &str| match schedule {
            "startup" => systems_named(app, Startup, name),
            "update" => systems_named(app, Update, name),
            _ => systems_named(app, PostUpdate, name),
        };
        for (schedule, name) in developer {
            assert_eq!(count(&mut app, schedule, name), 0, "{name}");
        }
        assert!(app
            .world()
            .contains_resource::<graphics_debug::GraphicsDebugState>());

        app.add_plugins(diagnostics::HudDiagnosticsPlugin::new(Startup));
        for (schedule, name) in developer {
            assert_eq!(count(&mut app, schedule, name), 1, "{name}");
        }
    }

    /// The stack places one empty compass and clock slot; the navigation
    /// plugin owns what goes in it.
    #[test]
    fn bottom_left_stack_places_one_empty_compass_clock_slot() {
        let mut world = World::new();
        #[cfg(not(target_arch = "wasm32"))]
        world.init_resource::<Assets<bevy::image::Image>>();
        world.run_system_once(spawn_bottom_left_stack).unwrap();

        let mut slots =
            world.query_filtered::<Option<&Children>, With<item_screen::CompassClockCluster>>();
        let slots: Vec<_> = slots.iter(&world).collect();
        assert_eq!(slots.len(), 1);
        assert!(slots[0].is_none_or(|children| children.is_empty()));
        assert_eq!(
            world.query::<&compass::CompassPanel>().iter(&world).count(),
            0
        );
    }
}
#[cfg(all(test, not(target_arch = "wasm32")))]
mod quantity_capture;
