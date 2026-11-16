use super::*;

const ON_OFF_AUTO_TARGET: &[ChoiceOption] = &[
    ChoiceOption {
        label: "ON",
        value: 1,
        help: HelpEntry(155),
    },
    ChoiceOption {
        label: "OFF",
        value: 0,
        help: HelpEntry(156),
    },
];

const SORT: &[ChoiceOption] = &[
    ChoiceOption {
        label: "ON",
        value: 1,
        help: HelpEntry(671),
    },
    ChoiceOption {
        label: "OFF",
        value: 0,
        help: HelpEntry(672),
    },
];

const SORT_TYPE: &[ChoiceOption] = &[
    ChoiceOption {
        label: "Type 1",
        value: 0,
        help: HelpEntry(988),
    },
    ChoiceOption {
        label: "Type 2",
        value: 1,
        help: HelpEntry(989),
    },
];

const fn volume(key: ConfigKey, label: &'static str, help: u16) -> ConfigField {
    ConfigField {
        key,
        label,
        placement: LabelPlacement::OwnLine,
        control: ConfigControl::Slider(SliderSpec {
            max: VOLUME_LEVELS,
            initial: VOLUME_LEVELS,
            help: HelpEntry(help),
            end_marks: true,
            label_tint: None,
            value_text: false,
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
            max: VOLUME_LEVELS,
            initial: VOLUME_LEVELS / 2,
            help: HelpEntry(help),
            end_marks: false,
            label_tint: Some(tint),
            value_text: false,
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
                control: ConfigControl::Choice {
                    options: ON_OFF_AUTO_TARGET,
                    initial: 1,
                },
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
                    control: ConfigControl::Choice {
                        options: SORT,
                        initial: 0,
                    },
                },
                ConfigField {
                    key: ConfigKey::INVENTORY_SORT_TYPE,
                    label: "Type",
                    placement: LabelPlacement::OwnLine,
                    control: ConfigControl::Choice {
                        options: SORT_TYPE,
                        initial: 0,
                    },
                },
            ],
        },
    ],
};
