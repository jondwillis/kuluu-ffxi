//! The names, families and feral skills of Pankration monsters in event text.

use ffxi_dat::dmsg::{MARKER_FERAL_SKILL, MARKER_MONSTER_FAMILY, MARKER_MONSTER_NAME_WORD};
use ffxi_dat::menu_text::{
    MenuTextTable, FERAL_SKILL_FILE_ID, MONSTER_FAMILY_FILE_ID, MONSTER_NAME_WORD_FILE_ID,
};
use ffxi_dat::DatRoot;

use super::{substitute_param_marker, ItemWording};

/// The three name tables of the install.
#[derive(Default)]
pub(super) struct MonsterNames {
    words: MenuTextTable,
    families: MenuTextTable,
    skills: MenuTextTable,
}

impl MonsterNames {
    fn open(root: &DatRoot) -> Self {
        let table = |file_id| MenuTextTable::open_from_root(root, file_id);
        Self {
            words: table(MONSTER_NAME_WORD_FILE_ID),
            families: table(MONSTER_FAMILY_FILE_ID),
            skills: table(FERAL_SKILL_FILE_ID),
        }
    }
}

/// Resolves the monster markers by the row in their parameter. The reference
/// reads the low 16 bits and prints no line for a row that does not exist.
/// Kuluu prints the line without the name.
pub(super) fn substitute(text: String, params: &[i32], wording: &ItemWording) -> String {
    let tables: [(&str, fn(&MonsterNames) -> &MenuTextTable); 3] = [
        (MARKER_MONSTER_NAME_WORD, |names| &names.words),
        (MARKER_MONSTER_FAMILY, |names| &names.families),
        (MARKER_FERAL_SKILL, |names| &names.skills),
    ];
    tables.into_iter().fold(text, |text, (marker, table)| {
        substitute_param_marker(text, marker, &|index| {
            let names = wording.monster_names.get_or_init(|| {
                wording
                    .root
                    .as_deref()
                    .map(MonsterNames::open)
                    .unwrap_or_default()
            });
            let row = params.get(index).copied().unwrap_or(0) as u16;
            Some(table(names).get(row).unwrap_or_default().to_string())
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    /// Zone 71 entries 11569 and 11561 with words 0 and 64, family 1 and skill 1.
    #[test]
    fn an_application_names_its_monster_from_the_install() {
        const ZONE: u16 = 71;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        let file_id = ffxi_dat::zone_dat::string_dat_file_id(ZONE);
        let path = root.resolve(file_id).expect("resolves").path_under(&root);
        let dat = ffxi_dat::dmsg::StringDat::parse(&std::fs::read(path).expect("read"))
            .expect("zone text");
        let wording = ItemWording::new(Some(Arc::new(root)));
        let line =
            |index, params: &[i32]| substitute(dat.text(index).expect("entry"), params, &wording);
        let application = line(11569, &[0, 64, 1, 30]);
        assert!(
            application.contains("Name: Pit Monster\n"),
            "{application:?}"
        );
        assert!(application.contains("Family: Crab\n"), "{application:?}");
        let skill = line(11561, &[0, 0, 0, 1]);
        assert!(skill.contains("Main Job: Warrior"), "{skill:?}");
    }

    #[test]
    fn a_monster_without_an_install_prints_no_name() {
        let text = "{MonsterNameWord:0}{MonsterFamily:1}{FeralSkill:2}!".to_string();
        assert_eq!(substitute(text, &[1], &ItemWording::default()), "!");
    }
}
