use bevy::prelude::*;

use super::tests::{help_texts, ordinary_help_fixture};
use super::{InputMode, MenuHelpCapacity, MenuHelpCounter, MenuHelpCounterGroup};

#[test]
fn a_mog_house_list_count_stacks_beside_the_safe_name() {
    let mut app = ordinary_help_fixture();
    app.insert_resource(crate::hud::mog_house_menu::MogHouseMenuHelp(
        Some(("Mog Safe".into(), "Select an item.".into())),
        Some((9, 50)),
    ))
    .insert_resource(InputMode::Dialog(Default::default()));
    app.update();
    let world = app.world_mut();
    let text = |world: &mut World, counter: bool| {
        if counter {
            world
                .query_filtered::<&Text, With<MenuHelpCounter>>()
                .single(world)
                .map(|text| text.0.clone())
        } else {
            world
                .query_filtered::<&Text, With<MenuHelpCapacity>>()
                .single(world)
                .map(|text| text.0.clone())
        }
        .unwrap()
    };
    assert_eq!(text(world, true), "9");
    assert_eq!(text(world, false), "/50");
    assert!(help_texts(world).contains(&"Mog Safe".to_string()));
    let group = world
        .query_filtered::<&Node, With<MenuHelpCounterGroup>>()
        .single(world)
        .unwrap();
    assert_eq!(group.display, Display::Flex);
}
