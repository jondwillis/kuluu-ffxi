use super::*;

const fn volume(key: ConfigKey, label: &'static str, help: u16) -> ConfigField {
    ConfigField {
        key,
        label,
        placement: LabelPlacement::OwnLine,
        control: ConfigControl::Slider(SliderSpec {
            min: 0,
            max: LEVELS,
            initial: LEVELS,
            help: HelpEntry(help),
            end_marks: true,
            label_tint: None,
            value_text: false,
            level_labels: None,
        }),
    }
}

/// Gamma sliders open at half fill; 50 presses empty the red one.
const fn gamma(key: ConfigKey, label: &'static str, tint: LabelTint, help: u16) -> ConfigField {
    ConfigField {
        key,
        label,
        placement: LabelPlacement::AtControl,
        control: ConfigControl::Slider(SliderSpec {
            min: 0,
            max: LEVELS,
            initial: LEVELS / 2,
            help: HelpEntry(help),
            end_marks: false,
            label_tint: Some(tint),
            value_text: false,
            level_labels: None,
        }),
    }
}

/// The reference Gameplay page: rows, labels and option sets from
/// docs/feature-census-october-config-controls.json.
pub static GAMEPLAY: ConfigPage = ConfigPage {
    category: "Gameplay",
    title: "Game Settings",
    sections: &[
        ConfigSection {
            heading: "Controls",
            fields: &[ConfigField {
                key: ConfigKey::AUTO_TARGET,
                label: "Auto-target during battle",
                placement: LabelPlacement::AfterHeading,
                control: on_off!(155, 156, true),
            }],
        },
        ConfigSection {
            heading: "Sound",
            fields: &[
                ConfigField {
                    placement: LabelPlacement::BesideHeading,
                    ..volume(ConfigKey::EFFECTS_VOLUME, "Sound Effects Volume", 159)
                },
                volume(ConfigKey::MUSIC_VOLUME, "Music Volume", 160),
            ],
        },
        ConfigSection {
            heading: "Gamma Adjustment",
            fields: &[
                gamma(ConfigKey::GAMMA_RED, "R", LabelTint::Red, 162),
                gamma(ConfigKey::GAMMA_GREEN, "G", LabelTint::Green, 163),
                gamma(ConfigKey::GAMMA_BLUE, "B", LabelTint::Blue, 164),
            ],
        },
        ConfigSection {
            heading: "Inventory",
            fields: &[
                ConfigField {
                    key: ConfigKey::INVENTORY_SORT,
                    label: "Sort",
                    placement: LabelPlacement::OwnLine,
                    control: on_off!(671, 672, false),
                },
                ConfigField {
                    key: ConfigKey::INVENTORY_SORT_TYPE,
                    label: "Type",
                    placement: LabelPlacement::OwnLine,
                    control: choice(&[opt("Type 1", 0, 988), opt("Type 2", 1, 989)], 0),
                },
            ],
        },
    ],
};
