//! Point lights that a routine drives.
//!
//! The 0x6F and 0x70 ramp stages move a light's multipliers
//! (docs/door-routine-light-stage-research-implement-8d80-w28-20261223.json). A light starts at
//! its generator's authored multipliers on its first ramp, and lasts until its owner goes, the
//! zone changes, or a particle stage starts its generator again.
//!
//! A particle stage starts a light whose theta track runs over its element's life
//! (docs/stellar-fulcrum-blue-light-static-read-implement-d433-w335-20261228.json). It ends with
//! that life, at a dampen or hand-off stage, or with its owner or the zone. A ramp cannot start it.

use std::collections::HashMap;
use std::sync::Arc;

use bevy::prelude::*;
use ffxi_dat::generator::PointLightDef;
use ffxi_dat::particle_gen::KeyFrameTrack;
use ffxi_dat::scheduler::StageKind;
use kuluu_render_actors::routine_timeline::{
    routine_delta_secs, stage_dat_assets, ActiveSchedulers, RoutineClock, SchedulerStageEvent,
};
use kuluu_render_core::coords::mzb_to_bevy;
use kuluu_render_core::frame_clock::ROUTINE_FPS;
use kuluu_render_gfx::action_assets::ActionAssets;
use kuluu_render_gfx::zone_point_lights::{RoutineDrivenLights, ZonePointLight, ZonePointLights};

/// A linear move of one multiplier, in routine frames.
#[derive(Debug, Clone, Copy)]
struct Ramp {
    from: f32,
    to: f32,
    frames: f32,
    elapsed: f32,
}

impl Ramp {
    fn held(value: f32) -> Self {
        Self {
            from: value,
            to: value,
            frames: 0.0,
            elapsed: 0.0,
        }
    }

    fn value(&self) -> f32 {
        if self.elapsed >= self.frames {
            return self.to;
        }
        self.from + (self.to - self.from) * (self.elapsed / self.frames)
    }

    fn retarget(&mut self, to: f32, frames: f32) {
        *self = Self {
            from: self.value(),
            to,
            frames,
            elapsed: 0.0,
        };
    }

    fn advance(&mut self, frames: f32) {
        self.elapsed = (self.elapsed + frames).min(self.frames);
    }
}

/// Theta over the life of the element that carries the light.
#[derive(Debug, Clone)]
struct LifeTheta {
    track: KeyFrameTrack,
    frames: f32,
    age: f32,
}

impl LifeTheta {
    /// The authored theta stands in for the track's first key, as in the other life tracks.
    fn value(&self, authored: f32) -> f32 {
        self.track
            .sample_from(self.age / self.frames, Some(authored))
    }

    fn ended(&self) -> bool {
        self.age >= self.frames
    }
}

#[derive(Debug, Clone)]
struct RoutineLight {
    def: PointLightDef,
    life: Option<LifeTheta>,
    theta_track: Option<Arc<KeyFrameTrack>>,
    theta: Ramp,
    range: Ramp,
}

impl RoutineLight {
    fn new(def: PointLightDef, theta_track: Option<Arc<KeyFrameTrack>>) -> Self {
        Self {
            def,
            life: None,
            theta_track,
            theta: Ramp::held(def.theta_multiplier),
            range: Ramp::held(def.range_multiplier),
        }
    }

    /// The light of a fresh element, for a generator whose theta track runs over a life.
    fn born(def: PointLightDef, track: Option<&KeyFrameTrack>) -> Option<Self> {
        let life = def.life?;
        let mut track = track?.clone();
        track.curve = life.curve;
        Some(Self {
            life: Some(LifeTheta {
                track,
                frames: life.frames,
                age: 0.0,
            }),
            ..Self::new(def, None)
        })
    }

    fn advance(&mut self, frames: f32) {
        self.theta.advance(frames);
        self.range.advance(frames);
        if let Some(life) = &mut self.life {
            life.age += frames;
        }
    }

    fn ended(&self) -> bool {
        self.life.as_ref().is_some_and(LifeTheta::ended)
    }

    fn zone_light(&self, name: [u8; 4]) -> ZonePointLight {
        let theta_multiplier = self.theta.value();
        let base_theta = self
            .life
            .as_ref()
            .map_or(self.def.base_theta, |life| life.value(self.def.base_theta));
        let theta = (base_theta * theta_multiplier).max(0.0);
        let [r, g, b, _] = self.def.authored_color;
        let mut color = Vec3::new(r, g, b);
        // A clock-driven light takes its attenuation from its track in the scene feed.
        if theta <= 0.0 && self.theta_track.is_none() {
            color = Vec3::ZERO;
        }
        let [x, y, z] = self.def.base_position;
        ZonePointLight {
            light_id: u32::from_le_bytes(name),
            world_pos: mzb_to_bevy(kuluu_snapshot::Vec3 { x, y, z }),
            color,
            range: (self.def.base_range * self.range.value()).max(0.0),
            attenuation: if theta > 0.0 { theta.recip() } else { 1.0 },
            theta_track: self.theta_track.clone(),
            theta_multiplier,
            color_tracks: Default::default(),
            fade: self.def.fade,
        }
    }
}

#[derive(Resource, Default)]
pub(super) struct RoutineLights {
    lights: HashMap<(Entity, [u8; 4]), RoutineLight>,
    zone_file: Option<u32>,
}

fn point_light(
    assets: &ActionAssets,
    local_dir: [u8; 4],
    id: [u8; 4],
) -> Option<(PointLightDef, Option<Arc<KeyFrameTrack>>)> {
    let def = *assets.point_lights.get(&(local_dir, id))?;
    let track = def
        .theta_track
        .and_then(|name| light_track(assets, local_dir, name))
        .map(|t| Arc::new(t.clone()));
    Some((def, track))
}

fn light_track(assets: &ActionAssets, local_dir: [u8; 4], name: [u8; 4]) -> Option<&KeyFrameTrack> {
    assets
        .keyframes_by_dir
        .get(&(local_dir, name))
        .or_else(|| assets.keyframes.get(&name))
}

fn born_light(assets: &ActionAssets, local_dir: [u8; 4], id: [u8; 4]) -> Option<RoutineLight> {
    let def = *assets.point_lights.get(&(local_dir, id))?;
    let track = light_track(assets, local_dir, def.life?.theta_track);
    RoutineLight::born(def, track)
}

pub(super) fn register(app: &mut App) {
    app.init_resource::<RoutineLights>()
        .init_resource::<RoutineDrivenLights>()
        .add_systems(
            Update,
            drive_routine_lights.after(super::tick_active_schedulers),
        );
}

pub(super) fn drive_routine_lights(
    time: Res<Time>,
    routine_clock: Option<Res<RoutineClock>>,
    zone_lights: Option<Res<ZonePointLights>>,
    mut events: MessageReader<SchedulerStageEvent>,
    q_scheds: Query<&ActiveSchedulers>,
    q_assets: Query<&ActionAssets>,
    q_alive: Query<()>,
    mut lights: ResMut<RoutineLights>,
    mut driven: ResMut<RoutineDrivenLights>,
) {
    let zone_file = zone_lights.and_then(|z| z.file_id);
    if lights.zone_file != zone_file {
        lights.zone_file = zone_file;
        lights.lights.clear();
    }
    lights
        .lights
        .retain(|(owner, _), _| q_alive.contains(*owner));
    let frames = routine_delta_secs(&time, routine_clock.as_deref()) * ROUTINE_FPS;
    lights.lights.retain(|_, light| {
        light.advance(frames);
        !light.ended()
    });
    for ev in events.read() {
        let stage = ev.stage.stage;
        let ramp_target = stage.light_multiplier;
        let key = (ev.actor, stage.id);
        if matches!(
            stage.kind,
            StageKind::ParticleDampen | StageKind::GeneratorHandOff
        ) {
            if lights.lights.get(&key).is_some_and(|l| l.life.is_some()) {
                lights.lights.remove(&key);
            }
            continue;
        }
        if ramp_target.is_none() && stage.kind != StageKind::Particle {
            continue;
        }
        let assets = stage_dat_assets(ev, q_scheds.get(ev.actor).ok(), q_assets.get(ev.actor).ok());
        let Some(to) = ramp_target else {
            lights.lights.remove(&key);
            // A negative duration starts no element.
            let born = (stage.duration_frames >= 0)
                .then(|| assets.and_then(|a| born_light(a, stage.local_dir, stage.id)))
                .flatten();
            if let Some(light) = born {
                lights.lights.insert(key, light);
            }
            continue;
        };
        let Some((def, track)) = assets.and_then(|a| point_light(a, stage.local_dir, stage.id))
        else {
            continue;
        };
        if def.life.is_some() && !lights.lights.contains_key(&key) {
            continue;
        }
        let light = lights
            .lights
            .entry(key)
            .or_insert_with(|| RoutineLight::new(def, track));
        let duration = f32::from(stage.duration_u16());
        match stage.kind {
            StageKind::PointLightThetaRamp => light.theta.retarget(to, duration),
            StageKind::PointLightRangeRamp => light.range.retarget(to, duration),
            _ => {}
        }
    }
    driven.lights.clear();
    driven.lights.extend(
        lights
            .lights
            .iter()
            .map(|(&(_, name), light)| light.zone_light(name)),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffxi_dat::generator::PointLightLife;
    use ffxi_dat::particle_gen::KeyFrameCurve;

    // Zone 16 `_0g1/wg01/f010`: range 16 and theta 20, both multipliers 0 at start.
    fn door_light() -> PointLightDef {
        PointLightDef {
            range: 0.0,
            attenuation: 1.0,
            theta_multiplier: 0.0,
            theta_track: None,
            color: [0.0; 4],
            base_position: [-280.0, -3.0, 280.0],
            authored_color: [0.5, 1.0, 0.75, 0.5],
            base_range: 16.0,
            base_theta: 20.0,
            range_multiplier: 0.0,
            color_tracks: [None; 3],
            fade: Default::default(),
            life: None,
        }
    }

    // Zone 179 `_evt/tria/p_tu` and the start of its track `lipw`, which jumps when the beam of
    // event 17 appears (routine frames 325 to 350).
    fn beam_light() -> RoutineLight {
        let def = PointLightDef {
            theta_multiplier: 1.0,
            base_position: [360.0, -68.0, -360.0],
            authored_color: [0.0, 1.0, 245.0 / 128.0, 0.5],
            base_range: 500.0,
            base_theta: 0.0,
            range_multiplier: 1.0,
            life: Some(PointLightLife {
                theta_track: *b"lipw",
                curve: KeyFrameCurve::Linear,
                frames: 2000.0,
            }),
            ..door_light()
        };
        let track = KeyFrameTrack {
            points: vec![
                (0.0, 0.0),
                (0.039, 0.0),
                (0.046, 20.0),
                (0.162, 20.0),
                (0.175, 1000.0),
                (1.0, 600.0),
            ],
            curve: KeyFrameCurve::Linear,
        };
        RoutineLight::born(def, Some(&track)).unwrap()
    }

    #[test]
    fn a_life_driven_light_follows_its_track_and_ends_with_its_element() {
        let mut light = beam_light();
        assert_eq!(light.zone_light(*b"p_tu").color, Vec3::ZERO);

        light.advance(200.0);
        let before_beam = light.zone_light(*b"p_tu");
        assert_eq!(before_beam.color, Vec3::new(0.0, 1.0, 245.0 / 128.0));
        assert_eq!(before_beam.range, 500.0);
        assert!((before_beam.attenuation - 1.0 / 20.0).abs() < 1e-6);

        light.advance(150.0);
        assert!((light.zone_light(*b"p_tu").attenuation - 1.0 / 1000.0).abs() < 1e-6);
        assert!(!light.ended());

        light.advance(1650.0);
        assert!(light.ended());
    }

    #[test]
    fn a_life_driven_light_needs_its_track() {
        assert!(RoutineLight::born(beam_light().def, None).is_none());
        assert!(RoutineLight::born(door_light(), None).is_none());
    }

    // `ws01` ramps theta to 1 over 40 frames and range to 1 over 5; `wk01` ramps theta to 0
    // over 200.
    #[test]
    fn door_light_ramps_up_on_open_and_goes_dark_on_close() {
        let mut light = RoutineLight::new(door_light(), None);
        let at_start = light.zone_light(*b"f010");
        assert_eq!(at_start.range, 0.0);
        assert_eq!(at_start.color, Vec3::ZERO);

        light.theta.retarget(1.0, 40.0);
        light.range.retarget(1.0, 5.0);
        light.theta.advance(20.0);
        light.range.advance(20.0);
        let halfway = light.zone_light(*b"f010");
        assert_eq!(halfway.range, 16.0);
        assert_eq!(halfway.attenuation, 1.0 / 10.0);
        assert_eq!(halfway.color, Vec3::new(0.5, 1.0, 0.75));

        light.theta.advance(100.0);
        assert_eq!(light.zone_light(*b"f010").attenuation, 1.0 / 20.0);

        light.theta.retarget(0.0, 200.0);
        light.theta.advance(200.0);
        assert_eq!(light.zone_light(*b"f010").color, Vec3::ZERO);
    }

    #[test]
    fn a_ramp_of_no_frames_takes_its_target_at_once() {
        let mut ramp = Ramp::held(0.0);
        ramp.retarget(0.7, 0.0);
        assert_eq!(ramp.value(), 0.7);
    }
}
