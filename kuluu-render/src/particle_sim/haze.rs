//! Zone-static 0x22 `Distortion` generators: heat haze over bonfires and lamp fires.
//!
//! A zone haze generator is an ordinary [`LiveGenerator`] with no mesh. It emits, ages and
//! expires its elements like any other zone generator, so the particle census counts them.
//! Each frame [`project_zone_haze_fields`] writes one [`LiveField`] per live element into
//! [`ActiveDistortion`]. The distortion pass then draws those fields as it draws spell haze.
//!
//! An element's field alpha is the element's own alpha: the authored base or alpha track, times
//! the time-of-day alpha track (sec2 0x63, armed by sec3 0x3F). West Ronfaure's bonfire haze
//! binds the `kota` track, so it shows only at night.

use bevy::platform::time::Instant;
use bevy::prelude::*;

use ffxi_dat::particle_gen::DistortionGeneratorDef;

use super::{
    empty_mesh, particle_draw, particle_world, ChunkLabel, D3mDrawPath, GeneratorTracks,
    LiveGenerator, ParticleSimulator, SpriteTemplate, ZoneGeneratorOptions,
};
use crate::components::InGameEntity;
use crate::distortion_pass::{ActiveDistortion, EffectHandle, LiveField, FOOTPRINT_LOCAL};
use crate::scheduler_runtime::{ActionAssets, ROUTINE_FPS};

/// The parsed life of a negative s16 life word (sign bit set).
///
/// The reference ends such an element on its first update, so its generator runs and holds no
/// element. North Gustaberg's bonfire 1 haze (`f_gu/mode/taki/dis1`, life -32748) is the only
/// 0x22 record in the game with such a life (`docs/negative-life-generator-triggers-20261203.md`).
/// The parser reads the word unsigned, so this generator would keep each element about 32788
/// frames. Until it reads it signed (kuluu-next-dwfc.5.3), such a haze generator emits nothing.
const NEGATIVE_S16_LIFE: f32 = 32768.0;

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
    let entity = commands
        .spawn((
            InGameEntity,
            Mesh3d(mesh.clone()),
            Transform::IDENTITY,
            Visibility::Hidden,
        ))
        .id();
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
    let mut g = LiveGenerator {
        auto_run: true,
        camera_relative: opts.camera_relative,
        emit_culled: def.emit_cull.is_some(),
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
    };
    if def.max_life_frames >= NEGATIVE_S16_LIFE {
        // The emission countdown never comes due, so the generator runs with no element.
        g.emit_accum = f32::NEG_INFINITY;
    }
    g
}

fn empty_template() -> SpriteTemplate {
    SpriteTemplate {
        positions: Vec::new(),
        uvs: Vec::new(),
        indices: Vec::new(),
        colors: Vec::new(),
        normals: Vec::new(),
    }
}

/// The haze field one live element draws this frame, or `None` when it would draw nothing.
///
/// The footprint is the built-in unit diamond at the element's current scale. The alpha is
/// PS2 half-scale, as the spell path reads it, so an authored 0x80 is full strength. The
/// reference fan stage multiplies the vertex alpha by a 0x80 texture factor and then by 4, so a
/// 0x80 centre alpha saturates (`docs/effects-haze-strength-reanalysis-impl-haze-w52-20261206.json`).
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
    let alpha = ffxi_dat::particle_gen::ps2_float_rescale(draw.factor_alpha).max(0.0);
    if (alpha * f32::from(u8::MAX)) < 1.0 {
        return None;
    }
    let age = std::time::Duration::from_secs_f32((p.age_frames / ROUTINE_FPS).max(0.0));
    Some(LiveField {
        center: particle_world(g, p),
        half_extent,
        haze_offset,
        started_at: now.checked_sub(age).unwrap_or(now),
        duration_secs: p.life_frames / ROUTINE_FPS,
        // A flat track holds this frame's element alpha; the next frame writes a new field.
        envelope: Some(ffxi_dat::particle_gen::KeyFrameTrack {
            points: vec![(0.0, alpha), (1.0, alpha)],
        }),
        follow: None,
        owned_by: Some(EffectHandle {
            owner: g.entity,
            generator: g.chunk_label.map_or([0; 4], |c| c.name),
        }),
    })
}

impl ParticleSimulator {
    /// The entities of the live zone haze generators.
    fn haze_owners(&self) -> Vec<Entity> {
        self.generators
            .iter()
            .filter(|g| g.haze_offset.is_some())
            .map(|g| g.entity)
            .collect()
    }

    /// One field for every visible live element of every zone haze generator.
    fn haze_fields(&self, now: Instant) -> Vec<LiveField> {
        let clock = self.clock;
        self.generators
            .iter()
            .filter_map(|g| g.haze_offset.map(|offset| (g, offset)))
            .flat_map(|(g, offset)| {
                g.particles
                    .iter()
                    .filter_map(move |p| element_field(g, p, &clock, offset, now))
            })
            .collect()
    }
}

/// Replaces last frame's zone haze fields with this frame's.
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
    use crate::particle_sim::CelestialClock;
    use ffxi_dat::particle_gen::{KeyFrameTrack, ParticleGeneratorDef};

    /// West Ronfaure's `kota` alpha track (DAT 200): full from 21:18 to 04:22, zero by day.
    fn kota() -> KeyFrameTrack {
        KeyFrameTrack {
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

    fn haze_def() -> DistortionGeneratorDef {
        let mut view = ParticleGeneratorDef {
            auto_run: true,
            frames_per_emission: 20.0,
            max_life_frames: 20.0,
            init_scale: [1.7, 2.0, 2.0],
            mesh_id: *b"dist",
            ..Default::default()
        };
        view.init_color = [0.502; 4];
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
            f.alpha_byte(Instant::now()),
            u8::MAX,
            "authored 0x80 is full"
        );
        assert!(f.follow.is_none());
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
        assert!(byte > 0 && byte < u8::MAX, "{byte}");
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
    fn negative_life_haze_runs_but_holds_no_element() {
        let mut dist = haze_def();
        dist.max_life_frames = 32788.0;
        dist.generator_view.max_life_frames = 32788.0;
        let mut sim = haze_sim_of(dist, Entity::from_raw_u32(7).unwrap(), Vec3::ZERO, NIGHT);
        for _ in 0..200 {
            step(&mut sim, 1.0);
        }
        let row = &sim.generator_census(Some(*b"taki"))[0];
        assert_eq!((row.instances, row.emitting, row.live_particles), (1, 1, 0));
        assert!(sim.haze_fields(Instant::now()).is_empty());
    }

    /// Starts West Ronfaure's bonfire 1 haze (`taki/dis1`) from DAT 200 as the zone does, with the
    /// camera inside its 20-yalm emit band, and runs it 60 frames at `day_fraction`.
    fn west_ronfaure_dis1(day_fraction: f32) -> Option<(ParticleSimulator, Vec3)> {
        let bytes = crate::weather_particles::tests::zone_dat(200)?;
        let (_, assets, _) = crate::scheduler_runtime::parse_action_bytes(&bytes);
        let haze = crate::zone_particles::zone_haze_defs(&bytes);
        let dis1 = haze
            .iter()
            .find(|h| (h.directory, h.name) == (*b"taki", *b"dis1"))
            .expect("taki/dis1");
        let bp = dis1.def.base_position;
        let origin = crate::scene::mzb_to_bevy(kuluu_snapshot::Vec3 {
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
        // 0x80 at half scale, times a kota key a few ulps under 1.
        assert!(f.alpha_byte(Instant::now()) >= u8::MAX - 1);
        assert_eq!(night.generator_census(Some(*b"dis1"))[0].live_particles, 1);

        let (noon, _) = west_ronfaure_dis1(NOON).expect("same DAT");
        assert!(
            noon.haze_fields(Instant::now()).is_empty(),
            "kota is 0 by day"
        );
        assert_eq!(noon.generator_census(Some(*b"dis1"))[0].live_particles, 1);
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
            center: Vec3::new(1.3600, 1.1214, -depth),
            ..night.haze_fields(Instant::now())[0].clone()
        };
        let viewport = Vec2::new(1280.0, 720.0);
        let fan = crate::distortion_pass::build_fan(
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
