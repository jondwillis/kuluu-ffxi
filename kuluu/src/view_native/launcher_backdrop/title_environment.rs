use super::title_routes::TitleFrame;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use kuluu_render::shot_dissolve::SceneCameraDissolve;
use kuluu_render::vana_time::{ClockHoldOrigin, VanaClock};
use kuluu_render::weather_transition::SceneWeather;

#[derive(SystemParam)]
pub(super) struct TitleEnvironment<'w, 's> {
    commands: Commands<'w, 's>,
    weather: Option<ResMut<'w, SceneWeather>>,
    dissolve: Option<ResMut<'w, SceneCameraDissolve>>,
    clock: Option<ResMut<'w, VanaClock>>,
}

impl TitleEnvironment<'_, '_> {
    /// The field of the race movies, at eleven in the morning.
    pub fn enter_creation(&mut self) {
        if let Some(clock) = self.clock.as_mut() {
            clock.set_title_time(11.0 * 60.0 * 3600.0);
        }
        self.enter_field();
    }

    /// Clear weather over the field that the roster and the race movies share.
    fn enter_field(&mut self) {
        self.commands.insert_resource(SceneWeather {
            scene: *b"f_ch",
            target: Some(*b"suny"),
            duration_ticks: 0,
            lighting: None,
        });
        self.commands.remove_resource::<SceneCameraDissolve>();
    }

    pub fn apply(&mut self, camera: Entity, scene: [u8; 4], frame: f32, cue: &TitleFrame) {
        let weather = SceneWeather {
            scene,
            target: cue.weather,
            duration_ticks: cue.weather_duration,
            lighting: cue.lighting,
        };
        match self.weather.as_mut() {
            Some(active) => {
                active.set_if_neq(weather);
            }
            None => self.commands.insert_resource(weather),
        }
        let alpha = cue.dissolve.map_or(0.0, |(start, duration)| {
            (1.0 - (frame - start as f32) / f32::from(duration)).clamp(0.0, 1.0)
        });
        let dissolve = SceneCameraDissolve {
            camera,
            alpha,
            feedback_alpha: cue.feedback_alpha,
        };
        match self.dissolve.as_mut() {
            Some(active) => {
                active.set_if_neq(dissolve);
            }
            None => self.commands.insert_resource(dissolve),
        }

        if let Some(clock) = self.clock.as_mut() {
            if let Some(ticks) = cue.clock {
                let elapsed = frame - cue.clock_frame as f32;
                clock.set_title_time(f64::from(ticks) + 25.0 * f64::from(elapsed));
            } else if clock.hold_origin() == Some(ClockHoldOrigin::TitleScene) {
                clock.clear_title_time();
            }
        }
    }
}

pub(super) fn enter_roster(mut environment: TitleEnvironment) {
    if let Some(clock) = environment.clock.as_mut() {
        let now = clock.earth_unix_now() - kuluu_render::vana_time::EARTH_EPOCH_UNIX as f64;
        let subminute_ticks = (now * 1500.0).rem_euclid(3600.0);
        clock.set_title_time((15.0 * 60.0 + 30.0) * 3600.0 + subminute_ticks);
    }
    environment.enter_field();
}

pub(super) fn clear(mut environment: TitleEnvironment) {
    if environment.weather.is_some() {
        environment.commands.remove_resource::<SceneWeather>();
    }
    if environment.dissolve.is_some() {
        environment
            .commands
            .remove_resource::<SceneCameraDissolve>();
    }
    if let Some(clock) = environment.clock.as_mut() {
        if clock.hold_origin() == Some(ClockHoldOrigin::TitleScene) {
            clock.clear_title_time();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render::cutscene_camera::CameraFrame;

    #[test]
    fn title_environment_follows_scene_time_and_releases_its_overrides() {
        let mut app = App::new();
        app.init_resource::<VanaClock>()
            .add_systems(Update, |mut env: TitleEnvironment| {
                env.apply(
                    Entity::PLACEHOLDER,
                    *b"mov1",
                    760.0,
                    &TitleFrame {
                        camera: CameraFrame {
                            eye: Vec3::ZERO,
                            target: Vec3::NEG_Z,
                            roll: 0.,
                            focal_length: 350.,
                        },
                        fade_alpha: 0.,
                        feedback_alpha: 0.,
                        weather: Some(*b"suny"),
                        clock: Some(2_592_000),
                        clock_frame: 700,
                        weather_duration: 0,
                        lighting: None,
                        dissolve: Some((700, 200)),
                    },
                );
            });
        app.update();
        let clock = app.world().resource::<VanaClock>();
        let sky = kuluu_render::sun_moon::vana_sky_from_clock(clock);
        assert!((sky.hour - (12.0 + 25.0 / 3600.0)).abs() < 1.0e-4);
        assert_eq!(app.world().resource::<SceneCameraDissolve>().alpha, 0.7);
        assert_eq!(
            app.world().resource::<SceneWeather>().target,
            Some(*b"suny")
        );
        use bevy::ecs::system::RunSystemOnce;
        app.world_mut().run_system_once(enter_roster).unwrap();
        let sky = kuluu_render::sun_moon::vana_sky_from_clock(app.world().resource::<VanaClock>());
        assert!((sky.hour - (15.5 + 25.0 / 3600.0)).abs() < 1.0e-4);
        let weather = app.world().resource::<SceneWeather>();
        assert_eq!(
            (weather.scene, weather.target, weather.duration_ticks),
            (*b"f_ch", Some(*b"suny"), 0)
        );
        assert!(!app.world().contains_resource::<SceneCameraDissolve>());
        app.add_systems(PostUpdate, clear);
        app.update();
        assert!(!app.world().resource::<VanaClock>().is_frozen());
        assert!(!app.world().contains_resource::<SceneWeather>());
        assert!(!app.world().contains_resource::<SceneCameraDissolve>());
    }
}
