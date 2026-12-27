//! Which way local Z runs under the draw bases that lay an element out in view space
//! (docs/particle-camera-ring-velocity-rotation-billboard-contracts-20261220.md, "Orientation by
//! setup word").

use super::*;
use std::f32::consts::FRAC_PI_2;

/// The logs print three decimals, and the pitch comes from a three-decimal view row.
const LOG_TOLERANCE: f32 = 0.002;

struct RecordedDraw {
    name: &'static str,
    pitch_degrees: f32,
    rotation: Vec3,
    scale: Vec3,
    /// The X, Y and Z rows of the recorded draw matrix, in view space (x right, y up, z back).
    rows: [Vec3; 3],
}

// Three reference draws with word 0x4000. A turn about y or x carries local Z off the view axis,
// so each matrix fits one sign of Z only.
#[test]
fn vertical_basis_gives_the_recorded_draw_matrices() {
    for draw in [
        RecordedDraw {
            name: "Western Altepa in10, camera pitched up",
            pitch_degrees: -17.94,
            rotation: Vec3::ZERO,
            scale: Vec3::new(0.924, 1.2, 0.4),
            rows: [
                Vec3::new(0.924, 0.0, 0.0),
                Vec3::new(0.0, -1.142, 0.369),
                Vec3::new(0.0, 0.0, 0.4),
            ],
        },
        RecordedDraw {
            name: "home point crystal nak0, authored turn 30 degrees about y",
            pitch_degrees: 26.57,
            rotation: Vec3::new(0.0, 0.52358, 0.0),
            scale: Vec3::ONE,
            rows: [
                Vec3::new(0.866, 0.0, -0.5),
                Vec3::new(0.0, -0.894, -0.447),
                Vec3::new(0.5, 0.0, 0.866),
            ],
        },
        RecordedDraw {
            name: "cloud band wsm7, authored quarter turn about x, scale over 20",
            pitch_degrees: 20.56,
            rotation: Vec3::new(FRAC_PI_2, 0.0, 0.0),
            scale: Vec3::new(4.0, 1.0, 3.0),
            rows: [
                Vec3::new(4.0, 0.0, 0.0),
                Vec3::new(0.0, 0.0, 1.0),
                Vec3::new(0.0, 2.809, 1.0535),
            ],
        },
    ] {
        let g = basis_element(DrawBasis::Vertical, draw.rotation);
        for heading in [0.0, 0.7] {
            let cam = pitched_camera(heading, draw.pitch_degrees);
            for (axis, row) in view_axes(&g, cam, draw.scale).into_iter().zip(draw.rows) {
                assert!(
                    axis.distance(row) < LOG_TOLERANCE,
                    "{}, heading {heading}: {axis} against {row}",
                    draw.name
                );
            }
        }
    }
}

// Words 0x0008 and 0x20000 add no matrix of their own, so local Z is the view Z axis, which points
// back at the viewer.
#[test]
fn screen_axes_bases_point_local_z_back_at_the_viewer() {
    let cam = pitched_camera(0.7, 30.0);
    for basis in [DrawBasis::Identity, DrawBasis::Unframed] {
        let g = basis_element(basis, Vec3::ZERO);
        let [x, y, z] = view_axes(&g, cam, Vec3::ONE);
        for (axis, want) in [(x, Vec3::X), (y, Vec3::Y), (z, Vec3::Z)] {
            assert!(axis.distance(want) < 1e-5, "{basis:?}: {axis}");
        }
    }
}
