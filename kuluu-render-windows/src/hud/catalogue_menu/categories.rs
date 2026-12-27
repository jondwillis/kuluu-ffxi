use super::super::menu_navigation::MenuProjection;
use super::*;
use crate::hud::window_effect::WindowIdentity;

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
            let title = if route == MenuRoute::Magic {
                "Magic Spells"
            } else {
                "Abilities"
            };
            let (_, mut node, fill, border) = menu_list::frame();
            node.display = Display::Flex;
            menu_list::place_titled_pane(&mut node);
            column
                .spawn((
                    WindowIdentity::page("catalogue-categories", route, 0),
                    category_list(&root.rows, cursor, focused),
                    node,
                    fill,
                    border,
                ))
                .with_children(|panel| {
                    if !root.presentation.untitled_list {
                        chrome::spawn_title_row(panel, |row| style::spawn_title(row, (), title));
                    }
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
    fn the_category_title_sits_on_the_list_frame_top_rule() {
        let mut providers = MenuProviders::default();
        let owner = MenuProviderId("category-title");
        providers.register(MenuRoute::Magic, owner).unwrap();
        providers
            .publish(
                MenuRoute::Magic,
                owner,
                MenuPageId::ROOT,
                MenuVerticalPolicy::Wrap,
                "Magic List".into(),
                vec![],
            )
            .unwrap();
        let root = providers
            .projection(MenuRoute::Magic, MenuPageId::ROOT)
            .unwrap();
        let mut world = World::new();
        world
            .commands()
            .spawn(Node::default())
            .with_children(|surface| spawn(surface, MenuRoute::Magic, root, 0, true));
        world.flush();
        let (list, node) = world
            .query_filtered::<(Entity, &Node), With<MenuList>>()
            .single(&world)
            .unwrap();
        assert_eq!(node.margin.top, menu_list::TITLED_PANE_MARGIN.val());
        let parent = world
            .query_filtered::<&ChildOf, With<chrome::TitleRow>>()
            .single(&world)
            .unwrap()
            .parent();
        assert_eq!(parent, list);
    }

    #[test]
    fn an_untitled_category_list_draws_no_title_row() {
        let mut providers = MenuProviders::default();
        let owner = MenuProviderId("untitled-categories");
        providers.register(MenuRoute::Abilities, owner).unwrap();
        providers
            .publish_presented(
                MenuRoute::Abilities,
                owner,
                MenuPageId::ROOT,
                crate::hud::menu_navigation::MenuPageContent {
                    title: "Abilities".into(),
                    rows: vec![],
                    vertical: MenuVerticalPolicy::Wrap,
                    presentation: crate::hud::menu_navigation::MenuPresentation {
                        untitled_list: true,
                        ..default()
                    },
                },
            )
            .unwrap();
        let root = providers
            .projection(MenuRoute::Abilities, MenuPageId::ROOT)
            .unwrap();
        let mut world = World::new();
        world
            .commands()
            .spawn(Node::default())
            .with_children(|surface| spawn(surface, MenuRoute::Abilities, root, 0, true));
        world.flush();
        assert!(world
            .query_filtered::<(), With<chrome::TitleRow>>()
            .iter(&world)
            .next()
            .is_none());
    }

    #[test]
    fn completed_grid_keeps_categories_and_anchored_content_independent() {
        for scale in [1.0, 2.0] {
            for (ui_scale, width, height, exposed) in [
                (1.0, 1280.0, 720.0, false),
                (1.0, 1280.0, 720.0, true),
                (1.5, 960.0, 600.0, true),
                (1.5, 1920.0, 1080.0, false),
            ] {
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
                let physical = UVec2::new((width * scale) as u32, (height * scale) as u32);
                let viewport = Vec2::new(width, height) / ui_scale;
                let geometry = super::super::super::catalogue_layout::CatalogueChatGeometry {
                    viewport,
                    exposed_top: exposed.then_some(viewport.y - 80.0),
                    collapsed_bottom: viewport.y - 16.0,
                };
                let self_top = viewport.y - 50.0;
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
                                note: None,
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
                let mut panes = Vec::new();
                let surface = app
                    .world_mut()
                    .commands()
                    .spawn((HudPlace::at(HudRegion::Window), catalogue_surface_node()))
                    .with_children(|surface| {
                        spawn(surface, MenuRoute::Magic, root, 0, true);
                        panes.push(
                            surface
                                .spawn((CataloguePanel, content_panel_node(geometry.top())))
                                .id(),
                        );
                        panes.push(
                            surface
                                .spawn((CataloguePanel, counter_panel_node(self_top)))
                                .id(),
                        );
                    })
                    .id();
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
                let top = world
                    .get::<UiGlobalTransform>(column)
                    .unwrap()
                    .translation
                    .y
                    - size.y * 0.5;
                let expected_top = style::space::BELOW_TOP_ROW.pt() * scale * ui_scale;
                assert!((top - expected_top).abs() < 1.0, "top={top}");
                assert_eq!(world.get::<ChildOf>(column).unwrap().parent(), surface);
                for (index, pane) in panes.into_iter().enumerate() {
                    assert_eq!(world.get::<ChildOf>(pane).unwrap().parent(), surface);
                    assert_eq!(
                        world.get::<Node>(pane).unwrap().position_type,
                        PositionType::Relative
                    );
                    let computed = world.get::<ComputedNode>(pane).unwrap();
                    let center = world.get::<UiGlobalTransform>(pane).unwrap().translation;
                    let min = center - computed.size() * 0.5;
                    let max = center + computed.size() * 0.5;
                    let factor = scale * ui_scale;
                    if index == 0 {
                        assert!((min.x - style::space::MARGIN.pt() * factor).abs() < 1.0);
                        assert!((min.y - geometry.top() * factor).abs() < 1.0);
                        assert!((computed.size().y - CATALOGUE_HEIGHT * factor).abs() < 1.0);
                    } else {
                        assert!(
                            (max.x - (physical.x as f32 - style::space::MARGIN.pt() * factor))
                                .abs()
                                < 1.0
                        );
                        assert!(
                            (max.y - (self_top - style::space::GUTTER.pt()) * factor).abs() < 1.0
                        );
                    }
                    assert!(min.cmpge(Vec2::ZERO).all());
                    assert!(max.cmple(physical.as_vec2()).all());
                }
                let region = world.get::<ChildOf>(surface).unwrap().parent();
                assert_eq!(world.get::<HudRegion>(region), Some(&HudRegion::Window));
            }
        }
    }
}
