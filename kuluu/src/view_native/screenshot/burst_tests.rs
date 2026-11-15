use super::*;
use bevy::asset::AssetPlugin;

pub(super) fn capture_app(provenance: bool, burst: bool) -> (App, Entity, Entity) {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()))
        .init_resource::<Assets<Image>>()
        .add_message::<ScreenshotRequest>()
        .add_message::<ToastEvent>()
        .add_message::<WindowOccluded>()
        .insert_resource(OccludedCapture {
            parked: true,
            burst_enabled: burst,
            ..default()
        })
        .add_systems(
            Update,
            (track_window_occlusion, process_screenshot_requests).chain(),
        );
    if provenance {
        app.init_resource::<provenance::CaptureProvenance>();
    }
    let window = app
        .world_mut()
        .spawn((Window::default(), PrimaryWindow))
        .id();
    let camera = app
        .world_mut()
        .spawn((Camera::default(), RenderTarget::Window(WindowRef::Primary)))
        .id();
    app.update();
    (app, window, camera)
}

fn begin_burst(app: &mut App) {
    app.world_mut()
        .write_message(ScreenshotRequest::automation("unused-burst.png".into()));
    app.update();
    app.update();
}

fn assert_restored(app: &App, camera: Entity) {
    let capture = app.world().resource::<OccludedCapture>();
    assert!(capture.restore.is_empty());
    assert!(capture.waiting.is_empty());
    assert!(capture.target.is_none());
    assert!(capture.target_window.is_none());
    assert!(capture.hold_until.is_none());
    assert!(capture.pinned_ui_camera.is_none());
    assert!(app.world().get::<IsDefaultUiCamera>(camera).is_none());
    if let Some(target) = app.world().get::<RenderTarget>(camera) {
        assert!(matches!(target, RenderTarget::Window(WindowRef::Primary)));
    }
}

#[test]
fn burst_holds_between_requests_then_restores_at_idle_deadline() {
    let (mut app, _, camera) = capture_app(true, true);
    begin_burst(&mut app);
    let first_deadline = app
        .world()
        .resource::<OccludedCapture>()
        .hold_until
        .unwrap();
    app.update();
    assert!(matches!(
        app.world().get::<RenderTarget>(camera),
        Some(RenderTarget::Image(_))
    ));
    assert!(app.world().get::<IsDefaultUiCamera>(camera).is_some());
    app.world_mut()
        .write_message(ScreenshotRequest::automation("unused-next.png".into()));
    app.update();
    assert!(
        app.world()
            .resource::<OccludedCapture>()
            .hold_until
            .unwrap()
            >= first_deadline
    );
    assert!(app.world().resource::<OccludedCapture>().waiting.is_empty());
    assert!(app.world().resource::<Messages<ToastEvent>>().is_empty());
    app.world_mut().resource_mut::<OccludedCapture>().hold_until = Some(Instant::now());
    app.update();
    assert_restored(&app, camera);
}

#[test]
fn burst_requires_both_gates_and_leaves_visible_capture_on_window() {
    for (provenance, burst) in [(false, true), (true, false), (false, false)] {
        let (mut app, _, camera) = capture_app(provenance, burst);
        begin_burst(&mut app);
        app.update();
        assert_restored(&app, camera);
    }
    let (mut app, _, camera) = capture_app(true, true);
    {
        let mut capture = app.world_mut().resource_mut::<OccludedCapture>();
        capture.parked = false;
        capture.occluded = false;
    }
    begin_burst(&mut app);
    assert_restored(&app, camera);
    assert!(app
        .world_mut()
        .query::<&Screenshot>()
        .iter(app.world())
        .all(|shot| matches!(shot.0, RenderTarget::Window(WindowRef::Primary))));
}

#[test]
fn burst_restores_immediately_when_window_route_changes() {
    for change in ["visible", "resize", "scale", "despawn", "replace"] {
        let (mut app, window, camera) = capture_app(true, true);
        begin_burst(&mut app);
        match change {
            "visible" => {
                app.world_mut().resource_mut::<OccludedCapture>().parked = false;
                app.world_mut().write_message(WindowOccluded {
                    window,
                    occluded: false,
                });
            }
            "resize" => app
                .world_mut()
                .get_mut::<Window>(window)
                .unwrap()
                .resolution
                .set_physical_resolution(800, 600),
            "scale" => app
                .world_mut()
                .get_mut::<Window>(window)
                .unwrap()
                .resolution
                .set_scale_factor_override(Some(2.0)),
            "despawn" => {
                app.world_mut().entity_mut(window).despawn();
            }
            "replace" => {
                app.world_mut().entity_mut(window).despawn();
                app.world_mut().spawn((Window::default(), PrimaryWindow));
            }
            _ => unreachable!(),
        }
        app.update();
        assert_restored(&app, camera);
    }
}

#[test]
fn burst_camera_loss_releases_survivors_and_preserves_existing_ui_marker() {
    let (mut app, _, camera) = capture_app(true, true);
    app.world_mut().entity_mut(camera).insert(IsDefaultUiCamera);
    let other = app
        .world_mut()
        .spawn((Camera::default(), RenderTarget::Window(WindowRef::Primary)))
        .id();
    begin_burst(&mut app);
    app.world_mut().entity_mut(other).despawn();
    app.update();
    assert!(app.world().resource::<OccludedCapture>().restore.is_empty());
    assert!(matches!(
        app.world().get::<RenderTarget>(camera),
        Some(RenderTarget::Window(_))
    ));
    assert!(app.world().get::<IsDefaultUiCamera>(camera).is_some());
}

#[test]
fn burst_does_not_overwrite_a_new_camera_owner() {
    let (mut app, _, camera) = capture_app(true, true);
    begin_burst(&mut app);
    let replacement = app.world_mut().spawn(Window::default()).id();
    app.world_mut()
        .entity_mut(camera)
        .insert(RenderTarget::Window(WindowRef::Entity(replacement)));
    app.update();
    assert!(app.world().resource::<OccludedCapture>().restore.is_empty());
    assert!(app.world().get::<IsDefaultUiCamera>(camera).is_none());
    assert!(matches!(app.world().get::<RenderTarget>(camera),
        Some(RenderTarget::Window(WindowRef::Entity(entity))) if *entity == replacement));
}

#[test]
fn burst_drops_waiting_request_if_camera_disappears_before_capture() {
    let (mut app, _, camera) = capture_app(true, true);
    app.world_mut().write_message(ScreenshotRequest::automation(
        "unused-disappearing.png".into(),
    ));
    app.update();
    app.world_mut().entity_mut(camera).despawn();
    app.update();
    assert_restored(&app, camera);
    assert_eq!(
        app.world_mut()
            .query::<&Screenshot>()
            .iter(app.world())
            .count(),
        0
    );
}

#[test]
fn burst_releases_hold_when_a_new_window_camera_appears() {
    let (mut app, _, camera) = capture_app(true, true);
    begin_burst(&mut app);
    app.world_mut()
        .spawn((Camera::default(), RenderTarget::Window(WindowRef::Primary)));
    app.update();
    assert_restored(&app, camera);
}

#[test]
fn removing_provenance_ends_the_burst_hold() {
    let (mut app, _, camera) = capture_app(true, true);
    begin_burst(&mut app);
    app.world_mut()
        .remove_resource::<provenance::CaptureProvenance>();
    app.update();
    assert_restored(&app, camera);
}
