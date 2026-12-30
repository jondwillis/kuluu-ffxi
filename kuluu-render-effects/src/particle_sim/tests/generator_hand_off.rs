//! Stage 0x3F generator hand-off and attach mode 9
//! (docs/waypoint-activation-scheduler-observations-20261129.json rules 1 and 2).

use super::*;
use ffxi_dat::scheduler::StageKind;

const REPLACED: [u8; 4] = *b"gsyn";
const REPLACEMENT: [u8; 4] = *b"grep";
// Three elements per emission: `particles_per_emission` counts the extra ones.
const REPLACED_EXTRA_ELEMENTS: u32 = 2;
const MANY_FRAMES: f32 = 10_000.0;

fn hand_off_stage(from: [u8; 4], to: [u8; 4]) -> ffxi_dat::scheduler::TimedStage {
    let mut stage = particle_stage(from);
    stage.stage.kind = StageKind::GeneratorHandOff;
    stage.stage.raw_type = ffxi_dat::scheduler::GENERATOR_HAND_OFF_OPCODE;
    stage.stage.hand_off_to = Some(to);
    stage
}

fn write_stage(app: &mut App, actor: Entity, stage: ffxi_dat::scheduler::TimedStage) {
    app.world_mut().write_message(SchedulerStageEvent {
        identity: Default::default(),
        actor,
        target: None,
        stage,
        scheduler: *b"s000",
    });
    app.update();
}

// A posed actor carrying the replaced generator (life 60, three elements per emission) and its
// replacement (life 0) in its routine assets.
fn hand_off_actor(app: &mut App, world: Vec3) -> Entity {
    let skeleton = synthetic_skeleton();
    let pose = synthetic_pose(&skeleton);
    let actor = spawn_posed_actor(app, &skeleton, &pose, world);
    let mut replaced = synthetic_attached_def();
    replaced.particles_per_emission = REPLACED_EXTRA_ELEMENTS;
    let mut replacement = synthetic_attached_def();
    replacement.max_life_frames = 0.0;
    let mut assets = synthetic_assets(replaced, REPLACED);
    assets.particle_defs.insert(REPLACEMENT, replacement);
    app.world_mut().entity_mut(actor).insert(assets);
    actor
}

fn edit_replacement(app: &mut App, actor: Entity, edit: impl FnOnce(&mut ParticleGeneratorDef)) {
    let mut entity = app.world_mut().entity_mut(actor);
    let mut assets = entity
        .get_mut::<crate::scheduler_runtime::ActionAssets>()
        .expect("actor assets");
    edit(
        assets
            .particle_defs
            .get_mut(&REPLACEMENT)
            .expect("replacement"),
    );
}

// Starts the replaced generator on `actor` and runs its first update, which emits.
fn start_replaced(app: &mut App, actor: Entity) {
    write_stage(app, actor, particle_stage(REPLACED));
    let mut sim = app.world_mut().resource_mut::<ParticleSimulator>();
    for g in sim.generators.iter_mut() {
        if g.particles.is_empty() && !g.stopped {
            advance_generator(g, 1.0);
        }
    }
}

fn generators_named(
    sim: &ParticleSimulator,
    owner: Entity,
    name: [u8; 4],
) -> impl Iterator<Item = &LiveGenerator> {
    sim.generators.iter().filter(move |g| {
        g.origin_routine
            .is_some_and(|o| o.owner == owner && o.gen_id == name)
    })
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn hand_off_replaces_every_live_element_in_one_step() {
    let mut app = particle_app();
    let actor = hand_off_actor(&mut app, Vec3::ZERO);
    edit_replacement(&mut app, actor, |d| d.max_life_frames = ROUTINE_FPS);
    start_replaced(&mut app, actor);
    let elements = REPLACED_EXTRA_ELEMENTS as usize + 1;
    {
        let sim = app.world().resource::<ParticleSimulator>();
        let live: usize = generators_named(sim, actor, REPLACED)
            .map(|g| g.particles.len())
            .sum();
        assert_eq!(live, elements, "the replaced generator emitted");
    }

    write_stage(&mut app, actor, hand_off_stage(REPLACED, REPLACEMENT));
    let mut sim = app.world_mut().resource_mut::<ParticleSimulator>();
    assert!(
        generators_named(&sim, actor, REPLACED).all(|g| g.stopped && g.particles.is_empty()),
        "the replaced instance and its elements go in the hand-off step"
    );
    let replacement = sim
        .generators
        .iter_mut()
        .find(|g| g.origin_routine.is_some_and(|o| o.gen_id == REPLACEMENT))
        .expect("the replacement starts in the same step");
    assert_eq!(replacement.hand_off_anchors.len(), elements);

    advance_generator(replacement, 1.0);
    assert_eq!(
        replacement.particles.len(),
        elements,
        "one emission for each replaced element"
    );
    assert!(replacement.stopped, "the replacement emits nothing more");
}

// The reference builds one element for a continuous or life-0 generator, whatever its burst count
// (docs/hand-off-parent-static-read-implement-2d89-w38-20261228.json, element_count).
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_life_0_replacement_builds_one_element_without_a_time_limit() {
    let mut app = particle_app();
    let actor = hand_off_actor(&mut app, Vec3::ZERO);
    edit_replacement(&mut app, actor, |d| d.particles_per_emission = 4);
    start_replaced(&mut app, actor);
    write_stage(&mut app, actor, hand_off_stage(REPLACED, REPLACEMENT));
    let mut sim = app.world_mut().resource_mut::<ParticleSimulator>();
    let replacement = sim
        .generators
        .iter_mut()
        .find(|g| g.origin_routine.is_some_and(|o| o.gen_id == REPLACEMENT))
        .expect("the replacement starts");
    advance_generator(replacement, 1.0);
    assert_eq!(replacement.particles.len(), 1);
    advance_generator(replacement, MANY_FRAMES);
    assert_eq!(replacement.particles.len(), 1);
}

const OWNER_BITS: u64 = 7;
const REPLACED_AT: Vec3 = Vec3::new(3.0, 5.0, -7.0);
const PLACE_TOLERANCE: f32 = 1e-4;

fn linear_track(from: f32, to: f32) -> Option<KeyFrameTrack> {
    Some(KeyFrameTrack {
        curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
        points: vec![(0.0, from), (1.0, to)],
    })
}

// A routine generator at `REPLACED_AT` with one element that has moved, turned and grown.
fn moved_generator() -> LiveGenerator {
    let mut g = live(synthetic_attached_def(), 0.0);
    g.vel_basis = WORLD_PARTICLE_VEL_BASIS;
    g.origin_routine = Some(RoutineOrigin {
        owner: Entity::from_bits(OWNER_BITS),
        target: None,
        gen_id: REPLACED,
        routine: *b"s000",
    });
    g.origin = REPLACED_AT;
    g.frame_rot = Quat::from_rotation_y(0.7);
    g.def.base_position = [1.0, 2.0, 3.0];
    g.setup_position = Vec3::from_array(g.def.base_position);
    emit(&mut g, ROUTINE_FPS);
    let p = &mut g.particles[0];
    p.pos += Vec3::new(0.5, 0.0, 0.25);
    p.rotation = Vec3::new(0.1, 0.2, 0.3);
    p.age_frames = ROUTINE_FPS / 2.0;
    g
}

// Hands the elements of `replaced` to a replacement with `def` and runs its first update.
// `edit` changes the replacement before that update.
fn hand_over(
    replaced: LiveGenerator,
    def: ParticleGeneratorDef,
    edit: impl FnOnce(&mut LiveGenerator),
) -> LiveGenerator {
    let mut sim = ParticleSimulator {
        generators: vec![replaced],
        ..default()
    };
    let owner = Entity::from_bits(OWNER_BITS);
    let anchors = sim
        .take_hand_off_elements(owner, [0; 4], REPLACED, None)
        .expect("the instance is there");
    assert_eq!(anchors.len(), 1);
    assert!(sim.generators[0].stopped && sim.generators[0].particles.is_empty());
    let mut g = live(def, 0.0);
    g.vel_basis = WORLD_PARTICLE_VEL_BASIS;
    g.setup_position = Vec3::from_array(def.base_position);
    g.hand_off_anchors = anchors;
    edit(&mut g);
    advance_generator(&mut g, 1.0);
    assert_eq!(g.particles.len(), 1);
    assert!(g.anchor.is_none());
    g
}

// ROM/1/14.DAT mt_d hands moj2 to moj3: alpha 0 of its own, sec2 0x48 and an alpha track to 0.
#[test]
fn a_replacement_fades_from_the_colour_of_the_replaced_element() {
    let clock = CelestialClock::default();
    let mut replaced = moved_generator();
    replaced.def.init_color = [0.4, 0.3, 0.2, 0.0];
    replaced.tracks.alpha = linear_track(0.0, 0.8);
    let mut def = synthetic_attached_def();
    def.init_color = [1.0, 1.0, 1.0, 0.0];
    def.parent_color = true;
    replaced.particles[0].rgb = Vec3::new(0.4, 0.3, 0.2);
    let mut g = hand_over(replaced, def, |g| g.tracks.alpha = linear_track(0.0, 0.0));
    let draw = particle_draw(&g, &g.particles[0], &clock);
    assert!((draw.factor_alpha - expected_factor_alpha(0.4)).abs() < 1e-6);
    assert!(draw.factor_rgb.distance(Vec3::new(0.4, 0.3, 0.2)) < 1e-6);
    g.particles[0].age_frames = ROUTINE_FPS / 2.0;
    let faded = particle_draw(&g, &g.particles[0], &clock).factor_alpha;
    assert!((faded - expected_factor_alpha(0.2)).abs() < 1e-6);
}

#[test]
fn a_replacement_takes_the_turn_and_the_tracked_scale_of_the_replaced_element() {
    let mut replaced = moved_generator();
    replaced.tracks.scale_x = linear_track(0.0, 3.0);
    replaced.tracks.scale_z = linear_track(0.0, 5.0);
    let element = replaced.particles[0].clone();
    let (scale, scale_z) = life_scale(&replaced, &element, particle_progress(&element));
    assert_ne!(scale.x, element.scale.x);
    let mut def = synthetic_attached_def();
    def.parent_rotate = true;
    def.parent_scale = true;
    let g = hand_over(replaced, def, |_| {});
    let p = &g.particles[0];
    assert_eq!(p.rotation, element.rotation);
    assert_eq!(p.scale, scale);
    assert_eq!(Some(p.scale_z), scale_z);
}

#[test]
fn a_replacement_without_a_copy_block_keeps_its_own_state() {
    let mut def = synthetic_attached_def();
    def.base_position = [0.0, -1.0, 0.0];
    def.attach_eid = 3;
    let g = hand_over(moved_generator(), def, |_| {});
    let mut plain = live(def, 0.0);
    plain.vel_basis = WORLD_PARTICLE_VEL_BASIS;
    plain.setup_position = Vec3::from_array(def.base_position);
    emit(&mut plain, ROUTINE_FPS);
    let (p, own) = (&g.particles[0], &plain.particles[0]);
    assert_eq!((p.pos, p.rotation), (own.pos, own.rotation));
    assert_eq!((p.rgb, p.scale), (own.rgb, own.scale));
    assert_eq!(p.copied_alpha, None);
    assert_eq!(g.def.attach_eid, 3);
}

// sec2 0x45 adds the replaced element's position in the replacement's own frame, and the
// replacement then follows the attach reference of the replaced generator (Phantom Roll, `coi0`
// to `coi1`: mode 9 to mode 1). With the birth-frame flag it also takes the element's frame.
#[test]
fn a_position_copy_adds_the_element_position_and_takes_the_attach_reference() {
    const OWN_BASE: Vec3 = Vec3::new(0.0, -1.0, 0.0);
    const REPLACED_REFERENCE: u8 = 10;
    let own_origin = Vec3::new(20.0, 0.0, 0.0);
    let mut replaced = moved_generator();
    replaced.def.attach_mode = ffxi_dat::particle_gen::attach_mode::SOURCE_REFERENCE_MATRIX;
    replaced.def.attach_eid = REPLACED_REFERENCE;
    let local = replaced.particles[0].pos;
    let drawn = particle_world(&replaced, &replaced.particles[0]);
    let mut def = synthetic_attached_def();
    def.attach_mode = ffxi_dat::particle_gen::attach_mode::SOURCE;
    def.base_position = OWN_BASE.to_array();
    def.parent_position_copy = true;
    let own_base = OWN_BASE * WORLD_PARTICLE_VEL_BASIS;

    let g = hand_over(replaced.clone(), def, |g| g.origin = own_origin);
    let at = particle_world(&g, &g.particles[0]);
    assert!(at.distance(own_origin + local + own_base) < PLACE_TOLERANCE);
    assert_eq!(
        (g.def.attach_mode, g.def.attach_eid),
        (
            ffxi_dat::particle_gen::attach_mode::SOURCE_REFERENCE_MATRIX,
            REPLACED_REFERENCE
        )
    );

    def.birth_frame = true;
    def.base_position = [0.0; 3];
    let g = hand_over(replaced, def, |g| g.origin = own_origin);
    let at = particle_world(&g, &g.particles[0]);
    assert!(at.distance(drawn) < PLACE_TOLERANCE, "{at} {drawn}");
}

// A zone start folds the authored position into the generator origin, and the replacement's own
// frame is the zone origin. The copied position still includes it.
#[test]
fn a_position_copy_from_a_zone_generator_keeps_the_authored_position() {
    for birth_frame in [false, true] {
        let mut replaced = moved_generator();
        replaced.frame_rot = Quat::IDENTITY;
        replaced.particles[0].pos -= replaced.setup_position * WORLD_PARTICLE_VEL_BASIS;
        replaced.origin = replaced.setup_position * WORLD_PARTICLE_VEL_BASIS;
        replaced.setup_position = Vec3::ZERO;
        let drawn = particle_world(&replaced, &replaced.particles[0]);
        let mut def = synthetic_attached_def();
        def.parent_position_copy = true;
        def.birth_frame = birth_frame;
        let g = hand_over(replaced, def, |_| {});
        let at = particle_world(&g, &g.particles[0]);
        assert!(at.distance(drawn) < PLACE_TOLERANCE, "{at} {drawn}");
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn hand_off_without_a_live_instance_starts_nothing() {
    let mut app = particle_app();
    let actor = hand_off_actor(&mut app, Vec3::ZERO);
    write_stage(&mut app, actor, hand_off_stage(REPLACED, REPLACEMENT));
    let sim = app.world().resource::<ParticleSimulator>();
    assert!(
        sim.generators.is_empty(),
        "no live instance: the replacement never appears"
    );
}

// A ship that is already docked catches its arrival up in one step: it starts the slowing rotor
// and hands it to the still one before the slowing rotor has emitted.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn hand_off_from_an_instance_without_elements_starts_the_replacement() {
    let mut app = particle_app();
    let actor = hand_off_actor(&mut app, Vec3::ZERO);
    for stage in [
        particle_stage(REPLACED),
        hand_off_stage(REPLACED, REPLACEMENT),
    ] {
        app.world_mut().write_message(SchedulerStageEvent {
            identity: Default::default(),
            actor,
            target: None,
            stage,
            scheduler: *b"s000",
        });
    }
    app.update();

    let mut sim = app.world_mut().resource_mut::<ParticleSimulator>();
    assert!(
        generators_named(&sim, actor, REPLACED).all(|g| g.stopped && g.particles.is_empty()),
        "the replaced instance goes"
    );
    let replacement = sim
        .generators
        .iter_mut()
        .find(|g| g.origin_routine.is_some_and(|o| o.gen_id == REPLACEMENT))
        .expect("the replacement starts");
    assert!(replacement.hand_off_anchors.is_empty());
    if replacement.particles.is_empty() {
        advance_generator(replacement, 1.0);
    }
    assert_eq!(replacement.particles.len(), 1);
    advance_generator(replacement, MANY_FRAMES);
    assert_eq!(replacement.particles.len(), 1);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn hand_off_takes_elements_that_expired_in_the_latest_update() {
    let mut app = particle_app();
    let actor = hand_off_actor(&mut app, Vec3::ZERO);
    start_replaced(&mut app, actor);
    let past_life = synthetic_attached_def().max_life_frames;
    {
        let mut sim = app.world_mut().resource_mut::<ParticleSimulator>();
        for g in sim.generators.iter_mut() {
            advance_generator(g, past_life);
        }
        assert!(generators_named(&sim, actor, REPLACED).all(|g| g.particles.is_empty()));
        sim.record_expired_elements();
    }

    write_stage(&mut app, actor, hand_off_stage(REPLACED, REPLACEMENT));
    let sim = app.world().resource::<ParticleSimulator>();
    let owed: Vec<usize> = generators_named(sim, actor, REPLACEMENT)
        .map(|g| g.hand_off_anchors.len())
        .collect();
    assert_eq!(owed, [REPLACED_EXTRA_ELEMENTS as usize + 1]);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn hand_off_takes_only_the_source_actors_instances() {
    let mut app = particle_app();
    let caster = hand_off_actor(&mut app, Vec3::ZERO);
    let bystander = hand_off_actor(&mut app, Vec3::new(5.0, 0.0, 0.0));
    start_replaced(&mut app, caster);
    start_replaced(&mut app, bystander);

    write_stage(&mut app, caster, hand_off_stage(REPLACED, REPLACEMENT));
    let sim = app.world().resource::<ParticleSimulator>();
    assert!(
        generators_named(sim, bystander, REPLACED).all(|g| !g.particles.is_empty() && !g.stopped)
    );
    assert_eq!(generators_named(sim, bystander, REPLACEMENT).count(), 0);
    assert_eq!(generators_named(sim, caster, REPLACEMENT).count(), 1);
}

// A generator the zone itself started from the chunk `directory`/`REPLACED`, one emission
// interval later.
fn start_zone_instance(app: &mut App, def: ParticleGeneratorDef, directory: [u8; 4]) {
    let mut g = live(def, 0.0);
    g.auto_run = true;
    g.chunk_label = Some(ChunkLabel {
        directory,
        name: REPLACED,
    });
    let interval = g.def.frames_per_emission;
    advance_generator(&mut g, interval);
    assert_eq!(g.particles.len(), 1, "the zone instance emitted");
    app.world_mut()
        .resource_mut::<ParticleSimulator>()
        .generators
        .push(g);
}

// An actor whose routine directory holds the replaced name as an unattached auto-run generator,
// with the element life `life`, as a door's glow mark is.
fn hand_off_template_actor(app: &mut App, life: f32) -> (Entity, ParticleGeneratorDef) {
    let actor = hand_off_actor(app, Vec3::ZERO);
    let mut template = synthetic_attached_def();
    template.attach_mode = ffxi_dat::particle_gen::attach_mode::UNATTACHED;
    template.auto_run = true;
    template.max_life_frames = life;
    let mut entity = app.world_mut().entity_mut(actor);
    let mut assets = entity
        .get_mut::<crate::scheduler_runtime::ActionAssets>()
        .expect("actor assets");
    assets.particle_defs.insert(REPLACED, template);
    (actor, template)
}

fn zone_instance_elements(sim: &ParticleSimulator) -> usize {
    sim.generators
        .iter()
        .filter(|g| g.chunk_label.is_some())
        .map(|g| g.particles.len())
        .sum()
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn hand_off_replaces_the_zone_instance_of_an_unattached_persistent_generator() {
    let mut app = particle_app();
    let (actor, template) = hand_off_template_actor(&mut app, 0.0);
    let stage = hand_off_stage(REPLACED, REPLACEMENT);
    start_zone_instance(&mut app, template, stage.stage.local_dir);
    // The door routine also started its own copy of the same generator.
    start_replaced(&mut app, actor);

    write_stage(&mut app, actor, stage);
    let sim = app.world().resource::<ParticleSimulator>();
    assert_eq!(zone_instance_elements(sim), 0);
    assert!(generators_named(sim, actor, REPLACED).all(|g| g.particles.is_empty()));
    let replacement = generators_named(sim, actor, REPLACEMENT)
        .next()
        .expect("the replacement starts");
    assert_eq!(
        replacement.hand_off_anchors.len(),
        1,
        "one template instance"
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn hand_off_leaves_zone_instances_of_another_directory_or_a_finite_life() {
    for (life, same_directory) in [(60.0, true), (0.0, false)] {
        let mut app = particle_app();
        let (actor, template) = hand_off_template_actor(&mut app, life);
        let stage = hand_off_stage(REPLACED, REPLACEMENT);
        let directory = if same_directory {
            stage.stage.local_dir
        } else {
            *b"othr"
        };
        start_zone_instance(&mut app, template, directory);

        write_stage(&mut app, actor, stage);
        let sim = app.world().resource::<ParticleSimulator>();
        assert_eq!(
            zone_instance_elements(sim),
            1,
            "life {life} dir {directory:?}"
        );
        assert_eq!(generators_named(sim, actor, REPLACEMENT).count(), 0);
    }
}

// A replacement's unlimited elements go with their owner, because nothing else would end them.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn unlimited_hand_off_elements_go_with_a_despawned_owner() {
    let mut app = particle_app();
    let actor = hand_off_actor(&mut app, Vec3::ZERO);
    start_replaced(&mut app, actor);
    write_stage(&mut app, actor, hand_off_stage(REPLACED, REPLACEMENT));
    let mut sim = app.world_mut().resource_mut::<ParticleSimulator>();
    for g in sim.generators.iter_mut() {
        advance_generator(g, 1.0);
    }
    assert!(generators_named(&sim, actor, REPLACEMENT).all(|g| !g.particles.is_empty()));
    sim.stop_generators_of_dead_owners(|e| e != actor);
    assert!(generators_named(&sim, actor, REPLACEMENT).all(|g| g.particles.is_empty()));
}

#[test]
fn mode_9_remaps_only_its_selector_references() {
    for (selector, reference) in [
        (0x36, 0x7E),
        (0x37, 0x7F),
        (0x38, 0x66),
        (0x39, 0x67),
        (0x3A, 0x68),
        (0x3B, 0x69),
        (0x3C, 0x6A),
    ] {
        assert_eq!(reference_matrix_index(selector), reference);
    }
    for plain in [0, 2, 28, 0x30, 0x31, 0x34, 0x35, 49, 50, 51, 52, 53, 0x3D] {
        assert_eq!(reference_matrix_index(plain), usize::from(plain));
    }
}

#[test]
fn mode_9_without_a_source_actor_is_the_identity_frame() {
    assert_eq!(
        reference_matrix_frame(None, 28),
        (Vec3::ZERO, Quat::IDENTITY)
    );
}

// Mode 9 turns with the joint, where mode 1 turns with the actor yaw: a joint bent a quarter
// turn about FFXI X carries the element offset with it.
#[test]
fn mode_9_frame_follows_the_joint_rotation_not_the_actor_yaw() {
    const ACTOR_WORLD: Vec3 = Vec3::new(4.0, 1.0, -2.0);
    const WAIST_REFERENCE: u8 = 1;
    let mut skeleton = synthetic_skeleton();
    let bend = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
    skeleton.joints[1].rotation = bend.to_array();
    let pose = synthetic_pose(&skeleton);
    let yaw = Quat::from_rotation_y(0.7);
    let root = Transform {
        translation: ACTOR_WORLD,
        rotation: yaw * kuluu_render_actors::ffxi_actor_render::ffxi_to_bevy_basis(),
        scale: Vec3::ONE,
    }
    .compute_affine();
    let actor = AttachActor {
        world: ACTOR_WORLD,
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
    let (translation, rotation) = reference_matrix_frame(Some(&actor), WAIST_REFERENCE);
    assert!(
        translation.distance(placed(ACTOR_WORLD, yaw, SYNTHETIC_WAIST_JOINT)) < FRAME_TOLERANCE,
        "the frame sits on the joint"
    );
    let frame = AttachFrame {
        translation,
        rotation,
        position_fit: Vec3::ONE,
        model_fit: Vec3::ONE,
    };
    // An element offset along FFXI +Z lands where the bent joint sends it: FFXI -Y.
    let element = frame.point(Vec3::Z);
    let expected = placed(ACTOR_WORLD, yaw, SYNTHETIC_WAIST_JOINT + bend * Vec3::Z);
    assert!(
        element.distance(expected) < FRAME_TOLERANCE,
        "element {element:?} must follow the joint to {expected:?}"
    );
    let yaw_only = placed(ACTOR_WORLD, yaw, SYNTHETIC_WAIST_JOINT + Vec3::Z);
    assert!(
        element.distance(yaw_only) > 0.5,
        "mode 9 is not the yaw frame"
    );
}

#[cfg(not(target_arch = "wasm32"))]
mod waypoint {
    use super::*;

    const ACTIVATION_DAT: u32 = 70575;
    const WAYPOINT_MODEL_DAT: u32 = 52715;
    const DEVICE_WORLD: Vec3 = Vec3::new(5.685, 0.0, 5.64);
    const IDLE_CLIP: &str = "idl0";
    // Joint 4, the ring centre, bobs 1.428-1.453 above the device base in the reference.
    const RING_CENTRE_HEIGHT: std::ops::RangeInclusive<f32> = 1.40..=1.48;
    // s000 ends at frame 280 and its longest element (pp05, life 160 from frame 130) ends at 290.
    const AFTER_S000: u32 = 320;
    const STP0_RUN: u32 = 280;

    struct Waypoint {
        app: App,
        device: Entity,
        schedulers: Vec<ffxi_dat::scheduler::Scheduler>,
    }

    fn waypoint() -> Option<Waypoint> {
        let root = ffxi_dat::archive::open_test_install()?;
        let loaded =
            kuluu_render_actors::ffxi_actor_render::load_npc(&root, WAYPOINT_MODEL_DAT).ok()?;
        let skeleton = (*loaded.skeleton).clone();
        let idle = loaded
            .animations
            .iter()
            .find(|a| a.id == ffxi_dat::datid::DatId::from_str(IDLE_CLIP))?;
        let pose = ffxi_actor::skeleton_instance::pose_world(
            &skeleton,
            |joint| idle.get_joint_transform(joint as u32, 0.0),
            ffxi_actor::skeleton_instance::RootTransform::identity(),
            &[],
        );
        let bytes = std::fs::read(root.resolve(ACTIVATION_DAT).ok()?.path_under(&root)).ok()?;
        let (schedulers, assets, _) = crate::scheduler_runtime::parse_action_bytes(&bytes);
        let mut app = particle_app();
        app.add_systems(
            Update,
            (
                crate::scheduler_runtime::dispatch_stop_particle_stages,
                crate::scheduler_runtime::dispatch_particle_dampen_stages,
            )
                .after(spawn_particle_generators),
        );
        let device = spawn_posed_actor(&mut app, &skeleton, &pose, DEVICE_WORLD);
        app.world_mut().entity_mut(device).insert(assets);
        Some(Waypoint {
            app,
            device,
            schedulers,
        })
    }

    // Runs routine `name` frame by frame for `frames` frames. Each frame's particle, hand-off,
    // stop and dampen stages are written in routine order and go through the stage systems,
    // then every generator advances one frame. `each` sees the simulator after every frame.
    fn run(
        w: &mut Waypoint,
        name: &[u8; 4],
        frames: u32,
        mut each: impl FnMut(u32, &ParticleSimulator),
    ) {
        let active = crate::scheduler_runtime::ActiveScheduler::from_main(&w.schedulers, name)
            .expect("routine");
        for frame in 0..=frames {
            for timed in active.stages.iter().filter(|t| t.frame == frame) {
                if matches!(
                    timed.stage.kind,
                    StageKind::Particle
                        | StageKind::GeneratorHandOff
                        | StageKind::StopParticle
                        | StageKind::ParticleDampen
                ) {
                    w.app.world_mut().write_message(SchedulerStageEvent {
                        identity: Default::default(),
                        actor: w.device,
                        target: None,
                        stage: *timed,
                        scheduler: *name,
                    });
                }
            }
            step(w);
            each(frame, w.app.world().resource::<ParticleSimulator>());
        }
    }

    fn step(w: &mut Waypoint) {
        w.app.update();
        let mut sim = w.app.world_mut().resource_mut::<ParticleSimulator>();
        for g in sim.generators.iter_mut() {
            advance_generator(g, 1.0);
        }
    }

    // Generators with elements, or still able to emit.
    fn live(sim: &ParticleSimulator) -> std::collections::BTreeMap<String, (usize, bool)> {
        let mut out = std::collections::BTreeMap::new();
        for g in &sim.generators {
            let emitting = !g.stopped && !emit_done(g);
            if g.particles.is_empty() && !emitting {
                continue;
            }
            let Some(origin) = g.origin_routine else {
                continue;
            };
            let entry = out
                .entry(String::from_utf8_lossy(&origin.gen_id).into_owned())
                .or_insert((0, false));
            entry.0 += g.particles.len();
            entry.1 |= emitting;
        }
        out
    }

    // gr10 and gr12 are checked separately: they keep emitting after s000.
    #[test]
    fn real_dat_s000_leaves_exactly_the_persistent_pieces() {
        let Some(mut w) = waypoint() else { return };
        let mut handed_off_together = true;
        run(&mut w, b"s000", AFTER_S000, |frame, sim| {
            // At frame 40 mj20 goes and mj21 comes in the same step.
            if frame == 40 {
                let live = live(sim);
                handed_off_together = !live.contains_key("mj20") && live.contains_key("mj21");
            }
        });
        assert!(handed_off_together, "mj20 -> mj21 in one step");
        let sim = w.app.world().resource::<ParticleSimulator>();
        let live = live(sim);
        let pieces: Vec<&str> = live
            .keys()
            .map(String::as_str)
            .filter(|name| !name.starts_with("gr"))
            .collect();
        assert_eq!(
            pieces,
            ["mj11", "mj21", "mj31", "mj41"],
            "live after s000: {live:?}"
        );
        for persistent in pieces {
            let (elements, emitting) = live[persistent];
            assert!(
                elements > 0 && !emitting,
                "{persistent}: {:?}",
                live[persistent]
            );
        }
    }

    #[test]
    fn real_dat_stp0_fades_the_band_at_once_and_the_orb_from_frame_160() {
        let Some(mut w) = waypoint() else { return };
        run(&mut w, b"s000", AFTER_S000, |_, _| {});
        let mut seen = Vec::new();
        run(&mut w, b"stp0", STP0_RUN, |frame, sim| {
            let live = live(sim);
            let has = |name: &str| live.get(name).is_some_and(|(n, _)| *n > 0);
            match frame {
                0 => seen.push((
                    frame,
                    ["mj12", "mj32", "mj42", "mj21"].iter().all(|n| has(n))
                        && !["mj11", "mj31", "mj41"].iter().any(|n| has(n)),
                )),
                // mj12, mj32 and mj42 live 60 frames.
                64 => seen.push((frame, !["mj12", "mj32", "mj42"].iter().any(|n| has(n)))),
                160 => seen.push((frame, has("mj22") && !has("mj21"))),
                // mj22 lives 100 frames.
                265 => seen.push((frame, !has("mj22"))),
                _ => {}
            }
        });
        assert_eq!(
            seen,
            [(0, true), (64, true), (160, true), (265, true)],
            "stp0 hand-offs (frame, as expected)"
        );
    }

    // mj20 is mode 9 reference 28: joint 4's world matrix, on the device axis at the ring centre.
    #[test]
    fn real_dat_mode_9_reference_28_is_the_ring_centre_joint() {
        let Some(mut w) = waypoint() else { return };
        run(&mut w, b"s000", 0, |_, _| {});
        let sim = w.app.world().resource::<ParticleSimulator>();
        let g = sim
            .generators
            .iter()
            .find(|g| g.origin_routine.is_some_and(|o| o.gen_id == *b"mj20"))
            .expect("mj20 starts at frame 0");
        assert!(
            g.origin.xz().distance(DEVICE_WORLD.xz()) < 0.02
                && RING_CENTRE_HEIGHT.contains(&g.origin.y),
            "mj20 frame origin {:?}",
            g.origin
        );
        let actor = w.app.world().get::<Children>(w.device).unwrap()[0];
        let render = w
            .app
            .world()
            .get::<kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>(actor)
            .unwrap();
        let joint = render.world_pose()[render.skeleton.references[28].index];
        let root =
            Transform::from_translation(DEVICE_WORLD).compute_affine()
                * Transform::from_rotation(
                    kuluu_render_actors::ffxi_actor_render::ffxi_to_bevy_basis(),
                )
                .compute_affine();
        let (_, root_rotation, _) = root.to_scale_rotation_translation();
        let (_, joint_rotation, _) = joint.to_scale_rotation_translation();
        let expected = root_rotation
            * joint_rotation
            * kuluu_render_actors::ffxi_actor_render::ffxi_to_bevy_basis().inverse();
        assert!(
            g.frame_rot.angle_between(expected) < 1e-3,
            "the frame turns with joint 4: {:?} vs {expected:?}",
            g.frame_rot
        );
    }

    // gr12 (s000 frame 0) and gr10 (frame 130) are auto-run generators started by zero-length
    // stages. They emit through the event menu, which r28 held 18 and 35 s, until stp0 stops gr10
    // at its frame 0 and gr12 at frame 160. Their elements then play out their life of 100.
    #[test]
    fn real_dat_s000_glow_emits_through_the_menu_hold_until_stp0() {
        const MENU_HOLD: u32 = 18 * 60;
        const GLOW_LIFE: u32 = 100;
        const STP0_END: u32 = 160 + GLOW_LIFE + 4;
        let Some(mut w) = waypoint() else { return };
        let emitting = |sim: &ParticleSimulator, name: &str| {
            live(sim)
                .get(name)
                .is_some_and(|(elements, emitting)| *elements > 0 && *emitting)
        };
        let has_elements =
            |sim: &ParticleSimulator, name: &str| live(sim).get(name).is_some_and(|(n, _)| *n > 0);
        run(&mut w, b"s000", AFTER_S000, |_, _| {});
        let emitted_before_hold = emitted(&w, *b"gr12");
        for _ in 0..MENU_HOLD {
            step(&mut w);
        }
        {
            let sim = w.app.world().resource::<ParticleSimulator>();
            assert!(
                emitting(sim, "gr10") && emitting(sim, "gr12"),
                "after the hold: {:?}",
                live(sim)
            );
        }
        assert!(
            emitted(&w, *b"gr12") > emitted_before_hold,
            "gr12 keeps emitting during the hold"
        );
        let mut seen = Vec::new();
        run(&mut w, b"stp0", STP0_END, |frame, sim| match frame {
            0 => seen.push((frame, !emitting(sim, "gr10") && emitting(sim, "gr12"))),
            159 => seen.push((frame, emitting(sim, "gr12"))),
            160 => seen.push((frame, !emitting(sim, "gr12") && has_elements(sim, "gr12"))),
            STP0_END => seen.push((
                frame,
                !has_elements(sim, "gr10") && !has_elements(sim, "gr12"),
            )),
            _ => {}
        });
        assert_eq!(
            seen,
            [(0, true), (159, true), (160, true), (STP0_END, true)],
            "stp0 glow stops (frame, as expected)"
        );
    }

    fn emitted(w: &Waypoint, name: [u8; 4]) -> u32 {
        let sim = w.app.world().resource::<ParticleSimulator>();
        sim.generators
            .iter()
            .filter(|g| g.origin_routine.is_some_and(|o| o.gen_id == name))
            .map(|g| g.elements_emitted)
            .sum()
    }
}
