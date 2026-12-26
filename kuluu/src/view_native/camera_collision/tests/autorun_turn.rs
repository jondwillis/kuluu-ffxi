//! The free camera against a reference auto-run turn.

use super::*;
use crate::view_native::input::RETAIL_MOVE_TICKS_PER_SEC;

/// The eye's height over the look point, which the stored run does not record. The replay holds it.
const EYE_RISE: f32 = 1.5;
/// The reference eye and look point on the first stored frame, Bevy x and z.
const FIRST_EYE: Vec2 = Vec2::new(-80.1849, 523.0000);
const FIRST_LOOK: Vec2 = Vec2::new(-73.4461, 523.0000);

/// One reference frame each: the player's Bevy x and z, then the camera heading from the eye to the
/// look point in degrees. A 1.0 s A hold in auto-run, from the last frames before the key to 1.6 s
/// after the first turning frame
/// (`docs/autorun-chase-camera-heading-implement-084c-w698-20261226.md`).
#[rustfmt::skip]
const FRAMES: [[f32; 3]; 52] = [
    [-72.6684, 523.0000, 0.00],
    [-72.4988, 523.0000, 0.00],
    [-72.3291, 523.0000, 0.00],
    [-72.1594, 523.0000, 0.00],
    [-71.9902, 522.9879, -0.01],
    [-71.8173, 522.9630, -0.05],
    [-71.6516, 522.9265, -0.12],
    [-71.4889, 522.8784, -0.24],
    [-71.3300, 522.8187, -0.41],
    [-71.1758, 522.7478, -0.65],
    [-71.0270, 522.6661, -0.96],
    [-70.8802, 522.5712, -1.34],
    [-70.7408, 522.4659, -1.80],
    [-70.6094, 522.3506, -2.33],
    [-70.4903, 522.2295, -2.93],
    [-70.3801, 522.1002, -3.60],
    [-70.2793, 521.9634, -4.34],
    [-70.1885, 521.8199, -5.15],
    [-70.1082, 521.6702, -6.01],
    [-70.0386, 521.5151, -6.94],
    [-69.9802, 521.3555, -7.92],
    [-69.9333, 521.1921, -8.96],
    [-69.8981, 521.0258, -10.05],
    [-69.8748, 520.8575, -11.19],
    [-69.8634, 520.6879, -12.38],
    [-69.8641, 520.5179, -13.61],
    [-69.8769, 520.3484, -14.88],
    [-69.9016, 520.1802, -16.19],
    [-69.9382, 520.0142, -17.53],
    [-69.9865, 519.8512, -18.91],
    [-70.0462, 519.6921, -20.31],
    [-70.1170, 519.5376, -21.74],
    [-70.1986, 519.3885, -23.20],
    [-70.2933, 519.2415, -24.68],
    [-70.3954, 519.1058, -26.19],
    [-70.4976, 518.9700, -27.71],
    [-70.5998, 518.8342, -29.25],
    [-70.7050, 518.6945, -30.82],
    [-70.8072, 518.5588, -32.40],
    [-70.9094, 518.4230, -33.99],
    [-71.0116, 518.2873, -35.60],
    [-71.1138, 518.1516, -37.21],
    [-71.2160, 518.0158, -38.83],
    [-71.3182, 517.8801, -40.46],
    [-71.4204, 517.7443, -42.08],
    [-71.5226, 517.6086, -43.70],
    [-71.6248, 517.4728, -45.32],
    [-71.7270, 517.3371, -46.93],
    [-71.8321, 517.1974, -48.54],
    [-71.9343, 517.0616, -50.14],
    [-72.0395, 516.9219, -51.73],
    [-72.1447, 516.7822, -53.30],
];

/// The camera heading is measured to the look point, which trails the running player. A heading to
/// the player reads up to 8 degrees further round in this turn.
#[test]
fn an_autorun_turn_keeps_the_reference_camera_heading() {
    let frame = REFERENCE_FRAME_TICKS / RETAIL_MOVE_TICKS_PER_SEC;
    let [x, z, _] = FRAMES[0];
    let mut focus = Vec3::new(FIRST_LOOK.x, 0.0, FIRST_LOOK.y);
    // In a steady run the first follow stage sits 0.3 of the way from the look point to the player.
    let mut lead = focus.lerp(Vec3::new(x, 0.0, z), 0.3);
    let mut eye = Vec3::new(FIRST_EYE.x, EYE_RISE, FIRST_EYE.y);
    let mut height = EyeHeight {
        gap: EYE_RISE,
        holdoff: 0.0,
    };
    let mut freeze = 0.0;
    for (index, &[x, z, recorded]) in FRAMES.iter().enumerate().skip(1) {
        (lead, focus) = follow_focus(lead, focus, Vec3::new(x, 0.0, z), frame);
        (eye, height) = follow_free_eye_band(
            eye,
            focus,
            frame,
            Vec3::X,
            Some(height),
            FreeBand {
                tilted: false,
                outer_pull: true,
            },
            EyeTicks::unswung(&mut freeze),
        );
        let heading = (focus.z - eye.z).atan2(focus.x - eye.x).to_degrees();
        let error = (heading - recorded + 180.0).rem_euclid(360.0) - 180.0;
        assert!(
            error.abs() < 3.0,
            "frame {index}: heading {heading} against {recorded}"
        );
    }
}
