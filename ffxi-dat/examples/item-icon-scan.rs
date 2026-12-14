//! Lists items whose name or description carries an element icon. Read-only.
//! Usage: `item-icon-scan INSTALL_ROOT`.
use ffxi_dat::item_dat::ItemTable;

fn has_icon(text: &str) -> bool {
    text.chars().any(|c| ('\u{E000}'..='\u{E007}').contains(&c))
}

fn main() {
    let root = std::env::args().nth(1).expect("INSTALL_ROOT");
    let table = ItemTable::open(std::path::Path::new(&root));
    let mut scanned = 0u32;
    let mut hits = 0u32;
    for id in 0..=u16::MAX {
        let Some(item) = table.lookup(id) else {
            continue;
        };
        scanned += 1;
        if has_icon(&item.description) || has_icon(&item.name) {
            hits += 1;
            println!("{id}\t{}\t{:?}", item.name, item.description);
        }
    }
    println!("scanned {scanned} items, {hits} with an element icon");
}
