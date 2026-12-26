//! Pure conversions between FFXI world coordinates and Bevy's, shared by every render layer.

use bevy::prelude::*;
use kuluu_snapshot::Vec3 as WireVec3;

#[inline]
pub fn ffxi_to_bevy(p: WireVec3) -> Vec3 {
    Vec3::new(p.x, -p.z, -p.y)
}

#[inline]
pub fn mzb_to_bevy(p: WireVec3) -> Vec3 {
    Vec3::new(p.x, -p.y, -p.z)
}

pub fn heading_to_quat(heading: u8) -> Quat {
    let angle = (heading as f32) * std::f32::consts::TAU / 256.0;
    Quat::from_rotation_y(-angle)
}

pub fn ffxi_to_bevy_basis() -> Quat {
    Quat::from_rotation_x(std::f32::consts::PI)
}

#[inline]
pub fn yaw_for_heading(heading: u8) -> f32 {
    let tau = std::f32::consts::TAU;
    -(heading as f32) * tau / 256.0 - std::f32::consts::FRAC_PI_2
}

/// The radians the reference holds for a heading byte that the server set, in [-pi, pi).
///
/// Its two constants are short of a full turn's, and by different amounts, so bytes 128 to 255
/// lie 0.000185 radians past the exact angle. That turns the camera behind a placed player off a
/// straight line, and decides on which side of exactly 90 degrees an actor stands (reference
/// readback: `docs/tab-target-collinear-tie-paired-implement-084c-w701-20261226.json`).
#[inline]
#[allow(clippy::approx_constant)]
pub fn server_heading_radians(heading: u8) -> f32 {
    const SCALE_TURN: f32 = 6.283_185;
    const WRAP_TURN: f32 = 6.283;
    let radians = f32::from(heading) * SCALE_TURN / 256.0;
    if heading >= 128 {
        radians - WRAP_TURN
    } else {
        radians
    }
}

/// [`yaw_for_heading`] for a heading that the server set, on the same turn as that function.
#[inline]
pub fn yaw_for_server_heading(heading: u8) -> f32 {
    let wrapped = if heading >= 128 {
        std::f32::consts::TAU
    } else {
        0.0
    };
    -server_heading_radians(heading) - std::f32::consts::FRAC_PI_2 - wrapped
}

#[inline]
pub fn heading_for_yaw(yaw: f32) -> u8 {
    let tau = std::f32::consts::TAU;
    let normalized = (-yaw - std::f32::consts::FRAC_PI_2).rem_euclid(tau);
    (normalized * 256.0 / tau).round() as u32 as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The reference's player heading read back after it was placed at each byte.
    #[test]
    #[allow(clippy::approx_constant)]
    fn a_server_heading_reads_as_the_reference_read_it() {
        for (byte, radians) in [
            (0, 0.0),
            (1, 0.024_543_7),
            (64, 1.570_8),
            (128, -3.141_41),
            (192, -1.570_61),
            (255, -0.024_358_7),
        ] {
            let got = server_heading_radians(byte);
            assert!((got - radians).abs() < 5e-6, "byte {byte}: {got}");
        }
    }

    #[test]
    fn a_server_yaw_stays_beside_the_exact_yaw() {
        for byte in 0..=u8::MAX {
            let turn = yaw_for_server_heading(byte) - yaw_for_heading(byte);
            assert!(turn.abs() < 2e-4, "byte {byte}: {turn}");
            assert_eq!(heading_for_yaw(yaw_for_server_heading(byte)), byte);
        }
    }
}
