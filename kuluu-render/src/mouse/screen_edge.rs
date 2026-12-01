use bevy::prelude::*;

/// Committed Config values for the qualified screen-edge camera mode.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScreenEdgePanning {
    pub enabled: bool,
    pub qualified_mode: bool,
}

pub(super) fn admits_mode(mode: &crate::input_mode::InputMode) -> bool {
    use crate::input_mode::{InputMode, MenuKind};
    match mode {
        InputMode::World | InputMode::Chat(_) => true,
        InputMode::Menu(stack) => stack
            .current()
            .is_some_and(|level| level.kind == MenuKind::Root),
        _ => false,
    }
}

impl ScreenEdgePanning {
    /// Normal camera directions at the logical client rectangle's one-unit margins.
    pub(super) fn axis(self, cursor: Vec2, viewport: Vec2) -> Vec2 {
        if !self.enabled
            || !self.qualified_mode
            || !cursor.is_finite()
            || !viewport.is_finite()
            || viewport.min_element() <= 2.0
        {
            return Vec2::ZERO;
        }
        let direction = |position: f32, extent: f32| {
            if position <= 1.0 {
                -1.0
            } else if position >= extent - 1.0 {
                1.0
            } else {
                0.0
            }
        };
        let axis = Vec2::new(
            -direction(cursor.x, viewport.x),
            direction(cursor.y, viewport.y),
        );
        // Diagonal corners have no qualified camera observation yet.
        if axis.x != 0.0 && axis.y != 0.0 {
            Vec2::ZERO
        } else {
            axis
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_rectangle_margins_publish_each_direction_and_clear_inside() {
        let setting = ScreenEdgePanning {
            enabled: true,
            qualified_mode: true,
        };
        let size = Vec2::new(1280.0, 720.0);
        for (cursor, expected) in [
            (Vec2::new(1.0, 360.0), Vec2::X),
            (Vec2::new(1279.0, 360.0), Vec2::NEG_X),
            (Vec2::new(640.0, 1.0), Vec2::NEG_Y),
            (Vec2::new(640.0, 719.0), Vec2::Y),
            (Vec2::new(1.01, 360.0), Vec2::ZERO),
            (Vec2::new(1278.99, 360.0), Vec2::ZERO),
            (Vec2::new(640.0, 1.01), Vec2::ZERO),
            (Vec2::new(640.0, 718.99), Vec2::ZERO),
        ] {
            assert_eq!(setting.axis(cursor, size), expected);
        }
        assert_eq!(
            setting.axis(Vec2::new(1599.0, 400.0), Vec2::new(1600.0, 900.0)),
            Vec2::NEG_X
        );
    }

    #[test]
    fn disabled_unknown_and_nonfinite_inputs_have_no_edge_motion() {
        for setting in [
            ScreenEdgePanning::default(),
            ScreenEdgePanning {
                enabled: true,
                qualified_mode: false,
            },
        ] {
            assert_eq!(
                setting.axis(Vec2::ZERO, Vec2::new(1280.0, 720.0)),
                Vec2::ZERO
            );
        }
        let setting = ScreenEdgePanning {
            enabled: true,
            qualified_mode: true,
        };
        for (cursor, size) in [
            (Vec2::splat(f32::NAN), Vec2::new(1280.0, 720.0)),
            (Vec2::ZERO, Vec2::splat(f32::INFINITY)),
            (Vec2::ZERO, Vec2::ONE),
            (Vec2::ZERO, Vec2::new(1280.0, 720.0)),
        ] {
            assert_eq!(setting.axis(cursor, size), Vec2::ZERO);
        }
    }
    fn camera_app() -> (App, Entity) {
        use crate::camera::{AxisSense, CameraAxes};
        use crate::input_mode::InputMode;
        use crate::snapshot::SceneState;
        use bevy::input::mouse::{MouseButtonInput, MouseMotion, MouseWheel};
        use bevy::window::{CursorOptions, PrimaryWindow};
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_message::<MouseMotion>()
            .add_message::<MouseButtonInput>()
            .add_message::<MouseWheel>()
            .add_message::<CursorMoved>()
            .init_resource::<InputMode>()
            .init_resource::<SceneState>()
            .insert_resource(CameraAxes {
                third_person_x: AxisSense::Normal,
                third_person_y: AxisSense::Normal,
                ..default()
            })
            .insert_resource(ScreenEdgePanning {
                enabled: true,
                qualified_mode: true,
            })
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_secs_f64(1.0 / 30.0),
            ))
            .add_plugins(super::super::MousePlugin);
        {
            let mut state = app.world_mut().resource_mut::<SceneState>();
            state.snapshot.stage = kuluu_snapshot::Stage::InZone;
            state.snapshot.self_char_id = Some(18);
        }
        let window = app
            .world_mut()
            .spawn((
                Window {
                    focused: true,
                    resolution: bevy::window::WindowResolution::new(1280, 720),
                    ..default()
                },
                PrimaryWindow,
                CursorOptions::default(),
            ))
            .id();
        app.update();
        app.update();
        (app, window)
    }

    fn point(app: &mut App, cursor: Vec2) -> Vec2 {
        use crate::camera::ChaseCamera;
        app.world_mut()
            .resource_mut::<super::super::MousePointer>()
            .cursor_pos = Some(cursor);
        let before = {
            let camera = app.world().resource::<ChaseCamera>();
            Vec2::new(camera.yaw, camera.pitch)
        };
        app.update();
        let camera = app.world().resource::<ChaseCamera>();
        Vec2::new(camera.yaw, camera.pitch) - before
    }

    #[test]
    fn existing_camera_owner_integrates_all_four_edges_and_stops_interior() {
        use super::super::{camera_height_pitch_rate_rad_per_sec, CAMERA_ORBIT_RATE_RAD_PER_SEC};
        use crate::camera::ChaseCamera;
        let (mut app, _) = camera_app();
        let dt = 1.0 / 30.0;
        let right = point(&mut app, Vec2::new(1279.0, 360.0));
        assert!((right.x + CAMERA_ORBIT_RATE_RAD_PER_SEC * dt).abs() < 0.0001);
        assert_eq!(right.y, 0.0);
        let left = point(&mut app, Vec2::new(0.0, 360.0));
        assert!((left.x + right.x).abs() < 0.0001);
        assert_eq!(point(&mut app, Vec2::new(640.0, 360.0)), Vec2::ZERO);
        let camera = app.world().resource::<ChaseCamera>();
        let expected =
            camera_height_pitch_rate_rad_per_sec(-1.0, camera.pitch, Some(camera.orbit_radius()))
                * dt;
        let top = point(&mut app, Vec2::new(640.0, 0.0));
        assert!((top.y - expected).abs() < 0.0001);
        assert!(top.y < 0.0);
        let bottom = point(&mut app, Vec2::new(640.0, 719.0));
        assert!(bottom.y > 0.0);
    }

    #[test]
    fn unqualified_modal_focus_identity_mode_and_provider_loss_leave_no_accumulated_motion() {
        use crate::camera::{CameraMode, ChaseCamera};
        use crate::input_mode::{InputMode, MenuKind, MenuStack};
        use crate::snapshot::SceneState;
        let cursor = Vec2::new(1279.0, 360.0);
        let (mut app, window) = camera_app();
        assert!(point(&mut app, cursor).x < 0.0);
        *app.world_mut().resource_mut::<InputMode>() =
            InputMode::Menu(MenuStack::direct(MenuKind::Config));
        assert_eq!(point(&mut app, cursor), Vec2::ZERO);
        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
        app.world_mut().get_mut::<Window>(window).unwrap().focused = false;
        assert_eq!(point(&mut app, cursor), Vec2::ZERO);
        assert!(app
            .world()
            .resource::<super::super::MousePointer>()
            .cursor_pos
            .is_none());
        app.world_mut().get_mut::<Window>(window).unwrap().focused = true;
        let stopped = app.world().resource::<ChaseCamera>().yaw;
        app.update();
        assert_eq!(app.world().resource::<ChaseCamera>().yaw, stopped);
        app.world_mut().resource_mut::<SceneState>().snapshot.stage = kuluu_snapshot::Stage::Zoning;
        assert_eq!(point(&mut app, cursor), Vec2::ZERO);
        app.world_mut().resource_mut::<SceneState>().snapshot.stage = kuluu_snapshot::Stage::InZone;
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_char_id = None;
        assert_eq!(point(&mut app, cursor), Vec2::ZERO);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_char_id = Some(18);
        *app.world_mut().resource_mut::<CameraMode>() = CameraMode::FirstPerson;
        assert_eq!(point(&mut app, cursor), Vec2::ZERO);
        *app.world_mut().resource_mut::<CameraMode>() = CameraMode::Chase;
        app.world_mut().remove_resource::<ScreenEdgePanning>();
        assert_eq!(point(&mut app, cursor), Vec2::ZERO);
    }
    #[test]
    fn inactive_edge_input_neither_clamps_another_pose_nor_marks_camera_changed() {
        use crate::camera::ChaseCamera;
        #[derive(Resource, Default)]
        struct CameraWrites(usize);
        let (mut app, _) = camera_app();
        app.init_resource::<CameraWrites>().add_systems(
            Update,
            (|camera: Res<ChaseCamera>, mut writes: ResMut<CameraWrites>| {
                if camera.is_changed() {
                    writes.0 += 1;
                }
            })
            .after(super::super::mouse_camera_system),
        );
        app.world_mut().resource_mut::<ScreenEdgePanning>().enabled = false;
        let pitch = ChaseCamera::PITCH_MAX + 0.2;
        app.world_mut().resource_mut::<ChaseCamera>().pitch = pitch;
        point(&mut app, Vec2::new(1279.0, 360.0));
        assert_eq!(app.world().resource::<ChaseCamera>().pitch, pitch);
        app.world_mut().resource_mut::<CameraWrites>().0 = 0;
        for _ in 0..3 {
            assert_eq!(point(&mut app, Vec2::new(1279.0, 360.0)), Vec2::ZERO);
        }
        app.world_mut().resource_mut::<ScreenEdgePanning>().enabled = true;
        assert_eq!(point(&mut app, Vec2::new(640.0, 360.0)), Vec2::ZERO);
        app.world_mut().remove_resource::<ScreenEdgePanning>();
        assert_eq!(point(&mut app, Vec2::new(1279.0, 360.0)), Vec2::ZERO);
        assert_eq!(app.world().resource::<ChaseCamera>().pitch, pitch);
        assert_eq!(app.world().resource::<CameraWrites>().0, 0);
    }
    #[test]
    fn recorded_root_and_chat_modes_pan_without_taking_their_keyboard_or_draft() {
        use crate::input_mode::{ChatBuffer, InputMode, MenuStack};
        let (mut app, _) = camera_app();
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(MenuStack::root());
        assert!(point(&mut app, Vec2::new(1279.0, 360.0)).x < 0.0);
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::Menu(_)
        ));
        *app.world_mut().resource_mut::<InputMode>() =
            InputMode::Chat(ChatBuffer::with_prefix("unsent draft"));
        assert!(point(&mut app, Vec2::new(1279.0, 360.0)).x < 0.0);
        let InputMode::Chat(buffer) = app.world().resource::<InputMode>() else {
            panic!("editor retained")
        };
        assert_eq!(buffer.text, "unsent draft");
    }
}
