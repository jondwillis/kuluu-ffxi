use bevy::prelude::*;

/// Committed Config values for screen-edge camera panning.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScreenEdgePanning {
    pub enabled: bool,
    /// True only when the effective Keyboard Size is Compact 2, the reference suppressor.
    pub suppressed: bool,
}

pub(super) fn admits_mode(mode: &kuluu_render_ui::input_mode::InputMode) -> bool {
    use kuluu_render_ui::input_mode::{InputMode, MenuKind};
    match mode {
        InputMode::Chat(_) => true,
        InputMode::Menu(stack)
            if stack
                .current()
                .is_some_and(|level| level.kind == MenuKind::Root) =>
        {
            true
        }
        mode => mode.at_base(),
    }
}

impl ScreenEdgePanning {
    /// Camera directions at the logical client rectangle's one-unit margins.
    /// Corners publish both axes; inversion never changes the direction.
    pub(super) fn axis(self, cursor: Vec2, viewport: Vec2) -> Vec2 {
        if !self.enabled
            || self.suppressed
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
        Vec2::new(
            -direction(cursor.x, viewport.x),
            direction(cursor.y, viewport.y),
        )
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// The Commands list that a fight keeps open.
    pub(in crate::mouse) fn engaged_list() -> kuluu_render_ui::input_mode::MenuStack {
        use kuluu_render_ui::commands_context::CommandsContext;
        use kuluu_render_ui::input_mode::{EngagedActionMenuToken, MenuStack};
        let snapshot = kuluu_snapshot::SceneSnapshot {
            stage: kuluu_snapshot::Stage::InZone,
            self_char_id: Some(18),
            ..default()
        };
        let mut context = CommandsContext::observe(&snapshot, None, true, false).unwrap();
        context.engaged_menu = Some(EngagedActionMenuToken(1));
        MenuStack::commands(context)
    }

    #[test]
    fn client_rectangle_margins_publish_each_direction_and_clear_inside() {
        let setting = ScreenEdgePanning {
            enabled: true,
            suppressed: false,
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
    fn corners_publish_both_axes() {
        let setting = ScreenEdgePanning {
            enabled: true,
            suppressed: false,
        };
        let size = Vec2::new(1280.0, 720.0);
        for (cursor, expected) in [
            (Vec2::new(0.0, 0.0), Vec2::new(1.0, -1.0)),
            (Vec2::new(1279.0, 0.0), Vec2::new(-1.0, -1.0)),
            (Vec2::new(0.0, 719.0), Vec2::new(1.0, 1.0)),
            (Vec2::new(1279.0, 719.0), Vec2::new(-1.0, 1.0)),
        ] {
            assert_eq!(setting.axis(cursor, size), expected);
        }
    }

    #[test]
    fn disabled_compact_2_suppressed_and_nonfinite_inputs_have_no_edge_motion() {
        for setting in [
            ScreenEdgePanning::default(),
            ScreenEdgePanning {
                enabled: true,
                suppressed: true,
            },
        ] {
            for cursor in [
                Vec2::ZERO,
                Vec2::new(1279.0, 360.0),
                Vec2::new(640.0, 0.0),
                Vec2::new(640.0, 719.0),
                Vec2::new(1279.0, 0.0),
            ] {
                assert_eq!(setting.axis(cursor, Vec2::new(1280.0, 720.0)), Vec2::ZERO);
            }
        }
        let setting = ScreenEdgePanning {
            enabled: true,
            suppressed: false,
        };
        for (cursor, size) in [
            (Vec2::splat(f32::NAN), Vec2::new(1280.0, 720.0)),
            (Vec2::ZERO, Vec2::splat(f32::INFINITY)),
            (Vec2::ZERO, Vec2::ONE),
            (Vec2::new(640.0, 360.0), Vec2::new(1280.0, 720.0)),
        ] {
            assert_eq!(setting.axis(cursor, size), Vec2::ZERO);
        }
    }
    fn camera_app() -> (App, Entity) {
        use crate::camera::{AxisSense, CameraAxes};
        use bevy::input::mouse::{MouseButtonInput, MouseMotion, MouseWheel};
        use bevy::window::{CursorOptions, PrimaryWindow};
        use kuluu_render_core::snapshot::SceneState;
        use kuluu_render_ui::input_mode::InputMode;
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
                suppressed: false,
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
    fn corners_drive_yaw_and_eye_height_together() {
        use super::super::{camera_height_pitch_rate_rad_per_sec, CAMERA_ORBIT_RATE_RAD_PER_SEC};
        use crate::camera::ChaseCamera;
        let (mut app, _) = camera_app();
        let dt = 1.0 / 30.0;
        let expected_pitch = |app: &App, axis: f32| {
            let camera = app.world().resource::<ChaseCamera>();
            camera_height_pitch_rate_rad_per_sec(axis, camera.pitch, Some(camera.orbit_radius()))
                * dt
        };
        let top_left_expected = expected_pitch(&app, -1.0);
        let top_left = point(&mut app, Vec2::new(0.0, 0.0));
        assert!((top_left.x - CAMERA_ORBIT_RATE_RAD_PER_SEC * dt).abs() < 0.0001);
        assert!((top_left.y - top_left_expected).abs() < 0.0001);
        assert!(top_left.y < 0.0);
        let top_right_expected = expected_pitch(&app, -1.0);
        let top_right = point(&mut app, Vec2::new(1279.0, 0.0));
        assert!((top_right.x + CAMERA_ORBIT_RATE_RAD_PER_SEC * dt).abs() < 0.0001);
        assert!((top_right.y - top_right_expected).abs() < 0.0001);
        let bottom_right_expected = expected_pitch(&app, 1.0);
        let bottom_right = point(&mut app, Vec2::new(1279.0, 719.0));
        assert!((bottom_right.x + CAMERA_ORBIT_RATE_RAD_PER_SEC * dt).abs() < 0.0001);
        assert!((bottom_right.y - bottom_right_expected).abs() < 0.0001);
        assert!(bottom_right.y > 0.0);
        let bottom_left_expected = expected_pitch(&app, 1.0);
        let bottom_left = point(&mut app, Vec2::new(0.0, 719.0));
        assert!((bottom_left.x - CAMERA_ORBIT_RATE_RAD_PER_SEC * dt).abs() < 0.0001);
        assert!((bottom_left.y - bottom_left_expected).abs() < 0.0001);
        assert!(bottom_left.y > 0.0);
    }

    #[test]
    fn inverted_third_person_axes_keep_edge_direction() {
        use crate::camera::{AxisSense, CameraAxes};
        for (x, y) in [
            (AxisSense::Inverted, AxisSense::Normal),
            (AxisSense::Normal, AxisSense::Inverted),
            (AxisSense::Inverted, AxisSense::Inverted),
        ] {
            let (mut normal_app, _) = camera_app();
            let (mut inverted_app, _) = camera_app();
            *inverted_app.world_mut().resource_mut::<CameraAxes>() = CameraAxes {
                third_person_x: x,
                third_person_y: y,
                ..default()
            };
            for cursor in [
                Vec2::new(1279.0, 360.0),
                Vec2::new(0.0, 360.0),
                Vec2::new(640.0, 0.0),
                Vec2::new(640.0, 719.0),
                Vec2::new(1279.0, 0.0),
            ] {
                let normal = point(&mut normal_app, cursor);
                let inverted = point(&mut inverted_app, cursor);
                assert_eq!(inverted, normal, "{cursor:?} under {x:?}/{y:?}");
            }
        }
    }

    #[test]
    fn first_person_edges_turn_only_at_the_left_and_right_margins() {
        use super::super::CAMERA_ORBIT_RATE_RAD_PER_SEC;
        use crate::camera::{CameraMode, ChaseCamera};
        let (mut app, _) = camera_app();
        *app.world_mut().resource_mut::<CameraMode>() = CameraMode::FirstPerson;
        let dt = 1.0 / 30.0;
        let right = point(&mut app, Vec2::new(1279.0, 360.0));
        assert!((right.x + CAMERA_ORBIT_RATE_RAD_PER_SEC * dt).abs() < 0.0001);
        assert_eq!(right.y, 0.0);
        let left = point(&mut app, Vec2::new(0.0, 360.0));
        assert!((left.x - CAMERA_ORBIT_RATE_RAD_PER_SEC * dt).abs() < 0.0001);
        assert_eq!(left.y, 0.0);
        let pitch = app.world().resource::<ChaseCamera>().pitch;
        assert_eq!(point(&mut app, Vec2::new(640.0, 0.0)), Vec2::ZERO);
        assert_eq!(point(&mut app, Vec2::new(640.0, 719.0)), Vec2::ZERO);
        assert_eq!(app.world().resource::<ChaseCamera>().pitch, pitch);
    }

    #[test]
    fn unqualified_modal_identity_mode_and_provider_loss_leave_no_accumulated_motion() {
        use crate::camera::CameraMode;
        use kuluu_render_core::snapshot::SceneState;
        use kuluu_render_ui::input_mode::{InputMode, MenuKind, MenuStack};
        let cursor = Vec2::new(1279.0, 360.0);
        let (mut app, _) = camera_app();
        assert!(point(&mut app, cursor).x < 0.0);
        *app.world_mut().resource_mut::<InputMode>() =
            InputMode::Menu(MenuStack::direct(MenuKind::Config));
        assert_eq!(point(&mut app, cursor), Vec2::ZERO);
        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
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
        let first_person = point(&mut app, cursor);
        assert!(first_person.x < 0.0);
        assert_eq!(first_person.y, 0.0);
        *app.world_mut().resource_mut::<CameraMode>() = CameraMode::Chase;
        app.world_mut().remove_resource::<ScreenEdgePanning>();
        assert_eq!(point(&mut app, cursor), Vec2::ZERO);
    }
    #[test]
    fn a_pointer_at_the_edge_keeps_panning_after_focus_loss() {
        use crate::camera::ChaseCamera;
        let (mut app, window) = camera_app();
        for cursor in [Vec2::new(1279.0, 360.0), Vec2::new(640.0, 0.0)] {
            app.world_mut().get_mut::<Window>(window).unwrap().focused = true;
            point(&mut app, cursor);
            app.world_mut().get_mut::<Window>(window).unwrap().focused = false;
            for _ in 0..3 {
                let camera = app.world().resource::<ChaseCamera>();
                let before = Vec2::new(camera.yaw, camera.pitch);
                app.update();
                let camera = app.world().resource::<ChaseCamera>();
                assert_ne!(Vec2::new(camera.yaw, camera.pitch), before, "{cursor:?}");
            }
        }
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
        app.world_mut()
            .resource_mut::<ScreenEdgePanning>()
            .suppressed = true;
        assert_eq!(point(&mut app, Vec2::new(1279.0, 360.0)), Vec2::ZERO);
        app.world_mut()
            .resource_mut::<ScreenEdgePanning>()
            .suppressed = false;
        assert_eq!(point(&mut app, Vec2::new(640.0, 360.0)), Vec2::ZERO);
        app.world_mut().remove_resource::<ScreenEdgePanning>();
        assert_eq!(point(&mut app, Vec2::new(1279.0, 360.0)), Vec2::ZERO);
        assert_eq!(app.world().resource::<ChaseCamera>().pitch, pitch);
        assert_eq!(app.world().resource::<CameraWrites>().0, 0);
    }

    #[test]
    fn the_engaged_list_alone_pans() {
        use kuluu_render_ui::input_mode::{InputMode, MenuKind};
        let (mut app, _) = camera_app();
        let cursor = Vec2::new(1279.0, 360.0);
        let mut stack = engaged_list();
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(stack.clone());
        assert!(point(&mut app, cursor).x < 0.0);
        stack.push(MenuKind::UsableItems);
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(stack);
        assert_eq!(point(&mut app, cursor), Vec2::ZERO);
    }

    #[test]
    fn recorded_root_and_chat_modes_pan_without_taking_their_keyboard_or_draft() {
        use kuluu_render_ui::input_mode::{ChatBuffer, InputMode, MenuStack};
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
