//! The alert sound of an inbound party invitation. The session sends
//! [`ViewerEvent::PartyInvitationCue`] for a party invitation only; an alliance
//! invitation is silent in the reference.

use bevy::prelude::*;

use kuluu_render_core::audio_state::{party_invitation_sound, SfxEvent};
use kuluu_render_core::config_values::{ConfigFieldValues, ConfigKey};
use kuluu_render_core::snapshot::EventLog;
use kuluu_render_effects::audio::AudioSet;
use kuluu_snapshot::ViewerEvent;

/// Plays the Alarm Type sound once for each invitation.
pub struct PartyInvitationSoundPlugin;

impl Plugin for PartyInvitationSoundPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ConfigFieldValues>()
            .add_message::<SfxEvent>()
            .add_systems(Update, fire_party_invitation_sfx.in_set(AudioSet::Produce));
    }
}

fn fire_party_invitation_sfx(
    events: Res<EventLog>,
    values: Res<ConfigFieldValues>,
    mut read: Local<u64>,
    mut writer: MessageWriter<SfxEvent>,
) {
    for (index, event) in events.recent_with_index() {
        if index < *read || !matches!(event, ViewerEvent::PartyInvitationCue) {
            continue;
        }
        let choice = values.get_or(ConfigKey::PARTY_INVITATION_SOUND, 0);
        if let Some(se_id) = party_invitation_sound(choice) {
            writer.write(SfxEvent::new(se_id));
        }
    }
    *read = events.pushed_total;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn played(app: &mut App) -> Vec<u32> {
        app.world_mut()
            .resource_mut::<Messages<SfxEvent>>()
            .drain()
            .map(|event| event.se_id)
            .collect()
    }

    #[test]
    fn an_invitation_plays_the_chosen_sound_once_and_off_is_silent() {
        let mut app = App::new();
        app.init_resource::<EventLog>()
            .add_plugins(PartyInvitationSoundPlugin);
        let invite = |app: &mut App| {
            app.world_mut()
                .resource_mut::<EventLog>()
                .push(ViewerEvent::PartyInvitationCue);
            app.update();
        };
        invite(&mut app);
        assert!(played(&mut app).is_empty());
        for (choice, se_id) in [(1, 27), (4, 34), (7, 22)] {
            app.world_mut()
                .resource_mut::<ConfigFieldValues>()
                .set(ConfigKey::PARTY_INVITATION_SOUND, choice);
            invite(&mut app);
            assert_eq!(played(&mut app), [se_id]);
            app.update();
            assert!(played(&mut app).is_empty());
        }
    }
}
