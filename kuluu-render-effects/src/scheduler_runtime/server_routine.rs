//! Server-started routines. s2c 0x038 SCHEDULOR names a routine for an actor and a target
//! (docs/s2c-038-schedulor-spec-20261205.md). The reference searches the caster model's own
//! routines, then the global system DAT, and never the zone DAT
//! (docs/s2c-038-routine-lookup-research-20261206.md). s2c 0x039 MAPSCHEDULOR searches the
//! current zone DAT only. With actors it uses the caster as host and the target as target.
//! With no actor, [`super::zone_ambient`] runs it
//! (docs/s2c-039-mapschedulor-spec-20261206.md). The Dangruf Wadi geysers (`kan1`..`kan3`)
//! live only in the zone DAT, so they start from 0x039 and not from 0x038.
//!
//! s2c 0x03A MAGICSCHEDULOR names a cast animation file and not a routine
//! (docs/s2c-03a-magicschedulor-spec-20261206.md). The file id comes from the type and the
//! file number. Its `main` runs on the caster, aimed at the packet target. The caster's own
//! skeleton routines supply the `mw1?`/`mw2?` motions.

use super::*;
#[cfg(not(target_arch = "wasm32"))]
use ffxi_vocab::action_anim::magic_schedulor_file_id;

/// Starts the routine each [`kuluu_snapshot::ViewerEvent::ActorRoutineStarted`] names.
/// Needs [`SchedulerRuntimePlugin`], which owns the routine cache and the systems this one
/// is ordered between. The wasm build has no routine cache, so there the plugin does nothing.
pub struct ServerActorRoutinePlugin;

impl Plugin for ServerActorRoutinePlugin {
    fn build(&self, app: &mut App) {
        #[cfg(not(target_arch = "wasm32"))]
        configure_routine_stage_order(app);
        #[cfg(not(target_arch = "wasm32"))]
        app.add_systems(
            Update,
            (
                dispatch_server_actor_routines
                    .after(dispatch_level_up)
                    .before(dispatch_cutscene_motion),
                dispatch_equipment_motion_stages.after(dispatch_target_routine_stages),
                counter_swing::dispatch_counter_swing_stages
                    .after(dispatch_target_routine_stages)
                    .in_set(RoutineStageSet::TargetRoutines),
                dispatch_chocobo_dig_motion.after(dispatch_server_actor_routines),
            ),
        );
        #[cfg(target_arch = "wasm32")]
        let _ = app;
    }
}

#[cfg(not(target_arch = "wasm32"))]
/// Where a server-started routine comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ServerRoutineSource {
    /// The actor's own model routines or the global system DAT hold the name.
    ActorOrGlobal,
    /// The file that holds the name, from the zone scene resolver.
    ZoneFile(u32),
    /// No searched resource holds the name.
    Missing,
}

#[cfg(not(target_arch = "wasm32"))]
/// Pick the resource a routine starts from. s2c 0x038 searches the actor's routines, then
/// the global DAT when the actor's model class searches it ([`super::actor_searches_global`]);
/// the caller passes that global slice, empty when the class has no fallback. s2c 0x039
/// (`zone_dat`) searches the zone DAT alone. `zone_file` runs only for 0x039, because the
/// resolver can read large zone DATs.
fn server_routine_source(
    zone_dat: bool,
    actor_routines: Option<&HashMap<ffxi_dat::datid::DatId, Scheduler>>,
    global: &[Scheduler],
    key: &[u8; 4],
    zone_file: impl FnOnce() -> Option<u32>,
) -> ServerRoutineSource {
    if zone_dat {
        return zone_file().map_or(ServerRoutineSource::Missing, ServerRoutineSource::ZoneFile);
    }
    let in_actor =
        actor_routines.is_some_and(|r| r.contains_key(&ffxi_dat::datid::DatId::from_name(key)));
    if in_actor || global.iter().any(|s| &s.name == key) {
        ServerRoutineSource::ActorOrGlobal
    } else {
        ServerRoutineSource::Missing
    }
}

#[cfg(not(target_arch = "wasm32"))]
/// The lookup an s2c 0x038 routine compiles against. The key resolves in the searched set
/// (`searched`, then system DAT 0). Its sub-routine calls resolve as for any routine, in the actor's
/// whole routine table (`all`): Galka `gur1` calls `sdam` and `vdam`, which sit in the face
/// DAT and in no file the key search reaches.
fn server_routine_lookup<'a>(
    key: &[u8; 4],
    searched: Option<&'a HashMap<ffxi_dat::datid::DatId, Scheduler>>,
    all: Option<&'a HashMap<ffxi_dat::datid::DatId, Scheduler>>,
    global: &'a [Scheduler],
) -> RoutineLookup<'a> {
    let key_id = ffxi_dat::datid::DatId::from_name(key);
    let key_searched = searched.is_some_and(|r| r.contains_key(&key_id));
    let mut lookup = RoutineLookup::new();
    // A key found only in system DAT 0 must not resolve to a routine of the unsearched files.
    if !key_searched {
        lookup = lookup.with_dat(global);
    }
    for tier in [searched, all].into_iter().flatten() {
        lookup = lookup.with_actor(tier);
    }
    if key_searched {
        lookup = lookup.with_dat(global);
    }
    lookup
}

#[cfg(not(target_arch = "wasm32"))]
/// The files an s2c 0x03A cast loads: `a` holds the `main` routine, and `b`, when present,
/// adds the clips of the caster's slot 2.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct MagicSchedulorFiles {
    a: u32,
    b: Option<u32>,
}

#[cfg(not(target_arch = "wasm32"))]
/// The files an s2c 0x03A packet of `kind` and `n` loads for a caster with skeleton race byte
/// `race` (see `skeleton_race_byte`) and body CIB waist byte `waist`.
///
/// Type 6 is a weapon-skill request. On a skeleton caster FFXiMain.dll 30261102_0 loads the
/// per-race weapon-skill file and a second file chosen by the waist byte, and never file
/// 0xD48 + n (VA 0x100A938C tests the caster class, VA 0x100D25E0 picks the files).
/// A race past the table loads nothing. Without FFXiMain.dll the skeleton case resolves
/// nothing. Every other caster and type uses `magic_schedulor_file_id`.
fn magic_schedulor_files(
    kind: u8,
    n: u16,
    race: Option<u8>,
    waist: u8,
    main_dll: Option<&ffxi_dat::main_dll::MainDll>,
) -> Option<MagicSchedulorFiles> {
    const WEAPON_SKILL_TYPE: u8 = 6;
    const HIGH_TABLE_FIRST: u16 = 0x100;
    let Some(race) = race.filter(|_| kind == WEAPON_SKILL_TYPE) else {
        return magic_schedulor_file_id(kind, n).map(|a| MagicSchedulorFiles { a, b: None });
    };
    if race >= WEAPON_SKILL_RACE_ROWS {
        return None;
    }
    let main_dll = main_dll?;
    let a = weapon_skill_file_id(n, race, main_dll)?;
    let (pair, offset) = match n.checked_sub(HIGH_TABLE_FIRST) {
        Some(high) => (main_dll.high_weapon_skill_second_file_bases(race), high),
        None => (main_dll.weapon_skill_second_file_bases(race), n),
    };
    let b = pair.and_then(|(set, clear)| {
        let offset = u32::from(offset);
        ffxi_event::tpc_b_for_waist(u32::from(set) + offset, u32::from(clear) + offset, waist)
    });
    Some(MagicSchedulorFiles { a, b })
}

#[cfg(not(target_arch = "wasm32"))]
/// Starts each server-named routine on its actor, aimed at its target. The reference drops
/// the packet unless both actors exist, so an untracked actor or target starts nothing. It
/// creates an actor after it reads the packets of the frame, so a routine that arrives with
/// its actor's spawn starts nothing either.
/// The actor state-bit and global-flag gates, including the 0x039 bit 30 gate, are not
/// implemented.
pub fn dispatch_server_actor_routines(
    events: Res<kuluu_render_core::snapshot::EventLog>,
    tracked: Res<kuluu_render_actors::scene::TrackedEntities>,
    table: Res<kuluu_render_core::entity_table::EntityTable>,
    q_look: Query<(
        &kuluu_render_core::components::LookComp,
        Option<&super::body_stage::BodyRace>,
    )>,
    q_spawned: Query<Ref<kuluu_render_core::components::WorldEntity>>,
    dll: Option<Res<ActionMainDll>>,
    q_children: Query<&Children>,
    q_render: Query<&kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
    global: Option<Res<GlobalEffectDir>>,
    scene: Option<Res<kuluu_render_core::snapshot::SceneState>>,
    mut cache: ResMut<ActionDatCache>,
    mut q_scheds: Query<&mut ActiveSchedulers>,
    mut pending_inserts: Local<HashMap<Entity, Vec<ActiveScheduler>>>,
    mut commands: Commands,
    mut last_seen: Local<u64>,
) {
    let new_count =
        (events.pushed_total.saturating_sub(*last_seen)).min(events.recent.len() as u64) as usize;
    *last_seen = events.pushed_total;
    if new_count == 0 {
        return;
    }
    let present = |id: &u32| {
        tracked
            .by_id
            .get(id)
            .copied()
            .filter(|&actor| !q_spawned.get(actor).is_ok_and(|spawned| spawned.is_added()))
    };
    for ev in events.recent.iter().rev().take(new_count).rev() {
        if let kuluu_snapshot::ViewerEvent::ActorMagicCast {
            actor_id,
            target_id,
            kind,
            file_num,
        } = *ev
        {
            // The reference drops the packet unless both actors exist, then starts `main`
            // of the loaded DAT, or nothing when the DAT has none. Its actor index, server
            // id, and state-bit gates are not implemented.
            let (Some(actor_entity), Some(_)) = (present(&actor_id), present(&target_id)) else {
                continue;
            };
            let race = q_look
                .get(actor_entity)
                .ok()
                .and_then(|(look, race)| super::body_stage::action_race(&look.0, race));
            let waist = actor_waist_byte(actor_entity, &q_children, &q_render);
            let Some(files) = magic_schedulor_files(
                kind,
                file_num,
                race,
                waist,
                dll.as_ref().and_then(|d| d.0.as_deref()),
            ) else {
                continue;
            };
            // Types 6 and 9 start under an action request with no result. Its reaction
            // level is 0, so their flinch stages play no clip. Every other type starts with no
            // request.
            let dispatch = if matches!(kind, 6 | 9) {
                PendingActionDispatch::TpcRoutine {
                    actor_id,
                    target_id,
                    b: files.b,
                    routine: *b"main",
                    duration: ffxi_event::SCHEDULER_DURATION_FROM_DAT,
                    cutscene_actor: None,
                    flinch: false,
                }
            } else {
                PendingActionDispatch::Routine {
                    actor_id,
                    target_id,
                    routine: *b"main",
                    duration: ffxi_event::SCHEDULER_DURATION_FROM_DAT,
                    cutscene_actor: None,
                    fit_motion: false,
                    motion_key: None,
                    no_action_request: true,
                    event_hidden_at_start: None,
                    waist_file: None,
                }
            };
            cache.defer(files.a, dispatch);
            continue;
        }
        let (actor_id, target_id, key, zone_id, zone_dat) = match *ev {
            kuluu_snapshot::ViewerEvent::ActorRoutineStarted {
                actor_id,
                target_id,
                key,
                zone_id,
                zone_dat,
            } => (actor_id, target_id, key, zone_id, zone_dat),
            // The house Moogle plays its own model's routine; no packet names it.
            kuluu_snapshot::ViewerEvent::MoogleJobMenuOpened => {
                let Some(moogle) = scene
                    .as_ref()
                    .and_then(|s| job_change::house_moogle_id(&s.snapshot))
                else {
                    continue;
                };
                (
                    moogle,
                    moogle,
                    job_change::HOUSE_MOOGLE_JOB_ROUTINE,
                    0,
                    false,
                )
            }
            _ => continue,
        };
        let (Some(actor_entity), Some(target_entity)) = (present(&actor_id), present(&target_id))
        else {
            continue;
        };
        // A door's routines are in the zone DAT's door directories, which `zone_doors` owns.
        if !zone_dat
            && matches!(
                q_look.get(actor_entity).map(|(look, _)| &look.0),
                Ok(kuluu_snapshot::EntityLook::Door { .. })
            )
        {
            continue;
        }
        let actor_routines = actor_server_routines(actor_entity, &q_children, &q_render);
        let record = table.get(actor_id);
        let searches_global = super::actor_searches_global(
            record.and_then(|r| r.entity.look.as_ref()),
            record.is_some_and(|r| r.entity.kind == kuluu_snapshot::EntityKind::Pc),
        );
        let global_routines: &[Scheduler] = if searches_global {
            global.as_ref().map_or(&[][..], |g| &g.schedulers[..])
        } else {
            &[]
        };
        let source = server_routine_source(zone_dat, actor_routines, global_routines, &key, || {
            cache
                .root
                .as_ref()
                .and_then(|root| ffxi_dat::scheduler::zone_scene_file_id(root, zone_id, key))
        });
        match source {
            ServerRoutineSource::ActorOrGlobal => {
                let lookup = server_routine_lookup(
                    &key,
                    actor_routines,
                    actor_render_routines(actor_entity, &q_children, &q_render),
                    global_routines,
                );
                let Some(active) = ActiveScheduler::without_action_request(&lookup, &key) else {
                    continue;
                };
                if queue_active_scheduler(
                    actor_entity,
                    active
                        .with_target(Some(target_entity))
                        .relation_exempt(&key != b"hov1"),
                    &mut q_scheds,
                    &mut pending_inserts,
                ) {
                    commands
                        .entity(actor_entity)
                        .insert_if_new(ActionTarget(Some(target_entity)));
                }
            }
            ServerRoutineSource::ZoneFile(file_id) => cache.defer(
                file_id,
                PendingActionDispatch::Routine {
                    actor_id,
                    target_id,
                    routine: key,
                    duration: ffxi_event::SCHEDULER_DURATION_FROM_DAT,
                    cutscene_actor: None,
                    fit_motion: false,
                    motion_key: None,
                    no_action_request: false,
                    event_hidden_at_start: None,
                    waist_file: None,
                },
            ),
            ServerRoutineSource::Missing => {
                tracing::debug!(
                    target: "kuluu_render::scheduler_runtime",
                    key = %fourcc(key),
                    actor_id,
                    zone_id,
                    "server actor routine is in no searched resource"
                );
            }
        }
    }
    flush_active_scheduler_inserts(&mut pending_inserts, &mut q_scheds, &mut commands);
}

#[cfg(not(target_arch = "wasm32"))]
/// The rider and the chocobo each hold the dig clip in their own animation set; neither has a
/// routine that names it.
const CHOCOBO_DIG_CLIP: &str = "chh?";

#[cfg(not(target_arch = "wasm32"))]
const CHOCOBO_DIG_TRANSITION: kuluu_render_actors::ffxi_actor_render::HalfFrames =
    kuluu_render_actors::ffxi_actor_render::HalfFrames::from_dat(8);

#[cfg(not(target_arch = "wasm32"))]
/// Plays the dig clip once on a digger's actor and on the chocobo under it (s2c 0x02F). A
/// digger with no chocobo actor plays nothing.
fn dispatch_chocobo_dig_motion(
    events: Res<kuluu_render_core::snapshot::EventLog>,
    mut q_actors: Query<&mut kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
    mut last_seen: Local<u64>,
) {
    let new_count =
        (events.pushed_total.saturating_sub(*last_seen)).min(events.recent.len() as u64) as usize;
    *last_seen = events.pushed_total;
    for ev in events.recent.iter().rev().take(new_count).rev() {
        let kuluu_snapshot::ViewerEvent::ChocoboDigStarted { actor_id } = *ev else {
            continue;
        };
        let mount_id = kuluu_render_actors::scene::mount_actor_id(actor_id);
        if !q_actors.iter().any(|a| a.world_id == mount_id) {
            continue;
        }
        for mut actor in q_actors
            .iter_mut()
            .filter(|a| a.world_id == actor_id || a.world_id == mount_id)
        {
            actor.begin_completion_motion(
                ffxi_dat::datid::DatId::from_str(CHOCOBO_DIG_CLIP),
                kuluu_render_actors::ffxi_actor_render::CompletionMotion {
                    local_clips: &[],
                    duration_frames: 0.0,
                    max_loops: 1,
                    transition_in: CHOCOBO_DIG_TRANSITION,
                    transition_out: CHOCOBO_DIG_TRANSITION,
                    clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
                },
            );
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
/// Starts the `lc??` or `ls??` routine an equipment-motion stage (0x76 charge, 0x77 release)
/// names, on the same actor and target. The name comes from the stage mode and the actor's
/// ranged Info byte (docs/ranged-attack-motion-observations.json). The Tarutaru skeleton keys
/// `caso` (mode 1), `cage` (mode 2) and `shlg` (mode 0) reach `lc00`, `lc10` and `ls00` on an
/// NPC whose byte is 0, and the reference plays their clips
/// (docs/sched-0x038-families-survey-131d-w546-20261209.json).
///
/// A cast start runs with its motion suppressed, because the pose selector plays the named
/// routine's clips. The named routine then plays its effects only: a Geomancer's `cage` reaches
/// `lc10`, whose `stgh` and `negh` the reference draws during the cast (r04-indi in
/// docs/solo-combat-paired-observations-20261128.json). A spell finish plays its motion, so the
/// `shge` it links reaches `ls10` with its `eigh` burst and raised-arm clip. The ranged actions
/// run `calg` and `shlg` the same way as a cast start
/// ([`super::ranged::dispatch_ranged_action_started`]). The named routine reads its caller's
/// action result.
pub fn dispatch_equipment_motion_stages(
    mut events: MessageReader<SchedulerStageEvent>,
    q_children: Query<&Children>,
    q_render: Query<&kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
    mut q_active: Query<&mut ActiveSchedulers>,
    mut pending_inserts: Local<HashMap<Entity, Vec<ActiveScheduler>>>,
    global: Option<Res<GlobalEffectDir>>,
    mut commands: Commands,
) {
    use ffxi_dat::scheduler::{EQUIPMENT_CHARGE_OPCODE, EQUIPMENT_RELEASE_OPCODE};
    for ev in events.read() {
        let stage = &ev.stage.stage;
        if !matches!(
            stage.raw_type,
            EQUIPMENT_CHARGE_OPCODE | EQUIPMENT_RELEASE_OPCODE
        ) {
            continue;
        }
        let Ok(parent) = q_active.get(ev.actor) else {
            continue;
        };
        let action_result = parent.routine_action_result(ev.identity.routine_instance);
        let motion = if parent.routine_motion_suppressed(ev.identity.routine_instance) {
            MotionStages::Suppress
        } else {
            MotionStages::Play
        };
        let Some(name) = q_children
            .get(ev.actor)
            .ok()
            .and_then(|children| children.iter().find_map(|child| q_render.get(child).ok()))
            .and_then(|actor| {
                actor.equipment_motion_routine(stage.raw_type, u32::from_le_bytes(stage.id))
            })
        else {
            continue;
        };
        run_routine_with_motion_on(
            ev.actor,
            &name.0,
            motion,
            action_result,
            DEFAULT_FLINCH_LEVEL,
            ev.target,
            &q_children,
            &q_render,
            &mut q_active,
            &mut pending_inserts,
            global.as_deref(),
            &mut commands,
        );
    }
    flush_active_scheduler_inserts(&mut pending_inserts, &mut q_active, &mut commands);
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod server_routine_tests {
    use super::*;

    fn routines(names: &[&[u8; 4]]) -> HashMap<ffxi_dat::datid::DatId, Scheduler> {
        names
            .iter()
            .map(|&&name| {
                (
                    ffxi_dat::datid::DatId::from_name(&name),
                    Scheduler {
                        name,
                        stages: Vec::new(),
                    },
                )
            })
            .collect()
    }

    fn global(names: &[&[u8; 4]]) -> Vec<Scheduler> {
        names
            .iter()
            .map(|&&name| Scheduler {
                name,
                stages: Vec::new(),
            })
            .collect()
    }

    #[test]
    fn s2c_03a_maps_each_type_to_the_reference_file_base() {
        // Spell 1 is Cure, file 2801.
        assert_eq!(magic_schedulor_file_id(0, 1), Some(2801));
        assert_eq!(magic_schedulor_file_id(1, 99), Some(0x1330 + 99));
        assert_eq!(magic_schedulor_file_id(1, 100), Some(0xDCA5 + 100));
        assert_eq!(magic_schedulor_file_id(2, 1), Some(4413));
        assert_eq!(magic_schedulor_file_id(3, 1), Some(5013));
        assert_eq!(magic_schedulor_file_id(4, 1), Some(51_184));
        assert_eq!(magic_schedulor_file_id(5, 1), Some(56_686));
        assert_eq!(magic_schedulor_file_id(6, 1), Some(3401));
        assert_eq!(magic_schedulor_file_id(8, 1), Some(67_356));
        assert_eq!(magic_schedulor_file_id(9, 1), Some(3901));
        assert_eq!(magic_schedulor_file_id(9, 0x200), Some(0xC1EF + 0x200));
        assert_eq!(magic_schedulor_file_id(9, 0x600), Some(0xE739 + 0x600));
        assert_eq!(magic_schedulor_file_id(9, 0x800), Some(0x14B07 + 0x800));
        assert_eq!(magic_schedulor_file_id(10, 1), Some(70_436));
        assert_eq!(magic_schedulor_file_id(11, 1), Some(70_692));
        assert_eq!(magic_schedulor_file_id(12, 1), Some(102_450));
    }

    #[test]
    fn s2c_03a_drops_type_7_and_types_above_12() {
        assert_eq!(magic_schedulor_file_id(7, 1), None);
        assert_eq!(magic_schedulor_file_id(13, 1), None);
        assert_eq!(magic_schedulor_file_id(255, 1), None);
    }

    #[test]
    fn s2c_03a_defers_main_on_the_caster_only_when_both_actors_are_tracked() {
        bevy::tasks::AsyncComputeTaskPool::get_or_init(Default::default);
        let mut app = App::new();
        app.init_resource::<kuluu_render_core::snapshot::EventLog>()
            .init_resource::<kuluu_render_core::entity_table::EntityTable>()
            .init_resource::<kuluu_render_actors::scene::TrackedEntities>()
            .init_resource::<ActionDatCache>()
            .add_systems(Update, dispatch_server_actor_routines);
        for (id, ent) in [
            (17u32, Entity::from_raw_u32(1000).unwrap()),
            (18, Entity::from_raw_u32(1001).unwrap()),
        ] {
            app.world_mut()
                .resource_mut::<kuluu_render_actors::scene::TrackedEntities>()
                .by_id
                .insert(id, ent);
        }
        let cast = |actor_id, target_id, kind| kuluu_snapshot::ViewerEvent::ActorMagicCast {
            actor_id,
            target_id,
            kind,
            file_num: 1,
        };
        let pending = |app: &App| app.world().resource::<ActionDatCache>().pending.len();
        for ev in [
            cast(17, 99, 0),
            cast(99, 18, 0),
            cast(17, 18, 13),
            cast(17, 18, 7),
        ] {
            app.world_mut()
                .resource_mut::<kuluu_render_core::snapshot::EventLog>()
                .push(ev);
            app.update();
        }
        assert_eq!(pending(&app), 0);
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
            .push(cast(17, 18, 0));
        app.update();
        let cache = app.world().resource::<ActionDatCache>();
        assert!(matches!(
            cache.pending.as_slice(),
            [(2801, PendingActionDispatch::Routine { actor_id: 17, target_id: 18, routine, .. })]
                if routine == b"main"
        ));
        // Type 9 runs `main` with its flinch stages off. A caster with no look is no skeleton
        // actor, so type 6 keeps the shared base.
        for kind in [9, 6] {
            app.world_mut()
                .resource_mut::<kuluu_render_core::snapshot::EventLog>()
                .push(cast(17, 18, kind));
            app.update();
        }
        let cache = app.world().resource::<ActionDatCache>();
        assert!(matches!(
            &cache.pending[1..],
            [
                (
                    3901,
                    PendingActionDispatch::TpcRoutine {
                        b: None,
                        flinch: false,
                        ..
                    }
                ),
                (
                    3401,
                    PendingActionDispatch::TpcRoutine {
                        b: None,
                        flinch: false,
                        ..
                    }
                ),
            ]
        ));
    }

    #[test]
    fn s2c_03a_files_keep_the_type_base_off_the_weapon_skill_path() {
        let files = |kind, race| magic_schedulor_files(kind, 1, race, 1, None);
        assert_eq!(
            files(0, Some(1)),
            Some(MagicSchedulorFiles { a: 2801, b: None }),
            "a skeleton race changes only type 6"
        );
        assert_eq!(
            files(6, None),
            Some(MagicSchedulorFiles { a: 3401, b: None }),
            "a non-skeleton caster loads 0xD48 + n"
        );
        assert_eq!(
            files(6, Some(9)),
            None,
            "a race past the table loads nothing"
        );
        assert_eq!(files(6, Some(1)), None, "the race table needs FFXiMain.dll");
        assert_eq!(files(7, None), None);
    }

    // A Hume male type 6 cast of n = 1 loads the weapon-skill file 33228 (b000, b001, b020,
    // b021 and `main`) and the slot-2 file the waist byte picks (b002, b012, b022).
    #[test]
    fn installed_s2c_03a_type_6_loads_the_weapon_skill_pair_for_a_skeleton_caster() {
        const HUME_M: u8 = 1;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let Ok(dll) = ffxi_dat::main_dll::MainDll::load(root.root()) else {
            return;
        };
        let files = |n, waist| magic_schedulor_files(6, n, Some(HUME_M), waist, Some(&dll));
        assert_eq!(files(1, 0), Some(MagicSchedulorFiles { a: 33228, b: None }));
        assert_eq!(
            files(1, 1),
            Some(MagicSchedulorFiles {
                a: 33228,
                b: Some(33484)
            })
        );
        assert_eq!(
            files(1, 2),
            Some(MagicSchedulorFiles {
                a: 33228,
                b: Some(33740)
            })
        );
        assert_eq!(
            files(0x101, 2),
            Some(MagicSchedulorFiles {
                a: 61452,
                b: Some(61484)
            })
        );
    }

    #[test]
    fn s2c_038_searches_the_actor_then_the_global_dat_and_never_the_zone() {
        let own = routines(&[b"idl0"]);
        let g = global(&[b"glob"]);
        let no_zone = || panic!("the zone resolver ran for s2c 0x038");
        let source = |actor, key: &[u8; 4]| server_routine_source(false, actor, &g, key, no_zone);
        assert_eq!(
            source(Some(&own), b"idl0"),
            ServerRoutineSource::ActorOrGlobal
        );
        assert_eq!(source(None, b"glob"), ServerRoutineSource::ActorOrGlobal);
        assert_eq!(source(Some(&own), b"kan1"), ServerRoutineSource::Missing);
    }

    /// Galka `gur1` calls `sdam` and `vdam` from the face DAT. The key search reaches the skeleton
    /// file only, but the calls resolve in the whole routine table, so they reach the compiled routine.
    #[test]
    fn s2c_038_sub_routines_resolve_beyond_the_searched_files() {
        let searched = routines(&[b"gur1"]);
        let all = routines(&[b"gur1", b"sdam", b"vdam", b"atb0"]);
        let g = global(&[b"glob"]);
        let lookup = server_routine_lookup(b"gur1", Some(&searched), Some(&all), &g);
        assert!(lookup.get(b"sdam").is_some() && lookup.get(b"vdam").is_some());
        assert!(lookup.get(b"gur1").is_some());
        // A key that only system DAT 0 holds does not resolve to the unsearched file's routine.
        let both = global(&[b"atb0"]);
        let lookup = server_routine_lookup(b"atb0", Some(&searched), Some(&all), &both);
        assert!(std::ptr::eq(lookup.get(b"atb0").unwrap(), &both[0]));
    }

    #[test]
    fn s2c_039_searches_only_the_zone_file() {
        let own = routines(&[b"kan1"]);
        let g = global(&[b"kan1"]);
        assert_eq!(
            server_routine_source(true, Some(&own), &g, b"kan1", || Some(291)),
            ServerRoutineSource::ZoneFile(291)
        );
        assert_eq!(
            server_routine_source(true, Some(&own), &g, b"kan1", || None),
            ServerRoutineSource::Missing
        );
    }

    /// `kan1` exists only in the Dangruf Wadi zone model DAT (file 291). The reference finds
    /// it from an actor-form 0x039 and misses it from 0x038 on the blank geyser NPC.
    /// Self-skips without a real install.
    #[test]
    fn only_the_actor_form_0x039_starts_the_geyser_routine_from_the_zone_dat() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        const DANGRUF_WADI: u16 = 191;
        const GEYSER_NPC: u32 = 17_559_913;
        if ffxi_dat::scheduler::zone_scene_file_id(&root, DANGRUF_WADI, *b"kan1") != Some(291) {
            return;
        }
        bevy::tasks::AsyncComputeTaskPool::get_or_init(Default::default);
        let mut app = App::new();
        app.add_message::<CutsceneMotionDone>();
        app.init_resource::<Time>()
            .init_resource::<kuluu_render_core::snapshot::EventLog>()
            .init_resource::<kuluu_render_core::snapshot::SceneState>()
            .init_resource::<kuluu_render_actors::scene::TrackedEntities>()
            .init_resource::<kuluu_render_core::entity_table::EntityTable>()
            .init_resource::<ActionDatCache>()
            .init_resource::<CutsceneCameraTasks>()
            .init_resource::<kuluu_render_core::view_camera::CameraMode>()
            .insert_resource(ActionDatRoot(Some(Arc::new(root))));
        let npc = app
            .world_mut()
            .spawn((
                Transform::default(),
                kuluu_render_core::components::WorldEntity {
                    id: GEYSER_NPC,
                    act_index: 0x169,
                    kind: kuluu_snapshot::EntityKind::Npc,
                },
            ))
            .id();
        app.world_mut()
            .resource_mut::<kuluu_render_actors::scene::TrackedEntities>()
            .by_id
            .insert(GEYSER_NPC, npc);
        app.add_systems(
            Update,
            (
                adopt_action_dat_root.run_if(resource_exists_and_changed::<ActionDatRoot>),
                (dispatch_server_actor_routines, poll_action_dat_tasks).chain(),
            )
                .chain(),
        );
        app.update();
        let started = |app: &App| {
            app.world()
                .get::<ActiveSchedulers>(npc)
                .is_some_and(|s| s.routines.iter().any(|r| &r.name == b"kan1"))
        };
        let send = |app: &mut App, zone_dat: bool| {
            app.world_mut()
                .resource_mut::<kuluu_render_core::snapshot::EventLog>()
                .push(kuluu_snapshot::ViewerEvent::ActorRoutineStarted {
                    actor_id: GEYSER_NPC,
                    target_id: GEYSER_NPC,
                    key: *b"kan1",
                    zone_id: DANGRUF_WADI,
                    zone_dat,
                });
        };
        // 0x038 never searches the zone DAT, so nothing is deferred to wait for.
        send(&mut app, false);
        for _ in 0..5 {
            app.update();
        }
        assert!(!started(&app), "0x038 started kan1 from the zone DAT");
        send(&mut app, true);
        // The zone DAT parses on the task pool, so update until it lands.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while !started(&app) && std::time::Instant::now() < deadline {
            app.update();
        }
        assert!(started(&app), "kan1 did not start on the geyser NPC");
        assert!(
            app.world().get::<ActionAssets>(npc).is_some(),
            "the zone DAT assets attach to the NPC"
        );
    }

    /// Picking Change Jobs starts `job0` on the house Moogle, though no packet names it.
    #[test]
    fn the_job_menu_starts_job0_on_the_house_moogle() {
        const MOOGLE: u32 = 0x010E_608D;
        bevy::tasks::AsyncComputeTaskPool::get_or_init(Default::default);
        let mut app = App::new();
        app.init_resource::<kuluu_render_core::snapshot::EventLog>()
            .init_resource::<kuluu_render_core::snapshot::SceneState>()
            .init_resource::<kuluu_render_actors::scene::TrackedEntities>()
            .init_resource::<kuluu_render_core::entity_table::EntityTable>()
            .init_resource::<ActionDatCache>()
            .insert_resource(GlobalEffectDir {
                schedulers: vec![Scheduler {
                    name: job_change::HOUSE_MOOGLE_JOB_ROUTINE,
                    stages: Vec::new(),
                }],
                assets: Default::default(),
                resource_tree: None,
            })
            .add_systems(Update, dispatch_server_actor_routines);
        let moogle = app.world_mut().spawn(Transform::default()).id();
        app.world_mut()
            .resource_mut::<kuluu_render_actors::scene::TrackedEntities>()
            .by_id
            .insert(MOOGLE, moogle);
        let moogle_entity: kuluu_snapshot::Entity = serde_json::from_value(serde_json::json!({
            "id": MOOGLE, "act_index": 141, "kind": "npc", "name": "Moogle",
            "pos": {"x": 0.0, "y": 0.0, "z": 0.0}, "heading": 0, "hp_pct": null,
            "bt_target_id": 0, "look": {"kind": "standard", "modelid": 82}
        }))
        .expect("a minimal NPC entity");
        app.world_mut()
            .resource_mut::<kuluu_render_core::entity_table::EntityTable>()
            .upsert(&moogle_entity);
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot
            .entities
            .push(moogle_entity);
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::MoogleJobMenuOpened);
        app.update();
        let started = app
            .world()
            .get::<ActiveSchedulers>(moogle)
            .is_some_and(|s| s.routines.iter().any(|r| &r.name == b"job0"));
        assert!(started);
    }

    // The sparkle models switch their effect by s2c 0x038: each tag is a routine of the
    // actor's own model (docs/temenos-qqq-marker-research-20261202.md).
    #[test]
    fn each_sparkle_tag_starts_from_the_actors_own_routines() {
        for key in [*b"efon", *b"efof", *b"pop0", *b"dead"] {
            let routines = HashMap::from([(
                ffxi_dat::datid::DatId::from_name(&key),
                Scheduler {
                    name: key,
                    stages: Vec::new(),
                },
            )]);
            assert_eq!(
                server_routine_source(false, Some(&routines), &[], &key, || None),
                ServerRoutineSource::ActorOrGlobal
            );
            assert_eq!(
                server_routine_source(false, None, &[], &key, || None),
                ServerRoutineSource::Missing
            );
        }
    }

    // Only a standard or equipped model searches system DAT 0 from s2c 0x038
    // (docs/s2c-038-routine-lookup-research-20261206.md).
    #[test]
    fn s2c_038_global_fallback_follows_the_actor_look_class() {
        for (look, expected) in [
            (serde_json::json!({"kind": "standard", "modelid": 82}), true),
            (serde_json::json!({"kind": "transport", "size": 3}), false),
        ] {
            let mut app = App::new();
            app.init_resource::<kuluu_render_core::snapshot::EventLog>()
                .init_resource::<kuluu_render_core::entity_table::EntityTable>()
                .init_resource::<kuluu_render_actors::scene::TrackedEntities>()
                .init_resource::<ActionDatCache>()
                .insert_resource(GlobalEffectDir {
                    schedulers: vec![Scheduler {
                        name: *b"glob",
                        stages: Vec::new(),
                    }],
                    assets: Default::default(),
                    resource_tree: None,
                })
                .add_systems(Update, dispatch_server_actor_routines);
            let actor: kuluu_snapshot::Entity = serde_json::from_value(serde_json::json!({
                "id": 17, "act_index": 500, "kind": "npc", "name": "Actor",
                "pos": {"x": 0.0, "y": 0.0, "z": 0.0}, "heading": 0, "hp_pct": null,
                "bt_target_id": 0, "look": look
            }))
            .expect("a minimal actor entity");
            app.world_mut()
                .resource_mut::<kuluu_render_core::entity_table::EntityTable>()
                .upsert(&actor);
            let entity = app.world_mut().spawn(Transform::default()).id();
            app.world_mut()
                .resource_mut::<kuluu_render_actors::scene::TrackedEntities>()
                .by_id
                .insert(17, entity);
            app.world_mut()
                .resource_mut::<kuluu_render_core::snapshot::EventLog>()
                .push(kuluu_snapshot::ViewerEvent::ActorRoutineStarted {
                    actor_id: 17,
                    target_id: 17,
                    key: *b"glob",
                    zone_id: 0,
                    zone_dat: false,
                });
            app.update();
            let started = app
                .world()
                .get::<ActiveSchedulers>(entity)
                .is_some_and(|s| s.routines.iter().any(|r| &r.name == b"glob"));
            assert_eq!(started, expected, "look class decides the global search");
        }
    }

    #[test]
    fn s2c_038_in_the_frame_of_its_actors_spawn_starts_nothing() {
        const ACTOR: u32 = 17;
        let mut app = App::new();
        app.init_resource::<kuluu_render_core::snapshot::EventLog>()
            .init_resource::<kuluu_render_core::entity_table::EntityTable>()
            .init_resource::<kuluu_render_actors::scene::TrackedEntities>()
            .init_resource::<ActionDatCache>()
            .insert_resource(GlobalEffectDir {
                schedulers: vec![Scheduler {
                    name: *b"kesu",
                    stages: Vec::new(),
                }],
                assets: Default::default(),
                resource_tree: None,
            })
            .add_systems(Update, dispatch_server_actor_routines);
        let actor: kuluu_snapshot::Entity = serde_json::from_value(serde_json::json!({
            "id": ACTOR, "act_index": 500, "kind": "npc", "name": "Actor",
            "pos": {"x": 0.0, "y": 0.0, "z": 0.0}, "heading": 0, "hp_pct": null,
            "bt_target_id": 0, "look": {"kind": "standard", "modelid": 82}
        }))
        .expect("a minimal actor entity");
        app.world_mut()
            .resource_mut::<kuluu_render_core::entity_table::EntityTable>()
            .upsert(&actor);
        app.update();
        let entity = app
            .world_mut()
            .spawn((
                Transform::default(),
                kuluu_render_core::components::WorldEntity {
                    id: ACTOR,
                    act_index: 500,
                    kind: kuluu_snapshot::EntityKind::Npc,
                },
            ))
            .id();
        app.world_mut()
            .resource_mut::<kuluu_render_actors::scene::TrackedEntities>()
            .by_id
            .insert(ACTOR, entity);
        for (send, expected) in [(true, 0), (false, 0), (true, 1)] {
            if send {
                app.world_mut()
                    .resource_mut::<kuluu_render_core::snapshot::EventLog>()
                    .push(kuluu_snapshot::ViewerEvent::ActorRoutineStarted {
                        actor_id: ACTOR,
                        target_id: ACTOR,
                        key: *b"kesu",
                        zone_id: 0,
                        zone_dat: false,
                    });
            }
            app.update();
            let running = app
                .world()
                .get::<ActiveSchedulers>(entity)
                .map_or(0, |s| s.routines.len());
            assert_eq!(running, expected);
        }
    }
}
