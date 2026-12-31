//! The monipulator's Abilities window: Monster Traits, Monster Skills and
//! Monster Abilities in place of the job lists, and the skills of the current
//! species.

use super::*;

/// The TP that a monster skill needs when its command record cannot be read.
const DEFAULT_SKILL_TP_COST: u16 = 1000;
/// Command ordinals from here hold traits, then monster skills by skill id.
const COMMAND_ORDINAL_BASE: u16 = 1536;

/// The rows of the Abilities window, in the order it lists them.
pub(super) fn categories(monster: bool) -> &'static [AbilityCategory] {
    if monster {
        &[
            AbilityCategory::Traits,
            AbilityCategory::Weapon,
            AbilityCategory::Job,
        ]
    } else {
        &AbilityCategory::ALL
    }
}

pub(super) fn label(category: AbilityCategory, monster: bool) -> &'static str {
    match category {
        AbilityCategory::Traits if monster => "Monster Traits",
        AbilityCategory::Weapon if monster => "Monster Skills",
        AbilityCategory::Job if monster => "Monster Abilities",
        _ => category.label(),
    }
}

pub(super) fn help(category: AbilityCategory, monster: bool) -> CatalogueCategoryHelp {
    match category {
        AbilityCategory::Traits if monster => CatalogueCategoryHelp::MonsterTraits,
        AbilityCategory::Weapon if monster => CatalogueCategoryHelp::MonsterSkills,
        AbilityCategory::Job if monster => CatalogueCategoryHelp::MonsterAbilities,
        _ => ability_help(category),
    }
}

/// The TP that the command record of monster skill `id` asks for.
pub(super) fn skill_tp_cost(art: &CatalogueArtAccess, id: u16) -> u16 {
    COMMAND_ORDINAL_BASE
        .checked_add(id)
        .and_then(|ordinal| art.command_costs(CatalogueCommandMetadataId(ordinal)))
        .map_or(DEFAULT_SKILL_TP_COST, |(_, tp)| tp)
}

/// The TP box of the skill list, over the cost of the row under the cursor.
pub(super) fn tp_counter(cost: Option<u16>, tp: u32) -> CatalogueCounter {
    match cost {
        Some(cost) => CatalogueCounter::TpOfCost {
            tp,
            cost: u32::from(cost),
        },
        None => CatalogueCounter::Tp(tp),
    }
}

/// The mob skill ids the current species has learned at its level. Empty until
/// the species record is known.
pub(super) fn skill_ids(snapshot: &SceneSnapshot, text: &OriginalCommandText) -> Vec<u16> {
    let Some(monster) = snapshot.self_monster else {
        return Vec::new();
    };
    text.monster_species(monster.species)
        .map(|species| {
            species
                .skills
                .iter()
                .filter(|skill| skill.level <= monster.level)
                .map(|skill| skill.id)
                .collect()
        })
        .unwrap_or_default()
}

/// The learned skills with the names the list shows, which `/monsterskill`
/// takes.
pub(in crate::view_native::text_input) fn learned_skills(
    snapshot: &SceneSnapshot,
    text: &OriginalCommandText,
) -> Vec<(u16, String)> {
    skill_ids(snapshot, text)
        .into_iter()
        .filter_map(|id| {
            let ordinal = COMMAND_ORDINAL_BASE.checked_add(id)?;
            let entry = text.entry(CommandOrdinal(ordinal)).ok()?;
            Some((id, entry.name.to_owned()))
        })
        .collect()
}

pub(super) fn skill_rows(
    text: &OriginalCommandText,
    art: &CatalogueArtAccess,
    ids: &[u16],
) -> Option<CategoryRows> {
    let mut rows = Vec::new();
    let mut icons = std::collections::BTreeMap::new();
    for &id in ids {
        let ordinal = COMMAND_ORDINAL_BASE.checked_add(id)?;
        let entry = text.entry(CommandOrdinal(ordinal)).ok()?;
        let selectors = art.command_selectors(CatalogueCommandMetadataId(ordinal))?;
        let row = row(
            u64::from(ordinal),
            entry.name,
            entry.help,
            MenuRowAction::Domain(MenuActionId(u64::from(id))),
        );
        icons.insert(row.id, selectors);
        rows.push(row);
    }
    Some(CategoryRows {
        rows,
        icons,
        groups: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_monipulator_lists_skills_before_abilities_and_no_other_category() {
        let rows: Vec<_> = categories(true).iter().map(|&c| label(c, true)).collect();
        assert_eq!(
            rows,
            ["Monster Traits", "Monster Skills", "Monster Abilities"]
        );
        assert_eq!(categories(false), AbilityCategory::ALL);
        assert_eq!(label(AbilityCategory::Weapon, false), "Weapon Skl.");
    }
}
