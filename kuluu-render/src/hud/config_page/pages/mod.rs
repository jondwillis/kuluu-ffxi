//! Page data, one file per page. Help indices are entries of the menu help
//! table; each page's source is in docs/config-page-observations.md.
//!
//! Choice values are option positions, except ON/OFF rows, where ON is 1.

use super::*;

/// One press steps a volume slider by about 1.9 px of a 192 px bar, so the
/// range has about 100 levels. The other sliders draw the same bar.
pub(super) const LEVELS: u16 = 100;

pub(super) const fn opt(label: &'static str, value: u16, help: u16) -> ChoiceOption {
    ChoiceOption {
        label,
        value,
        help: HelpEntry(help),
        greyed: false,
    }
}

pub(super) const fn choice(options: &'static [ChoiceOption], initial: u16) -> ConfigControl {
    ConfigControl::Choice {
        options,
        initial,
        size: PillSize::Wide,
    }
}

/// A slider with Min and Max marks.
pub(super) const fn slider(help: u16, initial: u16) -> ConfigControl {
    ConfigControl::Slider(slider_spec(help, initial))
}

/// The [`slider`] spec, for a slider whose range is not [`LEVELS`].
pub(super) const fn slider_spec(help: u16, initial: u16) -> SliderSpec {
    SliderSpec {
        min: 0,
        max: LEVELS,
        initial,
        help: HelpEntry(help),
        end_marks: true,
        label_tint: None,
        value_text: false,
        level_labels: None,
    }
}

/// A field whose label stands on its own line under the section heading.
pub(super) const fn own_line(
    key: &'static str,
    label: &'static str,
    control: ConfigControl,
) -> ConfigField {
    ConfigField {
        key: ConfigKey::new(key),
        label,
        placement: LabelPlacement::OwnLine,
        control,
    }
}

/// A section of one field whose heading is the field's label.
macro_rules! headed {
    ($key:expr, $label:expr, $control:expr $(,)?) => {
        ConfigSection {
            heading: $label,
            fields: &[ConfigField {
                key: ConfigKey::new($key),
                label: $label,
                placement: LabelPlacement::Heading,
                control: $control,
            }],
        }
    };
}

/// ON then OFF, with ON stored as 1. A macro so the options are a static
/// slice.
macro_rules! on_off {
    ($on_help:expr, $off_help:expr, $on:expr) => {
        choice(
            &[opt("ON", 1, $on_help), opt("OFF", 0, $off_help)],
            $on as u16,
        )
    };
}

mod gameplay;
mod global;
mod misc;
mod misc2;
mod misc3;
mod misc4;
mod mouse_cam;

pub use gameplay::GAMEPLAY;
pub use global::GLOBAL;
pub use misc::MISC;
pub use misc2::MISC_2;
pub use misc3::MISC_3;
pub use misc4::MISC_4;
pub use mouse_cam::MOUSE_CAM;
