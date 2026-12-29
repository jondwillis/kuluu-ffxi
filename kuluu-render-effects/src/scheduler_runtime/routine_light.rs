//! Point lights that a routine drives
//! (docs/zone-light-start-rule-static-read-implement-2d89-w28-20261228.json).
//!
//! A light is dark until something starts it: the load of its file for an auto-run generator,
//! else a particle stage, a hand-off stage or the end of another light. Its tracks run over the
//! life of its element. A continuous light goes round, a light with life 0 holds, and any other
//! ends with its life and starts the light that its generator names for that.
//!
//! The 0x6F and 0x70 ramp stages move the multipliers of a living element
//! (docs/door-routine-light-stage-research-implement-8d80-w28-20261223.json). A dampen or
//! hand-off stage destroys the element. The end of a routine does not. Kuluu also ends a light
//! with the entity whose routine started it, and with the zone.

use std::collections::hash_map::Entry;
use std::collections::HashMap;
use std::sync::Arc;

use bevy::prelude::*;
use ffxi_dat::generator::PointLightDef;
use ffxi_dat::particle_gen::KeyFrameTrack;
use ffxi_dat::scheduler::{SchedulerStage, StageKind};
use kuluu_render_actors::routine_timeline::{
    routine_delta_secs, stage_dat_assets, ActiveSchedulers, RoutineClock, SchedulerStageEvent,
};
use kuluu_render_core::coords::mzb_to_bevy;
use kuluu_render_core::frame_clock::ROUTINE_FPS;
use kuluu_render_gfx::action_assets::ActionAssets;
use kuluu_render_gfx::zone_point_lights::{
    LightElement, LightLife, RoutineDrivenLights, ZonePointLight, ZonePointLights,
};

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

#[derive(Debug, Clone)]
struct RoutineLight {
    /// The light goes when this entity does.
    owner: Entity,
    /// The directory of its generator.
    directory: [u8; 4],
    def: PointLightDef,
    life: Option<LightLife>,
    /// Routine frames since this light's first element started.
    age: f64,
    theta_track: Option<Arc<KeyFrameTrack>>,
    color_tracks: [Option<Arc<KeyFrameTrack>>; 3],
    theta: Ramp,
    range: Ramp,
    /// A stage destroyed the element. Kept for a light that runs from load, whose zone light
    /// would come back without it.
    destroyed: bool,
    /// The light that takes over when this one's life ends.
    successor: Option<Box<([u8; 4], RoutineLight)>>,
}

/// What an element born from this one can take over.
#[derive(Debug, Clone, Copy)]
struct ParentElement {
    /// In DAT axes.
    position: [f32; 3],
    color: [f32; 4],
    theta: f32,
    range: f32,
}

impl RoutineLight {
    /// The light of a fresh element. None when `find` does not know its theta track.
    fn start<'a>(
        owner: Entity,
        directory: [u8; 4],
        def: PointLightDef,
        find: impl Fn([u8; 4]) -> Option<&'a KeyFrameTrack>,
    ) -> Option<Self> {
        let life = match def.life {
            Some(_) => Some(LightLife::new(&def, &find)?),
            None => None,
        };
        let clock = |name: Option<[u8; 4]>| Some(Arc::new(find(name?)?.clone()));
        Some(Self {
            owner,
            directory,
            def,
            life,
            age: 0.0,
            theta_track: clock(def.theta_track),
            color_tracks: def.color_tracks.map(clock),
            theta: Ramp::held(def.theta_multiplier),
            range: Ramp::held(def.range_multiplier),
            destroyed: false,
            successor: None,
        })
    }

    /// This light with the values that its generator takes from `parent`.
    fn born_from(mut self, parent: &ParentElement) -> Self {
        let def = &mut self.def;
        if def.parent.position {
            for (axis, base) in def.base_position.iter_mut().zip(parent.position) {
                *axis += base;
            }
        }
        if def.parent.color {
            def.authored_color = parent.color;
        }
        if def.parent.theta {
            def.base_theta = parent.theta;
        }
        if def.parent.range {
            def.base_range = parent.range;
        }
        if let Some(life) = &mut self.life {
            life.rebase(&self.def);
        }
        self
    }

    fn advance(&mut self, frames: f32) {
        self.theta.advance(frames);
        self.range.advance(frames);
        self.age += f64::from(frames);
    }

    fn ended(&self) -> bool {
        self.life.as_ref().is_some_and(|life| life.ended(self.age))
    }

    /// The last values of this light's element, for the light that takes over from it.
    fn as_parent(&self) -> ParentElement {
        let mut position = self.def.base_position;
        let mut color = self.def.authored_color;
        let (mut theta, mut range) = (self.def.base_theta, self.def.base_range);
        if let Some(life) = &self.life {
            let age = life.last_age(self.age);
            for (axis, offset) in position.iter_mut().zip(life.dat_offset(age)) {
                *axis += offset;
            }
            let mut tinted = Vec3::new(color[0], color[1], color[2]);
            life.tint(age, &mut tinted);
            color[..3].copy_from_slice(&tinted.to_array());
            (theta, range) = life.at(age).unwrap_or((theta, range));
        }
        ParentElement {
            position,
            color,
            theta,
            range,
        }
    }

    fn zone_light(&self, name: [u8; 4]) -> ZonePointLight {
        let life = self.life.as_ref();
        let theta_multiplier = life
            .and_then(|life| life.theta_multiplier(self.age))
            .unwrap_or_else(|| self.theta.value());
        let (base_theta, base_range) = life
            .map_or((self.def.base_theta, self.def.base_range), |life| {
                life.at(self.age).unwrap_or_default()
            });
        let theta = (base_theta * theta_multiplier).max(0.0);
        let [r, g, b, _] = self.def.authored_color;
        let mut color = Vec3::new(r, g, b);
        if let Some(life) = life {
            life.tint(self.age, &mut color);
        }
        // A clock-driven light takes its attenuation from its track in the scene feed.
        if self.destroyed || (theta <= 0.0 && self.theta_track.is_none()) {
            color = Vec3::ZERO;
        }
        let [x, y, z] = self.def.base_position;
        let offset = life.map_or(Vec3::ZERO, |life| life.offset(self.age));
        let live = |track: Option<Arc<KeyFrameTrack>>| track.filter(|_| !self.destroyed);
        ZonePointLight {
            light_id: u32::from_le_bytes(name),
            world_pos: mzb_to_bevy(kuluu_snapshot::Vec3 { x, y, z }) + offset,
            color,
            range: (base_range * self.range.value()).max(0.0),
            attenuation: if theta > 0.0 { theta.recip() } else { 1.0 },
            theta_track: live(self.theta_track.clone()),
            theta_multiplier,
            color_tracks: self.color_tracks.clone().map(live),
            fade: self.def.fade,
            life: None,
            weather: None,
            element: LightElement {
                directory: self.directory,
                age: life.and_then(|life| life.element_age(self.age)),
            },
        }
    }
}

/// The running lights by generator id. The scene has one light for each id, so a new start of an
/// id takes the place of the light before it, whichever routine started that one.
#[derive(Resource, Default)]
pub(super) struct RoutineLights {
    lights: HashMap<[u8; 4], RoutineLight>,
    zone_file: Option<u32>,
}

fn light_track(assets: &ActionAssets, local_dir: [u8; 4], name: [u8; 4]) -> Option<&KeyFrameTrack> {
    assets
        .keyframes_by_dir
        .get(&(local_dir, name))
        .or_else(|| assets.keyframes.get(&name))
}

/// Starts generator `id` of `local_dir`. No shipped light has a successor with its own successor.
fn start_light(
    assets: &ActionAssets,
    owner: Entity,
    local_dir: [u8; 4],
    id: [u8; 4],
) -> Option<RoutineLight> {
    let start = |id: [u8; 4]| {
        let def = *assets.point_lights.get(&(local_dir, id))?;
        RoutineLight::start(owner, local_dir, def, |name| {
            light_track(assets, local_dir, name)
        })
    };
    let light = start(id)?;
    let successor = light
        .def
        .expiry_child
        .and_then(|child| Some(Box::new((child, start(child)?))));
    Some(RoutineLight { successor, ..light })
}

impl RoutineLights {
    fn advance(&mut self, frames: f32) {
        let mut born = Vec::new();
        self.lights.retain(|_, light| {
            light.advance(frames);
            // A dampened light stays dark and births nothing until a stage starts it again.
            if light.destroyed || !light.ended() {
                return true;
            }
            if let Some(successor) = light.successor.take() {
                let (id, next) = *successor;
                born.push((id, next.born_from(&light.as_parent())));
            }
            false
        });
        self.lights.extend(born);
    }

    /// Destroys the element of `id`. A light that runs from load stays dark until its next start.
    fn destroy(&mut self, id: [u8; 4], auto_run: impl FnOnce() -> Option<RoutineLight>) {
        match self.lights.entry(id) {
            Entry::Occupied(mut light) if light.get().def.auto_run => {
                light.get_mut().destroyed = true;
            }
            Entry::Occupied(light) => {
                light.remove();
            }
            Entry::Vacant(slot) => {
                if let Some(light) = auto_run() {
                    slot.insert(RoutineLight {
                        destroyed: true,
                        ..light
                    });
                }
            }
        }
    }

    /// Applies one routine stage of `owner`. Other stages change no light.
    fn play(&mut self, owner: Entity, stage: &SchedulerStage, assets: Option<&ActionAssets>) {
        let start = |id: [u8; 4]| start_light(assets?, owner, stage.local_dir, id);
        let running = || start(stage.id).filter(|light| light.def.auto_run);
        match stage.kind {
            // A negative duration starts no element.
            StageKind::Particle if stage.duration_frames >= 0 => {
                if let Some(light) = start(stage.id) {
                    self.lights.insert(stage.id, light);
                }
            }
            StageKind::ParticleDampen => self.destroy(stage.id, running),
            StageKind::GeneratorHandOff => {
                let parent = self
                    .lights
                    .get(&stage.id)
                    .filter(|light| !light.destroyed)
                    .map(RoutineLight::as_parent);
                self.destroy(stage.id, running);
                let next = parent.and_then(|parent| {
                    let id = stage.hand_off_to?;
                    Some((id, start(id)?.born_from(&parent)))
                });
                self.lights.extend(next);
            }
            StageKind::PointLightThetaRamp | StageKind::PointLightRangeRamp => {
                let Some(to) = stage.light_multiplier else {
                    return;
                };
                // A ramp moves a living element only.
                let light = match self.lights.entry(stage.id) {
                    Entry::Occupied(light) => light.into_mut(),
                    Entry::Vacant(slot) => match running() {
                        Some(light) => slot.insert(light),
                        None => return,
                    },
                };
                let duration = f32::from(stage.duration_u16());
                if stage.kind == StageKind::PointLightThetaRamp {
                    light.theta.retarget(to, duration);
                } else {
                    light.range.retarget(to, duration);
                }
            }
            _ => {}
        }
    }
}

/// Starts, ramps and ends the point lights of routine stages. Without it a light that a routine
/// starts stays dark.
pub struct RoutineLightPlugin;

impl Plugin for RoutineLightPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<RoutineLights>()
            .init_resource::<RoutineDrivenLights>()
            .add_systems(
                Update,
                drive_routine_lights.after(super::tick_active_schedulers),
            );
    }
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
        // A zone routine can start before the zone's own lights load; its lights stay.
        if lights.zone_file.is_some() {
            lights.lights.clear();
        }
        lights.zone_file = zone_file;
    }
    lights
        .lights
        .retain(|_, light| q_alive.contains(light.owner));
    let frames = routine_delta_secs(&time, routine_clock.as_deref()) * ROUTINE_FPS;
    lights.advance(frames);
    for ev in events.read() {
        let assets = stage_dat_assets(ev, q_scheds.get(ev.actor).ok(), q_assets.get(ev.actor).ok());
        lights.play(ev.actor, &ev.stage.stage, assets);
    }
    driven.lights.clear();
    driven.lights.extend(
        lights
            .lights
            .iter()
            .map(|(&name, light)| light.zone_light(name)),
    );
}

#[cfg(test)]
mod tests {
    use super::super::event_routine_tests::stage;
    use super::*;
    use ffxi_dat::generator::{PointLightLife, PointLightParent, PointLightTrack};
    use ffxi_dat::particle_gen::KeyFrameCurve;
    use ffxi_dat::scheduler::Scheduler;

    const DIR: [u8; 4] = ffxi_dat::scheduler::NO_LOCAL_DIR;
    const OWNER: Entity = Entity::PLACEHOLDER;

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
            auto_run: true,
            expiry_child: None,
            parent: PointLightParent::default(),
        }
    }

    fn life(theta: Option<[u8; 4]>, frames: f32, repeat: Option<f32>) -> PointLightLife {
        PointLightLife {
            theta: theta.map(|id| PointLightTrack {
                id,
                curve: KeyFrameCurve::Linear,
            }),
            range: None,
            position: [None; 3],
            color: [None; 3],
            theta_multiplier: None,
            frames,
            repeat,
        }
    }

    fn track(points: Vec<(f32, f32)>) -> KeyFrameTrack {
        KeyFrameTrack {
            points,
            curve: KeyFrameCurve::Linear,
        }
    }

    fn start(def: PointLightDef, keys: &KeyFrameTrack) -> RoutineLight {
        RoutineLight::start(OWNER, DIR, def, |_| Some(keys)).unwrap()
    }

    // Zone 179 `_evt/tria/p_tu` and the start of its track `lipw`, which jumps when the beam of
    // event 17 appears (routine frames 325 to 350).
    fn beam_light() -> PointLightDef {
        PointLightDef {
            theta_multiplier: 1.0,
            base_position: [360.0, -68.0, -360.0],
            authored_color: [0.0, 1.0, 245.0 / 128.0, 0.5],
            base_range: 500.0,
            base_theta: 0.0,
            range_multiplier: 1.0,
            life: Some(life(Some(*b"lipw"), 2000.0, None)),
            auto_run: false,
            ..door_light()
        }
    }

    fn beam_track() -> KeyFrameTrack {
        track(vec![
            (0.0, 0.0),
            (0.039, 0.0),
            (0.046, 20.0),
            (0.162, 20.0),
            (0.175, 1000.0),
            (1.0, 600.0),
        ])
    }

    fn theta(light: &RoutineLight) -> f32 {
        light.zone_light(*b"ligt").attenuation.recip()
    }

    fn is_dark(light: &RoutineLight) -> bool {
        light.zone_light(*b"ligt").color == Vec3::ZERO
    }

    #[test]
    fn a_life_driven_light_follows_its_track_and_ends_with_its_element() {
        let mut light = start(beam_light(), &beam_track());
        assert!(is_dark(&light));

        light.advance(200.0);
        let before_beam = light.zone_light(*b"p_tu");
        assert_eq!(before_beam.color, Vec3::new(0.0, 1.0, 245.0 / 128.0));
        assert_eq!(before_beam.range, 500.0);
        assert!((before_beam.attenuation - 1.0 / 20.0).abs() < 1e-6);

        light.advance(150.0);
        assert!((theta(&light) - 1000.0).abs() < 0.1);
        assert!(!light.ended());

        light.advance(1650.0);
        assert!(light.ended());
    }

    #[test]
    fn a_life_driven_light_needs_its_theta_track() {
        assert!(RoutineLight::start(OWNER, DIR, beam_light(), |_| None).is_none());
        assert!(RoutineLight::start(OWNER, DIR, door_light(), |_| None).is_some());
    }

    #[test]
    fn a_continuous_light_goes_round_until_a_stage_ends_it() {
        let def = PointLightDef {
            base_theta: 4.0,
            life: Some(life(Some(*b"lipw"), 2000.0, Some(2000.0))),
            ..beam_light()
        };
        let mut light = start(def, &track(vec![(0.0, 0.0), (0.5, 64.0), (1.0, 4.0)]));
        assert!((theta(&light) - 4.0).abs() < 1e-4);
        light.advance(3000.0);
        assert!(!light.ended());
        assert!((theta(&light) - 64.0).abs() < 1e-3);
    }

    // `ws01` ramps theta to 1 over 40 frames and range to 1 over 5; `wk01` ramps theta to 0
    // over 200.
    #[test]
    fn door_light_ramps_up_on_open_and_goes_dark_on_close() {
        let mut light = start(door_light(), &track(Vec::new()));
        let at_start = light.zone_light(*b"f010");
        assert_eq!(at_start.range, 0.0);
        assert_eq!(at_start.color, Vec3::ZERO);

        light.theta.retarget(1.0, 40.0);
        light.range.retarget(1.0, 5.0);
        light.advance(20.0);
        let halfway = light.zone_light(*b"f010");
        assert_eq!(halfway.range, 16.0);
        assert_eq!(halfway.attenuation, 1.0 / 10.0);
        assert_eq!(halfway.color, Vec3::new(0.5, 1.0, 0.75));

        light.advance(100.0);
        assert_eq!(light.zone_light(*b"f010").attenuation, 1.0 / 20.0);

        light.theta.retarget(0.0, 200.0);
        light.advance(200.0);
        assert!(is_dark(&light));
    }

    #[test]
    fn a_ramp_of_no_frames_takes_its_target_at_once() {
        let mut ramp = Ramp::held(0.0);
        ramp.retarget(0.7, 0.0);
        assert_eq!(ramp.value(), 0.7);
    }

    fn assets(lights: &[(&[u8; 4], PointLightDef)]) -> ActionAssets {
        let mut assets = ActionAssets::default();
        for &(id, def) in lights {
            assets.point_lights.insert((DIR, *id), def);
        }
        assets
    }

    fn play(lights: &mut RoutineLights, assets: &ActionAssets, kind: StageKind, id: &[u8; 4]) {
        let mut stage = stage(0, kind, 0, *id).stage;
        stage.light_multiplier = Some(1.0);
        stage.hand_off_to = Some(*b"next");
        lights.play(OWNER, &stage, Some(assets));
    }

    fn steady(auto_run: bool) -> PointLightDef {
        PointLightDef {
            theta_multiplier: 1.0,
            range_multiplier: 1.0,
            auto_run,
            ..door_light()
        }
    }

    #[test]
    fn a_steady_light_burns_from_its_start_stage_to_its_dampen_stage() {
        let assets = assets(&[(b"lamp", steady(false))]);
        let mut lights = RoutineLights::default();
        play(
            &mut lights,
            &assets,
            StageKind::PointLightThetaRamp,
            b"lamp",
        );
        assert!(lights.lights.is_empty(), "a ramp starts no element");

        play(&mut lights, &assets, StageKind::Particle, b"lamp");
        lights.advance(10_000.0);
        assert!((theta(&lights.lights[b"lamp"]) - 20.0).abs() < 1e-4);

        play(&mut lights, &assets, StageKind::ParticleDampen, b"lamp");
        assert!(lights.lights.is_empty());
    }

    #[test]
    fn a_dampened_light_that_runs_from_load_stays_dark_until_its_next_start() {
        let assets = assets(&[(b"lamp", steady(true))]);
        let mut lights = RoutineLights::default();
        play(&mut lights, &assets, StageKind::ParticleDampen, b"lamp");
        assert!(is_dark(&lights.lights[b"lamp"]));
        play(
            &mut lights,
            &assets,
            StageKind::PointLightThetaRamp,
            b"lamp",
        );
        lights.advance(100.0);
        assert!(is_dark(&lights.lights[b"lamp"]));

        play(&mut lights, &assets, StageKind::Particle, b"lamp");
        assert!(!is_dark(&lights.lights[b"lamp"]));
    }

    #[test]
    fn a_dampened_light_that_runs_from_load_births_no_expiry_child() {
        let lamp = PointLightDef {
            life: Some(life(None, 100.0, None)),
            expiry_child: Some(*b"next"),
            ..steady(true)
        };
        let assets = assets(&[(b"lamp", lamp), (b"next", steady(false))]);
        let mut lights = RoutineLights::default();
        play(&mut lights, &assets, StageKind::ParticleDampen, b"lamp");
        lights.advance(1000.0);
        assert!(!lights.lights.contains_key(b"next"));
        assert!(is_dark(&lights.lights[b"lamp"]));
    }

    #[test]
    fn a_hand_off_moves_the_theta_of_a_living_light_to_the_next_one() {
        let next = PointLightDef {
            base_theta: 3.0,
            parent: PointLightParent {
                theta: true,
                ..PointLightParent::default()
            },
            ..steady(false)
        };
        let assets = assets(&[(b"lamp", steady(false)), (b"next", next)]);
        let mut lights = RoutineLights::default();
        play(&mut lights, &assets, StageKind::GeneratorHandOff, b"lamp");
        assert!(lights.lights.is_empty(), "no living element");

        play(&mut lights, &assets, StageKind::Particle, b"lamp");
        play(&mut lights, &assets, StageKind::GeneratorHandOff, b"lamp");
        assert_eq!(lights.lights.keys().collect::<Vec<_>>(), [b"next"]);
        assert!((theta(&lights.lights[b"next"]) - 20.0).abs() < 1e-4);
    }

    /// Plays the light stages of `routine` and stops at frame `until`.
    fn run(lights: &mut RoutineLights, assets: &ActionAssets, routine: &Scheduler, until: u32) {
        let mut now = 0;
        for timed in routine.stages.iter().filter(|timed| timed.frame <= until) {
            lights.advance(timed.frame.saturating_sub(now) as f32);
            now = now.max(timed.frame);
            lights.play(OWNER, &timed.stage, Some(assets));
        }
        lights.advance((until - now) as f32);
    }

    // Event 17 of zone 179: `siss` starts `p_e2`, which lights the room orange over 440 frames
    // and hands over to the continuous `p_e4`. `sist` ramps `p_e4` to 0 and leaves its element.
    #[test]
    fn real_dat_the_beam_scene_is_orange_from_siss_to_sist() {
        const STELLAR_FULCRUM_DAT: u32 = 279;
        const P_E2_LIFE: u32 = 440;
        const P_E4: [u8; 4] = *b"p_e4";
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let path = root.resolve(STELLAR_FULCRUM_DAT).unwrap().path_under(&root);
        let (routines, assets, _) =
            kuluu_render_gfx::action_assets::parse_action_bytes(&std::fs::read(path).unwrap());
        let routine = |name: &[u8; 4]| routines.iter().find(|r| r.name == *name).unwrap();
        let (siss, sist) = (routine(b"siss"), routine(b"sist"));
        let born = siss
            .stages
            .iter()
            .find(|timed| timed.stage.id == *b"p_e2")
            .unwrap()
            .frame;
        let orange = Vec3::new(170.0, 120.0, 50.0) / 128.0;
        let mut lights = RoutineLights::default();

        run(&mut lights, &assets, siss, born);
        assert!(is_dark(&lights.lights[b"p_e2"]));
        assert!(!lights.lights.contains_key(&P_E4));

        lights.advance((P_E2_LIFE - 20) as f32);
        let rising = &lights.lights[b"p_e2"];
        assert_eq!(rising.zone_light(P_E4).color, orange);
        assert!((79.5..=81.5).contains(&theta(rising)), "{}", theta(rising));

        run(&mut lights, &assets, siss, born + P_E2_LIFE + 5000);
        assert!(!lights.lights.contains_key(b"p_e2"));
        let held = lights.lights[&P_E4].zone_light(P_E4);
        assert_eq!(held.color, orange);
        assert_eq!(held.range, 30.0);
        assert!((held.world_pos - Vec3::new(0.0, 7.428_07, -59.0)).length() < 1e-3);
        assert!((69.5..=80.5).contains(&held.attenuation.recip()));

        let end = sist.stages.iter().map(|timed| timed.frame).max().unwrap();
        run(&mut lights, &assets, sist, end + 200);
        assert!(is_dark(&lights.lights[&P_E4]));

        run(&mut lights, &assets, siss, born + P_E2_LIFE + 100);
        assert!(!is_dark(&lights.lights[&P_E4]));
    }
}
