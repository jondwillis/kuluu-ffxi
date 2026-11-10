//! Reads the Currencies labels and help out of a real retail install's menu
//! text tables (kuluu-next-zdd.9.2, artifacts/zdd92-currencies-20261030).
//! Self-skips without an install.

use ffxi_dat::menu_text::{MENU_HELP_FILE_ID, MENU_LABEL_FILE_ID, MENU_TEXT_CLIENTS};
use ffxi_dat::MenuTextTable;

#[test]
fn currency_label_and_help_entries() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let labels = MenuTextTable::open_from_root(&root, MENU_LABEL_FILE_ID);
    let help = MenuTextTable::open_from_root(&root, MENU_HELP_FILE_ID);
    if !MENU_TEXT_CLIENTS.contains(&root.profile().name()) {
        eprintln!("SKIP: install has unsupported menu text indices");
        return;
    }
    assert!(!labels.is_empty(), "supported profile has rejected labels");
    assert!(!help.is_empty(), "supported profile has rejected help");
    assert_eq!(labels.get(136), Some("Conquest Points (San d'Oria)"));
    assert_eq!(labels.get(524), Some("Apollyon Units"));
    assert_eq!(help.get(721), Some("Currencies"));
    assert_eq!(
        help.get(1000),
        Some("The number of login points you possess.")
    );
    assert!(help
        .get(785)
        .is_some_and(|t| t.ends_with("Applicable NPCs:\"Dominion Tacticians.\"")));
}
