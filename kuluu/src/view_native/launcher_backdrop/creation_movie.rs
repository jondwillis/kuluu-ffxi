//! The field behind every creation stage before the nation. The highlighted
//! race's movie moves the camera and names the spot where the actor stands
//! (docs/character-creation-movie-format-implement-084c-w722-20261226.json).

use super::title_environment::TitleEnvironment;
use super::{BackdropCamera, BackdropFadeMaterial, LauncherBackdropZone, FADE_COLOR};
use crate::view_native::collision_bvh::ZoneCollisionBvh;
use crate::view_native::DatRootRes;
use bevy::prelude::*;
use ffxi_dat::creation_cues::CreationCues;
use ffxi_dat::creation_movie::{CreationMovie, CreationShot};
use ffxi_dat::zone_dat::{ROSTER_MAP, ROSTER_MAP_FILE};
use kuluu_render::audio::SfxEvent;

/// How far above and below the hips the ground is searched for.
const GROUND_SEARCH_ABOVE: f32 = 0.5;
const GROUND_SEARCH_BELOW: f32 = 4.0;

/// The race whose movie the backdrop plays; `None` leaves the backdrop to the
/// other scenes.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CreationRace(pub Option<u8>);

/// What the preview shows with the movie.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq)]
pub(crate) enum CreationView {
    /// No movie is wanted, or the install has none for the race.
    #[default]
    None,
    /// The movie waits for its field.
    Loading,
    Playing(CreationShotView),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct CreationShotView {
    /// The time in the movie.
    pub seconds: f32,
    pub camera: Transform,
    /// Vertical field of view in radians.
    pub fov: f32,
    /// The ground under the actor.
    pub mark: Vec3,
    /// Turns the player model, which faces +X at rest, to the actor's heading.
    pub heading: Quat,
}

#[derive(Resource, Default)]
pub(crate) struct MovieFlight {
    race: Option<u8>,
    movie: Option<CreationMovie>,
    cues: CreationCues,
    seconds: f32,
}

impl MovieFlight {
    /// The movie on show, if it is the one of `race`.
    pub(crate) fn movie(&self, race: u8) -> Option<&CreationMovie> {
        self.movie.as_ref().filter(|_| self.race == Some(race))
    }
}

pub(super) fn requested(race: Res<CreationRace>) -> bool {
    race.0.is_some()
}

pub(super) fn release(mut race: ResMut<CreationRace>, mut view: ResMut<CreationView>) {
    race.set_if_neq(CreationRace(None));
    view.set_if_neq(CreationView::None);
}

pub(super) fn drive(
    time: Res<Time>,
    race: Res<CreationRace>,
    root: Option<Res<DatRootRes>>,
    collision: Res<ZoneCollisionBvh>,
    mut flight: ResMut<MovieFlight>,
    mut zone: ResMut<LauncherBackdropZone>,
    mut environment: TitleEnvironment,
    mut view: ResMut<CreationView>,
    mut camera: Query<(&mut Transform, &mut Projection), With<BackdropCamera>>,
    overlay: Option<Res<BackdropFadeMaterial>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut sounds: Option<ResMut<Messages<SfxEvent>>>,
) {
    let Some(race) = race.0 else {
        if flight.race.is_some() {
            *flight = MovieFlight::default();
        }
        view.set_if_neq(CreationView::None);
        return;
    };
    let Some(install) = root.as_ref().and_then(|root| root.0.as_deref()) else {
        return;
    };
    if flight.race != Some(race) {
        if flight.race.is_none() {
            environment.enter_creation();
        }
        let movie = CreationMovie::load(install, race)
            .inspect_err(|error| warn!("Cannot load the creation movie: {error}"))
            .ok();
        let cues = CreationCues::load(install, race)
            .inspect_err(|error| warn!("Cannot load the creation sound cues: {error}"))
            .unwrap_or_default();
        *flight = MovieFlight {
            race: Some(race),
            movie,
            cues,
            seconds: 0.0,
        };
    }
    if zone.0 != ROSTER_MAP {
        zone.0 = ROSTER_MAP;
    }
    let ready = collision.0.as_ref().and_then(|b| b.source_file_id()) == Some(ROSTER_MAP_FILE);
    if let Some(mut material) = overlay.and_then(|handle| materials.get_mut(&handle.0)) {
        let alpha = if ready { 0.0 } else { 1.0 };
        if material.base_color.alpha() != alpha {
            material.base_color = FADE_COLOR.with_alpha(alpha);
        }
    }
    let Some(movie) = &flight.movie else {
        view.set_if_neq(CreationView::None);
        return;
    };
    if !ready {
        view.set_if_neq(CreationView::Loading);
        return;
    }
    let ground = |origin: Vec3, reach: f32| {
        collision
            .0
            .as_ref()
            .and_then(|terrain| terrain.ray_cast(origin, Vec3::NEG_Y, reach))
    };
    let shown = shot_view(flight.seconds, &movie.shot(flight.seconds), ground);
    if let Ok((mut transform, mut projection)) = camera.single_mut() {
        *transform = shown.camera;
        if let Projection::Perspective(perspective) = projection.as_mut() {
            perspective.fov = shown.fov;
        }
    }
    view.set_if_neq(CreationView::Playing(shown));
    let next = flight.seconds + time.delta_secs();
    let duration = movie.duration().max(f32::EPSILON);
    if let Some(sounds) = sounds.as_mut() {
        for se_id in flight.cues.due(flight.seconds, next, duration) {
            sounds.write(SfxEvent::new(se_id));
        }
    }
    flight.seconds = next.rem_euclid(duration);
}

/// Places the player model for one moment of the movie. `ground` gives the
/// fall from a point to the terrain, within a reach.
fn shot_view(
    seconds: f32,
    shot: &CreationShot,
    ground: impl Fn(Vec3, f32) -> Option<f32>,
) -> CreationShotView {
    let axes = Mat3::from_cols(shot.right.into(), shot.up.into(), shot.back.into());
    let hips = Vec3::from(shot.hips);
    let above = hips + Vec3::Y * GROUND_SEARCH_ABOVE;
    let mark = ground(above, GROUND_SEARCH_ABOVE + GROUND_SEARCH_BELOW)
        .map_or(hips - Vec3::Y, |fall| above - Vec3::Y * fall);
    let facing = Vec3::from(shot.facing);
    CreationShotView {
        seconds,
        camera: Transform {
            translation: shot.eye.into(),
            rotation: Quat::from_mat3(&axes).normalize(),
            scale: Vec3::ONE,
        },
        fov: shot.fov_degrees.to_radians(),
        mark,
        heading: Quat::from_rotation_y((-facing.z).atan2(facing.x)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shot() -> CreationShot {
        CreationShot {
            eye: [2.0, 1.5, -3.0],
            right: [0.0, 0.0, -1.0],
            up: [0.0, 1.0, 0.0],
            back: [1.0, 0.0, 0.0],
            fov_degrees: 90.0,
            hips: [0.5, 1.0, -0.25],
            facing: [0.0, 0.6, 0.8],
        }
    }

    #[test]
    fn the_view_looks_ahead_and_the_model_turns_to_the_heading() {
        let view = shot_view(12.5, &shot(), |_, _| Some(1.25));
        assert_eq!(view.seconds, 12.5);
        assert_eq!(view.camera.translation, Vec3::new(2.0, 1.5, -3.0));
        assert!(view.camera.forward().distance(Vec3::NEG_X) < 1.0e-5);
        assert!(view.camera.up().distance(Vec3::Y) < 1.0e-5);
        assert!((view.fov - std::f32::consts::FRAC_PI_2).abs() < 1.0e-6);
        assert!((view.heading * Vec3::X).distance(Vec3::Z) < 1.0e-5);
        assert!(view.mark.distance(Vec3::new(0.5, 0.25, -0.25)) < 1.0e-5);
    }

    #[test]
    fn the_model_stands_a_unit_under_the_hips_without_ground() {
        let view = shot_view(0.0, &shot(), |_, _| None);
        assert_eq!(view.mark, Vec3::new(0.5, 0.0, -0.25));
    }
}
