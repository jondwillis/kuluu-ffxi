use super::*;

/// artifacts/implement-084c-w437/n6_ref.png, and help 693 of the Main Menu row
/// builder in docs/monstrosity-research-20261202.md.
#[test]
fn a_monipulator_reads_the_monster_help_on_abilities() {
    let mut dynamic = DynamicMenu::default();
    let abilities = (0..menu::entry_count(MenuKind::Root, &dynamic, true))
        .find(|&at| menu::entry_label(MenuKind::Root, at, &dynamic) == "Abilities")
        .unwrap();
    let help = |dynamic: &DynamicMenu| entry_help(MenuKind::Root, abilities, dynamic);
    assert_eq!(help(&dynamic), root_entry_help("Abilities"));
    dynamic.set_monipulator_root(true);
    assert_eq!(help(&dynamic), "Display monster skills and abilities.");
    dynamic.set_monipulator_root(false);
    assert_eq!(help(&dynamic), root_entry_help("Abilities"));
}
