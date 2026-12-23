//! `<call>` tokens in party chat. A received line arrives as
//! [`ViewerEvent::PartyCallCue`]; the player's own line is the echo the client
//! adds to the log, so it is read from the local lines. [`CallTagPlugin`]
//! publishes both as [`CallTagReceived`]; the call sound and the controller
//! pulse consume it.

use bevy::prelude::*;

use kuluu_render_core::audio_state::{SfxEvent, SystemSfxTable};
use kuluu_render_core::snapshot::{EventLog, SceneState};
use kuluu_render_effects::audio::AudioSet;
use kuluu_snapshot::{ChatChannel, PartyCallKind, ViewerEvent};

/// One party line's first call token.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct CallTagReceived {
    pub variant: u8,
    pub kind: PartyCallKind,
    /// The sending character's name, or `None` for the player's own line.
    pub sender: Option<String>,
}

/// Systems that publish [`CallTagReceived`].
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct CallTagSet;

/// Where the last frame stopped reading each source.
#[derive(Resource, Debug, Default)]
struct PartyCallCursor {
    events: u64,
    local_lines: u64,
}

fn read_call_tags(
    events: Res<EventLog>,
    scene: Res<SceneState>,
    mut cursor: ResMut<PartyCallCursor>,
    mut writer: MessageWriter<CallTagReceived>,
) {
    for (index, event) in events.recent_with_index() {
        if index < cursor.events {
            continue;
        }
        if let ViewerEvent::PartyCallCue {
            variant,
            kind,
            sender,
        } = event
        {
            writer.write(CallTagReceived {
                variant: *variant,
                kind: *kind,
                sender: Some(sender.clone()),
            });
        }
    }
    cursor.events = events.pushed_total;

    let pushed = scene.local_toasts_pushed;
    let new = usize::try_from(pushed.saturating_sub(cursor.local_lines)).unwrap_or(usize::MAX);
    cursor.local_lines = pushed;
    // A party line with no other member reaches no party.
    if scene.snapshot.party.len() > 1 {
        let first = scene.local_toasts.len().saturating_sub(new);
        writer.write_batch(
            scene.local_toasts[first..]
                .iter()
                .filter(|line| line.channel == ChatChannel::Party)
                .filter_map(|line| kuluu_snapshot::party_call_token(&line.text))
                .map(|(variant, kind)| CallTagReceived {
                    variant,
                    kind,
                    sender: None,
                }),
        );
    }
}

fn fire_party_call_sfx(
    table: Res<SystemSfxTable>,
    mut tags: MessageReader<CallTagReceived>,
    mut writer: MessageWriter<SfxEvent>,
) {
    let Some(base) = table.party_call else {
        tags.clear();
        return;
    };
    for tag in tags.read() {
        writer.write(SfxEvent::new(base + u32::from(tag.variant)));
    }
}

/// Publishes the call tokens of party chat lines.
pub struct CallTagPlugin;

impl Plugin for CallTagPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<CallTagReceived>()
            .init_resource::<PartyCallCursor>()
            .add_systems(Update, read_call_tags.in_set(CallTagSet));
    }
}

/// Plays the call sound of party chat lines. Without it the lines stay as
/// text and every other sound is unchanged.
pub struct ChatCallAudioPlugin;

impl Plugin for ChatCallAudioPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<CallTagPlugin>() {
            app.add_plugins(CallTagPlugin);
        }
        app.add_systems(
            Update,
            fire_party_call_sfx
                .in_set(AudioSet::Produce)
                .after(CallTagSet),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render_core::snapshot::debug_chat_line;
    use kuluu_snapshot::PartyMember;

    fn app() -> App {
        let mut app = App::new();
        app.add_message::<SfxEvent>()
            .insert_resource(SystemSfxTable::reference_baseline())
            .init_resource::<EventLog>()
            .init_resource::<SceneState>()
            .add_plugins(ChatCallAudioPlugin);
        app
    }

    fn member(id: u32) -> PartyMember {
        PartyMember {
            id,
            act_index: 0,
            name: None,
            hp: 0,
            mp: 0,
            tp: 0,
            hp_pct: 0,
            mp_pct: 0,
            zone_no: 0,
            main_job: 0,
            main_job_lv: 0,
            sub_job: 0,
            sub_job_lv: 0,
            is_party_leader: false,
            is_alliance_leader: false,
            party_no: 0,
            is_level_sync: false,
            in_mog_house: false,
        }
    }

    fn played(app: &mut App) -> Vec<u32> {
        app.update();
        app.world_mut()
            .resource_mut::<Messages<SfxEvent>>()
            .drain()
            .map(|event| event.se_id)
            .collect()
    }

    fn own_line(app: &mut App, channel: ChatChannel, text: &str) {
        let mut line = debug_chat_line(text.into());
        line.channel = channel;
        line.sender = "Self".into();
        app.world_mut()
            .resource_mut::<SceneState>()
            .push_local_toast(line);
    }

    #[test]
    fn a_received_cue_and_an_own_party_line_each_sound_once() {
        let mut app = app();
        app.world_mut().resource_mut::<SceneState>().snapshot.party = vec![member(1), member(2)];
        app.world_mut()
            .resource_mut::<EventLog>()
            .push(ViewerEvent::PartyCallCue {
                variant: 3,
                kind: PartyCallKind::Call,
                sender: "Other".into(),
            });
        own_line(&mut app, ChatChannel::Party, "hi <call21>");
        own_line(&mut app, ChatChannel::Say, "<call5>");
        own_line(&mut app, ChatChannel::Linkshell, "<call5>");
        assert_eq!(played(&mut app), [20, 38]);
        assert!(played(&mut app).is_empty());
    }

    #[test]
    fn a_party_line_alone_is_silent() {
        let mut app = app();
        own_line(&mut app, ChatChannel::Party, "<call>");
        assert!(played(&mut app).is_empty());
    }
}
