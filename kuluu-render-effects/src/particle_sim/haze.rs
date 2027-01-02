//! Emitting 0x22 `Distortion` generators: the zone heat haze over bonfires and lamp fires, the
//! world haze of a spell or ability (Aquaveil `enm6/g002`), and the camera-space haze that a
//! scheduler starts (gef2 `gds0`).
//!
//! A zone haze generator is an ordinary [`LiveGenerator`] with no mesh. It emits, ages and
//! expires its elements like any other zone generator, so the particle census counts them.
//! Each frame [`project_zone_haze_fields`] writes one [`LiveField`] per live element into
//! [`ActiveDistortion`]. The distortion pass then draws those fields as it draws spell haze.
//!
//! A 0x22 child that an element binds by sec2 0x44 runs the same way, once per parent element. The
//! water ring `i900` binds `ai90`: base 0.2 below the ring, 0.15 of random spread, sinking 0.004 a
//! frame for 70 frames, and one element every 30 frames of the ring's 90-frame life. The reference
//! census holds 14.3 `ai90` for 5.9 `i900` elements, which is that rate
//! (`docs/mounted-camera-riverne-water-newborn-paired-check-implement-084c-w655-20261226.json`).
//!
//! An element's field alpha is the element's own alpha: the authored base or alpha track, times
//! the time-of-day alpha track (sec2 0x63, armed by sec3 0x3F). West Ronfaure's bonfire haze
//! binds the `kota` track, so it shows only at night.

use bevy::platform::time::Instant;
use bevy::prelude::*;

use ffxi_dat::particle_gen::DistortionGeneratorDef;

use super::{
    empty_mesh, particle_draw, particle_orientation, particle_world, routine_emit_window,
    start_routine_auto_run, ActorAttach, AttachFrame, ChildDraw, ChildFactory, ChildPayload,
    ChildPlacement, ChunkLabel, D3mDrawPath, GeneratorTracks, LiveGenerator, ParticleSimulator,
    RoutineOrigin, RoutineScope, SpriteTemplate, ZoneGeneratorOptions, WORLD_PARTICLE_VEL_BASIS,
};
use crate::scheduler_runtime::{ActionAssets, ROUTINE_FPS};
use kuluu_render_core::components::InGameEntity;
use kuluu_render_gfx::distortion_pass::{
    ActiveDistortion, EffectHandle, LiveField, FOOTPRINT_LOCAL,
};

/// The entity of a haze generator. It carries no material and stays hidden.
pub(super) fn spawn_hidden_entity(commands: &mut Commands, mesh: &Handle<Mesh>) -> Entity {
    commands
        .spawn((
            InGameEntity,
            Mesh3d(mesh.clone()),
            Transform::IDENTITY,
            Visibility::Hidden,
        ))
        .id()
}

/// The binding of the 0x22 child generator `label`. Its elements take the authored base, spread,
/// velocity and period like the elements of any other child.
pub(super) fn child_factory(
    dist: &DistortionGeneratorDef,
    tier: &ActionAssets,
    global: Option<&ActionAssets>,
    label: ChunkLabel,
) -> ChildFactory {
    let def = dist.generator_view;
    ChildFactory {
        name: label.name,
        on_expiry: false,
        placement: ChildPlacement::Generator,
        payload: ChildPayload::Draw(Box::new(ChildDraw {
            label,
            def,
            template: empty_template(),
            sprite_frames: Vec::new(),
            mat: Handle::default(),
            // No mesh draws. This path keeps the element alpha unpromoted in `particle_draw`.
            draw_path: D3mDrawPath::Mmb,
            tracks: GeneratorTracks::resolve(&def, label.directory, tier, global),
            links: Vec::new(),
            haze_offset: Some(dist.haze_offset),
        })),
        children: Vec::new(),
    }
}

/// Starts one auto-run 0x22 generator of the zone DAT at `origin` (Bevy world space).
///
/// The returned entity carries no material and stays hidden: it only gives the generator the
/// lifetime the zone set owns. Despawning it ends the generator and, one frame later, its fields.
pub fn spawn_zone_haze_generator(
    dist: &DistortionGeneratorDef,
    assets: &ActionAssets,
    global: Option<&ActionAssets>,
    origin: Vec3,
    opts: ZoneGeneratorOptions,
    meshes: &mut Assets<Mesh>,
    sim: &mut ParticleSimulator,
    commands: &mut Commands,
) -> Entity {
    let mesh = meshes.add(empty_mesh());
    let entity = spawn_hidden_entity(commands, &mesh);
    let tracks = GeneratorTracks::resolve(&dist.generator_view, opts.directory, assets, global);
    sim.generators
        .push(haze_generator(dist, tracks, mesh, entity, origin, &opts));
    entity
}

/// The live generator for `dist`, which emits and ages its elements like any zone generator.
fn haze_generator(
    dist: &DistortionGeneratorDef,
    tracks: GeneratorTracks,
    mesh: Handle<Mesh>,
    entity: Entity,
    origin: Vec3,
    opts: &ZoneGeneratorOptions,
) -> LiveGenerator {
    let def = dist.generator_view;
    let camera_gated =
        def.emit_cull.is_some() || (def.emit_view_box.is_some() && !opts.camera_relative);
    LiveGenerator {
        auto_run: true,
        camera_relative: opts.camera_relative,
        emit_culled: camera_gated,
        awaits_camera_test: camera_gated,
        haze_offset: Some(dist.haze_offset),
        chunk_label: opts.name.map(|name| ChunkLabel {
            directory: opts.directory,
            name,
        }),
        ..LiveGenerator::new(
            def,
            tracks,
            empty_template(),
            Vec::new(),
            // No mesh draws. This path keeps the element alpha unpromoted in `particle_draw`.
            D3mDrawPath::Mmb,
            mesh,
            entity,
            origin,
        )
    }
}

/// The live generator for a scheduler-started 0x22 generator whose elements live in camera
/// space (`ParticleGeneratorDef::element_projection`). It emits on its authored period, and
/// each element keeps its base and 0x1F ring offset in view space while the camera moves. DAT +y
/// draws below the centre, as for a camera-space mesh
/// (`docs/camera-space-haze-basis-observations-implement-084c-w712-20261226.json`).
pub(super) fn camera_space_haze_generator(
    dist: &DistortionGeneratorDef,
    tracks: GeneratorTracks,
    mesh: Handle<Mesh>,
    entity: Entity,
) -> LiveGenerator {
    let def = dist.generator_view;
    LiveGenerator {
        camera_space: true,
        vel_basis: WORLD_PARTICLE_VEL_BASIS,
        setup_position: Vec3::from_array(def.base_position),
        haze_offset: Some(dist.haze_offset),
        ..LiveGenerator::new(
            def,
            tracks,
            empty_template(),
            Vec::new(),
            D3mDrawPath::Mmb,
            mesh,
            entity,
            Vec3::ZERO,
        )
    }
}

/// The view depth at which the reference draws every camera-space element. The census depth
/// (gds0 0.12, g101 0.11) is only the element's own position: the draw matrix lands at 0.20 with
/// x, y and scale grown by the same ratio (`docs/camera-space-distortion-observations-20261220.json`).
const CAMERA_SPACE_DRAW_DEPTH: f32 = 0.20;

/// Makes `g` a camera-space mesh generator: its elements keep their base and ring offset in view
/// space (`ParticleGeneratorDef::element_projection`), and the attach frame places nothing.
/// The mesh and its position draw with DAT +y below the centre, so a glyph quad reads upright
/// (`docs/camera-space-mesh-basis-observations-implement-084c-w712-20261226.json`).
pub(super) fn place_in_camera_space(g: &mut LiveGenerator) {
    g.camera_space = true;
    g.vel_basis = WORLD_PARTICLE_VEL_BASIS;
    g.origin = Vec3::ZERO;
    g.actor_local = false;
}

/// The factor that stretches a camera-space mesh element's x and y so the scene projection puts
/// it where the element projection (cot 350/192) would. `None` keeps the element projection.
pub(super) fn mesh_view_scale(scene_cot: Option<f32>) -> f32 {
    scene_cot.map_or(1.0, |cot| {
        kuluu_render_gfx::distortion_pass::ELEMENT_PROJECTION_COT_HALF_FOV / cot
    })
}

/// Where a camera-space mesh vertex draws: its view point with x and y re-projected for the scene
/// camera, then moved to the draw depth. `element_z` is the element's own view z.
pub(super) fn mesh_view_point(element_z: f32, view: Vec3, xy_scale: f32) -> Vec3 {
    let grow = if element_z.abs() > 1e-4 {
        CAMERA_SPACE_DRAW_DEPTH / element_z.abs()
    } else {
        1.0
    };
    Vec3::new(view.x * xy_scale, view.y * xy_scale, view.z) * grow
}

/// The scheduler stage that starts a haze generator.
#[derive(Clone, Copy)]
pub(super) struct HazeStage {
    /// The directory that holds the def.
    pub directory: [u8; 4],
    /// Names the generator as `(owner, gen_id)`, so the routine's stop and dampen stages reach it.
    pub origin: RoutineOrigin,
    /// See [`LiveGenerator::scope`].
    pub scope: RoutineScope,
    /// See [`LiveGenerator::stage_target`].
    pub stage_target: Option<Entity>,
    pub duration: u16,
    /// The starting message id.
    pub message: usize,
}

/// Starts the camera-space haze generator that `stage` names.
pub(super) fn start_camera_space_haze(
    dist: &DistortionGeneratorDef,
    tracks: GeneratorTracks,
    stage: HazeStage,
    meshes: &mut Assets<Mesh>,
    sim: &mut ParticleSimulator,
    commands: &mut Commands,
) {
    let mesh = meshes.add(empty_mesh());
    let entity = spawn_hidden_entity(commands, &mesh);
    let mut generator = LiveGenerator {
        emit_window_frames: routine_emit_window(&dist.generator_view, stage.duration),
        origin_routine: Some(stage.origin),
        scope: Some(stage.scope),
        stage_target: stage.stage_target,
        def_directory: stage.directory,
        start_stage: Some(stage.message),
        ..camera_space_haze_generator(dist, tracks, mesh, entity)
    };
    if dist.generator_view.auto_run {
        let origin = stage.origin;
        start_routine_auto_run(sim, &mut generator, origin.owner, origin.gen_id);
    }
    sim.generators.push(generator);
}

/// Starts the world-space haze generator that `stage` names, placed in its attach `frame`.
///
/// The generator emits and ages elements like a particle generator, and each live element
/// draws its own fan ([`project_zone_haze_fields`]). The reference draws one fan and one copy
/// per element: 6 to 9 for a self-cast Aquaveil, whose `g002` emits every 4 frames for a
/// 45-frame life (`docs/screen-distortion-paired-observations-20261221.json`).
pub(super) fn start_world_haze(
    dist: &DistortionGeneratorDef,
    tracks: GeneratorTracks,
    stage: HazeStage,
    frame: &AttachFrame,
    meshes: &mut Assets<Mesh>,
    sim: &mut ParticleSimulator,
    commands: &mut Commands,
) {
    let def = dist.generator_view;
    let mesh = meshes.add(empty_mesh());
    let entity = spawn_hidden_entity(commands, &mesh);
    let mut generator = LiveGenerator {
        emit_window_frames: routine_emit_window(&def, stage.duration),
        origin_routine: Some(stage.origin),
        scope: Some(stage.scope),
        stage_target: stage.stage_target,
        def_directory: stage.directory,
        start_stage: Some(stage.message),
        setup_position: Vec3::from_array(def.base_position),
        orientation: particle_orientation(&def),
        haze_offset: Some(dist.haze_offset),
        ..LiveGenerator::new(
            def,
            tracks,
            empty_template(),
            Vec::new(),
            D3mDrawPath::Mmb,
            mesh,
            entity,
            frame.translation,
        )
    };
    generator.place_in(frame);
    if def.auto_run {
        let origin = stage.origin;
        start_routine_auto_run(sim, &mut generator, origin.owner, origin.gen_id);
    }
    sim.generators.push(generator);
}

/// The actor whose model starts one of its own haze generators.
pub(super) struct ActorHaze {
    pub name: [u8; 4],
    /// The directory that holds the def.
    pub def_dir: [u8; 4],
    /// Carries the actor's pose frame. The generator's entity becomes its child.
    pub actor_root: Entity,
    /// The entity that stop and dampen stages name.
    pub owner: Entity,
}

/// Starts one auto-run 0x22 generator of an actor's model DAT. It follows the actor's attach
/// point and emits until a stop stage, suspension or the actor's despawn, like the actor's
/// auto-run particle generators.
pub(super) fn start_actor_haze(
    dist: &DistortionGeneratorDef,
    tracks: GeneratorTracks,
    actor: ActorHaze,
    meshes: &mut Assets<Mesh>,
    sim: &mut ParticleSimulator,
    commands: &mut Commands,
) {
    let def = dist.generator_view;
    let mesh = meshes.add(empty_mesh());
    let entity = commands
        .spawn((
            InGameEntity,
            Mesh3d(mesh.clone()),
            Transform::IDENTITY,
            Visibility::Hidden,
            ChildOf(actor.actor_root),
        ))
        .id();
    let setup = Vec3::from_array(def.base_position);
    let attached = def.attach_mode != ffxi_dat::particle_gen::attach_mode::UNATTACHED;
    let (origin, setup_position) = if attached {
        (Vec3::ZERO, setup)
    } else {
        (setup, Vec3::ZERO)
    };
    sim.generators.push(LiveGenerator {
        auto_run: true,
        auto_owner: Some((actor.owner, actor.name)),
        def_directory: actor.def_dir,
        orientation: particle_orientation(&def),
        actor_local: true,
        vel_basis: Vec3::ONE,
        setup_position,
        actor_attach: attached.then_some(ActorAttach {
            owner: actor.owner,
            posed: false,
        }),
        haze_offset: Some(dist.haze_offset),
        ..LiveGenerator::new(
            def,
            tracks,
            empty_template(),
            Vec::new(),
            D3mDrawPath::Mmb,
            mesh,
            entity,
            origin,
        )
    });
}

fn empty_template() -> SpriteTemplate {
    SpriteTemplate {
        positions: Vec::new(),
        uvs: Vec::new(),
        indices: Vec::new(),
        colors: Vec::new(),
        normals: Vec::new(),
        parts: Vec::new(),
    }
}

/// The fan's center vertex colour: the element's colour as the D3DCOLOR bytes the reference
/// uploads.
fn haze_center_rgb(factor_rgb: Vec3) -> Vec3 {
    let byte = |c: f32| (c.clamp(0.0, 1.0) * f32::from(u8::MAX)).floor() / f32::from(u8::MAX);
    Vec3::new(byte(factor_rgb.x), byte(factor_rgb.y), byte(factor_rgb.z))
}

/// The haze field one live element draws this frame, or `None` when it would draw nothing.
///
/// The footprint is the built-in unit diamond at the element's current scale and z rotation. The alpha is
/// the element's own byte/255 value, not doubled: the reference fan stage multiplies the vertex
/// alpha by a 0x80 texture factor and then by 4, so a 0x80 centre alpha already saturates
/// (`docs/effects-haze-strength-reanalysis-impl-haze-w52-20261206.json`).
/// An element at zero alpha (bonfire haze by day) arms no field, so the pass takes no frame copy
/// for it.
fn element_field(
    g: &LiveGenerator,
    p: &super::Particle,
    clock: &super::CelestialClock,
    haze_offset: f32,
    now: Instant,
) -> Option<LiveField> {
    let draw = particle_draw(g, p, clock);
    let half_extent = Vec2::new(
        draw.scale.x.abs() * FOOTPRINT_LOCAL[3][0].abs(),
        draw.scale.y.abs() * FOOTPRINT_LOCAL[4][1].abs(),
    );
    if half_extent.x == 0.0 || half_extent.y == 0.0 {
        return None;
    }
    let alpha = super::drawn_alpha(&draw, 1.0).max(0.0);
    if (alpha * f32::from(u8::MAX)) < 1.0 {
        return None;
    }
    let age = std::time::Duration::from_secs_f32((p.age_frames / ROUTINE_FPS).max(0.0));
    Some(LiveField {
        center: particle_world(g, p),
        half_extent,
        roll: p.rotation.z,
        haze_offset: g.tracks.haze_offset.at(p, haze_offset),
        started_at: now.checked_sub(age).unwrap_or(now),
        duration_secs: p.life_frames / ROUTINE_FPS,
        // A flat track holds this frame's element alpha; the next frame writes a new field.
        envelope: Some(ffxi_dat::particle_gen::KeyFrameTrack {
            curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
            points: vec![(0.0, alpha), (1.0, alpha)],
        }),
        follow: None,
        owned_by: Some(EffectHandle {
            owner: g.entity,
            generator: g
                .chunk_label
                .map(|c| c.name)
                .or(g.origin_routine.map(|o| o.gen_id))
                .or(g.auto_owner.map(|(_, name)| name))
                .or(g.child_label.map(|c| c.name))
                .unwrap_or([0; 4]),
        }),
        camera_space: g.camera_space,
        center_rgb: haze_center_rgb(draw.factor_rgb),
    })
}

impl ParticleSimulator {
    /// The entities of the live haze generators.
    fn haze_owners(&self) -> Vec<Entity> {
        self.generators
            .iter()
            .filter(|g| g.haze_offset.is_some())
            .map(|g| g.entity)
            .collect()
    }

    /// One field for every visible live element of every haze generator.
    fn haze_fields(&self, now: Instant) -> Vec<LiveField> {
        let clock = self.clock;
        self.generators
            .iter()
            .filter_map(|g| g.haze_offset.map(|offset| (g, offset)))
            .flat_map(|(g, offset)| {
                g.drawn_elements()
                    .iter()
                    .filter_map(move |p| element_field(g, p, &clock, offset, now))
            })
            .collect()
    }
}

/// Replaces last frame's haze fields with this frame's.
///
/// `owners` remembers last frame's generator entities. A zone change despawns them, and the
/// simulator drops their generators, so their fields go here on the next frame.
fn replace_haze_fields(
    sim: &ParticleSimulator,
    distortion: &mut ActiveDistortion,
    owners: &mut Vec<Entity>,
    now: Instant,
) {
    let current = sim.haze_owners();
    if owners.is_empty() && current.is_empty() {
        return;
    }
    distortion.fields.retain(|f| {
        !f.owned_by
            .is_some_and(|h| owners.contains(&h.owner) || current.contains(&h.owner))
    });
    distortion.fields.extend(sim.haze_fields(now));
    *owners = current;
}

/// Runs after `sync_particle_meshes`, which reaps the generators of despawned zone entities.
/// Without the distortion pass there is nothing to write into, and the generators still run.
pub fn project_zone_haze_fields(
    sim: Res<ParticleSimulator>,
    distortion: Option<ResMut<ActiveDistortion>>,
    mut owners: Local<Vec<Entity>>,
) {
    let Some(mut distortion) = distortion else {
        return;
    };
    replace_haze_fields(&sim, &mut distortion, &mut owners, Instant::now());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::particle_sim::{expected_factor_alpha, CelestialClock};
    use ffxi_dat::particle_gen::{KeyFrameTrack, ParticleGeneratorDef};

    /// West Ronfaure's `kota` alpha track (DAT 200): full from 21:18 to 04:22, zero by day.
    fn kota() -> KeyFrameTrack {
        KeyFrameTrack {
            curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
            points: vec![
                (0.0, 1.0),
                (0.1823, 1.0),
                (0.187, 0.0),
                (0.876, 0.0),
                (0.8875, 1.0),
                (1.0, 1.0),
            ],
        }
    }

    const NIGHT: f32 = 22.0 / 24.0;
    const NOON: f32 = 0.5;

    /// An authored 0x80 as byte/255, rounded to three places.
    const AUTHORED_ALPHA: f32 = 0.502;

    fn haze_def() -> DistortionGeneratorDef {
        let mut view = ParticleGeneratorDef {
            auto_run: true,
            frames_per_emission: 20.0,
            max_life_frames: 20.0,
            init_scale: [1.7, 2.0, 2.0],
            mesh_id: *b"dist",
            ..Default::default()
        };
        view.init_color = [AUTHORED_ALPHA; 4];
        view.tod_color_driven[3] = true;
        DistortionGeneratorDef {
            auto_run: true,
            frames_per_emission: 20.0,
            max_life_frames: 20.0,
            haze_offset: 0.02,
            generator_view: view,
            ..Default::default()
        }
    }

    fn haze_sim(entity: Entity, origin: Vec3, day_fraction: f32) -> ParticleSimulator {
        haze_sim_of(haze_def(), entity, origin, day_fraction)
    }

    fn haze_sim_of(
        dist: DistortionGeneratorDef,
        entity: Entity,
        origin: Vec3,
        day_fraction: f32,
    ) -> ParticleSimulator {
        let opts = ZoneGeneratorOptions {
            directory: *b"taki",
            name: Some(*b"dis1"),
            ..Default::default()
        };
        let tracks = GeneratorTracks::default();
        let mut g = haze_generator(&dist, tracks, Handle::default(), entity, origin, &opts);
        g.tracks.tod_color[3] = Some(kota());
        let mut sim = ParticleSimulator {
            generators: vec![g],
            ..Default::default()
        };
        sim.set_celestial_clock(CelestialClock {
            day_fraction,
            ..Default::default()
        });
        sim
    }

    /// `distortion.wesl`'s coverage at the fan center: 4 x vertex alpha x the 0x80 factor.
    fn coverage(f: &LiveField) -> f32 {
        let max = f32::from(u8::MAX);
        (4.0 * f32::from(f.alpha_byte(f.started_at)) / max * 128.0 / max).min(1.0)
    }

    /// The vertex alpha byte that this feature set draws for an authored alpha.
    fn drawn_byte(authored: f32) -> u8 {
        (expected_factor_alpha(authored) * f32::from(u8::MAX)) as u8
    }

    fn step(sim: &mut ParticleSimulator, frames: f32) {
        for g in &mut sim.generators {
            super::super::advance_generator(g, frames);
        }
    }

    #[test]
    fn night_bonfire_haze_arms_one_full_field_at_the_generator() {
        let origin = Vec3::new(-293.47, 39.77, -137.4);
        let mut sim = haze_sim(Entity::from_raw_u32(7).unwrap(), origin, NIGHT);
        step(&mut sim, 1.0);
        let fields = sim.haze_fields(Instant::now());
        assert_eq!(fields.len(), 1, "one element, one field");
        let f = &fields[0];
        assert!(f.center.distance(origin) < 1e-4, "{:?}", f.center);
        assert_eq!(f.half_extent, Vec2::new(1.7, 2.0));
        assert_eq!(f.haze_offset, 0.02);
        assert_eq!(
            f.alpha_byte(f.started_at),
            drawn_byte(AUTHORED_ALPHA),
            "authored 0x80"
        );
        assert_eq!(coverage(f), 1.0, "0x80 saturates the fan stage");
        assert!(f.follow.is_none());
    }

    #[test]
    fn haze_coverage_follows_the_undoubled_element_alpha() {
        for (alpha, want) in [(48_u8, 0.378), (127, 1.0)] {
            let authored = f32::from(alpha) / f32::from(u8::MAX);
            let mut dist = haze_def();
            dist.generator_view.init_color[3] = authored;
            dist.generator_view.tod_color_driven[3] = false;
            let mut sim = haze_sim_of(dist, Entity::from_raw_u32(7).unwrap(), Vec3::ZERO, NIGHT);
            step(&mut sim, 1.0);
            let field = &sim.haze_fields(Instant::now())[0];
            // At the field's start: a later sample of the flat envelope can truncate one byte low.
            assert_eq!(field.alpha_byte(field.started_at), drawn_byte(authored));
            let got = coverage(field);
            let want = expected_factor_alpha(want);
            assert!((got - want).abs() < 0.005, "alpha {alpha}: coverage {got}");
        }
    }

    #[test]
    fn bonfire_haze_arms_nothing_by_day_but_its_elements_still_live() {
        let mut sim = haze_sim(Entity::from_raw_u32(7).unwrap(), Vec3::ZERO, NOON);
        step(&mut sim, 1.0);
        assert!(sim.haze_fields(Instant::now()).is_empty());
        let row = &sim.generator_census(Some(*b"taki"))[0];
        assert_eq!(row.kind, crate::particle_sim::GeneratorKind::Zone);
        assert_eq!((row.directory, row.id), (*b"taki", *b"dis1"));
        assert_eq!(row.live_particles, 1, "the census counts the haze element");
    }

    #[test]
    fn haze_fades_with_the_time_of_day_track() {
        // 21:10 sits inside the kota fade-in from 21:01 to 21:18.
        let mut sim = haze_sim(Entity::from_raw_u32(7).unwrap(), Vec3::ZERO, 21.1667 / 24.0);
        step(&mut sim, 1.0);
        let byte = sim.haze_fields(Instant::now())[0].alpha_byte(Instant::now());
        assert!(byte > 0 && byte < 0x80, "{byte}");
    }

    #[test]
    fn haze_elements_turn_over_with_the_authored_period_and_life() {
        let mut sim = haze_sim(Entity::from_raw_u32(7).unwrap(), Vec3::ZERO, NIGHT);
        for _ in 0..200 {
            step(&mut sim, 1.0);
            assert!(sim.generators[0].particles.len() <= 2);
        }
        assert_eq!(
            sim.haze_fields(Instant::now()).len(),
            sim.generators[0].particles.len()
        );
    }

    #[test]
    fn projection_replaces_zone_fields_and_keeps_spell_fields() {
        let zone = Entity::from_raw_u32(7).unwrap();
        let caster = Entity::from_raw_u32(9).unwrap();
        let mut sim = haze_sim(zone, Vec3::ZERO, NIGHT);
        step(&mut sim, 1.0);
        let mut distortion = ActiveDistortion::default();
        let spell = LiveField {
            center_rgb: Vec3::splat(kuluu_render_gfx::distortion_pass::FAN_RIM_VERTEX_RGB),
            owned_by: Some(EffectHandle {
                owner: caster,
                generator: *b"g142",
            }),
            ..sim.haze_fields(Instant::now())[0].clone()
        };
        distortion.push(spell);
        let mut owners = Vec::new();
        for _ in 0..3 {
            replace_haze_fields(&sim, &mut distortion, &mut owners, Instant::now());
        }
        let owned: Vec<Entity> = distortion
            .fields
            .iter()
            .filter_map(|f| f.owned_by.map(|h| h.owner))
            .collect();
        assert_eq!(owned, [caster, zone], "one zone field, not three");

        // A zone change drops the generator; its field goes on the next projection.
        sim.generators.clear();
        replace_haze_fields(&sim, &mut distortion, &mut owners, Instant::now());
        assert_eq!(distortion.fields.len(), 1);
        assert_eq!(distortion.fields[0].owned_by.map(|h| h.owner), Some(caster));
        assert!(owners.is_empty());
    }

    #[test]
    fn negative_life_haze_ends_each_element_on_its_first_update() {
        // North Gustaberg bonfire 1 haze (`f_gu/mode/taki/dis1`, life -32748) ends each element
        // on its first update: an element is live for one tick and never accumulates.
        let mut dist = haze_def();
        dist.max_life_frames = -32748.0;
        dist.generator_view.max_life_frames = -32748.0;
        let mut sim = haze_sim_of(dist, Entity::from_raw_u32(7).unwrap(), Vec3::ZERO, NIGHT);
        let mut live_samples = 0;
        for _ in 0..200 {
            step(&mut sim, 1.0);
            let row = &sim.generator_census(Some(*b"taki"))[0];
            assert_eq!((row.instances, row.emitting), (1, 1));
            assert!(row.live_particles <= 1, "elements never accumulate");
            live_samples += row.live_particles;
        }
        assert_eq!(
            live_samples, 11,
            "the primed first burst at tick 1 and one element per 20-frame emission period"
        );
    }

    /// Starts West Ronfaure's bonfire 1 haze (`taki/dis1`) from DAT 200 as the zone does, with the
    /// camera inside its 20-yalm emit band, and runs it 60 frames at `day_fraction`.
    fn west_ronfaure_dis1(day_fraction: f32) -> Option<(ParticleSimulator, Vec3)> {
        let bytes = kuluu_render_core::test_support::zone_dat(200)?;
        let (_, assets, _) = crate::scheduler_runtime::parse_action_bytes(&bytes);
        let haze = crate::zone_particles::zone_haze_defs(&bytes);
        let dis1 = haze
            .iter()
            .find(|h| (h.directory, h.name) == (*b"taki", *b"dis1"))
            .expect("taki/dis1");
        let bp = dis1.def.base_position;
        let origin = kuluu_render_actors::scene::mzb_to_bevy(kuluu_snapshot::Vec3 {
            x: bp[0],
            y: bp[1],
            z: bp[2],
        });
        let mut world = World::new();
        let mut queue = bevy::ecs::world::CommandQueue::default();
        let mut meshes = Assets::<Mesh>::default();
        let mut sim = ParticleSimulator::default();
        let opts = ZoneGeneratorOptions {
            directory: dis1.directory,
            name: Some(dis1.name),
            ..Default::default()
        };
        let mut commands = Commands::new(&mut queue, &world);
        spawn_zone_haze_generator(
            &dis1.def,
            &assets,
            None,
            origin,
            opts,
            &mut meshes,
            &mut sim,
            &mut commands,
        );
        queue.apply(&mut world);
        // `sync_particle_meshes` clears this once the camera is inside the band.
        sim.generators[0].emit_culled = false;
        sim.set_celestial_clock(CelestialClock {
            day_fraction,
            ..Default::default()
        });
        for _ in 0..60 {
            step(&mut sim, 1.0);
        }
        Some((sim, origin))
    }

    #[test]
    fn real_dat_west_ronfaure_bonfire_haze_shows_only_at_night() {
        let Some((night, origin)) = west_ronfaure_dis1(NIGHT) else {
            return;
        };
        let fields = night.haze_fields(Instant::now());
        assert_eq!(fields.len(), 1, "one element per 20-frame life");
        let f = &fields[0];
        assert!(
            f.center.distance(origin) < 0.5,
            "{:?} vs {origin:?}",
            f.center
        );
        assert_eq!(f.half_extent, Vec2::new(1.7, 2.0));
        assert!((f.haze_offset - 0.02).abs() < 1e-6);
        // 0x80, times a kota key a few ulps under 1.
        assert!(f.alpha_byte(Instant::now()) >= 0x80 - 1);
        assert_eq!(night.generator_census(Some(*b"dis1"))[0].live_particles, 1);

        let (noon, _) = west_ronfaure_dis1(NOON).expect("same DAT");
        assert!(
            noon.haze_fields(Instant::now()).is_empty(),
            "kota is 0 by day"
        );
        assert_eq!(noon.generator_census(Some(*b"dis1"))[0].live_particles, 1);
    }

    /// A gef2 `gds0`-shaped def: camera-space base (0, 0.02, 0.12), a stepped 0x1F ring, an
    /// element every 9 frames that lives 90.
    fn camera_haze_def() -> DistortionGeneratorDef {
        let ring = ffxi_dat::particle_gen::SphericalPositionVarianceFull {
            radius_variance: 0.0,
            base_radius: 0.05,
            axis_scale: [1.0, 1.0, 1.0],
            // gds0's outer rotation, which turns the ring into the view plane.
            rotation_z: std::f32::consts::FRAC_PI_2,
            rotation_y: std::f32::consts::FRAC_PI_2,
            tilt: 0.0,
            tilt_variance: 0.0,
            camera_oriented: false,
            azimuth_steps: 6,
        };
        let view = ParticleGeneratorDef {
            auto_run: true,
            frames_per_emission: 9.0,
            max_life_frames: 90.0,
            init_scale: [0.036, 0.036, 1.0],
            init_color: [0.502; 4],
            base_position: [0.0, 0.02, 0.12],
            spherical_full: Some(ring),
            element_projection: true,
            follow_camera: true,
            ..Default::default()
        };
        DistortionGeneratorDef {
            auto_run: true,
            frames_per_emission: 9.0,
            max_life_frames: 90.0,
            haze_offset: 0.02,
            generator_view: view,
            ..Default::default()
        }
    }

    fn camera_haze_sim(dist: &DistortionGeneratorDef) -> ParticleSimulator {
        let mut world = World::new();
        let mut queue = bevy::ecs::world::CommandQueue::default();
        let mut meshes = Assets::<Mesh>::default();
        let mut sim = ParticleSimulator::default();
        let mut commands = Commands::new(&mut queue, &world);
        start_camera_space_haze(
            dist,
            GeneratorTracks::default(),
            HazeStage {
                directory: *b"gef2",
                origin: RoutineOrigin {
                    owner: Entity::from_raw_u32(3).unwrap(),
                    target: None,
                    gen_id: *b"gds0",
                    routine: *b"str0",
                },
                scope: RoutineScope::default(),
                stage_target: None,
                duration: 0,
                message: 1,
            },
            &mut meshes,
            &mut sim,
            &mut commands,
        );
        queue.apply(&mut world);
        sim
    }

    #[test]
    fn camera_space_haze_keeps_about_ten_elements_then_empties_after_a_stop() {
        let mut sim = camera_haze_sim(&camera_haze_def());
        let mut counts = Vec::new();
        for frame in 1..=300 {
            step(&mut sim, 1.0);
            if frame % 30 == 0 {
                counts.push(sim.haze_fields(Instant::now()).len());
            }
        }
        // One element every 9 frames, each living 90: ten alive once the first has expired.
        assert!(counts[3..].iter().all(|&n| n == 10), "{counts:?}");
        let fields = sim.haze_fields(Instant::now());
        assert!(fields.iter().all(|f| f.camera_space && f.follow.is_none()));
        assert!(fields.iter().all(|f| (f.haze_offset - 0.02).abs() < 1e-6));

        // The scheduler's 'kill' stops the generator; live elements play out their 90 frames.
        sim.stop_generator(Entity::from_raw_u32(3).unwrap(), *b"gds0");
        step(&mut sim, 45.0);
        assert!(!sim.haze_fields(Instant::now()).is_empty());
        for _ in 0..50 {
            step(&mut sim, 1.0);
        }
        assert!(sim.haze_fields(Instant::now()).is_empty());
    }

    #[test]
    fn camera_space_haze_elements_sit_on_the_ring_at_one_view_depth() {
        let mut sim = camera_haze_sim(&camera_haze_def());
        for _ in 0..120 {
            step(&mut sim, 1.0);
        }
        let fields = sim.haze_fields(Instant::now());
        assert_eq!(fields.len(), 10);
        // The base is DAT +y, so the ring sits below the centre of the view.
        let centre = Vec2::new(0.0, -0.02);
        let mut seen = Vec::new();
        for f in &fields {
            assert!((f.center.z + 0.12).abs() < 1e-5, "depth {:?}", f.center);
            let r = (f.center.truncate() - centre).length();
            assert!((r - 0.05).abs() < 1e-4, "ring radius {r} at {:?}", f.center);
            let angle = (f.center.y - centre.y).atan2(f.center.x);
            if !seen.iter().any(|a: &f32| (a - angle).abs() < 1e-3) {
                seen.push(angle);
            }
        }
        assert_eq!(seen.len(), 6, "six stepped azimuths: {seen:?}");
    }

    /// Reads gef2 `gds0` from ROM3/7/41 (file id 51244), the haze event 15 of zone 31 starts.
    fn gds0() -> Option<(DistortionGeneratorDef, ActionAssets)> {
        let bytes = kuluu_render_core::test_support::zone_dat(51244)?;
        let (_, assets, _) = crate::scheduler_runtime::parse_action_bytes(&bytes);
        let def = *assets.distortion_defs.get(b"gds0").expect("gds0");
        Some((def, assets))
    }

    /// Reference census (`docs/camera-space-distortion-observations-20261220.json`): 9-10 live elements, all at camera depth 0.12,
    /// x -0.111..0.118, DAT y -0.053..0.061, scale 0.036 + 0.0004 per frame of age.
    #[test]
    fn real_dat_gds0_matches_the_reference_census() {
        let Some((dist, assets)) = gds0() else {
            return;
        };
        assert!(dist.generator_view.element_projection);
        let tracks = GeneratorTracks::resolve(&dist.generator_view, *b"gef2", &assets, None);
        let mut sim = camera_haze_sim(&dist);
        sim.generators[0].tracks = tracks;
        let mut counts = Vec::new();
        for frame in 1..=400 {
            step(&mut sim, 1.0);
            if frame >= 100 {
                counts.push(sim.generators[0].particles.len());
            }
        }
        assert!(counts.iter().all(|&n| (9..=11).contains(&n)), "{counts:?}");
        let clock = sim.clock;
        let g = &sim.generators[0];
        for p in &g.particles {
            let at = particle_world(g, p);
            assert!((at.z + 0.12).abs() < 1e-4, "depth {at:?}");
            assert!(at.x.abs() <= 0.13, "{at:?}");
            assert!((-0.07..=0.06).contains(&at.y), "{at:?}");
            let scale = particle_draw(g, p, &clock).scale.x;
            let expected = 0.036 + 0.0004 * p.age_frames;
            assert!(
                (scale - expected).abs() < 0.002,
                "{scale} at age {}",
                p.age_frames
            );
        }
        let fields = sim.haze_fields(Instant::now());
        assert!(!fields.is_empty() && fields.iter().all(|f| f.camera_space));
    }

    /// Scene ROM3/0/33's world-placed 0x22 generators (moy1 `bdis`/`adis`, `ai90`) keep the
    /// scene camera: their billboard word has bit 0x1 only.
    #[test]
    fn real_dat_scene_134_world_haze_keeps_the_scene_projection() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let Ok(bytes) = std::fs::read(root.root().join("ROM3/0/33.DAT")) else {
            return;
        };
        let (_, assets, _) = crate::scheduler_runtime::parse_action_bytes(&bytes);
        let mut named = 0;
        for id in [*b"bdis", *b"adis", *b"ai90"] {
            if let Some(def) = assets.distortion_defs.get(&id) {
                named += 1;
                assert!(!def.generator_view.element_projection, "{id:?}");
            }
        }
        assert_eq!(named, 3, "{:?}", assets.distortion_defs.keys());
    }

    /// Reference draw-log frame (w50 `west_8`, 1280x720, projection 1.0814 / 1.8229): the copy
    /// quad puts the unshifted dis1 centre at view (1.3600, 1.1214) at depth 8.81, and the fan
    /// draws at (1.38, 1.14), rounded to 0.01. The fan must land there, not 0.034 and 0.040 away.
    #[test]
    fn real_dat_bonfire_haze_shift_matches_the_reference_frame() {
        let Some((night, _)) = west_ronfaure_dis1(NIGHT) else {
            return;
        };
        let (p0, p5, depth) = (1.0814_f32, 1.8229_f32, 8.81_f32);
        let clip = bevy::math::proj::perspective(2.0 * (1.0 / p5).atan(), p5 / p0, 0.1, 500.0);
        let field = LiveField {
            center_rgb: Vec3::splat(kuluu_render_gfx::distortion_pass::FAN_RIM_VERTEX_RGB),
            center: Vec3::new(1.3600, 1.1214, -depth),
            ..night.haze_fields(Instant::now())[0].clone()
        };
        let viewport = Vec2::new(1280.0, 720.0);
        let fan = kuluu_render_gfx::distortion_pass::build_fan(
            Mat4::IDENTITY,
            clip,
            &field,
            field.started_at,
            viewport,
        )
        .expect("in front of the eye");
        let drawn = fan[0].pos_shifted * depth / Vec2::new(p0, p5);
        assert!((drawn.x - 1.38).abs() <= 0.006, "{drawn:?}");
        assert!((drawn.y - 1.14).abs() <= 0.006, "{drawn:?}");
    }
}
