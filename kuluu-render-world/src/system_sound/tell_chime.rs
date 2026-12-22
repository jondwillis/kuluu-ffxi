//! The chime of an incoming Tell. The reference plays se000040 once for the
//! recipient and nothing for the sender
//! (docs/social-sounds-paired-observations-20261201.json, `B_tell_chime`). The
//! chime option of the Tell row alone decides it; OFF and Hold do not
//! (static reading of 0x10128e20, game 30261102_0).

use bevy::prelude::*;

use kuluu_render_core::audio_state::{SfxEvent, SystemSfxTable};
use kuluu_render_core::config_values::{
    ConfigFieldValues, ConfigKey, STATE_CHIME, TELL_FILTER_INITIAL,
};
use kuluu_render_core::snapshot::EventLog;
use kuluu_render_effects::audio::AudioSet;
use kuluu_snapshot::ViewerEvent;

/// The next event-log index to read.
#[derive(Resource, Debug, Default)]
struct TellChimeCursor(u64);

fn fire_tell_chime(
    events: Res<EventLog>,
    table: Res<SystemSfxTable>,
    config: Option<Res<ConfigFieldValues>>,
    mut cursor: ResMut<TellChimeCursor>,
    mut writer: MessageWriter<SfxEvent>,
) {
    let tells = events
        .recent_with_index()
        .filter(|(i, event)| *i >= cursor.0 && matches!(event, ViewerEvent::TellReceived { .. }))
        .count();
    cursor.0 = events.pushed_total;
    let row = config.map_or(TELL_FILTER_INITIAL, |config| {
        config.get_or(ConfigKey::CHAT_FILTER_TELL, TELL_FILTER_INITIAL)
    });
    let Some(se_id) = table.tell_received.filter(|_| row & STATE_CHIME != 0) else {
        return;
    };
    for _ in 0..tells {
        writer.write(SfxEvent::new(se_id));
    }
}

/// Plays the chime of an incoming Tell. Without it the Tell stays as text and
/// every other sound is unchanged.
pub struct TellChimePlugin;

impl Plugin for TellChimePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<TellChimeCursor>()
            .add_systems(Update, fire_tell_chime.in_set(AudioSet::Produce));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATE_OFF: u16 = 0;
    const STATE_HOLD: u16 = 2;

    fn app() -> App {
        let mut app = App::new();
        app.add_message::<SfxEvent>()
            .insert_resource(SystemSfxTable::reference_baseline())
            .init_resource::<EventLog>()
            .add_plugins(TellChimePlugin);
        app
    }

    fn receive_tell(app: &mut App) -> Vec<u32> {
        app.world_mut()
            .resource_mut::<EventLog>()
            .push(ViewerEvent::TellReceived {
                from: "Other".into(),
                text: "hello".into(),
            });
        played(app)
    }

    fn played(app: &mut App) -> Vec<u32> {
        app.update();
        app.world_mut()
            .resource_mut::<Messages<SfxEvent>>()
            .drain()
            .map(|event| event.se_id)
            .collect()
    }

    #[test]
    fn a_received_tell_chimes_once_by_default() {
        let mut app = app();
        assert_eq!(receive_tell(&mut app), [40]);
        assert!(played(&mut app).is_empty());
    }

    #[test]
    fn only_the_chime_choice_of_the_tell_row_silences_it() {
        let mut app = app();
        for (row, expected) in [
            (STATE_OFF | STATE_CHIME, vec![40]),
            (STATE_HOLD | STATE_CHIME, vec![40]),
            (STATE_OFF, vec![]),
            (STATE_HOLD, vec![]),
        ] {
            let mut values = ConfigFieldValues::default();
            values.set(ConfigKey::CHAT_FILTER_TELL, row);
            app.insert_resource(values);
            assert_eq!(receive_tell(&mut app), expected, "row {row}");
        }
    }
}
