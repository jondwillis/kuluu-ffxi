//! The names the install gives actions, for the menus that list them.

use std::collections::HashMap;

use bevy::prelude::Resource;

/// Spell, ability and weapon skill names by id. The owner of the install's
/// command vocabularies publishes it. An id the install does not name, or a run
/// with no readable install, takes the built-in name.
#[derive(Resource, Debug, Default, Clone, PartialEq, Eq)]
pub struct ActionNames {
    spells: HashMap<u16, String>,
    abilities: HashMap<u16, String>,
    weapon_skills: HashMap<u16, String>,
}

impl ActionNames {
    pub fn new(
        spells: HashMap<u16, String>,
        abilities: HashMap<u16, String>,
        weapon_skills: HashMap<u16, String>,
    ) -> Self {
        Self {
            spells,
            abilities,
            weapon_skills,
        }
    }

    pub fn spell(&self, id: u16) -> Option<&str> {
        named(&self.spells, id).or_else(|| ffxi_vocab::spell_names::lookup(id))
    }

    pub fn ability(&self, id: u16) -> Option<&str> {
        named(&self.abilities, id).or_else(|| ffxi_vocab::ability_names::lookup(id))
    }

    pub fn weapon_skill(&self, id: u16) -> Option<&str> {
        named(&self.weapon_skills, id).or_else(|| ffxi_vocab::weapon_skill_names::lookup(id))
    }
}

fn named(names: &HashMap<u16, String>, id: u16) -> Option<&str> {
    names.get(&id).map(String::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_names_win_and_built_in_names_fill_in() {
        let names = ActionNames::new(
            HashMap::new(),
            HashMap::new(),
            HashMap::from([(135, "Blade: Ten".to_string())]),
        );
        assert_eq!(names.weapon_skill(135), Some("Blade: Ten"));
        assert_eq!(names.weapon_skill(32), Some("Fast Blade"));
        assert_eq!(ActionNames::default().weapon_skill(135), Some("Blade Ten"));
    }
}
