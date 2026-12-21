//! The Geomancer Indi aura: a ground effect around each character whose Indi aura bit is set.
//!
//! FFXiMain.dll 30261102_0 (static research, Bead kuluu-next-ptu4.1) keys the aura on the bit
//! that s2c 0x037 and 0x00D carry, not on the Colure Active status. While the bit is set and
//! no aura runs, the client builds a prop actor at the caster from file 52211 + element and
//! plays its `init` (`init` -> `star` -> `eff0`). When the bit clears, the prop plays `dead`,
//! which fades the endless generators, and the prop goes 90 frames later. A new element or
//! size while the bit stays set destroys the prop at once, and the next pass builds a new one.
//!
//! Kuluu runs each aura on its own host entity, which follows the caster's transform. The
//! host's generators end when it despawns, as the reference prop's do. The prop's model scale
//! is the file's Cib scale for the size (37, 75, 112 or 151 percent in every aura file). The
//! aura generators fit to the caster, here the prop, so they read the prop skeleton's first
//! bounding box times that scale. The host carries that box as [`EffectHostBounds`]. Two
//! parts are open: whether the reference prop follows a moving caster each frame (Kuluu
//! follows), and the Config > Effects admission rule, which Kuluu does not apply.

use super::*;
#[cfg(not(target_arch = "wasm32"))]
use crate::particle_sim::EffectHostBounds;

#[cfg(not(target_arch = "wasm32"))]
/// The aura file of element 0 (ally fire). Each element and side has its own file: ally
/// elements 0..=7 at 52211..=52218, enemy elements 8..=15 at 52219..=52226.
pub const GEO_INDI_FIRST_FILE: u32 = 52211;

#[cfg(not(target_arch = "wasm32"))]
/// Routine frames between the `dead` start and the prop's release (the reference counts
/// 0x5A).
const RETIRE_FRAMES: f32 = 90.0;

#[cfg(not(target_arch = "wasm32"))]
/// The routine the prop plays at creation.
const START_ROUTINE: [u8; 4] = *b"init";

#[cfg(not(target_arch = "wasm32"))]
/// The routine the prop plays when the aura bit clears.
const END_ROUTINE: [u8; 4] = *b"dead";

/// Starts, ends and releases the Indi aura of each tracked character. Needs
/// [`SchedulerRuntimePlugin`], which owns the routine cache and the routine tick. The wasm
/// build has no routine cache, so there the plugin does nothing.
pub struct GeoIndiAuraPlugin;

impl Plugin for GeoIndiAuraPlugin {
    fn build(&self, app: &mut App) {
        #[cfg(not(target_arch = "wasm32"))]
        app.init_resource::<GeoIndiAuras>().add_systems(
            Update,
            sync_geo_indi_auras
                .after(poll_action_dat_tasks)
                .before(tick_active_schedulers),
        );
        #[cfg(target_arch = "wasm32")]
        let _ = app;
    }
}

#[cfg(not(target_arch = "wasm32"))]
/// The model a prop effect file carries: its skeleton's first bounding box and its Cib.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PropModel {
    /// The box x extent.
    width: f32,
    /// The box y extent.
    height: f32,
    cib: Option<ffxi_dat::cib::Cib>,
}

#[cfg(not(target_arch = "wasm32"))]
impl PropModel {
    /// The model of the first skeleton in `tree`, or None for a file with no skeleton box.
    pub fn of_tree(tree: &ffxi_dat::chunk::ChunkNode<'_>) -> Option<Self> {
        let skeleton = first_chunk(tree, ffxi_dat::kind::ChunkKind::Bone as u8)?;
        let skeleton = ffxi_dat::skel::parse(
            ffxi_dat::datid::DatId::from_name(&skeleton.name),
            skeleton.data,
        );
        let b = skeleton.bounding_boxes.first()?;
        let cib = first_chunk(tree, ffxi_dat::kind::ChunkKind::Cib as u8)
            .and_then(|c| ffxi_dat::cib::Cib::parse(c.name, c.data).ok());
        Some(PropModel {
            width: (b.x_max - b.x_min).abs(),
            height: (b.y_max - b.y_min).abs(),
            cib,
        })
    }

    /// The box at the model scale for the aura `size`.
    pub fn host_bounds(&self, size: u8) -> EffectHostBounds {
        let scale = self.cib.map_or(1.0, |cib| cib.scale_factor(size));
        EffectHostBounds {
            width: self.width * scale,
            height: self.height * scale,
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
/// The first chunk of `kind` in `tree`, depth first.
fn first_chunk<'a>(
    tree: &ffxi_dat::chunk::ChunkNode<'a>,
    kind: u8,
) -> Option<ffxi_dat::chunk::Chunk<'a>> {
    if tree.chunk.kind == kind {
        return Some(tree.chunk);
    }
    tree.children.iter().find_map(|c| first_chunk(c, kind))
}

#[cfg(not(target_arch = "wasm32"))]
/// The aura file of `element`.
pub fn geo_indi_file(element: u8) -> u32 {
    GEO_INDI_FIRST_FILE + u32::from(element & 0x0F)
}

#[cfg(not(target_arch = "wasm32"))]
/// One running aura.
#[derive(Debug, Clone, Copy, PartialEq)]
struct AuraRun {
    element: u8,
    size: u8,
    /// The routine-clock time at which the prop goes, once `dead` started.
    retire_at: Option<f32>,
}

#[cfg(not(target_arch = "wasm32"))]
/// What one pass does to one character's aura.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AuraStep {
    /// Build the prop for this element and play `init`.
    Start { id: u32, element: u8 },
    /// Play `dead` on the prop.
    End { id: u32, element: u8 },
    /// Release the prop at once.
    Release { id: u32 },
}

#[cfg(not(target_arch = "wasm32"))]
/// Moves `running` one pass toward `wanted` at routine-clock time `now`, and returns the
/// steps in order. `tracked` says whether a character is drawn; an aura of a character that
/// is gone is released with no `dead`.
fn plan_aura_steps(
    running: &mut HashMap<u32, AuraRun>,
    wanted: &[kuluu_snapshot::GeoIndiAura],
    tracked: impl Fn(u32) -> bool,
    now: f32,
) -> Vec<AuraStep> {
    let mut steps = Vec::new();
    let mut ids: Vec<u32> = running.keys().copied().collect();
    ids.sort_unstable();
    for id in ids {
        let run = running[&id];
        let want = wanted.iter().find(|w| w.id == id).filter(|_| tracked(id));
        let release = match (want, run.retire_at) {
            _ if !tracked(id) => true,
            (Some(w), None) => w.element != run.element || w.size != run.size,
            // The bit came back during the countdown: build a fresh prop.
            (Some(_), Some(_)) => true,
            (None, None) => {
                steps.push(AuraStep::End {
                    id,
                    element: run.element,
                });
                running.insert(
                    id,
                    AuraRun {
                        retire_at: Some(now + RETIRE_FRAMES),
                        ..run
                    },
                );
                false
            }
            (None, Some(at)) => now >= at,
        };
        if release {
            steps.push(AuraStep::Release { id });
            running.remove(&id);
        }
    }
    for w in wanted {
        if running.contains_key(&w.id) || !tracked(w.id) {
            continue;
        }
        steps.push(AuraStep::Start {
            id: w.id,
            element: w.element,
        });
        running.insert(
            w.id,
            AuraRun {
                element: w.element,
                size: w.size,
                retire_at: None,
            },
        );
    }
    steps
}

#[cfg(not(target_arch = "wasm32"))]
/// The aura props by character server id.
#[derive(Resource, Default)]
pub struct GeoIndiAuras {
    running: HashMap<u32, AuraRun>,
    /// The host entity of each running aura, once its file has loaded.
    hosts: HashMap<u32, Entity>,
    /// Routine-clock seconds since the plugin started.
    clock: f32,
}

#[cfg(not(target_arch = "wasm32"))]
/// Marks the host entity of one character's Indi aura.
#[derive(Component, Debug, Clone, Copy)]
pub struct GeoIndiAuraHost {
    /// The caster's server id.
    pub caster_id: u32,
}

#[cfg(not(target_arch = "wasm32"))]
/// The routine `name` of a parsed aura file, flattened to run with its own assets.
fn aura_routine(
    parsed: &ParsedActionDat,
    global: Option<&GlobalEffectDir>,
    name: &[u8; 4],
) -> Option<ActiveScheduler> {
    let mut lookup = RoutineLookup::new().with_dat(&parsed.schedulers);
    if let Some(g) = global {
        lookup = lookup.with_dat(&g.schedulers);
    }
    let active = ActiveScheduler::effects_only(&lookup, name)?;
    Some(active.with_assets(Arc::clone(&parsed.assets)))
}

#[cfg(not(target_arch = "wasm32"))]
/// Follows the snapshot's Indi auras: builds a host when an aura starts, plays `dead` on it
/// when the aura ends, and despawns it 90 routine frames later. A host also follows its
/// caster's transform each frame.
fn sync_geo_indi_auras(
    (scene, tracked, time, global): (
        Res<kuluu_render_core::snapshot::SceneState>,
        Res<kuluu_render_actors::scene::TrackedEntities>,
        Res<Time>,
        Option<Res<GlobalEffectDir>>,
    ),
    mut cache: ResMut<ActionDatCache>,
    mut auras: ResMut<GeoIndiAuras>,
    q_caster: Query<&Transform, Without<GeoIndiAuraHost>>,
    mut q_host: Query<(&GeoIndiAuraHost, &mut Transform)>,
    mut q_scheds: Query<&mut ActiveSchedulers>,
    mut commands: Commands,
) {
    let auras = &mut *auras;
    auras.clock += time.delta_secs() * kuluu_render_core::frame_clock::ROUTINE_FPS;
    let steps = plan_aura_steps(
        &mut auras.running,
        &scene.snapshot.geo_indi_auras,
        |id| tracked.by_id.contains_key(&id),
        auras.clock,
    );
    for step in steps {
        match step {
            AuraStep::Release { id } => {
                if let Some(host) = auras.hosts.remove(&id) {
                    commands.entity(host).try_despawn();
                }
            }
            AuraStep::End { id, element } => {
                let Some(&host) = auras.hosts.get(&id) else {
                    continue;
                };
                let Some(parsed) = cache.lru.get_and_promote(geo_indi_file(element)) else {
                    continue;
                };
                let Some(dead) = aura_routine(&parsed, global.as_deref(), &END_ROUTINE) else {
                    continue;
                };
                if let Ok(mut scheds) = q_scheds.get_mut(host) {
                    scheds.push(dead);
                }
            }
            AuraStep::Start { element, .. } => cache.request(geo_indi_file(element)),
        }
    }
    // Build the host of each started aura whose file has loaded.
    let mut waiting: Vec<(u32, u8, u8)> = auras
        .running
        .iter()
        .filter(|(id, run)| run.retire_at.is_none() && !auras.hosts.contains_key(id))
        .map(|(&id, run)| (id, run.element, run.size))
        .collect();
    waiting.sort_unstable();
    for (id, element, size) in waiting {
        let Some(&caster) = tracked.by_id.get(&id) else {
            continue;
        };
        let Ok(caster_xf) = q_caster.get(caster) else {
            continue;
        };
        let file = geo_indi_file(element);
        let Some(parsed) = cache.lru.get_and_promote(file) else {
            cache.request(file);
            continue;
        };
        let Some(init) = aura_routine(&parsed, global.as_deref(), &START_ROUTINE) else {
            continue;
        };
        let mut host = commands.spawn((
            Name::new("geo indi aura"),
            GeoIndiAuraHost { caster_id: id },
            *caster_xf,
            ActiveSchedulers::one(init),
        ));
        let bounds = parsed.prop_model.map(|model| model.host_bounds(size));
        if let Some(bounds) = bounds {
            host.insert(bounds);
        }
        info!("Indi aura start: caster {id:#x} element {element} size {size} bounds {bounds:?}");
        let host = host.id();
        auras.hosts.insert(id, host);
    }
    for (host, mut xf) in &mut q_host {
        let caster_xf = tracked
            .by_id
            .get(&host.caster_id)
            .and_then(|&caster| q_caster.get(caster).ok());
        if let Some(caster_xf) = caster_xf {
            *xf = *caster_xf;
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod geo_indi_tests {
    use super::*;

    const CASTER: u32 = 0x0100_0042;

    fn aura(element: u8, size: u8) -> kuluu_snapshot::GeoIndiAura {
        kuluu_snapshot::GeoIndiAura {
            id: CASTER,
            element,
            size,
        }
    }

    #[test]
    fn each_element_and_side_has_its_own_file() {
        assert_eq!(geo_indi_file(0), 52211);
        assert_eq!(geo_indi_file(7), 52218);
        assert_eq!(geo_indi_file(8), 52219);
        assert_eq!(geo_indi_file(15), 52226);
    }

    #[test]
    fn an_aura_starts_ends_with_dead_and_goes_after_90_frames() {
        let mut running = HashMap::new();
        let on = [aura(0, 1)];
        assert_eq!(
            plan_aura_steps(&mut running, &on, |_| true, 0.0),
            [AuraStep::Start {
                id: CASTER,
                element: 0
            }]
        );
        assert!(plan_aura_steps(&mut running, &on, |_| true, 10.0).is_empty());
        assert_eq!(
            plan_aura_steps(&mut running, &[], |_| true, 20.0),
            [AuraStep::End {
                id: CASTER,
                element: 0
            }]
        );
        assert!(plan_aura_steps(&mut running, &[], |_| true, 109.0).is_empty());
        assert_eq!(
            plan_aura_steps(&mut running, &[], |_| true, 110.0),
            [AuraStep::Release { id: CASTER }]
        );
        assert!(running.is_empty());
    }

    #[test]
    fn a_new_element_or_size_replaces_the_aura_at_once() {
        let mut running = HashMap::new();
        plan_aura_steps(&mut running, &[aura(0, 1)], |_| true, 0.0);
        assert_eq!(
            plan_aura_steps(&mut running, &[aura(0, 2)], |_| true, 1.0),
            [
                AuraStep::Release { id: CASTER },
                AuraStep::Start {
                    id: CASTER,
                    element: 0
                }
            ]
        );
        assert_eq!(
            plan_aura_steps(&mut running, &[aura(3, 2)], |_| true, 2.0),
            [
                AuraStep::Release { id: CASTER },
                AuraStep::Start {
                    id: CASTER,
                    element: 3
                }
            ]
        );
    }

    #[test]
    fn a_caster_that_leaves_releases_its_aura_without_dead() {
        let mut running = HashMap::new();
        plan_aura_steps(&mut running, &[aura(0, 1)], |_| true, 0.0);
        assert_eq!(
            plan_aura_steps(&mut running, &[aura(0, 1)], |_| false, 1.0),
            [AuraStep::Release { id: CASTER }]
        );
        assert!(plan_aura_steps(&mut running, &[aura(0, 1)], |_| false, 2.0).is_empty());
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod geo_indi_dat_tests {
    use super::*;

    /// The stages a routine of `file` flattens to, as (frame, kind, id) lines.
    fn flattened(root: &Arc<ffxi_dat::DatRoot>, file: u32, name: &[u8; 4]) -> Vec<String> {
        let parsed = load_action_dat(Some(Arc::clone(root)), file);
        let lookup = RoutineLookup::new().with_dat(&parsed.schedulers);
        let Some(active) = ActiveScheduler::effects_only(&lookup, name) else {
            return Vec::new();
        };
        active
            .stages
            .iter()
            .map(|t| {
                format!(
                    "{:>4} {:?}/{:#x} {}",
                    t.frame,
                    t.stage.kind,
                    t.stage.raw_type,
                    String::from_utf8_lossy(&t.stage.id)
                )
            })
            .collect()
    }

    /// Ally fire `init` reaches `eff0`'s generators through `star`, and `dead` reaches the
    /// `stop` fades. Self-skips without a real install.
    #[test]
    fn fire_aura_init_starts_the_eff0_generators() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let root = Arc::new(root);
        let init = flattened(&root, geo_indi_file(0), &START_ROUTINE);
        eprintln!("52211 init:\n{}", init.join("\n"));
        for generator in ["oya1", "fla1", "sen8", "sen9"] {
            assert!(
                init.iter()
                    .any(|line| line.contains("Particle") && line.ends_with(generator)),
                "52211 init lacks {generator}"
            );
        }
        let parsed = load_action_dat(Some(Arc::clone(&root)), geo_indi_file(0));
        let mut kinds: Vec<_> = parsed
            .assets
            .generators
            .values()
            .map(|g| format!("{}:{:#x}", String::from_utf8_lossy(&g.name), g.effect_type))
            .collect();
        kinds.sort();
        eprintln!("52211 generators: {}", kinds.join(" "));
        let model = parsed
            .prop_model
            .expect("52211 carries the toum prop skeleton");
        assert_eq!(
            model.host_bounds(1),
            EffectHostBounds {
                width: 6.0,
                height: 1.5
            },
            "size 1 is the 8 x 2 box at 75 percent"
        );
        let dead = flattened(&root, geo_indi_file(0), &END_ROUTINE);
        eprintln!("52211 dead:\n{}", dead.join("\n"));
        assert!(!dead.is_empty());
    }

    /// The generator directory of each Luopan model 2850..=2865 (w45 spec item 9): ally fire
    /// through dark, then enemy fire through dark.
    const LUOPAN_DIRS: [&str; 16] = [
        "gsfa", "gsic", "gswi", "gsgr", "gsel", "gswa", "gsli", "gsda", "gsjf", "gsji", "gsjw",
        "gsjg", "gsje", "gsjw", "gsjl", "gsjd",
    ];

    /// A Luopan model selects its own element file and generator directory. The LSB server script
    /// geomancer.lua maps spell 809 Geo-Fury to model 2850 and spell 811 Geo-Acumen to model 2851;
    /// the client sees the model id, and the NPC formula maps it to the file. Self-skips without a
    /// real install.
    #[test]
    fn luopan_model_selects_its_own_element_file_and_directory() {
        use kuluu_render_actors::look_resolver::npc_dat_id;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let root = Arc::new(root);
        for (spell, model) in [(809u16, 2850u16), (811, 2851), (801, 2852), (815, 2865)] {
            let file = npc_dat_id(model);
            let index = usize::from(model - 2850);
            assert_eq!(file, 53145 + index as u32, "spell {spell} model {model}");
            let parsed = load_action_dat(Some(Arc::clone(&root)), file);
            let lookup = RoutineLookup::new().with_dat(&parsed.schedulers);
            let active =
                ActiveScheduler::effects_only(&lookup, b"init").expect("luopan init routine");
            let dirs: std::collections::BTreeSet<String> = active
                .stages
                .iter()
                .filter(|t| {
                    matches!(
                        t.stage.kind,
                        StageKind::Particle | StageKind::GeneratorHandOff
                    )
                })
                .map(|t| String::from_utf8_lossy(&t.stage.local_dir).to_string())
                .collect();
            assert_eq!(
                dirs,
                [LUOPAN_DIRS[index].to_string()].into_iter().collect(),
                "spell {spell} model {model} file {file}"
            );
            assert!(
                parsed
                    .assets
                    .particle_defs_by_dir
                    .keys()
                    .any(|(dir, _)| *dir == LUOPAN_DIRS[index].as_bytes()),
                "file {file} lacks a generator in {}",
                LUOPAN_DIRS[index]
            );
        }
        for (index, dir) in LUOPAN_DIRS.iter().enumerate() {
            let model = 2850 + index as u16;
            assert_eq!(npc_dat_id(model), 53145 + index as u32, "model {model}");
            let parsed = load_action_dat(Some(Arc::clone(&root)), 53145 + index as u32);
            let lookup = RoutineLookup::new().with_dat(&parsed.schedulers);
            let active =
                ActiveScheduler::effects_only(&lookup, b"init").expect("luopan init routine");
            assert!(
                active.stages.iter().any(|t| {
                    matches!(
                        t.stage.kind,
                        StageKind::Particle | StageKind::GeneratorHandOff
                    ) && t.stage.local_dir == dir.as_bytes()
                }),
                "model {model} init lacks a {dir} generator stage"
            );
        }
    }

    /// The Geo-Fury Luopan file 53145 resolves its generators in gsfa. The 53151 file (model
    /// 2856, light) falls back to gsli for a gsfa query, so a rebuilt 53145 `init` must carry
    /// its own model DAT assets rather than the wire entity's first writer.
    #[test]
    fn luopan_init_assets_select_gsfa_over_the_old_gsli_file() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let root = Arc::new(root);
        let gsfa = load_action_dat(Some(Arc::clone(&root)), 53145);
        let gsli = load_action_dat(Some(Arc::clone(&root)), 53151);
        let (dir, _) = gsfa
            .assets
            .particle_def_scoped(*b"gsfa", b"gl06")
            .expect("53145 holds gsfa gl06");
        assert_eq!(dir, *b"gsfa");
        let (stale_dir, _) = gsli
            .assets
            .particle_def_scoped(*b"gsfa", b"gl06")
            .expect("53151 falls back to its file-wide gl06");
        assert_eq!(stale_dir, *b"gsli");
        let init = ActiveScheduler::effects_only(
            &RoutineLookup::new().with_dat(&gsfa.schedulers),
            b"init",
        )
        .expect("53145 init");
        let scheds = ActiveSchedulers::one(init.with_assets(Arc::clone(&gsfa.assets)));
        let instance = scheds.routines[0].instance;
        assert!(
            scheds.routine_assets(instance).is_some(),
            "the routine keeps the 53145 assets"
        );
    }

    /// The Luopan model (2850, file 53145) plays `init` -> `star` -> `eff0` -> `mh00`, whose
    /// generators draw the orb. Self-skips without a real install.
    #[test]
    fn luopan_init_reaches_the_mh00_orb_generators() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let root = Arc::new(root);
        let init = flattened(&root, 53145, b"init");
        eprintln!("53145 init:\n{}", init.join("\n"));
        let parsed = load_action_dat(Some(Arc::clone(&root)), 53145);
        let a = &parsed.assets;
        for name in [*b"gl06", *b"mh06", *b"hk02", *b"gl07", *b"mh01", *b"oya1"] {
            let g = a.generators.get(&name);
            let id = g.map(|g| g.id).unwrap_or_default();
            eprintln!(
                "{} type={:?} id={} def={} elem={:?} d3m={} mmb={} sheet={}",
                String::from_utf8_lossy(&name),
                g.map(|g| g.effect_type),
                String::from_utf8_lossy(&id),
                a.particle_defs.contains_key(&name),
                a.element_defs.get(&name),
                a.d3ms.contains_key(&id),
                a.mmbs.contains_key(&id),
                a.sprite_sheets.contains_key(&id),
            );
        }
        for generator in ["gl06", "mh06", "hk02", "gl07"] {
            assert!(
                init.iter()
                    .any(|line| line.contains("Particle") && line.ends_with(generator)),
                "53145 init lacks {generator}"
            );
        }
    }
}
