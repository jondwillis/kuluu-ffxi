//! Every window of the left stack, and what shows that its largest content
//! stays clear of the chat log at UI Scale 1, 1.5 and 2: the window's own
//! layout test, the Bead that owns the window until it has one, or the recorded
//! decision that it may cover the log at UI Scale 2.

use std::path::Path;

enum Clearance {
    /// The file and the name of the layout test.
    Tested(&'static str, &'static str),
    Owned(&'static str),
    /// May cover the log at UI Scale 2 on a 1280x720 window, where about 163
    /// points stand between the top row and the log (an estimate from source
    /// constants, not a measurement). The text is why it takes no row budget.
    MayCover(&'static str),
}

use Clearance::{MayCover, Owned, Tested};

const LIST_TEST: &str = "the_list_stays_clear_of_the_log_at_each_size_and_scale";

/// Windows without a list, or whose list has no row budget.
const FIXED: Clearance = Owned("kuluu-next-eww3.21");

/// One entry for each file under `hud` that places a surface in the left stack.
const WINDOWS: &[(&str, Clearance)] = &[
    ("auction.rs", Tested("auction/tests.rs", LIST_TEST)),
    (
        "automaton_equipment.rs",
        MayCover("about 260 points of grid, status column and detail box, none of them a list"),
    ),
    ("bazaar_view.rs", Tested("bazaar_view.rs", LIST_TEST)),
    (
        "blue_spell_editor.rs",
        Tested(
            "blue_spell_editor.rs",
            "the_panes_take_the_rows_that_clear_the_log_at_each_size_and_scale",
        ),
    ),
    ("check_view.rs", FIXED),
    ("chocobet.rs", FIXED),
    (
        "config_page/key_assign.rs",
        Tested("config_page/key_assign/tests.rs", LIST_TEST),
    ),
    (
        "config_page/list_presenter.rs",
        Tested("config_page/list_presenter.rs", LIST_TEST),
    ),
    (
        "config_page/presenter.rs",
        Tested(
            "config_page/page_scroll.rs",
            "a_form_page_keeps_the_focused_field_clear_of_the_log",
        ),
    ),
    (
        "config_submenu/presenter.rs",
        Tested(
            "config_submenu/tests.rs",
            "the_lists_stay_clear_of_the_log_at_each_size_and_scale",
        ),
    ),
    (
        "equipment_screen.rs",
        MayCover("the status column and gil box stand about 246 points and hold no list"),
    ),
    (
        "event_timer.rs",
        Tested(
            "event_timer.rs",
            "the_pane_stays_clear_of_the_log_at_each_size_and_scale",
        ),
    ),
    ("fish_ranking.rs", Owned("kuluu-next-eww3.20")),
    (
        "help_desk.rs",
        Tested(
            "help_desk.rs",
            "the_entry_stays_clear_of_the_log_at_each_size_and_scale",
        ),
    ),
    ("help_desk_list.rs", Tested("help_desk_list.rs", LIST_TEST)),
    (
        "item_screen.rs",
        Tested(
            "item_screen/plugin_tests.rs",
            "the_list_stays_clear_of_the_card_and_the_log",
        ),
    ),
    (
        "key_item_window.rs",
        Tested("key_item_window/tests.rs", LIST_TEST),
    ),
    ("macro_editor.rs", FIXED),
    ("map_screen.rs", FIXED),
    ("maze_monger.rs", Owned("kuluu-next-eww3.18")),
    (
        "mog_layout_list.rs",
        Tested(
            "mog_layout_list.rs",
            "the_list_stays_clear_of_the_card_and_the_log",
        ),
    ),
    ("mog_mannequin.rs", Owned("kuluu-next-eww3.19")),
    // The list only: the equipment panel beside it has no row budget.
    (
        "monster_list.rs",
        Tested(
            "monster_list.rs",
            "the_list_takes_the_rows_that_clear_the_log_at_each_size_and_scale",
        ),
    ),
    ("own_bazaar.rs", Tested("own_bazaar.rs", LIST_TEST)),
    (
        "party_member_list.rs",
        Tested("party_member_list.rs", LIST_TEST),
    ),
    ("player_search.rs", Tested("player_search.rs", LIST_TEST)),
    ("region_maps.rs", FIXED),
    ("shop.rs", Tested("shop.rs", LIST_TEST)),
    (
        "status_panel.rs",
        MayCover("a page is about 178 points and has no paging, so a cut row is lost"),
    ),
    ("status_sidebar.rs", FIXED),
    ("synthesis.rs", FIXED),
    (
        "view_house.rs",
        Tested(
            "view_house.rs",
            "the_panes_stay_clear_of_the_detail_strip_and_the_log",
        ),
    ),
];

/// The files under `dir`, as paths from `root`, whose code outside tests names
/// the left stack.
fn placing_files(root: &Path, dir: &Path, found: &mut Vec<String>) {
    for entry in std::fs::read_dir(dir).expect("hud sources") {
        let path = entry.expect("hud source").path();
        if path.is_dir() {
            placing_files(root, &path, found);
            continue;
        }
        let name = path
            .strip_prefix(root)
            .expect("under hud")
            .to_string_lossy()
            .into_owned();
        if name.ends_with("tests.rs") || name == "left_stack_table.rs" {
            continue;
        }
        let source = std::fs::read_to_string(&path).expect("hud source");
        let code = source
            .split("#[cfg(test)]\nmod tests {")
            .next()
            .unwrap_or("");
        if code.contains("HudRegion::LeftStack") {
            found.push(name);
        }
    }
}

#[test]
fn every_left_stack_window_has_a_clearance_test_or_an_owner() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/hud");
    let mut found = Vec::new();
    placing_files(&root, &root, &mut found);
    found.sort();
    let mut listed: Vec<&str> = WINDOWS.iter().map(|(file, _)| *file).collect();
    listed.sort_unstable();
    assert_eq!(found, listed);
    for (file, clearance) in WINDOWS {
        match clearance {
            Tested(test_file, test) => {
                let source = std::fs::read_to_string(root.join(test_file)).expect(test_file);
                assert!(source.contains(&format!("fn {test}(")), "{file}: {test}");
            }
            Owned(bead) => assert!(bead.starts_with("kuluu-next-eww3."), "{file}: {bead}"),
            MayCover(reason) => assert!(!reason.is_empty(), "{file}"),
        }
    }
}
