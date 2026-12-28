use super::tests::{help_texts, ordinary_help_fixture};
use super::*;

#[test]
fn the_dismount_question_hides_the_bar() {
    let mut app = ordinary_help_fixture();
    app.update();
    app.insert_resource(InputMode::Menu(
        kuluu_render_ui::input_mode::MenuStack::direct(MenuKind::Provided {
            route: crate::hud::menu_navigation::MenuRoute::WorldCommands,
            page: crate::hud::world_commands::DISMOUNT_CONFIRM,
        }),
    ));
    app.update();
    let world = app.world_mut();
    let bar = world
        .query_filtered::<&Node, With<MenuHelpBar>>()
        .single(world)
        .unwrap();
    assert_eq!(bar.display, Display::None);
}

#[test]
fn the_communication_bar_follows_the_highlighted_row() {
    let mut app = ordinary_help_fixture();
    app.insert_resource(InputMode::Menu(
        kuluu_render_ui::input_mode::MenuStack::direct(MenuKind::Communication),
    ));
    app.update();
    app.update();
    let texts = help_texts(app.world_mut());
    assert!(texts.iter().any(|t| t == "Emote List"), "{texts:?}");
    assert!(
        texts.iter().any(|t| t == "Display the Emote List."),
        "{texts:?}"
    );
}
