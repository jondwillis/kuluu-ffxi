//! The zone's 2D ambient bed.
//!
//! Observed baseline (pinned reference 4cb22de, game 30261102_0, baseline profile, silent
//! sound log, survey-61fc w18): entering West Ronfaure at 14:22 and at 22:50 starts the
//! looping se001056 both times; Southern San d'Oria starts se001081 at 13:54, 15:10 and
//! 23:00. Both entries used the default zone-in position.
//!
//! Selection is game data. The beds are the 0x3D Seps under the zone's `weat/<type>`
//! container, keyed by their activate time ([`ffxi_dat::weather::select_ambient`]). The
//! zone's place code chooses between the beds inside the container's `indo` child and
//! the beds outside it ([`ffxi_dat::weather::WeatherSet::ambient`]). The place code is
//! flag bit 2 of the collision object under the player
//! ([`kuluu_render_gfx::dat_mzb::MzbCollisionGeometry::place_code_at`]). The reference reads it once
//! per zone entry (FFXiMain VA 0x100144F4, game 30261102_0), so walking does not change it.
//! The West Ronfaure entry point stands on an object with the bit set, which selects the
//! `indo` bed se1056 at every hour.
//!
//! Not reproduced: the reference volume, and a fresh place code when the player re-enters
//! the zone DAT they are already in.

use bevy::prelude::*;

use super::{AudioFade, AudioMuteState, BgmSlots, PcmAudio, SfxCache, WEATHER_FADE_SECS};
use kuluu_render_core::components::InGameEntity;

/// research/XIClient/src/XIClient/source/World/Zone/XiZone.cpp XiZone::SysMove hands the current
/// area's `SoundEffectResource` to `CYySoundElem::SetZoneSound` every frame, and
/// CYySoundElem.cpp CYySoundElem::SetZoneSound (re)plays it at `PAN_CENTER_INDEX` only when the resource
/// changes — a 2D cue at system volume, not a world emitter.
#[derive(Resource, Debug, Default)]
pub struct ZoneAmbientBed {
    /// `(zone DAT file, se id)`. Keyed on the resolved se rather than on the weather
    /// container so the weathers that share a bed (West Ronfaure's suny/clod/mist/fine all
    /// resolve to the same pair) cross-fade the loop onto itself.
    pub playing: Option<(Option<u32>, u32)>,
    pub entity: Option<Entity>,
}

/// The place code latched at entry to the current zone DAT.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ZonePlaceCode {
    /// The zone DAT the code belongs to.
    pub zone_file: Option<u32>,
    /// `None` until the zone's floor has loaded.
    pub place_code: Option<bool>,
}

/// Latches the place code at the zone-in position once the zone's floor has loaded.
pub fn latch_zone_place_code(
    scene_state: Res<kuluu_render_core::snapshot::SceneState>,
    last_zone: Option<Res<kuluu_render_gfx::dat_mzb::LastAutoLoadedZone>>,
    in_flight: Option<Res<kuluu_render_gfx::dat_mzb::LoadMzbInFlight>>,
    collision: Option<Res<kuluu_render_gfx::dat_mzb::MzbCollisionGeometry>>,
    mut latched: ResMut<ZonePlaceCode>,
) {
    let snapshot = &scene_state.snapshot;
    let zone_file = kuluu_render_core::snapshot::effective_zone_file_id(snapshot);
    if latched.zone_file != zone_file {
        *latched = ZonePlaceCode {
            zone_file,
            place_code: None,
        };
    }
    if latched.place_code.is_some() || zone_file.is_none() {
        return;
    }
    let (Some(last_zone), Some(in_flight)) = (last_zone, in_flight) else {
        return;
    };
    if !kuluu_render_gfx::dat_mzb::main_zone_floor_ready(snapshot, &last_zone, &in_flight) {
        return;
    }
    // A zone change clears the entity list, and `self_pos` reads the origin until the
    // player's own entity returns with the zone-in position.
    let self_present = snapshot
        .self_char_id
        .is_some_and(|id| snapshot.entities.iter().any(|e| e.id == id));
    if !self_present {
        return;
    }
    let feet = kuluu_render_core::coords::ffxi_to_bevy(snapshot.drawn_self_pos().pos);
    let place_code = collision.is_some_and(|c| c.place_code_at(feet));
    latched.place_code = Some(place_code);
    info!(
        "audio: zone place code {} at {:?} in DAT {:?}",
        u8::from(place_code),
        snapshot.drawn_self_pos().pos,
        zone_file,
    );
}

/// Resolves the bed for the weather, place code and Vana'diel minute the zone environment
/// is currently sampled at, then cross-fades it in when the se id moves.
pub fn observe_zone_ambient_bed(
    zone_weather: Res<kuluu_render_gfx::weather::ZoneWeather>,
    place: Res<ZonePlaceCode>,
    vana_clock: Res<kuluu_render_core::vana_time::VanaClock>,
    slots: Res<BgmSlots>,
    mute: Res<AudioMuteState>,
    mut cache: ResMut<SfxCache>,
    mut pcm_assets: ResMut<Assets<PcmAudio>>,
    mut bed: ResMut<ZoneAmbientBed>,
    mut pool: ResMut<super::voice_pool::SeVoicePool>,
    mut commands: Commands,
) {
    let sky = kuluu_render_gfx::sun_moon::vana_sky_from_clock(&vana_clock);
    let time_minutes = (sky.hour * 60.0).rem_euclid(1440.0) as u32;
    // A latch from the previous zone DAT must not choose this zone's bed.
    let place_code = place
        .place_code
        .filter(|_| place.zone_file == zone_weather.file_id);
    let cue = place_code
        .filter(|_| !mute.sfx)
        .and_then(|code| {
            ffxi_dat::weather::select_ambient(zone_weather.ambient_cues(code), time_minutes)
        })
        .copied();

    let want = cue.map(|c| (zone_weather.file_id, c.se_id));
    if want == bed.playing && (want.is_none() || bed.entity.is_some()) {
        return;
    }
    bed.playing = want;

    if let Some(e) = bed.entity.take() {
        if let Ok(mut ent) = commands.get_entity(e) {
            ent.insert(AudioFade::fade_out(WEATHER_FADE_SECS).on_effects());
        }
    }

    let Some(cue) = cue else { return };
    let Some(install) = slots.install_root.clone() else {
        return;
    };
    let Some(handle) = cache.handle(&install, &mut pcm_assets, cue.se_id, cue.loops) else {
        return;
    };
    // A refused bed tries again next frame.
    if !pool.claim() {
        return;
    }

    bed.entity = Some(
        commands
            .spawn((
                InGameEntity,
                super::voice_pool::SeVoice,
                AudioPlayer(handle),
                PlaybackSettings::ONCE.with_volume(bevy::audio::Volume::Linear(0.0)),
                AudioFade::fade_in(WEATHER_FADE_SECS).on_effects(),
            ))
            .id(),
    );
    info!(
        "audio: zone ambient bed se={} (activates {:02}:{:02}, loops={}, place code {}) in DAT {:?}",
        cue.se_id,
        cue.time_minutes / 60,
        cue.time_minutes % 60,
        cue.loops,
        u8::from(place_code.unwrap_or(false)),
        zone_weather.file_id,
    );
}

/// The zone ambient bed. `system_sound::AudioPlugins` adds it to the baseline; a profile that
/// omits it keeps music and sound effects.
pub struct ZoneAmbiencePlugin;

impl Plugin for ZoneAmbiencePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ZoneAmbientBed>()
            .init_resource::<ZonePlaceCode>()
            .add_systems(
                Update,
                (
                    latch_zone_place_code,
                    // The launcher backdrop mirrors its flythrough zone into SceneState, so
                    // ZoneWeather is fully loaded at character select; without an in-game
                    // gate the backdrop zone's wind loop plays over the character list.
                    observe_zone_ambient_bed.run_if(kuluu_render_core::view_camera::in_game),
                )
                    .chain()
                    // The bed reads the environment set `sample_zone_weather` selects, so
                    // a zone warp cannot start a loop from the previous zone's cues.
                    .after(kuluu_render_gfx::weather::WeatherSampleSet)
                    .before(super::tick_audio_fades),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn self_entity(id: u32) -> kuluu_snapshot::Entity {
        kuluu_snapshot::Entity {
            id,
            act_index: 1,
            kind: kuluu_snapshot::EntityKind::Pc,
            name: None,
            pos: Default::default(),
            heading: 0,
            hp_pct: Some(100),
            bt_target_id: 0,
            face_target: 0,
            position_update: None,
            claim_id: 0,
            speed: 50,
            speed_base: 50,
            look: None,
            animation: 0,
            animationsub: 0,
            mount: None,
            status: 0,
            char_flags: Default::default(),
            monstrosity: false,
            monster_name: None,
            costume: None,
            name_vis: None,
        }
    }

    // A warp publishes the new zone id before the player's own entity returns. The latch
    // must wait for the entity, or it reads the place code at the origin.
    #[test]
    fn the_latch_waits_for_the_players_own_entity_in_the_new_zone() {
        const SELF_ID: u32 = 12;
        const WEST_RONFAURE: u16 = 100;
        let file_id = ffxi_dat::zone_dat::zone_id_to_mzb_file_id(WEST_RONFAURE);
        let mut block = kuluu_render_gfx::dat_mzb::ground_tests::slab_block(&[(0.0, Vec3::Y)]);
        block.tri_place_code = vec![true, true];

        let mut app = App::new();
        let mut scene = kuluu_render_core::snapshot::SceneState::default();
        scene.snapshot.zone_id = Some(WEST_RONFAURE);
        scene.snapshot.self_char_id = Some(SELF_ID);
        app.insert_resource(scene)
            .insert_resource(kuluu_render_gfx::dat_mzb::LastAutoLoadedZone { file_id })
            .init_resource::<kuluu_render_gfx::dat_mzb::LoadMzbInFlight>()
            .insert_resource(kuluu_render_gfx::dat_mzb::MzbCollisionGeometry::from_block(
                block,
            ))
            .init_resource::<ZonePlaceCode>()
            .add_systems(Update, latch_zone_place_code);

        app.update();
        assert_eq!(app.world().resource::<ZonePlaceCode>().place_code, None);

        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot
            .entities
            .push(self_entity(SELF_ID));
        app.update();
        assert_eq!(
            *app.world().resource::<ZonePlaceCode>(),
            ZonePlaceCode {
                zone_file: file_id,
                place_code: Some(true),
            }
        );
    }

    // The zone-in positions of the survey-61fc w18 paired run, then the places
    // read for the ground shadow rule
    // (docs/actor-ground-shadow-place-code-rule-implement-1462-w43-20261222.json),
    // in snapshot coordinates (horizontal y, height z).
    #[test]
    fn real_dat_positions_carry_the_reference_place_codes() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        bevy::tasks::AsyncComputeTaskPool::get_or_init(Default::default);
        let cases = [
            ("West Ronfaure", 100, (-126.0, 273.0, -62.0), true),
            ("Southern San d'Oria", 230, (159.0, 158.7, -2.0), false),
            ("Port San d'Oria arcade", 232, (66.0, -121.0, -16.0), true),
            ("Port San d'Oria dock", 232, (2.0, -68.0, -4.0), false),
            ("Cirdas Caverns", 270, (-223.0, 111.0, 30.25), false),
            ("Lower Jeuno", 245, (-40.0, -65.0, 0.0), false),
            ("Leathercraft guild", 230, (-185.4, 18.4, -8.8), false),
        ];
        for (name, zone, (x, y, z), want) in cases {
            let file_id = ffxi_dat::zone_dat::zone_id_to_mzb_file_id(zone).expect("zone DAT");
            let (submeshes, instances) =
                kuluu_render_gfx::dat_mzb::load_mzb_placed(&root, file_id, None)
                    .expect("MZB loads");
            let geom = kuluu_render_gfx::dat_mzb::MzbCollisionGeometry::from_block(
                kuluu_render_gfx::dat_mzb::build_collision_geometry(
                    &submeshes,
                    &instances,
                    Some(file_id),
                ),
            );
            let feet = kuluu_render_core::coords::ffxi_to_bevy(kuluu_snapshot::Vec3 { x, y, z });
            assert_eq!(geom.place_code_at(feet), want, "{name}");
        }
    }
}
