mod actor_light;
mod attach_light;
mod census;
mod child_frame;
mod child_links;
use child_frame::{
    rebuild_own_frames, refresh_child, AnchorState, FrameTrail, OwnAttach, REFERENCE_TICK_FRAMES,
};
mod day_turn;
mod distortion_mesh;
mod distortion_strength;
mod draw_runs;
mod element_draws;
mod element_follow;
mod emit_gate;
mod generator_tracks;
mod ground_snap;
mod look_target;
mod mesh_parts;
mod occlusion;
mod order_scale;
pub use occlusion::{apply_visible_shares, request_visible_shares};
pub mod position_proxy;
pub use element_draws::attach_particle_element_draws;
pub(crate) use element_draws::SortPoint;
pub use mesh_parts::attach_particle_mesh_parts;
pub(crate) mod draw_filter;
mod haze;
mod projected;
mod rate_tracks;
mod reference_bearing;
mod ring;
pub mod rumble_source;
mod screen_flash;
mod specular;
mod trace_frame;
mod turn_bank;
mod two_point_frame;
mod velocity_tracks;
mod voyage;
mod weighted;

pub use census::{CensusElement, ChunkLabel, GeneratorCensus, GeneratorKind};
pub use haze::{project_zone_haze_fields, spawn_zone_haze_generator};
pub use screen_flash::accumulate_screen_flash;
use specular::is_specular_element;
use specular::specular_layer;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

use ffxi_dat::particle_gen::{
    d3m_halves_untextured_alpha, d3m_tfactor_alpha, DrawBasis, DrawPriority, KeyFrameTrack,
    ParticleBillboard, ParticleGeneratorDef, ParticleMeshKind, PointPick, TransformSlot,
};
#[cfg(test)]
use ffxi_dat::particle_gen::{D3M_BLEND_BYTE_44, D3M_TFACTOR_PROMOTED};
use ffxi_dat::sprite_sheet::ParticleSpriteSheet;
use ffxi_dat::ChunkKind;

use crate::ffxi_particle_material::FfxiParticleMaterial;
use crate::scheduler_runtime::{
    assets_holding, ActionAssets, ActiveSchedulers, GlobalEffectDir, MmbSpriteMesh, RoutineClock,
    SchedulerStageEvent, ROUTINE_FPS,
};
use ffxi_dat::scheduler::{ProxySide, StageKind, NO_LOCAL_DIR};
use kuluu_render_actors::ffxi_actor_render::FfxiRenderActor;
use kuluu_render_core::components::InGameEntity;
use kuluu_render_core::env_flags::env_flag;
#[cfg(test)]
use kuluu_render_core::view_camera::OperatorCamera;
use kuluu_render_core::view_camera::ZoneViewCamera;
pub use kuluu_render_gfx::action_assets::{ActorAutoRunEffects, NoModelLoadStarts};
use kuluu_render_gfx::dat_d3m::{decoded_sky_texture_to_image, decoded_texture_to_image};
use kuluu_render_gfx::mesh_link::{LinkedMesh, ZoneMeshLink, ZoneMeshLookup};
use position_proxy::{PositionProxies, RoutineScope};

// The per-particle TEXTUREFACTOR (F) rides the TANGENT slot: Bevy's material pipeline only
// exposes standard attributes at fixed shader locations (bevy_pbr render/mesh.rs
// MeshPipeline::specialize — position 0, normal 1, uv 2, uv_b 3, tangent 4, color 5), and a
// custom attribute id never reaches the vertex buffer layout. TANGENT is the one standard
// vec4 slot these meshes do not otherwise use; ffxi_particle.wesl reads it at location 4.

// CPU particle simulation. research/xim ParticleGenerator + Particle: a Particle stage (0x02)
// spawns a `LiveGenerator` that streams billboard particles over its window, each integrating
// velocity and following per-particle keyframe tracks (scale/alpha) by life progress. One retained
// mesh entity per generator is rebuilt each frame from its live particles — not an entity per
// particle.
#[derive(Resource, Default)]
pub struct ParticleSimulator {
    generators: Vec<LiveGenerator>,
    // The mesh entities of the generators that age by `mean_step`, not by the frame's own time.
    mean_aged: std::collections::HashSet<Entity>,
    mean_clock: kuluu_render_core::frame_clock::MeanFrameClock,
    mean_step: f32,
    clock: CelestialClock,
    // The zone-view camera eye `sync_particle_meshes` last drew with. The harness census reads
    // it so its distance fade matches the draw; `None` until the first sync.
    camera_pos: Option<Vec3>,
    // The rotation of that same camera, for the census view-space axes.
    camera_rot: Option<Quat>,
    // The zone's voyage matrix in Bevy axes (`VoyageState::frame`), for attach mode 20.
    voyage_frame: Mat4,
    // The loaded zone collision, for the generators that settle their elements on it.
    ground: Option<kuluu_render_gfx::dat_mzb::MzbCollisionGeometry>,
    // The start stages (`LiveGenerator::start_stage`) that event routines wrote in this zone.
    event_stages: std::collections::HashSet<usize>,
    // (actor, generator name, elements) for each instance whose last elements expired in the
    // latest update. A stage 0x3F of the next frame still takes them over.
    expired_elements: Vec<(Entity, [u8; 4], Vec<AnchorState>)>,
}

// The Vana'diel clock inputs the celestial particle opcodes read. research/xim
// ParticleUpdaters.kt: ClockValueUpdater samples its keyframe curve at
// EnvironmentManager.getFullDayInterpolation() (the fraction of the Vana'diel day, NOT the
// particle's life progress); DayOfWeekColorUpdater / MoonPhaseColorUpdater /
// MoonPhaseSpriteSheetUpdater index their tables by the elemental weekday and moon phase.
#[derive(Clone, Copy, Debug)]
pub struct CelestialClock {
    pub day_fraction: f32,
    pub day_of_week: usize,
    pub moon_phase: usize,
    pub lamp_halos_lift: f32,
    pub wash_alpha_lift: f32,
    /// What a lit element (`ParticleGeneratorDef::lit`) is shaded by this frame.
    pub element_light: ElementLight,
    /// What an `environment_lit` generator multiplies the colour of a new element by, and an
    /// `environment_relit` one the saved colour of each element at every update.
    pub environment_light: Option<Vec3>,
}

impl Default for CelestialClock {
    fn default() -> Self {
        Self {
            day_fraction: 0.0,
            day_of_week: 0,
            moon_phase: 0,
            lamp_halos_lift: LAMP_ALPHA_LIFT_DEFAULT,
            wash_alpha_lift: WASH_ALPHA_LIFT_DEFAULT,
            element_light: ElementLight::default(),
            environment_light: None,
        }
    }
}

/// The fixed-function lighting a lit element draws under (CMoElem.cpp CMoElem::PrepDX). The
/// element takes the landscape set of its area: the landscape ambient as D3DRS_AMBIENT plus
/// the sun and moon diffuse lights. The default leaves the vertex colour unchanged, for zones
/// without weather records.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElementLight {
    pub ambient: Vec3,
    /// Each light as a unit vector toward it and its diffuse colour.
    pub lights: [(Vec3, Vec3); 2],
}

impl Default for ElementLight {
    fn default() -> Self {
        Self {
            ambient: Vec3::ONE,
            lights: [(Vec3::Y, Vec3::ZERO); 2],
        }
    }
}

impl ElementLight {
    pub fn from_zone(zone: &kuluu_render_gfx::weather::ZoneDirectionalLighting) -> Self {
        if !zone.valid {
            return Self::default();
        }
        let light = |to: Vec3, color: Vec3, k: f32| {
            let toward = to.normalize_or_zero();
            if toward == Vec3::ZERO {
                (Vec3::Y, Vec3::ZERO)
            } else {
                (toward, color * k.max(0.0))
            }
        };
        Self {
            ambient: zone.ambient_landscape,
            lights: [
                light(zone.sun_dir, zone.sun_color, zone.sun_k),
                light(zone.moon_dir, zone.moon_color, zone.moon_k),
            ],
        }
    }

    /// Direct3D8Manager sets both material sources to D3DMCS_COLOR1, so the vertex colour
    /// is the ambient and diffuse material and its alpha passes through. The material is
    /// the uploaded byte, so a doubled zone-load D3m colour (byte/128) saturates at 1.0
    /// before the lights scale it.
    fn shade(&self, vertex: Vec4, normal: Vec3) -> Vec4 {
        let material = vertex.truncate().min(Vec3::ONE);
        let light = self
            .lights
            .iter()
            .fold(self.ambient, |sum, (toward, diffuse)| {
                sum + *diffuse * normal.dot(*toward).max(0.0)
            });
        (material * light).min(Vec3::ONE).extend(vertex.w)
    }

    fn key(&self) -> [i32; 15] {
        let q = |v: Vec3| v.to_array().map(|c| quantized(c, MESH_KEY_COLOR_QUANTUM));
        let [(t0, d0), (t1, d1)] = self.lights;
        [self.ambient, t0, d0, t1, d1]
            .map(q)
            .concat()
            .try_into()
            .expect("five vectors of three")
    }
}

impl ParticleSimulator {
    pub fn drain_entities(&mut self) -> Vec<Entity> {
        self.generators.drain(..).map(|g| g.entity).collect()
    }

    /// Sets the final-alpha multiplier of the generator spawned as `entity` and of its
    /// child generators. The weather transition fades whole celestial sets this way. The
    /// baked mesh rebuilds when the scaled alpha moves by one colour step.
    pub fn set_generator_alpha_scale(&mut self, entity: Entity, scale: f32) {
        for i in self.owned_generators(entity) {
            self.generators[i].alpha_scale = scale;
        }
    }

    /// Applies a weather's transition weight to the generator spawned as `entity` and its
    /// children. Only generators that author the weather-weight updater (sec3 0x50) fade;
    /// the rest keep full alpha
    /// (docs/weather-generator-transition-observations-20261129.json).
    pub fn set_generator_weather_weight(&mut self, entity: Entity, weight: f32) {
        for i in self.owned_generators(entity) {
            if self.generators[i].def.weather_weighted {
                self.generators[i].alpha_scale = weight;
            }
        }
    }

    /// The birth number of the newest live element of each zone, weather or routine-started
    /// generator, by the generator's draw entity. Actor auto-run and child generators are
    /// absent.
    pub(crate) fn constant_order_births(&self) -> impl Iterator<Item = (Entity, u64)> + '_ {
        self.generators
            .iter()
            .filter(|g| g.birth_ordered)
            .filter_map(|g| Some((g.entity, g.particles.last()?.birth_order)))
    }

    /// The indices of the generator spawned as `entity` and of every generator it spawned.
    fn owned_generators(&self, entity: Entity) -> Vec<usize> {
        let mut owned: Vec<usize> = Vec::new();
        loop {
            let before = owned.len();
            for (i, g) in self.generators.iter().enumerate() {
                let is_owned = g.entity == entity
                    || g.parent.is_some_and(|(parent, _)| owned.contains(&parent));
                if is_owned && !owned.contains(&i) {
                    owned.push(i);
                }
            }
            if owned.len() == before {
                break;
            }
        }
        owned
    }

    pub fn set_celestial_clock(&mut self, mut clock: CelestialClock) {
        clock.lamp_halos_lift = self.clock.lamp_halos_lift;
        clock.wash_alpha_lift = self.clock.wash_alpha_lift;
        clock.environment_light = self.clock.environment_light;
        self.clock = clock;
    }

    pub fn set_environment_light(&mut self, light: Option<Vec3>) {
        self.clock.environment_light = light;
    }

    pub fn set_lamp_halos_lift(&mut self, lift: f32) {
        self.clock.lamp_halos_lift = lift.clamp(0.0, 1.0);
    }

    /// Wall-wash brightness knob: multiplier on the ghu*/li* volumes' authored alpha
    /// (1.0 = exactly as authored).
    pub fn set_wash_alpha_lift(&mut self, lift: f32) {
        self.clock.wash_alpha_lift = lift.clamp(0.0, WASH_ALPHA_LIFT_MAX);
    }

    // The animation-room sliders read and reset these through the simulator; the
    // room's teardown restores the shipped defaults so a tester visit cannot leak a
    // lighting change into a session.
    pub fn reset_test_lighting(&mut self) {
        self.clock.lamp_halos_lift = LAMP_ALPHA_LIFT_DEFAULT;
        self.clock.wash_alpha_lift = WASH_ALPHA_LIFT_DEFAULT;
    }

    pub fn lamp_halos_lift(&self) -> f32 {
        self.clock.lamp_halos_lift
    }

    pub fn wash_alpha_lift(&self) -> f32 {
        self.clock.wash_alpha_lift
    }

    /// The Vana'diel day fraction the time-of-day tracks sample at (the zone lighting's clock —
    /// the ambient mixer multiplies its ToD volume track by this, as retail's ClockValueUpdater does).
    /// Partial contract for the volume track:
    /// docs/reference-citation-formats-particle-gen2-contracts.json.
    pub fn clock(&self) -> CelestialClock {
        self.clock
    }

    /// Re-anchors camera-relative generators to the camera. A camera-attached base (render
    /// state 0x0400) is `(bx, by, -bz)` in view axes (FFXiMain.dll 30261102_0 ElemGenerate VA
    /// 0x100513FD: the inverse view matrix transforms it). The reference view is right-handed
    /// with -Z forward, as Bevy's camera is, so `(0, 0, 10)` sits 10 units ahead. An element
    /// reads this origin once, at spawn (see `Particle::spawn_origin`).
    pub fn set_camera_relative_origins(&mut self, cam_pos: Vec3, cam_rot: Quat) {
        for g in &mut self.generators {
            if !g.camera_relative {
                continue;
            }
            let bp = g.def.base_position;
            g.origin = if g.def.camera_attached_base {
                cam_pos + cam_rot * Vec3::new(bp[0], bp[1], -bp[2])
            } else {
                cam_pos + Vec3::from_array(bp) * g.vel_basis
            };
        }
    }

    // research/xim ParticleGeneratorAttachment / research/xi-model-viewer/ui/js/particle/runtime.js updateAssociatedPosition —
    // a Sun/Moon-attached generator's associated position is the celestial body's position
    // offset by the camera, refreshed every frame so the sky rides with the viewer.
    pub fn set_celestial_origins(&mut self, sun: Vec3, moon: Vec3) {
        use ffxi_dat::particle_gen::AttachType;
        for g in &mut self.generators {
            g.origin = match g.def.attach_type {
                AttachType::Sun => sun,
                AttachType::Moon => moon,
                _ => continue,
            };
        }
    }

    // research/xim EffectRoutineParser.kt parseSection2 StopParticleGeneratorRoutine — emission ceases
    // but the already-live particles play out their lifetime.
    pub fn stop_generator(&mut self, owner: Entity, gen_id: [u8; 4]) {
        self.stop_generator_before(owner, None, gen_id, usize::MAX);
    }

    /// [`Self::stop_generator`] for the stop stage with message id `stage`: generators that a
    /// later stage of the same update started keep running.
    ///
    /// An element with life 0 has no lifetime to play out, so the stop ends it.
    /// No reference observation covers a stop on such an element yet; ending it keeps a
    /// dur=0 cast aura from standing after its `stbk` stop.
    pub fn stop_generator_before(
        &mut self,
        owner: Entity,
        target: Option<Entity>,
        gen_id: [u8; 4],
        stage: usize,
    ) {
        for g in &mut self.generators {
            if g.reached_by(owner, target, gen_id) && g.started_before(stage) {
                g.stopped = true;
                g.drop_endless_elements(false);
            }
        }
    }

    // research/xim EffectRoutineInstance.kt handleParticleEffectDampen — 0x1E ParticleDampen:
    // unlike StopParticle the already-live particles are force-expired at once (their audio
    // fades out there; this engine's particle generators carry no audio).
    pub fn dampen_generator(&mut self, owner: Entity, gen_id: [u8; 4]) {
        self.dampen_generator_before(owner, None, gen_id, usize::MAX);
    }

    /// [`Self::dampen_generator`] for the dampen stage with message id `stage`. A routine that
    /// dampens a generator's leftovers and then restarts it in the same frame keeps the new
    /// instance.
    pub fn dampen_generator_before(
        &mut self,
        owner: Entity,
        target: Option<Entity>,
        gen_id: [u8; 4],
        stage: usize,
    ) {
        for g in &mut self.generators {
            if g.reached_by(owner, target, gen_id) && g.started_before(stage) {
                g.stopped = true;
                g.particles.clear();
            }
        }
    }

    /// Whether the generator whose mesh entity is `entity` holds a live particle.
    pub fn generator_drawn_by_has_particles(&self, entity: Entity) -> bool {
        self.generators
            .iter()
            .any(|g| g.entity == entity && !g.particles.is_empty())
    }

    /// Ages the generator whose mesh entity is `entity` by the reference's mean frame time
    /// ([`kuluu_render_core::frame_clock::MeanFrameClock`]).
    pub fn age_by_mean_frame_time(&mut self, entity: Entity) {
        self.mean_aged.insert(entity);
    }

    fn sample_mean_frames(&mut self, frames: f32) {
        self.mean_step = self.mean_clock.advance(frames);
    }

    /// Stops emission of the generator whose mesh entity is `entity`. Its live particles
    /// play out, and the generator is reaped once they have expired.
    pub fn stop_generator_drawn_by(&mut self, entity: Entity) {
        for g in &mut self.generators {
            if g.entity == entity {
                g.stopped = true;
            }
        }
    }

    /// Moves the origin of the generator whose mesh entity is `entity`. Elements that captured
    /// a birth frame stay where they were born; the others follow.
    pub fn set_origin_drawn_by(&mut self, entity: Entity, origin: Vec3) {
        for g in &mut self.generators {
            if g.entity == entity {
                g.origin = origin;
            }
        }
    }

    /// Ends the generator whose mesh entity is `entity` and clears its live particles.
    pub fn dampen_generator_drawn_by(&mut self, entity: Entity) {
        for g in &mut self.generators {
            if g.entity == entity {
                g.stopped = true;
                g.particles.clear();
            }
        }
    }

    /// Stops every auto-run generator `owner` runs and clears its live particles, as the
    /// reference does when it suspends a gated actor.
    pub fn suspend_auto_run(&mut self, owner: Entity) {
        for g in &mut self.generators {
            if g.auto_owner.is_some_and(|(o, _)| o == owner) {
                g.stopped = true;
                g.particles.clear();
            }
        }
    }

    /// Hides or shows the auto-run generators of `owner`: those its model DAT started and
    /// those its routines started. Hiding clears their live elements. Unlike
    /// [`Self::suspend_auto_run`] it does not stop them, so a later stop stage still ends them
    /// and showing them again resumes only the ones that no stage ended.
    pub fn hide_auto_run(&mut self, owner: Entity, hidden: bool) {
        for g in &mut self.generators {
            let owned = g.auto_owner.is_some_and(|(o, _)| o == owner)
                || (g.auto_run && g.origin_routine.is_some_and(|o| o.owner == owner));
            if owned {
                g.hidden = hidden;
                if hidden {
                    g.particles.clear();
                }
            }
        }
    }

    /// Hides or shows every generator that `owner`'s model or routines started. Hiding clears
    /// their live elements and stops none, so showing resumes them.
    pub fn hide_owner(&mut self, owner: Entity, hidden: bool) {
        for g in &mut self.generators {
            let owned = g.auto_owner.is_some_and(|(o, _)| o == owner)
                || g.stage_origin().is_some_and(|o| o.owner == owner);
            if owned {
                g.hidden = hidden;
                if hidden {
                    g.particles.clear();
                }
            }
        }
    }

    /// Ends every routine generator `owner` started, as the reference does when the actor's
    /// model is released. Finite elements play out; endless ones go with the model.
    pub fn end_owner_routines(&mut self, owner: Entity) {
        self.end_where(|o| o.owner == owner);
    }

    /// Stops every routine generator `owner` started and clears its live elements, with the
    /// child generators those elements hold. Nothing of an entity that the server ended is left
    /// to draw.
    pub fn clear_owner_routines(&mut self, owner: Entity) {
        self.clear_where(|g| g.stage_origin().is_some_and(|o| o.owner == owner));
    }

    /// Stops the auto-run generators of `owner`'s model and clears their live elements. Their
    /// drawn meshes are children of the model root, so they go when the model is released.
    pub fn clear_owner_auto_run(&mut self, owner: Entity) {
        self.clear_where(|g| g.auto_owner.is_some_and(|(o, _)| o == owner));
    }

    /// Clears the routine effects of the zone that is left, with their live elements. The local
    /// player's entity and model stay for the next zone, so `player` keeps the generators of its
    /// own routines and loses only those an event started.
    fn clear_zone_routines(&mut self, player: Option<Entity>) {
        let event_stages = std::mem::take(&mut self.event_stages);
        self.clear_where(|g| {
            g.stage_origin().is_some_and(|o| {
                Some(o.owner) != player
                    || g.start_stage
                        .is_some_and(|stage| event_stages.contains(&stage))
            })
        });
    }

    /// Stops every generator `pred` selects and clears its live elements and their children.
    fn clear_where(&mut self, pred: impl Fn(&LiveGenerator) -> bool) {
        for g in &mut self.generators {
            if pred(g) {
                g.stopped = true;
                let children = g
                    .particles
                    .iter()
                    .flat_map(|p| p.child_gens.iter().copied());
                g.dead_child_gens.extend(children);
                g.particles.clear();
            }
        }
    }

    /// Ends a cast routine that Kuluu tears down without a DAT stage (cast end or interrupt).
    /// Emission stops and finite elements play out. Elements without a life limit go with
    /// it, as they do at owner despawn, because no later stage of that routine can dampen them.
    pub fn stop_routine(&mut self, owner: Entity, routine: [u8; 4]) {
        self.end_where(|o| o.owner == owner && o.routine == routine);
    }

    // A caster that despawns mid-cast (zone-out, death, out of range) never ends its cast pose,
    // so the aura's authored emit window would keep emitting at its last position without this.
    // Elements without a life limit (a stage 0x3F replacement with life 0) would never expire,
    // so they go with their owner.
    pub fn stop_generators_of_dead_owners(&mut self, alive: impl Fn(Entity) -> bool) {
        self.end_where(|o| !alive(o.owner));
    }

    /// Stops every routine generator `pred` selects and drops its elements that would never
    /// expire on their own, relife elements included. Without that an endless child would
    /// outlive the owner as a drawn quad.
    fn end_where(&mut self, pred: impl Fn(&RoutineOrigin) -> bool) {
        self.stop_where(&pred);
        for g in &mut self.generators {
            if g.stage_origin().is_some_and(|o| pred(&o)) {
                g.drop_endless_elements(true);
            }
        }
    }

    /// Ends every live instance of `gen_id` that the stage 0x3F on `owner` replaces and returns
    /// the elements it took over, the parents of the replacement's elements. `template` is the
    /// routine directory's own generator of that name. When it is unattached and persistent, the
    /// hand-off also reaches the instance the zone itself started from that chunk
    /// (docs/waypoint-activation-scheduler-observations-20261129.json rule 1).
    ///
    /// `None` starts no replacement. An empty list starts the replacement on its own: a routine's
    /// instance was there but had built no element
    /// (docs/ship-propeller-hand-off-static-implement-2d89-w267-20261230.json).
    fn take_hand_off_elements(
        &mut self,
        owner: Entity,
        local_dir: [u8; 4],
        gen_id: [u8; 4],
        template: Option<&ParticleGeneratorDef>,
    ) -> Option<Vec<AnchorState>> {
        let template = template.filter(|def| {
            ActorAutoStart::of(def) == Some(ActorAutoStart::ResourceBuild)
                && (def.continuous || def.max_life_frames == 0.0)
        });
        let label = ChunkLabel {
            directory: local_dir,
            name: gen_id,
        };
        let mut routine_elements = Vec::new();
        let mut zone_elements = Vec::new();
        let mut unbuilt_instance = false;
        for g in &mut self.generators {
            let zone_instance = template.is_some_and(|t| {
                g.auto_run
                    && g.auto_owner.is_none()
                    && g.stage_origin().is_none()
                    && g.chunk_label == Some(label)
                    && g.def.mesh_id == t.mesh_id
                    && g.def.base_position == t.base_position
            });
            if !(zone_instance || g.addressed_by(owner, gen_id)) {
                continue;
            }
            // A replacement that has not run its first update yet still owes its elements.
            emit_hand_off(g);
            // The reference hands off from a persistent zone instance directly and creates no
            // replacement of its own there, so only a routine's instance counts.
            unbuilt_instance |= template.is_none() && !g.stopped && g.next_particle_id == 0;
            let elements = if zone_instance {
                &mut zone_elements
            } else {
                &mut routine_elements
            };
            let source: &LiveGenerator = g;
            elements.extend(
                source
                    .particles
                    .iter()
                    .map(|p| AnchorState::handed_off(source, p)),
            );
            g.stopped = true;
            g.particles.clear();
        }
        // The reference has one template instance. A routine start of it is the same
        // instance there, so its copy here adds no elements of its own.
        if !zone_elements.is_empty() {
            return Some(zone_elements);
        }
        if !routine_elements.is_empty() {
            return Some(routine_elements);
        }
        let mut expired = Vec::new();
        self.expired_elements.retain_mut(|(actor, name, elements)| {
            let taken = *actor == owner && *name == gen_id;
            if taken {
                expired.append(elements);
            }
            !taken
        });
        (!expired.is_empty() || unbuilt_instance).then_some(expired)
    }

    // Routine frames advance by the paced clock (34 ms for 2 frames) and element ages by host
    // time, and a long update passes several frames at once. So an element can run out just
    // before a stage 0x3F that the reference fires while it still lives (Water Spirit `aper`:
    // life 124, hand-off at age 120).
    fn record_expired_elements(&mut self) {
        self.expired_elements.clear();
        for g in &mut self.generators {
            if !g.particles.is_empty() || g.expired_in_update.is_empty() {
                continue;
            }
            if let Some((owner, name)) = g.hand_off_address() {
                let elements = std::mem::take(&mut g.expired_in_update);
                self.expired_elements.push((owner, name, elements));
            }
        }
    }

    fn stop_where(&mut self, pred: impl Fn(&RoutineOrigin) -> bool) {
        for g in &mut self.generators {
            if g.stage_origin().is_some_and(|o| pred(&o)) {
                g.stopped = true;
            }
        }
    }
}

// Routine-spawned generators are addressable so a later StopParticle stage (or an interrupted
// cast) can end them: `owner` is the tracked entity the routine ran on, `gen_id` the generator
// chunk id, `routine` the top-level routine the stage was flattened from.
#[derive(Clone, Copy)]
struct RoutineOrigin {
    owner: Entity,
    // The target object of the routine; `None` for an actor auto-run start, which has no routine.
    target: Option<Entity>,
    gen_id: [u8; 4],
    routine: [u8; 4],
}

#[derive(Clone)]
struct SpriteTemplate {
    positions: Vec<Vec3>,
    uvs: Vec<[f32; 2]>,
    indices: Vec<u32>,
    // Stage 0's D argument, one entry per `positions` entry. A particle mesh authors its
    // silhouette and its tint in this gradient rather than in the texture — the home point's
    // `sil` curtain (ROM/3/25.DAT) runs white -> purple (0x433F7D) -> black up each strip, and
    // the black end is what makes an additive plume fade out instead of ending on a lit quad
    // edge. Taking one vertex's colour for the whole mesh flattens all of that.
    colors: Vec<Vec4>,
    // Per `positions` entry; only lit elements read them. D3m, MMB and weighted meshes carry
    // vertex normals; sprite sheets carry none and stay unlit.
    normals: Vec<Vec3>,
    // The index runs of a mesh that draws more than one texture, in draw order; empty for a
    // mesh with one.
    parts: Vec<mesh_parts::TemplatePart>,
}

// The fixed-function colour tables live in ffxi_particle.wesl (per stage, with D3D8 saturation
// after every op): CMoD3m.cpp's TSS blocks for the D3m path (NonZeroTwoTSS textured default,
// NonZeroOneTSS when renderStateFlags 0x1000 drops the texture alpha, ZeroOneTSS untextured) and
// ZoneRenderer.cpp DoD3mDraw supplies the MMB tables.
// D3m templates use byte/128; SpriteSheet and MMB templates use byte/255.
// The factor attribute carries the particle's TEXTUREFACTOR.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum D3mDrawPath {
    // CMoD3m.cpp NonZeroTwoTSS / NonZeroOneTSS (the ignore flag picks between them). A texture
    // that did not resolve stays on this table and reads as white.
    D3m,
    // ZoneRenderer.cpp DoD3mDraw textured tables.
    Mmb,
    // The untextured pair shares one stage table, MODULATE2X/MODULATE4X against TFACTOR:
    // CMoD3m.cpp ZeroOneTSS for a D3m that lists no material, DoD3mDraw's one-stage table for an
    // MMB without its texture. They stay apart because only CMoD3m::Draw promotes TFACTOR alpha.
    D3mUntextured,
    MmbUntextured,
}

/// The stage table of the first draw of a D3m: the untextured one only when the mesh lists no
/// material. [`mesh_parts`] gives each later draw its own. A listed texture that did not resolve
/// keeps the textured table. The Leviathan arrival bands `hyun` name `lev_pop nami    `, which no
/// Img holds; the untextured table left them a faint haze
/// (docs/missing-texture-stage-tables-implement-084c-w801-20261227.json).
fn d3m_draw_path(d3m: &ffxi_dat::d3m::D3m) -> D3mDrawPath {
    if d3m.material_count == 0 {
        D3mDrawPath::D3mUntextured
    } else {
        D3mDrawPath::D3m
    }
}

/// The stage table of a sprite sheet and of a weighted mesh. Neither class has an untextured one.
const SHEET_DRAW_PATH: D3mDrawPath = D3mDrawPath::D3m;

// CMoD3mElem.cpp CMoD3mElem::DoMMBDraw — DoMMBDraw forces the ignore-texture-alpha table at this blend byte,
// whatever the render-state bit says.
const D3M_MMB_FORCE_IGNORE_TEXTURE_ALPHA_BLEND_BYTE: u8 = 0x64;
// On the D3m path, blend byte 0x49 draws a textured subset as a white source with the blend
// DESTCOLOR / SRCALPHA, which brightens the destination by (1 + alpha)
// (docs/particle-mesh-stage-tables-observations-20261129.json, d3m_path textured_blend_0x49).
const D3M_BLEND_BYTE_49: u8 = 0x49;

const LAMP_HALO_INIT_ALPHA_MAX: f32 = 0.2;

pub(crate) fn is_lamp_halo_def(def: &ParticleGeneratorDef) -> bool {
    def.mesh_kind == ParticleMeshKind::SpriteSheet
        && def.blend == ffxi_dat::particle_gen::ParticleBlend::Additive
        && def.tod_color_driven[TOD_ALPHA_CHANNEL]
        && def.init_color[TOD_ALPHA_CHANNEL] <= LAMP_HALO_INIT_ALPHA_MAX
}

const WALL_WASH_MESH_ID: [u8; 4] = *b"ligh";
const PORT_LAMP_GLOW_MESH_ID: [u8; 4] = *b"lt  ";

pub(crate) fn is_lamp_glow_def(def: &ParticleGeneratorDef) -> bool {
    is_lamp_halo_def(def)
        || (matches!(def.mesh_id, WALL_WASH_MESH_ID | PORT_LAMP_GLOW_MESH_ID)
            && def.auto_run
            && def.mesh_kind == ParticleMeshKind::SpriteSheet
            && def.blend == ffxi_dat::particle_gen::ParticleBlend::Additive)
}

pub(crate) fn is_wall_wash_def(def: &ParticleGeneratorDef) -> bool {
    def.mesh_id == WALL_WASH_MESH_ID
        && def.blend == ffxi_dat::particle_gen::ParticleBlend::Additive
        && matches!(
            def.mesh_kind,
            ParticleMeshKind::StaticMesh | ParticleMeshKind::WeightedMesh
        )
}

/// The AnimationTest box's lamps kill switch (panel checkbox): while set, the tick hides every
/// lig* halo billboard (and restores it on uncheck), so the lantern glow sprites draw nothing.
/// Only the box inserts it; without it (a real session) halos render as authored.
#[derive(Resource, Default)]
pub struct LampHalosOff(pub bool);

/// The AnimationTest box's wall-glow kill switch (panel checkbox): while set, the tick hides
/// every additive ligh wash volume (`is_wall_wash_def`) and restores it on uncheck. Only the box
/// inserts it; without it (a real session) the washes render as authored.
#[derive(Resource, Default)]
pub struct WallWashOff(pub bool);

/// Halo suppression marker (AnimationTest lamps/enhance/wall-glow rows): while present,
/// `sync_particle_meshes` keeps the mesh hidden whatever the frustum says — tick runs before the
/// culler, so a direct Visibility write from there would be overwritten every frame. The tick
/// inserts/removes it per checkbox state, live both ways.
#[derive(Component)]
pub struct HaloSuppressed;

pub const LAMP_ALPHA_LIFT_DEFAULT: f32 = 1.0;
// Wall-wash slider seed (1.0 = authored alpha) and ceiling. The seed has to be
// the identity multiplier: it scales authored wash alpha, so any other default
// dims every wall wash in a normal session rather than only inside the tester.
pub const WASH_ALPHA_LIFT_DEFAULT: f32 = 1.0;
pub const WASH_ALPHA_LIFT_MAX: f32 = 2.0;
/// Whether the element takes the stage table that ignores texture alpha. The weighted-mesh
/// element class has one stage list and no such variant, whatever the setup bit says
/// (docs/particle-weighted-mesh-colour-gain-observations-20261219.json, `stage_table`).
pub(crate) fn ignores_texture_alpha(def: &ParticleGeneratorDef, path: D3mDrawPath) -> bool {
    if def.mesh_kind == ParticleMeshKind::WeightedMesh {
        return false;
    }
    def.ignore_texture_alpha
        || (path == D3mDrawPath::Mmb
            && def.blend_byte == D3M_MMB_FORCE_IGNORE_TEXTURE_ALPHA_BLEND_BYTE)
}

/// Whether a textureless D3m takes the halved alpha gain of blend byte 0x44.
pub(crate) fn d3m_untextured_alpha_2x(def: &ParticleGeneratorDef, path: D3mDrawPath) -> bool {
    path == D3mDrawPath::D3mUntextured && d3m_halves_untextured_alpha(def.blend_byte)
}

/// Whether a textured D3m brightens the destination as blend byte 0x49 does.
pub(crate) fn d3m_dest_color_blend(def: &ParticleGeneratorDef, path: D3mDrawPath) -> bool {
    path == D3mDrawPath::D3m && def.blend_byte == D3M_BLEND_BYTE_49
}

// The specular class and the weighted-mesh element class set the element colour as TEXTUREFACTOR
// without the promotion (docs/particle-weighted-mesh-colour-gain-observations-20261219.json).
// So does a sprite sheet (docs/effect-brightness-paired-implement-d433-w331-20261228.json).
fn tfactor_alpha(def: &ParticleGeneratorDef, path: D3mDrawPath, alpha: f32) -> f32 {
    if matches!(path, D3mDrawPath::D3m | D3mDrawPath::D3mUntextured)
        && def.mesh_kind == ParticleMeshKind::StaticMesh
        && !is_specular_element(def)
    {
        d3m_tfactor_alpha(def.blend_byte, alpha)
    } else {
        alpha
    }
}

// research/xim Particle.kt getColor — the day-of-week / moon-phase tints are applied with
// Color.modulateInPlace(c, 2f), a 2x modulate.
const CELESTIAL_MODULATE: f32 = 2.0;
// Index of the alpha channel in the 0x60..0x63 time-of-day track array (0x63 -> 0x3F).
pub(crate) const TOD_ALPHA_CHANNEL: usize = 3;

// The payload a child binding resolves to at parent spawn time. Draw carries everything the
// mesh path needs; the non-draw kinds carry their resolved cues so instantiation calls the
// same arm_* dispatch the routine scheduler uses — a sec2 0x44 binding and a 0x02 stage that
// name the same def behave identically.
#[derive(Clone)]
struct ChildDraw {
    label: ChunkLabel,
    def: ParticleGeneratorDef,
    template: SpriteTemplate,
    sprite_frames: Vec<SpriteTemplate>,
    mat: Handle<FfxiParticleMaterial>,
    draw_path: D3mDrawPath,
    tracks: GeneratorTracks,
    /// The generators that sec2 0x3C links to this one, each a [`ChildPayload::Draw`].
    links: Vec<ChildFactory>,
    /// See [`LiveGenerator::haze_offset`]. A 0x22 child draws no mesh and takes no material.
    haze_offset: Option<f32>,
}

// A generator's keyframe channels, resolved against the DAT's keyframe chunks at spawn.
#[derive(Clone, Default)]
struct GeneratorTracks {
    weights: [Option<KeyFrameTrack>; ffxi_dat::particle_gen::WEIGHTED_MESH_WEIGHTS],
    point_path: Option<(
        std::sync::Arc<ffxi_dat::vehicle::Spline>,
        Option<KeyFrameTrack>,
    )>,
    // The points sec2 0x4E / 0x4F spawn elements on (`with_point_spawn`).
    spawn_points: Option<std::sync::Arc<[[f32; 3]]>>,
    // sec2 0x24..0x26 rotation tracks, armed per axis by sec3 0x12..0x14: each frame the
    // sample at life progress replaces that rotation axis outright.
    rotation: [Option<KeyFrameTrack>; 3],
    scale_x: Option<KeyFrameTrack>,
    scale_y: Option<KeyFrameTrack>,
    scale_z: Option<KeyFrameTrack>,
    // sec2 0x21..0x23 position tracks. Each frame the channel becomes the spawn-time value
    // plus the track sample, with key 0 read as 0 (docs/particle-position-track-spec-20261206.md).
    position_x: Option<KeyFrameTrack>,
    position_y: Option<KeyFrameTrack>,
    position_z: Option<KeyFrameTrack>,
    // The sec2 0x69 velocity-dampener track, resolved only while the sec3 0x44 applier is
    // present — without it nothing samples the track (research/xim ParticleUpdaters.kt
    // VelocityDampener getDampeningFactor: transform.dampeningFactor ?: dampen).
    dampening_factor: Option<KeyFrameTrack>,
    alpha: Option<KeyFrameTrack>,
    // The sec2 0x2E/0x2F texture U/V offset tracks, resolved only for the channels section 3
    // arms (`ParticleGeneratorDef::uv_tracks`).
    uv: [Option<KeyFrameTrack>; 2],
    rate: rate_tracks::RateCurves,
    day_turn: day_turn::DayTurnCurves,
    haze_offset: distortion_strength::Curve,
    velocity: velocity_tracks::VelocityCurves,
    specular: specular::SpecularCurves,
    // The sec2 0x2A..0x2C red, green and blue tracks. FFXiMain.dll (reference-november)
    // samples each at life progress and writes it into that byte of the element colour.
    color: [Option<KeyFrameTrack>; 3],
    // The 0x60..0x63 time-of-day RGBA curves. Sampled at the Vana'diel day fraction, so unlike
    // `alpha` above they do not advance with the particle's own life.
    tod_color: [Option<KeyFrameTrack>; ffxi_dat::particle_gen::TOD_COLOR_CHANNELS],
    // The 0x64..0x66 time-of-day scale curves, resolved only for the axes section 3 arms.
    // Sampled at the Vana'diel day fraction like `tod_color`.
    tod_scale: [Option<KeyFrameTrack>; ffxi_dat::particle_gen::TOD_SCALE_AXES],
    // The section-1 0x04 emission-rate curve, sampled at the generator's life progress.
    emission_rate: Option<KeyFrameTrack>,
    // The section-1 0x17 emission-rate curve, sampled at the Vana'diel day fraction.
    clock_emission_rate: Option<KeyFrameTrack>,
    // The section-1 curves of the generator's own life. A named track that does not resolve is
    // empty, so it writes 0.
    generator: ffxi_dat::particle_gen::GeneratorChannels<KeyFrameTrack>,
}

impl GeneratorTracks {
    // Zone generators fall back to the global tier; an effect-DAT generator passes None and
    // resolves only in the tier that holds its def. `def_dir` is the directory the def was
    // authored in, which scopes each track name before the file-wide tier.
    fn resolve(
        def: &ParticleGeneratorDef,
        def_dir: [u8; 4],
        assets: &ActionAssets,
        global: Option<&ActionAssets>,
    ) -> Self {
        let resolve = |id: Option<[u8; 4]>| keyframe(assets, global, def_dir, id);
        let resolve_curve = |id: Option<[u8; 4]>, curve: ffxi_dat::particle_gen::KeyFrameCurve| {
            resolve(id).map(|mut track| {
                track.curve = curve;
                track
            })
        };
        let resolve_ref = |track: Option<ffxi_dat::particle_gen::TrackRef>| {
            track.and_then(|t| resolve_curve(Some(t.name), t.curve))
        };
        let resolve_or_empty = |track: ffxi_dat::particle_gen::TrackRef| {
            resolve_ref(Some(track)).unwrap_or(KeyFrameTrack {
                points: Vec::new(),
                curve: track.curve,
            })
        };
        GeneratorTracks {
            spawn_points: None,
            weights: std::array::from_fn(|i| {
                def.weight_updaters[i]
                    .then(|| {
                        resolve_curve(
                            def.weighted_mesh_weight_tracks[i],
                            ffxi_dat::particle_gen::KeyFrameCurve::from_flags(def.weight_flags[i]),
                        )
                    })
                    .flatten()
            }),
            point_path: def.point_list_position.and_then(|(track, path)| {
                let key = (def_dir, path);
                let spline = assets
                    .point_lists
                    .get(&key)
                    .or_else(|| global.and_then(|tier| tier.point_lists.get(&key)))?;
                // 0x54 skips an empty track name; the other bindings take the first track for it
                // (docs/charts/effects-stages-and-commands-ignored.md, "A command without a name").
                let track =
                    Some(track).filter(|name| *name != kuluu_render_gfx::action_assets::NO_NAME);
                Some((spline.clone(), resolve(track)))
            }),
            rotation: std::array::from_fn(|i| {
                resolve_curve(def.rotation_tracks[i], def.rotation_track_curves[i])
            }),
            scale_x: resolve_curve(def.scale_x_track, def.scale_track_curves[0]),
            scale_y: resolve_curve(def.scale_y_track, def.scale_track_curves[1]),
            scale_z: resolve_curve(def.scale_z_track, def.scale_track_curves[2]),
            position_x: resolve_curve(def.position_x_track, def.position_track_curves[0]),
            position_y: resolve_curve(def.position_y_track, def.position_track_curves[1]),
            position_z: resolve_curve(def.position_z_track, def.position_track_curves[2]),
            dampening_factor: def
                .dampening_factor_applier
                .then(|| resolve_curve(def.velocity_dampener_track, def.velocity_dampener_curve))
                .flatten(),
            alpha: resolve_curve(def.alpha_track, def.alpha_track_curve),
            uv: std::array::from_fn(|i| resolve_curve(def.uv_tracks[i], def.uv_track_curves[i])),
            rate: rate_tracks::RateCurves::resolve(&def.rate_tracks, resolve_ref),
            day_turn: day_turn::DayTurnCurves::resolve(&def.day_turn_tracks, resolve_ref),
            haze_offset: distortion_strength::Curve::resolve(def.haze_offset_track, resolve_ref),
            velocity: def.velocity_tracks.map(|track| track.map(resolve_or_empty)),
            color: std::array::from_fn(|i| {
                let id = [def.color_r_track, def.color_g_track, def.color_b_track][i];
                resolve_curve(id, def.color_track_curves[i])
            }),
            tod_color: std::array::from_fn(|i| {
                resolve_curve(def.tod_color_tracks[i], def.tod_color_track_curves[i])
            }),
            tod_scale: std::array::from_fn(|axis| {
                def.tod_scale_driven[axis]
                    .then(|| {
                        resolve_curve(def.tod_scale_tracks[axis], def.tod_scale_track_curves[axis])
                    })
                    .flatten()
            }),
            emission_rate: resolve(def.emission_rate_track),
            clock_emission_rate: resolve_curve(
                def.clock_emission_rate_track,
                def.clock_emission_rate_curve,
            ),
            specular: specular::SpecularCurves::resolve(&def.specular_tracks, resolve_or_empty),
            generator: def.generator_tracks.map(|track| resolve_or_empty(*track)),
        }
    }

    // The list often ships only in the global effect DAT (Clarion Call's `sann` is in
    // ROM/0/0.DAT), so `shared` is that tier even where the keyframes resolve without it.
    fn with_point_spawn(
        mut self,
        def: &ParticleGeneratorDef,
        def_dir: [u8; 4],
        assets: &ActionAssets,
        shared: Option<&ActionAssets>,
    ) -> Self {
        self.spawn_points = def.point_spawn.and_then(|spawn| {
            let tiers = std::iter::once(assets).chain(shared);
            if spawn.list == kuluu_render_gfx::action_assets::NO_NAME {
                return tiers
                    .clone()
                    .find_map(|tier| tier.unnamed.point_sets.get(def_dir))
                    .filter(|points| !points.is_empty())
                    .cloned();
            }
            tiers
                .clone()
                .find_map(|tier| tier.point_sets.get(&(def_dir, spawn.list)))
                .or_else(|| {
                    tiers
                        .clone()
                        .find_map(|tier| tier.point_sets_by_name.get(&spawn.list))
                })
                .filter(|points| !points.is_empty())
                .cloned()
        });
        self
    }
}

#[derive(Clone)]
enum ChildPayload {
    Draw(Box<ChildDraw>),
    Sound {
        se_id: u32,
        near: f32,
        far: f32,
        vertical_weight: f32,
        release_frames: f32,
        keep_audible: bool,
    },
    Rumble {
        envelope: ffxi_dat::particle_gen::KeyFrameTrack,
        scale: ffxi_dat::particle_gen::RumbleScale,
        near: f32,
        far: f32,
        camera_factor: f32,
        life_frames: f32,
    },
}

// A child generator resolved at parent spawn time (research/xim ParticleInitializers.kt
// ChildGeneratorSetup), so per-particle instantiation never touches the DAT again. `on_expiry`
// marks a sec4 0x01 binding — one burst when the parent particle dies (research/xim
// ParticleExpirationHandlers.kt EmitChildHandler). `children` are this def's own bindings,
// resolved recursively.
/// The frame a child generator's elements sit in, by the parent op that binds it
/// (docs/point-list-spawn-observations-20261222.json, child_frames).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum ChildPlacement {
    /// sec2 0x44 and the sec4 expiry child: the parent generator's frame.
    #[default]
    Generator,
    /// sec2 0x53 with sec3 0x33: the parent element's rotation inside its own frame.
    Element,
    /// sec2 0x6A with sec3 0x46: the parent element's rotation inside the camera's frame.
    ElementInView,
}

#[derive(Clone)]
struct ChildFactory {
    // The bound generator's name — the trace and diagnostics need it.
    name: [u8; 4],
    on_expiry: bool,
    placement: ChildPlacement,
    payload: ChildPayload,
    children: Vec<ChildFactory>,
}

#[derive(Clone)]
struct LiveGenerator {
    immediate_parent: Option<Entity>,
    def: ParticleGeneratorDef,
    template: SpriteTemplate,
    draw_path: D3mDrawPath,
    // SpriteSheet (0x0E) flipbook frames; empty for a StaticMesh (0x0B) generator. When
    // non-empty each particle picks a frame by life progress in rebuild_mesh (research/xim
    // ParticleUpdaters.kt SpriteSheetFrameUpdater).
    sprite_frames: Vec<SpriteTemplate>,
    tracks: GeneratorTracks,
    origin: Vec3,
    particles: Vec<Particle>,
    emit_accum: f32,
    /// The random extra wait drawn for the next legacy burst (`emission_jitter`).
    emit_jitter: f32,
    /// The emission and particle-lifetime policy selected at spawn.
    emission: EmissionClock,
    age_frames: f32,
    emit_window_frames: f32,
    mesh: Handle<Mesh>,
    // The meshes of `template.parts` after the first, which `mesh` draws.
    part_meshes: Vec<Handle<Mesh>>,
    element_draws: element_draws::ElementDraws,
    entity: Entity,
    // An auto-run generator has no emit window. It emits until a stop or dampen stage
    // addresses it (see `auto_owner` and `origin_routine`). An actor auto-run generator also
    // ends when its mesh entity, a child of the actor root, despawns; a routine-started one
    // ends with its owner (`stop_generators_of_dead_owners`).
    auto_run: bool,
    // A zone or weather generator: its elements rank equal constant keys by birth number.
    birth_ordered: bool,
    // Fixed particle orientation (init_rotation); None = camera billboard.
    orientation: Option<Quat>,
    // The mesh entity is a child of the actor root, so vertex positions are
    // built in the actor's FFXI-local frame instead of world space.
    actor_local: bool,
    // Per-axis sign applied to init_velocity/accel. Actor-local generators integrate
    // in the DAT frame (ONE); world-space generators build positions directly in Bevy
    // space, so velocity gets the same mzb->bevy basis (x,-y,-z) as the origin.
    vel_basis: Vec3,
    origin_routine: Option<RoutineOrigin>,
    /// The routine call that started this generator, whose position proxies place it.
    scope: Option<RoutineScope>,
    /// The target of the routine that started the generator. `None` follows the owner's
    /// [`crate::scheduler_runtime::ActionTarget`].
    stage_target: Option<Entity>,
    /// For a sec4 0x01 expiry child: the owner and routine of the generator that expired into
    /// it, with the child's own name as `gen_id`. Stop, dampen and owner stages reach the child
    /// by the resource they name, not by its parent (rule B of
    /// docs/astral-plinth-generator-rules-static-read-implement-0e8f-w44-20261224.json).
    /// The attach-follow path does not read it.
    expiry_origin: Option<RoutineOrigin>,
    // `(tracked entity, generator id)` of an actor auto-run generator. The actor's own
    // StopParticle and ParticleDampen stages address it by name, as they do a routine-started
    // generator, but it keeps riding its actor root instead of the attach-follow path.
    auto_owner: Option<(Entity, [u8; 4])>,
    stopped: bool,
    // Its actor draws no body (see `AutoRunHold::Hidden`). A hidden generator holds no
    // elements, neither ages nor emits, and still answers stop, dampen and hand-off stages.
    // Clearing the flag lets an unstopped generator emit again.
    hidden: bool,
    // `origin` is rewritten from the camera each frame rather than fixed at spawn.
    camera_relative: bool,
    // Elements live in view space and draw with the element projection
    // (`ParticleGeneratorDef::element_projection`); the camera never moves or culls them.
    camera_space: bool,
    // How far a camera-space mesh element's x and y stretch so the scene projection lands them
    // where the element projection would (`haze::mesh_view_scale`). Set by `sync_particle_meshes`.
    element_xy_scale: f32,
    // The ground footprint of a zone-projected element. Set by `sync_particle_meshes`.
    footprint: Option<projected::Footprint>,
    // research/XIClient/src/XIClient/source/World/Generator/CYyGenerator.cpp CYyGenerator::Idle case 0x0A —
    // outside the generator's authored camera-distance band the frame's emission is skipped.
    // Decided by sync_particle_meshes (the system that sees the camera), read by the next tick;
    // spawn_particle_generators decides it for a routine generator's first update.
    // The emission clock runs on and only the burst is lost (`advance_generator_clocked`).
    emit_culled: bool,
    /// No camera has tested this generator yet, so `emit_culled` is only the state it was started
    /// with. Its emission clock waits, and a generator in range keeps its first burst.
    awaits_camera_test: bool,
    // This step's zone light term, set by `take_zone_light` for a def that reads it.
    environment_light: Option<Vec3>,
    /// The light of the area under the attached actor, for new `actor_lit` elements.
    actor_light: Option<Vec3>,
    // The latest measured share of an element of an `occlusion_box` generator.
    last_share: Option<f32>,
    /// The generator started at the feet of its actor, which it does not name otherwise.
    at_actor_feet: bool,
    // The zone collision, set by `take_ground` for a def that reads it.
    ground: Option<kuluu_render_gfx::dat_mzb::MzbCollisionGeometry>,
    // The Vana'diel day fraction of this step, set by `advance_simulator`.
    day_fraction: f32,
    // Under the zone's `weat` container. FFXiMain.dll 30261102_0 Open() VA 0x10047E0D sets
    // field_DE |= 0x83 there, which thins an unbatched emission (`emission_count`) and halves a
    // batched element's drawn sub-particles (`batched_draw_count`).
    weather_container: bool,
    emit_rng: u64,
    // CYyGenerator.cpp CYyGenerator::ElemGenerate case 0x1F — retail's stepped azimuth indexes
    // the generator's element counter (field_9C), advanced once per emitted element; it resets
    // with the generator (field_9C = 0 at resource load and routine start).
    // Static read: docs/particle-camera-ring-velocity-rotation-billboard-contracts-20261220.md,
    // "Creation 0x1F".
    elements_emitted: u32,
    /// The camera rotation at the last sync, for the 0x1F camera-oriented ring: the ring is
    /// authored in the camera's frame, so the offset is mapped camera->local before it lands
    /// in the generator's local space (retail multiplies the offset chain by the inverse of
    /// attach x view). One sync behind like `emit_culled`
    /// (research/xim ParticleGeneratorParser.kt SphericalPositionVarianceFull).
    /// Static read: docs/particle-camera-ring-velocity-rotation-billboard-contracts-20261220.md,
    /// "Creation 0x1F".
    cam_view: Quat,
    /// The camera position and forward axis at the last sync, in Bevy world space. The sec3
    /// 0x5A scale reads each element's depth along that axis; None before the first sync.
    view_depth_axis: Option<(Vec3, Vec3)>,
    /// The mesh entity's world rotation — the actor root's for actor-local generators, whose
    /// local frame is the actor's FFXI frame; identity otherwise.
    actor_rot: Quat,
    /// The attach frame's rotation and fit vectors (`AttachFrame`); identity and ONE for every
    /// generator kind but the routine-spawned ones.
    frame_rot: Quat,
    position_fit: Vec3,
    model_fit: Vec3,
    /// The sec2 0x01 setup position in the DAT frame, an element offset inside the attach frame
    /// rather than an origin shift. Zero for the zone, weather, camera and unattached auto-run
    /// kinds, whose spawn sites fold it into the origin. A voyage-frame generator takes it back
    /// on its first update.
    setup_position: Vec3,
    /// Set once the first update has put a voyage-frame generator in the voyage matrix.
    voyage_placed: bool,
    /// Set for an attached actor auto-run generator: `track_attached_origins` rebuilds its
    /// attach frame in the actor root's frame. None for every other kind.
    actor_attach: Option<ActorAttach>,
    // The mesh entity's GlobalTransform at the last sync — identity for a world-space generator,
    // the actor root's for an actor-local one. Draw-distance falloff (sec3 0x2E) measures
    // camera-to-particle in true world space, so the particle's local-frame position passes
    // through it before the distance is taken.
    entity_world: GlobalTransform,
    /// Half the linked resource's local bounding box. The sec3 0x2E fade measures from the
    /// camera to the element origin plus this extent's length after the element's scale.
    /// Only the MMB fallback mesh supplies it; other link kinds keep zero until their radius
    /// source is observed.
    bounds_half_extent: Vec3,
    // The owning parent of a child generator: index into ParticleSimulator::generators plus the
    // id of the parent particle. None for top-level generators (research/xim Particle.kt —
    // children live on their parent particle and die with it).
    parent: Option<(usize, u64)>,
    // The anchor particle's state at the last sync; refreshed every frame while `parent` is
    // Some. None for top-level generators.
    anchor: Option<AnchorState>,
    child_placement: ChildPlacement,
    /// The parent generator whose live frame places this child's elements, also after the parent
    /// element dies. Set for a 0x44 child that copies the parent position.
    frame_owner: Option<Entity>,
    /// Set for a sec2 0x9B child, which sits in the frame of its own attach record.
    own_attach: Option<OwnAttach>,
    frame_trail: FrameTrail,
    // This def's child bindings, resolved at spawn (research/xim ParticleInitializers.kt
    // ChildGeneratorSetup + sec4 EmitChildHandler).
    child_factories: Vec<ChildFactory>,
    // Next unique id for a particle of this generator (child generators reference their parent
    // particle by it; ids only need to be unique within one generator).
    next_particle_id: u64,
    // The first particle id with no update since its birth.
    first_newborn_id: u64,
    // The first particle id that this tick leaves undrawn.
    undrawn_from_id: u64,
    // Child-generator indices whose parent particle was reaped this tick, drained by the tick
    // system after advance. The reaper removes these with the parent.
    dead_child_gens: Vec<usize>,
    // Child-generator indices whose parent particle expired this tick. The tick detaches them
    // so their own particles finish their life.
    detached_child_gens: Vec<usize>,
    // sec4 0x01 bursts queued by reap, drained by the tick system after advance.
    pending_expiry_spawns: Vec<ExpirySpawn>,
    // Key of the last BUILT mesh (spawn writes `empty_mesh`, hence `MeshKey::Empty`), so
    // quantization error is bounded by one quantum and never accumulates across skipped frames.
    built_key: MeshKey,
    /// `template_bound_radius`, resolved once at spawn: the unscaled radius of the widest
    /// template/flipbook frame, which `generator_bounds` scales per particle.
    bound_radius: f32,
    /// Owner-set multiplier on every particle's final alpha; 1.0 unless a caller
    /// fades the generator (`ParticleSimulator::set_generator_alpha_scale`).
    alpha_scale: f32,
    /// The elements that a stage 0x3F replacement took over. The first update emits once for
    /// each, with that element as the parent, and stops the generator (`emit_hand_off`).
    hand_off_anchors: Vec<AnchorState>,
    /// The elements the latest update removed because their life ran out, for a generator that
    /// a stage 0x3F can name.
    expired_in_update: Vec<AnchorState>,
    /// The `SchedulerStageEvent` message id of the stage that started this generator. Message
    /// ids follow write order, and a routine writes one frame's stages in DAT order, so a stop
    /// or dampen stage reaches only the generators that stages before it started. `None` for
    /// generators no stage started.
    start_stage: Option<usize>,
    /// The zone DAT chunk this generator was spawned from. Only `census` reads it.
    chunk_label: Option<ChunkLabel>,
    /// The def chunk of a child or expiry generator. Only `census` reads it.
    child_label: Option<ChunkLabel>,
    /// The def id of a generator that a sec2 0x3C immediate link started. It keeps its parent's
    /// routine origin, so stop stages still reach it. Only `census` reads it.
    linked_id: Option<[u8; 4]>,
    /// The directory that holds the def of a routine-started or actor auto-run generator, or
    /// `[0; 4]` when the spawn site does not record one. Only `census` reads it.
    def_directory: [u8; 4],
    /// The authored haze offset of a 0x22 generator. Its elements draw as distortion
    /// fields (`haze`), never as a mesh.
    haze_offset: Option<f32>,
}

/// One sec4 0x01 burst: the dying element, which anchors the child's parent-copy blocks.
#[derive(Clone, Copy)]
struct ExpirySpawn {
    factory: usize,
    anchor: AnchorState,
}

/// How a generator schedules emission and when its particles expire.
#[derive(Clone)]
enum EmissionClock {
    /// The primed accumulator and emit window that unqualified generators keep.
    Legacy,
    /// The original ordinary countdown, lifetime draw and expiry of a qualified item generator.
    Ordinary(OrdinaryEmission),
}

// docs/item-use-particle-lifetime-observations.json ordinary_countdown_contract.
#[derive(Clone)]
struct OrdinaryEmission {
    countdown: f32,
    /// Frames added to the countdown after each burst: interval field plus one.
    period: f32,
    /// The encoded count; each burst emits one more than this.
    count: u32,
    rate: Option<RateControl>,
}

// docs/item-use-rate-track-observations.json rate_contract.
#[derive(Clone)]
struct RateControl {
    /// Resolved in the generator's directory, then the tier's file-wide keyframes.
    /// `None` when neither holds the track.
    curve: Option<KeyFrameTrack>,
    /// The clone replaces the authored initial value with the source encoded count.
    initial: f32,
}

/// The ordinary countdown subtracts at most this many frames per update; age still advances
/// by the full delta.
const ORDINARY_COUNTDOWN_CAP_FRAMES: f32 = 10.0;
/// A live update this close to a whole number of reference ticks counts as that many, when the
/// countdown decides whether a burst is due.
const ORDINARY_TICK_JITTER_FRAMES: f32 = 0.25;
/// Float error allowed in a burst's due age.
const ORDINARY_DUE_EPSILON_FRAMES: f32 = 0.001;
/// A missing or nonpositive rate sample parks the countdown here, which blocks emission.
const RATE_BLOCKED_COUNTDOWN: f32 = 32767.0;
const RATE_INTERVAL_MAX: u32 = 32767;
const RATE_COUNT_MASK: u32 = 0x1FF;
/// Sampled rates are per second of 60 clock frames.
const RATE_FRAMES_PER_SECOND: f32 = 60.0;
/// The reference clamps its frame delta to this many frames
/// (docs/charts/combat-low-frame-rate-clocks.md, "Shared clock").
const REFERENCE_FRAME_DELTA_LIMIT_FRAMES: f32 = 20.0;
/// A particle enters expiry once its remaining life falls below one frame.
const EXPIRY_REMAINING_FRAMES: f32 = 1.0;

impl OrdinaryEmission {
    /// The qualified policy for a scheduled routine stage, or `None` to keep the legacy policy.
    /// It takes ordinary resource ancestry, a zero source clock, and fixed positive life and
    /// period. `tier` holds the generator and its rate track.
    /// docs/routine-stage-emission-window-observations-20261222.json
    fn for_scheduled_stage(
        def: &ParticleGeneratorDef,
        name: [u8; 4],
        def_dir: [u8; 4],
        duration_frames: u16,
        tier: &ActionAssets,
    ) -> Option<Self> {
        use ffxi_dat::particle_gen::ParticleResourceScope;
        let qualified = def.resource_scope == ParticleResourceScope::Ordinary
            && name[0] != b'~'
            && duration_frames > 0
            && def.max_life_frames > 0.0
            && def.life_variance_frames >= 0
            && def.frames_per_emission >= 1.0
            && def.emission_variance == 0.0
            && def.source_clock.is_zero()
            && !def.continuous
            && !def.batched
            && !def.auto_run
            && def.immediate_generators[0].is_none()
            && def.clock_emission_rate_track.is_none()
            && def
                .rate_track
                .is_none_or(|r| r.qualified && r.selector == 0);
        qualified.then(|| OrdinaryEmission {
            countdown: def.source_clock.countdown,
            period: def.frames_per_emission,
            count: def.particles_per_emission,
            rate: def.rate_track.map(|r| RateControl {
                curve: tier.keyframe(def_dir, &r.track).cloned(),
                initial: def.particles_per_emission as f32,
            }),
        })
    }

    // A positive rate sample sets the interval and count, and clamps a larger countdown to the
    // new interval, counted from `tick_offset`. A missing track or a nonpositive sample blocks
    // emission.
    fn sample_rate(&mut self, progress: f32, tick_offset: f32) {
        let Some(rate) = &self.rate else {
            return;
        };
        if progress <= 0.0 {
            return;
        }
        let sampled = rate
            .curve
            .as_ref()
            .map_or(0.0, |curve| curve.sample_from(progress, Some(rate.initial)));
        if sampled <= 0.0 {
            self.countdown = RATE_BLOCKED_COUNTDOWN;
            return;
        }
        // Truncate through a 64-bit integer and keep the low bits, as the contract records.
        let interval =
            ((RATE_FRAMES_PER_SECOND / sampled).trunc() as i64 as u32).min(RATE_INTERVAL_MAX);
        self.period = interval as f32 + 1.0;
        self.count =
            ((sampled * (1.0 / RATE_FRAMES_PER_SECOND)).trunc() as i64 as u32) & RATE_COUNT_MASK;
        // The reference counts whole frames, so a fraction above the interval is not a longer wait.
        if self.countdown.floor() > interval as f32 {
            self.countdown = interval as f32 + tick_offset;
        }
    }
}

// Whether a live update is close enough to whole reference ticks to stand for them.
fn stands_for_ticks(frames: f32) -> bool {
    let ticks = nearest_tick(frames);
    ticks > 0.0 && (frames - ticks).abs() <= ORDINARY_TICK_JITTER_FRAMES
}

fn nearest_tick(age: f32) -> f32 {
    (age / REFERENCE_TICK_FRAMES).round() * REFERENCE_TICK_FRAMES
}

// The countdown value below which a burst is due. The reference steps whole ticks, so a burst
// due exactly on one waits for the next update. A live step a little over a tick would emit it
// one update early; judge it at the nearest tick instead. An update that ends before its
// nearest tick keeps the plain rule, so a burst never fires before its countdown runs out.
fn ordinary_due_threshold(pre_age: f32, frames: f32) -> f32 {
    if !stands_for_ticks(frames) {
        return 0.0;
    }
    let end = pre_age + frames;
    (nearest_tick(end) - end).min(0.0) - ORDINARY_DUE_EPSILON_FRAMES
}

// The window is checked against the pre-update age, and its end is exclusive. The countdown
// drains only while strictly negative. Each update's drain also stops when a budget, which
// starts at the full window and loses one period per burst, reaches the pre-update age.
// The reference ages in whole ticks, so a burst due on the window's last frame is judged at the
// tick boundary at or before it. A fractional frame step would add a burst there.
//
// The countdown of a child generator takes the whole frame, as its parent element's life does, so
// that a stalled frame does not push a burst past the parent's end. The countdown limit then holds
// the number of bursts instead
// (docs/child-generator-long-frame-births-static-read-implement-2d89-w32-20261228.json).
fn advance_ordinary_emission(g: &mut LiveGenerator, pre_age: f32, frames: f32) {
    let window = g.emit_window_frames;
    if g.stopped || pre_age >= window {
        return;
    }
    let EmissionClock::Ordinary(mut clock) =
        std::mem::replace(&mut g.emission, EmissionClock::Legacy)
    else {
        return;
    };
    // The reference samples at a whole tick, so a wait clamped to the interval runs from there
    // (docs/burst-count-hos2-pik3-implement-084c-w525-20261225.json).
    let tick_offset = if stands_for_ticks(frames) {
        nearest_tick(pre_age) - pre_age
    } else {
        0.0
    };
    clock.sample_rate((pre_age / window).min(1.0), tick_offset);
    let tick = frames.round().clamp(1.0, ORDINARY_COUNTDOWN_CAP_FRAMES);
    let mut due = pre_age + clock.countdown;
    let mut bursts_left = u32::MAX;
    if g.parent.is_some() && frames > ORDINARY_COUNTDOWN_CAP_FRAMES {
        clock.countdown -= frames;
        bursts_left = (ORDINARY_COUNTDOWN_CAP_FRAMES / clock.period).ceil() as u32;
    } else {
        clock.countdown -= frames.min(ORDINARY_COUNTDOWN_CAP_FRAMES);
    }
    let mut budget = window;
    let threshold = ordinary_due_threshold(pre_age, frames);
    while clock.countdown < threshold {
        // A culled update skips its bursts but still advances the countdown and budget.
        let reference_age = (due.round() / tick).floor() * tick;
        if bursts_left > 0 && !g.emit_culled && reference_age < window {
            bursts_left -= 1;
            for _ in 0..=clock.count {
                emit_ordinary(g);
            }
        }
        clock.countdown += clock.period;
        due += clock.period;
        budget -= clock.period;
        if budget <= pre_age {
            break;
        }
    }
    g.emission = EmissionClock::Ordinary(clock);
}

// docs/item-use-particle-lifetime-observations.json lifetime_contract: one draw below the bound
// is added to the base life and sets both remaining and total life.
fn emit_ordinary(g: &mut LiveGenerator) {
    let life = varied_life(g);
    emit(g, life);
}

// The base life plus one draw below `life_variance_frames`. A negative bound reads as unsigned.
fn varied_life(g: &mut LiveGenerator) -> f32 {
    let bound = g.def.life_variance_frames;
    let extra = if bound > 0 {
        let bound = f32::from(bound);
        (next_unit(&mut g.emit_rng) * bound)
            .floor()
            .min(bound - 1.0)
    } else if bound < 0 {
        let bound = f32::from(bound as u16);
        (next_unit(&mut g.emit_rng) * bound)
            .floor()
            .min(bound - 1.0)
    } else {
        0.0
    };
    g.def.max_life_frames + extra
}

impl LiveGenerator {
    fn take_zone_light(&mut self, light: Option<Vec3>) {
        let reads = self.def.environment_lit || self.def.environment_relit;
        self.environment_light = light.filter(|_| reads);
    }

    fn updates_at_birth(&self) -> bool {
        !self.auto_run
            && !self.weather_container
            && self.parent.is_none()
            && self.child_label.is_none()
    }

    // A continuous generator replaces its element at once. When the reference first draws the
    // replacement is not established, so it stays drawn from its birth.
    fn hold_back_newborns(&mut self) {
        self.undrawn_from_id = if self.def.continuous {
            u64::MAX
        } else {
            self.first_newborn_id
        };
    }

    // The elements to draw this tick. The newest elements are at the end.
    fn drawn_elements(&self) -> &[Particle] {
        let drawn = self
            .particles
            .partition_point(|p| p.id < self.undrawn_from_id);
        &self.particles[..drawn]
    }

    // A world-space generator primed to emit on its first tick (research/xim
    // ParticleGenerator.kt emit starts framesUntilNextParticle at 0); spawn sites override
    // the fields their kind sets.
    fn new(
        def: ParticleGeneratorDef,
        tracks: GeneratorTracks,
        template: SpriteTemplate,
        sprite_frames: Vec<SpriteTemplate>,
        draw_path: D3mDrawPath,
        mesh: Handle<Mesh>,
        entity: Entity,
        origin: Vec3,
    ) -> Self {
        LiveGenerator {
            immediate_parent: None,
            bound_radius: template_bound_radius(&template, &sprite_frames),
            def,
            template,
            draw_path,
            sprite_frames,
            tracks,
            origin,
            particles: Vec::new(),
            emit_accum: def.frames_per_emission,
            emit_jitter: 0.0,
            emission: EmissionClock::Legacy,
            age_frames: 0.0,
            emit_window_frames: 0.0,
            mesh,
            part_meshes: Vec::new(),
            element_draws: Default::default(),
            entity,
            auto_run: false,
            birth_ordered: false,
            orientation: None,
            actor_local: false,
            // World-space origin, so DAT velocities integrate through the mzb->bevy basis:
            // retail steps elements in FFXI space (CYyGenerator.cpp ElemIdle case 0x02) and
            // the attach matrix carries them to world at draw time.
            // Contract observed (static): docs/reference-citation-effects-particle-contracts.json.
            vel_basis: WORLD_PARTICLE_VEL_BASIS,
            origin_routine: None,
            scope: None,
            stage_target: None,
            expiry_origin: None,
            auto_owner: None,
            stopped: false,
            hidden: false,
            camera_relative: false,
            camera_space: false,
            element_xy_scale: 1.0,
            footprint: None,
            emit_culled: false,
            awaits_camera_test: false,
            environment_light: None,
            actor_light: None,
            last_share: None,
            at_actor_feet: false,
            ground: None,
            day_fraction: 0.0,
            weather_container: false,
            emit_rng: emit_seed(entity),
            elements_emitted: 0,
            cam_view: Quat::IDENTITY,
            view_depth_axis: None,
            actor_rot: Quat::IDENTITY,
            frame_rot: Quat::IDENTITY,
            position_fit: Vec3::ONE,
            model_fit: Vec3::ONE,
            setup_position: Vec3::ZERO,
            voyage_placed: false,
            actor_attach: None,
            entity_world: GlobalTransform::IDENTITY,
            bounds_half_extent: Vec3::ZERO,
            parent: None,
            anchor: None,
            child_placement: ChildPlacement::Generator,
            frame_owner: None,
            own_attach: None,
            frame_trail: FrameTrail::default(),
            child_factories: Vec::new(),
            next_particle_id: 0,
            first_newborn_id: 0,
            undrawn_from_id: u64::MAX,
            dead_child_gens: Vec::new(),
            detached_child_gens: Vec::new(),
            pending_expiry_spawns: Vec::new(),
            built_key: MeshKey::Empty,
            alpha_scale: 1.0,
            hand_off_anchors: Vec::new(),
            expired_in_update: Vec::new(),
            start_stage: None,
            chunk_label: None,
            child_label: None,
            linked_id: None,
            def_directory: [0; 4],
            haze_offset: None,
        }
    }

    /// The stage owner and generator name this generator answers to.
    fn stage_origin(&self) -> Option<RoutineOrigin> {
        self.origin_routine.or(self.expiry_origin)
    }

    // A stop or dampen stage names a generator by its owner and id, whether a routine or the
    // actor's auto-run start began it.
    fn addressed_by(&self, owner: Entity, gen_id: [u8; 4]) -> bool {
        self.stage_origin()
            .is_some_and(|o| o.owner == owner && o.gen_id == gen_id)
            || self.auto_owner == Some((owner, gen_id))
    }

    /// Whether a 0x2D stop or 0x1E dampen stage of `owner`'s routine on `target` ends this
    /// generator. `None` is a stop with no routine, which ends every target's.
    fn reached_by(&self, owner: Entity, target: Option<Entity>, gen_id: [u8; 4]) -> bool {
        if !self.addressed_by(owner, gen_id) {
            return false;
        }
        let def = &self.def;
        stage_reaches_every_target(def.attach_mode, def.continuous, def.max_life_frames)
            || self
                .stage_origin()
                .and_then(|o| o.target)
                .zip(target)
                .is_none_or(|(started, stopped)| started == stopped)
    }

    /// The owner and name by which a stage 0x3F finds this generator.
    fn hand_off_address(&self) -> Option<(Entity, [u8; 4])> {
        self.stage_origin()
            .map(|o| (o.owner, o.gen_id))
            .or(self.auto_owner)
    }

    fn started_before(&self, stage: usize) -> bool {
        self.start_stage.is_none_or(|start| start < stage)
    }

    /// Drops the elements that would never expire on their own: those with element life 0.
    /// With `relife_too`, a relife generator's elements count as well, because it renews
    /// each one that expires. The dropped elements hand their child generators to the reaper.
    fn drop_endless_elements(&mut self, relife_too: bool) {
        let all = relife_too && self.def.relife_on_expiry;
        let endless = |p: &Particle| all || !p.life_frames.is_finite();
        let orphaned: Vec<usize> = self
            .particles
            .iter()
            .filter(|p| endless(p))
            .flat_map(|p| p.child_gens.iter().copied())
            .collect();
        self.dead_child_gens.extend(orphaned);
        self.particles.retain(|p| !endless(p));
    }

    fn place_in(&mut self, frame: &AttachFrame) {
        self.origin = frame.translation;
        self.frame_rot = frame.rotation;
        self.position_fit = frame.position_fit;
        self.model_fit = frame.model_fit;
    }
}

// Spawn-time knobs a zone/weather caller sets that the generator body cannot carry: retail derives
// each of them from where the chunk sits in the DAT tree, not from its own fields.
// element_sort.rs orders equal depth-sort keys by DAT chunk offset; an effect DAT's routines carry
// no such order, so their elements pass this and tie on the key alone.
// The weat/ ancestry walk is a static read
// (docs/particle-weather-sheet-population-observations-20261129.json); the rest is unverified.
pub const NO_DAT_ORDER: usize = 0;

#[derive(Clone, Copy)]
pub struct ZoneGeneratorOptions {
    pub directory: [u8; 4],
    pub camera_relative: bool,
    // The generator chunk's byte offset in the zone DAT (element_sort.rs tie-break).
    pub dat_offset: usize,
    /// Set by the weat/<type>/ precipitation set: see `LiveGenerator::weather_container`.
    pub weather_container: bool,
    /// Set only by the weat/<type>/ celestial set, whose sheets carry FFXI's stored 4-bit alpha
    /// dither at a fixed on-screen size: see `dat_d3m.rs` decoded_sky_texture_to_image.
    pub resolve_alpha_dither: bool,
    /// The generator chunk's own id. The particle census reports it with `directory`.
    pub name: Option<[u8; 4]>,
    /// The generator starts at the feet of an actor, whose area lights it.
    pub at_actor_feet: bool,
}

impl Default for ZoneGeneratorOptions {
    fn default() -> Self {
        Self {
            directory: NO_LOCAL_DIR,
            camera_relative: false,
            dat_offset: NO_DAT_ORDER,
            weather_container: false,
            resolve_alpha_dither: false,
            name: None,
            at_actor_feet: false,
        }
    }
}

// Every element takes the next number at creation and keeps it through a relife. Generators tick
// in start order, which is chunk order for zone generators, so elements born in one tick number
// in that order.
fn next_birth_order() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

#[derive(Clone)]
struct Particle {
    // `next_birth_order`: the higher number is the newer element.
    birth_order: u64,
    pos: Vec3,
    // The spawn-time offset from the generator origin, captured once at emission: the sec2
    // 0x21..0x23 position tracks add their sample to it.
    spawn_pos: Vec3,
    // research/xim Particle.kt updateAssociatedPosition — cameraAttachedBasePosition resolves the offset from the
    // camera only while `age == 0`, so the particle is placed in front of the viewer once and
    // then lives in world space. Carrying the live generator origin instead glues the whole
    // emission to the camera as one rigid sheet that swings out of view on a pitch.
    spawn_origin: Vec3,
    vel: Vec3,
    age_frames: f32,
    life_frames: f32,
    /// Set by the update that ran the element's life out. Its state and age stay as the update
    /// before left them, for the end-of-life readers.
    ended: bool,
    rgb: Vec3,
    scale: Vec2,
    // The spawn-time scale: the scale keyframe track seeds its opening segment from the
    // particle's initial value, captured once (research/xim ParticleUpdaters.kt
    // ProgressValueUpdater — initialValueOverride is set only while null), so it must not
    // drift with the 0x12 growth.
    scale_seed: Vec2,
    /// The spawn angles that seed the rotation tracks.
    rotation_seed: Vec3,
    // The 0x12 scale rate (x/y); zero while the generator's sec3 0x08 scale updater is off
    // (research/xim ParticleUpdaters.kt ScaleUpdater is the only integrator).
    scale_vel: Vec2,
    // The z-axis scale, which only a 3-D weighted mesh reads. It carries the init z-scale plus
    // the 0x11/0x10 variance draws and the 0x12 rate, as the reference's element does.
    scale_z: f32,
    // The spawn-time z scale, seeding the life-progress z track.
    scale_z_seed: f32,
    // The 0x12 z rate, integrated with the x/y rate.
    scale_z_vel: f32,
    // Euler radians, seeded from the generator's 0x09 rotation and turned by its spin
    // (CYyGenerator.cpp CYyGenerator::ElemIdle case 0x05 integrates the 0x0B rate per frame).
    rotation: Vec3,
    // The 0x0B spin rate plus this particle's 0x0C variance draw; zero when the generator's
    // rotation updater is off (research/xim ParticleUpdaters.kt RotationUpdater — the
    // rotation transform's velocity, which holds the 0x0B + 0x0C sum, is what it integrates).
    spin: Vec3,
    // The 0x08/0x41 relative-velocity portion in the integration frame, negated by 0x67
    // (research/xim Particle.kt getTotalVelocity keeps it apart from the 0x02 velocity).
    rel_vel: Vec3,
    // Movement billboards only: the displacement of the last update, in the mesh frame.
    motion: Option<Vec3>,
    bank: turn_bank::Bank,
    // The sec3 0x53 factor (`occlusion`). `None` while nothing measures the visible share.
    occlusion_alpha: Option<f32>,
    // The sec2 0x19 color transform for this element (base plus one 0x1A variance draw per
    // rgb channel), drifted by the sec3 0x0C modifier and applied to the element colour by the
    // sec3 0x0B applier. None while the generator carries no setup.
    color_transform: Option<ColorTransformState>,
    // The colour the element was created with, kept for an `environment_relit` generator: the
    // relight reads it at each update, and the colour tracks start from it.
    unlit_rgb: Option<Vec3>,
    // The alpha that sec2 0x48 copied from the parent element. It replaces the 0x16 alpha.
    copied_alpha: Option<f32>,

    // Some while the generator carries the sec2 0x3D block, which allocates the oscillation slot.
    osc: Option<Oscillation>,
    // Unique within its generator; child generators reference their parent particle by it
    // (research/xim Particle.kt — children live on the parent particle).
    id: u64,
    // Indices into ParticleSimulator::generators of this particle's child generators.
    child_gens: Vec<usize>,
    // Set once an op 0x01 bit 29 element reached the end of its life with child generators; it
    // stays until they hold no element.
    lingering: bool,
    // Child-factory indices awaiting entity spawn, drained by the tick system after emit.
    pending_child_factories: Vec<usize>,
    // The sec3 0x27/0x28 UV-translate: payload x this element's age in frames, from `uv_seed` at
    // spawn.
    uv: Vec2,
    // The spawn offset, which seeds the UV tracks: the parent element's offset after a sec2 0x4A,
    // 0 without it.
    uv_seed: Vec2,
    // The drawn sub-particles of a batched sheet element (`is_batched_sheet`); empty otherwise.
    cloud: Vec<SubParticle>,
    // The generator frame this element captured at emission (`ParticleGeneratorDef::birth_frame`).
    // `element_follow` moves it.
    birth: Option<BirthFrame>,
}

// The generator frame of one element: world = rotation * (local * fit) +
// origin, with the size fit scaling its quad.
#[derive(Clone, Copy)]
struct BirthFrame {
    origin: Vec3,
    rotation: Quat,
    position_fit: Vec3,
    model_fit: Vec3,
}

// The per-element oscillation slot that the sec3 0x29/0x2A/0x2B appliers read
// (docs/reference-citation-effects-particle-contracts.json native_contracts.creation_ops
// oscillation). `amplitude` holds the X/Y/Z amplitudes from 0x3E/0x3F/0x40, each base plus one
// symmetric variance draw; an absent axis stays 0. `heading` is the 0x3D angle
// (`oscillation_heading`) that turns the 0x29 and 0x2B adds in the horizontal plane.
#[derive(Clone)]
struct Oscillation {
    amplitude: [f32; 3],
    heading: f32,
}

// Reference point: the aliases a reference index passes through before the locator table. 54/55 are the
// hand locators and 56-60 the five extra weapon locators. 52/53 are the actor's last touch-floor
// and water-surface points, which this client does not track, so they fall back to the root.
// The reference resolves 48 to the ground under the actor; the table entry here gives the root
// (docs/attach-selector-49-51-static-read-implement-084c-w826-20261227.json).
const MOUNT_FOOTSTEP_JOINTS: std::ops::RangeInclusive<u8> = 52..=53;
const MOUNT_FOOTSTEP_REFERENCE: usize = 0;
const HAND_REFERENCE_ALIASES: std::ops::RangeInclusive<u8> = 54..=55;
const EXTRA_WEAPON_REFERENCE_ALIASES: std::ops::RangeInclusive<u8> = 56..=60;
const EXTRA_WEAPON_REFERENCE_FIRST: usize = 102;
// Reference 51 selects the ring entry nearest the camera eye; 49 and 50 the one nearest the
// other actor.
const CAMERA_NEAREST_REFERENCE: u8 = 51;

fn resolve_reference_alias(reference: u8) -> usize {
    if MOUNT_FOOTSTEP_JOINTS.contains(&reference) {
        MOUNT_FOOTSTEP_REFERENCE
    } else if HAND_REFERENCE_ALIASES.contains(&reference) {
        ffxi_dat::skel::standard_position::LEFT_HAND
            + usize::from(reference - HAND_REFERENCE_ALIASES.start())
    } else if EXTRA_WEAPON_REFERENCE_ALIASES.contains(&reference) {
        EXTRA_WEAPON_REFERENCE_FIRST
            + usize::from(reference - EXTRA_WEAPON_REFERENCE_ALIASES.start())
    } else {
        usize::from(reference)
    }
}

// The mzb->bevy axis mapping (dat_mzb.rs to_bevy) for world-space particle math: FFXI's -Y up
// becomes Bevy +Y up and Z mirrors, so a DAT velocity/spread authored in the FFXI frame lands
// where retail puts it (unverified).
const WORLD_PARTICLE_VEL_BASIS: Vec3 = Vec3::new(1.0, -1.0, -1.0);

// Identified binary (static): the sec3 0x26 handler applies the full payload angle once per
// update, with no frame step. Kuluu counts 60 Hz frames, so 0.5 gives the same rate at the
// 30 FPS baseline (docs/particle-rotator-reflection-static-research-20261202.md section A).
const VELOCITY_ROTATOR_RATE_HALF: f32 = 0.5;

// Identified binary (FFXiMain.dll, reference pin 4cb22de1): the sec3 0x1C/0x1D updaters store
// fmod(sample, 2.0) into the texture offset. Rust `%` keeps the dividend's sign, as fmod does.
const UV_OFFSET_WRAP: f32 = 2.0;

// Per-element colour transform: four signed 16-bit words (R, G, B, A) as the reference keeps
// them, plus the element's alpha byte once the applier has moved it. FFXiMain.dll reference
// pin 4cb22de1: the sec3 0x0C handler (0x1004d822) adds trunc(word x seconds) to each word and
// the sec3 0x0B handler (0x1004d808, helper 0x1003e500) moves each colour byte.
#[derive(Clone, Copy, Debug, PartialEq)]
struct ColorTransformState {
    words: [i16; 4],
    alpha: Option<f32>,
}

// Seconds of one reference update at its 30 FPS; the 0x0C modifier scales by them.
const COLOR_TRANSFORM_UPDATE_SECONDS: f32 = REFERENCE_TICK_FRAMES / 60.0;

// The reference updates that end while an element goes from age `before` to `after`. The 0x0B step
// drops the low byte and the 0x0C step truncates in each update, so a colour that steps with
// Kuluu's own frames would change at a rate that depends on the frame rate.
fn color_transform_updates(before: f32, after: f32) -> u32 {
    let updates =
        |age: f32| ((age + ORDINARY_TICK_JITTER_FRAMES) / REFERENCE_TICK_FRAMES).floor() as u32;
    updates(after).saturating_sub(updates(before))
}

// One 0x0B channel step (helper 0x1003e500): c = clamp((c << 8) + trunc(t x step), 0, 0xffff)
// >> 8. The low eight bits drop every tick, so a small positive t never moves the byte and a
// small negative t lowers it by one. Channels are bytes/255.
fn apply_color_transform_channel(channel: f32, word: i16, step: f32) -> f32 {
    let byte = (channel * 255.0).round().clamp(0.0, 255.0) as i32;
    let fixed = (byte << 8) + (f32::from(word) * step).trunc() as i32;
    (fixed.clamp(0, 0xffff) >> 8) as f32 / 255.0
}

// sec3 0x2F: the velocity slot keeps its length and points along the element's local +X in the
// DAT frame. The order is XYZ even with billboard word bit 0x200
// (docs/particle-camera-ring-velocity-rotation-billboard-contracts-20261220.md, "Section 3 0x2F
// velocity rotation").
fn velocity_along_local_x(p: &Particle, vel_basis: Vec3) -> Vec3 {
    let turn = Quat::from_euler(EulerRot::XYZ, p.rotation.x, p.rotation.y, p.rotation.z);
    turn * (Vec3::X * p.vel.length()) * vel_basis
}

// The sec3 0x26 per-update turn Rx(f2)·Ry(f1)·Rz(f0) in the DAT frame, conjugated into the
// integration frame by `vel_basis` (a diagonal sign flip).
fn velocity_rotator_matrix(amount: [f32; 3], frames: f32, vel_basis: Vec3) -> Mat3 {
    let k = VELOCITY_ROTATOR_RATE_HALF * frames;
    let dat = Mat3::from_rotation_x(amount[2] * k)
        * Mat3::from_rotation_y(amount[1] * k)
        * Mat3::from_rotation_z(amount[0] * k);
    let flip = Mat3::from_diagonal(vel_basis);
    flip * dat * flip
}

/// Everything the attach frame reads from the world: the attach actors' transforms and posed
/// skeletons, and the operator camera for the eye-nearest selector.
#[derive(bevy::ecs::system::SystemParam)]
pub struct AttachQueries<'w, 's> {
    xf: Query<'w, 's, &'static Transform>,
    children: Query<'w, 's, &'static Children>,
    render: Query<'w, 's, &'static FfxiRenderActor>,
    host_bounds: Query<'w, 's, &'static EffectHostBounds>,
    cam: Query<
        'w,
        's,
        (&'static GlobalTransform, Option<&'static Projection>),
        With<ZoneViewCamera>,
    >,
    gate: kuluu_render_core::effect_filter::EffectGate<'w, 's>,
    draw: Option<Res<'w, kuluu_render_gfx::dat_mzb::DrawDistance>>,
    proxies: Option<Res<'w, PositionProxies>>,
    look: look_target::LookTargets<'w, 's>,
}

impl AttachQueries<'_, '_> {
    fn camera_eye(&self) -> Option<Vec3> {
        self.cam.iter().next().map(|(xf, _)| xf.translation())
    }

    fn emit_view(&self) -> Option<emit_gate::EmitView> {
        let (xf, projection) = self.cam.iter().next()?;
        emit_gate::EmitView::new(xf, projection)
    }
}

/// The pose an attach actor was last drawn in, the transform carrying its pose frame (FFXI
/// axes, -Y up) into Bevy world space, and the facing and scale the pose was built under.
#[derive(Clone, Copy)]
struct AttachPose<'a> {
    pose: &'a [Mat4],
    skeleton: &'a ffxi_dat::skel::Skeleton,
    root: bevy::math::Affine3A,
    facing_dir: f32,
    scale: f32,
    /// Whether the model has ever finished a pose pass ([`FfxiRenderActor::pose_evaluated`]).
    /// Until then every bone-attached point except the nameplate is the actor's feet.
    posed: bool,
    /// A pose pass ran and no motion resolved ([`FfxiRenderActor::body_without_motion`]).
    motionless: bool,
}

impl AttachPose<'_> {
    // The actor's facing in Bevy space: the root's rotation stripped of the FFXI->Bevy basis,
    // plus the facing the pose itself was composed under (a yaw about FFXI Y turns the other
    // way once the basis flips that axis).
    fn yaw(&self) -> Quat {
        let (_, rotation, _) = self.root.to_scale_rotation_translation();
        rotation
            * kuluu_render_core::coords::ffxi_to_bevy_basis().inverse()
            * Quat::from_rotation_y(-self.facing_dir)
    }
}

/// The entity a routine runs on and the actor root holding the posed skeleton are not the same
/// entity on the live path — ffxi_actor_render.rs spawn_live_actor parents the root under the
/// wire entity — while the offline harnesses run the routine on the root itself. Doors and any
/// actor whose model has not loaded have no pose at all.
///
/// `Transform`, not `GlobalTransform`, for the same reason spawn_particle_generators reads it for
/// the origin (see scheduler_runtime.rs dispatch_sound_stages): the wire entity is a world root
/// and a frame-0 stage fires on the frame spawn_live_actor inserts the actor root, before
/// PostUpdate has propagated anything — a `GlobalTransform` read there is Ok-but-identity, which
/// would strip the FFXI->Bevy basis off the pose-frame offset and bury the effect under the
/// actor's feet, mirrored. The two local transforms are composed instead, so the basis comes
/// from the root the pose is in.
fn attach_pose<'a>(entity: Entity, q: &'a AttachQueries<'_, '_>) -> Option<AttachPose<'a>> {
    let (actor, holder) = render_holder(entity, q)?;
    let mut root = q.xf.get(entity).ok()?.compute_affine();
    if holder != entity {
        root *= q.xf.get(holder).ok()?.compute_affine();
    }
    Some(AttachPose {
        pose: actor.world_pose(),
        skeleton: &actor.skeleton,
        root,
        facing_dir: actor.facing_dir,
        scale: actor.scale,
        posed: actor.pose_evaluated(),
        motionless: actor.body_without_motion(),
    })
}

// The render actor that poses `entity`: its own, or a child actor root's on the live path.
fn render_holder<'a>(
    entity: Entity,
    q: &'a AttachQueries<'_, '_>,
) -> Option<(&'a FfxiRenderActor, Entity)> {
    q.render
        .get(entity)
        .ok()
        .map(|actor| (actor, entity))
        .or_else(|| {
            q.children
                .get(entity)
                .ok()?
                .iter()
                .find_map(|child| Some((q.render.get(child).ok()?, child)))
        })
}

/// The size of an effect host that has no posed actor, for the fit nibbles of its generators.
/// The reference runs some effects, such as the Geomancer Indi aura, on a prop actor with its
/// own skeleton and model scale (FFXiMain.dll 30261102_0, static research). Kuluu runs such a
/// routine on a bare host entity, so the host carries the prop's first bounding box times its
/// scale here, and the fit reads it as it reads an actor's box.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct EffectHostBounds {
    /// The box x extent times the model scale.
    pub width: f32,
    /// The box y extent times the model scale.
    pub height: f32,
}

/// One actor of an attachment: its feet in Bevy world space, its yaw, and the pose its
/// reference points are read from (None for a door or a model still loading).
#[derive(Clone, Copy)]
struct AttachActor<'a> {
    world: Vec3,
    yaw: Quat,
    /// The fit size of a host with no pose; see [`EffectHostBounds`].
    host_bounds: Option<EffectHostBounds>,
    pose: Option<AttachPose<'a>>,
    /// The Bevy height that every reference point of a fixed-height position proxy takes.
    fixed_height: Option<f32>,
}

impl AttachActor<'_> {
    fn at_fixed_height(&self, point: Vec3) -> Vec3 {
        self.fixed_height.map_or(point, |y| point.with_y(y))
    }
}

// The facing of an owner with no pose. A ship or a static model is placed as a DAT-space root, so
// its rotation holds the FFXI->Bevy basis, which [`AttachFrame::point`] applies itself; no other
// owner stands upside down.
fn poseless_yaw(rotation: Quat) -> Quat {
    if (rotation * Vec3::Y).y < 0.0 {
        rotation * kuluu_render_core::coords::ffxi_to_bevy_basis().inverse()
    } else {
        rotation
    }
}

fn attach_actor<'a>(entity: Entity, q: &'a AttachQueries<'_, '_>) -> Option<AttachActor<'a>> {
    let xf = q.xf.get(entity).ok()?;
    let pose = attach_pose(entity, q);
    Some(AttachActor {
        world: xf.translation,
        yaw: pose
            .as_ref()
            .map_or_else(|| poseless_yaw(xf.rotation), AttachPose::yaw),
        host_bounds: q.host_bounds.get(entity).ok().copied(),
        pose,
        fixed_height: None,
    })
}

// Reference point `point(i, A, B)` in Bevy world space. Reference 2 is the static nameplate rule (table
// translation scaled by the model, no pose, no facing); every other index is the posed locator,
// with 49/50 standing for the ring entry nearest the other actor (`other`) and 51 for the one
// nearest the camera eye. An actor without a pose, or an index the table lacks, gives its feet.
// Unverified: read the reference's resolved point for index 2.
fn reference_point(
    actor: &AttachActor<'_>,
    reference: u8,
    other: Option<Vec3>,
    camera_eye: Option<Vec3>,
) -> Vec3 {
    actor.at_fixed_height(posed_reference_point(actor, reference, other, camera_eye))
}

fn posed_reference_point(
    actor: &AttachActor<'_>,
    reference: u8,
    other: Option<Vec3>,
    camera_eye: Option<Vec3>,
) -> Vec3 {
    let Some(pose) = &actor.pose else {
        return actor.world;
    };
    let reference = resolve_reference_alias(reference);
    if !pose.posed && reference != ffxi_dat::skel::standard_position::ABOVE_HEAD {
        return actor.world;
    }
    if reference == ffxi_dat::skel::standard_position::ABOVE_HEAD {
        return ffxi_actor::skeleton_instance::nameplate_locator_offset(
            pose.skeleton,
            Vec3::splat(pose.scale),
        )
        .map(|offset| actor.world + kuluu_render_core::coords::ffxi_to_bevy_basis() * offset)
        .unwrap_or(actor.world);
    }
    let toward_world = if reference == usize::from(CAMERA_NEAREST_REFERENCE) {
        camera_eye.or(other)
    } else {
        other
    };
    ffxi_actor::skeleton_instance::attach_joint_position(
        pose.pose,
        pose.skeleton,
        reference,
        toward_world,
        pose.root,
    )
    .map(|local| pose.root.transform_point3(local))
    .unwrap_or(actor.world)
}

/// The frame an actor-attached generator's elements are placed in:
/// `world = translation + rotation * (local x position_fit)`, `local` being the DAT-frame
/// element position through the FFXI->Bevy basis.
#[derive(Clone, Copy, Debug, PartialEq)]
struct AttachFrame {
    translation: Vec3,
    rotation: Quat,
    position_fit: Vec3,
    model_fit: Vec3,
}

impl AttachFrame {
    fn at(translation: Vec3) -> Self {
        AttachFrame {
            translation,
            rotation: Quat::IDENTITY,
            position_fit: Vec3::ONE,
            model_fit: Vec3::ONE,
        }
    }

    fn point(&self, local_dat: Vec3) -> Vec3 {
        self.translation
            + self.rotation * (local_dat * WORLD_PARTICLE_VEL_BASIS * self.position_fit)
    }
}

// Scale: a fit
// nibble of 1-4 sizes by the caster, 5-8 by the target; its low two bits pick the axes, none
// meaning uniform by the larger of width and height. Width is the box x extent times the actor
// scale over 1.7, height the y extent over 1.9, from the skeleton's first bounding box. The
// generator's fit factor then blends each axis from 1 toward that size (`fit_axis_blend`).
// Unverified: read the reference's fitted element size on casters and targets of two sizes.
const FIT_CASTER_NIBBLES: std::ops::RangeInclusive<u8> = 1..=4;
const FIT_TARGET_NIBBLES: std::ops::RangeInclusive<u8> = 5..=8;
const FIT_AXES_MASK: u8 = 0b11;
const FIT_HORIZONTAL_BIT: u8 = 0b01;
const FIT_VERTICAL_BIT: u8 = 0b10;
const FIT_WIDTH_DIVISOR: f32 = 1.7;
const FIT_HEIGHT_DIVISOR: f32 = 1.9;

struct FitScales {
    width: f32,
    height: f32,
}

fn actor_fit_scales(actor: &AttachActor<'_>) -> FitScales {
    let unscaled = FitScales {
        width: 1.0,
        height: 1.0,
    };
    let Some(pose) = &actor.pose else {
        return actor.host_bounds.map_or(unscaled, |b| FitScales {
            width: b.width / FIT_WIDTH_DIVISOR,
            height: b.height / FIT_HEIGHT_DIVISOR,
        });
    };
    let Some(b) = pose.skeleton.bounding_boxes.first() else {
        return unscaled;
    };
    FitScales {
        width: (b.x_max - b.x_min).abs() * pose.scale / FIT_WIDTH_DIVISOR,
        height: (b.y_max - b.y_min).abs() * pose.scale / FIT_HEIGHT_DIVISOR,
    }
}

// A fit axis is `1 + (size - 1) * factor`, so an unfitted axis stays 1. The pinned reference
// draws the cast streaks neri/gn10 (factor 0.5) at 0.76 on a Carrion Worm caster (width 0.52)
// and at 0.975 on a Scarab Beetle (width 0.95) (kuluu-next-ptu4.10).
fn fit_axis_blend(fit: Vec3, factor: f32) -> Vec3 {
    Vec3::ONE + (fit - Vec3::ONE) * factor
}

fn fit_vector(nibble: u8, caster: &AttachActor<'_>, target: &AttachActor<'_>) -> Vec3 {
    let actor = if FIT_CASTER_NIBBLES.contains(&nibble) {
        caster
    } else if FIT_TARGET_NIBBLES.contains(&nibble) {
        target
    } else {
        return Vec3::ONE;
    };
    let FitScales { width, height } = actor_fit_scales(actor);
    let axes = nibble & FIT_AXES_MASK;
    if axes == 0 {
        return Vec3::splat(width.max(height));
    }
    let horizontal = if axes & FIT_HORIZONTAL_BIT != 0 {
        width
    } else {
        1.0
    };
    let vertical = if axes & FIT_VERTICAL_BIT != 0 {
        height
    } else {
        1.0
    };
    Vec3::new(horizontal, vertical, horizontal)
}

// The placement the legacy attach type gave the modes whose frame the record leaves open
// (7, 8, 17, 22-25 and 27-31): the caster's source reference, or for a target-side type the
// target's ring entry nearest the caster unless the source reference is itself a selector; the
// celestial and unattached types sit at the caster's feet.
fn legacy_attach_point(
    def: &ParticleGeneratorDef,
    caster: &AttachActor<'_>,
    target: &AttachActor<'_>,
    camera_eye: Option<Vec3>,
) -> Vec3 {
    use ffxi_dat::particle_gen::AttachType;
    match def.attach_type {
        AttachType::TargetActor
        | AttachType::TargetActorSourceFacing
        | AttachType::TargetToSourceBasis => {
            let selectors = ffxi_actor::skeleton_instance::NEAREST_JOINT_REFERENCES;
            let reference = if selectors.contains(&usize::from(def.attach_eid)) {
                def.attach_eid
            } else {
                *selectors.start() as u8
            };
            reference_point(target, reference, Some(caster.world), camera_eye)
        }
        AttachType::SourceActor
        | AttachType::SourceActorTargetFacing
        | AttachType::SourceToTargetBasis
        | AttachType::ZoneActorB
        | AttachType::ZoneActorC => {
            reference_point(caster, def.attach_eid, Some(target.world), camera_eye)
        }
        AttachType::SourceReferenceMatrix
        | AttachType::TargetReferenceMatrix
        | AttachType::None
        | AttachType::Sun
        | AttachType::Moon => caster.world,
    }
}

// Modes 9 and 10 remap only these references, in this order. Every other value, the plain
// 0x30-0x35 included, names a reference directly; the 49-51 nearest-ring selectors and the
// static nameplate rule of `reference_point` do not apply here
// (docs/waypoint-activation-scheduler-observations-20261129.json rule 2).
const REFERENCE_MATRIX_SELECTORS: std::ops::RangeInclusive<u8> = 0x36..=0x3C;
const REFERENCE_MATRIX_SELECTOR_TARGETS: [usize; 7] = [0x7E, 0x7F, 0x66, 0x67, 0x68, 0x69, 0x6A];

fn reference_matrix_index(eid: u8) -> usize {
    if REFERENCE_MATRIX_SELECTORS.contains(&eid) {
        REFERENCE_MATRIX_SELECTOR_TARGETS[usize::from(eid - REFERENCE_MATRIX_SELECTORS.start())]
    } else {
        usize::from(eid)
    }
}

/// The attach frame of modes 9 and 10: the full world matrix of reference `eid` on the source
/// (9) or the target (10), the joint's posed matrix times the reference record's own rotation
/// and offset. Unlike mode 1, the frame turns with the animated joint, not with the actor yaw.
/// With no actor the
/// frame is the identity. It is the identity too for a skeleton whose motion never resolved:
/// the reference draws those elements at the world origin, away from the actor
/// (docs/reference-matrix-motionless-implement-b978-w29-20261222.json). An actor with no pose
/// yet, or a skeleton without that reference, keeps its feet and yaw, as `reference_point`
/// does.
fn reference_matrix_frame(actor: Option<&AttachActor<'_>>, eid: u8) -> (Vec3, Quat) {
    let Some(actor) = actor else {
        return (Vec3::ZERO, Quat::IDENTITY);
    };
    if actor.pose.as_ref().is_some_and(|pose| pose.motionless) {
        return (Vec3::ZERO, Quat::IDENTITY);
    }
    let frame = actor
        .pose
        .as_ref()
        .filter(|pose| pose.posed)
        .and_then(|pose| {
            let local = ffxi_actor::look_bend::attach_frame(
                pose.pose,
                pose.skeleton,
                reference_matrix_index(eid),
            )?;
            let (_, root_rotation, _) = pose.root.to_scale_rotation_translation();
            // The pose frame has FFXI axes; `AttachFrame::point` applies the basis to the element
            // offset first, so the rotation undoes it before the joint turns the offset.
            Some((
                pose.root.transform_point3(local.origin),
                root_rotation
                    * local.rotation
                    * kuluu_render_core::coords::ffxi_to_bevy_basis().inverse(),
            ))
        });
    let (translation, rotation) = frame.unwrap_or((actor.world, actor.yaw));
    (actor.at_fixed_height(translation), rotation)
}

// Attach frame:
// modes 1/5 translate to the caster's source reference, 2/4 to the target's target reference,
// turned by the caster's (1, 4) or the target's (2, 5) yaw; 3, 6, 13, 16, 18 and 26 span two points
// (`two_point_frame`). 11, 12 and 19 stand upright at one point (`reference_bearing`). 9 and 10
// take the full matrix of the caster's source reference and of the target's target reference
// (`reference_matrix_frame`). An untracked target stands in as the caster so a routine never loses
// its effect; an identity frame for a missing actor is not reproduced.
// Unverified: read the reference's generator frame for each mode, with and without a target.
/// The frame a generator spawns in. An unattached generator has no attach frame, so its authored
/// position is its zone position, whichever file it is from and wherever the actor of its routine
/// stands (docs/unattached-generator-zone-frame-static-read-implement-2d89-w266-20261230.json).
/// Every other generator uses [`attach_frame`], or `fallback` when the owner has no actor. So does
/// an unattached camera-space one, which has no zone position.
fn generator_frame(
    def: &ParticleGeneratorDef,
    owner: Entity,
    target: AttachTarget,
    q: &AttachQueries<'_, '_>,
    fallback: Vec3,
) -> AttachFrame {
    if def.attach_mode == ffxi_dat::particle_gen::attach_mode::UNATTACHED && !def.element_projection
    {
        return AttachFrame::at(Vec3::ZERO);
    }
    attach_frame(def, owner, target, q).unwrap_or(AttachFrame::at(fallback))
}

/// What a generator is attached to as its target.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct AttachTarget {
    entity: Option<Entity>,
    /// The routine call whose position proxies stand in for the caster and the target.
    scope: Option<RoutineScope>,
}

fn attach_frame(
    def: &ParticleGeneratorDef,
    owner: Entity,
    target: AttachTarget,
    q: &AttachQueries<'_, '_>,
) -> Option<AttachFrame> {
    use ffxi_dat::particle_gen::attach_mode as mode;
    let camera_eye = q.camera_eye();
    if def.attach_mode == mode::SOURCE_REFERENCE_MATRIX {
        let caster = q.attach_caster(owner, target.scope);
        let (translation, rotation) = reference_matrix_frame(caster.as_ref(), def.attach_eid);
        // A missing actor fits as an unscaled one.
        let caster = caster.unwrap_or(AttachActor {
            world: Vec3::ZERO,
            yaw: Quat::IDENTITY,
            host_bounds: None,
            pose: None,
            fixed_height: None,
        });
        let target = q.attach_target(target, owner, caster);
        return Some(AttachFrame {
            translation,
            rotation,
            position_fit: fit_axis_blend(
                fit_vector(def.attach_position_fit, &caster, &target),
                def.position_fit_factor,
            ),
            model_fit: fit_axis_blend(
                fit_vector(def.attach_model_fit, &caster, &target),
                def.model_fit_factor,
            ),
        });
    }
    let caster = q.attach_caster(owner, target.scope)?;
    let target = (def.attach_mode == mode::SOURCE_TO_LOOK_TARGET_UNSCALED)
        .then(|| attach_actor(q.look.of(owner)?, q))
        .flatten()
        .unwrap_or_else(|| q.attach_target(target, owner, caster));
    let source_point = || reference_point(&caster, def.attach_eid, Some(target.world), camera_eye);
    let target_point = || {
        reference_point(
            &target,
            def.attach_target_reference,
            Some(caster.world),
            camera_eye,
        )
    };
    let (translation, rotation, span) = match def.attach_mode {
        mode::SOURCE => (source_point(), caster.yaw, None),
        mode::SOURCE_WITH_TARGET_YAW => (source_point(), target.yaw, None),
        mode::TARGET => (target_point(), target.yaw, None),
        mode::TARGET_WITH_SOURCE_YAW => (target_point(), caster.yaw, None),
        mode::SOURCE_TO_TARGET
        | mode::TARGET_TO_SOURCE
        | mode::SOURCE_TO_TARGET_UNSCALED
        | mode::SOURCE_TO_LOOK_TARGET_UNSCALED
        | mode::TARGET_TO_SOURCE_UNSCALED => two_point_frame::place(
            def,
            source_point() + two_point_frame::offset(&caster, def.attach_offsets.source),
            target_point() + two_point_frame::offset(&target, def.attach_offsets.target),
        ),
        mode::SOURCE_TO_SOURCE => {
            let point = |eid| reference_point(&caster, eid, Some(caster.world), camera_eye);
            two_point_frame::place(
                def,
                point(def.attach_eid),
                point(def.attach_target_reference),
            )
        }
        mode::SOURCE_REFERENCE_BEARING => (
            source_point(),
            reference_bearing::turn(&caster, def.attach_eid),
            None,
        ),
        mode::TARGET_REFERENCE_BEARING => (
            target_point(),
            reference_bearing::turn(&target, def.attach_target_reference),
            None,
        ),
        mode::TARGET_NAMEPLATE => (
            reference_bearing::under_nameplate(&target),
            Quat::IDENTITY,
            None,
        ),
        mode::TARGET_REFERENCE_MATRIX => {
            let (point, turn) = reference_matrix_frame(Some(&target), def.attach_target_reference);
            (point, turn, None)
        }
        _ => (
            legacy_attach_point(def, &caster, &target, camera_eye),
            Quat::IDENTITY,
            None,
        ),
    };
    let (mut position_fit, model_fit) = if def.attach_mode == mode::UNATTACHED {
        (Vec3::ONE, Vec3::ONE)
    } else {
        (
            fit_axis_blend(
                fit_vector(def.attach_position_fit, &caster, &target),
                def.position_fit_factor,
            ),
            fit_axis_blend(
                fit_vector(def.attach_model_fit, &caster, &target),
                def.model_fit_factor,
            ),
        )
    };
    if let Some(distance) = span {
        position_fit.x = distance;
    }
    Some(AttachFrame {
        translation,
        rotation,
        position_fit,
        model_fit,
    })
}

/// The tracked entity whose attach frame places an actor auto-run generator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ActorAttach {
    owner: Entity,
    /// The frame came from a pose the actor's pose pass produced, not the bind pose the render
    /// actor starts with.
    posed: bool,
}

// An actor auto-run generator draws in its actor root's frame: FFXI axes, with the root carrying
// the FFXI->Bevy basis (`actor_local`). This re-expresses a world attach frame in that frame so
// both draw an element at the same world point. A world frame applies its rotation to the
// basis-flipped element position; the root applies the basis after the local rotation.
fn actor_root_frame(world: AttachFrame, root: bevy::math::Affine3A) -> AttachFrame {
    let (_, root_rotation, _) = root.to_scale_rotation_translation();
    AttachFrame {
        translation: root.inverse().transform_point3(world.translation),
        rotation: root_rotation.inverse()
            * world.rotation
            * kuluu_render_core::coords::ffxi_to_bevy_basis(),
        ..world
    }
}

// The attach frame of an actor auto-run generator in its actor root's frame, and whether the
// actor's pose pass has run. None while the actor has no posed model to place it on.
fn actor_auto_run_frame(
    def: &ParticleGeneratorDef,
    owner: Entity,
    q: &AttachQueries<'_, '_>,
    turn: Option<Quat>,
) -> Option<(AttachFrame, bool)> {
    let (actor, _) = render_holder(owner, q)?;
    let root = attach_pose(owner, q)?.root;
    let world = attach_frame(def, owner, AttachTarget::default(), q)?;
    let world = turn.map_or(world, |turn| generator_tracks::turned(turn, world));
    Some((
        actor_root_frame(world, root),
        actor.current_clip_id().is_some(),
    ))
}

// The routine path builds a frame once at spawn and tracks it only through a follow word. An
// actor auto-run generator can start before the actor's first pose pass, on the bind pose, so its
// frame snaps to each update until a posed frame is in. After that it follows like a
// routine-started generator, or keeps its frame without a follow word.
fn place_actor_auto_run(
    g: &mut LiveGenerator,
    placement: ActorAttach,
    q: &AttachQueries<'_, '_>,
    frames: f32,
) {
    let follow = g
        .def
        .association
        .filter(|a| a.follow_position || a.follow_facing);
    let turn = generator_tracks::frame_turn(g);
    if placement.posed && follow.is_none() && turn.is_none() {
        return;
    }
    let Some((frame, posed)) = actor_auto_run_frame(&g.def, placement.owner, q, turn) else {
        return;
    };
    let (blend, position, facing) = match follow {
        Some(f) if placement.posed && turn.is_none() => (
            follow_blend(f.rate(), frames),
            f.follow_position,
            f.follow_facing,
        ),
        _ => (1.0, true, true),
    };
    if position {
        g.origin = g.origin.lerp(frame.translation, blend);
    }
    if facing {
        g.frame_rot = g.frame_rot.slerp(frame.rotation, blend);
    }
    if let Some(follow) = follow {
        element_follow::apply(g, follow, &frame, blend);
    }
    g.position_fit = frame.position_fit;
    g.model_fit = frame.model_fit;
    g.actor_attach = Some(ActorAttach { posed, ..placement });
}

// The per-tick share of a per-update follow rate; a snap stays a snap at any frame time.
fn follow_blend(rate: f32, frames: f32) -> f32 {
    if rate >= 1.0 {
        1.0
    } else {
        1.0 - (1.0 - rate.max(0.0)).powf(frames)
    }
}

/// Spawns the live generator entities for the scheduler's particle stages.
///
/// A cast routine's generators ship in the global effect dir, not the caster's own
/// ActionAssets, and an actor-routine's (a model's `bind`) in the model DAT, so the def
/// resolves against whichever tier actually holds it.
///
/// Spawned mesh entities opt out of frustum culling: the mesh is rebuilt in place every
/// frame, but Bevy computes the frustum-culling Aabb once from the initially-empty mesh and
/// does not recompute it, so the entity would be culled permanently. `sync_particle_meshes`
/// owns the draw gate instead.
/// Tester-only: generator names whose authored alpha is forced to 1.0 at spawn, so an a=0
/// additive flash (g141/g144) can be inspected in isolation. Absent/empty in production.
#[derive(Resource, Default)]
pub struct TestAlphaOverride(pub std::collections::HashSet<[u8; 4]>);

// The sound and rumble generators share their track resolution (`authored_track`), sound weight
// and arm_* dispatch between the routine scheduler and child bindings: a 0x02 stage and a
// sec2 0x44/0x53/0x6A binding that name the same def must behave identically.

// The sound effect of a sound generator's Sep: the copy of the tier that holds the generator,
// else the global effect directory's. The `sefl` and `sehp` generators of a race base file name
// Seps that only ROM/0/0.DAT holds (docs/charts/audio-server-routine-lc01-lc02.md).
fn generator_se_id(
    own: &ActionAssets,
    global: Option<&ActionAssets>,
    sep_id: &[u8; 4],
) -> Option<u32> {
    own.seps
        .get(sep_id)
        .or_else(|| global.and_then(|g| g.seps.get(sep_id)))
        .map(|sep| sep.se_id)
}

// Unverified: retail sets the unattached flag exactly when the attach code is 0. That attach
// mode 0 builds no frame is a static read
// (docs/unattached-generator-sound-position-static-read-implement-2d89-w269-20261230.json).
fn sound_vertical_weight(sound: &ffxi_dat::particle_gen::SoundGeneratorDef) -> f32 {
    if let Some(weight) = sound.height_weight {
        return weight;
    }
    if sound.attach_type == ffxi_dat::particle_gen::AttachType::None {
        crate::audio::UNATTACHED_VERTICAL_WEIGHT
    } else {
        crate::audio::ATTACHED_VERTICAL_WEIGHT
    }
}

// The point a stage-spawned sound generator sounds from. An unattached one has no attach frame,
// so its setup position is its zone position, as for a drawn generator (`generator_frame`)
// (docs/unattached-generator-sound-position-static-read-implement-2d89-w269-20261230.json). An
// attached one uses the attach frame its particle siblings use: the level-up cue g0s0 (mode 1,
// reference 1) sits at the leveller's waist, not the feet, and the camera-distance gain follows
// from that. Without a frame it keeps the action target's root, or the owner's when there is no
// target. None when neither has a transform. A generator with updater 0x11 also gives what its
// voice follows while it plays ([`follow_sound_point`]).
fn generator_sound_origin(
    sound: &ffxi_dat::particle_gen::SoundGeneratorDef,
    owner: Entity,
    target: AttachTarget,
    q: &AttachQueries<'_, '_>,
) -> Option<(Vec3, Option<crate::audio::SfxFollow>)> {
    let setup_position = Vec3::from_array(sound.base_position);
    if sound.attach_mode == ffxi_dat::particle_gen::attach_mode::UNATTACHED {
        return Some((AttachFrame::at(Vec3::ZERO).point(setup_position), None));
    }
    if sound.attach_type != ffxi_dat::particle_gen::AttachType::None {
        if let Some(frame) = attach_frame(&sound_attach_view(sound), owner, target, q) {
            let follow = sound_follows(sound).then(|| crate::audio::SfxFollow {
                sound: *sound,
                owner,
                target: target.entity,
                routine: target.scope.map(RoutineScope::parts),
                translation: frame.translation,
                rotation: frame.rotation,
                position_fit: frame.position_fit,
            });
            return Some((frame.point(setup_position), follow));
        }
    }
    let side = target
        .entity
        .map_or(ProxySide::Caster, |_| ProxySide::Target);
    q.proxied(target.scope, side)
        .map(|actor| actor.world)
        .or_else(|| {
            let actor = q.xf.get(target.entity.unwrap_or(owner)).ok()?;
            Some(actor.translation)
        })
        .map(|point| (point, None))
}

fn sound_attach_view(sound: &ffxi_dat::particle_gen::SoundGeneratorDef) -> ParticleGeneratorDef {
    ParticleGeneratorDef {
        attach_type: sound.attach_type,
        attach_mode: sound.attach_mode,
        attach_eid: sound.attach_eid,
        attach_target_reference: sound.attach_target_reference,
        attach_position_fit: sound.attach_position_fit,
        attach_model_fit: sound.attach_model_fit,
        position_fit_factor: sound.position_fit_factor,
        model_fit_factor: sound.model_fit_factor,
        ..Default::default()
    }
}

// The follow word of a drawn element (`track_attached_origins`) rules a sound element too: the
// reference applies updater 0x11 on the generator's update and on the element's
// (docs/attached-sound-follow-static-read-implement-2d89-w269-20261230.json).
fn sound_follows(sound: &ffxi_dat::particle_gen::SoundGeneratorDef) -> bool {
    use ffxi_dat::particle_gen::AttachType;
    !matches!(
        sound.attach_type,
        AttachType::None | AttachType::Sun | AttachType::Moon
    ) && sound
        .association
        .is_some_and(|a| a.follow_position || a.follow_facing)
}

/// The point of a followed sound after an update of `frames` frames: its stored frame blends
/// toward a fresh attach frame by the follow word. None keeps the point, because the owner or
/// the target has no transform to take it from.
pub(crate) fn follow_sound_point(
    follow: &mut crate::audio::SfxFollow,
    q: &AttachQueries<'_, '_>,
    frames: f32,
) -> Option<Vec3> {
    let word = follow.sound.association?;
    if !q.xf.contains(follow.owner) || follow.target.is_some_and(|t| !q.xf.contains(t)) {
        return None;
    }
    let target = AttachTarget {
        entity: follow.target,
        scope: follow.routine.map(RoutineScope::from_parts),
    };
    let frame = attach_frame(&sound_attach_view(&follow.sound), follow.owner, target, q)?;
    let blend = follow_blend(word.rate(), frames);
    if word.follow_position {
        follow.translation = follow.translation.lerp(frame.translation, blend);
    }
    if word.follow_facing {
        follow.rotation = follow.rotation.slerp(frame.rotation, blend);
    }
    let stored = AttachFrame {
        translation: follow.translation,
        rotation: follow.rotation,
        position_fit: follow.position_fit,
        model_fit: Vec3::ONE,
    };
    Some(stored.point(Vec3::from_array(follow.sound.base_position)))
}

fn play_generator_sound(
    se_id: u32,
    source: Option<crate::audio::SfxSource>,
    aimed_at: Option<Entity>,
    near: f32,
    far: f32,
    vertical_weight: f32,
    release_frames: f32,
    keep_audible: bool,
    origin_pos: Vec3,
    follow: Option<crate::audio::SfxFollow>,
    sfx_writer: &mut MessageWriter<crate::audio::SfxEvent>,
) {
    // sec2 0x4C AudioRangeSetup: full inside near, linear to silence at far.
    sfx_writer.write(crate::audio::SfxEvent {
        source,
        aimed_at,
        release_frames,
        keep_audible,
        follow,
        ..crate::audio::SfxEvent::at_ranged(se_id, origin_pos, near, far, vertical_weight)
    });
}

fn arm_rumble_effect(
    envelope: ffxi_dat::particle_gen::KeyFrameTrack,
    scale: ffxi_dat::particle_gen::RumbleScale,
    caster: Option<Entity>,
    target: Option<Entity>,
    near: f32,
    far: f32,
    camera_factor: f32,
    life_frames: f32,
    origin: Vec3,
    commands: &mut Commands,
) {
    // sec2 0x82 + sec3 0x5F: a rumble generator never draws — it drives gamepad vibration
    // (kuluu-render-world/src/rumble.rs).
    debug!(
        "rumble source armed: envelope={} pts near={near:.1} far={far:.1} life={:.1}s",
        envelope.points.len(),
        life_frames / ROUTINE_FPS,
    );
    commands.spawn((
        InGameEntity,
        Transform::from_translation(origin),
        crate::particle_sim::rumble_source::RumbleSource::new(
            envelope,
            near,
            far,
            camera_factor,
            life_frames,
        )
        .with_scale_rule(scale, caster)
        .with_scale_target(target),
    ));
}

/// A Particle stage that starts an auto-run generator first stops the instances of that
/// generator already running on `owner`, whose live elements then play out. The new instance
/// ignores the stage duration and has no emit window: it emits until a StopParticle or
/// ParticleDampen stage names it, a later start replaces it, or its owner despawns. Routine
/// completion does not end it.
///
/// The reference keeps the generator's source window instead of the stage duration. Every
/// auto-run generator in game 30261102_0 has a source window of 0, which means no limit
/// (docs/routine-auto-run-generator-observations-20261129.json).
fn start_routine_auto_run(
    sim: &mut ParticleSimulator,
    generator: &mut LiveGenerator,
    owner: Entity,
    gen_id: [u8; 4],
) {
    sim.stop_generator(owner, gen_id);
    generator.auto_run = true;
}

/// Why a Particle stage that names an element-class generator draws nothing in this simulator
/// (docs/particle-element-kinds-23-2c-5a-5c-static-research-20261205.md).
fn element_stage_note(outcome: ffxi_dat::particle_gen::ElementOutcome) -> &'static str {
    use ffxi_dat::particle_gen::ElementOutcome;
    match outcome {
        // The reference needs a chunk of the generator's own kind under the linked name. No
        // shipped DAT has one, so it creates no element either.
        ElementOutcome::NeedsLinkedResource { .. } => {
            "no element: no resource of the linked kind exists"
        }
        // `CombatPopupPlugin` draws this text from the 0x028 result. A second copy here would
        // double it.
        ElementOutcome::CombatText => "combat text, drawn by CombatPopupPlugin",
    }
}

/// Marks an entity whose routines belong to the zone. The reference draws their elements among
/// the zone's own.
#[derive(Component, Debug, Default)]
pub struct ZoneRoutineOwner;

/// Whether the reference's generator-start gate tests this attach mode for an event-hidden
/// linked actor. The routine opcode 2 tick handler (pinned build 4cb22de1, VA 0x10057788 and
/// 0x10057817) tests every mode except 0, 0xe, 0xf and 0x14: 1..=0xd, 0x10..=0x13 and 0x15..=0x1f.
fn attach_mode_tested_for_event_hide(attach_mode: u8) -> bool {
    !matches!(attach_mode, 0 | 0xe | 0xf | 0x14)
}

pub fn spawn_particle_generators(
    mut events: MessageReader<SchedulerStageEvent>,
    q_actors: Query<(&Transform, Option<&ActionAssets>, Has<ZoneRoutineOwner>)>,
    q_scheds: Query<&crate::scheduler_runtime::ActiveSchedulers>,
    q_action_target: Query<&crate::scheduler_runtime::ActionTarget>,
    q_event_hidden: Query<(), With<crate::scheduler_runtime::EventModelHidden>>,
    attach: AttachQueries,
    global: Option<Res<GlobalEffectDir>>,
    alpha_override: Option<Res<TestAlphaOverride>>,
    trace: Option<Res<crate::scheduler_runtime::VfxTrace>>,
    mut trace_writer: MessageWriter<crate::scheduler_runtime::ParticleSpawnTrace>,
    mut sfx_writer: MessageWriter<crate::audio::SfxEvent>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<FfxiParticleMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut sim: ResMut<ParticleSimulator>,
    mut commands: Commands,
) {
    let tracing = trace.is_some_and(|t| t.0);
    for (ev, message) in events.read_with_id() {
        if !matches!(
            ev.stage.stage.kind,
            StageKind::Particle | StageKind::GeneratorHandOff
        ) {
            continue;
        }
        // The reference clamps a negative duration to zero and creates nothing; an authored zero
        // still emits its first burst
        // (docs/negative-delay-routines-survey-131d-w543-20261209.json, pkid `pah5`).
        if ev.stage.stage.kind == StageKind::Particle && ev.stage.stage.duration_frames < 0 {
            continue;
        }
        let exempt = q_scheds
            .get(ev.actor)
            .is_ok_and(|s| s.routine_relation_exempt(ev.identity.routine_instance));
        if !exempt && attach.gate.removes(ev.actor, ev.target, ev.scheduler) {
            continue;
        }
        // The reference's generator-start command refuses the start when a tested attach mode
        // links an actor whose model state byte +0xb2 has bit 0x2 set. An event cue records that
        // state at the event pass, before the same frame's model update applies a show cue; a
        // routine no cue started reads the frame's model state
        // (docs/event-haze-start-page-paired-implement-084c-w744-20261226.json).
        let actor_hidden = q_scheds
            .get(ev.actor)
            .ok()
            .and_then(|s| {
                s.routines
                    .iter()
                    .find(|r| r.instance == ev.identity.routine_instance)
                    .and_then(|r| r.event_hidden_at_start)
            })
            .unwrap_or_else(|| {
                q_event_hidden.contains(ev.actor)
                    || ev
                        .target
                        .is_some_and(|target| q_event_hidden.contains(target))
            });
        let actor_blocked = ev.stage.stage.kind == StageKind::Particle && actor_hidden;
        if q_scheds
            .get(ev.actor)
            .is_ok_and(|s| s.runs_event_cue(ev.identity.routine_instance))
        {
            sim.event_stages.insert(message.id);
        }
        // The routine's own target first: the actor's ActionTarget keeps its first writer, so a
        // self-target skill that starts during an auto-attack would draw on the victim
        // (docs/paired-effect-readings-implement-d433-w295-20261227.json, howl).
        let stage_target = ev.target;
        let target = AttachTarget {
            entity: stage_target.or_else(|| q_action_target.get(ev.actor).ok()?.0),
            scope: Some(RoutineScope::of(ev)),
        };
        let Ok((actor_xf, entity_assets, zone_routine)) = q_actors.get(ev.actor) else {
            continue;
        };
        // Stage 0x3F starts its replacement only when it found an instance to replace; it never
        // stands for a sound or haze cue
        // (docs/waypoint-activation-scheduler-observations-20261129.json rule 1).
        let hand_off = if ev.stage.stage.kind == StageKind::GeneratorHandOff {
            let Some(replacement) = ev.stage.stage.hand_off_to else {
                continue;
            };
            let (local_dir, replaced) = (ev.stage.stage.local_dir, ev.stage.stage.id);
            let template = crate::scheduler_runtime::stage_dat_assets(
                ev,
                q_scheds.get(ev.actor).ok(),
                entity_assets,
            )
            .and_then(|assets| assets.particle_def(local_dir, &replaced));
            let Some(elements) =
                sim.take_hand_off_elements(ev.actor, local_dir, replaced, template)
            else {
                continue;
            };
            Some((replacement, elements))
        } else {
            None
        };
        let gen_id = hand_off
            .as_ref()
            .map_or(ev.stage.stage.id, |(replacement, _)| *replacement);
        let is_hand_off = hand_off.is_some();
        // A replacement with no element to take over emits as a plain start does.
        let hand_off_anchors = hand_off
            .map(|(_, elements)| elements)
            .filter(|elements| !elements.is_empty());
        let local_assets = crate::scheduler_runtime::stage_dat_assets(
            ev,
            q_scheds.get(ev.actor).ok(),
            entity_assets,
        );
        let actor_assets = attach
            .children
            .get(ev.actor)
            .ok()
            .and_then(|c| c.iter().find_map(|child| attach.render.get(child).ok()))
            .map(|a| a.action_assets());
        let local_dir = ev.stage.stage.local_dir;
        let tiers = [
            local_assets,
            actor_assets,
            global.as_ref().map(|g| &g.assets),
        ];
        // A haze def in the stage's own directory outranks a particle def of the same name that
        // only the file-wide tier holds: Aquaveil's `enm6/g002` is not any directory's `g002`.
        let scoped_dist = tiers
            .into_iter()
            .flatten()
            .find_map(|a| a.scoped_distortion_def(local_dir, &gen_id).map(|d| (a, d)));
        let particle_assets = if scoped_dist.is_some() {
            None
        } else {
            assets_holding(
                local_assets,
                actor_assets,
                global.as_ref().map(|g| &g.assets),
                |a| a.particle_def(local_dir, &gen_id).is_some(),
            )
        };
        let Some(assets) = particle_assets else {
            if is_hand_off {
                continue;
            }
            // A SpawnGenerator whose target links a Sep (not a mesh) is a sound cue, not a
            // particle: play its sep at `generator_sound_origin`. g14s in hit1/hi14 is the crit
            // SFX.
            let sound_pair = tiers
                .into_iter()
                .flatten()
                .filter(|_| scoped_dist.is_none())
                .find_map(|a| a.sound_defs.get(&gen_id).map(|s| (a, s)));
            let mut played_sound = false;
            if let Some((sound_assets, sound)) = sound_pair {
                if actor_blocked && attach_mode_tested_for_event_hide(sound.attach_mode) {
                    continue;
                }
                let global_assets = global.as_ref().map(|g| &g.assets);
                if let Some(se_id) = generator_se_id(sound_assets, global_assets, &sound.sep_id) {
                    let every_target = stage_reaches_every_target(
                        sound.attach_mode,
                        sound.continuous,
                        sound.max_life_frames,
                    );
                    let source = Some(crate::audio::SfxSource {
                        owner: ev.actor,
                        generator: gen_id,
                        target: (!every_target).then(|| ev.routine_target()),
                    });
                    let aimed_at = target.entity;
                    match generator_sound_origin(sound, ev.actor, target, &attach) {
                        Some((origin, follow)) => play_generator_sound(
                            se_id,
                            source,
                            aimed_at,
                            sound.near,
                            sound.far,
                            sound_vertical_weight(sound),
                            sound.max_life_frames,
                            sound.keep_audible,
                            origin,
                            follow,
                            &mut sfx_writer,
                        ),
                        None => {
                            sfx_writer.write(crate::audio::SfxEvent {
                                source,
                                aimed_at,
                                release_frames: sound.max_life_frames,
                                ..crate::audio::SfxEvent::new(se_id)
                            });
                        }
                    };
                    played_sound = true;
                }
            }
            if !played_sound {
                // A SpawnGenerator whose target links a 0x22 Distortion def is a screen-space
                // haze cue, not a particle: arm the distortion pass for the generator's life.
                // g142 in hi14 (the crit chain) is retail's motion smear (unverified).
                let dist_pair = scoped_dist.or_else(|| {
                    tiers
                        .into_iter()
                        .flatten()
                        .find_map(|a| a.distortion_defs.get(&gen_id).map(|d| (a, d)))
                });
                if let Some((dist_assets, dist)) = dist_pair {
                    if actor_blocked
                        && attach_mode_tested_for_event_hide(dist.generator_view.attach_mode)
                    {
                        debug!(
                            gen_id = %String::from_utf8_lossy(&gen_id),
                            attach_mode = dist.generator_view.attach_mode,
                            "actor effect block skips generator start"
                        );
                        continue;
                    }
                    // A camera-space haze emits elements on its own period, one field each.
                    if dist.generator_view.element_projection {
                        haze::start_camera_space_haze(
                            dist,
                            GeneratorTracks::resolve(
                                &dist.generator_view,
                                local_dir,
                                dist_assets,
                                global.as_ref().map(|g| &g.assets),
                            ),
                            haze::HazeStage {
                                directory: local_dir,
                                origin: RoutineOrigin {
                                    owner: ev.actor,
                                    target: Some(ev.routine_target()),
                                    gen_id,
                                    routine: ev.scheduler,
                                },
                                scope: RoutineScope::of(ev),
                                stage_target,
                                duration: ev.stage.stage.duration_u16(),
                                message: message.id,
                            },
                            &mut meshes,
                            &mut sim,
                            &mut commands,
                        );
                        if tracing {
                            info!(
                                "animationtest trace: particle stage {} [{}] — camera-space DISTORTION generator haze={:.3}",
                                String::from_utf8_lossy(&gen_id),
                                String::from_utf8_lossy(&local_dir),
                                dist.haze_offset,
                            );
                        }
                        continue;
                    }
                    // A world-space haze emits elements like a particle generator, and each
                    // element draws its own fan over its own scene copy.
                    let frame = generator_frame(
                        &dist.generator_view,
                        ev.actor,
                        target,
                        &attach,
                        actor_xf.translation,
                    );
                    haze::start_world_haze(
                        dist,
                        GeneratorTracks::resolve(
                            &dist.generator_view,
                            local_dir,
                            dist_assets,
                            global.as_ref().map(|g| &g.assets),
                        ),
                        haze::HazeStage {
                            directory: local_dir,
                            origin: RoutineOrigin {
                                owner: ev.actor,
                                target: Some(ev.routine_target()),
                                gen_id,
                                routine: ev.scheduler,
                            },
                            scope: RoutineScope::of(ev),
                            stage_target,
                            duration: ev.stage.stage.duration_u16(),
                            message: message.id,
                        },
                        &frame,
                        &mut meshes,
                        &mut sim,
                        &mut commands,
                    );
                    if tracing {
                        info!(
                            "animationtest trace: particle stage {} [{}] — DISTORTION generator haze={:.3} life {} frames",
                            String::from_utf8_lossy(&gen_id),
                            String::from_utf8_lossy(&local_dir),
                            dist.haze_offset,
                            dist.max_life_frames,
                        );
                    }
                } else if let Some(element) = [
                    local_assets,
                    actor_assets,
                    global.as_ref().map(|g| &g.assets),
                ]
                .into_iter()
                .flatten()
                .find_map(|a| a.element_defs.get(&gen_id))
                {
                    // Kinds 0x23/0x2C/0x5A/0x5C start nothing here. The rest of the routine
                    // still plays.
                    if tracing {
                        info!(
                            "animationtest trace: particle stage {} [{}] — element kind {:#04x} link {}: {}",
                            String::from_utf8_lossy(&gen_id),
                            String::from_utf8_lossy(&local_dir),
                            element.class.kind_byte(),
                            String::from_utf8_lossy(&element.linked_id),
                            element_stage_note(element.class.outcome()),
                        );
                    }
                } else if tracing {
                    info!(
                        "animationtest trace: particle stage {} [{}] unresolved — no tier holds the def",
                        String::from_utf8_lossy(&gen_id),
                        String::from_utf8_lossy(&local_dir),
                    );
                }
            }
            continue;
        };
        let Some((def_dir, mut def)) = assets
            .particle_def_scoped(local_dir, &gen_id)
            .map(|(dir, def)| (dir, *def))
        else {
            if tracing {
                info!(
                    "animationtest trace: particle stage {} [{}] — scoped lookup missed",
                    String::from_utf8_lossy(&gen_id),
                    String::from_utf8_lossy(&local_dir),
                );
            }
            continue;
        };
        if actor_blocked && attach_mode_tested_for_event_hide(def.attach_mode) {
            if tracing {
                info!(
                    "animationtest trace: particle stage {} [{}] — actor effect block",
                    String::from_utf8_lossy(&gen_id),
                    String::from_utf8_lossy(&local_dir),
                );
            }
            debug!(
                gen_id = %String::from_utf8_lossy(&gen_id),
                attach_mode = def.attach_mode,
                "actor effect block skips generator start"
            );
            continue;
        }
        // Tester-only alpha override: force an a=0 additive flash to opaque for inspection.
        if alpha_override
            .as_ref()
            .is_some_and(|o| o.0.contains(&gen_id))
        {
            def.init_color[3] = 1.0;
        }
        // sec2 0x82 + sec3 0x5F: a rumble generator never draws — it drives gamepad
        // vibration (kuluu-render-world/src/rumble.rs). Skip the mesh path entirely.
        if let (Some(track_id), Some([near, far, camera_factor])) =
            (def.rumble_track, def.rumble_falloff)
        {
            let Ok(Some(envelope)) = authored_track(
                assets,
                global.as_ref().map(|g| &g.assets),
                Some(track_id),
                gen_id,
                def_dir,
            ) else {
                continue;
            };
            let frame = generator_frame(&def, ev.actor, target, &attach, actor_xf.translation);
            let origin = frame.point(Vec3::from_array(def.base_position));
            arm_rumble_effect(
                envelope.clone(),
                def.rumble_scale
                    .unwrap_or(ffxi_dat::particle_gen::RumbleScale::FULL),
                Some(ev.actor),
                stage_target,
                near,
                far,
                camera_factor,
                def.max_life_frames,
                origin,
                &mut commands,
            );
            if tracing {
                info!(
                    "animationtest trace: particle stage {} [{}] — RUMBLE armed envelope={} pts near={:.1} far={:.1} life {:.1}s",
                    String::from_utf8_lossy(&gen_id),
                    String::from_utf8_lossy(&local_dir),
                    envelope.points.len(),
                    near,
                    far,
                    def.max_life_frames / ROUTINE_FPS,
                );
            }
            // A null-element generator also runs: the reference counts its elements while the
            // rumble plays. Any other rumble generator only drives the rumble.
            if def.mesh_kind != ffxi_dat::particle_gen::ParticleMeshKind::Null {
                continue;
            }
        }
        let Some((template, sprite_frames, tex, draw_path)) = resolve_routine_mesh(
            assets,
            global.as_deref().map(|g| &g.assets),
            def_dir,
            &def,
            &mut images,
        ) else {
            if tracing {
                info!(
                    "animationtest trace: particle stage {} [{}] — def found but mesh {} [{}] missing",
                    String::from_utf8_lossy(&gen_id),
                    String::from_utf8_lossy(&local_dir),
                    String::from_utf8_lossy(&def.mesh_id),
                    String::from_utf8_lossy(&def_dir),
                );
            }
            continue;
        };
        let target_size = order_scale::target_size(ev.actor, target, &attach);
        let def = order_scale::scaled(&def, target_size);
        let frame = generator_frame(&def, ev.actor, target, &attach, actor_xf.translation);
        let origin = frame.translation;
        let specular = specular_layer(
            &def,
            draw_path,
            assets,
            global.as_deref().map(|g| &g.assets),
            &mut images,
        );
        let mut material = FfxiParticleMaterial::for_def(&def, tex, NO_DAT_ORDER, draw_path)
            .with_specular(specular);
        if zone_routine {
            material = material.with_zone_key(&def);
        }
        let mat = mats.add(material);
        let mesh = meshes.add(empty_mesh());

        let entity = commands
            .spawn((
                InGameEntity,
                Mesh3d(mesh.clone()),
                MeshMaterial3d(mat),
                Transform::IDENTITY,
                Visibility::default(),
                bevy::camera::visibility::NoFrustumCulling,
                bevy::light::NotShadowCaster,
                bevy::light::NotShadowReceiver,
            ))
            .id();

        if tracing {
            let line = format!(
                "route {} spawned particle generator {} mesh {} frame={} delay={} win={} life {} origin=({:.2},{:.2},{:.2})",
                String::from_utf8_lossy(&ev.scheduler),
                String::from_utf8_lossy(&gen_id),
                String::from_utf8_lossy(&def.mesh_id),
                ev.stage.frame,
                ev.stage.stage.delay_frames,
                ev.stage.stage.duration_frames,
                def.max_life_frames,
                origin.x,
                origin.y,
                origin.z
            );
            info!("animationtest trace: {line}");
            trace_writer.write(crate::scheduler_runtime::ParticleSpawnTrace(line));
        } else {
            debug!(
                "spawned particle generator {} mesh {} life {}",
                String::from_utf8_lossy(&gen_id),
                String::from_utf8_lossy(&def.mesh_id),
                def.max_life_frames
            );
        }

        let child_factories = resolve_child_factories(
            &def,
            assets,
            global.as_ref().map(|g| &g.assets),
            def_dir,
            target_size,
            &mut images,
            &mut mats,
        );

        // Scheduled stages select the original ordinary clock. Its window is the authored
        // duration for an item stage too
        // (docs/burst-count-hos2-pik3-implement-084c-w525-20261225.json).
        let duration = ev.stage.stage.duration_u16();
        let ordinary =
            OrdinaryEmission::for_scheduled_stage(&def, gen_id, def_dir, duration, assets);
        // A zero-duration stage (hit1's g01x) emits exactly the primed first burst — the
        // flash — and stops; its particles live out their own max_life.
        let mut generator = LiveGenerator {
            emit_window_frames: routine_emit_window(&def, duration),
            emission: ordinary.map_or(EmissionClock::Legacy, EmissionClock::Ordinary),
            origin_routine: Some(RoutineOrigin {
                owner: ev.actor,
                target: Some(ev.routine_target()),
                gen_id,
                routine: ev.scheduler,
            }),
            scope: Some(RoutineScope::of(ev)),
            stage_target,
            def_directory: def_dir,
            child_factories,
            setup_position: Vec3::from_array(def.base_position),
            orientation: particle_orientation(&def),
            start_stage: Some(message.id),
            birth_ordered: true,
            ..LiveGenerator::new(
                def,
                GeneratorTracks::resolve(&def, def_dir, assets, None).with_point_spawn(
                    &def,
                    def_dir,
                    assets,
                    global.as_ref().map(|g| &g.assets),
                ),
                template,
                sprite_frames,
                draw_path,
                mesh,
                entity,
                origin,
            )
        };
        if def.element_projection {
            haze::place_in_camera_space(&mut generator);
        } else {
            generator.place_in(&frame);
        }
        // The range test runs before the first update emits, so a burst that is due then and
        // out of range is lost (rule A of
        // docs/astral-plinth-generator-rules-static-read-implement-0e8f-w44-20261224.json).
        if let Some(culled) = attach.camera_eye().and_then(|eye| {
            let zone_draw = zone_draw_distance(attach.draw.as_deref());
            emit_gate::blocked(&generator, eye, attach.emit_view().as_ref(), zone_draw)
        }) {
            generator.emit_culled = culled;
        }
        if let Some(anchors) = hand_off_anchors {
            generator.emission = EmissionClock::Legacy;
            generator.hand_off_anchors = anchors;
        } else if def.auto_run {
            start_routine_auto_run(&mut sim, &mut generator, ev.actor, gen_id);
        }
        sim.generators.push(generator);

        let global_assets = global.as_deref().map(|g| &g.assets);
        spawn_immediate_links(
            def_dir,
            gen_id,
            assets,
            global_assets,
            NO_DAT_ORDER,
            target_size,
            |dir, def, images| resolve_routine_mesh(assets, global_assets, dir, def, images),
            &mut meshes,
            &mut mats,
            &mut images,
            &mut sim,
            &mut commands,
        );
    }
}

/// Starts the generators that sec2 0x3C links to the last generator in `sim`, and theirs.
/// Each linked generator stays stopped and emits once for every element its parent births
/// (docs/zone-immediate-generator-observations-20261222.json).
fn spawn_immediate_links(
    def_dir: [u8; 4],
    gen_id: [u8; 4],
    assets: &ActionAssets,
    global: Option<&ActionAssets>,
    dat_order: usize,
    target_size: Option<f32>,
    mut resolve: impl FnMut([u8; 4], &ParticleGeneratorDef, &mut Assets<Image>) -> Option<RoutineMesh>,
    meshes: &mut Assets<Mesh>,
    mats: &mut Assets<FfxiParticleMaterial>,
    images: &mut Assets<Image>,
    sim: &mut ParticleSimulator,
    commands: &mut Commands,
) {
    let Some(root) = sim.generators.len().checked_sub(1) else {
        return;
    };
    let mut seen = vec![(def_dir, gen_id)];
    let mut queue = std::collections::VecDeque::from([(root, def_dir, target_size)]);
    while let Some((parent_index, linked_from, parent_size)) = queue.pop_front() {
        let links = sim.generators[parent_index].def.immediate_generators;
        for id in links.into_iter().flatten() {
            let Some((dir, linked_def)) = assets.particle_def_scoped(linked_from, &id) else {
                continue;
            };
            if seen.contains(&(dir, id)) {
                continue;
            }
            seen.push((dir, id));
            let size = order_scale::copied_size(linked_def, parent_size);
            let linked_def = order_scale::scaled(linked_def, size);
            let Some((template, sprite_frames, texture, linked_path)) =
                resolve(dir, &linked_def, images)
            else {
                continue;
            };
            let parent = &sim.generators[parent_index];
            let mut linked = parent.clone();
            linked.emission = EmissionClock::Legacy;
            linked.hand_off_anchors.clear();
            linked.element_draws = Default::default();
            linked.immediate_parent = Some(parent.entity);
            linked.linked_id = Some(id);
            linked.def_directory = dir;
            linked.def = linked_def;
            linked.setup_position = Vec3::from_array(linked_def.base_position);
            linked.orientation = particle_orientation(&linked_def);
            linked.emit_culled = false;
            if let Some(label) = linked.chunk_label.as_mut() {
                *label = ChunkLabel {
                    directory: dir,
                    name: id,
                };
            }
            // Unverified: the linked generator resolves its tracks and point spawn in its own
            // directory. Check which resources the reference binds for an immediate child.
            linked.tracks = GeneratorTracks::resolve(&linked_def, dir, assets, None)
                .with_point_spawn(&linked_def, dir, assets, global);
            linked.child_factories =
                resolve_child_factories(&linked_def, assets, global, dir, size, images, mats);
            linked.bound_radius = template_bound_radius(&template, &sprite_frames);
            linked.template = template;
            linked.sprite_frames = sprite_frames;
            linked.stopped = true;
            linked.mesh = meshes.add(empty_mesh());
            linked.draw_path = linked_path;
            let specular = specular_layer(&linked_def, linked.draw_path, assets, global, images);
            let material = mats.add(
                FfxiParticleMaterial::for_def(&linked_def, texture, dat_order, linked.draw_path)
                    .with_specular(specular),
            );
            linked.entity = commands
                .spawn((
                    InGameEntity,
                    Mesh3d(linked.mesh.clone()),
                    MeshMaterial3d(material),
                    Transform::IDENTITY,
                    Visibility::default(),
                    bevy::camera::visibility::NoFrustumCulling,
                    bevy::light::NotShadowCaster,
                    bevy::light::NotShadowReceiver,
                ))
                .id();
            linked.emit_rng = emit_seed(linked.entity);
            queue.push_back((sim.generators.len(), dir, size));
            sim.generators.push(linked);
        }
    }
}

/// The emit window a routine Particle stage gives a generator.
/// A continuous template or one whose elements have no life limit keeps its own source
/// window instead of the stage duration (docs/routine-auto-run-generator-observations-20261129.json
/// rule 1). With the shipped source window of 0, a life-0 element stands until a dampen or
/// stop stage ends it, and a continuous generator keeps emitting on its period while running.
fn routine_emit_window(def: &ParticleGeneratorDef, duration: u16) -> f32 {
    if def.continuous || def.max_life_frames == 0.0 {
        f32::from(def.source_clock.window.max(0))
    } else {
        f32::from(duration)
    }
}

/// When an auto-run generator in an actor's model DAT starts without a scheduler stage
/// (docs/actor-auto-run-generator-observations-20261129.json).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActorAutoStart {
    /// Attach modes 1, 2, 4, 5, 7-12 and 16-19: when the model finishes loading.
    ModelLoad,
    /// Attach modes 0, 14, 15 and 20: when the generator resource is built.
    ResourceBuild,
}

impl ActorAutoStart {
    /// `None` for a generator that is not auto-run, or whose attach mode needs a target
    /// (3, 6, 13), so only a scheduler stage starts it.
    pub fn of(def: &ParticleGeneratorDef) -> Option<Self> {
        if !def.auto_run {
            return None;
        }
        match def.attach_mode {
            1 | 2 | 4 | 5 | 7..=12 | 16..=19 => Some(Self::ModelLoad),
            0 | 14 | 15 | 20 => Some(Self::ResourceBuild),
            _ => None,
        }
    }
}

/// The most generators one actor starts when its model finishes loading.
const ACTOR_MODEL_LOAD_CAP: usize = 128;

/// Why an actor's auto-run effects must stay off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutoRunHold {
    /// The reference suspends a gated actor (see `kuluu_snapshot::Entity::visibility_gated`):
    /// its auto-run generators stop, and its resume reruns the model-load starts
    /// (docs/actor-auto-run-generator-observations-20261129.json, rule `hidden-npc-gate`).
    Gated,
    /// The actor draws no body. A corpse whose despawn sequence no longer draws its body
    /// ([`kuluu_render_actors::corpse_fade::DespawnPhase::draws_body`]) is hidden. So is a corpse
    /// whose routine colour has reached alpha 0
    /// ([`crate::scheduler_runtime::RoutineActorColour::hides_effects`]). This is not the
    /// reference suspension, so the generators keep their started or stopped state, and the
    /// actor's own stop stages still end them. Kuluu only stops drawing them.
    Hidden,
    /// A `CUTSCENE_ONLY` actor that no event shows or hides: the reference holds no actor for
    /// it, so nothing starts, and an event end removes every element at once
    /// (docs/throne-room-32004-timeline-implement-c399-w18-20261223.json).
    NotShown,
    /// A `CUTSCENE_ONLY` actor that the running event hides. Its auto-run generators do not
    /// start before the event first shows it; once started, they keep running through a hide.
    EventHidden,
}

/// Reads why an actor's auto-run effects must stay off, if they must.
#[derive(bevy::ecs::system::SystemParam)]
pub struct AutoRunSuspension<'w, 's> {
    q_parent: Query<'w, 's, &'static ChildOf>,
    q_world: Query<'w, 's, &'static kuluu_render_core::components::WorldEntity>,
    q_sequence: Query<'w, 's, &'static kuluu_render_actors::corpse_fade::ActorDespawnSequence>,
    q_colour: Query<'w, 's, &'static crate::scheduler_runtime::RoutineActorColour>,
    table: Option<Res<'w, kuluu_render_core::entity_table::EntityTable>>,
}

impl AutoRunSuspension<'_, '_> {
    /// `actor_root` is the render root; its parent is the tracked wire entity. The gate wins
    /// over a hidden body.
    pub fn hold(&self, actor_root: Entity) -> Option<AutoRunHold> {
        let owner = self.q_parent.get(actor_root).ok()?.parent();
        let gated = self
            .q_world
            .get(owner)
            .ok()
            .and_then(|world| self.table.as_ref()?.get(world.id))
            .is_some_and(|record| record.entity.visibility_gated());
        if gated {
            return Some(AutoRunHold::Gated);
        }
        let unshown = self
            .q_world
            .get(owner)
            .ok()
            .and_then(|world| self.table.as_ref()?.get(world.id))
            .filter(|record| {
                record.entity.status == kuluu_snapshot::status_type::CUTSCENE_ONLY
                    && !record.is_revealed()
            });
        if let Some(record) = unshown {
            return Some(match record.event_shown() {
                Some(_) => AutoRunHold::EventHidden,
                None => AutoRunHold::NotShown,
            });
        }
        let hidden = self
            .q_sequence
            .get(owner)
            .is_ok_and(|sequence| !sequence.phase.draws_body())
            || self
                .q_colour
                .get(owner)
                .is_ok_and(|colour| colour.hides_effects());
        hidden.then_some(AutoRunHold::Hidden)
    }

    /// Whether the actor's despawn sequence no longer draws its body, as opposed to a routine
    /// colour that hides it.
    pub fn body_gone(&self, actor_root: Entity) -> bool {
        let Some(owner) = self.q_parent.get(actor_root).ok().map(ChildOf::parent) else {
            return false;
        };
        self.q_sequence
            .get(owner)
            .is_ok_and(|sequence| !sequence.phase.draws_body())
    }

    /// Whether a gate or a hidden body keeps the actor's auto-run sounds off. Which sounds an
    /// event actor plays before the event shows it is not observed, so the event holds do not.
    pub fn suspended(&self, actor_root: Entity) -> bool {
        matches!(
            self.hold(actor_root),
            Some(AutoRunHold::Gated | AutoRunHold::Hidden)
        )
    }
}

/// Whether an actor's auto-run generators run, set by `spawn_actor_auto_run_particles`.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActorAutoRunState {
    /// Started and drawn.
    Running,
    /// Stopped by the visibility gate, or never started because the gate was closed.
    Suspended,
    /// Started but not drawn, because the actor draws no body.
    Hidden,
}

/// What `spawn_actor_auto_run_particles` does to an actor's auto-run generators this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AutoRunStep {
    /// Start every model-load and resource-build generator, as at model load.
    Start,
    /// Rerun only the model-load starts, as the reference does when the gate opens.
    Resume,
    /// Stop the generators and clear their elements.
    Suspend,
}

/// The next state and the start or stop step for an actor in `state` under `hold`. Hiding
/// and showing a hidden actor's generators is not a step.
fn auto_run_step(
    state: Option<ActorAutoRunState>,
    hold: Option<AutoRunHold>,
) -> (ActorAutoRunState, Option<AutoRunStep>) {
    use ActorAutoRunState::{Hidden, Running, Suspended};
    let next = match hold {
        None => Running,
        Some(AutoRunHold::Gated | AutoRunHold::NotShown) => Suspended,
        // An event hide neither stops a started actor nor starts an unstarted one.
        Some(AutoRunHold::EventHidden) => state.unwrap_or(Suspended),
        Some(AutoRunHold::Hidden) => Hidden,
    };
    let step = match (state, next) {
        // A gated actor starts nothing until the gate opens.
        (None, Suspended) => None,
        // A hidden body does not stop the model load, so the starts run. The actor's routines
        // can then stop them while the body is hidden.
        (None, _) => Some(AutoRunStep::Start),
        (Some(Suspended), Running | Hidden) => Some(AutoRunStep::Resume),
        (Some(Running | Hidden), Suspended) => Some(AutoRunStep::Suspend),
        // Showing or hiding the body neither starts nor stops a generator.
        (Some(_), _) => None,
    };
    (next, step)
}

/// Starts an actor's auto-run generators when its effects resource arrives, and stops or
/// restarts them as its visibility gate closes or opens. They emit until a stop stage,
/// suspension or the actor's despawn. Each mesh entity is a child of the actor root, so the
/// effect follows the actor.
///
/// A `CUTSCENE_ONLY` actor starts nothing until the event first shows it
/// ([`AutoRunHold::NotShown`]).
///
/// An actor gated from the start runs nothing. On resume the reference reruns only its
/// model-load starts (docs/actor-auto-run-generator-observations-20261129.json, rule
/// `hidden-npc-gate`). An actor that draws no body ([`AutoRunHold::Hidden`]) runs its
/// generators unseen. When its body draws again, only the generators that no stage stopped
/// meanwhile show again; none start anew.
pub fn spawn_actor_auto_run_particles(
    q_actors: Query<(
        Entity,
        &ActorAutoRunEffects,
        Option<&ActorAutoRunState>,
        Has<NoModelLoadStarts>,
    )>,
    q_parent: Query<&ChildOf>,
    q_off: Query<(), With<crate::scheduler_runtime::body_stage::AutoRunStartsOff>>,
    suspension: AutoRunSuspension,
    global: Option<Res<GlobalEffectDir>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<FfxiParticleMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut sim: ResMut<ParticleSimulator>,
    mut commands: Commands,
) {
    for (actor_root, fx, state, skip_model_load) in &q_actors {
        let state = state.copied();
        let hold = suspension.hold(actor_root);
        // An actor the event has not shown yet starts as a new one, at its first show.
        if state.is_none() && matches!(hold, Some(AutoRunHold::NotShown | AutoRunHold::EventHidden))
        {
            continue;
        }
        // Routines run on the tracked entity that parents the actor root, so stop and dampen
        // stages name that entity.
        let owner = q_parent.get(actor_root).map_or(actor_root, ChildOf::parent);
        let (next, step) = auto_run_step(state, hold);
        if state != Some(next) {
            commands.entity(actor_root).insert(next);
        }
        let resuming = match step {
            Some(AutoRunStep::Start) => Some(false),
            Some(AutoRunStep::Resume) => Some(true),
            Some(AutoRunStep::Suspend) => {
                sim.suspend_auto_run(owner);
                None
            }
            None => None,
        };
        if let Some(resuming) = resuming {
            start_actor_auto_run(
                ActorAutoRunStart {
                    fx,
                    actor_root,
                    owner,
                    resuming,
                    skip_model_load: skip_model_load || q_off.contains(owner),
                },
                global.as_deref(),
                &mut meshes,
                &mut mats,
                &mut images,
                &mut sim,
                &mut commands,
            );
        }
        // A hidden actor's routines can start an auto-run generator in any frame, so each
        // frame hides what the actor runs.
        if next == ActorAutoRunState::Hidden {
            if state != Some(ActorAutoRunState::Hidden) && suspension.body_gone(actor_root) {
                sim.end_owner_routines(owner);
            }
            sim.hide_auto_run(owner, true);
        } else if state == Some(ActorAutoRunState::Hidden) {
            sim.hide_auto_run(owner, false);
        }
    }
}

/// One actor whose model-load or resume starts run.
struct ActorAutoRunStart<'a> {
    fx: &'a ActorAutoRunEffects,
    actor_root: Entity,
    owner: Entity,
    /// Rerun only the model-load starts.
    resuming: bool,
    /// The actor carries [`NoModelLoadStarts`], or a routine set the 0x9A flag.
    skip_model_load: bool,
}

fn start_actor_auto_run(
    start: ActorAutoRunStart<'_>,
    global: Option<&GlobalEffectDir>,
    meshes: &mut Assets<Mesh>,
    mats: &mut Assets<FfxiParticleMaterial>,
    images: &mut Assets<Image>,
    sim: &mut ParticleSimulator,
    commands: &mut Commands,
) {
    let ActorAutoRunStart {
        fx,
        actor_root,
        owner,
        resuming,
        skip_model_load,
    } = start;
    // The reference walks the directory in file order. The decoded map does not keep that
    // order, so names order the starts and choose which model-load starts pass the cap.
    // A 0x22 haze generator is parsed into its own map, and it starts by the same rule.
    let particles = fx.assets.particle_defs.iter().filter_map(|(name, def)| {
        ActorAutoStart::of(def).map(|when| (when, name, AutoRunDef::Particle(def)))
    });
    let hazes = fx.assets.distortion_defs.iter().filter_map(|(name, dist)| {
        // No observation covers a camera-space haze that an actor model starts by itself.
        if dist.generator_view.element_projection {
            return None;
        }
        ActorAutoStart::of(&dist.generator_view).map(|when| (when, name, AutoRunDef::Haze(dist)))
    });
    let mut starts: Vec<_> = particles.chain(hazes).collect();
    starts.sort_unstable_by_key(|(_, name, _)| **name);
    let mut model_load_starts = 0;
    for (when, name, def) in starts {
        if resuming && when == ActorAutoStart::ResourceBuild {
            continue;
        }
        if when == ActorAutoStart::ModelLoad {
            if skip_model_load || model_load_starts == ACTOR_MODEL_LOAD_CAP {
                continue;
            }
            model_load_starts += 1;
        }
        let def = match def {
            AutoRunDef::Particle(def) => def,
            AutoRunDef::Haze(dist) => {
                let def_dir = fx
                    .assets
                    .distortion_defs_by_dir
                    .iter()
                    .filter(|((_, n), _)| n == name)
                    .map(|((dir, _), _)| *dir)
                    .min()
                    .unwrap_or(NO_LOCAL_DIR);
                haze::start_actor_haze(
                    dist,
                    GeneratorTracks::resolve(
                        &dist.generator_view,
                        def_dir,
                        &fx.assets,
                        global.map(|g| &g.assets),
                    ),
                    haze::ActorHaze {
                        name: *name,
                        def_dir,
                        actor_root,
                        owner,
                    },
                    meshes,
                    sim,
                    commands,
                );
                continue;
            }
        };
        let def_dir = fx
            .assets
            .particle_def_dirs
            .get(name)
            .copied()
            .unwrap_or(NO_LOCAL_DIR);
        spawn_actor_local_generator(
            ActorGenerator {
                name: *name,
                def: *def,
                def_dir,
                assets: &fx.assets,
                global: global.map(|g| &g.assets),
                actor_root,
                owner,
                attach_frame: true,
            },
            meshes,
            mats,
            images,
            sim,
            commands,
        );
    }
}

/// A def that an actor's model starts by itself.
enum AutoRunDef<'a> {
    Particle(&'a ParticleGeneratorDef),
    Haze(&'a ffxi_dat::particle_gen::DistortionGeneratorDef),
}

/// One generator to run on an actor until its owner stops or dampens it by name.
pub struct ActorGenerator<'a> {
    pub name: [u8; 4],
    pub def: ParticleGeneratorDef,
    /// The directory the generator was authored in. Its linked mesh, tracks and child
    /// generators resolve there first.
    pub def_dir: [u8; 4],
    pub assets: &'a ActionAssets,
    pub global: Option<&'a ActionAssets>,
    /// The entity that carries the actor's pose frame. The mesh entity becomes its child.
    pub actor_root: Entity,
    /// The entity that [`ParticleSimulator::stop_generator`] and
    /// [`ParticleSimulator::dampen_generator`] name.
    pub owner: Entity,
    /// Whether the def's attach mode places the generator on `owner`, as it places a
    /// routine-started one: at the attach reference point, with the setup position and the
    /// actor-size fits applied in that frame. False keeps the setup position as the origin in
    /// the actor root's frame, for a caller that places the mesh entity itself.
    pub attach_frame: bool,
}

/// Starts `gen` on its actor and returns the mesh entity, or `None` when its mesh does not
/// resolve. The generator emits until its owner stops it or the actor root despawns.
///
/// The mesh entity is a child of the actor root, which carries the FFXI->Bevy basis. So the
/// particle math stays in the DAT's FFXI-local frame, and the effect follows the actor.
pub fn spawn_actor_local_generator(
    gen: ActorGenerator<'_>,
    meshes: &mut Assets<Mesh>,
    mats: &mut Assets<FfxiParticleMaterial>,
    images: &mut Assets<Image>,
    sim: &mut ParticleSimulator,
    commands: &mut Commands,
) -> Option<Entity> {
    let ActorGenerator {
        name,
        def,
        def_dir,
        assets,
        global,
        actor_root,
        owner,
        attach_frame,
    } = gen;
    let (template, sprite_frames, tex, draw_path) =
        resolve_routine_mesh(assets, global, def_dir, &def, images)?;
    let specular = specular_layer(&def, draw_path, assets, global, images);
    let mat = mats.add(
        FfxiParticleMaterial::for_def(&def, tex, NO_DAT_ORDER, draw_path).with_specular(specular),
    );
    let mesh = meshes.add(empty_mesh());
    let bounds_half_extent = mmb_bounds_half_extent(draw_path, &def, assets, global);

    let entity = commands
        .spawn((
            InGameEntity,
            Mesh3d(mesh.clone()),
            MeshMaterial3d(mat),
            Transform::IDENTITY,
            ChildOf(actor_root),
            bevy::camera::visibility::NoFrustumCulling,
            bevy::light::NotShadowCaster,
            bevy::light::NotShadowReceiver,
        ))
        .id();

    debug!(
        "actor particle generator {} mesh {} blend {:?}",
        String::from_utf8_lossy(&name),
        String::from_utf8_lossy(&def.mesh_id),
        def.blend,
    );

    // The reference gives a generator that a model starts no target.
    let child_factories =
        resolve_child_factories(&def, assets, global, def_dir, None, images, mats);
    let setup = Vec3::from_array(def.base_position);
    // Until `track_attached_origins` finds the actor's pose, an attached generator emits from
    // its setup position in the root's frame, where an unattached one stays.
    let attached =
        attach_frame && def.attach_mode != ffxi_dat::particle_gen::attach_mode::UNATTACHED;
    let (origin, setup_position) = if attached {
        (Vec3::ZERO, setup)
    } else {
        (setup, Vec3::ZERO)
    };
    sim.generators.push(LiveGenerator {
        auto_run: true,
        auto_owner: Some((owner, name)),
        bounds_half_extent,
        def_directory: def_dir,
        orientation: particle_orientation(&def),
        actor_local: true,
        vel_basis: Vec3::ONE,
        child_factories,
        setup_position,
        actor_attach: attached.then_some(ActorAttach {
            owner,
            posed: false,
        }),
        ..LiveGenerator::new(
            def,
            GeneratorTracks::resolve(&def, def_dir, assets, None),
            template,
            sprite_frames,
            draw_path,
            mesh,
            entity,
            origin,
        )
    });
    Some(entity)
}

/// The bounding half extents of the MMB a name-keyed lookup bound, or zero for another kind of
/// mesh.
fn mmb_bounds_half_extent(
    draw_path: D3mDrawPath,
    def: &ParticleGeneratorDef,
    assets: &ActionAssets,
    global: Option<&ActionAssets>,
) -> Vec3 {
    if !matches!(draw_path, D3mDrawPath::Mmb | D3mDrawPath::MmbUntextured) {
        return Vec3::ZERO;
    }
    assets
        .mmbs
        .get(&def.mesh_id)
        .or_else(|| global.and_then(|g| g.mmbs.get(&def.mesh_id)))
        .map_or(Vec3::ZERO, |mmb| Vec3::from_array(mmb.bounds_half_extent))
}

// research/xim EnvironmentManager zone-static Generator: an auto-run particle
// generator embedded in the zone MZB DAT (Bastok Mines pump spray), placed in
// world space rather than parented to an actor. `origin` is already mzb->bevy;
// velocity/accel take the same basis so the spray arcs in Bevy space.
//
// `emit_culled` starts true when the def carries a camera test
// (research/xim EnvironmentManager zone-static Generator), so a zone-in does not
// burst every out-of-band emitter once; the first sync settles the in-band ones
// a frame later. All generators of the zone take that test in one sync, so those
// with the same period start in one phase.
pub fn spawn_zone_particle_generator(
    def: ParticleGeneratorDef,
    assets: &ActionAssets,
    global: Option<&ActionAssets>,
    origin: Vec3,
    opts: ZoneGeneratorOptions,
    meshes: &mut Assets<Mesh>,
    mats: &mut Assets<FfxiParticleMaterial>,
    images: &mut Assets<Image>,
    sim: &mut ParticleSimulator,
    commands: &mut Commands,
) -> Option<Entity> {
    spawn_zone_generator(
        def, None, assets, global, origin, opts, meshes, mats, images, sim, commands,
    )
}

/// [`spawn_zone_particle_generator`] for a generator whose mesh the DAT-tree lookup already
/// bound (`kuluu_render_gfx::mesh_link::link_zone_mesh`). An unresolved link spawns nothing. A link kind
/// the lookup does not cover keeps the name-keyed lookup. `assets` and `global` still supply
/// the keyframe tracks and child generators.
pub fn spawn_bound_zone_particle_generator(
    def: ParticleGeneratorDef,
    mesh: &ZoneMeshLookup,
    assets: &ActionAssets,
    global: Option<&ActionAssets>,
    origin: Vec3,
    opts: ZoneGeneratorOptions,
    meshes: &mut Assets<Mesh>,
    mats: &mut Assets<FfxiParticleMaterial>,
    images: &mut Assets<Image>,
    sim: &mut ParticleSimulator,
    commands: &mut Commands,
) -> Option<Entity> {
    let link = match mesh {
        ZoneMeshLookup::Linked(link) => Some(link.as_ref()),
        ZoneMeshLookup::Unresolved => return None,
        ZoneMeshLookup::NotCovered => None,
    };
    spawn_zone_generator(
        def, link, assets, global, origin, opts, meshes, mats, images, sim, commands,
    )
}

fn spawn_zone_generator(
    def: ParticleGeneratorDef,
    link: Option<&ZoneMeshLink>,
    assets: &ActionAssets,
    global: Option<&ActionAssets>,
    origin: Vec3,
    opts: ZoneGeneratorOptions,
    meshes: &mut Assets<Mesh>,
    mats: &mut Assets<FfxiParticleMaterial>,
    images: &mut Assets<Image>,
    sim: &mut ParticleSimulator,
    commands: &mut Commands,
) -> Option<Entity> {
    let undither = opts.resolve_alpha_dither;
    let (template, sprite_frames, tex, draw_path) = match link {
        Some(link) => linked_zone_mesh(link, images, undither)?,
        None => {
            resolve_zone_mesh(assets, opts.directory, &def, images, undither).or_else(|| {
                global.and_then(|g| resolve_zone_mesh(g, opts.directory, &def, images, undither))
            })?
        }
    };
    let specular = specular_layer(&def, draw_path, assets, global, images);
    let mat = mats.add(
        FfxiParticleMaterial::for_def(&def, tex, opts.dat_offset, draw_path)
            .with_specular(specular),
    );
    let mesh = meshes.add(empty_mesh());

    let entity = commands
        .spawn((
            InGameEntity,
            Mesh3d(mesh.clone()),
            MeshMaterial3d(mat),
            Transform::IDENTITY,
            Visibility::default(),
            bevy::camera::visibility::NoFrustumCulling,
            bevy::light::NotShadowCaster,
            bevy::light::NotShadowReceiver,
        ))
        .id();

    let child_factories =
        resolve_child_factories(&def, assets, global, opts.directory, None, images, mats);
    let bounds_half_extent = match link.map(|l| &l.mesh) {
        Some(LinkedMesh::Mmb(mmb)) => Vec3::from_array(mmb.bounds_half_extent),
        Some(_) => Vec3::ZERO,
        None => mmb_bounds_half_extent(draw_path, &def, assets, global),
    };
    let camera_gated =
        emit_gate::has_camera_gate(&def) && (def.emit_cull.is_some() || !opts.camera_relative);
    sim.generators.push(LiveGenerator {
        auto_run: true,
        birth_ordered: true,
        bounds_half_extent,
        orientation: particle_orientation(&def),
        camera_relative: opts.camera_relative,
        emit_culled: camera_gated,
        awaits_camera_test: camera_gated,
        weather_container: opts.weather_container,
        at_actor_feet: opts.at_actor_feet,
        child_factories,
        chunk_label: opts.name.map(|name| ChunkLabel {
            directory: opts.directory,
            name,
        }),
        ..LiveGenerator::new(
            def,
            GeneratorTracks::resolve(&def, opts.directory, assets, global).with_point_spawn(
                &def,
                opts.directory,
                assets,
                global,
            ),
            template,
            sprite_frames,
            draw_path,
            mesh,
            entity,
            origin,
        )
    });
    spawn_immediate_links(
        opts.directory,
        opts.name.unwrap_or_default(),
        assets,
        global,
        opts.dat_offset,
        None,
        |dir, linked_def, images| {
            resolve_zone_mesh(assets, dir, linked_def, images, undither).or_else(|| {
                global.and_then(|g| resolve_zone_mesh(g, dir, linked_def, images, undither))
            })
        },
        meshes,
        mats,
        images,
        sim,
        commands,
    );
    Some(entity)
}

// The fixed orientation a particle keeps, or None when its basis is rebuilt each draw. Batching
// does not matter: the reference turns each sub-particle quad by the element's own matrix, so the
// batched rain curtains and splashes (words 0x0004 and 0x0000) stay fixed in the world
// (docs/particle-camera-ring-velocity-rotation-billboard-contracts-20261220.md, "Orientation by
// setup word").
fn particle_orientation(def: &ParticleGeneratorDef) -> Option<Quat> {
    // An Xz element takes its basis from the camera each frame (`draw_basis_matrix`), so it has
    // no fixed orientation even though its DAT rotation still turns it. A Movement element takes
    // its basis from its displacement (`movement_basis`).
    let derived_basis = matches!(
        def.billboard,
        ParticleBillboard::Xz | ParticleBillboard::Movement | ParticleBillboard::MovementHorizontal
    );
    if def.camera_billboard || derived_basis {
        return None;
    }
    let r = def.init_rotation;
    Some(element_euler(def, r[0], r[1], r[2]))
}

// The element's angles in the order its billboard word selects.
fn element_euler(def: &ParticleGeneratorDef, x: f32, y: f32, z: f32) -> Quat {
    euler_in_order(def.euler_zyx, x, y, z)
}

/// Element angles as a rotation: X first with `zyx` set, Z first without it.
pub(crate) fn euler_in_order(zyx: bool, x: f32, y: f32, z: f32) -> Quat {
    if zyx {
        Quat::from_euler(EulerRot::ZYX, z, y, x)
    } else {
        Quat::from_euler(EulerRot::XYZ, x, y, z)
    }
}

// A rotation track's keys are half turns, and the angle the element spawned with replaces key 0
// (docs/point-list-spawn-observations-20261222.json, rotation_track).
fn rotation_track_angle(track: &KeyFrameTrack, progress: f32, seed: f32) -> f32 {
    half_turns(track.sample_from(progress, Some(seed / std::f32::consts::PI)))
}

/// A track value in half turns as an angle of at most half a turn in either direction.
fn half_turns(value: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    let angle = (value % 2.0) * PI;
    if angle > PI {
        angle - TAU
    } else if angle < -PI {
        angle + TAU
    } else {
        angle
    }
}

// The live orientation of a fixed-orientation particle: its 0x09 seed plus whatever the spin
// has added, in the same Euler order `particle_orientation` seeds with.
fn particle_rotation(p: &Particle, def: &ParticleGeneratorDef) -> Quat {
    // The phase-sheet updater sets screen roll as well as selecting the frame.
    // Clockwise in the viewport is positive Z in the DAT frame, whose Y points down.
    let z = if def.moon_phase_sprite {
        std::f32::consts::FRAC_PI_2
    } else {
        p.rotation.z
    };
    element_euler(def, p.rotation.x, p.rotation.y, z)
}

// The sec2 0x3B angle: the increment times the element counter, then half a turn back on every
// axis, the remainder keeping the dividend's sign
// (docs/particle-camera-ring-velocity-rotation-billboard-contracts-20261220.md, "Creation 0x3B
// rotation shift"). The stored angle is the element's: a later rotation track replaces it and a
// 0x47 child copies it.
fn incremental_rotation_angle(angle: f32, increment: f32, counter: f32) -> f32 {
    (angle + counter * increment) % std::f32::consts::TAU - std::f32::consts::PI
}

// Distinct per generator so two emitters sharing a def do not spawn identical particle clouds;
// deterministic so a rebuilt zone/weather set replays the same spread.
fn emit_seed(entity: Entity) -> u64 {
    let seed = crate::scheduler_runtime::SPLITMIX64_GOLDEN_RATIO;
    seed ^ entity.to_bits().wrapping_mul(seed)
}

fn next_unit(state: &mut u64) -> f32 {
    *state = crate::scheduler_runtime::lcg_next(*state);
    ((*state >> 40) as f32) / ((1u64 << 24) as f32)
}

/// Clears the routine effects of a dead mob whose status the server set to `DISAPPEAR`. An
/// effect-only model, such as the glass sphere of model 298, has no body to hide and no
/// auto-run state, so its routine generators would draw after the entity ended. A mob that the
/// server first reports as `DISAPPEAR` and then spawns for real keeps the generators that its
/// init routine starts, so only a mob the table reported alive is cleared.
pub fn clear_routine_effects_of_disappeared_owners(
    q_sequence: Query<
        (
            Entity,
            &kuluu_render_actors::corpse_fade::ActorDespawnSequence,
        ),
        (
            Changed<kuluu_render_actors::corpse_fade::ActorDespawnSequence>,
            With<kuluu_render_actors::despawn_sequence::SeenAlive>,
        ),
    >,
    mut sim: ResMut<ParticleSimulator>,
) {
    for (owner, sequence) in &q_sequence {
        if sequence.phase == kuluu_render_actors::corpse_fade::DespawnPhase::Disappeared {
            sim.clear_owner_routines(owner);
        }
    }
}

/// Ends what the old model of an in-place model change still runs: its routines and the
/// generators they started, which the tracked entity owns and so outlive the model's root.
/// The reference releases the old actor with all of them, and the new model's `init` starts
/// its own. The [`kuluu_render_gfx::action_assets::ActionAssets`] go too, because the first
/// writer keeps them and they are the old model's.
pub fn release_effects_of_changed_models(
    q_released: Query<Entity, Added<kuluu_render_actors::ffxi_actor_render::LookChangeAbsent>>,
    mut sim: ResMut<ParticleSimulator>,
    mut commands: Commands,
) {
    for owner in &q_released {
        sim.clear_owner_routines(owner);
        commands.entity(owner).try_remove::<(
            kuluu_render_actors::routine_timeline::ActiveSchedulers,
            kuluu_render_gfx::action_assets::ActionAssets,
            kuluu_render_actors::routine_timeline::ActionTarget,
        )>();
    }
}

/// Ends the routine effects of an actor that a pop tore down
/// ([`kuluu_render_actors::ffxi_actor_render::PopTeardown`]). The pop's new `init` starts its
/// own, so without this each pop adds one more copy of them. Model auto-run generators keep
/// running, as a rebuilt actor would start the same ones again.
pub fn release_effects_of_popped_actors(
    q_popped: Query<Entity, With<kuluu_render_actors::ffxi_actor_render::PopTeardown>>,
    mut sim: ResMut<ParticleSimulator>,
    mut commands: Commands,
) {
    for owner in &q_popped {
        sim.clear_owner_routines(owner);
        commands
            .entity(owner)
            .try_remove::<kuluu_render_actors::ffxi_actor_render::PopTeardown>();
    }
}

/// Ends the routines, routine effects and auto-run generators of an actor whose model was
/// released ([`kuluu_render_actors::cutscene_actor_state::EventActorReleased`]). In the reference the
/// generator and all its elements are gone with the actor, within 0.5 s of the release
/// (docs/event-generator-release-paired-implement-084c-w736-20261226.json). An actor that stays
/// after the event keeps its event routines and their effects.
pub fn release_effects_of_released_event_actors(
    q_released: Query<Entity, With<kuluu_render_actors::cutscene_actor_state::EventActorReleased>>,
    mut sim: ResMut<ParticleSimulator>,
    mut commands: Commands,
) {
    for owner in &q_released {
        sim.clear_owner_routines(owner);
        sim.clear_owner_auto_run(owner);
        commands.entity(owner).try_remove::<(
            kuluu_render_actors::cutscene_actor_state::EventActorReleased,
            kuluu_render_actors::routine_timeline::ActiveSchedulers,
            kuluu_render_gfx::action_assets::ActionAssets,
            kuluu_render_actors::routine_timeline::ActionTarget,
        )>();
    }
}

/// Clears the routine effects of the old zone at a zone change and at a disconnect
/// ([`ParticleSimulator::clear_zone_routines`]).
pub fn clear_routine_effects_on_zone_change(
    events: Res<kuluu_render_core::snapshot::EventLog>,
    mut cursor: Local<u64>,
    table: Option<Res<kuluu_render_core::entity_table::EntityTable>>,
    q_world: Query<(Entity, &kuluu_render_core::components::WorldEntity)>,
    mut sim: ResMut<ParticleSimulator>,
) {
    let total = events.pushed_total;
    let first = total.saturating_sub(events.recent.len() as u64);
    let left_zone = ((*cursor).max(first)..total).any(|g| {
        matches!(
            events.recent[(g - first) as usize],
            kuluu_snapshot::ViewerEvent::ZoneChanged { .. }
                | kuluu_snapshot::ViewerEvent::Disconnected { .. }
        )
    });
    *cursor = total;
    if !left_zone {
        return;
    }
    let self_id = table.and_then(|table| table.self_id());
    let player = q_world
        .iter()
        .find(|(_, world)| Some(world.id) == self_id)
        .map(|(entity, _)| entity);
    sim.clear_zone_routines(player);
}

/// Collects the participants of the running event from the viewer's `EventParticipant` cues.
/// The reference still draws the routine-started effects of an event participant whose record
/// draws no model: Rhapsodies event 30035 draws its closing logo card on a `DISAPPEAR` actor.
fn track_event_participants(
    events: &kuluu_render_core::snapshot::EventLog,
    cursor: &mut u64,
    participants: &mut std::collections::HashSet<u32>,
) {
    let total = events.pushed_total;
    let first_global = total.saturating_sub(events.recent.len() as u64);
    let from = (*cursor).max(first_global);
    *cursor = total;
    for g in from..total {
        match &events.recent[(g - first_global) as usize] {
            kuluu_snapshot::ViewerEvent::CutsceneStarted { .. }
            | kuluu_snapshot::ViewerEvent::CutsceneEnded
            | kuluu_snapshot::ViewerEvent::ZoneChanged { .. }
            | kuluu_snapshot::ViewerEvent::Disconnected { .. } => participants.clear(),
            kuluu_snapshot::ViewerEvent::Cutscene {
                cue: kuluu_snapshot::CutsceneCue::EventParticipant { server_id },
            } => {
                participants.insert(*server_id);
            }
            _ => {}
        }
    }
}

/// Hides the effects of a record that draws no actor: a `DISAPPEAR` record that holds none
/// ([`kuluu_render_core::entity_table::EntityRecord::disappeared_without_actor`]), a
/// [`kuluu_render_core::entity_table::EntityRecord::hidden_by_server`] one, one a player option
/// withholds and one over the optional actor limit. A sparkle, or the model of a crate or a blade,
/// is often a routine-started generator, which no hidden model root covers. A status that
/// brings the actor back shows the same generators again. An actor taking part in the running
/// event keeps its effects even when its record draws no model.
pub fn hide_effects_of_actorless_records(
    q_world: Query<(Entity, &kuluu_render_core::components::WorldEntity)>,
    table: Option<Res<kuluu_render_core::entity_table::EntityTable>>,
    events: Option<Res<kuluu_render_core::snapshot::EventLog>>,
    mut hidden: Local<std::collections::HashSet<Entity>>,
    mut cursor: Local<u64>,
    mut participants: Local<std::collections::HashSet<u32>>,
    mut sim: ResMut<ParticleSimulator>,
) {
    if let Some(events) = events {
        track_event_participants(&events, &mut cursor, &mut participants);
    }
    for (owner, world) in &q_world {
        let actorless = table
            .as_ref()
            .and_then(|table| table.get(world.id))
            .is_some_and(|record| {
                record.disappeared_without_actor()
                    || record.hidden_by_server()
                    || record.over_actor_limit()
                    || record.withheld()
            });
        // A running routine can start a generator in any frame, so each frame hides again.
        if actorless && !participants.contains(&world.id) {
            hidden.insert(owner);
            sim.hide_owner(owner, true);
        } else if hidden.remove(&owner) {
            sim.hide_owner(owner, false);
        }
    }
    hidden.retain(|owner| q_world.contains(*owner));
}

pub fn stop_generators_for_despawned_owners(
    q_alive: Query<()>,
    mut sim: ResMut<ParticleSimulator>,
) {
    sim.stop_generators_of_dead_owners(|e| q_alive.get(e).is_ok());
}

/// Ends the `init` and special-pose routines of a model root that a look rebuild replaced. The
/// reference destroys the old model object on a look change
/// (docs/actor-appearance-rebuild-execution-20261213.json), so its routines stop with it. Their
/// generators are not children of the root, so they are stopped here too.
pub fn end_replaced_model_routines(
    mut q_scheds: Query<(
        Entity,
        &mut ActiveSchedulers,
        &kuluu_render_actors::ffxi_actor_render::FfxiRenderRoot,
    )>,
    mut sim: ResMut<ParticleSimulator>,
) {
    for (owner, mut scheds, root) in &mut q_scheds {
        let current = root.0;
        let mut ended = Vec::new();
        scheds.routines.retain(|routine| {
            let replaced = routine
                .model_root
                .is_some_and(|model_root| model_root != current);
            if replaced {
                ended.push(routine.name);
            }
            !replaced
        });
        for name in ended {
            sim.stop_routine(owner, name);
        }
    }
}

// Per-update follow: a generator carrying updater 0x11 rebuilds its attach frame every update and blends
// the stored frame toward it: bit 0 the translation, bit 1 the rotation, at the authored rate.
// The translation re-snap is in docs/reference-citation-effects-particle2-contracts.json.
// Unverified: the rotation bit and the rate; read both off a generator that carries them.
// The level-up word is translation-only at a snap, so the origin tracks the posed reference
// while the rotation stays the activation yaw. The spawn path builds the frame once, so without
// this a cast aura or hit flash keeps emitting from where the actor stood when the stage fired.
//
// Attached actor auto-run generators are placed here too (`place_actor_auto_run`), in their
// actor root's frame. Zone generators and the camera and celestial origins have their own
// per-frame setters.
pub fn track_attached_origins(
    attach: AttachQueries,
    q_action_target: Query<&crate::scheduler_runtime::ActionTarget>,
    time: Res<Time>,
    mut sim: ResMut<ParticleSimulator>,
) {
    use ffxi_dat::particle_gen::AttachType;
    let frames = time.delta_secs() * ROUTINE_FPS;
    for g in &mut sim.generators {
        if let Some(placement) = g.actor_attach {
            place_actor_auto_run(g, placement, &attach, frames);
            continue;
        }
        // `voyage::place` follows these.
        if g.voyage_placed {
            continue;
        }
        let Some(origin_routine) = g.origin_routine else {
            continue;
        };
        let turn = generator_tracks::frame_turn(g);
        let follow = g
            .def
            .association
            .filter(|a| a.follow_position || a.follow_facing);
        if follow.is_none() && turn.is_none() {
            continue;
        }
        // xim's AttachType.None branch updates nothing; Sun/Moon ride
        // `set_celestial_origins` instead.
        match g.def.attach_type {
            AttachType::None | AttachType::Sun | AttachType::Moon => continue,
            _ => {}
        }
        let target = AttachTarget {
            entity: g
                .stage_target
                .or_else(|| q_action_target.get(origin_routine.owner).ok()?.0),
            scope: g.scope,
        };
        let Some(frame) = attach_frame(&g.def, origin_routine.owner, target, &attach) else {
            continue;
        };
        if let Some(turn) = turn {
            let frame = generator_tracks::turned(turn, frame);
            g.place_in(&frame);
            if let Some(follow) = follow {
                element_follow::apply(g, follow, &frame, follow_blend(follow.rate(), frames));
            }
            continue;
        }
        let Some(follow) = follow else {
            continue;
        };
        let blend = follow_blend(follow.rate(), frames);
        element_follow::apply(g, follow, &frame, blend);
        if follow.follow_position {
            g.origin = g.origin.lerp(frame.translation, blend);
        }
        if follow.follow_facing {
            g.frame_rot = g.frame_rot.slerp(frame.rotation, blend);
        }
    }
}

pub fn tick_particle_simulator(
    time: Res<Time>,
    voyage_state: Option<Res<kuluu_render_gfx::zone_spawn_tags::VoyageState>>,
    mut sim: ResMut<ParticleSimulator>,
    mut suppressed: Local<std::collections::BTreeSet<Entity>>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    trace: Option<Res<crate::scheduler_runtime::VfxTrace>>,
    lamp_halos: Option<Res<LampHalosOff>>,
    wall_washes: Option<Res<WallWashOff>>,
    mut trace_writer: MessageWriter<crate::scheduler_runtime::ParticleSpawnTrace>,
    mut sfx_writer: MessageWriter<crate::audio::SfxEvent>,
    ground: Option<Res<kuluu_render_gfx::dat_mzb::MzbCollisionGeometry>>,
    attach: AttachQueries,
    q_action_target: Query<&crate::scheduler_runtime::ActionTarget>,
    routine_clock: Option<Res<RoutineClock>>,
    area_records: actor_light::AreaRecords,
) {
    // Box kill switches, applied as a per-entity marker diff (live both ways): glow billboards
    // hide while the box's lamps row is set; wash volumes hide when their box row is unchecked.
    // Zone-static generators only re-dispatch on a zone load, so despawning would never bring
    // them back; the marker is non-destructive. The diff keeps steady-state command traffic at
    // zero, and an entry whose generator died with a zone change is dropped without a command
    // (the entity — and its marker — is already gone).
    // A real session inserts neither switch, so with nothing suppressed there is no diff to run.
    if lamp_halos.is_some() || wall_washes.is_some() || !suppressed.is_empty() {
        sync_halo_suppression(
            &sim,
            &mut suppressed,
            lamp_halos.is_some_and(|o| o.0),
            wall_washes.is_some_and(|o| o.0),
            &mut commands,
        );
    }
    // Element lives and generator ages count the routine frames of the update, as the reference's
    // do (docs/charts/combat-low-frame-rate-clocks.md). A frame with no paced update is no
    // generator update: nothing born in the last one is shown before its first.
    let frames = match routine_clock.as_deref() {
        Some(clock) if clock.is_paced() && clock.frames() <= 0.0 => return,
        Some(clock) => clock.frames(),
        None => time.delta_secs() * ROUTINE_FPS,
    };
    sim.voyage_frame = voyage_state.map_or(Mat4::IDENTITY, |v| v.frame);
    sim.ground = ground.as_deref().cloned();
    sim.sample_mean_frames(frames);
    rebuild_own_frames(&mut sim, &attach);
    actor_light::sync_from_zone(&mut sim, &attach, ground.as_deref(), &area_records);
    advance_simulator(&mut sim, frames);
    sim.record_expired_elements();
    detach_expired_parent_children(&mut sim);
    release_lingering_parents(&mut sim);
    remove_dead_generators(&mut sim, &mut commands, std::collections::BTreeSet::new());
    let tracing = trace.is_some_and(|t| t.0);
    // A first child update can itself give birth to parents, so this runs once per nesting level.
    let mut instantiate = |sim: &mut ParticleSimulator| {
        while instantiate_child_generators(
            sim,
            frames,
            &attach,
            &q_action_target,
            &mut commands,
            &mut meshes,
            tracing,
            &mut trace_writer,
            &mut sfx_writer,
        ) {}
    };
    let first_new_child = sim.generators.len();
    instantiate(&mut sim);
    update_births(&mut sim, first_new_child, frames);
    instantiate(&mut sim);
    let ParticleSimulator {
        generators,
        mean_aged,
        ..
    } = &mut *sim;
    mean_aged.retain(|entity| generators.iter().any(|g| g.entity == *entity));
    for g in generators {
        g.hold_back_newborns();
    }
}

fn sync_halo_suppression(
    sim: &ParticleSimulator,
    suppressed: &mut std::collections::BTreeSet<Entity>,
    halos_hidden: bool,
    washes_hidden: bool,
    commands: &mut Commands,
) {
    let live: std::collections::BTreeSet<Entity> =
        sim.generators.iter().map(|g| g.entity).collect();
    let desired: std::collections::BTreeSet<Entity> = sim
        .generators
        .iter()
        .filter(|g| {
            if is_lamp_halo_def(&g.def) {
                halos_hidden
            } else {
                washes_hidden && is_wall_wash_def(&g.def)
            }
        })
        .map(|g| g.entity)
        .collect();
    for &e in desired.difference(suppressed) {
        commands.entity(e).insert(HaloSuppressed);
    }
    for &e in suppressed.difference(&desired) {
        if live.contains(&e) {
            commands.entity(e).remove::<HaloSuppressed>();
        }
    }
    *suppressed = desired;
}

/// The camera turn a generator's 0x1F ring takes. A camera-space generator's frame is already the
/// view.
fn ring_camera_view(camera_space: bool, cam_rot: Quat) -> Quat {
    if camera_space {
        Quat::IDENTITY
    } else {
        cam_rot
    }
}

fn advance_simulator(sim: &mut ParticleSimulator, frames: f32) {
    let light = sim.clock.environment_light;
    let day_fraction = sim.clock.day_fraction;
    let voyage_frame = sim.voyage_frame;
    let camera_rot = sim.camera_rot;
    for g in &mut sim.generators {
        // A new generator emits before the first sync that would set its camera turn.
        if let Some(cam_rot) = camera_rot {
            g.cam_view = ring_camera_view(g.camera_space, cam_rot);
        }
        g.day_fraction = day_fraction;
        g.take_zone_light(light);
        g.take_ground(sim.ground.as_ref());
    }
    let parents: std::collections::HashSet<_> = sim
        .generators
        .iter()
        .filter_map(|g| g.immediate_parent)
        .collect();
    // Parents precede their children in the list, so a child reads the state its parent has after
    // this update, as the reference's last sec3 op does.
    if parents.is_empty() {
        for index in 0..sim.generators.len() {
            refresh_child(sim, index, frames);
            voyage::place(&mut sim.generators[index], voyage_frame, frames);
            let age_step = if sim.mean_aged.contains(&sim.generators[index].entity) {
                sim.mean_step
            } else {
                frames
            };
            advance_generator(&mut sim.generators[index], age_step);
        }
        return;
    }
    let mut births = std::collections::HashMap::<Entity, Vec<AnchorState>>::new();
    let mut pending = Vec::new();
    for index in 0..sim.generators.len() {
        refresh_child(sim, index, frames);
        let g = &mut sim.generators[index];
        voyage::place(g, voyage_frame, frames);
        let before = g.elements_emitted;
        advance_generator(g, frames);
        if g.immediate_parent.is_some() {
            pending.push(index);
        } else if parents.contains(&g.entity) {
            births.insert(
                g.entity,
                g.particles
                    .iter()
                    .skip(
                        g.particles
                            .len()
                            .saturating_sub((g.elements_emitted - before) as usize),
                    )
                    .map(|p| AnchorState::at_birth(g, p))
                    .collect(),
            );
        }
    }
    let entities: std::collections::HashSet<_> = sim.generators.iter().map(|g| g.entity).collect();
    while !pending.is_empty() {
        let before = pending.len();
        pending.retain(|index| {
            let g = &mut sim.generators[*index];
            let parent = g.immediate_parent.unwrap();
            if entities.contains(&parent) && !births.contains_key(&parent) {
                return true;
            }
            let emitted = match births.get(&parent) {
                Some(at) if frames > 0.0 => child_links::emit_at_births(g, at),
                _ => Vec::new(),
            };
            births.insert(g.entity, emitted);
            false
        });
        if pending.len() == before {
            break;
        }
    }
}

// A detached child stops following its parent and finishes its own particles; nothing updates it
// again, so it emits no more. Endless elements never expire on their own, so detaching drops them
// as an owner despawn does.
fn detach_child(g: Option<&mut LiveGenerator>) {
    if let Some(g) = g {
        g.parent = None;
        g.anchor = None;
        g.stopped = true;
        g.drop_endless_elements(true);
    }
}

// Children of particles reaped by advance_simulator this tick keep their last origin and drain
// their live particles instead of dying with the parent (Bead kuluu-next-o9ra).
fn detach_expired_parent_children(sim: &mut ParticleSimulator) {
    let detached: Vec<usize> = sim
        .generators
        .iter_mut()
        .flat_map(|g| std::mem::take(&mut g.detached_child_gens))
        .collect();
    for gi in detached {
        detach_child(sim.generators.get_mut(gi));
    }
}

/// Removes each lingering element (op 0x01 bit 29) whose child generators hold no element any
/// more and detaches those generators, which have nothing left to draw.
fn release_lingering_parents(sim: &mut ParticleSimulator) {
    let mut released = Vec::new();
    for gi in 0..sim.generators.len() {
        for pi in 0..sim.generators[gi].particles.len() {
            let p = &sim.generators[gi].particles[pi];
            let drained = p.lingering
                && p.child_gens.iter().all(|&ci| {
                    sim.generators
                        .get(ci)
                        .is_none_or(|child| child.particles.is_empty())
                });
            if drained {
                released.append(&mut sim.generators[gi].particles[pi].child_gens);
            }
        }
        sim.generators[gi]
            .particles
            .retain(|p| !(p.lingering && p.child_gens.is_empty()));
    }
    for gi in released {
        detach_child(sim.generators.get_mut(gi));
    }
}

// Removes generators and their live descendants, cascading through every nesting level;
// surviving references remap across compaction.
fn remove_dead_generators(
    sim: &mut ParticleSimulator,
    commands: &mut Commands,
    mut set: std::collections::BTreeSet<usize>,
) {
    for g in &mut sim.generators {
        set.extend(std::mem::take(&mut g.dead_child_gens));
    }
    if set.is_empty() {
        return;
    }
    loop {
        let mut added = Vec::new();
        for &gi in set.iter() {
            if let Some(g) = sim.generators.get(gi) {
                for p in &g.particles {
                    for &ci in &p.child_gens {
                        if !set.contains(&ci) {
                            added.push(ci);
                        }
                    }
                }
            }
        }
        if added.is_empty() {
            break;
        }
        set.extend(added);
    }
    let old_len = sim.generators.len();
    for (i, g) in sim.generators.iter().enumerate() {
        if set.contains(&i) {
            commands.entity(g.entity).try_despawn();
        }
    }
    let mut remap: Vec<Option<usize>> = vec![None; old_len];
    let mut ni = 0usize;
    for (oi, slot) in remap.iter_mut().enumerate() {
        if !set.contains(&oi) {
            *slot = Some(ni);
            ni += 1;
        }
    }
    let mut idx = 0usize;
    sim.generators.retain(|_| {
        let keep = remap[idx].is_some();
        idx += 1;
        keep
    });
    for g in &mut sim.generators {
        if let Some((pgi, pid)) = g.parent {
            if let Some(n) = remap.get(pgi).copied().flatten() {
                g.parent = Some((n, pid));
            }
        }
        for p in &mut g.particles {
            p.child_gens
                .retain(|ci| remap.get(*ci).copied().flatten().is_some());
            for ci in &mut p.child_gens {
                *ci = remap[*ci].unwrap();
            }
        }
    }
}

/// A continuous or life-0 expiry child has at most one element, so the live elements of its
/// resource go before it emits (rule B of
/// docs/astral-plinth-generator-rules-static-read-implement-0e8f-w44-20261224.json).
fn retire_live_resource(sim: &mut ParticleSimulator, expiry_origin: Option<RoutineOrigin>) {
    if let Some(o) = expiry_origin {
        sim.dampen_generator(o.owner, o.gen_id);
    }
}

/// The routine owner of the generator at `index`, or of the nearest generator it hangs from.
/// An actor auto-run start has no routine.
fn lineage_origin(generators: &[LiveGenerator], mut index: usize) -> Option<RoutineOrigin> {
    loop {
        let g = generators.get(index)?;
        if let Some(origin) = g.stage_origin() {
            return Some(origin);
        }
        if let Some((owner, gen_id)) = g.auto_owner {
            return Some(RoutineOrigin {
                owner,
                target: None,
                gen_id,
                routine: [0; 4],
            });
        }
        index = g.parent?.0;
    }
}

/// One child generator the tick owes: a sec2 child of a new element, or a sec4 0x01 burst.
struct SpawnReq {
    // The generator that holds child_factories[factory_idx].
    factory_owner: usize,
    // (generator index, particle id) the child is anchored to; None for an independent
    // sec4 expiry spawn.
    owner: Option<(usize, u64)>,
    pos: Vec3,
    factory_idx: usize,
    window: f32,
    // The dying element of an expiry burst.
    anchor: Option<AnchorState>,
    // A 0x44 child of an endless element: only its creation-time update runs.
    one_update: bool,
    // The attachment context an expiry child inherits
    // (per-update follow, updater 0x11).
    frame: AttachFrame,
}

/// Drains the child bindings that emission and expiry queued.
fn take_spawn_requests(sim: &mut ParticleSimulator) -> Vec<SpawnReq> {
    let inherited_frame = |g: &LiveGenerator, translation: Vec3| AttachFrame {
        translation,
        rotation: g.frame_rot,
        position_fit: g.position_fit,
        model_fit: g.model_fit,
    };
    let mut reqs: Vec<SpawnReq> = Vec::new();
    for (gi, g) in sim.generators.iter().enumerate() {
        for &ExpirySpawn { factory, anchor } in &g.pending_expiry_spawns {
            if g.child_factories.get(factory).is_some_and(|f| f.on_expiry) {
                reqs.push(SpawnReq {
                    factory_owner: gi,
                    owner: None,
                    pos: anchor.pos,
                    factory_idx: factory,
                    // research/xim ParticleExpirationHandlers.kt EmitChildHandler — one burst at
                    // expiry, never again (nothing re-emits the child afterwards).
                    window: 0.0,
                    anchor: Some(anchor),
                    one_update: false,
                    frame: inherited_frame(g, anchor.pos),
                });
            }
        }
        for p in &g.particles {
            if p.pending_child_factories.is_empty() {
                continue;
            }
            let at = particle_world(g, p);
            // research/xim ParticleInitializers.kt ChildGeneratorSetup — the child's max emit
            // time is the parent particle's life (infinite for a continuous-singleton parent).
            let window = if g.def.continuous {
                f32::INFINITY
            } else {
                p.life_frames
            };
            for &fidx in &p.pending_child_factories {
                if g.child_factories.get(fidx).is_some_and(|f| !f.on_expiry) {
                    reqs.push(SpawnReq {
                        factory_owner: gi,
                        owner: Some((gi, p.id)),
                        pos: at,
                        factory_idx: fidx,
                        window,
                        anchor: None,
                        one_update: g.def.is_singleton()
                            && g.def.life_variance_frames == 0
                            && g.child_factories[fidx].placement == ChildPlacement::Generator,
                        frame: inherited_frame(g, at),
                    });
                }
            }
        }
    }
    for g in &mut sim.generators {
        g.pending_expiry_spawns.clear();
        for p in &mut g.particles {
            p.pending_child_factories.clear();
        }
    }
    reqs
}

// research/xim ParticleInitializers.kt ChildGeneratorSetup + sec4
// EmitChildHandler — each parent particle gets its own child generator instance; a child is an
// ordinary LiveGenerator anchored to the parent, so nothing new in the draw path.
//
// Returns whether a child took its first update, which can leave more children to instantiate.
fn instantiate_child_generators(
    sim: &mut ParticleSimulator,
    frames: f32,
    attach: &AttachQueries<'_, '_>,
    q_action_target: &Query<&crate::scheduler_runtime::ActionTarget>,
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    tracing: bool,
    trace_writer: &mut MessageWriter<crate::scheduler_runtime::ParticleSpawnTrace>,
    sfx_writer: &mut MessageWriter<crate::audio::SfxEvent>,
) -> bool {
    let reqs = take_spawn_requests(sim);
    let mut updated = false;
    for r in reqs {
        let Some(f) = sim
            .generators
            .get(r.factory_owner)
            .and_then(|g| g.child_factories.get(r.factory_idx))
        else {
            continue;
        };
        // Clone the factory's payload out before pushing: the push shifts every index.
        let children = f.children.clone();
        let placement = f.placement;
        let child_name = f.name;
        let factory_origin = sim.generators[r.factory_owner].origin_routine;
        let stage_target = sim.generators[r.factory_owner].stage_target;
        let lineage = lineage_origin(&sim.generators, r.factory_owner);
        let factory = &sim.generators[r.factory_owner].def;
        let every_target = stage_reaches_every_target(
            factory.attach_mode,
            factory.continuous,
            factory.max_life_frames,
        );
        match &f.payload {
            ChildPayload::Sound {
                se_id,
                near,
                far,
                vertical_weight,
                release_frames,
                keep_audible,
            } => {
                if tracing {
                    let line = format!(
                        "child {} — SOUND se_id={} near={:.1} far={:.1}",
                        String::from_utf8_lossy(&f.name),
                        *se_id,
                        *near,
                        *far
                    );
                    info!("animationtest trace: {line}");
                    trace_writer.write(crate::scheduler_runtime::ParticleSpawnTrace(line));
                }
                // The child's sound answers to the generator its parent hangs from. Unverified:
                // play a child-bound sound and dampen that generator.
                let source = lineage.map(|o| crate::audio::SfxSource {
                    owner: o.owner,
                    generator: o.gen_id,
                    target: o.target.filter(|_| !every_target),
                });
                play_generator_sound(
                    *se_id,
                    source,
                    stage_target,
                    *near,
                    *far,
                    *vertical_weight,
                    *release_frames,
                    *keep_audible,
                    r.pos,
                    None,
                    sfx_writer,
                );
            }
            ChildPayload::Rumble {
                envelope,
                scale,
                near,
                far,
                camera_factor,
                life_frames,
            } => {
                if tracing {
                    let line = format!(
                        "child {} — RUMBLE armed near={:.1} far={:.1} life {:.1}s",
                        String::from_utf8_lossy(&f.name),
                        *near,
                        *far,
                        *life_frames / ROUTINE_FPS
                    );
                    info!("animationtest trace: {line}");
                    trace_writer.write(crate::scheduler_runtime::ParticleSpawnTrace(line));
                }
                arm_rumble_effect(
                    envelope.clone(),
                    *scale,
                    factory_origin.map(|o| o.owner),
                    stage_target,
                    *near,
                    *far,
                    *camera_factor,
                    *life_frames,
                    r.pos,
                    commands,
                );
            }
            ChildPayload::Draw(d) => {
                let mut d = ChildDraw::clone(d);
                // A child clone keeps its source window, and the rate track does nothing at
                // progress 0, so the authored period and count hold
                // (docs/item-use-rate-track-observations.json, unscheduled_generators).
                if d.def.source_clock.window <= 0 {
                    d.tracks.emission_rate = None;
                    d.def.rate_track = None;
                }
                // It also counts down from zero like a stage's clone; the parent's life bounds it.
                let emission = OrdinaryEmission::for_scheduled_stage(
                    &d.def,
                    d.label.name,
                    d.label.directory,
                    1,
                    &ActionAssets::default(),
                )
                .filter(|_| r.owner.is_some())
                .map_or(EmissionClock::Legacy, EmissionClock::Ordinary);
                let links = std::mem::take(&mut d.links);
                let mesh = meshes.add(empty_mesh());
                let entity = if d.haze_offset.is_some() {
                    haze::spawn_hidden_entity(commands, &mesh)
                } else {
                    child_links::spawn_mesh_entity(commands, &mesh, &d.mat)
                };
                let single = r.owner.is_none() && range_exempt(&d.def);
                let expiry_origin = lineage
                    .filter(|_| r.owner.is_none())
                    .map(|o| RoutineOrigin {
                        gen_id: child_name,
                        ..o
                    });
                if single {
                    retire_live_resource(sim, expiry_origin);
                }
                let new_idx = sim.generators.len();
                let scope = sim.generators[r.factory_owner].scope;
                let own_attach = lineage
                    .filter(|_| r.owner.is_some() || r.anchor.is_some())
                    .and_then(|o| {
                        let target = AttachTarget {
                            entity: stage_target.or_else(|| q_action_target.get(o.owner).ok()?.0),
                            scope,
                        };
                        OwnAttach::build(&d.def, o.owner, target, attach)
                    });
                let in_parent_frame =
                    r.anchor.is_some() && d.def.parent_position_copy && own_attach.is_none();
                let setup_position = if r.owner.is_some() || in_parent_frame || own_attach.is_some()
                {
                    Vec3::from_array(d.def.base_position)
                } else {
                    Vec3::ZERO
                };
                let mut child = LiveGenerator {
                    own_attach,
                    expiry_origin,
                    stage_target,
                    setup_position,
                    emission,
                    emit_window_frames: r.window,
                    parent: r.owner,
                    child_placement: placement,
                    child_label: Some(d.label),
                    haze_offset: d.haze_offset,
                    child_factories: children,
                    anchor: r.anchor,
                    orientation: particle_orientation(&d.def),
                    ..LiveGenerator::new(
                        d.def,
                        d.tracks,
                        d.template,
                        d.sprite_frames,
                        d.draw_path,
                        mesh,
                        entity,
                        r.pos,
                    )
                };
                if in_parent_frame {
                    child.sit_in_parent_frame(&sim.generators[r.factory_owner]);
                } else if let Some(own) = own_attach {
                    child.place_in(&own.frame);
                } else {
                    child.place_in(&r.frame);
                }
                if let Some((ogi, _)) = r.owner {
                    let owner = &sim.generators[ogi];
                    child.cam_view = owner.cam_view;
                    child.view_depth_axis = owner.view_depth_axis;
                    child.frame_owner = (placement == ChildPlacement::Generator
                        && child.def.parent_position_copy
                        && child.own_attach.is_none()
                        && !owner.def.camera_attached_base)
                        .then_some(owner.entity);
                }
                sim.generators.push(child);
                if let Some((ogi, pid)) = r.owner {
                    if let Some(p) = sim
                        .generators
                        .get_mut(ogi)
                        .and_then(|g| g.particles.iter_mut().find(|p| p.id == pid))
                    {
                        p.child_gens.push(new_idx);
                    }
                }
                child_links::spawn_links(sim, new_idx, links, commands, meshes);
                // The reference updates the clone once inside the parent's creation, and a
                // single-element expiry child once before it stops it.
                if r.owner.is_some() || single {
                    let first = frames.min(REFERENCE_TICK_FRAMES);
                    let clock = if r.owner.is_some() {
                        child_clock_frames(frames)
                    } else {
                        first
                    };
                    refresh_child(sim, new_idx, 0.0);
                    if let (None, Some(cam_rot)) = (r.owner, sim.camera_rot) {
                        let child = &mut sim.generators[new_idx];
                        child.cam_view = ring_camera_view(child.camera_space, cam_rot);
                    }
                    sim.generators[new_idx].day_fraction = sim.clock.day_fraction;
                    let light = sim.clock.environment_light;
                    sim.generators[new_idx].take_zone_light(light);
                    sim.generators[new_idx].actor_light =
                        sim.generators[r.factory_owner].actor_light;
                    sim.generators[new_idx].take_ground(sim.ground.as_ref());
                    advance_generator_clocked(&mut sim.generators[new_idx], clock, first);
                    child_links::emit_linked_births(sim, new_idx);
                    sim.generators[new_idx].stopped |= single || r.one_update;
                    updated = true;
                }
            }
        }
    }
    updated
}

// research/xim ParticleInitializers.kt ChildGeneratorSetup — localDir.getNullableChildRecursivelyAs,
// then root().getNullableChildRecursivelyAs. DAT directories are flat 4-char names, so the
// recursion degenerates to a scoped lookup (own dir first, then any dir of the same tier).
fn resolve_child_factories(
    def: &ParticleGeneratorDef,
    assets: &ActionAssets,
    global: Option<&ActionAssets>,
    def_dir: [u8; 4],
    target_size: Option<f32>,
    images: &mut Assets<Image>,
    mats: &mut Assets<FfxiParticleMaterial>,
) -> Vec<ChildFactory> {
    let mut visited = std::collections::HashSet::new();
    resolve_child_bindings(
        def,
        assets,
        global,
        def_dir,
        target_size,
        images,
        mats,
        &mut visited,
    )
}

fn resolve_child_bindings(
    def: &ParticleGeneratorDef,
    assets: &ActionAssets,
    global: Option<&ActionAssets>,
    def_dir: [u8; 4],
    target_size: Option<f32>,
    images: &mut Assets<Image>,
    mats: &mut Assets<FfxiParticleMaterial>,
    visited: &mut std::collections::HashSet<([u8; 4], [u8; 4])>,
) -> Vec<ChildFactory> {
    // (id, on_expiry): the sec2 per-particle bindings in authored order, then the sec4 expiry
    // bindings.
    let mut out = Vec::new();
    let per_particle = [
        (def.child_generator, false, ChildPlacement::Generator),
        (def.child_generator_2, false, ChildPlacement::Element),
        (def.child_generator_3, false, ChildPlacement::ElementInView),
    ];
    let on_expiry = def
        .emit_child_ids
        .map(|id| (id, true, ChildPlacement::Generator));
    for (id_opt, on_expiry, placement) in per_particle.into_iter().chain(on_expiry) {
        let Some(id) = id_opt else { continue };
        // research/xim ParticleInitializers.kt ChildGeneratorSetup — the 0x44 family stays in
        // the parent's tier.
        let resolved = assets
            .particle_def_scoped(def_dir, &id)
            .map(|(dir, d)| (assets, dir, d));
        let Some((tier, child_dir, child_def)) = resolved else {
            // Not a particle def: the same id may name a sound or distortion generator — those
            // kinds spawn through the shared dispatch too (ai90 in the zone DATs is a 0x22
            // distortion bound by i900's sec2 0x44).
            if let Some(sound) = assets
                .sound_defs
                .get(&id)
                .or_else(|| global.and_then(|g| g.sound_defs.get(&id)))
            {
                if let Some(se_id) = generator_se_id(assets, global, &sound.sep_id) {
                    out.push(ChildFactory {
                        name: id,
                        on_expiry,
                        placement,
                        payload: ChildPayload::Sound {
                            se_id,
                            near: sound.near,
                            far: sound.far,
                            vertical_weight: sound_vertical_weight(sound),
                            release_frames: sound.max_life_frames,
                            keep_audible: sound.keep_audible,
                        },
                        children: Vec::new(),
                    });
                }
            } else if let Some(dist) = assets
                .distortion_defs
                .get(&id)
                .or_else(|| global.and_then(|g| g.distortion_defs.get(&id)))
            {
                out.push(ChildFactory {
                    on_expiry,
                    placement,
                    ..haze::child_factory(
                        dist,
                        assets,
                        global,
                        ChunkLabel {
                            directory: def_dir,
                            name: id,
                        },
                    )
                });
            } else {
                error!(
                    "child generator '{}' of gen '{}' [{}] unresolved — no tier holds a particle, sound or distortion def; parent keeps running",
                    String::from_utf8_lossy(&id),
                    String::from_utf8_lossy(&def.mesh_id),
                    String::from_utf8_lossy(&def_dir),
                );
            }
            continue;
        };
        // A cycle in the binding chain would recurse forever; retail data has none. Two parents
        // may bind the same generator, so an id leaves the set after its own chain.
        if visited.contains(&(child_dir, id)) {
            error!(
                "child generator '{}' of gen '{}' [{}] forms a binding cycle — chain dropped",
                String::from_utf8_lossy(&id),
                String::from_utf8_lossy(&def.mesh_id),
                String::from_utf8_lossy(&def_dir),
            );
            continue;
        }
        // sec2 0x82 + sec3 0x5F: a rumble child never draws — same dispatch as the routine path.
        if let (Some(track_id), Some([near, far, camera_factor])) =
            (child_def.rumble_track, child_def.rumble_falloff)
        {
            let Ok(Some(envelope)) = authored_track(tier, global, Some(track_id), id, child_dir)
            else {
                continue;
            };
            out.push(ChildFactory {
                name: id,
                on_expiry,
                placement,
                payload: ChildPayload::Rumble {
                    envelope,
                    scale: child_def
                        .rumble_scale
                        .unwrap_or(ffxi_dat::particle_gen::RumbleScale::FULL),
                    near,
                    far,
                    camera_factor,
                    life_frames: child_def.max_life_frames,
                },
                children: Vec::new(),
            });
            continue;
        }
        visited.insert((child_dir, id));
        let size = if on_expiry {
            order_scale::copied_size(child_def, target_size)
        } else {
            target_size
        };
        let child = child_links::drawable_child(
            child_def,
            tier,
            global,
            ChunkLabel {
                directory: child_dir,
                name: id,
            },
            size,
            images,
            mats,
            visited,
        );
        visited.remove(&(child_dir, id));
        let Some(child) = child else {
            error!(
                "child generator '{}' of gen '{}' [{}] has no drawable mesh — binding dropped",
                String::from_utf8_lossy(&id),
                String::from_utf8_lossy(&def.mesh_id),
                String::from_utf8_lossy(&def_dir),
            );
            continue;
        };
        out.push(ChildFactory {
            on_expiry,
            placement,
            ..child
        });
    }
    out
}

/// The section-2 0x18 draw: `rand() % bound` as a uniform integer in `0..bound`, from one
/// `[0, 1)` unit draw. A zero bound draws 0.
fn brightness_draw(bound: u8, unit: f32) -> u8 {
    ((unit * f32::from(bound)) as u8).min(bound.saturating_sub(1))
}

/// Ops 0x90 and 0x69 scale each colour byte by its channel of the weather light and truncate it.
/// A result at or below zero is 0; above 255 only the low 8 bits remain
/// (docs/particle-environment-light-op90-observations-20261129.json).
fn environment_lit(rgb: Vec3, term: Vec3) -> Vec3 {
    let lit = |c: f32, k: f32| {
        let byte = ((c * 255.0).round() * k).trunc();
        if byte <= 0.0 {
            0.0
        } else {
            f32::from(byte as u32 as u8) / 255.0
        }
    };
    Vec3::new(lit(rgb.x, term.x), lit(rgb.y, term.y), lit(rgb.z, term.z))
}

/// Op 0x69 sets the element's colour to its saved colour under the zone light of this update.
/// Without a zone light the element keeps the colour it has
/// (docs/particle-relight-op69-static-read-implement-084c-w678-20261226.json).
fn relight(p: &mut Particle, light: Option<Vec3>) {
    if let (Some(rgb), Some(term)) = (p.unlit_rgb, light) {
        p.rgb = environment_lit(rgb, term);
    }
}

/// Adds one brightness step to the red, green and blue colour bytes, each wrapping at 256 as
/// the reference's byte adds do. The channels are bytes/255.
fn brighten_wrapping(rgb: Vec3, step: u8) -> Vec3 {
    let add = |c: f32| {
        f32::from(((c * 255.0).round().clamp(0.0, 255.0) as u8).wrapping_add(step)) / 255.0
    };
    Vec3::new(add(rgb.x), add(rgb.y), add(rgb.z))
}

/// Section-1 0x04: each update re-derives the emission period and count from the rate curve at
/// the generator's life progress before the update. At progress 0, which is the whole life of a
/// generator without a window, the authored period and count hold. A positive rate also pulls a
/// longer pending wait down to the new period. A rate of zero or less parks the wait at 32767
/// frames, so nothing emits until the curve rises again
/// (docs/item-use-rate-track-observations.json, rate_contract and unscheduled_generators).
fn apply_emission_rate(g: &mut LiveGenerator, pre_age: f32) {
    let Some(track) = g.tracks.emission_rate.as_ref() else {
        return;
    };
    let progress = if g.emit_window_frames > 0.0 {
        (pre_age / g.emit_window_frames).min(1.0)
    } else {
        0.0
    };
    if progress <= 0.0 {
        return;
    }
    let rate = track.sample(progress);
    set_emission_rate(g, rate);
}

/// Section-1 0x17: each update re-derives the emission period and count from the rate curve at
/// the Vana'diel day fraction, as [`apply_emission_rate`] does at the life progress. Returns
/// whether the rate blocks emission. The rule is
/// [`clock_emission_rate`](ffxi_dat::particle_gen::clock_emission_rate).
fn apply_clock_emission_rate(g: &mut LiveGenerator) -> bool {
    let rate = ffxi_dat::particle_gen::clock_emission_rate(
        g.def.clock_emission_rate_track,
        g.def.continuous || g.def.max_life_frames == 0.0,
        g.tracks.clock_emission_rate.as_ref(),
        g.day_fraction,
    );
    rate.is_some_and(|rate| !set_emission_rate(g, rate))
}

/// Gives the generator the emission timing of `rate`. Returns `false` when the rate parks the
/// wait.
fn set_emission_rate(g: &mut LiveGenerator, rate: f32) -> bool {
    let mut timing = ffxi_dat::particle_gen::EmissionTiming {
        frames_per_emission: g.def.frames_per_emission,
        particles_per_emission: g.def.particles_per_emission,
        wait_frames: g.def.frames_per_emission + g.emit_jitter - g.emit_accum,
    };
    let open = timing.set_rate(rate);
    g.def.frames_per_emission = timing.frames_per_emission;
    g.def.particles_per_emission = timing.particles_per_emission;
    g.emit_jitter = 0.0;
    g.emit_accum = timing.frames_per_emission - timing.wait_frames;
    open
}

// XiZone.cpp XiZone::GetDrawDistance: the band a 0x0A block with no authored maximum falls
// back to.
fn zone_draw_distance(draw: Option<&kuluu_render_gfx::dat_mzb::DrawDistance>) -> f32 {
    draw.map_or(
        kuluu_render_gfx::dat_mzb::RETAIL_FALLBACK_DRAW_DISTANCE,
        |d| d.world,
    )
}

// A continuous or life-0 generator emits without testing its range (rule A of
// docs/astral-plinth-generator-rules-static-read-implement-0e8f-w44-20261224.json).
/// Whether a 0x1E or 0x2D stage ends the generator for every target: an unattached continuous or
/// life-0 one. Any other generator loses only the instance whose caster and target are the
/// routine's (docs/astral-plinth-generator-rules-static-read-implement-0e8f-w44-20261224.json
/// rule_B).
fn stage_reaches_every_target(attach_mode: u8, continuous: bool, max_life_frames: f32) -> bool {
    attach_mode == 0 && (continuous || max_life_frames == 0.0)
}

fn range_exempt(def: &ParticleGeneratorDef) -> bool {
    def.continuous || def.max_life_frames == 0.0
}

/// Whether the generator's 0x0A camera-distance band blocks emission from `eye`, or `None`
/// for a generator that has no band to test. An exempt generator is never blocked.
fn out_of_emit_range(g: &LiveGenerator, eye: Vec3, zone_draw: f32) -> Option<bool> {
    let cull = g
        .def
        .emit_cull
        .filter(|_| !g.camera_relative && !g.camera_space)?;
    if range_exempt(&g.def) {
        return Some(false);
    }
    Some(cull.out_of_range(eye.distance(emitter_position(g)), zone_draw))
}

// Where the generator stands in world space. A routine generator from a zone DAT keeps origin at
// the zone origin and carries its authored position as the element setup position.
fn emitter_position(g: &LiveGenerator) -> Vec3 {
    if g.actor_local {
        return g.entity_world.transform_point(g.origin);
    }
    let setup = g.setup_position * g.vel_basis;
    // The voyage matrix turns the authored position; no other zone frame here does.
    g.origin
        + if g.voyage_placed {
            g.frame_rot * setup
        } else {
            setup
        }
}

fn is_movement_billboard(g: &LiveGenerator) -> bool {
    matches!(
        g.def.billboard,
        ParticleBillboard::Movement | ParticleBillboard::MovementHorizontal
    )
}

// Where each movement or banking element is before an update, in its frame's axes. Empty for any
// other element and for an update of no time.
fn movement_positions(
    g: &LiveGenerator,
    elements: std::ops::Range<usize>,
    frames: f32,
) -> Vec<Vec3> {
    if !(is_movement_billboard(g) || g.def.turn_bank.is_some()) || frames <= 0.0 {
        return Vec::new();
    }
    g.particles[elements]
        .iter()
        .map(|p| track_local(g, p, particle_progress(p)))
        .collect()
}

// The movement billboard's direction source: the element's displacement over this update, from
// whatever moved it, not its velocity
// (docs/particle-camera-ring-velocity-rotation-billboard-contracts-20261220.md, "Element matrices
// per update").
fn store_motion(g: &mut LiveGenerator, first: usize, positions_before: Vec<Vec3>) {
    for (i, before) in (first..).zip(positions_before) {
        let p = &g.particles[i];
        if p.ended {
            continue;
        }
        let moved = track_local(g, p, particle_progress(p)) - before;
        let motion = particle_frame(g, p).rotation * moved;
        g.particles[i].motion = Some(motion);
    }
}

// Whether an element of this age has run out. The update that takes it there runs its end-of-life
// section and none of the sec3 updaters
// (docs/particle-element-end-static-read-implement-2d89-w65-20261228.json).
fn life_ran_out(p: &Particle, age_frames: f32) -> bool {
    p.life_frames - age_frames < EXPIRY_REMAINING_FRAMES
}

// Ages the given elements by one update and runs their per-element updaters. An element whose life
// runs out here is only marked as ended.
fn update_elements(g: &mut LiveGenerator, elements: std::ops::Range<usize>, frames: f32) {
    let accel = g
        .def
        .accel
        .map(|a| Vec3::from_array(a) * g.vel_basis * frames);
    let osc_applier_x = g.def.oscillation_applier_x;
    let osc_applier_y = g.def.oscillation_applier_y;
    let osc_applier_z = g.def.oscillation_applier_z;
    // CYyGenerator.cpp CYyGenerator::ElemIdle case 0x02 — retail position-steps the element
    // only while the generator's sec3 carries the 0x02 PositionUpdater, so a velocity without
    // the block never moves the particle (research/xim ParticleUpdaters.kt PositionUpdater is
    // the only integrator of the position transform's velocity).
    // Contract observed (static): docs/reference-citation-effects-particle-contracts.json.
    let position_updater = g.def.position_updater;
    let positions_before = movement_positions(g, elements.clone(), frames);
    let uv_scroll = Vec2::from_array(g.def.uv_scroll);
    let relife = g.def.relife_on_expiry;
    let linger = g.def.linger_for_children;
    for p in &mut g.particles[elements.clone()] {
        let age = p.age_frames + frames;
        // A relife handler restores the life, and an element that waits for its child elements
        // stays, so both take the updaters.
        let stays = (relife && p.life_frames > 0.0) || (linger && !p.child_gens.is_empty());
        if life_ran_out(p, age) && !stays {
            p.ended = true;
            continue;
        }
        p.age_frames = age;
        // Reference observation (docs/effects-particle-uvscroll-survey-131d-w472-20261208.json):
        // the 0x27/0x28 offset is payload x the element's own frames since spawn, so each
        // element's offset starts when it spawns rather than at generator start.
        p.uv += uv_scroll * frames;
        // The 0x1C/0x1D updaters replace the same offset with the track sample modulo 2.0
        // (docs/particle-uv-offset-track-20261214.json).
        for (axis, track) in g.tracks.uv.iter().enumerate() {
            if let Some(track) = track {
                let curve = g.def.uv_track_curves[axis];
                let seed = Some(p.uv_seed[axis]);
                p.uv[axis] = track.sample_curve(curve, particle_progress(p), seed) % UV_OFFSET_WRAP;
            }
        }
        // A batched element's sec3 0x03 acceleration drives its sub-particles
        // (`SubParticle::at`), not the element.
        if let (Some(a), true) = (accel, p.cloud.is_empty()) {
            p.vel += a;
        }
        if position_updater {
            p.pos += p.vel * frames;
        }
        velocity_tracks::apply(&g.tracks.velocity, g.vel_basis, p);
        // sec3 0x2F follows the sec3 0x02 position step, so the new direction moves the element
        // from the next update.
        if g.def.velocity_rotation_updater {
            p.vel = velocity_along_local_x(p, g.vel_basis);
        }
        // sec3 0x26 VelocityRotator turns the stored velocity in place by one fixed matrix per
        // update, after the 0x02 position step and the 0x03 accel step (docs/particle-
        // rotator-reflection-static-research-20261202.md section A). The payload scales to the
        // 30 FPS baseline as amount x (frames / 2).
        if let Some(amount) = g.def.velocity_rotator {
            let turn = velocity_rotator_matrix(amount, frames, g.vel_basis);
            p.vel = turn * p.vel;
            p.rel_vel = turn * p.rel_vel;
        }
        // The 0x44 dampening override is in docs/reference-citation-effects-particle2-contracts.json.
        // Unverified: the age over life sampling; read the factor at two ages of one element.
        if let Some([dampen, _]) = g.def.velocity_dampener {
            let progress = (p.age_frames / p.life_frames).clamp(0.0, 1.0);
            let factor = g
                .tracks
                .dampening_factor
                .as_ref()
                .map(|t| t.sample(progress))
                .unwrap_or(dampen);
            let f = factor.powf(frames);
            p.vel *= f;
            p.rel_vel *= f;
        }
        // sec3 0x29/0x2A/0x2B: after the base position step, each present applier adds its
        // sway at the element's age before this update.
        if let Some(osc) = &p.osc {
            for (axis, applier) in [(0, osc_applier_x), (1, osc_applier_y), (2, osc_applier_z)] {
                if let Some(applier) = applier {
                    p.pos += oscillation_delta(
                        applier,
                        axis,
                        osc,
                        p.age_frames - frames,
                        frames,
                        g.vel_basis,
                    );
                }
            }
        }
        p.scale += p.scale_vel * frames;
        p.scale_z += p.scale_z_vel * frames;
        p.rotation += p.spin * frames;
        g.tracks.rate.advance(p, frames);
        g.tracks.day_turn.advance(p, g.day_fraction, frames);
        let progress = (p.age_frames / p.life_frames).clamp(0.0, 1.0);
        for (axis, track) in g.tracks.rotation.iter().enumerate() {
            if let Some(track) = track {
                p.rotation[axis] = rotation_track_angle(track, progress, p.rotation_seed[axis]);
            }
        }
        if g.def.rotation_updater {
            if let Some(accel) = g.def.rotation_accel {
                p.spin += Vec3::from_array(accel) * frames;
            }
        }
        if g.def.scale_updater {
            if let Some(accel) = g.def.scale_accel {
                p.scale_vel += Vec2::new(accel[0], accel[1]) * frames;
                p.scale_z_vel += accel[2] * frames;
            }
        }
        // sec3 0x0C ColorTransformModifier: the transform itself drifts, and the applier reads the
        // drifted value. No shipped generator carries both a nonzero base and a modifier, so the
        // table order between them is unobservable in the data.
        if let Some(ct) = p.color_transform.as_mut() {
            let applier = g.def.color_transform_applier;
            let mut alpha = ct.alpha.or(p.copied_alpha).unwrap_or(g.def.init_color[3]);
            for _ in 0..color_transform_updates(age - frames, age) {
                // Handler 0x1004d822: each word gains trunc(modifier x seconds of the update),
                // truncating toward zero, as a wrapping 16-bit add.
                if let Some(modifier) = g.def.color_transform_modifier {
                    for (word, m) in ct.words.iter_mut().zip(modifier) {
                        let gain = (f32::from(m) * COLOR_TRANSFORM_UPDATE_SECONDS).trunc();
                        *word = word.wrapping_add(gain as i32 as i16);
                    }
                }
                // Handler 0x1004d808: R, G, B and alpha each take the byte step of their word.
                if applier {
                    let step = REFERENCE_TICK_FRAMES;
                    p.rgb.x = apply_color_transform_channel(p.rgb.x, ct.words[0], step);
                    p.rgb.y = apply_color_transform_channel(p.rgb.y, ct.words[1], step);
                    p.rgb.z = apply_color_transform_channel(p.rgb.z, ct.words[2], step);
                    alpha = apply_color_transform_channel(alpha, ct.words[3], step);
                }
            }
            if applier {
                ct.alpha = Some(alpha);
            }
        }
        // Every shipped generator orders sec3 0x69 after 0x0B and before the colour tracks, so
        // the relight discards the transform's red, green and blue, and `particle_draw` lets a
        // track replace the lit channel.
        relight(p, g.environment_light);
    }
    roll_by_order_key(g, elements.clone());
    turn_bank::advance(g, elements.start, &positions_before, frames);
    if is_movement_billboard(g) {
        store_motion(g, elements.start, positions_before);
    }
}

// sec3 0x59 replaces the Z rotation from the ordering key. The key reads the camera of the last
// sync, as the reference reads the key its last draw stored (docs/charts/effects-order-key-roll.md).
fn roll_by_order_key(g: &mut LiveGenerator, elements: std::ops::Range<usize>) {
    let Some(roll) = g.def.order_key_roll else {
        return;
    };
    for i in elements {
        if !g.particles[i].ended {
            let key = g.def.order_key(element_view_depth(g, &g.particles[i]));
            g.particles[i].rotation.z = roll.angle(key);
        }
    }
}

// The reference draws no element before its first update. An element of a routine generator gets
// that update in its birth frame. So do the elements of a child generator that is born with such
// an element, and the parent's update then drives the child generator a second time. Zone,
// weather and later child elements wait for the next frame. An element's step is at most one
// reference update, so a long frame cannot end an element that nothing has drawn. An element whose
// life that update runs out is removed at once and never drawn
// (docs/particle-newborn-first-update-static-read-implement-084c-w661-20261226.json).
fn update_births(sim: &mut ParticleSimulator, first_new_child: usize, frames: f32) {
    if frames <= 0.0 {
        return;
    }
    let step = frames.min(REFERENCE_TICK_FRAMES);
    for index in 0..sim.generators.len() {
        let g = &sim.generators[index];
        let parent_updated = g
            .parent
            .and_then(|(parent, id)| Some(id < sim.generators.get(parent)?.first_newborn_id));
        if g.updates_at_birth() {
            update_newborns(&mut sim.generators[index], step);
        } else if index >= first_new_child && parent_updated == Some(true) {
            refresh_child(sim, index, step);
            advance_generator_clocked(&mut sim.generators[index], child_clock_frames(frames), step);
            child_links::emit_linked_births(sim, index);
        }
    }
    // A child of an element that ended here has had its run for this frame, so the next tick's
    // advance must not give it another.
    detach_expired_parent_children(sim);
}

fn update_newborns(g: &mut LiveGenerator, step: f32) {
    let first = g.particles.partition_point(|p| p.id < g.first_newborn_id);
    g.first_newborn_id = g.next_particle_id;
    let newborns = first..g.particles.len();
    if !newborns.is_empty() {
        update_elements(g, newborns, step);
        reap_expired(g);
    }
}

/// The frame delta that a child generator adds to its age and emission countdown in an update
/// inside its parent element's birth, so that its births do not depend on the frame rate
/// (docs/charts/combat-low-frame-rate-clocks.md, "Particle element ages"). A frame near one
/// reference tick counts as that tick.
fn child_clock_frames(frames: f32) -> f32 {
    if frames <= REFERENCE_TICK_FRAMES + ORDINARY_TICK_JITTER_FRAMES {
        frames.min(REFERENCE_TICK_FRAMES)
    } else {
        frames.min(REFERENCE_FRAME_DELTA_LIMIT_FRAMES)
    }
}

fn advance_generator(g: &mut LiveGenerator, frames: f32) {
    advance_generator_clocked(g, frames, frames);
}

/// One update of `g`. Its age and emission clock advance by `frames`, and its live elements by
/// `element_frames`.
fn advance_generator_clocked(g: &mut LiveGenerator, frames: f32, element_frames: f32) {
    g.first_newborn_id = g.next_particle_id;
    g.expired_in_update.clear();
    if g.hidden {
        g.particles.clear();
        return;
    }
    let pre_age = g.age_frames;
    g.age_frames += frames;

    // research/xim ParticleGenerator.kt emit — completed particles are swept
    // before emission, so a continuous singleton re-emits the same tick its
    // predecessor expires.
    reap_expired(g);

    // Particles emitted below were born during this tick, so the ageing pass must not charge them
    // the whole frame: at 30 fps retail (frame step 2, static read in
    // docs/particle-rotator-reflection-static-research-20261202.md) that error is invisible,
    // but one long frame (the blocking
    // action-DAT read) would otherwise age a freshly emitted short-life particle past its life and
    // sweep it before it ever renders.
    let pre_emit_len = g.particles.len();

    generator_tracks::apply(g, pre_age);

    // An ordinary item clock samples its own rate track in `advance_ordinary_emission`.
    if matches!(g.emission, EmissionClock::Legacy) {
        apply_emission_rate(g, pre_age);
    }
    let clock_blocked = apply_clock_emission_rate(g);

    // research/xim: a maxLifeSpan of 0 marks a singleton — emit one particle once.
    let singleton = g.def.is_singleton();
    // A generator whose age has reached its window emits nothing more, whether or not it ever
    // emitted (docs/generator-setup-0x17-clock-rate-reference-implement-084c-w511-20261225.json).
    let window_open = pre_age < emit_window_end(g);
    // The camera test blocks only the burst: a generator out of range keeps its phase, and one that
    // comes into range waits for its running period
    // (docs/child-generator-long-frame-births-static-read-implement-2d89-w32-20261228.json,
    // camera_test_and_phase). The reference never tests a continuous generator.
    let clock_held = g.emit_culled && (g.awaits_camera_test || g.def.continuous);
    let clock_runs = !g.stopped && !clock_held && window_open && !emit_done(g);
    if !g.hand_off_anchors.is_empty() {
        emit_hand_off(g);
    } else if singleton {
        // `age_frames <= frames` already pins this to the first tick, so the emit window must not
        // gate it: a long frame (the blocking action-DAT read precedes these) makes age_frames
        // exceed a dur=0 stage's 1-frame window on that very tick and the singleton never fires.
        if !g.stopped && g.particles.is_empty() && g.age_frames <= frames {
            // An element life of 0 has no time limit, for the auto-run zone billboards (the
            // sun, the moon, the sea) and for a routine stage alike. A routine template with
            // life 0 keeps its source window of 0 (`routine_emit_window`), so a dur=0 stage
            // gives the same unbounded life. The element stands until a dampen ends it, as
            // model 2825's orb does until `kil1`/`efkl` and model 2941's `efon` singletons
            // tm00/tm02 do until `efof` (reference census: age 0, no remaining frames).
            // A stop also ends it (`ParticleSimulator::stop_generator_before`).
            // Specs: docs/waypoint-activation-scheduler-observations-20261129.json,
            // docs/routine-auto-run-generator-observations-20261129.json.
            let bounded = g.emit_window_frames.max(g.def.max_life_frames);
            let life = if g.def.max_life_frames < 0.0 {
                g.def.max_life_frames
            } else if bounded <= 0.0 {
                f32::INFINITY
            } else {
                bounded.max(1.0)
            };
            emit(g, life);
        }
    } else if emit_window_end(g) <= 0.0 {
        // A zero emission window emits on its first positive update
        // (docs/item-use-particle-lifetime-observations.json ordinary_countdown_contract).
        if frames > 0.0 && !g.stopped && !g.emit_culled && !clock_blocked && g.age_frames <= frames
        {
            for _ in 0..emission_count(g) {
                let life = varied_life(g);
                emit(g, life);
            }
        }
    } else if matches!(g.emission, EmissionClock::Ordinary(_)) {
        advance_ordinary_emission(g, pre_age, frames);
    } else if clock_runs {
        g.emit_accum += frames;
        while g.emit_accum >= g.def.frames_per_emission + g.emit_jitter {
            // research/xim ParticleGenerator.kt emit — a continuous-singleton
            // generator holds one live particle and re-emits the moment it
            // expires (the accumulator stays primed, capped to one period).
            if g.def.continuous && !g.particles.is_empty() {
                g.emit_accum = g.def.frames_per_emission + g.emit_jitter;
                break;
            }
            g.emit_accum -= g.def.frames_per_emission + g.emit_jitter;
            g.emit_jitter = emission_jitter(g);
            if g.emit_culled {
                continue;
            }
            for _ in 0..emission_count(g) {
                let life = varied_life(g);
                emit(g, life);
                if g.def.continuous {
                    break;
                }
            }
        }
    }

    update_elements(g, 0..pre_emit_len, element_frames);
    // Elements born this tick wait for their first update: a negative-life element stays
    // live until the next tick's pre-emit sweep ends it (dwfc.5.3).
    reap_expired_within(g, pre_emit_len);

    // A continuous generator re-emits "the moment its particle expires"
    // (research/xim ParticleGenerator.kt emit). The aging above can push the lone
    // particle past its life within this same tick, after the pre-emit sweep
    // already ran — replace it now so the mesh is never empty at render and the
    // body does not blink out for a frame.
    if g.def.continuous
        && g.def.max_life_frames >= 0.0
        && g.particles.is_empty()
        && !g.emit_culled
        && window_open
        && continuous_active(g)
    {
        let life = varied_life(g);
        emit(g, life);
    }
}

// docs/waypoint-activation-scheduler-observations-20261129.json rule 1: a stage 0x3F
// replacement emits once for each element it took over, then its emitter is finished. That element
// is the parent of the emission, so the parent-copy blocks read it
// (docs/hand-off-parent-static-read-implement-2d89-w38-20261228.json). The new elements live for
// the replacement's own element life, and a life of 0 has no limit. A dampen or stop stage before
// the first update leaves nothing to emit.
//
// A continuous or life-0 replacement builds one element in all, whatever its burst count.
fn emit_hand_off(g: &mut LiveGenerator) {
    let mut anchors = std::mem::take(&mut g.hand_off_anchors);
    if anchors.is_empty() || g.stopped {
        return;
    }
    let single = range_exempt(&g.def);
    if single {
        anchors.drain(..anchors.len() - 1);
    }
    for anchor in anchors {
        g.anchor = Some(anchor);
        let count = if single { 1 } else { emission_count(g) };
        for _ in 0..count {
            let life = if g.def.max_life_frames == 0.0 {
                f32::INFINITY
            } else {
                varied_life(g)
            };
            emit(g, life);
        }
        if g.def.parent_position_copy {
            anchor.attach.adopt(&mut g.def);
        }
    }
    g.anchor = None;
    g.stopped = true;
}

/// An actor auto-run generator whose period outlasts its element life never emits a second
/// burst in the reference. It ends once its first burst has expired
/// (kuluu-next-w7r7.57, .20 and .26: 2745 w*3, 1102 pp11 and 789 kpk0 and kpk1 each end
/// after one burst). A singleton keeps its one element, and an overlapping generator keeps
/// a live element between emissions, so neither matches.
fn actor_auto_run_burnt_out(g: &LiveGenerator) -> bool {
    g.auto_run
        && (g.auto_owner.is_some() || g.origin_routine.is_some())
        && !g.def.is_singleton()
        && !g.hidden
        && !g.emit_culled
        && g.elements_emitted > 0
        && g.particles.is_empty()
        && g.def.frames_per_emission > g.def.max_life_frames
}

// research/xim ParticleGenerator.kt isDoneEmitting — a scheduled generator stops once its
// emit window has elapsed AND it has emitted at least one burst; the primed accumulator gives
// that first burst on the generator's first tick whatever that frame's length (a 30 fps tick
// advances two frames and would otherwise skip past a dur=0/1 window before ever emitting).
fn emit_done(g: &LiveGenerator) -> bool {
    g.age_frames > emit_window_end(g) && g.elements_emitted > 0
}

// docs/routine-auto-run-generator-observations-20261129.json rule 1: a continuous template
// keeps its source window instead of the stage duration, and a generator with window 0 has
// no window end; it emits while its running bit is set. Pso'Xja b164 brmn is such a
// generator (continuous, source window 0); the reference keeps its instance running with no
// live element (docs/effects-particle-retrial-implement-2660-w37-20261219.json).
fn emit_window_end(g: &LiveGenerator) -> f32 {
    if g.auto_run
        || (g.def.continuous
            && matches!(g.emission, EmissionClock::Legacy)
            && g.emit_window_frames <= 0.0)
    {
        f32::INFINITY
    } else {
        g.emit_window_frames
    }
}

fn continuous_active(g: &LiveGenerator) -> bool {
    !g.stopped && !emit_done(g)
}

// The 0x29/0x2A/0x2B phase step per frame of age, scaled by the payload's first float.
const OSCILLATION_PHASE_PER_FRAME: f32 = 1.0 / 60.0;

// The position add of one sec3 oscillation applier over a `frames` update
// (docs/reference-citation-effects-particle-contracts.json native_contracts.per_frame_ops
// oscillation): d = sin(age × p4 / 60 + p8) × amplitude × frames, where p4 and p8 are the
// payload's first two floats and age counts frames since spawn. 0x29 (axis 0) adds d along
// (cos θ, 0, sin θ), 0x2A (axis 1) along DAT +Y, and 0x2B (axis 2) along (sin θ, 0, cos θ),
// with θ the 0x3D heading. The add is built in the DAT frame and mapped into the
// integration frame by `vel_basis`.
fn oscillation_delta(
    applier: [f32; 3],
    axis: usize,
    osc: &Oscillation,
    age_frames: f32,
    frames: f32,
    vel_basis: Vec3,
) -> Vec3 {
    let [frequency, phase, _] = applier;
    let d = (age_frames * frequency * OSCILLATION_PHASE_PER_FRAME + phase).sin()
        * osc.amplitude[axis]
        * frames;
    let (sin, cos) = osc.heading.sin_cos();
    let dat = match axis {
        0 => Vec3::new(cos * d, 0.0, sin * d),
        1 => Vec3::new(0.0, d, 0.0),
        _ => Vec3::new(sin * d, 0.0, cos * d),
    };
    dat * vel_basis
}

// The sec2 0x3D heading: −atan2(dz, dx) of the element's DAT-frame spawn offset from the
// generator origin (docs/reference-citation-effects-particle-contracts.json
// native_contracts.creation_ops oscillation). A zero offset gives 0.
fn oscillation_heading(offset_dat: Vec3) -> f32 {
    -offset_dat.z.atan2(offset_dat.x)
}

// A batched (CheckFlag29, flags 0x20000000) sprite-sheet generator. FFXiMain.dll 30261102_0
// ElemGenerate case 1 VA 0x10050E8A builds it as one element that carries its own sub-particle
// batch (`Particle::cloud`). Batched generators with other meshes keep the ordinary element path:
// what they draw is not yet observed.
fn is_batched_sheet(def: &ParticleGeneratorDef) -> bool {
    def.batched && def.mesh_kind == ParticleMeshKind::SpriteSheet
}

// FFXiMain.dll 30261102_0 Idle VA 0x1004A750: the weat/ count scale, applied to the density
// scalar (1.0 by default) on the unbatched arm only.
const WEATHER_COUNT_SCALE: f32 = 0.3;

// An unscaled burst emits ppe + 1, so a ppe=0 def (hit2's g020/g022 spark emitters) fires one
// particle every period. Identified binary: a burst has count + 1 elements once a rate track sets the
// count field (docs/charts/effects-generator-emission-and-blend.md); unverified for the header count of a
// generator with no track outside weat/ (count the elements of one burst). Under weat/ the inclusive
// loop runs to trunc(ppe * 0.3), so a burst emits that plus one (docs/particle-weather-sheet-population-observations-20261129.json). A batched
// sheet emits one element per period (FFXiMain.dll 30261102_0 Idle VA 0x1004A6BE), which draws
// the population itself.
fn emission_count(g: &LiveGenerator) -> u32 {
    if is_batched_sheet(&g.def) {
        return 1;
    }
    if !g.weather_container {
        return g.def.particles_per_emission + 1;
    }
    (g.def.particles_per_emission as f32 * WEATHER_COUNT_SCALE) as u32 + 1
}

// Each burst draws the wait to the next one: the authored period plus a uniform whole number of
// frames below the emission variance (docs/particle-weather-sheet-population-observations-20261129.json
// period rule; docs/sandoria-lamp-draw-observations-20261129.json glass flicker).
fn emission_jitter(g: &mut LiveGenerator) -> f32 {
    let variance = g.def.emission_variance.trunc();
    if variance < 2.0 {
        return 0.0;
    }
    (next_unit(&mut g.emit_rng) * variance)
        .floor()
        .min(variance - 1.0)
}

// A batch this small draws every record (FFXiMain.dll 30261102_0 sub-particle walker VA
// 0x10063C80).
const BATCH_FULL_DRAW_BELOW: u32 = 20;
// The walker's halving for a batch under weat/ (field_DE bit 0).
const WEATHER_BATCH_DRAW_SCALE: f32 = 0.5;

// How many of a batch's `population` records the reference draws. The density scalar is taken
// at its 1.0 default: game config id 59, which sets it, maps to no observed option yet.
fn batched_draw_count(population: u32, weather_container: bool) -> u32 {
    if population < BATCH_FULL_DRAW_BELOW {
        return population;
    }
    let scale = if weather_container {
        WEATHER_BATCH_DRAW_SCALE
    } else {
        1.0
    };
    (population as f32 * scale) as u32
}

// One record of a batched element's sub-particle population, in view axes.
#[derive(Clone, Copy, Debug, PartialEq)]
struct SubParticle {
    offset: Vec3,
    velocity: Vec3,
}

impl SubParticle {
    // The offset from the element after `age` frames: P + tV + t²G/2. The sec3 0x2C term
    // (k - 1)·D is left out, as its block-to-k mapping is not yet established.
    fn at(&self, age: f32, accel: Vec3) -> Vec3 {
        self.offset + self.velocity * age + accel * (0.5 * age * age)
    }
}

// FFXiMain.dll 30261102_0 population routine VA 0x10064010, run by sec2 0x56 (VA 0x10051941):
// ppe + 1 records, each from one (a, b, c) draw in [-1, 1). The offset is a uniform box scaled by
// the 0x06/0x07 radius and the 0x07 axis scales. The velocity is the sec2 0x08 speed along that
// draw's direction plus the sec2 0x02 velocity. Only the records the walker draws are kept.
fn sub_particle_cloud(g: &mut LiveGenerator) -> Vec<SubParticle> {
    let population = g.def.particles_per_emission + 1;
    let drawn = batched_draw_count(population, g.weather_container);
    let (radius, axis_scale) = g.def.position_variance.map_or((0.0, Vec3::ONE), |v| {
        (v.radius_variance, Vec3::from_array(v.axis_scale))
    });
    let speed = g.def.relative_velocity.unwrap_or(0.0);
    let base_velocity = Vec3::from_array(g.def.init_velocity);
    (0..drawn)
        .map(|_| {
            let draw = Vec3::new(
                next_unit(&mut g.emit_rng) * 2.0 - 1.0,
                next_unit(&mut g.emit_rng) * 2.0 - 1.0,
                next_unit(&mut g.emit_rng) * 2.0 - 1.0,
            );
            SubParticle {
                offset: draw * radius * axis_scale,
                velocity: draw.normalize_or_zero() * speed + base_velocity,
            }
        })
        .collect()
}

// A batched element's sub-particle centres in the frame `rebuild_mesh` writes. FFXiMain.dll
// 30261102_0 draw VA 0x1003F130 draws the element in camera space and turns each offset by the
// inverse view rotation every draw, while the element stays where it spawned. The element or
// generator attach rotation the reference also applies is identity for the observed weather
// (docs/weather-flake-drift-observations-20261129.json).
fn sub_particle_centres(
    g: &LiveGenerator,
    p: &Particle,
    cam_rot: Quat,
    element: Vec3,
) -> Vec<Vec3> {
    let accel = g.def.accel.map_or(Vec3::ZERO, Vec3::from_array);
    p.cloud
        .iter()
        .map(|s| element + view_turned_offset(cam_rot, s.at(p.age_frames, accel)))
        .collect()
}

// The world offset of an authored sub-particle offset. The reference adds R⁻¹·p to the
// element's camera-space centre, with R the world-to-view rotation in game axes. Its view axes
// are Bevy's camera axes (x right, y up, looking along -z; r26 read the live VIEW and
// projection). Game world axes are Bevy's with Y and Z flipped (F, `mzb_to_bevy`, a half turn
// about X). So R = cam_rot⁻¹·F, and the camera-space offset is R⁻¹·p = F·(cam_rot·p), which
// cam_rot then turns into Bevy world axes. The drift is fixed neither to the screen nor to the
// world: an authored +Y falls down the screen and its sideways lean follows the camera yaw
// (docs/weather-flake-drift-observations-20261129.json).
fn view_turned_offset(cam_rot: Quat, offset: Vec3) -> Vec3 {
    let game_world_to_bevy = Vec3::new(1.0, -1.0, -1.0);
    cam_rot * ((cam_rot * offset) * game_world_to_bevy)
}

/// The particle's spawn scale on x/y and z: the 0x0F base plus the 0x11 shared draw and the
/// 0x10 per-axis draws (research/xim ParticleInitializers.kt; CYyGenerator.cpp ElemGenerate
/// case 0x10 draws x, y and z). The z draw runs for a flat sprite too, keeping the draw stream.
fn initial_scale(g: &mut LiveGenerator) -> (Vec2, f32) {
    let mut scale = Vec2::new(g.def.init_scale[0], g.def.init_scale[1]);
    let mut scale_z = g.def.init_scale[2];
    if let Some(v) = g.def.single_scale_variance {
        let draw = next_unit(&mut g.emit_rng) * v;
        scale += Vec2::splat(draw);
        scale_z += draw;
    }
    if let Some(var) = g.def.scale_variance {
        scale += Vec2::new(
            next_unit(&mut g.emit_rng) * var[0],
            next_unit(&mut g.emit_rng) * var[1],
        );
        scale_z += next_unit(&mut g.emit_rng) * var[2];
    }
    (scale, scale_z)
}

/// The 0x12 scale rate on x/y and z plus the 0x13 per-axis variance draws; zero while the
/// sec3 0x08 ScaleUpdater is off, so a rate without it stays inert. The variance draws run
/// even without the updater, as the reference's transform velocity does.
fn initial_scale_velocity(
    g: &mut LiveGenerator,
    random_velocity: Option<(TransformSlot, f32)>,
) -> (Vec2, f32) {
    let mut scale_vel = Vec2::ZERO;
    let mut scale_z_vel = 0.0;
    if let Some(rate) = g.def.scale_rate() {
        scale_vel = Vec2::new(rate[0], rate[1]);
        scale_z_vel = rate[2];
        if let Some(var) = g.def.scale_velocity_variance {
            scale_vel += Vec2::new(
                (next_unit(&mut g.emit_rng) * 2.0 - 1.0) * var[0],
                (next_unit(&mut g.emit_rng) * 2.0 - 1.0) * var[1],
            );
            scale_z_vel += (next_unit(&mut g.emit_rng) * 2.0 - 1.0) * var[2];
        }
        if let Some((TransformSlot::Scale, draw)) = random_velocity {
            scale_vel = Vec2::splat(draw);
            scale_z_vel = draw;
        }
    }
    (scale_vel, scale_z_vel)
}

// The sec2 0x4E / 0x4F offset of the next element, in the frame `Particle::pos` holds. A camera
// frame point is turned by the camera and taken out of the attach frame, as the reference
// cancels the element matrix (docs/point-list-spawn-observations-20261222.json).
fn point_spawn_offset(g: &mut LiveGenerator) -> Vec3 {
    let (Some(spawn), Some(points)) = (g.def.point_spawn, &g.tracks.spawn_points) else {
        return Vec3::ZERO;
    };
    let index = match spawn.pick {
        // The reference's sec2 0x01 initializer counts the element before 0x4F reads the
        // counter, so the first element takes point 1
        // (docs/shell-and-sleepga-paired-readings-implement-084c-w56-20261224.json).
        PointPick::Counted => (g.elements_emitted as usize + 1) % points.len(),
        PointPick::Random => {
            ((next_unit(&mut g.emit_rng) * points.len() as f32) as usize).min(points.len() - 1)
        }
    };
    let point = Vec3::from_array(points[index]);
    if spawn.camera_frame {
        g.frame_rot.inverse() * (g.actor_rot.inverse() * (g.cam_view * point))
    } else {
        point * g.vel_basis
    }
}

fn emit(g: &mut LiveGenerator, life_frames: f32) {
    // A batched sheet element skips the 0x06 spread but keeps the 0x07 one (FFXiMain.dll
    // 30261102_0 ElemGenerate VA 0x10051EA4 and 0x10051F53); its sub-particles carry the rest.
    let batched = is_batched_sheet(&g.def);

    // The 0x08 relative velocity lives in the generator's local space (the space the 0x02
    // base is scaled into by vel_basis), so its direction comes off the pre-basis offset
    // (research/xim ParticleInitializers.kt RelativeVelocitySetup).
    let mut pos_local = match g.def.position_variance {
        Some(v) if !batched || v.offsets_batched_element => {
            let u = next_unit(&mut g.emit_rng);
            let yaw = (next_unit(&mut g.emit_rng) * 2.0 - 1.0) * std::f32::consts::PI;
            let pitch = (next_unit(&mut g.emit_rng) * 2.0 - 1.0) * std::f32::consts::PI;
            Vec3::from_array(v.offset(u, yaw, pitch))
        }
        _ => Vec3::ZERO,
    };
    // 0x1F SphericalPositionVarianceFull: a spherical spawn spread whose azimuth is a random
    // draw or one of the generator's evenly spaced steps. The step indexes the element counter,
    // which already counts this element (N + 1), as the 0x3B multiplier does
    // (docs/particle-camera-ring-velocity-rotation-billboard-contracts-20261220.md, "Creation
    // 0x1F camera ring"). Added on top of the 0x06/0x07 spread, so the 0x08 relative direction
    // sees the sum.
    if let Some(sp) = g.def.spherical_full {
        let u = next_unit(&mut g.emit_rng);
        let azimuth = if sp.azimuth_steps == 0 {
            (next_unit(&mut g.emit_rng) * 2.0 - 1.0) * std::f32::consts::PI
        } else {
            let counter = g.elements_emitted + 1;
            let step = (counter % sp.azimuth_steps) as f32 / sp.azimuth_steps as f32;
            2.0 * std::f32::consts::PI * (step - 0.5)
        };
        let tilt = sp.tilt + (next_unit(&mut g.emit_rng) * 2.0 - 1.0) * sp.tilt_variance;
        let offset = Vec3::from_array(sp.offset(u, azimuth, tilt));
        pos_local += if sp.camera_oriented {
            dat_frame_rotation(g.frame_rot.inverse(), g.vel_basis)
                * g.actor_rot.inverse()
                * g.cam_view
                * offset
        } else {
            offset
        };
    }
    let point_offset = if batched {
        Vec3::ZERO
    } else {
        point_spawn_offset(g)
    };
    g.elements_emitted += 1;
    let mut pos = (g.setup_position + pos_local) * g.vel_basis;
    // 0x03 VelocityVarianceSetup: a uniform [-v, v] draw per axis on top of the 0x02 base
    // (research/xim ParticleInitializers.kt VelocityVarianceSetup — the shipped blocks all
    // sit after their 0x02, so base-plus-variance is the authored order).
    let mut vel = Vec3::from_array(g.def.init_velocity);
    // sec2 0x46 ParentVelocity replaces the 0x02 velocity with the anchor's velocity slot times the
    // multiplier. In shipped data it follows 0x02 and precedes every 0x03, 0x08, 0x41 and 0x67, so
    // those still add to it. `vel` is in the DAT frame and `vel_basis` is its own inverse.
    if let (Some(a), Some(mult)) = (g.anchor, g.def.parent_velocity) {
        vel = a.vel * mult * g.vel_basis;
    }
    if let Some(var) = g.def.velocity_variance {
        vel += Vec3::new(
            (next_unit(&mut g.emit_rng) * 2.0 - 1.0) * var[0],
            (next_unit(&mut g.emit_rng) * 2.0 - 1.0) * var[1],
            (next_unit(&mut g.emit_rng) * 2.0 - 1.0) * var[2],
        );
    }
    // sec2 0x31 RandomVelocitySetup: one [-v, v) draw written to every axis of the velocity
    // its allocation slot names (FFXiMain.dll reference-november handler 0x100517f4). It
    // replaces that transform's base-plus-variance velocity; the relative-velocity portion
    // is a separate transform and survives.
    let random_velocity = g.def.random_velocity.map(|r| {
        let draw = (next_unit(&mut g.emit_rng) * 2.0 - 1.0) * r.bound;
        (r.target, draw)
    });
    if let Some((TransformSlot::Position, draw)) = random_velocity {
        vel = Vec3::splat(draw);
    }
    // 0x08 RelativeVelocitySetup: the payload speed along the spawn offset's direction; with
    // no offset there is no direction and the block contributes nothing (research/xim
    // ParticleInitializers.kt RelativeVelocitySetup — normalize of the initial position
    // relative to the spawn point).
    let mut rel_vel = Vec3::ZERO;
    if let Some(speed) = g.def.relative_velocity {
        if pos_local.length_squared() > 0.0 {
            let add = pos_local.normalize() * speed;
            vel += add;
            rel_vel += add;
        }
    }
    // 0x41 RelativeVelocityVarianceSetup: a uniform [-v, v] draw along the same spawn offset
    // direction as 0x08, no direction without an offset (research/xim
    // ParticleInitializers.kt RelativeVelocityVarianceSetup — retail's CYyGenerator.cpp
    // CYyGenerator::ElemGenerate case 0x41 scales the normalized offset by frand of the
    // value and adds it to the same allocation vector as 0x08).
    // Contract observed (static): docs/reference-citation-effects-particle-contracts.json.
    if let Some(v) = g.def.relative_velocity_variance {
        if pos_local.length_squared() > 0.0 {
            let add = pos_local.normalize() * ((next_unit(&mut g.emit_rng) * 2.0 - 1.0) * v);
            vel += add;
            rel_vel += add;
        }
    }
    // Ops 0x02 and 0x08 do not move a batched element (FFXiMain.dll 30261102_0 ElemGenerate VA
    // 0x1005159D and 0x100522BB); they drive its sub-particles instead.
    let cloud = if batched {
        vel = Vec3::ZERO;
        rel_vel = Vec3::ZERO;
        sub_particle_cloud(g)
    } else {
        Vec::new()
    };
    // 0x67 ReverseDisplacementSetup: the particle spawns at the trajectory's endpoint and
    // traces the path backward — position'(t) = P0 + v × (maxAge − t)
    // (research/xim ParticleInitializers.kt ReverseDisplacementSetup — position gains the
    // total velocity × maxAge, then the velocity is negated; the payload float is unused).
    if g.def.reverse_displacement.is_some() {
        pos += vel * g.vel_basis * life_frames;
        vel = -vel;
        rel_vel = -rel_vel;
    }
    // 0x0A RotationVarianceInitializer: a uniform [-v, v] draw per axis on top of the 0x09
    // base rotation (research/xim ParticleInitializers.kt RotationVarianceInitializer).
    let mut rotation = Vec3::from_array(g.def.init_rotation);
    if let Some(var) = g.def.rotation_variance {
        rotation += Vec3::new(
            (next_unit(&mut g.emit_rng) * 2.0 - 1.0) * var[0],
            (next_unit(&mut g.emit_rng) * 2.0 - 1.0) * var[1],
            (next_unit(&mut g.emit_rng) * 2.0 - 1.0) * var[2],
        );
    }
    // 0x3B: the counter above already counts this element (N + 1). The shift applies to a zero
    // payload too.
    if let Some(incr) = g.def.incremental_rotation {
        let counter = g.elements_emitted as f32;
        for (axis, increment) in incr.into_iter().enumerate() {
            rotation[axis] = incremental_rotation_angle(rotation[axis], increment, counter);
        }
    }
    // 0x0C VelocityVarianceSetup (rotation): a uniform [-v, v] draw per axis on top of the
    // 0x0B spin rate, per particle (research/xim ParticleInitializers.kt
    // VelocityVarianceSetup — the allocationOffset binds it to the rotation transform; retail
    // adds frand(bounds) to the transform's velocity, static read in
    // docs/reference-citation-effects-particle-contracts.json).
    let spin = match g.def.spin() {
        Some(base) => {
            let mut spin = Vec3::from_array(base);
            if let Some(var) = g.def.rotation_velocity_variance {
                spin += Vec3::new(
                    (next_unit(&mut g.emit_rng) * 2.0 - 1.0) * var[0],
                    (next_unit(&mut g.emit_rng) * 2.0 - 1.0) * var[1],
                    (next_unit(&mut g.emit_rng) * 2.0 - 1.0) * var[2],
                );
            }
            spin
        }
        None => Vec3::ZERO,
    };
    let spin = match random_velocity {
        Some((TransformSlot::Rotation, draw)) if g.def.spin().is_some() => Vec3::splat(draw),
        _ => spin,
    };
    let (scale, scale_z) = initial_scale(g);
    let (scale_vel, scale_z_vel) = initial_scale_velocity(g, random_velocity);
    // 0x17 ColorVarianceSetup (handler 0x10051daf): each rgb byte gains one integer draw in
    // 0..bound-1 (helper 0x1006bf60) with a wrapping byte add (0x1003e630/640/650), on top of
    // the 0x16 base. The shipped alpha byte is always 0; alpha comes from the base or track.
    // The PS2 half-scale doubling happens in the fixed-function stages (ffxi_particle.wesl).
    // A parent colour (sec2 0x48) replaces the base before the draw
    // (docs/hand-off-parent-static-read-implement-2d89-w38-20261228.json, values.colour).
    let mut rgb = match g.anchor {
        Some(a) if g.def.parent_color => a.rgb,
        _ => Vec3::from_slice(&g.def.init_color[..3]),
    };
    if let Some(var) = g.def.color_variance {
        let mut add = |c: f32, v: f32| {
            let bound = (v * 255.0).round().clamp(0.0, 255.0) as u8;
            let draw = brightness_draw(bound, next_unit(&mut g.emit_rng));
            f32::from(((c * 255.0).round().clamp(0.0, 255.0) as u8).wrapping_add(draw)) / 255.0
        };
        rgb = Vec3::new(add(rgb.x, var[0]), add(rgb.y, var[1]), add(rgb.z, var[2]));
    }
    if let Some(bound) = g.def.brightness_variance {
        rgb = brighten_wrapping(rgb, brightness_draw(bound, next_unit(&mut g.emit_rng)));
    }
    if let Some(term) = g.environment_light.filter(|_| g.def.environment_lit) {
        rgb = environment_lit(rgb, term);
    }
    if let Some(term) = g.actor_light.filter(|_| g.def.actor_lit) {
        rgb = environment_lit(rgb, term);
    }
    // sec2 0x19 ColorTransformSetup + 0x1A ColorTransformVariance (handler 0x10051e4f): the
    // per-element transform is the base plus a signed symmetric integer draw in (-|v|, |v|)
    // (helper 0x1006bf40) on the R, G and B words only; the alpha word takes no draw.
    let color_transform = g.def.color_transform.map(|base| {
        let mut words = base;
        if let Some(var) = g.def.color_transform_variance {
            for (word, v) in words.iter_mut().zip(var).take(3) {
                let draw = (next_unit(&mut g.emit_rng) * 2.0 - 1.0) * f32::from(v).abs();
                *word = word.wrapping_add(draw.trunc() as i16);
            }
        }
        ColorTransformState { words, alpha: None }
    });
    // sec2 0x3D..0x40: the oscillation slot. `pos` is the spawn offset in the integration
    // frame; `vel_basis` maps it back to the DAT frame for the heading.
    let osc = g.def.oscillation.then(|| {
        let mut amplitude = [0.0f32; 3];
        for (axis, block) in amplitude.iter_mut().zip([
            g.def.oscillation_accel_x,
            g.def.oscillation_accel_y,
            g.def.oscillation_accel_z,
        ]) {
            if let Some(a) = block {
                *axis = a[0] + a[1] * (next_unit(&mut g.emit_rng) * 2.0 - 1.0);
            }
        }
        Oscillation {
            amplitude,
            heading: oscillation_heading(pos * g.vel_basis),
        }
    });
    let vel_world = vel * g.vel_basis;
    // Every shipped 0x4E / 0x4F record follows the spread, velocity and parent-copy records, so
    // the point moves the element after all of them and steers no velocity.
    pos += point_offset;
    // A 0x45 child with its own frame copy takes the parent element's frame, not its generator's.
    // A 0x9B child keeps the frame of its own attach record.
    let copies_frame = g.def.parent_position_copy && g.own_attach.is_none();
    let birth = match g.anchor.filter(|_| copies_frame) {
        Some(a) if g.def.birth_frame || a.element_frame => Some(a.frame),
        _ => g.def.birth_frame.then(|| BirthFrame::of(g)),
    };
    let id = g.next_particle_id;
    g.next_particle_id += 1;
    // research/xim ParticleInitializers.kt ChildGeneratorSetup — each
    // particle gets its own child generator instance at init; the tick system spawns it.
    let pending_child_factories: Vec<usize> = (0..g.child_factories.len())
        .filter(|i| !g.child_factories[*i].on_expiry)
        .collect();
    let mut particle = Particle {
        birth_order: next_birth_order(),
        pos,
        spawn_pos: pos,
        spawn_origin: g.origin,
        vel: vel_world,
        age_frames: 0.0,
        // A negative life (s16 sign bit) ends the element on its first aging step.
        life_frames: if life_frames < 0.0 {
            life_frames
        } else {
            life_frames.max(1.0)
        },
        ended: false,
        rgb,
        color_transform,
        unlit_rgb: None,
        copied_alpha: None,
        scale,
        rotation_seed: rotation,
        scale_seed: scale,
        scale_vel,
        scale_z,
        scale_z_seed: scale_z,
        scale_z_vel,
        rotation,
        spin,
        rel_vel: rel_vel * g.vel_basis,
        motion: None,
        bank: Default::default(),
        occlusion_alpha: None,
        osc,
        id,
        child_gens: Vec::new(),
        lingering: false,
        pending_child_factories,
        cloud,
        uv: Vec2::ZERO,
        uv_seed: Vec2::ZERO,
        birth,
    };
    if let Some(a) = g.anchor {
        let own = g.own_attach.map(|_| BirthFrame::of(g));
        a.copy_into(&g.def, own.as_ref(), &mut particle);
    }
    if g.def.environment_relit {
        particle.unlit_rgb = Some(particle.rgb);
        relight(&mut particle, g.environment_light);
    }
    g.particles.push(particle);
    ground_snap::settle_newborn(g);
}

// CYyGenerator.cpp CYyGenerator::ElemDie case 5 — a relife generator resets an expiring element's
// life and keeps it (its rotation, position and UV state carry on); any other generator's
// expired particles are swept.
// The caller re-checks the remaining life after the handler (FFXiMain.dll 30261102_0
// 0x10044b45), so a negative total life, which case 5 copies into the remaining life
// (0x1004e799), stays expired and dies on its first update. Pso'Xja b164 brmn is such a
// generator (total life -32268, bound 50) and the reference holds 0 elements
// (docs/effects-particle-retrial-implement-2660-w37-20261219.json).
// A reaped particle hands its child generators to the tick for detaching, so their own
// particles finish their life; sec4 0x01 (research/xim ParticleExpirationHandlers.kt
// EmitChildHandler) queues one burst anchored on the dying element. An op 0x01 bit 29 element
// with child generators lingers instead, and `release_lingering_parents` removes it.
fn reap_expired(g: &mut LiveGenerator) {
    reap_expired_within(g, usize::MAX);
}

fn reap_expired_within(g: &mut LiveGenerator, limit: usize) {
    let expired = |p: &Particle| p.ended || life_ran_out(p, p.age_frames);
    if g.def.relife_on_expiry {
        for p in g.particles.iter_mut().take(limit) {
            if expired(p) && p.life_frames > 0.0 {
                // The handler gives the whole life back, also inside the last frame of it.
                p.age_frames = if p.age_frames < p.life_frames {
                    0.0
                } else {
                    p.age_frames.rem_euclid(p.life_frames)
                };
            }
        }
    }
    let linger = g.def.linger_for_children;
    let held = |p: &Particle| linger && !p.child_gens.is_empty();
    let mut detached_child_gens = Vec::new();
    let mut expiry_spawns = Vec::new();
    let mut expired_elements = Vec::new();
    let replaceable = g.hand_off_address().is_some();
    for p in g.particles.iter().take(limit).filter(|p| expired(p)) {
        if !held(p) {
            detached_child_gens.extend_from_slice(&p.child_gens);
            if replaceable {
                expired_elements.push(AnchorState::handed_off(g, p));
            }
        }
        if p.lingering {
            continue;
        }
        for (factory, f) in g.child_factories.iter().enumerate() {
            if f.on_expiry {
                // Every child generator is world space.
                let anchor = AnchorState::from_particle(g, p, WORLD_PARTICLE_VEL_BASIS);
                expiry_spawns.push(ExpirySpawn { factory, anchor });
            }
        }
    }
    g.detached_child_gens.extend(detached_child_gens);
    g.pending_expiry_spawns.extend(expiry_spawns);
    g.expired_in_update.extend(expired_elements);
    let mut index = 0;
    g.particles.retain_mut(|p| {
        let dead = index < limit && expired(&*p);
        let lingers = dead && held(&*p);
        index += 1;
        p.lingering |= lingers;
        !dead || lingers
    });
}

fn trace_celestial() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_flag(&ON, "FFXI_TRACE_CELESTIAL")
}

/// `FFXI_TRACE_PARTICLE_REBUILDS`: once a second, which generators rebuilt
/// their mesh and how many vertices each pushed — the per-frame `Assets<Mesh>`
/// churn the perf log counts as `mesh+N`.
fn trace_particle_rebuilds() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_flag(&ON, "FFXI_TRACE_PARTICLE_REBUILDS")
}

#[derive(Default)]
pub struct RebuildTrace {
    since_secs: f32,
    per_generator: std::collections::HashMap<String, (u32, usize)>,
    gated: u32,
}

/// Puts each view-space mesh on the camera's transform of this frame.
///
/// [`sync_particle_meshes`] runs in `Update`, where the camera's `GlobalTransform` is still the
/// last frame's, so this runs in `PostUpdate`, before the transforms propagate.
pub fn ride_camera_with_view_space_meshes(
    sim: Res<ParticleSimulator>,
    cam: Query<&Transform, (With<ZoneViewCamera>, Without<Mesh3d>)>,
    mut meshes: Query<&mut Transform, With<Mesh3d>>,
) {
    let Some(camera) = cam.iter().next() else {
        return;
    };
    for g in sim
        .generators
        .iter()
        .filter(|g| g.camera_space && g.haze_offset.is_none())
    {
        if let Ok(mut mesh) = meshes.get_mut(g.entity) {
            mesh.set_if_neq(*camera);
        }
    }
}

/// Per-frame draw gate and mesh writer for the live generators.
///
/// A camera-pinned generator sits at the eye by construction, inside every band, so it
/// skips the cull test. The frustum test keeps the near plane and drops the far plane
/// (reverse-z infinite perspective), matching Bevy's own CPU-culling call shape.
/// `built_key` is left alone while a generator is hidden: it stays the key of what is
/// actually in the mesh asset, so the first drawable frame rebuilds to whatever the sim
/// has reached.
pub fn sync_particle_meshes(
    cam: Query<
        (
            &GlobalTransform,
            Option<&bevy::camera::primitives::Frustum>,
            Option<&Projection>,
        ),
        With<ZoneViewCamera>,
    >,
    q_mesh_xf: Query<&GlobalTransform, With<Mesh3d>>,
    mut q_vis: Query<(&mut Visibility, Option<&HaloSuppressed>), With<Mesh3d>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut sim: ResMut<ParticleSimulator>,
    mut commands: Commands,
    time: Res<Time>,
    (draw, collision): (
        Option<Res<kuluu_render_gfx::dat_mzb::DrawDistance>>,
        Option<Res<kuluu_render_gfx::dat_mzb::MzbCollisionGeometry>>,
    ),
    zone_lighting: Option<Res<kuluu_render_gfx::weather::ZoneDirectionalLighting>>,
    mut rings: Option<ResMut<kuluu_render_gfx::distortion_ring::DistortionRingDraws>>,
    q_owner: Query<&ChildOf, With<Mesh3d>>,
    q_inherited: Query<&InheritedVisibility>,
    mut trace: Local<RebuildTrace>,
) {
    if let Some(rings) = rings.as_mut() {
        rings.clear();
    }
    let has_camera = !cam.is_empty();
    let cam_xf = cam.iter().next().map(|(xf, ..)| *xf).unwrap_or_default();
    let frusta: Vec<&bevy::camera::primitives::Frustum> =
        cam.iter().filter_map(|(_, f, _)| f).collect();
    let scene_cot = cam.iter().find_map(|(_, _, p)| match p {
        Some(Projection::Perspective(p)) => Some(1.0 / (p.fov * 0.5).tan()),
        _ => None,
    });
    let footprint_spread = projected::footprint_spread(cam.iter().find_map(|(_, _, p)| p));
    let (cam_rot, cam_pos) = (cam_xf.rotation(), cam_xf.translation());
    sim.camera_pos = Some(cam_pos);
    sim.camera_rot = Some(cam_rot);
    let zone_draw = zone_draw_distance(draw.as_deref());
    let emit_view = cam
        .iter()
        .next()
        .and_then(|(xf, _, projection)| emit_gate::EmitView::new(xf, projection));
    let mut clock = sim.clock;
    if let Some(zone) = zone_lighting {
        clock.element_light = ElementLight::from_zone(&zone);
        sim.set_environment_light(zone.environment_light.filter(|_| zone.valid));
    }
    let trace_celestial = trace_celestial();
    let trace_rebuilds = trace_particle_rebuilds();

    let parents: std::collections::HashSet<_> = sim.generators.iter().map(|g| g.entity).collect();
    let mut reap = std::collections::BTreeSet::new();
    let mut despawned = Vec::new();
    let mut drawn = Vec::new();
    for (i, g) in sim.generators.iter_mut().enumerate() {
        // The mesh entity despawns with its actor (auto-run generators are
        // children of the actor root) or its zone set; reap the simulator entry when
        // it's gone, and the immediate links it started. Parents precede their links.
        let orphaned = g.immediate_parent.is_some_and(|p| despawned.contains(&p));
        let Some(entity_xf) = q_mesh_xf.get(g.entity).ok().filter(|_| !orphaned) else {
            despawned.push(g.entity);
            reap.insert(i);
            continue;
        };
        // The 0x1F camera-oriented ring resolves against the camera and the actor's world
        // rotation; sync runs after tick, so both reach emit() one frame behind like
        // `emit_culled`. [`advance_simulator`] gives a generator sync has not seen the same
        // camera turn (research/xim ParticleGeneratorParser.kt SphericalPositionVarianceFull).
        // A camera-space generator's frame is already the view, so its ring takes no camera turn.
        g.cam_view = ring_camera_view(g.camera_space, cam_rot);
        g.entity_world = *entity_xf;
        if g.camera_space && g.haze_offset.is_none() {
            // A camera-space mesh element is built in view space, so its entity rides the camera
            // ([`ride_camera_with_view_space_meshes`]).
            g.entity_world = cam_xf;
            g.element_xy_scale = haze::mesh_view_scale(scene_cot);
        }
        projected::set_footprint(g, footprint_spread, collision.as_deref(), &clock);
        // Before every draw gate below: a culled or hidden generator's elements still end.
        if has_camera {
            end_elements_beyond_far(g, cam_pos, &clock);
        }
        g.view_depth_axis = has_camera.then(|| (cam_pos, cam_rot * Vec3::NEG_Z));
        if g.actor_local {
            g.actor_rot = entity_xf.rotation();
        }
        if let Some(culled) = emit_gate::blocked(g, cam_pos, emit_view.as_ref(), zone_draw) {
            g.emit_culled = culled;
            g.awaits_camera_test &= !has_camera;
        }
        // The tracked get_mut marks the mesh Modified and forces a full GPU re-upload, so it
        // only runs when the rebuilt vertex output would differ from the last built mesh
        // (kuluu-b5nt).
        // The celestial billboards are the one particle population with no on-screen
        // debug affordance — they are 900 units away and often below the horizon, so a
        // wrong colour curve or sprite frame is indistinguishable from "not drawing".
        if trace_celestial
            && matches!(
                g.def.attach_type,
                ffxi_dat::particle_gen::AttachType::Sun | ffxi_dat::particle_gen::AttachType::Moon
            )
        {
            let draw = g.particles.first().map(|p| particle_draw(g, p, &clock));
            info!(
                mesh = %String::from_utf8_lossy(&g.def.mesh_id),
                verts = g.template.positions.len(),
                live = g.particles.len(),
                origin = ?g.origin,
                scale = ?draw.as_ref().map(|d| d.scale),
                rgb = ?draw.as_ref().map(|d| d.factor_rgb),
                frame = ?draw.as_ref().map(|d| d.flipbook_frame),
                "{:?} billboard",
                g.def.attach_type,
            );
        }
        // Simulation is deliberately NOT gated: `advance_generator` keeps running for every
        // generator, so a fountain is in the state it would have had when the camera comes back.
        // Only the mesh write and the draw submission are skipped.
        //
        // The bounds drive `Visibility` rather than a published `Aabb` for stock culling, for two
        // reasons an Aabb cannot meet: the mesh is written here in Update while stock
        // check_visibility runs in PostUpdate, so an Aabb-culled generator re-entering the frustum
        // would be drawn one frame with last-visible geometry; and an auto-run generator entity is
        // a child of the actor root, where the client's
        // `snapshot_mob_block_radius` consumes the first descendant Aabb as the mob block radius.
        // No operator camera at all gates nothing: the launcher backdrop camera is marked
        // `BackdropCamera`, so behind the character-select screen `frusta` is empty.
        //
        // A distortion-model element never draws its mesh as a surface. It keeps simulating so
        // its children and timing stay intact. The reference draws its ring and its spell mesh
        // only through a screen-space pass (kuluu_render_gfx::distortion_ring), so their
        // triangles go there.
        let view = element_view(g, cam_rot, cam_pos);
        // The ring pass bypasses Bevy visibility, so a hidden owner hides its ring here. The
        // owner's InheritedVisibility is last frame's; the element's own mesh stays Hidden.
        let owner_shown = q_owner
            .get(g.entity)
            .ok()
            .and_then(|child_of| q_inherited.get(child_of.parent()).ok())
            .is_none_or(|shown| shown.get());
        if let Some(rings) = rings.as_mut().filter(|_| {
            owner_shown
                && g.def.distortion_model
                && g.haze_offset.is_none()
                && draw_filter::filter_draws(g)
        }) {
            if g.def.mesh_kind == ParticleMeshKind::RingMesh {
                ring::collect(g, view, &clock, rings);
            } else if distortion_mesh::draws(g) {
                distortion_mesh::collect(g, view, &clock, rings);
            }
        }
        let drawable = !g.def.distortion_model
            && g.haze_offset.is_none()
            && draw_filter::filter_draws(g)
            && (g.camera_relative
                || g.camera_space
                || frusta.is_empty()
                || generator_bounds(g, &clock).is_some_and(|b| {
                    frusta
                        .iter()
                        .any(|f| f.intersects_obb(&b, &entity_xf.affine(), true, false))
                }));
        if let Ok((mut v, suppressed)) = q_vis.get_mut(g.entity) {
            // Suppressed halos stay hidden even while in frustum; the frame the marker comes off,
            // culling resumes normal per-frame control.
            let visible = drawable && suppressed.is_none();
            v.set_if_neq(if visible {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            });
        }
        if drawable {
            drawn.push(i);
        } else if trace_rebuilds {
            trace.gated += 1;
        }
        let window_over = if let Some(parent) = g.immediate_parent {
            !parents.contains(&parent)
        } else {
            g.stopped || g.age_frames > emit_window_end(g).max(1.0) || actor_auto_run_burnt_out(g)
        };
        let done = window_over && g.particles.is_empty();
        if done {
            reap.insert(i);
        }
    }

    // After the loop above, so the runs and the meshes hold the same elements at the same places.
    let run_view = has_camera.then_some(draw_runs::RunView {
        cam: CameraView {
            rot: cam_rot,
            pos: cam_pos,
        },
        cot_half_fov: scene_cot,
    });
    draw_runs::plan(&mut sim.generators, &drawn, run_view, &clock);
    for i in drawn {
        let g = &mut sim.generators[i];
        let view = element_view(g, cam_rot, cam_pos);
        let key = mesh_key(g, view, &clock);
        if !needs_rebuild(&g.built_key, &key) && !g.element_draws.needs_split() {
            continue;
        }
        mesh_parts::allocate(g, &mut meshes);
        let mut part_meshes = None;
        let mut element_meshes = Vec::new();
        if let Some(mut mesh) = meshes.get_mut(&g.mesh) {
            rebuild_mesh(g, view, &clock, &mut mesh);
            element_draws::order_parts(g, view, &clock, &mut mesh);
            part_meshes = mesh_parts::split(&mut mesh, &g.template.parts);
            element_meshes = element_draws::split(g, view, &clock, &mut mesh);
            g.built_key = key;
            if trace_rebuilds {
                let row = trace
                    .per_generator
                    .entry(String::from_utf8_lossy(&g.def.mesh_id).into_owned())
                    .or_default();
                row.0 += 1;
                row.1 = g.particles.len() * g.template.positions.len();
            }
        }
        if let Some(split) = part_meshes {
            mesh_parts::store(g, split, &mut meshes);
        }
        element_draws::store(g, element_meshes, &mut meshes);
    }

    remove_dead_generators(&mut sim, &mut commands, reap);

    if trace_rebuilds && time.elapsed_secs() - trace.since_secs >= 1.0 {
        let mut rows: Vec<(String, (u32, usize))> = trace.per_generator.drain().collect();
        rows.sort_by_key(|(_, (rebuilds, _))| std::cmp::Reverse(*rebuilds));
        let summary: Vec<String> = rows
            .iter()
            .map(|(name, (rebuilds, verts))| format!("{name}x{rebuilds}({verts}v)"))
            .collect();
        info!(
            target: "perf",
            generators = sim.generators.len(),
            gated = trace.gated,
            "particle mesh rebuilds/s: {}",
            summary.join(" ")
        );
        trace.gated = 0;
        trace.since_secs = time.elapsed_secs();
    }
}

// Where a time-of-day track is sampled: `repeats` passes over the Vana'diel day, or one when 0
// (`ffxi_dat::particle_gen::tod_repeat_count`).
fn tod_progress(day_fraction: f32, repeats: u16) -> f32 {
    if repeats == 0 {
        day_fraction
    } else {
        (day_fraction * f32::from(repeats)).rem_euclid(1.0)
    }
}

// The per-particle half of a draw. The other half is the template's per-vertex colour, folded
// in by `vertex_color` once per vertex.
struct ParticleDraw {
    flipbook_frame: usize,
    scale: Vec2,
    // The particle's z-axis scale (init z-scale plus the variance draws and the 0x12 rate).
    scale_z: f32,
    // The armed time-of-day z-scale track's value. It replaces the particle's z-scale wherever
    // the mesh keeps its depth axis (see `depth_scale`).
    tod_scale_z: Option<f32>,
    // The sec3 0x5A z-scale, which replaces every other z-scale source.
    order_scale_z: Option<f32>,
    // The life-progress z-scale track's value, seeded from the particle's spawn-time z-scale.
    track_scale_z: Option<f32>,
    // Stage 1's F argument (TEXTUREFACTOR): the generator colour after the time-of-day,
    // day-of-week and moon-phase modulations, in raw byte/255 space.
    factor_rgb: Vec3,
    // The stored element alpha, without the time-of-day sample or the weather weight.
    factor_alpha: f32,
    // The time-of-day alpha sample times the weather weight. See `drawn_alpha`.
    fade: f32,
    // What the hidden share of the element leaves of its alpha.
    unhidden: f32,
    world: Vec3,
    // The actor fit of the particle's attach frame, which multiplies the drawn mesh.
    model_fit: Vec3,
}

fn particle_progress(p: &Particle) -> f32 {
    (p.age_frames / p.life_frames).clamp(0.0, 1.0)
}

// Where rebuild_mesh draws the particle, in Bevy world space: child generators and expiry
// bursts anchor here so they sit on the drawn parent, whatever frame the parent integrates in.
fn particle_world(g: &LiveGenerator, p: &Particle) -> Vec3 {
    g.entity_world
        .transform_point(track_position(g, p, particle_progress(p)))
}

// How far in front of the camera the element sits, along the view axis. Zero before the first
// sync, which keeps the ordering key at the sort offset.
fn element_view_depth(g: &LiveGenerator, p: &Particle) -> f32 {
    g.view_depth_axis.map_or(0.0, |(eye, forward)| {
        (particle_world(g, p) - eye).dot(forward)
    })
}

/// The element colour and alpha that the life-progress tracks leave, before the time-of-day,
/// day-of-week and moon-phase steps. A child with sec2 0x48 copies them.
fn life_colour(g: &LiveGenerator, p: &Particle, progress: f32) -> (Vec3, f32) {
    // research/XIClient CMoElem.cpp VirtOt1: the element's draw colour is field_F8 (the 0x16
    // ColorSetup RGBA, CYyGenerator.cpp ElemGenerate) with alpha scaled by field_138 * field_134.
    // field_138 is set to 1.0 in ElemIdle and field_134 starts at 1.0 (CMoElem ctor). A show/hide
    // switch writes field_134, but age does not, so retail applies no life-based fade
    // (docs/particle-camera-ring-velocity-rotation-billboard-contracts-20261220.md): the authored
    // alpha holds for the
    // whole element life; fades come from explicit keyframe tracks, sampled below.
    // Alpha is a raw D3DCOLOR byte/255: the 0x16 base and the alpha track's points share that
    // space (the seed must stay in it for the opening-segment override), and the PS2 half-scale
    // doubling happens in the fixed-function stages, not here.
    let base_alpha = p
        .color_transform
        .and_then(|ct| ct.alpha)
        .or(p.copied_alpha)
        .unwrap_or(g.def.init_color[3]);
    let alpha = g
        .tracks
        .alpha
        .as_ref()
        .map(|t| t.sample_from(progress, Some(base_alpha)))
        .unwrap_or(base_alpha);
    // The life-progress colour tracks share the byte/255 space of the 0x16 base, which seeds
    // their opening segment as it does for alpha. Retail stores a non-positive sample as 0
    // (unverified).
    let mut rgb = p.rgb;
    let seed_rgb = p.unlit_rgb.unwrap_or(p.rgb);
    for (channel, track) in g.tracks.color.iter().enumerate() {
        if let Some(track) = track {
            rgb[channel] = track
                .sample_from(progress, Some(seed_rgb[channel]))
                .max(0.0);
        }
    }
    (rgb, alpha)
}

/// The element scale on x and y that the life-progress tracks leave, before the time-of-day and
/// ordering-key steps, and the sample of the z track. A child with sec2 0x49 or 0x7A copies them.
fn life_scale(g: &LiveGenerator, p: &Particle, progress: f32) -> (Vec2, Option<f32>) {
    let sample = |track: &Option<KeyFrameTrack>, seed: f32| {
        track.as_ref().map(|t| t.sample_from(progress, Some(seed)))
    };
    let scale = Vec2::new(
        sample(&g.tracks.scale_x, p.scale_seed.x).unwrap_or(p.scale.x),
        sample(&g.tracks.scale_y, p.scale_seed.y).unwrap_or(p.scale.y),
    );
    (scale, sample(&g.tracks.scale_z, p.scale_z_seed))
}

fn particle_draw(g: &LiveGenerator, p: &Particle, clock: &CelestialClock) -> ParticleDraw {
    let progress = particle_progress(p);
    // A SpriteSheet particle flipbooks its frames over life (research/xim
    // ParticleUpdaters.kt SpriteSheetFrameUpdater), except under MoonPhaseSpriteSheetUpdater
    // (ParticleUpdaters.kt MoonPhaseSpriteSheetUpdater, opcode 0x45 at ParticleGeneratorParser.kt sec3Handler), which pins
    // the frame to the moon phase; a StaticMesh particle keeps its single template.
    let flipbook_frame = if g.def.moon_phase_sprite {
        clock
            .moon_phase
            .min(g.sprite_frames.len().saturating_sub(1))
    } else {
        flipbook_index(g, progress)
    };
    let (Vec2 { x: sx, y: sy }, track_scale_z) = life_scale(g, p, progress);
    // sec2 0x64..0x66 time-of-day scale tracks, armed by sec3 0x40..0x42: the track sampled
    // at the day fraction replaces the axis outright, after the life-progress tracks above.
    let tod_scale: [Option<f32>; ffxi_dat::particle_gen::TOD_SCALE_AXES] =
        std::array::from_fn(|axis| {
            let progress = tod_progress(clock.day_fraction, g.def.tod_scale_track_repeats[axis]);
            g.tracks.tod_scale[axis]
                .as_ref()
                .map(|t| t.sample(progress))
        });
    let sx = tod_scale[0].unwrap_or(sx);
    let sy = tod_scale[1].unwrap_or(sy);
    // sec3 0x5A replaces all three axes from the element's ordering key, after the tracks.
    let order_scale = g
        .def
        .order_key_scale
        .map(|k| k.scale(g.def.order_key(element_view_depth(g, p))));
    let (sx, sy) = order_scale.map_or((sx, sy), |[x, y, _]| (x, y));
    let (mut rgb, alpha) = life_colour(g, p, progress);
    // research/xim ParticleGeneratorParser.kt sec3Handler ClockValueUpdater — 0x3C/0x3D/0x3E
    // assign the particle's colour channel from a time-of-day curve, 0x3F multiplies alpha.
    // This is the sun's authored dawn/noon/dusk ramp: the disc is not tinted by a formula.
    let mut tod_alpha = 1.0;
    for (channel, track) in g.tracks.tod_color.iter().enumerate() {
        let Some(track) = track.as_ref().filter(|_| g.def.tod_color_driven[channel]) else {
            continue;
        };
        let v = track.sample(tod_progress(
            clock.day_fraction,
            g.def.tod_color_track_repeats[channel],
        ));
        match channel {
            TOD_ALPHA_CHANNEL => tod_alpha *= v,
            _ => rgb[channel] = v,
        }
    }
    let mut alpha = alpha;
    // research/xim Particle.kt getColor() — the day-of-week tint is applied first,
    // then the moon-phase tint, each as a 2x modulate (out = min(1, out * 2 * c)). Both use
    // Color.modulateInPlace (Color.kt), which scales alpha too, and NOT the rgb-only
    // Color.modulateRgbInPlace (Color.kt) sitting next to it: the tables' alpha lane is
    // what gates the lunar halo off outside the full-moon phases.
    for table in [
        g.def
            .day_of_week_color
            .map(|t| t[clock.day_of_week % ffxi_dat::particle_gen::DAYS_OF_WEEK]),
        g.def
            .moon_phase_color
            .map(|t| t[clock.moon_phase % ffxi_dat::particle_gen::MOON_PHASES]),
    ]
    .into_iter()
    .flatten()
    {
        rgb = (rgb * Vec3::from_slice(&table[..3]) * CELESTIAL_MODULATE).min(Vec3::ONE);
        alpha = (alpha * table[TOD_ALPHA_CHANNEL] * CELESTIAL_MODULATE).min(1.0);
    }

    // Enhanced build only: lift every particle's final alpha by 20% (clamped) — a deliberate
    // non-retail brightness tuning for the hit flashes retail authors at ~50%.
    #[cfg(feature = "enhanced-particle-alpha-20")]
    let alpha = (alpha * ENHANCED_ALPHA_GAIN).min(1.0);

    // sec3 0x0F..0x11 ProgressValueUpdater (research/xim ParticleUpdaters.kt — p.position.x = v):
    // a bound track replaces the channel each frame; key 0 is seeded from the particle's
    // spawn-time value, so the curve starts where the element was emitted. Keys are authored in
    // the DAT frame, so the track runs on the DAT-frame seed and its value goes back through
    // vel_basis like every other position source.
    let world = track_position(g, p, progress);

    let alpha_lift = if is_lamp_halo_def(&g.def) {
        clock.lamp_halos_lift
    } else if is_wall_wash_def(&g.def) {
        clock.wash_alpha_lift
    } else {
        1.0
    };
    let factor_alpha = tfactor_alpha(&g.def, g.draw_path, alpha) * alpha_lift;

    ParticleDraw {
        model_fit: particle_frame(g, p).model_fit,
        flipbook_frame,
        scale: Vec2::new(sx, sy),
        scale_z: p.scale_z,
        tod_scale_z: tod_scale[2],
        order_scale_z: order_scale.map(|[_, _, z]| z),
        track_scale_z,
        factor_rgb: rgb,
        factor_alpha,
        fade: tod_alpha * g.alpha_scale,
        unhidden: p.occlusion_alpha.unwrap_or(1.0),
        world,
    }
}

// The alpha an element draws with. The reference caps the product of the time-of-day sample,
// the weather weight and the distance fade at 1, on alpha only
// (docs/celestial-modulate-observations-implement-084c-w30-20261224.json,
// rule_1_drawn_alpha). `tint_from_tracks` caps the star sheets the same way.
fn drawn_alpha(draw: &ParticleDraw, distance_alpha: f32) -> f32 {
    draw.factor_alpha * (draw.fade * distance_alpha).min(1.0)
}

// The depth-axis scale rebuild_mesh applies. A flat sprite quad has z = 0, so its depth scale
// has no effect. A 3-D particle mesh keeps its DAT depth axis: a fixed-orientation one, a
// screen (Xyz) billboard, a velocity-oriented (Movement) solid such as the wasp nest's shards,
// or an axial camera billboard, which stays a world-oriented solid. Its scale is the armed
// time-of-day z track when present, else the life-progress z track, else the particle's own
// z-scale. Growth in x does not carry into z: the Eschan Confluence's `sen0` grows its x scale
// 390 times over its life while its z scale stays 1.
// FFXiMain.dll (reference-november) writes the sampled z track into the element's scale z each
// frame, as it does for x and y. The cast-finish column `ge30` grows its height from that
// track.
fn depth_scale(g: &LiveGenerator, axial: bool, draw: &ParticleDraw) -> f32 {
    if axial
        || g.orientation.is_some()
        || matches!(
            g.def.billboard,
            ParticleBillboard::Xz
                | ParticleBillboard::Xyz
                | ParticleBillboard::Movement
                | ParticleBillboard::MovementHorizontal
        )
        || g.def.mesh_kind == ParticleMeshKind::WeightedMesh
    {
        draw.order_scale_z
            .or(draw.tod_scale_z)
            .or(draw.track_scale_z)
            .unwrap_or(draw.scale_z)
    } else {
        1.0
    }
}

#[cfg(feature = "enhanced-particle-alpha-20")]
const ENHANCED_ALPHA_GAIN: f32 = 1.2;

// Retail pins assert the raw authored alpha; under the enhancement the same build lifts it,
// so tests compare against whichever value this feature set produces.
#[cfg(test)]
fn expected_factor_alpha(raw: f32) -> f32 {
    #[cfg(feature = "enhanced-particle-alpha-20")]
    {
        (raw * ENHANCED_ALPHA_GAIN).min(1.0)
    }
    #[cfg(not(feature = "enhanced-particle-alpha-20"))]
    {
        raw
    }
}

fn track_position(g: &LiveGenerator, p: &Particle, progress: f32) -> Vec3 {
    let frame = particle_frame(g, p);
    particle_origin(g, p) + frame.rotation * (track_local(g, p, progress) * frame.position_fit)
}

/// The particle's position in its generator frame, before the attach frame places it.
fn track_local(g: &LiveGenerator, p: &Particle, progress: f32) -> Vec3 {
    let mut local = p.pos;
    if let Some((path, track)) = &g.tracks.point_path {
        let t = if g.def.point_list_updater {
            track
                .as_ref()
                .map_or(progress, |curve| curve.sample(progress))
        } else {
            0.0
        };
        local += Vec3::from_array(path.sample(t)) * g.vel_basis;
    }
    for (axis, track) in [
        &g.tracks.position_x,
        &g.tracks.position_y,
        &g.tracks.position_z,
    ]
    .into_iter()
    .enumerate()
    {
        if let Some(t) = track {
            let curve = g.def.position_track_curves[axis];
            let at = if g.def.position_track_day[axis] {
                g.day_fraction
            } else {
                progress
            };
            let offset = t.sample_curve(curve, at, Some(0.0));
            local[axis] = p.spawn_pos[axis] + g.vel_basis[axis] * offset;
        }
    }
    local
}

// A Bevy-space rotation re-expressed in the DAT frame a `vel_basis` sign flip maps from.
fn dat_frame_rotation(rotation: Quat, vel_basis: Vec3) -> Quat {
    let flip = Mat3::from_diagonal(vel_basis);
    Quat::from_mat3(&(flip * Mat3::from_quat(rotation) * flip))
}

impl BirthFrame {
    fn of(g: &LiveGenerator) -> Self {
        BirthFrame {
            origin: g.origin,
            rotation: g.frame_rot,
            position_fit: g.position_fit,
            model_fit: g.model_fit,
        }
    }
}

// The frame that places a particle: its captured birth frame, else the generator's live one,
// which a 0x53 or 0x6A child draws one reference tick late.
fn particle_frame(g: &LiveGenerator, p: &Particle) -> BirthFrame {
    p.birth
        .or_else(|| g.frame_trail.delayed())
        .unwrap_or_else(|| BirthFrame::of(g))
}

// A Sun- or Moon-attached element keeps its birth rotation but sits at the live celestial origin.
// Reference drawlog, Attohwa Chasm fine `sun1` (birth-frame flag set): about 0.8 Vana hours
// after emission the glow is 1000.0 units from the camera along the current sun direction,
// while its mesh axis stays within about 2 degrees of the anti-sun direction at emission.
fn particle_origin(g: &LiveGenerator, p: &Particle) -> Vec3 {
    use ffxi_dat::particle_gen::AttachType;
    if matches!(g.def.attach_type, AttachType::Sun | AttachType::Moon) {
        g.origin
    } else if let Some(birth) = &p.birth {
        birth.origin
    } else if g.def.camera_attached_base {
        p.spawn_origin
    } else {
        particle_frame(g, p).origin
    }
}

// One step is invisible on screen: 1/1024 world unit is sub-pixel at any playable camera
// distance, and the same step on a quat component (~0.11 deg) or a UV offset (sub-texel on
// retail sprite sheets) moves a vertex/texel by less than that.
const MESH_KEY_SPATIAL_QUANTUM: f32 = 1.0 / 1024.0;
// One 8-bit render-target step; a smaller colour delta cannot change the drawn pixel.
const MESH_KEY_COLOR_QUANTUM: f32 = 1.0 / 256.0;

// Quantized snapshot of every dynamic input rebuild_mesh consumes (via particle_draw, plus the
// billboard rotation and UV scroll it reads directly). Zero live particles rebuild to the same
// hidden primitive whatever those inputs are, hence the input-free Empty variant.
#[derive(Clone, PartialEq, Eq, Debug)]
enum MeshKey {
    Empty,
    Live {
        rot: [i32; 4],
        // Only an axial camera billboard reorients per particle from the eye position, so only
        // it puts the camera translation in the key; every other generator would rebuild on
        // every step the camera takes.
        cam_pos: Option<[i32; 3]>,
        // A separable mesh drawn in one run keeps its elements in depth order along the camera's
        // forward axis, so a camera turn rebuilds it even when its own orientation is fixed.
        order_view: Option<[i32; 3]>,
        // Only a lit element's colours move with the area light.
        light: Option<[i32; 15]>,
        particles: Vec<ParticleKey>,
    },
}

// The camera terms rebuild_mesh orients against: the screen-billboard rotation (already folded
// into the generator's local frame by the caller) and the eye position an axial camera billboard
// aims at.
#[derive(Clone, Copy)]
struct CameraView {
    rot: Quat,
    pos: Vec3,
}

#[derive(Clone, PartialEq, Eq, Debug)]
struct ParticleKey {
    world: [i32; 3],
    flipbook_frame: usize,
    scale: [i32; 2],
    scale_z: Option<i32>,
    // The per-particle colour inputs rather than the drawn colour: the template's per-vertex
    // half is fixed once `flipbook_frame` is, so these are the only terms that can move it.
    factor_rgb: [i32; 3],
    factor_alpha: i32,
    rotation: [i32; 3],
    // The turn of the frame that places the element: it moves an element at the frame's centre
    // that `world` does not.
    frame: [i32; 4],
    // A movement billboard's direction: an element that stops turns without moving.
    heading: Option<[i32; 3]>,
    // A batched element's age: its sub-particles move with it while the element stays put.
    cloud_age: Option<i32>,
    // The element's own UV-translate: it scrolls per element, so it keys per element.
    uv: [i32; 2],
    weights: Option<[i32; ffxi_dat::particle_gen::WEIGHTED_MESH_WEIGHTS]>,
    // The highlight angles and colour that a life track gives the element.
    specular: Option<([i32; 3], [u8; 4])>,
    // The lights an attach frame turned: they move with the camera and with that frame.
    attach_light: Option<[i32; 15]>,
}

fn quantized(v: f32, quantum: f32) -> i32 {
    (v / quantum).round() as i32
}

// sec3 0x2E DrawDistanceUpdater's per-frame alpha multiplier from camera-to-particle distance;
// 1.0 for a generator that carries no updater (research/xim ParticleUpdaters.kt
// DrawDistanceUpdater — the multiplier lands on the element's colour alpha).
/// The sec3 0x2E and 0x48 fades of one element at `world_pos`, times its sec3 0x53 factor. The
/// reference distance is the
/// camera distance plus the linked resource's bounding radius after the element's drawn scale
/// (docs/port-water-draw-observations-20261129.json, observations.distance_fade;
/// docs/actor-prop-lantern-paired-observations-implement-1462-w27-20261222.json).
fn draw_distance_alpha(
    g: &LiveGenerator,
    draw: &ParticleDraw,
    world_pos: Vec3,
    cam_pos: Vec3,
) -> f32 {
    let distance = draw_distance(g, draw, world_pos, cam_pos);
    let fade = match (g.def.draw_distance_near, g.def.draw_distance_far) {
        (Some(near), Some(far)) => {
            crate::particle_sim::rumble_source::distance_falloff(distance, near, far)
        }
        _ => 1.0,
    };
    draw.unhidden
        * fade
        * g.def
            .draw_distance_band
            .map_or(1.0, |band| band.alpha(distance))
}

/// The sec3 0x2E kill flag: each element beyond `far` has its life run out, so the next update
/// expires it through the ordinary reap, sec4 included. A singleton does not age, so the flag
/// has no effect on it (docs/distance-fade-kill-flag-static-research-20261203.md, finding 3).
/// The reference applies this after the element's aging step, and it has no effect on emission.
fn end_elements_beyond_far(g: &mut LiveGenerator, cam_pos: Vec3, clock: &CelestialClock) {
    if !g.def.draw_distance_kill || g.def.is_singleton() {
        return;
    }
    let Some(far) = g.def.draw_distance_far else {
        return;
    };
    for index in 0..g.particles.len() {
        let draw = particle_draw(g, &g.particles[index], clock);
        let world = g.entity_world.transform_point(draw.world);
        if draw_distance(g, &draw, world, cam_pos) > far {
            let p = &mut g.particles[index];
            p.age_frames = p.age_frames.max(p.life_frames);
        }
    }
}

/// The distance that the sec3 0x2E, 0x48 and 0x6E updaters read.
fn draw_distance(g: &LiveGenerator, draw: &ParticleDraw, world_pos: Vec3, cam_pos: Vec3) -> f32 {
    cam_pos.distance(world_pos) + draw_distance_radius(g, draw)
}

/// The bounding-radius term `draw_distance` adds to the camera distance.
fn draw_distance_radius(g: &LiveGenerator, draw: &ParticleDraw) -> f32 {
    let axial = is_axial_camera_billboard(g);
    let scale = draw.scale.extend(depth_scale(g, axial, draw));
    (g.bounds_half_extent * scale * draw.model_fit).length()
}

fn mesh_key(g: &LiveGenerator, cam: CameraView, clock: &CelestialClock) -> MeshKey {
    if g.particles.is_empty() {
        return MeshKey::Empty;
    }
    let spatial = |v: f32| quantized(v, MESH_KEY_SPATIAL_QUANTUM);
    let color = |v: f32| quantized(v, MESH_KEY_COLOR_QUANTUM);
    let axial = is_axial_camera_billboard(g);
    MeshKey::Live {
        rot: cam.rot.to_array().map(spatial),
        cam_pos: axial.then(|| cam.pos.to_array().map(spatial)),
        order_view: (draw_runs::orders_elements(g) && !draw_runs::only_adds(&g.def))
            .then_some(g.view_depth_axis)
            .flatten()
            .map(|(_, forward)| forward.to_array().map(spatial)),
        light: g.def.lit.then(|| clock.element_light.key()),
        particles: g
            .drawn_elements()
            .iter()
            .map(|p| {
                let draw = particle_draw(g, p, clock);
                // sec3 0x2E: the key quantizes the same falloff-multiplied alphas rebuild_mesh
                // draws, so a camera move that fades an element by one colour step rebuilds.
                let world = g.entity_world.transform_point(draw.world);
                let m = draw_distance_alpha(g, &draw, world, cam.pos);
                ParticleKey {
                    world: draw.world.to_array().map(spatial),
                    weights: weighted::weights(
                        g,
                        particle_progress(p),
                        clock.day_fraction,
                        draw_distance(g, &draw, world, cam.pos),
                    )
                    .map(|values| values.map(spatial)),
                    flipbook_frame: draw.flipbook_frame,
                    scale: [spatial(draw.scale.x), spatial(draw.scale.y)],
                    scale_z: Some(spatial(depth_scale(g, axial, &draw))),
                    factor_rgb: draw.factor_rgb.to_array().map(color),
                    factor_alpha: color(drawn_alpha(&draw, m)),
                    rotation: p.rotation.to_array().map(spatial),
                    frame: particle_frame(g, p).rotation.to_array().map(spatial),
                    heading: p
                        .motion
                        .map(|m| m.normalize_or_zero().to_array().map(spatial)),
                    cloud_age: (!p.cloud.is_empty()).then(|| spatial(p.age_frames)),
                    uv: p.uv.to_array().map(spatial),
                    specular: specular::key(g, p),
                    attach_light: attach_light::turned(g, p, &clock.element_light)
                        .map(|light| light.key()),
                }
            })
            .collect(),
    }
}

fn needs_rebuild(built: &MeshKey, next: &MeshKey) -> bool {
    built != next
}

// research/xim Particle.kt computeParticleSpaceOrientationTransform + GLDrawer.kt drawXimParticle — BillBoardType::Camera is not a screen
// billboard: retail leaves the modelview alone and gives the particle a world orientation that
// aims its mesh-local +X at the eye, so the mesh stays a solid with all three axes scaled. Only
// BillBoardType::XYZ replaces the modelview basis with the view basis.
//
// FFXiMain.dll 30261102_0 VA 0x100457A0 applies that aim after the element's own scale and
// rotation, for every Camera element whatever its mesh. A flat XY quad therefore faces the eye
// only when its authored rotation turns its normal onto local X. The model 2825 death flare
// (`fs02`, `fs01`, `ppp1`) and the file 230 sheet `bun4` are XY quads turned -pi/2 about y;
// the Enigmatic Footprints `kr_a` is a YZ quad with no rotation. The quads of a batched sheet aim
// with their element (static read:
// docs/particle-camera-ring-velocity-rotation-billboard-contracts-20261220.md, "Orientation by
// setup word"). Their offsets do not (`sub_particle_centres`).
fn is_axial_camera_billboard(g: &LiveGenerator) -> bool {
    g.def.billboard == ParticleBillboard::Camera && g.orientation.is_none()
}

// The distance from the particle centre to the farthest vertex any frame of this generator can
// place there, before per-particle scale. Taken as a norm rather than per-axis extents so it is
// rotation-invariant: the screen billboard, `particle_rotation` spin, `axial_camera_rotation` and
// the `vel_basis` sign flips all preserve it, and none of them can push a vertex outside it.
fn template_bound_radius(template: &SpriteTemplate, sprite_frames: &[SpriteTemplate]) -> f32 {
    std::iter::once(template)
        .chain(sprite_frames)
        .flat_map(|t| t.positions.iter())
        .fold(0.0f32, |acc, p| acc.max(p.length()))
}

/// The distance from an element's centre to its farthest vertex, before the actor fit.
fn element_reach(g: &LiveGenerator, axial: bool, draw: &ParticleDraw) -> f32 {
    let depth = depth_scale(g, axial, draw).abs();
    g.bound_radius * draw.scale.abs().max_element().max(depth)
}

/// The live particle set's bounds in the frame `rebuild_mesh` writes positions in
/// (entity-local for an actor-local generator, Bevy world space otherwise), so the caller
/// supplies the entity transform. `None` when nothing is alive to draw.
///
/// This over-approximates on purpose: a partially visible generator has to stay in, and the
/// per-particle radius folds in a scale the individual vertex may not use. The z-scale
/// follows `rebuild_mesh` through `depth_scale`.
fn generator_bounds(
    g: &LiveGenerator,
    clock: &CelestialClock,
) -> Option<bevy::camera::primitives::Aabb> {
    if g.particles.is_empty() {
        return None;
    }
    let axial = is_axial_camera_billboard(g);
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    let model_fit =
        g.model_fit.abs().max_element() * g.footprint.as_ref().map_or(1.0, |f| f.reach());
    for p in &g.particles {
        let draw = particle_draw(g, p, clock);
        let accel = g.def.accel.map_or(Vec3::ZERO, Vec3::from_array);
        let cloud_reach = p
            .cloud
            .iter()
            .fold(0.0f32, |acc, s| acc.max(s.at(p.age_frames, accel).length()));
        let r = element_reach(g, axial, &draw) * model_fit + cloud_reach;
        let drops = g
            .footprint
            .as_ref()
            .map_or([Vec3::ZERO; 2], |f| f.drops(&g.entity_world, draw.world));
        for centre in [draw.world, draw.world + drops[0], draw.world + drops[1]] {
            lo = lo.min(centre - r);
            hi = hi.max(centre + r);
        }
    }
    Some(bevy::camera::primitives::Aabb::from_min_max(lo, hi))
}

// research/xim Particle.kt `applyMovementOrientation`, with the direction supplied by
// Particle.kt computeParticleSpaceOrientationTransform (`camera position - particle position`). `vel_basis` is an involution, so the
// same fold carries the Bevy-space direction into the DAT frame the template lives in.
/// The linear map from a DAT-frame element vector (after its own scale and rotation) to the
/// mesh frame for `BillBoardType` Xz (billboard flag 0x4000).
///
/// The pinned reference draws such an element with the view rotation whose world-X row is
/// replaced by the view X axis and whose world-Z row by the view Z axis, keeping only the view
/// image of world Y. That view looks along its own negative Z, so in world terms local X spans
/// camera right, local Y stays the world DAT Y axis (down), and local Z points back at the viewer
/// (docs/particle-camera-ring-velocity-rotation-billboard-contracts-20261220.md, "Orientation by
/// setup word"). The basis mirrors the element, and is sheared while the camera is pitched. The
/// weapon-skill ready streaks (`ge10`, sheet `eis1`, turned -pi/2 about z) stand upright through
/// this and keep their width facing the screen.
///
/// `cam_rot` is the camera rotation in the generator's frame, which already cancels an
/// actor-local parent's rotation. `vel_basis` maps the DAT Y axis into that frame.
fn xz_billboard_basis(cam_rot: Quat, vel_basis: Vec3) -> Mat3 {
    Mat3::from_cols(cam_rot * Vec3::X, Vec3::Y * vel_basis, cam_rot * Vec3::Z)
}

fn axial_camera_rotation(particle_world: Vec3, cam_pos: Vec3, vel_basis: Vec3) -> Quat {
    const AXIS_ALIGNED_Y: f32 = 0.999;
    let m = (cam_pos - particle_world) * vel_basis;
    let Some(m) = m.try_normalize() else {
        return Quat::IDENTITY;
    };
    if m.y.abs() >= AXIS_ALIGNED_Y {
        return Quat::from_rotation_z(m.y.signum() * std::f32::consts::FRAC_PI_2);
    }
    let left = Vec3::Y.cross(m).normalize();
    let up = m.cross(left).normalize();
    let angle = -up.dot(Vec3::Y).clamp(-1.0, 1.0).acos() * m.y.signum();
    Quat::from_axis_angle(left, angle) * Quat::from_rotation_y(-m.z.atan2(m.x))
}

// The movement billboard's basis in the DAT frame. An element that has had no update yet has no
// displacement, and takes its velocity. `vel_basis` is an involution, so it folds a mesh-frame
// vector back into the DAT frame the template lives in.
fn movement_basis(g: &LiveGenerator, p: &Particle, cam: CameraView) -> Mat3 {
    let frame = particle_frame(g, p).rotation;
    let unframe = if g.def.draw_basis.skips_frame() {
        frame.inverse()
    } else {
        Quat::IDENTITY
    };
    let motion = unframe * p.motion.unwrap_or_else(|| frame * p.vel) * g.vel_basis;
    if g.def.movement_streak {
        return streak_basis(motion, unframe * (cam.rot * Vec3::Z) * g.vel_basis);
    }
    let horizontal = g.def.billboard == ParticleBillboard::MovementHorizontal;
    Mat3::from_quat(movement_orientation(motion, horizontal))
}

// A world DAT axis in the frame the mesh is built in. An actor-local mesh sits under the actor
// root's turn, which a basis that skips the frame must undo.
fn world_dat_axis(g: &LiveGenerator, axis: Vec3) -> Vec3 {
    if g.actor_local {
        g.entity_world.rotation().inverse() * (axis * WORLD_PARTICLE_VEL_BASIS)
    } else {
        axis * g.vel_basis
    }
}

/// The linear map from a DAT-frame element vector to the mesh frame for a [`DrawBasis`] other than
/// the world-fixed one, which needs none here
/// (docs/particle-camera-ring-velocity-rotation-billboard-contracts-20261220.md, "Element
/// matrices per update"). `cam_rot` is the camera rotation in the generator's frame.
fn draw_basis_matrix(g: &LiveGenerator, cam_rot: Quat) -> Option<Mat3> {
    // Element X or Z as the camera heading sees it: the world axis with its screen-vertical part
    // removed.
    let heading = |axis: Vec3| {
        let mut seen = cam_rot.inverse() * world_dat_axis(g, axis);
        seen.y = 0.0;
        cam_rot * seen
    };
    Some(match g.def.draw_basis {
        DrawBasis::World => return None,
        DrawBasis::Identity | DrawBasis::Unframed => {
            Mat3::from_cols(cam_rot * Vec3::X, cam_rot * Vec3::Y, cam_rot * Vec3::Z)
        }
        DrawBasis::Vertical => xz_billboard_basis(cam_rot, g.vel_basis),
        DrawBasis::Heading => {
            Mat3::from_cols(heading(Vec3::X), cam_rot * Vec3::Y, heading(Vec3::Z))
        }
        DrawBasis::HeadingVertical => {
            Mat3::from_cols(heading(Vec3::X), Vec3::Y * g.vel_basis, heading(Vec3::Z))
        }
    })
}

// Maps local +X onto `movement`, pitch first and then yaw; type 2 (`horizontal`) has no pitch
// (docs/particle-camera-ring-velocity-rotation-billboard-contracts-20261220.md, "Element matrices
// per update"). No movement gives the identity.
fn movement_orientation(movement: Vec3, horizontal: bool) -> Quat {
    if movement.length_squared() == 0.0 {
        return Quat::IDENTITY;
    }
    let flat = movement.x.hypot(movement.z);
    let yaw = if flat == 0.0 {
        0.0
    } else {
        movement.z.atan2(movement.x)
    };
    let pitch = if horizontal {
        0.0
    } else {
        movement.y.atan2(flat)
    };
    Quat::from_rotation_y(-yaw) * Quat::from_rotation_z(pitch)
}

// Billboard word bit 0x01 with a movement type: x runs along the motion and y is square to the
// motion and to the axis toward the camera, so a flat quad turns its face to the viewer (same
// source). No movement gives the identity.
fn streak_basis(movement: Vec3, toward_camera: Vec3) -> Mat3 {
    let Some(x) = movement.try_normalize() else {
        return Mat3::IDENTITY;
    };
    let y = movement.cross(toward_camera).normalize_or_zero();
    Mat3::from_cols(x, y, Vec3::Z.cross(x))
}

/// The camera as the element math of `g` sees it, in the frame its mesh is built in.
fn element_view(g: &LiveGenerator, cam_rot: Quat, cam_pos: Vec3) -> CameraView {
    // A camera-space mesh is built in view space: the camera turn and position drop out.
    if g.camera_space {
        return CameraView {
            rot: Quat::IDENTITY,
            pos: Vec3::ZERO,
        };
    }
    // In the actor-local frame a billboard must cancel the parent's FFXI->Bevy basis:
    // parent_rot * rot == cam_rot. Fixed-orientation meshes use their DAT rotation directly in
    // the local frame.
    // A fixed-orientation mesh with a view basis still follows the camera, and so do the
    // sub-particle offsets of a batched sheet (`view_turned_offset`).
    let fixed = g
        .orientation
        .filter(|_| g.def.draw_basis == DrawBasis::World && !is_batched_sheet(&g.def));
    let rot = match (fixed, g.actor_local) {
        (Some(q), _) => q,
        (None, true) => g.entity_world.rotation().inverse() * cam_rot,
        (None, false) => cam_rot,
    };
    CameraView { rot, pos: cam_pos }
}

// How one element turns a mesh-local vector into its generator's frame: the orientation chain
// `rebuild_mesh` applies to every template vertex. The census applies it to the unit axes.
//
// The order is that of
// docs/particle-camera-ring-velocity-rotation-billboard-contracts-20261220.md, "Element matrices
// per update", in column terms, first applied first:
// 1. the element scale and Euler rotation: scale then rotation, or with word bit 0x02 rotation
//    then scale. Word bit 0x200 picks the Euler order. The 0x3B half-turn shift is already in the
//    stored angles.
// 2. the BillBoardType builder basis (movement or aim), in the element's frame.
// 3. the draw basis (`DrawBasis`): a screen or camera-space element draws in view space; a view
//    basis replaces the generator frame, except `Identity`, which keeps it; otherwise the frame
//    turns the element and it stays world-fixed.
// 4. the view.
struct ElementOrient {
    /// The [`DrawBasis`] map, with the generator frame folded in where it applies.
    draw_basis: Option<Mat3>,
    /// The element's own Euler rotation.
    spin: Quat,
    /// The billboard basis that applies after the element's own scale and rotation.
    basis: Mat3,
    /// A screen billboard's camera rotation, and the DAT-to-view flip it applies after `spin`.
    screen: Option<(Quat, Vec3)>,
    world_basis: bool,
    vel_basis: Vec3,
    frame_rot: Option<Quat>,
    scale_after_rotation: bool,
}

impl ElementOrient {
    /// A mesh-local vector with the element's scale, oriented. Billboard word bit 0x02 scales
    /// after the element's own rotation instead of before it
    /// (docs/particle-camera-ring-velocity-rotation-billboard-contracts-20261220.md, "Element
    /// matrices per update").
    fn element(&self, v: Vec3, scale: Vec3) -> Vec3 {
        self.place(if self.scale_after_rotation {
            (self.spin * v) * scale
        } else {
            self.spin * (v * scale)
        })
    }

    /// A direction, such as a vertex normal: rotation only.
    fn apply(&self, v: Vec3) -> Vec3 {
        self.place(self.spin * v)
    }

    /// The mesh normal the lights read: the inverse transpose of the element matrix.
    fn lit_normal(&self, normal: Vec3, scale: Vec3) -> Vec3 {
        self.place(if self.scale_after_rotation {
            lit_element_normal(self.spin * normal, scale)
        } else {
            self.spin * lit_element_normal(normal, scale)
        })
    }

    /// Carries an element-space vector through the billboard basis into the generator's frame.
    fn place(&self, v: Vec3) -> Vec3 {
        let v = self.basis * v;
        if let Some(m) = self.draw_basis {
            return m * v;
        }
        if let Some((view, flip)) = self.screen {
            return view * (v * flip);
        }
        let v = if self.world_basis {
            v * self.vel_basis
        } else {
            v
        };
        match self.frame_rot {
            Some(frame) => frame * v,
            None => v,
        }
    }
}

fn element_orient(
    g: &LiveGenerator,
    p: &Particle,
    draw: &ParticleDraw,
    cam: CameraView,
    eye: Vec3,
    draw_basis: Option<Mat3>,
    axial: bool,
) -> ElementOrient {
    // research/xim Particle.kt applyMovementOrientation — a Movement billboard keeps its world
    // orientation (identity while the element stands still) and carries the full per-particle
    // Euler; hi14's g140 authors a ±π x-variance, so its burst fans out into the crit flash
    // (likeness to retail unverified).
    let movement_bb = matches!(
        g.def.billboard,
        ParticleBillboard::Movement | ParticleBillboard::MovementHorizontal
    );
    let frame = particle_frame(g, p).rotation;
    let basis = if axial {
        if g.def.draw_basis.skips_frame() {
            let to_eye = frame.inverse() * (eye - draw.world);
            Mat3::from_quat(axial_camera_rotation(Vec3::ZERO, to_eye, g.vel_basis))
        } else {
            Mat3::from_quat(axial_camera_rotation(draw.world, eye, g.vel_basis))
        }
    } else if g.orientation.is_some() {
        Mat3::IDENTITY
    } else if movement_bb {
        movement_basis(g, p, cam)
    } else {
        // A screen billboard keeps the element's full Euler: hit1's g010 authors a ±π
        // z-variance, so its burst fans out into a starburst.
        Mat3::IDENTITY
    };
    // Fixed-orientation zone sheets carry raw FFXI-frame geometry; apply the
    // generator's FFXI->Bevy basis (the same flip on origin/velocity, matching
    // dat_mzb.rs to_bevy) so a falling water sheet hangs down into the basin
    // instead of standing up above the emitter. Actor-local generators integrate in the
    // actor frame, whose parent transform already carries the dat_mzb.rs to_bevy basis.
    let world_basis = (g.orientation.is_some() || axial || movement_bb) && !g.actor_local;
    // Unverified (read the reference's element matrix for both billboard kinds): only a non-billboard element takes the frame's
    // rotation; a screen billboard reads the frame through its world point alone.
    // An actor-local generator's frame rotation is identity unless `place_actor_auto_run`
    // set it in the root's frame, so it applies on both paths.
    let turned_by_frame = g.orientation.is_some();
    let draw_basis = draw_basis.map(|m| match g.def.draw_basis {
        DrawBasis::Identity => m * Mat3::from_quat(dat_frame_rotation(frame, g.vel_basis)),
        _ => m,
    });
    // The reference turns a screen billboard by its Euler rotation, then half a turn about the
    // view X axis, then by the inverse view, so a positive DAT roll is clockwise on screen
    // (docs/point-list-spawn-observations-20261222.json). `cam.rot` already cancels an actor root's own basis, so an actor-local element
    // needs the same flip.
    let screen = (g.orientation.is_none() && !axial && !movement_bb).then(|| {
        let flip = if g.actor_local {
            WORLD_PARTICLE_VEL_BASIS
        } else {
            g.vel_basis
        };
        (cam.rot, flip)
    });
    ElementOrient {
        draw_basis,
        spin: particle_rotation(p, &g.def),
        basis,
        screen,
        world_basis,
        vel_basis: g.vel_basis,
        frame_rot: turned_by_frame.then_some(frame),
        scale_after_rotation: g.def.scale_after_rotation,
    }
}

fn rebuild_mesh(g: &LiveGenerator, cam: CameraView, clock: &CelestialClock, mesh: &mut Mesh) {
    rebuild_mesh_shifted(g, cam, clock, |_| Vec2::ZERO, mesh);
}

/// [`rebuild_mesh`] with the template vertices of each element moved by its `shift` in its local x
/// and y, before its scale and orientation. Only the distortion-model mesh shifts its mesh.
fn rebuild_mesh_shifted(
    g: &LiveGenerator,
    cam: CameraView,
    clock: &CelestialClock,
    shift: impl Fn(&Particle) -> Vec2,
    mesh: &mut Mesh,
) {
    let verts_per = g.template.positions.len();
    let n = g.particles.len();
    let mut positions = Vec::with_capacity(n * verts_per);
    let mut uvs = Vec::with_capacity(n * verts_per);
    let mut colors = Vec::with_capacity(n * verts_per);
    let mut factors = Vec::with_capacity(n * verts_per);
    let mut indices = Vec::with_capacity(n * g.template.indices.len());
    // Each vertex's place in its element's ground square.
    let mut squares = g
        .footprint
        .as_ref()
        .map(|_| Vec::with_capacity(n * verts_per));
    // The specular layer reads the vertex normal in the element's mesh frame.
    let mut normals = is_specular_element(&g.def).then(|| Vec::with_capacity(n * verts_per));
    let mut highlights = specular::TrackedVertices::default();
    let axial = is_axial_camera_billboard(g);
    // A local-frame generator aims at the eye seen from that frame.
    let eye = if g.actor_local {
        g.entity_world.affine().inverse().transform_point3(cam.pos)
    } else {
        cam.pos
    };
    let draw_basis = draw_basis_matrix(g, cam.rot);

    // The reference draws a pinned generator's newest element first, so the older ones blend
    // over it (docs/particle-equal-key-draw-order-static-read-implement-d433-w171-20261226.json).
    let drawn = g.drawn_elements();
    let newest_first = g.def.draw_priority == DrawPriority::Pinned;
    for index in 0..drawn.len() {
        let p = &drawn[if newest_first {
            drawn.len() - 1 - index
        } else {
            index
        }];
        let draw = particle_draw(g, p, clock);
        // sec3 0x2E DrawDistanceUpdater: fade the element's alpha by camera distance and cull
        // it at zero (research/XIClient/src/XIClient/source/World/Generator/CYyGenerator.cpp
        // CYyGenerator::ElemIdle case 0x2E; research/xim ParticleUpdaters.kt
        // DrawDistanceUpdater — drawDistanceCulled skips the element in the draw list).
        let world = g.entity_world.transform_point(draw.world);
        let m = draw_distance_alpha(g, &draw, world, cam.pos);
        if m == 0.0 {
            continue;
        }
        let alpha = projected::element_alpha(&g.def, drawn_alpha(&draw, m));
        let weights = weighted::weights(
            g,
            particle_progress(p),
            clock.day_fraction,
            draw_distance(g, &draw, world, cam.pos),
        );
        let tpl = flipbook_template(g, draw.flipbook_frame);

        let sz = depth_scale(g, axial, &draw);
        let orient_map = element_orient(g, p, &draw, cam, eye, draw_basis, axial);
        let orient = |v: Vec3| orient_map.apply(v);
        let element_scale = draw.scale.extend(sz) * particle_frame(g, p).model_fit;
        let element_light =
            attach_light::turned(g, p, &clock.element_light).unwrap_or(clock.element_light);
        // A batched element draws one quad per sub-particle, all sharing its frame and colour.
        let cloud_centres;
        let centres: &[Vec3] = if p.cloud.is_empty() {
            std::slice::from_ref(&draw.world)
        } else {
            cloud_centres = sub_particle_centres(g, p, cam.rot, draw.world);
            &cloud_centres
        };
        for &centre in centres {
            let base = positions.len() as u32;
            for (i, ((tp, uv), vertex)) in tpl
                .positions
                .iter()
                .zip(&tpl.uvs)
                .zip(&tpl.colors)
                .enumerate()
            {
                let (tp, normal) = match weights.as_ref() {
                    Some(weights) => {
                        let (pos, normal) = weighted::vertex(&g.sprite_frames, weights, i);
                        (pos, Some(normal))
                    }
                    None => (*tp, tpl.normals.get(i).copied()),
                };
                let mut oriented = orient_map.element(tp + shift(p).extend(0.0), element_scale);
                if let Some(footprint) = &g.footprint {
                    if let Some(squares) = squares.as_mut() {
                        squares.push(footprint.square(&g.entity_world, oriented).to_array());
                    }
                    oriented = footprint.offset(&g.entity_world, oriented);
                }
                let point = if g.camera_space {
                    haze::mesh_view_point(centre.z, centre + oriented, g.element_xy_scale)
                } else {
                    centre + oriented
                };
                positions.push(point.to_array());
                uvs.push([uv[0] + p.uv.x, uv[1] + p.uv.y]);
                if let Some(normals) = normals.as_mut() {
                    normals.push(normal.map_or(Vec3::ZERO, &orient).to_array());
                }
                let color = match normal.filter(|_| g.def.lit) {
                    Some(n) => {
                        let mesh_n = orient_map.lit_normal(n, element_scale);
                        let world_n = g.entity_world.affine().transform_vector3(mesh_n);
                        element_light.shade(*vertex, world_n)
                    }
                    None => *vertex,
                };
                colors.push(color.to_array());
                factors.push(draw.factor_rgb.extend(alpha).to_array());
            }
            indices.extend(tpl.indices.iter().map(|&idx| base + idx));
            if let Some(footprint) = &g.footprint {
                let first = indices.len() - tpl.indices.len();
                if let Some((vertices, draped)) =
                    footprint.drape(&g.entity_world, centre, &positions, &indices[first..])
                {
                    indices.truncate(first);
                    redraw(base, &vertices, &mut uvs);
                    redraw(base, &vertices, &mut colors);
                    redraw(base, &vertices, &mut factors);
                    if let Some(squares) = squares.as_mut() {
                        redraw(base, &vertices, squares);
                    }
                    if let Some(normals) = normals.as_mut() {
                        redraw(base, &vertices, normals);
                    }
                    positions.truncate(base as usize);
                    positions.extend(vertices.iter().map(|v| v.point.to_array()));
                    indices.extend(draped.iter().map(|&i| base + i));
                }
            }
        }
        highlights.fill(g, p, positions.len());
    }

    if positions.is_empty() {
        push_hidden_primitive(
            &mut positions,
            &mut uvs,
            &mut colors,
            &mut factors,
            &mut indices,
        );
    }
    if let Some(mut normals) = normals {
        normals.resize(positions.len(), [0.0; 3]);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    }
    if let Some(mut squares) = squares {
        squares.resize(positions.len(), [0.0; 2]);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, squares);
    }
    highlights.insert(mesh, positions.len());

    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh.insert_attribute(Mesh::ATTRIBUTE_TANGENT, factors);
    mesh.insert_indices(Indices::U32(indices));
}

/// Replaces one attribute of the flat element at `base` with its values on the draped vertices.
fn redraw<const N: usize>(base: u32, vertices: &[projected::Draped], values: &mut Vec<[f32; N]>) {
    let mut out = Vec::with_capacity(vertices.len());
    projected::blend(vertices, values, &mut out);
    values.truncate(base as usize);
    values.extend(out);
}

/// The mesh normal a lit element hands to the lights. The reference transforms it by the
/// world-view inverse transpose and sets NORMALIZENORMALS only for the specular class
/// (docs/particle-weighted-mesh-colour-gain-observations-20261219.json). The element scale
/// therefore divides the normal per axis: a small scale lengthens it, and N.L saturates.
/// A zero scale axis contributes nothing, so a flat element never yields a NaN normal.
fn lit_element_normal(normal: Vec3, scale: Vec3) -> Vec3 {
    let axis = |n: f32, s: f32| {
        if s.abs() > f32::EPSILON {
            n / s
        } else {
            0.0
        }
    };
    Vec3::new(
        axis(normal.x, scale.x),
        axis(normal.y, scale.y),
        axis(normal.z, scale.z),
    )
}

const HIDDEN_PRIMITIVE_VERTS: usize = 3;

// A generator with zero live particles (on spawn, and in the gaps between emit
// windows) would otherwise rebuild an empty mesh. Bevy's MeshAllocator skips the
// slab allocation for a zero-length vertex buffer but still runs the upload copy,
// logging "Use-after-free: attempted to copy element data for an unallocated key"
// (bevy_render slab_allocator.rs) every such frame. Keep the buffer non-empty with
// one zero-area, fully-transparent triangle so it uploads cleanly and draws nothing.
fn push_hidden_primitive(
    positions: &mut Vec<[f32; 3]>,
    uvs: &mut Vec<[f32; 2]>,
    colors: &mut Vec<[f32; 4]>,
    factors: &mut Vec<[f32; 4]>,
    indices: &mut Vec<u32>,
) {
    let base = positions.len() as u32;
    for _ in 0..HIDDEN_PRIMITIVE_VERTS {
        positions.push([0.0, 0.0, 0.0]);
        uvs.push([0.0, 0.0]);
        colors.push([0.0, 0.0, 0.0, 0.0]);
        factors.push([0.0, 0.0, 0.0, 0.0]);
    }
    indices.extend([base, base + 1, base + 2]);
}

// The D3m vertex buffer (FVF 0x152) holds a normal per vertex, so an element whose render
// state enables lighting shades it like an MMB
// (docs/particle-mesh-stage-tables-observations-20261129.json, d3m_path vertex_diffuse).
fn sprite_template(d3m: &ffxi_dat::d3m::D3m) -> Option<SpriteTemplate> {
    if d3m.vertices.is_empty() {
        return None;
    }
    let positions = d3m
        .vertices
        .iter()
        .map(|v| Vec3::from_array(v.pos))
        .collect();
    let uvs = d3m.vertices.iter().map(|v| v.uv).collect();
    let indices = (0..d3m.vertices.len() as u32).collect();
    let colors = d3m
        .vertices
        .iter()
        .map(|v| Vec4::from_array(v.color))
        .collect();
    Some(SpriteTemplate {
        positions,
        uvs,
        indices,
        colors,
        normals: d3m
            .vertices
            .iter()
            .map(|v| Vec3::from_array(v.normal))
            .collect(),
        parts: Vec::new(),
    })
}

// None when the referenced mesh isn't present, which leaves zone callers to fall back to an
// MMB mesh.
// Zone sprays link a D3M billboard, an MMB mesh, or a SpriteSheet by DatId (e.g. Bastok "abuk",
// Port Windurst "rivsea"); the MMB/SpriteSheet texture resolves by internal name.
fn resolve_zone_mesh(
    assets: &ActionAssets,
    directory: [u8; 4],
    def: &ParticleGeneratorDef,
    images: &mut Assets<Image>,
    undither: bool,
) -> Option<(
    SpriteTemplate,
    Vec<SpriteTemplate>,
    Option<Handle<Image>>,
    D3mDrawPath,
)> {
    // The name-keyed lookup: there is no directory scope, so the lookup falls through to the
    // flat tier. Zone and weather generators reach it only for the link kinds that
    // `kuluu_render_gfx::mesh_link` does not cover; celestial generators always use it.
    // The caller retries against the global tier itself.
    if let Some(mesh) = resolve_mesh(assets, None, directory, def, images, undither) {
        return Some(mesh);
    }
    let (template, tex, path) = mmb_mesh(assets, def, images, undither)?;
    Some((template, Vec::new(), tex, path))
}

/// The MMB named by `def.mesh_id` in `assets`, with the texture of the same tier that the
/// MMB names, drawn through the MMB stage tables.
fn mmb_mesh(
    assets: &ActionAssets,
    def: &ParticleGeneratorDef,
    images: &mut Assets<Image>,
    undither: bool,
) -> Option<(SpriteTemplate, Option<Handle<Image>>, D3mDrawPath)> {
    let mmb = assets.mmbs.get(&def.mesh_id)?;
    let mut template = mmb_sprite_template(mmb)?;
    let mut bind = |name: &str| {
        assets
            .images_by_name
            .get(name)
            .map(|t| images.add(to_image(t, undither)))
    };
    let tex = if mmb.parts.len() > 1 {
        template.parts = mmb
            .parts
            .iter()
            .map(|part| mesh_parts::TemplatePart::of_mmb(part, bind(&part.texture_name)))
            .collect();
        template.parts[0].texture.clone()
    } else {
        bind(&mmb.texture_name)
    };
    let path = if tex.is_some() {
        D3mDrawPath::Mmb
    } else {
        D3mDrawPath::MmbUntextured
    };
    Some((template, tex, path))
}

/// The drawable mesh of a generator that a routine stage starts, or of its child or linked
/// generator, and the stage table it draws with. A D3m or sprite sheet resolves first, through [`resolve_mesh`]. A static-mesh link
/// that names no D3m then falls back to an MMB of the same name, the routine tier before the
/// global one. A street lamp's glass glow `RR09` links the MMB `rnp2` this way
/// (docs/door-type-lamp-light-routines-static-research-20261205.md, zone DAT layout). The
/// Strange Apparatus monitor links its child generators to MMBs this way
/// (docs/indoor-sky-and-glyphs-paired-survey-1bba-w10-20261228.json).
type RoutineMesh = (
    SpriteTemplate,
    Vec<SpriteTemplate>,
    Option<Handle<Image>>,
    D3mDrawPath,
);

fn resolve_routine_mesh(
    assets: &ActionAssets,
    global: Option<&ActionAssets>,
    local_dir: [u8; 4],
    def: &ParticleGeneratorDef,
    images: &mut Assets<Image>,
) -> Option<(
    SpriteTemplate,
    Vec<SpriteTemplate>,
    Option<Handle<Image>>,
    D3mDrawPath,
)> {
    if let Some(mesh) = resolve_mesh(assets, global, local_dir, def, images, false) {
        return Some(mesh);
    }
    if def.mesh_kind != ParticleMeshKind::StaticMesh {
        return None;
    }
    let (template, tex, path) = [Some(assets), global]
        .into_iter()
        .flatten()
        .find_map(|tier| mmb_mesh(tier, def, images, false))?;
    Some((template, Vec::new(), tex, path))
}

/// What [`resolve_routine_mesh`] gives a routine generator, for tests outside this module:
/// the draw path, whether a texture was bound, and the template's vertex count.
#[cfg(any(test, feature = "test-support"))]
pub fn routine_mesh_summary(
    assets: &ActionAssets,
    local_dir: [u8; 4],
    def: &ParticleGeneratorDef,
) -> Option<(D3mDrawPath, bool, usize)> {
    let mut images = Assets::<Image>::default();
    let (template, _, tex, path) = resolve_routine_mesh(assets, None, local_dir, def, &mut images)?;
    Some((path, tex.is_some(), template.positions.len()))
}

// The drawable form of a mesh the DAT-tree lookup bound. A D3m and a sprite sheet take the D3m
// tables; an MMB, which only the step 5 fallback binds, takes the MMB tables.
fn linked_zone_mesh(
    link: &ZoneMeshLink,
    images: &mut Assets<Image>,
    undither: bool,
) -> Option<(
    SpriteTemplate,
    Vec<SpriteTemplate>,
    Option<Handle<Image>>,
    D3mDrawPath,
)> {
    let (mut template, frames) = match &link.mesh {
        LinkedMesh::D3m(d3m) => (sprite_template(d3m)?, Vec::new()),
        LinkedMesh::SpriteSheet(sheet) => {
            let frames = sprite_sheet_templates(sheet);
            (frames.first().cloned()?, frames)
        }
        LinkedMesh::WeightedMesh(mesh) => {
            let frames = weighted::templates(mesh);
            (frames.first().cloned()?, frames)
        }
        LinkedMesh::Mmb(mmb) => (mmb_sprite_template(mmb)?, Vec::new()),
    };
    let mut bind = |t: &ffxi_dat::texture::DecodedTexture| images.add(to_image(t, undither));
    let tex = match &link.mesh {
        LinkedMesh::Mmb(mmb) if !link.part_textures.is_empty() => {
            template.parts = mmb
                .parts
                .iter()
                .zip(&link.part_textures)
                .map(|(part, texture)| {
                    mesh_parts::TemplatePart::of_mmb(part, texture.as_ref().map(&mut bind))
                })
                .collect();
            template.parts.first().and_then(|part| part.texture.clone())
        }
        LinkedMesh::D3m(d3m) if !link.part_textures.is_empty() => {
            template.parts = mesh_parts::of_d3m(d3m, |entry| {
                link.part_textures.get(entry)?.as_ref().map(&mut bind)
            });
            template.parts.first().and_then(|part| part.texture.clone())
        }
        _ => link.texture.as_ref().map(&mut bind),
    };
    let path = match (&link.mesh, tex.is_some()) {
        (LinkedMesh::Mmb(_), true) => D3mDrawPath::Mmb,
        (LinkedMesh::Mmb(_), false) => D3mDrawPath::MmbUntextured,
        (LinkedMesh::D3m(d3m), _) => d3m_draw_path(d3m),
        (LinkedMesh::SpriteSheet(_) | LinkedMesh::WeightedMesh(_), _) => SHEET_DRAW_PATH,
    };
    Some((template, frames, tex, path))
}

struct UnresolvedTrack;

// The named track as authored. The sec3 0x5F element samples it raw.
fn authored_track(
    assets: &ActionAssets,
    global: Option<&ActionAssets>,
    track: Option<[u8; 4]>,
    generator: [u8; 4],
    dir: [u8; 4],
) -> Result<Option<KeyFrameTrack>, UnresolvedTrack> {
    let Some(id) = track else {
        return Ok(None);
    };
    match keyframe(assets, global, dir, Some(id)) {
        Some(t) => Ok(Some(t)),
        None => {
            error!(
                "generator '{}' [{}] names envelope track '{}' but no tier holds it — effect dropped",
                String::from_utf8_lossy(&generator),
                String::from_utf8_lossy(&dir),
                String::from_utf8_lossy(&id),
            );
            Err(UnresolvedTrack)
        }
    }
}

fn keyframe(
    assets: &ActionAssets,
    global: Option<&ActionAssets>,
    def_dir: [u8; 4],
    id: Option<[u8; 4]>,
) -> Option<KeyFrameTrack> {
    let id = id?;
    assets
        .keyframe(def_dir, &id)
        .or_else(|| global.and_then(|g| g.keyframe(def_dir, &id)))
        .cloned()
}

fn to_image(t: &ffxi_dat::texture::DecodedTexture, undither: bool) -> Image {
    if undither {
        decoded_sky_texture_to_image(t)
    } else {
        decoded_texture_to_image(t)
    }
}

// `local_dir` is the directory the generator DEF was authored in (research/xim
// ParticleInitializers.kt apply `particle.creator.localDir`), not the routine's: mesh ids repeat
// across effect directories, so the flat maps alone bind whichever copy the walk saw last.
fn resolve_mesh(
    assets: &ActionAssets,
    global: Option<&ActionAssets>,
    local_dir: [u8; 4],
    def: &ParticleGeneratorDef,
    images: &mut Assets<Image>,
    undither: bool,
) -> Option<RoutineMesh> {
    // research/xim ParticleLinkedDataProviders.kt resolveStaticMeshLink — the effect directory
    // first, wider scopes after. Retail's tree is one merged virtual filesystem, so a mesh or
    // texture absent from this tier resolves against the global effect dir: i900 in 120.DAT
    // binds asi1, which exists only under syst/effe of 0.DAT.
    // Contract observed: docs/particle-mesh-lookup-order-observations-20261129.json.
    let tiers = [Some(assets), global];
    if def.mesh_kind == ParticleMeshKind::WeightedMesh {
        if let Some((owner, mesh)) = tiers.into_iter().flatten().find_map(|a| {
            a.weighted_mesh(local_dir, &def.mesh_id)
                .map(|mesh| (a, mesh))
        }) {
            let frames = weighted::templates(mesh);
            let texture =
                owner.mesh_texture(global, ChunkKind::WeightedMesh, local_dir, def.mesh_id);
            return Some((
                frames.first()?.clone(),
                frames,
                texture.map(|tex| images.add(to_image(tex, undither))),
                SHEET_DRAW_PATH,
            ));
        }
    }
    match def.mesh_kind {
        // A ring element carries its ring geometry. A distortion-model ring sends it to the
        // screen-space ring pass; any other ring draws it as an untextured surface.
        ParticleMeshKind::RingMesh if def.ring.is_some() => Some((
            ring::ring_template(def.ring.as_ref().expect("guarded above")),
            Vec::new(),
            None,
            D3mDrawPath::D3mUntextured,
        )),
        // A ring without a setup and a null element draw no mesh. They start, emit on their own
        // clock and expire like any generator, so they carry an empty template.
        ParticleMeshKind::RingMesh | ParticleMeshKind::Null => Some((
            SpriteTemplate {
                positions: Vec::new(),
                uvs: Vec::new(),
                indices: Vec::new(),
                colors: Vec::new(),
                normals: Vec::new(),
                parts: Vec::new(),
            },
            Vec::new(),
            None,
            D3mDrawPath::D3mUntextured,
        )),
        ParticleMeshKind::StaticMesh | ParticleMeshKind::WeightedMesh => {
            let (owner, d3m) = tiers
                .into_iter()
                .flatten()
                .find_map(|a| a.d3m(local_dir, &def.mesh_id).map(|d3m| (a, d3m)))?;
            let mut template = sprite_template(d3m)?;
            // The owner's own texture links, by the reference name resolver, never another
            // tier's same-named Img (docs/particle-texture-link-name-resolution-20261220.md).
            let mut bind = |entry: usize| {
                owner
                    .mesh_entry_texture(global, ChunkKind::D3m, local_dir, def.mesh_id, entry)
                    .map(|t| images.add(to_image(t, undither)))
            };
            template.parts = mesh_parts::of_d3m(d3m, &mut bind);
            let tex = match template.parts.first() {
                Some(part) => part.texture.clone(),
                None => bind(0),
            };
            Some((template, Vec::new(), tex, d3m_draw_path(d3m)))
        }
        ParticleMeshKind::SpriteSheet => {
            let (owner, ss) = tiers
                .into_iter()
                .flatten()
                .find_map(|a| a.sprite_sheet(local_dir, &def.mesh_id).map(|ss| (a, ss)))?;
            let frames = sprite_sheet_templates(ss);
            let first = frames.first().cloned()?;
            let tex = owner
                .mesh_texture(global, ChunkKind::SpriteSheet, local_dir, def.mesh_id)
                .map(|t| images.add(to_image(t, undither)));
            Some((first, frames, tex, SHEET_DRAW_PATH))
        }
    }
}

fn sprite_sheet_templates(ss: &ParticleSpriteSheet) -> Vec<SpriteTemplate> {
    ss.frames
        .iter()
        .filter_map(|f| {
            if f.positions.is_empty() {
                return None;
            }
            Some(SpriteTemplate {
                positions: f.positions.iter().map(|p| Vec3::from_array(*p)).collect(),
                uvs: f.uvs.clone(),
                indices: (0..f.positions.len() as u32).collect(),
                colors: f
                    .colors
                    .iter()
                    .map(|c| {
                        Vec4::new(c[0] as f32, c[1] as f32, c[2] as f32, c[3] as f32)
                            / f32::from(u8::MAX)
                    })
                    .collect(),
                normals: Vec::new(),
                parts: Vec::new(),
            })
        })
        .collect()
}

// research/xim ParticleUpdaters.kt SpriteSheetFrameUpdater — the spriteSheetIndex advances the flipbook across
// the particle's lifetime. StaticMesh particles carry no frames and use the single template.
fn flipbook_index(g: &LiveGenerator, progress: f32) -> usize {
    let n = g.sprite_frames.len();
    if n == 0 {
        return 0;
    }
    ((progress * n as f32) as usize).min(n - 1)
}

fn flipbook_template(g: &LiveGenerator, idx: usize) -> &SpriteTemplate {
    g.sprite_frames.get(idx).unwrap_or(&g.template)
}

fn mmb_sprite_template(mmb: &MmbSpriteMesh) -> Option<SpriteTemplate> {
    if mmb.positions.is_empty() || mmb.indices.is_empty() {
        return None;
    }
    Some(SpriteTemplate {
        positions: mmb.positions.iter().map(|p| Vec3::from_array(*p)).collect(),
        uvs: mmb.uvs.clone(),
        indices: mmb.indices.clone(),
        colors: mmb.colors.iter().map(|c| Vec4::from_array(*c)).collect(),
        normals: mmb.normals.iter().map(|n| Vec3::from_array(*n)).collect(),
        parts: Vec::new(),
    })
}

fn empty_mesh() -> Mesh {
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    let (mut positions, mut uvs, mut colors, mut factors, mut indices) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    push_hidden_primitive(
        &mut positions,
        &mut uvs,
        &mut colors,
        &mut factors,
        &mut indices,
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh.insert_attribute(Mesh::ATTRIBUTE_TANGENT, factors);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;
    // Tests use Duration directly; non-test code does not import it at the file root.
    use std::time::Duration;

    mod actor_light;
    #[cfg(not(target_arch = "wasm32"))]
    mod attach_frames;
    mod attach_light;
    mod batched_orientation;
    mod birth_frame;
    mod camera_space_mesh;
    mod census;
    mod child_frame;
    #[cfg(not(target_arch = "wasm32"))]
    mod child_links;
    mod cleanup_capture;
    mod clock_emission_rate;
    mod day_turn;
    #[cfg(not(target_arch = "wasm32"))]
    mod distortion_ring;
    mod distortion_strength;
    mod element_draw_order;
    #[cfg(not(target_arch = "wasm32"))]
    mod expiry_cleanup;
    mod generator_hand_off;
    mod generator_tracks;
    #[cfg(not(target_arch = "wasm32"))]
    mod ground_snap;
    #[cfg(not(target_arch = "wasm32"))]
    mod immediate_bindings;
    #[cfg(not(target_arch = "wasm32"))]
    mod keyframe_scope;
    mod mesh_entries;
    mod occlusion;
    #[cfg(not(target_arch = "wasm32"))]
    mod order_scale;
    #[cfg(not(target_arch = "wasm32"))]
    mod ordinary_emission;
    #[cfg(not(target_arch = "wasm32"))]
    mod point_spawn;
    #[cfg(not(target_arch = "wasm32"))]
    mod poseless_owner;
    #[cfg(not(target_arch = "wasm32"))]
    mod position_proxy;
    #[cfg(not(target_arch = "wasm32"))]
    mod position_track;
    #[cfg(not(target_arch = "wasm32"))]
    mod projected_ground;
    mod rate_tracks;
    mod relit_colour;
    #[cfg(not(target_arch = "wasm32"))]
    mod routine_auto_run;
    #[cfg(not(target_arch = "wasm32"))]
    mod routine_target;
    #[cfg(not(target_arch = "wasm32"))]
    mod sandoria_lamp_tracks;
    #[cfg(not(target_arch = "wasm32"))]
    mod scheduler_composition;
    #[cfg(not(target_arch = "wasm32"))]
    mod sound_follow;
    #[cfg(not(target_arch = "wasm32"))]
    mod specular_element;
    mod surf_draw_order;
    mod turn_bank;
    #[cfg(not(target_arch = "wasm32"))]
    mod two_point_frame;
    #[cfg(not(target_arch = "wasm32"))]
    mod unattached_frame;
    mod velocity_tracks;
    mod view_basis_depth;
    mod voyage_frame;
    mod wall_wash_capture;
    #[cfg(not(target_arch = "wasm32"))]
    mod weapon_trace;
    mod weighted_colour;
    #[cfg(not(target_arch = "wasm32"))]
    mod weighted_mesh_scope;
    use ffxi_dat::particle_gen::{ParticleGeneratorDef, RandomVelocity};

    #[test]
    fn element_light_keeps_an_overbright_sun_and_saturates_the_lit_colour() {
        let zone = kuluu_render_gfx::weather::ZoneDirectionalLighting {
            valid: true,
            sun_dir: Vec3::Y,
            sun_color: Vec3::new(1.0, 0.625, 0.25),
            sun_k: 1.2,
            ambient_landscape: Vec3::splat(0.1),
            ..Default::default()
        };
        let light = ElementLight::from_zone(&zone);
        assert!(light.lights[0].1.distance(Vec3::new(1.2, 0.75, 0.3)) < 1e-6);

        let lit = light.shade(Vec4::new(0.5, 0.5, 0.5, 0.25), Vec3::Y);
        assert!(lit.distance(Vec4::new(0.65, 0.425, 0.2, 0.25)) < 1e-6);
        let full = light.shade(Vec4::ONE, Vec3::Y);
        assert_eq!(full.x, 1.0);
    }

    // The reference sets the same D3DRS_AMBIENT for element and terrain draws
    // (docs/weather-record-ambient-drawlog-observations-20261216.json).
    #[test]
    fn element_ambient_is_the_terrain_landscape_ambient() {
        let zone = kuluu_render_gfx::weather::ZoneDirectionalLighting {
            valid: true,
            ambient_landscape: Vec3::new(0.2, 0.45, 0.5),
            ..Default::default()
        };
        let light = ElementLight::from_zone(&zone);
        assert!(light.ambient.abs_diff_eq(zone.ambient_landscape, 1e-6));
        let unlit_face = light.shade(Vec4::ONE, Vec3::NEG_Y);
        assert!(unlit_face.abs_diff_eq(Vec4::new(0.2, 0.45, 0.5, 1.0), 1e-6));
    }

    fn def(life: f32, fpe: f32, ppe: u32) -> ParticleGeneratorDef {
        ParticleGeneratorDef {
            frames_per_emission: fpe,
            particles_per_emission: ppe,
            emission_variance: 0.0,
            source_clock: Default::default(),
            rate_track: None,
            life_variance_frames: 0,
            resource_scope: Default::default(),
            mesh_id: *b"gr  ",
            mesh_kind: ffxi_dat::particle_gen::ParticleMeshKind::StaticMesh,
            base_position: [0.0, 0.5, 0.0],
            max_life_frames: life,
            camera_billboard: true,
            billboard: ParticleBillboard::Xyz,
            camera_relative: false,
            follow_camera: false,
            camera_attached_base: false,
            element_projection: false,
            euler_zyx: false,
            scale_after_rotation: false,
            movement_streak: false,
            draw_basis: DrawBasis::World,
            position_variance: None,
            spherical_full: None,
            continuous: false,
            auto_run: false,
            batched: false,
            elements_follow: false,
            attach_type: ffxi_dat::particle_gen::AttachType::SourceActor,
            tod_color_tracks: [None; ffxi_dat::particle_gen::TOD_COLOR_CHANNELS],
            tod_color_driven: [false; ffxi_dat::particle_gen::TOD_COLOR_CHANNELS],
            tod_color_track_curves: [ffxi_dat::particle_gen::KeyFrameCurve::Linear;
                ffxi_dat::particle_gen::TOD_COLOR_CHANNELS],
            tod_color_track_repeats: [0; ffxi_dat::particle_gen::TOD_COLOR_CHANNELS],
            tod_scale_tracks: [None; ffxi_dat::particle_gen::TOD_SCALE_AXES],
            tod_scale_driven: [false; ffxi_dat::particle_gen::TOD_SCALE_AXES],
            tod_scale_track_curves: [ffxi_dat::particle_gen::KeyFrameCurve::Linear;
                ffxi_dat::particle_gen::TOD_SCALE_AXES],
            tod_scale_track_repeats: [0; ffxi_dat::particle_gen::TOD_SCALE_AXES],
            moon_phase_sprite: false,
            attach_mode: ffxi_dat::particle_gen::attach_mode::SOURCE,
            attach_eid: 0,
            attach_target_reference: 0,
            attach_position_fit: 0,
            attach_model_fit: 0,
            position_fit_factor: 1.0,
            model_fit_factor: 1.0,
            init_scale: [0.1, 0.1, 1.0],
            single_scale_variance: None,
            scale_variance: None,
            init_color: [0.2, 0.2, 0.6, 0.5],
            color_variance: None,
            brightness_variance: None,
            color_transform: None,
            color_transform_variance: None,
            color_transform_applier: false,
            color_transform_modifier: None,
            init_velocity: [0.0, 0.01, 0.0],
            velocity_variance: None,
            relative_velocity: None,
            relative_velocity_variance: None,
            reverse_displacement: None,
            rotation_variance: None,
            init_rotation: [0.0; 3],
            incremental_rotation: None,
            blend: ffxi_dat::particle_gen::ParticleBlend::Additive,
            blend_byte: 0x48,
            ignore_texture_alpha: false,
            fog_enabled: true,
            area: 0,
            lit: false,
            draw_priority: Default::default(),
            sort_offset: 0.0,
            projection_bias: None,
            depth_write: false,
            rotation_tracks: [None; 3],
            rotation_track_curves: [ffxi_dat::particle_gen::KeyFrameCurve::Linear; 3],
            scale_x_track: None,
            scale_y_track: None,
            scale_z_track: None,
            scale_track_curves: [ffxi_dat::particle_gen::KeyFrameCurve::Linear; 3],
            alpha_track: None,
            alpha_track_curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
            color_r_track: None,
            color_g_track: None,
            color_b_track: None,
            color_track_curves: [ffxi_dat::particle_gen::KeyFrameCurve::Linear; 3],
            day_of_week_color: None,
            moon_phase_color: None,
            uv_scroll: [0.0, 0.0],
            uv_tracks: [None; 2],
            uv_track_curves: [ffxi_dat::particle_gen::KeyFrameCurve::Linear; 2],
            rate_tracks: Default::default(),
            day_turn_tracks: Default::default(),
            haze_offset_track: None,
            turn_bank: None,
            occlusion_box: None,
            attach_offsets: Default::default(),
            accel: None,
            rotation_accel: None,
            scale_accel: None,
            emit_cull: None,
            emit_view_box: None,
            association: None,
            emission_rate_track: None,
            clock_emission_rate_track: None,
            clock_emission_rate_curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
            generator_tracks: Default::default(),
            foot_mark: false,
            oscillation: false,
            parent_position_copy: false,
            parent_attach_frame: false,
            parent_velocity: None,
            child_generator: None,
            immediate_generators: [None; ffxi_dat::particle_gen::MAX_IMMEDIATE_GENERATORS],
            oscillation_accel_z: None,
            oscillation_accel_x: None,
            oscillation_accel_y: None,
            oscillation_applier_x: None,
            oscillation_applier_z: None,
            oscillation_applier_y: None,
            rotation_velocity: None,
            rotation_velocity_variance: None,
            rotation_updater: false,
            position_updater: true,
            scale_velocity: None,
            scale_updater: false,
            scale_velocity_variance: None,
            relife_on_expiry: false,
            specular_element: false,
            birth_frame: false,
            specular: None,
            distortion_model: false,
            zone_projected: false,
            ground_snap: false,
            ground_blend_word: None,
            fixed_blend_alpha: None,
            chunk_rank: 0,
            specular_tracks: Default::default(),
            rumble_track: None,
            rumble_scale: None,
            rumble_falloff: None,
            screen_flash: None,
            draw_distance_near: None,
            draw_distance_far: None,
            draw_distance_kill: false,
            draw_distance_band: None,
            weight_distance_band: None,
            position_x_track: None,
            position_y_track: None,
            position_z_track: None,
            position_track_curves: [ffxi_dat::particle_gen::KeyFrameCurve::Linear; 3],
            position_track_day: [false; 3],
            weight_flags: [0; ffxi_dat::particle_gen::WEIGHTED_MESH_WEIGHTS],
            weight_updaters: [false; ffxi_dat::particle_gen::WEIGHTED_MESH_WEIGHTS],
            weighted_mesh_weight_tracks: [None; ffxi_dat::particle_gen::WEIGHTED_MESH_WEIGHTS],
            tod_volume_track: None,
            haze_offset: None,
            ring: None,
            environment_lit: false,
            actor_lit: false,
            environment_relit: false,
            parent_rotate: false,
            parent_color: false,
            parent_scale: false,
            velocity_dampener_track: None,
            velocity_dampener_curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
            dampening_factor_applier: false,
            velocity_dampener: None,
            flipped_order_key: false,
            order_key_roll: None,
            order_key_scale: None,
            velocity_rotator: None,
            velocity_rotation_updater: false,
            weather_weighted: false,
            random_velocity: None,
            point_spawn: None,
            child_generator_2: None,
            child_generator_3: None,
            emit_child_ids: [None; ffxi_dat::particle_gen::MAX_EXPIRY_CHILDREN],
            child_emit_basic: false,
            child_emit_full: false,
            child_emit_billboard: false,
            parent_rotate_add: false,
            parent_scale_add: false,
            parent_life: false,
            linger_for_children: false,
            batching_setup: false,
            parent_tex_coord: false,
            point_list_position: None,
            point_list_updater: false,
            velocity_tracks: [None; 3],
        }
    }

    // A pinned generator past the key ceiling, under its own draw entity. It emits on the first
    // tick and then once a `period`.
    fn pinned(world: &mut World, life: f32, period: f32) -> LiveGenerator {
        let mut d = def(life, period, 0);
        d.draw_priority = DrawPriority::Pinned;
        d.sort_offset = 3000.0;
        let mut g = live(d, f32::MAX);
        g.entity = world.spawn_empty().id();
        g.birth_ordered = true;
        g.emit_accum = period;
        g
    }

    fn draw_order(sim: &ParticleSimulator, names: &[&'static str]) -> Vec<&'static str> {
        let keyed: Vec<_> = sim
            .constant_order_births()
            .map(|(entity, birth)| {
                let index = sim.generators.iter().position(|g| g.entity == entity);
                (names[index.unwrap()], 512.0, birth)
            })
            .collect();
        let mut drawn: Vec<_> = crate::ffxi_particle_material::constant_distances(&keyed).collect();
        drawn.sort_by(|a, b| a.1.total_cmp(&b.1));
        drawn.into_iter().map(|(name, _)| name).collect()
    }

    const ONCE: f32 = 1.0e9;

    #[test]
    fn elements_born_in_one_tick_draw_in_reverse_start_order() {
        let mut world = World::new();
        let mut sim = ParticleSimulator::default();
        for _ in 0..3 {
            sim.generators.push(pinned(&mut world, ONCE, ONCE));
        }
        advance_simulator(&mut sim, 1.0);
        assert_eq!(
            draw_order(&sim, &["sea1", "sea2", "scol"]),
            ["scol", "sea2", "sea1"]
        );
    }

    // Reisenjima's `ridw` water: `rdb1` replaces its element while `rd01` and `rd21` keep theirs.
    #[test]
    fn a_replacement_element_draws_before_the_older_ones() {
        let mut world = World::new();
        let mut sim = ParticleSimulator::default();
        sim.generators.push(pinned(&mut world, 1000.0, 500.0));
        sim.generators.push(pinned(&mut world, ONCE, ONCE));
        sim.generators.push(pinned(&mut world, ONCE, ONCE));
        let names = ["rdb1", "rd01", "rd21"];
        advance_simulator(&mut sim, 1.0);
        assert_eq!(draw_order(&sim, &names), ["rd21", "rd01", "rdb1"]);
        for _ in 0..500 {
            advance_simulator(&mut sim, 1.0);
        }
        assert_eq!(sim.generators[0].particles.len(), 2);
        assert_eq!(draw_order(&sim, &names), ["rdb1", "rd21", "rd01"]);
    }

    #[test]
    fn a_mean_aged_element_ages_by_the_mean_of_uneven_frames() {
        let mut world = World::new();
        let mut sim = ParticleSimulator::default();
        sim.generators.push(pinned(&mut world, ONCE, ONCE));
        sim.generators.push(pinned(&mut world, ONCE, ONCE));
        sim.age_by_mean_frame_time(sim.generators[0].entity);
        for _ in 0..4 {
            sim.sample_mean_frames(3.0);
        }
        advance_simulator(&mut sim, 3.0);
        let ages = |sim: &ParticleSimulator| {
            [0, 1].map(|index| sim.generators[index].particles[0].age_frames)
        };
        let born = ages(&sim);
        sim.sample_mean_frames(6.0);
        advance_simulator(&mut sim, 6.0);
        let aged = ages(&sim);
        assert_eq!(
            aged[0] - born[0],
            3.0,
            "the mean of 6, 3, 3 and 3, truncated"
        );
        assert_eq!(aged[1] - born[1], 6.0, "the frame's own time");
    }

    #[test]
    fn a_relife_keeps_the_place_of_its_element() {
        let mut world = World::new();
        let mut sim = ParticleSimulator::default();
        let mut relifed = pinned(&mut world, 10.0, ONCE);
        relifed.def.relife_on_expiry = true;
        sim.generators.push(relifed);
        sim.generators.push(pinned(&mut world, ONCE, ONCE));
        for _ in 0..25 {
            advance_simulator(&mut sim, 1.0);
        }
        assert!(sim.generators[0].particles[0].age_frames < 10.0);
        assert_eq!(draw_order(&sim, &["first", "second"]), ["second", "first"]);
    }

    #[test]
    fn a_pinned_mesh_holds_its_newest_element_first() {
        for (priority, first) in [(DrawPriority::Pinned, 2.0), (DrawPriority::Depth, 1.0)] {
            let mut d = def(1000.0, 1.0, 1);
            d.draw_priority = priority;
            let mut g = live(d, f32::MAX);
            for x in [1.0, 2.0] {
                emit(&mut g, 1000.0);
                g.particles.last_mut().unwrap().pos = Vec3::new(x, 0.0, 0.0);
            }
            let view = CameraView {
                rot: Quat::IDENTITY,
                pos: Vec3::ZERO,
            };
            let mut mesh = empty_mesh();
            rebuild_mesh(&g, view, &ParticleSimulator::default().clock, &mut mesh);
            let positions = mesh
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .and_then(|a| a.as_float3())
                .unwrap();
            assert_eq!(positions[0][0], first, "{priority:?}");
        }
    }

    fn live(def: ParticleGeneratorDef, window: f32) -> LiveGenerator {
        LiveGenerator {
            immediate_parent: None,
            def,
            template: SpriteTemplate {
                positions: vec![Vec3::ZERO; 3],
                uvs: vec![[0.0, 0.0]; 3],
                indices: vec![0, 1, 2],
                colors: vec![Vec4::ONE; 3],
                normals: Vec::new(),
                parts: Vec::new(),
            },
            draw_path: D3mDrawPath::D3m,
            sprite_frames: Vec::new(),
            tracks: GeneratorTracks::default(),
            origin: Vec3::ZERO,
            particles: Vec::new(),
            emit_accum: 0.0,
            emit_jitter: 0.0,
            emission: EmissionClock::Legacy,
            age_frames: 0.0,
            emit_window_frames: window,
            mesh: Handle::default(),
            part_meshes: Vec::new(),
            element_draws: Default::default(),
            entity: Entity::PLACEHOLDER,
            auto_run: false,
            birth_ordered: false,
            orientation: None,
            actor_local: false,
            vel_basis: Vec3::ONE,
            origin_routine: None,
            scope: None,
            stage_target: None,
            expiry_origin: None,
            auto_owner: None,
            stopped: false,
            hidden: false,
            camera_relative: false,
            camera_space: false,
            element_xy_scale: 1.0,
            footprint: None,
            emit_culled: false,
            awaits_camera_test: false,
            environment_light: None,
            actor_light: None,
            last_share: None,
            at_actor_feet: false,
            ground: None,
            day_fraction: 0.0,
            weather_container: false,
            emit_rng: emit_seed(Entity::PLACEHOLDER),
            elements_emitted: 0,
            cam_view: Quat::IDENTITY,
            view_depth_axis: None,
            actor_rot: Quat::IDENTITY,
            frame_rot: Quat::IDENTITY,
            position_fit: Vec3::ONE,
            model_fit: Vec3::ONE,
            setup_position: Vec3::ZERO,
            voyage_placed: false,
            actor_attach: None,
            entity_world: GlobalTransform::IDENTITY,
            bounds_half_extent: Vec3::ZERO,
            parent: None,
            anchor: None,
            child_placement: ChildPlacement::Generator,
            frame_owner: None,
            own_attach: None,
            frame_trail: FrameTrail::default(),
            child_factories: Vec::new(),
            next_particle_id: 0,
            first_newborn_id: 0,
            undrawn_from_id: u64::MAX,
            dead_child_gens: Vec::new(),
            detached_child_gens: Vec::new(),
            pending_expiry_spawns: Vec::new(),
            built_key: MeshKey::Empty,
            bound_radius: 0.0,
            alpha_scale: 1.0,
            hand_off_anchors: Vec::new(),
            expired_in_update: Vec::new(),
            start_stage: None,
            chunk_label: None,
            child_label: None,
            linked_id: None,
            def_directory: [0; 4],
            haze_offset: None,
        }
    }

    #[test]
    fn a_flash_of_an_area_pass_weighs_the_target_of_that_pass() {
        let mut world = World::new();
        let [mob, first, player] = [(); 3].map(|()| world.spawn_empty().id());
        let flash = ffxi_dat::particle_gen::ScreenFlash {
            near: 700.0,
            far: 1000.0,
            inner_r2: 4096.0,
            outer_r2: 65536.0,
            weight: ffxi_dat::particle_gen::RumbleScale {
                other_scale: 0.25,
                flags: 0,
            },
        };
        let mut generator = live(def(1.0, 1.0, 1), 1.0);
        generator.origin_routine = Some(RoutineOrigin {
            owner: mob,
            target: None,
            gen_id: *b"fls2",
            routine: *b"main",
        });
        let mut weight = |stage_target: Option<Entity>| {
            generator.stage_target = stage_target;
            screen_flash::relation_weight(
                &generator,
                &flash,
                |e| e == Some(player),
                |caster| (caster == mob).then_some(first),
            )
        };
        assert_eq!(weight(None), 0.25, "the caster's action target");
        assert_eq!(weight(Some(first)), 0.25);
        assert_eq!(weight(Some(player)), 1.0);
    }

    // Drive the emission math directly (no Bevy world), one tick's worth of frames per call.
    fn advance(g: &mut LiveGenerator, frames: f32) {
        advance_generator(g, frames);
    }

    // The scheduled spawn path's wiring for a real def (spawn_particle_generators): the
    // world-space velocity basis plus the keyframe tracks resolved against the DAT, so a test
    // drives a shipped generator exactly as the live client does.
    fn live_scheduled(
        def: ParticleGeneratorDef,
        window: f32,
        assets: &crate::scheduler_runtime::ActionAssets,
    ) -> LiveGenerator {
        let mut g = live(def, window);
        g.vel_basis = WORLD_PARTICLE_VEL_BASIS;
        g.tracks = GeneratorTracks::resolve(&def, NO_LOCAL_DIR, assets, None);
        g
    }

    #[test]
    fn authored_velocity_damping_applies_after_position_with_fractional_delta() {
        const DAMPING_PER_FRAME: f32 = 0.25;
        const HALF_FRAME: f32 = 0.5;
        let mut d = def(60.0, 1.0, 1);
        d.velocity_dampener = Some([DAMPING_PER_FRAME, 0.0]);
        let mut g = live(d, 0.0);
        emit(&mut g, 60.0);
        g.stopped = true;
        g.particles[0].pos = Vec3::ZERO;
        g.particles[0].vel = Vec3::X;
        advance_generator(&mut g, HALF_FRAME);
        assert_eq!(g.particles[0].pos, Vec3::X * HALF_FRAME);
        assert_eq!(g.particles[0].vel, Vec3::X * HALF_FRAME);
        advance_generator(&mut g, HALF_FRAME);
        assert_eq!(
            g.particles[0].pos,
            Vec3::X * (HALF_FRAME + DAMPING_PER_FRAME)
        );
        assert_eq!(g.particles[0].vel, Vec3::X * DAMPING_PER_FRAME);
    }

    // 0x1E ParticleDampen: emission stops and the already-live particles are force-expired
    // at once (research/xim EffectRoutineInstance.kt handleParticleEffectDampen), unlike
    // StopParticle which lets them play out.
    #[test]
    fn dampen_generator_stops_emission_and_clears_live_particles() {
        let owner = Entity::from_raw_u32(1).unwrap();
        let mut sim = ParticleSimulator {
            generators: vec![live(def(60.0, 1.0, 1), 60.0)],
            clock: CelestialClock::default(),
            camera_pos: None,
            camera_rot: None,
            voyage_frame: Mat4::IDENTITY,
            ground: None,
            event_stages: Default::default(),
            expired_elements: Vec::new(),
            ..Default::default()
        };
        sim.generators[0].origin_routine = Some(RoutineOrigin {
            owner,
            target: None,
            gen_id: *b"gr01",
            routine: *b"cate",
        });
        advance(&mut sim.generators[0], 2.0);
        assert!(
            !sim.generators[0].particles.is_empty(),
            "two frames emit two particles"
        );

        sim.dampen_generator(owner, *b"gr01");
        assert!(sim.generators[0].stopped);
        assert!(
            sim.generators[0].particles.is_empty(),
            "the live particles expire at once"
        );

        advance(&mut sim.generators[0], 10.0);
        assert!(
            sim.generators[0].particles.is_empty(),
            "no re-emission after the dampen"
        );
    }

    // Models 2510 and 2620 start their auto-run generators at model-ready, and the reference
    // ends those instances within about a second; their routines name the same generators in
    // StopParticle and ParticleDampen stages (kuluu-next-ehfe). The stages address the tracked
    // owner, so another actor's same-named generator and an ownerless zone generator keep
    // emitting.
    #[test]
    fn owner_stop_and_dampen_reach_actor_auto_run_generators() {
        let owner = Entity::from_raw_u32(1).unwrap();
        let other = Entity::from_raw_u32(2).unwrap();
        let mut sim = ParticleSimulator::default();
        for auto_owner in [
            Some((owner, *b"sn01")),
            Some((owner, *b"ctb1")),
            Some((other, *b"sn01")),
            None,
        ] {
            let mut g = live(def(60.0, 1.0, 1), 60.0);
            g.auto_run = true;
            g.auto_owner = auto_owner;
            advance(&mut g, 2.0);
            sim.generators.push(g);
        }

        sim.dampen_generator(owner, *b"sn01");
        sim.stop_generator(owner, *b"ctb1");
        let stopped: Vec<bool> = sim.generators.iter().map(|g| g.stopped).collect();
        assert_eq!(stopped, vec![true, true, false, false]);
        assert!(
            sim.generators[0].particles.is_empty(),
            "a dampen expires the live particles at once"
        );
        assert!(
            !sim.generators[1].particles.is_empty(),
            "a stop lets the live particles play out"
        );

        let before = sim.generators[1].particles.len();
        advance(&mut sim.generators[1], 10.0);
        assert!(
            sim.generators[1].particles.len() <= before,
            "a stopped auto-run generator emits no more"
        );
    }

    // sec2 0x21..0x23 position-track keys are authored in the DAT frame (-Y up). On a
    // world-space generator the track offset lands through vel_basis, so a negative DAT y
    // lifts the element above its spawn point.
    #[test]
    fn world_space_position_track_lands_through_the_basis() {
        const SPAWN_UP: f32 = 1.0;
        const TRACK_END_DAT_Y: f32 = -2.0;
        let d = def(ROUTINE_FPS, ROUTINE_FPS, 0);
        let mut g = live(d, 0.0);
        g.vel_basis = WORLD_PARTICLE_VEL_BASIS;
        g.tracks.position_y = Some(KeyFrameTrack {
            curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
            points: vec![(0.0, 0.0), (1.0, TRACK_END_DAT_Y)],
        });
        emit(&mut g, d.max_life_frames);
        let p = &mut g.particles[0];
        p.pos = Vec3::Y * SPAWN_UP;
        p.spawn_pos = p.pos;
        let clock = CelestialClock::default();

        p.age_frames = 0.0;
        assert_eq!(
            particle_draw(&g, &g.particles[0], &clock).world.y,
            SPAWN_UP,
            "the curve starts where the element was emitted"
        );
        g.particles[0].age_frames = g.particles[0].life_frames;
        assert_eq!(
            particle_draw(&g, &g.particles[0], &clock).world.y,
            SPAWN_UP + TRACK_END_DAT_Y * WORLD_PARTICLE_VEL_BASIS.y
        );
        assert!(particle_draw(&g, &g.particles[0], &clock).world.y > SPAWN_UP);
    }

    /// The campfire flame `hi12` rises toward negative DAT y, so every screen billboard turns its
    /// template upright in the view. The home point's actor-local `tam0` draws its local Y down
    /// in the reference too.
    #[test]
    fn screen_billboard_turns_the_dat_template_upright() {
        fn built_vertex(actor_local: bool) -> [f32; 3] {
            let d = ParticleGeneratorDef {
                auto_run: true,
                max_life_frames: 60.0,
                frames_per_emission: 1.0,
                particles_per_emission: 1,
                init_scale: [1.0; 3],
                init_color: [1.0; 4],
                ..Default::default()
            };
            let mut g = live(d, 0.0);
            g.template.positions = vec![Vec3::new(0.5, -1.0, -2.0); 3];
            g.orientation = None;
            g.actor_local = actor_local;
            g.vel_basis = if actor_local {
                Vec3::ONE
            } else {
                Vec3::new(1.0, -1.0, -1.0)
            };
            emit(&mut g, 60.0);
            let mut mesh = empty_mesh();
            let view = CameraView {
                rot: Quat::IDENTITY,
                pos: Vec3::ZERO,
            };
            rebuild_mesh(&g, view, &ParticleSimulator::default().clock, &mut mesh);
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                .and_then(|a| a.as_float3())
                .expect("positions")[0]
        }
        assert_eq!(built_vertex(false), [0.5, 1.0, 2.0], "zone flame rises");
        assert_eq!(
            built_vertex(true),
            [0.5, 1.0, 2.0],
            "an actor-local flame rises in the view"
        );
    }

    #[test]
    fn emit_culled_generator_ages_without_emitting() {
        let mut g = live(def(600.0, 1.0, 1), 0.0);
        g.auto_run = true;
        g.emit_culled = true;
        advance(&mut g, 30.0);
        assert!(g.particles.is_empty(), "culled: nothing emitted");
        assert_eq!(g.age_frames, 30.0, "but the generator still ages");
        g.emit_culled = false;
        advance(&mut g, 30.0);
        assert_eq!(
            g.particles.len(),
            60,
            "back in band: emits again (two per period)"
        );
    }

    #[test]
    fn a_generator_out_of_camera_range_keeps_the_phase_of_its_bursts() {
        const PERIOD: f32 = 100.0;
        const UPDATES: u32 = 310;
        let bursts = |culled: std::ops::RangeInclusive<u32>| {
            let mut g = live(def(600.0, PERIOD, 0), 0.0);
            g.auto_run = true;
            prime(&mut g);
            (1..=UPDATES)
                .filter(|update| {
                    g.emit_culled = culled.contains(update);
                    let before = g.elements_emitted;
                    advance(&mut g, 1.0);
                    g.elements_emitted > before
                })
                .collect::<Vec<u32>>()
        };
        let always_in_range = UPDATES + 1..=UPDATES + 1;
        assert_eq!(bursts(always_in_range), [1, 100, 200, 300]);
        assert_eq!(bursts(30..=80), [1, 100, 200, 300], "away in mid-period");
        assert_eq!(bursts(95..=105), [1, 200, 300], "away at a due update");
        assert_eq!(bursts(1..=50), [100, 200, 300], "comes into range");
    }

    #[test]
    fn a_generator_keeps_its_first_burst_for_the_first_camera_test() {
        let mut g = live(def(600.0, 100.0, 0), 0.0);
        g.auto_run = true;
        prime(&mut g);
        g.emit_culled = true;
        g.awaits_camera_test = true;
        for _ in 0..5 {
            advance(&mut g, 60.0);
        }
        assert_eq!(g.elements_emitted, 0);
        g.emit_culled = false;
        g.awaits_camera_test = false;
        advance(&mut g, 1.0);
        assert_eq!(g.elements_emitted, 1);
    }

    #[test]
    fn sync_culls_emitters_outside_their_authored_camera_band() {
        use bevy::ecs::system::RunSystemOnce;

        let mut world = World::new();
        world.insert_resource(Time::<()>::default());
        world.insert_resource(Assets::<Mesh>::default());
        let cam = world
            .spawn((
                OperatorCamera,
                GlobalTransform::from_translation(Vec3::ZERO),
            ))
            .id();
        let mesh_entity = world
            .spawn((Mesh3d(Handle::default()), GlobalTransform::IDENTITY))
            .id();

        let mut d = def(600.0, 1.0, 1);
        d.emit_cull = Some(ffxi_dat::particle_gen::EmitCull {
            max_distance: 40.0,
            min_distance: 0.0,
            unlink_out_of_range: false,
        });
        let mut g = live(d, 0.0);
        g.auto_run = true;
        g.awaits_camera_test = true;
        g.entity = mesh_entity;
        g.origin = Vec3::new(50.0, 0.0, 0.0);
        let mut sim = ParticleSimulator::default();
        sim.generators.push(g);
        world.insert_resource(sim);
        world.insert_resource(kuluu_render_gfx::distortion_pass::ActiveDistortion::default());

        world.run_system_once(sync_particle_meshes).unwrap();
        assert!(
            world.resource::<ParticleSimulator>().generators[0].emit_culled,
            "50 units out on a 40-unit band"
        );
        assert!(!world.resource::<ParticleSimulator>().generators[0].awaits_camera_test);

        *world.get_mut::<GlobalTransform>(cam).unwrap() =
            GlobalTransform::from_translation(Vec3::new(20.0, 0.0, 0.0));
        world.run_system_once(sync_particle_meshes).unwrap();
        assert!(
            !world.resource::<ParticleSimulator>().generators[0].emit_culled,
            "30 units: back in band"
        );
    }

    #[test]
    fn emit_cull_measures_from_the_authored_position_of_a_zone_space_routine_generator() {
        use bevy::ecs::system::RunSystemOnce;

        let mut world = World::new();
        world.insert_resource(Time::<()>::default());
        world.insert_resource(Assets::<Mesh>::default());
        world.spawn((
            OperatorCamera,
            GlobalTransform::from_translation(Vec3::new(-137.0, 0.0, -133.0)),
        ));
        let mesh_entity = world
            .spawn((Mesh3d(Handle::default()), GlobalTransform::IDENTITY))
            .id();

        let mut d = def(600.0, 1.0, 1);
        d.emit_cull = Some(ffxi_dat::particle_gen::EmitCull {
            max_distance: 60.0,
            min_distance: 0.0,
            unlink_out_of_range: false,
        });
        let mut g = live(d, 0.0);
        g.entity = mesh_entity;
        g.origin = Vec3::ZERO;
        g.vel_basis = WORLD_PARTICLE_VEL_BASIS;
        g.setup_position = Vec3::new(-133.0, 3.0, 133.0);
        let mut sim = ParticleSimulator::default();
        sim.generators.push(g);
        world.insert_resource(sim);
        world.insert_resource(kuluu_render_gfx::distortion_pass::ActiveDistortion::default());

        world.run_system_once(sync_particle_meshes).unwrap();
        assert!(
            !world.resource::<ParticleSimulator>().generators[0].emit_culled,
            "the camera is 5 units from the authored position, not 190"
        );
    }

    /// The default `PerspectiveProjection` looks down -Z with a 1:1 aspect, so a generator at
    /// +Z is behind the camera and one far enough out on +X is past a side plane.
    fn frustum_camera(world: &mut World, xf: GlobalTransform) -> Entity {
        use bevy::camera::{CameraProjection, PerspectiveProjection};
        let frustum = PerspectiveProjection::default().compute_frustum(&xf);
        world.spawn((OperatorCamera, xf, frustum)).id()
    }

    fn aim_camera(world: &mut World, cam: Entity, at: Vec3) {
        use bevy::camera::{CameraProjection, PerspectiveProjection};
        let xf =
            GlobalTransform::from(Transform::from_translation(Vec3::ZERO).looking_at(at, Vec3::Y));
        *world.get_mut::<GlobalTransform>(cam).unwrap() = xf;
        *world
            .get_mut::<bevy::camera::primitives::Frustum>(cam)
            .unwrap() = PerspectiveProjection::default().compute_frustum(&xf);
    }

    fn built_verts(world: &World, mesh: &Handle<Mesh>) -> usize {
        world
            .resource::<Assets<Mesh>>()
            .get(mesh)
            .and_then(|m| m.attribute(Mesh::ATTRIBUTE_POSITION))
            .map(|a| a.len())
            .expect("mesh positions")
    }

    /// A generator wired to a live mesh asset and mesh entity, with `frames` of emission
    /// already simulated so it has particles to bound.
    fn gated_world(origin: Vec3, bound_radius: f32, frames: f32) -> (World, Handle<Mesh>, Entity) {
        let mut world = World::new();
        world.insert_resource(Time::<()>::default());
        world.insert_resource(Assets::<Mesh>::default());
        let mesh = world.resource_mut::<Assets<Mesh>>().add(empty_mesh());
        let entity = world
            .spawn((
                Mesh3d(mesh.clone()),
                GlobalTransform::IDENTITY,
                Visibility::default(),
            ))
            .id();
        let mut g = live(def(600.0, 1.0, 4), 0.0);
        g.auto_run = true;
        g.entity = entity;
        g.mesh = mesh.clone();
        g.bound_radius = bound_radius;
        g.origin = origin;
        advance(&mut g, frames);
        assert!(!g.particles.is_empty(), "test needs live particles");
        let mut sim = ParticleSimulator::default();
        sim.generators.push(g);
        world.insert_resource(sim);
        world.insert_resource(kuluu_render_gfx::distortion_pass::ActiveDistortion::default());
        (world, mesh, entity)
    }

    #[test]
    fn offscreen_generator_keeps_simulating_but_stops_rebuilding() {
        use bevy::ecs::system::RunSystemOnce;

        let behind = Vec3::new(0.0, 0.0, 50.0);
        let (mut world, mesh, entity) = gated_world(behind, 1.0, 10.0);
        let cam = frustum_camera(&mut world, GlobalTransform::IDENTITY);

        world.run_system_once(sync_particle_meshes).unwrap();
        assert_eq!(
            *world.get::<Visibility>(entity).unwrap(),
            Visibility::Hidden,
            "behind the camera"
        );
        assert_eq!(
            built_verts(&world, &mesh),
            HIDDEN_PRIMITIVE_VERTS,
            "no mesh write while hidden"
        );

        let (want_verts, moved) = {
            let mut sim = world.resource_mut::<ParticleSimulator>();
            let g = &mut sim.generators[0];
            let (age, pos) = (g.age_frames, g.particles[0].pos);
            advance_generator(g, 10.0);
            assert!(g.age_frames > age, "hidden generators keep ageing");
            (
                g.particles.len() * g.template.positions.len(),
                g.particles[0].pos != pos,
            )
        };
        assert!(moved, "hidden particles keep integrating velocity");

        aim_camera(&mut world, cam, behind);
        world.run_system_once(sync_particle_meshes).unwrap();
        assert_eq!(
            *world.get::<Visibility>(entity).unwrap(),
            Visibility::Inherited,
            "back in frame"
        );
        assert_eq!(
            built_verts(&world, &mesh),
            want_verts,
            "rebuilt to the state the sim reached while hidden"
        );
    }

    #[test]
    fn partially_visible_generator_is_not_culled() {
        use bevy::ecs::system::RunSystemOnce;

        let edge = Vec3::new(6.0, 0.0, -10.0);
        for (bound_radius, want) in [(0.1, Visibility::Hidden), (4.0, Visibility::Inherited)] {
            let (mut world, _mesh, entity) = gated_world(edge, bound_radius, 1.0);
            frustum_camera(&mut world, GlobalTransform::IDENTITY);
            world.run_system_once(sync_particle_meshes).unwrap();
            assert_eq!(
                *world.get::<Visibility>(entity).unwrap(),
                want,
                "edge sits past the +X side plane; only the template radius pulls it back in: {bound_radius}"
            );
        }
    }

    #[test]
    fn camera_relative_generator_is_never_gated() {
        use bevy::ecs::system::RunSystemOnce;

        let (mut world, mesh, entity) = gated_world(Vec3::new(0.0, 0.0, 50.0), 1.0, 10.0);
        world.resource_mut::<ParticleSimulator>().generators[0].camera_relative = true;
        frustum_camera(&mut world, GlobalTransform::IDENTITY);

        world.run_system_once(sync_particle_meshes).unwrap();
        assert_eq!(
            *world.get::<Visibility>(entity).unwrap(),
            Visibility::Inherited
        );
        assert!(
            built_verts(&world, &mesh) > HIDDEN_PRIMITIVE_VERTS,
            "camera-pinned curtains rebuild wherever their origin reads"
        );
    }

    #[test]
    fn without_a_camera_frustum_nothing_is_gated() {
        use bevy::ecs::system::RunSystemOnce;

        let (mut world, mesh, entity) = gated_world(Vec3::new(0.0, 0.0, 50.0), 1.0, 10.0);
        world.spawn((OperatorCamera, GlobalTransform::IDENTITY));

        world.run_system_once(sync_particle_meshes).unwrap();
        assert_eq!(
            *world.get::<Visibility>(entity).unwrap(),
            Visibility::Inherited
        );
        assert!(
            built_verts(&world, &mesh) > HIDDEN_PRIMITIVE_VERTS,
            "an operator camera with no frustum gates nothing"
        );
    }

    #[test]
    fn time_of_day_and_distance_alpha_is_capped_at_one() {
        const STORED: f32 = 70.0 / 255.0;
        let mut d = def(ROUTINE_FPS, 1.0, 1);
        d.init_color = [1.0, 1.0, 1.0, STORED];
        d.tod_color_driven[TOD_ALPHA_CHANNEL] = true;
        let mut g = live(d, ROUTINE_FPS);
        advance(&mut g, 2.0);
        let clock = CelestialClock::default();
        let stored = expected_factor_alpha(STORED);
        for (time_of_day, distance, expected) in [
            (1.662, 1.0, stored),
            (1.6125, 0.8312, stored),
            (1.3725, 0.3932, stored * 1.3725 * 0.3932),
        ] {
            g.tracks.tod_color[TOD_ALPHA_CHANNEL] = Some(ramp(time_of_day, time_of_day));
            let draw = particle_draw(&g, &g.particles[0], &clock);
            let alpha = drawn_alpha(&draw, distance);
            assert!(
                (alpha - expected).abs() < 1e-6,
                "{time_of_day} x {distance}: {alpha}, expected {expected}"
            );
        }
    }

    /// One colour on every template vertex, so a stage-chain expectation is a single number
    /// per particle instead of a gradient.
    fn set_template_color(g: &mut LiveGenerator, rgba: Vec4) {
        g.template.colors = vec![rgba; g.template.positions.len()];
    }

    // The per-particle factor after ToD/day-of-week/moon modulation — what the shader's stage 1
    // multiplies against the template colour.
    fn drawn_factor(g: &LiveGenerator, clock: &CelestialClock) -> Vec4 {
        let draw = particle_draw(g, &g.particles[0], clock);
        draw.factor_rgb.extend(drawn_alpha(&draw, 1.0))
    }

    // Outside the tester, mesh particles must draw at their authored alpha: no slider
    // multiplier rides the default state.
    #[test]
    fn default_mesh_alpha_preserves_authored_factor() {
        use ffxi_dat::particle_gen::ParticleMeshKind;

        for kind in [ParticleMeshKind::StaticMesh, ParticleMeshKind::WeightedMesh] {
            let mut generator = live(def(60.0, 1.0, 1), 60.0);
            generator.def.mesh_kind = kind;
            advance(&mut generator, 2.0);
            let factor = drawn_factor(&generator, &CelestialClock::default());
            assert_eq!(
                factor.w,
                expected_factor_alpha(generator.def.init_color[TOD_ALPHA_CHANNEL]),
                "{kind:?}"
            );
        }
    }

    // Heat Wave's `ka01` is a distortion-model element over an untextured mesh; drawn as a plain
    // mesh it became a grey translucent polygon the reference never shows.
    #[test]
    fn distortion_model_elements_simulate_but_never_draw_their_mesh() {
        const ONE_FRAME: f32 = 1.0;
        let mut world = child_test_world(ParticleSimulator::default());
        let mut cases = Vec::new();
        for distortion_model in [true, false] {
            let mut definition = def(f32::INFINITY, ROUTINE_FPS, 0);
            definition.distortion_model = distortion_model;
            let mut g = live(definition, f32::INFINITY);
            prime(&mut g);
            advance_generator(&mut g, ONE_FRAME);
            g.stopped = true;
            g.entity = world
                .spawn((
                    Mesh3d(Handle::default()),
                    GlobalTransform::IDENTITY,
                    Visibility::Inherited,
                ))
                .id();
            cases.push((g.entity, distortion_model));
            world.resource_mut::<ParticleSimulator>().generators.push(g);
        }
        let mut schedule = Schedule::default();
        schedule.add_systems((tick_particle_simulator, sync_particle_meshes).chain());
        schedule.run(&mut world);
        for &(entity, distortion_model) in &cases {
            assert_eq!(
                *world.get::<Visibility>(entity).unwrap(),
                if distortion_model {
                    Visibility::Hidden
                } else {
                    Visibility::Inherited
                },
                "distortion_model={distortion_model}"
            );
        }
        let sim = world.resource::<ParticleSimulator>();
        assert!(sim.generators.iter().all(|g| !g.particles.is_empty()));
    }

    #[test]
    fn wall_wash_controls_preserve_unrelated_effects() {
        use ffxi_dat::particle_gen::ParticleBlend;

        const ONE_FRAME: f32 = 1.0;
        let mut world = child_test_world(ParticleSimulator::default());
        let mut cases = Vec::new();
        for kind in [ParticleMeshKind::StaticMesh, ParticleMeshKind::WeightedMesh] {
            for mesh in [WALL_WASH_MESH_ID, *b"gr  "] {
                for blend in [ParticleBlend::Additive, ParticleBlend::Blend] {
                    let mut definition = def(f32::INFINITY, ROUTINE_FPS, 0);
                    definition.mesh_kind = kind;
                    definition.mesh_id = mesh;
                    definition.blend = blend;
                    let mut g = live(definition, f32::INFINITY);
                    prime(&mut g);
                    advance_generator(&mut g, ONE_FRAME);
                    g.stopped = true;
                    g.entity = world
                        .spawn((
                            Mesh3d(Handle::default()),
                            GlobalTransform::IDENTITY,
                            Visibility::Inherited,
                        ))
                        .id();
                    cases.push((
                        g.entity,
                        mesh == WALL_WASH_MESH_ID && blend == ParticleBlend::Additive,
                    ));
                    world.resource_mut::<ParticleSimulator>().generators.push(g);
                }
            }
        }
        let mut schedule = Schedule::default();
        schedule.add_systems((tick_particle_simulator, sync_particle_meshes).chain());
        world.insert_resource(WallWashOff(true));
        schedule.run(&mut world);
        for &(entity, wash) in &cases {
            assert_eq!(
                world.get::<HaloSuppressed>(entity).is_some(),
                wash,
                "{entity:?}"
            );
            assert_eq!(
                *world.get::<Visibility>(entity).unwrap(),
                if wash {
                    Visibility::Hidden
                } else {
                    Visibility::Inherited
                }
            );
        }
        world.resource_mut::<WallWashOff>().0 = false;
        schedule.run(&mut world);
        for &(entity, _) in &cases {
            assert!(world.get::<HaloSuppressed>(entity).is_none());
            assert_eq!(
                *world.get::<Visibility>(entity).unwrap(),
                Visibility::Inherited
            );
        }
        let sim = world.resource::<ParticleSimulator>();
        let mut clock = sim.clock;
        clock.wash_alpha_lift = 0.0;
        for (g, &(_, wash)) in sim.generators.iter().zip(&cases) {
            let baseline = drawn_factor(g, &sim.clock).w;
            assert!(baseline > 0.0);
            assert_eq!(drawn_factor(g, &clock).w, if wash { 0.0 } else { baseline });
        }
    }

    #[test]
    fn real_woods_sprite_sheets_select_normal_alpha_stages() {
        const WOODS_PINNED_DAT_ID: u32 = 341;
        let Some(assets) = retail_assets(WOODS_PINNED_DAT_ID) else {
            return;
        };
        for id in [*b"gl01", *b"gl04"] {
            let generator = assets.particle_def(*b"myro", &id).unwrap();
            assert_eq!(generator.mesh_kind, ParticleMeshKind::SpriteSheet);
            assert_eq!(generator.blend_byte, 0);
            assert!(!generator.ignore_texture_alpha);
            assert!(!ignores_texture_alpha(generator, D3mDrawPath::D3m));
            let sheet = assets.sprite_sheet(*b"myro", &generator.mesh_id).unwrap();
            let templates = sprite_sheet_templates(sheet);
            for (frame, template) in sheet.frames.iter().zip(&templates) {
                for (bytes, diffuse) in frame.colors.iter().zip(&template.colors) {
                    assert_eq!(
                        *diffuse,
                        Vec4::from_array(bytes.map(f32::from)) / f32::from(u8::MAX)
                    );
                }
            }
        }
    }

    #[test]
    fn lamp_sprite_keeps_authored_color_and_alpha() {
        const AUTHORED_COLOR: [f32; 4] = [0.25, 0.5, 0.75, 0.071];
        let mut d = def(ROUTINE_FPS, 1.0, 1);
        d.mesh_id = *b"ligh";
        d.mesh_kind = ParticleMeshKind::SpriteSheet;
        d.tod_color_driven[TOD_ALPHA_CHANNEL] = true;
        d.init_color = AUTHORED_COLOR;
        assert!(is_lamp_halo_def(&d));
        let mut g = live(d, ROUTINE_FPS);
        advance(&mut g, 2.0);
        assert!(!g.particles.is_empty());
        let clock = CelestialClock::default();
        let factor = drawn_factor(&g, &clock);
        assert_eq!(factor.xyz(), Vec3::from_slice(&AUTHORED_COLOR[..3]));
        assert_eq!(factor.w, expected_factor_alpha(AUTHORED_COLOR[3]));
        let dimmed = CelestialClock {
            lamp_halos_lift: 0.5,
            ..clock
        };
        assert_eq!(
            drawn_factor(&g, &dimmed).w,
            factor.w * dimmed.lamp_halos_lift
        );
    }

    // A generator stage's duration is authored in 60 fps frames (research/xim util/Fps.kt Fps internalFps),
    // so a 30-frame emit window is half a second of wall time, not a whole one.
    #[test]
    fn emit_window_is_duration_frames_at_60fps() {
        const WINDOW_FRAMES: f32 = 30.0;
        const TICK_SECS: f32 = 1.0 / 120.0;

        let mut g = live(def(600.0, 1.0, 1), WINDOW_FRAMES);
        let run_for = |g: &mut LiveGenerator, secs: f32| {
            let mut t = 0.0;
            while t < secs {
                advance(g, TICK_SECS * ROUTINE_FPS);
                t += TICK_SECS;
            }
            g.particles.len()
        };
        let after_window = run_for(&mut g, 0.55);
        let half_second_later = run_for(&mut g, 0.5);
        assert!(after_window > 0, "the generator emitted inside its window");
        assert_eq!(
            after_window, half_second_later,
            "emission stops half a second in, not a whole one"
        );
    }

    // research/xim MainTool.kt loop currentLogicalFrameIncrement turns wall ms into frames at the single 60 fps internal
    // clock (util/Fps.kt Fps internalFps), MainTool.kt internalLoop hands that one value to EffectManager.update,
    // and Scene.kt registerEffectsRecursively registers the zone DAT's autoRun generators (braziers,
    // campfires) into that same manager — zone ambients share the ROUTINE_FPS clock with
    // action routines, with no half-rate zone clock (kuluu-rf4h).
    #[test]
    fn zone_auto_run_generators_share_the_routine_clock() {
        use bevy::ecs::system::RunSystemOnce;
        use std::time::Duration;

        const TICK_SECS: f32 = 0.25;

        let mut ambient = live(def(600.0, 1.0, 1), 0.0);
        ambient.auto_run = true;
        let routine = live(def(600.0, 1.0, 1), f32::MAX);

        let mut sim = ParticleSimulator::default();
        sim.generators.push(ambient);
        sim.generators.push(routine);

        let mut world = World::new();
        let mut time = Time::<()>::default();
        time.advance_by(Duration::from_secs_f32(TICK_SECS));
        world.insert_resource(time);
        // Messages<T> has no FromWorld, so the bare test world inserts it for the SfxEvent writer.
        world.insert_resource(bevy::ecs::message::Messages::<crate::audio::SfxEvent>::default());
        world.insert_resource(bevy::ecs::message::Messages::<
            crate::scheduler_runtime::ParticleSpawnTrace,
        >::default());
        // tick reads the Lamp Shadows setting (Default = Vanilla, texture path).
        world.insert_resource(kuluu_render_core::graphics_settings::GraphicsSettings::default());
        world.insert_resource(Assets::<Mesh>::default());
        world.insert_resource(kuluu_render_gfx::distortion_pass::ActiveDistortion::default());
        world.insert_resource(sim);
        world.insert_resource(kuluu_render_gfx::distortion_pass::ActiveDistortion::default());
        world.run_system_once(tick_particle_simulator).unwrap();

        let sim = world.resource::<ParticleSimulator>();
        let frames = TICK_SECS * ROUTINE_FPS;
        let [ambient, routine] = &sim.generators[..] else {
            panic!("two generators");
        };
        assert_eq!(ambient.age_frames, frames);
        assert_eq!(ambient.age_frames, routine.age_frames);
        // ppe=1 emits two per period (authored count plus retail's closing iteration).
        // Partial static read: docs/charts/effects-generator-emission-and-blend.md.
        assert_eq!(ambient.particles.len(), (frames * 2.0) as usize);
        assert_eq!(ambient.particles.len(), routine.particles.len());
    }

    #[test]
    fn a_generator_ages_by_the_routine_frames_of_the_update() {
        use bevy::ecs::system::RunSystemOnce;
        use std::time::Duration;

        let mut sim = ParticleSimulator::default();
        sim.generators.push(live(def(600.0, 1.0, 1), f32::MAX));
        let mut time = Time::<()>::default();
        time.advance_by(Duration::from_secs_f32(0.25));
        let mut world = World::new();
        world.insert_resource(time);
        world.insert_resource(bevy::ecs::message::Messages::<crate::audio::SfxEvent>::default());
        world.insert_resource(bevy::ecs::message::Messages::<
            crate::scheduler_runtime::ParticleSpawnTrace,
        >::default());
        world.insert_resource(kuluu_render_core::graphics_settings::GraphicsSettings::default());
        world.insert_resource(Assets::<Mesh>::default());
        world.insert_resource(kuluu_render_gfx::distortion_pass::ActiveDistortion::default());
        world.insert_resource(sim);
        world.insert_resource(RoutineClock::paced());

        world.run_system_once(tick_particle_simulator).unwrap();
        let age = |world: &World| world.resource::<ParticleSimulator>().generators[0].age_frames;
        assert_eq!(age(&world), 0.0);

        world.resource_mut::<RoutineClock>().advance(0.035);
        world.run_system_once(tick_particle_simulator).unwrap();
        assert_eq!(age(&world), 2.0);
    }

    // La Theine's `~1ra` curtain is followCamera with a pure-Y base, which stays in world axes.
    // A camera-attached base is (bx, by, -bz) in view axes (ElemGenerate VA 0x100513FD), so it
    // turns with the camera.
    #[test]
    fn camera_relative_origins_place_the_attached_base_in_view_axes() {
        let cam_pos = Vec3::new(100.0, 5.0, 200.0);

        let mut curtain = def(60.0, 30.0, 1);
        curtain.camera_relative = true;
        curtain.follow_camera = true;
        curtain.base_position = [0.0, -35.0, 0.0];
        let mut curtain = live(curtain, 0.0);
        curtain.camera_relative = true;
        curtain.vel_basis = Vec3::new(1.0, -1.0, -1.0);

        let mut sheet = def(60.0, 30.0, 1);
        sheet.camera_relative = true;
        sheet.camera_attached_base = true;
        sheet.base_position = [0.0, -10.0, 10.0];
        let mut sheet = live(sheet, 0.0);
        sheet.camera_relative = true;

        let mut sim = ParticleSimulator::default();
        sim.generators.push(curtain);
        sim.generators.push(sheet);

        let moved_cam = cam_pos + Vec3::new(5.0, -3.0, 9.0);
        sim.set_camera_relative_origins(moved_cam, Quat::IDENTITY);
        assert_eq!(
            sim.generators[0].origin,
            moved_cam + Vec3::new(0.0, 35.0, 0.0)
        );
        assert_eq!(
            sim.generators[1].origin,
            moved_cam + Vec3::new(0.0, -10.0, -10.0)
        );

        // Facing +X (a quarter turn right from -Z): the curtain keeps its world offset and the
        // attached base swings ahead of the camera.
        let facing_x = Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2);
        sim.set_camera_relative_origins(cam_pos, facing_x);
        assert_eq!(
            sim.generators[0].origin,
            cam_pos + Vec3::new(0.0, 35.0, 0.0)
        );
        assert!(
            (sim.generators[1].origin - (cam_pos + Vec3::new(10.0, -10.0, 0.0))).length() < 1e-4,
            "attached base: {}",
            sim.generators[1].origin
        );
    }

    // research/xim Particle.kt updateAssociatedPosition — a cameraAttachedBasePosition particle reads the offset
    // from the camera only at age 0. Re-reading it every frame drags the whole live emission
    // along as one rigid sheet: the dust storm sits pinned in front of the player and swings off
    // screen the moment the camera pitches. New emissions still follow the camera.
    #[test]
    fn camera_attached_particles_keep_their_birth_origin() {
        let mut sheet = def(70.0, 10.0, 1);
        sheet.camera_relative = true;
        sheet.camera_attached_base = true;
        sheet.base_position = [0.0, 0.0, 13.0];
        sheet.init_velocity = [0.0; 3];
        let mut sheet = live(sheet, f32::MAX);
        sheet.camera_relative = true;

        let mut sim = ParticleSimulator::default();
        sim.generators.push(sheet);

        sim.set_camera_relative_origins(Vec3::ZERO, Quat::IDENTITY);
        advance(&mut sim.generators[0], 10.0);
        let born = sim.generators[0].particles.len();
        assert!(born > 0);

        let moved = Vec3::new(100.0, 0.0, 0.0);
        sim.set_camera_relative_origins(moved, Quat::IDENTITY);
        advance(&mut sim.generators[0], 10.0);

        let g = &sim.generators[0];
        let clock = CelestialClock::default();
        let worlds: Vec<Vec3> = g
            .particles
            .iter()
            .map(|p| particle_draw(g, p, &clock).world)
            .collect();
        for w in &worlds[..born] {
            assert!(
                (*w - Vec3::new(0.0, 0.0, -13.0)).length() < 1e-3,
                "already-live particle followed the camera: {w}"
            );
        }
        for w in &worlds[born..] {
            assert!(
                (*w - (moved + Vec3::new(0.0, 0.0, -13.0))).length() < 1e-3,
                "new emission did not follow the camera: {w}"
            );
        }
    }

    // An unbatched generator authoring 299 particles on a 30-frame period with a 60-frame life.
    // Under weat/ the reference scales the count by 0.3 (Idle VA 0x1004A750) and runs the loop
    // inclusively, so the steady state is two bursts of 90 drops, not 600.
    #[test]
    fn weather_container_thins_an_unbatched_count() {
        const AUTHORED: u32 = 299;
        const SCALED: usize = 90;
        let mut g = live(def(60.0, 30.0, AUTHORED), f32::MAX);
        g.weather_container = true;
        advance(&mut g, 30.0);
        assert_eq!(g.particles.len(), SCALED);
        advance(&mut g, 30.0);
        assert_eq!(g.particles.len(), 2 * SCALED);
    }

    // The wait after each burst is the period plus a whole number of frames below the variance:
    // ~1s2's 35 and 10 give 35..=44 frames between bursts.
    #[test]
    fn emission_variance_spreads_the_wait_between_bursts() {
        let mut d = def(1.0, 35.0, 0);
        d.emission_variance = 10.0;
        let mut g = live(d, f32::MAX);
        g.auto_run = true;
        let mut bursts = Vec::new();
        for frame in 0..4000 {
            let before = g.elements_emitted;
            advance(&mut g, 1.0);
            if g.elements_emitted != before {
                bursts.push(frame);
            }
        }
        let gaps: Vec<i32> = bursts.windows(2).map(|w| w[1] - w[0]).collect();
        assert!(gaps.iter().all(|gap| (35..=44).contains(gap)), "{gaps:?}");
        assert!(gaps.contains(&35) && gaps.contains(&44));
        let mean = gaps.iter().sum::<i32>() as f32 / gaps.len() as f32;
        assert!((mean - 39.5).abs() < 1.0, "mean wait {mean}");

        let mut fixed = live(def(1.0, 35.0, 0), f32::MAX);
        fixed.auto_run = true;
        assert_eq!(
            emission_jitter(&mut fixed),
            0.0,
            "no variance keeps the authored period"
        );
    }

    // Beaucedine's weat/snow `~1sn` (DAT 211): batched, ppe 249, period 20, life 70, base
    // (0, 0, 10), 0x07 r=5, 0x02 v0 (-0.012, 0.015, 0.005), scale 0.04. fk50.2 records it.
    fn snow_curtain() -> LiveGenerator {
        let mut d = def(70.0, 20.0, 249);
        d.batched = true;
        d.mesh_kind = ffxi_dat::particle_gen::ParticleMeshKind::SpriteSheet;
        d.camera_relative = true;
        d.camera_attached_base = true;
        d.base_position = [0.0, 0.0, 10.0];
        d.init_velocity = [-0.012, 0.015, 0.005];
        d.position_variance = Some(ffxi_dat::particle_gen::PositionVariance {
            radius_variance: 5.0,
            base_radius: 0.0,
            axis_scale: [1.0, 0.6, 1.0],
            rotation_z: 0.0,
            rotation_y: 0.0,
            offsets_batched_element: true,
        });
        let mut g = live(d, f32::MAX);
        g.camera_relative = true;
        g.weather_container = true;
        g
    }

    // A batched sheet emits one element per period with no 0.3 thinning. Under weat/ it keeps
    // half of its ppe + 1 records (snow: 125 of 250); a batch under 20 keeps them all.
    #[test]
    fn batched_sheet_emits_one_element_with_its_drawn_population() {
        let mut g = snow_curtain();
        advance(&mut g, 20.0);
        assert_eq!(g.particles.len(), 1);
        assert_eq!(g.particles[0].cloud.len(), 125);
        advance(&mut g, 20.0);
        assert_eq!(g.particles.len(), 2);

        g.weather_container = false;
        advance(&mut g, 20.0);
        assert_eq!(g.particles[2].cloud.len(), 250);

        assert_eq!(batched_draw_count(400, true), 200);
        assert_eq!(batched_draw_count(19, true), 19);
        assert_eq!(batched_draw_count(20, true), 10);
    }

    // Each record is a uniform box draw scaled by the 0x07 radius and axis scales, moving at
    // the 0x02 velocity. Ops 0x02 and 0x08 do not move the element itself.
    #[test]
    fn batched_cloud_is_a_box_moving_at_the_base_velocity() {
        let mut g = snow_curtain();
        g.def.accel = Some([0.0, -0.001, 0.0]);
        advance(&mut g, 20.0);
        let p = g.particles[0].clone();
        let spawn = p.pos;
        let v0 = Vec3::new(-0.012, 0.015, 0.005);
        for s in &p.cloud {
            assert!(s.offset.x.abs() <= 5.0 && s.offset.y.abs() <= 3.0 && s.offset.z.abs() <= 5.0);
            assert_eq!(s.velocity, v0);
        }
        let spread = p
            .cloud
            .iter()
            .map(|s| s.offset.y)
            .fold(0.0f32, |a, y| a.max(y.abs()));
        assert!(spread > 2.0, "the box is filled, not collapsed: {spread}");

        advance(&mut g, 10.0);
        let p = &g.particles[0];
        assert_eq!(p.pos, spawn, "the element stays where it spawned");
        let accel = Vec3::new(0.0, -0.001, 0.0);
        let t = p.age_frames;
        let s = p.cloud[0];
        assert!((s.at(t, accel) - (s.offset + v0 * t + accel * (0.5 * t * t))).length() < 1e-5);
    }

    // The reference snow (weather 12) falls down the screen at every camera yaw, and its sideways
    // lean changes sign between opposite yaws (docs/weather-flake-drift-observations-20261129.json).
    #[test]
    fn sub_particle_drift_falls_down_the_screen_and_leans_with_yaw() {
        let snow = Vec3::new(-0.012, 0.015, 0.005);
        let mut leans = Vec::new();
        for yaw in [-90.0f32, -30.0, 0.0, 30.0, 90.0] {
            let cam = Quat::from_rotation_y(yaw.to_radians()) * Quat::from_rotation_x(-0.2);
            let on_screen = cam.inverse() * view_turned_offset(cam, snow);
            assert!(
                on_screen.y < -0.01,
                "yaw {yaw}: flakes fall down: {on_screen}"
            );
            leans.push(on_screen.x);
        }
        assert!(
            leans[0] * leans[4] < 0.0,
            "opposite yaws lean opposite ways: {leans:?}"
        );
        let turn = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        assert!(
            (turn.inverse() * view_turned_offset(turn, snow) - snow).length() > 1e-3,
            "the drift is not fixed to the screen"
        );
        // A level camera's game view rotation is its own inverse, so turning by it twice leaves
        // the world direction fixed. Camera pitch breaks that symmetry.
        assert!(
            (view_turned_offset(turn, snow) - view_turned_offset(Quat::IDENTITY, snow)).length()
                < 1e-6,
            "a level camera keeps the drift fixed to the world"
        );
        let pitch = Quat::from_rotation_x(-0.2);
        assert!(
            (view_turned_offset(turn * pitch, snow) - view_turned_offset(pitch, snow)).length()
                > 1e-3,
            "a pitched camera does not keep the drift fixed to the world"
        );
    }

    // Beaucedine weat/snow `~1sn`'s authored sub-particle velocity, in game axes.
    const AUTHORED_SNOW_VELOCITY: Vec3 = Vec3::new(-0.012, 0.015, 0.005);

    // The reference view axes in game world axes (x, y down, z) for a camera at `azimuth` (atan2
    // of the forward's game z over x) pitched `pitch` down: right, up and back, with right x up =
    // back. These are the columns of the live r26 VIEW 3x3.
    fn game_view_axes(azimuth: f32, pitch: f32) -> [Vec3; 3] {
        let (sa, ca) = azimuth.sin_cos();
        let (sp, cp) = pitch.sin_cos();
        let right = Vec3::new(sa, 0.0, -ca);
        let up = Vec3::new(sp * ca, -cp, sp * sa);
        [right, up, right.cross(up)]
    }

    // The Bevy camera rotation with the same view axes: each axis with game Y and Z flipped.
    fn camera_from_game_axes([right, up, back]: [Vec3; 3]) -> Quat {
        let flip = Vec3::new(1.0, -1.0, -1.0);
        Quat::from_mat3(&bevy::math::Mat3::from_cols(
            right * flip,
            up * flip,
            back * flip,
        ))
    }

    // The reference camera-space step: the authored vector turned by the inverse view rotation,
    // which puts p.x, p.y and p.z on the view's right, up and back axes, and is then read as a
    // camera-space vector.
    fn reference_camera_space_step(axes: [Vec3; 3], p: Vec3) -> Vec3 {
        axes[0] * p.x + axes[1] * p.y + axes[2] * p.z
    }

    // The screen step (x right, y down) of a point at camera-space `centre` moving by `step`.
    fn projected_step(centre: Vec3, step: Vec3) -> Vec2 {
        let screen = |v: Vec3| Vec2::new(v.x / -v.z, -v.y / -v.z);
        screen(centre + step) - screen(centre)
    }

    // r26 read the default-camera VIEW live (burst snow-y5, row-major Direct3D rows). Kuluu's
    // turned offset, taken back into camera axes, must equal R⁻¹·p for that exact matrix.
    #[test]
    fn view_turned_offset_matches_the_live_reference_view_matrix() {
        let rows = [
            Vec3::new(-0.111465, 0.348902, -0.930511),
            Vec3::new(0.0, -0.936347, -0.351089),
            Vec3::new(-0.993768, -0.0391343, 0.10437),
        ];
        // A row vector times VIEW gives view coordinates, so column j is view axis j.
        let axes = [0, 1, 2].map(|j| Vec3::new(rows[0][j], rows[1][j], rows[2][j]));
        let derived = game_view_axes((-6.4f32).to_radians(), 20.55f32.to_radians());
        for (live, model) in axes.iter().zip(&derived) {
            assert!((*live - *model).length() < 3e-3, "{live} against {model}");
        }
        let cam = camera_from_game_axes(axes);
        let kuluu = cam.inverse() * view_turned_offset(cam, AUTHORED_SNOW_VELOCITY);
        let reference = reference_camera_space_step(axes, AUTHORED_SNOW_VELOCITY);
        assert!(
            (kuluu - reference).length() < 1e-5,
            "{kuluu} against {reference}"
        );
    }

    // With the camera yawed 90 degrees either way at the default pitch, the authored snow step
    // projects down the screen, leaning left at +90 and right at -90, along the inverse-view
    // model's direction.
    #[test]
    fn sub_particle_drift_leans_opposite_ways_at_plus_and_minus_90_degrees() {
        let pitch = 20.55f32.to_radians();
        let centre = Vec3::new(0.0, 0.0, -10.0);
        let mut leans = Vec::new();
        for azimuth in [90.0f32, -90.0] {
            let axes = game_view_axes(azimuth.to_radians(), pitch);
            let cam = camera_from_game_axes(axes);
            let kuluu = projected_step(
                centre,
                cam.inverse() * view_turned_offset(cam, AUTHORED_SNOW_VELOCITY),
            );
            let model = projected_step(
                centre,
                reference_camera_space_step(axes, AUTHORED_SNOW_VELOCITY),
            );
            assert!(
                kuluu.y > 0.0,
                "azimuth {azimuth}: falls down the screen: {kuluu}"
            );
            assert!(
                kuluu.normalize().dot(model.normalize()) > 0.1f32.to_radians().cos(),
                "azimuth {azimuth}: {kuluu} against {model}"
            );
            leans.push(kuluu.x);
        }
        assert!(
            leans[0] < 0.0 && leans[1] > 0.0,
            "left at +90, right at -90: {leans:?}"
        );
    }

    // r26 measured the reference screen step of settled snow at the default pitch and five
    // azimuths: 87.8, 115.9, 118.5, 76.3 and 55.9 degrees (x right, y down; the medians include
    // the depth term away from the image centre). The turned offset must land within 10 degrees.
    #[test]
    fn sub_particle_drift_matches_the_reference_screen_direction_at_five_yaws() {
        let pitch = 20.55f32.to_radians();
        let cases = [
            (-6.4f32, 87.8f32),
            (41.6, 115.9),
            (128.0, 118.5),
            (-145.6, 76.3),
            (-59.2, 55.9),
        ];
        for (azimuth, reference) in cases {
            let cam = camera_from_game_axes(game_view_axes(azimuth.to_radians(), pitch));
            let on_screen = cam.inverse() * view_turned_offset(cam, AUTHORED_SNOW_VELOCITY);
            let measured = (-on_screen.y).atan2(on_screen.x).to_degrees();
            assert!(
                (measured - reference).abs() < 10.0,
                "azimuth {azimuth}: {measured} against {reference}"
            );
        }
    }

    // The element spawns 10 units ahead of the camera and stays there. Its sub-particles are
    // placed again from the current camera every draw (draw VA 0x1003F130), and each draws one
    // quad.
    #[test]
    fn batched_cloud_turns_with_the_camera() {
        let mut g = snow_curtain();
        let mut sim = ParticleSimulator::default();
        sim.generators.push(g);
        sim.set_camera_relative_origins(Vec3::ZERO, Quat::IDENTITY);
        g = sim.generators.pop().unwrap();
        advance(&mut g, 20.0);
        let clock = CelestialClock::default();
        let p = g.particles[0].clone();
        let element = particle_draw(&g, &p, &clock).world;
        assert!(
            (element.z + 10.0).abs() < 5.0 + 1e-3,
            "the element sits about 10 units ahead: {element}"
        );

        let turn = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let ahead = sub_particle_centres(&g, &p, Quat::IDENTITY, element);
        let turned = sub_particle_centres(&g, &p, turn, element);
        let accel = g.def.accel.map_or(Vec3::ZERO, Vec3::from_array);
        for ((a, b), sub) in ahead.iter().zip(&turned).zip(&p.cloud) {
            let authored = sub.at(p.age_frames, accel);
            assert!((*a - element - view_turned_offset(Quat::IDENTITY, authored)).length() < 1e-4);
            assert!((*b - element - view_turned_offset(turn, authored)).length() < 1e-4);
        }

        let mut mesh = empty_mesh();
        rebuild_mesh(
            &g,
            CameraView {
                rot: Quat::IDENTITY,
                pos: Vec3::ZERO,
            },
            &clock,
            &mut mesh,
        );
        assert_eq!(mesh.count_vertices(), 125 * g.template.positions.len());
    }

    // Everything outside weat/ emits its authored count plus retail's closing iteration, and an
    // authored count of 0 still emits the one particle that loop gives it.
    // Partial static read: docs/charts/effects-generator-emission-and-blend.md.
    #[test]
    fn non_weather_emission_counts_are_unscaled() {
        let mut g = live(def(600.0, 1.0, 5), f32::MAX);
        advance(&mut g, 1.0);
        assert_eq!(g.particles.len(), 6);

        let mut g = live(def(600.0, 1.0, 0), f32::MAX);
        advance(&mut g, 1.0);
        assert_eq!(g.particles.len(), 1);
    }

    // Without the sec2 0x06/0x07 spawn spread every drop of a curtain is emitted on one point.
    #[test]
    fn position_variance_spreads_emissions_through_the_sphere() {
        const RADIUS: f32 = 20.0;
        let mut d = def(60.0, 1.0, 199);
        d.init_velocity = [0.0; 3];
        d.position_variance = Some(ffxi_dat::particle_gen::PositionVariance {
            radius_variance: RADIUS,
            base_radius: 0.0,
            axis_scale: [1.0; 3],
            rotation_z: 0.0,
            rotation_y: 0.0,
            offsets_batched_element: false,
        });
        let mut g = live(d, f32::MAX);
        advance(&mut g, 1.0);
        assert_eq!(g.particles.len(), 200);

        let radii: Vec<f32> = g.particles.iter().map(|p| p.pos.length()).collect();
        let max = radii.iter().cloned().fold(0.0, f32::max);
        let centroid = g.particles.iter().map(|p| p.pos).sum::<Vec3>() / g.particles.len() as f32;
        assert!(max > RADIUS * 0.9 && max <= RADIUS, "outer radius {max}");
        assert!(
            radii.iter().filter(|r| **r < RADIUS * 0.5).count() > 20,
            "a constant-radius shell leaves the interior empty"
        );
        assert!(centroid.length() < RADIUS * 0.2, "off-centre: {centroid}");
    }

    // 0x1F SphericalPositionVarianceFull: with a zero tilt the ring lies flat, and the stepped
    // azimuth puts consecutive particles on consecutive steps of the ring (CYyGenerator.cpp
    // CYyGenerator::ElemGenerate case 0x1F — the step indexes the element counter).
    #[test]
    fn spherical_full_stepped_azimuth_walks_the_ring() {
        const STEPS: u32 = 6;
        // Authored count plus retail's closing iteration lands exactly one particle per step.
        // Partial static read: docs/charts/effects-generator-emission-and-blend.md.
        let mut d = def(60.0, 1.0, STEPS - 1);
        d.init_velocity = [0.0; 3];
        d.spherical_full = Some(ffxi_dat::particle_gen::SphericalPositionVarianceFull {
            radius_variance: 0.0,
            base_radius: 2.0,
            axis_scale: [1.0; 3],
            rotation_z: 0.0,
            rotation_y: 0.0,
            tilt: 0.0,
            tilt_variance: 0.0,
            camera_oriented: false,
            azimuth_steps: STEPS,
        });
        let mut g = live(d, f32::MAX);
        advance(&mut g, 1.0);
        assert_eq!(g.particles.len(), STEPS as usize);

        let mut angles: Vec<f32> = g
            .particles
            .iter()
            .map(|p| {
                let (x, z) = (p.pos.x, p.pos.z);
                let mut a = z.atan2(x);
                if a < 0.0 {
                    a += 2.0 * std::f32::consts::PI;
                }
                a
            })
            .collect();
        angles.sort_by(|a, b| a.total_cmp(b));
        let step = 2.0 * std::f32::consts::PI / STEPS as f32;
        for (i, a) in angles.iter().enumerate() {
            let expected = i as f32 * step;
            assert!(
                (a - expected).abs() < 1e-4,
                "step {i} at {a}, expected {expected}"
            );
        }
    }

    // Element N (from 0) takes step (N + 1) mod n: the counter is already past the element when
    // 0x1F reads it (docs/particle-camera-ring-velocity-rotation-billboard-contracts-20261220.md,
    // "Creation 0x1F camera ring").
    #[test]
    fn spherical_full_stepped_azimuth_counts_the_element_before_it_reads() {
        const STEPS: u32 = 4;
        let mut d = def(60.0, 1.0, STEPS - 1);
        d.init_velocity = [0.0; 3];
        d.spherical_full = Some(ffxi_dat::particle_gen::SphericalPositionVarianceFull {
            radius_variance: 0.0,
            base_radius: 2.0,
            axis_scale: [1.0; 3],
            rotation_z: 0.0,
            rotation_y: 0.0,
            tilt: 0.0,
            tilt_variance: 0.0,
            camera_oriented: false,
            azimuth_steps: STEPS,
        });
        let mut g = live(d, f32::MAX);
        advance(&mut g, 1.0);
        assert_eq!(g.particles.len(), STEPS as usize);
        for (element, p) in g.particles.iter().enumerate() {
            let step = (element as u32 + 1) % STEPS;
            let azimuth = std::f32::consts::TAU * step as f32 / STEPS as f32 - std::f32::consts::PI;
            let expected = Vec3::new(2.0 * azimuth.cos(), 0.0, -2.0 * azimuth.sin());
            assert!(
                p.pos.distance(expected) < 1e-4,
                "element {element}: {} != {expected}",
                p.pos
            );
        }
    }

    // Model 2175's gln2 and ghp4 put four elements at radius 1.6 with rotation_y PI/4: one
    // on each diagonal, at exactly the base radius because the block has no radius variance.
    #[test]
    fn spherical_full_outer_rotation_turns_the_ring_onto_the_diagonals() {
        const STEPS: u32 = 4;
        const RADIUS: f32 = 1.6;
        let mut d = def(60.0, 1.0, STEPS - 1);
        d.init_velocity = [0.0; 3];
        d.spherical_full = Some(ffxi_dat::particle_gen::SphericalPositionVarianceFull {
            radius_variance: 0.0,
            base_radius: RADIUS,
            axis_scale: [1.0; 3],
            rotation_z: 0.0,
            rotation_y: std::f32::consts::FRAC_PI_4,
            tilt: 0.0,
            tilt_variance: 0.0,
            camera_oriented: false,
            azimuth_steps: STEPS,
        });
        let mut g = live(d, f32::MAX);
        advance(&mut g, 1.0);
        assert_eq!(g.particles.len(), STEPS as usize);
        for p in &g.particles {
            let (x, z) = (p.pos.x, p.pos.z);
            assert!(
                (x.hypot(z) - RADIUS).abs() < 1e-4,
                "every element sits on the base radius: {x} {z}"
            );
            assert!(
                (x.abs() - z.abs()).abs() < 1e-4,
                "every element sits on a diagonal: {x} {z}"
            );
        }
    }

    /// The camera flag authors the ring in the camera's frame: the same flat ring that a
    /// non-oriented block puts on the x/z axes rides the camera's rotation instead.
    #[test]
    fn spherical_full_camera_oriented_ring_follows_the_camera() {
        let ring = |camera_oriented: bool| {
            let mut d = def(60.0, 1.0, 2);
            d.init_velocity = [0.0; 3];
            d.spherical_full = Some(ffxi_dat::particle_gen::SphericalPositionVarianceFull {
                radius_variance: 0.0,
                base_radius: 2.0,
                axis_scale: [1.0; 3],
                rotation_z: 0.0,
                rotation_y: 0.0,
                tilt: 0.0,
                tilt_variance: 0.0,
                camera_oriented,
                azimuth_steps: 2,
            });
            let mut g = live(d, f32::MAX);
            g.cam_view = Quat::from_axis_angle(Vec3::Y, std::f32::consts::FRAC_PI_2);
            advance(&mut g, 1.0);
            g.particles
                .iter()
                .map(|p| (p.pos.x, p.pos.z))
                .collect::<Vec<_>>()
        };

        let free = ring(false);
        for (x, z) in &free {
            assert!(
                z.abs() < 1e-5,
                "the un-oriented ring stays on the x axis: {x} {z}"
            );
        }

        let oriented = ring(true);
        for (x, z) in &oriented {
            assert!(
                x.abs() < 1e-5,
                "the camera ring moves off the x axis: {x} {z}"
            );
        }
        assert!(
            oriented[0].1 < 0.0 && oriented[1].1 > 0.0,
            "the ring spans the z axis"
        );
    }

    #[test]
    fn a_new_generator_takes_the_camera_turn_before_its_first_emission() {
        let mut d = def(60.0, 1.0, 2);
        d.init_velocity = [0.0; 3];
        d.spherical_full = Some(ffxi_dat::particle_gen::SphericalPositionVarianceFull {
            radius_variance: 0.0,
            base_radius: 2.0,
            axis_scale: [1.0; 3],
            rotation_z: 0.0,
            rotation_y: 0.0,
            tilt: 0.0,
            tilt_variance: 0.0,
            camera_oriented: true,
            azimuth_steps: 2,
        });
        let mut sim = ParticleSimulator {
            camera_rot: Some(Quat::from_axis_angle(Vec3::Y, std::f32::consts::FRAC_PI_2)),
            ..Default::default()
        };
        sim.generators.push(live(d, f32::MAX));
        advance_simulator(&mut sim, 1.0);
        let particles = &sim.generators[0].particles;
        assert!(!particles.is_empty());
        for p in particles {
            assert!(p.pos.x.abs() < 1e-5, "{}", p.pos);
        }
    }

    // The camera flag lays the ring out against the camera in the world, so the attach frame's
    // rotation, which every other element offset passes through, must not turn it.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn camera_oriented_ring_ignores_the_attach_frame_rotation() {
        const RING_STEPS: u32 = 2;
        let ring = |frame_rot: Quat| {
            let mut d = def(ROUTINE_FPS, 1.0, RING_STEPS);
            d.init_velocity = [0.0; 3];
            d.spherical_full = Some(ffxi_dat::particle_gen::SphericalPositionVarianceFull {
                radius_variance: 0.0,
                base_radius: 1.0,
                axis_scale: [1.0; 3],
                rotation_z: 0.0,
                rotation_y: 0.0,
                tilt: 0.0,
                tilt_variance: 0.0,
                camera_oriented: true,
                azimuth_steps: RING_STEPS,
            });
            let mut g = live(d, f32::MAX);
            g.vel_basis = WORLD_PARTICLE_VEL_BASIS;
            g.frame_rot = frame_rot;
            g.cam_view = Quat::from_axis_angle(Vec3::Y, std::f32::consts::FRAC_PI_2);
            advance(&mut g, 1.0);
            let clock = CelestialClock::default();
            g.particles
                .iter()
                .map(|p| particle_draw(&g, p, &clock).world)
                .collect::<Vec<_>>()
        };
        let unturned = ring(Quat::IDENTITY);
        let turned = ring(Quat::from_rotation_y(CASTER_FACING));
        assert!(!unturned.is_empty());
        for (a, b) in unturned.iter().zip(&turned) {
            assert!(
                a.distance(*b) < FRAME_TOLERANCE,
                "the camera ring must not turn with the frame: {unturned:?} vs {turned:?}"
            );
        }
    }

    // ffxi_particle.wesl runs retail's fixed-function tables per stage with D3D8 saturation
    // after every op; this mirror reproduces that math in Rust so the canonical values are
    // pinned without a GPU. The WGSL is the source of truth — keep the two in lockstep.
    // The tables match the static read in
    // docs/particle-mesh-stage-tables-observations-20261129.json.
    mod stage_chain {
        use super::*;

        const STAGE_MODULATE_2X: f32 = 2.0;
        const STAGE_MODULATE_4X: f32 = 4.0;

        fn retail_stages(
            path: D3mDrawPath,
            ignore_texture_alpha: bool,
            d: Vec4,
            texel: Vec4,
            f: Vec4,
        ) -> [f32; 4] {
            let d = d.min(Vec4::ONE);
            let (s0_rgb, s0_a) = match path {
                D3mDrawPath::D3m => (
                    Vec3::new(
                        (STAGE_MODULATE_2X * d.x * texel.x).min(1.0),
                        (STAGE_MODULATE_2X * d.y * texel.y).min(1.0),
                        (STAGE_MODULATE_2X * d.z * texel.z).min(1.0),
                    ),
                    if ignore_texture_alpha {
                        d.w
                    } else {
                        (STAGE_MODULATE_2X * d.w * texel.w).min(1.0)
                    },
                ),
                D3mDrawPath::Mmb => (
                    if ignore_texture_alpha {
                        Vec3::new(d.x * texel.x, d.y * texel.y, d.z * texel.z)
                    } else {
                        Vec3::new(texel.x * f.x, texel.y * f.y, texel.z * f.z)
                    },
                    if ignore_texture_alpha {
                        d.w
                    } else {
                        (STAGE_MODULATE_2X * f.w * texel.w).min(1.0)
                    },
                ),
                D3mDrawPath::D3mUntextured | D3mDrawPath::MmbUntextured => {
                    (Vec3::new(d.x, d.y, d.z), d.w)
                }
            };
            let (rgb_gain, arg) = match path {
                D3mDrawPath::Mmb => (STAGE_MODULATE_4X, if ignore_texture_alpha { f } else { d }),
                _ => (STAGE_MODULATE_2X, f),
            };
            [
                (rgb_gain * s0_rgb.x * arg.x).min(1.0),
                (rgb_gain * s0_rgb.y * arg.y).min(1.0),
                (rgb_gain * s0_rgb.z * arg.z).min(1.0),
                (STAGE_MODULATE_4X * s0_a * arg.w).min(1.0),
            ]
        }

        // The shader's srgb_to_linear: stored bytes are sRGB, the view target is linear.
        fn srgb_to_linear(c: f32) -> f32 {
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        }

        // The textureless D3m table at blend byte 0x44: one stage, MODULATE2X on both lanes.
        fn retail_untextured_alpha_2x(d: Vec4, f: Vec4) -> [f32; 4] {
            let d = d.min(Vec4::ONE);
            [
                (STAGE_MODULATE_2X * d.x * f.x).min(1.0),
                (STAGE_MODULATE_2X * d.y * f.y).min(1.0),
                (STAGE_MODULATE_2X * d.z * f.z).min(1.0),
                (STAGE_MODULATE_2X * d.w * f.w).min(1.0),
            ]
        }

        // The textured D3m table at blend byte 0x49: colour is the white TFACTOR whatever the
        // diffuse or texel, alpha is MODULATE4X(MODULATE2X(D, T), F).
        fn retail_dest_color(d: Vec4, texel: Vec4, f: Vec4) -> [f32; 4] {
            let d = d.min(Vec4::ONE);
            let s0_a = (STAGE_MODULATE_2X * d.w * texel.w).min(1.0);
            [1.0, 1.0, 1.0, (STAGE_MODULATE_4X * s0_a * f.w).min(1.0)]
        }

        // NonZeroTwoTSS: rgb = 4*D*T*F, alpha = 8*D.a*T.a*F.a below saturation. A template
        // colour of 0.25 is a D3m byte-64 vertex — stage 0's MODULATE2X already folded in by
        // the /128 normalise.
        #[test]
        fn d3m_textured_default_reaches_the_retail_totals() {
            let out = retail_stages(
                D3mDrawPath::D3m,
                false,
                Vec4::splat(0.25),
                Vec4::ONE,
                Vec4::splat(0.25),
            );
            assert_eq!(out[..3], [4.0 * 0.25 * 1.0 * 0.25; 3]);
            assert!((out[3] - 8.0 * 0.25 * 1.0 * 0.25).abs() < 1e-6);
        }

        // NonZeroOneTSS (renderStateFlags 0x1000): stage 0's alpha is SELECTARG1(D.a) — no
        // texture alpha, no doubling — so with a full-alpha texel the TwoTSS table doubles
        // the vertex alpha and OneTSS halves the total; rgb untouched.
        #[test]
        fn d3m_ignoring_texture_alpha_halves_the_alpha_total() {
            let texel = Vec4::new(1.0, 1.0, 1.0, 1.0);
            let two = retail_stages(
                D3mDrawPath::D3m,
                false,
                Vec4::splat(0.25),
                texel,
                Vec4::splat(0.25),
            );
            let one = retail_stages(
                D3mDrawPath::D3m,
                true,
                Vec4::splat(0.25),
                texel,
                Vec4::splat(0.25),
            );
            assert_eq!(one[..3], two[..3]);
            assert!((one[3] - two[3] / 2.0).abs() < 1e-6);
        }

        #[test]
        fn sprite_sheet_vertex_bytes_enter_stages_once() {
            const SPRITE_COLOR_PINNED_BYTE: u8 = 128;
            let sheet = ParticleSpriteSheet {
                category: String::new(),
                id: String::new(),
                frames: vec![ffxi_dat::sprite_sheet::SpriteFrame {
                    positions: vec![[0.0; 3]],
                    uvs: vec![[0.0; 2]],
                    colors: vec![[SPRITE_COLOR_PINNED_BYTE; 4]],
                }],
            };
            let diffuse = sprite_sheet_templates(&sheet)[0].colors[0];
            let normalized = f32::from(SPRITE_COLOR_PINNED_BYTE) / f32::from(u8::MAX);
            assert_eq!(diffuse, Vec4::splat(normalized));
            let output = retail_stages(
                D3mDrawPath::D3m,
                false,
                diffuse,
                Vec4::splat(0.25),
                Vec4::splat(0.25),
            );
            assert_eq!(output[..3], [normalized / STAGE_MODULATE_4X; 3]);
            assert_eq!(output[3], normalized / STAGE_MODULATE_2X);
        }

        // D3D saturates each stage on its own: a byte-255 vertex (stored 2.0 at /128) clips to
        // 1.0 before the texel multiply, so stage 1 starts from the clamped value.
        #[test]
        fn d3m_stage_zero_saturates_before_the_texel_and_factor() {
            let out = retail_stages(
                D3mDrawPath::D3m,
                false,
                Vec4::splat(u8::MAX as f32 / ffxi_dat::d3m::VERTEX_COLOR_DIVISOR),
                Vec4::ONE,
                Vec4::new(1.0, 1.0, 1.0, 0.15),
            );
            assert_eq!(out[..3], [1.0; 3]);
            assert!((out[3] - STAGE_MODULATE_4X * 0.15).abs() < 1e-6);
        }

        // ZeroOneTSS: a textureless D3m submesh is one stage against TFACTOR. An identity
        // (byte-128) vertex stores as 1.0 at /128, so under an identity raw factor the rgb
        // saturates to retail's full — the PS2 "0x80 = 1.0" convention expressed in stages.
        // The stage ops match the static read in
        // docs/particle-mesh-stage-tables-observations-20261129.json.
        #[test]
        fn d3m_untextured_identity_vertex_reaches_full() {
            let stored = 0x80 as f32 / ffxi_dat::d3m::VERTEX_COLOR_DIVISOR;
            let factor = 0x80 as f32 / u8::MAX as f32;
            let out = retail_stages(
                D3mDrawPath::D3mUntextured,
                false,
                Vec4::splat(stored),
                Vec4::ONE,
                Vec4::splat(factor),
            );
            // The unsaturated products run past 1.0; D3D clamps at the stage boundary.
            assert!((out[0] - (STAGE_MODULATE_2X * stored * factor).min(1.0)).abs() < 1e-6);
            assert_eq!(out[0], 1.0, "byte-128 vertex under byte-128 factor is full");
            assert!((out[3] - (STAGE_MODULATE_4X * stored * factor).min(1.0)).abs() < 1e-6);
        }

        // The Leviathan arrival band draw: raw byte 0x80 vertices, TFACTOR 6086848e and a texture
        // that did not resolve. The textured table saturates; the untextured one is a faint veil.
        #[test]
        fn an_unresolved_texture_reads_as_white_through_the_textured_table() {
            let d = Vec4::splat(128.0 / 255.0);
            let f = Vec4::new(134.0, 132.0, 142.0, 96.0) / 255.0;
            let band = retail_stages(D3mDrawPath::D3m, false, d, Vec4::ONE, f);
            assert_eq!(band, [1.0; 4]);
            let veil = retail_untextured_alpha_2x(d, f);
            assert!(veil[..3].iter().all(|c| *c < 0.57), "{veil:?}");
            assert!(veil[3] < 0.38, "{veil:?}");
        }

        // At blend byte 0x44 a textureless D3m drops stage 0 alpha to MODULATE2X: alpha is
        // 2 x Da x Fa, half the shared table. Colour keeps MODULATE2X.
        #[test]
        fn d3m_untextured_at_blend_44_halves_the_alpha_gain() {
            let d = Vec4::splat(0.25);
            let f = Vec4::splat(0.5);
            let shared = retail_stages(D3mDrawPath::D3mUntextured, false, d, Vec4::ONE, f);
            let half = retail_untextured_alpha_2x(d, f);
            assert_eq!(half[..3], shared[..3]);
            assert!((half[3] - STAGE_MODULATE_2X * 0.25 * 0.5).abs() < 1e-6);
            assert!((shared[3] - 2.0 * half[3]).abs() < 1e-6);
            let mut def = def(1.0, 1.0, 1);
            def.blend_byte = D3M_BLEND_BYTE_44;
            assert!(d3m_untextured_alpha_2x(&def, D3mDrawPath::D3mUntextured));
            assert!(!d3m_untextured_alpha_2x(&def, D3mDrawPath::D3m));
            assert!(!d3m_untextured_alpha_2x(&def, D3mDrawPath::MmbUntextured));
            def.blend_byte = 0x03;
            assert!(!d3m_untextured_alpha_2x(&def, D3mDrawPath::D3mUntextured));
        }

        // The Shisai Kaboku stick skm1 draws raw/255 vertex colours up to 0x43 with TFACTOR
        // 0x808080 at blend byte 0x44. The reference blends the stored stage result, so the
        // shader must linearise that result before the linear target.
        #[test]
        fn d3m_untextured_stick_linearises_the_stored_stage_result() {
            let vertex = 0x43 as f32 / u8::MAX as f32;
            let factor = 0x80 as f32 / u8::MAX as f32;
            let staged = retail_untextured_alpha_2x(
                Vec4::new(vertex, vertex, vertex, 1.0),
                Vec4::new(factor, factor, factor, 1.0),
            );
            assert!((staged[0] - 0.264).abs() < 0.002, "{staged:?}");
            let linear = srgb_to_linear(staged[0]);
            assert!((linear - 0.056).abs() < 0.004, "{linear}");
            assert!(
                linear < staged[0] / 2.0,
                "stored-byte result is not linear light"
            );
        }

        // Both textureless D3m tables take the stored-byte linearise branch in the shader.
        #[test]
        fn d3m_untextured_tables_linearise_in_the_shader() {
            let compact = include_str!("ffxi_particle.wesl")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            assert!(compact.contains(
                "let untextured_d3m = data.params.w == PATH_D3M_UNTEXTURED || data.params.w == PATH_D3M_UNTEXTURED_ALPHA_2X;"
            ));
            assert!(compact.contains(
                "var linearise = data.params.w == PATH_MMB_UNTEXTURED || untextured_d3m || stored_stage;"
            ));
            assert!(compact.contains(
                "if (linearise) { core = vec4<f32>(srgb_to_linear(core.rgb), core.a); }"
            ));
        }

        // The Reisenjima sun glow sun1 is a textureless zone D3m drawn as a sky layer. The
        // reference draw log shows vertex rgb 0x80 into MODULATE2X with TFACTOR 58,40,30,
        // alpha 84, and SRCALPHA / ONE adds about 38,26,20 stored bytes at the mesh centre.
        // Kuluu's zone-load vertex byte is 0x40 / 128, so the stage output equals TFACTOR.
        // The sky-layer sum must take that stored output: its linear value adds about a
        // fifth as much, which left the sky near the sun short of 255.
        #[test]
        fn sky_layer_sun_glow_adds_its_stored_stage_output() {
            let vertex = 0x40 as f32 / 128.0;
            let f = Vec4::new(58.0, 40.0, 30.0, 84.0) / 255.0;
            let staged = retail_stages(
                D3mDrawPath::D3mUntextured,
                false,
                Vec4::splat(vertex),
                Vec4::ONE,
                f,
            );
            for (lane, want) in staged.iter().zip([f.x, f.y, f.z]) {
                assert!((lane - want).abs() < 1e-6, "{staged:?}");
            }
            let added: Vec<f32> = staged[..3].iter().map(|c| c * staged[3] * 255.0).collect();
            for (got, want) in added.iter().zip([38.2, 26.4, 19.8]) {
                assert!((got - want).abs() < 0.5, "{added:?}");
            }
            assert!(srgb_to_linear(staged[0]) * staged[3] * 255.0 < added[0] / 4.0);

            let compact = include_str!("ffxi_particle.wesl")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            assert!(compact.contains(
                "if (linearise) { layer_rgb = encode_srgb(clamp(color.rgb, vec3<f32>(0.0), vec3<f32>(1.0))); }"
            ));
            assert!(compact.contains("return sky_layer_add(sky, ray, layer_rgb, color.a);"));
        }

        // At blend byte 0x49 a textured D3m keeps the default table's alpha (8 x Da x Ta x Fa)
        // but draws white, even with the ignore-texture-alpha bit set. Only the textured D3m
        // path takes it.
        #[test]
        fn d3m_textured_at_blend_49_draws_white_with_the_default_alpha() {
            let d = Vec4::new(0.1, 0.2, 0.3, 0.25);
            let texel = Vec4::new(0.9, 0.5, 0.2, 0.5);
            let f = Vec4::new(0.4, 0.6, 0.8, 0.5);
            let out = retail_dest_color(d, texel, f);
            let default = retail_stages(D3mDrawPath::D3m, false, d, texel, f);
            assert_eq!(out[..3], [1.0; 3]);
            assert!((out[3] - default[3]).abs() < 1e-6);
            assert!((out[3] - 8.0 * 0.25 * 0.5 * 0.5).abs() < 1e-6);
            let mut def = def(1.0, 1.0, 1);
            def.blend_byte = D3M_BLEND_BYTE_49;
            assert!(d3m_dest_color_blend(&def, D3mDrawPath::D3m));
            for path in [
                D3mDrawPath::Mmb,
                D3mDrawPath::D3mUntextured,
                D3mDrawPath::MmbUntextured,
            ] {
                assert!(!d3m_dest_color_blend(&def, path));
            }
            def.blend_byte = D3M_BLEND_BYTE_44;
            assert!(!d3m_dest_color_blend(&def, D3mDrawPath::D3m));
        }

        // DoD3mDraw untextured: MMB colours are raw byte/255 (no upload doubling), so the same
        // identity inputs land at half the D3m brightness — 0.504 rgb, saturated alpha.
        #[test]
        fn mmb_untextured_runs_the_raw_byte_tables() {
            let identity = 0x80 as f32 / u8::MAX as f32;
            let out = retail_stages(
                D3mDrawPath::MmbUntextured,
                false,
                Vec4::splat(identity),
                Vec4::ONE,
                Vec4::splat(identity),
            );
            assert!((out[0] - STAGE_MODULATE_2X * identity * identity).abs() < 1e-6);
            assert_eq!(out[3], 1.0, "alpha saturates: 4 * (128/255)^2 > 1");
        }

        // DoD3mDraw textured: with a full-alpha/full-colour texel the a4-clear ordering
        // (stage 0 MODULATE(T,TFACTOR), stage 1 MODULATE4X(CURRENT, DIFFUSE)) lands on the
        // same total as T*D*F — the doubling lives at stage 1 only.
        #[test]
        fn mmb_textured_doubles_only_at_stage_one() {
            let out = retail_stages(
                D3mDrawPath::Mmb,
                false,
                Vec4::splat(0.5),
                Vec4::ONE,
                Vec4::splat(0.25),
            );
            assert!((out[0] - STAGE_MODULATE_4X * 0.5 * 1.0 * 0.25).abs() < 1e-6);
        }

        // DoD3mDraw a4-clear alpha lane: MODULATE2X(TEXTURE, TFACTOR) at stage 0 — the factor,
        // not the vertex alpha — then MODULATE4X(CURRENT, DIFFUSE).
        #[test]
        fn mmb_a4_clear_alpha_takes_the_factor_at_stage_zero() {
            let out = retail_stages(
                D3mDrawPath::Mmb,
                false,
                Vec4::new(1.0, 1.0, 1.0, 0.5),
                Vec4::new(1.0, 1.0, 1.0, 0.5),
                Vec4::new(1.0, 1.0, 1.0, 0.25),
            );
            let s0a = (STAGE_MODULATE_2X * 0.25 * 0.5).min(1.0);
            assert!((out[3] - (STAGE_MODULATE_4X * s0a * 0.5).min(1.0)).abs() < 1e-6);
        }

        // CMoD3mElem.cpp CMoD3mElem::DoMMBDraw — DoMMBDraw forces the ignore-texture-alpha table at blend byte
        // 0x64; CMoD3m::Draw has no such override.
        #[test]
        fn blend_byte_64_forces_the_one_tss_table_on_the_mmb_path_only() {
            let mut d = def(1.0, 1.0, 1);
            d.blend_byte = D3M_MMB_FORCE_IGNORE_TEXTURE_ALPHA_BLEND_BYTE;
            assert!(ignores_texture_alpha(&d, D3mDrawPath::Mmb));
            assert!(!ignores_texture_alpha(&d, D3mDrawPath::D3m));
            d.blend_byte = 0x03;
            assert!(!ignores_texture_alpha(&d, D3mDrawPath::Mmb));
            d.ignore_texture_alpha = true;
            assert!(ignores_texture_alpha(&d, D3mDrawPath::D3m));
        }

        // Riverne's warp layers gr02 and gr05 are weighted meshes with the setup bit set.
        #[test]
        fn a_weighted_mesh_keeps_its_texture_alpha_despite_the_setup_bit() {
            let mut d = def(1.0, 1.0, 1);
            d.ignore_texture_alpha = true;
            d.mesh_kind = ParticleMeshKind::WeightedMesh;
            assert!(!ignores_texture_alpha(&d, D3mDrawPath::D3m));
            d.mesh_kind = ParticleMeshKind::StaticMesh;
            assert!(ignores_texture_alpha(&d, D3mDrawPath::D3m));
        }

        // CMoD3m.cpp — blend byte 0x44 only, and only on the CMoD3m::Draw path.
        #[test]
        fn tfactor_alpha_promotes_at_half_only_for_blend_byte_44() {
            let promote = |byte: u8, path: D3mDrawPath, a: f32| {
                let mut d = def(1.0, 1.0, 1);
                d.blend_byte = byte;
                tfactor_alpha(&d, path, a)
            };
            let just_under = 0x7E as f32 / u8::MAX as f32;
            let at_threshold = 0x7F as f32 / u8::MAX as f32;
            assert_eq!(promote(0x44, D3mDrawPath::D3m, at_threshold), 1.0);
            assert_eq!(promote(0x44, D3mDrawPath::D3m, just_under), just_under);
            assert_eq!(promote(0x44, D3mDrawPath::Mmb, at_threshold), at_threshold);
            assert_eq!(promote(0x03, D3mDrawPath::D3m, at_threshold), at_threshold);
            let promote_byte = D3M_BLEND_BYTE_44;
            assert_eq!(
                promote(promote_byte, D3mDrawPath::D3mUntextured, at_threshold),
                D3M_TFACTOR_PROMOTED,
                "CMoD3m::Draw promotes ahead of its texture branch"
            );
            assert_eq!(
                promote(promote_byte, D3mDrawPath::MmbUntextured, at_threshold),
                at_threshold,
                "DoMMBDraw carries no promotion, textured or not"
            );
            let full = 0x80 as f32 / u8::MAX as f32;
            for kind in [
                ParticleMeshKind::WeightedMesh,
                ParticleMeshKind::SpriteSheet,
            ] {
                let mut unpromoted = def(1.0, 1.0, 1);
                unpromoted.blend_byte = promote_byte;
                unpromoted.mesh_kind = kind;
                assert_eq!(
                    tfactor_alpha(&unpromoted, D3mDrawPath::D3m, full),
                    full,
                    "{kind:?} writes TEXTUREFACTOR unchanged"
                );
            }
        }

        // The mesh carries D (template colour, COLOR) and F (per-particle factor, TANGENT
        // slot) as separate attributes — the shader runs the table against both.
        fn mesh_colors_and_factors(g: &LiveGenerator) -> (Vec<[f32; 4]>, Vec<[f32; 4]>) {
            let mut mesh = empty_mesh();
            // Authored fixed-function factors are the subject here — pin a neutral wash lift
            // (the default carries the box's slider seed, which multiplies this D3m path).
            let clock = CelestialClock {
                wash_alpha_lift: 1.0,
                ..CelestialClock::default()
            };
            rebuild_mesh(g, view(Quat::IDENTITY), &clock, &mut mesh);
            let colors = match mesh.attribute(Mesh::ATTRIBUTE_COLOR) {
                Some(bevy::mesh::VertexAttributeValues::Float32x4(v)) => v.clone(),
                _ => panic!("expected Float32x4 vertex colours"),
            };
            let factors = match mesh.attribute(Mesh::ATTRIBUTE_TANGENT) {
                Some(bevy::mesh::VertexAttributeValues::Float32x4(v)) => v.clone(),
                _ => panic!("expected Float32x4 particle factors"),
            };
            (colors, factors)
        }

        // One particle at half life; a trackless generator holds its authored init_color[3]
        // (1.0 here) as F.a for the whole element life — retail has no life-based fade.
        // Static read: docs/particle-camera-ring-velocity-rotation-billboard-contracts-20261220.md.
        fn half_life_gen(blend: ffxi_dat::particle_gen::ParticleBlend, byte: u8) -> LiveGenerator {
            let mut d = def(100.0, 1.0, 1);
            d.blend = blend;
            d.blend_byte = byte;
            d.init_color = [1.0, 1.0, 1.0, 1.0];
            let mut g = live(d, 100.0);
            set_template_color(&mut g, Vec3::ONE.extend(0.5));
            g.particles.push(Particle {
                birth_order: 0,
                pos: Vec3::ZERO,
                spawn_pos: Vec3::ZERO,
                spawn_origin: Vec3::ZERO,
                vel: Vec3::ZERO,
                age_frames: 50.0,
                life_frames: 100.0,
                ended: false,
                rgb: Vec3::ONE,
                color_transform: None,
                unlit_rgb: None,
                copied_alpha: None,
                scale: Vec2::ONE,
                rotation_seed: Vec3::ZERO,
                scale_seed: Vec2::ONE,
                scale_vel: Vec2::ZERO,
                scale_z: 1.0,
                scale_z_seed: 1.0,
                scale_z_vel: 0.0,
                rotation: Vec3::ZERO,
                spin: Vec3::ZERO,
                rel_vel: Vec3::ZERO,
                motion: None,
                bank: Default::default(),
                occlusion_alpha: None,
                osc: None,
                id: 0,
                child_gens: Vec::new(),
                lingering: false,
                pending_child_factories: Vec::new(),
                cloud: Vec::new(),
                uv: Vec2::ZERO,
                uv_seed: Vec2::ZERO,
                birth: None,
            });
            g
        }

        // The template colour reaches the mesh verbatim as D; the stage gains live in the
        // shader, so nothing is folded into the attribute here.
        #[test]
        fn blended_particle_carries_the_template_colour_verbatim() {
            let mut g = half_life_gen(ffxi_dat::particle_gen::ParticleBlend::Blend, 0x03);
            set_template_color(&mut g, Vec3::splat(0.25).extend(0.5));
            let (colors, _) = mesh_colors_and_factors(&g);
            for c in &colors {
                assert_eq!(*c, [0.25, 0.25, 0.25, 0.5]);
            }
        }

        // The factor attribute carries the authored init_color (F.a = 1.0 here, held constant
        // over life — retail has no life fade), and the template's vertex alpha stays its own
        // value in COLOR; the shader's MODULATE4X does the combining.
        // Static read: docs/particle-camera-ring-velocity-rotation-billboard-contracts-20261220.md.
        #[test]
        fn blended_particle_factor_carries_the_authored_alpha() {
            let mut g = half_life_gen(ffxi_dat::particle_gen::ParticleBlend::Blend, 0x03);
            set_template_color(&mut g, Vec3::ONE.extend(0.25));
            let (colors, factors) = mesh_colors_and_factors(&g);
            for c in &colors {
                assert_eq!(c[3], 0.25);
            }
            for f in &factors {
                assert_eq!(f[3], 1.0);
            }
        }

        // The 0x44 promotion lifts F.a from its raw byte value to full before the stage math.
        #[test]
        fn blend_byte_44_promotes_the_particle_alpha() {
            let mut g = half_life_gen(ffxi_dat::particle_gen::ParticleBlend::Blend, 0x44);
            // The authored alpha (retail's constant field_F8.a) the promotion acts on.
            // Static read:
            // docs/particle-camera-ring-velocity-rotation-billboard-contracts-20261220.md.
            g.def.init_color[3] = 0.5;
            set_template_color(&mut g, Vec3::ONE.extend(0.125));
            let (_, promoted) = mesh_colors_and_factors(&g);
            g.def.blend_byte = 0x03;
            let (_, unpromoted) = mesh_colors_and_factors(&g);
            assert_eq!(promoted[0][3], 1.0, "byte >= 0x7F promotes to full");
            assert!(
                (unpromoted[0][3] - expected_factor_alpha(0.5)).abs() < 1e-6,
                "raw byte/255 stays raw"
            );
        }

        // An additive element hands its alpha to the blend state as src alpha instead of
        // pre-multiplying it into rgb, so the shader's premultiply applies it to the colour
        // stage 1 already saturated — retail's order. The factor is the authored 0x16 value,
        // held constant mid-life (CMoElem.cpp VirtOt1: no life-based fade).
        // Stage tables, static read: docs/particle-mesh-stage-tables-observations-20261129.json.
        #[test]
        fn additive_particle_carries_the_authored_alpha_as_src_alpha() {
            let mut g = half_life_gen(ffxi_dat::particle_gen::ParticleBlend::Additive, 0x48);
            set_template_color(&mut g, Vec3::splat(0.25).extend(0.5));
            let (colors, factors) = mesh_colors_and_factors(&g);
            for c in &colors {
                assert_eq!(*c, [0.25, 0.25, 0.25, 0.5]);
            }
            for f in &factors {
                assert_eq!(f[3], 1.0);
            }
        }

        // The home point's `sil` curtain (ROM/3/25.DAT) authors its plume as a per-vertex
        // white -> purple -> black ramp up each strip. Folding the colour once per particle
        // instead of keeping it per vertex drew the whole strip at the first vertex's white,
        // which is what made the rising streaks read as lit rectangles with no purple and no
        // fade-out at the top. The mesh carries the gradient verbatim; the shader applies the
        // table against it per fragment.
        #[test]
        fn a_template_colour_gradient_survives_into_the_mesh() {
            const WHITE: Vec4 = Vec4::ONE;
            const PURPLE: Vec4 = Vec4::new(0.26, 0.25, 0.49, 1.0);
            const BLACK: Vec4 = Vec4::new(0.0, 0.0, 0.0, 1.0);

            let mut g = half_life_gen(ffxi_dat::particle_gen::ParticleBlend::Additive, 0x48);
            g.template.colors = vec![WHITE, PURPLE, BLACK];

            let (drawn, _) = mesh_colors_and_factors(&g);
            assert_eq!(drawn.len(), 3, "one colour per template vertex");
            assert_eq!(drawn[0], WHITE.to_array());
            assert_eq!(drawn[1], PURPLE.to_array());
            assert_eq!(
                drawn[2],
                BLACK.to_array(),
                "the black end adds nothing, so an additive plume fades out"
            );
        }

        // Retail applies no life-based fade: VirtOt1 scales field_F8's alpha by field_138 *
        // field_134. ElemIdle sets field_138 to 1.0; field_134 starts at 1.0 and only a show/hide
        // switch writes it
        // (docs/particle-camera-ring-velocity-rotation-billboard-contracts-20261220.md), so a
        // trackless additive spray holds its
        // authored brightness to end of life.
        #[test]
        fn additive_brightness_holds_the_authored_alpha_to_end_of_life() {
            let mut g = half_life_gen(ffxi_dat::particle_gen::ParticleBlend::Additive, 0x48);
            g.particles[0].age_frames = 90.0;
            let (_, factors) = mesh_colors_and_factors(&g);
            assert_eq!(factors[0][3], 1.0, "no life fade: the authored alpha holds");
        }
    }

    // The Home Point crystal `bnd0`: 0x0B (0, -0.0157, 0) with the sec3 0x05 updater turns the
    // particle by that much every 60 Hz frame; the rate alone must not
    // (research/xim ParticleGeneratorParser.kt RotationUpdater).
    #[test]
    fn spin_integrates_only_with_the_rotation_updater() {
        const YAW_PER_FRAME: f32 = -0.0157;
        let mut d = def(120.0, 1.0, 1);
        d.camera_billboard = false;
        d.continuous = true;
        d.init_rotation = [0.0, 0.5, 0.0];
        d.rotation_velocity = Some([0.0, YAW_PER_FRAME, 0.0]);
        d.rotation_updater = true;
        let mut g = live(d, 1000.0);
        g.orientation = particle_orientation(&g.def);
        advance(&mut g, 1.0);
        assert_eq!(g.particles.len(), 1);
        assert_eq!(
            g.particles[0].rotation,
            Vec3::new(0.0, 0.5, 0.0),
            "born at the 0x09 seed"
        );
        advance(&mut g, 10.0);
        let yaw = g.particles[0].rotation.y;
        assert!((yaw - (0.5 + 10.0 * YAW_PER_FRAME)).abs() < 1e-5, "{yaw}");

        let mut still = g.def;
        still.rotation_updater = false;
        let mut g = live(still, 1000.0);
        advance(&mut g, 1.0);
        advance(&mut g, 10.0);
        assert_eq!(g.particles[0].rotation, Vec3::new(0.0, 0.5, 0.0));
    }

    // 0x0C VelocityVarianceSetup (rotation): every emitted particle draws a uniform [-v, v]
    // offset per axis on top of the 0x0B spin rate (research/xim ParticleInitializers.kt
    // VelocityVarianceSetup — the allocationOffset binds it to the rotation transform; retail
    // adds frand(bounds) to the transform's velocity, static read in
    // docs/reference-citation-effects-particle2-contracts.json). The burst is
    // held (stopped) so the 10-frame tick ages only the original eight, not the re-emissions it
    // would otherwise add behind them.
    #[test]
    fn rotation_velocity_variance_spreads_the_spin_per_particle() {
        let mut d = def(120.0, 1.0, 7);
        d.camera_billboard = false;
        d.rotation_velocity = Some([0.0, 0.01, 0.0]);
        d.rotation_velocity_variance = Some([0.0, 0.005, 0.0]);
        d.rotation_updater = true;
        let mut g = live(d, 1000.0);
        advance(&mut g, 1.0);
        assert_eq!(g.particles.len(), 8, "one burst of eight");
        g.stopped = true;
        advance(&mut g, 10.0);
        let mut yaws = Vec::new();
        for p in &g.particles {
            let yaw = p.rotation.y;
            yaws.push(yaw);
            assert!(
                (0.05f32 - 1e-6..=0.15f32 + 1e-6).contains(&yaw),
                "spin out of band: {yaw}"
            );
        }
        assert!(
            yaws.windows(2).any(|w| w[0] != w[1]),
            "the variance must differ between particles: {yaws:?}"
        );

        let mut no_updater = d;
        no_updater.rotation_updater = false;
        let mut g = live(no_updater, 1000.0);
        advance(&mut g, 1.0);
        advance(&mut g, 10.0);
        for p in &g.particles {
            assert_eq!(p.rotation, Vec3::ZERO, "no rotation updater, no spin");
        }
    }

    // 0x13 VelocityVarianceSetup (scale): every emitted particle draws a uniform [-v, v]
    // offset per axis on top of the 0x12 scale velocity (research/xim
    // ParticleInitializers.kt VelocityVarianceSetup — the allocationOffset binds it to the
    // scale transform; retail adds frand(bounds) to the transform's velocity, static read in
    // docs/reference-citation-effects-particle2-contracts.json). The burst is held (stopped) so the
    // 10-frame tick ages only the
    // original eight, not the re-emissions it would otherwise add behind them.
    #[test]
    fn scale_velocity_variance_spreads_the_rate_per_particle() {
        let mut d = def(120.0, 1.0, 7);
        d.scale_velocity = Some([0.0, 0.01, 0.0]);
        d.scale_velocity_variance = Some([0.0, 0.005, 0.0]);
        d.scale_updater = true;
        let mut g = live(d, 1000.0);
        advance(&mut g, 1.0);
        assert_eq!(g.particles.len(), 8, "one burst of eight");
        g.stopped = true;
        advance(&mut g, 10.0);
        let mut scales = Vec::new();
        for p in &g.particles {
            scales.push(p.scale.y);
            assert!(
                (0.15f32 - 1e-6..=0.25f32 + 1e-6).contains(&p.scale.y),
                "scale out of band: {}",
                p.scale.y
            );
        }
        assert!(
            scales.windows(2).any(|w| w[0] != w[1]),
            "the variance must differ between particles: {scales:?}"
        );

        let mut no_updater = d;
        no_updater.scale_updater = false;
        let mut g = live(no_updater, 1000.0);
        advance(&mut g, 1.0);
        advance(&mut g, 10.0);
        for p in &g.particles {
            assert_eq!(p.scale.y, 0.1, "no scale updater, no growth");
        }
    }

    // 0x11 SingleScaleVarianceInitializer: every emitted particle draws one [0, v) offset
    // shared by the scale axes, on top of the 0x0F base (research/xim ParticleInitializers.kt
    // — scale += posRand(v); retail's ElemGenerate case 0x11 adds a single ufrand to x, y, z).
    // Contract observed (static): docs/reference-citation-effects-particle2-contracts.json.
    #[test]
    fn single_scale_variance_spreads_the_scale_per_particle() {
        let mut d = def(120.0, 1.0, 7);
        d.single_scale_variance = Some(0.05);
        let mut g = live(d, 1000.0);
        advance(&mut g, 1.0);
        assert_eq!(g.particles.len(), 8, "one burst of eight");
        let mut scales = Vec::new();
        for p in &g.particles {
            scales.push(p.scale.x);
            assert!(
                (0.1f32..=0.15f32 + 1e-6).contains(&p.scale.x),
                "scale out of band: {}",
                p.scale.x
            );
            assert_eq!(p.scale.x, p.scale.y, "one draw feeds both axes");
        }
        assert!(
            scales.windows(2).any(|w| w[0] != w[1]),
            "the variance must differ between particles: {scales:?}"
        );
    }

    // 0x10 ScaleVarianceInitializer: each scale axis draws its own [0, v) offset on top of
    // the 0x0F base, so the axes decorrelate (CYyGenerator.cpp
    // CYyGenerator::ElemGenerate case 0x10 — field_EC.x/y/z += ufrand(payload)).
    #[test]
    fn scale_variance_spreads_each_axis_independently() {
        let mut d = def(120.0, 1.0, 15);
        d.scale_variance = Some([0.2, 0.1, 0.0]);
        let mut g = live(d, 1000.0);
        advance(&mut g, 1.0);
        assert_eq!(g.particles.len(), 16, "one burst of sixteen");
        for p in &g.particles {
            assert!(
                (0.1f32..=0.3f32 + 1e-6).contains(&p.scale.x),
                "x scale out of band: {}",
                p.scale.x
            );
            assert!(
                (0.1f32..=0.2f32 + 1e-6).contains(&p.scale.y),
                "y scale out of band: {}",
                p.scale.y
            );
        }
        assert!(
            g.particles
                .iter()
                .any(|p| (p.scale.x - 0.1) / 0.2 != (p.scale.y - 0.1) / 0.1),
            "the axis draws must be independent"
        );
    }

    #[test]
    fn transform_acceleration_does_not_translate_particles() {
        let mut d = def(120.0, 1.0, 1);
        d.init_velocity = [0.0; 3];
        d.rotation_velocity = Some([0.0; 3]);
        d.scale_velocity = Some([0.0; 3]);
        d.rotation_updater = true;
        d.scale_updater = true;
        d.rotation_accel = Some([0.0, 0.0, 0.01]);
        d.scale_accel = Some([0.01, 0.0, 0.0]);
        let mut g = live(d, 1000.0);
        advance(&mut g, 1.0);
        g.stopped = true;
        let initial = g.particles[0].pos;
        advance(&mut g, 1.0);
        advance(&mut g, 1.0);
        let p = &g.particles[0];
        assert_eq!(p.pos, initial);
        assert!((p.rotation.z - 0.01).abs() < 1e-6);
        assert!((p.scale.x - 0.11).abs() < 1e-6);
    }

    // 0x12 ScaleVelocitySetup: the sec3 0x08 ScaleUpdater adds the per-axis rate every frame
    // (research/xim ParticleUpdaters.kt — scale += velocity × elapsedFrames); a rate without
    // the updater stays inert, and the track seed keeps the spawn-time scale. The burst is
    // held (stopped) so the 10-frame tick ages only the original eight, not the re-emissions it
    // would otherwise add behind them.
    #[test]
    fn scale_velocity_grows_the_scale_per_frame() {
        let mut d = def(120.0, 1.0, 7);
        d.scale_velocity = Some([0.0, 0.01, 0.0]);
        d.scale_updater = true;
        let mut g = live(d, 1000.0);
        advance(&mut g, 1.0);
        assert_eq!(g.particles.len(), 8, "one burst of eight");
        g.stopped = true;
        advance(&mut g, 10.0);
        for p in &g.particles {
            assert_eq!(p.scale.x, 0.1, "no x rate, no x growth");
            let sy = p.scale.y;
            assert!((sy - 0.2).abs() < 1e-5, "10 frames at 0.01: {sy}");
            assert_eq!(p.scale_seed, Vec2::new(0.1, 0.1), "the seed stays at spawn");
        }

        let mut no_updater = d;
        no_updater.scale_updater = false;
        let mut g = live(no_updater, 1000.0);
        advance(&mut g, 1.0);
        advance(&mut g, 10.0);
        for p in &g.particles {
            assert_eq!(p.scale, Vec2::new(0.1, 0.1), "no scale updater, no growth");
        }
    }

    // Zone bm05 dark smoke (Attohwa): life 240 with variance 90. The reference keeps elements
    // for 240..329 frames, so the free-running emission draws the variance as the ordinary
    // path does (kuluu-next-fk50.146).
    #[test]
    fn free_running_emission_draws_life_variance() {
        let mut d = def(240.0, 1.0, 0);
        d.life_variance_frames = 90;
        d.scale_velocity = Some([0.0023, 0.0023, 0.0]);
        d.scale_updater = true;
        let mut g = live(d, 100_000.0);
        let mut lives = std::collections::BTreeSet::new();
        for _ in 0..600 {
            advance(&mut g, 1.0);
            for p in &g.particles {
                lives.insert(p.life_frames.round() as i32);
            }
        }
        assert!(lives.iter().all(|l| (240..=329).contains(l)), "{lives:?}");
        assert!(lives.len() > 40, "life is spread over the range: {lives:?}");
        let oldest = g
            .particles
            .iter()
            .max_by(|a, b| a.age_frames.total_cmp(&b.age_frames))
            .unwrap();
        assert!(
            oldest.age_frames > 240.0,
            "an element outlives the base life"
        );
        let grown = oldest.scale.x - oldest.scale_seed.x;
        assert!((grown - 0.0023 * oldest.age_frames).abs() < 1e-3, "{grown}");
    }

    fn assert_life_spread(g: &LiveGenerator, base: f32, variance: f32) {
        let lives: std::collections::BTreeSet<i32> = g
            .particles
            .iter()
            .map(|p| p.life_frames.round() as i32)
            .collect();
        let (low, high) = (base as i32, (base + variance) as i32 - 1);
        assert!(lives.iter().all(|l| (low..=high).contains(l)), "{lives:?}");
        assert!(lives.len() > 10, "life is spread over the range: {lives:?}");
    }

    // The zero-time burst draws the same life variance as the free-running emission.
    #[test]
    fn zero_time_burst_draws_life_variance() {
        let mut d = def(240.0, 1.0, 99);
        d.life_variance_frames = 90;
        let mut g = live(d, 0.0);
        advance(&mut g, 1.0);
        assert_eq!(g.particles.len(), 100);
        assert_life_spread(&g, 240.0, 90.0);
    }

    // A continuous generator's same-tick replacement draws the life variance.
    #[test]
    fn continuous_re_emit_draws_life_variance() {
        let mut d = def(5.0, 1.0, 0);
        d.life_variance_frames = 30;
        d.continuous = true;
        let mut g = live(d, 1000.0);
        let mut lives = std::collections::BTreeSet::new();
        for _ in 0..400 {
            advance(&mut g, 6.0);
            for p in &g.particles {
                lives.insert(p.life_frames.round() as i32);
            }
        }
        assert!(lives.iter().all(|l| (5..=34).contains(l)), "{lives:?}");
        assert!(lives.len() > 10, "{lives:?}");
    }

    // A hand-off replacement draws the life variance for each element it creates.
    #[test]
    fn hand_off_emission_draws_life_variance() {
        let mut d = def(240.0, 1.0, 0);
        d.life_variance_frames = 90;
        let mut g = live(d, 1000.0);
        let mut replaced = live(def(60.0, 1.0, 0), 0.0);
        emit(&mut replaced, 60.0);
        let element = AnchorState::handed_off(&replaced, &replaced.particles[0]);
        g.hand_off_anchors = vec![element; 100];
        advance(&mut g, 1.0);
        assert_eq!(g.particles.len(), 100);
        assert_life_spread(&g, 240.0, 90.0);
    }

    // A linked child's birth at each parent element draws the life variance.
    #[test]
    fn immediate_parent_birth_draws_life_variance() {
        let mut parent = live(def(ROUTINE_FPS, ROUTINE_FPS, 99), 0.0);
        parent.entity = Entity::from_bits(1);
        let mut d = def(240.0, ROUTINE_FPS, 0);
        d.life_variance_frames = 90;
        let mut child = live(d, 0.0);
        child.entity = Entity::from_bits(2);
        child.immediate_parent = Some(parent.entity);
        child.stopped = true;
        let mut sim = ParticleSimulator {
            generators: vec![child, parent],
            ..default()
        };
        advance_simulator(&mut sim, 1.0);
        assert_eq!(sim.generators[0].particles.len(), 100);
        assert_life_spread(&sim.generators[0], 240.0, 90.0);
    }

    // CYyGenerator.cpp CYyGenerator::ElemDie case 5 — a relife generator keeps its element past
    // its life, so the spin accumulated over the first cycle survives into the next instead of
    // snapping back to the seed with a fresh particle.
    #[test]
    fn relife_keeps_the_particle_and_its_accumulated_rotation() {
        let mut d = def(120.0, 1.0, 1);
        d.camera_billboard = false;
        d.continuous = true;
        d.rotation_velocity = Some([0.0, 0.01, 0.0]);
        d.rotation_updater = true;
        d.relife_on_expiry = true;
        let mut g = live(d, 1000.0);
        g.auto_run = true;
        advance(&mut g, 1.0);
        for _ in 0..30 {
            advance(&mut g, 5.0);
        }
        assert_eq!(g.particles.len(), 1, "one element, never re-emitted");
        let p = &g.particles[0];
        assert!(p.age_frames < p.life_frames, "life was reset, not run out");
        assert!(
            (p.rotation.y - 1.5).abs() < 1e-4,
            "150 frames of spin: {}",
            p.rotation.y
        );

        let mut mortal = g.def;
        mortal.relife_on_expiry = false;
        let mut g = live(mortal, 1000.0);
        g.auto_run = true;
        advance(&mut g, 1.0);
        for _ in 0..30 {
            advance(&mut g, 5.0);
        }
        assert_eq!(g.particles.len(), 1);
        assert!(
            g.particles[0].rotation.y < 1.0,
            "the re-emitted particle restarted its spin"
        );
    }

    /// A turning particle changes the built mesh, so the rebuild key has to follow its
    /// rotation.
    #[test]
    fn rotation_changes_the_mesh_key() {
        let mut d = def(120.0, 1.0, 1);
        d.camera_billboard = false;
        d.continuous = true;
        d.rotation_velocity = Some([0.0, 0.1, 0.0]);
        d.rotation_updater = true;
        let mut g = live(d, 1000.0);
        g.orientation = particle_orientation(&g.def);
        advance(&mut g, 1.0);
        let cam = CameraView {
            rot: Quat::IDENTITY,
            pos: Vec3::ZERO,
        };
        let clock = CelestialClock::default();
        let before = mesh_key(&g, cam, &clock);
        advance(&mut g, 1.0);
        let after = mesh_key(&g, cam, &clock);
        assert!(needs_rebuild(&before, &after));
    }

    #[test]
    fn mesh_is_never_zero_length() {
        // Bevy's MeshAllocator errors on a zero-length vertex buffer, so an
        // empty generator (fresh spawn / between emit windows) must still
        // upload a non-empty mesh. Covers empty_mesh() and the empty rebuild.
        let count = |m: &Mesh| m.count_vertices();
        assert!(
            count(&empty_mesh()) > 0,
            "empty_mesh must not be zero-length"
        );

        let g = live(def(2.0, 1.0, 1), 3.0);
        assert!(g.particles.is_empty());
        let mut mesh = empty_mesh();
        rebuild_mesh(
            &g,
            view(Quat::IDENTITY),
            &CelestialClock::default(),
            &mut mesh,
        );
        assert!(count(&mesh) > 0, "empty rebuild must not be zero-length");
    }

    // The reference 0x2E distance adds the linked resource's bounding radius after the
    // element scale (docs/port-water-draw-observations-20261129.json): an element 10 units
    // away with a 3-4-5 half extent at scale 1 fades as one 15 units away.
    #[test]
    fn draw_distance_adds_the_scaled_bounding_radius() {
        let mut d = def(120.0, 1.0, 1);
        d.camera_billboard = false;
        d.continuous = true;
        d.draw_distance_near = Some(10.0);
        d.draw_distance_far = Some(20.0);
        let mut g = live(d, 1000.0);
        advance(&mut g, 1.0);
        let draw = particle_draw(&g, &g.particles[0], &CelestialClock::default());
        let at = |g: &LiveGenerator, x: f32| {
            draw_distance_alpha(g, &draw, Vec3::new(x, 0.0, 0.0), Vec3::ZERO)
        };
        assert_eq!(at(&g, 10.0), 1.0);
        g.bounds_half_extent = Vec3::new(3.0, 0.0, 4.0) / draw.scale.extend(1.0);
        assert!((at(&g, 10.0) - 0.5).abs() < 1e-5);
        assert_eq!(at(&g, 15.0), 0.0);

        // An actor model fit scales the drawn mesh, so it scales the radius too.
        g.bounds_half_extent /= 2.0;
        g.model_fit = Vec3::splat(2.0);
        let fitted = particle_draw(&g, &g.particles[0], &CelestialClock::default());
        assert!((draw_distance_radius(&g, &fitted) - 5.0).abs() < 1e-5);
    }

    // DAT 332 (Port San d'Oria) sea ripple sheets: the reference fade fit a 28.79 radius per
    // unit scale, the half-diagonal of the sea MMB header bounds.
    #[test]
    fn real_dat_port_sea_sheet_radius_is_the_mmb_half_diagonal() {
        let Some(assets) = retail_assets(332) else {
            return;
        };
        let def = assets.particle_defs.get(b"sea1").expect("t_sa ships sea1");
        let mmb = assets.mmbs.get(&def.mesh_id).expect("sea1 links an MMB");
        let radius = Vec3::from_array(mmb.bounds_half_extent).length();
        assert!((radius - 28.79).abs() < 0.01, "radius {radius}");
    }

    // A lamp glow with the kill flag (file 693 sb01: 10 to 40, finite life) and the same element
    // without it, at one camera distance inside `far` and one beyond.
    #[test]
    fn distance_kill_flag_ends_only_elements_beyond_far() {
        const FAR: f32 = 40.0;
        let clock = CelestialClock::default();
        let make = |kill: bool| {
            let mut d = def(120.0, 1.0, 1);
            d.draw_distance_near = Some(10.0);
            d.draw_distance_far = Some(FAR);
            d.draw_distance_kill = kill;
            let mut g = live(d, 0.0);
            g.child_factories.push(child_factory(true));
            emit(&mut g, 120.0);
            g.stopped = true;
            g
        };
        let step = |g: &mut LiveGenerator, distance: f32| {
            let at = particle_world(g, &g.particles[0]);
            end_elements_beyond_far(g, at + Vec3::X * distance, &clock);
            advance(g, 1.0);
        };

        let mut g = make(true);
        step(&mut g, FAR - 1.0);
        assert_eq!(g.particles.len(), 1, "inside far the element stays");
        assert!(g.pending_expiry_spawns.is_empty());
        step(&mut g, FAR + 1.0);
        assert!(g.particles.is_empty(), "beyond far the next update ends it");
        assert_eq!(g.pending_expiry_spawns.len(), 1, "sec4 runs");

        let mut g = make(false);
        step(&mut g, FAR + 1.0);
        assert_eq!(g.particles.len(), 1, "without the flag it only fades out");
        assert!(g.pending_expiry_spawns.is_empty());
    }

    // The Kazham window glow br00 carries the flag on a life-0 element, which never ages.
    #[test]
    fn distance_kill_flag_leaves_a_singleton_standing() {
        let mut d = def(0.0, 1.0, 1);
        d.draw_distance_near = Some(30.0);
        d.draw_distance_far = Some(40.0);
        d.draw_distance_kill = true;
        let mut g = live(d, 0.0);
        emit(&mut g, f32::INFINITY);
        g.stopped = true;
        let at = particle_world(&g, &g.particles[0]);
        end_elements_beyond_far(&mut g, at + Vec3::X * 100.0, &CelestialClock::default());
        advance(&mut g, 1.0);
        assert_eq!(g.particles.len(), 1);
    }

    // sec3 0x2E DrawDistanceUpdater: the element's alpha fades linearly from full at `near`
    // to zero at `far` by camera distance and is culled beyond (research/XIClient/src/
    // XIClient/source/World/Generator/CYyGenerator.cpp CYyGenerator::ElemIdle case 0x2E;
    // research/xim ParticleUpdaters.kt DrawDistanceUpdater).
    #[test]
    fn draw_distance_fades_alpha_and_culls_beyond_far() {
        let make = |near: Option<f32>, far: Option<f32>| -> LiveGenerator {
            let mut d = def(120.0, 1.0, 1);
            d.camera_billboard = false;
            d.continuous = true;
            d.draw_distance_near = near;
            d.draw_distance_far = far;
            let mut g = live(d, 1000.0);
            advance(&mut g, 1.0);
            assert_eq!(g.particles.len(), 1);
            g
        };
        let clock = CelestialClock::default();
        let cam = view(Quat::IDENTITY);
        let alphas = |g: &LiveGenerator| -> Vec<f32> {
            use bevy::mesh::VertexAttributeValues;
            let mut mesh = empty_mesh();
            rebuild_mesh(g, cam, &clock, &mut mesh);
            match mesh.attribute(Mesh::ATTRIBUTE_TANGENT) {
                Some(VertexAttributeValues::Float32x4(v)) => v.iter().map(|c| c[3]).collect(),
                _ => panic!("rebuilt mesh has f32x4 factors"),
            }
        };

        // Inside `near` the fade is 1.0: identical to a generator without the updater.
        let mut plain = make(None, None);
        plain.origin = Vec3::new(5.0, 0.0, 0.0);
        let mut faded = make(Some(10.0), Some(20.0));
        faded.origin = Vec3::new(5.0, 0.0, 0.0);
        assert_eq!(alphas(&plain), alphas(&faded));

        // Mid-band: the fade is (far - dist) / (far - near) = 0.5.
        plain.origin = Vec3::new(15.0, 0.0, 0.0);
        faded.origin = Vec3::new(15.0, 0.0, 0.0);
        let full = alphas(&plain);
        let half = alphas(&faded);
        assert!(
            full.iter().all(|a| *a > 0.0),
            "the plain generator draws at mid-band"
        );
        for (f, h) in full.iter().zip(half.iter()) {
            assert!((h - f * 0.5).abs() < 1e-6, "mid-band fade: {f} vs {h}");
        }

        // Beyond `far` the element is culled from the draw list: only the hidden primitive.
        faded.origin = Vec3::new(30.0, 0.0, 0.0);
        let mut mesh = empty_mesh();
        rebuild_mesh(&faded, cam, &clock, &mut mesh);
        assert_eq!(mesh.count_vertices(), HIDDEN_PRIMITIVE_VERTS);
    }

    // sec2 0x21..0x23 + sec3 0x0F..0x11: each frame the position channel becomes the spawn
    // value plus the track sample, with key 0 read as 0.
    #[test]
    fn position_tracks_offset_the_spawn_value() {
        const SPAWN_X: f32 = -480.0;
        let make = |track: Option<ffxi_dat::particle_gen::KeyFrameTrack>| -> LiveGenerator {
            let mut d = def(120.0, 1.0, 1);
            d.camera_billboard = false;
            d.continuous = true;
            let mut g = live(d, 1000.0);
            g.setup_position = Vec3::X * SPAWN_X;
            g.tracks.position_x = track;
            advance(&mut g, 1.0);
            assert_eq!(g.particles.len(), 1);
            // Pin the element at half life: progress is what the track samples.
            g.particles[0].age_frames = g.particles[0].life_frames * 0.5;
            g
        };
        let cam = view(Quat::IDENTITY);
        let x_at = |g: &LiveGenerator| rebuilt(g, cam).0[0].x;

        // No track: the channel keeps its spawn value.
        assert_eq!(x_at(&make(None)), SPAWN_X);

        // Track (99 -> 5): key 0 reads as 0, so at half life the offset is 2.5.
        let g = make(Some(ffxi_dat::particle_gen::KeyFrameTrack {
            curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
            points: vec![(0.0, 99.0), (1.0, 5.0)],
        }));
        assert!((x_at(&g) - (SPAWN_X + 2.5)).abs() < 1e-3);
    }

    // dwfc.5.13 acceptance: spawn 1.0 with keys (0, 0), (1, 2) gives 1.0 at p = 0 and 3.0 at
    // p = 1; a nonzero key-0 value is ignored; no track keeps the spawn value.
    #[test]
    fn position_track_adds_to_spawn_and_ignores_key_zero() {
        let make = |track: Option<KeyFrameTrack>| -> LiveGenerator {
            let mut d = def(120.0, 1.0, 1);
            d.camera_billboard = false;
            d.continuous = true;
            let mut g = live(d, 1000.0);
            g.setup_position = Vec3::new(1.0, 0.0, 0.0);
            g.tracks.position_x = track;
            advance(&mut g, 1.0);
            assert_eq!(g.particles.len(), 1);
            g
        };
        let cam = view(Quat::IDENTITY);
        let x_at = |g: &mut LiveGenerator, progress: f32| {
            g.particles[0].age_frames = g.particles[0].life_frames * progress;
            rebuilt(g, cam).0[0].x
        };
        let mut g = make(Some(KeyFrameTrack {
            curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
            points: vec![(0.0, 99.0), (1.0, 2.0)],
        }));
        assert!((x_at(&mut g, 0.0) - 1.0).abs() < 1e-4);
        assert!((x_at(&mut g, 1.0) - 3.0).abs() < 1e-4);
        let mut plain = make(None);
        assert!((x_at(&mut plain, 0.5) - 1.0).abs() < 1e-4);
    }

    #[test]
    fn velocity_dampener_decays_the_velocity() {
        let make = |dampen: Option<f32>| -> LiveGenerator {
            let mut d = def(100.0, 1.0, 1);
            d.continuous = true;
            d.init_velocity = [1.0, 0.0, 0.0];
            d.velocity_dampener = dampen.map(|v| [v, 0.0]);
            let mut g = live(d, 1000.0);
            advance(&mut g, 1.0);
            assert_eq!(g.particles.len(), 1);
            g.stopped = true;
            for _ in 0..3 {
                advance(&mut g, 1.0);
            }
            g
        };
        // No dampener: three unit steps.
        let plain = make(None);
        assert!((plain.particles[0].pos.x - 3.0).abs() < 1e-6);
        let damped = make(Some(0.5));
        const DAMPED_DISPLACEMENT: f32 = 1.0 + 0.5 + 0.25;
        const DAMPED_VELOCITY: f32 = 0.125;
        assert!((damped.particles[0].pos.x - DAMPED_DISPLACEMENT).abs() < 1e-6);
        assert!((damped.particles[0].vel.x - DAMPED_VELOCITY).abs() < 1e-6);
    }

    // sec2 0x69 + sec3 0x44: the bound track overrides the authored base factor per frame —
    // a constant-1.0 track disables the decay entirely (research/xim ParticleUpdaters.kt
    // VelocityDampener getDampeningFactor).
    #[test]
    fn dampening_factor_track_overrides_the_base() {
        let mut d = def(100.0, 1.0, 1);
        d.continuous = true;
        d.init_velocity = [1.0, 0.0, 0.0];
        d.velocity_dampener = Some([0.5, 0.0]);
        d.dampening_factor_applier = true;
        let mut g = live(d, 1000.0);
        g.tracks.dampening_factor = Some(ffxi_dat::particle_gen::KeyFrameTrack {
            curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
            points: vec![(0.0, 1.0), (1.0, 1.0)],
        });
        advance(&mut g, 1.0);
        assert_eq!(g.particles.len(), 1);
        g.stopped = true;
        for _ in 0..3 {
            advance(&mut g, 1.0);
        }
        assert!((g.particles[0].pos.x - 3.0).abs() < 1e-6);
    }

    // sec3 0x26 VelocityRotator (docs/particle-rotator-reflection-static-research-20261202.md
    // section A): one fixed matrix Rx(f2)·Ry(f1)·Rz(f0) in the DAT frame per update. The
    // helper runs `frames` updates of 2 sixtieths (30 FPS) and returns the final velocity.
    fn rotated(amount: [f32; 3], vel: Vec3, actor_local: bool, updates: usize) -> Vec3 {
        let mut d = def(100.0, 1.0, 1);
        d.continuous = true;
        d.init_velocity = vel.to_array();
        d.velocity_rotator = Some(amount);
        let mut g = live(d, 1000.0);
        g.actor_local = actor_local;
        g.vel_basis = if actor_local {
            Vec3::ONE
        } else {
            WORLD_PARTICLE_VEL_BASIS
        };
        advance(&mut g, 2.0);
        g.stopped = true;
        for _ in 0..updates {
            advance(&mut g, 2.0);
        }
        // Report in the DAT frame.
        g.particles[0].vel * g.vel_basis
    }

    #[test]
    fn velocity_rotator_turns_about_each_dat_axis() {
        let q = std::f32::consts::FRAC_PI_2;
        for actor_local in [false, true] {
            // f0 about DAT Z: +x to +y.
            let v = rotated([q, 0.0, 0.0], Vec3::X, actor_local, 1);
            assert!((v - Vec3::Y).length() < 1e-5, "z {actor_local} {v}");
            // f1 about DAT Y: +z to +x.
            let v = rotated([0.0, q, 0.0], Vec3::Z, actor_local, 1);
            assert!((v - Vec3::X).length() < 1e-5, "y {actor_local} {v}");
            // f2 about DAT X: +y to +z.
            let v = rotated([0.0, 0.0, q], Vec3::Y, actor_local, 1);
            assert!((v - Vec3::Z).length() < 1e-5, "x {actor_local} {v}");
        }
    }

    #[test]
    fn velocity_rotator_repeats_the_fixed_matrix() {
        let amount = [0.3, 0.2, 0.1];
        let one =
            Mat3::from_rotation_x(0.1) * Mat3::from_rotation_y(0.2) * Mat3::from_rotation_z(0.3);
        let expected = one * one * one * Vec3::new(1.0, 2.0, 3.0);
        let v = rotated(amount, Vec3::new(1.0, 2.0, 3.0), true, 3);
        assert!((v - expected).length() < 1e-4, "{v} vs {expected}");
        // One Euler rotation of 3x the angles is a different turn.
        let euler = Mat3::from_rotation_x(0.3)
            * Mat3::from_rotation_y(0.6)
            * Mat3::from_rotation_z(0.9)
            * Vec3::new(1.0, 2.0, 3.0);
        assert!((v - euler).length() > 1e-2);
    }

    #[test]
    fn velocity_rotator_runs_after_the_position_step_and_accel() {
        let mut d = def(100.0, 1.0, 1);
        d.continuous = true;
        d.init_velocity = [1.0, 0.0, 0.0];
        d.position_updater = true;
        d.velocity_rotator = Some([std::f32::consts::FRAC_PI_2, 0.0, 0.0]);
        let mut g = live(d, 1000.0);
        g.actor_local = true;
        g.vel_basis = Vec3::ONE;
        advance(&mut g, 2.0);
        g.stopped = true;
        let before = g.particles[0].pos;
        advance(&mut g, 2.0);
        let p = &g.particles[0];
        // The step used the pre-turn +x velocity; the velocity is +y afterwards.
        assert!(((p.pos - before) - Vec3::new(2.0, 0.0, 0.0)).length() < 1e-5);
        assert!((p.vel - Vec3::Y).length() < 1e-5);
    }

    #[test]
    fn velocity_rotator_ice_spikes_turns_eight_degrees_per_30fps_frame() {
        let eight = 8.0_f32.to_radians();
        let v = rotated([0.0, eight, 0.0], Vec3::Z, true, 1);
        let angle = v.angle_between(Vec3::Z).to_degrees();
        assert!((angle - 8.0).abs() < 1e-3, "{angle}");
    }

    // ROM/0/0.DAT eis3/ge31 is the mote Stone throws from the caster: a constant colour, a scale
    // that track ke32 raises from 0 towards 0.45, and a sec3 0x26 turn about DAT x that curls it
    // back onto that axis. The radii are the reference's at these ages
    // (docs/atomos-douz-stone-cause-specs-implement-8d80-w5-20261223.json).
    #[test]
    fn eis3_ge31_motes_keep_their_colour_and_curl_back() {
        const GE31_COLOR: [f32; 4] = [91.0 / 255.0, 56.0 / 255.0, 67.0 / 255.0, 128.0 / 255.0];
        const FINAL_SCALE: f32 = 0.45;
        // Sixtieths of a second per 30 FPS update.
        const UPDATE_FRAMES: f32 = 2.0;
        const AXIAL_PER_FRAME: f32 = 0.004;
        const AGE_RADIUS: [(f32, f32); 5] = [
            (8.0, 0.1563),
            (20.0, 0.3419),
            (32.0, 0.4171),
            (44.0, 0.3577),
            (56.0, 0.1829),
        ];
        let Some(assets) = retail_global_effect_assets() else {
            return;
        };
        let Some(def) = assets
            .particle_defs_by_dir
            .get(&(*b"eis3", *b"ge31"))
            .copied()
        else {
            eprintln!("skipping: this install has no eis3/ge31");
            return;
        };
        for (channel, expected) in def.init_color.iter().zip(GE31_COLOR) {
            assert!((channel - expected).abs() < 1e-6, "{:?}", def.init_color);
        }
        let mut g = live_scheduled(def, def.max_life_frames, &assets);
        g.tracks = GeneratorTracks::resolve(&def, *b"eis3", &assets, None);
        assert!(g.tracks.color.iter().all(Option::is_none));
        assert!(g.tracks.alpha.is_none());

        emit(&mut g, def.max_life_frames);
        g.stopped = true;
        let clock = ParticleSimulator::default().clock;
        let origin = g.particles[0].pos;
        let scale = |g: &LiveGenerator| particle_draw(g, &g.particles[0], &clock).scale.x;
        let mut previous_scale = scale(&g);
        assert!(previous_scale < 0.05, "spawn scale {previous_scale}");
        for (age, radius) in AGE_RADIUS {
            while g.particles[0].age_frames < age {
                advance(&mut g, UPDATE_FRAMES);
            }
            let p = &g.particles[0];
            assert_eq!(p.age_frames, age);
            let offset = (p.pos - origin) * g.vel_basis;
            let off_axis = Vec2::new(offset.y, offset.z).length();
            assert!(
                (off_axis - radius).abs() < 0.002,
                "age {age}: radius {off_axis}"
            );
            assert!(
                (offset.x - AXIAL_PER_FRAME * age).abs() < 0.002,
                "age {age}: axial {}",
                offset.x
            );
            let now = scale(&g);
            assert!(
                now > previous_scale && now < FINAL_SCALE,
                "age {age}: scale {now}"
            );
            previous_scale = now;
        }
    }

    // A continuous one-element generator with sec3 0x2F, its element born on the first update.
    fn turning_velocity(mut d: ParticleGeneratorDef) -> LiveGenerator {
        d.continuous = true;
        d.init_velocity = [3.0, 4.0, 0.0];
        d.init_rotation = [0.3, 0.5, 0.7];
        d.velocity_rotation_updater = true;
        let mut g = live(d, 1000.0);
        g.vel_basis = WORLD_PARTICLE_VEL_BASIS;
        advance(&mut g, 1.0);
        g.stopped = true;
        g
    }

    // sec3 0x2F points the velocity along the element's drawn local +X and keeps its length.
    #[test]
    fn velocity_rotation_updater_points_the_velocity_along_local_x() {
        let mut g = turning_velocity(def(100.0, 1.0, 0));
        advance(&mut g, 1.0);
        let p = &g.particles[0];
        let want = particle_rotation(p, &g.def) * Vec3::X * g.vel_basis;
        assert!((p.vel.length() - 5.0).abs() < 1e-5, "{}", p.vel);
        assert!(p.vel.normalize().distance(want) < 1e-5, "{}", p.vel);
    }

    // The sec3 0x02 step runs before 0x2F, so the first update keeps the authored direction.
    #[test]
    fn velocity_rotation_updater_turns_the_path_from_the_next_update() {
        let mut g = turning_velocity(def(100.0, 1.0, 0));
        let born = g.particles[0].pos;
        let authored = g.particles[0].vel;
        advance(&mut g, 1.0);
        let first = g.particles[0].pos;
        assert!(first.distance(born + authored) < 1e-5, "{first}");
        advance(&mut g, 1.0);
        let step = g.particles[0].pos - first;
        let want = particle_rotation(&g.particles[0], &g.def) * Vec3::X * g.vel_basis * 5.0;
        assert!(step.distance(want) < 1e-5, "{step}");
    }

    // sec2 0x31 RandomVelocitySetup: the base velocity is replaced by one [-v, v) draw shared
    // by all three axes (FFXiMain.dll reference-november handler 0x100517f4).
    #[test]
    fn random_velocity_replaces_the_base() {
        let make = |bound: Option<f32>| -> LiveGenerator {
            let mut d = def(100.0, 1.0, 1);
            d.init_velocity = [9.0, 9.0, 9.0];
            d.random_velocity = bound.map(|bound| RandomVelocity {
                bound,
                target: TransformSlot::Position,
            });
            let mut g = live(d, 1000.0);
            advance(&mut g, 1.0);
            // One burst: ppe plus retail's closing iteration.
            // Partial static read: docs/charts/effects-generator-emission-and-blend.md.
            assert_eq!(g.particles.len(), 2);
            g
        };
        // Without the block the base survives.
        for p in &make(None).particles {
            assert!((p.vel - Vec3::new(9.0, 9.0, 9.0)).length() < 1e-6);
        }
        // With it, every axis carries the same draw in [-v, v).
        for p in &make(Some(2.0)).particles {
            assert!((p.vel.x - p.vel.y).abs() < 1e-6 && (p.vel.y - p.vel.z).abs() < 1e-6);
            assert!(
                (-2.0..2.0).contains(&p.vel.x),
                "draw out of range: {}",
                p.vel.x
            );
        }
    }

    // The draw is signed: over many emissions both halves of the range occur.
    #[test]
    fn random_velocity_draw_is_symmetric() {
        let mut d = def(1000.0, 1.0, 1);
        d.random_velocity = Some(RandomVelocity {
            bound: 1.0,
            target: TransformSlot::Position,
        });
        let mut g = live(d, 1000.0);
        for _ in 0..64 {
            advance(&mut g, 1.0);
        }
        assert!(g.particles.len() > 8);
        assert!(g.particles.iter().any(|p| p.vel.x < 0.0));
        assert!(g.particles.iter().any(|p| p.vel.x > 0.0));
    }

    // A scale-slot 0x31 (Wasp Sting's bubbles, ROM/76/46.DAT g004/g005) gives the scale
    // transform its velocity: a zero init scale grows, and the position velocity keeps its
    // base.
    #[test]
    fn scale_slot_random_velocity_grows_the_scale() {
        let mut d = def(100.0, 1000.0, 1);
        d.init_scale = [0.0, 0.0, 1.0];
        d.init_velocity = [0.0, -0.005, 0.0];
        d.scale_velocity = Some([0.0; 3]);
        d.scale_updater = true;
        d.random_velocity = Some(RandomVelocity {
            bound: 0.003,
            target: TransformSlot::Scale,
        });
        let mut g = live(d, 1000.0);
        g.emit_accum = d.frames_per_emission;
        advance(&mut g, 1.0);
        advance(&mut g, 10.0);
        assert!(!g.particles.is_empty());
        for p in &g.particles {
            assert!((p.vel - Vec3::new(0.0, -0.005, 0.0)).length() < 1e-6);
            assert_eq!(p.scale_vel.x, p.scale_vel.y);
            assert!(p.scale_vel.x.abs() < 0.003);
            assert!(p.scale.x != 0.0, "the scale must move off zero");
        }
        // Without the 0x08 scale updater nothing integrates the scale velocity.
        d.scale_updater = false;
        let mut g = live(d, 1000.0);
        g.emit_accum = d.frames_per_emission;
        advance(&mut g, 1.0);
        advance(&mut g, 10.0);
        assert!(g.particles.iter().all(|p| p.scale == Vec2::ZERO));
    }

    // sec2 0x24..0x26 + sec3 0x12..0x14: the track replaces its axis. Its keys are half turns and
    // the init angle stands in for key 0.
    #[test]
    fn rotation_track_replaces_its_axis() {
        let mut d = def(10.0, 100.0, 1);
        d.init_rotation = [0.5, 0.0, 2.0];
        let mut g = live(d, 1000.0);
        g.emit_accum = d.frames_per_emission;
        g.tracks.rotation[2] = Some(KeyFrameTrack {
            curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
            points: vec![(0.0, 0.0), (1.0, 1.0)],
        });
        advance(&mut g, 1.0);
        advance(&mut g, 4.0);
        let p = &g.particles[0];
        let progress = p.age_frames / p.life_frames;
        assert!(progress > 0.0);
        let expected = 2.0 * (1.0 - progress) + std::f32::consts::PI * progress;
        assert!((p.rotation.z - expected).abs() < 1e-5, "{:?}", p.rotation);
        assert!((p.rotation.x - 0.5).abs() < 1e-6, "other axes keep theirs");
    }

    // Reference census of Shell III's `mah3` (track `m3rz`, spawn roll -2.461): the frame its child
    // takes is rolled -2.04 at age 8 and -1.026 at age 26 of 140.
    #[test]
    fn rotation_track_reads_half_turns_from_the_spawn_angle() {
        let track = KeyFrameTrack {
            curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
            points: vec![
                (0.0, 0.0),
                (0.088, -0.58),
                (0.189, -0.32),
                (0.271, -0.16),
                (1.0, 0.0),
            ],
        };
        for (age, angle) in [(0.0, -2.461), (8.0, -2.04), (26.0, -1.026)] {
            let sampled = rotation_track_angle(&track, age / 140.0, -2.461);
            assert!((sampled - angle).abs() < 0.02, "age {age}: {sampled}");
        }
        let wrapped = rotation_track_angle(&track, 0.0, 3.5);
        assert!((wrapped - (3.5 - std::f32::consts::TAU)).abs() < 1e-5);
    }

    // Reference helper 0x1003e500: c = clamp((c << 8) + trunc(t x step), 0, 0xffff) >> 8.
    #[test]
    fn color_transform_channel_drops_the_low_byte_each_tick() {
        let at = |byte: u8, word: i16, step: f32| {
            (apply_color_transform_channel(f32::from(byte) / 255.0, word, step) * 255.0).round()
                as i32
        };
        assert_eq!(
            at(100, 255, 1.0),
            100,
            "a small positive t never moves the byte"
        );
        assert_eq!(
            at(100, -1, 1.0),
            99,
            "a small negative t lowers the byte by one"
        );
        assert_eq!(at(100, 256, 1.0), 101);
        assert_eq!(at(100, 128, 2.0), 101, "the step scales t before the shift");
        assert_eq!(at(255, 4096, 1.0), 255, "the sum clamps at 0xffff");
        assert_eq!(at(3, -4096, 1.0), 0, "the sum clamps at zero");
    }

    // Handler 0x1004d808 moves R, G, B and alpha each tick; a red +256, green -256 transform
    // adds one byte to red and removes one from green per 60 Hz update.
    #[test]
    fn color_transform_applies_the_shifted_rate() {
        let make = |applier: bool| -> LiveGenerator {
            let mut d = def(100.0, 1.0, 1);
            d.continuous = true;
            d.init_color = [100.0 / 255.0; 4];
            d.color_transform = Some([256, -256, 0, 512]);
            d.color_transform_applier = applier;
            let mut g = live(d, 1000.0);
            advance(&mut g, 1.0);
            assert_eq!(g.particles.len(), 1);
            g.stopped = true;
            for _ in 0..4 {
                advance(&mut g, 1.0);
            }
            g
        };
        let plain = make(false);
        let applied = make(true);
        let byte = 1.0 / 255.0;
        let (a, b) = (&applied.particles[0], &plain.particles[0]);
        assert!((a.rgb.x - b.rgb.x - 4.0 * byte).abs() < 1e-4, "{:?}", a.rgb);
        assert!((b.rgb.y - a.rgb.y - 4.0 * byte).abs() < 1e-4, "{:?}", a.rgb);
        assert!((a.rgb.z - b.rgb.z).abs() < 1e-6, "blue untouched");
        let alpha = a
            .color_transform
            .and_then(|ct| ct.alpha)
            .expect("alpha moves");
        assert!(
            (alpha - 108.0 * byte).abs() < 1e-3,
            "alpha is transformed: {alpha}"
        );
    }

    // The fence pillar halo steps green by -16: one byte an update, at any frame rate.
    #[test]
    fn color_transform_fades_alike_at_every_frame_rate() {
        for frames in [1.0, 2.0, 4.0] {
            let mut age = 0.0;
            let mut green = 28.0 / 255.0;
            while age < 40.0 {
                for _ in 0..color_transform_updates(age, age + frames) {
                    green = apply_color_transform_channel(green, -16, REFERENCE_TICK_FRAMES);
                }
                age += frames;
            }
            assert_eq!((green * 255.0).round(), 8.0, "{frames} frames an update");
        }
    }

    // Handler 0x1004d822: each word gains trunc(modifier x seconds) per update. One 1/30 s
    // update (two 60 Hz frames) adds trunc(m / 30), at any Kuluu frame rate.
    #[test]
    fn color_transform_modifier_truncates_toward_zero() {
        let run = |m: i16, frames: f32, updates: usize| -> i16 {
            let mut d = def(100.0, 1.0, 1);
            d.continuous = true;
            d.color_transform = Some([0, 0, 0, 0]);
            d.color_transform_modifier = Some([m, 0, 0, 0]);
            let mut g = live(d, 1000.0);
            advance(&mut g, 1.0);
            g.stopped = true;
            g.particles[0].color_transform.as_mut().unwrap().words = [0; 4];
            for _ in 0..updates {
                advance(&mut g, frames);
            }
            g.particles[0].color_transform.unwrap().words[0]
        };
        assert_eq!(run(30, 2.0, 1), 1);
        assert_eq!(run(-1, 2.0, 1), 0, "negative values truncate toward zero");
        assert_eq!(run(-45, 2.0, 1), -1);
        assert_eq!(
            run(45, 2.0, 30),
            30,
            "30 updates of 1/30 s add 30 for m = 45"
        );
        for (frames, updates) in [(0.5, 120), (1.0, 60), (4.0, 15)] {
            assert_eq!(run(45, frames, updates), 30, "{frames} frames a step");
        }
    }

    // Handler 0x10051e4f: the 0x1A draw is a signed integer in (-|v|, |v|) added to the R, G
    // and B words; the alpha word takes none.
    #[test]
    fn color_transform_variance_is_symmetric_and_skips_alpha() {
        let mut d = def(10.0, 1.0, 1);
        d.color_transform = Some([100, 100, 100, 100]);
        d.color_transform_variance = Some([-50, 50, 10, 50]);
        let mut g = live(d, 30.0);
        advance(&mut g, 3.0);
        assert!(!g.particles.is_empty());
        let (mut below, mut above) = (false, false);
        for p in &g.particles {
            let w = p
                .color_transform
                .expect("setup allocates the transform")
                .words;
            assert!(
                (51..=149).contains(&w[0]),
                "red draw out of range: {}",
                w[0]
            );
            assert!(
                (51..=149).contains(&w[1]),
                "green draw out of range: {}",
                w[1]
            );
            assert!(
                (91..=109).contains(&w[2]),
                "blue draw out of range: {}",
                w[2]
            );
            assert_eq!(w[3], 100, "alpha takes no draw");
            below |= w[1] < 100;
            above |= w[1] > 100;
        }
        assert!(below && above, "the draw reaches both sides of the base");
    }

    // A stopped world-space generator holding one element at the origin with the given
    // oscillation slot, so each test drives a known amplitude and heading.
    fn oscillating(d: ParticleGeneratorDef, amplitude: [f32; 3], heading: f32) -> LiveGenerator {
        let mut g = live(d, 1000.0);
        g.vel_basis = WORLD_PARTICLE_VEL_BASIS;
        g.stopped = true;
        g.particles.push(Particle {
            birth_order: 0,
            pos: Vec3::ZERO,
            spawn_pos: Vec3::ZERO,
            spawn_origin: Vec3::ZERO,
            vel: Vec3::ZERO,
            age_frames: 0.0,
            life_frames: 1000.0,
            ended: false,
            rgb: Vec3::ONE,
            scale: Vec2::ONE,
            rotation_seed: Vec3::ZERO,
            scale_seed: Vec2::ONE,
            scale_vel: Vec2::ZERO,
            scale_z: 1.0,
            scale_z_seed: 1.0,
            scale_z_vel: 0.0,
            rotation: Vec3::ZERO,
            spin: Vec3::ZERO,
            rel_vel: Vec3::ZERO,
            motion: None,
            bank: Default::default(),
            occlusion_alpha: None,
            color_transform: None,
            unlit_rgb: None,
            copied_alpha: None,
            osc: Some(Oscillation { amplitude, heading }),
            id: 0,
            child_gens: Vec::new(),
            lingering: false,
            pending_child_factories: Vec::new(),
            cloud: Vec::new(),
            uv: Vec2::ZERO,
            uv_seed: Vec2::ZERO,
            birth: None,
        });
        g
    }

    // sec3 0x2A with A_y = 1, p4 = 60, p8 = 0: each update adds sin(age) × frames along DAT +Y,
    // which the world basis maps to Bevy −Y. Ages are those before each update.
    #[test]
    fn oscillation_applier_y_adds_sin_age_times_frames() {
        let mut d = def(1000.0, 1.0, 1);
        d.oscillation_applier_y = Some([60.0, 0.0, 0.0]);
        let mut g = oscillating(d, [0.0, 1.0, 0.0], 0.0);
        let mut expected = 0.0f32;
        for (age, frames) in [(0.0f32, 1.0f32), (1.0, 2.0), (3.0, 1.0), (4.0, 3.0)] {
            let before = g.particles[0].pos.y;
            advance(&mut g, frames);
            let step = g.particles[0].pos.y - before;
            assert!(
                (step + age.sin() * frames).abs() < 1e-5,
                "age {age}, frames {frames}: {step}"
            );
            expected -= age.sin() * frames;
        }
        let p = &g.particles[0];
        assert!((p.pos.y - expected).abs() < 1e-5, "sum: {}", p.pos.y);
        assert_eq!((p.pos.x, p.pos.z), (0.0, 0.0), "vertical only");
    }

    // sec3 0x29 with heading 0 moves the element along x only, even with a relative velocity:
    // the applier reads the 0x3D heading, never the velocity. p8 offsets the phase.
    #[test]
    fn oscillation_applier_x_with_zero_heading_moves_only_along_x() {
        let mut d = def(1000.0, 1.0, 1);
        d.oscillation_applier_x = Some([60.0, 0.5, 0.0]);
        let mut g = oscillating(d, [2.0, 0.0, 0.0], 0.0);
        g.particles[0].rel_vel = Vec3::Y;
        let mut expected = 0.0f32;
        for age in 0..30 {
            advance(&mut g, 1.0);
            expected += (age as f32 + 0.5).sin() * 2.0;
        }
        let p = &g.particles[0];
        assert!((p.pos.x - expected).abs() < 1e-4, "x: {}", p.pos.x);
        assert_eq!((p.pos.y, p.pos.z), (0.0, 0.0), "x only");
    }

    // A heading θ turns the 0x29 add to (cos θ, sin θ) on DAT (x, z) and the 0x2B add to
    // (sin θ, cos θ); DAT +Z is Bevy −Z under the world basis.
    #[test]
    fn oscillation_heading_turns_the_x_and_z_appliers() {
        let theta = 0.6f32;
        let first_step = |x_applier: bool| {
            let mut d = def(1000.0, 1.0, 1);
            let applier = Some([0.0, std::f32::consts::FRAC_PI_2, 0.0]);
            if x_applier {
                d.oscillation_applier_x = applier;
            } else {
                d.oscillation_applier_z = applier;
            }
            let mut g = oscillating(d, [1.0, 0.0, 1.0], theta);
            advance(&mut g, 1.0);
            g.particles[0].pos
        };
        let x = first_step(true);
        assert!(
            (x.x - theta.cos()).abs() < 1e-5 && (x.z + theta.sin()).abs() < 1e-5,
            "0x29: {x}"
        );
        let z = first_step(false);
        assert!(
            (z.x - theta.sin()).abs() < 1e-5 && (z.z + theta.cos()).abs() < 1e-5,
            "0x2B: {z}"
        );
    }

    // 0x3D: θ = −atan2(dz, dx) of the DAT-frame spawn offset, so an offset on +Z gives −π/2 and
    // 0x29 then pushes toward −Z, the mirror of the offset.
    #[test]
    fn oscillation_heading_negates_the_offset_angle() {
        assert_eq!(oscillation_heading(Vec3::ZERO), 0.0);
        assert!((oscillation_heading(Vec3::X)).abs() < 1e-6);
        let z = oscillation_heading(Vec3::Z);
        assert!((z + std::f32::consts::FRAC_PI_2).abs() < 1e-6, "+Z: {z}");
        let xz = oscillation_heading(Vec3::new(1.0, 5.0, -1.0));
        assert!(
            (xz - std::f32::consts::FRAC_PI_4).abs() < 1e-6,
            "(1, -1): {xz}"
        );
    }

    // Emission seeds the heading from the spawn offset in the DAT frame, through the world basis.
    #[test]
    fn emission_seeds_the_oscillation_heading_from_the_spawn_offset() {
        let mut d = def(1000.0, 1.0, 1);
        d.oscillation = true;
        let mut g = live(d, 1000.0);
        g.vel_basis = WORLD_PARTICLE_VEL_BASIS;
        g.setup_position = Vec3::new(0.0, 0.0, 2.0);
        emit(&mut g, 100.0);
        let osc = g.particles[0]
            .osc
            .as_ref()
            .expect("0x3D allocates the slot");
        assert!(
            (osc.heading + std::f32::consts::FRAC_PI_2).abs() < 1e-6,
            "heading: {}",
            osc.heading
        );
    }

    // The 0x3E amplitude without the sec3 0x29 applier never moves the element: only the
    // appliers read the oscillation slot.
    #[test]
    fn oscillation_without_the_applier_stays_inert() {
        let mut d = def(1000.0, 1.0, 1);
        d.oscillation = true;
        d.oscillation_accel_x = Some([0.5, 0.0]);
        let mut g = live(d, 1000.0);
        advance(&mut g, 1.0);
        g.stopped = true;
        for _ in 0..180 {
            advance(&mut g, 1.0);
        }
        let p = &g.particles[0];
        assert_eq!(p.pos.x, 0.0, "no applier, no x motion");
    }

    // kuluu-b5nt: rebuild_mesh only fires when its quantized inputs differ from the last BUILT
    // mesh, so a tracked get_mut (AssetEvent::Modified, a full GPU re-upload) stops scaling
    // with fps.
    mod rebuild_skip {
        use super::*;

        fn one_particle_gen() -> LiveGenerator {
            let mut g = live(def(100.0, 1.0, 1), 100.0);
            g.particles.push(Particle {
                birth_order: 0,
                pos: Vec3::new(1.0, 2.0, 3.0),
                spawn_pos: Vec3::new(1.0, 2.0, 3.0),
                spawn_origin: Vec3::ZERO,
                vel: Vec3::ZERO,
                age_frames: 50.0,
                life_frames: 100.0,
                ended: false,
                rgb: Vec3::ONE,
                color_transform: None,
                unlit_rgb: None,
                copied_alpha: None,
                scale: Vec2::ONE,
                rotation_seed: Vec3::ZERO,
                scale_seed: Vec2::ONE,
                scale_vel: Vec2::ZERO,
                scale_z: 1.0,
                scale_z_seed: 1.0,
                scale_z_vel: 0.0,
                rotation: Vec3::ZERO,
                spin: Vec3::ZERO,
                rel_vel: Vec3::ZERO,
                motion: None,
                bank: Default::default(),
                occlusion_alpha: None,
                osc: None,
                id: 0,
                child_gens: Vec::new(),
                lingering: false,
                pending_child_factories: Vec::new(),
                cloud: Vec::new(),
                uv: Vec2::ZERO,
                uv_seed: Vec2::ZERO,
                birth: None,
            });
            g
        }

        #[test]
        fn idle_generator_never_rebuilds_whatever_the_camera_does() {
            let g = live(def(100.0, 1.0, 1), 100.0);
            assert!(g.particles.is_empty());
            for rot in [
                Quat::IDENTITY,
                Quat::from_rotation_y(1.3),
                Quat::from_rotation_x(-0.4),
            ] {
                assert!(!needs_rebuild(
                    &g.built_key,
                    &mesh_key(&g, view(rot), &CelestialClock::default())
                ));
            }
        }

        #[test]
        fn sub_quantum_motion_skips() {
            let mut g = one_particle_gen();
            let built = mesh_key(&g, view(Quat::IDENTITY), &CelestialClock::default());
            g.particles[0].pos.x += MESH_KEY_SPATIAL_QUANTUM * 0.25;
            assert!(!needs_rebuild(
                &built,
                &mesh_key(&g, view(Quat::IDENTITY), &CelestialClock::default())
            ));
        }

        #[test]
        fn super_quantum_motion_rebuilds() {
            let mut g = one_particle_gen();
            let built = mesh_key(&g, view(Quat::IDENTITY), &CelestialClock::default());
            g.particles[0].pos.x += MESH_KEY_SPATIAL_QUANTUM * 2.0;
            assert!(needs_rebuild(
                &built,
                &mesh_key(&g, view(Quat::IDENTITY), &CelestialClock::default())
            ));
        }

        // The D3m stage chain folds the element's alpha into the key's colour, so an alpha
        // change alone dirties the mesh. Retail fades come from an explicit keyframe track
        // (CMoElem.cpp VirtOt1 has no life-based fade), so drive the change through one.
        // Static read: docs/particle-camera-ring-velocity-rotation-billboard-contracts-20261220.md.
        #[test]
        fn alpha_stage_change_rebuilds() {
            let mut g = one_particle_gen();
            g.tracks.alpha = Some(ffxi_dat::particle_gen::KeyFrameTrack {
                curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
                points: vec![(0.0, 1.0), (1.0, 0.25)],
            });
            let built = mesh_key(&g, view(Quat::IDENTITY), &CelestialClock::default());
            g.particles[0].age_frames = 90.0;
            assert!(needs_rebuild(
                &built,
                &mesh_key(&g, view(Quat::IDENTITY), &CelestialClock::default())
            ));
        }

        #[test]
        fn camera_rotation_rebuilds_a_live_billboard() {
            let g = one_particle_gen();
            let built = mesh_key(&g, view(Quat::IDENTITY), &CelestialClock::default());
            assert!(needs_rebuild(
                &built,
                &mesh_key(
                    &g,
                    view(Quat::from_rotation_y(0.5)),
                    &CelestialClock::default()
                )
            ));
        }

        #[test]
        fn uv_scroll_change_rebuilds() {
            let mut g = one_particle_gen();
            let built = mesh_key(&g, view(Quat::IDENTITY), &CelestialClock::default());
            g.particles[0].uv.x += MESH_KEY_SPATIAL_QUANTUM * 2.0;
            assert!(needs_rebuild(
                &built,
                &mesh_key(&g, view(Quat::IDENTITY), &CelestialClock::default())
            ));
        }
    }

    // kuluu-czc6: a fixed-orientation zone sheet (e.g. the Lower Jeuno fountain
    // "sibj" cascade) carries raw FFXI-frame geometry extending local +Y (FFXI
    // down). rebuild_mesh must flip it through the generator's mzb->bevy vel_basis
    // so the sheet hangs DOWN from the emitter (Bevy -Y), not up above it. A camera
    // billboard (orientation None) must NOT be flipped — it orients in Bevy already.
    fn sheet_gen(orientation: Option<Quat>) -> LiveGenerator {
        let mut d = def(100.0, 1.0, 1);
        d.camera_billboard = orientation.is_none();
        d.init_scale = [1.0, 1.0, 1.0];
        let mut g = live(d, 5.0);
        // Flat quad extending local +Y (FFXI down), like the sibj water sheet.
        g.template.positions = vec![
            Vec3::new(-1.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.0, 4.0, 0.0),
        ];
        g.template.uvs = vec![[0.0, 0.0]; 3];
        g.template.indices = vec![0, 1, 2];
        g.origin = Vec3::new(0.0, 10.0, 0.0);
        g.orientation = orientation;
        g.actor_local = false;
        g.vel_basis = Vec3::new(1.0, -1.0, -1.0);
        emit(&mut g, 100.0);
        g
    }

    fn max_sheet_y(mesh: &Mesh) -> f32 {
        let Some(bevy::mesh::VertexAttributeValues::Float32x3(pos)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("no positions");
        };
        // Ignore the far-below hidden primitive push_hidden_primitive leaves when needed.
        pos.iter()
            .map(|p| p[1])
            .filter(|y| *y > -1.0e6)
            .fold(f32::MIN, f32::max)
    }

    #[test]
    fn fixed_orientation_sheet_hangs_below_emitter() {
        let g = sheet_gen(Some(Quat::IDENTITY));
        let mut mesh = empty_mesh();
        rebuild_mesh(
            &g,
            view(Quat::IDENTITY),
            &CelestialClock::default(),
            &mut mesh,
        );
        // Local +Y (0..4) flipped through vel_basis -> Bevy -Y, so every sheet vertex
        // sits at or below the emit origin (y=10); none stand above it.
        assert!(
            max_sheet_y(&mesh) <= 10.0 + 1.0e-4,
            "fixed sheet vertices must not rise above the emitter (kuluu-czc6)"
        );
    }

    /// The campfire ribbon hi12 rises toward DAT -y, so a world-space screen billboard folds
    /// the FFXI->Bevy basis into its template, or the flame hangs below its wick.
    #[test]
    fn camera_billboard_sheet_flipped_into_the_bevy_frame() {
        let g = sheet_gen(None);
        let mut mesh = empty_mesh();
        rebuild_mesh(
            &g,
            view(Quat::IDENTITY),
            &CelestialClock::default(),
            &mut mesh,
        );
        assert!(
            max_sheet_y(&mesh) <= 10.0 + 1.0e-4,
            "a screen billboard's DAT +Y (down) must not rise above the emitter"
        );
    }

    #[test]
    fn emits_one_per_period_over_window() {
        let mut g = live(def(100.0, 5.0, 1), 20.0);
        // 20 frames at 1/frame, period 5 -> 4 emits within window (the emit at accum reset),
        // two particles each.
        for _ in 0..20 {
            advance(&mut g, 1.0);
        }
        assert_eq!(g.particles.len(), 8);
    }

    #[test]
    fn stops_emitting_after_window() {
        let mut g = live(def(2.0, 1.0, 1), 3.0);
        for _ in 0..10 {
            advance(&mut g, 1.0);
        }
        // window 3 -> ~3 emitted, each lives 2 frames, all expired by frame 10.
        assert!(g.particles.is_empty());
    }

    // A dur=0 stage (hit1's g01x) must land its primed burst on the first tick even when that
    // tick advances more than one frame — at 30 fps every tick is two frames.
    #[test]
    fn zero_window_emits_first_burst_on_a_long_first_tick() {
        let mut g = live(def(20.0, 5.0, 3), 0.0);
        g.emit_accum = def(20.0, 5.0, 3).frames_per_emission;
        advance(&mut g, 2.0); // one 30 fps tick
        assert_eq!(
            g.particles.len(),
            4,
            "the primed burst lands on the first tick"
        );
        advance(&mut g, 2.0);
        assert_eq!(
            g.particles.len(),
            4,
            "a dur=0 generator emits exactly one burst"
        );
    }

    // research/xim EffectRoutineParser.kt parseSection2 StopParticleGeneratorRoutine: the cast aura's
    // authored emit window is 1800 frames (60 s), so retail's 0x2D stop is what ends it at the
    // end of the cast — emission ceases at once, live particles still play out their life.
    // Contract observed (static): docs/reference-citation-effects-particle2-contracts.json.
    #[test]
    fn stopped_generator_ceases_emission_but_keeps_live_particles() {
        const LIFE_FRAMES: f32 = 10.0;
        const LONG_WINDOW_FRAMES: f32 = 1800.0;

        let mut sim = ParticleSimulator::default();
        let owner = Entity::from_raw_u32(7).unwrap();
        let mut g = live(def(LIFE_FRAMES, 1.0, 1), LONG_WINDOW_FRAMES);
        g.origin_routine = Some(RoutineOrigin {
            owner,
            target: None,
            gen_id: *b"gn10",
            routine: *b"cabk",
        });
        sim.generators.push(g);

        for _ in 0..5 {
            advance_generator(&mut sim.generators[0], 1.0);
        }
        let live_at_stop = sim.generators[0].particles.len();
        assert!(live_at_stop > 0, "generator emits inside its window");

        sim.stop_generator(owner, *b"gn10");
        advance_generator(&mut sim.generators[0], 1.0);
        assert_eq!(
            sim.generators[0].particles.len(),
            live_at_stop,
            "a stopped generator emits nothing new"
        );
        assert!(
            sim.generators[0].particles[0].age_frames > 0.0,
            "already-live particles keep ageing"
        );

        for _ in 0..LIFE_FRAMES as u32 {
            advance_generator(&mut sim.generators[0], 1.0);
        }
        assert!(
            sim.generators[0].particles.is_empty(),
            "live particles finish their lifetime and none replace them"
        );
    }

    // 0x11 AssociationUpdater: retail re-snaps the associated position to the attach actor's
    // position every frame (research/xim ParticleGeneratorAttachment.kt updateAssociatedPosition),
    // so the live origin tracks the actor instead of staying at the spawn-time position.
    // Contract observed (static): docs/reference-citation-effects-particle2-contracts.json.
    #[test]
    fn attached_generator_origin_tracks_the_actor_while_the_effect_runs() {
        use bevy::ecs::system::RunSystemOnce;

        let mut world = World::new();
        let owner = world.spawn(Transform::from_translation(Vec3::ZERO)).id();
        let mut d = def(600.0, 1.0, 1);
        d.association = Some(ffxi_dat::particle_gen::AssociationFollow {
            follow_position: true,
            follow_facing: false,
            factor: 255,
        });
        let mut g = live(d, 0.0);
        g.origin_routine = Some(RoutineOrigin {
            owner,
            target: None,
            gen_id: *b"gn10",
            routine: *b"cabk",
        });
        g.origin = Vec3::new(9.0, 0.0, 0.0);
        let mut sim = ParticleSimulator::default();
        sim.generators.push(g);
        world.insert_resource(sim);
        world.insert_resource(kuluu_render_gfx::distortion_pass::ActiveDistortion::default());
        world.insert_resource(Time::<()>::default());

        world.run_system_once(track_attached_origins).unwrap();
        assert_eq!(
            world.resource::<ParticleSimulator>().generators[0].origin,
            Vec3::ZERO,
            "the origin snaps to the actor's reference point"
        );

        *world.get_mut::<Transform>(owner).unwrap() =
            Transform::from_translation(Vec3::new(3.0, 0.0, -4.0));
        world.run_system_once(track_attached_origins).unwrap();
        assert_eq!(
            world.resource::<ParticleSimulator>().generators[0].origin,
            Vec3::new(3.0, 0.0, -4.0),
            "and keeps tracking as the actor moves"
        );
    }

    // Without the 0x11 updater the origin stays where the spawn path put it - retail's handler
    // only runs for defs that carry the updater (research/xim
    // ParticleGeneratorParser.kt AssociationUpdater).
    // Contract observed (static): docs/reference-citation-effects-particle2-contracts.json.
    #[test]
    fn generator_without_the_association_updater_keeps_its_spawn_origin() {
        use bevy::ecs::system::RunSystemOnce;

        let mut world = World::new();
        let owner = world
            .spawn(Transform::from_translation(Vec3::new(3.0, 0.0, 0.0)))
            .id();
        let g = {
            let d = def(600.0, 1.0, 1);
            let mut g = live(d, 0.0);
            g.origin_routine = Some(RoutineOrigin {
                owner,
                target: None,
                gen_id: *b"gn10",
                routine: *b"cabk",
            });
            g.origin = Vec3::new(9.0, 0.0, 0.0);
            g
        };
        let mut sim = ParticleSimulator::default();
        sim.generators.push(g);
        world.insert_resource(sim);
        world.insert_resource(kuluu_render_gfx::distortion_pass::ActiveDistortion::default());
        world.insert_resource(Time::<()>::default());

        world.run_system_once(track_attached_origins).unwrap();
        assert_eq!(
            world.resource::<ParticleSimulator>().generators[0].origin,
            Vec3::new(9.0, 0.0, 0.0),
            "no 0x11 follow: the spawn-time origin is untouched"
        );
    }

    #[test]
    fn unlinked_screen_billboard_keeps_authored_rotation() {
        const TOLERANCE: f32 = 1e-4;
        let mut g = live(def(ROUTINE_FPS, ROUTINE_FPS, 1), 0.0);
        g.def.init_rotation[2] = std::f32::consts::FRAC_PI_2;
        emit(&mut g, ROUTINE_FPS);
        assert!(g.immediate_parent.is_none());
        let camera = view(Quat::from_rotation_y(std::f32::consts::FRAC_PI_4));
        let (rotated, _) = rebuilt(&g, camera);
        g.particles[0].rotation = Vec3::ZERO;
        let (unrotated, _) = rebuilt(&g, camera);
        let expected =
            camera.rot * Quat::from_rotation_z(std::f32::consts::FRAC_PI_2) * camera.rot.inverse();
        for (actual, original) in rotated.iter().zip(unrotated.iter()) {
            assert!((*actual - expected * *original).length() < TOLERANCE);
        }
    }

    #[test]
    fn linked_multiple_births_keep_parent_insertion_order() {
        const BIRTHS: u32 = 3;
        let mut parent = live(def(ROUTINE_FPS, ROUTINE_FPS, BIRTHS - 1), 0.0);
        parent.entity = Entity::from_bits(1);
        parent.def.position_variance = Some(ffxi_dat::particle_gen::PositionVariance {
            radius_variance: 1.0,
            base_radius: 1.0,
            axis_scale: [1.0; 3],
            rotation_z: 0.0,
            rotation_y: 0.0,
            offsets_batched_element: false,
        });
        let mut child = live(def(ROUTINE_FPS, ROUTINE_FPS, 0), 0.0);
        child.entity = Entity::from_bits(2);
        child.immediate_parent = Some(parent.entity);
        child.def.parent_position_copy = true;
        child.stopped = true;
        let mut sim = ParticleSimulator {
            generators: vec![child, parent],
            ..default()
        };
        advance_simulator(&mut sim, 1.0);
        assert_eq!(sim.generators[0].particles.len(), BIRTHS as usize);
        assert_ne!(
            sim.generators[1].particles[0].pos,
            sim.generators[1].particles[1].pos
        );
        for (child, parent) in sim.generators[0]
            .particles
            .iter()
            .zip(&sim.generators[1].particles)
        {
            assert_eq!(child.pos, parent.pos);
        }
    }

    #[test]
    fn immediate_linked_emission_copies_birth_position_once_and_keeps_its_rotation() {
        const PARENT_POSITION: Vec3 = Vec3::new(11.0, 4.0, -7.0);
        let mut parent = live(def(30.0, 100.0, 0), 0.0);
        parent.origin = PARENT_POSITION;
        parent.entity = Entity::from_bits(1);
        let mut child = live(def(30.0, 100.0, 0), 0.0);
        child.entity = Entity::from_bits(2);
        child.immediate_parent = Some(parent.entity);
        child.origin = parent.origin;
        child.def.parent_position_copy = true;
        child.def.init_rotation[2] = std::f32::consts::FRAC_PI_2;
        child.stopped = true;
        let mut sim = ParticleSimulator {
            generators: vec![child, parent],
            ..default()
        };
        advance_simulator(&mut sim, 0.0);
        assert!(sim.generators.iter().all(|g| g.particles.is_empty()));
        advance_simulator(&mut sim, 1.0);
        assert_eq!(sim.generators[0].particles.len(), 1);
        let child = &sim.generators[0];
        assert_eq!(child.particles[0].pos, sim.generators[1].particles[0].pos);
        assert_eq!(
            particle_draw(child, &child.particles[0], &sim.clock).world,
            PARENT_POSITION
        );
        assert_eq!(
            child.particles[0].scale,
            Vec2::from_array(child.def.init_scale[..2].try_into().unwrap())
        );
        assert_eq!(child.particles[0].rotation.z, std::f32::consts::FRAC_PI_2);
        advance_simulator(&mut sim, 0.0);
        advance_simulator(&mut sim, 1.0);
        assert_eq!(sim.generators[0].elements_emitted, 1);
        sim.generators.remove(1);
        advance_simulator(&mut sim, 30.0);
        assert!(sim.generators[0].particles.is_empty());
    }

    #[test]
    fn scheduled_zero_window_waits_for_positive_time_and_does_not_repeat_when_paused() {
        const POSITIVE_TICK_FRAMES: f32 = 1.0;
        const PAUSED_TICK_FRAMES: f32 = 0.0;
        let mut g = live(def(ROUTINE_FPS, ROUTINE_FPS, 0), 0.0);
        advance(&mut g, PAUSED_TICK_FRAMES);
        advance(&mut g, PAUSED_TICK_FRAMES);
        assert_eq!(g.elements_emitted, 0);
        assert!(g.particles.is_empty());

        advance(&mut g, POSITIVE_TICK_FRAMES);
        assert_eq!(g.elements_emitted, 1);
        assert_eq!(g.particles.len(), 1);
        let age_before_pause = g.particles[0].age_frames;
        advance(&mut g, PAUSED_TICK_FRAMES);
        assert_eq!(g.elements_emitted, 1);
        assert_eq!(g.particles[0].age_frames, age_before_pause);
        advance(&mut g, POSITIVE_TICK_FRAMES);
        assert_eq!(g.elements_emitted, 1);
        assert_eq!(g.particles.len(), 1);
        assert!(g.particles[0].age_frames > age_before_pause);
    }

    // The cast aura's own generators sit on dur=0 Particle stages (global-dir `ner1`: gn1s dur=0;
    // `eis3`: ge3s/ge31 dur=0), giving a 1-frame emit window, and the frame that spawns them
    // carries a blocking action-DAT read. A singleton must still fire on its first tick however
    // long that frame ran, or the aura never appears at all.
    #[test]
    fn singleton_emits_on_a_first_frame_longer_than_its_emit_window() {
        const SINGLETON_LIFE: f32 = 0.0;
        const ZERO_DURATION_WINDOW: f32 = 0.0;
        const LONG_FRAME: f32 = 9.0;

        let mut g = live(def(SINGLETON_LIFE, 1.0, 1), ZERO_DURATION_WINDOW);
        assert!(g.def.is_singleton());
        advance(&mut g, LONG_FRAME);
        assert_eq!(
            g.particles.len(),
            1,
            "a long spawn frame must not swallow the singleton's only emission"
        );

        advance(&mut g, LONG_FRAME);
        assert_eq!(g.particles.len(), 1, "it stands and is not re-emitted");
        assert_eq!(g.elements_emitted, 1);
    }

    // Reference census, model 2941 idle: the `efon` dur=0 singletons tm00/tm02 hold one
    // element with age 0 and no remaining frames until `efof` dampens them. A StopParticle
    // also ends such an element, because it has no lifetime to play out.
    #[test]
    fn scheduled_dur0_singleton_lasts_until_stopped_or_dampened() {
        let owner = Entity::from_raw_u32(7).unwrap();
        for dampen in [false, true] {
            let mut sim = ParticleSimulator::default();
            let mut g = live(def(0.0, 1.0, 1), 0.0);
            g.origin_routine = Some(RoutineOrigin {
                owner,
                target: None,
                gen_id: *b"tm00",
                routine: *b"efon",
            });
            sim.generators.push(g);
            for _ in 0..100 {
                advance(&mut sim.generators[0], 60.0);
            }
            assert_eq!(
                sim.generators[0].particles.len(),
                1,
                "the singleton stays live"
            );
            assert!(sim.generators[0].particles[0].life_frames.is_infinite());

            if dampen {
                sim.dampen_generator(owner, *b"tm00");
            } else {
                sim.stop_generator(owner, *b"tm00");
            }
            assert!(sim.generators[0].particles.is_empty());
        }
    }

    // Model 2825's cst1 starts its orb (cba1, cbl1, ey01, ura1) on dur=0 stages; the elements
    // have life 0 and stand through the whole idle until kil1 or efkl dampens them.
    #[test]
    fn routine_life_zero_singleton_stands_until_dampened() {
        let owner = Entity::from_raw_u32(7).unwrap();
        let mut orb = def(0.0, 1.0, 1);
        orb.source_clock.window = 0;
        const STAGE_DURATION: u16 = 60;
        assert_eq!(routine_emit_window(&orb, STAGE_DURATION), 0.0);
        let mut timed = def(30.0, 1.0, 1);
        timed.source_clock.window = 0;
        assert_eq!(
            routine_emit_window(&timed, STAGE_DURATION),
            f32::from(STAGE_DURATION),
            "a template with an element life keeps the stage duration"
        );

        let mut g = live(orb, routine_emit_window(&orb, 0));
        g.origin_routine = Some(RoutineOrigin {
            owner,
            target: None,
            gen_id: *b"cba1",
            routine: *b"cst1",
        });
        let mut sim = ParticleSimulator::default();
        sim.generators.push(g);
        for _ in 0..600 {
            advance(&mut sim.generators[0], 2.0);
        }
        assert_eq!(sim.generators[0].particles.len(), 1, "the orb stands");

        sim.dampen_generator(owner, *b"cba1");
        assert!(sim.generators[0].particles.is_empty());
    }

    // Kuluu ends a cast without a DAT stage, so a life-0 aura element would never expire.
    #[test]
    fn stop_routine_drops_elements_without_a_life_limit() {
        let owner = Entity::from_raw_u32(7).unwrap();
        let mut sim = ParticleSimulator::default();
        for life in [0.0, 30.0] {
            let mut g = live(def(life, 1.0, 1), 0.0);
            g.origin_routine = Some(RoutineOrigin {
                owner,
                target: None,
                gen_id: *b"gn1s",
                routine: *b"ner1",
            });
            advance(&mut g, 1.0);
            assert!(!g.particles.is_empty());
            sim.generators.push(g);
        }
        let finite = sim.generators[1].particles.len();
        sim.stop_routine(owner, *b"ner1");
        let left: Vec<usize> = sim.generators.iter().map(|g| g.particles.len()).collect();
        assert_eq!(left, vec![0, finite], "the finite elements play out");
        assert!(sim.generators.iter().all(|g| g.stopped));
    }

    // research/xim ParticleInitializers.kt read — maxLifeSpan 0 means POSITIVE_INFINITY
    // for the auto-run zone billboards ("the sea and such"): the sun, the moon and the sea
    // must stand for as long as the zone does.
    #[test]
    fn auto_run_singleton_is_the_persistent_kind() {
        let mut g = live(def(0.0, 1.0, 1), 0.0);
        g.auto_run = true;
        assert!(g.def.is_singleton());

        advance(&mut g, 9.0);
        assert_eq!(g.particles.len(), 1);
        assert!(g.particles[0].life_frames.is_infinite());

        // Whatever the elapsed time, it neither expires nor re-emits.
        for _ in 0..100 {
            advance(&mut g, 60.0);
        }
        assert_eq!(
            g.particles.len(),
            1,
            "the zone billboard neither expires nor duplicates"
        );
        // An infinite life pins life progress at 0, which is what keeps a keyframe-tracked
        // channel on the curve's opening value instead of racing to its end.
        assert!(
            drawn_factor(&g, &CelestialClock::default()).is_finite(),
            "infinite life must not poison the draw"
        );
    }

    #[test]
    fn stopped_singleton_never_emits() {
        let mut g = live(def(0.0, 1.0, 1), 0.0);
        g.stopped = true;
        advance(&mut g, 9.0);
        assert!(g.particles.is_empty());
    }

    #[test]
    fn stop_routine_ends_every_generator_the_routine_spawned() {
        let mut sim = ParticleSimulator::default();
        let owner = Entity::from_raw_u32(7).unwrap();
        let other = Entity::from_raw_u32(8).unwrap();
        for (o, gen_id) in [(owner, b"gn10"), (owner, b"gn11"), (other, b"gn12")] {
            let mut g = live(def(4.0, 1.0, 1), 600.0);
            g.origin_routine = Some(RoutineOrigin {
                owner: o,
                target: None,
                gen_id: *gen_id,
                routine: *b"cabk",
            });
            sim.generators.push(g);
        }
        sim.generators.push(live(def(4.0, 1.0, 1), 600.0));

        sim.stop_routine(owner, *b"cabk");
        let stopped: Vec<bool> = sim.generators.iter().map(|g| g.stopped).collect();
        assert_eq!(stopped, vec![true, true, false, false]);

        sim.stop_generators_of_dead_owners(|e| e == owner);
        let stopped: Vec<bool> = sim.generators.iter().map(|g| g.stopped).collect();
        assert_eq!(
            stopped,
            vec![true, true, true, false],
            "a despawned caster's aura stops; a zone/auto-run generator is untouched"
        );
    }

    // A look rebuild replaces the actor root and the reference releases the old model's
    // routines with it (docs/actor-appearance-rebuild-execution-20261213.json). Only routines
    // tagged with the replaced root end; an action routine on the same entity keeps running.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_rebuilt_model_root_ends_the_replaced_roots_routines() {
        use kuluu_render_actors::ffxi_actor_render::FfxiRenderRoot;
        use kuluu_render_actors::routine_timeline::ActiveScheduler;
        let mut app = App::new();
        app.init_resource::<ParticleSimulator>()
            .add_systems(Update, end_replaced_model_routines);
        let old_root = app.world_mut().spawn_empty().id();
        let new_root = app.world_mut().spawn_empty().id();
        let wire = app.world_mut().spawn(FfxiRenderRoot(old_root)).id();
        let routine = |name: [u8; 4], model_root: Option<Entity>| {
            let active = ActiveScheduler::from_scheduler(&ffxi_dat::scheduler::Scheduler {
                name,
                stages: Vec::new(),
            });
            match model_root {
                Some(root) => active.with_model_root(root),
                None => active,
            }
        };
        app.world_mut()
            .entity_mut(wire)
            .insert(ActiveSchedulers::many(vec![
                routine(*b"init", Some(old_root)),
                routine(*b"ini1", Some(old_root)),
                routine(*b"cba1", None),
            ]));
        {
            let mut sim = app.world_mut().resource_mut::<ParticleSimulator>();
            let mut model = live(def(0.0, 1.0, 1), 0.0);
            model.origin_routine = Some(RoutineOrigin {
                owner: wire,
                target: None,
                gen_id: *b"gl06",
                routine: *b"init",
            });
            advance(&mut model, 1.0);
            let mut action = live(def(4.0, 1.0, 1), 600.0);
            action.origin_routine = Some(RoutineOrigin {
                owner: wire,
                target: None,
                gen_id: *b"cba1",
                routine: *b"cba1",
            });
            sim.generators.push(model);
            sim.generators.push(action);
        }

        app.update();
        assert_eq!(
            app.world()
                .get::<ActiveSchedulers>(wire)
                .unwrap()
                .routines
                .len(),
            3,
            "a routine of the current root stays"
        );
        assert!(app
            .world()
            .resource::<ParticleSimulator>()
            .generators
            .iter()
            .all(|g| !g.stopped));

        app.world_mut()
            .entity_mut(wire)
            .insert(FfxiRenderRoot(new_root));
        app.update();
        let names: Vec<[u8; 4]> = app
            .world()
            .get::<ActiveSchedulers>(wire)
            .unwrap()
            .routines
            .iter()
            .map(|r| r.name)
            .collect();
        assert_eq!(names, vec![*b"cba1"]);
        let sim = app.world().resource::<ParticleSimulator>();
        assert!(sim.generators[0].stopped);
        assert!(
            sim.generators[0].particles.is_empty(),
            "endless elements go with the model"
        );
        assert!(
            !sim.generators[1].stopped,
            "an action routine outlives the model rebuild"
        );
    }

    #[test]
    fn owner_despawn_hands_endless_particles_children_to_the_reaper() {
        let mut sim = ParticleSimulator::default();
        let owner = Entity::from_raw_u32(7).unwrap();
        let mut parent = live(def(4.0, 1.0, 1), 600.0);
        parent.origin_routine = Some(RoutineOrigin {
            owner,
            target: None,
            gen_id: *b"gn10",
            routine: *b"open",
        });
        prime(&mut parent);
        advance_generator(&mut parent, 1.0);
        parent.particles[0].life_frames = f32::INFINITY;
        parent.particles[0].child_gens.push(1);
        sim.generators.push(parent);
        sim.generators.push(live(def(4.0, 1.0, 1), 600.0));

        sim.stop_generators_of_dead_owners(|_| false);

        assert!(sim.generators[0]
            .particles
            .iter()
            .all(|p| p.life_frames.is_finite()));
        assert_eq!(sim.generators[0].dead_child_gens, vec![1]);
    }

    // kuluu-next-f6s0.27.27.1: a relife routine generator (hik0 of the Treasure Box open routine)
    // renews its element forever, so it outlived the despawned box as a drawn quad.
    #[test]
    fn owner_despawn_reaps_a_relife_routine_generator_and_its_particle() {
        let mut sim = ParticleSimulator::default();
        let owner = Entity::from_raw_u32(7).unwrap();
        let mut d = def(30.0, 1.0, 1);
        d.relife_on_expiry = true;
        let mut g = live(d, 600.0);
        g.origin_routine = Some(RoutineOrigin {
            owner,
            target: None,
            gen_id: *b"hik0",
            routine: *b"open",
        });
        prime(&mut g);
        advance_generator(&mut g, 1.0);
        assert!(!g.particles.is_empty());
        sim.generators.push(g);

        sim.stop_generators_of_dead_owners(|_| false);
        // Stopped and empty meets the sync_particle_meshes reap test, so the generator and
        // its quad go on the next frame.
        assert!(sim.generators[0].stopped);
        assert!(sim.generators[0].particles.is_empty());
    }

    // docs/item-use-pie-generator-window-observations.json: Apple Pie `kir3` has stage duration 24,
    // period 12, one particle per burst and lives of 36..41 frames. The ordinary clock bursts at
    // two ages, and the last particle expires within 14 + 41 units of the generator start.
    #[test]
    fn pie_sparkle_generator_bursts_twice_and_expires_on_the_dat_timeline() {
        for step in [2.0f32, 1.0] {
            let mut d = def(36.0, 12.0, 0);
            d.life_variance_frames = 6;
            let mut g = live(d, routine_emit_window(&d, 24));
            g.emission = EmissionClock::Ordinary(OrdinaryEmission {
                countdown: 0.0,
                period: 12.0,
                count: 0,
                rate: None,
            });
            let mut births = Vec::new();
            let mut live_count = 0;
            let mut clock = 0.0;
            let mut emptied = None;
            while clock < 120.0 {
                advance(&mut g, step);
                clock += step;
                if g.particles.len() > live_count {
                    births.push(clock);
                }
                live_count = g.particles.len();
                if clock > 8.0 && g.particles.is_empty() {
                    emptied = Some(clock);
                    break;
                }
            }
            assert_eq!(
                births,
                vec![step, 12.0 + step],
                "bursts at pre-update ages 0 and 12 (step {step})"
            );
            let emptied = emptied.expect("every particle expires");
            assert!(
                (12.0 + 36.0..=14.0 + 41.0 + 1.0 + step).contains(&emptied),
                "last expiry {emptied} outside the authored life window (step {step})"
            );
        }
    }

    #[test]
    fn singleton_emits_once() {
        let mut g = live(def(0.0, 1.0, 1), 30.0);
        for _ in 0..5 {
            advance(&mut g, 1.0);
        }
        assert_eq!(g.particles.len(), 1, "singleton emits exactly once");
        assert!(g.particles[0].pos.y > 0.0, "velocity integrated");
    }

    // 0x03 VelocityVarianceSetup: every emitted particle draws a uniform [-v, v] offset
    // per axis on top of the 0x02 base velocity (research/xim ParticleInitializers.kt
    // VelocityVarianceSetup; RandHelper rand() in [-1, 1)).
    #[test]
    fn velocity_variance_spreads_each_axis_around_the_base() {
        let mut d = def(10.0, 1.0, 1);
        d.velocity_variance = Some([0.001, 0.002, 0.003]);
        let mut g = live(d, 30.0);
        advance(&mut g, 5.0);
        assert_eq!(
            g.particles.len(),
            10,
            "one draw per particle (two per period)"
        );
        for p in &g.particles {
            assert!(
                (-0.001..=0.001).contains(&p.vel.x)
                    && (0.008..=0.012).contains(&p.vel.y)
                    && (-0.003..=0.003).contains(&p.vel.z),
                "each axis inside base ± bound: {:?}",
                p.vel
            );
        }
        assert!(
            g.particles.windows(2).any(|w| w[0].vel != w[1].vel),
            "the variance is a per-particle draw, not a constant"
        );
    }

    #[test]
    fn velocity_without_variance_is_exactly_the_base() {
        let mut g = live(def(0.0, 1.0, 1), 30.0);
        advance(&mut g, 1.0);
        assert_eq!(g.particles.len(), 1);
        assert_eq!(g.particles[0].vel, Vec3::from_array([0.0, 0.01, 0.0]));
    }

    // sec3 0x02 PositionUpdater off: the velocity still exists (the 0x03/0x06/0x09 accelerators
    // keep charging it) but the position never steps, retail's ElemIdle behavior for the 8
    // shipped generators that carry a base velocity without the block (CYyGenerator.cpp
    // CYyGenerator::ElemIdle).
    // Contract observed (static): docs/reference-citation-effects-particle-contracts.json.
    #[test]
    fn position_updater_off_holds_the_particle_at_its_spawn() {
        let mut d = def(10.0, 1.0, 1);
        d.position_updater = false;
        d.accel = Some([0.0, 0.001, 0.0]);
        let mut g = live(d, 30.0);
        for _ in 0..3 {
            advance(&mut g, 1.0);
        }
        let p = &g.particles[0];
        assert_eq!(p.pos, Vec3::ZERO, "no position step");
        assert!(p.vel.y > 0.01, "the velocity keeps charging: {:?}", p.vel);
    }

    // 0x08 RelativeVelocitySetup: each particle's velocity gains the payload speed along its
    // own spawn offset's direction (research/xim ParticleInitializers.kt
    // RelativeVelocitySetup).
    #[test]
    fn relative_velocity_points_along_the_spawn_offset() {
        let mut d = def(10.0, 1.0, 1);
        d.position_variance = Some(ffxi_dat::particle_gen::PositionVariance {
            radius_variance: 0.0,
            base_radius: 1.0,
            axis_scale: [1.0; 3],
            rotation_z: 0.0,
            rotation_y: 0.0,
            offsets_batched_element: false,
        });
        d.relative_velocity = Some(0.5);
        let mut g = live(d, 30.0);
        advance(&mut g, 1.0);
        assert_eq!(g.particles.len(), 2);
        let p = &g.particles[0];
        let extra = p.vel - Vec3::from_array([0.0, 0.01, 0.0]);
        let offset = p.pos;
        assert!(
            (extra - offset.normalize() * 0.5).length() < 1e-6,
            "the added velocity is 0.5 along the spawn offset: {extra:?} vs {offset:?}"
        );
    }

    // With no spawn offset there is no direction, so 0x08 contributes nothing (research/xim
    // ParticleInitializers.kt RelativeVelocitySetup).
    #[test]
    fn relative_velocity_without_a_spawn_offset_is_inert() {
        let mut d = def(0.0, 1.0, 1);
        d.relative_velocity = Some(0.5);
        let mut g = live(d, 30.0);
        advance(&mut g, 1.0);
        assert_eq!(g.particles.len(), 1);
        assert_eq!(g.particles[0].vel, Vec3::from_array([0.0, 0.01, 0.0]));
    }

    // 0x41 RelativeVelocityVarianceSetup: each particle's velocity gains a uniform
    // [-v, v] draw along its own spawn offset's direction, on top of the 0x08 speed
    // (research/xim ParticleInitializers.kt RelativeVelocityVarianceSetup).
    #[test]
    fn relative_velocity_variance_spreads_along_the_spawn_offset() {
        let mut d = def(10.0, 1.0, 1);
        d.position_variance = Some(ffxi_dat::particle_gen::PositionVariance {
            radius_variance: 0.0,
            base_radius: 1.0,
            axis_scale: [1.0; 3],
            rotation_z: 0.0,
            rotation_y: 0.0,
            offsets_batched_element: false,
        });
        d.relative_velocity = Some(0.5);
        d.relative_velocity_variance = Some(0.2);
        let mut g = live(d, 30.0);
        advance(&mut g, 3.0);
        assert_eq!(g.particles.len(), 6);
        for p in &g.particles {
            let dir = p.pos.normalize();
            let extra = p.vel - Vec3::from_array([0.0, 0.01, 0.0]);
            let along = extra.dot(dir);
            assert!(
                (0.3..0.7).contains(&along),
                "the added speed is 0.5 plus a [-0.2, 0.2) draw along the offset: {along}"
            );
            let perpendicular = extra - dir * along;
            assert!(
                perpendicular.length() < 1e-5,
                "the added velocity stays on the spawn offset's direction: {perpendicular:?}"
            );
        }
    }

    // 0x17 ColorVarianceSetup (handler 0x10051daf): each rgb byte gains an integer draw in
    // 0..bound-1 with a wrapping byte add (0x1003e630/640/650).
    #[test]
    fn color_variance_adds_a_wrapping_integer_draw() {
        let mut d = def(10.0, 1.0, 1);
        d.init_color = [20.0 / 255.0, 250.0 / 255.0, 20.0 / 255.0, 1.0];
        d.color_variance = Some([30.0 / 255.0, 30.0 / 255.0, 0.0, 0.0]);
        let mut g = live(d, 30.0);
        advance(&mut g, 3.0);
        assert_eq!(g.particles.len(), 6);
        let (mut wrapped, mut kept) = (false, false);
        for p in &g.particles {
            let c = (p.rgb * 255.0).round();
            assert!((20.0..50.0).contains(&c.x), "red draws 0..29: {c:?}");
            assert_eq!(c.z, 20.0, "a zero bound draws nothing");
            wrapped |= c.y < 100.0;
            kept |= c.y >= 250.0;
        }
        assert!(wrapped && kept, "green wraps past 255 for some draws only");
    }

    // 0x18: one draw in 0..bound lifts red, green and blue by the same byte step.
    #[test]
    fn brightness_variance_lifts_rgb_by_one_shared_step() {
        let mut d = def(10.0, 1.0, 1);
        d.init_color = [
            0x56 as f32 / 255.0,
            0x53 as f32 / 255.0,
            0x47 as f32 / 255.0,
            0.0,
        ];
        d.brightness_variance = Some(0x14);
        let mut g = live(d, 30.0);
        advance(&mut g, 3.0);
        assert!(!g.particles.is_empty());
        for p in &g.particles {
            let bytes = (p.rgb * 255.0).round();
            let step = bytes.x - 0x56 as f32;
            assert!((0.0..20.0).contains(&step), "step in 0..bound: {bytes:?}");
            assert_eq!(bytes.y - 0x53 as f32, step, "green takes the same step");
            assert_eq!(bytes.z - 0x47 as f32, step, "blue takes the same step");
        }
    }

    #[test]
    fn brightness_draw_and_wrap_follow_the_byte_arithmetic() {
        assert_eq!(brightness_draw(0, 0.7), 0, "a zero bound draws nothing");
        assert_eq!(brightness_draw(0x1e, 0.0), 0);
        assert_eq!(brightness_draw(0x1e, 0.999_999), 0x1d);
        let wrapped = brighten_wrapping(Vec3::new(250.0 / 255.0, 0.0, 1.0), 10);
        assert_eq!((wrapped * 255.0).round(), Vec3::new(4.0, 10.0, 9.0));
    }

    // 0x04: the rate curve at life progress sets the period and count; a zero rate emits
    // nothing. DAT 3431 smk0's s0gn starts at 0 then holds 20..56 per second.
    #[test]
    fn emission_rate_track_drives_period_and_count() {
        let mut g = live(def(100.0, 2.0, 0), 120.0);
        g.tracks.emission_rate = Some(KeyFrameTrack {
            curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
            points: vec![(0.0, 0.0), (0.5, 0.0), (0.5001, 25.0), (1.0, 25.0)],
        });
        for _ in 0..61 {
            advance(&mut g, 1.0);
        }
        assert!(g.particles.is_empty(), "a zero rate parks emission");
        advance(&mut g, 1.0);
        assert_eq!(g.def.frames_per_emission, 3.0, "25/s: trunc(60/25) + 1");
        assert_eq!(g.def.particles_per_emission, 0);
        let before = g.particles.len();
        assert!(
            before <= 1,
            "at most one emission right after the rate rises"
        );
        for _ in 0..40 {
            advance(&mut g, 1.0);
        }
        assert!(
            (13..=14).contains(&(g.particles.len() - before)),
            "one particle every 3 frames for 40 frames: {}",
            g.particles.len() - before
        );
    }

    // With no spawn offset there is no direction, so 0x41 contributes nothing even with
    // 0x08 present (research/xim ParticleInitializers.kt RelativeVelocityVarianceSetup).
    #[test]
    fn relative_velocity_variance_without_a_spawn_offset_is_inert() {
        let mut d = def(0.0, 1.0, 1);
        d.relative_velocity = Some(0.5);
        d.relative_velocity_variance = Some(0.2);
        let mut g = live(d, 30.0);
        advance(&mut g, 1.0);
        // life=0 is retail's singleton marker: one particle, not the ppe+1 burst.
        // Partial contract: docs/reference-citation-effects-particle-contracts.json.
        assert_eq!(g.particles.len(), 1);
        assert_eq!(g.particles[0].vel, Vec3::from_array([0.0, 0.01, 0.0]));
    }

    // 0x67 ReverseDisplacementSetup: the particle spawns at the trajectory's endpoint and
    // traces the path backward (research/xim ParticleInitializers.kt ReverseDisplacementSetup
    // — position += total velocity × maxAge, then velocity ×= −1).
    #[test]
    fn reverse_displacement_spawns_at_the_endpoint_and_reverses() {
        let mut d = def(10.0, 1.0, 1);
        d.init_velocity = [0.0, 0.1, 0.0];
        d.reverse_displacement = Some(0.0);
        let mut g = live(d, 30.0);
        advance(&mut g, 1.0);
        assert_eq!(g.particles.len(), 2);
        let p = &g.particles[0];
        assert_eq!(p.vel, Vec3::from_array([0.0, -0.1, 0.0]));
        assert_eq!(p.pos, Vec3::from_array([0.0, 1.0, 0.0]));
        advance(&mut g, 5.0);
        assert_eq!(g.particles[0].pos, Vec3::from_array([0.0, 0.5, 0.0]));
    }

    // 0x3B: element N's angle gains the increment x (N + 1) on top of the 0x09 base, then every
    // axis loses half a turn
    // (docs/particle-camera-ring-velocity-rotation-billboard-contracts-20261220.md, "Creation
    // 0x3B rotation shift"). With no later writer that is the orientation with y negated, in
    // both Euler orders.
    #[test]
    fn incremental_rotation_shifts_every_axis_by_half_a_turn() {
        for euler_zyx in [false, true] {
            let mut d = def(10.0, 1.0, 1);
            d.init_rotation = [0.3, 0.05, -0.4];
            d.incremental_rotation = Some([0.0, 0.1, 0.0]);
            d.euler_zyx = euler_zyx;
            let mut g = live(d, 30.0);
            advance(&mut g, 3.0);
            assert_eq!(g.particles.len(), 6);
            for (i, p) in g.particles.iter().enumerate() {
                let y = 0.05 + 0.1 * (i + 1) as f32;
                let shifted = Vec3::new(0.3, y, -0.4) - Vec3::splat(std::f32::consts::PI);
                assert!(p.rotation.distance(shifted) < 1e-5, "{}", p.rotation);
                let flipped = element_euler(&g.def, 0.3, -y, -0.4);
                assert!(
                    particle_rotation(p, &g.def).dot(flipped).abs() > 1.0 - 1e-5,
                    "element {i}"
                );
            }
        }
    }

    // fmod keeps the dividend's sign, so a negative sum wraps below -pi rather than into the
    // positive turn.
    #[test]
    fn incremental_rotation_remainder_keeps_the_sign_of_the_sum() {
        use std::f32::consts::{PI, TAU};
        let angle = incremental_rotation_angle(-7.0, 0.0, 1.0);
        assert!((angle - (-7.0 + TAU - PI)).abs() < 1e-5, "{angle}");
        assert!((incremental_rotation_angle(7.0, 0.0, 1.0) - (7.0 - TAU - PI)).abs() < 1e-5);
    }

    // A sec3 0x14 z track replaces the shifted z outright; x and y keep the shift, so the
    // orientation is not the y-negated form.
    #[test]
    fn rotation_track_replaces_an_axis_of_the_shifted_rotation() {
        use std::f32::consts::PI;
        let mut d = def(10.0, 100.0, 1);
        d.init_rotation = [0.5, 0.2, 2.0];
        d.incremental_rotation = Some([0.1, 0.0, 0.3]);
        let mut g = live(d, 1000.0);
        g.emit_accum = d.frames_per_emission;
        g.tracks.rotation[2] = Some(KeyFrameTrack {
            curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
            points: vec![(0.0, 0.0), (1.0, 0.25)],
        });
        advance(&mut g, 1.0);
        advance(&mut g, 4.0);
        let p = &g.particles[0];
        let progress = p.age_frames / p.life_frames;
        let seed_z = 2.0 + 0.3 - PI;
        let track_z = seed_z * (1.0 - progress) + 0.25 * PI * progress;
        let expected = Quat::from_euler(EulerRot::XYZ, 0.5 + 0.1 - PI, 0.2 - PI, track_z);
        assert!(
            particle_rotation(p, &g.def).dot(expected).abs() > 1.0 - 1e-5,
            "{}",
            p.rotation
        );
    }

    // A 0x47 child copies the parent element's stored angles, shift included.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn parent_rotate_child_of_a_shifted_element_draws_its_orientation() {
        let mut parent_def = def(100.0, 1.0, 0);
        parent_def.init_rotation = [0.5, 0.2, -0.3];
        parent_def.incremental_rotation = Some([0.0, 0.0, 0.4]);
        let mut parent = live(parent_def, 30.0);
        emit(&mut parent, 100.0);
        let p = &parent.particles[0];

        let mut child_def = def(100.0, 1.0, 0);
        child_def.parent_rotate = true;
        let mut child = live(child_def, 30.0);
        child.anchor = Some(AnchorState::from_particle(
            &parent,
            p,
            WORLD_PARTICLE_VEL_BASIS,
        ));
        emit(&mut child, 100.0);
        let drawn = particle_rotation(&child.particles[0], &child.def);
        assert!(drawn.dot(particle_rotation(p, &parent.def)).abs() > 1.0 - 1e-5);
    }

    // 0x0A RotationVarianceInitializer: each particle's rotation draws a uniform
    // [-v, v] offset per axis on top of the 0x09 base (research/xim
    // ParticleInitializers.kt RotationVarianceInitializer).
    #[test]
    fn rotation_variance_spreads_each_axis_around_the_base() {
        let mut d = def(10.0, 1.0, 1);
        d.init_rotation = [0.1, 0.2, 0.3];
        d.rotation_variance = Some([0.05, 0.1, 0.15]);
        let mut g = live(d, 30.0);
        advance(&mut g, 3.0);
        assert_eq!(g.particles.len(), 6);
        let bounds = [
            (0.1f32 - 0.05f32, 0.1f32 + 0.05f32),
            (0.2f32 - 0.1f32, 0.2f32 + 0.1f32),
            (0.3f32 - 0.15f32, 0.3f32 + 0.15f32),
        ];
        for p in &g.particles {
            let r = p.rotation;
            assert!(
                (bounds[0].0 - 1e-6..=bounds[0].1 + 1e-6).contains(&r.x)
                    && (bounds[1].0 - 1e-6..=bounds[1].1 + 1e-6).contains(&r.y)
                    && (bounds[2].0 - 1e-6..=bounds[2].1 + 1e-6).contains(&r.z),
                "each axis inside base ± bound (one f32 rounding of slack): {r:?}"
            );
        }
        assert!(
            g.particles
                .windows(2)
                .any(|w| w[0].rotation != w[1].rotation),
            "the variance is a per-particle draw, not a constant"
        );
    }

    #[test]
    fn rotation_without_variance_is_exactly_the_base() {
        let mut d = def(0.0, 1.0, 1);
        d.init_rotation = [0.1, 0.2, 0.3];
        let mut g = live(d, 30.0);
        advance(&mut g, 1.0);
        assert_eq!(g.particles.len(), 1);
        assert_eq!(g.particles[0].rotation, Vec3::from_array([0.1, 0.2, 0.3]));
    }

    #[test]
    fn auto_run_keeps_emitting_past_window() {
        let mut g = live(def(2.0, 1.0, 1), 3.0);
        g.auto_run = true;
        for _ in 0..30 {
            advance(&mut g, 1.0);
        }
        assert!(
            !g.particles.is_empty(),
            "auto-run generators never stop emitting"
        );
    }

    // Reference census of synmob 2745, 789 and 1102 (kuluu-next-w7r7.57, .26 and .20): an actor
    // auto-run generator whose period outlasts its element life ends with its first burst.
    #[test]
    fn actor_auto_run_ends_after_one_burst_when_period_outlasts_life() {
        let owner = Entity::from_raw_u32(1).unwrap();
        let burnt_out = |life: f32, period: f32| {
            let mut g = live(def(life, period, 1), 0.0);
            g.auto_run = true;
            g.auto_owner = Some((owner, *b"w1r3"));
            // The first burst lands at one period; stop midway between its expiry and the next.
            for _ in 0..((period + life + (period - life) / 2.0) as u32) {
                advance(&mut g, 1.0);
            }
            actor_auto_run_burnt_out(&g)
        };
        assert!(burnt_out(40.0, 80.0), "period 80 over life 40 ends");
        assert!(!burnt_out(80.0, 40.0), "overlapping bursts keep it alive");
        assert!(!burnt_out(0.0, 49.0), "a singleton keeps its element");
    }

    // A celestial billboard: continuous singleton, additive, one live particle whose colour
    // is what the sun/moon opcodes drive.
    fn celestial(def: ParticleGeneratorDef) -> LiveGenerator {
        let mut g = live(def, 1.0);
        g.auto_run = true;
        g.particles.push(Particle {
            birth_order: 0,
            pos: Vec3::ZERO,
            spawn_pos: Vec3::ZERO,
            spawn_origin: Vec3::ZERO,
            vel: Vec3::ZERO,
            age_frames: 0.0,
            life_frames: 1.0,
            ended: false,
            rgb: Vec3::from_slice(&g.def.init_color[..3]),
            color_transform: None,
            unlit_rgb: None,
            copied_alpha: None,
            scale: Vec2::ONE,
            rotation_seed: Vec3::ZERO,
            scale_seed: Vec2::ONE,
            scale_vel: Vec2::ZERO,
            scale_z: 1.0,
            scale_z_seed: 1.0,
            scale_z_vel: 0.0,
            rotation: Vec3::ZERO,
            spin: Vec3::ZERO,
            rel_vel: Vec3::ZERO,
            motion: None,
            bank: Default::default(),
            occlusion_alpha: None,
            osc: None,
            id: 0,
            child_gens: Vec::new(),
            lingering: false,
            pending_child_factories: Vec::new(),
            cloud: Vec::new(),
            uv: Vec2::ZERO,
            uv_seed: Vec2::ZERO,
            birth: None,
        });
        g
    }

    fn retail_assets(file_id: u32) -> Option<ActionAssets> {
        let root = ffxi_dat::archive::open_test_install()?;
        let loc = match root.resolve(file_id) {
            Ok(loc) => loc,
            Err(err) => {
                eprintln!("skipping: file {file_id} is not in this install ({err})");
                return None;
            }
        };
        let path = loc.path_under(&root);
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(err) => {
                eprintln!("skipping: {} unreadable ({err})", path.display());
                return None;
            }
        };
        Some(crate::scheduler_runtime::parse_action_bytes(&bytes).1)
    }

    fn view(rot: Quat) -> CameraView {
        CameraView {
            rot,
            pos: Vec3::ZERO,
        }
    }

    // The zone/celestial FFXI->Bevy fold `spawn_zone_particle_generator` installs.
    const ZONE_VEL_BASIS: Vec3 = Vec3::new(1.0, -1.0, -1.0);

    fn axial_celestial(init_scale: [f32; 3], local: Vec3) -> LiveGenerator {
        let mut d = def(1.0, 1.0, 1);
        d.billboard = ParticleBillboard::Camera;
        d.init_scale = init_scale;
        let mut g = celestial(d);
        g.particles[0].scale_z = init_scale[2];
        g.particles[0].scale_z_seed = init_scale[2];
        g.vel_basis = ZONE_VEL_BASIS;
        // The glow domes this stands in for are solids; `local` is one dome vertex.
        g.template = SpriteTemplate {
            positions: vec![local],
            uvs: vec![[0.0, 0.0]],
            indices: vec![0, 0, 0],
            colors: vec![Vec4::ONE],
            normals: Vec::new(),
            parts: Vec::new(),
        };
        g.particles[0].scale_z = init_scale[2];
        g
    }

    fn rebuilt(g: &LiveGenerator, cam: CameraView) -> (Vec<Vec3>, Vec<Vec4>) {
        use bevy::mesh::VertexAttributeValues::{Float32x3, Float32x4};
        let mut mesh = empty_mesh();
        rebuild_mesh(g, cam, &CelestialClock::default(), &mut mesh);
        let Some(Float32x3(pos)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else {
            panic!("rebuilt mesh has f32x3 positions");
        };
        let Some(Float32x4(col)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR) else {
            panic!("rebuilt mesh has f32x4 colours");
        };
        (
            pos.iter().copied().map(Vec3::from_array).collect(),
            col.iter().copied().map(Vec4::from_array).collect(),
        )
    }

    #[test]
    fn a_lit_element_scales_its_vertex_colour_by_the_area_light() {
        use bevy::mesh::VertexAttributeValues::Float32x4;
        let mut g = celestial(ParticleGeneratorDef {
            lit: true,
            ..Default::default()
        });
        g.vel_basis = Vec3::ONE;
        g.template = SpriteTemplate {
            positions: vec![Vec3::ZERO; 3],
            uvs: vec![[0.0, 0.0]; 3],
            indices: vec![0, 1, 2],
            colors: vec![Vec4::new(0.5, 0.5, 0.5, 0.25); 3],
            normals: vec![Vec3::Y, Vec3::NEG_Y, Vec3::Y],
            parts: Vec::new(),
        };
        let colours = |g: &LiveGenerator, diffuse: f32| {
            let clock = CelestialClock {
                element_light: ElementLight {
                    ambient: Vec3::splat(0.25),
                    lights: [
                        (Vec3::Y, Vec3::splat(diffuse)),
                        (Vec3::NEG_Y, Vec3::splat(diffuse / 2.0)),
                    ],
                },
                ..Default::default()
            };
            let mut mesh = empty_mesh();
            rebuild_mesh(g, view(Quat::IDENTITY), &clock, &mut mesh);
            let Some(Float32x4(col)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR) else {
                panic!("rebuilt mesh has f32x4 colours");
            };
            col.iter().map(|c| Vec4::from_array(*c)).collect::<Vec<_>>()
        };

        let lit = colours(&g, 0.5);
        assert!(lit[0].abs_diff_eq(Vec4::new(0.375, 0.375, 0.375, 0.25), 1e-6));
        assert!(lit[1].abs_diff_eq(Vec4::new(0.25, 0.25, 0.25, 0.25), 1e-6));
        // D3D saturates the lit colour before the texture stages.
        assert!(colours(&g, 4.0)[0].abs_diff_eq(Vec4::new(1.0, 1.0, 1.0, 0.25), 1e-6));

        g.def.lit = false;
        assert!(colours(&g, 0.5)
            .iter()
            .all(|c| c.abs_diff_eq(Vec4::new(0.5, 0.5, 0.5, 0.25), 1e-6)));
    }

    // The reference transforms a lit element's normal by the world-view inverse transpose and
    // sets NORMALIZENORMALS only for the specular class
    // (docs/particle-weighted-mesh-colour-gain-observations-20261219.json). A small element
    // scale therefore lengthens the normal, and N.L saturates on a face turned toward a light.
    #[test]
    fn a_lit_element_keeps_its_normal_unnormalised_across_the_element_scale() {
        use bevy::mesh::VertexAttributeValues::Float32x4;
        let mut g = celestial(ParticleGeneratorDef {
            lit: true,
            ..Default::default()
        });
        g.vel_basis = Vec3::ONE;
        g.particles[0].scale = Vec2::new(0.02, 0.02);
        g.particles[0].scale_z = 0.03;
        g.template = SpriteTemplate {
            positions: vec![Vec3::ZERO; 3],
            uvs: vec![[0.0, 0.0]; 3],
            indices: vec![0, 1, 2],
            colors: vec![Vec4::new(0.5, 0.5, 0.5, 0.25); 3],
            normals: vec![Vec3::Y, Vec3::NEG_Y, Vec3::X],
            parts: Vec::new(),
        };
        let colours = |g: &LiveGenerator, ambient: f32, diffuse: Vec3| {
            let clock = CelestialClock {
                element_light: ElementLight {
                    ambient: Vec3::splat(ambient),
                    lights: [(Vec3::Y, diffuse), (Vec3::NEG_Y, Vec3::ZERO)],
                },
                ..Default::default()
            };
            let mut mesh = empty_mesh();
            rebuild_mesh(g, view(Quat::IDENTITY), &clock, &mut mesh);
            let Some(Float32x4(col)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR) else {
                panic!("rebuilt mesh has f32x4 colours");
            };
            col.iter().map(|c| Vec4::from_array(*c)).collect::<Vec<_>>()
        };

        // |N| = 1 / 0.02 = 50 on the y axis: 0.01 * 50 = 0.5, ambient 0.25, material 0.5.
        let lit = colours(&g, 0.25, Vec3::splat(0.01));
        assert!(lit[0].abs_diff_eq(Vec4::new(0.375, 0.375, 0.375, 0.25), 1e-5));
        assert!(lit[1].abs_diff_eq(Vec4::new(0.125, 0.125, 0.125, 0.25), 1e-5));
        assert!(lit[2].abs_diff_eq(Vec4::new(0.125, 0.125, 0.125, 0.25), 1e-5));

        // N.L saturates the lit colour at 1.0, with no upper clamp on the dot product.
        let bright = colours(&g, 0.25, Vec3::splat(0.5));
        assert!(bright[0].abs_diff_eq(Vec4::new(1.0, 1.0, 1.0, 0.25), 1e-5));

        // The model fit scales the same axes the position uses.
        g.model_fit = Vec3::splat(2.0);
        let fitted = colours(&g, 0.25, Vec3::splat(0.01));
        assert!(fitted[0].abs_diff_eq(Vec4::new(0.25, 0.25, 0.25, 0.25), 1e-5));

        // A zero scale axis stays finite.
        g.model_fit = Vec3::ONE;
        g.particles[0].scale = Vec2::new(0.0, 0.02);
        let flat = colours(&g, 0.25, Vec3::splat(0.01));
        assert!(flat.iter().all(|c| c.is_finite()));
    }

    fn d3m_with_normals(color: [f32; 4], normals: [[f32; 3]; 3]) -> ffxi_dat::d3m::D3m {
        ffxi_dat::d3m::D3m {
            name: *b"ele_",
            num_triangles: 1,
            material_count: 1,
            texture_name: *b"ele_ice nami    ",
            entries: Vec::new(),
            vertices: normals
                .iter()
                .map(|&normal| ffxi_dat::d3m::D3mVertex {
                    pos: [0.0; 3],
                    normal,
                    color,
                    uv: [0.0; 2],
                })
                .collect(),
        }
    }

    // A lit D3m element shades each vertex by its own normal, so faces turned from the light
    // fall to the ambient share instead of keeping the flat vertex colour.
    #[test]
    fn a_lit_d3m_element_shades_its_faces_by_their_normals() {
        use bevy::mesh::VertexAttributeValues::Float32x4;
        let raw = 128.0 / 255.0;
        let mesh = d3m_with_normals(
            [raw; 4],
            [[0.0, 1.0, 0.0], [0.0, -1.0, 0.0], [1.0, 0.0, 0.0]],
        );
        let template = sprite_template(&mesh).expect("one triangle");
        assert_eq!(template.normals, vec![Vec3::Y, Vec3::NEG_Y, Vec3::X]);

        let mut g = celestial(ParticleGeneratorDef {
            lit: true,
            ..Default::default()
        });
        g.vel_basis = Vec3::ONE;
        g.template = template;
        let clock = CelestialClock {
            element_light: ElementLight {
                ambient: Vec3::splat(0.25),
                lights: [(Vec3::Y, Vec3::splat(0.75)), (Vec3::Y, Vec3::ZERO)],
            },
            ..Default::default()
        };
        let mut built = empty_mesh();
        rebuild_mesh(&g, view(Quat::IDENTITY), &clock, &mut built);
        let Some(Float32x4(col)) = built.attribute(Mesh::ATTRIBUTE_COLOR) else {
            panic!("rebuilt mesh has f32x4 colours");
        };
        let col: Vec<Vec4> = col.iter().map(|c| Vec4::from_array(*c)).collect();
        assert!(col[0].abs_diff_eq(Vec4::new(raw, raw, raw, raw), 1e-6));
        assert!(col[1].abs_diff_eq(Vec4::new(raw * 0.25, raw * 0.25, raw * 0.25, raw), 1e-6));
        assert!(col[2].abs_diff_eq(col[1], 1e-6));
    }

    // A zone-load D3m holds its colour doubled (byte/128). The reference clamps the doubled
    // byte at 0xFF in the vertex buffer, so the light scales 1.0, not the unclamped value.
    #[test]
    fn element_light_scales_the_saturated_doubled_d3m_colour() {
        let light = ElementLight {
            ambient: Vec3::splat(0.5),
            lights: [(Vec3::Y, Vec3::ZERO); 2],
        };
        let doubled = Vec4::new(1.5, 0.25, 2.0, 1.0);
        let lit = light.shade(doubled, Vec3::Y);
        assert!(lit.abs_diff_eq(Vec4::new(0.5, 0.125, 0.5, 1.0), 1e-6));
    }

    // The Ice Elemental (model 9) draws its crystal body as D3m elements. Its resident `ele0`
    // body generator sets the lighting bit, but the specular class draws it unlit. The linked
    // `ele_` mesh supplies the unit normals that the class reads for its environment layer.
    // Skips without a retail install.
    #[test]
    fn real_dat_ice_elemental_body_is_an_unlit_specular_d3m_with_normals() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let file_id = kuluu_render_actors::look_resolver::npc_dat_id(9);
        let path = root
            .resolve(file_id)
            .expect("model 9 resolves")
            .path_under(&root);
        let bytes = std::fs::read(path).expect("installed model 9");
        let chunk = |kind: ffxi_dat::ChunkKind, name: &[u8; 4]| {
            ffxi_dat::walk(&bytes)
                .filter_map(Result::ok)
                .find(|c| &c.name == name && ffxi_dat::ChunkKind::from_u8(c.kind) == Some(kind))
        };
        let ele0 = chunk(ffxi_dat::ChunkKind::Generator, b"ele0")
            .and_then(|c| ParticleGeneratorDef::parse(c.data).ok().flatten())
            .expect("model 9 declares ele0");
        assert!(ele0.specular_element && !ele0.lit && ele0.auto_run);
        assert_eq!(ele0.mesh_id, *b"ele_");

        let mesh = chunk(ffxi_dat::ChunkKind::D3m, b"ele_")
            .and_then(|c| ffxi_dat::d3m::D3m::parse(c.name, c.data).ok())
            .expect("model 9 holds the ele_ D3m");
        let template = sprite_template(&mesh).expect("ele_ has vertices");
        assert_eq!(template.normals.len(), template.positions.len());
        assert!(template
            .normals
            .iter()
            .all(|n| (n.length() - 1.0).abs() < 1e-3));
    }

    // At 13:45 in sunny weather, Batallia Downs (zone 105) has a landscape ambient near 0.43.
    // The element ambient is that same value, as the reference sets one D3DRS_AMBIENT for
    // both. Skips without a retail install.
    #[test]
    fn real_dat_batallia_daylight_element_ambient_is_the_terrain_ambient() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let zone_file = ffxi_dat::zone_dat::effective_zone_dat_file_id(Some(105), None)
            .expect("zone 105 has a DAT");
        let zone_path = root
            .resolve(zone_file)
            .expect("zone 105 resolves")
            .path_under(&root);
        let sets = ffxi_dat::weather::collect_zone_weather_sets(
            &std::fs::read(zone_path).expect("installed zone 105"),
        );
        let rec = ffxi_dat::weather::sample_weather(&sets.by_type[b"suny"].outdoor, 13 * 60 + 45)
            .expect("suny records");
        let terrain = Vec3::from_slice(&rec.ambient_landscape[..3]);
        let light = ElementLight::from_zone(&kuluu_render_gfx::weather::ZoneDirectionalLighting {
            valid: true,
            ambient_landscape: terrain,
            ..Default::default()
        });
        assert_eq!(light.ambient, terrain);
        assert!(light.ambient.min_element() > 0.4 && light.ambient.max_element() < 0.5);
    }

    // The same rebuild, reading D (template colour) and F (per-particle factor) as separate
    // attributes — the shader runs the table against both.
    fn rebuilt_colors_and_factors(g: &LiveGenerator, cam: CameraView) -> (Vec<Vec4>, Vec<Vec4>) {
        use bevy::mesh::VertexAttributeValues::Float32x4;
        let mut mesh = empty_mesh();
        // These tests assert authored fixed-function factors; the wash-alpha slider multiplies
        // them on the D3m path, so pin a neutral lift (the default carries the box's seed).
        let clock = CelestialClock {
            wash_alpha_lift: 1.0,
            ..CelestialClock::default()
        };
        rebuild_mesh(g, cam, &clock, &mut mesh);
        let Some(Float32x4(col)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR) else {
            panic!("rebuilt mesh has f32x4 colours");
        };
        let Some(Float32x4(fac)) = mesh.attribute(Mesh::ATTRIBUTE_TANGENT) else {
            panic!("rebuilt mesh has f32x4 particle factors");
        };
        (
            col.iter().copied().map(Vec4::from_array).collect(),
            fac.iter().copied().map(Vec4::from_array).collect(),
        )
    }

    // research/xim Particle.kt computeParticleSpaceOrientationTransform + 548-569 — BillBoardType::Camera orients the particle in the
    // world so mesh-local +X points at the eye. Drawing it as a screen billboard instead turns
    // the sun/moon glow dome's symmetry axis sideways (kuluu-fjd3).
    #[test]
    fn camera_billboard_points_mesh_local_x_at_the_camera() {
        const PARALLEL_TOLERANCE: f32 = 1e-4;
        let g = axial_celestial([1.0; 3], Vec3::X);
        for cam_pos in [
            Vec3::new(900.0, 0.0, 0.0),
            Vec3::new(0.0, 700.0, 0.0),
            Vec3::new(0.0, -700.0, 0.0),
            Vec3::new(0.0, 0.0, -12.0),
            Vec3::new(3.0, 4.0, 5.0),
        ] {
            let (positions, _) = rebuilt(
                &g,
                CameraView {
                    rot: Quat::IDENTITY,
                    pos: cam_pos,
                },
            );
            let offset = positions[0].normalize();
            assert!(
                (offset.dot(cam_pos.normalize()) - 1.0).abs() < PARALLEL_TOLERANCE,
                "cam {cam_pos} gave axis {offset}",
            );
        }
    }

    // The authored z-scale is a real third axis on a camera billboard — retail's
    // ScaleInitializer writes all three (research/xim ParticleInitializers.kt) and file
    // 104's `weat/suny/sun1` authors [40, 30, 100]. A screen sprite drops it; an axial dome
    // must not.
    // Unverified: no pinned handler is recorded
    // (docs/reference-citation-effects-particle2-contracts.json).
    #[test]
    fn camera_billboard_applies_the_authored_z_scale() {
        const Z_SCALE: f32 = 100.0;
        let mut g = axial_celestial([40.0, 30.0, Z_SCALE], Vec3::Z);
        g.particles[0].scale = Vec2::new(40.0, 30.0);
        let (positions, _) = rebuilt(
            &g,
            CameraView {
                rot: Quat::IDENTITY,
                pos: Vec3::new(900.0, 0.0, 0.0),
            },
        );
        assert!((positions[0].length() - Z_SCALE).abs() < 1e-3);
    }

    // Clarion Call's flare `fl01` authors scale (0, 0.4, 0.4) and grows y and z alike. The
    // reference census reads (0, 1.48, 1.48) at age 16.
    #[test]
    fn a_camera_billboard_grows_its_own_z_scale() {
        const RATE: f32 = 0.07;
        let mut g = axial_celestial([0.0, 0.4, 0.4], Vec3::Z);
        g.particles[0].scale_vel = Vec2::new(0.0, RATE);
        g.particles[0].scale_z_vel = RATE;
        g.def.max_life_frames = 70.0;
        g.particles[0].life_frames = 70.0;
        advance(&mut g, 16.0);
        let draw = particle_draw(&g, &g.particles[0], &CelestialClock::default());
        let z = depth_scale(&g, true, &draw);
        assert!((z - (0.4 + 16.0 * RATE)).abs() < 1e-4, "{z}");
    }

    // The Enigmatic Footprints generator `kir0` (file 52621) links `kr_a`, a quad at x = 0
    // with y and z in +-4.
    #[test]
    fn a_yz_sprite_quad_turns_its_face_to_the_view() {
        const SCALE: [f32; 3] = [0.5, 0.25, 0.125];
        let mut g = axial_celestial(SCALE, Vec3::ZERO);
        g.particles[0].scale = Vec2::new(SCALE[0], SCALE[1]);
        g.template = SpriteTemplate {
            positions: vec![
                Vec3::new(0.0, -4.0, -4.0),
                Vec3::new(0.0, 4.0, -4.0),
                Vec3::new(0.0, 4.0, 4.0),
                Vec3::new(0.0, -4.0, 4.0),
            ],
            uvs: vec![[0.0, 0.0]; 4],
            indices: vec![0, 1, 2, 0, 2, 3],
            colors: vec![Vec4::ONE; 4],
            normals: Vec::new(),
            parts: Vec::new(),
        };
        let (positions, _) = rebuilt(
            &g,
            CameraView {
                rot: Quat::IDENTITY,
                pos: Vec3::new(0.0, 0.0, 900.0),
            },
        );
        let lo = positions.iter().copied().reduce(Vec3::min).unwrap();
        let hi = positions.iter().copied().reduce(Vec3::max).unwrap();
        let extent = hi - lo;
        assert!(
            extent.z.abs() < 1e-4,
            "the quad lies in the view plane: {extent:?}"
        );
        assert!((extent.x - 8.0 * SCALE[2]).abs() < 1e-4, "{extent:?}");
        assert!((extent.y - 8.0 * SCALE[1]).abs() < 1e-4, "{extent:?}");
    }

    // Mirrors what `spawn_zone_particle_generator` wires up for a generator declared in a zone
    // DAT, so the guard below reads the same geometry the running client would.
    fn zone_generator(assets: &ActionAssets, name: &[u8; 4]) -> LiveGenerator {
        let def = *assets
            .particle_defs
            .get(name)
            .expect("the zone DAT declares the generator");
        let mut images = Assets::<Image>::default();
        let (template, sprite_frames, _, draw_path) = resolve_zone_mesh(
            assets,
            assets.particle_def_dirs[name],
            &def,
            &mut images,
            false,
        )
        .expect("its linked mesh resolves");
        let mut g = celestial(def);
        g.template = template;
        g.sprite_frames = sprite_frames;
        g.draw_path = draw_path;
        g.orientation = particle_orientation(&g.def);
        g.actor_local = false;
        g.vel_basis = ZONE_VEL_BASIS;
        g
    }

    #[test]
    fn roster_falcons_follow_their_authored_point_lists() {
        let Some(assets) = retail_assets(83935) else {
            return;
        };
        for (name, route) in [(b"tobi", b"lin1"), (b"tob1", b"line"), (b"tob2", b"lin2")] {
            let mut g = zone_generator(&assets, name);
            assert_eq!(g.def.point_list_position, Some(([0; 4], *route)));
            assert!(g.def.point_list_updater);
            assert_eq!(g.sprite_frames.len(), 2);
            g.tracks = GeneratorTracks::resolve(&g.def, *b"tobi", &assets, None);
            let open = weighted::weights(&g, 0.01, 0.0, 0.0).unwrap();
            let folded = weighted::weights(&g, 0.5 / 30.0, 0.0, 0.0).unwrap();
            assert!(g.template.positions.iter().enumerate().any(|(i, _)| {
                let a = weighted::vertex(&g.sprite_frames, &open, i).0;
                let b = weighted::vertex(&g.sprite_frames, &folded, i).0;
                a.distance(b) > 0.25
            }));
            let path = &assets.point_lists[&(*b"tobi", *route)];
            let p = &g.particles[0];
            let start = track_position(&g, p, 0.0);
            let middle = track_position(&g, p, 0.5);
            let expected = (Vec3::from_array(path.sample(0.5))
                - Vec3::from_array(path.sample(0.0)))
                * g.vel_basis;
            assert!(expected.length() > 10.0);
            assert!((middle - start - expected).length() < 0.001);
        }
    }

    #[test]
    fn mamook_fish_link_the_point_lists_of_the_enclosing_directory() {
        let Some(assets) = retail_assets(165) else {
            return;
        };
        for (name, list, first) in [
            (b"sak1", b"saka", [-125.45, 0.0, -34.78]),
            (b"sak2", b"saka", [-125.45, 0.0, -34.78]),
        ] {
            let def = assets.particle_def(*b"saka", name).expect("fish generator");
            assert_eq!(def.point_list_position, Some(([0; 4], *list)));
            let tracks = GeneratorTracks::resolve(def, *b"saka", &assets, None);
            let (path, _) = tracks.point_path.expect("linked point list");
            assert!(Vec3::from_array(path.sample(0.0)).distance(Vec3::from_array(first)) < 0.01);
        }
        let def = assets
            .particle_def(*b"saka", b"sak3")
            .expect("fish generator");
        assert_eq!(def.point_list_position, Some(([0; 4], *b"sak1")));
        let tracks = GeneratorTracks::resolve(def, *b"saka", &assets, None);
        assert!(tracks.point_path.is_some());
    }

    // The shipped zone DATs put two unrelated kinds of mesh behind a Camera generator. ROM 210's
    // `sun0` links the `suns` MMB dome, a solid authored around its x axis (extent 11.4 x 50.0 x
    // 49.5) — the case the aim-at-eye rotation describes. ROM 230's `bun4` links the `chob`
    // sprite sheet, a 2 x 2 xy quad whose z extent is exactly 0; aiming its local +X at the eye
    // puts its one face along the view ray and it draws edge-on, so it keeps the screen
    // billboard (kuluu-fjd3). Skips without a retail install.
    #[test]
    fn every_camera_element_aims_its_turned_mesh_at_the_eye() {
        const SUN_DOME: (u32, [u8; 4]) = (210, *b"sun0");
        // Flat XY quads turned -pi/2 about y: a zone sprite sheet and the model 2825 death flare.
        const FLAT_QUADS: [(u32, [u8; 4]); 3] =
            [(230, *b"bun4"), (53120, *b"fs02"), (53120, *b"ppp1")];
        // A YZ quad with no authored rotation.
        const YZ_QUAD: (u32, [u8; 4]) = (52621, *b"kir0");
        // Inside bun4's sec3 0x2E draw-distance band (near 20 / far 30), beyond which the sheet
        // is culled from the draw list.
        const EYE_DISTANCE: f32 = 15.0;
        const FACING: f32 = 0.999;

        let generator = |(file, name): (u32, [u8; 4])| {
            let assets = retail_assets(file)?;
            let mut g = zone_generator(&assets, &name);
            g.particles[0].rotation = Vec3::from_array(g.def.init_rotation);
            Some((name, g))
        };
        let Some((_, dome)) = generator(SUN_DOME) else {
            return;
        };
        let mut quads = Vec::new();
        for gen in FLAT_QUADS.into_iter().chain([YZ_QUAD]) {
            let Some(found) = generator(gen) else {
                return;
            };
            quads.push(found);
        }

        let eye = |pos: Vec3| CameraView {
            rot: Quat::IDENTITY,
            pos,
        };
        assert!(is_axial_camera_billboard(&dome));
        assert_ne!(
            rebuilt(&dome, eye(Vec3::Z * EYE_DISTANCE)).0,
            rebuilt(&dome, eye(Vec3::Z * -EYE_DISTANCE)).0,
            "the dome's drawn vertices move with the eye"
        );
        for (name, g) in &quads {
            let name = String::from_utf8_lossy(name);
            assert_eq!(g.def.billboard, ParticleBillboard::Camera, "{name}");
            assert!(is_axial_camera_billboard(g), "{name}");
            for dir in [Vec3::Z, Vec3::X, Vec3::new(1.0, 1.0, 1.0).normalize()] {
                let (positions, _) = rebuilt(g, eye(dir * EYE_DISTANCE));
                let normal = (positions[1] - positions[0])
                    .cross(positions[2] - positions[0])
                    .normalize();
                assert!(
                    normal.dot(dir).abs() > FACING,
                    "{name} faces an eye along {dir}, normal {normal}"
                );
            }
        }
    }

    // A generator spawned under an actor root writes vertices in the root's frame. Its aim
    // must use the eye seen from that frame, so the same quad faces the same world eye.
    #[test]
    fn an_actor_local_camera_element_aims_at_the_eye_in_its_frame() {
        const FACING: f32 = 0.999;
        let mut g = axial_celestial([1.0; 3], Vec3::ZERO);
        g.particles[0].scale = Vec2::ONE;
        g.particles[0].rotation = Vec3::new(0.0, -std::f32::consts::FRAC_PI_2, 0.0);
        g.template = SpriteTemplate {
            positions: vec![
                Vec3::new(-1.0, -1.0, 0.0),
                Vec3::new(1.0, -1.0, 0.0),
                Vec3::new(1.0, 1.0, 0.0),
            ],
            uvs: vec![[0.0, 0.0]; 3],
            indices: vec![0, 1, 2],
            colors: vec![Vec4::ONE; 3],
            normals: Vec::new(),
            parts: Vec::new(),
        };
        g.actor_local = true;
        g.vel_basis = Vec3::ONE;
        let root = Transform::from_translation(Vec3::new(5.0, 0.0, -3.0))
            .with_rotation(Quat::from_rotation_y(0.7))
            .with_scale(Vec3::new(1.0, -1.0, -1.0));
        g.entity_world = GlobalTransform::from(root);
        let eye = Vec3::new(5.0, 2.0, 12.0);
        let (positions, _) = rebuilt(
            &g,
            CameraView {
                rot: Quat::IDENTITY,
                pos: eye,
            },
        );
        let world: Vec<Vec3> = positions
            .iter()
            .map(|&v| g.entity_world.transform_point(v))
            .collect();
        let normal = (world[1] - world[0]).cross(world[2] - world[0]).normalize();
        let toward_eye = (eye - root.translation).normalize();
        assert!(
            normal.dot(toward_eye).abs() > FACING,
            "normal {normal}, eye direction {toward_eye}"
        );
    }

    // The San d'Oria Mog House (myroom 289, file 389) lights its hearth with zone generator
    // `lig1`, an additive glow on the untextured MMB shell `dn00` drawn over the brick back.
    // It must ride the untextured MMB table and linearise its additive sum; adding the gamma
    // value as linear light drew the opening as a flat pale panel. Skips without a retail
    // install.
    #[test]
    fn mog_house_hearth_glow_linearises_its_additive_sum() {
        const SANDORIA_MOG_HOUSE: u32 = 389;
        const HEARTH_GLOW_MESH: [u8; 4] = *b"dn00";
        let Some(assets) = retail_assets(SANDORIA_MOG_HOUSE) else {
            return;
        };
        let root = ffxi_dat::archive::open_test_install().expect("retail_assets opened it");
        let bytes = std::fs::read(root.resolve(SANDORIA_MOG_HOUSE).unwrap().path_under(&root))
            .expect("retail_assets read it");
        let def = ffxi_dat::walk(&bytes)
            .filter_map(Result::ok)
            .filter(|c| {
                ffxi_dat::ChunkKind::from_u8(c.kind) == Some(ffxi_dat::ChunkKind::Generator)
            })
            .filter_map(|c| ParticleGeneratorDef::parse(c.data).ok().flatten())
            .find(|d| d.mesh_id == HEARTH_GLOW_MESH)
            .expect("file 389 declares the hearth glow generator");
        assert!(def.auto_run);
        assert_eq!(def.blend, ffxi_dat::particle_gen::ParticleBlend::Additive);

        let mut images = Assets::<Image>::default();
        let (_, _, tex, path) = resolve_zone_mesh(&assets, NO_LOCAL_DIR, &def, &mut images, false)
            .expect("dn00 resolves");
        assert_eq!(path, D3mDrawPath::MmbUntextured);
        assert!(tex.is_none(), "dn00 carries no texture name");
        let material = FfxiParticleMaterial::for_def(&def, tex, 0, path);
        assert_eq!(
            material.data.params.w,
            crate::ffxi_particle_material::PATH_MMB_UNTEXTURED_ADD
        );
    }

    // Op 0x90 truncates each byte times its light channel and keeps the low 8 bits.
    #[test]
    fn environment_lit_truncates_and_wraps_each_byte() {
        let grey = Vec3::splat(128.0 / 255.0);
        let lit = environment_lit(grey, Vec3::new(1.3137, 0.0, 2.5));
        assert_eq!(lit.x, 168.0 / 255.0);
        assert_eq!(lit.y, 0.0);
        assert_eq!(lit.z, f32::from(320u32 as u8) / 255.0);
    }

    // Only an `environment_lit` generator takes the zone light, once at each element's birth.
    #[test]
    fn only_environment_lit_generators_take_the_weather_light() {
        let mut sim = ParticleSimulator::default();
        sim.set_environment_light(Some(Vec3::splat(0.5)));
        for lit in [true, false] {
            let mut d = def(0.0, 1.0, 1);
            d.init_color = [0.5, 0.5, 0.5, 1.0];
            d.environment_lit = lit;
            sim.generators.push(live(d, 0.0));
        }
        advance_simulator(&mut sim, 1.0);
        let born: Vec<f32> = sim
            .generators
            .iter()
            .map(|g| g.particles[0].rgb.x)
            .collect();
        assert_eq!(born, vec![64.0 / 255.0, 0.5]);
    }

    // Actor DATs hold auto-run generators that need a target: `cat_/kir0` (file 67518) uses
    // attach mode 13, so it waits for a stage. The Waypoint's `port/yri1` (file 52715) uses mode
    // 1 and starts with the model. Skips without a retail install.
    #[test]
    fn real_dat_actor_auto_start_skips_target_bound_generators() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let generator = |file_id: u32, name: &[u8; 4]| {
            let bytes = std::fs::read(root.resolve(file_id).ok()?.path_under(&root)).ok()?;
            ffxi_dat::walk(&bytes)
                .filter_map(Result::ok)
                .filter(|c| &c.name == name)
                .filter(|c| {
                    ffxi_dat::ChunkKind::from_u8(c.kind) == Some(ffxi_dat::ChunkKind::Generator)
                })
                .find_map(|c| ParticleGeneratorDef::parse(c.data).ok().flatten())
        };
        let kir0 = generator(67518, b"kir0").expect("file 67518 declares cat_/kir0");
        assert!(kir0.auto_run);
        assert_eq!(kir0.attach_mode, 13);
        assert_eq!(ActorAutoStart::of(&kir0), None);
        let yri1 = generator(52715, b"yri1").expect("file 52715 declares port/yri1");
        assert_eq!(ActorAutoStart::of(&yri1), Some(ActorAutoStart::ModelLoad));
    }

    // Only an axial camera billboard reorients with the eye position, so only it may put the
    // camera translation in the rebuild key; every other generator would rebuild its mesh on
    // every step the camera takes (kuluu-b5nt).
    #[test]
    fn only_the_axial_camera_billboard_keys_on_camera_position() {
        let clock = CelestialClock::default();
        let at = |g: &LiveGenerator, x: f32| {
            mesh_key(
                g,
                CameraView {
                    rot: Quat::IDENTITY,
                    pos: Vec3::new(x, 0.0, 0.0),
                },
                &clock,
            )
        };
        let axial = axial_celestial([1.0; 3], Vec3::X);
        assert_ne!(at(&axial, 10.0), at(&axial, 20.0));

        let mut screen = axial_celestial([1.0; 3], Vec3::X);
        screen.def.billboard = ParticleBillboard::Xyz;
        assert_eq!(at(&screen, 10.0), at(&screen, 20.0));
    }

    // A sec2 0x96 track is sampled at the Vana'diel day fraction, whatever the element's age.
    #[test]
    fn day_position_track_follows_the_day_fraction() {
        let mut d = def(60.0, 1.0, 0);
        d.position_track_day = [false, true, false];
        let mut g = live(d, 0.0);
        g.tracks.position_y = Some(ffxi_dat::particle_gen::KeyFrameTrack {
            curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
            points: vec![(0.0, 0.0), (1.0, 4.0)],
        });
        emit(&mut g, 60.0);
        let y_at = |g: &mut LiveGenerator, day_fraction: f32| {
            g.day_fraction = day_fraction;
            track_local(g, &g.particles[0], 0.0).y
        };
        let moved = y_at(&mut g, 0.75) - y_at(&mut g, 0.25);
        assert!((moved - 2.0).abs() < 1e-5, "{moved}");
    }

    // The element's drawn axes, with the camera at the origin looking along its default.
    fn drawn_orient(g: &LiveGenerator) -> ElementOrient {
        let clock = CelestialClock::default();
        let p = &g.particles[0];
        let draw = particle_draw(g, p, &clock);
        let cam = CameraView {
            rot: Quat::IDENTITY,
            pos: Vec3::ZERO,
        };
        element_orient(
            g,
            p,
            &draw,
            cam,
            Vec3::ZERO,
            draw_basis_matrix(g, cam.rot),
            false,
        )
    }

    fn fixed_element(mut d: ParticleGeneratorDef, rotation: Vec3) -> LiveGenerator {
        d.camera_billboard = false;
        d.billboard = ParticleBillboard::None;
        d.init_rotation = rotation.to_array();
        let mut g = live(d, 100.0);
        g.orientation = particle_orientation(&g.def);
        emit(&mut g, 60.0);
        g
    }

    // Billboard word bit 0x200 builds the element Euler as ZYX (ROM9/0/9.DAT
    // f_en/door/has0/pb31, word 0x1200).
    #[test]
    fn billboard_bit_0x200_turns_the_drawn_element_by_zyx() {
        let angles = Vec3::new(0.4, 0.6, 0.8);
        for zyx in [false, true] {
            let mut d = def(60.0, 1.0, 0);
            d.euler_zyx = zyx;
            let g = fixed_element(d, angles);
            let want = if zyx {
                Quat::from_euler(EulerRot::ZYX, angles.z, angles.y, angles.x)
            } else {
                Quat::from_euler(EulerRot::XYZ, angles.x, angles.y, angles.z)
            };
            for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
                assert!(drawn_orient(&g).apply(axis).distance(want * axis) < 1e-5);
            }
        }
    }

    // Billboard word bit 0x02 scales along the parent axes after the rotation (ROM9/0/13.DAT
    // f_ma/effe/fal1/3lbc, word 0x3).
    #[test]
    fn billboard_bit_0x02_scales_after_the_element_rotation() {
        use std::f32::consts::FRAC_PI_4;
        let scale = Vec3::new(2.0, 1.0, 1.0);
        let turn = Vec3::new(0.0, 0.0, FRAC_PI_4);
        let turned = Quat::from_rotation_z(FRAC_PI_4) * Vec3::X;

        let mut d = def(60.0, 1.0, 0);
        let g = fixed_element(d, turn);
        let before = drawn_orient(&g).element(Vec3::X, scale);
        assert!(before.distance(turned * 2.0) < 1e-5, "{before}");

        d.scale_after_rotation = true;
        let g = fixed_element(d, turn);
        let after = drawn_orient(&g).element(Vec3::X, scale);
        assert!(after.distance(turned * scale) < 1e-5, "{after}");
    }

    #[test]
    fn movement_orientation_maps_local_x_onto_the_motion() {
        assert_eq!(movement_orientation(Vec3::ZERO, false), Quat::IDENTITY);
        for m in [
            Vec3::X,
            Vec3::Z,
            Vec3::new(0.3, 0.5, 0.8),
            Vec3::new(-0.5, -0.4, 0.2),
        ] {
            let x = movement_orientation(m, false) * Vec3::X;
            assert!(x.distance(m.normalize()) < 1e-4, "{m}: {x}");
            let flat = movement_orientation(m, true) * Vec3::X;
            let want = Vec3::new(m.x, 0.0, m.z).normalize();
            assert!(flat.distance(want) < 1e-4, "{m}: {flat}");
        }
        let down = movement_orientation(Vec3::new(0.0, -1.0, 0.0), false);
        assert!((down * Vec3::X).distance(Vec3::NEG_Y) < 1e-4);
    }

    // One movement element, born at the origin and not yet updated.
    fn movement_element(mut d: ParticleGeneratorDef) -> LiveGenerator {
        d.camera_billboard = false;
        d.billboard = ParticleBillboard::Movement;
        let mut g = live(d, 100.0);
        emit(&mut g, 60.0);
        g.stopped = true;
        g
    }

    // Element 0's local axes as the camera sees them (x right, y up, z toward the viewer).
    fn view_axes(g: &LiveGenerator, cam_rot: Quat, scale: Vec3) -> [Vec3; 3] {
        let p = &g.particles[0];
        let draw = particle_draw(g, p, &CelestialClock::default());
        let cam = view(cam_rot);
        let orient = element_orient(
            g,
            p,
            &draw,
            cam,
            Vec3::ZERO,
            draw_basis_matrix(g, cam_rot),
            false,
        );
        [Vec3::X, Vec3::Y, Vec3::Z].map(|axis| cam_rot.inverse() * orient.element(axis, scale))
    }

    fn pitched_camera(heading: f32, pitch_degrees: f32) -> Quat {
        Quat::from_rotation_y(heading) * Quat::from_rotation_x(-pitch_degrees.to_radians())
    }

    fn basis_element(basis: DrawBasis, rotation: Vec3) -> LiveGenerator {
        let mut d = def(60.0, 1.0, 0);
        d.draw_basis = basis;
        let mut g = fixed_element(d, rotation);
        g.vel_basis = WORLD_PARTICLE_VEL_BASIS;
        g
    }

    // Word bit 0x2000: element Y stays on the screen vertical at any pitch, and element X follows
    // the camera heading with its screen-vertical part removed
    // (docs/particle-camera-ring-velocity-rotation-billboard-contracts-20261220.md, "Setup
    // dword").
    #[test]
    fn heading_basis_keeps_element_y_vertical_on_screen() {
        let g = basis_element(DrawBasis::Heading, Vec3::ZERO);
        for pitch in [0.0, 30.0] {
            for heading in [0.0, 0.7] {
                let cam = pitched_camera(heading, pitch);
                // The fixed mesh still follows the camera under a view basis.
                assert_eq!(element_view(&g, cam, Vec3::ZERO).rot, cam);
                let [x, y, _] = view_axes(&g, cam, Vec3::ONE);
                assert!(y.distance(Vec3::Y) < 1e-5, "{pitch} {heading}: {y}");
                let world_x = cam.inverse() * Vec3::X;
                let expected = Vec3::new(world_x.x, 0.0, world_x.z);
                assert!(
                    x.distance(expected) < 1e-5,
                    "{pitch} {heading}: {x} {expected}"
                );
            }
        }
    }

    // Both bits: X and Z take the heading reduction and Y the world vertical. With word bit 0x02
    // the scale applies after the element's rotation, so a quarter roll that lays X onto Y takes
    // Y's scale, not X's.
    #[test]
    fn heading_vertical_basis_composes_with_scale_after_rotation() {
        let mut g = basis_element(
            DrawBasis::HeadingVertical,
            Vec3::new(0.0, 0.0, std::f32::consts::FRAC_PI_2),
        );
        g.def.scale_after_rotation = true;
        let cam = pitched_camera(0.7, 30.0);
        let [x, _, _] = view_axes(&g, cam, Vec3::new(2.0, 1.0, 1.0));
        let world_down = cam.inverse() * Vec3::NEG_Y;
        assert!(x.distance(world_down) < 1e-5, "{x} {world_down}");
    }

    // The Identity basis keeps the generator frame and lays the element on the screen axes;
    // the unframed one drops the frame as well.
    #[test]
    fn identity_basis_turns_with_the_frame_and_unframed_does_not() {
        let quarter = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
        let cam = pitched_camera(0.7, 30.0);
        for (basis, expected) in [
            (DrawBasis::Identity, Vec3::Y),
            (DrawBasis::Unframed, Vec3::X),
        ] {
            let mut g = basis_element(basis, Vec3::ZERO);
            g.vel_basis = Vec3::ONE;
            g.frame_rot = quarter;
            let [x, _, _] = view_axes(&g, cam, Vec3::ONE);
            assert!(x.distance(expected) < 1e-5, "{basis:?}: {x}");
        }
    }

    // Word 0x4040: the movement basis lays element +X along the motion, and the Vertical draw
    // basis then reads that vector: X is camera right and Z the way back to the viewer, whatever
    // the heading.
    #[test]
    fn movement_type_with_the_vertical_basis_applies_the_builder_first() {
        for (velocity, expected) in [([1.0, 0.0, 0.0], Vec3::X), ([0.0, 0.0, 1.0], Vec3::Z)] {
            let mut d = def(60.0, 1.0, 0);
            d.init_velocity = velocity;
            d.draw_basis = DrawBasis::Vertical;
            let mut g = movement_element(d);
            advance(&mut g, 1.0);
            for heading in [0.0, 0.7] {
                let [x, _, _] = view_axes(&g, pitched_camera(heading, 30.0), Vec3::ONE);
                assert!(x.distance(expected) < 1e-5, "{velocity:?} {heading}: {x}");
            }
        }
    }

    // The 0x3B shifted angles, then the movement builder, then the Vertical basis: a quarter turn
    // about y lays element X onto Z, the builder for motion along -Z turns that to +X, and the
    // basis draws it as camera right.
    #[test]
    fn shifted_rotation_applies_before_the_builder_and_the_draw_basis() {
        let mut d = def(60.0, 1.0, 0);
        d.init_velocity = [0.0, 0.0, -1.0];
        d.incremental_rotation = Some([0.0, std::f32::consts::FRAC_PI_2, 0.0]);
        d.draw_basis = DrawBasis::Vertical;
        let mut g = movement_element(d);
        advance(&mut g, 1.0);
        let [x, _, _] = view_axes(&g, pitched_camera(0.7, 30.0), Vec3::ONE);
        assert!(x.distance(Vec3::X) < 1e-5, "{x}");
    }

    // The element's drawn local +X without its own Euler: where the movement basis puts it.
    fn drawn_heading(g: &LiveGenerator) -> Vec3 {
        let orient = drawn_orient(g);
        orient.apply(orient.spin.inverse() * Vec3::X)
    }

    // A position track moves the element up while its velocity points along x.
    #[test]
    fn movement_billboard_follows_the_displacement_not_the_velocity() {
        let mut d = def(60.0, 1.0, 0);
        d.init_velocity = [1.0, 0.0, 0.0];
        d.position_updater = false;
        let mut g = movement_element(d);
        g.tracks.position_y = Some(ffxi_dat::particle_gen::KeyFrameTrack {
            curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
            points: vec![(0.0, 0.0), (1.0, 4.0)],
        });
        advance(&mut g, 1.0);
        let heading = drawn_heading(&g);
        assert!(heading.distance(Vec3::Y) < 1e-4, "{heading}");
    }

    // A velocity without sec3 0x02 moves nothing, so the basis is the identity.
    #[test]
    fn movement_billboard_of_a_still_element_has_no_basis() {
        let mut d = def(60.0, 1.0, 0);
        d.init_velocity = [0.0, 1.0, 0.0];
        d.position_updater = false;
        let mut g = movement_element(d);
        advance(&mut g, 1.0);
        let heading = drawn_heading(&g);
        assert!(heading.distance(Vec3::X) < 1e-5, "{heading}");
    }

    #[test]
    fn velocity_rotation_updater_turns_a_movement_billboard_with_the_motion() {
        let mut d = def(100.0, 1.0, 0);
        d.camera_billboard = false;
        d.billboard = ParticleBillboard::Movement;
        let mut g = turning_velocity(d);
        advance(&mut g, 1.0);
        advance(&mut g, 1.0);
        let heading = drawn_heading(&g);
        let motion = g.particles[0].vel.normalize();
        assert!(heading.distance(motion) < 1e-4, "{heading} {motion}");
    }

    // A streak element moving along +x with the camera on +z: x along the motion, the quad plane
    // facing the camera.
    #[test]
    fn streak_billboard_runs_along_the_motion_and_faces_the_camera() {
        let mut d = def(60.0, 1.0, 0);
        d.init_velocity = [1.0, 0.0, 0.0];
        d.movement_streak = true;
        let mut g = movement_element(d);
        advance(&mut g, 1.0);
        let orient = drawn_orient(&g);
        let (x, y) = (orient.apply(Vec3::X), orient.apply(Vec3::Y));
        assert!(x.distance(Vec3::X) < 1e-5, "{x}");
        assert!(y.distance(Vec3::NEG_Y) < 1e-5, "{y}");
        assert!(x.cross(y).dot(Vec3::Z).abs() > 1.0 - 1e-5);
    }

    // hi14's g140 shape: a Movement billboard whose ±π x-variance must fan the burst out of one ray —
    // the screen-billboard fold stacked every band on the same line (the single-ray crit).
    #[test]
    fn movement_billboard_fans_the_rotation_variance_out() {
        let mut d = def(10.0, 1.0, 3);
        d.billboard = ParticleBillboard::Movement;
        d.camera_billboard = false;
        d.init_velocity = [0.0; 3];
        d.rotation_variance = Some([std::f32::consts::PI, 0.0, 0.0]);
        let mut g = live(d, 100.0);
        g.template.positions = vec![
            Vec3::new(-1.0, -0.5, 0.0),
            Vec3::new(1.0, -0.5, 0.0),
            Vec3::new(0.0, 0.5, 0.0),
        ];
        advance(&mut g, 1.0);
        assert_eq!(g.particles.len(), 4);
        let (pos, _) = rebuilt(&g, view(Quat::IDENTITY));
        // First vertex of each band: the x-rotation tilts it out of the XY plane by -0.05·sin(θ).
        let zs: Vec<f32> = pos.iter().step_by(3).map(|p| p.z).collect();
        let spread = (zs.iter().cloned().fold(f32::INFINITY, f32::min)
            - zs.iter().cloned().fold(f32::NEG_INFINITY, f32::max))
        .abs();
        assert!(spread > 1e-3, "the bands fan out: {zs:?}");
    }

    // ge10's shape: an Xz sheet streak along local +X, turned -pi/2 about z. Its long axis must
    // stand along world up whatever the camera does, and its width must follow camera right.
    #[test]
    fn xz_billboard_keeps_world_vertical_and_faces_the_camera_horizontally() {
        let mut d = def(10.0, 1.0, 1);
        d.billboard = ParticleBillboard::Xz;
        d.draw_basis = DrawBasis::Vertical;
        d.camera_billboard = false;
        d.init_velocity = [0.0; 3];
        d.base_position = [0.0; 3];
        d.init_scale = [1.0, 1.0, 1.0];
        d.init_rotation = [0.0, 0.0, -std::f32::consts::FRAC_PI_2];
        assert_eq!(particle_orientation(&d), None);
        let mut g = live(d, 100.0);
        g.vel_basis = WORLD_PARTICLE_VEL_BASIS;
        g.template.positions = vec![
            Vec3::ZERO,
            Vec3::new(2.0, 0.0, 0.0),
            Vec3::new(0.0, 0.5, 0.0),
        ];
        advance(&mut g, 1.0);
        assert!(!g.particles.is_empty());

        for cam in [
            Quat::IDENTITY,
            Quat::from_rotation_y(0.9),
            Quat::from_rotation_y(-2.0) * Quat::from_rotation_x(-0.6),
        ] {
            let (pos, _) = rebuilt(&g, view(cam));
            let long = pos[1] - pos[0];
            let wide = pos[2] - pos[0];
            assert!(
                (long - Vec3::new(0.0, 2.0, 0.0)).length() < 1e-4,
                "{cam:?}: {long:?}"
            );
            assert!(
                (wide - cam * Vec3::X * 0.5).length() < 1e-4,
                "{cam:?}: {wide:?}"
            );
        }
    }

    // The sun/moon domes are untextured meshes whose whole shape is a vertex-alpha ramp (128 at
    // the centre to 0 at the rim). Folding the per-particle factor into that colour on the CPU
    // flattens the ramp; the mesh carries D (template, verbatim) and F (factor) as separate
    // attributes and ffxi_particle.wesl runs the table against both. Nothing is rescaled here:
    // F.a is def()'s raw init alpha byte (0.5), held for the whole life — independent of
    // progress, on every draw path.
    #[test]
    fn mmb_additive_keeps_the_vertex_alpha_gradient() {
        const VERTEX_ALPHAS: [f32; 3] = [1.0, 0.75, 0.0];
        let mut g = axial_celestial([1.0; 3], Vec3::X);
        g.template.positions = vec![Vec3::X; VERTEX_ALPHAS.len()];
        g.template.uvs = vec![[0.0, 0.0]; VERTEX_ALPHAS.len()];
        g.template.indices = vec![0, 1, 2];
        g.template.colors = VERTEX_ALPHAS
            .iter()
            .map(|&a| Vec4::new(1.0, 1.0, 1.0, a))
            .collect();

        let cam = CameraView {
            rot: Quat::IDENTITY,
            pos: Vec3::new(900.0, 0.0, 0.0),
        };

        for path in [D3mDrawPath::Mmb, D3mDrawPath::D3m] {
            g.draw_path = path;
            let (colors, factors) = rebuilt_colors_and_factors(&g, cam);
            for ((c, f), a) in colors.iter().zip(factors).zip(VERTEX_ALPHAS) {
                assert!(
                    (c.w - a).abs() < 1e-6,
                    "{path:?} colour keeps the vertex ramp: {}",
                    c.w
                );
                assert!(
                    (f[3] - expected_factor_alpha(g.def.init_color[3])).abs() < 1e-6,
                    "{path:?} factor is the raw init alpha byte: {}",
                    f[3]
                );
            }
        }
    }

    fn ramp(from: f32, to: f32) -> KeyFrameTrack {
        KeyFrameTrack {
            curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
            points: vec![(0.0, from), (1.0, to)],
        }
    }

    // research/xim ParticleGeneratorParser.kt sec3Handler — the ClockValueUpdater curves are
    // sampled at the Vana'diel day fraction, so a celestial particle's colour tracks the
    // clock, NOT its own life progress. This is the sun's authored dawn/noon/dusk ramp;
    // sampling it by life would freeze the disc at the curve's opening value forever, since
    // a continuous singleton is re-emitted at progress 0 every frame.
    #[test]
    fn time_of_day_curves_sample_the_clock_not_particle_life() {
        let mut def = def(1.0, 1.0, 1);
        def.blend = ffxi_dat::particle_gen::ParticleBlend::Blend;
        def.init_color = [1.0, 1.0, 1.0, 1.0];
        def.tod_color_driven = [true, false, false, false];
        let mut g = celestial(def);
        g.tracks.tod_color[0] = Some(ramp(0.0, 1.0));

        // The particle never ages (life_frames == 1, age 0), so any change here is the clock.
        let at = |day_fraction: f32| {
            drawn_factor(
                &g,
                &CelestialClock {
                    day_fraction,
                    ..Default::default()
                },
            )
            .x
        };
        let (dawn, dusk) = (at(0.25), at(0.75));
        assert!(
            dusk > dawn,
            "red channel must follow the day fraction: {dawn} -> {dusk}"
        );
    }

    #[test]
    fn a_repeating_time_of_day_track_runs_once_in_each_repeat_of_the_day() {
        const HOURLY: u16 = 24;
        let mut def = def(1.0, 1.0, 1);
        def.tod_color_driven = [false, false, false, true];
        let mut g = celestial(def);
        g.tracks.tod_color[TOD_ALPHA_CHANNEL] = Some(ramp(0.0, 1.0));
        let at = |g: &LiveGenerator, day_fraction: f32| {
            let clock = CelestialClock {
                day_fraction,
                ..Default::default()
            };
            particle_draw(g, &g.particles[0], &clock).fade / g.alpha_scale
        };

        assert!(
            (at(&g, 0.25) - 0.25).abs() < 1e-5,
            "count 0: the day fraction"
        );
        g.def.tod_color_track_repeats[TOD_ALPHA_CHANNEL] = HOURLY;
        assert!(at(&g, 0.25).abs() < 1e-5);
        assert!((at(&g, 0.26) - 0.24).abs() < 1e-5);
    }

    // sec3 0x5A replaces the element scale from its ordering key: grw1's wash (init scale 1,
    // sort offset -2, [0.2, 0.2, 0.2, 5, 0.003]) draws at 0.2 near the camera and grows past
    // a key of 5 (kuluu-next-fk50.152).
    #[test]
    fn order_key_scale_replaces_the_scale_by_camera_depth() {
        let mut def = def(1.0, 1.0, 1);
        def.sort_offset = -2.0;
        def.order_key_scale = Some(ffxi_dat::particle_gen::OrderKeyScale {
            base: [0.2; 3],
            threshold: 5.0,
            slope: 0.003,
        });
        let mut g = celestial(def);
        let clock = CelestialClock::default();
        let element = particle_world(&g, &g.particles[0]);
        let at_depth = |g: &mut LiveGenerator, depth: f32| {
            g.view_depth_axis = Some((element + Vec3::Z * depth, Vec3::NEG_Z));
            let draw = particle_draw(g, &g.particles[0], &clock);
            (draw.scale, draw.order_scale_z)
        };
        assert_eq!(at_depth(&mut g, 4.0), (Vec2::splat(0.2), Some(0.2)));
        let (far, far_z) = at_depth(&mut g, 30.0);
        assert!((far.x - 0.269).abs() < 1e-5 && far.x == far.y, "{far}");
        assert_eq!(far_z, Some(far.x));
        g.view_depth_axis = None;
        assert_eq!(
            particle_draw(&g, &g.particles[0], &clock).scale,
            Vec2::splat(0.2)
        );
    }

    // sec3 0x59 turns the element from its ordering key: the Selbina pier lamp flare (sort offset
    // -3, 5 degrees for each yalm).
    #[test]
    fn order_key_roll_turns_the_element_by_camera_depth() {
        let mut def = def(1.0, 1000.0, 1);
        def.sort_offset = -3.0;
        def.order_key_roll = Some(ffxi_dat::particle_gen::OrderKeyRoll {
            per_key: 5f32.to_radians(),
            phase: 0.0,
        });
        let mut g = celestial(def);
        g.particles[0].life_frames = 1000.0;
        let element = particle_world(&g, &g.particles[0]);
        for (depth, degrees) in [(15.0, -120.0f32), (23.0, -80.0)] {
            g.view_depth_axis = Some((element + Vec3::Z * depth, Vec3::NEG_Z));
            update_elements(&mut g, 0..1, 1.0);
            let got = g.particles[0].rotation.z.to_degrees();
            assert!((got - degrees).abs() < 0.01, "{depth}: {got}");
        }
    }

    // sec3 0x40..0x42 arm the sec2 0x64..0x66 time-of-day scale tracks: each armed axis is
    // replaced by its track sampled at the day fraction, not the particle's life. An unarmed
    // axis keeps its own scale even when a track id is present.
    #[test]
    fn time_of_day_scale_tracks_replace_the_armed_axes() {
        let mut g = axial_celestial([40.0, 30.0, 100.0], Vec3::new(0.0, 0.0, 1.0));
        g.def.tod_scale_driven = [false, true, true];
        g.particles[0].scale = Vec2::new(40.0, 30.0);
        g.tracks.tod_scale = [None, Some(ramp(10.0, 20.0)), Some(ramp(50.0, 90.0))];
        assert!(is_axial_camera_billboard(&g));

        let clock = CelestialClock {
            day_fraction: 0.5,
            ..Default::default()
        };
        let draw = particle_draw(&g, &g.particles[0], &clock);
        assert_eq!(
            draw.scale,
            Vec2::new(40.0, 15.0),
            "y follows its track, x keeps 40"
        );
        assert_eq!(draw.tod_scale_z, Some(70.0));
        assert_eq!(
            depth_scale(&g, true, &draw),
            70.0,
            "z replaces the init 100"
        );

        let later = CelestialClock {
            day_fraction: 0.75,
            ..Default::default()
        };
        let draw = particle_draw(&g, &g.particles[0], &later);
        assert_eq!(draw.scale.y, 17.5);
        assert_eq!(depth_scale(&g, true, &draw), 80.0);

        // A clock change moves the mesh key, so the drawn mesh rebuilds.
        let cam = view(Quat::IDENTITY);
        assert!(needs_rebuild(
            &mesh_key(&g, cam, &clock),
            &mesh_key(&g, cam, &later)
        ));

        // With no updater armed, nothing is resolved and the init scale stands.
        let mut plain = axial_celestial([40.0, 30.0, 100.0], Vec3::new(0.0, 0.0, 1.0));
        plain.def.tod_scale_tracks = [None, Some(*b"k003"), Some(*b"k004")];
        plain.particles[0].scale = Vec2::new(40.0, 30.0);
        let draw = particle_draw(&plain, &plain.particles[0], &clock);
        assert_eq!(draw.scale, Vec2::new(40.0, 30.0));
        assert_eq!(depth_scale(&plain, true, &draw), 100.0);
    }

    // FFXiMain.dll writes the life-progress sample of the sec2 0x29 track into a fixed mesh's
    // scale z, as it does for x and y. A time-of-day z track, when armed, still wins.
    #[test]
    fn life_progress_z_track_scales_a_fixed_mesh_depth() {
        const LIFE: f32 = 30.0;
        let mut d = def(LIFE, 1.0, 1);
        d.camera_billboard = false;
        d.billboard = ParticleBillboard::None;
        d.init_scale = [2.0, 2.0, 1.0];
        let mut g = celestial(d);
        g.orientation = particle_orientation(&g.def);
        assert!(g.orientation.is_some(), "a fixed-orientation mesh");
        g.tracks.scale_z = Some(KeyFrameTrack {
            curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
            points: vec![(0.0, 0.0), (0.5, 2.0), (1.0, 4.0)],
        });
        g.particles[0].life_frames = LIFE;
        let clock = CelestialClock::default();
        let z_at = |g: &LiveGenerator, age: f32| {
            let mut p = g.particles[0].clone();
            p.age_frames = age;
            depth_scale(g, false, &particle_draw(g, &p, &clock))
        };

        assert_eq!(z_at(&g, 0.0), 1.0, "key 0 is seeded from the init z-scale");
        assert_eq!(z_at(&g, LIFE / 2.0), 2.0);
        assert_eq!(z_at(&g, LIFE), 4.0);

        g.def.tod_scale_driven[2] = true;
        g.tracks.tod_scale[2] = Some(ramp(7.0, 7.0));
        assert_eq!(z_at(&g, LIFE / 2.0), 7.0, "the time-of-day track wins");
    }

    // The Eschan Confluence's `sen0` (model 2490, DAT 52785): init scale [0.01, 0.01, 1], a
    // velocity in x and y only, and no z track.
    #[test]
    fn growth_in_x_leaves_an_axial_billboards_depth_alone() {
        let mut g = axial_celestial([0.01, 0.01, 1.0], Vec3::new(0.0, 0.0, 1.0));
        g.particles[0].scale = Vec2::new(3.9, 0.5);
        let draw = particle_draw(&g, &g.particles[0], &CelestialClock::default());
        assert_eq!(depth_scale(&g, true, &draw), 1.0);
    }

    // A weighted-mesh element is a 3-D solid under a Movement billboard, so its depth axis
    // takes the particle's z scale: the init z-scale plus the 0x10 z variance draw. The
    // reference reports gyj2's fish at init 0.025 + a draw of the 0.005 bound.
    #[test]
    fn weighted_mesh_depth_takes_the_particle_z_scale() {
        let mut d = def(30.0, 1.0, 1);
        d.mesh_kind = ParticleMeshKind::WeightedMesh;
        d.billboard = ParticleBillboard::Movement;
        d.init_scale = [0.015, 0.015, 0.025];
        d.scale_variance = Some([0.005, 0.005, 0.005]);
        let mut g = live(d, 1000.0);
        advance(&mut g, 1.0);
        let p = &g.particles[0];
        assert!(
            (0.025..=0.030 + 1e-6).contains(&p.scale_z),
            "z scale {}",
            p.scale_z
        );
        let clock = CelestialClock::default();
        let draw = particle_draw(&g, p, &clock);
        assert_eq!(draw.scale_z, p.scale_z);
        assert_eq!(
            depth_scale(&g, is_axial_camera_billboard(&g), &draw),
            p.scale_z
        );
    }

    // The wasp nest's death shards (hive/hiv0) are solid meshes under a Movement billboard. The
    // reference element scale reads 0.105 0.085 0.085: the depth axis is scaled like y, so an
    // unscaled depth draws them as long spikes.
    #[test]
    fn movement_billboard_solid_takes_the_particle_z_scale() {
        for billboard in [
            ParticleBillboard::Movement,
            ParticleBillboard::MovementHorizontal,
        ] {
            let mut d = def(30.0, 1.0, 1);
            d.billboard = billboard;
            d.init_scale = [0.09, 0.07, 0.07];
            let mut g = live(d, 1000.0);
            advance(&mut g, 1.0);
            let clock = CelestialClock::default();
            let draw = particle_draw(&g, &g.particles[0], &clock);
            assert_eq!(depth_scale(&g, is_axial_camera_billboard(&g), &draw), 0.07);
        }
    }

    // East Ronfaure's riverbed gyj2 generator draws its weighted-mesh fish through the
    // weighted-mesh element class: op 0x16 colour 3a3a3a, blend byte 0x44, and no
    // TEXTUREFACTOR alpha promotion
    // (docs/particle-weighted-mesh-colour-gain-observations-20261219.json). The live
    // reference factor is 803a3a3a at full and 573a3a3a..5b3a3a3a while fading.
    #[test]
    fn real_dat_east_ronfaure_gyj2_tfactor_keeps_the_element_colour_and_alpha() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let file_id = ffxi_dat::zone_dat::effective_zone_dat_file_id(Some(101), None)
            .expect("zone 101 has a DAT");
        let path = root
            .resolve(file_id)
            .expect("zone 101 resolves")
            .path_under(&root);
        let bytes = std::fs::read(path).expect("installed zone 101");
        let def = ffxi_dat::walk(&bytes)
            .filter_map(Result::ok)
            .find(|c| {
                ffxi_dat::ChunkKind::from_u8(c.kind) == Some(ffxi_dat::ChunkKind::Generator)
                    && &c.name == b"gyj2"
            })
            .and_then(|c| ParticleGeneratorDef::parse(c.data).ok().flatten())
            .expect("DAT 201 declares gyj2");
        assert_eq!(def.mesh_kind, ParticleMeshKind::WeightedMesh);
        assert!(def.lit);
        assert_eq!(def.blend_byte, D3M_BLEND_BYTE_44);
        let rgb = 0x3a as f32 / u8::MAX as f32;
        assert!(Vec3::from_slice(&def.init_color[..3]).distance(Vec3::splat(rgb)) < 1e-6);
        let full = 0x80 as f32 / u8::MAX as f32;
        assert_eq!(tfactor_alpha(&def, D3mDrawPath::D3m, full), full);
    }

    // Riverne B01's warp mesh `1wps` has a tiny pose 0 and the dome as pose 1. The reference
    // element of `gr05` reads weights (0, 1) at the warp point
    // (docs/riverne-warp-morph-sky-implement-1462-w86-20261223.json).
    #[test]
    fn weight_distance_band_picks_the_dome_pose_inside_its_near_distance() {
        let mut morphing = def(60.0, 1.0, 1);
        morphing.mesh_kind = ParticleMeshKind::WeightedMesh;
        morphing.weight_distance_band = Some(ffxi_dat::particle_gen::DrawDistanceBand {
            start: 11.0,
            full: 13.0,
            full_end: 60.0,
            end: 70.0,
        });
        let mut g = live(morphing, 60.0);
        let pose = || SpriteTemplate {
            positions: Vec::new(),
            uvs: Vec::new(),
            indices: Vec::new(),
            colors: Vec::new(),
            normals: Vec::new(),
            parts: Vec::new(),
        };
        g.sprite_frames = vec![pose(), pose()];
        let at = |distance| {
            let w = weighted::weights(&g, 0.0, 0.0, distance).unwrap();
            (w[0], w[1])
        };
        assert_eq!(at(6.8), (0.0, 1.0));
        assert_eq!(at(12.0), (0.5, 0.5));
        assert_eq!(at(30.0), (1.0, 0.0));
        assert_eq!(at(65.0), (0.5, 0.5));
        assert_eq!(at(80.0), (0.0, 1.0));
    }

    // Riverne B01's warp streamer `bqm2` sets billboard bit 0x200 with rotation x -90 degrees and
    // a z spin. The reference draws its XZ mesh in the screen plane at every spin angle
    // (docs/riverne-warp-streamer-star-view-implement-1462-w86-20261223.json).
    #[test]
    fn zyx_euler_order_keeps_the_streamer_mesh_in_the_screen_plane() {
        use std::f32::consts::FRAC_PI_2;
        let mut streamer = def(60.0, 1.0, 1);
        for spin in [0.0, 1.92, 4.0] {
            streamer.euler_zyx = true;
            let turned = element_euler(&streamer, -FRAC_PI_2, 0.0, spin);
            assert!((turned * Vec3::X).z.abs() < 1e-6, "{spin}");
            assert!((turned * Vec3::Z).z.abs() < 1e-6, "{spin}");
        }
        streamer.euler_zyx = false;
        let turned = element_euler(&streamer, -FRAC_PI_2, 0.0, 1.92);
        assert!((turned * Vec3::X).z.abs() > 0.5);
    }

    // At V10:44 the reference sets D3DRS_AMBIENT 00686771 for the East Ronfaure terrain and
    // element draws (docs/particle-weighted-mesh-colour-gain-observations-20261219.json). The
    // shared server weather at that capture was clod: Kuluu's ambient_landscape for the clod
    // record matches the reference within two encoded bytes.
    #[test]
    fn real_dat_east_ronfaure_ambient_matches_the_reference_at_1044() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let file_id = ffxi_dat::zone_dat::effective_zone_dat_file_id(Some(101), None)
            .expect("zone 101 has a DAT");
        let path = root
            .resolve(file_id)
            .expect("zone 101 resolves")
            .path_under(&root);
        let bytes = std::fs::read(path).expect("installed zone 101");
        let sets = ffxi_dat::weather::collect_zone_weather_sets(&bytes);
        let rec = sets
            .by_type
            .get(b"clod")
            .and_then(|s| ffxi_dat::weather::sample_weather(&s.outdoor, 10 * 60 + 44))
            .expect("cloudy record at 10:44");
        let expected = Vec3::new(0x68 as f32, 0x67 as f32, 0x71 as f32) / 255.0;
        let actual = Vec3::from_slice(&rec.ambient_landscape[..3]);
        assert!(
            actual.distance(expected) < 2.0 / 255.0,
            "ambient {actual:?}, reference {expected:?}"
        );
    }

    // The cast-aura streaks gn10..gn12 (ROM/0/0.DAT neri) each pulse one colour channel
    // through kn12 between 0 and 0.5 while the other two hold the 0x16 base.
    #[test]
    fn life_progress_colour_tracks_drive_their_channel() {
        const LIFE: f32 = 60.0;
        let mut d = def(LIFE, 1.0, 1);
        d.init_color = [0.5, 0.5, 0.5, 0.25];
        let mut g = celestial(d);
        g.particles[0].life_frames = LIFE;
        g.tracks.color[1] = Some(KeyFrameTrack {
            curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
            points: vec![(0.0, 0.0), (0.5, -0.2), (1.0, 0.4)],
        });
        let clock = CelestialClock::default();
        let rgb_at = |age: f32| {
            let mut p = g.particles[0].clone();
            p.age_frames = age;
            particle_draw(&g, &p, &clock).factor_rgb
        };

        assert_eq!(
            rgb_at(0.0),
            Vec3::splat(0.5),
            "key 0 is seeded from the base"
        );
        assert_eq!(
            rgb_at(LIFE / 2.0),
            Vec3::new(0.5, 0.0, 0.5),
            "a negative sample stores 0"
        );
        let end = rgb_at(LIFE);
        assert_eq!(
            (end.x, end.z),
            (0.5, 0.5),
            "untracked channels keep the base"
        );
        assert!((end.y - 0.4).abs() < 1e-6);
    }

    // ROM/0/0.DAT eis3/ge30 is the column the black-magic finish `shbk` raises around the
    // caster: init z-scale 1 and the z track ke35, which climbs to about 3.8 over its life. The
    // reference draws it taller than the caster's waist (kuluu-next-ptu4.12 evidence).
    #[test]
    fn real_dat_cast_finish_column_grows_along_its_z_track() {
        let Some(assets) = retail_global_effect_assets() else {
            return;
        };
        let Some(def) = assets
            .particle_defs_by_dir
            .get(&(*b"eis3", *b"ge30"))
            .copied()
        else {
            eprintln!("skipping: this install has no eis3/ge30");
            return;
        };
        assert_eq!(def.scale_z_track, Some(*b"ke35"));
        let mut g = celestial(def);
        g.orientation = particle_orientation(&def);
        g.tracks = GeneratorTracks::resolve(&def, *b"eis3", &assets, None);
        g.particles[0].life_frames = def.max_life_frames;
        let clock = CelestialClock::default();
        let z_at = |progress: f32| {
            let mut p = g.particles[0].clone();
            p.age_frames = progress * def.max_life_frames;
            depth_scale(&g, false, &particle_draw(&g, &p, &clock))
        };
        assert!(z_at(0.0) <= 1.0 + f32::EPSILON);
        assert!(z_at(0.6) > 1.8, "mid-life height {}", z_at(0.6));
        assert!(z_at(1.0) > 3.5, "end height {}", z_at(1.0));
    }

    // The Detonation skillchain DAT (spell table 0xCC6, ROM/13/12.DAT) opens with two gold rings,
    // ren_/rn00 and rn01. Each is a screen (Xyz) billboard of the flat XY quad `rn  `, so the
    // ring faces the camera around the target, as the reference draws it from an off-axis camera. Its x/y tracks rnx0 run 0 -> 0, seeded from the 1.7 init
    // scale, so the ring closes in on the target over its life instead of never drawing.
    #[test]
    fn real_dat_detonation_ring_faces_the_camera_and_closes_in() {
        const DETONATION_FILE_ID: u32 = 0xCC6;
        const DIR: [u8; 4] = *b"ren_";
        let Some(bytes) = zone_bytes(DETONATION_FILE_ID) else {
            return;
        };
        let assets = crate::scheduler_runtime::parse_action_bytes(&bytes).1;
        let Some(def) = assets.particle_defs_by_dir.get(&(DIR, *b"rn00")).copied() else {
            eprintln!("skipping: this install has no ren_/rn00");
            return;
        };
        assert_eq!(def.billboard, ParticleBillboard::Xyz);
        assert_eq!(particle_orientation(&def), None, "a screen billboard");
        let d3m = assets
            .d3ms_by_dir
            .get(&(DIR, def.mesh_id))
            .expect("the ring mesh ships beside its generator");
        let mut g = live_scheduled(def, def.max_life_frames, &assets);
        g.tracks = GeneratorTracks::resolve(&def, DIR, &assets, None);
        g.template = sprite_template(d3m).expect("ring quad");
        emit(&mut g, def.max_life_frames);
        let clock = ParticleSimulator::default().clock;
        let scale_at = |g: &LiveGenerator, progress: f32| {
            let mut p = g.particles[0].clone();
            p.age_frames = progress * def.max_life_frames;
            particle_draw(g, &p, &clock).scale.x
        };
        assert!((scale_at(&g, 0.0) - def.init_scale[0]).abs() < 1e-4);
        assert!(scale_at(&g, 0.25) > scale_at(&g, 0.75));
        assert!(scale_at(&g, 0.75) > 0.0);

        advance(&mut g, def.max_life_frames * 0.5);
        // An off-axis camera, turned and pitched down as the chase camera is.
        let cam = view(Quat::from_rotation_y(1.1) * Quat::from_rotation_x(-0.35));
        let mut mesh = empty_mesh();
        rebuild_mesh(&g, cam, &clock, &mut mesh);
        let positions: Vec<Vec3> = mesh
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .and_then(|v| v.as_float3())
            .expect("positions")
            .iter()
            .map(|p| Vec3::from_array(*p))
            .collect();
        let centre = positions.iter().copied().sum::<Vec3>() / positions.len() as f32;
        let forward = cam.rot * Vec3::NEG_Z;
        let up = cam.rot * Vec3::Y;
        let height = positions
            .iter()
            .map(|p| (*p - centre).dot(up).abs())
            .fold(0.0f32, f32::max);
        assert!(height > 0.1, "the ring has screen height: {height}");
        for p in &positions {
            let depth = (*p - centre).dot(forward);
            assert!(depth.abs() < 1e-4, "the ring plane faces the eye: {depth}");
        }
    }

    // Bind's target ring (stop/mbs0, ROM/12/3.DAT) is a screen billboard of a 12-bar mesh whose
    // bars run 4.0 long on mesh Z. The reference scales all three axes, so the 0.11 depth scale
    // makes each bar about 0.44 yalm long instead of the full 4.0.
    #[test]
    fn real_dat_bind_ring_bars_scale_with_the_depth_axis() {
        const BIND_FILE_ID: u32 = 3058;
        const DIR: [u8; 4] = *b"stop";
        let Some(bytes) = zone_bytes(BIND_FILE_ID) else {
            return;
        };
        let assets = crate::scheduler_runtime::parse_action_bytes(&bytes).1;
        let Some(def) = assets.particle_defs_by_dir.get(&(DIR, *b"mbs0")).copied() else {
            eprintln!("skipping: this install has no stop/mbs0");
            return;
        };
        let d3m = assets
            .d3ms_by_dir
            .get(&(DIR, def.mesh_id))
            .expect("the bar mesh ships beside its generator");
        let mut g = live_scheduled(def, def.max_life_frames, &assets);
        g.tracks = GeneratorTracks::resolve(&def, DIR, &assets, None);
        g.template = sprite_template(d3m).expect("bar mesh");
        emit(&mut g, def.max_life_frames);
        let clock = ParticleSimulator::default().clock;
        advance(&mut g, def.max_life_frames * 0.5);
        let mut p = g.particles[0].clone();
        p.age_frames = def.max_life_frames * 0.5;
        let z = depth_scale(&g, false, &particle_draw(&g, &p, &clock));
        assert!((z - def.init_scale[2]).abs() < 1e-4, "depth scale {z}");
        let cam = view(Quat::from_rotation_y(1.1) * Quat::from_rotation_x(-0.35));
        let mut mesh = empty_mesh();
        rebuild_mesh(&g, cam, &clock, &mut mesh);
        let positions: Vec<Vec3> = mesh
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .and_then(|v| v.as_float3())
            .expect("positions")
            .iter()
            .map(|p| Vec3::from_array(*p))
            .collect();
        assert_eq!(positions.len(), 12 * 6, "twelve bar quads");
        for bar in positions.chunks(6) {
            let len = bar[0].distance(bar[2]);
            assert!((0.3..0.6).contains(&len), "bar length {len}");
        }
    }

    // Bibiki Bay's weather DAT (file 104) authors weat/fine/sun3 with init scale (40, 30, 100)
    // and y/z time-of-day tracks k003/k004. The reference client draws it at these scales in
    // steady fine weather. Skips without an install that ships that generator.
    #[test]
    fn real_dat_bibiki_fine_sun3_scales_follow_the_day() {
        const BIBIKI_WEATHER: u32 = 104;
        let Some(bytes) = zone_bytes(BIBIKI_WEATHER) else {
            return;
        };
        let tree = ffxi_dat::chunk::walk_tree(&bytes);
        let Some(set) = ffxi_dat::weather::find_weat_set(&tree, *b"fine")
            .filter(|s| s.dir.chunk.name == *b"fine")
        else {
            eprintln!("skipping: file {BIBIKI_WEATHER} has no weat/fine");
            return;
        };
        let fine = set.dir;
        let Some((_, def)) = crate::celestial_particles::collect_celestial_defs(fine)
            .into_iter()
            .find(|(name, _)| name == b"sun3")
        else {
            eprintln!("skipping: file {BIBIKI_WEATHER} weat/fine has no sun3");
            return;
        };
        let assets = crate::celestial_particles::celestial_assets(set, &bytes);
        let mut g = celestial(def);
        g.tracks = GeneratorTracks::resolve(&def, NO_LOCAL_DIR, &assets, None);
        g.particles[0].scale = Vec2::new(def.init_scale[0], def.init_scale[1]);
        assert!(
            is_axial_camera_billboard(&g),
            "sun3 is an axial camera billboard"
        );

        for (hour, minute, expected) in [
            (16, 50, Vec3::new(40.0, 27.43, 37.84)),
            (17, 15, Vec3::new(40.0, 35.27, 61.78)),
            (17, 45, Vec3::new(40.0, 28.53, 91.04)),
            (18, 15, Vec3::new(40.0, 14.76, 87.20)),
        ] {
            let clock = CelestialClock {
                day_fraction: (hour * 60 + minute) as f32 / (24.0 * 60.0),
                ..Default::default()
            };
            let draw = particle_draw(&g, &g.particles[0], &clock);
            let drawn = draw.scale.extend(depth_scale(&g, true, &draw));
            let error = ((drawn - expected) / expected).abs().max_element();
            assert!(
                error < 0.02,
                "{hour:02}:{minute:02} sun3 scale {drawn} vs reference {expected}"
            );
        }
    }

    // research/xim Particle.kt getColor — day-of-week first, then moon phase, each a 2x
    // modulate that saturates at 1. Order matters because the modulate clamps: applying the
    // brighter table second cannot recover what the first one crushed.
    #[test]
    fn celestial_tints_apply_day_of_week_then_moon_phase_at_2x() {
        let mut def = def(1.0, 1.0, 1);
        def.blend = ffxi_dat::particle_gen::ParticleBlend::Blend;
        // Low enough that the 2x modulates do not saturate the channel and hide the tint.
        def.init_color = [0.2, 0.2, 0.2, 1.0];
        // A 2x modulate makes 0.5 the identity entry, so 0.25 is the one that halves.
        // Weekday 3 halves red, phase 6 halves it again: 0.2 * 0.5 * 0.5 = 0.05.
        def.day_of_week_color = Some(halves_red_at(3));
        def.moon_phase_color = Some(halves_red_at(6));
        let g = celestial(def);
        let clock = CelestialClock {
            day_fraction: 0.5,
            day_of_week: 3,
            moon_phase: 6,
            ..Default::default()
        };
        let untinted = celestial(blended_celestial_def());
        let plain = drawn_factor(&untinted, &clock).x;
        let tinted = drawn_factor(&g, &clock).x;
        assert!(
            (tinted - plain * 0.25).abs() < 1e-5,
            "two halving tables at 2x modulate should quarter the channel: {tinted} vs {plain}"
        );
    }

    // research/xim Particle.kt getColor modulates with Color.modulateInPlace (Color.kt),
    // which scales all four channels — dropping the tables' alpha lane leaves the lunar halo
    // lit at every moon phase instead of only around full moon.
    #[test]
    fn celestial_tints_modulate_alpha_not_just_rgb() {
        const IDENTITY: f32 = 0.5;
        let table = |alpha: f32| [IDENTITY, IDENTITY, IDENTITY, alpha];

        let alpha_at = |phase_alpha: Option<f32>| {
            let mut def = blended_celestial_def();
            if let Some(phase_alpha) = phase_alpha {
                def.day_of_week_color =
                    Some([table(IDENTITY); ffxi_dat::particle_gen::DAYS_OF_WEEK]);
                def.moon_phase_color =
                    Some([table(phase_alpha); ffxi_dat::particle_gen::MOON_PHASES]);
            }
            let g = celestial(def);
            particle_draw(
                &g,
                &g.particles[0],
                &CelestialClock {
                    day_fraction: 0.5,
                    day_of_week: 0,
                    moon_phase: 11,
                    ..Default::default()
                },
            )
            .factor_alpha
        };

        assert_eq!(
            alpha_at(Some(0.0)),
            0.0,
            "a zero-alpha phase entry hides the sprite"
        );
        assert!(
            (alpha_at(Some(IDENTITY)) - alpha_at(None)).abs() < 1e-5,
            "a 0.5 entry at 2x modulate is the identity"
        );
    }

    fn zone_bytes(file_id: u32) -> Option<Vec<u8>> {
        let root = ffxi_dat::archive::open_test_install()?;
        let location = root.resolve(file_id).ok()?;
        std::fs::read(location.path_under(&root)).ok()
    }

    fn moon_attached_def(bytes: &[u8], name: &[u8; 4]) -> ParticleGeneratorDef {
        ffxi_dat::chunk::walk(bytes)
            .flatten()
            .filter(|c| {
                c.name == *name
                    && ffxi_dat::ChunkKind::from_u8(c.kind) == Some(ffxi_dat::ChunkKind::Generator)
            })
            .find_map(|c| ParticleGeneratorDef::parse(c.data).ok().flatten())
            .filter(|d| d.attach_type == ffxi_dat::particle_gen::AttachType::Moon)
            .expect("zone DAT declares the Moon-attached generator")
    }

    fn phase_alpha(def: &ParticleGeneratorDef, moon_phase: usize) -> f32 {
        let g = celestial(*def);
        particle_draw(
            &g,
            &g.particles[0],
            // Neutral wash lift: the assertion is on the DAT's own alpha lane.
            &CelestialClock {
                day_fraction: 0.5,
                day_of_week: 0,
                moon_phase,
                wash_alpha_lift: 1.0,
                ..Default::default()
            },
        )
        .factor_alpha
    }

    // The shipped f_ro (zone DAT 210) tables: `kasa`, the lunar halo, carries a phase alpha
    // lane that is zero outside phases 5..=7, while the `moon` sprite's never drops below its
    // byte-108 entry. With the alpha lane dropped, the halo drew as a saturated disc ~20
    // degrees across that swamped the moon at every phase. Every value here is a raw D3DCOLOR
    // byte /255 and each tint table is one saturating 2x modulate (research/xim Particle.kt
    // getColor), weekday first then phase — the same chain particle_draw runs, so the expected
    // values mirror it in byte space. The drawn alpha is pinned to a value, not just "> 0",
    // so a halo that regressed to near-invisible near full moon also fails. Skips without a
    // retail install.
    #[test]
    fn zone_210_lunar_halo_is_dark_except_near_full_moon() {
        const F_RO: u32 = 210;
        // `kasa`'s phase alpha lane as shipped, dumped byte-for-byte from f_ro.
        const HALO_PHASE_ALPHA_BYTE: [u8; ffxi_dat::particle_gen::MOON_PHASES] =
            [0, 0, 0, 0, 0, 60, 128, 60, 0, 0, 0, 0];
        const ALPHA_EPS: f32 = 1e-6;

        let Some(bytes) = zone_bytes(F_RO) else {
            eprintln!("skipping: no retail DAT root (set FFXI_DAT_PATH)");
            return;
        };
        let halo = moon_attached_def(&bytes, b"kasa");
        assert_eq!(halo.init_color[3], 128.0 / 255.0);
        let sprite = moon_attached_def(&bytes, b"moon");
        assert_eq!(sprite.init_color[3], 128.0 / 255.0);
        let halo_table = halo
            .moon_phase_color
            .expect("the halo generator carries a moon-phase colour table");

        // particle_draw's tint chain in raw byte space: each present table is a saturating
        // 2x modulate, weekday (day 0 here) first, then the phase lane.
        let tinted = |def: &ParticleGeneratorDef, phase: usize| {
            let mut a = def.init_color[3];
            if let Some(t) = &def.day_of_week_color {
                a = (a * t[0][TOD_ALPHA_CHANNEL] * CELESTIAL_MODULATE).min(1.0);
            }
            if let Some(t) = &def.moon_phase_color {
                a = (a * t[phase][TOD_ALPHA_CHANNEL] * CELESTIAL_MODULATE).min(1.0);
            };
            a
        };

        for phase in 0..ffxi_dat::particle_gen::MOON_PHASES {
            let lane = HALO_PHASE_ALPHA_BYTE[phase] as f32 / u8::MAX as f32;
            assert!(
                (halo_table[phase][3] - lane).abs() < ALPHA_EPS,
                "halo alpha lane read back from the DAT, phase {phase}: \
                 {} vs {lane}",
                halo_table[phase][3]
            );

            let halo_alpha = phase_alpha(&halo, phase);
            let expected = expected_factor_alpha(tinted(&halo, phase));
            assert!(
                (halo_alpha - expected).abs() < ALPHA_EPS,
                "halo draws its DAT alpha lane, phase {phase}: {halo_alpha} vs {expected}"
            );

            let sprite_alpha = phase_alpha(&sprite, phase);
            let sprite_expected = expected_factor_alpha(tinted(&sprite, phase));
            assert!(
                (sprite_alpha - sprite_expected).abs() < ALPHA_EPS,
                "moon draws its own table, phase {phase}: {sprite_alpha} vs {sprite_expected}"
            );

            if (5..=7).contains(&phase) {
                assert!(halo_alpha > 0.0, "halo is lit near full moon");
            } else {
                assert_eq!(halo_alpha, 0.0, "halo is dark outside the full-moon phases");
            }
        }
    }

    // The alpha lattice a decoded DXT3 texture sits on before conversion: the 4-bit plane holds
    // multiples of the dither step (ffxi-dat/src/texture.rs DXT3_ALPHA_DITHER_STEP), so any other
    // value is a neighbourhood mean, i.e. proof the undither ran.
    fn off_nibble_lattice(alpha: &[u8]) -> usize {
        use ffxi_dat::texture::DXT3_ALPHA_DITHER_STEP;

        let step = DXT3_ALPHA_DITHER_STEP as usize;
        alpha
            .iter()
            .filter(|a| !(**a as usize).is_multiple_of(step))
            .count()
    }

    fn image_alpha(images: &Assets<Image>, handle: &Handle<Image>) -> Vec<u8> {
        images
            .get(handle)
            .and_then(|i| i.data.clone())
            .expect("the loaded texture carries its texels")
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| p[3])
            .collect()
    }

    // Read off the shipped f_ro DAT: the lunar halo sheet `kasa` is a DXT3 whose alpha is
    // entirely the nibble 7/8 dithered-opaque pair (ffxi-dat/examples/dat-sky-alpha-histogram.rs
    // on zone files 210/331). The plain particle converter keeps the stored nibbles; only the
    // celestial converter undithers them to the authored half-step. Skips without a retail
    // install.
    #[test]
    fn zone_210_halo_sheet_is_dithered_and_only_the_celestial_converter_resolves_it() {
        const F_RO: u32 = 210;
        const HALO_TEX: [u8; 4] = *b"kasa";
        const DITHER_LO: u8 = 0x77;
        const DITHER_HI: u8 = 0x88;
        // 0x80's recovered mean is 127.5, which no 8-bit alpha holds, so it splits 127/128.
        const RESOLVED_RESIDUAL_MAX: u8 = 1;

        let Some(bytes) = zone_bytes(F_RO) else {
            eprintln!("skipping: no retail DAT root (set FFXI_DAT_PATH)");
            return;
        };
        let tex = ffxi_dat::chunk::walk(&bytes)
            .flatten()
            .filter(|c| {
                c.name == HALO_TEX
                    && ffxi_dat::ChunkKind::from_u8(c.kind) == Some(ffxi_dat::ChunkKind::Img)
            })
            .find_map(|c| ffxi_dat::texture::decode_texture(c.data).ok())
            .expect("f_ro ships the lunar halo sheet");
        assert!(
            tex.rgba
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| p[3] == DITHER_LO || p[3] == DITHER_HI),
            "the shipped halo sheet is the nibble 7/8 dithered-opaque pair"
        );

        let mut images = Assets::<Image>::default();
        let plain = images.add(decoded_texture_to_image(&tex));
        let sky = images.add(decoded_sky_texture_to_image(&tex));

        // The plain D3M path never undithers and keeps the stored alpha (dat_d3m::convert):
        // both stored nibbles survive and nothing between them.
        let mut plain_alpha: Vec<u8> = image_alpha(&images, &plain);
        plain_alpha.sort_unstable();
        plain_alpha.dedup();
        assert_eq!(
            plain_alpha,
            [DITHER_LO, DITHER_HI].to_vec(),
            "the shared converter keeps both stored nibbles and does not undither"
        );

        let sky_alpha = image_alpha(&images, &sky);
        let spread =
            sky_alpha.iter().max().expect("non-empty") - sky_alpha.iter().min().expect("non-empty");
        assert!(
            spread <= RESOLVED_RESIDUAL_MAX
                && *sky_alpha.iter().min().expect("non-empty") > DITHER_LO,
            "the celestial converter left alpha spread {spread}"
        );
    }

    // The retail half of the wire: the undither argument has to survive the mesh/texture
    // resolution it is threaded through, on the sheet the celestial set really binds. f_ro's
    // `moon` generator draws `moonshap`, a 4-bit-alpha DXT3 the moon-material path already
    // undithers at moon_material.rs load_moon_sprite_sheet, so its texels are where the argument is observable:
    // undithered alpha leaves the nibble lattice, dithered alpha cannot. Skips without a
    // retail install. `celestial_particles::tests::the_celestial_spawn_binds_an_undithered_sheet`
    // pins the two production links this one does not reach.
    #[test]
    fn resolve_zone_mesh_undithers_the_moon_sheet_texels() {
        const F_RO: u32 = 210;
        const MOON_GEN: [u8; 4] = *b"moon";

        let Some(assets) = retail_assets(F_RO) else {
            return;
        };
        let def = *assets
            .particle_defs
            .get(&MOON_GEN)
            .expect("f_ro declares the moon generator");

        let alpha = |undither: bool| {
            let mut images = Assets::<Image>::default();
            let (_, _, tex, _) =
                resolve_zone_mesh(&assets, NO_LOCAL_DIR, &def, &mut images, undither)
                    .expect("the moon mesh resolves");
            let handle = tex.expect("the moon mesh links a texture");
            image_alpha(&images, &handle)
        };

        assert_eq!(
            off_nibble_lattice(&alpha(false)),
            0,
            "the shared particle converter passes stored nibble alpha through as-is"
        );
        assert!(
            off_nibble_lattice(&alpha(true)) > 0,
            "the undither argument never reached the texture converter"
        );
    }

    // A tint table that is the identity everywhere except `target`, where it halves red.
    fn halves_red_at<const N: usize>(target: usize) -> [[f32; 4]; N] {
        std::array::from_fn(|i| {
            let red = if i == target { 0.25 } else { 0.5 };
            [red, 0.5, 0.5, 1.0]
        })
    }

    fn blended_celestial_def() -> ParticleGeneratorDef {
        let mut def = def(1.0, 1.0, 1);
        def.blend = ffxi_dat::particle_gen::ParticleBlend::Blend;
        def.init_color = [0.2, 0.2, 0.2, 1.0];
        def
    }

    #[test]
    fn moon_phase_sheet_turns_clockwise_while_an_ordinary_sheet_keeps_its_roll() {
        let mut generator = celestial(def(1.0, 1.0, 1));
        generator.vel_basis = ZONE_VEL_BASIS;
        generator.template.positions[0] = Vec3::X;
        generator.particles[0].rotation.z = std::f32::consts::FRAC_PI_4;
        generator.sprite_frames = vec![generator.template.clone()];

        let camera = view(Quat::IDENTITY);
        let (ordinary, _) = rebuilt(&generator, camera);
        let diagonal = (Vec3::X - Vec3::Y).normalize();
        assert!(ordinary[0].abs_diff_eq(diagonal, 1e-5));

        generator.def.moon_phase_sprite = true;
        let (moon, _) = rebuilt(&generator, camera);
        assert!(moon[0].abs_diff_eq(Vec3::NEG_Y, 1e-5));
    }

    // research/xim ParticleGeneratorParser.kt sec3Handler MoonPhaseSpriteSheetUpdater — the moon's
    // sheet frame is the phase index, so it must NOT flipbook over the particle's life the
    // way every other sprite-sheet particle does.
    #[test]
    fn moon_phase_pins_the_sprite_frame() {
        let mut def = def(1.0, 1.0, 1);
        def.moon_phase_sprite = true;
        let mut g = celestial(def);
        g.sprite_frames = (0..ffxi_dat::particle_gen::MOON_PHASES)
            .map(|_| g.template.clone())
            .collect();

        for phase in 0..ffxi_dat::particle_gen::MOON_PHASES {
            let draw = particle_draw(
                &g,
                &g.particles[0],
                &CelestialClock {
                    moon_phase: phase,
                    ..Default::default()
                },
            );
            assert_eq!(draw.flipbook_frame, phase);
        }

        // Out-of-range phases clamp instead of indexing past the sheet.
        let draw = particle_draw(
            &g,
            &g.particles[0],
            &CelestialClock {
                moon_phase: 99,
                ..Default::default()
            },
        );
        assert_eq!(draw.flipbook_frame, ffxi_dat::particle_gen::MOON_PHASES - 1);
    }

    #[test]
    fn continuous_singleton_holds_one_particle_and_replaces_on_expiry() {
        let mut d = def(4.0, 1.0, 3);
        d.continuous = true;
        let mut g = live(d, 1.0);
        g.auto_run = true;
        let mut max_alive = 0usize;
        let mut empty_streak = 0usize;
        let mut max_empty_streak = 0usize;
        for _ in 0..20 {
            advance(&mut g, 1.0);
            max_alive = max_alive.max(g.particles.len());
            if g.particles.is_empty() {
                empty_streak += 1;
                max_empty_streak = max_empty_streak.max(empty_streak);
            } else {
                empty_streak = 0;
            }
        }
        assert_eq!(
            max_alive, 1,
            "continuous singleton caps at one live particle"
        );
        assert_eq!(
            max_empty_streak, 0,
            "a continuous generator is never empty at render — the expired particle \
             is replaced the same tick, so the body never blinks out for a frame"
        );
    }

    #[test]
    fn continuous_trackless_generator_holds_constant_alpha() {
        use ffxi_dat::particle_gen::ParticleBlend;
        let mut base = def(4.0, 1.0, 1);
        base.blend = ParticleBlend::Blend;
        // Raw alpha byte/255: the factor carries it verbatim for the whole life — retail has
        // no CPU rescale and no life fade (CMoElem.cpp VirtOt1).
        // Static read: docs/particle-camera-ring-velocity-rotation-billboard-contracts-20261220.md.
        base.init_color = [1.0, 1.0, 1.0, 0.25];

        // Vertex alpha stays its own value in COLOR; only the factor is asserted here.
        const VERT_ALPHA: f32 = 0.125;
        let mut cont = live(base, 1.0);
        cont.def.continuous = true;
        set_template_color(&mut cont, Vec3::ONE.extend(VERT_ALPHA));
        let mut spray = live(base, 1.0);
        set_template_color(&mut spray, Vec3::ONE.extend(VERT_ALPHA));

        let particle = |age: f32| Particle {
            birth_order: 0,
            pos: Vec3::ZERO,
            spawn_pos: Vec3::ZERO,
            spawn_origin: Vec3::ZERO,
            vel: Vec3::ZERO,
            age_frames: age,
            life_frames: 4.0,
            ended: false,
            rgb: Vec3::ONE,
            color_transform: None,
            unlit_rgb: None,
            copied_alpha: None,
            scale: Vec2::splat(0.1),
            rotation_seed: Vec3::ZERO,
            scale_seed: Vec2::splat(0.1),
            scale_vel: Vec2::ZERO,
            scale_z: 1.0,
            scale_z_seed: 1.0,
            scale_z_vel: 0.0,
            rotation: Vec3::ZERO,
            spin: Vec3::ZERO,
            rel_vel: Vec3::ZERO,
            motion: None,
            bank: Default::default(),
            occlusion_alpha: None,
            osc: None,
            id: 0,
            child_gens: Vec::new(),
            lingering: false,
            pending_child_factories: Vec::new(),
            cloud: Vec::new(),
            uv: Vec2::ZERO,
            uv_seed: Vec2::ZERO,
            birth: None,
        };
        cont.particles = vec![particle(3.0)];
        spray.particles = vec![particle(3.0)];

        let expected_alpha = expected_factor_alpha(base.init_color[3]);

        // The wash-alpha slider multiplies authored alpha on this D3m path; the assertion is on
        // the factor itself, so pin a neutral lift (the clock default carries the box's seed).
        let clock = CelestialClock {
            wash_alpha_lift: 1.0,
            ..CelestialClock::default()
        };
        let factor_alpha_of = |g: &LiveGenerator| -> f32 {
            let mut mesh = empty_mesh();
            rebuild_mesh(g, view(Quat::IDENTITY), &clock, &mut mesh);
            match mesh.attribute(Mesh::ATTRIBUTE_TANGENT).unwrap() {
                bevy::mesh::VertexAttributeValues::Float32x4(f) => f[0][3],
                _ => panic!("expected Float32x4 particle factors"),
            }
        };

        assert!(
            (factor_alpha_of(&cont) - expected_alpha).abs() < 1e-6,
            "continuous body keeps authored opacity"
        );
        assert!(
            (factor_alpha_of(&spray) - expected_alpha).abs() < 1e-6,
            "a transient spray holds the authored alpha too — retail has no life fade"
        );
    }

    // The authored byte 50/255 is raw D3DCOLOR space: particle_draw carries it verbatim (no CPU
    // rescale — the fixed-function stages do the doubling). Pinned here is that the value holds
    // for the whole life — retail has no life-based fade.
    // Static read: docs/particle-camera-ring-velocity-rotation-billboard-contracts-20261220.md.
    #[test]
    fn real_dat_monument_shaft_retains_authored_alpha() {
        const LOWER_JEUNO_DAT: u32 = 345;
        const SHAFT_ALPHA: f32 = 50.0 / 255.0;
        let Some(assets) = retail_assets(LOWER_JEUNO_DAT) else {
            return;
        };
        let def = *assets.particle_defs.get(b"SPLT").expect("monument shaft");
        assert!(def.is_singleton());
        assert_eq!(def.init_color[3], SHAFT_ALPHA);
        let expected = expected_factor_alpha(SHAFT_ALPHA);
        // Neutral wash lift: the assertion is on the authored byte holding for the whole life,
        // not on the slider seed that multiplies it.
        let clock = CelestialClock {
            wash_alpha_lift: 1.0,
            ..CelestialClock::default()
        };
        let mut g = celestial(def);
        g.particles[0].life_frames = f32::INFINITY;
        for age in [0.0, 300.0, 30_000.0] {
            g.particles[0].age_frames = age;
            let draw = particle_draw(&g, &g.particles[0], &clock);
            assert_eq!(draw.factor_alpha, expected);
        }
    }

    #[test]
    fn particle_expires_at_life() {
        let mut g = live(def(3.0, 1.0, 1), 1.0);
        advance(&mut g, 1.0); // emit the period's pair at age 0
        assert_eq!(g.particles.len(), 2);
        advance(&mut g, 5.0); // past life
        assert!(g.particles.is_empty());
    }

    #[cfg(not(target_arch = "wasm32"))]
    mod sheet_texture {
        use super::*;
        use ffxi_dat::sprite_sheet::{ParticleSpriteSheet, SpriteFrame};
        use ffxi_dat::texture::{DecodedTexture, TexFormat};
        use kuluu_render_gfx::action_assets::TextureLink;
        use std::sync::Arc;

        const SHEET_ID: [u8; 4] = *b"fir ";
        const CATEGORY: &str = "venom1";
        const LOCAL: &str = "fir";

        fn one_pixel() -> DecodedTexture {
            DecodedTexture {
                width: 1,
                height: 1,
                format_tag: TexFormat::Bgra32,
                alpha_scale: ffxi_dat::texture::AlphaScale::Stored,
                rgba: vec![255, 255, 255, 255],
            }
        }

        /// A sheet whose link names `venom1  fir     `. `tier1` binds it in its own folder,
        /// `zone_half` gives it a same-DAT Img with the same local half, and `effect_folder`
        /// puts such an Img under `syst/effe`.
        fn sheet_assets(tier1: bool, zone_half: bool, effect_folder: bool) -> ActionAssets {
            let mut assets = ActionAssets::default();
            assets.sprite_sheets.insert(
                SHEET_ID,
                ParticleSpriteSheet {
                    frames: vec![SpriteFrame {
                        positions: vec![[0.0; 3]; 3],
                        uvs: vec![[0.0, 0.0]; 3],
                        colors: vec![[128, 128, 128, 128]; 3],
                    }],
                    category: CATEGORY.to_string(),
                    id: LOCAL.to_string(),
                },
            );
            let name = *b"venom1  fir     ";
            assets.texture_links.flat.insert(
                (ChunkKind::SpriteSheet as u8, SHEET_ID),
                TextureLink {
                    name,
                    tier1: tier1.then(|| Arc::new(one_pixel())),
                    zone_local_half: zone_half.then(|| Arc::new(one_pixel())),
                    later: Vec::new(),
                },
            );
            if effect_folder {
                assets
                    .texture_links
                    .effect_folder
                    .push((*b"fir     ", Arc::new(one_pixel())));
            }
            assets
        }

        fn sheet_def() -> ParticleGeneratorDef {
            let mut d = def(30.0, 1.0, 1);
            d.mesh_id = SHEET_ID;
            d.mesh_kind = ffxi_dat::particle_gen::ParticleMeshKind::SpriteSheet;
            d
        }

        fn resolved_texture(assets: &ActionAssets) -> Option<Handle<Image>> {
            let mut images = Assets::<Image>::default();
            resolve_mesh(assets, None, NO_LOCAL_DIR, &sheet_def(), &mut images, false)
                .expect("sheet mesh resolves")
                .2
        }

        #[test]
        fn sprite_sheet_texture_resolves_by_the_tier_1_link() {
            assert!(resolved_texture(&sheet_assets(true, false, false)).is_some());
        }

        // Tier 2: the local half against DAT 0 `syst/effe`.
        #[test]
        fn sprite_sheet_texture_falls_back_to_the_effect_folder_local_half() {
            assert!(resolved_texture(&sheet_assets(false, false, true)).is_some());
        }

        // Tier 2 reaches the sheet's own DAT only while that DAT loads as part of a zone load.
        #[test]
        fn sprite_sheet_texture_uses_its_own_dat_local_half_only_in_a_zone_load() {
            let mut assets = sheet_assets(false, true, false);
            assert!(resolved_texture(&assets).is_none());
            assets.texture_links.zone_load = true;
            assert!(resolved_texture(&assets).is_some());
        }

        // The kuluu-7jpq regression: a namespace token alone is not a name in any tier.
        #[test]
        fn sprite_sheet_texture_does_not_resolve_without_a_link_match() {
            assert!(resolved_texture(&sheet_assets(false, false, false)).is_none());
        }

        // The sheet class has no untextured stage table.
        #[test]
        fn a_sprite_sheet_without_its_texture_keeps_the_textured_table() {
            let mut images = Assets::<Image>::default();
            let assets = sheet_assets(false, false, false);
            let mesh = resolve_mesh(
                &assets,
                None,
                NO_LOCAL_DIR,
                &sheet_def(),
                &mut images,
                false,
            );
            assert_eq!(mesh.expect("sheet mesh resolves").3, D3mDrawPath::D3m);
        }

        // ROM/0/28.DAT (file 100) carries 25 Imgs and every one of them is type byte 0x81; its
        // `smok` 0x21 sheet names `effect  smoke01 `, which only that 0x81 Img (offset 3389984)
        // supplies. The 0x81 header is the compressed-format flag extract_texture_tokens reads
        // (ffxi-dat/src/texture.rs FLG_FMT0_COMPRESSED); 105 of the install's 113
        // name-unresolvable sheets are this case.
        #[test]
        fn real_dat_sprite_sheet_resolves_a_format0_texture() {
            const SMOKE_FILE_ID: u32 = 100;
            const SMOKE_SHEET_ID: [u8; 4] = *b"smok";
            let Some(assets) = retail_assets(SMOKE_FILE_ID) else {
                return;
            };
            let sheet = assets
                .sprite_sheets
                .get(&SMOKE_SHEET_ID)
                .expect("file 100 ships a smok sheet");
            assert_eq!(
                (sheet.category.as_str(), sheet.id.as_str()),
                ("effect", "smoke01")
            );

            let mut def = sheet_def();
            def.mesh_id = SMOKE_SHEET_ID;
            let mut images = Assets::<Image>::default();
            assert!(
                resolve_mesh(&assets, None, NO_LOCAL_DIR, &def, &mut images, false)
                    .expect("smok sheet resolves")
                    .2
                    .is_some()
            );
        }
    }

    // Retail-DAT survey over this install (53,244 DATs): 258 D3M and 123 SpriteSheet chunk names
    // repeat across directories INSIDE a single DAT, and the generator defs that link one of
    // those names resolve to different geometry (134 D3M, 46 SpriteSheet) or a different texture
    // (422 D3M, 107 SpriteSheet) depending on the directory, so the flat last-writer-wins maps
    // hand them another directory's mesh. research/xim ParticleLinkedDataProviders.kt getParticleMesh
    // resolves a linked mesh in the generator's own directory first.
    #[cfg(not(target_arch = "wasm32"))]
    mod directory_scoped_mesh {
        use super::*;

        fn first_position(
            assets: &ActionAssets,
            local_dir: [u8; 4],
            def: &ParticleGeneratorDef,
        ) -> Vec3 {
            let mut images = Assets::<Image>::default();
            resolve_mesh(assets, None, local_dir, def, &mut images, false)
                .expect("the linked mesh resolves")
                .0
                .positions[0]
        }

        // ROM/338/100.DAT declares the D3M `grw1` in both `geo0` and `run0`; `geo0/gl02` links
        // it, and the two copies are a different width with a different texture. The scoped
        // lookup is scheduler_runtime.rs particle_def_scoped.
        #[test]
        fn real_dat_static_mesh_resolves_in_the_generators_own_directory() {
            const GEO_EFFECT_FILE_ID: u32 = 13259;
            const GEO_DIR: [u8; 4] = *b"geo0";
            const GEO_GEN: [u8; 4] = *b"gl02";
            const GEO0_FIRST_VERTEX_X: f32 = -10.0;
            const RUN0_FIRST_VERTEX_X: f32 = -5.0;
            let Some(assets) = retail_assets(GEO_EFFECT_FILE_ID) else {
                return;
            };
            let def = *assets
                .particle_defs_by_dir
                .get(&(GEO_DIR, GEO_GEN))
                .expect("ROM/338/100.DAT declares geo0/gl02");
            assert_eq!(
                assets
                    .particle_def_scoped(NO_LOCAL_DIR, &GEO_GEN)
                    .map(|(dir, _)| dir),
                Some(GEO_DIR),
                "a def reached through the flat tier still reports its authoring directory"
            );
            assert_eq!(
                assets
                    .d3m(GEO_DIR, &def.mesh_id)
                    .map(|d| d.texture_name_tokens()),
                Some(("eff1".to_string(), "grw1".to_string()))
            );
            assert_eq!(
                assets
                    .d3ms
                    .get(&def.mesh_id)
                    .map(|d| d.texture_name_tokens()),
                Some(("eff".to_string(), "grh1".to_string())),
                "the flat map keeps run0's `grw1`, the last one the walk saw"
            );

            assert_eq!(
                first_position(&assets, GEO_DIR, &def).x,
                GEO0_FIRST_VERTEX_X
            );
            assert_eq!(
                first_position(&assets, NO_LOCAL_DIR, &def).x,
                RUN0_FIRST_VERTEX_X,
                "resolving geo0/gl02's mesh outside its directory draws run0's half-width quad"
            );
        }

        // ROM/1/33.DAT declares the 0x21 sprite sheet `ligh` in `ligh`, `tour` and `fire`;
        // `ligh/lt05` links it, and the `fire` copy the flat map keeps is a different quad
        // backed by a different texture. The scoped lookup is scheduler_runtime.rs
        // particle_def_scoped.
        #[test]
        fn real_dat_sprite_sheet_resolves_in_the_generators_own_directory() {
            const LIGHT_EFFECT_FILE_ID: u32 = 333;
            const LIGH_DIR: [u8; 4] = *b"ligh";
            const LIGH_GEN: [u8; 4] = *b"lt05";
            const LIGH_FIRST_VERTEX_Y: f32 = -2.0625;
            const FIRE_FIRST_VERTEX_Y: f32 = -2.0;
            let Some(assets) = retail_assets(LIGHT_EFFECT_FILE_ID) else {
                return;
            };
            let def = *assets
                .particle_defs_by_dir
                .get(&(LIGH_DIR, LIGH_GEN))
                .expect("ROM/1/33.DAT declares ligh/lt05");
            assert_eq!(
                assets
                    .sprite_sheet(LIGH_DIR, &def.mesh_id)
                    .map(|s| (s.category.clone(), s.id.clone())),
                Some(("effect".to_string(), "light".to_string()))
            );
            assert_eq!(
                assets
                    .sprite_sheets
                    .get(&def.mesh_id)
                    .map(|s| (s.category.clone(), s.id.clone())),
                Some(("fireefc".to_string(), "light2".to_string())),
                "the flat map keeps fire's `ligh`, the last one the walk saw"
            );

            assert_eq!(
                first_position(&assets, LIGH_DIR, &def).y,
                LIGH_FIRST_VERTEX_Y
            );
            assert_eq!(
                first_position(&assets, NO_LOCAL_DIR, &def).y,
                FIRE_FIRST_VERTEX_Y,
                "resolving ligh/lt05's sheet outside its directory draws fire's quad"
            );
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    mod static_mesh_texture {
        use super::*;
        use ffxi_dat::texture::{DecodedTexture, TexFormat};
        use kuluu_render_gfx::action_assets::TextureLink;
        use std::sync::Arc;

        const MESH_ID: [u8; 4] = *b"pou1";
        // ROM/97/59.DAT (`ele_ice`): the d3m names texture `pou`, whose backing Img chunk id is
        // `pou1`, so the truncated-DatId key and the name key disagree.
        const QUALIFIED: &[u8; 16] = b"ele_ice pou     ";
        const NAMESPACE: &str = "ele_ice";
        const LOCAL: &str = "pou";

        fn one_pixel() -> DecodedTexture {
            DecodedTexture {
                width: 1,
                height: 1,
                format_tag: TexFormat::Bgra32,
                alpha_scale: ffxi_dat::texture::AlphaScale::Stored,
                rgba: vec![255, 255, 255, 255],
            }
        }

        fn mesh_assets(tier1: bool, zone_half: bool, effect_folder: bool) -> ActionAssets {
            let mut assets = ActionAssets::default();
            let mut texture_name = [0u8; 16];
            texture_name.copy_from_slice(QUALIFIED);
            assets.d3ms.insert(
                MESH_ID,
                ffxi_dat::d3m::D3m {
                    name: MESH_ID,
                    num_triangles: 1,
                    material_count: 1,
                    texture_name,
                    entries: Vec::new(),
                    vertices: vec![
                        ffxi_dat::d3m::D3mVertex {
                            pos: [0.0; 3],
                            normal: [0.0, 1.0, 0.0],
                            color: [1.0; 4],
                            uv: [0.0, 0.0],
                        };
                        3
                    ],
                },
            );
            assets.texture_links.flat.insert(
                (ChunkKind::D3m as u8, MESH_ID),
                TextureLink {
                    name: texture_name,
                    tier1: tier1.then(|| Arc::new(one_pixel())),
                    zone_local_half: zone_half.then(|| Arc::new(one_pixel())),
                    later: Vec::new(),
                },
            );
            if effect_folder {
                assets
                    .texture_links
                    .effect_folder
                    .push((*b"pou     ", Arc::new(one_pixel())));
            }
            assets
        }

        fn mesh_def() -> ParticleGeneratorDef {
            let mut d = def(30.0, 1.0, 1);
            d.mesh_id = MESH_ID;
            d.mesh_kind = ffxi_dat::particle_gen::ParticleMeshKind::StaticMesh;
            d
        }

        fn resolved_texture(assets: &ActionAssets) -> Option<Handle<Image>> {
            let mut images = Assets::<Image>::default();
            resolve_mesh(assets, None, NO_LOCAL_DIR, &mesh_def(), &mut images, false)
                .expect("static mesh resolves")
                .2
        }

        #[test]
        fn static_mesh_texture_resolves_by_the_tier_1_link() {
            assert!(resolved_texture(&mesh_assets(true, false, false)).is_some());
        }

        // Tier 2 binds DAT 0 `syst/effe` even when the mesh's own DAT holds an Img with the same
        // local half.
        #[test]
        fn static_mesh_texture_prefers_the_effect_folder_over_its_own_dat_in_tier_2() {
            let mut assets = mesh_assets(false, true, true);
            assets.texture_links.zone_load = true;
            let effect_only = mesh_assets(false, false, true);
            let mut images = Assets::<Image>::default();
            let (_, _, tex, _) = resolve_mesh(
                &assets,
                Some(&effect_only),
                NO_LOCAL_DIR,
                &mesh_def(),
                &mut images,
                false,
            )
            .expect("static mesh resolves");
            assert!(tex.is_some());
            assert!(resolved_texture(&mesh_assets(false, false, true)).is_some());
        }

        // The kumori case: a local half that matches no Img binds nothing. The chunk id of an Img
        // is not a tier.
        #[test]
        fn static_mesh_texture_has_no_chunk_id_tier() {
            let mut assets = mesh_assets(false, false, false);
            let mut texture_name = [0u8; 16];
            texture_name.copy_from_slice(b"cld1    kumori  ");
            assets.d3ms.get_mut(&MESH_ID).unwrap().texture_name = texture_name;
            assets.images.insert(*b"kumo", one_pixel());
            assert!(resolved_texture(&assets).is_none());
        }

        #[test]
        fn static_mesh_texture_is_none_when_no_tier_matches() {
            assert!(resolved_texture(&mesh_assets(false, false, false)).is_none());
        }

        // The material count picks the table, whether or not the listed texture resolves.
        #[test]
        fn a_static_mesh_leaves_the_textured_table_only_when_it_lists_no_material() {
            let path = |assets: &ActionAssets| {
                let mut images = Assets::<Image>::default();
                resolve_mesh(assets, None, NO_LOCAL_DIR, &mesh_def(), &mut images, false)
                    .expect("static mesh resolves")
                    .3
            };
            let mut assets = mesh_assets(false, false, false);
            assert_eq!(path(&assets), D3mDrawPath::D3m);
            assert_eq!(
                path(&mesh_assets(true, false, false)),
                D3mDrawPath::D3m,
                "a resolved texture"
            );
            assets.d3ms.get_mut(&MESH_ID).unwrap().material_count = 0;
            assert_eq!(path(&assets), D3mDrawPath::D3mUntextured);
        }

        // The Leviathan arrival bands list a texture that no Img holds.
        #[test]
        fn real_dat_leviathan_bands_keep_the_textured_table() {
            const LEVIATHAN_ARRIVAL_FILE_ID: u32 = 3404;
            let Some(assets) = retail_assets(LEVIATHAN_ARRIVAL_FILE_ID) else {
                return;
            };
            for generator in [b"ras1", b"sil2", b"nam1"] {
                let (dir, def) = assets
                    .particle_def_scoped(NO_LOCAL_DIR, generator)
                    .expect("the arrival file ships the band generators");
                let (path, textured, _) =
                    routine_mesh_summary(&assets, dir, def).expect("the band mesh resolves");
                assert_eq!((path, textured), (D3mDrawPath::D3m, false), "{generator:?}");
            }
        }

        // i900 (120.DAT fefr/fefs) binds asi1, which exists only under syst/effe of 0.DAT — a
        // mesh absent from this tier must resolve through the global effect dir.
        #[test]
        fn static_mesh_resolves_through_the_global_tier() {
            let empty = ActionAssets::default();
            assert!(empty.d3m(NO_LOCAL_DIR, &MESH_ID).is_none());
            let global = mesh_assets(true, false, false);
            let mut images = Assets::<Image>::default();
            let Some((template, _, tex, _)) = resolve_mesh(
                &empty,
                Some(&global),
                NO_LOCAL_DIR,
                &mesh_def(),
                &mut images,
                false,
            ) else {
                panic!("the mesh must resolve through the global tier")
            };
            assert!(!template.positions.is_empty());
            assert!(tex.is_some());
        }

        fn texture_for(assets: &ActionAssets, def: &ParticleGeneratorDef) -> Option<Handle<Image>> {
            let mut images = Assets::<Image>::default();
            resolve_mesh(assets, None, NO_LOCAL_DIR, def, &mut images, false)
                .expect("mesh resolves")
                .2
        }

        // ROM/97/59.DAT `ele_ice`: the d3m names texture `pou` while the Img chunk id is `pou1`,
        // so the truncated-DatId key left the ice mesh untextured.
        #[test]
        fn real_dat_static_mesh_resolves_a_texture_its_chunk_id_does_not_name() {
            const ELE_ICE_FILE_ID: u32 = 1309;
            let Some(assets) = retail_assets(ELE_ICE_FILE_ID) else {
                return;
            };
            let d3m = assets.d3ms.get(&MESH_ID).expect("ele_ice ships a pou1 d3m");
            assert_eq!(
                d3m.texture_name_tokens(),
                (NAMESPACE.to_string(), LOCAL.to_string())
            );
            assert!(!assets.images.contains_key(&d3m.texture_dat_id()));

            let mut def = mesh_def();
            def.mesh_id = MESH_ID;
            assert!(texture_for(&assets, &def).is_some());
        }

        // ROM3/0/0.DAT: sheet `lf01` is backed by a palettised 0xB1 Img, which never entered the
        // name-keyed maps while extract_texture_tokens accepted 0xA1 alone. The sheet tier has no
        // DatId fallback, so the leaf drew untextured.
        #[test]
        fn real_dat_sprite_sheet_resolves_a_palettised_texture() {
            const ENVIRONMENT_FILE_ID: u32 = 101;
            const LEAF_SHEET_ID: [u8; 4] = *b"lf01";
            let Some(assets) = retail_assets(ENVIRONMENT_FILE_ID) else {
                return;
            };
            let sheet = assets
                .sprite_sheets
                .get(&LEAF_SHEET_ID)
                .expect("environment dat ships an lf01 sheet");
            assert!(assets
                .images_by_qualified_name
                .contains_key(&(sheet.category.clone(), sheet.id.clone())));

            let mut def = mesh_def();
            def.mesh_id = LEAF_SHEET_ID;
            def.mesh_kind = ffxi_dat::particle_gen::ParticleMeshKind::SpriteSheet;
            assert!(texture_for(&assets, &def).is_some());
        }
    }

    // Reference point: 54/55 are the hand locators, 56-60 the extra weapon locators, 52/53 fall back to
    // the root here, and every other index is itself.
    #[test]
    fn reference_aliases_remap_the_hand_weapon_and_footstep_indices() {
        use ffxi_dat::skel::standard_position::{LEFT_HAND, RIGHT_HAND};
        assert_eq!(resolve_reference_alias(54), LEFT_HAND);
        assert_eq!(resolve_reference_alias(55), RIGHT_HAND);
        for (alias, locator) in (56u8..=60).zip(102usize..=106) {
            assert_eq!(resolve_reference_alias(alias), locator, "alias {alias}");
        }
        for footstep in MOUNT_FOOTSTEP_JOINTS {
            assert_eq!(resolve_reference_alias(footstep), MOUNT_FOOTSTEP_REFERENCE);
        }
        for plain in [0u8, 1, 2, 21, 48, 49, 50, 51, 61, 127] {
            assert_eq!(
                resolve_reference_alias(plain),
                usize::from(plain),
                "{plain}"
            );
        }
    }

    // ROM/27/82.DAT `hm_s`, the HumeM skeleton whose reaction routines the melee chain walks
    // (scheduler_runtime.rs tests).

    fn retail_hume_m_skeleton() -> Option<ffxi_dat::skel::Skeleton> {
        let root = ffxi_dat::archive::open_test_install()?;
        let loc = root
            .resolve(ffxi_dat::file_ids::HUME_M_SKELETON_FILE)
            .ok()?;
        let bytes = std::fs::read(loc.path_under(&root)).ok()?;
        ffxi_dat::resource_dir::ResourceDir::from_bytes(bytes)
            .collect_skeletons()
            .into_iter()
            .next()
    }

    // ROM/0/0.DAT as shipped (scheduler_runtime.rs parse_action_bytes,
    // GLOBAL_EFFECT_DIR_FILE_ID): the melee hit sparks the `chit` chain reaches, target-side
    // modes carrying target reference 49.
    const HIT_SPARK_DIR: [u8; 4] = *b"hit1";
    const HIT_SPARK_SOURCE_REFERENCE: u8 = 0;
    const HIT_SPARK_GENERATORS: [([u8; 4], u8); 4] = [
        (*b"g010", ffxi_dat::particle_gen::attach_mode::TARGET),
        (*b"g011", ffxi_dat::particle_gen::attach_mode::TARGET),
        (
            *b"g012",
            ffxi_dat::particle_gen::attach_mode::TARGET_WITH_SOURCE_YAW,
        ),
        (*b"g013", ffxi_dat::particle_gen::attach_mode::TARGET),
    ];

    fn retail_global_effect_assets() -> Option<crate::scheduler_runtime::ActionAssets> {
        let root = ffxi_dat::archive::open_test_install()?;
        let loc = root
            .resolve(crate::scheduler_runtime::GLOBAL_EFFECT_DIR_FILE_ID)
            .ok()?;
        let bytes = std::fs::read(loc.path_under(&root)).ok()?;
        Some(crate::scheduler_runtime::parse_action_bytes(&bytes).1)
    }

    // Directory-scoped, because ROM/0/0.DAT defines `g010` several times over and only the `hit1`
    // copy is the spark (scheduler_runtime.rs tests).
    // research/xim ParticleGenerator.kt emit — framesUntilNextParticle starts at 0, so a
    // scheduled generator's first burst lands on its first tick. hit1's g01x stages all carry
    // zero duration: their flash IS that one immediate burst (s5c/s7 pin the landing).
    #[test]
    fn real_dat_hit_sparks_burst_on_their_first_tick() {
        let Some(defs) = retail_hit_spark_defs() else {
            return;
        };
        for (name, def) in &defs {
            let mut g = live(*def, 0.0);
            g.emit_accum = def.frames_per_emission;
            advance(&mut g, 1.0);
            assert!(
                !g.particles.is_empty(),
                "{} must burst on its first tick",
                String::from_utf8_lossy(name)
            );
        }
    }

    // Retail steps elements in FFXI space, where -Y is up (CYyGenerator.cpp ElemIdle case 0x02):
    // a world-space generator's DAT velocity integrates through WORLD_PARTICLE_VEL_BASIS, so a
    // +Y drift settles toward the ground.
    // Contract observed (static): docs/reference-citation-effects-particle-contracts.json.
    #[test]
    fn world_space_velocity_integrates_through_the_mzb_bevy_basis() {
        let Some(assets) = retail_global_effect_assets() else {
            return;
        };
        let mut d = def(1.0, 1.0, 1);
        d.init_velocity = [0.0, 0.5, 0.0];
        d.position_updater = true;
        let mut g = live_scheduled(d, 60.0, &assets);
        emit(&mut g, 60.0);
        advance(&mut g, 10.0);
        assert!(
            (g.particles[0].pos.y - (-5.0)).abs() < 1e-3,
            "the +Y DAT drift must integrate downward in Bevy space: {:?}",
            g.particles[0].pos
        );
    }

    // Pinned against the install: hit1's g010 authors a ±π rotation variance on all axes — each
    // streak of the 11-particle burst fans out at its own angle into retail's starburst (likeness
    // unverified). A screen
    // billboard must keep that per-particle spin about the view axis; without it every particle
    // of a burst lies along the same line.
    #[test]
    fn real_dat_hit_spark_streaks_fan_out_per_particle() {
        let Some(assets) = retail_global_effect_assets() else {
            return;
        };
        let def = assets
            .particle_def(HIT_SPARK_DIR, b"g010")
            .expect("hit1 defines g010");
        assert!(
            def.rotation_variance.is_some(),
            "the DAT authors a per-particle rotation variance"
        );
        let mut g = live_scheduled(*def, 60.0, &assets);
        // A horizontal streak: with identity camera the only thing that can turn it is the
        // particle's own spin about the view axis.
        g.template.positions = vec![
            Vec3::new(-1.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.0, 0.0, 0.0),
        ];
        emit(&mut g, def.max_life_frames);
        // Mid-life: the resolved scale tracks are non-zero here (init scale is (0,0)).
        advance(&mut g, def.max_life_frames * 0.5);
        let view = CameraView {
            rot: Quat::IDENTITY,
            pos: Vec3::ZERO,
        };
        let clock = ParticleSimulator::default().clock;

        g.particles[0].rotation.z = 0.0;
        let mut mesh_a = empty_mesh();
        rebuild_mesh(&g, view, &clock, &mut mesh_a);
        g.particles[0].rotation.z = std::f32::consts::FRAC_PI_4;
        let mut mesh_b = empty_mesh();
        rebuild_mesh(&g, view, &clock, &mut mesh_b);

        let a: Vec<[f32; 3]> = mesh_a
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .and_then(|v| v.as_float3())
            .expect("positions")
            .to_vec();
        let b: Vec<[f32; 3]> = mesh_b
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .and_then(|v| v.as_float3())
            .expect("positions")
            .to_vec();
        assert_ne!(
            a, b,
            "the per-particle spin must turn the streak about the view axis"
        );
    }

    // Pinned against the install: the crit burst's gs11 (sho1) rides the same eis1 streak sheet
    // as g010, but is fixed-orientation with no per-particle rotation — its 19 particles stack
    // into one streak that the scale velocity grows wide and thin over life.
    #[test]
    fn real_dat_crit_spark_streak_is_fixed_orientation() {
        let Some(assets) = retail_global_effect_assets() else {
            return;
        };
        // Directory-scoped: ROM/0/0.DAT defines these generator names in several directories.
        let def = assets
            .particle_def_scoped(*b"sho1", b"gs11")
            .expect("sho1 defines gs11")
            .1;
        assert_eq!(
            def.mesh_id, *b"eis1",
            "the crit streak rides the same sheet as g010"
        );
        assert!(
            def.rotation_variance.is_none(),
            "no per-particle rotation: the burst is one stacked streak"
        );
        let Some(vel) = def.scale_velocity else {
            panic!("the streak's growth is authored as a scale velocity");
        };
        assert!(
            vel[0] > 0.0 && vel[1] < 0.0,
            "it grows wide and thin: {vel:?}"
        );
    }

    // Pinned against the install: hit1's dust g012 authors a +Y base drift — settling from the
    // contact point toward the ground in retail's -Y-up frame (its spherical scatter rides on
    // top, so per-particle motion is not monotonic).
    // DAT Y points down: static read in
    // docs/particle-camera-ring-velocity-rotation-billboard-contracts-20261220.md.
    #[test]
    fn real_dat_hit_dust_authors_a_downward_drift() {
        let Some(defs) = retail_hit_spark_defs() else {
            return;
        };
        let def = defs
            .iter()
            .find(|(name, _)| *name == *b"g012")
            .expect("hit1 defines g012")
            .1;
        assert!(def.init_velocity[1] > 0.0, "the DAT authors a +Y drift");
    }

    fn retail_hit_spark_defs() -> Option<Vec<([u8; 4], ParticleGeneratorDef)>> {
        let assets = retail_global_effect_assets()?;
        Some(
            HIT_SPARK_GENERATORS
                .iter()
                .map(|(name, _)| {
                    let def = assets.particle_def(HIT_SPARK_DIR, name).unwrap_or_else(|| {
                        panic!("ROM/0/0.DAT hit1 defines {}", String::from_utf8_lossy(name))
                    });
                    (*name, *def)
                })
                .collect(),
        )
    }

    // Pinned against the install: every `hit1` spark generator is a target-side mode whose
    // target reference is the 49 selector, which is what puts the flash at the contact point
    // rather than the victim's root. Unverified: capture the reference's flash position.
    #[test]
    fn real_dat_hit_sparks_carry_the_target_reference_selector() {
        let Some(defs) = retail_hit_spark_defs() else {
            return;
        };
        for ((name, def), (_, mode)) in defs.iter().zip(HIT_SPARK_GENERATORS) {
            let name = String::from_utf8_lossy(name).to_string();
            assert_eq!(def.attach_mode, mode, "{name}");
            assert_eq!(def.attach_eid, HIT_SPARK_SOURCE_REFERENCE, "{name}");
            assert_eq!(
                usize::from(def.attach_target_reference),
                *ffxi_actor::skeleton_instance::NEAREST_JOINT_REFERENCES.start(),
                "{name} attaches through the nearest-ring selector"
            );
            assert_eq!(def.base_position, [0.0; 3], "{name}");
        }
    }

    // The target reference 49 resolves to the ring entry nearest the attacker: the offset is a
    // ring locator at torso height on the struck side, at every victim facing and attacker
    // bearing.
    #[test]
    fn real_dat_hit_spark_offset_is_the_contact_point() {
        let (Some(skeleton), Some(defs)) = (retail_hume_m_skeleton(), retail_hit_spark_defs())
        else {
            return;
        };
        let pose = ffxi_actor::skeleton_instance::pose_world(
            &skeleton,
            |_| None,
            ffxi_actor::skeleton_instance::RootTransform::identity(),
            &[],
        );
        const VICTIM_WORLD: Vec3 = Vec3::new(30.0, 2.0, -14.0);
        const ATTACKER_REACH: f32 = 3.0;

        for victim_facing in [0.0, 1.0, 2.5, -2.0] {
            let yaw = Quat::from_rotation_y(victim_facing);
            let root = Transform {
                translation: VICTIM_WORLD,
                rotation: yaw * kuluu_render_core::coords::ffxi_to_bevy_basis(),
                scale: Vec3::ONE,
            }
            .compute_affine();
            let victim = AttachActor {
                world: VICTIM_WORLD,
                yaw,
                host_bounds: None,
                fixed_height: None,
                pose: Some(AttachPose {
                    pose: &pose,
                    skeleton: &skeleton,
                    root,
                    facing_dir: 0.0,
                    scale: 1.0,
                    posed: true,
                    motionless: false,
                }),
            };
            for bearing in 0..8 {
                let a = bearing as f32 * std::f32::consts::TAU / 8.0;
                let toward = Vec3::new(a.cos(), 0.0, a.sin());
                let attacker = VICTIM_WORLD + toward * ATTACKER_REACH;
                for (name, def) in &defs {
                    let offset =
                        reference_point(&victim, def.attach_target_reference, Some(attacker), None)
                            - VICTIM_WORLD;
                    let name = String::from_utf8_lossy(name).to_string();
                    assert!(
                        offset.y.abs() > 0.5,
                        "{name} offset {offset:?} is not at torso height"
                    );
                    let horizontal = Vec3::new(offset.x, 0.0, offset.z);
                    if horizontal.length_squared() > 1e-6 {
                        assert!(
                            horizontal.normalize().dot(toward) > 0.5,
                            "{name} offset {offset:?} does not face the attacker at bearing {a:.2}"
                        );
                    }
                }
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn spawn_posed_actor(
        app: &mut App,
        skeleton: &ffxi_dat::skel::Skeleton,
        pose: &[Mat4],
        world: Vec3,
    ) -> Entity {
        let wire = app
            .world_mut()
            .spawn(Transform::from_translation(world))
            .id();
        app.world_mut().spawn((
            // ffxi_actor_render.rs spawn_live_actor's actor root, verbatim: the FFXI->Bevy basis
            // in the LOCAL transform and a default (identity) GlobalTransform until PostUpdate
            // runs.
            Transform::from_rotation(kuluu_render_core::coords::ffxi_to_bevy_basis()),
            GlobalTransform::default(),
            kuluu_render_actors::ffxi_actor_render::test_support::render_actor_for_test(
                skeleton.clone(),
                pose.to_vec(),
            ),
            ChildOf(wire),
        ));
        wire
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn particle_stage(gen_id: [u8; 4]) -> ffxi_dat::scheduler::TimedStage {
        ffxi_dat::scheduler::TimedStage {
            frame: 0,
            stage: ffxi_dat::scheduler::SchedulerStage {
                clock_window: None,
                hand_off_to: None,
                routine_call: 0,
                stage_words: ffxi_dat::scheduler::SYNTHESIZED_STAGE_WORDS,
                kind: ffxi_dat::scheduler::StageKind::Particle,
                raw_type: 0,
                delay_frames: 0,
                duration_frames: 0,
                id: gen_id,
                max_loops: 0,
                transition_in: 0,
                transition_out: 0,
                random_group: None,
                actor_rotation: None,
                animation_mode: None,
                hand: None,
                turn_toward_step_degrees: None,
                overlay: None,
                local_dir: HIT_SPARK_DIR,
                model_transform: None,
                follow_points: None,
                screen_color: None,
                afterimage: None,
                actor_fade: None,
                idle_transition_time: None,
                flinch_duration: None,
                flinch_blend: None,
                knockback: None,
                defend_pose: None,
                model_visibility: None,
                look: None,
                death_motion_file_scope: None,
                spell_effect: None,
                light_multiplier: None,
                sound_range: None,
                control_flow: None,
                motion_clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
                random_gate_bit: None,
            },
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn run_hit_spark_stage(
        skeleton: &ffxi_dat::skel::Skeleton,
        pose: &[Mat4],
        assets: crate::scheduler_runtime::ActionAssets,
        gen_id: [u8; 4],
        attacker_world: Vec3,
        victim_world: Vec3,
    ) -> Option<Vec3> {
        let mut app = App::new();
        app.add_plugins(bevy::asset::AssetPlugin::default())
            .init_asset::<Mesh>()
            .init_asset::<Image>()
            .init_asset::<FfxiParticleMaterial>()
            .init_resource::<ParticleSimulator>()
            .init_resource::<kuluu_render_gfx::distortion_pass::ActiveDistortion>()
            .add_message::<crate::scheduler_runtime::SchedulerStageEvent>()
            .add_message::<crate::scheduler_runtime::ParticleSpawnTrace>()
            .add_message::<crate::audio::SfxEvent>()
            .add_systems(Update, spawn_particle_generators);

        let attacker = spawn_posed_actor(&mut app, skeleton, pose, attacker_world);
        let victim = if victim_world == attacker_world {
            attacker
        } else {
            spawn_posed_actor(&mut app, skeleton, pose, victim_world)
        };
        app.world_mut()
            .entity_mut(attacker)
            .insert((assets, crate::scheduler_runtime::ActionTarget(Some(victim))));
        app.world_mut()
            .write_message(crate::scheduler_runtime::SchedulerStageEvent {
                identity: Default::default(),
                actor: attacker,
                target: None,
                stage: particle_stage(gen_id),
                scheduler: HIT_SPARK_DIR,
            });
        app.update();
        app.world()
            .resource::<ParticleSimulator>()
            .generators
            .last()
            .map(|g| g.origin)
    }

    /// The whole wiring, driven through the real system rather than through
    /// `reference_point` alone: the actor root carrying the pose is a CHILD of the wire
    /// entity the stage fires on and PostUpdate has propagated nothing on the frame it is
    /// inserted, so the child descent, the local-transform composition and the attach frame's
    /// translation at the spawn site all have to hold for the spark to land at the
    /// contact point — the victim's ring locator nearest the attacker.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn real_dat_hit_spark_spawns_at_the_contact_point() {
        let (Some(skeleton), Some(defs)) = (retail_hume_m_skeleton(), retail_hit_spark_defs())
        else {
            return;
        };
        let Some(assets) = retail_global_effect_assets() else {
            return;
        };
        let pose = ffxi_actor::skeleton_instance::pose_world(
            &skeleton,
            |_| None,
            ffxi_actor::skeleton_instance::RootTransform::identity(),
            &[],
        );

        const VICTIM_WORLD: Vec3 = Vec3::new(30.0, 2.0, -14.0);
        const ATTACKER_WORLD: Vec3 = Vec3::new(33.0, 2.0, -14.0);
        let toward_attacker = (ATTACKER_WORLD - VICTIM_WORLD).normalize();
        for (gen_id, _) in &defs {
            let name = String::from_utf8_lossy(gen_id).to_string();
            let origin = run_hit_spark_stage(
                &skeleton,
                &pose,
                assets.clone(),
                *gen_id,
                ATTACKER_WORLD,
                VICTIM_WORLD,
            )
            .unwrap_or_else(|| panic!("{name} spawned no generator"));
            let offset = origin - VICTIM_WORLD;
            assert!(
                offset.y.abs() > 0.5,
                "{name} spawned at {origin:?}, not at torso height"
            );
            let horizontal = Vec3::new(offset.x, 0.0, offset.z);
            if horizontal.length_squared() > 1e-6 {
                assert!(
                    horizontal.normalize().dot(toward_attacker) > 0.5,
                    "{name} spawned at {origin:?}, not on the attacker's side"
                );
            }

            // A self-targeted def resolves against the same actor: the ring point nearest its own
            // origin, torso height above the root.
            let self_origin = run_hit_spark_stage(
                &skeleton,
                &pose,
                assets.clone(),
                *gen_id,
                VICTIM_WORLD,
                VICTIM_WORLD,
            )
            .unwrap_or_else(|| panic!("{name} spawned no self-targeted generator"));
            assert!(
                (self_origin - VICTIM_WORLD).y.abs() > 0.5,
                "self-targeted {name} spawned at {self_origin:?}, not at torso height"
            );
        }
    }

    /// With no second actor the selector has nothing to measure against, and with no posed
    /// skeleton (a door, or a model still loading) there is no joint at all: both must fall
    /// back to the actor's feet rather than throwing the effect somewhere arbitrary.
    #[test]
    fn reference_point_without_a_pose_or_a_second_actor_falls_back_to_the_feet() {
        let Some(skeleton) = retail_hume_m_skeleton() else {
            return;
        };
        let pose = ffxi_actor::skeleton_instance::pose_world(
            &skeleton,
            |_| None,
            ffxi_actor::skeleton_instance::RootTransform::identity(),
            &[],
        );
        const FEET: Vec3 = Vec3::new(2.0, 1.0, -5.0);
        let selector = *ffxi_actor::skeleton_instance::NEAREST_JOINT_REFERENCES.start() as u8;
        let unposed = AttachActor {
            world: FEET,
            yaw: Quat::IDENTITY,
            host_bounds: None,
            pose: None,
            fixed_height: None,
        };
        assert_eq!(
            reference_point(&unposed, selector, Some(Vec3::X), None),
            FEET
        );
        let posed = AttachActor {
            world: FEET,
            yaw: Quat::IDENTITY,
            host_bounds: None,
            fixed_height: None,
            pose: Some(AttachPose {
                pose: &pose,
                skeleton: &skeleton,
                root: bevy::math::Affine3A::from_translation(FEET),
                facing_dir: 0.0,
                scale: 1.0,
                posed: true,
                motionless: false,
            }),
        };
        assert_eq!(reference_point(&posed, selector, None, None), FEET);
    }
    /// The reference resolves a bone-attached point to the actor's feet until the model has
    /// finished a pose pass; after one motion the rest locator applies (model 1287 rests its
    /// references 28 and 29 at y = -2.83 and -4.51). The nameplate keeps the table offset.
    #[test]
    fn bone_points_of_a_never_posed_actor_are_its_feet() {
        const FEET: Vec3 = Vec3::new(2.0, 1.0, -5.0);
        use kuluu_render_actors::ffxi_actor_render::test_support::{
            render_actor_for_test, unposed_render_actor_for_test,
        };
        let mut skeleton = synthetic_skeleton();
        for (reference, y) in [(28, -2.83), (29, -4.51)] {
            skeleton.references[reference].position_offset = [0.0, y, 0.0];
        }
        let world_pose = vec![Mat4::IDENTITY; skeleton.joints.len()];
        let never = unposed_render_actor_for_test(skeleton.clone(), world_pose.clone());
        let once = render_actor_for_test(skeleton.clone(), world_pose.clone());
        assert!(!never.pose_evaluated());
        assert!(once.pose_evaluated());
        fn at(actor: &FfxiRenderActor) -> AttachActor<'_> {
            AttachActor {
                world: FEET,
                yaw: Quat::IDENTITY,
                host_bounds: None,
                fixed_height: None,
                pose: Some(AttachPose {
                    pose: actor.world_pose(),
                    skeleton: &actor.skeleton,
                    root: bevy::math::Affine3A::from_translation(FEET),
                    facing_dir: 0.0,
                    scale: 1.0,
                    posed: actor.pose_evaluated(),
                    motionless: actor.body_without_motion(),
                }),
            }
        }
        let nameplate = ffxi_dat::skel::standard_position::ABOVE_HEAD as u8;
        for reference in [28, 29] {
            assert_eq!(reference_point(&at(&never), reference, None, None), FEET);
        }
        assert_eq!(
            reference_point(&at(&once), 28, None, None),
            FEET + Vec3::new(0.0, -2.83, 0.0)
        );
        assert_eq!(
            reference_point(&at(&once), 29, None, None),
            FEET + Vec3::new(0.0, -4.51, 0.0)
        );
        assert_eq!(
            reference_point(&at(&never), nameplate, None, None),
            reference_point(&at(&once), nameplate, None, None)
        );
        assert_eq!(
            reference_matrix_frame(Some(&at(&never)), 28),
            (FEET, Quat::IDENTITY)
        );
        let mut motionless = at(&never);
        if let Some(pose) = motionless.pose.as_mut() {
            pose.motionless = true;
        }
        assert_eq!(
            reference_matrix_frame(Some(&motionless), 28),
            (Vec3::ZERO, Quat::IDENTITY)
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn real_dat_level_up_linked_sparkle_emits_a_rotated_cross_and_bounds_cycles() {
        use crate::scheduler_runtime::{parse_action_bytes, LEVEL_UP_EFFECT_DAT_ID};
        const SOURCE: [u8; 4] = *b"g001";
        const LINK: [u8; 4] = *b"g002";
        const ACTOR_POSITION: Vec3 = Vec3::new(11.0, 4.0, -7.0);
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let bytes = std::fs::read(
            root.resolve(LEVEL_UP_EFFECT_DAT_ID)
                .unwrap()
                .path_under(&root),
        )
        .unwrap();
        let (schedulers, mut assets, _) = parse_action_bytes(&bytes);
        let stage = schedulers
            .iter()
            .flat_map(|s| &s.stages)
            .find(|s| s.stage.kind == StageKind::Particle && s.stage.id == SOURCE)
            .copied()
            .unwrap();
        let source = *assets.particle_def(stage.stage.local_dir, &SOURCE).unwrap();
        assert_eq!(source.immediate_generators[0], Some(LINK));
        assert_eq!(source.child_generator, None);
        let (dir, _) = assets
            .particle_def_scoped(stage.stage.local_dir, &LINK)
            .unwrap();
        assets
            .particle_defs_by_dir
            .get_mut(&(dir, LINK))
            .unwrap()
            .immediate_generators[0] = Some(SOURCE);
        let mut app = App::new();
        app.add_plugins(bevy::asset::AssetPlugin::default())
            .init_asset::<Mesh>()
            .init_asset::<Image>()
            .init_asset::<FfxiParticleMaterial>()
            .init_resource::<ParticleSimulator>()
            .init_resource::<kuluu_render_gfx::distortion_pass::ActiveDistortion>()
            .add_message::<SchedulerStageEvent>()
            .add_message::<crate::scheduler_runtime::ParticleSpawnTrace>()
            .add_message::<crate::audio::SfxEvent>()
            .add_systems(Update, spawn_particle_generators);
        let skeleton = retail_hume_m_skeleton().expect("installed HumeM skeleton is readable");
        let pose = ffxi_actor::skeleton_instance::pose_world(
            &skeleton,
            |_| None,
            ffxi_actor::skeleton_instance::RootTransform::identity(),
            &[],
        );
        let turn = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        assert_eq!(usize::from(source.attach_eid), HUME_M_WAIST_REFERENCE);
        let expected_origin = placed(
            ACTOR_POSITION,
            turn,
            skeleton_reference_point(&skeleton, &pose, HUME_M_WAIST_REFERENCE),
        );
        let actor = spawn_posed_actor(&mut app, &skeleton, &pose, ACTOR_POSITION);
        app.world_mut().entity_mut(actor).insert((
            Transform::from_translation(ACTOR_POSITION).with_rotation(turn),
            assets,
            crate::scheduler_runtime::ActionTarget(Some(actor)),
        ));
        app.world_mut().write_message(SchedulerStageEvent {
            identity: Default::default(),
            actor,
            target: Some(actor),
            stage,
            scheduler: *b"main",
        });
        app.update();
        let mut sim = app.world_mut().resource_mut::<ParticleSimulator>();
        assert_eq!(
            sim.generators.len(),
            2,
            "cyclic links must not allocate forever"
        );
        let first_delta = sim.generators[0].def.frames_per_emission;
        advance_simulator(&mut sim, first_delta);
        let parent = &sim.generators[0];
        let child = &sim.generators[1];
        assert!(!parent.particles.is_empty());
        assert_eq!(child.particles.len(), parent.particles.len());
        assert_eq!(child.particles[0].pos, parent.particles[0].pos);
        assert_eq!(child.origin, parent.origin);
        assert!(parent.origin.distance(expected_origin) < AXIS_TOLERANCE);
        assert!(
            particle_draw(child, &child.particles[0], &sim.clock)
                .world
                .distance(expected_origin + turn * parent.particles[0].pos)
                < AXIS_TOLERANCE,
            "the actor transform must not apply twice"
        );
        sim.generators[0].stopped = true;
        advance_simulator(&mut sim, ROUTINE_FPS / 4.0);
        let child = &sim.generators[1];
        let mut mesh = empty_mesh();
        rebuild_mesh(
            child,
            view(Quat::IDENTITY),
            &CelestialClock::default(),
            &mut mesh,
        );
        let positions = mesh
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .unwrap()
            .as_float3()
            .unwrap();
        let template = &child.template.positions;
        let (a, b) = (0..template.len())
            .flat_map(|a| (a + 1..template.len()).map(move |b| (a, b)))
            .find(|&(a, b)| template[a].x == template[b].x && template[a].y != template[b].y)
            .unwrap();
        let edge = Vec3::from_array(positions[a]) - Vec3::from_array(positions[b]);
        const AXIS_TOLERANCE: f32 = 0.001;
        assert!(edge.x.abs() > 0.0);
        assert!(
            edge.y.abs() < edge.x.abs() * AXIS_TOLERANCE,
            "the authored vertical edge rotates onto the horizontal camera axis: {edge:?}"
        );
        let entities = sim.drain_entities();
        assert_eq!(
            entities.len(),
            2,
            "session cleanup drains parent and linked mesh ownership"
        );
        assert!(sim.generators.is_empty());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn real_dat_level_up_zero_window_emits_and_rises_in_bevy_space() {
        use crate::scheduler_runtime::{parse_action_bytes, LEVEL_UP_EFFECT_DAT_ID};
        const LETTERING_MESH: [u8; 4] = *b"lvu1";
        const FIRST_TICK_FRAMES: f32 = ROUTINE_FPS;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            eprintln!("SKIP: level-up DAT test needs a registered install");
            return;
        };
        let bytes = std::fs::read(
            root.resolve(LEVEL_UP_EFFECT_DAT_ID)
                .unwrap()
                .path_under(&root),
        )
        .unwrap();
        let g000_raw = ffxi_dat::chunk::walk(&bytes)
            .flatten()
            .find(|c| c.name == *b"g000")
            .expect("level-up DAT contains the lettering generator");
        const TEST_PINNED_POSITION_HEADER: u32 = 0x8102;
        const TEST_PINNED_DAMPING_HEADER: u32 = 0x832c;
        let header_offset = |header: u32| {
            g000_raw
                .data
                .windows(size_of::<u32>())
                .position(|bytes| bytes == header.to_le_bytes())
                .expect("level-up DAT carries the updater header")
        };
        assert!(
            header_offset(TEST_PINNED_POSITION_HEADER) < header_offset(TEST_PINNED_DAMPING_HEADER)
        );
        let (schedulers, assets, _) = parse_action_bytes(&bytes);
        let stage = schedulers
            .iter()
            .flat_map(|s| &s.stages)
            .find(|s| {
                s.stage.kind == StageKind::Particle
                    && assets
                        .particle_def(s.stage.local_dir, &s.stage.id)
                        .is_some_and(|d| d.mesh_id == LETTERING_MESH)
            })
            .copied()
            .expect("level-up DAT schedules its lettering generator");
        assert_eq!(stage.stage.duration_frames, 0);
        let mut app = App::new();
        app.add_plugins(bevy::asset::AssetPlugin::default())
            .init_asset::<Mesh>()
            .init_asset::<Image>()
            .init_asset::<FfxiParticleMaterial>()
            .init_resource::<ParticleSimulator>()
            .init_resource::<kuluu_render_gfx::distortion_pass::ActiveDistortion>()
            .add_message::<SchedulerStageEvent>()
            .add_message::<crate::scheduler_runtime::ParticleSpawnTrace>()
            .add_message::<crate::audio::SfxEvent>()
            .add_systems(Update, spawn_particle_generators);
        let skeleton = retail_hume_m_skeleton().expect("installed HumeM skeleton is readable");
        let pose = ffxi_actor::skeleton_instance::pose_world(
            &skeleton,
            |_| None,
            ffxi_actor::skeleton_instance::RootTransform::identity(),
            &[],
        );
        const ACTOR_WORLD: Vec3 = Vec3::new(7.0, 2.0, -3.0);
        let def = assets
            .particle_def(stage.stage.local_dir, &stage.stage.id)
            .unwrap();
        assert_eq!(usize::from(def.attach_eid), HUME_M_WAIST_REFERENCE);
        let expected_origin = placed(
            ACTOR_WORLD,
            Quat::IDENTITY,
            skeleton_reference_point(&skeleton, &pose, HUME_M_WAIST_REFERENCE),
        );
        let actor = spawn_posed_actor(&mut app, &skeleton, &pose, ACTOR_WORLD);
        app.world_mut().entity_mut(actor).insert(assets);
        app.world_mut().write_message(SchedulerStageEvent {
            identity: Default::default(),
            actor,
            target: None,
            stage,
            scheduler: *b"main",
        });
        app.update();
        let mut sim = app.world_mut().resource_mut::<ParticleSimulator>();
        let g = sim
            .generators
            .iter_mut()
            .find(|g| g.def.mesh_id == LETTERING_MESH)
            .unwrap();
        assert!(
            g.origin
                .abs_diff_eq(expected_origin, f32::EPSILON * ROUTINE_FPS),
            "lettering origin {:?} must follow the posed authored joint {:?}",
            g.origin,
            expected_origin
        );
        assert!(g.def.frames_per_emission > FIRST_TICK_FRAMES);
        assert!(g.def.init_velocity[1] < 0.0);
        advance_generator(g, FIRST_TICK_FRAMES);
        assert_eq!(g.particles.len(), 1);
        let initial_velocity = g.particles[0].vel;
        let authored_damping = g
            .def
            .velocity_dampener
            .expect("level-up lettering has authored damping")[0];
        advance_generator(g, FIRST_TICK_FRAMES);
        assert_eq!(
            g.particles[0].vel,
            initial_velocity * authored_damping.powf(FIRST_TICK_FRAMES)
        );
        assert_eq!(g.particles.len(), 1);
        assert!(
            g.particles[0].pos.y > 0.0,
            "authored upward DAT motion rises in Bevy"
        );
        assert_eq!(
            g.vel_basis,
            kuluu_render_core::coords::mzb_to_bevy(kuluu_snapshot::Vec3 {
                x: Vec3::ONE.x,
                y: Vec3::ONE.y,
                z: Vec3::ONE.z
            })
        );
        let life_frames = g.def.max_life_frames;
        advance_generator(g, life_frames);
        assert!(
            g.particles.is_empty(),
            "zero-window burst expires without respawning"
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    const SYNTHETIC_GENERATOR: [u8; 4] = *b"gsyn";
    #[cfg(not(target_arch = "wasm32"))]
    const SYNTHETIC_MESH: [u8; 4] = *b"msyn";
    // A two-joint stand-in for a playable skeleton, in FFXI axes (Y down): reference 1 is the
    // waist joint 1.05 above the feet and 0.1 to +x, reference 2 the nameplate 2.0 up, 13-20 a
    // ring at 1.1 up, 21 a chest point 1.24 up, 49-51 the unplaced selectors; the one bounding
    // box spans 3.4 x 2.85 so the fit scales are 2.0 wide and 1.5 tall.
    const SYNTHETIC_WAIST_JOINT: Vec3 = Vec3::new(0.1, -1.05, 0.0);
    const SYNTHETIC_NAMEPLATE_OFFSET: Vec3 = Vec3::new(0.0, -2.0, 0.0);
    const SYNTHETIC_CHEST_OFFSET: Vec3 = Vec3::new(0.0, -1.24, 0.0);
    const SYNTHETIC_CHEST_REFERENCE: usize = 21;
    const SYNTHETIC_LEFT_HAND_OFFSET: Vec3 = Vec3::new(0.4, -0.9, 0.0);
    const SYNTHETIC_LEFT_HAND_ALIAS: u8 = 54;
    const SYNTHETIC_RING_HEIGHT: f32 = -1.1;
    const SYNTHETIC_RING_RADIUS: f32 = 0.3;
    const SYNTHETIC_BOX_WIDTH: f32 = 3.4;
    const SYNTHETIC_BOX_HEIGHT: f32 = 2.85;
    const SYNTHETIC_REFERENCE_TABLE_LEN: usize = 128;

    fn synthetic_skeleton() -> ffxi_dat::skel::Skeleton {
        use ffxi_dat::skel::{BoundingBox, Joint, JointReference, Skeleton};
        let identity = [0.0, 0.0, 0.0, 1.0];
        let joints = vec![
            Joint {
                rotation: identity,
                translation: [0.0; 3],
                parent: None,
            },
            Joint {
                rotation: identity,
                translation: SYNTHETIC_WAIST_JOINT.to_array(),
                parent: Some(0),
            },
        ];
        let at_root = |offset: Vec3| JointReference {
            index: 0,
            rotation: [0.0; 3],
            position_offset: offset.to_array(),
        };
        let mut references: Vec<JointReference> = (0..SYNTHETIC_REFERENCE_TABLE_LEN)
            .map(|_| at_root(Vec3::ZERO))
            .collect();
        references[1] = JointReference {
            index: 1,
            rotation: [0.0; 3],
            position_offset: [0.0; 3],
        };
        references[ffxi_dat::skel::standard_position::ABOVE_HEAD] =
            at_root(SYNTHETIC_NAMEPLATE_OFFSET);
        references[SYNTHETIC_CHEST_REFERENCE] = at_root(SYNTHETIC_CHEST_OFFSET);
        references[ffxi_dat::skel::standard_position::LEFT_HAND] =
            at_root(SYNTHETIC_LEFT_HAND_OFFSET);
        let ring = ffxi_actor::skeleton_instance::RING_JOINT_REFERENCES;
        let ring_len = ring.clone().count() as f32;
        for (k, reference) in ring.enumerate() {
            let a = k as f32 * std::f32::consts::TAU / ring_len;
            references[reference] = at_root(Vec3::new(
                a.cos() * SYNTHETIC_RING_RADIUS,
                SYNTHETIC_RING_HEIGHT,
                a.sin() * SYNTHETIC_RING_RADIUS,
            ));
        }
        Skeleton {
            id: ffxi_dat::datid::DatId::from_str("synt"),
            joints,
            references,
            look_at_limits: Vec::new(),
            bounding_boxes: vec![BoundingBox {
                y_max: 0.0,
                y_min: -SYNTHETIC_BOX_HEIGHT,
                x_max: SYNTHETIC_BOX_WIDTH / 2.0,
                x_min: -SYNTHETIC_BOX_WIDTH / 2.0,
                z_max: 0.5,
                z_min: -0.5,
            }],
        }
    }

    fn synthetic_pose(skeleton: &ffxi_dat::skel::Skeleton) -> Vec<Mat4> {
        ffxi_actor::skeleton_instance::pose_world(
            skeleton,
            |_| None,
            ffxi_actor::skeleton_instance::RootTransform::identity(),
            &[],
        )
    }

    // Where the record's reference point lands in Bevy space for an actor standing at `world`
    // turned by `yaw`: the FFXI-frame offset through the FFXI->Bevy basis, then the yaw.
    fn placed(world: Vec3, yaw: Quat, offset_ffxi: Vec3) -> Vec3 {
        world + yaw * (kuluu_render_core::coords::ffxi_to_bevy_basis() * offset_ffxi)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn synthetic_assets(
        def: ParticleGeneratorDef,
        id: [u8; 4],
    ) -> crate::scheduler_runtime::ActionAssets {
        let mut assets = crate::scheduler_runtime::ActionAssets::default();
        assets.d3ms.insert(
            def.mesh_id,
            ffxi_dat::d3m::D3m {
                name: def.mesh_id,
                num_triangles: 1,
                material_count: 0,
                texture_name: [0; 16],
                entries: Vec::new(),
                vertices: [Vec3::NEG_X, Vec3::X, Vec3::Y]
                    .into_iter()
                    .map(|pos| ffxi_dat::d3m::D3mVertex {
                        pos: pos.to_array(),
                        normal: Vec3::Z.to_array(),
                        color: Vec4::ONE.to_array(),
                        uv: Vec2::ZERO.to_array(),
                    })
                    .collect(),
            },
        );
        assets.particle_defs.insert(id, def);
        assets
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn synthetic_attached_def() -> ParticleGeneratorDef {
        let mut d = def(ROUTINE_FPS, ROUTINE_FPS, 0);
        d.mesh_id = SYNTHETIC_MESH;
        d.base_position = [0.0; 3];
        d.init_velocity = [0.0; 3];
        d
    }

    // Which actor-DAT generators start without a stage, by attach mode
    // (docs/actor-auto-run-generator-observations-20261129.json).
    #[test]
    fn actor_auto_start_follows_the_attach_mode() {
        let mut d = def(0.0, 1.0, 1);
        d.auto_run = true;
        let when = |mode: u8| {
            let mut d = d;
            d.attach_mode = mode;
            ActorAutoStart::of(&d)
        };
        for mode in [1, 2, 4, 5, 7, 8, 9, 10, 11, 12, 16, 17, 18, 19] {
            assert_eq!(when(mode), Some(ActorAutoStart::ModelLoad), "mode {mode}");
        }
        for mode in [0, 14, 15, 20] {
            assert_eq!(
                when(mode),
                Some(ActorAutoStart::ResourceBuild),
                "mode {mode}"
            );
        }
        for mode in [3, 6, 13, 21] {
            assert_eq!(when(mode), None, "mode {mode}");
        }
        d.auto_run = false;
        d.attach_mode = 1;
        assert_eq!(ActorAutoStart::of(&d), None);
    }

    // An actor starts its model-load and resource-build generators, skips target-bound ones,
    // and starts at most 128 model-load generators.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn actor_spawn_starts_the_auto_run_set_up_to_the_cap() {
        let mut generator = synthetic_attached_def();
        generator.auto_run = true;
        let mut assets = synthetic_assets(generator, *b"base");
        let named = |i: usize| *format!("m{i:03}").as_bytes().first_chunk::<4>().unwrap();
        for i in 0..130 {
            assets.particle_defs.insert(named(i), generator);
        }
        for (name, mode) in [(*b"tgt3", 3), (*b"tg13", 13), (*b"rb00", 0), (*b"rb20", 20)] {
            let mut d = generator;
            d.attach_mode = mode;
            assets.particle_defs.insert(name, d);
        }
        let mut idle = generator;
        idle.auto_run = false;
        assets.particle_defs.insert(*b"idle", idle);

        let mut app = particle_app();
        app.add_systems(Update, spawn_actor_auto_run_particles);
        let wire = app.world_mut().spawn(Transform::IDENTITY).id();
        app.world_mut().spawn((
            Transform::IDENTITY,
            ChildOf(wire),
            ActorAutoRunEffects {
                assets: std::sync::Arc::new(assets),
            },
        ));
        app.update();

        let started: std::collections::BTreeSet<[u8; 4]> = app
            .world()
            .resource::<ParticleSimulator>()
            .generators
            .iter()
            .filter_map(|g| g.auto_owner.map(|(_, name)| name))
            .collect();
        assert!(started.contains(b"rb00") && started.contains(b"rb20"));
        assert!(!started.contains(b"tgt3") && !started.contains(b"tg13"));
        assert!(!started.contains(b"idle"));
        let model_load = started.iter().filter(|n| *n != b"rb00" && *n != b"rb20");
        assert_eq!(model_load.count(), ACTOR_MODEL_LOAD_CAP);
    }

    // docs/charts/world-render-airship-deck-lamps.md: the skip covers model-load starts only.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn an_actor_without_model_load_starts_keeps_its_resource_build_starts() {
        let mut lamp = synthetic_attached_def();
        lamp.auto_run = true;
        assert_eq!(ActorAutoStart::of(&lamp), Some(ActorAutoStart::ModelLoad));
        let mut built = lamp;
        built.attach_mode = 0;

        let started = |skip: bool| {
            let mut assets = synthetic_assets(lamp, *b"spl1");
            assets.particle_defs.insert(*b"rb00", built);
            let mut app = particle_app();
            app.add_systems(Update, spawn_actor_auto_run_particles);
            let wire = app.world_mut().spawn(Transform::IDENTITY).id();
            let mut root = app.world_mut().spawn((
                Transform::IDENTITY,
                ChildOf(wire),
                ActorAutoRunEffects {
                    assets: std::sync::Arc::new(assets),
                },
            ));
            if skip {
                root.insert(NoModelLoadStarts);
            }
            app.update();
            let mut names: Vec<[u8; 4]> = app
                .world()
                .resource::<ParticleSimulator>()
                .generators
                .iter()
                .filter_map(|g| g.auto_owner.map(|(_, name)| name))
                .collect();
            names.sort_unstable();
            names
        };
        assert_eq!(started(false), [*b"rb00", *b"spl1"]);
        assert_eq!(started(true), [*b"rb00"]);
    }

    // Throne Room yam_ ds00 and un01 are auto-run 0x22 haze generators of the Shadow Lord model.
    #[test]
    fn an_actor_model_starts_its_auto_run_haze_generators() {
        let mut view = synthetic_attached_def();
        view.auto_run = true;
        let haze = |view: ParticleGeneratorDef| ffxi_dat::particle_gen::DistortionGeneratorDef {
            auto_run: view.auto_run,
            frames_per_emission: view.frames_per_emission,
            max_life_frames: view.max_life_frames,
            haze_offset: 0.02,
            generator_view: view,
            ..Default::default()
        };
        let mut idle = view;
        idle.auto_run = false;
        let mut assets = crate::scheduler_runtime::ActionAssets::default();
        assets.distortion_defs.insert(*b"ds00", haze(view));
        assets.distortion_defs.insert(*b"idle", haze(idle));

        let mut app = particle_app();
        app.add_systems(Update, spawn_actor_auto_run_particles);
        let wire = app.world_mut().spawn(Transform::IDENTITY).id();
        app.world_mut().spawn((
            Transform::IDENTITY,
            ChildOf(wire),
            ActorAutoRunEffects {
                assets: std::sync::Arc::new(assets),
            },
        ));
        app.update();

        let mut sim = app.world_mut().resource_mut::<ParticleSimulator>();
        let started: Vec<_> = sim
            .generators
            .iter()
            .map(|g| (g.auto_owner, g.haze_offset, g.stopped))
            .collect();
        assert_eq!(started, vec![(Some((wire, *b"ds00")), Some(0.02), false)]);
        sim.stop_generator(wire, *b"ds00");
        assert!(sim.generators[0].stopped);
    }

    // Throne Room event 32004: the Shadow Lord spawns `CUTSCENE_ONLY`, the event shows it,
    // hides it late, and ends. Its model's auto-run generators start at the first show, run
    // through the hide and go with the event, and the routine-started `fe??` never start here.
    // docs/throne-room-32004-timeline-implement-c399-w18-20261223.json
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn real_dat_event_actor_auto_run_generators_live_from_first_show_to_event_end() {
        use kuluu_render_core::entity_table::EntityTable;
        const SHADOW_LORD_MODEL_FILE: u32 = 2089;
        const ACTOR_ID: u32 = 0x10A50FD;
        let Some(bytes) = zone_bytes(SHADOW_LORD_MODEL_FILE) else {
            eprintln!("skipping: no retail DAT root (set FFXI_DAT_PATH)");
            return;
        };
        let (_, assets, _) = kuluu_render_gfx::action_assets::parse_action_bytes(&bytes);
        let actor = kuluu_snapshot::Entity {
            id: ACTOR_ID,
            act_index: 253,
            kind: kuluu_snapshot::EntityKind::Npc,
            name: None,
            pos: kuluu_snapshot::Vec3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            heading: 0,
            hp_pct: None,
            bt_target_id: 0,
            face_target: 0,
            position_update: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            look: None,
            animation: 0,
            animationsub: 6,
            mount: None,
            status: kuluu_snapshot::status_type::CUTSCENE_ONLY,
            char_flags: Default::default(),
            monstrosity: false,
            monster_name: None,
            costume: None,
            name_vis: None,
        };
        let mut app = particle_app();
        app.init_resource::<EntityTable>()
            .add_systems(Update, spawn_actor_auto_run_particles);
        app.world_mut().resource_mut::<EntityTable>().upsert(&actor);
        let wire = app
            .world_mut()
            .spawn((
                Transform::IDENTITY,
                kuluu_render_core::components::WorldEntity {
                    id: ACTOR_ID,
                    act_index: 253,
                    kind: kuluu_snapshot::EntityKind::Npc,
                },
            ))
            .id();
        app.world_mut().spawn((
            Transform::IDENTITY,
            ChildOf(wire),
            ActorAutoRunEffects {
                assets: std::sync::Arc::new(assets),
            },
        ));
        let running = |app: &App| -> Vec<[u8; 4]> {
            let mut names: Vec<_> = app
                .world()
                .resource::<ParticleSimulator>()
                .generators
                .iter()
                .filter(|g| !g.stopped)
                .filter_map(|g| g.auto_owner.map(|(_, name)| name))
                .collect();
            names.sort_unstable();
            names
        };
        let cue = |app: &mut App, shown: bool| {
            app.world_mut()
                .resource_mut::<EntityTable>()
                .set_cutscene_shown(ACTOR_ID, shown);
            app.update();
        };
        app.update();
        assert!(running(&app).is_empty(), "nothing starts at model load");
        cue(&mut app, false);
        assert!(
            running(&app).is_empty(),
            "nothing starts under an event hide"
        );
        cue(&mut app, true);
        let started = running(&app);
        for name in [b"ds00", b"un00", b"un01"] {
            assert!(started.contains(name), "the first show starts {name:?}");
        }
        assert!(!started.iter().any(|name| name.starts_with(b"fe")));
        cue(&mut app, false);
        assert_eq!(running(&app), started, "a later hide keeps them");
        app.world_mut()
            .resource_mut::<EntityTable>()
            .clear_cutscene_shown();
        app.update();
        assert!(running(&app).is_empty(), "the event end removes them");
        assert!(app
            .world()
            .resource::<ParticleSimulator>()
            .generators
            .iter()
            .all(|g| g.particles.is_empty()));
    }

    // A gated actor runs nothing. When the 0x077 list releases it, its model-load generators
    // start, not its resource-build ones. When the gate closes again, they stop and clear.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_gated_actor_suspends_and_resumes_its_auto_run_generators() {
        const ACTOR_ID: u32 = 17736072;
        let mut generator = synthetic_attached_def();
        generator.auto_run = true;
        let mut assets = synthetic_assets(generator, *b"kir0");
        let mut built = generator;
        built.attach_mode = ffxi_dat::particle_gen::attach_mode::UNATTACHED;
        assets.particle_defs.insert(*b"rb00", built);

        let gated = |listed: bool| kuluu_snapshot::Entity {
            id: ACTOR_ID,
            act_index: 392,
            kind: kuluu_snapshot::EntityKind::Npc,
            name: None,
            pos: kuluu_snapshot::Vec3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            heading: 0,
            hp_pct: None,
            bt_target_id: 0,
            face_target: 0,
            position_update: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            look: None,
            animation: 0,
            animationsub: 0,
            mount: None,
            status: 0,
            char_flags: kuluu_snapshot::CharFlags {
                auto_party: true,
                visibility_listed: listed,
                ..Default::default()
            },
            monstrosity: false,
            monster_name: None,
            costume: None,
            name_vis: None,
        };
        let mut app = particle_app();
        app.add_systems(Update, spawn_actor_auto_run_particles);
        let mut table = kuluu_render_core::entity_table::EntityTable::default();
        table.upsert(&gated(false));
        app.insert_resource(table);
        let wire = app
            .world_mut()
            .spawn((
                Transform::IDENTITY,
                kuluu_render_core::components::WorldEntity {
                    id: ACTOR_ID,
                    act_index: 392,
                    kind: kuluu_snapshot::EntityKind::Npc,
                },
            ))
            .id();
        app.world_mut().spawn((
            Transform::IDENTITY,
            ChildOf(wire),
            ActorAutoRunEffects {
                assets: std::sync::Arc::new(assets),
            },
        ));
        let running = |app: &App| -> Vec<[u8; 4]> {
            let mut names: Vec<_> = app
                .world()
                .resource::<ParticleSimulator>()
                .generators
                .iter()
                .filter(|g| !g.stopped)
                .filter_map(|g| g.auto_owner.map(|(_, name)| name))
                .collect();
            names.sort_unstable();
            names
        };

        app.update();
        assert!(running(&app).is_empty(), "a gated actor starts nothing");

        let set_listed = |app: &mut App, listed: bool| {
            app.world_mut()
                .resource_mut::<kuluu_render_core::entity_table::EntityTable>()
                .upsert(&gated(listed));
            app.update();
        };
        set_listed(&mut app, true);
        assert_eq!(running(&app), vec![*b"kir0"]);

        set_listed(&mut app, false);
        assert!(running(&app).is_empty());
        assert!(app
            .world()
            .resource::<ParticleSimulator>()
            .generators
            .iter()
            .all(|g| g.particles.is_empty()));
    }

    // A corpse keeps its auto-run generators through the hold and the fade. They hide and
    // clear when the body is gone, and a raise that ends the sequence shows the same ones.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_gone_corpse_hides_its_auto_run_generators() {
        use kuluu_render_actors::corpse_fade::{ActorDespawnSequence, DespawnPhase};
        let mut generator = synthetic_attached_def();
        generator.auto_run = true;
        let assets = synthetic_assets(generator, *b"glow");
        let mut app = particle_app();
        app.add_systems(Update, spawn_actor_auto_run_particles);
        let wire = app.world_mut().spawn(Transform::IDENTITY).id();
        app.world_mut().spawn((
            Transform::IDENTITY,
            ChildOf(wire),
            ActorAutoRunEffects {
                assets: std::sync::Arc::new(assets),
            },
        ));
        let running = |app: &App| {
            app.world()
                .resource::<ParticleSimulator>()
                .generators
                .iter()
                .filter(|g| !g.stopped && !g.hidden && g.auto_owner.is_some())
                .count()
        };
        let set_phase = |app: &mut App, phase: Option<DespawnPhase>| {
            let mut entity = app.world_mut().entity_mut(wire);
            match phase {
                Some(phase) => entity.insert(ActorDespawnSequence {
                    elapsed: 0.0,
                    phase,
                }),
                None => entity.remove::<ActorDespawnSequence>(),
            };
            app.update();
        };

        set_phase(&mut app, Some(DespawnPhase::Hold));
        assert_eq!(running(&app), 1, "the held corpse keeps its effect");
        set_phase(&mut app, Some(DespawnPhase::Fade));
        assert_eq!(running(&app), 1, "the fading corpse keeps its effect");
        set_phase(&mut app, Some(DespawnPhase::Gone));
        assert_eq!(running(&app), 0, "the effect hides with the body");
        set_phase(&mut app, Some(DespawnPhase::Disappeared));
        assert_eq!(running(&app), 0, "a disappeared corpse draws nothing");
        assert!(app
            .world()
            .resource::<ParticleSimulator>()
            .generators
            .iter()
            .all(|g| g.particles.is_empty()));
        set_phase(&mut app, None);
        assert_eq!(running(&app), 1, "a raise shows the effect again");
        assert_eq!(
            app.world().resource::<ParticleSimulator>().generators.len(),
            1,
            "the raise starts no second instance"
        );
    }

    #[test]
    fn auto_run_step_starts_only_at_model_load_and_gate_resume() {
        use ActorAutoRunState::{Hidden, Running, Suspended};
        use AutoRunHold::Gated;
        let hidden = Some(AutoRunHold::Hidden);
        let cases = [
            (None, None, Running, Some(AutoRunStep::Start)),
            (None, hidden, Hidden, Some(AutoRunStep::Start)),
            (None, Some(Gated), Suspended, None),
            (Some(Running), None, Running, None),
            (Some(Running), hidden, Hidden, None),
            (Some(Hidden), None, Running, None),
            (Some(Hidden), hidden, Hidden, None),
            (
                Some(Running),
                Some(Gated),
                Suspended,
                Some(AutoRunStep::Suspend),
            ),
            (
                Some(Hidden),
                Some(Gated),
                Suspended,
                Some(AutoRunStep::Suspend),
            ),
            (Some(Suspended), Some(Gated), Suspended, None),
            (Some(Suspended), None, Running, Some(AutoRunStep::Resume)),
            (Some(Suspended), hidden, Hidden, Some(AutoRunStep::Resume)),
            (
                Some(Running),
                Some(AutoRunHold::NotShown),
                Suspended,
                Some(AutoRunStep::Suspend),
            ),
            (Some(Running), Some(AutoRunHold::EventHidden), Running, None),
        ];
        for (state, hold, next, step) in cases {
            assert_eq!(
                auto_run_step(state, hold),
                (next, step),
                "{state:?} {hold:?}"
            );
        }
    }

    // A mob that arrives dead starts its model-load generators hidden. Its
    // routines stop them while the body is hidden, as the `init` stop branch does, so the raise
    // that follows shows nothing and starts nothing.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_raise_after_a_dead_arrival_keeps_the_stopped_auto_run_generators_off() {
        use kuluu_render_actors::corpse_fade::{ActorDespawnSequence, DespawnPhase};
        let mut generator = synthetic_attached_def();
        generator.auto_run = true;
        let assets = synthetic_assets(generator, *b"glow");
        for stop in [true, false] {
            let mut app = particle_app();
            app.add_systems(Update, spawn_actor_auto_run_particles);
            let wire = app
                .world_mut()
                .spawn((
                    Transform::IDENTITY,
                    ActorDespawnSequence {
                        elapsed: 0.0,
                        phase: DespawnPhase::Disappeared,
                    },
                ))
                .id();
            app.world_mut().spawn((
                Transform::IDENTITY,
                ChildOf(wire),
                ActorAutoRunEffects {
                    assets: std::sync::Arc::new(assets.clone()),
                },
            ));
            let generators = |app: &App| -> Vec<(bool, bool)> {
                app.world()
                    .resource::<ParticleSimulator>()
                    .generators
                    .iter()
                    .filter(|g| g.auto_owner.is_some())
                    .map(|g| (g.stopped, g.hidden))
                    .collect()
            };

            app.update();
            assert_eq!(generators(&app), vec![(false, true)], "started hidden");
            if stop {
                app.world_mut()
                    .resource_mut::<ParticleSimulator>()
                    .stop_generator(wire, *b"glow");
            }
            app.update();
            app.world_mut()
                .entity_mut(wire)
                .remove::<ActorDespawnSequence>();
            app.update();
            app.update();
            let after = generators(&app);
            if stop {
                assert!(
                    after.iter().all(|(stopped, _)| *stopped),
                    "the raise restarts nothing: {after:?}"
                );
            } else {
                assert_eq!(
                    after,
                    vec![(false, false)],
                    "the raise shows the same generator"
                );
            }
        }
    }

    // A crate or blade model is a routine-started mesh generator with no auto-run definition.
    #[test]
    fn an_actorless_disappear_record_hides_and_restores_the_owner_routines() {
        use kuluu_render_core::components::WorldEntity;
        use kuluu_render_core::entity_table::EntityTable;
        use kuluu_snapshot::{status_type, Entity as Wire, EntityKind, Vec3 as WirePos};
        let mob = |status| Wire {
            id: 1,
            act_index: 1,
            kind: EntityKind::Mob,
            name: None,
            pos: WirePos {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            heading: 0,
            hp_pct: Some(100),
            bt_target_id: 0,
            face_target: 0,
            position_update: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            look: None,
            animation: 0,
            animationsub: 0,
            mount: None,
            status,
            char_flags: Default::default(),
            monstrosity: false,
            monster_name: None,
            costume: None,
            name_vis: None,
        };
        let mut app = App::new();
        app.init_resource::<ParticleSimulator>()
            .init_resource::<EntityTable>()
            .init_resource::<kuluu_render_core::snapshot::EventLog>()
            .add_systems(Update, hide_effects_of_actorless_records);
        let owner = app
            .world_mut()
            .spawn(WorldEntity {
                id: 1,
                act_index: 1,
                kind: EntityKind::Mob,
            })
            .id();
        let mut g = live(def(100.0, 1.0, 1), 5.0);
        g.origin_routine = Some(RoutineOrigin {
            owner,
            target: None,
            gen_id: *b"box0",
            routine: *b"init",
        });
        app.world_mut()
            .resource_mut::<ParticleSimulator>()
            .generators
            .push(g);
        for (status, hidden) in [
            (status_type::DISAPPEAR, true),
            (status_type::NORMAL, false),
            (status_type::INVISIBLE, true),
            (status_type::NORMAL, false),
        ] {
            app.world_mut()
                .resource_mut::<EntityTable>()
                .upsert(&mob(status));
            app.update();
            let g = &app.world().resource::<ParticleSimulator>().generators[0];
            assert_eq!((g.hidden, g.stopped), (hidden, false));
        }
        for hidden in [true, false] {
            let ids = std::collections::HashSet::from_iter(hidden.then_some(1));
            app.world_mut()
                .resource_mut::<EntityTable>()
                .set_withheld(&ids);
            app.update();
            let g = &app.world().resource::<ParticleSimulator>().generators[0];
            assert_eq!((g.hidden, g.stopped), (hidden, false), "withheld");
        }
        // A participant of the running event keeps its effects even in DISAPPEAR.
        app.world_mut()
            .resource_mut::<EntityTable>()
            .upsert(&mob(status_type::DISAPPEAR));
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::CutsceneStarted { event_id: 30035 });
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::Cutscene {
                cue: kuluu_snapshot::CutsceneCue::EventParticipant { server_id: 1 },
            });
        app.update();
        let g = &app.world().resource::<ParticleSimulator>().generators[0];
        assert_eq!((g.hidden, g.stopped), (false, false), "event participant");
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::CutsceneEnded);
        app.update();
        let g = &app.world().resource::<ParticleSimulator>().generators[0];
        assert_eq!((g.hidden, g.stopped), (true, false), "after the event");
    }

    // The auto-run generators of a released model stop, and the other actor's keep running.
    #[test]
    fn releasing_a_model_clears_its_auto_run_generators() {
        let mut sim = ParticleSimulator::default();
        let owner = Entity::from_raw_u32(7).unwrap();
        let other = Entity::from_raw_u32(8).unwrap();
        for who in [owner, other] {
            let mut g = live(def(100.0, 1.0, 1), 5.0);
            g.auto_owner = Some((who, *b"rr00"));
            sim.generators.push(g);
        }
        sim.clear_owner_auto_run(owner);
        let stopped: Vec<_> = sim.generators.iter().map(|g| g.stopped).collect();
        assert_eq!(stopped, vec![true, false]);
    }

    // A generator that the actor's own routine started with an auto-run definition hides with
    // the body too, such as a swirl that `init` starts through an `efon` call.
    #[test]
    fn hiding_an_owner_covers_its_routine_started_auto_run_generators() {
        let mut sim = ParticleSimulator::default();
        let owner = Entity::from_raw_u32(7).unwrap();
        let other = Entity::from_raw_u32(8).unwrap();
        let mut d = def(100.0, 1.0, 1);
        d.auto_run = true;
        for (who, auto_run) in [(owner, true), (owner, false), (other, true)] {
            let mut g = live(d, 5.0);
            g.auto_run = auto_run;
            g.origin_routine = Some(RoutineOrigin {
                owner: who,
                target: None,
                gen_id: *b"rr00",
                routine: *b"efon",
            });
            sim.generators.push(g);
        }
        sim.hide_auto_run(owner, true);
        let hidden: Vec<_> = sim.generators.iter().map(|g| g.hidden).collect();
        assert_eq!(hidden, vec![true, false, false]);
        sim.hide_auto_run(owner, false);
        assert!(sim.generators.iter().all(|g| !g.hidden && !g.stopped));
    }

    // A routine generator that the actor started before its body went (the moogle's `isi0`
    // spark) ends with the owner's model, and another actor's generators stay.
    #[test]
    fn ending_an_owners_routines_stops_only_its_generators() {
        let mut sim = ParticleSimulator::default();
        let owner = Entity::from_raw_u32(7).unwrap();
        let other = Entity::from_raw_u32(8).unwrap();
        for who in [owner, other] {
            let mut g = live(def(100.0, 1.0, 1), 5.0);
            g.origin_routine = Some(RoutineOrigin {
                owner: who,
                target: None,
                gen_id: *b"isi0",
                routine: *b"init",
            });
            sim.generators.push(g);
        }
        sim.end_owner_routines(owner);
        let stopped: Vec<_> = sim.generators.iter().map(|g| g.stopped).collect();
        assert_eq!(stopped, vec![true, false]);
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn particle_app() -> App {
        let mut app = App::new();
        app.add_plugins(bevy::asset::AssetPlugin::default())
            .init_asset::<Mesh>()
            .init_asset::<Image>()
            .init_asset::<FfxiParticleMaterial>()
            .init_resource::<ParticleSimulator>()
            .init_resource::<kuluu_render_gfx::distortion_pass::ActiveDistortion>()
            .add_message::<SchedulerStageEvent>()
            .add_message::<crate::scheduler_runtime::ParticleSpawnTrace>()
            .add_message::<crate::audio::SfxEvent>()
            .add_systems(Update, spawn_particle_generators);
        app
    }

    // A posed synthetic actor whose wire entity stands at `world` facing `yaw`, the way the live
    // path parents the actor root (basis only) under the heading-carrying wire entity.
    #[cfg(not(target_arch = "wasm32"))]
    fn spawn_turned_actor(
        app: &mut App,
        skeleton: &ffxi_dat::skel::Skeleton,
        pose: &[Mat4],
        world: Vec3,
        yaw: Quat,
    ) -> Entity {
        let wire = spawn_posed_actor(app, skeleton, pose, world);
        app.world_mut()
            .entity_mut(wire)
            .insert(Transform::from_translation(world).with_rotation(yaw));
        wire
    }

    // Fires one particle stage of `def` from `caster` at `target` and returns the simulator
    // after the frame that spawns it.
    #[cfg(not(target_arch = "wasm32"))]
    fn fire_synthetic_stage(
        app: &mut App,
        def: ParticleGeneratorDef,
        caster: Entity,
        target: Entity,
    ) {
        app.world_mut().entity_mut(caster).insert((
            synthetic_assets(def, SYNTHETIC_GENERATOR),
            crate::scheduler_runtime::ActionTarget(Some(target)),
        ));
        app.world_mut().write_message(SchedulerStageEvent {
            identity: Default::default(),
            actor: caster,
            target: Some(target),
            stage: particle_stage(SYNTHETIC_GENERATOR),
            scheduler: SYNTHETIC_GENERATOR,
        });
        app.update();
    }

    const FRAME_TOLERANCE: f32 = 1e-4;

    // The zone routines of Valkurm Dunes start the `umk2` sheets; they draw before the
    // older zone-static water sheets, which then lie over them.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_routine_started_element_takes_its_place_by_birth() {
        let skeleton = synthetic_skeleton();
        let pose = synthetic_pose(&skeleton);
        let mut app = particle_app();
        let caster = spawn_turned_actor(&mut app, &skeleton, &pose, Vec3::ZERO, Quat::IDENTITY);
        fire_synthetic_stage(&mut app, synthetic_attached_def(), caster, caster);
        let mut sim = app.world_mut().resource_mut::<ParticleSimulator>();
        advance_simulator(&mut sim, 1.0);
        let routine = sim.generators[0].entity;
        assert_eq!(
            sim.constant_order_births()
                .map(|(entity, _)| entity)
                .collect::<Vec<_>>(),
            [routine]
        );
    }

    // Zone 9 `pkid` gives `pah5` a duration of -224 and the reference never lists it, while its
    // zero-duration neighbours do emit (docs/negative-delay-routines-survey-131d-w543-20261209.json).
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn negative_duration_particle_stage_spawns_no_generator() {
        const NEGATIVE_DURATION: i16 = -224;
        const POSITIVE_DURATION: i16 = 30;
        let skeleton = synthetic_skeleton();
        let pose = synthetic_pose(&skeleton);
        let mut app = particle_app();
        let caster = spawn_turned_actor(&mut app, &skeleton, &pose, Vec3::ZERO, Quat::IDENTITY);
        app.world_mut().entity_mut(caster).insert((
            synthetic_assets(synthetic_attached_def(), SYNTHETIC_GENERATOR),
            crate::scheduler_runtime::ActionTarget(Some(caster)),
        ));
        for duration_frames in [NEGATIVE_DURATION, POSITIVE_DURATION] {
            let mut stage = particle_stage(SYNTHETIC_GENERATOR);
            stage.stage.duration_frames = duration_frames;
            app.world_mut().write_message(SchedulerStageEvent {
                identity: Default::default(),
                actor: caster,
                target: Some(caster),
                stage,
                scheduler: SYNTHETIC_GENERATOR,
            });
        }
        app.update();
        let windows: Vec<f32> = app
            .world()
            .resource::<ParticleSimulator>()
            .generators
            .iter()
            .map(|g| g.emit_window_frames)
            .collect();
        assert_eq!(windows, vec![f32::from(POSITIVE_DURATION)]);
    }

    // The reference's generator-start command refuses the start when a tested attach mode links
    // an event-hidden actor, whose model state byte +0xb2 has bit 0x2 set at the event pass
    // (docs/event-haze-start-page-paired-implement-084c-w744-20261226.json).
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn an_event_hidden_actor_blocks_the_particle_start() {
        let skeleton = synthetic_skeleton();
        let pose = synthetic_pose(&skeleton);
        let mut app = particle_app();
        let caster = spawn_turned_actor(&mut app, &skeleton, &pose, Vec3::ZERO, Quat::IDENTITY);
        let target = spawn_turned_actor(&mut app, &skeleton, &pose, Vec3::X, Quat::IDENTITY);
        app.world_mut()
            .entity_mut(caster)
            .insert(crate::scheduler_runtime::EventModelHidden);
        fire_synthetic_stage(&mut app, synthetic_attached_def(), caster, target);
        assert!(
            app.world()
                .resource::<ParticleSimulator>()
                .generators
                .is_empty(),
            "an event-hidden caster starts no generator"
        );

        app.world_mut()
            .entity_mut(caster)
            .remove::<crate::scheduler_runtime::EventModelHidden>();
        app.world_mut()
            .entity_mut(target)
            .insert(crate::scheduler_runtime::EventModelHidden);
        fire_synthetic_stage(&mut app, synthetic_attached_def(), caster, target);
        assert!(
            app.world()
                .resource::<ParticleSimulator>()
                .generators
                .is_empty(),
            "an event-hidden target starts no generator"
        );

        app.world_mut()
            .entity_mut(target)
            .remove::<crate::scheduler_runtime::EventModelHidden>();
        fire_synthetic_stage(&mut app, synthetic_attached_def(), caster, target);
        assert_eq!(
            app.world().resource::<ParticleSimulator>().generators.len(),
            1,
            "the same stage starts once the event shows both actors"
        );
    }

    // An event cue records the actor's hidden state before the same frame's show cue applies,
    // so the routine keeps that state when its DAT lands a frame later.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn an_event_routine_keeps_its_cue_time_hidden_state() {
        let skeleton = synthetic_skeleton();
        let pose = synthetic_pose(&skeleton);
        let mut app = particle_app();
        let caster = spawn_turned_actor(&mut app, &skeleton, &pose, Vec3::ZERO, Quat::IDENTITY);
        let active = ffxi_dat::scheduler::Scheduler {
            name: *b"str0",
            stages: Vec::new(),
        };
        let mut routine = crate::scheduler_runtime::ActiveScheduler::from_scheduler(&active);
        let instance = routine.instance;
        routine.event_hidden_at_start = Some(true);
        app.world_mut().entity_mut(caster).insert((
            synthetic_assets(synthetic_attached_def(), SYNTHETIC_GENERATOR),
            crate::scheduler_runtime::ActiveSchedulers {
                routines: vec![routine],
            },
        ));
        let fire = |app: &mut App| {
            app.world_mut().write_message(SchedulerStageEvent {
                identity: crate::scheduler_runtime::RoutineStageIdentity {
                    routine_instance: instance,
                    stage_slot: 0,
                },
                actor: caster,
                target: Some(caster),
                stage: particle_stage(SYNTHETIC_GENERATOR),
                scheduler: *b"str0",
            });
            app.update();
        };
        fire(&mut app);
        assert!(
            app.world()
                .resource::<ParticleSimulator>()
                .generators
                .is_empty(),
            "the cue-time hidden state blocks the start"
        );
        app.world_mut()
            .get_mut::<crate::scheduler_runtime::ActiveSchedulers>(caster)
            .unwrap()
            .routines[0]
            .event_hidden_at_start = Some(false);
        fire(&mut app);
        assert_eq!(
            app.world().resource::<ParticleSimulator>().generators.len(),
            1,
            "a routine started on a shown actor starts the generator"
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn event_hidden_actor_blocks_only_tested_attach_modes() {
        for mode in 0..=0x1fu8 {
            assert_eq!(
                attach_mode_tested_for_event_hide(mode),
                !matches!(mode, 0 | 0xe | 0xf | 0x14),
                "mode {mode}"
            );
        }
        let skeleton = synthetic_skeleton();
        let pose = synthetic_pose(&skeleton);
        let mut app = particle_app();
        let caster = spawn_turned_actor(&mut app, &skeleton, &pose, Vec3::ZERO, Quat::IDENTITY);
        app.world_mut()
            .entity_mut(caster)
            .insert(crate::scheduler_runtime::EventModelHidden);
        let mut started = Vec::new();
        for mode in [0u8, 1, 0xe, 0xf, 0x14] {
            let mut d = synthetic_attached_def();
            d.attach_mode = mode;
            fire_synthetic_stage(&mut app, d, caster, caster);
            started.push(app.world().resource::<ParticleSimulator>().generators.len());
        }
        assert_eq!(
            started,
            vec![1, 1, 2, 3, 4],
            "modes 0, 0xe, 0xf and 0x14 start; mode 1 is refused"
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[derive(Resource, Default)]
    struct ShowCue(bool);

    #[cfg(not(target_arch = "wasm32"))]
    fn apply_show_cue(
        mut cue: ResMut<ShowCue>,
        mut table: ResMut<kuluu_render_core::entity_table::EntityTable>,
    ) {
        if std::mem::take(&mut cue.0) {
            table.set_cutscene_shown(16904370, true);
        }
    }

    // The hidden bit reaches the gate one frame after the show cue, as the reference's event
    // pass reads +0xb2 before the same frame's model update applies the 0x4E show.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn event_model_hidden_lags_the_show_cue() {
        use kuluu_render_core::entity_table::EntityTable;
        const ACTOR_ID: u32 = 16904370;
        let actor = kuluu_snapshot::Entity {
            id: ACTOR_ID,
            act_index: 178,
            kind: kuluu_snapshot::EntityKind::Npc,
            name: None,
            pos: kuluu_snapshot::Vec3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            heading: 0,
            hp_pct: None,
            bt_target_id: 0,
            face_target: 0,
            position_update: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            look: None,
            animation: 0,
            animationsub: 0,
            mount: None,
            status: kuluu_snapshot::status_type::CUTSCENE_ONLY,
            char_flags: Default::default(),
            monstrosity: false,
            monster_name: None,
            costume: None,
            name_vis: None,
        };
        let mut table = EntityTable::default();
        table.upsert(&actor);
        let mut app = App::new();
        app.insert_resource(table)
            .insert_resource(ShowCue(false))
            .add_systems(
                Update,
                (
                    crate::scheduler_runtime::record_event_model_hidden,
                    apply_show_cue,
                )
                    .chain(),
            );
        let wire = app
            .world_mut()
            .spawn(kuluu_render_core::components::WorldEntity {
                id: ACTOR_ID,
                act_index: 178,
                kind: kuluu_snapshot::EntityKind::Npc,
            })
            .id();
        let hidden = |app: &App| {
            app.world()
                .get::<crate::scheduler_runtime::EventModelHidden>(wire)
                .is_some()
        };
        app.update();
        assert!(
            hidden(&app),
            "a CUTSCENE_ONLY actor no event has shown is hidden"
        );
        // The show cue lands in the same frame as the first start; the gate still sees hidden.
        app.world_mut().resource_mut::<ShowCue>().0 = true;
        app.update();
        assert!(
            hidden(&app),
            "the same frame's show cue does not clear the hidden bit yet"
        );
        app.update();
        assert!(!hidden(&app), "the next frame sees the show");
        app.world_mut()
            .resource_mut::<EntityTable>()
            .set_cutscene_shown(ACTOR_ID, false);
        app.update();
        assert!(hidden(&app), "an event hide sets the hidden bit again");
    }

    // Element placement: the setup position is a DAT-frame offset in the attach frame, so
    // a negative DAT y rises above the reference point and the whole offset turns with the
    // caster's yaw.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn authored_setup_position_lands_in_the_casters_attach_frame() {
        const SETUP_POSITION: Vec3 = Vec3::new(0.5, -0.3, 0.0);
        const CASTER_WORLD: Vec3 = Vec3::new(4.0, 1.0, -2.0);
        let yaw = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let skeleton = synthetic_skeleton();
        let pose = synthetic_pose(&skeleton);
        let mut d = synthetic_attached_def();
        d.attach_mode = ffxi_dat::particle_gen::attach_mode::SOURCE;
        d.attach_type = ffxi_dat::particle_gen::AttachType::SourceActor;
        d.attach_eid = 1;
        d.base_position = SETUP_POSITION.to_array();
        let mut app = particle_app();
        let caster = spawn_turned_actor(&mut app, &skeleton, &pose, CASTER_WORLD, yaw);
        fire_synthetic_stage(&mut app, d, caster, caster);
        let mut sim = app.world_mut().resource_mut::<ParticleSimulator>();
        let clock = sim.clock;
        let g = &mut sim.generators[0];
        advance_generator(g, 1.0);
        let element = particle_draw(g, &g.particles[0], &clock).world;
        let waist = placed(CASTER_WORLD, yaw, SYNTHETIC_WAIST_JOINT);
        let expected = placed(waist, yaw, SETUP_POSITION);
        assert!(
            element.distance(expected) < FRAME_TOLERANCE,
            "element {element:?} must sit at {expected:?}: 0.3 above the waist and 0.5 along the caster's x"
        );
    }

    // The target of a stage with a fixed height keeps its actor's x and z, at the start and as
    // the actor moves. The two player places and the disk height are from
    // docs/altaieu-grd-target-object-observations-implement-d433-w128-20261226.json.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_fixed_height_target_follows_its_actor_on_the_ground_plane_only() {
        use bevy::ecs::system::RunSystemOnce;
        const DISK_HEIGHT: f32 = 0.02;
        const TOLERANCE: f32 = 1e-3;
        const PLAYER: [[f32; 3]; 2] = [[199.946, 3.033, 349.583], [-636.0, -1.0, 165.0]];
        let ffxi = |[x, height, z]: [f32; 3]| Vec3::new(x, -height, -z);
        let skeleton = synthetic_skeleton();
        let pose = synthetic_pose(&skeleton);
        for target_height in [Some(0.0), Some(5.0), None] {
            let mut d = synthetic_attached_def();
            d.attach_mode = ffxi_dat::particle_gen::attach_mode::TARGET;
            d.attach_type = ffxi_dat::particle_gen::AttachType::TargetActor;
            d.attach_target_reference = 0;
            d.base_position = [0.0, DISK_HEIGHT, 0.0];
            d.association = Some(ffxi_dat::particle_gen::AssociationFollow {
                follow_position: true,
                follow_facing: true,
                factor: 0x3FF,
            });
            let mut app = particle_app();
            app.init_resource::<Time>()
                .init_resource::<PositionProxies>()
                .add_systems(
                    Update,
                    crate::particle_sim::position_proxy::dispatch_position_proxy_stages
                        .before(spawn_particle_generators),
                );
            let player =
                spawn_turned_actor(&mut app, &skeleton, &pose, ffxi(PLAYER[0]), Quat::IDENTITY);
            app.world_mut().entity_mut(player).insert((
                synthetic_assets(d, SYNTHETIC_GENERATOR),
                crate::scheduler_runtime::ActionTarget(None),
            ));
            let mut stages = Vec::new();
            if let Some(height) = target_height {
                let mut proxy = particle_stage(SYNTHETIC_GENERATOR);
                proxy.stage.kind = StageKind::PositionProxy {
                    side: ProxySide::Target,
                    follows_position: true,
                    fixed_height: Some(ffxi_dat::scheduler::FixedHeight::new(height)),
                };
                stages.push(proxy);
            }
            stages.push(particle_stage(SYNTHETIC_GENERATOR));
            for stage in stages {
                app.world_mut().write_message(SchedulerStageEvent {
                    identity: Default::default(),
                    actor: player,
                    target: None,
                    stage,
                    scheduler: SYNTHETIC_GENERATOR,
                });
            }
            app.update();
            for place in PLAYER {
                app.world_mut()
                    .entity_mut(player)
                    .insert(Transform::from_translation(ffxi(place)));
                app.world_mut()
                    .run_system_once(track_attached_origins)
                    .unwrap();
                let g = &app.world().resource::<ParticleSimulator>().generators[0];
                let disk = g.origin + g.frame_rot * (g.setup_position * WORLD_PARTICLE_VEL_BASIS);
                let height = target_height.unwrap_or(place[1]) + DISK_HEIGHT;
                let expected = ffxi([place[0], height, place[2]]);
                assert!(
                    disk.distance(expected) < TOLERANCE,
                    "height {target_height:?}: disk {disk:?}, expected {expected:?}"
                );
            }
        }
    }

    // Starts the auto-run generators of `assets` on the actor root under `wire` and places them
    // in one update. Returns the root's world transform, which carries their local frame.
    #[cfg(not(target_arch = "wasm32"))]
    fn start_auto_run_on(
        app: &mut App,
        wire: Entity,
        assets: crate::scheduler_runtime::ActionAssets,
    ) -> bevy::math::Affine3A {
        app.init_resource::<Time>().add_systems(
            Update,
            (spawn_actor_auto_run_particles, track_attached_origins).chain(),
        );
        let root = app.world().get::<Children>(wire).unwrap()[0];
        app.world_mut()
            .entity_mut(root)
            .insert(ActorAutoRunEffects {
                assets: std::sync::Arc::new(assets),
            });
        app.update();
        let world = app.world();
        world.get::<Transform>(wire).unwrap().compute_affine()
            * world.get::<Transform>(root).unwrap().compute_affine()
    }

    // An actor auto-run generator draws in its actor root's frame, but its attach mode places it
    // as it places a routine-started generator: the setup position is an offset from the source
    // reference, turned by the actor's yaw.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn actor_auto_run_generator_lands_in_the_actors_attach_frame() {
        const SETUP_POSITION: Vec3 = Vec3::new(0.5, -0.3, 0.0);
        const ACTOR_WORLD: Vec3 = Vec3::new(4.0, 1.0, -2.0);
        let yaw = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let skeleton = synthetic_skeleton();
        let pose = synthetic_pose(&skeleton);
        let mut d = synthetic_attached_def();
        d.auto_run = true;
        d.attach_mode = ffxi_dat::particle_gen::attach_mode::SOURCE;
        d.attach_type = ffxi_dat::particle_gen::AttachType::SourceActor;
        d.attach_eid = 1;
        d.base_position = SETUP_POSITION.to_array();
        let mut app = particle_app();
        let wire = spawn_turned_actor(&mut app, &skeleton, &pose, ACTOR_WORLD, yaw);
        let root = start_auto_run_on(&mut app, wire, synthetic_assets(d, SYNTHETIC_GENERATOR));
        let mut sim = app.world_mut().resource_mut::<ParticleSimulator>();
        let clock = sim.clock;
        let g = &mut sim.generators[0];
        assert!(g.actor_local);
        advance_generator(g, 1.0);
        let element = root.transform_point3(particle_draw(g, &g.particles[0], &clock).world);
        let waist = placed(ACTOR_WORLD, yaw, SYNTHETIC_WAIST_JOINT);
        let expected = placed(waist, yaw, SETUP_POSITION);
        assert!(
            element.distance(expected) < FRAME_TOLERANCE,
            "element {element:?} must sit at {expected:?}, as a routine-started one does"
        );
    }

    // The held prop pair's far camera, in DAT coordinates, and its recorded element draws
    // (docs/actor-prop-lantern-paired-observations-implement-1462-w27-20261222.json): each
    // generator's element draws at the reference alpha byte, where Kuluu drew `unfaded`.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn real_dat_held_prop_fades_match_the_reference_alpha_bytes() {
        use bevy::ecs::system::RunSystemOnce;
        const FAR_CAMERA: Vec3 = Vec3::new(-227.0, 27.6, 111.0);
        const NEAR_CAMERA: Vec3 = Vec3::new(-218.0, 27.45, 111.0);
        const BYTE_TOLERANCE: f32 = 1.5;
        let cases: [(u32, &[u8; 4], Vec3, Vec3, [f32; 3], f32, f32); 9] = [
            (
                2583,
                b"alff",
                FAR_CAMERA,
                Vec3::new(-197.46, 22.44, 116.21),
                [9.737; 3],
                36.0,
                10.0,
            ),
            (
                2585,
                b"alf1",
                FAR_CAMERA,
                Vec3::new(-191.0, 22.13, 113.39),
                [10.0; 3],
                14.0,
                6.0,
            ),
            (
                2585,
                b"alf4",
                FAR_CAMERA,
                Vec3::new(-194.89, 22.13, 122.8),
                [10.0; 3],
                14.0,
                4.0,
            ),
            (
                2586,
                b"sub1",
                FAR_CAMERA,
                Vec3::new(-197.46, 24.44, 116.21),
                [4.316; 3],
                29.0,
                9.0,
            ),
            (
                2595,
                b"reg1",
                FAR_CAMERA,
                Vec3::new(-197.46, 27.03, 116.21),
                [10.189; 3],
                98.0,
                83.0,
            ),
            (
                2585,
                b"af01",
                FAR_CAMERA,
                Vec3::new(-187.14, 21.63, 111.77),
                [2.0; 3],
                121.0,
                32.0,
            ),
            (
                2585,
                b"af05",
                FAR_CAMERA,
                Vec3::new(-189.46, 25.13, 119.51),
                [1.3, 1.3, 1.0],
                121.0,
                43.0,
            ),
            (
                2586,
                b"sub3",
                FAR_CAMERA,
                Vec3::new(-197.29, 24.65, 117.42),
                [1.295; 3],
                124.0,
                20.0,
            ),
            (
                2585,
                b"alf1",
                NEAR_CAMERA,
                Vec3::new(-207.54, 22.68, 108.18),
                [10.0; 3],
                14.0,
                0.0,
            ),
        ];
        for (file_id, name, camera, world, scale, unfaded, reference) in cases {
            let Some(assets) = retail_assets(file_id) else {
                return;
            };
            let d = *assets.particle_defs.get(name).expect("shipped generator");
            let mut app = particle_app();
            let actor = app.world_mut().spawn(Transform::IDENTITY).id();
            app.world_mut()
                .run_system_once(
                    move |mut meshes: ResMut<Assets<Mesh>>,
                          mut mats: ResMut<Assets<FfxiParticleMaterial>>,
                          mut images: ResMut<Assets<Image>>,
                          mut sim: ResMut<ParticleSimulator>,
                          mut commands: Commands| {
                        spawn_actor_local_generator(
                            ActorGenerator {
                                name: *name,
                                def: d,
                                def_dir: NO_LOCAL_DIR,
                                assets: &assets,
                                global: None,
                                actor_root: actor,
                                owner: actor,
                                attach_frame: false,
                            },
                            &mut meshes,
                            &mut mats,
                            &mut images,
                            &mut sim,
                            &mut commands,
                        );
                    },
                )
                .unwrap();
            let mut sim = app.world_mut().resource_mut::<ParticleSimulator>();
            let clock = sim.clock;
            let g = &mut sim.generators[0];
            advance_generator(g, 1.0);
            let mut draw = particle_draw(g, &g.particles[0], &clock);
            draw.scale = Vec2::new(scale[0], scale[1]);
            // The recorded depth scale replaces the one the element would derive.
            g.bounds_half_extent.z *=
                scale[2] / depth_scale(g, is_axial_camera_billboard(g), &draw);
            let alpha = unfaded * draw_distance_alpha(g, &draw, world, camera);
            assert!(
                (alpha - reference).abs() <= BYTE_TOLERANCE,
                "{} {}: drew {alpha}, reference {reference}",
                file_id,
                String::from_utf8_lossy(name),
            );
        }
    }

    // A caller that places the mesh entity itself (the water ripple ring) keeps the setup
    // position as the origin in the root's frame.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn an_unframed_actor_generator_keeps_its_setup_position_as_origin() {
        use bevy::ecs::system::RunSystemOnce;
        const SETUP_POSITION: Vec3 = Vec3::new(0.5, -0.3, 0.0);
        let mut d = synthetic_attached_def();
        d.attach_mode = ffxi_dat::particle_gen::attach_mode::SOURCE;
        d.attach_eid = 1;
        d.base_position = SETUP_POSITION.to_array();
        let assets = synthetic_assets(d, SYNTHETIC_GENERATOR);
        let mut app = particle_app();
        let actor = app.world_mut().spawn(Transform::IDENTITY).id();
        app.world_mut()
            .run_system_once(
                move |mut meshes: ResMut<Assets<Mesh>>,
                      mut mats: ResMut<Assets<FfxiParticleMaterial>>,
                      mut images: ResMut<Assets<Image>>,
                      mut sim: ResMut<ParticleSimulator>,
                      mut commands: Commands| {
                    spawn_actor_local_generator(
                        ActorGenerator {
                            name: SYNTHETIC_GENERATOR,
                            def: d,
                            def_dir: NO_LOCAL_DIR,
                            assets: &assets,
                            global: None,
                            actor_root: actor,
                            owner: actor,
                            attach_frame: false,
                        },
                        &mut meshes,
                        &mut mats,
                        &mut images,
                        &mut sim,
                        &mut commands,
                    );
                },
            )
            .unwrap();
        let g = &app.world().resource::<ParticleSimulator>().generators[0];
        assert_eq!(
            (g.origin, g.setup_position, g.actor_attach),
            (SETUP_POSITION, Vec3::ZERO, None)
        );
    }

    // Retail-DAT guard (skips without an install): the Western Adoulin Waypoint (model 2420,
    // DAT 52715) starts four auto-run generators at model load, all attach mode 1. The reference
    // draws the crystal yri1 at 0.90 and the glow grw1/grw2 at 0.94 above the ground on the
    // device axis (docs/waypoint-device-observations-20261129.json, rule idle-attachments). Both
    // hang below reference 43, which the idle motion holds at the ring centre. grz1 attaches to
    // reference 0, the device's feet: a flat ring whose time-of-day alpha track is zero in the
    // daytime hours the reference was observed in.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn real_dat_waypoint_idle_effects_hang_on_the_device_axis() {
        const WAYPOINT_MODEL_DAT: u32 = 52715;
        const DEVICE_WORLD: Vec3 = Vec3::new(5.685, 0.0, 5.64);
        const IDLE_CLIP: &str = "idl0";
        const HEIGHT_TOLERANCE: f32 = 0.02;
        let expected = [
            (*b"yri1", 0.90),
            (*b"grw1", 0.94),
            (*b"grw2", 0.94),
            (*b"grz1", 0.0),
        ];
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let loaded = kuluu_render_actors::ffxi_actor_render::load_npc(&root, WAYPOINT_MODEL_DAT)
            .expect("waypoint model");
        let skeleton = (*loaded.skeleton).clone();
        let idle = loaded
            .animations
            .iter()
            .find(|a| a.id == ffxi_dat::datid::DatId::from_str(IDLE_CLIP))
            .expect("idle motion");
        let pose = ffxi_actor::skeleton_instance::pose_world(
            &skeleton,
            |joint| idle.get_joint_transform(joint as u32, 0.0),
            ffxi_actor::skeleton_instance::RootTransform::identity(),
            &[],
        );
        let mut app = particle_app();
        let wire = spawn_posed_actor(&mut app, &skeleton, &pose, DEVICE_WORLD);
        let bytes =
            std::fs::read(root.resolve(WAYPOINT_MODEL_DAT).unwrap().path_under(&root)).unwrap();
        let (_, assets, _) = crate::scheduler_runtime::parse_action_bytes(&bytes);
        let frame_root = start_auto_run_on(&mut app, wire, assets);
        let sim = app.world().resource::<ParticleSimulator>();
        for (name, height) in expected {
            let g = sim
                .generators
                .iter()
                .find(|g| g.auto_owner.is_some_and(|(_, n)| n == name))
                .unwrap_or_else(|| panic!("{} starts", String::from_utf8_lossy(&name)));
            let anchor = frame_root
                .transform_point3(g.origin + g.frame_rot * (g.setup_position * g.position_fit));
            assert!(
                anchor.xz().distance(DEVICE_WORLD.xz()) < FRAME_TOLERANCE
                    && (anchor.y - height).abs() < HEIGHT_TOLERANCE,
                "{} anchors at {anchor:?}, not {height} above the device base",
                String::from_utf8_lossy(&name)
            );
            // docs/waypoint-projected-glow-observations-20261201.json: only the floor glow is
            // of the projected class; the device-axis glows draw in place.
            assert_eq!(
                g.def.zone_projected,
                name == *b"grz1",
                "{} projected class",
                String::from_utf8_lossy(&name)
            );
        }
    }

    // Attach frame: a target-side mode resolves the TARGET reference (bits 10-15) on the target actor,
    // a plain index attaching to that reference rather than to the nearest-ring selector.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn target_side_mode_attaches_to_the_dats_target_reference() {
        const CASTER_WORLD: Vec3 = Vec3::new(0.0, 0.0, 0.0);
        const TARGET_WORLD: Vec3 = Vec3::new(5.0, 0.0, 3.0);
        let target_yaw = Quat::from_rotation_y(-1.2);
        let skeleton = synthetic_skeleton();
        let pose = synthetic_pose(&skeleton);
        let mut d = synthetic_attached_def();
        d.attach_mode = ffxi_dat::particle_gen::attach_mode::TARGET;
        d.attach_type = ffxi_dat::particle_gen::AttachType::TargetActor;
        d.attach_eid = 0;
        d.attach_target_reference = SYNTHETIC_CHEST_REFERENCE as u8;
        let mut app = particle_app();
        let caster = spawn_turned_actor(&mut app, &skeleton, &pose, CASTER_WORLD, Quat::IDENTITY);
        let target = spawn_turned_actor(&mut app, &skeleton, &pose, TARGET_WORLD, target_yaw);
        fire_synthetic_stage(&mut app, d, caster, target);
        let sim = app.world().resource::<ParticleSimulator>();
        let expected = placed(TARGET_WORLD, target_yaw, SYNTHETIC_CHEST_OFFSET);
        assert!(
            sim.generators[0].origin.distance(expected) < FRAME_TOLERANCE,
            "origin {:?} must be the target's reference 21 at {expected:?}",
            sim.generators[0].origin
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn level_up_dat() -> Option<Vec<u8>> {
        let root = ffxi_dat::archive::open_test_install()?;
        let loc = root
            .resolve(crate::scheduler_runtime::LEVEL_UP_EFFECT_DAT_ID)
            .ok()?;
        std::fs::read(loc.path_under(&root)).ok()
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn level_up_stage(
        schedulers: &[ffxi_dat::scheduler::Scheduler],
        id: [u8; 4],
    ) -> ffxi_dat::scheduler::TimedStage {
        schedulers
            .iter()
            .flat_map(|s| &s.stages)
            .find(|s| s.stage.kind == StageKind::Particle && s.stage.id == id)
            .copied()
            .unwrap_or_else(|| {
                panic!(
                    "the level-up DAT schedules {}",
                    String::from_utf8_lossy(&id)
                )
            })
    }

    // Reference point: for the playable skeletons reference 1 is the waist joint, Hume M's joint 25 at
    // 1.05 above the feet in bind pose.
    const HUME_M_WAIST_REFERENCE: usize = 1;
    const HUME_M_WAIST_JOINT: usize = 25;
    const HUME_M_WAIST_HEIGHT: f32 = 1.05;

    // A reference point from the skeleton alone: the posed joint the table entry names, read in
    // FFXI axes where height above the feet is -y.
    fn skeleton_reference_point(
        skeleton: &ffxi_dat::skel::Skeleton,
        pose: &[Mat4],
        reference: usize,
    ) -> Vec3 {
        let entry = &skeleton.references[reference];
        pose[entry.index].transform_point3(Vec3::from_array(entry.position_offset))
    }

    // Level-up case: the lettering's origin is the caster's posed reference 1 (Hume M joint 25,
    // 1.05 above the feet) and the sparkle generator's setup position puts its elements 0.3
    // above that point, with no height, nameplate or race offset.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn real_dat_level_up_places_the_lettering_at_the_waist_and_the_sparkles_above_it() {
        use crate::scheduler_runtime::parse_action_bytes;
        const LETTERING: [u8; 4] = *b"g000";
        const SPARKLE: [u8; 4] = *b"g001";
        const SPARKLE_RAISE: f32 = 0.3;
        const ACTOR_WORLD: Vec3 = Vec3::new(7.0, 2.0, -3.0);
        let Some(bytes) = level_up_dat() else {
            eprintln!("SKIP: level-up DAT test needs a registered install");
            return;
        };
        let (schedulers, mut assets, _) = parse_action_bytes(&bytes);
        let lettering_stage = level_up_stage(&schedulers, LETTERING);
        let sparkle_stage = level_up_stage(&schedulers, SPARKLE);
        let (sparkle_dir, _) = assets
            .particle_def_scoped(sparkle_stage.stage.local_dir, &SPARKLE)
            .unwrap();
        {
            let sparkle = assets
                .particle_defs_by_dir
                .get_mut(&(sparkle_dir, SPARKLE))
                .unwrap();
            assert!(
                (sparkle.base_position[1] + SPARKLE_RAISE).abs() < FRAME_TOLERANCE,
                "the DAT authors the sparkle setup position 0.3 up: {:?}",
                sparkle.base_position
            );
            // The authored spread scatters each element; only the setup position is under test.
            sparkle.spherical_full = None;
            sparkle.position_variance = None;
        }
        let skeleton = retail_hume_m_skeleton().expect("installed HumeM skeleton is readable");
        let pose = synthetic_pose(&skeleton);
        assert_eq!(
            skeleton.references[HUME_M_WAIST_REFERENCE].index,
            HUME_M_WAIST_JOINT
        );
        let waist_ffxi = skeleton_reference_point(&skeleton, &pose, HUME_M_WAIST_REFERENCE);
        assert!(
            (-waist_ffxi.y - HUME_M_WAIST_HEIGHT).abs() < 0.02,
            "Hume M reference 1 sits 1.05 above the feet in bind pose: {waist_ffxi:?}"
        );
        let waist = placed(ACTOR_WORLD, Quat::IDENTITY, waist_ffxi);

        let mut app = particle_app();
        let actor = spawn_posed_actor(&mut app, &skeleton, &pose, ACTOR_WORLD);
        app.world_mut().entity_mut(actor).insert(assets);
        for stage in [lettering_stage, sparkle_stage] {
            app.world_mut().write_message(SchedulerStageEvent {
                identity: Default::default(),
                actor,
                target: None,
                stage,
                scheduler: *b"main",
            });
        }
        app.update();
        let mut sim = app.world_mut().resource_mut::<ParticleSimulator>();
        let clock = sim.clock;
        let lettering = sim
            .generators
            .iter()
            .find(|g| g.origin_routine.is_some_and(|r| r.gen_id == LETTERING))
            .expect("the lettering generator spawned");
        assert!(
            lettering.origin.distance(waist) < FRAME_TOLERANCE,
            "lettering origin {:?} must be the posed waist {waist:?}",
            lettering.origin
        );
        let sparkle = sim
            .generators
            .iter_mut()
            .find(|g| g.origin_routine.is_some_and(|r| r.gen_id == SPARKLE))
            .expect("the sparkle generator spawned");
        advance_generator(sparkle, 1.0);
        let element = particle_draw(sparkle, &sparkle.particles[0], &clock).world;
        let raise = element - waist;
        assert!(
            raise.distance(Vec3::Y * SPARKLE_RAISE) < FRAME_TOLERANCE,
            "sparkle element {element:?} sits {raise:?} from the waist; the record puts it 0.3 above"
        );
    }

    const SYNTHETIC_SEP: [u8; 4] = *b"2094";
    const SYNTHETIC_SE: u32 = 12094;
    const SOUND_CASTER_WORLD: Vec3 = Vec3::new(4.0, 1.0, -2.0);
    const SOUND_TARGET_WORLD: Vec3 = Vec3::new(9.0, 1.5, 3.0);

    // Fires one sound-generator stage of `sound` from a posed caster at a posed target, the
    // caster's action target, and returns the cues that frame wrote.
    #[cfg(not(target_arch = "wasm32"))]
    fn fire_sound_stage(
        sound: ffxi_dat::particle_gen::SoundGeneratorDef,
    ) -> Vec<crate::audio::SfxEvent> {
        fire_sound_stage_with(sound, Some(SYNTHETIC_SE), None)
    }

    // [`fire_sound_stage`] with the Sep in the caster's own set, the global effect directory,
    // both or neither, each under its own sound effect id.
    #[cfg(not(target_arch = "wasm32"))]
    fn fire_sound_stage_with(
        sound: ffxi_dat::particle_gen::SoundGeneratorDef,
        own_se: Option<u32>,
        global_se: Option<u32>,
    ) -> Vec<crate::audio::SfxEvent> {
        let synthetic_sep = |se_id: u32| {
            let mut sep = vec![0u8; 16];
            sep[8..12].copy_from_slice(&se_id.to_le_bytes());
            ffxi_dat::sep::Sep::parse(SYNTHETIC_SEP, &sep).unwrap()
        };
        let skeleton = synthetic_skeleton();
        let pose = synthetic_pose(&skeleton);
        let mut app = particle_app();
        let caster = spawn_posed_actor(&mut app, &skeleton, &pose, SOUND_CASTER_WORLD);
        let target = spawn_posed_actor(&mut app, &skeleton, &pose, SOUND_TARGET_WORLD);
        let mut assets = crate::scheduler_runtime::ActionAssets::default();
        assets.sound_defs.insert(
            SYNTHETIC_GENERATOR,
            ffxi_dat::particle_gen::SoundGeneratorDef {
                sep_id: SYNTHETIC_SEP,
                ..sound
            },
        );
        if let Some(se_id) = own_se {
            assets.seps.insert(SYNTHETIC_SEP, synthetic_sep(se_id));
        }
        if let Some(se_id) = global_se {
            let mut global = crate::scheduler_runtime::GlobalEffectDir::default();
            global
                .assets
                .seps
                .insert(SYNTHETIC_SEP, synthetic_sep(se_id));
            app.insert_resource(global);
        }
        app.world_mut()
            .entity_mut(caster)
            .insert((assets, crate::scheduler_runtime::ActionTarget(Some(target))));
        app.world_mut().write_message(SchedulerStageEvent {
            identity: Default::default(),
            actor: caster,
            target: Some(target),
            stage: particle_stage(SYNTHETIC_GENERATOR),
            scheduler: SYNTHETIC_GENERATOR,
        });
        app.update();
        drain_sfx(&mut app)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn drain_sfx(app: &mut App) -> Vec<crate::audio::SfxEvent> {
        app.world_mut()
            .resource_mut::<bevy::ecs::message::Messages<crate::audio::SfxEvent>>()
            .drain()
            .collect()
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn only_emitter(cues: &[crate::audio::SfxEvent], se_id: u32) -> Vec3 {
        assert_eq!(cues.len(), 1, "one cue per sound stage: {cues:?}");
        assert_eq!(cues[0].se_id, se_id);
        cues[0].emitter.expect("a generator sound is positional")
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn a_sound_stage_takes_a_sep_it_lacks_from_the_global_tier() {
        const GLOBAL_SE: u32 = 21001;
        let sound = ffxi_dat::particle_gen::SoundGeneratorDef::default();
        let cues = fire_sound_stage_with(sound, None, Some(GLOBAL_SE));
        only_emitter(&cues, GLOBAL_SE);
        let cues = fire_sound_stage_with(sound, Some(SYNTHETIC_SE), Some(GLOBAL_SE));
        only_emitter(&cues, SYNTHETIC_SE);
        assert!(fire_sound_stage_with(sound, None, None).is_empty());
    }

    // An attached sound generator sounds from the attach frame a particle generator with the
    // same attach word uses: the source reference for mode 1, the target reference for mode 2,
    // with the setup position applied in that frame.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn an_attached_sound_generator_sounds_from_its_attach_frame() {
        use ffxi_dat::particle_gen::{attach_mode, AttachType, SoundGeneratorDef};
        const SETUP_POSITION: Vec3 = Vec3::new(0.0, -0.3, 0.0);
        let on_source = SoundGeneratorDef {
            attach_type: AttachType::SourceActor,
            attach_mode: attach_mode::SOURCE,
            attach_eid: 1,
            far: 60.0,
            ..Default::default()
        };
        let cues = fire_sound_stage(on_source);
        let caster_waist = placed(SOUND_CASTER_WORLD, Quat::IDENTITY, SYNTHETIC_WAIST_JOINT);
        let emitter = only_emitter(&cues, SYNTHETIC_SE);
        assert!(
            emitter.distance(caster_waist) < FRAME_TOLERANCE,
            "a mode 1 cue sounds from the caster's waist {caster_waist:?}, not {emitter:?}"
        );
        assert_eq!(cues[0].range, Some((0.0, 60.0)));
        assert_eq!(
            cues[0].vertical_weight,
            crate::audio::ATTACHED_VERTICAL_WEIGHT
        );

        let raised = SoundGeneratorDef {
            base_position: SETUP_POSITION.to_array(),
            ..on_source
        };
        let emitter = only_emitter(&fire_sound_stage(raised), SYNTHETIC_SE);
        let expected = placed(caster_waist, Quat::IDENTITY, SETUP_POSITION);
        assert!(
            emitter.distance(expected) < FRAME_TOLERANCE,
            "the setup position offsets the cue in the attach frame: {emitter:?} vs {expected:?}"
        );

        let on_target = SoundGeneratorDef {
            attach_type: AttachType::TargetActor,
            attach_mode: attach_mode::TARGET,
            attach_target_reference: 1,
            ..on_source
        };
        let emitter = only_emitter(&fire_sound_stage(on_target), SYNTHETIC_SE);
        let target_waist = placed(SOUND_TARGET_WORLD, Quat::IDENTITY, SYNTHETIC_WAIST_JOINT);
        assert!(
            emitter.distance(target_waist) < FRAME_TOLERANCE,
            "a mode 2 cue sounds from the target's waist {target_waist:?}, not {emitter:?}"
        );
    }

    // An unattached sound generator sounds from its zone position with the unattached vertical
    // weight, wherever the caster and the target stand.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn an_unattached_sound_generator_sounds_from_its_zone_position() {
        const ZONE_POSITION: Vec3 = Vec3::new(780.0, -3.0, 20.0);
        let unattached = ffxi_dat::particle_gen::SoundGeneratorDef {
            base_position: ZONE_POSITION.to_array(),
            far: 20.0,
            ..Default::default()
        };
        let cues = fire_sound_stage(unattached);
        assert_eq!(
            only_emitter(&cues, SYNTHETIC_SE),
            ZONE_POSITION * WORLD_PARTICLE_VEL_BASIS
        );
        assert_eq!(
            cues[0].vertical_weight,
            crate::audio::UNATTACHED_VERTICAL_WEIGHT
        );
    }

    // docs/se-mixer-reference-observations-20261201.md: the reference level-up se012094 level
    // fits a source at the leveller's waist, not at the feet. ROM/13/35.DAT g0s0 is a mode 1,
    // reference 1 sound generator, so its cue sounds from Hume M's posed waist.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn real_dat_level_up_sound_sounds_from_the_levellers_waist() {
        use crate::scheduler_runtime::parse_action_bytes;
        const SOUND: [u8; 4] = *b"g0s0";
        const LEVEL_UP_SE: u32 = 12094;
        const ACTOR_WORLD: Vec3 = Vec3::new(7.0, 2.0, -3.0);
        let Some(bytes) = level_up_dat() else {
            eprintln!("SKIP: level-up DAT test needs a registered install");
            return;
        };
        let (schedulers, assets, _) = parse_action_bytes(&bytes);
        let stage = level_up_stage(&schedulers, SOUND);
        let sound = assets.sound_defs[&SOUND];
        assert_eq!(
            (sound.attach_mode, usize::from(sound.attach_eid)),
            (
                ffxi_dat::particle_gen::attach_mode::SOURCE,
                HUME_M_WAIST_REFERENCE
            )
        );
        let skeleton = retail_hume_m_skeleton().expect("installed HumeM skeleton is readable");
        let pose = synthetic_pose(&skeleton);
        let waist = placed(
            ACTOR_WORLD,
            Quat::IDENTITY,
            skeleton_reference_point(&skeleton, &pose, HUME_M_WAIST_REFERENCE),
        );
        let mut app = particle_app();
        let actor = spawn_posed_actor(&mut app, &skeleton, &pose, ACTOR_WORLD);
        app.world_mut().entity_mut(actor).insert(assets);
        app.world_mut().write_message(SchedulerStageEvent {
            identity: Default::default(),
            actor,
            target: None,
            stage,
            scheduler: *b"main",
        });
        app.update();
        let emitter = only_emitter(&drain_sfx(&mut app), LEVEL_UP_SE);
        assert!(
            emitter.distance(waist) < FRAME_TOLERANCE,
            "the level-up cue {emitter:?} must sound from the posed waist {waist:?}"
        );
        assert!((emitter.y - ACTOR_WORLD.y - HUME_M_WAIST_HEIGHT).abs() < 0.02);
    }

    // Level-up case: velocity 0.031 up per update damped by 0.924 per update rises about 0.4,
    // most of it within 40 updates.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn real_dat_level_up_lettering_rises_to_the_record_height_after_40_updates() {
        use crate::scheduler_runtime::parse_action_bytes;
        const LETTERING: [u8; 4] = *b"g000";
        const UPDATES: usize = 40;
        const RISE_AFTER_UPDATES: f32 = 0.4;
        const RISE_TOLERANCE: f32 = 0.02;
        let Some(bytes) = level_up_dat() else {
            eprintln!("SKIP: level-up DAT test needs a registered install");
            return;
        };
        let (schedulers, assets, _) = parse_action_bytes(&bytes);
        let stage = level_up_stage(&schedulers, LETTERING);
        let def = *assets
            .particle_def(stage.stage.local_dir, &LETTERING)
            .unwrap();
        let mut g = live_scheduled(def, 0.0, &assets);
        g.emit_accum = def.frames_per_emission;
        advance_generator(&mut g, 1.0);
        assert_eq!(g.particles.len(), 1);
        let clock = CelestialClock::default();
        let spawn = particle_draw(&g, &g.particles[0], &clock).world;
        for _ in 0..UPDATES {
            advance_generator(&mut g, 1.0);
        }
        let rise = particle_draw(&g, &g.particles[0], &clock).world - spawn;
        assert!(
            (rise.y - RISE_AFTER_UPDATES).abs() < RISE_TOLERANCE && rise.x == 0.0 && rise.z == 0.0,
            "the lettering rose {rise:?} after {UPDATES} updates; the record says about 0.4 straight up"
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    struct TwoActors {
        app: App,
        caster: Entity,
        target: Entity,
    }

    #[cfg(not(target_arch = "wasm32"))]
    const CASTER_WORLD: Vec3 = Vec3::new(4.0, 1.0, -2.0);
    #[cfg(not(target_arch = "wasm32"))]
    const TARGET_WORLD: Vec3 = Vec3::new(9.0, 1.0, 1.0);
    #[cfg(not(target_arch = "wasm32"))]
    const CASTER_FACING: f32 = 0.7;
    #[cfg(not(target_arch = "wasm32"))]
    const TARGET_FACING: f32 = -1.2;

    #[cfg(not(target_arch = "wasm32"))]
    fn two_posed_actors(skeleton: &ffxi_dat::skel::Skeleton) -> TwoActors {
        let pose = synthetic_pose(skeleton);
        let mut app = particle_app();
        let caster = spawn_turned_actor(
            &mut app,
            skeleton,
            &pose,
            CASTER_WORLD,
            Quat::from_rotation_y(CASTER_FACING),
        );
        let target = spawn_turned_actor(
            &mut app,
            skeleton,
            &pose,
            TARGET_WORLD,
            Quat::from_rotation_y(TARGET_FACING),
        );
        TwoActors {
            app,
            caster,
            target,
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn spawned_frame(app: &App) -> (Vec3, Quat, Vec3, Vec3) {
        let g = &app.world().resource::<ParticleSimulator>().generators[0];
        (g.origin, g.frame_rot, g.position_fit, g.model_fit)
    }

    fn same_rotation(a: Quat, b: Quat) -> bool {
        a.angle_between(b) < FRAME_TOLERANCE
    }

    // Attach frame, modes 1/2/4/5: the translation is the stated actor's reference point and the
    // rotation the stated actor's yaw, with 54 reaching the hand locator through its alias.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn single_point_modes_take_the_stated_actors_point_and_yaw() {
        use ffxi_dat::particle_gen::attach_mode as mode;
        let skeleton = synthetic_skeleton();
        let caster_yaw = Quat::from_rotation_y(CASTER_FACING);
        let target_yaw = Quat::from_rotation_y(TARGET_FACING);
        let caster_waist = placed(CASTER_WORLD, caster_yaw, SYNTHETIC_WAIST_JOINT);
        let caster_hand = placed(CASTER_WORLD, caster_yaw, SYNTHETIC_LEFT_HAND_OFFSET);
        let target_chest = placed(TARGET_WORLD, target_yaw, SYNTHETIC_CHEST_OFFSET);
        let cases = [
            (mode::SOURCE, 1, caster_waist, caster_yaw),
            (
                mode::SOURCE,
                SYNTHETIC_LEFT_HAND_ALIAS,
                caster_hand,
                caster_yaw,
            ),
            (mode::SOURCE_WITH_TARGET_YAW, 1, caster_waist, target_yaw),
            (mode::TARGET, 1, target_chest, target_yaw),
            (mode::TARGET_WITH_SOURCE_YAW, 1, target_chest, caster_yaw),
        ];
        for (attach_mode, source_reference, point, yaw) in cases {
            let mut d = synthetic_attached_def();
            d.attach_mode = attach_mode;
            d.attach_type =
                ffxi_dat::particle_gen::AttachType::from_flag(u16::from(attach_mode)).unwrap();
            d.attach_eid = source_reference;
            d.attach_target_reference = SYNTHETIC_CHEST_REFERENCE as u8;
            let mut scene = two_posed_actors(&skeleton);
            fire_synthetic_stage(&mut scene.app, d, scene.caster, scene.target);
            let (origin, rotation, position_fit, model_fit) = spawned_frame(&scene.app);
            assert!(
                origin.distance(point) < FRAME_TOLERANCE,
                "mode {attach_mode} ref {source_reference}: origin {origin:?}, expected {point:?}"
            );
            assert!(
                same_rotation(rotation, yaw),
                "mode {attach_mode}: rotation {rotation:?}, expected {yaw:?}"
            );
            assert_eq!((position_fit, model_fit), (Vec3::ONE, Vec3::ONE));
        }
    }

    // Modes 9 and 10 read the same matrix on opposite actors, and mode 2 keeps the target's yaw
    // on the same reference.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn matrix_modes_turn_with_the_joint_of_the_caster_or_the_target() {
        use ffxi_dat::particle_gen::attach_mode as mode;
        const WAIST_REFERENCE: u8 = 1;
        let mut skeleton = synthetic_skeleton();
        let bend = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
        skeleton.joints[1].rotation = bend.to_array();
        let caster_yaw = Quat::from_rotation_y(CASTER_FACING);
        let target_yaw = Quat::from_rotation_y(TARGET_FACING);
        for (attach_mode, world, yaw, turn) in [
            (
                mode::SOURCE_REFERENCE_MATRIX,
                CASTER_WORLD,
                caster_yaw,
                bend,
            ),
            (
                mode::TARGET_REFERENCE_MATRIX,
                TARGET_WORLD,
                target_yaw,
                bend,
            ),
            (mode::TARGET, TARGET_WORLD, target_yaw, Quat::IDENTITY),
        ] {
            let mut d = synthetic_attached_def();
            d.attach_mode = attach_mode;
            d.attach_type =
                ffxi_dat::particle_gen::AttachType::from_flag(u16::from(attach_mode)).unwrap();
            // The side a mode does not read names the chest, so a swapped side misses the waist.
            let chest = SYNTHETIC_CHEST_REFERENCE as u8;
            let reads_caster = attach_mode == mode::SOURCE_REFERENCE_MATRIX;
            (d.attach_eid, d.attach_target_reference) = if reads_caster {
                (WAIST_REFERENCE, chest)
            } else {
                (chest, WAIST_REFERENCE)
            };
            let mut scene = two_posed_actors(&skeleton);
            fire_synthetic_stage(&mut scene.app, d, scene.caster, scene.target);
            let (translation, rotation, position_fit, model_fit) = spawned_frame(&scene.app);
            assert_eq!((position_fit, model_fit), (Vec3::ONE, Vec3::ONE));
            let frame = AttachFrame {
                translation,
                rotation,
                position_fit,
                model_fit,
            };
            for offset in [Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::Z] {
                let element = frame.point(offset);
                let expected = placed(world, yaw, SYNTHETIC_WAIST_JOINT + turn * offset);
                assert!(
                    element.distance(expected) < FRAME_TOLERANCE,
                    "mode {attach_mode} offset {offset:?}: {element:?}, expected {expected:?}"
                );
            }
        }
    }

    // A routine stage's non-billboard element keeps its DAT rotation in the attach frame, as an
    // auto-run one does. The black-magic finish column `ge30` (rotation -pi/2 about x) stands
    // upright around the caster only through that orientation; a billboard element stays free.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn routine_non_billboard_elements_keep_their_dat_orientation() {
        let skeleton = synthetic_skeleton();
        let mut upright = synthetic_attached_def();
        upright.camera_billboard = false;
        upright.billboard = ParticleBillboard::None;
        upright.init_rotation = [-std::f32::consts::FRAC_PI_2, 0.0, 0.0];
        let mut moving = upright;
        moving.billboard = ParticleBillboard::Movement;
        let mut screen = upright;
        screen.camera_billboard = true;
        screen.billboard = ParticleBillboard::Xyz;
        for (d, expected) in [
            (
                upright,
                Some(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
            ),
            (moving, None),
            (screen, None),
        ] {
            let mut scene = two_posed_actors(&skeleton);
            fire_synthetic_stage(&mut scene.app, d, scene.caster, scene.target);
            let g = &scene.app.world().resource::<ParticleSimulator>().generators[0];
            match (g.orientation, expected) {
                (Some(got), Some(want)) => {
                    assert!(
                        got.abs_diff_eq(want, FRAME_TOLERANCE),
                        "{got:?} vs {want:?}"
                    )
                }
                (got, want) => assert_eq!(got, want, "billboard {:?}", d.billboard),
            }
        }
    }

    // Attach frame, modes 3/6: X runs from the start point to the end point with the span length as
    // the X position fit, so an element authored at x = 1 lands on the far point; the frame
    // keeps no roll, so up stays up along a level span.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn two_point_modes_span_the_caster_and_target_points() {
        use ffxi_dat::particle_gen::attach_mode as mode;
        let skeleton = synthetic_skeleton();
        let caster_chest = placed(
            CASTER_WORLD,
            Quat::from_rotation_y(CASTER_FACING),
            SYNTHETIC_CHEST_OFFSET,
        );
        let target_chest = placed(
            TARGET_WORLD,
            Quat::from_rotation_y(TARGET_FACING),
            SYNTHETIC_CHEST_OFFSET,
        );
        for (attach_mode, start, end) in [
            (mode::SOURCE_TO_TARGET, caster_chest, target_chest),
            (mode::TARGET_TO_SOURCE, target_chest, caster_chest),
        ] {
            let mut d = synthetic_attached_def();
            d.attach_mode = attach_mode;
            d.attach_type =
                ffxi_dat::particle_gen::AttachType::from_flag(u16::from(attach_mode)).unwrap();
            d.attach_eid = SYNTHETIC_CHEST_REFERENCE as u8;
            d.attach_target_reference = SYNTHETIC_CHEST_REFERENCE as u8;
            d.base_position = Vec3::X.to_array();
            let mut scene = two_posed_actors(&skeleton);
            fire_synthetic_stage(&mut scene.app, d, scene.caster, scene.target);
            let (origin, rotation, position_fit, _) = spawned_frame(&scene.app);
            assert!(
                origin.distance(start) < FRAME_TOLERANCE,
                "mode {attach_mode}"
            );
            assert!(
                (position_fit.x - start.distance(end)).abs() < FRAME_TOLERANCE,
                "mode {attach_mode}: the span length replaces the X fit: {position_fit:?}"
            );
            assert!((rotation * Vec3::Y).distance(Vec3::Y) < FRAME_TOLERANCE);
            assert!(
                (rotation * Vec3::X).distance((end - start).normalize()) < FRAME_TOLERANCE,
                "mode {attach_mode}: X must run from {start:?} to {end:?}"
            );
            let mut sim = scene.app.world_mut().resource_mut::<ParticleSimulator>();
            let clock = sim.clock;
            let g = &mut sim.generators[0];
            advance_generator(g, 1.0);
            let element = particle_draw(g, &g.particles[0], &clock).world;
            assert!(
                element.distance(end) < FRAME_TOLERANCE,
                "mode {attach_mode}: element {element:?} must sit on the far point {end:?}"
            );
        }
    }

    // Scale:
    // the nibble selects the caster (1-4) or the target (5-8) and the axes its low two bits
    // name; the scales come from the skeleton's first bounding box times the actor scale.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn fit_nibbles_scale_positions_and_sprites_by_the_selected_actors_box() {
        use ffxi_dat::particle_gen::attach_mode as mode;
        const TARGET_SCALE: f32 = 2.0;
        const SETUP_POSITION: Vec3 = Vec3::new(1.0, -1.0, 1.0);
        let skeleton = synthetic_skeleton();
        let caster_width = SYNTHETIC_BOX_WIDTH / FIT_WIDTH_DIVISOR;
        let caster_height = SYNTHETIC_BOX_HEIGHT / FIT_HEIGHT_DIVISOR;
        let target_width = caster_width * TARGET_SCALE;
        let target_height = caster_height * TARGET_SCALE;
        let cases = [
            (1u8, Vec3::new(caster_width, 1.0, caster_width)),
            (2, Vec3::new(1.0, caster_height, 1.0)),
            (3, Vec3::new(caster_width, caster_height, caster_width)),
            (4, Vec3::splat(caster_width.max(caster_height))),
            (5, Vec3::new(target_width, 1.0, target_width)),
            (6, Vec3::new(1.0, target_height, 1.0)),
            (8, Vec3::splat(target_width.max(target_height))),
        ];
        let caster_yaw = Quat::from_rotation_y(CASTER_FACING);
        let waist = placed(CASTER_WORLD, caster_yaw, SYNTHETIC_WAIST_JOINT);
        for (nibble, fit) in cases {
            let mut d = synthetic_attached_def();
            d.attach_mode = mode::SOURCE;
            d.attach_eid = 1;
            d.attach_position_fit = nibble;
            d.attach_model_fit = nibble;
            d.base_position = SETUP_POSITION.to_array();
            let mut scene = two_posed_actors(&skeleton);
            let holder = scene.app.world().get::<Children>(scene.target).unwrap()[0];
            scene
                .app
                .world_mut()
                .get_mut::<FfxiRenderActor>(holder)
                .unwrap()
                .scale = TARGET_SCALE;
            fire_synthetic_stage(&mut scene.app, d, scene.caster, scene.target);
            let (_, _, position_fit, model_fit) = spawned_frame(&scene.app);
            assert!(
                position_fit.distance(fit) < FRAME_TOLERANCE
                    && model_fit.distance(fit) < FRAME_TOLERANCE,
                "nibble {nibble}: fits {position_fit:?} / {model_fit:?}, expected {fit:?}"
            );
            let mut sim = scene.app.world_mut().resource_mut::<ParticleSimulator>();
            let clock = sim.clock;
            let g = &mut sim.generators[0];
            advance_generator(g, 1.0);
            let element = particle_draw(g, &g.particles[0], &clock).world;
            let expected = waist
                + caster_yaw
                    * (kuluu_render_core::coords::ffxi_to_bevy_basis() * SETUP_POSITION * fit);
            assert!(
                element.distance(expected) < FRAME_TOLERANCE,
                "nibble {nibble}: element {element:?}, expected {expected:?}"
            );
        }
    }

    // A screen billboard's sprite grows by the model fit along its own axes.
    #[test]
    fn model_fit_scales_the_sprite_quad() {
        let mut g = live(def(ROUTINE_FPS, ROUTINE_FPS, 0), 0.0);
        g.vel_basis = WORLD_PARTICLE_VEL_BASIS;
        g.model_fit = Vec3::new(4.0, 1.0, 4.0);
        g.template.positions = vec![Vec3::NEG_X, Vec3::X, Vec3::Y];
        emit(&mut g, ROUTINE_FPS);
        g.particles[0].pos = Vec3::ZERO;
        let (positions, _) = rebuilt(&g, view(Quat::IDENTITY));
        let sx = g.def.init_scale[0] * g.model_fit.x;
        let sy = g.def.init_scale[1] * g.model_fit.y;
        let expected = [
            Vec3::new(-sx, 0.0, 0.0),
            Vec3::new(sx, 0.0, 0.0),
            Vec3::new(0.0, -sy, 0.0),
        ];
        for (vertex, expected) in positions.iter().zip(expected) {
            assert!(
                vertex.distance(expected) < FRAME_TOLERANCE,
                "{positions:?} vs {expected:?}"
            );
        }
    }

    // An Indi aura host at size 1 carries the 8 x 2 prop box at scale 0.75 (kuluu-next-ptu4.1).
    #[test]
    fn a_host_without_a_pose_fits_by_its_bounds() {
        let host = AttachActor {
            world: Vec3::ZERO,
            yaw: Quat::IDENTITY,
            host_bounds: Some(EffectHostBounds {
                width: 6.0,
                height: 1.5,
            }),
            pose: None,
            fixed_height: None,
        };
        let FitScales { width, height } = actor_fit_scales(&host);
        assert!((width - 6.0 / FIT_WIDTH_DIVISOR).abs() < 1e-6, "{width}");
        assert!((height - 1.5 / FIT_HEIGHT_DIVISOR).abs() < 1e-6, "{height}");
        assert_eq!(
            fit_vector(4, &host, &host),
            Vec3::splat(6.0 / FIT_WIDTH_DIVISOR)
        );
        let bare = AttachActor {
            host_bounds: None,
            ..host
        };
        assert_eq!(fit_vector(4, &bare, &bare), Vec3::ONE);
    }

    // Scale:
    // the installed Hume M skeleton gives width 0.82 and height 1.00 at scale 1.
    #[test]
    fn real_dat_hume_m_fit_scales_match_the_record() {
        const HUME_M_WIDTH_SCALE: f32 = 0.82;
        const HUME_M_HEIGHT_SCALE: f32 = 1.00;
        const SCALE_TOLERANCE: f32 = 0.01;
        let Some(skeleton) = retail_hume_m_skeleton() else {
            return;
        };
        let pose = synthetic_pose(&skeleton);
        let actor = AttachActor {
            world: Vec3::ZERO,
            yaw: Quat::IDENTITY,
            host_bounds: None,
            fixed_height: None,
            pose: Some(AttachPose {
                pose: &pose,
                skeleton: &skeleton,
                root: bevy::math::Affine3A::IDENTITY,
                facing_dir: 0.0,
                scale: 1.0,
                posed: true,
                motionless: false,
            }),
        };
        let FitScales { width, height } = actor_fit_scales(&actor);
        assert!(
            (width - HUME_M_WIDTH_SCALE).abs() < SCALE_TOLERANCE
                && (height - HUME_M_HEIGHT_SCALE).abs() < SCALE_TOLERANCE,
            "Hume M fit scales {width:.3} x {height:.3}"
        );
    }

    // The pinned reference's world matrices for the cast streaks neri/gn10 (drawlog readback,
    // kuluu-next-ptu4.10): local x reaches 0.76 x kn11 and local z holds 0.76 on a Carrion Worm
    // caster (skeleton 1724, actor scale 0.85); a Scarab Beetle (1708, 0.85) gives 0.975 on both.
    // Local y follows kn10 with no fit. The x axis is the one the -pi/2 turn stands upright.
    #[test]
    fn real_dat_cast_streak_model_fit_matches_the_reference_readback() {
        const ACTOR_SCALE: f32 = 0.85;
        const READBACK_TOLERANCE: f32 = 0.005;
        let (Some(root), Some(assets)) = (
            ffxi_dat::archive::open_test_install(),
            retail_global_effect_assets(),
        ) else {
            return;
        };
        let Some(def) = assets
            .particle_defs_by_dir
            .get(&(*b"neri", *b"gn10"))
            .copied()
        else {
            eprintln!("skipping: this install has no neri/gn10");
            return;
        };
        assert!(
            (def.model_fit_factor - 0.5).abs() < 1e-6,
            "{}",
            def.model_fit_factor
        );
        for (skeleton_file, expected) in [(1724, 0.76), (1708, 0.975)] {
            let Some(skeleton) = root
                .resolve(skeleton_file)
                .ok()
                .and_then(|loc| std::fs::read(loc.path_under(&root)).ok())
                .and_then(|bytes| {
                    ffxi_dat::resource_dir::ResourceDir::from_bytes(bytes)
                        .collect_skeletons()
                        .into_iter()
                        .next()
                })
            else {
                eprintln!("skipping: no skeleton in file {skeleton_file}");
                continue;
            };
            let pose = synthetic_pose(&skeleton);
            let caster = AttachActor {
                world: Vec3::ZERO,
                yaw: Quat::IDENTITY,
                host_bounds: None,
                fixed_height: None,
                pose: Some(AttachPose {
                    pose: &pose,
                    skeleton: &skeleton,
                    root: bevy::math::Affine3A::IDENTITY,
                    facing_dir: 0.0,
                    scale: ACTOR_SCALE,
                    posed: true,
                    motionless: false,
                }),
            };
            let fit = fit_axis_blend(
                fit_vector(def.attach_model_fit, &caster, &caster),
                def.model_fit_factor,
            );
            let expected = Vec3::new(expected, 1.0, expected);
            assert!(
                fit.distance(expected) < READBACK_TOLERANCE,
                "skeleton {skeleton_file}: model fit {fit:?}, reference {expected:?}"
            );
        }
    }

    // Per-update follow: a translation-only snap moves the origin to the rebuilt reference
    // point and leaves the rotation at the activation yaw; the facing bit turns it too.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn follow_snaps_the_origin_and_turns_only_with_the_facing_bit() {
        use bevy::ecs::system::RunSystemOnce;
        use ffxi_dat::particle_gen::attach_mode as mode;
        const MOVED_WORLD: Vec3 = Vec3::new(-3.0, 1.0, 6.0);
        const MOVED_FACING: f32 = 2.4;
        let skeleton = synthetic_skeleton();
        let activation_yaw = Quat::from_rotation_y(CASTER_FACING);
        let moved_yaw = Quat::from_rotation_y(MOVED_FACING);
        for follow_facing in [false, true] {
            let mut d = synthetic_attached_def();
            d.attach_mode = mode::SOURCE;
            d.attach_eid = 1;
            d.association = Some(ffxi_dat::particle_gen::AssociationFollow {
                follow_position: true,
                follow_facing,
                factor: ffxi_dat::particle_gen::ASSOCIATION_FOLLOW_RATE_SNAP,
            });
            let mut scene = two_posed_actors(&skeleton);
            scene.app.world_mut().insert_resource(Time::<()>::default());
            fire_synthetic_stage(&mut scene.app, d, scene.caster, scene.target);
            scene
                .app
                .world_mut()
                .entity_mut(scene.caster)
                .insert(Transform::from_translation(MOVED_WORLD).with_rotation(moved_yaw));
            scene
                .app
                .world_mut()
                .run_system_once(track_attached_origins)
                .unwrap();
            let (origin, rotation, _, _) = spawned_frame(&scene.app);
            let expected = placed(MOVED_WORLD, moved_yaw, SYNTHETIC_WAIST_JOINT);
            assert!(
                origin.distance(expected) < FRAME_TOLERANCE,
                "facing {follow_facing}: origin {origin:?} must snap to {expected:?}"
            );
            let expected_yaw = if follow_facing {
                moved_yaw
            } else {
                activation_yaw
            };
            assert!(
                same_rotation(rotation, expected_yaw),
                "facing {follow_facing}: rotation {rotation:?}, expected {expected_yaw:?}"
            );
        }
    }

    #[test]
    fn follow_blend_snaps_at_full_rate_and_compounds_a_partial_rate_per_update() {
        const HALF_RATE: f32 = 0.5;
        assert_eq!(follow_blend(1.0, 0.0), 1.0);
        assert_eq!(follow_blend(1.0, 0.3), 1.0);
        assert_eq!(follow_blend(HALF_RATE, 0.0), 0.0);
        assert!((follow_blend(HALF_RATE, 1.0) - HALF_RATE).abs() < FRAME_TOLERANCE);
        assert!((follow_blend(HALF_RATE, 2.0) - 0.75).abs() < FRAME_TOLERANCE);
    }

    // Reference point: 51 is the ring entry nearest the camera eye; without a camera it falls back to the
    // entry nearest the other actor.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn camera_nearest_reference_picks_the_ring_entry_toward_the_eye() {
        use ffxi_dat::particle_gen::attach_mode as mode;
        const ACTOR_WORLD: Vec3 = Vec3::new(0.0, 0.0, 0.0);
        const OTHER_WORLD: Vec3 = Vec3::new(0.0, 0.0, 10.0);
        const EYE: Vec3 = Vec3::new(10.0, 1.0, 0.0);
        let skeleton = synthetic_skeleton();
        let pose = synthetic_pose(&skeleton);
        let ring_toward_eye = placed(
            ACTOR_WORLD,
            Quat::IDENTITY,
            Vec3::new(SYNTHETIC_RING_RADIUS, SYNTHETIC_RING_HEIGHT, 0.0),
        );
        let ring_toward_other = placed(
            ACTOR_WORLD,
            Quat::IDENTITY,
            Vec3::new(0.0, SYNTHETIC_RING_HEIGHT, -SYNTHETIC_RING_RADIUS),
        );
        for (with_camera, expected) in [(true, ring_toward_eye), (false, ring_toward_other)] {
            let mut d = synthetic_attached_def();
            d.attach_mode = mode::SOURCE;
            d.attach_eid = CAMERA_NEAREST_REFERENCE;
            let mut app = particle_app();
            let caster =
                spawn_turned_actor(&mut app, &skeleton, &pose, ACTOR_WORLD, Quat::IDENTITY);
            let other = spawn_turned_actor(&mut app, &skeleton, &pose, OTHER_WORLD, Quat::IDENTITY);
            if with_camera {
                app.world_mut()
                    .spawn((OperatorCamera, GlobalTransform::from_translation(EYE)));
            }
            fire_synthetic_stage(&mut app, d, caster, other);
            let (origin, _, _, _) = spawned_frame(&app);
            assert!(
                origin.distance(expected) < FRAME_TOLERANCE,
                "camera {with_camera}: origin {origin:?}, expected {expected:?}"
            );
        }
    }

    // Element placement and billboard: the frame's rotation turns a fixed-orientation element and never
    // a screen billboard, which reads the frame through its world point alone.
    #[test]
    fn frame_rotation_turns_fixed_elements_but_not_screen_billboards() {
        let turn = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let offsets = |orientation: Option<Quat>, frame_rot: Quat| {
            let mut g = live(def(ROUTINE_FPS, ROUTINE_FPS, 0), 0.0);
            g.vel_basis = WORLD_PARTICLE_VEL_BASIS;
            g.orientation = orientation;
            g.frame_rot = frame_rot;
            g.template.positions = vec![Vec3::NEG_X, Vec3::X, Vec3::Y];
            emit(&mut g, ROUTINE_FPS);
            g.particles[0].pos = Vec3::ZERO;
            rebuilt(&g, view(Quat::IDENTITY)).0
        };
        let billboard_plain = offsets(None, Quat::IDENTITY);
        let billboard_turned = offsets(None, turn);
        for (a, b) in billboard_plain.iter().zip(&billboard_turned) {
            assert!(
                a.distance(*b) < FRAME_TOLERANCE,
                "a screen billboard ignores the frame rotation: {a:?} vs {b:?}"
            );
        }
        let fixed_plain = offsets(Some(Quat::IDENTITY), Quat::IDENTITY);
        let fixed_turned = offsets(Some(Quat::IDENTITY), turn);
        for (a, b) in fixed_plain.iter().zip(&fixed_turned) {
            assert!(
                (turn * *a).distance(*b) < FRAME_TOLERANCE,
                "a fixed-orientation element turns with the frame: {a:?} vs {b:?}"
            );
        }
    }

    // A mode the record leaves open keeps the single-point placement its legacy attach type
    // gave it: here mode 22 (bit 16 plus type 6) still lands on the target's ring entry
    // nearest the caster, unturned.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn modes_outside_the_record_keep_the_legacy_single_point_placement() {
        const LEGACY_TWO_POINT_MODE: u8 = 22;
        let skeleton = synthetic_skeleton();
        let mut d = synthetic_attached_def();
        d.attach_mode = LEGACY_TWO_POINT_MODE;
        d.attach_type = ffxi_dat::particle_gen::AttachType::TargetToSourceBasis;
        d.attach_eid = 0;
        d.attach_target_reference = SYNTHETIC_CHEST_REFERENCE as u8;
        let mut scene = two_posed_actors(&skeleton);
        fire_synthetic_stage(&mut scene.app, d, scene.caster, scene.target);
        let (origin, rotation, _, _) = spawned_frame(&scene.app);
        let toward_caster = (CASTER_WORLD - TARGET_WORLD).normalize();
        let offset = origin - TARGET_WORLD;
        assert!(
            (offset.y + SYNTHETIC_RING_HEIGHT).abs() < FRAME_TOLERANCE,
            "legacy placement is a ring entry: {offset:?}"
        );
        assert!(
            Vec3::new(offset.x, 0.0, offset.z)
                .normalize()
                .dot(toward_caster)
                > 0.5
        );
        assert_eq!(rotation, Quat::IDENTITY);
    }

    fn child_factory(on_expiry: bool) -> ChildFactory {
        ChildFactory {
            name: *b"tst1",
            on_expiry,
            placement: ChildPlacement::Generator,
            payload: ChildPayload::Draw(Box::new(ChildDraw {
                label: ChunkLabel {
                    directory: *b"tdir",
                    name: *b"tst1",
                },
                // fpe=30: only the primed first burst fires within the test's few ticks.
                def: def(30.0, 30.0, 1),
                template: SpriteTemplate {
                    positions: vec![Vec3::ZERO; 3],
                    uvs: vec![[0.0, 0.0]; 3],
                    indices: vec![0, 1, 2],
                    colors: vec![Vec4::ONE; 3],
                    normals: Vec::new(),
                    parts: Vec::new(),
                },
                sprite_frames: Vec::new(),
                mat: Handle::default(),
                draw_path: D3mDrawPath::D3m,
                tracks: GeneratorTracks::default(),
                links: Vec::new(),
                haze_offset: None,
            })),
            children: Vec::new(),
        }
    }

    const ONE_FRAME_SECS: f32 = 1.0 / ROUTINE_FPS;

    // One full tick (anchor, advance, reap-removal, child instantiation) through the real system.
    fn tick_world(world: &mut World, secs: f32) {
        use bevy::ecs::system::RunSystemOnce;
        world
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f32(secs));
        world.run_system_once(tick_particle_simulator).unwrap();
    }

    fn newborn_world(mut g: LiveGenerator) -> World {
        prime(&mut g);
        child_test_world(ParticleSimulator {
            generators: vec![g],
            ..default()
        })
    }

    #[test]
    fn a_routine_element_takes_one_bounded_update_before_its_first_draw() {
        const LONG_FRAME: f32 = 20.0;
        const LIFE: f32 = 10.0;
        for (frames, step) in [(1.0, 1.0), (2.0, 2.0), (LONG_FRAME, 2.0)] {
            let mut world = newborn_world(live(def(LIFE, 1.0e9, 0), f32::MAX));
            tick_world(&mut world, frames / ROUTINE_FPS);
            let g = &world.resource::<ParticleSimulator>().generators[0];
            let [p] = g.drawn_elements() else {
                panic!("one drawn element after {frames} frames");
            };
            assert!((p.age_frames - step).abs() < 1e-3, "{}", p.age_frames);
            let moved = p.pos - p.spawn_pos;
            assert!(moved.distance(p.vel * step) < 1e-4, "{moved}");
        }
    }

    #[test]
    fn a_zone_element_is_first_drawn_after_its_first_update() {
        let mut g = live(def(60.0, 1.0e9, 0), f32::MAX);
        g.auto_run = true;
        let mut world = newborn_world(g);
        tick_world(&mut world, 2.0 / ROUTINE_FPS);
        let g = &world.resource::<ParticleSimulator>().generators[0];
        assert_eq!((g.particles.len(), g.drawn_elements().len()), (1, 0));
        assert_eq!(g.particles[0].age_frames, 0.0);
        tick_world(&mut world, 2.0 / ROUTINE_FPS);
        let g = &world.resource::<ParticleSimulator>().generators[0];
        assert_eq!(g.drawn_elements().len(), 1);
        assert!((g.particles[0].age_frames - 2.0).abs() < 1e-3);
    }

    fn child_test_world(sim: ParticleSimulator) -> World {
        let mut world = World::new();
        // Messages<T> has no FromWorld, so the bare test world inserts it for the SfxEvent writer.
        world.insert_resource(bevy::ecs::message::Messages::<crate::audio::SfxEvent>::default());
        world.insert_resource(bevy::ecs::message::Messages::<
            crate::scheduler_runtime::ParticleSpawnTrace,
        >::default());
        world.insert_resource(Time::<()>::default());
        world.insert_resource(Assets::<Mesh>::default());
        // tick reads the Lamp Shadows setting for its enhance-mode suppression (Default =
        // Vanilla, so these tests exercise the retail texture path).
        world.insert_resource(kuluu_render_core::graphics_settings::GraphicsSettings::default());
        world.insert_resource(kuluu_render_gfx::distortion_pass::ActiveDistortion::default());
        world.insert_resource(sim);
        world.insert_resource(kuluu_render_gfx::distortion_pass::ActiveDistortion::default());
        world
    }

    #[test]
    fn mesh_cleanup_preserves_live_child_links() {
        use bevy::ecs::system::RunSystemOnce;

        const ONE_FRAME: f32 = 1.0;
        let mut world = child_test_world(ParticleSimulator::default());
        let mut expired = live(def(ROUTINE_FPS, ROUTINE_FPS, 0), 0.0);
        expired.stopped = true;
        let mut parent = live(def(ROUTINE_FPS, ROUTINE_FPS, 0), 0.0);
        prime(&mut parent);
        advance_generator(&mut parent, ONE_FRAME);
        let mut child = live(def(ROUTINE_FPS, ROUTINE_FPS, 0), 0.0);
        prime(&mut child);
        advance_generator(&mut child, ONE_FRAME);
        child.parent = Some((2, parent.particles[0].id));
        parent.particles[0].child_gens.push(1);
        for g in [&mut expired, &mut child, &mut parent] {
            g.entity = world
                .spawn((
                    Mesh3d(g.mesh.clone()),
                    GlobalTransform::IDENTITY,
                    Visibility::Inherited,
                ))
                .id();
        }
        let expired_entity = expired.entity;
        let child_entity = child.entity;
        let parent_entity = parent.entity;
        world.resource_mut::<ParticleSimulator>().generators = vec![expired, child, parent];

        world.run_system_once(sync_particle_meshes).unwrap();
        tick_world(&mut world, ONE_FRAME / ROUTINE_FPS);

        let sim = world.resource::<ParticleSimulator>();
        let survivors = [child_entity, parent_entity];
        assert_eq!(
            sim.generators.iter().map(|g| g.entity).collect::<Vec<_>>(),
            survivors,
            "the expired generator is reaped and the survivors keep their order"
        );
        assert!(world.get_entity(expired_entity).is_err());
        let child = sim
            .generators
            .iter()
            .find(|g| g.entity == child_entity)
            .expect("unrelated mesh cleanup must preserve the live child");
        let (parent_index, particle_id) = child.parent.expect("child retains its parent");
        let parent = &sim.generators[parent_index];
        assert_eq!(parent.entity, parent_entity);
        let particle = parent
            .particles
            .iter()
            .find(|p| p.id == particle_id)
            .expect("the referenced parent particle remains alive");
        let child_entities: Vec<_> = particle
            .child_gens
            .iter()
            .map(|&i| sim.generators[i].entity)
            .collect();
        assert_eq!(child_entities, [child_entity]);
    }

    #[test]
    fn mesh_cleanup_removes_children_of_missing_parent() {
        use bevy::ecs::system::RunSystemOnce;

        const ONE_FRAME: f32 = 1.0;
        let mut world = child_test_world(ParticleSimulator::default());
        let mut parent = live(def(ROUTINE_FPS, ROUTINE_FPS, 0), 0.0);
        parent.entity = world
            .spawn((
                Mesh3d(parent.mesh.clone()),
                GlobalTransform::IDENTITY,
                Visibility::Inherited,
            ))
            .id();
        let parent_entity = parent.entity;
        prime(&mut parent);
        parent.child_factories.push(child_factory(false));
        world
            .resource_mut::<ParticleSimulator>()
            .generators
            .push(parent);
        tick_world(&mut world, ONE_FRAME / ROUTINE_FPS);
        let children: Vec<_> = world
            .resource::<ParticleSimulator>()
            .generators
            .iter()
            .filter(|g| g.entity != parent_entity)
            .map(|g| g.entity)
            .collect();
        assert!(!children.is_empty(), "production tick must spawn children");
        world.despawn(parent_entity);

        world.run_system_once(sync_particle_meshes).unwrap();

        assert!(world.resource::<ParticleSimulator>().generators.is_empty());
        assert!(children.iter().all(|&e| world.get_entity(e).is_err()));
    }

    // The production spawn path primes the accumulator to one full period; `live()` does not.
    fn prime(g: &mut LiveGenerator) {
        g.emit_accum = g.def.frames_per_emission;
    }

    /// One generator name of one owner, live once for each of two targets.
    fn cast_twice(continuous: bool) -> (ParticleSimulator, Entity, [Entity; 2]) {
        let owner = Entity::from_raw_u32(7).unwrap();
        let targets = [8, 9].map(|i| Entity::from_raw_u32(i).unwrap());
        let mut sim = ParticleSimulator::default();
        for target in targets {
            let mut pd = def(60.0, 30.0, 1);
            if continuous {
                pd.continuous = true;
                pd.attach_mode = 0;
            }
            let mut g = live(pd, f32::MAX);
            g.origin_routine = Some(RoutineOrigin {
                owner,
                target: Some(target),
                gen_id: *b"kr00",
                routine: *b"sub1",
            });
            prime(&mut g);
            sim.generators.push(g);
        }
        let mut world = child_test_world(sim);
        tick_world(&mut world, ONE_FRAME_SECS);
        let sim = world.remove_resource::<ParticleSimulator>().unwrap();
        assert!(sim.generators.iter().all(|g| !g.particles.is_empty()));
        (sim, owner, targets)
    }

    #[test]
    fn a_dampen_stage_for_one_target_leaves_the_elements_of_another() {
        let (mut sim, owner, [_, b]) = cast_twice(false);
        sim.dampen_generator_before(owner, Some(b), *b"kr00", usize::MAX);
        assert!(!sim.generators[0].stopped && !sim.generators[0].particles.is_empty());
        assert!(sim.generators[1].stopped && sim.generators[1].particles.is_empty());
    }

    #[test]
    fn a_stop_stage_for_one_target_leaves_another_emitting() {
        let (mut sim, owner, [_, b]) = cast_twice(false);
        sim.stop_generator_before(owner, Some(b), *b"kr00", usize::MAX);
        assert!(!sim.generators[0].stopped);
        assert!(sim.generators[1].stopped);
    }

    #[test]
    fn a_dampen_stage_ends_an_unattached_continuous_generator_for_every_target() {
        let (mut sim, owner, [_, b]) = cast_twice(true);
        sim.dampen_generator_before(owner, Some(b), *b"kr00", usize::MAX);
        assert!(sim
            .generators
            .iter()
            .all(|g| g.stopped && g.particles.is_empty()));
    }

    // research/xim ParticleInitializers.kt ChildGeneratorSetup — each parent particle gets its own
    // child generator instance, anchored at the particle's position. fpe=30 keeps emission to the
    // primed first burst so one frame tick emits exactly ppe+1 = 2 particles.
    #[test]
    fn child_generator_spawns_per_parent_particle() {
        let mut sim = ParticleSimulator::default();
        let mut parent = live(def(60.0, 30.0, 1), f32::MAX);
        prime(&mut parent);
        parent.child_factories.push(child_factory(false));
        sim.generators.push(parent);

        let mut world = child_test_world(sim);
        tick_world(&mut world, ONE_FRAME_SECS);

        let sim = world.resource::<ParticleSimulator>();
        assert_eq!(sim.generators.len(), 3);
        for (ci, g) in sim.generators.iter().enumerate().skip(1) {
            let Some((pgi, pid)) = g.parent else {
                panic!("child {ci} has no parent")
            };
            assert_eq!(pgi, 0);
            let p = &sim.generators[0]
                .particles
                .iter()
                .find(|p| p.id == pid)
                .expect("parent particle exists");
            assert_eq!(g.origin, sim.generators[0].origin + p.pos);
        }
    }

    // Reference level-up observation (Bead kuluu-next-o9ra): the banner child keeps its last
    // particles after the parent particle dies, then retires when they expire.
    #[test]
    fn child_generator_survives_its_parent_particle_to_drain() {
        use bevy::ecs::system::RunSystemOnce;

        let mut world = child_test_world(ParticleSimulator::default());
        let mut parent = live(def(2.0, 1.0e9, 1), f32::MAX);
        parent.entity = world
            .spawn((
                Mesh3d(parent.mesh.clone()),
                GlobalTransform::IDENTITY,
                Visibility::Inherited,
            ))
            .id();
        prime(&mut parent);
        parent.child_factories.push(child_factory(false));
        world
            .resource_mut::<ParticleSimulator>()
            .generators
            .push(parent);
        tick_world(&mut world, ONE_FRAME_SECS); // emit + spawn children
        let spawned: Vec<_> = world
            .resource::<ParticleSimulator>()
            .generators
            .iter()
            .skip(1)
            .map(|g| g.entity)
            .collect();
        for e in spawned {
            world.entity_mut(e).insert(GlobalTransform::IDENTITY);
        }
        world.run_system_once(sync_particle_meshes).unwrap();
        assert_eq!(world.resource::<ParticleSimulator>().generators.len(), 3);
        tick_world(&mut world, ONE_FRAME_SECS); // parent particle expires -> children detach
        world.run_system_once(sync_particle_meshes).unwrap();

        {
            let sim = world.resource::<ParticleSimulator>();
            assert_eq!(
                sim.generators.len(),
                3,
                "children must outlive the parent particle"
            );
            for g in &sim.generators[1..] {
                assert_eq!(g.parent, None, "detached child no longer tracks a parent");
                assert!(!g.particles.is_empty(), "detached child emitted its burst");
            }
        }
        for _ in 0..35 {
            tick_world(&mut world, ONE_FRAME_SECS);
            world.run_system_once(sync_particle_meshes).unwrap();
        }
        let sim = world.resource::<ParticleSimulator>();
        assert_eq!(
            sim.generators.len(),
            1,
            "detached children retire after their particles expire"
        );
    }

    // An actor-local parent integrates in the actor's FFXI frame, but every child generator is
    // world-space: the child must anchor where the parent particle draws, with the parent's
    // velocity carried out of the actor frame.
    #[test]
    fn child_of_an_actor_local_parent_anchors_at_the_drawn_world_position() {
        const ACTOR_AT: Vec3 = Vec3::new(10.0, 0.0, -4.0);
        const LOCAL_ORIGIN: Vec3 = Vec3::new(1.0, 2.0, 3.0);
        let mut sim = ParticleSimulator::default();
        let mut parent = live(def(ROUTINE_FPS, ROUTINE_FPS, 1), f32::MAX);
        parent.actor_local = true;
        parent.origin = LOCAL_ORIGIN;
        parent.entity_world = GlobalTransform::from(
            Transform::from_translation(ACTOR_AT)
                .with_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2)),
        );
        prime(&mut parent);
        parent.child_factories.push(child_factory(false));
        sim.generators.push(parent);

        let mut world = child_test_world(sim);
        tick_world(&mut world, ONE_FRAME_SECS);

        let sim = world.resource::<ParticleSimulator>();
        let parent = &sim.generators[0];
        assert!(
            sim.generators.len() > 1,
            "the parent's burst spawns children"
        );
        for child in &sim.generators[1..] {
            let (_, pid) = child.parent.expect("anchored child");
            let p = parent.particles.iter().find(|p| p.id == pid).unwrap();
            let drawn = parent.entity_world.transform_point(parent.origin + p.pos);
            let anchor = child.anchor.expect("anchor state");
            assert_eq!(anchor.pos, drawn);
            assert_ne!(anchor.pos, parent.origin + p.pos);
            let carried = anchor.frame.rotation * anchor.vel;
            let expected = parent.entity_world.affine().transform_vector3(p.vel);
            assert!(carried.distance(expected) < 1e-5, "{carried} {expected}");
        }
    }

    // A sec2 0x82 rumble child whose named track no tier holds is dropped with an error; the
    // client never substitutes an envelope no DAT authored.
    #[test]
    fn rumble_child_with_an_unresolved_track_is_dropped() {
        const RUMBLE: [u8; 4] = *b"rmb1";
        const TRACK: [u8; 4] = *b"rtk1";
        const NEAR: f32 = 1.0;
        const FAR: f32 = 2.0;
        const HELD: f32 = 0.5;
        let mut parent = def(ROUTINE_FPS, ROUTINE_FPS, 0);
        parent.child_generator = Some(RUMBLE);
        let mut rumble = def(ROUTINE_FPS, ROUTINE_FPS, 0);
        rumble.rumble_track = Some(TRACK);
        rumble.rumble_falloff = Some([NEAR, FAR, 0.0]);
        let mut assets = ActionAssets::default();
        assets.particle_defs.insert(RUMBLE, rumble);
        let mut images = Assets::<Image>::default();
        let mut mats = Assets::<FfxiParticleMaterial>::default();

        let factories = resolve_child_factories(
            &parent,
            &assets,
            None,
            NO_LOCAL_DIR,
            None,
            &mut images,
            &mut mats,
        );
        assert!(
            factories.is_empty(),
            "an unresolved envelope drops the child"
        );
        assert!(matches!(
            authored_track(&assets, None, None, RUMBLE, NO_LOCAL_DIR),
            Ok(None)
        ));

        assets.keyframes.insert(
            TRACK,
            KeyFrameTrack {
                curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
                points: vec![(0.0, HELD), (1.0, HELD)],
            },
        );
        let factories = resolve_child_factories(
            &parent,
            &assets,
            None,
            NO_LOCAL_DIR,
            None,
            &mut images,
            &mut mats,
        );
        let [ChildFactory {
            payload: ChildPayload::Rumble { envelope, .. },
            ..
        }] = factories.as_slice()
        else {
            panic!("a resolved track arms the rumble child");
        };
        assert_eq!(
            envelope.points,
            assets.keyframes.get(&TRACK).unwrap().points,
            "the rumble track stays raw"
        );
    }

    // dwfc.5.3: a negative s16 base life ends the element on its first update, after its sec4
    // expiry handler runs; base 0 with bound 1 stays a zero-life singleton.
    #[test]
    fn negative_life_element_expires_on_its_first_update_after_sec4() {
        let mut sim = ParticleSimulator::default();
        // fpe=30 keeps the primed burst to one element, so no second element masks its expiry.
        let mut parent = live(def(-5.0, 30.0, 0), f32::MAX);
        prime(&mut parent);
        parent.child_factories.push(child_factory(true));
        sim.generators.push(parent);

        let mut world = child_test_world(sim);
        // A routine element takes its first update in its birth frame: sec4 runs, it dies.
        tick_world(&mut world, ONE_FRAME_SECS);
        let sim = world.resource::<ParticleSimulator>();
        assert_eq!(sim.generators[0].elements_emitted, 1);
        assert!(
            sim.generators[0].particles.is_empty(),
            "the negative-life element is removed on its first update"
        );
        assert_eq!(sim.generators.len(), 2, "the sec4 expiry child spawned");
    }

    // dwfc.5.38: ElemDie case 5 copies the negative total life into the remaining life, so the
    // caller's re-check still ends the element on its first update. Pso'Xja b164 brmn is such
    // a relife generator (total -32268, bound 50) and the reference holds no element.
    #[test]
    fn negative_life_relife_element_dies_on_its_first_update() {
        let mut sim = ParticleSimulator::default();
        let mut d = def(-32268.0, 198.0, 0);
        d.life_variance_frames = 50;
        d.continuous = true;
        d.relife_on_expiry = true;
        let mut parent = live(d, f32::MAX);
        prime(&mut parent);
        parent.child_factories.push(child_factory(true));
        sim.generators.push(parent);

        let mut world = child_test_world(sim);
        // The first update is in the birth frame, and relife does not save the element.
        tick_world(&mut world, ONE_FRAME_SECS);
        let sim = world.resource::<ParticleSimulator>();
        assert_eq!(sim.generators[0].elements_emitted, 1);
        assert!(
            sim.generators[0].particles.is_empty(),
            "the negative-life relife element dies on its first update"
        );
        assert_eq!(sim.generators.len(), 2, "the sec4 expiry child spawned");
    }

    // dwfc.5.38: a continuous routine template keeps its source window instead of the stage
    // duration (docs/routine-auto-run-generator-observations-20261129.json rule 1). Pso'Xja
    // b164 brmn has source window 0, so it has no window end: the reference keeps its
    // instance running while its negative-life elements die on their first update.
    #[test]
    fn continuous_routine_generator_with_zero_source_window_keeps_running() {
        let owner = Entity::from_raw_u32(7).unwrap();
        let mut d = def(-32268.0, 198.0, 0);
        d.life_variance_frames = 50;
        d.emission_variance = 50.0;
        d.continuous = true;
        d.relife_on_expiry = true;
        assert_eq!(routine_emit_window(&d, 0), 0.0);
        let mut g = live(d, routine_emit_window(&d, 0));
        g.origin_routine = Some(RoutineOrigin {
            owner,
            target: None,
            gen_id: *b"b164",
            routine: *b"brmn",
        });
        let mut sim = ParticleSimulator::default();
        sim.generators.push(g);
        let mut seen_live = 0;
        for _ in 0..600 {
            advance(&mut sim.generators[0], 2.0);
            assert!(sim.generators[0].particles.len() <= 1);
            seen_live += sim.generators[0].particles.len();
            assert!(
                !emit_done(&sim.generators[0]),
                "the generator has no window end"
            );
        }
        let emitted = sim.generators[0].elements_emitted as usize;
        assert!(emitted >= 4, "it emits on its period");
        assert!(
            seen_live <= emitted,
            "each element dies on its first update"
        );
        assert!(continuous_active(&sim.generators[0]));
    }

    #[test]
    fn zero_base_life_with_bound_one_stays_a_singleton() {
        let mut d = def(0.0, 1.0, 1);
        d.life_variance_frames = 1;
        let mut g = live(d, 0.0);
        advance(&mut g, 1.0);
        assert_eq!(g.particles.len(), 1);
        assert!(g.particles[0].life_frames.is_infinite());
        for _ in 0..10 {
            advance(&mut g, 1.0);
        }
        assert_eq!(g.particles.len(), 1);
    }

    // research/xim ParticleExpirationHandlers.kt EmitChildHandler — one burst at the parent's
    // death position, independent of it.
    #[test]
    fn expiry_child_spawns_at_the_death_position() {
        let mut sim = ParticleSimulator::default();
        // ppe=0: the primed burst emits exactly one particle, so one death position.
        let mut parent = live(def(2.0, 30.0, 0), f32::MAX);
        prime(&mut parent);
        parent.child_factories.push(child_factory(true));
        sim.generators.push(parent);

        let mut world = child_test_world(sim);
        tick_world(&mut world, ONE_FRAME_SECS); // emit
        tick_world(&mut world, ONE_FRAME_SECS); // particle expires -> expiry spawn

        let sim = world.resource::<ParticleSimulator>();
        assert_eq!(sim.generators.len(), 2);
        let child = &sim.generators[1];
        assert!(
            child.parent.is_none(),
            "an expiry child is independent of the dead particle"
        );
        assert_eq!(child.emit_window_frames, 0.0);
        // The child spawns empty; its primed burst emits on the next tick. The child def has
        // ppe=1, so the burst is ppe+1 = 2 elements. The census names the child by its def.
        assert!(child.particles.is_empty());
        tick_world(&mut world, ONE_FRAME_SECS);
        let sim = world.resource::<ParticleSimulator>();
        assert_eq!(sim.generators[1].particles.len(), 2);
        let rows = sim.generator_census(Some(*b"tst1"));
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, *b"tst1");
        assert_eq!(rows[0].directory, *b"tdir");
        assert_eq!(rows[0].live_particles, 2);
    }

    // Selbina's `ai90` under its ring `i900`: a new element every 30 frames of the ring's 90-frame
    // life, each born 0.2 below the ring and sinking 0.004 a frame.
    #[test]
    fn a_haze_child_emits_below_its_parent_for_the_parents_life() {
        const BASE_DROP: f32 = 0.2;
        const SINK: f32 = 0.004;
        const TICK: f32 = 2.0;
        let view = ParticleGeneratorDef {
            base_position: [0.0, BASE_DROP, 0.0],
            init_velocity: [0.0, SINK, 0.0],
            init_scale: [0.3, 0.3, 1.0],
            mesh_id: *b"dist",
            ..def(70.0, 30.0, 0)
        };
        let dist = ffxi_dat::particle_gen::DistortionGeneratorDef {
            haze_offset: 0.04,
            generator_view: view,
            ..Default::default()
        };
        let ring = ParticleGeneratorDef {
            init_velocity: [0.0; 3],
            ..def(90.0, 1.0e9, 0)
        };
        let mut parent = live(ring, f32::MAX);
        parent.vel_basis = WORLD_PARTICLE_VEL_BASIS;
        prime(&mut parent);
        parent.child_factories.push(haze::child_factory(
            &dist,
            &ActionAssets::default(),
            None,
            ChunkLabel {
                directory: *b"fefs",
                name: *b"ai90",
            },
        ));
        let mut sim = ParticleSimulator::default();
        sim.generators.push(parent);
        let mut world = child_test_world(sim);
        for _ in 0..33 {
            tick_world(&mut world, TICK / ROUTINE_FPS);
        }

        let sim = world.resource::<ParticleSimulator>();
        let [parent, child] = sim.generators.as_slice() else {
            panic!("one parent and one haze child: {}", sim.generators.len());
        };
        assert_eq!(child.haze_offset, Some(0.04));
        assert_eq!(child.particles.len(), 3, "births at 0, 30 and 60 frames");
        let ring_height = particle_world(parent, &parent.particles[0]).y;
        for p in &child.particles {
            let drop = ring_height - particle_world(child, p).y;
            let want = BASE_DROP + SINK * p.age_frames;
            assert!((drop - want).abs() < 1e-4, "{drop} at age {}", p.age_frames);
        }
    }

    // A sound child writes the same SfxEvent a 0x02 stage naming that generator would.
    #[test]
    fn sound_child_writes_the_sfx_event() {
        let mut sim = ParticleSimulator::default();
        let mut parent = live(def(60.0, 30.0, 1), f32::MAX);
        prime(&mut parent);
        parent.child_factories.push(ChildFactory {
            name: *b"g14s",
            on_expiry: false,
            placement: ChildPlacement::Generator,
            payload: ChildPayload::Sound {
                se_id: 5008,
                near: 0.0,
                far: 30.0,
                vertical_weight: crate::audio::UNATTACHED_VERTICAL_WEIGHT,
                release_frames: 0.0,
                keep_audible: false,
            },
            children: Vec::new(),
        });
        sim.generators.push(parent);

        let mut world = child_test_world(sim);
        tick_world(&mut world, ONE_FRAME_SECS); // parent emits; the child plays on instantiation

        // The primed first tick emits ppe+1 = 2 parent particles (see
        // child_generator_spawns_per_parent_particle), so the child plays once per particle.
        let msgs = world.resource::<bevy::ecs::message::Messages<crate::audio::SfxEvent>>();
        assert_eq!(msgs.len(), 2);
        for ev in msgs.iter_current_update_messages() {
            assert_eq!(ev.se_id, 5008);
        }
    }

    // The child's voice ends with the actor and the generator that the routine started.
    #[test]
    fn sound_child_is_owned_by_the_generator_its_parent_hangs_from() {
        let mut sim = ParticleSimulator::default();
        let owner = Entity::from_raw_u32(7).unwrap();
        let mut parent = live(def(60.0, 30.0, 1), f32::MAX);
        parent.origin_routine = Some(RoutineOrigin {
            owner,
            target: None,
            gen_id: *b"gn1s",
            routine: *b"cawh",
        });
        prime(&mut parent);
        parent.child_factories.push(ChildFactory {
            name: *b"g14s",
            on_expiry: false,
            placement: ChildPlacement::Generator,
            payload: ChildPayload::Sound {
                se_id: 5008,
                near: 0.0,
                far: 30.0,
                vertical_weight: crate::audio::UNATTACHED_VERTICAL_WEIGHT,
                release_frames: 0.0,
                keep_audible: false,
            },
            children: Vec::new(),
        });
        sim.generators.push(parent);

        let mut world = child_test_world(sim);
        tick_world(&mut world, ONE_FRAME_SECS);

        let msgs = world.resource::<bevy::ecs::message::Messages<crate::audio::SfxEvent>>();
        let sources: Vec<_> = msgs
            .iter_current_update_messages()
            .map(|e| e.source)
            .collect();
        assert!(!sources.is_empty());
        for source in sources {
            assert_eq!(
                source,
                Some(crate::audio::SfxSource {
                    owner,
                    generator: *b"gn1s",
                    target: None,
                })
            );
        }
    }

    // sec2 0x45..0x49 (research/xim ParticleInitializers.kt Parent*Config) — a child particle
    // copies its anchor's state at init.
    #[test]
    fn parent_copy_blocks_copy_the_anchor_state() {
        let mut pd = def(60.0, 30.0, 1);
        pd.init_velocity = [2.0, 0.0, 0.0];
        pd.init_color = [0.5, 0.25, 0.125, 1.0];
        pd.init_scale = [0.3, 0.4, 1.0];
        pd.init_rotation = [0.1, 0.2, 0.3];

        let mut cd = def(30.0, 30.0, 1);
        let c_base = Vec3::from_array(cd.base_position) * WORLD_PARTICLE_VEL_BASIS;
        // The child's own init velocity would pass through the world basis; zero it so the
        // assertion isolates the anchor copy.
        cd.init_velocity = [0.0; 3];
        cd.parent_position_copy = true;
        cd.parent_velocity = Some(1.0);
        cd.parent_rotate = true;
        cd.parent_color = true;
        cd.parent_scale = true;

        let mut sim = ParticleSimulator::default();
        let mut parent = live(pd, f32::MAX);
        prime(&mut parent);
        let mut cf = child_factory(false);
        if let ChildPayload::Draw(d) = &mut cf.payload {
            d.def = cd;
        }
        parent.child_factories.push(cf);
        sim.generators.push(parent);

        let mut world = child_test_world(sim);
        tick_world(&mut world, ONE_FRAME_SECS); // parent emits; children spawn with the anchor
        tick_world(&mut world, ONE_FRAME_SECS); // children emit through the copy blocks

        let sim = world.resource::<ParticleSimulator>();
        let p = &sim.generators[0].particles[0];
        let c = &sim.generators[1].particles;
        assert!(!c.is_empty(), "the child must have emitted");
        let cp = &c[0];
        // 0x45: the parent's position adds to the child's own base; both then moved equally.
        assert_eq!(cp.pos, p.pos + c_base);
        // 0x46: the parent's velocity slot replaces the child's through the multiplier.
        assert_eq!(cp.vel, p.vel);
        // 0x47/0x48/0x49: rotation, color and scale are copied wholesale (the anchor carries
        // the parent's rescaled rgb).
        assert_eq!(cp.rotation, p.rotation);
        assert_eq!(cp.rgb, p.rgb);
        assert_eq!(cp.scale, Vec2::new(0.3, 0.4));
    }

    // sec2 0x9B: the child keeps its own attach axes under a turned parent and its element
    // starts at the parent element's world point.
    #[test]
    fn an_own_frame_child_keeps_its_axes_and_starts_at_the_parent_point() {
        const PARENT_ORIGIN: Vec3 = Vec3::new(11.0, 4.0, -7.0);
        const OWN_ORIGIN: Vec3 = Vec3::new(1.0, 2.0, 3.0);
        let mut pd = def(60.0, 30.0, 0);
        pd.init_velocity = [0.0; 3];
        let mut parent = live(pd, f32::MAX);
        parent.entity = Entity::from_bits(1);
        parent.origin = PARENT_ORIGIN;
        parent.frame_rot = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        prime(&mut parent);
        let mut sim = ParticleSimulator {
            generators: vec![parent],
            ..default()
        };
        advance_simulator(&mut sim, 1.0);
        let parent_id = sim.generators[0].particles[0].id;

        let mut cd = def(60.0, 30.0, 0);
        cd.base_position = [0.0; 3];
        cd.init_velocity = [0.0; 3];
        cd.parent_attach_frame = true;
        let mut child = live(cd, f32::MAX);
        child.entity = Entity::from_bits(2);
        child.parent = Some((0, parent_id));
        child.own_attach = Some(OwnAttach {
            owner: Entity::from_bits(3),
            target: AttachTarget::default(),
            frame: AttachFrame {
                position_fit: Vec3::new(2.0, 1.0, 1.0),
                ..AttachFrame::at(OWN_ORIGIN)
            },
        });
        prime(&mut child);
        sim.generators.push(child);
        advance_simulator(&mut sim, 1.0);

        let (parent, child) = (&sim.generators[0], &sim.generators[1]);
        assert_eq!(child.origin, OWN_ORIGIN);
        assert_eq!(child.frame_rot, Quat::IDENTITY);
        let drawn = particle_draw(child, &child.particles[0], &sim.clock).world;
        assert!(drawn.abs_diff_eq(particle_world(parent, &parent.particles[0]), 1e-4));
    }

    #[test]
    fn a_point_in_an_own_frame_divides_only_x_by_the_position_fit() {
        let frame = BirthFrame {
            origin: Vec3::ONE,
            rotation: Quat::IDENTITY,
            position_fit: Vec3::new(2.0, 3.0, 1.0),
            model_fit: Vec3::ONE,
        };
        let local = super::child_frame::point_in_own_frame(&frame, Vec3::new(5.0, 7.0, 6.0));
        assert_eq!(local, Vec3::new(2.0, 6.0, 5.0));
    }

    fn child_factory_with(cd: ParticleGeneratorDef, on_expiry: bool) -> ChildFactory {
        let mut factory = child_factory(on_expiry);
        if let ChildPayload::Draw(d) = &mut factory.payload {
            d.def = cd;
        }
        factory
    }

    // sec4 0x01 anchors the burst on the dying element, so the burst's parent-copy blocks take its
    // position, rotation, colour and scale (the shipped example is ROM/104/4.DAT ef_1/1081/g006 ->
    // g007, which carries 0x47, 0x48 and 0x49).
    #[test]
    fn expiry_burst_copies_the_dying_element() {
        const PARENT_LIFE: f32 = 3.0;
        let mut pd = def(PARENT_LIFE, 30.0, 0);
        pd.init_velocity = [2.0, 0.0, 0.0];
        pd.init_color = [0.5, 0.25, 0.125, 1.0];
        pd.init_scale = [0.3, 0.4, 0.5];
        pd.init_rotation = [0.1, 0.2, 0.3];
        let mut cd = def(30.0, 30.0, 0);
        cd.parent_position_copy = true;
        cd.parent_rotate = true;
        cd.parent_color = true;
        cd.parent_scale = true;
        let c_base = Vec3::from_array(cd.base_position) * WORLD_PARTICLE_VEL_BASIS;

        let mut sim = ParticleSimulator::default();
        let mut parent = live(pd, f32::MAX);
        parent.vel_basis = WORLD_PARTICLE_VEL_BASIS;
        prime(&mut parent);
        parent.child_factories.push(child_factory_with(cd, true));
        sim.generators.push(parent);
        let mut world = child_test_world(sim);
        tick_world(&mut world, ONE_FRAME_SECS); // the element is born
        world.resource_mut::<ParticleSimulator>().generators[0].stopped = true;
        tick_world(&mut world, ONE_FRAME_SECS);
        let before = world.resource::<ParticleSimulator>().generators[0].particles[0].clone();
        tick_world(&mut world, ONE_FRAME_SECS); // the element dies and queues its burst
        tick_world(&mut world, ONE_FRAME_SECS); // the burst child emits

        let sim = world.resource::<ParticleSimulator>();
        assert!(sim.generators[0].particles.is_empty());
        let burst = &sim.generators[1].particles[0];
        assert_eq!(sim.generators[1].origin, sim.generators[0].origin);
        // The update that ends the element does not move it.
        assert!(burst.pos.distance(before.pos + c_base) < 1e-5);
        assert_eq!(burst.rotation, before.rotation);
        assert_eq!(burst.rgb, before.rgb);
        assert_eq!(burst.scale, before.scale);
        assert_eq!(burst.scale_z, before.scale_z);
    }

    // The texture offsets of Chi Blast g006 and its expiry child g009 (file 4504, kdan) at
    // 30 FPS: the update that ends the parent adds no scroll, so the child starts at the offset of
    // the update before it (docs/particle-hand-off-paired-survey-b64a-w145-20261228.json).
    #[test]
    fn an_expiry_child_starts_at_the_offset_of_the_last_update_before_the_end() {
        const PARENT_LIFE: f32 = 20.0;
        const TICK: f32 = 2.0;
        const PARENT_SCROLL: f32 = -0.05;
        const CHILD_SCROLL: f32 = -0.02;
        const LONG_FRAME: f32 = 11.0;
        let mut pd = def(PARENT_LIFE, 30.0, 0);
        pd.uv_scroll = [0.0, PARENT_SCROLL];
        let mut cd = def(100.0, 30.0, 0);
        cd.uv_scroll = [0.0, CHILD_SCROLL];
        cd.parent_tex_coord = true;
        // Updates after birth, the length of the one that ends the parent, and the offset it left.
        let cases = [(8, TICK, -0.9), (4, LONG_FRAME, -0.5)];
        for ordinary in [false, true] {
            for (updates, end, offset) in cases {
                let mut parent = live(pd, f32::MAX);
                if ordinary {
                    parent.emission = EmissionClock::Ordinary(OrdinaryEmission {
                        countdown: 0.0,
                        period: 30.0,
                        count: 0,
                        rate: None,
                    });
                } else {
                    prime(&mut parent);
                }
                parent.child_factories.push(child_factory_with(cd, true));
                let mut sim = ParticleSimulator::default();
                sim.generators.push(parent);
                let mut world = child_test_world(sim);
                tick_world(&mut world, TICK / ROUTINE_FPS);
                world.resource_mut::<ParticleSimulator>().generators[0].stopped = true;
                for _ in 0..updates {
                    tick_world(&mut world, TICK / ROUTINE_FPS);
                }
                let parent_uv = {
                    let sim = world.resource::<ParticleSimulator>();
                    sim.generators[0].particles[0].uv.y
                };
                assert!((parent_uv - offset).abs() < 1e-4, "{ordinary}: {parent_uv}");
                tick_world(&mut world, end / ROUTINE_FPS);
                assert!(world.resource::<ParticleSimulator>().generators[0]
                    .particles
                    .is_empty());
                let child = |world: &World| {
                    let p = &world.resource::<ParticleSimulator>().generators[1].particles[0];
                    (p.age_frames, p.uv.y)
                };
                tick_world(&mut world, TICK / ROUTINE_FPS);
                let (age, uv) = child(&world);
                assert_eq!(age, 0.0);
                assert!((uv - offset).abs() < 1e-4, "{ordinary}: {uv}");
                tick_world(&mut world, TICK / ROUTINE_FPS);
                let (age, uv) = child(&world);
                assert_eq!(age, TICK);
                let scrolled = offset + CHILD_SCROLL * TICK;
                assert!((uv - scrolled).abs() < 1e-4, "{ordinary}: {uv}");
            }
        }
    }

    // A parent element with a velocity slot, scale, life and oscillation for the parent-copy
    // blocks to read.
    fn anchor_parent() -> LiveGenerator {
        let mut parent = live(def(60.0, 1.0, 0), 0.0);
        emit(&mut parent, 60.0);
        let p = &mut parent.particles[0];
        p.vel = Vec3::new(1.0, 2.0, 3.0);
        p.rel_vel = Vec3::new(0.5, 0.0, 0.0);
        p.rotation = Vec3::new(0.1, 0.2, 0.3);
        p.scale = Vec2::new(0.3, 0.4);
        p.scale_z = 0.5;
        p.age_frames = 10.0;
        p.osc = Some(Oscillation {
            amplitude: [0.7, 0.8, 0.9],
            heading: 1.25,
        });
        parent
    }

    fn anchored_child(parent: &LiveGenerator, cd: ParticleGeneratorDef) -> LiveGenerator {
        let mut child = live(cd, 0.0);
        child.anchor = Some(AnchorState::from_particle(
            parent,
            &parent.particles[0],
            child.vel_basis,
        ));
        emit(&mut child, 30.0);
        child
    }

    // sec2 0x48 copies the colour the parent's tracks have written, not its 0x16 colour, and the
    // copied alpha seeds the child's own alpha track (ROM/1/14.DAT mt_d: moji -> moj2 and moj3).
    #[test]
    fn parent_colour_copies_what_the_parents_tracks_wrote() {
        const HALF_LIFE: f32 = 5.0;
        let track = |points: Vec<(f32, f32)>| {
            Some(KeyFrameTrack {
                curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
                points,
            })
        };
        let clock = CelestialClock::default();
        let mut parent = live(def(2.0 * HALF_LIFE, 1.0, 0), 0.0);
        parent.def.init_color = [0.4, 0.3, 0.2, 0.0];
        parent.tracks.alpha = track(vec![(0.0, 0.0), (1.0, 0.8)]);
        parent.tracks.color[2] = track(vec![(0.0, 0.0), (1.0, 0.6)]);
        emit(&mut parent, 2.0 * HALF_LIFE);
        parent.particles[0].age_frames = HALF_LIFE;

        let mut cd = def(2.0 * HALF_LIFE, 1.0, 0);
        cd.init_color = [1.0, 1.0, 1.0, 0.0];
        let plain = anchored_child(&parent, cd);
        assert_eq!(
            particle_draw(&plain, &plain.particles[0], &clock).factor_alpha,
            0.0
        );

        cd.parent_color = true;
        let mut child = anchored_child(&parent, cd);
        let draw = particle_draw(&child, &child.particles[0], &clock);
        assert!((draw.factor_alpha - expected_factor_alpha(0.4)).abs() < 1e-6);
        assert!(draw.factor_rgb.distance(Vec3::new(0.4, 0.3, 0.4)) < 1e-6);

        child.tracks.alpha = track(vec![(0.0, 0.0), (1.0, 0.0)]);
        child.particles[0].age_frames = child.particles[0].life_frames / 2.0;
        let faded = particle_draw(&child, &child.particles[0], &clock).factor_alpha;
        assert!((faded - expected_factor_alpha(0.2)).abs() < 1e-6);
    }

    // sec2 0x17 follows 0x48 in every shipped generator that has both (ROM/350/46.DAT yve_
    // oya0 -> tb01, draw bounds 1E 28 00), so its draw adds to the copied colour.
    #[test]
    fn a_colour_draw_adds_to_the_copied_parent_colour() {
        const RED_BOUND: f32 = 30.0 / 255.0;
        let mut parent = anchor_parent();
        parent.particles[0].rgb = Vec3::new(0.4, 0.2, 0.6);
        let mut cd = def(60.0, 1.0, 0);
        cd.init_color = [0.0, 0.0, 0.0, 1.0];
        cd.parent_color = true;
        cd.color_variance = Some([RED_BOUND, 0.0, 0.0, 0.0]);
        let mut child = anchored_child(&parent, cd);
        for _ in 0..40 {
            emit(&mut child, 30.0);
        }
        let added = |p: &Particle| p.rgb - parent.particles[0].rgb;
        assert!(child.particles.iter().all(|p| {
            let add = added(p);
            (-1e-3..RED_BOUND).contains(&add.x) && add.y.abs() < 1e-3 && add.z.abs() < 1e-3
        }));
        assert!(child.particles.iter().any(|p| added(p).x > 1e-2));
    }

    // sec2 0x4A copies the parent's texture offset (ROM/0/99.DAT d_da/door/_45d/e2ke mnfs ->
    // mn1f). The child's scroll adds to it, and the opening segment of its track starts from it.
    #[test]
    fn a_child_starts_at_the_texture_offset_of_its_parent() {
        let mut parent = anchor_parent();
        parent.particles[0].uv = Vec2::new(0.25, 0.5);
        let mut cd = def(100.0, 1.0, 0);
        assert_eq!(anchored_child(&parent, cd).particles[0].uv, Vec2::ZERO);

        cd.parent_tex_coord = true;
        cd.uv_scroll = [0.01, 0.0];
        let mut child = live(cd, 0.0);
        child.anchor = Some(AnchorState::from_particle(
            &parent,
            &parent.particles[0],
            child.vel_basis,
        ));
        child.tracks.uv[1] = Some(KeyFrameTrack {
            curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
            points: vec![(0.0, 0.0), (1.0, 1.5)],
        });
        emit(&mut child, 100.0);
        child.stopped = true;
        assert_eq!(child.particles[0].uv, parent.particles[0].uv);
        advance_generator(&mut child, 50.0);
        let uv = child.particles[0].uv;
        assert!(uv.distance(Vec2::new(0.75, 1.0)) < 1e-4, "{uv}");
    }

    // sec2 0x46 replaces the 0x02 velocity with the anchor's unrotated velocity slot; a later 0x08
    // still adds to it (ROM9/3/73.DAT gl07 carries 0x46).
    #[test]
    fn parent_velocity_replaces_the_authored_velocity_and_later_blocks_add() {
        const MULTIPLIER: f32 = 2.0;
        const RELATIVE_SPEED: f32 = 3.0;
        let parent = anchor_parent();
        let mut cd = def(60.0, 1.0, 0);
        cd.init_velocity = [5.0, 5.0, 5.0];
        cd.parent_velocity = Some(MULTIPLIER);
        let replaced = anchored_child(&parent, cd);
        assert_eq!(
            replaced.particles[0].vel,
            parent.particles[0].vel * MULTIPLIER
        );

        cd.position_variance = Some(ffxi_dat::particle_gen::PositionVariance {
            radius_variance: 0.0,
            base_radius: 1.0,
            axis_scale: [1.0; 3],
            rotation_z: 0.0,
            rotation_y: 0.0,
            offsets_batched_element: false,
        });
        cd.relative_velocity = Some(RELATIVE_SPEED);
        let added = anchored_child(&parent, cd);
        let relative = added.particles[0].vel - parent.particles[0].vel * MULTIPLIER;
        assert!(
            (relative.length() - RELATIVE_SPEED).abs() < 1e-5,
            "{relative}"
        );
    }

    // sec2 0x79 adds the anchor's rotation and 0x7A its scale (ROM/337/59.DAT mx08 and
    // ROM/226/20.DAT kma3); 0x49 copies all three scale components.
    #[test]
    fn parent_rotate_add_scale_add_and_scale_copy_follow_the_anchor() {
        let parent = anchor_parent();
        let anchor = &parent.particles[0];
        let mut cd = def(60.0, 1.0, 0);
        cd.init_rotation = [0.5, 0.0, 0.0];
        cd.init_scale = [1.0, 2.0, 3.0];
        cd.parent_rotate_add = true;
        cd.parent_scale_add = true;
        let added = anchored_child(&parent, cd);
        let p = &added.particles[0];
        assert_eq!(p.rotation, Vec3::new(0.5, 0.0, 0.0) + anchor.rotation);
        assert_eq!(p.scale, Vec2::new(1.0, 2.0) + anchor.scale);
        assert_eq!(p.scale_z, 3.0 + anchor.scale_z);

        cd.parent_scale_add = false;
        cd.parent_scale = true;
        let copied = anchored_child(&parent, cd);
        assert_eq!(copied.particles[0].scale, anchor.scale);
        assert_eq!(copied.particles[0].scale_z, anchor.scale_z);
    }

    // sec2 0x98 copies the anchor's age and life, so the child dies with its parent, and the x
    // oscillation amplitude and heading (ROM4/0/21.DAT d_ri/effe/lake/ppp1). An endless parent has
    // no remaining life to copy.
    #[test]
    fn parent_life_copies_life_and_x_oscillation() {
        let mut parent = anchor_parent();
        let mut cd = def(30.0, 1.0, 0);
        cd.parent_life = true;
        let mut child = anchored_child(&parent, cd);
        let p = &child.particles[0];
        assert_eq!((p.age_frames, p.life_frames), (10.0, 60.0));
        let osc = p.osc.as_ref().expect("oscillation slot");
        assert_eq!(osc.amplitude, [0.7, 0.0, 0.0]);
        assert_eq!(osc.heading, 1.25);

        child.stopped = true;
        advance_generator(&mut child, 49.0);
        assert_eq!(child.particles.len(), 1);
        advance_generator(&mut child, 1.0);
        assert!(
            child.particles.is_empty(),
            "the child expires with its parent"
        );

        parent.particles[0].life_frames = f32::INFINITY;
        let endless = anchored_child(&parent, cd);
        assert_eq!(endless.particles[0].life_frames, 30.0);
        assert!(endless.particles[0].osc.is_none());
    }

    fn parent_and_child_world(
        mut pd: ParticleGeneratorDef,
        cd: ParticleGeneratorDef,
        origin: Option<RoutineOrigin>,
    ) -> World {
        pd.base_position = [0.0; 3];
        let mut parent = live(pd, f32::MAX);
        parent.origin_routine = origin;
        prime(&mut parent);
        parent.child_factories.push(child_factory_with(cd, false));
        let mut sim = ParticleSimulator::default();
        sim.generators.push(parent);
        let mut world = child_test_world(sim);
        tick_world(&mut world, ONE_FRAME_SECS); // the element and its child are born
        world.resource_mut::<ParticleSimulator>().generators[0].stopped = true;
        world
    }

    fn run_ticks(world: &mut World, ticks: usize) {
        for _ in 0..ticks {
            tick_world(world, ONE_FRAME_SECS);
        }
    }

    // A dead parent element releases its child generator: the child elements finish their own
    // life and no more are emitted, even for a continuous parent whose child had no window end.
    #[test]
    fn child_elements_outlive_the_parent_and_the_released_generator_emits_no_more() {
        let mut pd = def(10.0, 1.0e9, 0);
        pd.continuous = true;
        let mut world = parent_and_child_world(pd, def(30.0, 5.0, 0), None);
        run_ticks(&mut world, 12); // the parent element dies

        let child_state = |world: &World| {
            let child = &world.resource::<ParticleSimulator>().generators[1];
            (child.elements_emitted, child.particles.len(), child.parent)
        };
        assert!(world.resource::<ParticleSimulator>().generators[0]
            .particles
            .is_empty());
        let (emitted, live_elements, parent) = child_state(&world);
        assert!(live_elements > 0);
        assert_eq!(parent, None);
        run_ticks(&mut world, 8);
        let (later, still_live, _) = child_state(&world);
        assert_eq!(later, emitted, "a released child emits no more");
        assert_eq!(still_live, live_elements, "its elements live on");
        run_ticks(&mut world, 30);
        assert_eq!(child_state(&world).1, 0, "each ends at its own life");
    }

    // Op 0x01 bit 29 (ROM/338/71.DAT iro_/nul0): the dying element stays while its child elements
    // live, and they get no new ones.
    #[test]
    fn lingering_element_stays_until_its_child_elements_are_gone() {
        let mut pd = def(5.0, 1.0e9, 0);
        pd.linger_for_children = true;
        let mut world = parent_and_child_world(pd, def(20.0, 1.0e9, 0), None);
        run_ticks(&mut world, 10);
        {
            let sim = world.resource::<ParticleSimulator>();
            assert_eq!(sim.generators[0].particles.len(), 1);
            assert!(sim.generators[0].particles[0].lingering);
            assert_eq!(sim.generators[1].particles.len(), 1);
            assert!(sim.generators[1].stopped);
        }
        run_ticks(&mut world, 20);
        let sim = world.resource::<ParticleSimulator>();
        assert!(sim.generators[1].particles.is_empty());
        assert!(sim.generators[0].particles.is_empty());
    }

    // The reference updates a 0x44 child of an endless element only at creation: its remaining
    // life stays 0.
    #[test]
    fn child_of_an_endless_element_emits_only_its_creation_burst() {
        let mut world = parent_and_child_world(def(0.0, 30.0, 0), def(30.0, 5.0, 0), None);
        run_ticks(&mut world, 15);
        let sim = world.resource::<ParticleSimulator>();
        assert_eq!(sim.generators[0].particles.len(), 1);
        assert_eq!(sim.generators[1].elements_emitted, 1);
    }

    // Clearing an owner's routines takes the children its elements hold, and a zone change takes
    // every generator, released children included.
    #[test]
    fn owner_clear_and_zone_change_leave_no_child_generator() {
        let owner = Entity::from_raw_u32(7).unwrap();
        let origin = RoutineOrigin {
            owner,
            target: None,
            gen_id: *b"gn10",
            routine: *b"open",
        };
        let mut world =
            parent_and_child_world(def(60.0, 1.0e9, 0), def(30.0, 5.0, 0), Some(origin));
        world
            .resource_mut::<ParticleSimulator>()
            .clear_owner_routines(owner);
        tick_world(&mut world, ONE_FRAME_SECS);
        assert_eq!(world.resource::<ParticleSimulator>().generators.len(), 1);

        let mut world = parent_and_child_world(def(2.0, 1.0e9, 0), def(30.0, 5.0, 0), None);
        run_ticks(&mut world, 3);
        let mut sim = world.resource_mut::<ParticleSimulator>();
        assert_eq!(sim.drain_entities().len(), 2);
        assert!(sim.generators.is_empty());
    }

    // The weather transition fades a whole celestial set through its root generator. The
    // scale reaches child generators and changes the mesh key, so the baked alpha follows.
    #[test]
    fn generator_alpha_scale_reaches_children_and_rebuilds_the_mesh() {
        let root = Entity::from_raw_u32(1).unwrap();
        let other = Entity::from_raw_u32(2).unwrap();
        let mut parent = live(def(60.0, 1.0, 1), 60.0);
        parent.entity = root;
        let mut child = live(def(60.0, 1.0, 1), 60.0);
        child.parent = Some((0, 0));
        let mut unrelated = live(def(60.0, 1.0, 1), 60.0);
        unrelated.entity = other;
        let mut sim = ParticleSimulator {
            generators: vec![parent, child, unrelated],
            clock: CelestialClock::default(),
            camera_pos: None,
            camera_rot: None,
            voyage_frame: Mat4::IDENTITY,
            ground: None,
            event_stages: Default::default(),
            expired_elements: Vec::new(),
            ..Default::default()
        };
        advance(&mut sim.generators[0], 1.0);
        let clock = CelestialClock::default();
        let cam = CameraView {
            rot: Quat::IDENTITY,
            pos: Vec3::ZERO,
        };
        let g = &sim.generators[0];
        let full = drawn_alpha(&particle_draw(g, &g.particles[0], &clock), 1.0);
        let before = mesh_key(g, cam, &clock);

        sim.set_generator_alpha_scale(root, 0.5);
        let scales: Vec<f32> = sim.generators.iter().map(|g| g.alpha_scale).collect();
        assert_eq!(scales, [0.5, 0.5, 1.0]);

        let g = &sim.generators[0];
        let half = drawn_alpha(&particle_draw(g, &g.particles[0], &clock), 1.0);
        assert!((half - full * 0.5).abs() < 1e-6);
        assert!(needs_rebuild(&before, &mesh_key(g, cam, &clock)));
    }

    // The reference op 0x50 multiplies the alpha by the owner weather's weight; a generator
    // without it keeps full alpha through the fade.
    #[test]
    fn weather_weight_reaches_only_generators_with_the_weight_updater() {
        let root = Entity::from_raw_u32(1).unwrap();
        let mut weighted_def = def(60.0, 1.0, 1);
        weighted_def.weather_weighted = true;
        let mut parent = live(weighted_def, 60.0);
        parent.entity = root;
        let mut weighted_child = live(weighted_def, 60.0);
        weighted_child.parent = Some((0, 0));
        let mut plain_child = live(def(60.0, 1.0, 1), 60.0);
        plain_child.parent = Some((0, 0));
        let mut sim = ParticleSimulator {
            generators: vec![parent, weighted_child, plain_child],
            clock: CelestialClock::default(),
            camera_pos: None,
            camera_rot: None,
            voyage_frame: Mat4::IDENTITY,
            ground: None,
            event_stages: Default::default(),
            expired_elements: Vec::new(),
            ..Default::default()
        };
        sim.set_generator_weather_weight(root, 0.25);
        let scales: Vec<f32> = sim.generators.iter().map(|g| g.alpha_scale).collect();
        assert_eq!(scales, [0.25, 0.25, 1.0]);
    }

    // dwfc.5.12: the sec2 track flags word selects the sampler for every binding, and the
    // key-0 override applies in the opening segment in both modes.
    #[test]
    fn eased_track_flags_select_the_sampler_and_keep_the_key_zero_override() {
        const TRACK: [u8; 4] = *b"alpe";
        let mut assets = ActionAssets::default();
        assets.keyframes.insert(
            TRACK,
            KeyFrameTrack {
                curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
                points: vec![(0.0, 0.0), (1.0, 1.0)],
            },
        );
        let mut d = def(100.0, 1.0, 1);
        d.alpha_track = Some(TRACK);
        d.rotation_tracks = [Some(TRACK); 3];
        d.scale_x_track = Some(TRACK);
        d.color_r_track = Some(TRACK);
        d.tod_color_tracks[0] = Some(TRACK);
        d.tod_scale_tracks[0] = Some(TRACK);
        d.tod_scale_driven[0] = true;
        d.velocity_dampener_track = Some(TRACK);
        d.dampening_factor_applier = true;
        d.rotation_track_curves = [ffxi_dat::particle_gen::KeyFrameCurve::Eased; 3];
        d.scale_track_curves = [ffxi_dat::particle_gen::KeyFrameCurve::Eased; 3];
        d.alpha_track_curve = ffxi_dat::particle_gen::KeyFrameCurve::Eased;
        d.color_track_curves = [ffxi_dat::particle_gen::KeyFrameCurve::Eased; 3];
        d.tod_color_track_curves = [ffxi_dat::particle_gen::KeyFrameCurve::Eased;
            ffxi_dat::particle_gen::TOD_COLOR_CHANNELS];
        d.tod_scale_track_curves =
            [ffxi_dat::particle_gen::KeyFrameCurve::Eased; ffxi_dat::particle_gen::TOD_SCALE_AXES];
        d.velocity_dampener_curve = ffxi_dat::particle_gen::KeyFrameCurve::Eased;
        let tracks = GeneratorTracks::resolve(&d, *b"tdir", &assets, None);
        for curve in tracks.rotation.iter().flatten().map(|t| t.curve) {
            assert_eq!(curve, ffxi_dat::particle_gen::KeyFrameCurve::Eased);
        }
        for curve in [
            tracks.scale_x.as_ref().unwrap().curve,
            tracks.alpha.as_ref().unwrap().curve,
            tracks.color[0].as_ref().unwrap().curve,
            tracks.tod_color[0].as_ref().unwrap().curve,
            tracks.tod_scale[0].as_ref().unwrap().curve,
            tracks.dampening_factor.as_ref().unwrap().curve,
        ] {
            assert_eq!(curve, ffxi_dat::particle_gen::KeyFrameCurve::Eased);
        }

        let alpha = tracks.alpha.as_ref().unwrap();
        let seed = Some(0.4);
        for (progress, want) in [
            (0.0, 0.4),
            (0.25, 0.475),
            (0.5, 0.7),
            (0.75, 0.925),
            (1.0, 1.0),
        ] {
            assert!(
                (alpha.sample_from(progress, seed) - want).abs() < 1e-6,
                "eased p {progress}: want {want}"
            );
        }
        let mut linear_def = d;
        linear_def.alpha_track_curve = ffxi_dat::particle_gen::KeyFrameCurve::Linear;
        let linear = GeneratorTracks::resolve(&linear_def, *b"tdir", &assets, None);
        let alpha = linear.alpha.as_ref().unwrap();
        for (progress, want) in [(0.25, 0.55), (0.5, 0.7), (0.75, 0.85)] {
            assert!(
                (alpha.sample_from(progress, seed) - want).abs() < 1e-6,
                "linear p {progress}: want {want}"
            );
        }
    }

    // FFXiMain.dll (reference-november): sec2 0x2D stores the element's spawn alpha / 255 as
    // the slot base, and the sampler substitutes it for key 0 while sec3 0x1B writes
    // sample * 255 to the alpha byte. ROM/0/0 eisy `ke19` is (0, 0) -> (1, 0), so the ei31
    // cylinder rings fade linearly from their authored 0x80 to nothing over their life.
    #[test]
    fn real_dat_cylinder_rings_fade_from_their_spawn_alpha() {
        let Some(assets) = retail_global_effect_assets() else {
            return;
        };
        for name in [*b"ge12", *b"ge13", *b"ge14", *b"ge15", *b"ge16", *b"ge17"] {
            let def = *assets
                .particle_def(*b"eisy", &name)
                .expect("eisy ring generator");
            assert_eq!(def.alpha_track, Some(*b"ke19"));
            let g = live_scheduled(def, def.max_life_frames, &assets);
            let track = g.tracks.alpha.as_ref().expect("ke19 resolves");
            let seed = Some(def.init_color[3]);
            assert!((track.sample_from(0.0, seed) - 128.0 / 255.0).abs() < 1e-6);
            assert!((track.sample_from(0.5, seed) - 64.0 / 255.0).abs() < 1e-6);
            assert_eq!(track.sample_from(1.0, seed), 0.0);
        }
    }

    // sec3 0x1C/0x1D replace the element's texture offset with the armed track sample taken
    // modulo 2.0, after any 0x27/0x28 scroll, so the scroll cannot accumulate on that channel.
    #[test]
    fn uv_offset_track_replaces_the_offset_modulo_two() {
        let mut d = def(100.0, 1.0, 1);
        d.uv_scroll = [0.5, 0.5];
        let mut g = live(d, 0.0);
        g.tracks.uv[1] = Some(KeyFrameTrack {
            curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
            points: vec![(0.0, 0.0), (1.0, 3.0)],
        });
        emit(&mut g, 100.0);
        g.stopped = true;
        advance_generator(&mut g, 90.0);
        let uv = g.particles[0].uv;
        assert!((uv.y - 0.7).abs() < 1e-4, "2.7 wraps to 0.7, got {}", uv.y);
        assert_eq!(uv.x, 45.0, "the unarmed U channel keeps its scroll");
    }

    // Effect DAT 2922 `tele/ho00`, the Survival Guide departure motes: sec2 0x2F binds `hov0`
    // ((0, 0), (0, 0.4), (1, -0.2)) and sec3 0x1D arms it, so the texture V offset runs from
    // 0.4 to -0.2 over each element's life (docs/particle-uv-offset-track-20261214.json).
    #[test]
    fn real_dat_departure_motes_scroll_their_texture_down_the_life() {
        let Some(assets) = retail_assets(2922) else {
            return;
        };
        let def = *assets
            .particle_def(*b"tele", b"ho00")
            .expect("tele/ho00 generator");
        assert_eq!(def.uv_tracks, [None, Some(*b"hov0")]);
        let mut g = live_scheduled(def, def.max_life_frames, &assets);
        emit(&mut g, 100.0);
        g.stopped = true;
        advance_generator(&mut g, 1.0);
        assert!((g.particles[0].uv.y - 0.394).abs() < 1e-4);
        advance_generator(&mut g, 49.0);
        assert!((g.particles[0].uv.y - 0.1).abs() < 1e-4);
        assert_eq!(g.particles[0].uv.x, 0.0);
    }

    // Beaucedine Glacier (zone 111) weat/bliz `~1s2`, the camera-attached Blizzards veil
    // sheet, run through the weather emission, spread and drift rules from its shipped
    // generator. docs/particle-weather-sheet-population-observations-20261129.json records the
    // reference at this camera: about 24.5 elements alive, about 10 drawn per frame (logged
    // 10.2), drawn camera depth mean 19.0 and median 14.7, and 0.19 of the drawn elements
    // nearer than 5 units. The view faces game +X and pitches 20 degrees down, with the
    // reference projection scales 1.0814 and 1.8229. A sheet stronger or weaker than the
    // reference therefore cannot come from the element population while this holds.
    #[test]
    fn real_dat_blizzards_veil_population_matches_the_reference_draw_list() {
        const PROJECTION_X: f32 = 1.0814;
        const PROJECTION_Y: f32 = 1.8229;
        const PITCH_DEG: f32 = 20.0;
        // The reference steps elements by 2 frames per presented frame at 30 FPS.
        const FRAME_STEP: f32 = 2.0;
        const WARM_UP_FRAMES: usize = 600;
        const SAMPLED_FRAMES: usize = 5400;
        // The MMB quad spans -2..2 on both axes before the element scale.
        const QUAD_HALF_EXTENT: f32 = 2.0;
        const NEAR_DEPTH: f32 = 5.0;

        let file = ffxi_dat::zone_dat::effective_zone_dat_file_id(Some(111), None).unwrap();
        let Some(bytes) = kuluu_render_core::test_support::zone_dat(file) else {
            return;
        };
        let tree = ffxi_dat::chunk::walk_tree(&bytes);
        let weat = ffxi_dat::weather::find_weat_type(&tree, *b"bliz").expect("weat/bliz");
        let def = weat
            .children
            .iter()
            .find(|c| c.chunk.name == *b"~1s2")
            .and_then(|c| ParticleGeneratorDef::parse(c.chunk.data).ok().flatten())
            .expect("~1s2 generator");
        let (_schedulers, assets, _cameras) = crate::scheduler_runtime::parse_action_tree(weat);

        let mut g = live_scheduled(def, f32::MAX, &assets);
        g.camera_relative = true;
        g.weather_container = true;
        g.auto_run = true;
        g.draw_path = D3mDrawPath::Mmb;
        let mut sim = ParticleSimulator::default();
        sim.generators.push(g);
        let cam_pos = Vec3::ZERO;
        let cam_rot = Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2)
            * Quat::from_rotation_x(-PITCH_DEG.to_radians());
        let clock = CelestialClock::default();

        let (mut alive, mut drawn, mut depths) = (0usize, 0usize, Vec::new());
        for frame in 0..WARM_UP_FRAMES + SAMPLED_FRAMES {
            sim.set_camera_relative_origins(cam_pos, cam_rot);
            advance_generator(&mut sim.generators[0], FRAME_STEP);
            if frame < WARM_UP_FRAMES {
                continue;
            }
            let g = &sim.generators[0];
            alive += g.particles.len();
            for p in &g.particles {
                let draw = particle_draw(g, p, &clock);
                let view = cam_rot.inverse() * (draw.world - cam_pos);
                let depth = -view.z;
                let half = draw.scale * QUAD_HALF_EXTENT;
                let outside = depth <= 0.0
                    || (view.x - half.x) * PROJECTION_X > depth
                    || (view.x + half.x) * PROJECTION_X < -depth
                    || (view.y - half.y) * PROJECTION_Y > depth
                    || (view.y + half.y) * PROJECTION_Y < -depth;
                if !outside {
                    drawn += 1;
                    depths.push(depth);
                }
            }
        }
        let per_frame = |n: usize| n as f32 / SAMPLED_FRAMES as f32;
        depths.sort_by(f32::total_cmp);
        let depth_mean = depths.iter().sum::<f32>() / depths.len() as f32;
        let depth_median = depths[depths.len() / 2];
        let near = depths.iter().filter(|d| **d < NEAR_DEPTH).count() as f32 / depths.len() as f32;
        let summary = format!(
            "alive {:.1} drawn {:.1} depth mean {depth_mean:.1} median {depth_median:.1} near {near:.2}",
            per_frame(alive),
            per_frame(drawn)
        );
        assert!((22.0..=28.0).contains(&per_frame(alive)), "{summary}");
        assert!((8.5..=11.5).contains(&per_frame(drawn)), "{summary}");
        assert!((16.0..=22.0).contains(&depth_mean), "{summary}");
        assert!((12.5..=17.5).contains(&depth_median), "{summary}");
        assert!((0.13..=0.25).contains(&near), "{summary}");
    }

    // DAT 211 ships a keyframe named `snow` in both weat/snow and weat/bliz. The Blizzards veil
    // (`~1s2`) and flakes (`~1s1`) must fade by weat/bliz's own track, (0.225, 0.1), (0.5445,
    // 0.22), (1, 0). weat/snow's track peaks at 0.36 and has about twice the life-averaged
    // alpha.
    #[test]
    fn real_dat_blizzards_elements_fade_by_their_own_container_track() {
        let file = ffxi_dat::zone_dat::effective_zone_dat_file_id(Some(111), None).unwrap();
        let Some(bytes) = kuluu_render_core::test_support::zone_dat(file) else {
            return;
        };
        let tree = ffxi_dat::chunk::walk_tree(&bytes);
        let alpha_at = |tag: [u8; 4], name: [u8; 4], t: f32| {
            let weat = ffxi_dat::weather::find_weat_type(&tree, tag).expect("weat container");
            let def = weat
                .children
                .iter()
                .find(|c| c.chunk.name == name)
                .and_then(|c| ParticleGeneratorDef::parse(c.chunk.data).ok().flatten())
                .expect("generator");
            let (_schedulers, assets, _cameras) = crate::scheduler_runtime::parse_action_tree(weat);
            let g = live_scheduled(def, f32::MAX, &assets);
            let track = g.tracks.alpha.as_ref().expect("alpha track resolves");
            track.sample_from(t, Some(def.init_color[3]))
        };
        for name in [*b"~1s2", *b"~1s1"] {
            assert!((alpha_at(*b"bliz", name, 0.225) - 0.1).abs() < 1e-4);
            assert!((alpha_at(*b"bliz", name, 0.5445) - 0.22).abs() < 1e-4);
        }
        assert!((alpha_at(*b"snow", *b"~1sn", 0.225) - 0.36).abs() < 1e-4);
    }
}
