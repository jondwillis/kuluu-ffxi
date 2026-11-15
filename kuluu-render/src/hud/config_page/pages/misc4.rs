use super::*;

pub static MISC_4: ConfigPage = ConfigPage {
    category: "Misc. 4",
    title: "Misc. 4",
    sections: &[
        headed!(
            "software_keyboard",
            "Software Keyboard",
            choice(
                &[
                    opt("Off", 0, 986),
                    opt("Full", 1, 147),
                    opt("Compact", 2, 148).greyed()
                ],
                0
            ),
        ),
        headed!(
            "term_filter",
            "Term Filter",
            choice(
                &[
                    opt("On", 0, 1088),
                    opt("Display Name Only", 1, 1090),
                    opt("Off", 2, 1089)
                ],
                2
            ),
        ),
    ],
};
