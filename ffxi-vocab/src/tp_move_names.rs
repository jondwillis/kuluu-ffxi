//! Built-in names for the `<skill>` token of a battle message.
//!
//! Weapon skills use ids below 256 (`weapon_skills`); a mob shares that id
//! space for its low skills. Monster TP moves use ids from 256 and up, and
//! their names are read at runtime from the install's monster-ability table,
//! `ROM/27/80.DAT` entry `id - 256` (`ffxi_dat::sysmes::MobSkillNameDat`).
//! LSB's `mob_skills.mob_skill_name` identifiers carry server-only suffixes
//! ("Foot Kick Jugpet", "Self-destruct Bomb 321") and are not a client name
//! authority, so they never enter this table.

include!(concat!(env!("OUT_DIR"), "/tp_move_names_table.rs"));

pub fn lookup(id: u16) -> Option<&'static str> {
    TP_MOVE_NAMES
        .binary_search_by_key(&id, |&(k, _)| k)
        .ok()
        .map(|i| TP_MOVE_NAMES[i].1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weapon_skills_resolve() {
        assert_eq!(lookup(1), Some("Combo"));
        assert_eq!(lookup(160), Some("Shining Strike"));
    }

    #[test]
    fn monster_tp_move_ids_have_no_built_in_name() {
        // 3840 is LSB's foot_kick_jugpet; the install table names it "Foot Kick".
        assert_eq!(lookup(3840), None);
        assert_eq!(lookup(259), None);
        assert_eq!(lookup(584), None);
    }

    #[test]
    fn no_built_in_name_carries_a_server_identifier() {
        for &(id, name) in TP_MOVE_NAMES {
            assert!(!name.contains("Jugpet"), "id {id}: {name}");
            assert!(!name.contains("Bomb 321"), "id {id}: {name}");
            assert!(!name.contains('_'), "id {id}: {name}");
        }
    }

    #[test]
    fn weapon_skill_only_ids_survive_the_merge() {
        // 163 is in weapon_skills but not mob_skills; merging must not drop it.
        assert!(lookup(163).is_some());
    }

    #[test]
    fn unknown_id_returns_none() {
        assert!(lookup(0xFFFF).is_none());
    }

    #[test]
    fn table_is_sorted_and_reasonably_sized() {
        assert!(TP_MOVE_NAMES.windows(2).all(|w| w[0].0 < w[1].0));
        assert!(
            TP_MOVE_NAMES.len() >= 240,
            "TP_MOVE_NAMES.len() = {}",
            TP_MOVE_NAMES.len()
        );
    }
}
