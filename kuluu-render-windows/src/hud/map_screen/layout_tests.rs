use super::*;
use crate::hud::menu_list::{MenuListPlugin, MenuListSet, MenuListSlot};
use crate::hud::row_budget_probe::{app, assert_rows_clear, cases, rects, settle};
use kuluu_render_ui::input_mode::MenuStack;
use kuluu_snapshot::WidescanEntry;

#[test]
fn the_list_stays_clear_of_the_log_at_each_size_and_scale() {
    for (window, scale) in cases() {
        let mut laid = app(window, scale);
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Map);
        laid.insert_resource(InputMode::Menu(stack))
            .insert_resource(MapScreenState {
                mode: MapSubMode::WideScan,
                ..Default::default()
            })
            .init_resource::<SceneState>()
            .init_resource::<MapMarkers>()
            .init_resource::<ChangeMapCatalog>()
            .init_resource::<crate::hud::map_party_markers::MapPartySnapshot>()
            .add_plugins(MenuListPlugin)
            .add_systems(Startup, spawn_map_screen)
            .add_systems(
                Update,
                (list_scroll::update_list_scrollbar, update_map_panel)
                    .chain()
                    .before(MenuListSet),
            );
        // Names that wrap to the row's two lines.
        laid.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .widescan
            .entries = (1..=30)
            .map(|act_index| WidescanEntry {
                act_index,
                level: 1,
                kind: ffxi_proto::map::tracking::kind::MOB,
                rel_x: 1,
                rel_z: 1,
                name: "Goblin Pathfinder".into(),
            })
            .collect();
        settle(&mut laid);
        let case = format!("{window} x{scale}");
        let frame = rects::<With<MapPanelRoot>>(&mut laid)[0];
        let rows = rects::<With<MenuListSlot>>(&mut laid);
        assert_rows_clear(
            &mut laid,
            frame,
            &rows,
            WIDESCAN_ROW_PITCH.pt() * scale,
            &case,
        );
        let page = laid.world().resource::<MapScreenState>().page_rows();
        assert_eq!(rows.len(), page, "{case}");
        if scale == 1.0 {
            assert_eq!(page, WIDESCAN_VISIBLE_ROWS, "{case}");
        }
    }
}
