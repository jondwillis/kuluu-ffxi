#![cfg(not(target_arch = "wasm32"))]

use bevy::input::mouse::MouseWheel;
use bevy::prelude::*;
use bevy::ui::RelativeCursorPosition;

use crate::keybinds::{Action, Bindings};
use crate::mouse::MousePointer;

use super::{
    zone_half_span, MinimapMode, MinimapRoot, MinimapState, MinimapView, MinimapZoom,
    MINIMAP_UI_SIZE_PX, RECENTER_IDLE_FRAMES, RECENTER_LERP_FRAMES, ZOOM_STEP_FACTOR,
};

#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct MinimapHoverGate {
    pub hovered: bool,
    available: bool,
}

pub fn update_minimap_hover_gate(
    q: Query<&RelativeCursorPosition, With<MinimapRoot>>,
    mode: Res<crate::input_mode::InputMode>,
    visible: Res<super::MinimapVisible>,
    mut gate: ResMut<MinimapHoverGate>,
) {
    let available = visible.0 && !crate::hud::map_screen::map_open(&mode);
    let hovered = available && q.single().is_ok_and(|cursor| cursor.cursor_over());
    if gate.available != available || gate.hovered != hovered {
        *gate = MinimapHoverGate { hovered, available };
    }
}

pub fn handle_minimap_zoom_input(
    keys: Res<ButtonInput<KeyCode>>,
    bindings: Res<Bindings>,
    state: Res<MinimapState>,
    mode: Res<MinimapMode>,
    hover_gate: Res<MinimapHoverGate>,
    mut wheel: MessageReader<MouseWheel>,
    mut pointer: ResMut<MousePointer>,
    mut zoom: ResMut<MinimapZoom>,
    mut view: ResMut<MinimapView>,
) {
    let mut wheel_delta = 0.0;
    for ev in wheel.read() {
        wheel_delta += ev.y;
    }

    if !hover_gate.hovered {
        return;
    }

    let half_span = zone_half_span(state.active_aabb(*mode));

    if wheel_delta > 0.0 {
        zoom.zoom_by(1.0 / ZOOM_STEP_FACTOR, half_span);
        view.idle_frames = 0;
    } else if wheel_delta < 0.0 {
        zoom.zoom_by(ZOOM_STEP_FACTOR, half_span);
        view.idle_frames = 0;
    }

    if wheel_delta != 0.0 {
        pointer.wheel = 0.0;
    }

    if bindings.just_pressed(Action::CameraZoomIn, &keys) {
        zoom.zoom_by(1.0 / ZOOM_STEP_FACTOR, half_span);
        view.idle_frames = 0;
    }
    if bindings.just_pressed(Action::CameraZoomOut, &keys) {
        zoom.zoom_by(ZOOM_STEP_FACTOR, half_span);
        view.idle_frames = 0;
    }
}

#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct MinimapDrag {
    generation: Option<u64>,
}

impl MinimapDrag {
    pub fn active(&self) -> bool {
        self.generation.is_some()
    }
}

pub fn handle_minimap_drag_input(
    mut pointer: ResMut<MousePointer>,
    buttons: Res<ButtonInput<MouseButton>>,
    scene: Res<crate::snapshot::SceneState>,
    hover_gate: Res<MinimapHoverGate>,
    zoom: Res<MinimapZoom>,
    mut drag: ResMut<MinimapDrag>,
    mut view: ResMut<MinimapView>,
) {
    let generation = scene.snapshot.zone_generation;
    if buttons.just_pressed(MouseButton::Left) && pointer.left && hover_gate.hovered {
        drag.generation = Some(generation);
    }
    if !pointer.left || !hover_gate.available || drag.generation != Some(generation) {
        drag.generation = None;
        return;
    }

    let delta = pointer.delta;
    pointer.delta = Vec2::ZERO;
    pointer.left_dragged = false;
    // Claim position-based camera aim too: while the pan owns the cursor, a
    // near-edge position must not keep turning the chase camera.
    pointer.cursor_pos = None;

    let Some(radius) = zoom.radius_yalms else {
        return;
    };
    if delta == Vec2::ZERO {
        return;
    }
    let yalms_per_pixel = (2.0 * radius) / MINIMAP_UI_SIZE_PX;

    view.pan_offset_xz -= delta * yalms_per_pixel;
    view.idle_frames = 0;
}

pub fn recenter_minimap_view(
    drag: Res<MinimapDrag>,
    zoom: Res<MinimapZoom>,
    mut view: ResMut<MinimapView>,
) {
    if drag.active() || zoom.radius_yalms.is_none() {
        return;
    }

    view.idle_frames = view.idle_frames.saturating_add(1);
    if view.idle_frames < RECENTER_IDLE_FRAMES {
        return;
    }
    if view.pan_offset_xz == Vec2::ZERO {
        return;
    }

    let t = 1.0 / RECENTER_LERP_FRAMES as f32;
    view.pan_offset_xz *= 1.0 - t;
    if view.pan_offset_xz.length_squared() < 0.01 {
        view.pan_offset_xz = Vec2::ZERO;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::{ChaseCamera, ViewFov};
    use crate::snapshot::SceneState;
    use crate::view_camera::CameraMode;
    use bevy::input::mouse::MouseScrollUnit;
    use bevy::input::ButtonInput;

    use super::super::{MinimapState, MinimapView, MinimapZoom, ZOOM_DEFAULT_RADIUS};

    fn zoom_test_app(hovered: bool) -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_message::<MouseWheel>()
            .init_resource::<MinimapState>()
            .init_resource::<MinimapMode>()
            .init_resource::<MinimapView>()
            .init_resource::<MinimapZoom>()
            .init_resource::<Bindings>()
            .init_resource::<crate::input_mode::InputMode>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<SceneState>()
            .init_resource::<CameraMode>()
            .init_resource::<ChaseCamera>()
            .init_resource::<ViewFov>()
            .insert_resource(MinimapHoverGate {
                hovered,
                available: true,
            })
            .insert_resource(MousePointer {
                wheel: 5.0,
                ..Default::default()
            });
        app
    }

    #[test]
    fn a_held_press_cannot_acquire_the_widget_or_cross_a_zone_or_full_map() {
        let mut app = zoom_test_app(false);
        app.init_resource::<MinimapDrag>()
            .init_resource::<ButtonInput<MouseButton>>()
            .insert_resource(super::super::MinimapVisible(true))
            .add_systems(
                Update,
                (update_minimap_hover_gate, handle_minimap_drag_input).chain(),
            );
        let widget = app
            .world_mut()
            .spawn((MinimapRoot, RelativeCursorPosition::default()))
            .id();
        app.world_mut().resource_mut::<MousePointer>().left = true;
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        app.update();
        let active = |app: &App| app.world().resource::<MinimapDrag>().active();
        assert!(!active(&app));

        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .clear();
        app.world_mut()
            .get_mut::<RelativeCursorPosition>(widget)
            .unwrap()
            .cursor_over = true;
        app.update();
        assert!(!active(&app));

        let press = |app: &mut App| {
            let mut buttons = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
            buttons.release(MouseButton::Left);
            buttons.press(MouseButton::Left);
            app.update();
            app.world_mut()
                .resource_mut::<ButtonInput<MouseButton>>()
                .clear();
        };
        press(&mut app);
        assert!(active(&app));
        app.world_mut()
            .resource_mut::<crate::snapshot::SceneState>()
            .snapshot
            .zone_generation += 1;
        app.update();
        assert!(!active(&app));
        press(&mut app);
        assert!(active(&app));
        let mut stack = crate::input_mode::MenuStack::root();
        stack.push(crate::input_mode::MenuKind::Map);
        app.insert_resource(crate::input_mode::InputMode::Menu(stack));
        app.update();
        assert!(!active(&app));
    }

    fn write_scroll_up(app: &mut App) {
        app.world_mut().write_message(MouseWheel {
            phase: bevy::input::touch::TouchPhase::Moved,
            unit: MouseScrollUnit::Line,
            x: 0.0,
            y: 5.0,
            window: Entity::PLACEHOLDER,
        });
    }

    #[test]
    fn hovered_scroll_zooms_minimap_and_consumes_wheel() {
        let mut app = zoom_test_app(true);
        app.add_systems(Update, handle_minimap_zoom_input);
        write_scroll_up(&mut app);
        app.update();

        assert_eq!(
            app.world().resource::<MinimapZoom>().radius_yalms,
            Some(ZOOM_DEFAULT_RADIUS / ZOOM_STEP_FACTOR),
            "scroll-up over the minimap should zoom it in"
        );
        assert_eq!(
            app.world().resource::<MousePointer>().wheel,
            0.0,
            "consuming the wheel must zero MousePointer::wheel so the \
             camera doesn't also zoom"
        );
    }

    #[test]
    fn unhovered_scroll_leaves_wheel_for_camera() {
        let mut app = zoom_test_app(false);
        app.add_systems(Update, handle_minimap_zoom_input);
        write_scroll_up(&mut app);
        app.update();

        assert_eq!(
            app.world().resource::<MinimapZoom>().radius_yalms,
            Some(ZOOM_DEFAULT_RADIUS),
            "minimap zoom must not change when the cursor is elsewhere"
        );
        assert_eq!(
            app.world().resource::<MousePointer>().wheel,
            5.0,
            "an un-hovered wheel must reach the camera untouched"
        );
    }

    /// A wheel the minimap claims stays out of both camera channels: the chase rig's distance and
    /// the view zoom's projection focal.
    #[test]
    fn hovered_scroll_steals_the_wheel_from_the_cameras_zoom() {
        let mut app = zoom_test_app(true);
        app.insert_resource(CameraMode::Chase);
        let initial = app.world().resource::<ChaseCamera>().distance;
        app.add_systems(
            Update,
            (handle_minimap_zoom_input, crate::mouse::mouse_camera_system).chain(),
        );
        write_scroll_up(&mut app);
        app.update();

        assert_eq!(
            app.world().resource::<ChaseCamera>().distance,
            initial,
            "scrolling over the minimap must not move the chase camera"
        );
        let rest_focal = ViewFov::default().focal_length;
        assert_eq!(
            app.world().resource::<ViewFov>().focal_length,
            rest_focal,
            "the claimed wheel must leave the view zoom alone too"
        );
        assert_eq!(
            app.world().resource::<MinimapZoom>().radius_yalms,
            Some(ZOOM_DEFAULT_RADIUS / ZOOM_STEP_FACTOR),
            "the same scroll should have zoomed the minimap instead"
        );
    }
}
