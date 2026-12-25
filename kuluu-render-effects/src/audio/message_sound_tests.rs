//! The sound that a shown message's cue requests.

use super::*;

#[test]
fn message_sound_event_requests_the_sound_it_names() {
    let mut app = App::new();
    app.add_message::<SfxEvent>()
        .init_resource::<EventLog>()
        .insert_resource(SystemSfxTable::default())
        .init_resource::<SystemSfxCursor>()
        .add_systems(Update, fire_system_sfx_events);
    app.world_mut()
        .resource_mut::<EventLog>()
        .push(ViewerEvent::MessageSound { se_id: 7009 });
    app.update();

    let world = app.world_mut();
    let mut reg = bevy::ecs::system::SystemState::<MessageReader<SfxEvent>>::new(world);
    let mut reader = reg
        .get_mut(world)
        .expect("SfxEvent MessageReader param valid");
    let sent: Vec<u32> = reader.read().map(|ev| ev.se_id).collect();
    assert_eq!(sent, [7009]);
}
