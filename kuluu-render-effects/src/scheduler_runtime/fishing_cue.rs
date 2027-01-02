//! The bite cue of a fishing fight (docs/fishing-packet-state-observations.md, Fight music and
//! cue). When bit 1 of the s2c 0x115 flag byte is set, the reference runs routine `main` of
//! effect resource `0x389` on the player.

use super::*;

/// The flag byte bit that asks for the cue.
#[cfg(not(target_arch = "wasm32"))]
const CUE_FLAG: u8 = 0x02;

/// Effect resource `0x389` in the spell effect table. Its file holds `main` and sound 41014,
/// the sound the reference opens when the cue plays.
#[cfg(not(target_arch = "wasm32"))]
const CUE_FILE_ID: u32 = ffxi_vocab::action_anim::SPELL_FILE_TABLE_OFFSET + 0x389;

/// Starts the bite cue on each fight whose flag byte asks for it. Needs
/// [`SchedulerRuntimePlugin`], which owns the routine cache. The wasm build has no routine
/// cache, so there the plugin does nothing.
pub struct FishingCuePlugin;

impl Plugin for FishingCuePlugin {
    fn build(&self, app: &mut App) {
        #[cfg(not(target_arch = "wasm32"))]
        app.add_systems(
            Update,
            dispatch_fishing_cue
                .after(dispatch_level_up)
                .before(dispatch_cutscene_motion),
        );
        #[cfg(target_arch = "wasm32")]
        let _ = app;
    }
}

/// Whether this frame's flag byte starts a cue: a fight that was not there last frame and that
/// has the cue bit.
#[cfg(not(target_arch = "wasm32"))]
fn cue_starts(had_fight: &mut bool, fight_flags: Option<u8>) -> bool {
    let starts = fight_flags.is_some_and(|flags| !*had_fight && flags & CUE_FLAG != 0);
    *had_fight = fight_flags.is_some();
    starts
}

#[cfg(not(target_arch = "wasm32"))]
fn dispatch_fishing_cue(
    scene: Res<kuluu_render_core::snapshot::SceneState>,
    mut had_fight: Local<bool>,
    cache: Option<ResMut<ActionDatCache>>,
) {
    let snap = &scene.snapshot;
    if !cue_starts(
        &mut had_fight,
        snap.self_fishing.and_then(|f| f.fight_flags),
    ) {
        return;
    }
    if let Some((mut cache, self_id)) = cache.zip(snap.self_char_id) {
        cache.start_file_routine(CUE_FILE_ID, self_id, *b"main");
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[test]
    fn the_cue_starts_once_for_a_fight_with_bit_1() {
        let mut had_fight = false;
        assert!(!cue_starts(&mut had_fight, None));
        assert!(cue_starts(&mut had_fight, Some(2)));
        assert!(!cue_starts(&mut had_fight, Some(2)), "same fight");
        assert!(!cue_starts(&mut had_fight, None));
        for flags in [0, 1] {
            assert!(!cue_starts(&mut had_fight, Some(flags)));
            assert!(!cue_starts(&mut had_fight, None));
        }
        assert!(cue_starts(&mut had_fight, Some(3)));
    }

    #[test]
    fn the_cue_file_is_spell_effect_905() {
        assert_eq!(CUE_FILE_ID, 3705);
    }
}
