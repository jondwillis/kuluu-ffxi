use super::*;

pub static MISC_2: ConfigPage = ConfigPage {
    category: "Misc. 2",
    title: "Misc. 2",
    sections: &[
        // Observed: 26 integer positions, 0 through 25, opening on the last.
        headed!(
            "clipping_plane",
            "Clipping Plane",
            ConfigControl::Slider(SliderSpec {
                max: 25,
                ..slider_spec(206, 25)
            })
        ),
        headed!(
            "footstep_effects",
            "Footstep Effects",
            on_off!(207, 208, true)
        ),
        headed!(
            "animation_frame_rate",
            "Animation Frame Rate",
            // Four positions, 0 (Min) through 3 (Max), opening on Max.
            ConfigControl::Slider(SliderSpec {
                max: 3,
                ..slider_spec(209, 3)
            })
        ),
        headed!(
            "keyboard_size",
            "Keyboard Size",
            // 146 and 154 hold the same Compact 1 text. Fresh reference
            // characters opened on Compact 2.
            choice(
                &[
                    opt("Full", 0, 145),
                    opt("Compact 1", 1, 146),
                    opt("Compact 2", 2, 686)
                ],
                2
            ),
        ),
        // Six levels; the reference opened on "(16:9)".
        headed!(
            "background_aspect_ratio",
            "Background Aspect Ratio",
            ConfigControl::Slider(SliderSpec {
                min: 0,
                max: 5,
                initial: 3,
                help: HelpEntry(212),
                end_marks: true,
                label_tint: None,
                value_text: false,
                level_labels: Some(&["(4:3)", "(15:9)", "(15:10)", "(16:9)", "(16:10)", "(5:4)"]),
            })
        ),
        headed!(
            "key_assignment",
            "Key Assignment",
            // 152 and 278 hold the same Commands text.
            ConfigControl::Actions(&[
                opt("Movement", 0, 151),
                opt("Commands", 1, 152),
                opt("Default", 2, 153)
            ]),
        ),
        headed!(
            "macro_palette_size",
            "Macro Palette Size",
            choice(&[opt("Full", 0, 687), opt("Compact", 1, 687)], 0),
        ),
        headed!(
            "macro_palette_position",
            "Macro Palette Position",
            choice(&[opt("Dynamic", 0, 688), opt("Static", 1, 689)], 0),
        ),
    ],
};
