use std::collections::{hash_map::RandomState, HashMap};
use std::hash::BuildHasher;

use bevy::prelude::Vec3;
use ffxi_dat::camera::CameraResource;
use ffxi_dat::kind::ChunkKind;
use ffxi_dat::scheduler::{Scheduler, StageKind, TimedStage};
use ffxi_dat::weather::{parse_weather_record, WeatherRecord};
use ffxi_dat::DatRoot;
use kuluu_render::cutscene_camera::{
    CameraFrame, CurrentCameraState, CutsceneCameraTask, Endpoint,
};
use kuluu_render::scheduler_runtime::ROUTINE_FPS;

type Name = [u8; 4];

/// The named chunks of one camera-scene file.
struct SceneChunks {
    cameras: HashMap<Name, CameraResource>,
    lights: HashMap<Name, WeatherRecord>,
    schedulers: HashMap<Name, Scheduler>,
}

impl SceneChunks {
    fn read(root: &DatRoot, file_id: u32) -> Result<Vec<u8>, String> {
        let loc = root.resolve(file_id).map_err(|err| err.to_string())?;
        std::fs::read(loc.path_under(root)).map_err(|err| err.to_string())
    }

    fn parse(bytes: &[u8]) -> Result<Self, String> {
        let mut cameras = HashMap::new();
        let mut lights = HashMap::new();
        let mut schedulers = HashMap::new();
        for chunk in ffxi_dat::walk(bytes) {
            let chunk = chunk.map_err(|err| err.to_string())?;
            if chunk.kind == ChunkKind::Camera as u8 {
                let camera =
                    CameraResource::parse(chunk.name, chunk.data).map_err(|err| err.to_string())?;
                cameras.insert(camera.name, camera);
            } else if chunk.kind == ChunkKind::Weather as u8 {
                // Named title lights are applied directly, without time-key lookup.
                let light =
                    parse_weather_record(b"0000", chunk.data).map_err(|err| err.to_string())?;
                lights.insert(chunk.name, light);
            } else if chunk.kind == ChunkKind::Scheduler as u8 {
                let routine =
                    Scheduler::parse(chunk.name, chunk.data).map_err(|err| err.to_string())?;
                schedulers.insert(routine.name, routine);
            }
        }
        Ok(Self {
            cameras,
            lights,
            schedulers,
        })
    }

    /// The routine that `main` loops on.
    fn loop_routine(&self) -> Result<&Scheduler, String> {
        let name = self
            .schedulers
            .get(b"main")
            .and_then(|routine| routine.stages.iter().find(|t| t.stage.raw_type == 0x73))
            .ok_or("scene main has no loop")?
            .stage
            .id;
        self.schedulers
            .get(&name)
            .ok_or_else(|| "missing scene loop routine".into())
    }

    fn movie(&self, name: Name) -> Result<&Scheduler, String> {
        let movie = self.schedulers.get(&name).ok_or("missing scene movie")?;
        for shot in movie
            .stages
            .iter()
            .filter(|t| t.stage.kind == StageKind::CameraRoute)
        {
            if self
                .cameras
                .get(&shot.stage.id)
                .is_none_or(|camera| camera.points.is_empty())
            {
                return Err(format!("missing scene camera {:?}", shot.stage.id));
            }
        }
        Ok(movie)
    }
}

/// The zone a routine's zone stage names.
fn zone_of(routine: &Scheduler) -> Result<u16, String> {
    let stage = routine
        .stages
        .iter()
        .find(|t| t.stage.raw_type == 0x7b)
        .ok_or("missing scene zone")?;
    u16::try_from(u32::from_le_bytes(stage.stage.id)).map_err(|_| "invalid scene zone".into())
}

pub(super) struct TitleRoutes {
    pub scenes: Vec<TitleScene>,
    cameras: HashMap<Name, CameraResource>,
    lights: HashMap<Name, WeatherRecord>,
}

pub(super) struct TitleScene {
    pub name: Name,
    pub zone: u16,
    pub expansion: u32,
    pub end_frame: u32,
    stages: Vec<TimedStage>,
}

impl TitleRoutes {
    pub fn load(root: &DatRoot) -> Result<Self, String> {
        Self::parse(&SceneChunks::read(root, 23)?)
    }

    fn parse(bytes: &[u8]) -> Result<Self, String> {
        let chunks = SceneChunks::parse(bytes)?;
        let mut scenes = Vec::new();
        let mut expansion = 0;
        for timed in &chunks.loop_routine()?.stages {
            match timed.stage.raw_type {
                0xaf => expansion = u32::from_le_bytes(timed.stage.id),
                0x3b => {
                    let child = chunks.movie(timed.stage.id)?;
                    scenes.push(TitleScene {
                        name: child.name,
                        zone: zone_of(child)?,
                        expansion,
                        end_frame: child.end_frame(),
                        stages: child.stages.clone(),
                    });
                }
                _ => {}
            }
        }
        if scenes.is_empty() {
            return Err("title selection has no scenes".into());
        }
        Ok(Self {
            scenes,
            cameras: chunks.cameras,
            lights: chunks.lights,
        })
    }

    /// A one-scene file, whose `main` names the zone and whose loop plays a
    /// single movie.
    pub fn load_single(root: &DatRoot, file_id: u32) -> Result<Self, String> {
        let chunks = SceneChunks::parse(&SceneChunks::read(root, file_id)?)?;
        let main = chunks.schedulers.get(b"main").ok_or("missing scene main")?;
        let zone = zone_of(main)?;
        let play = chunks
            .loop_routine()?
            .stages
            .iter()
            .find(|t| t.stage.raw_type == 0x3b)
            .ok_or("scene loop plays no movie")?;
        let movie = chunks.movie(play.stage.id)?;
        let scenes = vec![TitleScene {
            name: movie.name,
            zone,
            expansion: 0,
            end_frame: movie.end_frame(),
            stages: movie.stages.clone(),
        }];
        Ok(Self {
            scenes,
            cameras: chunks.cameras,
            lights: chunks.lights,
        })
    }
}

pub(super) struct TitleFrame {
    pub camera: CameraFrame,
    pub fade_alpha: f32,
    pub feedback_alpha: f32,
    pub weather: Option<Name>,
    pub clock: Option<u32>,
    pub clock_frame: u32,
    pub weather_duration: u16,
    pub lighting: Option<WeatherRecord>,
    pub dissolve: Option<(u32, u16)>,
}

#[derive(Default)]
pub(super) struct TitlePlayback {
    shot: Option<(Name, usize)>,
    task: Option<CutsceneCameraTask>,
    last_frame: f32,
    held: Option<CameraFrame>,
    weather_seed: RandomState,
}

impl TitlePlayback {
    pub fn sample(
        &mut self,
        routes: &TitleRoutes,
        scene: &TitleScene,
        frame: f32,
    ) -> Option<TitleFrame> {
        let stages = &scene.stages[..scene.stages.partition_point(|t| t.frame as f32 <= frame)];
        let (idx, shot) = stages
            .iter()
            .enumerate()
            .rev()
            .find(|(_, t)| t.stage.kind == StageKind::CameraRoute)?;
        let key = (scene.name, idx);
        if self.shot != Some(key) || frame < self.last_frame {
            let camera = routes.cameras.get(&shot.stage.id)?;
            let endpoint = Endpoint::from(camera.points.first()?);
            // Title cameras carry world-space points and have no actor-relative endpoints.
            let current = CurrentCameraState {
                eye: Vec3::ZERO,
                target: Vec3::NEG_Z,
                roll: 0.,
                focal_length: camera.points[0].focal_length,
            };
            self.task = Some(CutsceneCameraTask::start(
                camera,
                f32::from(shot.stage.duration_frames),
                current,
                endpoint,
                None,
            ));
            self.shot = Some(key);
            self.last_frame = shot.frame as f32;
            self.held = None;
        }
        let delta = (frame - self.last_frame) / ROUTINE_FPS;
        self.last_frame = frame;
        if let Some(camera) = self.task.as_mut()?.advance(delta, None) {
            self.held = Some(camera);
        }

        let mut fade = Fade::constant(1.0);
        let mut feedback = Fade::constant(0.0);
        let mut weather = None;
        let mut clock = None;
        let mut clock_frame = 0;
        let mut weather_duration = 0;
        let mut lighting = None;
        let mut dissolve = None;
        for timed in stages {
            let stage = &timed.stage;
            match stage.raw_type {
                0x0e => {
                    // Both reachable title effects use neutral RGB and a unit UV scale.
                    feedback = Fade {
                        from: feedback.alpha(timed.frame as f32),
                        to: f32::from(
                            stage
                                .afterimage
                                .map_or(0, |a| a.strength())
                                .saturating_mul(2),
                        ) / 255.0,
                        start: timed.frame,
                        duration: stage.duration_u16(),
                    };
                }
                0x0f => {
                    if let Some(color) = stage.screen_color {
                        let rgb = color.tint();
                        let target = 1.0 - (rgb[0] + rgb[1] + rgb[2]) / 3.0;
                        fade = Fade {
                            from: fade.alpha(timed.frame as f32),
                            to: target,
                            start: timed.frame,
                            duration: stage.duration_u16(),
                        };
                    }
                }
                0x10 if frame < (timed.frame + u32::from(stage.duration_u16())) as f32 => {
                    dissolve = Some((timed.frame, stage.duration_u16()));
                }
                0x7c => {
                    lighting = None;
                    weather_duration = stage.duration_u16();
                    if let Some(group) = stage.random_group {
                        let mut options = scene.stages.iter().filter(|t| {
                            t.stage.random_group == Some(group) && t.stage.raw_type == 0x7c
                        });
                        let count = options.clone().count();
                        let pick = self.weather_seed.hash_one((scene.name, group)) as usize % count;
                        weather = options.nth(pick).map(|t| t.stage.id);
                    } else {
                        weather = Some(stage.id);
                    }
                }
                0x7d => {
                    clock = Some(u32::from_le_bytes(stage.id));
                    clock_frame = timed.frame;
                }
                0x7e => lighting = routes.lights.get(&stage.id).copied(),
                _ => {}
            }
        }
        Some(TitleFrame {
            camera: self.held?,
            fade_alpha: fade.alpha(frame),
            feedback_alpha: feedback.alpha(frame),
            weather,
            clock,
            clock_frame,
            weather_duration,
            lighting,
            dissolve,
        })
    }
}

struct Fade {
    start: u32,
    duration: u16,
    from: f32,
    to: f32,
}

impl Fade {
    fn constant(value: f32) -> Self {
        Self {
            start: 0,
            duration: 0,
            from: value,
            to: value,
        }
    }

    fn alpha(&self, frame: f32) -> f32 {
        let progress = if self.duration == 0 {
            1.
        } else {
            ((frame - self.start as f32) / f32::from(self.duration)).clamp(0., 1.)
        };
        (self.from + (self.to - self.from) * progress).clamp(0., 1.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_selection_and_camera_timeline_follow_the_installed_scene() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let routes = TitleRoutes::load(&root).unwrap();
        let scene = routes.scenes.iter().find(|s| s.name == *b"mov1").unwrap();
        assert_eq!(
            (scene.zone, scene.expansion, scene.end_frame),
            (102, 0, 9900)
        );
        assert!(routes
            .scenes
            .iter()
            .any(|s| s.name == *b"ex3e" && s.expansion == 3));
        assert!(routes.scenes.iter().all(|s| s.name != *b"ex3b"));
        let mut playback = TitlePlayback::default();
        let start = playback.sample(&routes, scene, 0.).unwrap();
        assert_eq!(start.fade_alpha, 1.);
        assert!(start.lighting.is_some());
        let mid = playback.sample(&routes, scene, 350.).unwrap();
        assert!(mid.camera.eye.distance(start.camera.eye) > 0.01);
        assert_eq!(mid.fade_alpha, 0.);
        let cut = playback.sample(&routes, scene, 700.).unwrap();
        assert_eq!(cut.weather, Some(*b"suny"));
        assert_eq!(cut.clock, Some(0x278d00));
        assert_eq!(cut.clock_frame, 700);
        assert!(cut.lighting.is_none());
        assert_eq!(cut.dissolve, Some((700, 200)));
        assert_eq!(
            playback.sample(&routes, scene, 900.).unwrap().dissolve,
            None
        );
        assert_eq!(
            playback.sample(&routes, scene, 9900.).unwrap().fade_alpha,
            1.
        );
        let rewind = playback.sample(&routes, scene, 0.).unwrap();
        assert_eq!(rewind.camera.eye, start.camera.eye);
    }
    #[test]
    fn title_feedback_uses_the_authored_envelopes_and_overlaps_the_cut() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let routes = TitleRoutes::load(&root).unwrap();
        let mut playback = TitlePlayback::default();
        let ex1b = routes.scenes.iter().find(|s| s.name == *b"ex1b").unwrap();
        let cut = playback.sample(&routes, ex1b, 1550.).unwrap();
        assert_eq!(cut.dissolve, Some((1550, 80)));
        assert_eq!(cut.feedback_alpha, 104.0 / 255.0);
        assert_eq!(
            playback
                .sample(&routes, ex1b, 1600.)
                .unwrap()
                .feedback_alpha,
            52.0 / 255.0
        );
        assert_eq!(
            playback
                .sample(&routes, ex1b, 1620.)
                .unwrap()
                .feedback_alpha,
            0.0
        );
        let mov3 = routes.scenes.iter().find(|s| s.name == *b"mov3").unwrap();
        assert_eq!(
            playback
                .sample(&routes, mov3, 8850.)
                .unwrap()
                .feedback_alpha,
            65.0 / 255.0
        );
        assert_eq!(
            playback
                .sample(&routes, mov3, 9000.)
                .unwrap()
                .feedback_alpha,
            0.0
        );
    }
    #[test]
    fn title_selection_matches_reference_motion_across_ex2d_cuts() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let routes = TitleRoutes::load(&root).unwrap();
        let scene = routes.scenes.iter().find(|s| s.name == *b"ex2d").unwrap();
        assert_eq!(scene.zone, 4);
        let mut playback = TitlePlayback::default();
        // The paired title trial crossed cpab, cpac, and cpad in 22 seconds.
        for (tick, eye, target) in [
            (
                6022.,
                [-594.112, 5.07574, 720.766],
                [-608.977, 6.01715, 720.943],
            ),
            (
                6322.,
                [-603.790, 5.07574, 720.879],
                [-618.655, 6.01715, 721.056],
            ),
            (
                7230.,
                [-619.505, 2.16154, 703.729],
                [-616.681, 5.09441, 695.444],
            ),
            (
                7326.,
                [-620.219, 2.16155, 703.225],
                [-616.681, 5.09441, 695.444],
            ),
        ] {
            let pose = playback.sample(&routes, scene, tick).unwrap().camera;
            assert!(
                pose.eye.distance(Vec3::from_array(eye)) < 0.002,
                "eye at {tick}: {:?}",
                pose.eye
            );
            assert!(
                pose.target.distance(Vec3::from_array(target)) < 0.002,
                "target at {tick}: {:?}",
                pose.target
            );
        }
    }
}
