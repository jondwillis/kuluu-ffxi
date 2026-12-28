//! What running event scripts read of the music player.

use bevy::prelude::*;
use ffxi_vocab::music_readout::{MusicReadout, MusicState};

use super::{BgmSlots, TITLE_SLOT};

/// The music player state that running event scripts read.
#[derive(Resource, Clone, Debug, Default)]
pub struct EventMusicReadout(pub MusicReadout);

/// Publishes the selected song for the event VM. A muted song counts: the
/// reference streams it.
pub fn publish_music_readout_system(slots: Res<BgmSlots>, readout: Option<Res<EventMusicReadout>>) {
    let Some(readout) = readout else {
        return;
    };
    let selected = slots.active.filter(|&(slot, _)| slot != TITLE_SLOT);
    readout.0.publish(MusicState {
        playing: selected.is_some() && selected != slots.stream.failed && !slots.stream_ran_out(),
        slot: selected.map(|(slot, _)| slot),
        track: selected.map(|(_, track)| track),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_music_readout_names_the_selected_song_and_slot() {
        let mut app = App::new();
        let readout = EventMusicReadout::default();
        app.insert_resource(readout.clone())
            .insert_resource(BgmSlots {
                active: Some((2, 101)),
                ..Default::default()
            })
            .add_systems(Update, publish_music_readout_system);
        app.update();
        assert_eq!(
            readout.0.state(),
            Some(MusicState {
                playing: true,
                slot: Some(2),
                track: Some(101),
            })
        );
        app.world_mut().resource_mut::<BgmSlots>().stream.failed = Some((2, 101));
        app.update();
        assert!(
            !readout.0.state().unwrap().playing,
            "the song never started"
        );
        {
            let mut slots = app.world_mut().resource_mut::<BgmSlots>();
            slots.stream.failed = None;
            slots.bgm_end = Some(4);
            slots.bgm_cursor = Some(std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(4)));
        }
        app.update();
        assert!(!readout.0.state().unwrap().playing, "the song ran out");
        app.world_mut().resource_mut::<BgmSlots>().active = Some((TITLE_SLOT, 10));
        app.update();
        assert_eq!(readout.0.state(), Some(MusicState::default()));
    }
}
