use super::*;
use bevy::picking::pointer::PointerInput;
use bevy::ui::UiGlobalTransform;

#[derive(bevy::ecs::schedule::ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
struct EnterGame;

/// The plugin with the providers the HUD host supplies around it.
fn window_app() -> App {
    let mut app = App::new();
    app.add_plugins(bevy::asset::AssetPlugin::default());
    app.init_asset::<Image>();
    app.add_message::<PointerRelease>()
        .add_message::<PointerClick>()
        .add_message::<PointerInput>()
        .init_resource::<kuluu_render_ui::keybinds::Bindings>()
        .insert_resource(InputMode::World)
        .insert_resource(SceneState {
            snapshot: super::tests::snapshot_with_bags(&[(0, 30)]),
            ..default()
        });
    app.init_schedule(EnterGame);
    app.add_plugins(ItemsWindowPlugin::new(EnterGame));
    app
}

fn displays<T: Component>(app: &mut App) -> Vec<Display> {
    let world = app.world_mut();
    let mut q = world.query_filtered::<&Node, With<T>>();
    q.iter(world).map(|node| node.display).collect()
}

fn set_mode(app: &mut App, kinds: &[MenuKind]) {
    let mut stack = MenuStack::root();
    for &kind in kinds {
        stack.push(kind);
    }
    app.insert_resource(InputMode::Menu(stack));
}

/// Spawning waits for the host schedule, then leaves one hidden window.
#[test]
fn the_plugin_spawns_one_hidden_window_on_its_schedule() {
    let mut app = window_app();
    app.update();
    assert!(displays::<ItemWindowRoot>(&mut app).is_empty());

    app.world_mut().run_schedule(EnterGame);
    app.update();
    assert_eq!(displays::<ItemWindowRoot>(&mut app), [Display::None]);
    // The detail card belongs to the HUD's bottom-left stack.
    assert!(displays::<ItemDetailCard>(&mut app).is_empty());
}

/// Each mode of the shared window shows it; leaving the menu hides it again
/// and returns the Options focus to the list.
#[test]
fn every_item_mode_shows_the_one_window_and_closing_hides_it() {
    let mut app = window_app();
    app.world_mut().run_schedule(EnterGame);
    for kind in [
        MenuKind::Items,
        MenuKind::UsableItems,
        MenuKind::TreasurePool,
    ] {
        set_mode(&mut app, &[kind]);
        app.update();
        assert_eq!(
            displays::<ItemWindowRoot>(&mut app),
            [Display::Flex],
            "{kind:?}"
        );

        *app.world_mut().resource_mut::<ItemMenuFocus>() = ItemMenuFocus::Sort(SortOptionId::Auto);
        app.insert_resource(InputMode::World);
        app.update();
        assert_eq!(
            displays::<ItemWindowRoot>(&mut app),
            [Display::None],
            "{kind:?}"
        );
        assert_eq!(
            *app.world().resource::<ItemMenuFocus>(),
            ItemMenuFocus::List
        );
    }
}

/// The shared bag, page and focus state stays available to the menu input
/// owner when the window is not composed.
#[test]
fn the_hud_host_keeps_the_shared_item_state_without_the_window() {
    let mut app = App::new();
    app.init_resource::<ItemScreenContainer>()
        .init_resource::<ItemListViewport>()
        .init_resource::<ItemMenuFocus>();
    app.update();
    let world = app.world_mut();
    assert!(world
        .query::<&ItemWindowRoot>()
        .iter(world)
        .next()
        .is_none());
    assert!(world.contains_resource::<ItemListViewport>());
}

#[test]
fn the_detail_card_name_and_rows_take_the_proportional_list_face() {
    fn spawn_card(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
        let placeholder = item_ui::transparent_placeholder(&mut images);
        commands.spawn_empty().with_children(|col| {
            spawn_item_detail_card_as_child(col, placeholder);
        });
    }
    let mut app = App::new();
    app.init_resource::<Assets<Image>>()
        .add_systems(Startup, spawn_card);
    app.update();
    let world = app.world_mut();
    let mut texts = world.query::<(
        &ItemText,
        &bevy::text::LetterSpacing,
        Has<crate::hud::typography::ProportionalFace>,
    )>();
    let mut seen = 0;
    for (tag, spacing, proportional) in texts.iter(world) {
        if !matches!(tag.0, ItemRole::DetailName | ItemRole::DetailRow(_)) {
            continue;
        }
        assert_eq!(
            *spacing,
            bevy::text::LetterSpacing::Px(style::text_size::LIST_ROW_TRACKING_PX)
        );
        assert!(proportional);
        seen += 1;
    }
    assert_eq!(seen, style::DETAIL_ROWS + 1);
}

/// The detail card builds with DetailBadgesPlugin omitted, as a host can omit
/// that presentation member.
#[test]
fn the_detail_card_builds_with_the_badge_plugin_omitted() {
    fn spawn_card(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
        let placeholder = item_ui::transparent_placeholder(&mut images);
        commands.spawn_empty().with_children(|col| {
            spawn_item_detail_card_as_child(col, placeholder);
        });
    }
    let mut app = window_app();
    app.insert_resource(SceneState {
        snapshot: kuluu_snapshot::SceneSnapshot {
            containers: vec![kuluu_snapshot::ContainerView {
                id: 0,
                capacity: 30,
                items: vec![kuluu_snapshot::InventoryItem {
                    container: 0,
                    index: 1,
                    item_no: 86,
                    quantity: 1,
                    locked: false,
                    unselectable: false,
                    lock_flg: 0,
                    charges_remaining: None,
                    next_use_vana_ts: None,
                    use_delay_end_vana_ts: None,
                    ready: None,
                    bazaar_price: 0,
                }],
            }],
            ..Default::default()
        },
        ..default()
    });
    app.add_systems(Startup, spawn_card);
    assert!(!app.is_plugin_added::<crate::hud::detail_badges::DetailBadgesPlugin>());
    set_mode(&mut app, &[MenuKind::Items]);
    app.update();
    let world = app.world_mut();
    let cards = world
        .query_filtered::<&Node, With<ItemDetailCard>>()
        .iter(world)
        .count();
    assert_eq!(cards, 1);
    let title = world
        .query::<(&ItemText, &Text)>()
        .iter(world)
        .find(|(tag, _)| tag.0 == ItemRole::DetailName)
        .map(|(_, text)| text.as_str().to_owned());
    assert!(
        title.as_deref().is_some_and(|name| !name.is_empty()),
        "{title:?}"
    );
    let badges = world
        .query_filtered::<&DetailBadges, With<ItemDetailBadges>>()
        .iter(world)
        .count();
    assert_eq!(badges, 1);
}

/// The reference card stands its icon on a grey plate of the icon's size and
/// draws the name white.
#[test]
fn the_detail_card_icon_stands_on_a_plate_under_a_white_name() {
    fn spawn_card(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
        let placeholder = item_ui::transparent_placeholder(&mut images);
        commands.spawn_empty().with_children(|col| {
            spawn_item_detail_card_as_child(col, placeholder);
        });
    }
    let mut app = App::new();
    app.init_resource::<Assets<Image>>()
        .add_systems(Startup, spawn_card);
    app.update();
    let world = app.world_mut();
    let plate = world
        .query::<(&ItemIcon, &ChildOf)>()
        .iter(world)
        .find(|(icon, _)| icon.0 == IconSlot::Detail)
        .map(|(_, of)| of.parent())
        .expect("detail icon");
    assert!(world
        .get::<crate::hud::list_view::ListSlot>(plate)
        .is_some());
    let node = world.get::<Node>(plate).unwrap();
    let side = style::pt(DETAIL_ICON_PX);
    assert_eq!((node.width, node.height), (side, side));
    assert!(world.get::<BackgroundColor>(plate).unwrap().0.alpha() > 0.0);
    let name = world
        .query::<(&ItemText, &TextColor)>()
        .iter(world)
        .find(|(tag, _)| tag.0 == ItemRole::DetailName)
        .map(|(_, color)| color.0);
    assert_eq!(name, Some(theme::LIST_TEXT));
}

/// A card with no item focused shows no plate, whether its window hides the
/// icon or clears its art.
#[test]
fn an_icon_with_no_art_hides_its_card_plate() {
    let mut app = App::new();
    add_detail_icon_plates(&mut app);
    add_detail_icon_plates(&mut app);
    let world = app.world_mut();
    world
        .commands()
        .spawn(Node::default())
        .with_children(|card| spawn_detail_icon(card, ImageNode::default()));
    world.flush();
    let icon = world
        .query_filtered::<Entity, With<ImageNode>>()
        .single(world)
        .unwrap();
    for (display, alpha, plate) in [
        (Display::Flex, 1.0, Display::Flex),
        (Display::None, 1.0, Display::None),
        (Display::Flex, 0.0, Display::None),
        (Display::Flex, 1.0, Display::Flex),
    ] {
        let mut icon = app.world_mut().entity_mut(icon);
        icon.get_mut::<Node>().unwrap().display = display;
        icon.get_mut::<ImageNode>().unwrap().color.set_alpha(alpha);
        app.update();
        assert_eq!(displays::<DetailIconPlate>(&mut app), [plate]);
    }
}

#[test]
fn a_kept_empty_plate_shows_without_art() {
    let mut app = App::new();
    add_detail_icon_plates(&mut app);
    let world = app.world_mut();
    world
        .commands()
        .spawn(Node::default())
        .with_children(|card| {
            spawn_detail_icon(card, (ImageNode::default(), KeptEmptyPlate(true)));
        });
    world.flush();
    let icon = world
        .query_filtered::<Entity, With<ImageNode>>()
        .single(world)
        .unwrap();
    world.get_mut::<Node>(icon).unwrap().display = Display::None;
    for (kept, plate) in [(true, Display::Flex), (false, Display::None)] {
        app.world_mut().get_mut::<KeptEmptyPlate>(icon).unwrap().0 = kept;
        app.update();
        assert_eq!(displays::<DetailIconPlate>(&mut app), [plate]);
    }
}

/// Items the layout test lists, more than a full page.
const LAID_OUT_ITEMS: u8 = 30;
/// A chat log of about eight lines and its tabs, in points.
const LOG_HEIGHT_PX: f32 = 140.0;

/// The open Items window over a chat log, with `filler` points of extra lines
/// in the item card.
fn laid_out_window(window: UVec2, scale: f32, filler: f32, cursor: usize) -> App {
    let mut app = crate::hud::icon_cell::tests::open_layout_app(window);
    let items = (0..LAID_OUT_ITEMS)
        .map(|index| kuluu_snapshot::InventoryItem {
            container: 0,
            index: index + 1,
            item_no: 86,
            quantity: 1,
            locked: false,
            unselectable: false,
            lock_flg: 0,
            charges_remaining: None,
            next_use_vana_ts: None,
            use_delay_end_vana_ts: None,
            ready: None,
            bazaar_price: 0,
        })
        .collect();
    let mut stack = MenuStack::root();
    stack.push(MenuKind::Items);
    if let Some(level) = stack.current_mut() {
        level.cursor = cursor;
    }
    app.add_message::<PointerInput>()
        .init_resource::<kuluu_render_ui::keybinds::Bindings>()
        .insert_resource(UiScale(scale))
        .insert_resource(InputMode::Menu(stack))
        .insert_resource(SceneState {
            snapshot: kuluu_snapshot::SceneSnapshot {
                containers: vec![kuluu_snapshot::ContainerView {
                    id: 0,
                    capacity: 30,
                    items,
                }],
                ..default()
            },
            ..default()
        });
    app.init_schedule(EnterGame);
    app.add_plugins((
        crate::hud::layout::HudLayoutPlugin::new(Startup),
        ItemsWindowPlugin::new(EnterGame),
    ));
    crate::hud::icon_cell::tests::finish_plugins(&mut app);
    app.add_systems(
        Startup,
        move |mut commands: Commands, mut images: ResMut<Assets<Image>>| {
            use crate::hud::layout::{HudPlace, HudRegion};
            let placeholder = item_ui::transparent_placeholder(&mut images);
            commands.spawn((
                crate::hud::BottomLeftStack,
                HudPlace::at(HudRegion::LowerLeft),
                Node {
                    height: style::pt(LOG_HEIGHT_PX),
                    width: Val::Percent(50.0),
                    ..default()
                },
            ));
            commands
                .spawn((
                    HudPlace::at(HudRegion::LowerLeft).order(HudRegion::OVER_CHAT_ORDER),
                    Node {
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::FlexStart,
                        margin: UiRect::bottom(style::pt(crate::hud::BOTTOM_LEFT_ROW_GAP_PX)),
                        ..default()
                    },
                ))
                .with_children(|col| spawn_item_detail_card_as_child(col, placeholder));
        },
    );
    app.world_mut().run_schedule(EnterGame);
    app.update();
    let mut cards = app
        .world_mut()
        .query_filtered::<Entity, With<ItemDetailCard>>();
    let card = cards.single(app.world()).expect("card");
    app.world_mut().spawn((
        ChildOf(card),
        Node {
            height: style::pt(filler),
            flex_shrink: 0.0,
            ..default()
        },
    ));
    for _ in 0..6 {
        app.update();
    }
    app
}

/// The laid-out rectangles of the drawn nodes with `T`, in target pixels.
fn rects<T: Component>(app: &mut App) -> Vec<Rect> {
    let world = app.world_mut();
    let mut q = world.query_filtered::<(&Node, &ComputedNode, &UiGlobalTransform), With<T>>();
    q.iter(world)
        .filter(|(node, _, _)| node.display != Display::None)
        .map(|(_, computed, at)| Rect::from_center_size(at.translation, computed.size()))
        .collect()
}

/// The list gives way to the card and the chat log: they never overlap, the
/// list draws whole rows, and the cursor's row is one of them.
#[test]
fn the_list_stays_clear_of_the_card_and_the_log() {
    let small = UVec2::new(1280, 720);
    let large = UVec2::new(1920, 1080);
    for window in [small, large] {
        for scale in [1.0, 1.5, 2.0] {
            for filler in [0.0, 200.0] {
                for cursor in [0, 20] {
                    let case = format!("{window} x{scale} card+{filler} cursor {cursor}");
                    let mut app = laid_out_window(window, scale, filler, cursor);
                    let list = rects::<ItemListBox>(&mut app)[0];
                    let card = rects::<ItemDetailCard>(&mut app)[0];
                    let log = rects::<crate::hud::BottomLeftStack>(&mut app)[0];
                    assert!(list.max.y <= card.min.y + 0.5, "{case}: {list:?} {card:?}");
                    assert!(card.max.y <= log.min.y + 0.5, "{case}: {card:?} {log:?}");

                    let viewport = *app.world().resource::<ItemListViewport>();
                    let visible = viewport.visible_rows();
                    let mut rows = rects::<ItemListRow>(&mut app);
                    rows.sort_by(|a, b| a.min.y.total_cmp(&b.min.y));
                    assert_eq!(rows.len(), visible, "{case}");
                    for row in &rows {
                        let height = list_view::ROW_HEIGHT_PX * scale;
                        assert!((row.height() - height).abs() <= 1.0, "{case}: {row:?}");
                        assert!(row.max.y <= list.max.y, "{case}: {row:?} {list:?}");
                    }
                    assert!(
                        (viewport.start..viewport.start + visible).contains(&cursor),
                        "{case}: start {} rows {visible}",
                        viewport.start
                    );
                    if scale == 1.0 {
                        assert_eq!(visible, ITEM_LIST_ROWS, "{case}");
                    }
                }
            }
        }
    }
}

/// A two-page card at each UI Scale: the title, its badges, the rows and the page arrow stay
/// in the card and in order, and only the arrow stands over a row.
#[test]
fn a_two_page_card_holds_its_parts_at_each_ui_scale() {
    fn spawn_card(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
        let placeholder = item_ui::transparent_placeholder(&mut images);
        commands
            .spawn(Node {
                width: pt(DETAIL_WIDTH_PX),
                flex_direction: FlexDirection::Column,
                ..default()
            })
            .with_children(|col| spawn_item_detail_card_as_child(col, placeholder));
    }
    const ROWS: usize = 4;
    for scale in [1.0, 1.5, 2.0] {
        let mut app = crate::hud::icon_cell::tests::open_layout_app(UVec2::new(1280, 720));
        app.insert_resource(UiScale(scale))
            .add_plugins(crate::hud::detail_badges::DetailBadgesPlugin)
            .add_systems(Startup, spawn_card);
        add_detail_icon_plates(&mut app);
        crate::hud::icon_cell::tests::finish_plugins(&mut app);
        app.update();
        let world = app.world_mut();
        let card = world
            .query_filtered::<Entity, With<ItemDetailCard>>()
            .single(world)
            .unwrap();
        world.get_mut::<Node>(card).unwrap().display = Display::Flex;
        let mut arrows = world.query_filtered::<(Entity, &mut Node), With<ItemDetailContinue>>();
        let (arrow, mut node) = arrows.single_mut(world).unwrap();
        node.display = Display::Flex;
        let badges = world
            .query_filtered::<Entity, With<ItemDetailBadges>>()
            .single(world)
            .unwrap();
        world.get_mut::<DetailBadges>(badges).unwrap().input =
            crate::hud::detail_badges::BadgeInput {
                item_no: 86,
                flags: crate::hud::item_detail::flag::RARE,
                ..default()
            };
        let mut title = Entity::PLACEHOLDER;
        let mut rows = Vec::new();
        for (entity, tag, mut text, mut tinted, mut node) in world
            .query::<(
                Entity,
                &ItemText,
                &mut Text,
                Option<&mut TintedText>,
                &mut Node,
            )>()
            .iter_mut(world)
        {
            match tag.0 {
                ItemRole::DetailName => {
                    title = entity;
                    text.0 = "Atrophy Chapeau +3".into();
                }
                ItemRole::DetailRow(i) if i < ROWS => {
                    write_game_text(&mut text, tinted.as_mut(), "<Item Level:119>".into());
                    node.display = Display::Flex;
                    rows.push((i, entity));
                }
                _ => {}
            }
        }
        rows.sort();
        for _ in 0..4 {
            app.update();
        }
        let world = app.world();
        let rect = |entity: Entity| {
            let computed = world.get::<ComputedNode>(entity).expect("laid out");
            let transform = world.get::<UiGlobalTransform>(entity).expect("laid out");
            Rect::from_center_size(transform.translation, computed.size())
        };
        let slack = 0.5 * scale;
        let (panel, name, marks, mark) = (rect(card), rect(title), rect(badges), rect(arrow));
        let rows: Vec<Rect> = rows.iter().map(|&(_, entity)| rect(entity)).collect();
        for part in [name, marks, mark].into_iter().chain(rows.iter().copied()) {
            assert!(
                part.min.x >= panel.min.x - slack
                    && part.min.y >= panel.min.y - slack
                    && part.max.x <= panel.max.x + slack
                    && part.max.y <= panel.max.y + slack,
                "scale {scale}: {part:?} outside {panel:?}"
            );
        }
        assert!(marks.min.x >= name.max.x - slack, "scale {scale}");
        assert!(rows[0].min.y >= name.max.y - slack, "scale {scale}");
        for pair in rows.windows(2) {
            assert!(pair[1].min.y >= pair[0].max.y - slack, "scale {scale}");
        }
        // The arrow shares the last row, one point below it, at the card's right inset.
        let last = rows[ROWS - 1];
        assert!(
            (mark.max.y - (last.max.y + scale)).abs() <= slack,
            "scale {scale}: {mark:?} {last:?}"
        );
        // The border and the inset each round to a pixel.
        assert!(
            (mark.max.x - (panel.max.x - (1.0 + DETAIL_INSET_X) * scale)).abs() <= 1.0,
            "scale {scale}: {mark:?} {panel:?}"
        );
        assert!(mark.min.y >= marks.max.y - slack, "scale {scale}");
    }
}
