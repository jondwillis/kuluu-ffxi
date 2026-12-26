//! Row data of the two list pages, from the 2026-11-15 reference survey
//! (artifacts/vxne2-spec/{chat-filters,effects}.json). Every row holds its
//! state under its own [`ConfigKey`] so it persists per character.

use super::list::{ListPage, ListRow, ListStates};
use super::{ConfigKey, ConfigPage, HelpEntry};
use kuluu_render_core::config_values::TELL_FILTER_INITIAL;

/// Config > Chat Filters: 55 rows. A fresh character shows every row's text OFF; Hold is a local
/// state that the server never stores.
pub static CHAT_FILTERS_PAGE: ConfigPage = ConfigPage {
    category: "Chat Filters",
    title: "Chat Filters",
    sections: &[],
};

pub static CHAT_FILTERS: ListPage = ListPage {
    help_title: "Filter",
    help: HelpEntry(594),
    rows: &[
        ListRow::new(ConfigKey::new("chat_filter_say"), "Say", 0)
            .states(ListStates::Tri)
            .low_filter_bit(0),
        ListRow::new(ConfigKey::CHAT_FILTER_TELL, "Tell", TELL_FILTER_INITIAL)
            .states(ListStates::TellChime)
            .sound(),
        ListRow::new(ConfigKey::new("chat_filter_party"), "Party", 0).states(ListStates::OffHold),
        ListRow::new(ConfigKey::new("chat_filter_linkshell"), "Linkshell", 0)
            .states(ListStates::OffHold),
        ListRow::new(ConfigKey::new("chat_filter_linkshell_2"), "Linkshell 2", 0)
            .states(ListStates::OffHold),
        ListRow::new(ConfigKey::new("chat_filter_assist_j"), "Assist J", 1)
            .states(ListStates::Tri)
            .high_filter_bit(19),
        ListRow::new(ConfigKey::new("chat_filter_assist_e"), "Assist E", 1)
            .states(ListStates::Tri)
            .high_filter_bit(20),
        ListRow::new(ConfigKey::new("chat_filter_unity"), "Unity", 0).states(ListStates::OffHold),
        ListRow::new(ConfigKey::new("chat_filter_emotes"), "Emotes", 0)
            .states(ListStates::Tri)
            .low_filter_bit(3),
        ListRow::new(ConfigKey::new("chat_filter_shout"), "Shout", 0)
            .states(ListStates::Tri)
            .low_filter_bit(1),
        ListRow::new(ConfigKey::new("chat_filter_yell"), "Yell", 1).high_filter_bit(16),
        ListRow::new(
            ConfigKey::new("chat_filter_special_actions_started_on_by_you"),
            "Special actions started on/by you",
            0,
        )
        .low_filter_bit(4),
        ListRow::new(
            ConfigKey::new("chat_filter_special_action_effects_on_by_you"),
            "Special action effects on/by you",
            0,
        )
        .low_filter_bit(5),
        ListRow::new(
            ConfigKey::new("chat_filter_attacks_by_you"),
            "Attacks by you",
            0,
        )
        .low_filter_bit(6),
        ListRow::new(
            ConfigKey::new("chat_filter_missed_attacks_by_you"),
            "Missed attacks by you",
            0,
        )
        .low_filter_bit(7),
        ListRow::new(
            ConfigKey::new("chat_filter_attacks_you_evade"),
            "Attacks you evade",
            0,
        )
        .low_filter_bit(8),
        ListRow::new(
            ConfigKey::new("chat_filter_damage_you_take"),
            "Damage you take",
            0,
        )
        .low_filter_bit(9),
        ListRow::new(
            ConfigKey::new("chat_filter_special_actions_started_on_by_party"),
            "Special actions started on/by party",
            0,
        )
        .low_filter_bit(23),
        ListRow::new(
            ConfigKey::new("chat_filter_special_action_effects_on_by_party"),
            "Special action effects on/by party",
            0,
        )
        .low_filter_bit(13),
        ListRow::new(
            ConfigKey::new("chat_filter_attacks_by_party"),
            "Attacks by party",
            0,
        )
        .low_filter_bit(14),
        ListRow::new(
            ConfigKey::new("chat_filter_missed_attacks_by_party"),
            "Missed attacks by party",
            0,
        )
        .low_filter_bit(15),
        ListRow::new(
            ConfigKey::new("chat_filter_attacks_evaded_by_party"),
            "Attacks evaded by party",
            0,
        )
        .low_filter_bit(16),
        ListRow::new(
            ConfigKey::new("chat_filter_damage_taken_by_party"),
            "Damage taken by party",
            0,
        )
        .low_filter_bit(17),
        ListRow::new(
            ConfigKey::new("chat_filter_special_actions_started_on_by_allies"),
            "Special actions started on/by allies",
            0,
        )
        .low_filter_bit(24),
        ListRow::new(
            ConfigKey::new("chat_filter_special_action_effects_on_by_allies"),
            "Special action effects on/by allies",
            0,
        )
        .low_filter_bit(18),
        ListRow::new(
            ConfigKey::new("chat_filter_attacks_by_allies"),
            "Attacks by allies",
            0,
        )
        .low_filter_bit(19),
        ListRow::new(
            ConfigKey::new("chat_filter_missed_attacks_by_allies"),
            "Missed attacks by allies",
            0,
        )
        .low_filter_bit(20),
        ListRow::new(
            ConfigKey::new("chat_filter_attacks_evaded_by_allies"),
            "Attacks evaded by allies",
            0,
        )
        .low_filter_bit(21),
        ListRow::new(
            ConfigKey::new("chat_filter_damage_taken_by_allies"),
            "Damage taken by allies",
            0,
        )
        .low_filter_bit(22),
        ListRow::new(
            ConfigKey::new("chat_filter_special_actions_started_on_by_foes"),
            "Special actions started on/by foes",
            0,
        )
        .high_filter_bit(9),
        ListRow::new(
            ConfigKey::new("chat_filter_special_action_effects_on_by_foes"),
            "Special action effects on/by foes",
            0,
        )
        .high_filter_bit(8),
        ListRow::new(
            ConfigKey::new("chat_filter_attacks_by_foes"),
            "Attacks by foes",
            0,
        )
        .high_filter_bit(4),
        ListRow::new(
            ConfigKey::new("chat_filter_missed_attacks_by_foes"),
            "Missed attacks by foes",
            0,
        )
        .high_filter_bit(5),
        ListRow::new(
            ConfigKey::new("chat_filter_attacks_evaded_by_foes"),
            "Attacks evaded by foes",
            0,
        )
        .high_filter_bit(6),
        ListRow::new(
            ConfigKey::new("chat_filter_damage_taken_by_foes"),
            "Damage taken by foes",
            0,
        )
        .high_filter_bit(7),
        ListRow::new(
            ConfigKey::new("chat_filter_special_actions_started_on_by_others"),
            "Special actions started on/by others",
            0,
        )
        .high_filter_bit(3),
        ListRow::new(
            ConfigKey::new("chat_filter_special_action_effects_on_by_others"),
            "Special action effects on/by others",
            0,
        )
        .high_filter_bit(2),
        ListRow::new(
            ConfigKey::new("chat_filter_attacks_by_others"),
            "Attacks by others",
            0,
        )
        .low_filter_bit(28),
        ListRow::new(
            ConfigKey::new("chat_filter_missed_attacks_by_others"),
            "Missed attacks by others",
            0,
        )
        .low_filter_bit(29),
        ListRow::new(
            ConfigKey::new("chat_filter_attacks_evaded_by_others"),
            "Attacks evaded by others",
            0,
        )
        .high_filter_bit(0),
        ListRow::new(
            ConfigKey::new("chat_filter_damage_taken_by_others"),
            "Damage taken by others",
            0,
        )
        .high_filter_bit(1),
        ListRow::new(
            ConfigKey::new("chat_filter_special_actions_started_on_by_npcs"),
            "Special actions started on/by NPCs",
            0,
        )
        .low_filter_bit(25),
        ListRow::new(
            ConfigKey::new("chat_filter_special_action_effects_on_by_npcs"),
            "Special action effects on/by NPCs",
            0,
        )
        .low_filter_bit(10),
        ListRow::new(
            ConfigKey::new("chat_filter_attacks_by_npcs"),
            "Attacks by NPCs",
            0,
        )
        .low_filter_bit(11),
        ListRow::new(
            ConfigKey::new("chat_filter_missed_attacks_by_npcs"),
            "Missed attacks by NPCs",
            0,
        )
        .low_filter_bit(12),
        ListRow::new(
            ConfigKey::new("chat_filter_others_synthesis_and_fishing_results"),
            "Others' synthesis and fishing results",
            0,
        )
        .low_filter_bit(26),
        ListRow::new(ConfigKey::new("chat_filter_lot_results"), "Lot results", 0)
            .low_filter_bit(27),
        ListRow::new(
            ConfigKey::new("chat_filter_campaign_related_data"),
            "Campaign-Related Data",
            0,
        )
        .high_filter_bit(10),
        ListRow::new(
            ConfigKey::new("chat_filter_tell_messages_deemed_spam"),
            "Tell messages deemed spam",
            0,
        )
        .high_filter_bit(11),
        ListRow::new(
            ConfigKey::new("chat_filter_shout_yell_messages_deemed_spam"),
            "Shout/Yell messages deemed spam",
            0,
        )
        .high_filter_bit(12),
        ListRow::new(
            ConfigKey::new("chat_filter_job_specific_emote"),
            "Job-specific emote",
            0,
        )
        .high_filter_bit(15),
        ListRow::new(
            ConfigKey::new("chat_filter_messages_from_alter_egos"),
            "Messages from alter egos",
            0,
        )
        .states(ListStates::Tri)
        .high_filter_bit(17),
        ListRow::new(
            ConfigKey::new("chat_filter_system_lv_1_check_notices"),
            "System Lv. 1 (\"Check\" notices)",
            0,
        )
        .system_level(1),
        ListRow::new(
            ConfigKey::new("chat_filter_system_lv_2_bazaar_notices"),
            "System Lv. 2 (Bazaar notices)",
            0,
        )
        .system_level(2),
        ListRow::new(
            ConfigKey::new("chat_filter_system_lv_3_countdowns"),
            "System Lv. 3 (Countdowns)",
            0,
        )
        .system_level(3),
    ],
};

/// Config > Effects: 18 rows, all OFF at first.
pub static EFFECTS_PAGE: ConfigPage = ConfigPage {
    category: "Effects",
    title: "Effects",
    sections: &[],
};

pub static EFFECTS: ListPage = ListPage {
    help_title: "Filter",
    help: HelpEntry(599),
    rows: &[
        ListRow::new(
            ConfigKey::new("effect_all_effects_during_battle"),
            "All effects during battle",
            0,
        ),
        ListRow::new(ConfigKey::new("effect_you_to_you"), "You → you", 0),
        ListRow::new(ConfigKey::new("effect_you_to_monster"), "You → monster", 0),
        ListRow::new(ConfigKey::new("effect_you_to_party"), "You → party", 0),
        ListRow::new(
            ConfigKey::new("effect_you_to_non_party_pc"),
            "You → non-party PC",
            0,
        ),
        ListRow::new(ConfigKey::new("effect_monster_to_you"), "Monster → you", 0),
        ListRow::new(
            ConfigKey::new("effect_monster_to_monster"),
            "Monster → monster",
            0,
        ),
        ListRow::new(
            ConfigKey::new("effect_monster_to_party"),
            "Monster → party",
            0,
        ),
        ListRow::new(
            ConfigKey::new("effect_monster_to_non_party_pc"),
            "Monster → non-party PC",
            0,
        ),
        ListRow::new(ConfigKey::new("effect_party_to_you"), "Party → you", 0),
        ListRow::new(
            ConfigKey::new("effect_party_to_monster"),
            "Party → monster",
            0,
        ),
        ListRow::new(ConfigKey::new("effect_party_to_party"), "Party → party", 0),
        ListRow::new(
            ConfigKey::new("effect_party_to_non_party_pc"),
            "Party → non-party PC",
            0,
        ),
        ListRow::new(
            ConfigKey::new("effect_non_party_pc_to_you"),
            "Non-party PC → you",
            0,
        ),
        ListRow::new(
            ConfigKey::new("effect_non_party_pc_to_monster"),
            "Non-party PC → monster",
            0,
        ),
        ListRow::new(
            ConfigKey::new("effect_non_party_pc_to_party"),
            "Non-party PC → party",
            0,
        ),
        ListRow::new(
            ConfigKey::new("effect_non_party_pc_to_non_party_pc"),
            "Non-party PC → non-party PC",
            0,
        ),
        ListRow::new(ConfigKey::new("effect_screen_shaking"), "Screen shaking", 0),
    ],
};
