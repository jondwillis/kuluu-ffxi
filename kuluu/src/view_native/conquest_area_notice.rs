//! Tells the player when the Conquest map opens in an area outside conquest.
//!
//! The reference prints `Current area is not subject to conquest.` in chat
//! mode 123 as Region Info > Conquest opens in Al Taieu, and prints nothing
//! in Southern San d'Oria (kuluu-next-zdd.23.14). Kuluu words one rule: an
//! area is subject to conquest when the Conquest map holds a marker for the
//! zone. Other non-conquest zones stay unobserved.

use bevy::prelude::*;
use kuluu_render::hud::conquest_map::ConquestMapContent;
use kuluu_render::hud::conquest_presenter::map_open;
use kuluu_render::input_mode::InputMode;
use kuluu_render::ui_element_atlas::UiElementDatRoot;
use kuluu_render::SceneState;

use super::command_feedback::{CommandFeedbackEmitted, CommandFeedbackSet};
use super::command_surface::{error_message, CommandFeedback, MessageResource};

/// Emits the notice on the frame the map opens outside conquest, once per opening.
fn announce_non_conquest_area(
    mode: Res<InputMode>,
    scene: Res<SceneState>,
    source: Option<Res<UiElementDatRoot>>,
    mut content: ResMut<ConquestMapContent>,
    mut feedback: MessageWriter<CommandFeedbackEmitted>,
    mut was_open: Local<bool>,
) {
    let open = map_open(&mode);
    let opened = open && !*was_open;
    if !open {
        *was_open = false;
        return;
    }
    if !opened {
        return;
    }
    let root = source.and_then(|source| source.0.clone());
    let zone = scene.snapshot.zone_id;
    let Some(subject) = zone.zip(root.as_ref()).and_then(|(zone, root)| {
        content
            .locations(Some(root))
            .map(|locations| locations.marker_for_zone(zone).is_some())
    }) else {
        // Zone or map data is not ready: try again next frame.
        return;
    };
    *was_open = true;
    if !subject {
        feedback.write(CommandFeedbackEmitted(CommandFeedback::game_message(
            MessageResource::Errors,
            error_message::NOT_SUBJECT_TO_CONQUEST,
        )));
    }
}

/// Owns the non-conquest notice. Without it the Conquest map still opens.
pub struct ConquestAreaNoticePlugin;

impl Plugin for ConquestAreaNoticePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            announce_non_conquest_area
                .before(CommandFeedbackSet)
                .run_if(resource_exists::<InputMode>)
                .run_if(resource_exists::<SceneState>)
                .run_if(resource_exists::<ConquestMapContent>),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render::hud::conquest_map::CONQUEST_PAGE;
    use kuluu_render::hud::menu_navigation::MenuRoute;
    use kuluu_render::input_mode::{MenuKind, MenuStack};
    use std::sync::Arc;

    fn app(zone: u16) -> Option<App> {
        let root = Arc::new(ffxi_dat::archive::open_test_install()?);
        if ConquestMapContent::default()
            .locations(Some(&root))
            .is_none()
        {
            eprintln!("SKIP: this install has no conquest region table");
            return None;
        }
        let mut app = App::new();
        app.add_message::<CommandFeedbackEmitted>()
            .insert_resource(InputMode::default())
            .insert_resource(SceneState::default())
            .init_resource::<ConquestMapContent>()
            .insert_resource(UiElementDatRoot(Some(root)))
            .add_plugins(ConquestAreaNoticePlugin);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .zone_id = Some(zone);
        Some(app)
    }

    fn set_open(app: &mut App, open: bool) {
        let mut stack = MenuStack::root();
        if open {
            stack.push(MenuKind::Provided {
                route: MenuRoute::RegionInfo,
                page: CONQUEST_PAGE,
            });
        }
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(stack);
    }

    fn emitted(app: &mut App) -> usize {
        app.world_mut()
            .resource_mut::<Messages<CommandFeedbackEmitted>>()
            .drain()
            .count()
    }

    #[test]
    fn a_zone_outside_conquest_prints_once_per_opening() {
        let Some(mut app) = app(33) else { return };
        app.update();
        assert_eq!(emitted(&mut app), 0, "map closed");
        set_open(&mut app, true);
        app.update();
        app.update();
        assert_eq!(emitted(&mut app), 1);
        set_open(&mut app, false);
        app.update();
        set_open(&mut app, true);
        app.update();
        assert_eq!(emitted(&mut app), 1, "reopening prints again");
    }

    #[test]
    fn conquest_zones_print_nothing() {
        for zone in [100, 232, 230, 235] {
            let Some(mut app) = app(zone) else { return };
            set_open(&mut app, true);
            app.update();
            assert_eq!(emitted(&mut app), 0, "zone {zone}");
        }
    }
}
