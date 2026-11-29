use super::*;

#[derive(bevy::ecs::schedule::ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
struct EnterGame;

/// The plugin with the providers the HUD host supplies around it.
fn window_app() -> App {
    let mut app = App::new();
    app.add_plugins(bevy::asset::AssetPlugin::default());
    app.init_asset::<Image>();
    app.add_message::<PointerPress>()
        .add_message::<PointerInput>()
        .init_resource::<crate::keybinds::Bindings>()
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
