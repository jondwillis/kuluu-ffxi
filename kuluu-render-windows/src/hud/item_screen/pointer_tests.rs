use super::*;
use bevy::camera::NormalizedRenderTarget;
use bevy::picking::{
    backend::HitData,
    events::{Pointer, PointerPress},
    pointer::{Location, PointerAction, PointerButton, PointerId, PointerInput},
};

fn location() -> Location {
    Location {
        target: NormalizedRenderTarget::None {
            width: 1280,
            height: 720,
        },
        position: Vec2::new(70.0, 96.0),
    }
}

fn motion(app: &mut App, pointer_id: PointerId, delta: Vec2) {
    app.world_mut().write_message(PointerInput::new(
        pointer_id,
        location(),
        PointerAction::Move { delta },
    ));
}

fn setup(movement_provider: bool) -> (App, Entity, Entity) {
    let mut app = App::new();
    app.add_message::<PointerPress>()
        .add_message::<PointerRelease>()
        .add_message::<PointerClick>()
        .add_message::<MenuRowActivated>()
        .add_message::<item_detail::InventorySortRequested>()
        .init_resource::<ItemListViewport>()
        .init_resource::<ItemScreenContainer>()
        .init_resource::<ItemMenuFocus>()
        .init_resource::<SortOptions>();
    if movement_provider {
        app.add_message::<PointerInput>();
    }
    let mut stack = MenuStack::root();
    stack.push(MenuKind::Items);
    app.insert_resource(InputMode::Menu(stack));
    let item = kuluu_snapshot::InventoryItem {
        container: 0,
        index: 1,
        item_no: 4099,
        quantity: 1,
        locked: false,
        unselectable: false,
        lock_flg: 0,
        charges_remaining: None,
        next_use_vana_ts: None,
        use_delay_end_vana_ts: None,
        ready: None,
        bazaar_price: 0,
    };
    let mut snapshot = super::tests::snapshot_with_bags(&[(0, 30)]);
    snapshot.containers[0].items = vec![item, kuluu_snapshot::InventoryItem { index: 2, ..item }];
    app.insert_resource(SceneState {
        snapshot,
        ..default()
    })
    .add_systems(
        Update,
        (
            item_row_mouse_hover_system,
            sort_option_mouse_system,
            item_row_mouse_click_system,
        )
            .chain(),
    );
    let row = app.world_mut().spawn((ItemListRow(1), Hovered(true))).id();
    let option = app
        .world_mut()
        .spawn((ItemOptionsAction::Sort(SortOptionId::Auto), Hovered(false)))
        .id();
    (app, row, option)
}

#[test]
fn keyboard_focus_survives_stationary_hover_churn_but_same_row_motion_restores_pointer_focus() {
    let (mut app, row, _) = setup(true);
    app.update();
    app.world_mut()
        .resource_mut::<ItemMenuFocus>()
        .enter_sort(SortOptionId::Auto);
    for _ in 0..3 {
        app.world_mut().entity_mut(row).insert(Hovered(false));
        app.update();
        app.world_mut().entity_mut(row).insert(Hovered(true));
        app.update();
        assert_eq!(
            *app.world().resource::<ItemMenuFocus>(),
            ItemMenuFocus::Sort(SortOptionId::Auto)
        );
    }
    for (pointer, delta) in [
        (PointerId::Mouse, Vec2::ZERO),
        (PointerId::Touch(1), Vec2::X),
        (PointerId::Mouse, Vec2::splat(f32::INFINITY)),
    ] {
        motion(&mut app, pointer, delta);
        app.update();
        assert!(app.world().resource::<ItemMenuFocus>().sort_focused());
    }
    motion(&mut app, PointerId::Mouse, Vec2::X);
    app.update();
    assert_eq!(
        *app.world().resource::<ItemMenuFocus>(),
        ItemMenuFocus::List
    );
    let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
        panic!()
    };
    assert_eq!(stack.current().unwrap().cursor, 1);
    app.world_mut()
        .resource_mut::<ItemMenuFocus>()
        .enter_sort(SortOptionId::Auto);
    app.update();
    assert!(
        app.world().resource::<ItemMenuFocus>().sort_focused(),
        "movement is consumed once"
    );
}

#[test]
fn options_hover_needs_new_motion_and_closed_windows_do_not_replay_old_intent() {
    let (mut app, row, option) = setup(true);
    app.world_mut().entity_mut(row).insert(Hovered(false));
    app.world_mut().entity_mut(option).insert(Hovered(true));
    app.update();
    assert_eq!(
        *app.world().resource::<ItemMenuFocus>(),
        ItemMenuFocus::List
    );
    motion(&mut app, PointerId::Mouse, Vec2::X);
    app.update();
    assert_eq!(
        *app.world().resource::<ItemMenuFocus>(),
        ItemMenuFocus::Sort(SortOptionId::Auto)
    );
    app.world_mut().resource_mut::<ItemMenuFocus>().exit_sort();
    app.update();
    assert_eq!(
        *app.world().resource::<ItemMenuFocus>(),
        ItemMenuFocus::List
    );
    *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
    motion(&mut app, PointerId::Mouse, Vec2::X);
    app.update();
    let mut stack = MenuStack::root();
    stack.push(MenuKind::Items);
    *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(stack);
    app.update();
    assert_eq!(
        *app.world().resource::<ItemMenuFocus>(),
        ItemMenuFocus::List
    );
    *app.world_mut().resource_mut::<ItemMenuFocus>() = ItemMenuFocus::SortConfirm { yes: false };
    motion(&mut app, PointerId::Mouse, Vec2::X);
    app.update();
    assert_eq!(
        *app.world().resource::<ItemMenuFocus>(),
        ItemMenuFocus::SortConfirm { yes: false }
    );
    assert!(app
        .world()
        .resource::<Messages<item_detail::InventorySortRequested>>()
        .is_empty());
}

fn press(app: &mut App, entity: Entity) {
    app.world_mut().write_message(PointerPress {
        entity,
        pointer: Pointer::new(PointerId::Mouse, location()),
        button: PointerButton::Primary,
        hit: HitData::new(Entity::PLACEHOLDER, 0.0, None, None),
        count: 1,
    });
}

fn release(app: &mut App, entity: Entity) {
    app.world_mut().write_message(PointerRelease {
        entity,
        pointer: Pointer::new(PointerId::Mouse, location()),
        button: PointerButton::Primary,
        hit: HitData::new(Entity::PLACEHOLDER, 0.0, None, None),
    });
}

fn click(app: &mut App, entity: Entity) {
    app.world_mut().write_message(PointerClick {
        entity,
        pointer: Pointer::new(PointerId::Mouse, location()),
        button: PointerButton::Primary,
        hit: HitData::new(Entity::PLACEHOLDER, 0.0, None, None),
        duration: std::time::Duration::ZERO,
        count: 1,
    });
}

#[test]
fn pressing_an_item_row_uses_nothing_until_the_release_clicks_it() {
    let (mut app, row, _) = setup(false);
    press(&mut app, row);
    app.update();
    assert!(app
        .world()
        .resource::<Messages<MenuRowActivated>>()
        .is_empty());
    click(&mut app, row);
    app.update();
    assert_eq!(
        app.world().resource::<Messages<MenuRowActivated>>().len(),
        1
    );
}

#[test]
fn missing_motion_provider_keeps_keyboard_focus_and_click_confirmation_remains_independent() {
    let (mut app, row, option) = setup(false);
    app.world_mut()
        .resource_mut::<ItemMenuFocus>()
        .enter_sort(SortOptionId::Manual);
    app.update();
    assert_eq!(
        *app.world().resource::<ItemMenuFocus>(),
        ItemMenuFocus::Sort(SortOptionId::Manual)
    );
    click(&mut app, row);
    app.update();
    let activations: Vec<_> = app
        .world_mut()
        .resource_mut::<Messages<MenuRowActivated>>()
        .drain()
        .collect();
    assert_eq!(activations.len(), 1);
    assert_eq!(activations[0].slot, 1);
    release(&mut app, option);
    app.update();
    assert_eq!(
        *app.world().resource::<ItemMenuFocus>(),
        ItemMenuFocus::SortConfirm { yes: false }
    );
    assert!(app
        .world()
        .resource::<Messages<item_detail::InventorySortRequested>>()
        .is_empty());
    let confirm = app.world_mut().spawn(ItemOptionsAction::Confirm(0)).id();
    release(&mut app, confirm);
    app.update();
    assert_eq!(
        app.world_mut()
            .resource_mut::<Messages<item_detail::InventorySortRequested>>()
            .drain()
            .count(),
        1
    );
    app.update();
    assert!(app
        .world()
        .resource::<Messages<item_detail::InventorySortRequested>>()
        .is_empty());
}
