use super::*;

pub static GLOBAL: ConfigPage = ConfigPage {
    category: "Global",
    title: "Global",
    sections: &[
        ConfigSection {
            heading: "Language Filter",
            fields: &[own_line(
                "chat_language_filter",
                "Chat Language Filter",
                // Both options show the same help entry.
                on_off!(182, 182, true),
            )],
        },
        ConfigSection {
            heading: "Auto-Disconnect",
            fields: &[own_line(
                "auto_disconnect",
                "Idle time (min.) until auto-disconnect",
                ConfigControl::Choice {
                    options: &[
                        opt("10", 0, 183),
                        opt("20", 1, 183),
                        opt("30", 2, 183),
                        opt("40", 3, 183),
                        opt("50", 4, 183),
                        opt("60", 5, 183),
                        opt("OFF", 6, 183),
                    ],
                    initial: 6,
                    size: PillSize::Narrow,
                },
            )],
        },
    ],
};
