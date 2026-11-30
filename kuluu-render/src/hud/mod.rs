pub mod auction;
pub mod bazaar_view;
#[cfg(test)]
mod capture_harness;
#[cfg(feature = "enhanced-cast-bar")]
pub mod cast_bar;
pub mod casting_time;
pub mod catalogue_layout;
pub mod catalogue_menu;
pub mod chat_input;
pub mod chat_log_settings;
pub mod chat_mode_label;
pub mod chat_panel;
pub mod check_view;
pub mod chrome;
pub mod combat_vitals;
pub mod combat_vitals_driver;
pub mod combat_vitals_presentation;
pub mod command_menu;
pub mod conquest_cursor;
pub mod conquest_map;
pub mod conquest_presenter;
pub mod region_maps;
pub mod commands_context;
pub mod compass;
pub mod widescan_tracking;
pub mod config_page;
pub mod config_submenu;
pub mod death_prompt;
pub mod delivery;
pub mod detail_badges;
pub mod diagnostics;
pub mod dialog;
pub mod event_query;
pub mod event_subtitle;
pub mod digit_spinner;
pub mod entity_hover_card;
pub mod equipment_screen;
mod gil_panel;
pub mod help_desk;
pub mod linkshell;
pub mod own_bazaar;
pub mod item_bag_tabs;
pub mod item_dat_root;
pub mod item_detail;
pub mod item_grid;
pub mod item_meta;
pub mod item_screen;
pub mod item_ui;
pub mod key_item_detail;
pub mod key_item_window;
pub mod layout;
pub mod list_view;
mod exchange_panes;
mod art;
pub use art::{ClientDatArtPlugin, HudArtPlugins, HudCursorArt, OwnedVectorArtPlugin};
mod menu_cell_art;
pub use menu_cell_art::MenuListCursorArt;
mod menu_list;
#[cfg(feature = "enhanced-shutdown-counter")]
pub mod logout_countdown;
pub mod macro_bar;
pub mod macro_editor;
pub mod macro_menu;
pub mod gauge;
// Depends on `crate::minimap`, which is itself gated off wasm (lib.rs).
pub mod graphics_debug;
#[cfg(not(target_arch = "wasm32"))]
pub mod event_map_preview;
#[cfg(not(target_arch = "wasm32"))]
pub mod map_change;
pub mod map_screen;
pub mod yes_no_prompt;
pub mod menu;
pub mod menu_help_bar;
pub mod mog_house_menu;
pub mod menu_navigation;
pub mod mesh_debug;
pub mod network_status;
pub mod overlay;
pub mod item_preparation;
pub mod preparation_gauge;
pub mod preparation_lifecycle;
mod quick_commands;
pub mod stair_debug;
// (roster mockup deleted — real party/self HUD is party_frame.rs)
pub mod currencies;
pub mod party_frame;
pub mod party_menu;
pub mod party_member_list;
pub mod party_pick_label;
pub mod pool_marker;
pub mod self_fishing;
pub mod shop;
pub mod stack_count;
pub mod stage_bar;
pub mod status_panel;
pub mod status_sidebar;
pub mod status_ribbon;
pub mod status_text;
pub mod style;
pub mod window_effect;
pub mod window_pattern;
pub mod target_panel;
pub mod trade;
#[cfg(feature = "enhanced-treasure-list")]
pub mod treasure_pool;
pub mod treasure_roll;
pub mod treasure_window;
pub mod typography;
pub mod vana_clock;
pub mod view_house;
pub mod weather_icon;
pub mod world_commands;
pub mod zone_flash;

use bevy::picking::{events::PointerPress, pointer::PointerButton};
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

#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct HudVerbosity {
    pub dev_hud: bool,
}

#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct HudPanels {
    pub perf: bool,
    pub target_cycle: bool,
    pub mesh_debug: bool,
    /// Debug noclip (kuluu-q5sn follow-up): bypass the client-side wall clamp
    /// in movement. Grounding stays on. Toggled from the Debug menu NoClip row
    /// or /noclip; both flip this same flag.
    pub noclip: bool,
    /// Enhanced build only: forces the retail weapon draw/sheathe movement
    /// hold back on (the gated build lifts it by default).
    #[cfg(feature = "enhanced-engage-move-lock-off")]
    pub engage_anim_lock: bool,
    /// Debug auto-enter (enternity-style): when on, event-dialog message frames
    /// advance themselves after their read time instead of waiting for Enter.
    /// Choice frames, item lines, text-entry frames, server custom menus, and
    /// the enternity blacklist (Paintbrush of Souls, Geomantic Reservoir) are
    /// not advanced. Toggled from the Debug menu "Auto-Enter CS" row.
    pub auto_enter_cs: bool,
    /// Stair-climber debug: when true, shows the status panel populated by
    /// the input crate's stair detection state (orbs, slopes, classification
    /// counts). Independent from `stair_draw` (whether the in-world gizmos
    /// render); either can be on without the other.
    pub stair_debug: bool,
    /// Draws the in-world stair-climber gizmos (ring orbs, purple march,
    /// head sphere, ramp line). Off = detection still runs (the character
    /// still climbs), just no visuals.
    pub stair_draw: bool,
    /// Graphics-debug panel (win/img/panel metrics). Runtime-only, no persist.
    pub graphics_debug: bool,
    /// Nameplate Debug panel: last-two-tick pass state from the final in-view
    /// nameplate pass (extract/bind/draw counters + far-plate clip position).
    /// Runtime-only, no persist.
    pub nameplate_debug: bool,
    /// Rolling panel-position capture to panelpositions.txt. Runtime-only,
    /// default off so the game does not spam a log unasked. No persist.
    pub position_log: bool,
    /// Party-frame UI Settings panel (Debug menu): layout overrides, bar
    /// toggles, distance readouts, scale. Runtime-only, no persist.
    pub ui_settings: bool,
    /// Debug weather gate (Debug menu Weather row): when true, suppresses the
    /// active-weather modifier (ambient tint/brightness, sun mul, lightning)
    /// and precipitation particles so scene-graphic errors can be isolated.
    /// The zone DAT environment (sky, base ambient, distance fog) is untouched —
    /// that is what the Fog row controls. Runtime-only, no persist.
    pub weather_off: bool,
    /// Debug fog gate (Debug menu Fog row): when true, strips every fog layer
    /// (DAT DistanceFog, volumetric ground haze + its volume entity) so
    /// scene-graphic errors can be isolated. Independent of `weather_off`.
    /// Runtime-only, no persist.
    pub fog_off: bool,
    /// Debug Entity List overlay (Debug menu "Entity List" row): when true,
    /// shows a scrollable dump of every live wire entity from the
    /// EntityTable — id, name, kind, position, status byte, hp%, invis/name-
    /// hidden/dead flags. Mouse wheel scrolls; default off.
    /// Runtime-only, no persist.
    pub entity_list: bool,
}

#[derive(Component)]
pub struct DevHud;

#[derive(Component)]
pub struct BottomLeftStack;

#[derive(Component)]
pub struct ChatTools;

pub const BOTTOM_LEFT_INSET_PX: f32 = style::space::BOTTOM.pt();
pub const BOTTOM_LEFT_ROW_GAP_PX: f32 = 4.0;

pub fn spawn_bottom_left_stack(
    mut commands: Commands,
    mut images: ResMut<Assets<bevy::image::Image>>,
) {
    let icon_placeholder = item_ui::transparent_placeholder(&mut images);
    commands
        .spawn((
            crate::components::InGameEntity,
            BottomLeftStack,
            layout::HudPlace::at(layout::HudRegion::LowerLeft),
            Node {
                width: Val::Percent(50.0),

                height: Val::Auto,
                flex_direction: FlexDirection::ColumnReverse,

                align_items: AlignItems::FlexStart,
                row_gap: Val::Px(BOTTOM_LEFT_ROW_GAP_PX),
                ..default()
            },
        ))
        .with_children(|p| {
            // ColumnReverse: the first child is the bottom row.
            chat_input::spawn_chat_input_as_child(p);
            chat_panel::spawn_chat_panels_as_children(p);
            chat_panel::spawn_chat_tab_bar_as_child(p);
        });

    // The tools stand on the chat log. A window on the log's top edge covers
    // them, so they are a surface of their own.
    commands
        .spawn((
            crate::components::InGameEntity,
            ChatTools,
            layout::HudPlace::at(layout::HudRegion::LowerLeft)
                .order(layout::HudRegion::OVER_CHAT_ORDER),
            Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::FlexStart,
                column_gap: Val::Px(4.0),
                margin: UiRect::bottom(Val::Px(BOTTOM_LEFT_ROW_GAP_PX)),
                ..default()
            },
        ))
        .with_children(|row| {
            row.spawn(Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexStart,
                row_gap: Val::Px(4.0),
                ..default()
            })
            .with_children(|col| {
                #[cfg(not(target_arch = "wasm32"))]
                crate::minimap::spawn_minimap_as_child(col, &mut images);

                item_screen::spawn_item_detail_card_as_child(col, icon_placeholder);

                col.spawn((
                    item_screen::CompassClockCluster,
                    Node {
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::FlexStart,
                        row_gap: Val::Px(4.0),
                        ..default()
                    },
                ))
                .with_children(|cluster| {
                    compass::spawn_compass_as_child(cluster);

                    cluster
                        .spawn(Node {
                            flex_direction: FlexDirection::Row,
                            align_items: AlignItems::Center,
                            column_gap: Val::Px(4.0),
                            ..default()
                        })
                        .with_children(|under| {
                            vana_clock::spawn_vana_clock_as_child(under);
                            weather_icon::spawn_weather_icon_as_child(under);
                        });
                });
            });
            party_pick_label::spawn_party_pick_label_as_child(row);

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
        if index > 0 && (digits.len() - index) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(char::from(digit));
    }
    grouped
}

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        // The HUD scale resolves against this root size.
        app.insert_resource(bevy::text::RemSize(style::ROOT_SIZE));
        app.init_resource::<HudVerbosity>();
        app.init_resource::<HudPanels>();
        // Rare/Alt/Ex art on the item detail cards (kuluu-next-zdd.14.3).
        app.add_plugins((
            detail_badges::DetailBadgesPlugin,
            gil_panel::CurrentGilPlugin,
            typography::HudTypographyPlugin::default(),
            // The list cursor row's slot focus and side pointer.
            list_view::ListCursorPlugin,
            item_grid::StackCountArtPlugin,
            treasure_roll::TreasureRollPlugin,
            treasure_window::TreasureWindowPlugin,
        ));
        // The menu toggles this preference with or without the indicator plugin.
        app.init_resource::<network_status::NetStatusVisible>();
        app.init_resource::<vana_clock::VanaClockVisible>();

        app.init_resource::<menu::DynamicMenu>();

        app.init_resource::<overlay::ActiveOverlay>();
        app.add_plugins((
            chat_panel::ChatPanelPlugin,
            window_effect::WindowEffectPlugin,
        ));
        // One owner for panel fill, frame, and chrome layers (kuluu-next-q7y.6).
        app.init_resource::<chrome::ScanlineTexture>();
        app.add_systems(
            Update,
            (chrome::apply_panel_chrome, style::sync_title_strokes),
        );
        app.add_systems(
            PostUpdate,
            chrome::sync_additive_body.after(bevy::ui::UiSystems::Layout),
        );
        app.init_resource::<mesh_debug::MeshHoverDebug>();
        app.init_resource::<stair_debug::StairDebugSnapshot>();
        app.init_resource::<graphics_debug::GraphicsDebugState>();
        if let Some(render_app) = app.get_sub_app_mut(bevy::render::RenderApp) {
            render_app.add_systems(
                bevy::render::Render,
                graphics_debug::record_surface_size
                    .in_set(bevy::render::RenderSystems::PrepareViews),
            );
        }

        app.init_resource::<status_ribbon::StatusIconCache>();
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
        app.init_resource::<status_panel::StatusPageOpen>();
        app.init_resource::<currencies::CurrencyText>();
        app.init_resource::<party_frame::PartyFrameSettings>();


        app.add_systems(
            PostUpdate,
            item_grid::sync_count_outlines.before(bevy::ui::UiSystems::Content),
        );

        app.init_resource::<shop::ShopScreenState>();
        app.add_message::<shop::ShopRowActivated>();
        // The help bar reads these with or without the auction window plugin.
        app.init_resource::<auction::AuctionScreenState>();
        app.init_resource::<auction::AuctionSellInventory>();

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
                stage_bar::update_stage_bar,
                diagnostics::update_diagnostics.run_if(dev_hud_shown),
                chat_input::update_chat_input,
                menu::update_main_menu.before(menu_list::MenuListSet),
                (
                    diagnostics::update_fps_system,
                    diagnostics::update_draws_system,
                )
                    .run_if(dev_hud_shown),
                shop::record_shop_appraisals,
                (
                    compass::update_compass,
                    compass::update_compass_dots,
                    #[cfg(not(target_arch = "wasm32"))]
                    compass::assign_track_pointer_art,
                    #[cfg(not(target_arch = "wasm32"))]
                    compass::update_compass_track_pointer
                        .after(widescan_tracking::WideScanTrackingSet),
                ),
                #[cfg(not(target_arch = "wasm32"))]
                vana_clock::update_vana_clock
                    .after(crate::minimap::retail::CurrentMapCellSet)
                    .after(widescan_tracking::WideScanTrackingSet),
                #[cfg(target_arch = "wasm32")]
                vana_clock::update_vana_clock.after(widescan_tracking::WideScanTrackingSet),
                party_frame::update_party_frame_system,
                (
                    party_frame::update_ui_settings_system,
                    party_frame::update_party_invite_icon_system,
                ),
                self_fishing::update_fishing_hud,
                (
                    status_ribbon::update_status_ribbon,
                    #[cfg(feature = "enhanced-buff-timers")]
                    status_ribbon::timers::update_status_timers,
                    #[cfg(not(feature = "enhanced-buff-timers"))]
                    status_ribbon::baseline_timer::update_baseline_status_timers,
                    status_ribbon::update_status_ribbon_selection,
                ),
                weather_icon::update_weather_icon,
            ),
        );

        app.add_systems(
            Update,
            (
                party_frame::update_party_dist_text_system,
                party_frame::update_party_row_pointer_system,
            )
                .after(party_frame::update_party_frame_system),
        );

        app.init_resource::<party_frame::ZoneShortNames>()
            .add_systems(
                Update,
                party_frame::load_zone_short_names_system
                    .before(party_frame::update_party_frame_system),
            );

        app.add_systems(
            Update,
            menu::refresh_dynamic_menu_rows.before(menu::update_main_menu),
        );

        app.init_resource::<currencies::CurrencyViewport>()
            .add_systems(
                Update,
                (
                    currencies::update_currency_panel,
                    currencies::update_currency_scrollbar,
                )
                    .chain(),
            );

        app.add_systems(
            Update,
            (
                check_view::update_check_view,
                bazaar_view::update_bazaar_view,
                bazaar_view::update_bazaar_scrollbar.after(bazaar_view::update_bazaar_view),
                status_panel::update_status_page_panel,
                status_panel::close_status_page_outside_status,
            ),
        );
        // Map screen + minimap markers depend on `crate::minimap` (wasm-gated).
        #[cfg(not(target_arch = "wasm32"))]
        app.add_systems(
            Update,
            (
                map_screen::reset_map_screen_on_open,
                map_screen::refresh_change_map_catalog,
                map_screen::load_viewed_map,
                map_screen::update_map_view,
                map_screen::update_map_screen_image,
                map_screen::update_map_screen_markers
                    .after(widescan_tracking::WideScanTrackingSet),
                map_screen::update_map_widescan_dots.after(map_screen::update_map_view),
                map_screen::update_map_placed_markers,
                map_screen::update_map_self_marker,
                map_screen::animate_map_self_marker,
                map_screen::update_map_panel,
                map_screen::update_map_marker_menu,
                map_screen::update_map_side_menu,
                map_screen::publish_stop_tracking_prompt,
                map_screen::update_map_no_map_stamp
                    .after(crate::minimap::retail::MapOwnershipSet),
            ),
        );
        app.add_systems(Update, apply_dev_hud_visibility);
        app.add_systems(Update, vana_clock::apply_vana_clock_visibility);
        #[cfg(feature = "enhanced-buff-tooltips")]
        app.add_systems(Update, status_ribbon::tooltip::update_buff_tooltip);
        #[cfg(feature = "enhanced-cast-bar")]
        app.add_systems(Update, cast_bar::update_cast_bar);

        app.add_systems(
            Update,
            (
                party_frame::party_row_click_system,
                party_frame::ui_settings_click_system,
                menu::menu_mouse_hover_system.in_set(menu_navigation::MenuNavigationSet::Pointer),
                menu::menu_mouse_click_system.in_set(menu_navigation::MenuNavigationSet::Pointer),
            ),
        );

        app.add_systems(
            Update,
            (
                mesh_debug::update_hover_state,
                mesh_debug::update_mesh_debug_hud,
                stair_debug::update_stair_debug_hud,
                graphics_debug::graphics_debug_metrics_system,
                graphics_debug::update_graphics_debug_hud,
                graphics_debug::update_nameplate_debug_hud,
            )
                .chain(),
        );

        if !app.is_plugin_added::<bevy::diagnostic::FrameTimeDiagnosticsPlugin>() {
            app.add_plugins(bevy::diagnostic::FrameTimeDiagnosticsPlugin::default());
        }

        diagnostics::register_visible_meshes_diagnostic(app);
        app.add_systems(PostUpdate, diagnostics::count_visible_meshes_system);
    }
}

/// Bevy's add_systems tuple bound caps at 20 elements, and the main spawner
/// tuple above sits at that limit, so the remaining spawners go in separate
/// calls.
pub fn add_hud_spawners<L: bevy::ecs::schedule::ScheduleLabel + Clone>(app: &mut App, schedule: L) {
    app.add_plugins(layout::HudLayoutPlugin::new(schedule.clone()));
    app.add_plugins(equipment_screen::EquipmentUiPlugin::new(schedule.clone()));
    app.add_plugins(menu_help_bar::MenuHelpBarPlugin::new(schedule.clone()));
    app.add_plugins(chat_mode_label::ChatModeLabelPlugin::new(schedule.clone()));
    app.add_plugins(status_sidebar::StatusSidebarPlugin::new(schedule.clone()));
    app.add_plugins(network_status::NetworkStatusPlugin::new(schedule.clone()));
    app.add_plugins(death_prompt::DeathPresentationPlugin::new(schedule.clone()));
    app.add_plugins((
        delivery::DeliveryPresentationPlugin::new(schedule.clone()),
        key_item_window::KeyItemWindowPlugin::new(schedule.clone()),
        party_member_list::PartyMemberListWindowPlugin::new(schedule.clone()),
        yes_no_prompt::YesNoPromptPlugin::new(schedule.clone()),
    ));
    app.add_systems(schedule.clone(), quick_commands::spawn_quick_commands);
    app.add_plugins(auction::AuctionPresentationPlugin::new(schedule.clone()));
    app.add_systems(
        schedule.clone(),
        (
            spawn_bottom_left_stack,
            diagnostics::spawn_diagnostics,
            menu::spawn_main_menu,
            self_fishing::spawn_fishing_hud,
            party_frame::spawn_party_frames,
            status_ribbon::spawn_status_ribbon,
            mesh_debug::spawn_mesh_debug_hud,
        ),
    );
    app.add_systems(schedule.clone(), stair_debug::spawn_stair_debug_hud);
    app.add_systems(schedule.clone(), graphics_debug::spawn_graphics_debug_hud);
    app.add_systems(schedule.clone(), graphics_debug::spawn_nameplate_debug_hud);

    #[cfg(feature = "enhanced-buff-tooltips")]
    app.add_systems(schedule.clone(), status_ribbon::tooltip::spawn_buff_tooltip);

    #[cfg(feature = "enhanced-cast-bar")]
    app.add_systems(schedule.clone(), cast_bar::spawn_cast_bar);

    #[cfg(feature = "enhanced-treasure-list")]
    app.add_plugins(treasure_pool::TreasurePoolListPlugin::new(schedule.clone()));

    app.add_plugins(item_screen::ItemsWindowPlugin::new(schedule.clone()));
    item_bag_tabs::add_when_enhanced(app);
    entity_hover_card::add_when_enhanced(app, schedule.clone());

    app.add_systems(
        schedule.clone(),
        (
            check_view::spawn_check_view,
            bazaar_view::spawn_bazaar_view,
            status_panel::spawn_status_page_panel,
            currencies::spawn_currency_panel,
        ),
    );
    app.add_plugins((
        shop::ShopPresentationPlugin::new(schedule.clone()),
        dialog::DialogPresentationPlugin::new(schedule.clone()),
        target_panel::TargetPanelPlugin::new(schedule.clone()),
    ));
    // Depends on `crate::minimap` (wasm-gated).
    #[cfg(not(target_arch = "wasm32"))]
    app.add_systems(schedule, map_screen::spawn_map_screen);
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
            ("update", "pulse_engaged_badge_color_system"),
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

    #[test]
    fn bottom_left_stack_spawns_one_compass_with_four_cardinals() {
        let mut world = World::new();
        #[cfg(not(target_arch = "wasm32"))]
        world.init_resource::<Assets<bevy::image::Image>>();
        world.run_system_once(spawn_bottom_left_stack).unwrap();

        assert_eq!(
            world.query::<&compass::CompassPanel>().iter(&world).count(),
            1
        );
        assert_eq!(
            world.query::<&compass::CompassLabel>().iter(&world).count(),
            4
        );
    }
}
#[cfg(all(test, not(target_arch = "wasm32")))]
mod quantity_capture;
