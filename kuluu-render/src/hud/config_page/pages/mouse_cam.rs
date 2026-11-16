use super::*;

/// An axis row. Normal resets the axis, so both axes of a camera share its
/// help entry.
macro_rules! axis {
    ($key:expr, $label:expr, $normal:expr, $inverted:expr, $initial:expr) => {
        ConfigField {
            key: ConfigKey::new($key),
            label: $label,
            placement: LabelPlacement::AtControl,
            control: choice(
                &[opt("Normal", 0, $normal), opt("Inverted", 1, $inverted)],
                $initial,
            ),
        }
    };
}

pub static MOUSE_CAM: ConfigPage = ConfigPage {
    category: "Mouse/Cam.",
    title: "Mouse/Camera",
    sections: &[
        headed!(
            "mouse_control",
            "Mouse Control",
            choice(&[opt("Type 1", 0, 213), opt("Type 2", 1, 214)], 0),
        ),
        headed!(
            "screen_edge_panning",
            "Screen Edge Panning",
            on_off!(215, 216, false)
        ),
        headed!(
            "camera_view",
            "Camera View",
            choice(&[opt("Normal", 0, 217), opt("Chase Cam", 1, 218)], 0),
        ),
        ConfigSection {
            heading: "Third-Person Camera",
            fields: &[
                axis!("third_person_y_axis", "Y Axis", 219, 220, 1),
                axis!("third_person_x_axis", "X Axis", 219, 221, 1),
            ],
        },
        ConfigSection {
            heading: "First-Person Camera",
            fields: &[
                axis!("first_person_y_axis", "Y Axis", 222, 223, 0),
                axis!("first_person_x_axis", "X Axis", 222, 224, 0),
            ],
        },
    ],
};
