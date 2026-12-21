use super::*;

pub static MISC_3: ConfigPage = ConfigPage {
    category: "Misc. 3",
    title: "Misc. 3",
    sections: &[
        headed!("weapon_effect", "Weapon Effect", on_off!(917, 918, true)),
        headed!(
            "style_lock",
            "Style Lock",
            choice(&[opt("Normal", 0, 920), opt("Static", 1, 919)], 0),
        ),
        headed!("area_display", "Area Display", on_off!(929, 930, true)),
        headed!(
            "target_expressions",
            "Target Expressions",
            on_off!(942, 943, true)
        ),
        ConfigSection {
            heading: "Status Icons",
            fields: &[
                own_line(
                    "party_icon_display",
                    "Party Icon Display",
                    on_off!(944, 945, true),
                ),
                own_line("timer_display", "Timer Display", on_off!(946, 947, true)),
            ],
        },
        headed!(
            "furniture_camera_collision",
            "Furniture Camera Collision",
            on_off!(948, 949, true),
        ),
    ],
};
