use super::*;

/// The reference body eases onto a new run direction by one filter share per 34 ms frame,
/// while the movement owner's heading byte is already the run direction
/// (docs/mouse-cam-timing-paired-observations-implement-084c-w354-20261225.json).
#[test]
fn a_reversed_run_eases_the_drawn_body_while_the_owner_heading_snaps() {
    use std::f32::consts::{PI, TAU};
    // Body yaw and run direction: straight back, then a turn across the +-pi seam. The straight
    // back step is exact, so that the half turn keeps its sign.
    for (start, direction) in [(0.0, Vec2::NEG_X), (PI - 0.5, Vec2::from_angle(-PI + 0.5))] {
        let run = direction.y.atan2(direction.x);
        let (mut app, player) = app();
        app.world_mut()
            .get_mut::<Transform>(player)
            .unwrap()
            .rotation = Quat::from_rotation_y(-start);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_pos
            .heading = crate::combat_stance::facing_byte_for_yaw(run);
        let step = direction * 0.17;
        app.world_mut()
            .insert_resource(crate::combat_stance::SelfMoveIntent {
                moving: true,
                travel: step,
                ..default()
            });
        let turn = (run - start).rem_euclid(TAU);
        for n in 1..=8 {
            {
                let mut body = app.world_mut().get_mut::<Transform>(player).unwrap();
                body.translation += Vec3::new(step.x, 0.0, step.y);
            }
            app.update();
            let forward = app.world().get::<Transform>(player).unwrap().rotation * Vec3::X;
            let left = (run - forward.z.atan2(forward.x) + PI).rem_euclid(TAU) - PI;
            let frames = n as f32 / 30.0 / crate::motion_facing::REFERENCE_FRAME_SECONDS;
            let want = turn * 0.765625_f32.powf(frames);
            assert!(
                (left - want).abs() < 1e-3,
                "from {start} to {run}, frame {n}: {left} rad left, want {want}"
            );
        }
    }
}
