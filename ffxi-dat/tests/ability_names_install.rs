//! The install's command name table holds job ability names with their own
//! punctuation, one per ordinal from 512. Self-skips without an install.

use ffxi_dat::command_text::{CommandOrdinal, OriginalCommandTextTable};

#[test]
fn install_ability_names_keep_their_apostrophes() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        eprintln!("SKIP: no FFXI install");
        return;
    };
    let text = OriginalCommandTextTable::open(&root).expect("command names");
    let names: Vec<(u16, String)> = (512u16..1024)
        .filter_map(|o| {
            let name = text.entry(CommandOrdinal(o))?.name;
            (!name.is_empty()).then(|| (o - 512, name.to_owned()))
        })
        .collect();
    for (id, name) in &names {
        eprintln!("ABILITY {id} {name}");
    }
    assert!(
        names.iter().any(|(_, n)| n == "Corsair's Roll"),
        "install lacks Corsair's Roll"
    );
}
