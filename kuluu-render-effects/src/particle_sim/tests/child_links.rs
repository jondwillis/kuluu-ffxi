//! The sec2 0x3C links of child generators.

use super::*;
use bevy::ecs::system::RunSystemOnce;

const PARENT: [u8; 4] = *b"gsyn";
const CHILD: [u8; 4] = *b"gchd";
const LINK: [u8; 4] = *b"glnk";
const LINK_CHILD: [u8; 4] = *b"glch";
/// The reference updates effects at 30 Hz.
const TICK_SECS: f32 = 1.0 / 30.0;

fn ticking_app() -> App {
    let mut app = particle_app();
    app.insert_resource(Time::<()>::default()).add_systems(
        Update,
        tick_particle_simulator.after(spawn_particle_generators),
    );
    app
}

fn run(app: &mut App, ticks: usize) {
    for _ in 0..ticks {
        run_frame(app, TICK_SECS);
    }
}

fn run_frame(app: &mut App, secs: f32) {
    app.world_mut()
        .resource_mut::<Time>()
        .advance_by(Duration::from_secs_f32(secs));
    app.update();
}

fn named(sim: &ParticleSimulator, name: [u8; 4]) -> Vec<&LiveGenerator> {
    sim.generators
        .iter()
        .filter(|g| g.child_label.is_some_and(|label| label.name == name))
        .collect()
}

/// Every `child` generator has one `link`, which emitted once for each element of its parent.
fn assert_linked(sim: &ParticleSimulator, child: [u8; 4], link: [u8; 4]) {
    let (children, links) = (named(sim, child), named(sim, link));
    assert!(!children.is_empty());
    assert_eq!(children.len(), links.len());
    for g in links {
        let parent = children
            .iter()
            .find(|c| Some(c.entity) == g.immediate_parent)
            .expect("the link hangs from a child generator");
        assert!(parent.elements_emitted > 0);
        assert_eq!(
            g.elements_emitted,
            parent.elements_emitted * emission_count(g)
        );
    }
}

#[test]
fn a_childs_link_emits_with_the_childs_first_update() {
    let mut parent = synthetic_attached_def();
    parent.child_generator = Some(CHILD);
    let mut child = synthetic_attached_def();
    child.immediate_generators[0] = Some(LINK);
    child.parent_position_copy = true;
    let mut link = synthetic_attached_def();
    link.child_generator = Some(LINK_CHILD);
    link.parent_position_copy = true;
    // A cycle back to the child ends there.
    link.immediate_generators[0] = Some(CHILD);
    let mut assets = synthetic_assets(parent, PARENT);
    for (name, def) in [
        (CHILD, child),
        (LINK, link),
        (LINK_CHILD, synthetic_attached_def()),
    ] {
        assets.particle_defs.insert(name, def);
    }
    let mut app = ticking_app();
    let skeleton = synthetic_skeleton();
    let pose = synthetic_pose(&skeleton);
    let actor = spawn_posed_actor(&mut app, &skeleton, &pose, Vec3::ZERO);
    app.world_mut().entity_mut(actor).insert(assets);
    app.world_mut().write_message(SchedulerStageEvent {
        identity: Default::default(),
        actor,
        target: None,
        stage: particle_stage(PARENT),
        scheduler: *b"main",
    });
    run(&mut app, 1);
    let sim = app.world().resource::<ParticleSimulator>();
    assert_linked(sim, CHILD, LINK);
    let [child, link] = [CHILD, LINK].map(|name| named(sim, name)[0]);
    assert_eq!(
        particle_world(link, &link.particles[0]),
        particle_world(child, &child.particles[0]),
        "the link's element is born on its parent's"
    );
    assert_eq!(
        named(sim, LINK_CHILD).len(),
        named(sim, LINK)
            .iter()
            .map(|g| g.particles.len())
            .sum::<usize>()
    );
}

/// A child born in a long frame counts that whole frame on its emission clock in both of its
/// birth updates, as at 30 FPS it counts one tick in each. Its first birth needs no wait.
#[test]
fn a_childs_births_in_its_birth_frame_follow_the_frame_delta() {
    for (frames, births) in [(2.0, 5), (8.0, 17)] {
        let mut parent = synthetic_attached_def();
        parent.child_generator = Some(CHILD);
        let mut child = synthetic_attached_def();
        child.frames_per_emission = 1.0;
        let mut assets = synthetic_assets(parent, PARENT);
        assets.particle_defs.insert(CHILD, child);
        let mut app = ticking_app();
        let skeleton = synthetic_skeleton();
        let pose = synthetic_pose(&skeleton);
        let actor = spawn_posed_actor(&mut app, &skeleton, &pose, Vec3::ZERO);
        app.world_mut().entity_mut(actor).insert(assets);
        app.world_mut().write_message(SchedulerStageEvent {
            identity: Default::default(),
            actor,
            target: None,
            stage: particle_stage(PARENT),
            scheduler: *b"main",
        });
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f32(frames / ROUTINE_FPS));
        app.update();
        let sim = app.world().resource::<ParticleSimulator>();
        let children = named(sim, CHILD);
        assert_eq!(children.len(), 1);
        assert_eq!(children[0].elements_emitted, births, "{frames} frames");
    }
}

/// A linked element copies its parent element with its own parent-copy blocks, and its position
/// track starts at the copied place.
#[test]
fn a_linked_element_copies_its_parent_and_tracks_from_there() {
    const PARENT_POSITION: Vec3 = Vec3::new(1.0, 2.0, 3.0);
    const TRACK_END: f32 = -0.7;
    let mut parent = live(def(ROUTINE_FPS, ROUTINE_FPS, 0), 0.0);
    parent.entity = Entity::from_bits(1);
    parent.setup_position = PARENT_POSITION;
    parent.def.init_rotation = [0.1, 0.2, 0.3];
    parent.def.init_scale = [2.0, 3.0, 4.0];
    let mut link = live(def(ROUTINE_FPS, ROUTINE_FPS, 0), 0.0);
    link.entity = Entity::from_bits(2);
    link.immediate_parent = Some(parent.entity);
    link.stopped = true;
    link.def.parent_position_copy = true;
    link.def.parent_rotate = true;
    link.def.parent_scale = true;
    link.tracks.position_y = Some(KeyFrameTrack {
        curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
        points: vec![(0.0, 0.0), (1.0, TRACK_END)],
    });
    let mut sim = ParticleSimulator {
        generators: vec![link, parent],
        ..default()
    };
    advance_simulator(&mut sim, 1.0);
    let [link, parent] = sim.generators.as_slice() else {
        panic!("both generators stay");
    };
    let (element, from) = (&link.particles[0], &parent.particles[0]);
    assert_eq!(track_local(link, element, 0.0), from.pos);
    let end = from.pos + Vec3::Y * TRACK_END * link.vel_basis.y;
    assert!(track_local(link, element, 1.0).distance(end) < 1e-5);
    assert_eq!(element.rotation, from.rotation);
    assert_eq!((element.scale, element.scale_z), (from.scale, from.scale_z));
    assert!(link.anchor.is_none());
}

/// Seismostomp's two rock boxes: `st00` is born 1.2 below its frame's origin, and its link `st01`
/// copies that place and its random turn. The heights are the reference census
/// (docs/linked-generator-anchor-static-read-implement-2d89-w37-20261228.json).
#[test]
fn real_seismostomp_rocks_rise_from_one_birth_position() {
    const SEISMOSTOMP_FILE: u32 = 50408;
    const ROCK: [u8; 4] = *b"st00";
    const LIFE_FRAMES: f32 = 40.0;
    /// Element age in frames, then the DAT-frame heights of `st00` and `st01`.
    const REFERENCE: [(f32, f32, f32); 3] = [
        (6.0, 0.499_891, 0.895_731),
        (22.0, 0.520_479, 0.5),
        (34.0, 0.573_493, 0.614_463),
    ];
    let Some(assets) = retail_assets(SEISMOSTOMP_FILE) else {
        return;
    };
    let mut app = ticking_app();
    let skeleton = synthetic_skeleton();
    let pose = synthetic_pose(&skeleton);
    let caster = spawn_posed_actor(&mut app, &skeleton, &pose, Vec3::ZERO);
    let target = spawn_posed_actor(&mut app, &skeleton, &pose, Vec3::new(4.0, 0.0, 0.0));
    app.world_mut().entity_mut(caster).insert(assets);
    app.world_mut().write_message(SchedulerStageEvent {
        identity: Default::default(),
        actor: caster,
        target: Some(target),
        stage: particle_stage(ROCK),
        scheduler: *b"trg0",
    });
    run(&mut app, 1);
    let sim = app.world().resource::<ParticleSimulator>();
    let [rock, link] = sim.generators.as_slice() else {
        panic!("st00 starts one link");
    };
    assert_eq!(link.immediate_parent, Some(rock.entity));
    let (from, element) = (&rock.particles[0], &link.particles[0]);
    assert_eq!(element.rotation, from.rotation);
    for (age, rock_height, link_height) in REFERENCE {
        for (g, p, height) in [(rock, from, rock_height), (link, element, link_height)] {
            let y = track_local(g, p, age / LIFE_FRAMES).y * g.vel_basis.y;
            assert!((y - height).abs() < 1e-3, "age {age}: {y}, not {height}");
        }
    }
}

/// Mandragora's Wild Oats: `ben0` flies to the target and expires into `hit1`, which links the
/// glow `pou0`, whose elements each start the smoke `smk0`.
#[test]
fn real_wild_oats_draws_its_impact_glow_and_smoke() {
    const WILD_OATS_FILE: u32 = 3946;
    const SEED: [u8; 4] = *b"ben0";
    const HIT: [u8; 4] = *b"hit1";
    const GLOW: [u8; 4] = *b"pou0";
    const SMOKE: [u8; 4] = *b"smk0";
    const TICKS: usize = 90;
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let Ok(loc) = root.resolve(WILD_OATS_FILE) else {
        return;
    };
    let bytes = std::fs::read(loc.path_under(&root)).unwrap();
    let (schedulers, assets, _) = crate::scheduler_runtime::parse_action_bytes(&bytes);
    let stage = schedulers
        .iter()
        .flat_map(|s| &s.stages)
        .find(|t| t.stage.kind == StageKind::Particle && t.stage.id == SEED)
        .copied()
        .expect("a routine starts ben0");

    let mut app = ticking_app();
    let skeleton = synthetic_skeleton();
    let pose = synthetic_pose(&skeleton);
    let caster = spawn_posed_actor(&mut app, &skeleton, &pose, Vec3::ZERO);
    let target = spawn_posed_actor(&mut app, &skeleton, &pose, Vec3::new(4.0, 0.0, 0.0));
    app.world_mut().entity_mut(caster).insert(assets);
    app.world_mut().write_message(SchedulerStageEvent {
        identity: Default::default(),
        actor: caster,
        target: Some(target),
        stage,
        scheduler: *b"cst0",
    });
    let (mut glow_peak, mut smoke_peak) = (0, 0);
    for _ in 0..TICKS {
        run(&mut app, 1);
        let sim = app.world().resource::<ParticleSimulator>();
        let live = |name| {
            named(sim, name)
                .iter()
                .map(|g| g.particles.len())
                .sum::<usize>()
        };
        glow_peak = glow_peak.max(live(GLOW));
        smoke_peak = smoke_peak.max(live(SMOKE));
    }
    let sim = app.world().resource::<ParticleSimulator>();
    assert_linked(sim, HIT, GLOW);
    assert!(glow_peak > 0);
    assert!(
        smoke_peak > glow_peak,
        "smoke {smoke_peak}, glow {glow_peak}"
    );
    let glows: u32 = named(sim, GLOW).iter().map(|g| g.elements_emitted).sum();
    assert_eq!(named(sim, SMOKE).len(), glows as usize);
}

/// Blade: Ten: the routine starts `g00c`, whose child `g0cc` bears `g008`, and every element of
/// `g008` emits its link `g009`.
#[test]
fn real_blade_ten_emits_the_link_of_a_grandchild_generator() {
    const BLADE_TEN_FILE: u32 = 35689;
    const SEED: [u8; 4] = *b"g00c";
    const GLOW: [u8; 4] = *b"g008";
    const LINKED: [u8; 4] = *b"g009";
    // Past several `g008` periods and before its first element expires.
    const TICKS: usize = 20;
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let Ok(loc) = root.resolve(BLADE_TEN_FILE) else {
        return;
    };
    let bytes = std::fs::read(loc.path_under(&root)).unwrap();
    let (schedulers, assets, _) = crate::scheduler_runtime::parse_action_bytes(&bytes);
    let stage = schedulers
        .iter()
        .flat_map(|s| &s.stages)
        .find(|t| t.stage.kind == StageKind::Particle && t.stage.id == SEED)
        .copied()
        .expect("a routine starts g00c");

    let mut app = ticking_app();
    let skeleton = synthetic_skeleton();
    let pose = synthetic_pose(&skeleton);
    let caster = spawn_posed_actor(&mut app, &skeleton, &pose, Vec3::ZERO);
    let target = spawn_posed_actor(&mut app, &skeleton, &pose, Vec3::new(4.0, 0.0, 0.0));
    app.world_mut().entity_mut(caster).insert(assets);
    app.world_mut().write_message(SchedulerStageEvent {
        identity: Default::default(),
        actor: caster,
        target: Some(target),
        stage,
        scheduler: *b"main",
    });
    run(&mut app, TICKS);
    assert_linked(app.world().resource::<ParticleSimulator>(), GLOW, LINKED);
}

const KING_RANPERRES_TOMB_FILE: u32 = 290;
const APPARATUS_MONITOR: [u8; 4] = *b"mt_d";

/// The Strange Apparatus monitor of zone 190: each child generator of its effect directory links
/// an MMB of the enclosing directory, and the glyph ones take the 4-bit texture `ji`.
#[test]
fn real_apparatus_monitor_children_draw_their_mmb_meshes() {
    const CHILDREN: [[u8; 4]; 4] = [*b"moj2", *b"mnt2", *b"fuc2", *b"fut2"];
    let Some(assets) = retail_assets(KING_RANPERRES_TOMB_FILE) else {
        return;
    };
    let mut images = Assets::<Image>::default();
    let mut mats = Assets::<FfxiParticleMaterial>::default();
    for name in CHILDREN {
        let def = assets.particle_defs_by_dir[&(APPARATUS_MONITOR, name)];
        let child = crate::particle_sim::child_links::drawable_child(
            &def,
            &assets,
            None,
            ChunkLabel {
                directory: APPARATUS_MONITOR,
                name,
            },
            None,
            &mut images,
            &mut mats,
            &mut std::collections::HashSet::new(),
        )
        .unwrap_or_else(|| panic!("{} draws a mesh", String::from_utf8_lossy(&name)));
        let ChildPayload::Draw(draw) = child.payload else {
            panic!("{} is a drawn child", String::from_utf8_lossy(&name));
        };
        assert!(!draw.template.positions.is_empty());
        assert_eq!(
            draw.draw_path,
            D3mDrawPath::Mmb,
            "{} binds its texture",
            String::from_utf8_lossy(&name)
        );
    }
}

/// The glyph text `moj2` has no alpha of its own. It starts as `moji` ends, and its sec2 0x48 takes
/// the alpha that the track of `moji` reached
/// (docs/parent-colour-copy-static-read-implement-2d89-w35-20261228.json).
#[test]
fn real_apparatus_glyphs_keep_the_alpha_their_parent_faded_to() {
    const REFERENCE_ALPHA: f32 = 0x82 as f32 / 255.0;
    let Some(assets) = retail_assets(KING_RANPERRES_TOMB_FILE) else {
        return;
    };
    let def_of = |name: [u8; 4]| assets.particle_defs_by_dir[&(APPARATUS_MONITOR, name)];
    let (parent_def, child_def) = (def_of(*b"moji"), def_of(*b"moj2"));
    let mut parent = live(parent_def, 0.0);
    parent.tracks = GeneratorTracks::resolve(&parent_def, APPARATUS_MONITOR, &assets, None);
    emit(&mut parent, parent_def.max_life_frames);
    parent.particles[0].age_frames = parent_def.max_life_frames;
    let mut child = anchored_child(&parent, child_def);
    child.draw_path = D3mDrawPath::Mmb;
    let draw = particle_draw(&child, &child.particles[0], &CelestialClock::default());
    assert_eq!(child_def.init_color[3], 0.0);
    assert!((draw.factor_alpha - expected_factor_alpha(REFERENCE_ALPHA)).abs() < 1e-3);
}

const PROMYVION_DEM: u16 = 18;

/// An app that ticks the zone generator `name` of Promyvion-Dem's `directory`, in camera range.
/// `None` without an install.
fn promyvion_dem_generator(directory: [u8; 4], name: [u8; 4]) -> Option<App> {
    let file_id = ffxi_dat::zone_dat::zone_id_to_mzb_file_id(PROMYVION_DEM)?;
    let zone = retail_assets(file_id)?;
    let global = retail_assets(kuluu_render_gfx::action_assets::GLOBAL_EFFECT_DIR_FILE_ID)?;
    let def = zone.particle_defs_by_dir[&(directory, name)];
    let mut app = ticking_app();
    app.world_mut()
        .run_system_once(
            move |mut meshes: ResMut<Assets<Mesh>>,
                  mut mats: ResMut<Assets<FfxiParticleMaterial>>,
                  mut images: ResMut<Assets<Image>>,
                  mut sim: ResMut<ParticleSimulator>,
                  mut commands: Commands| {
                spawn_zone_particle_generator(
                    def,
                    &zone,
                    Some(&global),
                    Vec3::ZERO,
                    ZoneGeneratorOptions {
                        directory,
                        ..Default::default()
                    },
                    &mut meshes,
                    &mut mats,
                    &mut images,
                    &mut sim,
                    &mut commands,
                )
                .expect("the generator draws its mesh");
                // The camera range test runs in the mesh sync, which this app does not have.
                sim.generators[0].emit_culled = false;
            },
        )
        .unwrap();
    Some(app)
}

/// Promyvion-Dem's glowing orbs: the zone generator `oy22` beside the light `se25` starts the
/// `kod1` of its own directory, an MMB, and that one's chain down to `kod4`. Other directories
/// of the file hold other generators with these ids.
#[test]
fn real_promyvion_orb_binds_the_child_chain_of_its_own_directory() {
    const DIRECTORY: [u8; 4] = *b"khu1";
    const PARENT: [u8; 4] = *b"oy22";
    const CHAIN: [[u8; 4]; 4] = [*b"kod1", *b"kod2", *b"kod3", *b"kod4"];
    let Some(app) = promyvion_dem_generator(DIRECTORY, PARENT) else {
        return;
    };
    let sim = app.world().resource::<ParticleSimulator>();
    let mut factories = &sim.generators[0].child_factories;
    for name in CHAIN {
        let [factory] = factories.as_slice() else {
            panic!("{} is the one child", String::from_utf8_lossy(&name));
        };
        assert_eq!(factory.name, name);
        assert_eq!(factory.placement, ChildPlacement::Element);
        let ChildPayload::Draw(draw) = &factory.payload else {
            panic!("{} is a drawn child", String::from_utf8_lossy(&name));
        };
        assert_eq!(draw.label.directory, DIRECTORY);
        assert!(!draw.template.positions.is_empty());
        factories = &factory.children;
    }
    assert!(factories.is_empty());
}

/// `o105` of `kso1` renews its light each 1998 frames and the light lives 2000. The child `kod1`
/// has the same period and life, so each child generator bears a second orb just before its light
/// ends, and that orb stays beside the next light's own. A stalled frame does not change this.
#[test]
fn real_promyvion_overlapping_light_shows_two_orbs() {
    const STALL_SECS: f32 = 14.0 / 60.0;
    for stalled in [false, true] {
        let Some(mut app) = promyvion_dem_generator(*b"kso1", *b"o105") else {
            return;
        };
        let live = |app: &App| {
            let sim = app.world().resource::<ParticleSimulator>();
            let orbs: usize = named(sim, *b"kod1").iter().map(|g| g.particles.len()).sum();
            (sim.generators[0].particles.len(), orbs)
        };
        run(&mut app, 500);
        assert_eq!(live(&app), (1, 1), "the first light has one orb");
        if stalled {
            run_frame(&mut app, STALL_SECS);
        }
        run(&mut app, 520);
        assert_eq!(live(&app), (1, 2), "stalled: {stalled}");
    }
}

/// `oyk2` of `kdnr` lives 300 frames and the period of its `kod1` is 338, so each child generator
/// gives one burst, of two orbs.
#[test]
fn real_promyvion_short_light_gives_one_burst_of_orbs() {
    let Some(mut app) = promyvion_dem_generator(*b"kdnr", *b"oyk2") else {
        return;
    };
    run(&mut app, 200);
    let sim = app.world().resource::<ParticleSimulator>();
    let children = named(sim, *b"kod1");
    assert!(children.len() > 1);
    assert!(children.iter().all(|g| g.elements_emitted == 2));
}
