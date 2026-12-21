//! Each HUD feature spawns into the layout grid on its own.

use bevy::prelude::*;
use kuluu_render_ui::ui_layout::{HudLayoutNode, HudLayoutPlugin, HudPlace, HudRegion};

/// Each feature spawns alone into the grid. Without one feature, the
/// regions and the surfaces of the other features stay in place.
#[test]
fn omitting_a_feature_leaves_the_regions_and_the_other_features() {
    use crate::hud;

    let features: [(&str, fn(&mut App)); 8] = [
        ("help bar", |app| {
            app.add_systems(Startup, hud::menu_help_bar::spawn_menu_help_bar);
        }),
        ("network", |app| {
            app.add_plugins(hud::network_status::NetworkStatusPlugin::new(Startup));
        }),
        ("chat stack", |app| {
            app.add_systems(Startup, hud::spawn_bottom_left_stack);
        }),
        ("target", |app| {
            app.add_systems(Startup, hud::target_panel::spawn_target_panel);
        }),
        ("party", |app| {
            app.add_systems(Startup, hud::party_frame::spawn_party_frames);
        }),
        ("menu", |app| {
            app.add_systems(Startup, hud::menu::spawn_main_menu);
        }),
        ("status", |app| {
            app.add_plugins(hud::status_sidebar::StatusSidebarPlugin::new(Startup));
        }),
        ("dialog", |app| {
            app.add_systems(Startup, hud::dialog::spawn_dialog_panel);
        }),
    ];
    let feature_app = || {
        let mut app = App::new();
        app.add_plugins(HudLayoutPlugin::new(Startup));
        app.init_resource::<Assets<Image>>()
            .init_resource::<Time>()
            .init_resource::<kuluu_render_core::snapshot::SceneState>();
        app
    };
    // Surfaces per region with the given feature left out.
    let placed = |omitted: Option<usize>| {
        let mut app = feature_app();
        for (index, (_, add)) in features.iter().enumerate() {
            if Some(index) != omitted {
                add(&mut app);
            }
        }
        app.update();
        app.update();
        let world = app.world_mut();
        assert_eq!(
            world.query::<&HudRegion>().iter(world).count(),
            HudRegion::ALL.len()
        );
        let mut counts = std::collections::BTreeMap::new();
        let mut surfaces = world.query_filtered::<(&HudPlace, &ChildOf), Without<HudLayoutNode>>();
        for (place, parent) in surfaces.iter(world) {
            assert_eq!(
                world.get::<HudRegion>(parent.parent()),
                Some(&place.region),
                "each surface is a child of its region"
            );
            *counts
                .entry(format!("{:?}", place.region))
                .or_insert(0usize) += 1;
        }
        let roots = world
            .query_filtered::<(), (With<HudPlace>, Without<ChildOf>)>()
            .iter(world)
            .count();
        assert_eq!(roots, 0, "no surface stays outside the grid");
        counts
    };
    let total =
        |counts: &std::collections::BTreeMap<String, usize>| -> usize { counts.values().sum() };

    let all = placed(None);
    for (index, (name, _)) in features.iter().enumerate() {
        let without = placed(Some(index));
        assert!(total(&without) < total(&all), "{name} places a surface");
        for (region, count) in &without {
            assert!(count <= &all[region], "{name} is independent of {region}");
        }
        let lost: usize = all
            .iter()
            .map(|(region, count)| count - without.get(region).copied().unwrap_or(0))
            .sum();
        let alone = {
            let mut app = feature_app();
            (features[index].1)(&mut app);
            app.update();
            app.update();
            let world = app.world_mut();
            world
                .query_filtered::<(), (With<HudPlace>, Without<HudLayoutNode>)>()
                .iter(world)
                .count()
        };
        assert_eq!(lost, alone, "only the surfaces of {name} are gone");
    }
}
