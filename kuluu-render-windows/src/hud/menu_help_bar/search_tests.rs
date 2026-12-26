use bevy::prelude::*;
use kuluu_render_ui::input_mode::{InputMode, MenuKind, MenuStack};
use kuluu_render_ui::search_nav::{SearchPickKind, SearchPickNav};

use super::tests::{help_texts, ordinary_help_fixture};

/// docs/reference-search-lists-party-pick-mog-wall-implement-084c-w372-20261225.json
#[test]
fn a_pick_list_titles_the_bar_after_a_send() {
    let mut app = ordinary_help_fixture();
    let mut stack = MenuStack::direct(MenuKind::Search);
    stack.search_pick = Some(SearchPickNav::new(SearchPickKind::Monstrosity));
    app.insert_resource(InputMode::Menu(stack.clone()));
    app.update();
    let texts = help_texts(app.world_mut());
    assert!(texts.contains(&"Search".to_string()), "{texts:?}");

    stack.search_sent = true;
    app.insert_resource(InputMode::Menu(stack));
    app.update();
    let texts = help_texts(app.world_mut());
    assert!(texts.contains(&"Search by Area".to_string()), "{texts:?}");
}

/// docs/search-refine-request-bytes-reference-implement-084c-w484-20261225.json
#[test]
fn a_comment_list_from_the_refine_menu_keeps_the_search_title() {
    let mut app = ordinary_help_fixture();
    let mut stack = MenuStack::direct(MenuKind::Search);
    stack.search_sent = true;
    stack.search_refine = Some(14);
    stack.search_pick = Some(SearchPickNav::new(SearchPickKind::Comment));
    app.insert_resource(InputMode::Menu(stack));
    app.update();
    let texts = help_texts(app.world_mut());
    assert!(texts.contains(&"Search".to_string()), "{texts:?}");
    assert!(!texts.contains(&"Comment Type".to_string()), "{texts:?}");
}
