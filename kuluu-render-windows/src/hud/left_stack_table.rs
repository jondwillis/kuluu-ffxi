//! Every window of the left stack, and what shows that its largest content
//! stays clear of the chat log at UI Scale 1, 1.5 and 2: the window's own
//! layout test, or the recorded decision that it may cover the log from a
//! stated UI Scale up.

use std::path::Path;

enum Clearance {
    /// The file and the name of the layout test.
    Tested(&'static str, &'static str),
    /// May cover the log from this UI Scale up on a 1280x720 window. About 146
    /// points stand between the top row and the log at scale 2, and about 270
    /// at 1.5 (estimates from source constants). The texts are why it takes no
    /// row budget, and the file and name of the layout test that holds it
    /// clear in every other case.
    MayCover(f32, &'static str, &'static str, &'static str),
}

use Clearance::{MayCover, Tested};

/// The smallest scale at which most windows may cover the log.
const SHORT_WINDOW: f32 = 2.0;

/// For content that is bounded and that the player opened on purpose.
const OPENED_ON_PURPOSE: f32 = 1.5;

const LIST_TEST: &str = "the_list_stays_clear_of_the_log_at_each_size_and_scale";

const MAY_COVER_TEST: &str = "the_window_is_clear_of_the_log_or_may_cover_it";

/// One entry for each file under `hud` that places a surface in the left stack.
const WINDOWS: &[(&str, Clearance)] = &[
    // The Price Set and History screens are in `SCREENS_THAT_MAY_COVER`.
    ("auction.rs", Tested("auction/tests.rs", LIST_TEST)),
    (
        "automaton_equipment.rs",
        MayCover(
            SHORT_WINDOW,
            "a grid, status column and detail box, none of them a list",
            "automaton_equipment.rs",
            MAY_COVER_TEST,
        ),
    ),
    ("bazaar_view.rs", Tested("bazaar_view.rs", LIST_TEST)),
    // The status and points column may cover the log at UI Scale 2.
    (
        "blue_spell_editor.rs",
        Tested(
            "blue_spell_editor.rs",
            "the_panes_take_the_rows_that_clear_the_log_at_each_size_and_scale",
        ),
    ),
    (
        "check_view.rs",
        MayCover(
            OPENED_ON_PURPOSE,
            "the slot grid and item card are bounded, and the player opens them",
            "check_view.rs",
            MAY_COVER_TEST,
        ),
    ),
    (
        "chocobet.rs",
        MayCover(
            SHORT_WINDOW,
            "the eight entrants and the pair board have no cursor to scroll by",
            "chocobet.rs",
            MAY_COVER_TEST,
        ),
    ),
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
        MayCover(
            SHORT_WINDOW,
            "the status column and gil box hold no list",
            "equipment_screen.rs",
            MAY_COVER_TEST,
        ),
    ),
    (
        "event_timer.rs",
        Tested(
            "event_timer.rs",
            "the_pane_stays_clear_of_the_log_at_each_size_and_scale",
        ),
    ),
    (
        "fish_ranking.rs",
        Tested(
            "fish_ranking.rs",
            "the_window_stays_clear_of_the_log_at_each_size_and_scale",
        ),
    ),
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
    (
        "key_item_window/event_view.rs",
        MayCover(
            SHORT_WINDOW,
            "one key item's text, shown by an event and without a cursor",
            "key_item_window/event_view.rs",
            MAY_COVER_TEST,
        ),
    ),
    (
        "macro_editor.rs",
        MayCover(
            SHORT_WINDOW,
            "the edit window is a form, not a list; the grid stays clear",
            "macro_editor.rs",
            MAY_COVER_TEST,
        ),
    ),
    // The Wide Scan list.
    (
        "map_screen.rs",
        Tested("map_screen/layout_tests.rs", LIST_TEST),
    ),
    (
        "maze_monger.rs",
        Tested(
            "maze_monger.rs",
            "the_window_stays_clear_of_the_log_at_each_size_and_scale",
        ),
    ),
    (
        "mog_layout_list.rs",
        Tested(
            "mog_layout_list.rs",
            "the_list_stays_clear_of_the_card_and_the_log",
        ),
    ),
    // About 267 points. The grid pane alone is about 170, and a card with its
    // eight lines is about 152, taller than the room even beside the panes.
    (
        "mog_mannequin.rs",
        MayCover(
            SHORT_WINDOW,
            "the slot grid and a full item card are each taller than the room",
            "mog_mannequin.rs",
            MAY_COVER_TEST,
        ),
    ),
    // The equipment panel beside the list has no row budget and may cover the
    // log at UI Scale 2.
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
    (
        "region_maps.rs",
        MayCover(
            SHORT_WINDOW,
            "a map data panel holds no list",
            "region_maps.rs",
            MAY_COVER_TEST,
        ),
    ),
    ("shop.rs", Tested("shop.rs", LIST_TEST)),
    (
        "status_panel.rs",
        MayCover(
            SHORT_WINDOW,
            "a page has no paging, so a cut row is lost",
            "status_panel.rs",
            MAY_COVER_TEST,
        ),
    ),
    (
        "status_sidebar.rs",
        MayCover(
            OPENED_ON_PURPOSE,
            "a fixed column of name, vitals, attributes and experience",
            "status_sidebar.rs",
            MAY_COVER_TEST,
        ),
    ),
    // The crystal list stays clear. The Synthesis window may cover the log.
    (
        "synthesis.rs",
        MayCover(
            SHORT_WINDOW,
            "the grid pane and the detail card do not shrink",
            "synthesis.rs",
            MAY_COVER_TEST,
        ),
    ),
    (
        "view_house.rs",
        Tested(
            "view_house.rs",
            "the_panes_stay_clear_of_the_detail_strip_and_the_log",
        ),
    ),
];

/// Screens with their own entry beside the file's: the file, and the
/// decision for the screen.
const SCREENS_THAT_MAY_COVER: &[(&str, Clearance)] = &[(
    "auction.rs",
    MayCover(
        OPENED_ON_PURPOSE,
        "the price lines and item card are bounded, and the player opens them",
        "auction/tests.rs",
        "the_history_screen_is_clear_of_the_log_or_may_cover_it",
    ),
)];

/// The smallest UI Scale at which the recorded decision lets `file`'s window,
/// or its screen with its own entry, cover the log on a 720-line window.
pub(super) fn may_cover_from(file: &str) -> f32 {
    SCREENS_THAT_MAY_COVER
        .iter()
        .chain(WINDOWS)
        .find_map(|(name, clearance)| match clearance {
            MayCover(from, ..) if *name == file => Some(*from),
            _ => None,
        })
        .unwrap_or_else(|| panic!("{file} has no decision to cover the log"))
}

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
fn every_left_stack_window_has_a_clearance_test() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/hud");
    let mut found = Vec::new();
    placing_files(&root, &root, &mut found);
    found.sort();
    let mut listed: Vec<&str> = WINDOWS.iter().map(|(file, _)| *file).collect();
    listed.sort_unstable();
    assert_eq!(found, listed);
    for (file, clearance) in WINDOWS.iter().chain(SCREENS_THAT_MAY_COVER) {
        match clearance {
            Tested(test_file, test) => {
                let source = std::fs::read_to_string(root.join(test_file)).expect(test_file);
                assert!(source.contains(&format!("fn {test}(")), "{file}: {test}");
            }
            MayCover(from, reason, test_file, test) => {
                assert!([SHORT_WINDOW, OPENED_ON_PURPOSE].contains(from), "{file}");
                assert!(!reason.is_empty(), "{file}");
                let source = std::fs::read_to_string(root.join(test_file)).expect(test_file);
                assert!(source.contains(&format!("fn {test}(")), "{file}: {test}");
            }
        }
    }
}
