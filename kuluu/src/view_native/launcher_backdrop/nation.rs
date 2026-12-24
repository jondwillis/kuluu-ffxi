//! The city scene behind the nation stage of character creation. The install
//! ships one camera-scene file per starting nation, each naming its zone, and
//! the stage plays the highlighted nation's file in place of the title scenes
//! (docs/character-creation-nation-scene-20261224.json).

use super::title_environment::TitleEnvironment;
use super::title_routes::{TitlePlayback, TitleRoutes};
use super::{BackdropCamera, BackdropFadeMaterial, LauncherBackdropZone, FADE_COLOR};
use crate::view_native::collision_bvh::ZoneCollisionBvh;
use crate::view_native::DatRootRes;
use bevy::prelude::*;
use kuluu_render::scheduler_runtime::PacedRoutineClock;

/// The scene files of San d'Oria, Bastok and Windurst, by nation index.
const SCENE_FILES: [u32; 3] = [24, 25, 26];

/// The nation whose city the backdrop shows; `None` leaves the backdrop to the
/// title and roster scenes.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NationBackdrop(pub Option<u8>);

#[derive(Resource, Default)]
pub(super) struct NationFlight {
    nation: Option<u8>,
    routes: Option<TitleRoutes>,
    tick: f32,
    playback: TitlePlayback,
    clock: PacedRoutineClock,
}

pub(super) fn requested(backdrop: Res<NationBackdrop>) -> bool {
    backdrop.0.is_some()
}

pub(super) fn release(mut backdrop: ResMut<NationBackdrop>) {
    backdrop.set_if_neq(NationBackdrop(None));
}

pub(super) fn drive_nation(
    time: Res<Time>,
    backdrop: Res<NationBackdrop>,
    root: Option<Res<DatRootRes>>,
    collision: Res<ZoneCollisionBvh>,
    mut flight: ResMut<NationFlight>,
    mut zone: ResMut<LauncherBackdropZone>,
    mut environment: TitleEnvironment,
    mut camera: Query<(Entity, &mut Transform, &mut Projection), With<BackdropCamera>>,
    overlay: Option<Res<BackdropFadeMaterial>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let Some(nation) = backdrop.0 else {
        if flight.nation.is_some() {
            *flight = NationFlight::default();
        }
        return;
    };
    let Some(install) = root.as_ref().and_then(|root| root.0.as_deref()) else {
        return;
    };
    let flight = &mut *flight;
    if flight.nation != Some(nation) {
        *flight = NationFlight::default();
        flight.nation = Some(nation);
        let Some(&file_id) = SCENE_FILES.get(usize::from(nation)) else {
            return;
        };
        match TitleRoutes::load_single(install, file_id) {
            Ok(routes) => flight.routes = Some(routes),
            Err(error) => warn!("Cannot load the scene of nation {nation}: {error}"),
        }
    }
    let Some(routes) = &flight.routes else { return };
    let Some(scene) = routes.scenes.first() else {
        return;
    };
    if zone.0 != scene.zone {
        zone.0 = scene.zone;
    }
    let geometry = ffxi_dat::zone_dat::effective_zone_dat_file_id(Some(zone.0), None);
    let ready =
        geometry.is_some() && collision.0.as_ref().and_then(|b| b.source_file_id()) == geometry;
    let mut alpha = 1.0;
    if ready {
        let next_tick = flight.tick + flight.clock.advance(time.delta_secs());
        if let Some(frame) = flight.playback.sample(routes, scene, flight.tick) {
            if let Ok((entity, mut transform, mut projection)) = camera.single_mut() {
                frame.camera.apply(&mut transform, &mut projection);
                // Every city movie has one name, and the weather snaps on a
                // change of name.
                let weather_scene = [b'c', b't', b'y', b'0' + nation];
                environment.apply(entity, weather_scene, flight.tick, &frame);
                // These movies author no fade stage, which the title scenes
                // start from black.
                alpha = 0.0;
            }
        }
        flight.tick = next_tick;
        if flight.tick >= scene.end_frame as f32 {
            flight.tick = 0.0;
            flight.playback = TitlePlayback::default();
        }
    }
    if let Some(mut mat) = overlay.and_then(|handle| materials.get_mut(&handle.0)) {
        if mat.base_color.alpha() != alpha {
            mat.base_color = FADE_COLOR.with_alpha(alpha);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_nation_file_names_its_city_and_opens_on_a_camera() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        // Northern San d'Oria, Bastok Markets and Windurst Walls.
        for (file_id, zone) in SCENE_FILES.into_iter().zip([231, 235, 239]) {
            let routes = TitleRoutes::load_single(&root, file_id).unwrap();
            let scene = &routes.scenes[0];
            assert_eq!(scene.zone, zone, "file {file_id}");
            assert!(scene.end_frame > 0, "file {file_id}");
            let mut playback = TitlePlayback::default();
            assert!(
                playback.sample(&routes, scene, 0.).is_some(),
                "file {file_id}"
            );
        }
    }
}
