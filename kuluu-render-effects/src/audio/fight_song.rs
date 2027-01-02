//! The fight song of a fishing fight (docs/fishing-packet-state-observations.md, Fight music and
//! cue).

use super::*;
use ffxi_proto::decode::animation::{FISHING_FISH, FISHING_FISH_OLD};

/// The fishing slot's tracks, picked by bit 0 of the s2c 0x115 flag byte.
const FIGHT_SONGS: [u16; 2] = [129, 136];

/// Whether the reference's fishing music branch is open. It tests the own status byte and not a
/// status icon: a hooked fish, not the hook wait or the result that follows.
pub(super) fn fishing_branch(snap: &kuluu_snapshot::SceneSnapshot) -> bool {
    snap.received_self_server_status
        .is_some_and(|status| matches!(status, FISHING_FISH | FISHING_FISH_OLD))
}

/// Writes the fishing slot when a fight starts. The track stays in the slot after the fight, and
/// a zone change clears it with the other slots.
pub fn write_fight_song_system(
    scene: Res<kuluu_render_core::snapshot::SceneState>,
    mut had_fight: Local<bool>,
    mut slots: ResMut<BgmSlots>,
) {
    let flags = scene.snapshot.self_fishing.and_then(|f| f.fight_flags);
    if let Some(flags) = flags.filter(|_| !*had_fight) {
        slots.tracks[FISHING_SLOT as usize] = Some(FIGHT_SONGS[usize::from(flags & 1)]);
    }
    *had_fight = flags.is_some();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fight_start_writes_the_song_of_its_flag_bit_once() {
        let mut app = App::new();
        app.init_resource::<kuluu_render_core::snapshot::SceneState>()
            .init_resource::<BgmSlots>()
            .add_systems(Update, write_fight_song_system);
        let set = |app: &mut App, fight_flags: Option<u8>| {
            app.world_mut()
                .resource_mut::<kuluu_render_core::snapshot::SceneState>()
                .snapshot
                .self_fishing = Some(kuluu_snapshot::SelfFishing {
                phase: 1,
                fish_max: 0,
                fish_hp: 0,
                arrow: None,
                size: None,
                fight_flags,
            });
            app.update();
        };
        let track = |app: &App| app.world().resource::<BgmSlots>().tracks[FISHING_SLOT as usize];
        set(&mut app, None);
        assert_eq!(track(&app), None);
        for (flags, song) in [(0, 129), (1, 136), (2, 129), (3, 136)] {
            set(&mut app, None);
            set(&mut app, Some(flags));
            assert_eq!(track(&app), Some(song), "flag byte {flags}");
        }
        app.world_mut().resource_mut::<BgmSlots>().tracks[FISHING_SLOT as usize] = Some(88);
        set(&mut app, Some(3));
        assert_eq!(track(&app), Some(88), "the same fight does not write again");
    }

    #[test]
    fn only_a_hooked_status_selects_the_fishing_slot() {
        let mut app = App::new();
        app.init_resource::<kuluu_render_core::snapshot::SceneState>()
            .init_resource::<BgmPlaybackState>()
            .init_resource::<Time>()
            .insert_resource(kuluu_render_core::vana_time::VanaClock::anchored_at_hour(
                12.0,
            ))
            .add_systems(Update, derive_bgm_playback_state);
        let mut fishing_at = |status: u8| {
            app.world_mut()
                .resource_mut::<kuluu_render_core::snapshot::SceneState>()
                .snapshot
                .received_self_server_status = Some(status);
            app.update();
            app.world().resource::<BgmPlaybackState>().fishing
        };
        assert!(fishing_at(FISHING_FISH));
        assert!(fishing_at(FISHING_FISH_OLD));
        // Hook wait 56, release 62 and idle keep the zone track.
        for status in [56, 62, 0] {
            assert!(!fishing_at(status), "status {status}");
        }
    }
}
