use super::*;
use kuluu_render_ui::input_mode::{ChatBuffer, MenuStack};

fn bar_app() -> App {
    let mut app = App::new();
    app.init_resource::<Time<Real>>()
        .init_resource::<InputMode>()
        .init_resource::<DynamicMenu>()
        .init_resource::<kuluu_render_core::snapshot::SceneState>()
        .init_resource::<crate::hud::item_screen::ItemScreenContainer>()
        .init_resource::<ItemMenuFocus>()
        .init_resource::<crate::hud::check_view::CheckTarget>()
        .init_resource::<crate::hud::auction::AuctionScreenState>()
        .init_resource::<crate::hud::auction::AuctionSellInventory>()
        .init_resource::<crate::hud::shop::ShopScreenState>()
        .add_plugins(MenuHelpBarPlugin::new(Startup));
    app
}

/// The bar's display, title and help line.
fn texts(app: &mut App) -> (Display, String, String) {
    let world = app.world_mut();
    let shown = world
        .query_filtered::<&Node, With<MenuHelpBar>>()
        .single(world)
        .unwrap()
        .display;
    let title = world
        .query_filtered::<&Text, With<MenuHelpTitle>>()
        .single(world)
        .unwrap()
        .0
        .clone();
    let hint = world
        .query_filtered::<&Text, With<MenuHelpHint>>()
        .single(world)
        .unwrap()
        .0
        .clone();
    (shown, title, hint)
}

#[test]
fn the_full_screen_log_opens_with_an_empty_bar() {
    let mut app = bar_app();
    let mut log = kuluu_render_ui::input_mode::PassiveCursorState::fresh_chat();
    app.insert_resource(InputMode::PassiveCursor(log));
    app.update();
    assert_eq!(texts(&mut app).1, crate::hud::log_view::LOG_WINDOW_TITLE);

    log.chat_expanded = true;
    app.insert_resource(InputMode::PassiveCursor(log));
    app.update();
    assert_eq!(
        texts(&mut app),
        (Display::Flex, String::new(), String::new())
    );
}

#[test]
fn the_link_menu_titles_the_bar_and_helps_its_row() {
    let mut app = bar_app();
    let mut log = kuluu_render_ui::input_mode::PassiveCursorState::fresh_chat();
    log.chat_expanded = true;
    log.link_menu = Some(crate::hud::link_menu::ROW_TELL);
    let empty = (Display::Flex, String::new(), String::new());
    let link = |hint: &str| (Display::Flex, "Link".to_string(), hint.to_string());

    app.insert_resource(InputMode::PassiveCursor(log));
    app.update();
    assert_eq!(
        texts(&mut app),
        link("Chat with selected character privately using \"Tell.\"")
    );

    app.insert_resource(crate::hud::status_text::StatusText {
        help: crate::hud::status_text::test_table(&[
            (18, "Table tell line."),
            (954, "Table request line."),
        ]),
        ..Default::default()
    });
    app.update();
    assert_eq!(texts(&mut app), link("Table tell line."));

    log.link_menu = Some(crate::hud::link_menu::ROW_REQUEST);
    app.insert_resource(InputMode::PassiveCursor(log));
    app.update();
    assert_eq!(texts(&mut app), link("Table request line."));

    let mut asking = log;
    asking.link_confirm = Some(kuluu_render_ui::input_mode::LinkConfirm {
        action: ffxi_proto::assist_channel::AssistModeration::Warn,
        yes: false,
    });
    app.insert_resource(InputMode::PassiveCursor(asking));
    app.update();
    assert_eq!(texts(&mut app), empty);

    log.link_menu = None;
    app.insert_resource(InputMode::PassiveCursor(log));
    app.update();
    assert_eq!(texts(&mut app), empty);
}

#[test]
fn a_chat_line_over_a_list_window_empties_the_bar_until_it_closes() {
    let mut app = bar_app();
    for kind in [MenuKind::Items, MenuKind::Status] {
        let window = InputMode::Menu(MenuStack::direct(kind));
        app.insert_resource(window.clone());
        app.update();
        let open = texts(&mut app);
        assert!(!open.2.is_empty(), "{kind:?}");

        let mut line = ChatBuffer::from_world();
        line.under_menu = Some(Box::new(window.clone()));
        app.insert_resource(InputMode::Chat(line));
        app.update();
        assert_eq!(
            texts(&mut app),
            (Display::Flex, String::new(), String::new()),
            "{kind:?}"
        );

        app.insert_resource(window);
        app.update();
        assert_eq!(texts(&mut app), open, "{kind:?}");
    }
}
