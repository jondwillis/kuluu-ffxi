use super::super::menu_navigation::MenuProjection;
use super::*;

pub(super) fn spawn(
    surface: &mut ChildSpawnerCommands,
    route: MenuRoute,
    root: &MenuProjection,
    cursor: usize,
    focused: bool,
) {
    surface
        .spawn((CataloguePanel, right_menu_column()))
        .with_children(|column| {
            column.spawn((
                Text::new(if route == MenuRoute::Magic {
                    "Magic Spells"
                } else {
                    "Abilities"
                }),
                style::text_font(style::text_size::SMALL),
                style::text_outline(),
                TextColor(style::theme::TEXT),
                TextLayout::justify(Justify::Center),
                Node {
                    width: Val::Percent(100.0),
                    ..default()
                },
            ));
            let (_, mut node, fill, border) = menu_list::frame();
            node.display = Display::Flex;
            column
                .spawn((
                    category_list(&root.rows, cursor, focused),
                    node,
                    fill,
                    border,
                ))
                .with_children(|panel| {
                    menu_list::spawn_slots(panel, root.rows.len(), |hit, slot| {
                        hit.insert(Row {
                            sort: false,
                            inactive: !focused,
                            slot,
                            selection: MenuRowSelection {
                                projection: root.key,
                                row: root.rows[slot].id,
                            },
                        });
                    });
                });
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::menu_navigation::{
        MenuProviderId, MenuProviderRow, MenuProviders, MenuRowAction, MenuRowId,
        MenuVerticalPolicy,
    };
    use bevy::camera::{ComputedCameraValues, RenderTargetInfo, Viewport};

    #[test]
    fn completed_category_layout_keeps_the_shared_pane_width_at_different_scales() {
        for scale in [1.0, 2.0] {
            for ui_scale in [1.0, 1.5] {
                let mut app = App::new();
                app.add_plugins((
                    MinimalPlugins,
                    bevy::asset::AssetPlugin::default(),
                    bevy::image::ImagePlugin::default(),
                    bevy::image::TextureAtlasPlugin,
                    bevy::text::TextPlugin,
                    bevy::ui::UiPlugin,
                ));
                app.add_plugins((
                    menu_list::MenuListPlugin,
                    crate::hud::layout::HudLayoutPlugin::new(Startup),
                ));
                app.insert_resource(UiScale(ui_scale));
                let physical = UVec2::new((1280.0 * scale) as u32, (720.0 * scale) as u32);
                app.world_mut().spawn((
                    Camera2d,
                    Camera {
                        computed: ComputedCameraValues {
                            target_info: Some(RenderTargetInfo {
                                physical_size: physical,
                                scale_factor: scale,
                            }),
                            ..default()
                        },
                        viewport: Some(Viewport {
                            physical_size: physical,
                            ..default()
                        }),
                        ..default()
                    },
                    bevy::ui::IsDefaultUiCamera,
                ));
                let mut providers = MenuProviders::default();
                let owner = MenuProviderId("category-layout");
                providers.register(MenuRoute::Magic, owner).unwrap();
                providers
                    .publish(
                        MenuRoute::Magic,
                        owner,
                        MenuPageId::ROOT,
                        MenuVerticalPolicy::Wrap,
                        "Magic List".into(),
                        MagicCategory::ALL
                            .iter()
                            .enumerate()
                            .map(|(i, c)| MenuProviderRow {
                                id: MenuRowId(i as u64),
                                label: c.label().into(),
                                help: String::new(),
                                enabled: true,
                                action: MenuRowAction::OpenPage(c.page()),
                            })
                            .collect(),
                    )
                    .unwrap();
                let root = providers
                    .projection(MenuRoute::Magic, MenuPageId::ROOT)
                    .unwrap();
                app.world_mut()
                    .commands()
                    .spawn((HudPlace::at(HudRegion::Window), catalogue_surface_node()))
                    .with_children(|surface| spawn(surface, MenuRoute::Magic, root, 0, true));
                app.world_mut().flush();
                app.finish();
                app.cleanup();
                app.world_mut().run_schedule(Startup);
                for _ in 0..3 {
                    app.world_mut().run_schedule(Update);
                    app.world_mut().run_schedule(PostUpdate);
                }
                let world = app.world_mut();
                let mut lists =
                    world.query::<(&MenuList, &ComputedNode, &UiGlobalTransform, &ChildOf)>();
                let (list, computed, transform, parent) = lists.single(world).unwrap();
                assert_eq!(list.rows.len(), 8);
                let expected = style::space::PANEL_WIDTH.pt() * scale * ui_scale;
                assert!(
                    (computed.size().x - expected).abs() < 1.0,
                    "scale={scale} ui_scale={ui_scale} size={:?}",
                    computed.size()
                );
                let right = transform.translation.x + computed.size().x * 0.5;
                assert!(
                    (right - (physical.x as f32 - style::space::MARGIN.pt() * scale * ui_scale))
                        .abs()
                        < 1.0,
                    "right={right}"
                );
                let column = parent.parent();
                let size = world.get::<ComputedNode>(column).unwrap().size();
                assert!((size.x - expected).abs() < 1.0);
                let top = world.get::<UiGlobalTransform>(column).unwrap().translation.y
                    - size.y * 0.5;
                let expected_top = style::space::BELOW_TOP_ROW.pt() * scale * ui_scale;
                assert!((top - expected_top).abs() < 1.0, "top={top}");
                let surface = world.get::<ChildOf>(column).unwrap().parent();
                let region = world.get::<ChildOf>(surface).unwrap().parent();
                assert_eq!(world.get::<HudRegion>(region), Some(&HudRegion::Window));
            }
        }
    }
}
