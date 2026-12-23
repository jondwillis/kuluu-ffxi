//! The Maze tabula, voucher and rune data of an installed client
//! (kuluu-next-f6s0.27.58.2). Skips without a retail install.

use ffxi_dat::item_dat::{ItemTable, MazeItemData, MAZE_CELL_BLOCKED, MAZE_ELEMENT_NONE};
use ffxi_dat::menu_text::{MenuTextTable, MAZE_RUNE_HELP_FILE_ID};

#[test]
fn maze_items_and_rune_help_read_from_the_install() {
    let Some(root) = ffxi_dat::archive::open_retail_test_install() else {
        return;
    };
    let items = ItemTable::open_from_root(&root);

    let Some(MazeItemData::Tabula { cells }) = items.maze_data(28672) else {
        panic!("Maze Tabula M01 carries a cell map");
    };
    let blocked: Vec<usize> = (0..25).filter(|&i| cells[i] == MAZE_CELL_BLOCKED).collect();
    assert_eq!(blocked, [6, 18]);

    let Some(MazeItemData::Voucher { rune_mask }) = items.maze_data(28736) else {
        panic!("Maze Voucher 01 carries a rune set");
    };
    assert_eq!(rune_mask[0], (1 << 37) - 1, "runes 001 to 037");

    assert_eq!(
        items.maze_data(28800),
        Some(MazeItemData::Rune {
            element: MAZE_ELEMENT_NONE,
            shape: 0
        })
    );

    let help = MenuTextTable::open_from_root(&root, MAZE_RUNE_HELP_FILE_ID);
    let first = help.get(0).expect("rune 001, voucher 01");
    assert!(!first.is_empty());
    assert_ne!(help.get(2), Some(first), "voucher 03 reads differently");
}
