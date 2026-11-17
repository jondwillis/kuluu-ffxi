//! The trust speech table of a real install, pinned to the lines the reference
//! printed for Shantotto (kuluu-next-f6s0.22.1). Self-skips without an install.

use ffxi_dat::trust_message::TrustMessageTable;

#[test]
fn the_summon_lines_of_two_trusts_read_from_the_install() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let table = TrustMessageTable::open(&root).expect("trust speech table");
    assert_eq!(
        table.line(1).as_deref(),
        Some("It's far too late for your foes to make amends, and with me at your side, they'll meet untimely ends!")
    );
    assert_eq!(
        table.line(201).as_deref(),
        Some("You can entrust e~verything to the meticulous Kupipi!")
    );
}

#[test]
fn unused_and_out_of_range_entries_have_no_line() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let table = TrustMessageTable::open(&root).expect("trust speech table");
    assert_eq!(table.line(0), None);
    assert_eq!(table.line(2), None);
    assert_eq!(table.line(5_000_000), None);
}
