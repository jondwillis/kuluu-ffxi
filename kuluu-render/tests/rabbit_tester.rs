//! Rabbit (Savanna Rarab) front-to-end animation tester.
//!
//! Drives a deterministic Bevy app with the real `SchedulerRuntimePlugin` plus the pose path,
//! feeds hand-packed BATTLE2 bytes through the real session decoder, and asserts what the
//! retail DATs say should happen: swing clips on the attacker, victim reactions AT the inlined
//! DamageCallback impact frame (not packet arrival), flinch on idle hosts (dfm? for PCs / dfi? for mobs,
//! D3/D4), death fall-over on Defeated (D5), and limb selection from BATTLE2's animation field
//! with the ati0 fallback (D6).
//!
//! Ground truth: the retail DATs - Rarab = 1569 =
//! ROM/4/109.DAT (zone 115 entity 17248272, no weapon; ships dfi?/dfm?, wlk0/idl0/run0/ded0/cor0,
//! routines ati0..2/atf0/dead/corp/damg/sdam/ldam/gurd/pary/sway + degenerate `init`); HumeM
//! skeleton 7072 (ROM/27/82.DAT) with main-hand weapon 8392 whose motion base is 9672
//! (ROM/32/13.DAT - ships ati0..2, NO bti0). XIM: EffectRoutineInterpolatedEffects.kt
//! FlinchAnimationInstance, poc/Actor.kt onDisplayDeath. LSB: vendor/server/src/map/packets/
//! s2c/0x028_battle2.cpp GP_SERV_COMMAND_BATTLE2::pack (wire layout), attack.h AttackAnimation
//! (limb). Assertions are
//! ordering/ranges, not exact frames.

use std::sync::Arc;
use std::time::{Duration, Instant};

use bevy::prelude::*;

use kuluu_render::audio::SfxEvent;
use kuluu_render::combat_stance::{
    EntityMotion, MotionSample, RestStance, SelfMoveIntent, WalkMode,
};
use kuluu_render::components::WorldEntity;
use kuluu_render::ffxi_actor_render::{
    dispatch_action_overlay, kick_load_actor_tasks, load_npc, load_pc, make_render_actor,
    poll_load_actor_tasks, tick_live_ffxi_actors, ActorLoadInFlight, ActorSubject, FfxiRenderActor,
    FfxiRenderRoot, LoadActorRequest, LoadedActor, SpellSuffixCache,
};
use kuluu_render::scene::{
    apply_invis_flag_system, EntityMaterials, EntityMesh, Target, TrackedEntities,
};
use kuluu_render::scheduler_runtime::{
    ActionDatRoot, ActiveSchedulers, GlobalEffectDir, SchedulerRuntimePlugin,
};
use kuluu_render::skinned_ffxi_material::{FfxiSkinRegistry, FfxiSkinnedMaterialCache};
use kuluu_render::snapshot::{EventLog, SceneState};
use kuluu_render::EntityTable;
use kuluu_snapshot::{EntityKind, ViewerEvent};

/// Savanna Rarab - ROM/4/109.DAT. No weapon; the "both event sets" pairing is HumeM below.
const RARAB_FILE: u32 = 1569;
/// A mob model that ships `bti0` in its own DAT (ROM/352/115.DAT) - S10's positive limb case.
const LIMB_MODEL_FILE: u32 = 101806;
/// Carrion Worm family - ROM/5/64.DAT (FTABLE-verified). Ships `ini1` = Motion sp1? + dirt
/// generators + sound, and `init` = Motion sp0? + dirt generators + sound: the full special-pose
/// pair S12 drives through the pose pass.
const WORM_FILE: u32 = 1724;
// ROM/172/67.DAT ships damg without ldam; absence is checked in the affected fixtures.
const NOLDA_FILE: u32 = 52087;
/// ROM/4/106.DAT - flying bat; its Info chunk carries movement byte 3 (Flying) and
/// scale byte 85, so the live pipeline must load it at 85 percent with no wire stride scale.
const BAT_FILE: u32 = 1564;
/// ROM/3/60.DAT - walking mob whose Info chunk carries scale byte 100: the unchanged control
/// for S8's model-scale assertion.
const WALKER_FILE: u32 = 1386;

/// World ids used by the hand-packed packets. Rarab carries its real zone-115 entity id.
const RARAB_W: u32 = 17_248_272;
const HUMEM_W: u32 = 9_000_001;
const RARAB2_W: u32 = 9_000_002;
const LIMB_W: u32 = 9_000_003;
const WORM_W: u32 = 9_000_004;
const NOLDA_W: u32 = 9_000_005;
const BAT_W: u32 = 9_000_006;
const WALKER_W: u32 = 9_000_007;

const GLOBAL_EFFECT_LOAD_TIMEOUT: Duration = Duration::from_secs(10);

// HumeM main-hand weapon model 0: the first band of the FFXiMain.dll equipment table row 1,
// main-hand slot (`MainDll::equipment_model_index`), identical on horizonxi-2023 and retail-2026-09.
const HUME_M_MAIN_WEAPON_FILE: u32 = 8392;

fn install() -> Option<ffxi_dat::DatRoot> {
    match ffxi_dat::archive::open_test_install() {
        Some(root) => Some(root),
        None => {
            eprintln!("skipping rabbit_tester: no retail DAT install available");
            None
        }
    }
}

// ---------------------------------------------------------------------------
// BATTLE2 wire packing - vendor/server/src/map/packets/s2c/0x028_battle2.cpp GP_SERV_COMMAND_BATTLE2::pack, from bit 8,
// LSB-first per byte: actor_id(32), trg_sum(6), res_sum(4), action_kind(4), action_id(32),
// info(32); if trg_sum>0: target(32), nres(4); if nres>0: resolution(3), kind(2), animation(12),
// info(5), hit_distortion(2), knockback(3). Wire values: resolution 0=Hit/1=Miss/2=Guard/
// 3=Parry/4=Block; animation 0..4 = RightAttack/LeftAttack/RightKick/LeftKick/Throw;
// info bit1=Defeated, bit2=CriticalHit.
// ---------------------------------------------------------------------------

struct Bits {
    bytes: Vec<u8>,
    /// Absolute bit index; the packet header occupies bits 0..7.
    pos: u32,
}

impl Bits {
    fn new() -> Self {
        Self {
            bytes: vec![0u8; 32],
            pos: 8,
        }
    }

    fn write(&mut self, value: u32, nbits: u32) {
        for i in 0..nbits {
            if (value >> i) & 1 == 1 {
                let bit = self.pos + i;
                self.bytes[(bit / 8) as usize] |= 1 << (bit % 8);
            }
        }
        self.pos += nbits;
    }

    /// LSB rounds the body to a 4-byte size (vendor/server/src/map/packets/basic.h CBasicPacket::setSize).
    fn finish(self) -> Vec<u8> {
        let end = (self.pos + 7).div_ceil(8) * 4;
        let end = end.max(4);
        let mut out = self.bytes;
        out.truncate(end as usize);
        out
    }
}

/// One per-result block: (resolution, animation, info, hit_distortion, knockback).
type ResultBlock = (u32, u32, u32, u32, u32);

fn pack_battle2(
    actor_id: u32,
    action_kind: u8,
    target: Option<u32>,
    result: Option<ResultBlock>,
) -> Vec<u8> {
    let mut b = Bits::new();
    b.write(actor_id, 32);
    b.write(u32::from(target.is_some()), 6);
    b.write(0, 4);
    b.write(action_kind as u32, 4);
    b.write(0, 32);
    b.write(0, 32);
    if let Some(t) = target {
        b.write(t, 32);
        b.write(u32::from(result.is_some()), 4);
        if let Some((resolution, animation, info, distortion, knockback)) = result {
            b.write(resolution, 3);
            b.write(0, 2);
            b.write(animation, 12);
            b.write(info, 5);
            b.write(distortion, 2);
            b.write(knockback, 3);
        }
    }
    b.finish()
}

/// Decode through the real session reader and map to the viewer event exactly like
/// kuluu-session/src/wire_translate.rs does for AgentEvent::ActionStarted.
fn action_event(bytes: &[u8]) -> ViewerEvent {
    let h =
        kuluu_session::session::decode_battle2_header(bytes).expect("hand-packed BATTLE2 decodes");
    ViewerEvent::ActionStarted {
        actor_id: h.actor_id,
        action_id: h.action_id,
        action_kind: h.action_kind,
        target_id: h.primary_target_id,
        result: h
            .first_result
            .map(|r| (r.resolution.to_wire(), r.animation.to_wire())),
        animation: h.animation,
        outcome: h.first_outcome.map(|o| o.to_wire()),
        first_value: None,
        first_resolution: None,
    }
}

/// Deterministic app: real scheduler plugin + pose path, no GPU. dt = 1/60 s per update, so the
/// routine clock (ROUTINE_FPS=60) advances exactly one frame per `step`. The rig mirrors the
/// production ownership notes below each resource init.
fn build_app() -> App {
    // A bare `App::new()` skips bevy's TaskPoolPlugin, but the scheduler plugin spawns its
    // global-effect-dir load on the async compute pool - initialize it exactly like the
    // dat_mzb.rs/zone_doors.rs tests do.
    bevy::tasks::AsyncComputeTaskPool::get_or_init(Default::default);
    let mut app = App::new();
    // Every action-DAT read (ROM/0/0.DAT's global effect dir included) resolves through the
    // shared root the host wires (view_native/mod.rs); without one here Bevy auto-inserts the
    // default None and the global dir lands empty, so S6c/S6d's ldam precondition cannot be
    // met. Wire it from the same test install load_npc/load_pc use.
    let root = install().map(Arc::new);
    app.insert_resource(ActionDatRoot(root.clone()));
    app.insert_resource(kuluu_render::ffxi_actor_render::ActorDatRoot(root));
    app.init_resource::<Time>();
    app.init_resource::<bevy::asset::Assets<bevy::prelude::Mesh>>();
    app.init_resource::<bevy::asset::Assets<kuluu_render::ffxi_particle_material::FfxiParticleMaterial>>();
    app.init_resource::<bevy::asset::Assets<bevy::image::Image>>();
    // The plugin's Update chain includes poll_action_dat_tasks (scheduler_runtime.rs),
    // which takes a bare Res<CameraMode>; a bare app has no such resource, so the first
    // update panics.
    app.init_resource::<kuluu_render::camera::CameraMode>();
    app.add_plugins(SchedulerRuntimePlugin);
    // The plugin's chain is .after(dispatch_action_overlay) - register it and the pose pass in the
    // production order (lib.rs: overlay before tick). Pinning the pose pass between the melee
    // dispatcher and the routine tick makes S9's D5 hold path run on the event frame itself:
    // the latch + queued `dead` are visible to the pose pass BEFORE tick_active_schedulers fires
    // the fall-over, so dead_fall_over_pending() is exercised instead of being dead code here.
    app.add_systems(
        Update,
        (
            dispatch_action_overlay.before(tick_live_ffxi_actors),
            apply_invis_flag_system.before(tick_live_ffxi_actors),
            tick_live_ffxi_actors
                .after(kuluu_render::scheduler_runtime::dispatch_melee_action_started)
                .before(kuluu_render::scheduler_runtime::tick_active_schedulers),
        ),
    );
    app.add_message::<SfxEvent>();
    app.init_resource::<EventLog>();
    app.init_resource::<TrackedEntities>();
    app.init_resource::<SpellSuffixCache>();
    app.init_resource::<SceneState>();
    app.init_resource::<EntityMotion>();
    app.init_resource::<RestStance>();
    app.init_resource::<WalkMode>();
    app.init_resource::<SelfMoveIntent>();
    app.init_resource::<Target>();
    app.init_resource::<FfxiSkinRegistry>();
    app.init_resource::<FfxiSkinnedMaterialCache>();
    app.init_resource::<bevy::asset::Assets<kuluu_render::skinned_ffxi_material::FfxiSkinnedMaterial>>();
    // Production visibility ownership (lib.rs): apply_invis_flag_system resets every skinned model
    // root's Visibility from the wire invis flag each frame, and tick_live_ffxi_actors runs after it
    // so a status-INVISIBLE entity's Hidden write wins for that frame. The rig must mirror both: with
    // no reset system in place, a once-set Hidden would latch for the rest of the scenario here
    // (s12's resurface).
    app.init_resource::<EntityTable>();
    app.insert_resource(EntityMaterials {
        pc: Default::default(),
        self_pc: Default::default(),
        npc: Default::default(),
        mob: Default::default(),
        pet: Default::default(),
        other: Default::default(),
        aggro: Default::default(),
        mob_claimed_self: Default::default(),
        mob_claimed_other: Default::default(),
        invis_orb: Default::default(),
    });
    let deadline = Instant::now() + GLOBAL_EFFECT_LOAD_TIMEOUT;
    while !app.world().contains_resource::<GlobalEffectDir>() {
        assert!(
            Instant::now() < deadline,
            "global effect directory did not load before the fixture readiness deadline"
        );
        step(&mut app);
        std::thread::yield_now();
    }
    assert!(
        app.world()
            .resource::<GlobalEffectDir>()
            .schedulers
            .iter()
            .any(|s| s.name == *b"dam0"),
        "global effect directory must contain the authored melee dispatch routine dam0"
    );
    app
}

/// Tracked parent (WorldEntity + Children) with one render-actor child. The scheduler systems
/// arm/run routines on the PARENT; the pose path and stage consumers act on the CHILD.
fn spawn_actor(
    app: &mut App,
    world_id: u32,
    kind: EntityKind,
    loaded: &LoadedActor,
) -> (Entity, Entity) {
    let actor = make_render_actor(loaded, 0, Vec::new(), world_id, 0.0, 1.0);
    // The pose path's query requires GlobalTransform + Visibility on the model root; a bare
    // spawn in this rig gets neither (Bevy does not auto-insert them here), so insert both -
    // matching what ffxi_actor_render.rs's spawn_live_actor gives every production actor.
    let child = app
        .world_mut()
        .spawn((
            actor,
            Transform::default(),
            GlobalTransform::default(),
            Visibility::default(),
        ))
        .id();
    let parent = app
        .world_mut()
        .spawn(WorldEntity {
            id: world_id,
            act_index: 0,
            kind,
        })
        .id();
    app.world_mut().entity_mut(child).insert(ChildOf(parent));
    // Production shape (scene.rs): the wire entity carries FfxiRenderRoot pointing at its model
    // root; that link is how apply_invis_flag_system finds each frame's visibility reset target.
    app.world_mut()
        .entity_mut(parent)
        .insert(FfxiRenderRoot(child));

    let mut tracked = app.world_mut().resource_mut::<TrackedEntities>();
    tracked.by_id.insert(world_id, parent);

    let mut state = app.world_mut().resource_mut::<SceneState>();
    state.snapshot.entities.push(kuluu_snapshot::Entity {
        id: world_id,
        act_index: 0,
        kind,
        name: None,
        pos: kuluu_snapshot::Vec3::default(),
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
        status: 0,
        char_flags: Default::default(),
        monstrosity: false,
        monster_name: None,
        costume: None,
        name_vis: None,
    });
    (parent, child)
}

/// None only when there is no retail install (the guard prints its skip); a model that exists
/// but fails to load is a failure, not a skip.
fn load_model(file: u32) -> Option<LoadedActor> {
    let root = install()?;
    Some(load_npc(&root, file).unwrap_or_else(|e| panic!("model DAT {file} failed to load: {e:?}")))
}

fn load_rarab() -> Option<LoadedActor> {
    load_model(RARAB_FILE)
}

fn load_worm() -> Option<LoadedActor> {
    load_model(WORM_FILE)
}

fn load_nolda() -> Option<LoadedActor> {
    load_model(NOLDA_FILE)
}

/// The inlined DamageCallback of ati0 lands at routine frame 36 (dada @32 + 4 delay). The floor
/// sits well clear of packet arrival (the reaction reaches the victim ~30 frames after the swing
/// event once the overlay + flinch dispatch run), so anything under it fired on the BATTLE2
/// packet rather than at the inlined callback; the measured impact lands a few frames inside the
/// authored 36, so the floor keeps a margin below that without drifting toward packet arrival.
const IMPACT_FRAME_MIN: u32 = 24;

/// HumeM skeleton with a main-hand weapon: the armed-race base whose motion DAT ships ati0..2
/// but no bti0/cti0/dti0 (the D6 fallback case).
fn load_humem() -> Option<LoadedActor> {
    let root = install()?;
    let mut equipment = vec![HUME_M_MAIN_WEAPON_FILE];
    equipment.extend(
        (1u16..=5)
            .filter_map(|slot| kuluu_render::look_resolver::resolve_equipment_slot(slot << 12, 1)),
    );
    match load_pc(
        &root,
        1,
        false,
        &equipment,
        None,
        Some(HUME_M_MAIN_WEAPON_FILE),
        None,
    ) {
        Ok(loaded) => Some(loaded),
        Err(e) => {
            eprintln!("skipping rabbit_tester: HumeM PC failed to load: {e}");
            None
        }
    }
}

fn step(app: &mut App) {
    app.world_mut()
        .resource_mut::<Time>()
        .advance_by(Duration::from_secs_f32(1.0 / 60.0));
    app.update();
}

/// One routine frame per call; returns the update index (1-based).
fn step_n(app: &mut App, n: u32) -> u32 {
    for _ in 0..n {
        step(app);
    }
    n
}

/// Reads through a `&World` handed in by [`watch`] so the closure does not borrow
/// the `App` that `step` mutably drives.
fn active_clip(world: &bevy::prelude::World, child: Entity) -> Option<String> {
    world
        .entity(child)
        .get::<FfxiRenderActor>()?
        .active_action_clip()
        .map(|c| c.as_str().to_string())
}

/// The clip the pose pass selected (idl?/wlk?/run?/cor?...), or None before its first run.
fn pose_clip(world: &bevy::prelude::World, child: Entity) -> Option<String> {
    world
        .entity(child)
        .get::<FfxiRenderActor>()?
        .current_clip_id()
        .map(|c| c.as_str().to_string())
}

/// The Motion clip stems (`at0`, `at1`, ...) of every authored variant of a limb's standing swing.
/// A melee round draws one variant per swing (kuluu-next-f6s0.19.15), so a swing may play any of them.
fn swing_variant_stems(loaded: &LoadedActor, limb: &[u8; 3]) -> Vec<String> {
    let mut stems: Vec<String> = loaded
        .all_routines()
        .iter()
        .filter(|(id, _)| id.as_str().as_bytes().get(..3) == Some(&limb[..]))
        .flat_map(|(_, routine)| routine.stages.iter())
        .filter(|t| t.stage.kind == ffxi_dat::scheduler::StageKind::Motion)
        .map(|t| {
            String::from_utf8_lossy(&t.stage.id)
                .trim_end()
                .trim_end_matches('?')
                .to_string()
        })
        .collect();
    stems.sort();
    stems.dedup();
    stems
}

fn routines(world: &bevy::prelude::World, parent: Entity) -> Vec<[u8; 4]> {
    world
        .entity(parent)
        .get::<ActiveSchedulers>()
        .map(|s| s.routine_names().collect())
        .unwrap_or_default()
}

// .agents/skills/retail-observe/references/2026-10-04-melee-damage-dispatch.md Conditions selecting reactions
const PC_ATTACKER_CRIT_SPARK: [u8; 4] = *b"hi14";
const MOB_ATTACKER_CRIT_SPARK: [u8; 4] = *b"hi29";

fn runs_crit_spark(world: &bevy::prelude::World, parent: Entity) -> bool {
    let active = routines(world, parent);
    active.contains(&PC_ATTACKER_CRIT_SPARK) || active.contains(&MOB_ATTACKER_CRIT_SPARK)
}

/// Push a BATTLE2 event and return the update index it was pushed after.
fn push_battle2(
    app: &mut App,
    actor_id: u32,
    action_kind: u8,
    target: Option<u32>,
    result: Option<ResultBlock>,
) -> u32 {
    let ev = action_event(&pack_battle2(actor_id, action_kind, target, result));
    app.world_mut().resource_mut::<EventLog>().push(ev);
    0
}

fn remove_global_ldam(app: &mut App, victim: &LoadedActor) {
    assert!(victim.all_routines().values().all(|s| s.name != *b"ldam"));
    let mut g = app.world_mut().resource_mut::<GlobalEffectDir>();
    assert!(
        g.schedulers.iter().any(|s| s.name == *b"ldam"),
        "global ldam must exist before the fixture removes it"
    );
    g.schedulers.retain(|s| s.name != *b"ldam");
    assert!(g.schedulers.iter().all(|s| s.name != *b"ldam"));
    assert!(
        g.schedulers.iter().any(|s| s.name == *b"dam0"),
        "the fixture must preserve the authored melee dispatch routine"
    );
}

/// Drive `window` updates after the event; return (first update index in [1..=window] where
/// `probe` holds, per-update samples). The probe sees post-update state through a fresh
/// `&World`, so it cannot hold a borrow across `step`.
fn watch(
    app: &mut App,
    window: u32,
    mut probe: impl FnMut(u32, &bevy::prelude::World) -> bool,
) -> (Option<u32>, Vec<bool>) {
    let mut first = None;
    let mut samples = Vec::with_capacity(window as usize);
    for i in 1..=window {
        step(app);
        let hit = probe(i, app.world());
        samples.push(hit);
        if hit && first.is_none() {
            first = Some(i);
        }
    }
    (first, samples)
}

/// S1/S2 - spawn + idle baseline. S1: spawn Rarab, no events. No panic; the pose settles
/// on an idl? clip and stays there.
#[test]
fn s1_spawn_settles_on_idle() {
    let Some(loaded) = load_rarab() else { return };
    let mut app = build_app();
    let (_, child) = spawn_actor(&mut app, RARAB_W, EntityKind::Mob, &loaded);

    step_n(&mut app, 30);
    let clip = pose_clip(app.world(), child).expect("pose pass ran");
    assert!(
        clip.starts_with("idl"),
        "fresh Rarab idles on {clip}, not a battle/death clip"
    );

    step_n(&mut app, 180);
    let clip = pose_clip(app.world(), child).expect("pose pass ran");
    assert!(clip.starts_with("idl"), "idle held for 3 s, now {clip}");
}

/// S3/S4 - gait selection from the motion sample.
fn moving_sample(speed: f32) -> MotionSample {
    // Only `moving` drives the pose pass in this rig (combat_stance.rs's
    // track_entity_motion_system is not registered); gait selection reads
    // speed > speed_base, not this value.
    MotionSample {
        speed,
        moving: true,
        ..Default::default()
    }
}

/// Wire speed bytes the S3/S4 gait tests drive: at the base the gait rule
/// (speed > speed_base) selects walk, above it run.
const GAIT_BASE_SPEED: u8 = 40;
const GAIT_RUN_SPEED: u8 = 50;

/// Set the wire speed bytes on an entity's snapshot entry; the next pose pass rebuilds the
/// index from them and applies the gait rule (run = speed > speed_base).
fn set_wire_gait(app: &mut App, world_id: u32, speed: u8, speed_base: u8) {
    let mut state = app.world_mut().resource_mut::<SceneState>();
    for e in &mut state.snapshot.entities {
        if e.id == world_id {
            e.speed = speed;
            e.speed_base = speed_base;
        }
    }
}

/// S3: moving with the wire speed at its base selects the wlk? hop clip.
#[test]
fn s3_walk_gait_selects_wlk_clip() {
    let Some(loaded) = load_rarab() else { return };
    let mut app = build_app();
    let (_, child) = spawn_actor(&mut app, RARAB_W, EntityKind::Mob, &loaded);
    step_n(&mut app, 10);

    app.world_mut()
        .resource_mut::<EntityMotion>()
        .by_id
        .insert(RARAB_W, moving_sample(1.0));
    set_wire_gait(&mut app, RARAB_W, GAIT_BASE_SPEED, GAIT_BASE_SPEED);

    let (first, _) = watch(&mut app, 60, |i, w| {
        i >= 2 && pose_clip(w, child).is_some_and(|c| c.starts_with("wlk"))
    });
    assert!(
        first.is_some(),
        "walk gait selected wlk? within 1 s (Rarab's hop clip)"
    );
}

/// S4: moving with the wire speed above its base selects run?.
#[test]
fn s4_run_gait_selects_run_clip() {
    let Some(loaded) = load_rarab() else { return };
    let mut app = build_app();
    let (_, child) = spawn_actor(&mut app, RARAB_W, EntityKind::Mob, &loaded);
    step_n(&mut app, 10);

    app.world_mut()
        .resource_mut::<EntityMotion>()
        .by_id
        .insert(RARAB_W, moving_sample(4.0));
    set_wire_gait(&mut app, RARAB_W, GAIT_RUN_SPEED, GAIT_BASE_SPEED);

    let (first, _) = watch(&mut app, 60, |i, w| {
        i >= 2 && pose_clip(w, child).is_some_and(|c| c.starts_with("run"))
    });
    assert!(first.is_some(), "run gait selected run? within 1 s");
}

// .agents/skills/retail-observe/references/2026-10-04-melee-damage-dispatch.md Conditions selecting reactions
#[test]
fn s5_swing_impact_runs_authored_reaction_and_flinches_the_pc() {
    let (Some(rarab), Some(humem)) = (load_rarab(), load_humem()) else {
        return;
    };
    let mut app = build_app();
    let (atk_parent, atk_child) = spawn_actor(&mut app, RARAB_W, EntityKind::Mob, &rarab);
    let (vic_parent, vic_child) = spawn_actor(&mut app, HUMEM_W, EntityKind::Pc, &humem);
    step_n(&mut app, 10);

    push_battle2(&mut app, RARAB_W, 1, Some(HUMEM_W), Some((0, 0, 0, 0, 0)));

    let no_spark = |w: &bevy::prelude::World| {
        assert!(
            !runs_crit_spark(w, atk_parent) && !runs_crit_spark(w, vic_parent),
            "a non-critical hit runs no crtl spark"
        );
    };
    let swing_stems = swing_variant_stems(&rarab, b"ati");
    assert!(
        !swing_stems.is_empty(),
        "Rarab authors a standing ati? swing"
    );
    let (swing_at, _) = watch(&mut app, 5, |i, w| {
        no_spark(w);
        i >= 1
            && active_clip(w, atk_child)
                .is_some_and(|c| swing_stems.iter().any(|stem| c.starts_with(stem.as_str())))
    });
    assert!(
        swing_at.is_some(),
        "attacker plays the Motion clip of one of its ati? swings {swing_stems:?}"
    );

    let (impact_at, _) = watch(&mut app, 45, |_i, w| {
        no_spark(w);
        routines(w, vic_parent).contains(b"damg")
            && active_clip(w, vic_child).is_some_and(|c| c.starts_with("dfm"))
    });
    assert!(
        impact_at.is_some_and(|f| f >= IMPACT_FRAME_MIN),
        "authored victim reaction with dfm? flinch fired at the inlined-0x2B frame (~36), not on \
         packet arrival",
    );
}

// .agents/skills/retail-observe/references/2026-10-04-melee-damage-dispatch.md Conditions selecting reactions
#[test]
fn s5b_mob_victim_normal_hit_runs_authored_reaction_and_flinches() {
    let Some(rarab) = load_rarab() else { return };
    let mut app = build_app();
    let (_, atk_child) = spawn_actor(&mut app, RARAB_W, EntityKind::Mob, &rarab);
    let (vic_parent, vic_child) = spawn_actor(&mut app, RARAB2_W, EntityKind::Mob, &rarab);
    step_n(&mut app, 10);

    push_battle2(&mut app, RARAB_W, 1, Some(RARAB2_W), Some((0, 0, 0, 0, 0)));

    let (impact_at, _) = watch(&mut app, 45, |_i, w| {
        routines(w, vic_parent).contains(b"damg")
            && active_clip(w, vic_child).is_some_and(|c| c.starts_with("dfi"))
    });
    assert!(
        impact_at.is_some_and(|f| f >= IMPACT_FRAME_MIN),
        "normal hit runs an authored reaction with dfi? flinch on the mob victim"
    );
    assert!(active_clip(app.world(), atk_child).is_some());
}

// .agents/skills/retail-observe/references/2026-10-04-melee-damage-dispatch.md Routine actor roles
#[test]
fn s6_ordinary_crit_flinches_the_pc_without_ldam() {
    let (Some(rarab), Some(humem)) = (load_rarab(), load_humem()) else {
        return;
    };
    let mut app = build_app();
    let (atk_parent, atk_child) = spawn_actor(&mut app, RARAB_W, EntityKind::Mob, &rarab);
    let (vic_parent, vic_child) = spawn_actor(&mut app, HUMEM_W, EntityKind::Pc, &humem);
    step_n(&mut app, 10);

    push_battle2(
        &mut app,
        RARAB_W,
        1,
        Some(HUMEM_W),
        Some((0, 0, ffxi_proto::melee::INFO_CRITICAL_HIT.into(), 3, 0)),
    );

    let mut spark_at = None;
    let (impact_at, _) = watch(&mut app, 45, |i, w| {
        let active = routines(w, vic_parent);
        assert!(
            !active.contains(b"ldam"),
            "ordinary melee does not call ldam"
        );
        assert!(
            !runs_crit_spark(w, vic_parent),
            "crtl runs on the attacker, not the victim"
        );
        assert!(
            !routines(w, atk_parent).contains(&PC_ATTACKER_CRIT_SPARK),
            "a mob attacker never selects the player spark"
        );
        if spark_at.is_none() && routines(w, atk_parent).contains(&MOB_ATTACKER_CRIT_SPARK) {
            spark_at = Some(i);
        }
        (active.contains(b"damg") || active.contains(b"damh"))
            && active_clip(w, vic_child).is_some_and(|c| c.starts_with("dfm"))
    });
    assert!(
        impact_at.is_some_and(|f| f >= IMPACT_FRAME_MIN),
        "ordinary crit runs an authored damage routine and dfm? flinch at the impact frame"
    );
    assert!(
        spark_at.is_some_and(|f| f >= IMPACT_FRAME_MIN),
        "a mob attacker's crit runs the mob spark on the attacker at impact, got {spark_at:?}"
    );

    let sway = routines(app.world(), vic_parent).contains(b"sway");
    assert!(!sway, "kb=0 adds no sway alongside the crit reaction");
    assert!(active_clip(app.world(), atk_child).is_some());
}

// .agents/skills/retail-observe/references/2026-10-04-melee-damage-dispatch.md Conditions selecting reactions
#[test]
fn s6e_pc_attacker_crit_runs_the_player_spark_on_the_attacker() {
    let (Some(rarab), Some(humem)) = (load_rarab(), load_humem()) else {
        return;
    };
    let mut app = build_app();
    let (vic_parent, _) = spawn_actor(&mut app, RARAB_W, EntityKind::Mob, &rarab);
    let (atk_parent, _) = spawn_actor(&mut app, HUMEM_W, EntityKind::Pc, &humem);
    step_n(&mut app, 10);

    push_battle2(
        &mut app,
        HUMEM_W,
        1,
        Some(RARAB_W),
        Some((0, 0, ffxi_proto::melee::INFO_CRITICAL_HIT.into(), 3, 0)),
    );

    let (spark_at, _) = watch(&mut app, 50, |_i, w| {
        assert!(
            !runs_crit_spark(w, vic_parent),
            "crtl runs on the attacker, not the victim"
        );
        assert!(
            !routines(w, atk_parent).contains(&MOB_ATTACKER_CRIT_SPARK),
            "a player attacker never selects the mob spark"
        );
        routines(w, atk_parent).contains(&PC_ATTACKER_CRIT_SPARK)
    });
    assert!(
        spark_at.is_some_and(|f| f >= IMPACT_FRAME_MIN),
        "a player attacker's crit runs the player spark on the attacker at impact, got {spark_at:?}"
    );
}

// .agents/skills/retail-observe/references/2026-10-04-melee-damage-dispatch.md Conditions selecting reactions
#[test]
fn s6b_ordinary_crit_flinches_the_mob_without_ldam() {
    let Some(rarab) = load_rarab() else { return };
    let mut app = build_app();
    let (_, atk_child) = spawn_actor(&mut app, RARAB_W, EntityKind::Mob, &rarab);
    let (vic_parent, vic_child) = spawn_actor(&mut app, RARAB2_W, EntityKind::Mob, &rarab);
    step_n(&mut app, 10);

    push_battle2(
        &mut app,
        RARAB_W,
        1,
        Some(RARAB2_W),
        Some((0, 0, ffxi_proto::melee::INFO_CRITICAL_HIT.into(), 3, 0)),
    );

    let (impact_at, _) = watch(&mut app, 45, |_i, w| {
        let active = routines(w, vic_parent);
        assert!(
            !active.contains(b"ldam"),
            "ordinary melee does not call ldam"
        );
        (active.contains(b"damg") || active.contains(b"damh"))
            && active_clip(w, vic_child).is_some_and(|c| c.starts_with("dfi"))
    });
    assert!(
        impact_at.is_some_and(|f| f >= IMPACT_FRAME_MIN),
        "crit flinches the mob victim with dfi?"
    );
    assert!(active_clip(app.world(), atk_child).is_some());
}

// .agents/skills/retail-observe/references/2026-10-04-melee-damage-dispatch.md Authored ordinary melee chain
#[test]
fn s6c_ordinary_crit_without_ldam_retains_authored_reaction() {
    let (Some(rarab), Some(nolda)) = (load_rarab(), load_nolda()) else {
        return;
    };
    let mut app = build_app();
    let (_, atk_child) = spawn_actor(&mut app, RARAB_W, EntityKind::Mob, &rarab);
    let (vic_parent, _) = spawn_actor(&mut app, NOLDA_W, EntityKind::Mob, &nolda);
    step_n(&mut app, 10);
    remove_global_ldam(&mut app, &nolda);

    push_battle2(&mut app, RARAB_W, 1, Some(NOLDA_W), Some((0, 0, 2, 3, 0)));

    let (impact_at, _) = watch(&mut app, 45, |_i, w| {
        routines(w, vic_parent).contains(b"damg") && !routines(w, vic_parent).contains(b"ldam")
    });
    assert!(
        impact_at.is_some_and(|f| f >= IMPACT_FRAME_MIN),
        "ordinary crit retains an authored reaction at impact without ldam"
    );
    assert!(active_clip(app.world(), atk_child).is_some());
}

#[test]
fn s6d_medium_hit_without_ldam_retains_authored_reaction() {
    let (Some(rarab), Some(nolda)) = (load_rarab(), load_nolda()) else {
        return;
    };
    let mut app = build_app();
    spawn_actor(&mut app, RARAB_W, EntityKind::Mob, &rarab);
    let (vic_parent, _) = spawn_actor(&mut app, NOLDA_W, EntityKind::Mob, &nolda);
    step_n(&mut app, 10);
    remove_global_ldam(&mut app, &nolda);

    push_battle2(&mut app, RARAB_W, 1, Some(NOLDA_W), Some((0, 0, 0, 2, 0)));

    let (impact_at, _) = watch(&mut app, 45, |_i, w| {
        routines(w, vic_parent).contains(b"damg")
    });
    assert!(
        impact_at.is_some_and(|f| f >= IMPACT_FRAME_MIN),
        "non-critical hits retain an authored reaction at impact without ldam"
    );
}

/// S8 - the Cib Info chunk through the live load pipeline: model scale and movement type.
/// The (scale, movement_type) of an entity's LIVE render root, or None while the placeholder
/// (empty instance slots) still stands in. poll_load_actor_tasks despawns the placeholder and
/// spawns the real actor with the PreparedActor's resolved scale; FfxiRenderActor.scale is the
/// value advance_actor_pose feeds to RootTransform every frame.
fn live_root_probe(
    world: &bevy::prelude::World,
    parent: Entity,
) -> Option<(f32, ffxi_dat::cib::MovementType)> {
    let root = world.entity(parent).get::<FfxiRenderRoot>()?.0;
    let actor = world.entity(root).get::<FfxiRenderActor>()?;
    if actor.instance_slots().is_empty() {
        return None;
    }
    Some((actor.scale, actor.movement_type()))
}

/// S8: the Cib Info chunk drives two live-pipeline decisions. The bat's scale byte (85) must
/// reach its render root as a 0.85 multiplier and its movement byte (3 = Flying) must land on
/// the actor; the walker's scale byte (100) must leave it at exactly 1.0 with Walking.
#[test]
fn s8_info_chunk_scale_and_movement_reach_the_live_actor() {
    let Some(bat) = load_model(BAT_FILE) else {
        return;
    };
    let Some(walker) = load_model(WALKER_FILE) else {
        return;
    };

    // Data level: the parse itself (vekien/xi-model-viewer ui/js/dat/inspect.js
    // parseInspectInfo :1378 - b[0] movement, b[10] scale).
    let bat_cib = bat.cib().expect("bat DAT carries a 0x45 Info chunk");
    assert_eq!(bat_cib.movement_type, ffxi_dat::cib::MovementType::Flying);
    assert!(
        (bat_cib.scale_factor(0) - 0.85).abs() < f32::EPSILON,
        "scale byte 85 -> 0.85"
    );
    let walker_cib = walker.cib().expect("walker DAT carries a 0x45 Info chunk");
    assert_eq!(
        walker_cib.movement_type,
        ffxi_dat::cib::MovementType::Walking
    );
    assert!(
        (walker_cib.scale_factor(0) - 1.0).abs() < f32::EPSILON,
        "scale byte 100 -> 1.0"
    );

    // Live pipeline: build_app lacks the load-pipeline resources; add exactly what production's
    // dat_mmb chain (kuluu-render-gfx/src/dat_mmb.rs DatOverlayPlugin) registers for kick/poll.
    let mut app = build_app();
    app.init_resource::<bevy::asset::Assets<kuluu_render::skinned_ffxi_material::FfxiSkinnedMaterial>>();
    app.init_resource::<FfxiSkinnedMaterialCache>();
    app.init_resource::<bevy::asset::Assets<StandardMaterial>>();
    app.insert_resource(kuluu_render::graphics_settings::GraphicsSettings::default());
    app.init_resource::<ActorLoadInFlight>();
    app.insert_resource(kuluu_render::ffxi_actor_render::ActorDatRoot(
        install().map(Arc::new),
    ));
    app.add_message::<LoadActorRequest>();
    app.add_message::<kuluu_render::ffxi_actor_render::ActorLookPublished>();
    app.insert_resource(EntityMesh);
    app.add_systems(
        Update,
        (kick_load_actor_tasks, poll_load_actor_tasks).chain(),
    );

    let (bat_parent, _) = spawn_actor(&mut app, BAT_W, EntityKind::Mob, &bat);
    let (walker_parent, _) = spawn_actor(&mut app, WALKER_W, EntityKind::Mob, &walker);

    // The production request shape (kuluu-render-actors/src/look_resolver.rs dispatch_look_driven_models
    // writes the same message; kuluu-render-world/src/picking.rs send_click shows the World-side write
    // through the Messages resource).
    for (id, file) in [(BAT_W, BAT_FILE), (WALKER_W, WALKER_FILE)] {
        app.world_mut()
            .resource_mut::<bevy::ecs::message::Messages<LoadActorRequest>>()
            .write(LoadActorRequest {
                entity_id: id,
                subject: ActorSubject::Npc {
                    file_id: file,
                    graph_size: 0,
                    scale_percent: None,
                },
            });
    }

    let mut bat_live = None;
    let mut walker_live = None;
    watch(&mut app, 900, |_i, w| {
        if bat_live.is_none() {
            bat_live = live_root_probe(w, bat_parent);
        }
        if walker_live.is_none() {
            walker_live = live_root_probe(w, walker_parent);
        }
        bat_live.is_some() && walker_live.is_some()
    });

    let Some((bat_scale, bat_move)) = bat_live else {
        panic!("bat never left the placeholder root within 900 frames");
    };
    assert!(
        (bat_scale - 0.85).abs() < f32::EPSILON,
        "bat live root scale is {bat_scale}, expected 0.85 from Info byte 85"
    );
    assert_eq!(bat_move, ffxi_dat::cib::MovementType::Flying);
    // The bat DAT carries no 0x5E chunk, so its live actor fades over the default range.
    let bat_fade = app
        .world()
        .get::<kuluu_render::near_camera_fade::NearCameraFadeRange>(bat_parent);
    assert_eq!(
        bat_fade.copied(),
        Some(kuluu_render::near_camera_fade::NearCameraFadeRange::default())
    );

    let Some((walker_scale, walker_move)) = walker_live else {
        panic!("walker never left the placeholder root within 900 frames");
    };
    assert!(
        (walker_scale - 1.0).abs() < f32::EPSILON,
        "scale byte 100 must leave the walker at exactly 1.0, got {walker_scale}"
    );
    assert_eq!(walker_move, ffxi_dat::cib::MovementType::Walking);
}

/// S7 - miss / guard / parry / knockback. S7a: Miss runs `sway` on the victim (sound-only for
/// Rarab - assert the routine, not a clip).
#[test]
fn s7a_miss_runs_sway() {
    let Some(rarab) = load_rarab() else { return };
    let mut app = build_app();
    spawn_actor(&mut app, RARAB_W, EntityKind::Mob, &rarab);
    let (vic_parent, _) = spawn_actor(&mut app, RARAB2_W, EntityKind::Mob, &rarab);
    step_n(&mut app, 10);

    push_battle2(&mut app, RARAB_W, 1, Some(RARAB2_W), Some((1, 0, 0, 0, 0)));

    let (impact_at, _) = watch(&mut app, 45, |_i, w| {
        routines(w, vic_parent).contains(b"sway")
    });
    assert!(
        impact_at.is_some_and(|f| f >= IMPACT_FRAME_MIN),
        "miss runs sway on the victim at the impact frame"
    );
}

/// S7b: Guard runs `gurd`, whose Motion stage plays the gud? clip.
#[test]
fn s7b_guard_plays_gud_clip() {
    let Some(rarab) = load_rarab() else { return };
    let mut app = build_app();
    spawn_actor(&mut app, RARAB_W, EntityKind::Mob, &rarab);
    let (vic_parent, vic_child) = spawn_actor(&mut app, RARAB2_W, EntityKind::Mob, &rarab);
    step_n(&mut app, 10);

    push_battle2(&mut app, RARAB_W, 1, Some(RARAB2_W), Some((2, 0, 0, 0, 0)));

    let (impact_at, _) = watch(&mut app, 45, |_i, w| {
        routines(w, vic_parent).contains(b"gurd")
            && active_clip(w, vic_child).is_some_and(|c| c.starts_with("gud"))
    });
    assert!(
        impact_at.is_some_and(|f| f >= IMPACT_FRAME_MIN),
        "guard plays the gud? clip via gurd's Motion stage"
    );
}

/// S7c: Parry runs `pary`, which also carries a gud? Motion stage.
#[test]
fn s7c_parry_plays_gud_clip() {
    let Some(rarab) = load_rarab() else { return };
    let mut app = build_app();
    spawn_actor(&mut app, RARAB_W, EntityKind::Mob, &rarab);
    let (vic_parent, vic_child) = spawn_actor(&mut app, RARAB2_W, EntityKind::Mob, &rarab);
    step_n(&mut app, 10);

    push_battle2(&mut app, RARAB_W, 1, Some(RARAB2_W), Some((3, 0, 0, 0, 0)));

    let (impact_at, _) = watch(&mut app, 45, |_i, w| {
        routines(w, vic_parent).contains(b"pary")
            && active_clip(w, vic_child).is_some_and(|c| c.starts_with("gud"))
    });
    assert!(
        impact_at.is_some_and(|f| f >= IMPACT_FRAME_MIN),
        "parry plays the gud? clip via pary's Motion stage"
    );
}

// .agents/skills/retail-observe/references/2026-10-04-melee-recoil-and-result-fields.md Authored sway is a separate resolution arm
#[test]
fn s7d_successful_hit_with_knockback_does_not_select_miss_sway() {
    let Some(rarab) = load_rarab() else { return };
    let mut app = build_app();
    spawn_actor(&mut app, RARAB_W, EntityKind::Mob, &rarab);
    let (vic_parent, _) = spawn_actor(&mut app, RARAB2_W, EntityKind::Mob, &rarab);
    step_n(&mut app, 10);

    push_battle2(&mut app, RARAB_W, 1, Some(RARAB2_W), Some((0, 0, 0, 0, 2)));

    let (impact_at, _) = watch(&mut app, 45, |_i, w| {
        let active = routines(w, vic_parent);
        assert!(
            !active.contains(b"sway"),
            "successful-hit damage dispatch does not select the miss reaction"
        );
        active.contains(b"damg") || active.contains(b"damh")
    });
    assert!(
        impact_at.is_some_and(|f| f >= IMPACT_FRAME_MIN),
        "successful hit with knockback retains the authored damage reaction at impact"
    );
}

/// S8b - stun: observation only. BATTLE2 carries no stun payload - the status byte path is
/// untraced in LSB, so this
/// scenario documents what the snapshot carries instead of asserting a DAT-driven stun clip.
/// A result-less body must not arm any reaction and must not panic.
#[test]
fn s8b_resultless_body_arms_nothing() {
    let Some(rarab) = load_rarab() else { return };
    let mut app = build_app();
    spawn_actor(&mut app, RARAB_W, EntityKind::Mob, &rarab);
    let (vic_parent, _) = spawn_actor(&mut app, RARAB2_W, EntityKind::Mob, &rarab);
    step_n(&mut app, 10);

    push_battle2(&mut app, RARAB_W, 1, Some(RARAB2_W), None);
    step_n(&mut app, 60);

    let got = routines(app.world(), vic_parent);
    assert!(
        got.iter().all(|r| *r == *b"init"),
        "a result-less BATTLE2 arms no victim reaction, got {:?}",
        got.iter()
            .map(|r| std::str::from_utf8(r).unwrap_or("?"))
            .collect::<Vec<_>>()
    );
}

/// S9 - Defeated: the dead routine falls over instead of popping to a corpse. Hit with
/// info=Defeated on a Rarab victim. The `dead` routine runs immediately:
/// ded? fall-over at its first Motion stage, and the pose pass holds idle across the gap -
/// without flashing cor? before ded? owns the pose (D5). build_app pins the pose pass between
/// dispatch_melee_action_started and tick_active_schedulers so the D5 hold path runs on the
/// event frame itself; dead_fall_over_pending() closes intra-update when the tick fires the
/// fall-over, so it is asserted through its observable effects (queued + ded? start + no cor?
/// flash) rather than sampled directly.
#[test]
fn s9_defeated_runs_dead_routine_and_holds_idle_across_the_gap() {
    let Some(rarab) = load_rarab() else { return };
    let mut app = build_app();
    spawn_actor(&mut app, RARAB_W, EntityKind::Mob, &rarab);
    let (vic_parent, vic_child) = spawn_actor(&mut app, RARAB2_W, EntityKind::Mob, &rarab);
    step_n(&mut app, 10);

    push_battle2(&mut app, RARAB_W, 1, Some(RARAB2_W), Some((0, 0, 1, 0, 0)));

    let (queued_at, _) = watch(&mut app, 3, |i, w| {
        i >= 1 && routines(w, vic_parent).contains(b"dead")
    });
    assert!(
        queued_at.is_some(),
        "Defeated latches the death path on this frame (F49)"
    );

    let mut cor_flashed = false;
    let (ded_at, _) = watch(&mut app, 12, |_i, w| {
        cor_flashed |= pose_clip(w, vic_child).is_some_and(|c| c.starts_with("cor"));
        active_clip(w, vic_child).is_some_and(|c| c.starts_with("ded"))
    });
    assert!(
        ded_at.is_some(),
        "the ded? fall-over clip starts within a few frames"
    );
    assert!(
        !cor_flashed,
        "the pose pass held idle across the fall-over gap - no cor? flash"
    );
}

/// S10 - limb selection from BATTLE2's animation field (D6). HumeM swings LeftAttack (anim=1).
/// Its motion DAT ships no bti0, so the overlay/pose
/// path must fall back to ati0 and play at0? - a model that lacks the limb still swings.
#[test]
fn s10_left_attack_without_bti0_falls_back_to_ati0() {
    let (Some(rarab), Some(humem)) = (load_rarab(), load_humem()) else {
        return;
    };
    let mut app = build_app();
    let (vic_parent, _) = spawn_actor(&mut app, RARAB_W, EntityKind::Mob, &rarab);
    let (atk_parent, atk_child) = spawn_actor(&mut app, HUMEM_W, EntityKind::Pc, &humem);
    step_n(&mut app, 10);

    push_battle2(&mut app, HUMEM_W, 1, Some(RARAB_W), Some((0, 1, 0, 0, 0)));

    let (swing_at, _) = watch(&mut app, 5, |i, w| {
        i >= 1 && active_clip(w, atk_child).is_some_and(|c| c.starts_with("at0"))
    });
    assert!(
        swing_at.is_some(),
        "HumeM ships no bti0 - LeftAttack falls back to ati0's at0? clip"
    );
    assert_eq!(
        app.world()
            .get::<kuluu_render::scheduler_runtime::PendingHitReaction>(atk_parent)
            .expect("reaction remains pending before the swing impact")
            .offhand_context,
        Some(false),
        "the resolved ati0 fallback must clear the offhand context despite the LeftAttack request"
    );

    // The left-swing context reaches dam0 only through its offhand selector; the swing must not
    // open one of dam0's sbNN blocks on the victim.
    let (reaction_at, _) = watch(&mut app, 45, |_i, w| {
        let active = routines(w, vic_parent);
        assert!(
            !active.iter().any(|name| name.starts_with(b"sb")),
            "a LeftAttack opens no dam0 sbNN block: {active:?}"
        );
        active.contains(b"damg")
    });
    assert!(
        reaction_at.is_some(),
        "the left swing still reaches dam0's successful arm"
    );
}

/// S10b: a model that DOES ship bti0 (ROM/352/115.DAT) swings LeftAttack and plays the Motion
/// clip of one of its own bti? variants instead of the ati? fallback. The round draws one bti?
/// variant, so any bti? clip passes. The bti? clips are shared swing clips (bti0 plays `at2?`),
/// not dedicated "bt" clips; they differ from every ati? clip, which proves the limb.
#[test]
fn s10b_left_attack_with_bti0_plays_the_limb_clip() {
    let Some(loaded) = load_model(LIMB_MODEL_FILE) else {
        return;
    };
    use ffxi_dat::datid::DatId;
    let routines = loaded.all_routines();
    let Some(bti) = routines.get(&DatId::from_str("bti0")) else {
        return;
    };
    assert!(
        bti.stages
            .iter()
            .any(|t| t.stage.kind == ffxi_dat::scheduler::StageKind::Motion),
        "LIMB_MODEL_FILE's bti0 carries a Motion stage"
    );

    let mut app = build_app();
    spawn_actor(&mut app, RARAB_W, EntityKind::Mob, &loaded);
    let (_, atk_child) = spawn_actor(&mut app, LIMB_W, EntityKind::Mob, &loaded);
    step_n(&mut app, 10);

    push_battle2(&mut app, LIMB_W, 1, Some(RARAB_W), Some((0, 1, 0, 0, 0)));

    let limb_stems = swing_variant_stems(&loaded, b"bti");
    let fallback_stems = swing_variant_stems(&loaded, b"ati");
    assert!(
        limb_stems.iter().all(|stem| !fallback_stems.contains(stem)),
        "the bti? and ati? clips differ, so the clip proves which limb played"
    );
    let (swing_at, _) = watch(&mut app, 5, |i, w| {
        i >= 1
            && active_clip(w, atk_child)
                .is_some_and(|c| limb_stems.iter().any(|stem| c.starts_with(stem.as_str())))
    });
    assert!(
        swing_at.is_some(),
        "a model that ships bti0 plays one of its own bti? clips {limb_stems:?} for LeftAttack, \
         not the ati? fallback {fallback_stems:?}"
    );
}

/// S11 - missing-routine fall-through: an active animationsub on a model without the named
/// routine must not freeze. A nonzero animationsub names a special
/// routine on the wire
/// (sub 1 -> `ini1`, FFXiMain.dll); retail plays that name on the model and no-ops when the
/// model does not ship it. Rarab's DAT ships no `ini1` routine, so the special tier must
/// fall through to locomotion instead of pinning current_clip: a not-moving mob idles on idl?
/// and keeps animating. Before the fall-through fix the miss registered the idle fallback as a
/// one-shot, which held its end frame forever (the spawn-pose freeze).
#[test]
fn s11_missing_routine_falls_through_on_a_model_without_ini1() {
    let Some(loaded) = load_rarab() else { return };
    use ffxi_dat::datid::DatId;
    assert!(
        !loaded.all_routines().contains_key(&DatId::from_str("ini1")),
        "Rarab's DAT must lack an ini1 routine for this scenario to mean anything"
    );
    let mut app = build_app();
    let (_, child) = spawn_actor(&mut app, RARAB_W, EntityKind::Mob, &loaded);

    // First observation at sub 0: retail's create path (FFXiMain) runs 'init' on the new
    // actor. Rarab ships no usable init motion, so the pose stays on idle; stepping also
    // establishes the prev state that makes the sub change below a genuine table trigger
    // instead of another create.
    step_n(&mut app, 2);

    // Active animationsub while visible: the sub names a special routine (FFXiMain); the pose
    // pass must resolve that name against this model and fall through.
    {
        let mut state = app.world_mut().resource_mut::<SceneState>();
        for e in &mut state.snapshot.entities {
            if e.id == RARAB_W {
                e.status = kuluu_snapshot::status_type::UPDATE;
                e.animationsub = 1;
            }
        }
    }

    step_n(&mut app, 30);
    let clip = pose_clip(app.world(), child).expect("pose pass ran");
    assert!(
        clip.starts_with("idl"),
        "an active sub on a model without an ini1 routine falls through to idle: got {clip}"
    );

    let mut frames = Vec::new();
    for _ in 0..5 {
        step_n(&mut app, 7);
        frames.push(
            app.world()
                .entity(child)
                .get::<FfxiRenderActor>()
                .unwrap()
                .last_frame,
        );
    }
    assert!(
        frames.windows(2).any(|w| w[0] != w[1]),
        "the idle loop is playing, not pinned on one frame: {frames:?}"
    );
}

/// S12 - worm special-pose cycle: create fires init; hiding follows status only, not clip
/// completion. The full special-pose lifecycle on a model that ships both routines (ROM/5/64.DAT).
/// First observation is a retail actor create and runs 'init': the pop-up sp0? plays once
/// and holds its end frame while the wire state stays up, with the model root visible throughout.
/// Retail hides only on status INVISIBLE, not on clip completion. A sub change then fires ini1
/// (dig-down sp1?), the buried window hides on status, resurface replays init instead of re-firing
/// ini1, and a sub clear settles back to locomotion.
#[test]
fn s12_worm_special_cycle_hides_only_on_status() {
    let Some(loaded) = load_worm() else { return };
    use ffxi_dat::datid::DatId;
    assert!(
        loaded.all_routines().contains_key(&DatId::from_str("init")),
        "worm DAT must ship the init load routine"
    );
    assert!(
        loaded.all_routines().contains_key(&DatId::from_str("ini1")),
        "worm DAT must ship the ini1 dig routine"
    );

    let mut app = build_app();
    let (parent, child) = spawn_actor(&mut app, WORM_W, EntityKind::Mob, &loaded);

    step_n(&mut app, 2);
    assert!(
        routines(app.world(), parent).contains(b"init"),
        "the create path fires init on the wire entity"
    );
    let clip = pose_clip(app.world(), child).expect("pose pass ran");
    assert!(
        clip.starts_with("sp0"),
        "worm spawn plays the init pop-up, got {clip}"
    );

    for _ in 0..4 {
        step_n(&mut app, 300);
        assert_eq!(
            app.world().get::<Visibility>(child),
            Some(&Visibility::default()),
            "a completed or holding pop-up must not hide the model"
        );
    }

    {
        let mut state = app.world_mut().resource_mut::<SceneState>();
        for e in &mut state.snapshot.entities {
            if e.id == WORM_W {
                e.status = kuluu_snapshot::status_type::UPDATE;
                e.animationsub = 1;
            }
        }
    }
    step_n(&mut app, 2);
    let clip = pose_clip(app.world(), child).expect("pose pass ran");
    assert!(
        clip.starts_with("sp1"),
        "dig start plays the ini1 dig-down, got {clip}"
    );

    {
        let mut state = app.world_mut().resource_mut::<SceneState>();
        for e in &mut state.snapshot.entities {
            if e.id == WORM_W {
                e.status = 3;
            }
        }
    }
    step_n(&mut app, 2);
    assert_eq!(
        app.world().get::<Visibility>(child),
        Some(&Visibility::Hidden),
        "status INVISIBLE hides the model"
    );

    {
        let mut state = app.world_mut().resource_mut::<SceneState>();
        for e in &mut state.snapshot.entities {
            if e.id == WORM_W {
                e.status = kuluu_snapshot::status_type::UPDATE;
            }
        }
    }
    step_n(&mut app, 2);
    assert_eq!(
        app.world().get::<Visibility>(child),
        Some(&Visibility::default())
    );
    let clip = pose_clip(app.world(), child).expect("pose pass ran");
    assert!(
        clip.starts_with("sp0"),
        "resurface replays the init pop-up, got {clip}"
    );

    {
        let mut state = app.world_mut().resource_mut::<SceneState>();
        for e in &mut state.snapshot.entities {
            if e.id == WORM_W {
                e.animationsub = 0;
            }
        }
    }
    let mut settled = false;
    for _ in 0..600 {
        step_n(&mut app, 1);
        if pose_clip(app.world(), child).is_some_and(|c| c.starts_with("idl")) {
            settled = true;
            break;
        }
    }
    assert!(
        settled,
        "settled worm idles on locomotion, got {:?}",
        pose_clip(app.world(), child)
    );
}

#[test]
fn bee_hit_and_miss_packets_reach_attack_poses_and_return_to_idle() {
    let (Some(bee), Some(humem)) = (load_model(1572), load_humem()) else {
        return;
    };
    let mut app = build_app();
    let (_, child) = spawn_actor(&mut app, RARAB_W, EntityKind::Mob, &bee);
    spawn_actor(&mut app, HUMEM_W, EntityKind::Pc, &humem);
    step_n(&mut app, 10);
    for resolution in [0, 1] {
        push_battle2(
            &mut app,
            RARAB_W,
            1,
            Some(HUMEM_W),
            Some((resolution, 0, 0, 0, 0)),
        );
        let (attack_at, _) = watch(&mut app, 30, |_, world| {
            active_clip(world, child).is_some_and(|clip| clip.starts_with("at"))
                && pose_clip(world, child).is_some_and(|clip| clip.starts_with("at"))
        });
        assert!(
            attack_at.is_some(),
            "bee resolution {resolution} must reach an attack pose"
        );
        let (idle_at, _) = watch(&mut app, 180, |_, world| {
            active_clip(world, child).is_none()
                && pose_clip(world, child).is_some_and(|clip| clip.starts_with("idl"))
        });
        assert!(
            idle_at.is_some(),
            "bee resolution {resolution} must return to idle"
        );
    }
}

#[test]
fn bee_defeated_plays_the_authored_collapse_before_the_corpse() {
    let Some(bee) = load_model(1572) else {
        return;
    };
    let mut app = build_app();
    spawn_actor(&mut app, RARAB_W, EntityKind::Mob, &bee);
    let (_, child) = spawn_actor(&mut app, RARAB2_W, EntityKind::Mob, &bee);
    step_n(&mut app, 10);
    push_battle2(&mut app, RARAB_W, 1, Some(RARAB2_W), Some((0, 0, 1, 0, 0)));
    let mut collapse_seen = false;
    for _ in 0..12 {
        step(&mut app);
        assert!(
            !pose_clip(app.world(), child).is_some_and(|clip| clip.starts_with("cor")),
            "corpse replaced the bee collapse before it could play"
        );
        collapse_seen |= pose_clip(app.world(), child).is_some_and(|clip| clip.starts_with("ded"));
    }
    assert!(
        collapse_seen,
        "Defeated must start the authored bee collapse"
    );
    let (corpse_at, _) = watch(&mut app, 240, |_, world| {
        pose_clip(world, child).is_some_and(|clip| clip.starts_with("cor"))
    });
    assert!(
        corpse_at.is_some(),
        "bee collapse must reach a stable corpse"
    );
}

#[test]
fn bee_snapshot_death_and_revival_reach_stable_poses() {
    let Some(bee) = load_model(1572) else {
        return;
    };
    let mut app = build_app();
    let (_, child) = spawn_actor(&mut app, RARAB_W, EntityKind::Mob, &bee);
    let set_hp = |app: &mut App, hp| {
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .entities
            .iter_mut()
            .find(|entity| entity.id == RARAB_W)
            .unwrap()
            .hp_pct = Some(hp);
    };
    set_hp(&mut app, 0);
    let (corpse_at, _) = watch(&mut app, 240, |_, world| {
        pose_clip(world, child).is_some_and(|clip| clip.starts_with("cor"))
    });
    assert!(
        corpse_at.is_some(),
        "initial dead arrival must settle into corpse"
    );
    set_hp(&mut app, 100);
    let (idle_at, _) = watch(&mut app, 180, |_, world| {
        pose_clip(world, child).is_some_and(|clip| clip.starts_with("idl"))
    });
    assert!(idle_at.is_some(), "revival must release the corpse pose");
    set_hp(&mut app, 0);
    let (collapse_at, _) = watch(&mut app, 12, |_, world| {
        pose_clip(world, child).is_some_and(|clip| clip.starts_with("ded"))
    });
    assert!(
        collapse_at.is_some(),
        "later death must start a fresh collapse"
    );
}

#[derive(Resource, Default)]
struct DeathMotions(Vec<[u8; 4]>);

fn capture_death_motions(
    mut events: MessageReader<kuluu_render::scheduler_runtime::SchedulerStageEvent>,
    mut motions: ResMut<DeathMotions>,
) {
    for event in events.read() {
        if event.scheduler == *b"dead"
            && event.stage.stage.kind == ffxi_dat::scheduler::StageKind::Motion
        {
            motions.0.push(event.stage.stage.id);
        }
    }
}

fn death_motion_app() -> App {
    let mut app = build_app();
    app.init_resource::<DeathMotions>().add_systems(
        Update,
        capture_death_motions.after(kuluu_render::scheduler_runtime::tick_active_schedulers),
    );
    app
}

fn set_snapshot_hp(app: &mut App, world_id: u32, hp: u8) {
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .entities
        .iter_mut()
        .find(|entity| entity.id == world_id)
        .unwrap()
        .hp_pct = Some(hp);
}

fn collapse_count(app: &App) -> usize {
    app.world()
        .resource::<DeathMotions>()
        .0
        .iter()
        .filter(|id| id.starts_with(b"ded"))
        .count()
}

#[test]
fn bee_snapshot_and_defeated_notifications_share_one_collapse_per_life() {
    let Some(bee) = load_model(1572) else {
        return;
    };
    for action_first in [false, true] {
        let mut app = death_motion_app();
        spawn_actor(&mut app, RARAB_W, EntityKind::Mob, &bee);
        let (_, child) = spawn_actor(&mut app, RARAB2_W, EntityKind::Mob, &bee);
        step_n(&mut app, 10);
        if action_first {
            push_battle2(&mut app, RARAB_W, 1, Some(RARAB2_W), Some((0, 0, 1, 0, 0)));
        } else {
            set_snapshot_hp(&mut app, RARAB2_W, 0);
        }
        step_n(&mut app, 4);
        if action_first {
            set_snapshot_hp(&mut app, RARAB2_W, 0);
        } else {
            push_battle2(&mut app, RARAB_W, 1, Some(RARAB2_W), Some((0, 0, 1, 0, 0)));
        }
        step_n(&mut app, 12);
        assert_eq!(collapse_count(&app), 1);
        step_n(&mut app, 240);
        push_battle2(&mut app, RARAB_W, 1, Some(RARAB2_W), Some((0, 0, 1, 0, 0)));
        step_n(&mut app, 12);
        assert_eq!(
            collapse_count(&app),
            1,
            "expired routines must not permit duplicate death admission"
        );
        assert!(pose_clip(app.world(), child).is_some_and(|clip| clip.starts_with("cor")));
        set_snapshot_hp(&mut app, RARAB2_W, 100);
        step_n(&mut app, 180);
        set_snapshot_hp(&mut app, RARAB2_W, 0);
        step_n(&mut app, 12);
        assert_eq!(collapse_count(&app), 2);
    }
}

#[test]
fn bee_snapshot_death_waits_for_loading_and_revival_cancels_pending_admission() {
    let Some(bee) = load_model(1572) else {
        return;
    };
    for revive_before_load in [false, true] {
        let mut app = death_motion_app();
        let (parent, child) = spawn_actor(&mut app, RARAB_W, EntityKind::Mob, &bee);
        app.world_mut().despawn(child);
        app.world_mut()
            .entity_mut(parent)
            .remove::<FfxiRenderRoot>();
        step_n(&mut app, 3);
        set_snapshot_hp(&mut app, RARAB_W, 0);
        step_n(&mut app, 3);
        assert_eq!(collapse_count(&app), 0);
        if revive_before_load {
            set_snapshot_hp(&mut app, RARAB_W, 100);
            step_n(&mut app, 3);
        }
        let child = app
            .world_mut()
            .spawn((
                make_render_actor(&bee, 0, Vec::new(), RARAB_W, 0.0, 1.0),
                Transform::default(),
                GlobalTransform::default(),
                Visibility::default(),
                ChildOf(parent),
            ))
            .id();
        app.world_mut()
            .entity_mut(parent)
            .insert(FfxiRenderRoot(child));
        step_n(&mut app, 12);
        assert_eq!(collapse_count(&app), usize::from(!revive_before_load));
        let expected = if revive_before_load { "idl" } else { "ded" };
        assert!(pose_clip(app.world(), child).is_some_and(|clip| clip.starts_with(expected)));
    }
}

#[test]
fn bee_initial_corpse_accepts_one_late_explicit_defeated_notification() {
    let Some(bee) = load_model(1572) else {
        return;
    };
    let mut app = death_motion_app();
    spawn_actor(&mut app, RARAB_W, EntityKind::Mob, &bee);
    spawn_actor(&mut app, RARAB2_W, EntityKind::Mob, &bee);
    set_snapshot_hp(&mut app, RARAB2_W, 0);
    step_n(&mut app, 12);
    assert_eq!(collapse_count(&app), 0);
    for _ in 0..2 {
        push_battle2(&mut app, RARAB_W, 1, Some(RARAB2_W), Some((0, 0, 1, 0, 0)));
        step_n(&mut app, 12);
        assert_eq!(collapse_count(&app), 1);
    }
}

#[test]
fn carbuncle_dead_routine_plays_spell_effect_clips_gh00_then_gh10() {
    // Model 16's `dead` routine holds only a spell effect stage. The effect DAT
    // supplies gh00 and gh10; the paired synmob trace shows them in this order.
    let Some(car) = load_model(1316) else {
        return;
    };
    let mut app = death_motion_app();
    let (_parent, child) = spawn_actor(&mut app, RARAB_W, EntityKind::Mob, &car);
    step_n(&mut app, 10);
    set_snapshot_hp(&mut app, RARAB_W, 0);
    let mut order: Vec<String> = Vec::new();
    for _ in 0..240 {
        step(&mut app);
        if let Some(clip) = pose_clip(app.world(), child) {
            let name: String = clip.chars().take(4).collect();
            if order.last() != Some(&name) {
                order.push(name);
            }
        }
    }
    let gh00 = order.iter().position(|clip| clip == "gh00");
    let gh10 = order.iter().position(|clip| clip == "gh10");
    assert!(
        matches!((gh00, gh10), (Some(a), Some(b)) if a < b),
        "death pose order {order:?}"
    );
}
