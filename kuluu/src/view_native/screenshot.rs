use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use bevy::asset::RenderAssetUsages;
use bevy::camera::{ImageRenderTarget, RenderTarget};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureUsages};
use bevy::render::view::screenshot::Screenshot;

use bevy::ui::DefaultUiCamera;
use bevy::window::{PrimaryWindow, WindowOccluded, WindowRef};

use kuluu_render::snapshot::ToastEvent;

pub(super) mod capture_burst;
mod provenance;
mod writer;
pub(super) use writer::ScreenshotWriter;

#[cfg(test)]
mod burst_tests;

const BURST_IDLE_GRACE: Duration = Duration::from_millis(200);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenshotFeedback {
    NotifyUser,
    Quiet,
}

#[derive(Message, Debug, Clone)]
pub struct ScreenshotRequest {
    pub path: PathBuf,
    pub feedback: ScreenshotFeedback,
    #[cfg_attr(
        not(any(test, target_os = "macos")),
        expect(dead_code, reason = "only the macOS capture path probes the drawable")
    )]
    probe_drawable: bool,
    /// Set for a player album capture: the character name that prefixes the
    /// album file. The album writer, not `path`, receives the frame.
    album_character: Option<String>,
}

impl ScreenshotRequest {
    pub fn user_requested(path: PathBuf) -> Self {
        Self {
            path,
            feedback: ScreenshotFeedback::NotifyUser,
            probe_drawable: false,
            album_character: None,
        }
    }

    /// The player's screenshot action. The frame goes to the album writer and
    /// the result reaches chat as a [`player_screenshot::PlayerScreenshotResult`].
    pub(super) fn player_album(character: String) -> Self {
        Self {
            path: PathBuf::new(),
            feedback: ScreenshotFeedback::Quiet,
            probe_drawable: false,
            album_character: Some(character),
        }
    }

    /// Automated capture must not add chat lines that change the captured layout.
    pub fn automation(path: PathBuf) -> Self {
        Self {
            path,
            feedback: ScreenshotFeedback::Quiet,
            probe_drawable: false,
            album_character: None,
        }
    }
    pub(super) fn keydrive(path: PathBuf) -> Self {
        Self {
            probe_drawable: true,
            ..Self::automation(path)
        }
    }
}

pub(super) fn configure_provenance(app: &mut App) {
    writer::configure(app);
    provenance::configure(app);
    capture_burst::configure(app);
}

static DEFAULT_PATH_COUNTER: AtomicU32 = AtomicU32::new(0);

pub fn next_default_path() -> PathBuf {
    let n = DEFAULT_PATH_COUNTER.fetch_add(1, Ordering::Relaxed);
    PathBuf::from(format!("screenshot-{n}.png"))
}

/// Focus-less GUI driving (kuluu-wwwv): a socket `screenshot` command bumps the
/// shared handle's seq; fire the request when it changes. Bevy captures by
/// reading back the render target, so the window can stay buried and the human
/// keeps working uninterrupted.
pub(crate) fn trigger_screenshot_from_socket(
    handle: Option<Res<super::DebugControlHandle>>,
    mut last_seq: Local<u64>,
    mut requests: MessageWriter<ScreenshotRequest>,
) {
    let Some(handle) = handle else {
        return;
    };
    let Ok(ctrl) = handle.0.lock() else {
        return;
    };
    let seq = ctrl.screenshot_seq();
    if seq != *last_seq {
        *last_seq = seq;
        let path = ctrl.screenshot_path().unwrap_or_else(next_default_path);
        requests.write(ScreenshotRequest::keydrive(path));
    }
}

/// Captures an occluded window through a temporary image target.
/// Occluded macOS windows lack a swapchain texture, so their views cannot provide screenshot pixels.
/// Cameras and implicit UI selection remain owned here until restoration.
#[derive(Resource)]
pub struct OccludedCapture {
    occluded: bool,
    /// `KULUU_WINDOW_HIDDEN` parks the window past every monitor
    /// (mod.rs `park_hidden_window_offscreen`), so it stays occluded even when
    /// no event says so: a window created while the session is locked never
    /// receives one (kuluu-next-j2a).
    parked: bool,
    image: Option<Handle<Image>>,
    /// Requests waiting for the retargeted cameras to render one frame.
    waiting: Vec<PathBuf>,
    /// Album captures waiting for the same frame; each holds a character name.
    album_waiting: Vec<String>,
    /// Original targets, restored after extraction and any optional burst hold.
    restore: Vec<(Entity, RenderTarget)>,
    captured: bool,
    /// Keeps implicit UI selection stable while its camera targets the capture image.
    pinned_ui_camera: Option<Entity>,
    /// The cameras' image target. A screenshot must name the same target,
    /// including its scale factor, to receive their output.
    target: Option<RenderTarget>,
    target_window: Option<Entity>,
    drawable_missing: bool,
    burst_enabled: bool,
    hold_until: Option<Instant>,
    /// A `capture_burst` is running: keep the offscreen route set up between
    /// its frames. [`capture_burst`] owns the value.
    capture_burst_hold: bool,
}

/// Where a `capture_burst` frame requested now would come from.
#[derive(Debug, Clone)]
enum BurstRoute {
    Primary,
    Offscreen(RenderTarget),
    /// The window cannot give frames and the cameras have not rendered to the
    /// capture image yet.
    Pending,
}

impl Default for OccludedCapture {
    fn default() -> Self {
        Self {
            occluded: false,
            parked: std::env::var_os("KULUU_WINDOW_HIDDEN").is_some(),
            image: None,
            waiting: Vec::new(),
            album_waiting: Vec::new(),
            restore: Vec::new(),
            captured: false,
            pinned_ui_camera: None,
            target: None,
            target_window: None,
            drawable_missing: false,
            burst_enabled: std::env::var("KULUU_SCREENSHOT_BURST").as_deref() == Ok("1"),
            hold_until: None,
            capture_burst_hold: false,
        }
    }
}

impl OccludedCapture {
    fn owns_target(&self, current: &RenderTarget) -> bool {
        matches!((self.target.as_ref(), current),
            (Some(RenderTarget::Image(expected)), RenderTarget::Image(actual)) if expected == actual)
    }

    fn burst_route(&self) -> BurstRoute {
        match (&self.target, self.restore.is_empty()) {
            (Some(target), false) if self.captured => BurstRoute::Offscreen(target.clone()),
            (_, false) => BurstRoute::Pending,
            _ if self.occluded || self.drawable_missing => BurstRoute::Pending,
            _ => BurstRoute::Primary,
        }
    }

    fn restore_targets(&mut self, cameras: &mut Query<(Entity, &mut RenderTarget), With<Camera>>) {
        let saved_cameras = self.restore.len();
        let mut restored_cameras = 0;
        for (entity, target) in std::mem::take(&mut self.restore) {
            if let Ok((_, mut current)) = cameras.get_mut(entity) {
                // A replacement owner may have already moved this camera elsewhere.
                if self.owns_target(&current) {
                    *current = target;
                    restored_cameras += 1;
                }
            }
        }
        tracing::debug!(
            cameras = restored_cameras,
            saved_cameras,
            "screenshot targets restored"
        );
        self.waiting.clear();
        self.album_waiting.clear();
        self.captured = false;
        self.target = None;
        self.target_window = None;
        self.drawable_missing = false;
        self.hold_until = None;
    }
}

/// Track the primary window's occlusion and keep a ready capture image while it
/// lasts; a freshly added image is not prepared in time for the same frame.
pub fn track_window_occlusion(
    mut events: MessageReader<WindowOccluded>,
    primary: Query<(Entity, &Window), With<PrimaryWindow>>,
    mut capture: ResMut<OccludedCapture>,
    mut images: ResMut<Assets<Image>>,
) {
    let Ok((primary_entity, window)) = primary.single() else {
        return;
    };
    let was_occluded = capture.occluded;
    for ev in events.read() {
        if ev.window == primary_entity {
            capture.occluded = ev.occluded;
        }
    }
    capture.occluded |= capture.parked;
    if capture.occluded != was_occluded {
        tracing::debug!(occluded = capture.occluded, "capture occlusion changed");
    }
    if !capture.occluded {
        if capture.restore.is_empty() {
            capture.image = None;
        }
        return;
    }
    prepare_capture_image(window, &mut capture, &mut images);
}

fn prepare_capture_image(
    window: &Window,
    capture: &mut OccludedCapture,
    images: &mut Assets<Image>,
) {
    let size = Extent3d {
        width: window.physical_width().max(1),
        height: window.physical_height().max(1),
        depth_or_array_layers: 1,
    };
    let current = capture.image.as_ref().and_then(|h| images.get(h));
    if current.is_some_and(|img| img.texture_descriptor.size == size) {
        return;
    }
    let mut image = Image::new_fill(
        size,
        TextureDimension::D2,
        &[0, 0, 0, 255],
        TextureFormat::Bgra8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.texture_descriptor.usage =
        TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_SRC | TextureUsages::RENDER_ATTACHMENT;
    capture.image = Some(images.add(image));
}

#[cfg(target_os = "macos")]
fn drawable_missing(handle: &bevy::window::RawHandleWrapper) -> bool {
    use objc2::runtime::AnyObject;
    use winit::raw_window_handle::RawWindowHandle;
    let RawWindowHandle::AppKit(appkit) = handle.get_window_handle() else {
        return false;
    };
    // SAFETY: The wrapper keeps the NSView alive. The capture system runs on the main thread.
    unsafe {
        let view = appkit.ns_view.cast::<AnyObject>().as_ref();
        let window: *mut AnyObject = objc2::msg_send![view, window];
        window.as_ref().is_some_and(|window| {
            let state: usize = objc2::msg_send![window, occlusionState];
            state & 2 == 0
        })
    }
}

#[cfg(target_os = "macos")]
fn probe_missing_drawable(
    capture: &mut OccludedCapture,
    primary: &Query<(Entity, &Window), With<PrimaryWindow>>,
    handles: &Query<&bevy::window::RawHandleWrapper>,
    images: &mut Assets<Image>,
) {
    if let Some((_, window)) = primary
        .single()
        .ok()
        .filter(|(entity, _)| handles.get(*entity).is_ok_and(drawable_missing))
    {
        prepare_capture_image(window, capture, images);
        capture.drawable_missing = true;
    }
}

/// The capture image target and the primary window it stands in for, while that
/// window cannot give pixels itself.
fn offscreen_target(
    capture: &OccludedCapture,
    primary: &Query<(Entity, &Window), With<PrimaryWindow>>,
) -> Option<(RenderTarget, Entity)> {
    if !(capture.occluded || capture.drawable_missing) {
        return None;
    }
    let handle = capture.image.clone()?;
    let (entity, window) = primary.single().ok()?;
    let target = RenderTarget::Image(ImageRenderTarget {
        handle,
        scale_factor: window.scale_factor(),
    });
    Some((target, entity))
}

/// Phase 1 of an offscreen capture: move the window's cameras to the image for
/// the next frame.
fn retarget_cameras(
    capture: &mut OccludedCapture,
    commands: &mut Commands,
    cameras: &mut Query<(Entity, &mut RenderTarget), With<Camera>>,
    ui_markers: &Query<(), With<IsDefaultUiCamera>>,
    default_ui_camera: Option<Entity>,
    primary_entity: Entity,
    target: RenderTarget,
) {
    for (entity, mut current) in cameras {
        let to_primary = match &*current {
            RenderTarget::Window(WindowRef::Primary) => true,
            RenderTarget::Window(WindowRef::Entity(e)) => *e == primary_entity,
            _ => false,
        };
        if to_primary {
            if Some(entity) == default_ui_camera && !ui_markers.contains(entity) {
                commands.entity(entity).insert(IsDefaultUiCamera);
                capture.pinned_ui_camera = Some(entity);
            }
            capture.restore.push((entity, current.clone()));
            *current = target.clone();
        }
    }
    capture.target = Some(target);
    capture.target_window = Some(primary_entity);
    capture.captured = false;
}

pub(crate) fn process_screenshot_requests(
    mut events: MessageReader<ScreenshotRequest>,
    mut commands: Commands,
    mut toasts: MessageWriter<ToastEvent>,
    mut capture: ResMut<OccludedCapture>,
    primary: Query<(Entity, &Window), With<PrimaryWindow>>,
    mut cameras: ParamSet<(
        DefaultUiCamera,
        Query<(Entity, &mut RenderTarget), With<Camera>>,
    )>,
    ui_markers: Query<(), With<IsDefaultUiCamera>>,
    provenance: Option<Res<provenance::CaptureProvenance>>,
    #[cfg(target_os = "macos")] mut images: ResMut<Assets<Image>>,
    #[cfg(target_os = "macos")] handles: Query<&bevy::window::RawHandleWrapper>,
    #[cfg(target_os = "macos")] _main_thread: bevy::ecs::system::NonSendMarker,
) {
    let now = Instant::now();
    let burst = capture.burst_enabled && provenance.is_some();
    let target_valid = primary.single().is_ok_and(|(entity, window)| {
        capture.target_window == Some(entity)
            && (capture.occluded || capture.drawable_missing)
            && matches!(capture.target.as_ref(), Some(RenderTarget::Image(target))
                if Some(&target.handle) == capture.image.as_ref()
                    && target.scale_factor == window.scale_factor())
    }) && capture.restore.iter().all(|(entity, _)| {
        cameras
            .p1()
            .get(*entity)
            .is_ok_and(|(_, current)| capture.owns_target(current))
    });
    let new_window_camera = cameras.p1().iter().any(|(_, target)| match target {
        RenderTarget::Window(WindowRef::Primary) => true,
        RenderTarget::Window(WindowRef::Entity(entity)) => Some(*entity) == capture.target_window,
        _ => false,
    });
    let target_valid = target_valid && !new_window_camera;
    let holding = capture.capture_burst_hold
        || burst && capture.hold_until.is_some_and(|deadline| now < deadline);
    if !capture.restore.is_empty() && (!target_valid || (capture.captured && !holding)) {
        capture.restore_targets(&mut cameras.p1());
    }
    // Bevy renders this extraction into a fresh screenshot attachment, then copies its pixels.
    if !capture.restore.is_empty() && !capture.captured {
        if let Some(target) = capture.target.clone() {
            for path in std::mem::take(&mut capture.waiting) {
                provenance::spawn_capture(
                    &mut commands,
                    target.clone(),
                    path,
                    provenance.as_deref(),
                );
            }
            for character in std::mem::take(&mut capture.album_waiting) {
                super::player_screenshot::spawn_album_capture(
                    &mut commands,
                    target.clone(),
                    character,
                );
            }
        }
        capture.captured = true;
    }

    let default_ui_camera = cameras.p0().get();
    let has_window_camera = cameras
        .p1()
        .iter()
        .any(|(_, target)| matches!(target, RenderTarget::Window(_)));
    // A burst reads the capture image every frame, so it sets the route up itself.
    if capture.capture_burst_hold && capture.restore.is_empty() {
        #[cfg(target_os = "macos")]
        if !capture.occluded && has_window_camera {
            probe_missing_drawable(&mut capture, &primary, &handles, &mut images);
        }
        if let Some((target, primary_entity)) =
            offscreen_target(&capture, &primary).filter(|_| has_window_camera)
        {
            retarget_cameras(
                &mut capture,
                &mut commands,
                &mut cameras.p1(),
                &ui_markers,
                default_ui_camera,
                primary_entity,
                target,
            );
        }
    }
    for req in events.read() {
        let path = req.path.clone();
        let display = path.display().to_string();
        let retargeted = !capture.restore.is_empty();
        #[cfg(target_os = "macos")]
        if req.probe_drawable && !capture.occluded && !retargeted && has_window_camera {
            probe_missing_drawable(&mut capture, &primary, &handles, &mut images);
        }
        let offscreen = offscreen_target(&capture, &primary);
        let Some((target, primary_entity)) = offscreen.filter(|_| retargeted || has_window_camera)
        else {
            tracing::debug!(
                path = %path.display(),
                route = "primary_window",
                occluded = capture.occluded,
                image_ready = capture.image.is_some(),
                has_window_camera,
                "screenshot admitted"
            );
            if let Some(character) = req.album_character.clone() {
                super::player_screenshot::spawn_album_capture(
                    &mut commands,
                    Screenshot::primary_window().0,
                    character,
                );
                continue;
            }
            provenance::spawn_capture(
                &mut commands,
                Screenshot::primary_window().0,
                path,
                provenance.as_deref(),
            );
            if req.feedback == ScreenshotFeedback::NotifyUser {
                toasts.write(ToastEvent::system(format!(
                    "/screenshot: capturing -> {display}"
                )));
            }
            continue;
        };
        if capture.restore.is_empty() {
            retarget_cameras(
                &mut capture,
                &mut commands,
                &mut cameras.p1(),
                &ui_markers,
                default_ui_camera,
                primary_entity,
                target.clone(),
            );
        }
        tracing::debug!(
            path = %path.display(),
            route = "offscreen_image",
            retargeted_cameras = capture.restore.len(),
            "screenshot admitted"
        );
        if burst {
            capture.hold_until = Some(now + BURST_IDLE_GRACE);
        }
        match (capture.captured, req.album_character.clone()) {
            // The cameras still target the image for this frame's extraction.
            (true, Some(character)) => {
                super::player_screenshot::spawn_album_capture(&mut commands, target, character);
            }
            (true, None) => {
                provenance::spawn_capture(&mut commands, target, path, provenance.as_deref());
            }
            (false, Some(character)) => capture.album_waiting.push(character),
            (false, None) => capture.waiting.push(path),
        }
        if req.feedback == ScreenshotFeedback::NotifyUser {
            toasts.write(ToastEvent::system(format!(
                "/screenshot: capturing offscreen (window occluded) -> {display}"
            )));
        }
    }
    if capture.restore.is_empty() {
        if let Some(entity) = capture.pinned_ui_camera.take() {
            if ui_markers.contains(entity) {
                commands.entity(entity).remove::<IsDefaultUiCamera>();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn default_ui_camera(app: &mut App) -> Option<Entity> {
        use bevy::ecs::system::RunSystemOnce;
        app.world_mut()
            .run_system_once(|camera: DefaultUiCamera| camera.get())
            .unwrap()
    }

    #[test]
    fn a_parked_window_captures_offscreen_without_an_occlusion_event() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .add_message::<WindowOccluded>()
            .insert_resource(OccludedCapture {
                parked: true,
                ..default()
            })
            .add_systems(Update, track_window_occlusion);
        let window = app
            .world_mut()
            .spawn((Window::default(), PrimaryWindow))
            .id();
        app.update();
        let ready = |app: &App| {
            let capture = app.world().resource::<OccludedCapture>();
            capture.occluded && capture.image.is_some()
        };
        assert!(ready(&app));
        app.world_mut().write_message(WindowOccluded {
            window,
            occluded: false,
        });
        app.update();
        assert!(
            ready(&app),
            "an unlock event does not bring a parked window back"
        );
    }

    #[test]
    fn occluded_capture_retargets_for_one_frame_then_restores() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .add_message::<ScreenshotRequest>()
            .add_message::<ToastEvent>()
            .add_message::<WindowOccluded>()
            .init_resource::<OccludedCapture>()
            .add_systems(
                Update,
                (track_window_occlusion, process_screenshot_requests).chain(),
            );
        let window = app
            .world_mut()
            .spawn((
                Window {
                    // A 2x display scale exposes a capture that names the image at 1.0.
                    resolution: bevy::window::WindowResolution::new(640, 400)
                        .with_scale_factor_override(2.0),
                    ..default()
                },
                PrimaryWindow,
            ))
            .id();
        let camera = app
            .world_mut()
            .spawn((Camera::default(), RenderTarget::Window(WindowRef::Primary)))
            .id();
        app.world_mut().write_message(WindowOccluded {
            window,
            occluded: true,
        });
        app.update();
        let target = |app: &App| app.world().get::<RenderTarget>(camera).unwrap().clone();
        assert!(matches!(target(&app), RenderTarget::Window(_)));

        app.world_mut()
            .write_message(ScreenshotRequest::user_requested("unused.png".into()));
        app.update();
        assert!(
            matches!(target(&app), RenderTarget::Image(ref i) if i.scale_factor == 2.0),
            "phase 1 retargets at the window scale"
        );
        assert_eq!(default_ui_camera(&mut app), Some(camera));
        assert!(app.world().get::<IsDefaultUiCamera>(camera).is_some());
        app.update();
        let image_target = |t: &RenderTarget| {
            t.as_image().cloned().zip(match t {
                RenderTarget::Image(i) => Some(i.scale_factor),
                _ => None,
            })
        };
        let shots: Vec<_> = app
            .world_mut()
            .query::<&Screenshot>()
            .iter(app.world())
            .map(|s| image_target(&s.0))
            .collect();
        assert_eq!(
            shots,
            [image_target(&target(&app))],
            "capture names the camera's exact image and scale factor"
        );
        app.update();
        assert!(
            matches!(target(&app), RenderTarget::Window(WindowRef::Primary)),
            "phase 3 restores the window target"
        );
        assert_eq!(default_ui_camera(&mut app), Some(camera));
        assert!(app.world().get::<IsDefaultUiCamera>(camera).is_none());

        app.world_mut().entity_mut(camera).insert(IsDefaultUiCamera);
        app.world_mut()
            .write_message(ScreenshotRequest::user_requested(
                "unused-explicit.png".into(),
            ));
        for _ in 0..3 {
            app.update();
        }
        assert!(app.world().get::<IsDefaultUiCamera>(camera).is_some());
        assert_eq!(default_ui_camera(&mut app), Some(camera));
    }

    fn parked_capture_app() -> (App, Entity) {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .add_message::<ScreenshotRequest>()
            .add_message::<ToastEvent>()
            .add_message::<WindowOccluded>()
            .insert_resource(OccludedCapture {
                parked: true,
                ..default()
            })
            .add_systems(
                Update,
                (track_window_occlusion, process_screenshot_requests).chain(),
            );
        app.world_mut().spawn((Window::default(), PrimaryWindow));
        let camera = app
            .world_mut()
            .spawn((Camera::default(), RenderTarget::Window(WindowRef::Primary)))
            .id();
        app.update();
        (app, camera)
    }

    #[test]
    fn native_occlusion_keeps_the_image_until_the_quiet_capture_finishes() {
        use bevy::ecs::system::RunSystemOnce;
        let (mut app, camera) = parked_capture_app();
        {
            let mut capture = app.world_mut().resource_mut::<OccludedCapture>();
            capture.parked = false;
            capture.occluded = false;
            capture.drawable_missing = true;
        }
        app.world_mut()
            .write_message(ScreenshotRequest::keydrive("unused-native.png".into()));
        app.world_mut()
            .run_system_once(process_screenshot_requests)
            .unwrap();
        app.world_mut()
            .resource_mut::<Messages<ScreenshotRequest>>()
            .clear();
        app.update();
        assert!(matches!(
            app.world().get::<RenderTarget>(camera),
            Some(RenderTarget::Image(_))
        ));
        assert_eq!(
            app.world_mut()
                .query::<&Screenshot>()
                .iter(app.world())
                .count(),
            1
        );
        app.update();
        assert!(matches!(
            app.world().get::<RenderTarget>(camera),
            Some(RenderTarget::Window(_))
        ));
        assert!(!app.world().resource::<OccludedCapture>().drawable_missing);
    }

    #[test]
    fn consecutive_captures_preserve_implicit_ui_selection_until_final_restore() {
        let (mut app, camera) = parked_capture_app();
        app.world_mut()
            .write_message(ScreenshotRequest::user_requested("unused-first.png".into()));
        app.update();
        app.update();
        app.world_mut()
            .write_message(ScreenshotRequest::user_requested("unused-next.png".into()));
        app.update();
        assert_eq!(default_ui_camera(&mut app), Some(camera));
        assert!(matches!(
            app.world().get::<RenderTarget>(camera),
            Some(RenderTarget::Image(_))
        ));
        app.update();
        app.update();
        assert_eq!(default_ui_camera(&mut app), Some(camera));
        assert!(app.world().get::<IsDefaultUiCamera>(camera).is_none());
        assert!(matches!(
            app.world().get::<RenderTarget>(camera),
            Some(RenderTarget::Window(_))
        ));
    }

    #[test]
    fn provenance_preserves_quiet_feedback_and_existing_camera_ownership() {
        for occluded in [false, true] {
            let (mut app, camera) = parked_capture_app();
            app.init_resource::<provenance::CaptureProvenance>();
            {
                let mut capture = app.world_mut().resource_mut::<OccludedCapture>();
                capture.parked = occluded;
                capture.occluded = occluded;
            }
            app.world_mut().write_message(ScreenshotRequest::automation(
                "unused-provenance.png".into(),
            ));
            app.update();
            if occluded {
                app.update();
            }
            assert_eq!(
                app.world_mut()
                    .query::<&Screenshot>()
                    .iter(app.world())
                    .count(),
                1
            );
            assert!(app.world().resource::<Messages<ToastEvent>>().is_empty());
            app.update();
            assert!(matches!(
                app.world().get::<RenderTarget>(camera),
                Some(RenderTarget::Window(_))
            ));
            assert!(app.world().get::<IsDefaultUiCamera>(camera).is_none());
        }
    }

    #[test]
    fn selected_camera_despawn_drops_temporary_capture_ownership() {
        let (mut app, camera) = parked_capture_app();
        app.world_mut()
            .write_message(ScreenshotRequest::user_requested(
                "unused-despawn.png".into(),
            ));
        app.update();
        app.world_mut().entity_mut(camera).despawn();
        app.update();
        app.update();
        let capture = app.world().resource::<OccludedCapture>();
        assert!(capture.restore.is_empty());
        assert!(capture.pinned_ui_camera.is_none());
        assert_eq!(default_ui_camera(&mut app), None);
    }

    #[test]
    fn feedback_policy_preserves_visible_and_occluded_capture_pipeline() {
        for occluded in [false, true] {
            for feedback in [ScreenshotFeedback::Quiet, ScreenshotFeedback::NotifyUser] {
                let mut app = App::new();
                app.add_plugins(MinimalPlugins)
                    .init_resource::<Assets<Image>>()
                    .add_message::<ScreenshotRequest>()
                    .add_message::<ToastEvent>()
                    .add_message::<WindowOccluded>()
                    .insert_resource(OccludedCapture {
                        occluded,
                        parked: false,
                        ..default()
                    })
                    .add_systems(
                        Update,
                        (track_window_occlusion, process_screenshot_requests).chain(),
                    );
                app.world_mut().spawn((
                    Window {
                        resolution: bevy::window::WindowResolution::new(640, 400)
                            .with_scale_factor_override(2.0),
                        ..default()
                    },
                    PrimaryWindow,
                ));
                let camera = app
                    .world_mut()
                    .spawn((Camera::default(), RenderTarget::Window(WindowRef::Primary)))
                    .id();
                app.update();
                let path = PathBuf::from("unused-feedback.png");
                app.world_mut().write_message(ScreenshotRequest {
                    path: path.clone(),
                    feedback,
                    probe_drawable: false,
                    album_character: None,
                });
                app.update();
                let notices = app.world().resource::<Messages<ToastEvent>>();
                let mut cursor = notices.get_cursor();
                let text: Vec<_> = cursor
                    .read(notices)
                    .map(|event| event.line.text.clone())
                    .collect();
                let expected = if feedback == ScreenshotFeedback::Quiet {
                    Vec::new()
                } else if occluded {
                    vec![
                        "/screenshot: capturing offscreen (window occluded) -> unused-feedback.png"
                            .to_owned(),
                    ]
                } else {
                    vec!["/screenshot: capturing -> unused-feedback.png".to_owned()]
                };
                assert_eq!(text, expected);
                if occluded {
                    let capture = app.world().resource::<OccludedCapture>();
                    assert_eq!(capture.waiting, [path]);
                    assert!(
                        matches!(app.world().get::<RenderTarget>(camera), Some(RenderTarget::Image(target)) if target.scale_factor == 2.0)
                    );
                    assert!(app.world().get::<IsDefaultUiCamera>(camera).is_some());
                }
                for _ in 0..2 {
                    app.update();
                    assert_eq!(
                        cursor
                            .read(app.world().resource::<Messages<ToastEvent>>())
                            .count(),
                        0
                    );
                }
                let captures: Vec<_> = app
                    .world_mut()
                    .query::<&Screenshot>()
                    .iter(app.world())
                    .map(|shot| shot.0.clone())
                    .collect();
                assert_eq!(captures.len(), 1);
                if occluded {
                    assert!(
                        matches!(&captures[0], RenderTarget::Image(target) if target.scale_factor == 2.0)
                    );
                    assert!(app.world().resource::<OccludedCapture>().waiting.is_empty());
                    assert!(app.world().resource::<OccludedCapture>().restore.is_empty());
                    assert!(app.world().get::<IsDefaultUiCamera>(camera).is_none());
                } else {
                    assert!(matches!(
                        &captures[0],
                        RenderTarget::Window(WindowRef::Primary)
                    ));
                }
                assert!(matches!(
                    app.world().get::<RenderTarget>(camera),
                    Some(RenderTarget::Window(WindowRef::Primary))
                ));
                assert_eq!(default_ui_camera(&mut app), Some(camera));
            }
        }
    }

    #[test]
    fn mixed_occluded_batch_notifies_only_user_request_and_captures_both() {
        let (mut app, camera) = parked_capture_app();
        app.world_mut()
            .write_message(ScreenshotRequest::automation("unused-quiet.png".into()));
        app.world_mut()
            .write_message(ScreenshotRequest::user_requested("unused-user.png".into()));
        app.update();
        let notices = app.world().resource::<Messages<ToastEvent>>();
        let mut cursor = notices.get_cursor();
        let text: Vec<_> = cursor
            .read(notices)
            .map(|event| event.line.text.clone())
            .collect();
        assert_eq!(
            text,
            ["/screenshot: capturing offscreen (window occluded) -> unused-user.png"]
        );
        assert_eq!(
            app.world().resource::<OccludedCapture>().waiting,
            [
                PathBuf::from("unused-quiet.png"),
                PathBuf::from("unused-user.png")
            ]
        );
        app.update();
        assert_eq!(
            app.world_mut()
                .query::<&Screenshot>()
                .iter(app.world())
                .count(),
            2
        );
        app.update();
        assert!(matches!(
            app.world().get::<RenderTarget>(camera),
            Some(RenderTarget::Window(WindowRef::Primary))
        ));
        assert!(app.world().get::<IsDefaultUiCamera>(camera).is_none());
    }

    #[test]
    fn socket_capture_sequence_emits_quiet_requests_with_explicit_and_default_paths() {
        let control = kuluu_session::debug_control::DebugControl::new_shared();
        let mut app = App::new();
        app.add_message::<ScreenshotRequest>()
            .insert_resource(super::super::DebugControlHandle(control.clone()))
            .add_systems(Update, trigger_screenshot_from_socket);
        control
            .lock()
            .unwrap()
            .request_screenshot(Some("socket.png".into()));
        app.update();
        let messages = app.world().resource::<Messages<ScreenshotRequest>>();
        let mut cursor = messages.get_cursor();
        let requests: Vec<_> = cursor.read(messages).collect();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].path, PathBuf::from("socket.png"));
        assert!(requests[0].probe_drawable);
        assert_eq!(requests[0].feedback, ScreenshotFeedback::Quiet);
        app.update();
        assert_eq!(
            cursor
                .read(app.world().resource::<Messages<ScreenshotRequest>>())
                .count(),
            0
        );
        control.lock().unwrap().request_screenshot(None);
        app.update();
        let requests: Vec<_> = cursor
            .read(app.world().resource::<Messages<ScreenshotRequest>>())
            .collect();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].feedback, ScreenshotFeedback::Quiet);
        assert!(requests[0]
            .path
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("screenshot-"));
    }

    #[test]
    fn default_paths_never_repeat() {
        let first = next_default_path();
        let second = next_default_path();
        assert_ne!(first, second);
        for path in [&first, &second] {
            let name = path.file_name().unwrap().to_str().unwrap();
            assert!(name.starts_with("screenshot-"), "{name}");
            assert!(name.ends_with(".png"), "{name}");
        }
    }
}
