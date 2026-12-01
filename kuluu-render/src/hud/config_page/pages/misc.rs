use super::*;

pub static MISC: ConfigPage = ConfigPage {
    category: "Misc.",
    title: "Misc.",
    sections: &[
        ConfigSection {
            heading: "Damage Display",
            fields: &[own_line(
                "damage_display",
                "On-screen damage display",
                choice(
                    &[
                        opt("Log", 0, 165),
                        opt("Both", 1, 166),
                        opt("Screen", 2, 174),
                    ],
                    1,
                ),
            )],
        },
        ConfigSection {
            heading: "Misc.",
            fields: &[own_line(
                "character_information",
                "Character Information",
                choice(&[opt("Show", 0, 167), opt("Hide", 1, 168)], 0),
            )],
        },
        headed!(
            "shadows",
            "Shadows",
            choice(
                &[
                    opt("High", 0, 176),
                    opt("Normal", 1, 177),
                    opt("Off", 2, 178)
                ],
                1
            ),
        ),
        headed!(
            "weather_effects",
            "Weather Effects",
            on_off!(179, 180, true)
        ),
        headed!(
            "character_models",
            "Character Models Displayed",
            // Observed: 26 integer positions, 25 through 50, opening on 50.
            // The fill is empty at 25 and full at 50.
            ConfigControl::Slider(SliderSpec {
                min: 25,
                max: 50,
                ..slider_spec(181, 50)
            }),
        ),
        headed!(
            "icon_type",
            "Icon Type",
            ConfigControl::Choice {
                options: &[opt("1", 0, 696), opt("2", 1, 697)],
                initial: 1,
                size: PillSize::Dot,
            },
        ),
        headed!(
            "pc_armor_display",
            "PC Armor Display",
            choice(&[opt("Normal", 0, 712), opt("Static", 1, 713)], 0),
        ),
    ],
};
