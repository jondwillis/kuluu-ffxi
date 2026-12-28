//! Keeps the Map window closed while the player is in a lift shaft box.
//!
//! The reference (game 30261102_0) prints `You cannot view maps while riding on elevators.` on
//! the Metalworks west lift and leaves the main menu as it was, both while the deck moves and
//! while it rests. It refuses the main menu row, `/map` and an event's map, anywhere in the
//! shaft box (docs/charts/map-refusal-on-carriers.md). Every other way to open the window
//! is refused alike here, which the reference has not been observed to do.

use bevy::prelude::*;
use kuluu_render::elevators::ZoneElevators;
use kuluu_render::hud::map_screen::{map_open, MapScreenState};
use kuluu_render::input_mode::InputMode;
use kuluu_render::minimap::retail::MapOwnershipSet;
use kuluu_render::SceneState;

use super::command_feedback::{CommandFeedbackEmitted, CommandFeedbackSet};
use super::command_surface::{error_message, CommandFeedback, MessageResource};

/// An event map whose zone argument is this or less skips the elevator test.
const UNTESTED_EVENT_ZONE: i16 = -100;

/// Closes the Map window again on the frame it opens in a lift box, and prints the refusal. A
/// window that was open before the player boarded stays, until an event opens its map in it.
fn refuse_map_on_lift(
    mut mode: ResMut<InputMode>,
    lifts: Res<ZoneElevators>,
    mut map_state: ResMut<MapScreenState>,
    scene: Res<SceneState>,
    mut feedback: MessageWriter<CommandFeedbackEmitted>,
    mut was: Local<(bool, bool)>,
) {
    let open = map_open(&mode);
    let event = open && map_state.event_view;
    let opened = (open && !was.0) || (event && !was.1);
    *was = (open, event);
    let untested = event
        && map_state
            .event_selection
            .is_some_and(|map| map.record.zone_id as i16 <= UNTESTED_EVENT_ZONE);
    let feet = scene.snapshot.self_pos.pos;
    if !opened || untested || !lifts.in_elevator_box([feet.x, feet.y, feet.z]) {
        return;
    }
    if event {
        *mode = InputMode::World;
        map_state.reset();
    }
    let returned = match &mut *mode {
        InputMode::Menu(stack) => stack.pop(),
        _ => false,
    };
    if !returned {
        *mode = InputMode::World;
    }
    *was = (false, false);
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
    use ffxi_dat::main_dll::ZoneMapRecord;
    use ffxi_dat::zone_interaction::ZoneInteraction;
    use kuluu_render::elevators::{Shaft, ShaftDir};
    use kuluu_render::hud::map_screen::EventMapSelection;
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

    fn show_event_map(app: &mut App, zone_argument: i16) {
        let mut map = app.world_mut().resource_mut::<MapScreenState>();
        map.event_selection = Some(EventMapSelection {
            requested_submap: 0,
            record: ZoneMapRecord {
                zone_id: zone_argument as u16,
                sub_zone_id: 0,
                area_index: 0,
                file_id: 5481,
                key_item: None,
                size: 640,
                x_offset: 0,
                y_offset: 0,
            },
        });
        map.enter_event_view();
    }

    #[test]
    fn the_map_opens_beside_the_shaft() {
        let mut beside = app(DECK);
        beside
            .world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_pos
            .pos
            .x = 10.0;
        assert!(open(&mut beside, MenuStack::root()).is_empty());
        assert!(map_open(beside.world().resource::<InputMode>()));
    }

    #[test]
    fn the_box_refuses_with_the_deck_away_or_not_yet_known() {
        let mut away = app(0.0);
        assert_eq!(open(&mut away, MenuStack::root()), [refusal()]);

        let mut unposed = app(0.0);
        unposed
            .world_mut()
            .resource_mut::<ZoneElevators>()
            .heights
            .clear();
        assert_eq!(open(&mut unposed, MenuStack::root()), [refusal()]);
    }

    #[test]
    fn an_event_map_meets_the_same_test_unless_its_zone_argument_is_very_negative() {
        let mut refused = app(DECK);
        show_event_map(&mut refused, -99);
        assert_eq!(open(&mut refused, MenuStack::root()), [refusal()]);
        assert!(matches!(
            refused.world().resource::<InputMode>(),
            InputMode::World
        ));
        assert!(!refused.world().resource::<MapScreenState>().event_view);

        let mut exempt = app(DECK);
        show_event_map(&mut exempt, -100);
        assert!(open(&mut exempt, MenuStack::root()).is_empty());
        assert!(map_open(exempt.world().resource::<InputMode>()));
    }
}
