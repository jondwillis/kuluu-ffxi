use super::title_environment::TitleEnvironment;
use super::title_routes::{TitlePlayback, TitleRoutes};
use super::{BackdropCamera, BackdropFadeMaterial, LauncherBackdropZone, FADE_COLOR};
use crate::view_native::collision_bvh::ZoneCollisionBvh;
use crate::view_native::launcher_ui::OpenedLobby;
use crate::view_native::DatRootRes;
use bevy::prelude::*;
use kuluu_render::scheduler_runtime::PacedRoutineClock;
use std::collections::hash_map::RandomState;
use std::hash::BuildHasher;

fn pick_scene(routes: &TitleRoutes, previous: Option<u32>, mask: u32) -> Option<usize> {
    let eligible = |group: u32| group == 0 || mask & (1u32.checked_shl(group).unwrap_or(0)) != 0;
    let mut groups = routes
        .scenes
        .iter()
        .map(|scene| scene.expansion)
        .filter(|&group| eligible(group));
    let first = groups.next()?;
    let group = previous
        .and_then(|p| groups.find(|&g| g > p))
        .unwrap_or(first);
    let choices = routes
        .scenes
        .iter()
        .enumerate()
        .filter(|(_, scene)| scene.expansion == group);
    let count = choices.clone().count();
    let index = RandomState::new().hash_one(group) as usize % count;
    choices.into_iter().nth(index).map(|(i, _)| i)
}

/// A trial's choice of title scene: a scene name such as `mov1`, or a zone number. Unset, the
/// selection stays random in script order.
const TITLE_SCENE_ENV: &str = "KULUU_TITLE_SCENE";

/// The next scene after `previous` that `wanted` names, by name or zone number. A zone with
/// several scenes gives each in turn. `scenes` lists each scene's name and zone.
fn next_wanted_scene(
    scenes: impl Iterator<Item = ([u8; 4], u16)>,
    wanted: &str,
    previous: Option<usize>,
) -> Option<usize> {
    let zone = wanted.parse::<u16>().ok();
    let matches: Vec<usize> = scenes
        .enumerate()
        .filter(|(_, (name, scene_zone))| {
            name.as_slice() == wanted.as_bytes() || zone == Some(*scene_zone)
        })
        .map(|(index, _)| index)
        .collect();
    matches
        .iter()
        .copied()
        .find(|&index| previous.is_none_or(|p| index > p))
        .or_else(|| matches.first().copied())
}

fn choose_scene(
    routes: &TitleRoutes,
    wanted: Option<&str>,
    previous: Option<usize>,
    mask: u32,
) -> usize {
    let names = routes.scenes.iter().map(|scene| (scene.name, scene.zone));
    wanted
        .and_then(|wanted| next_wanted_scene(names, wanted, previous))
        .or_else(|| {
            let group = previous.and_then(|p| routes.scenes.get(p).map(|s| s.expansion));
            pick_scene(routes, group, mask)
        })
        .unwrap_or_default()
}

#[derive(Resource, Default)]
pub(super) struct TitleFlight {
    routes: Option<TitleRoutes>,
    attempted: bool,
    scene_index: usize,
    /// [`TITLE_SCENE_ENV`] as read when the routes loaded.
    wanted: Option<String>,
    tick: f32,
    playback: TitlePlayback,
    /// Title clips run on the original paced update cadence, so a clip lasts as long as the
    /// reference's at any host frame rate.
    clock: PacedRoutineClock,
}

pub(super) fn end_title(flight: Option<ResMut<TitleFlight>>) {
    if let Some(mut flight) = flight {
        *flight = TitleFlight::default();
    }
}

pub(super) fn drive_title(
    time: Res<Time>,
    root: Option<Res<DatRootRes>>,
    collision: Res<ZoneCollisionBvh>,
    lobby: Option<Res<OpenedLobby>>,
    mut flight: ResMut<TitleFlight>,
    mut zone: ResMut<LauncherBackdropZone>,
    mut environment: TitleEnvironment,
    mut camera: Query<(Entity, &mut Transform, &mut Projection), With<BackdropCamera>>,
    overlay: Option<Res<BackdropFadeMaterial>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let Some(root) = root else { return };
    let Some(install) = root.0.as_deref() else {
        return;
    };
    let mask = || {
        u32::from(install.excode_client())
            & lobby
                .as_ref()
                .and_then(|lobby| lobby.0.lock().ok())
                .and_then(|slot| {
                    slot.handle
                        .as_ref()
                        .map(|handle| handle.key().excode_server)
                })
                .unwrap_or(u32::MAX)
    };
    let flight = &mut *flight;
    if !flight.attempted || root.is_changed() {
        *flight = TitleFlight::default();
        flight.attempted = true;
        match TitleRoutes::load(install) {
            Ok(routes) => {
                flight.wanted = std::env::var(TITLE_SCENE_ENV).ok();
                flight.scene_index = choose_scene(&routes, flight.wanted.as_deref(), None, mask());
                if let Some(wanted) = flight.wanted.as_deref() {
                    let chosen = routes.scenes.get(flight.scene_index);
                    let names = routes.scenes.iter().map(|s| (s.name, s.zone));
                    match chosen.filter(|_| next_wanted_scene(names, wanted, None).is_some()) {
                        Some(scene) => info!(
                            "title scene {} in zone {} chosen by {TITLE_SCENE_ENV}",
                            String::from_utf8_lossy(&scene.name),
                            scene.zone
                        ),
                        None => warn!("{TITLE_SCENE_ENV}={wanted:?} names no title scene"),
                    }
                }
                flight.routes = Some(routes);
            }
            Err(error) => warn!("Cannot load launcher title routes: {error}"),
        }
    }
    let Some(routes) = &flight.routes else { return };
    let Some(scene) = routes.scenes.get(flight.scene_index) else {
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
            if flight.tick == 0. || (flight.tick as u32 / 60 != next_tick as u32 / 60) {
                tracing::trace!(
                    target: "kuluu::launcher_camera",
                    scene = %String::from_utf8_lossy(&scene.name),
                    zone = scene.zone,
                    tick = flight.tick,
                    eye = ?frame.camera.eye,
                    target = ?frame.camera.target,
                    "title camera"
                );
            }
            if let Ok((entity, mut transform, mut projection)) = camera.single_mut() {
                frame.camera.apply(&mut transform, &mut projection);
                environment.apply(entity, scene.name, flight.tick, &frame);
                alpha = frame.fade_alpha;
            }
        }
        flight.tick = next_tick;
        if flight.tick >= scene.end_frame as f32 {
            flight.scene_index = choose_scene(
                routes,
                flight.wanted.as_deref(),
                Some(flight.scene_index),
                mask(),
            );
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
    fn a_wanted_scene_is_found_by_name_or_zone_and_a_zone_takes_each_in_turn() {
        let scenes = [(*b"mov1", 102), (*b"ex1a", 130), (*b"ex1b", 130)];
        let next = |wanted, previous| next_wanted_scene(scenes.into_iter(), wanted, previous);
        assert_eq!(next("ex1b", None), Some(2));
        assert_eq!(next("ex1b", Some(2)), Some(2));
        assert_eq!(next("130", None), Some(1));
        assert_eq!(next("130", Some(1)), Some(2));
        assert_eq!(next("130", Some(2)), Some(1));
        assert_eq!(next("999", None), None);
    }

    #[test]
    fn selection_visits_enabled_groups_in_script_order() {
        let Some(install) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let routes = TitleRoutes::load(&install).unwrap();
        for (mask, expected) in [(0b1011, [0, 1, 3, 0]), (1, [0, 0, 0, 0])] {
            let mut previous = None;
            for group in expected {
                let selected = pick_scene(&routes, previous, mask).unwrap();
                assert_eq!(routes.scenes[selected].expansion, group);
                previous = Some(group);
            }
        }
    }
}
