use bevy::picking::events::PointerState;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
#[cfg(not(target_arch = "wasm32"))]
use bevy::window::{CursorGrabMode, CursorOptions};
use bevy::window::{CursorIcon, PrimaryWindow, SystemCursorIcon};

#[cfg(not(target_arch = "wasm32"))]
use crate::mouse::CursorLockRequest;
use crate::mouse::MousePointer;
use crate::picking::HoveredEntity;
pub use kuluu_render_core::pointer_state::primary_pointer_is_held;

#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CursorStyle {
    #[default]
    Arrow,
    Hand,
    Rotate,
}

pub fn system_cursor_icon(style: CursorStyle) -> SystemCursorIcon {
    match style {
        CursorStyle::Arrow => SystemCursorIcon::Default,
        CursorStyle::Hand => SystemCursorIcon::Pointer,
        CursorStyle::Rotate => SystemCursorIcon::Grabbing,
    }
}

#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct CursorRequests {
    pub rotate: bool,
    pub hand: bool,
}

pub struct CursorPlugin;

impl Plugin for CursorPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CursorStyle>()
            .init_resource::<CursorRequests>()
            .add_systems(
                Update,
                (
                    rotate_writer_system,
                    entity_hover_writer_system,
                    ui_hover_writer_system,
                    resolve_cursor_style_system,
                    apply_cursor_icon_system.run_if(not(resource_exists::<
                        crate::game_pointer::GamePointerSpriteActive,
                    >)),
                    #[cfg(not(target_arch = "wasm32"))]
                    apply_cursor_lock_system,
                    trace_pointer_system
                        .run_if(|| tracing::enabled!(target: "hover_trace", tracing::Level::DEBUG)),
                )
                    .chain(),
            );
    }
}

/// With `RUST_LOG=hover_trace=debug`, logs each frame where the pointer state changed: the hovered
/// entity id, the resolved style, the window icon, and the mouse hover map and held UI hovers.
/// Each hit names the Kuluu components on it and its nearest ancestors, so a blocking node is
/// identifiable from the log.
fn trace_pointer_system(
    world: &World,
    frame: Option<Res<bevy::diagnostic::FrameCount>>,
    hovered: Res<HoveredEntity>,
    style: Res<CursorStyle>,
    hover_map: Option<Res<bevy::picking::hover::HoverMap>>,
    ui_hovered: Query<(Entity, &Hovered)>,
    icon: Query<&CursorIcon, With<PrimaryWindow>>,
    parents: Query<&ChildOf>,
    mut last: Local<String>,
) {
    let own_components = |entity: Entity| -> Vec<String> {
        world
            .inspect_entity(entity)
            .map(|infos| {
                infos
                    .map(|(_, info)| info.name().to_string())
                    .filter(|name| !name.starts_with("bevy_"))
                    .map(|name| name.rsplit("::").next().unwrap_or(&name).to_string())
                    .collect()
            })
            .unwrap_or_default()
    };
    let describe = |entity: Entity| -> String {
        std::iter::once(entity)
            .chain(parents.iter_ancestors(entity).take(3))
            .map(|e| own_components(e).join("+"))
            .collect::<Vec<_>>()
            .join(" < ")
    };
    let mouse_hits: Vec<(Entity, f32, String)> = hover_map
        .as_ref()
        .and_then(|map| map.get(&bevy::picking::pointer::PointerId::Mouse))
        .map(|hits| {
            hits.iter()
                .map(|(e, hit)| (*e, (hit.depth * 10.0).round() / 10.0, describe(*e)))
                .collect()
        })
        .unwrap_or_default();
    let ui: Vec<Entity> = ui_hovered
        .iter()
        .filter(|(_, h)| h.0)
        .map(|(e, _)| e)
        .collect();
    let now = format!(
        "hovered={:?} style={:?} icon={:?} mouse_hits={mouse_hits:?} ui_hovered={ui:?}",
        hovered.id,
        *style,
        icon.single().ok()
    );
    if *last != now {
        let frame = frame.map_or(0, |f| f.0);
        tracing::debug!(target: "hover_trace", frame, "{now}");
        *last = now;
    }
}

/// A drag that turns the camera shows the rotate cursor and locks the pointer. Where the left button
/// walks ([`crate::mouse::pointer_walk_system`]) the cursor stays free and visible; Type 2 steers by where it sits against the window centre. Whether the reference hides
/// the cursor during a walking drag is unobserved.
fn rotate_writer_system(
    pointer: Res<MousePointer>,
    camera_mode: Option<Res<crate::camera::CameraMode>>,
    roles: Option<Res<crate::mouse::MouseButtonRoles>>,
    mode: Option<Res<kuluu_render_ui::input_mode::InputMode>>,
    mut req: ResMut<CursorRequests>,
) {
    let roles = roles.as_deref().copied().unwrap_or_default();
    let left_aims = camera_mode
        .as_deref()
        .is_some_and(|mode| roles.left_aims(*mode));
    // Only the world takes a camera drag; a menu drag keeps its cursor free.
    let world =
        mode.is_none_or(|mode| matches!(*mode, kuluu_render_ui::input_mode::InputMode::World));
    req.rotate = world
        && ((left_aims && pointer.left && pointer.left_dragged)
            || (pointer.right && pointer.right_dragged));
}

fn entity_hover_writer_system(hovered: Res<HoveredEntity>, mut req: ResMut<CursorRequests>) {
    if hovered.id.is_some() {
        req.hand = true;
    }
}

fn ui_hover_writer_system(
    interactions: Query<(Entity, &Hovered)>,
    pointers: Option<Res<PointerState>>,
    parents: Query<&ChildOf>,
    mouse: Option<Res<MousePointer>>,
    mut req: ResMut<CursorRequests>,
) {
    // A press keeps its element's hand only until it becomes a drag: a drag that leaves the element
    // shows the pointer of what it is over, as the reference's item drag does.
    let dragged = mouse.is_some_and(|mouse| mouse.left_dragged);
    for (entity, hovered) in &interactions {
        if hovered.0
            || !dragged
                && pointers
                    .as_ref()
                    .is_some_and(|pointers| primary_pointer_is_held(entity, pointers, &parents))
        {
            req.hand = true;
            return;
        }
    }
}

pub(crate) fn resolve_cursor_style_system(
    mut style: ResMut<CursorStyle>,
    mut req: ResMut<CursorRequests>,
) {
    let want = if req.rotate {
        CursorStyle::Rotate
    } else if req.hand {
        CursorStyle::Hand
    } else {
        CursorStyle::Arrow
    };
    if *style != want {
        *style = want;
    }
    req.rotate = false;
    req.hand = false;
}

fn apply_cursor_icon_system(
    style: Res<CursorStyle>,
    window_q: Query<Entity, With<PrimaryWindow>>,
    mut commands: Commands,
) {
    if !style.is_changed() {
        return;
    }
    let Ok(window) = window_q.single() else {
        return;
    };
    commands
        .entity(window)
        .insert(CursorIcon::System(system_cursor_icon(*style)));
}

/// A locked drag leaves the OS cursor at the press point while [`MousePointer`] moves with the
/// drag, so the unlock moves the OS cursor to the drag end. The reference draws its pointer there
/// (docs/mouse-cam-type2-still-repress-paired-observations-implement-d433-w80-20261225.json).
#[cfg(not(target_arch = "wasm32"))]
fn apply_cursor_lock_system(
    style: Res<CursorStyle>,
    lock_request: Res<CursorLockRequest>,
    pointer: Res<MousePointer>,
    mut win_q: Query<&mut Window, With<PrimaryWindow>>,
    mut opts_q: Query<&mut CursorOptions, With<PrimaryWindow>>,
) {
    let focused = win_q.single().map(|w| w.focused).unwrap_or(false);
    let rotating = matches!(*style, CursorStyle::Rotate) && focused;

    let Ok(mut opts) = opts_q.single_mut() else {
        return;
    };
    let want_grab = if lock_request.locked || rotating {
        CursorGrabMode::Locked
    } else {
        CursorGrabMode::None
    };
    if opts.grab_mode != want_grab {
        let unlocks = opts.grab_mode == CursorGrabMode::Locked;
        opts.grab_mode = want_grab;
        // A focus loss also unlocks; the pointer belongs to another application then.
        let drag_end = pointer.cursor_pos.filter(|_| unlocks && focused);
        if let (Some(end), Ok(mut window)) = (drag_end, win_q.single_mut()) {
            let inside = end.clamp(Vec2::ZERO, (window.size() - Vec2::ONE).max(Vec2::ZERO));
            window.set_cursor_position(Some(inside));
        }
    }
    let want_visible = !rotating;
    if opts.visible != want_visible {
        opts.visible = want_visible;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_cursor_icon_maps_each_style() {
        assert_eq!(
            system_cursor_icon(CursorStyle::Arrow),
            SystemCursorIcon::Default
        );
        assert_eq!(
            system_cursor_icon(CursorStyle::Hand),
            SystemCursorIcon::Pointer
        );
        assert_eq!(
            system_cursor_icon(CursorStyle::Rotate),
            SystemCursorIcon::Grabbing
        );
    }

    #[test]
    fn priority_rotate_beats_hand_beats_arrow() {
        let mut req = CursorRequests {
            rotate: true,
            hand: true,
        };
        let want = if req.rotate {
            CursorStyle::Rotate
        } else if req.hand {
            CursorStyle::Hand
        } else {
            CursorStyle::Arrow
        };
        assert_eq!(want, CursorStyle::Rotate);
        req.rotate = false;
        let want = if req.rotate {
            CursorStyle::Rotate
        } else if req.hand {
            CursorStyle::Hand
        } else {
            CursorStyle::Arrow
        };
        assert_eq!(want, CursorStyle::Hand);
        req.hand = false;
        let want = if req.rotate {
            CursorStyle::Rotate
        } else if req.hand {
            CursorStyle::Hand
        } else {
            CursorStyle::Arrow
        };
        assert_eq!(want, CursorStyle::Arrow);
    }

    #[test]
    fn only_a_camera_drag_asks_for_the_rotate_cursor() {
        use crate::mouse::MouseButtonRoles::{LeftWalks, MiddleWalks};
        let rotate = |mode: crate::camera::CameraMode, left: bool, roles| {
            let mut app = App::new();
            app.insert_resource(MousePointer {
                left,
                left_dragged: left,
                right: !left,
                right_dragged: !left,
                ..Default::default()
            })
            .insert_resource(mode)
            .insert_resource::<crate::mouse::MouseButtonRoles>(roles)
            .init_resource::<CursorRequests>()
            .add_systems(Update, rotate_writer_system);
            app.update();
            app.world().resource::<CursorRequests>().rotate
        };
        use crate::camera::CameraMode::{Chase, FirstPerson};
        assert!(
            !rotate(Chase, true, LeftWalks),
            "a walking left drag keeps the cursor"
        );
        assert!(rotate(Chase, true, MiddleWalks));
        assert!(rotate(Chase, false, LeftWalks));
        assert!(rotate(FirstPerson, true, LeftWalks));
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn lock_app() -> (App, Entity) {
        let mut app = App::new();
        app.init_resource::<CursorStyle>()
            .init_resource::<CursorLockRequest>()
            .init_resource::<MousePointer>()
            .add_systems(Update, apply_cursor_lock_system);
        let mut window = Window::default();
        window.resolution = bevy::window::WindowResolution::new(800, 600);
        let window = app
            .world_mut()
            .spawn((window, CursorOptions::default(), PrimaryWindow))
            .id();
        (app, window)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn os_cursor(app: &App, window: Entity) -> Option<Vec2> {
        app.world().get::<Window>(window).unwrap().cursor_position()
    }

    /// Locks on a drag, moves the drag to `end` and releases.
    #[cfg(not(target_arch = "wasm32"))]
    fn locked_drag(app: &mut App, end: Vec2) {
        *app.world_mut().resource_mut::<CursorStyle>() = CursorStyle::Rotate;
        app.update();
        app.world_mut().resource_mut::<MousePointer>().cursor_pos = Some(end);
        app.update();
        *app.world_mut().resource_mut::<CursorStyle>() = CursorStyle::Arrow;
        app.update();
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn an_unlock_moves_the_os_cursor_to_the_drag_end() {
        let (mut app, window) = lock_app();
        locked_drag(&mut app, Vec2::new(500.0, 300.0));
        assert_eq!(os_cursor(&app, window), Some(Vec2::new(500.0, 300.0)));

        locked_drag(&mut app, Vec2::new(900.0, -20.0));
        assert_eq!(os_cursor(&app, window), Some(Vec2::new(799.0, 0.0)));
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_release_without_a_lock_does_not_move_the_os_cursor() {
        let (mut app, window) = lock_app();
        app.world_mut().resource_mut::<MousePointer>().cursor_pos = Some(Vec2::new(500.0, 300.0));
        app.update();
        app.update();
        assert_eq!(os_cursor(&app, window), None);
    }
}
