//! Keeps the Map window closed while the player stands on a lift deck.
//!
//! The reference prints `You cannot view maps while riding on elevators.` and leaves the main
//! menu as it was, both while the deck moves and while it rests
//! (docs/transport-paired-observations-survey-b64a-w46-20261227.json). That record covers the
//! main menu row; every other way to open the window is refused alike here, which the reference
//! has not been observed to do.

use bevy::prelude::*;
use kuluu_render::elevators::ZoneElevators;
use kuluu_render::hud::map_screen::{map_open, MapScreenState};
use kuluu_render::input_mode::InputMode;
use kuluu_render::minimap::retail::MapOwnershipSet;
use kuluu_render::SceneState;

use super::command_feedback::{CommandFeedbackEmitted, CommandFeedbackSet};
use super::command_surface::{error_message, CommandFeedback, MessageResource};

/// Closes the Map window again on the frame it opens on a lift deck, and prints the refusal. An
/// event's own map stays open, and so does a window that was open before the player boarded.
fn refuse_map_on_lift(
    mut mode: ResMut<InputMode>,
    lifts: Res<ZoneElevators>,
    map_state: Res<MapScreenState>,
    scene: Res<SceneState>,
    mut feedback: MessageWriter<CommandFeedbackEmitted>,
    mut was_open: Local<bool>,
) {
    let open = map_open(&mode);
    let opened = open && !*was_open;
    *was_open = open;
    let feet = scene.snapshot.self_pos.pos;
    if !opened || map_state.event_view || !lifts.in_shaft([feet.x, feet.y, feet.z]) {
        return;
    }
    let returned = match &mut *mode {
        InputMode::Menu(stack) => stack.pop(),
        _ => false,
    };
    if !returned {
        *mode = InputMode::World;
    }
    *was_open = false;
    feedback.write(CommandFeedbackEmitted(CommandFeedback::game_message(
        MessageResource::Errors,
        error_message::MAP_ON_ELEVATOR,
    )));
}

/// Owns the refusal. Without it the Map window opens on a lift as anywhere else.
pub struct LiftMapRefusalPlugin;

impl Plugin for LiftMapRefusalPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            refuse_map_on_lift
                .after(super::text_input::text_input_system)
                .after(super::text_input::mouse_nav_dispatch_system)
                .before(MapOwnershipSet)
                .before(CommandFeedbackSet)
                .run_if(resource_exists::<ZoneElevators>)
                .run_if(resource_exists::<MapScreenState>)
                .run_if(resource_exists::<SceneState>),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffxi_dat::zone_interaction::ZoneInteraction;
    use kuluu_render::elevators::{Shaft, ShaftDir};
    use kuluu_render::input_mode::{MenuKind, MenuStack};

    const SHAFT: [u8; 4] = *b"@3x0";
    const DECK: f32 = -12.0;

    fn app(self_z: f32) -> App {
        let mut lifts = ZoneElevators::default();
        lifts.insert_shaft(Shaft {
            rect: ZoneInteraction {
                position: [0.0, -10.0, 0.0],
                rect_class: 0,
                orientation: [0.0; 3],
                size: [4.0, 40.0, 4.0],
                source_id: ffxi_dat::datid::DatId(SHAFT),
                dest_id: None,
                param: 0,
                terrain_flags: 0,
                map_id: 0,
                elevator_bottom_y: 0.0,
                elevator_top_y: DECK,
            },
            dir: ShaftDir::default(),
        });
        lifts.set_height(u32::from_le_bytes(SHAFT), DECK);
        let mut scene = SceneState::default();
        scene.snapshot.self_pos.pos.z = self_z;
        let mut app = App::new();
        app.add_message::<CommandFeedbackEmitted>()
            .insert_resource(InputMode::default())
            .init_resource::<MapScreenState>()
            .insert_resource(lifts)
            .insert_resource(scene)
            .add_plugins(LiftMapRefusalPlugin);
        app
    }

    fn open(app: &mut App, mut stack: MenuStack) -> Vec<CommandFeedback> {
        if !stack
            .current()
            .is_some_and(|level| level.kind == MenuKind::Map)
        {
            stack.push(MenuKind::Map);
        }
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(stack);
        app.update();
        app.world_mut()
            .resource_mut::<Messages<CommandFeedbackEmitted>>()
            .drain()
            .map(|message| message.0)
            .collect()
    }

    fn refusal() -> CommandFeedback {
        CommandFeedback::game_message(MessageResource::Errors, 97)
    }

    #[test]
    fn a_rider_gets_the_refusal_and_keeps_the_main_menu_each_time() {
        let mut app = app(DECK);
        for _ in 0..2 {
            assert_eq!(open(&mut app, MenuStack::root()), [refusal()]);
            assert!(
                matches!(app.world().resource::<InputMode>(), InputMode::Menu(stack)
                    if stack.current().is_some_and(|level| level.kind == MenuKind::Root))
            );
        }
    }

    #[test]
    fn a_map_with_no_menu_behind_it_returns_to_the_world() {
        let mut app = app(DECK);
        assert_eq!(
            open(&mut app, MenuStack::direct(MenuKind::Map)),
            [refusal()]
        );
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::World
        ));
    }

    #[test]
    fn the_map_opens_off_the_deck_and_in_an_event() {
        let mut beside = app(0.0);
        assert!(open(&mut beside, MenuStack::root()).is_empty());
        assert!(map_open(beside.world().resource::<InputMode>()));

        let mut event = app(DECK);
        event
            .world_mut()
            .resource_mut::<MapScreenState>()
            .event_view = true;
        assert!(open(&mut event, MenuStack::root()).is_empty());
        assert!(map_open(event.world().resource::<InputMode>()));
    }
}
