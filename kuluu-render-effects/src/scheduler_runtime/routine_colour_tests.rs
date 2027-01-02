use super::*;
use bevy::mesh::MeshTag;
use ffxi_dat::scheduler::SchedulerStage;
use kuluu_render_actors::actor_arrival::{
    BaselineActorFadePlugin, WholeActorFade, WholeActorFadeKind, CORPSE_FADE_SECS,
};
use kuluu_render_actors::ffxi_actor_render::{
    ActorLookPublished, FfxiActorMeshChild, FfxiRenderRoot,
};
use kuluu_render_actors::routine_colour;
use kuluu_render_gfx::skinned_ffxi_material::{
    FfxiInstance, FfxiInstanceSlot, FfxiSkinRegistry, FfxiSkinnedMaterial, FfxiSkinnedMaterialCache,
};
use kuluu_snapshot::EntityKind;
use std::time::Duration;

const FRAME: Duration = Duration::from_micros(16_667);
const GONE: [u8; 4] = [128, 128, 128, 0];
const OPAQUE: [u8; 4] = [128, 128, 128, 128];
const INVISIBLE_GAIN: f32 = f32::MIN_POSITIVE;

fn colour_stage(frame: u32, kind: StageKind, to: [u8; 4], frames: u16) -> TimedStage {
    TimedStage {
        frame,
        stage: SchedulerStage {
            clock_window: None,
            hand_off_to: None,
            routine_call: 0,
            kind,
            raw_type: 0x29,
            stage_words: 4,
            delay_frames: 0,
            duration_frames: frames as i16,
            id: [0; 4],
            max_loops: 0,
            transition_in: 0,
            transition_out: 0,
            model_transform: None,
            follow_points: None,
            screen_color: None,
            afterimage: None,
            actor_fade: Some(to),
            idle_transition_time: None,
            flinch_duration: None,
            flinch_blend: None,
            knockback: None,
            defend_pose: None,
            model_visibility: None,
            look: None,
            death_motion_file_scope: None,
            actor_rotation: None,
            turn_toward_step_degrees: None,
            overlay: None,
            animation_mode: None,
            hand: None,
            spell_effect: None,
            light_multiplier: None,
            sound_range: None,
            control_flow: None,
            random_group: None,
            local_dir: ffxi_dat::scheduler::NO_LOCAL_DIR,
            motion_clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
            random_gate_bit: None,
        },
    }
}

fn caster(frame: u32, to: [u8; 4], frames: u16) -> TimedStage {
    colour_stage(frame, StageKind::ActorFadeOnCaster, to, frames)
}

fn call(frame: u32, name: [u8; 4]) -> TimedStage {
    let mut call = colour_stage(frame, StageKind::SubRoutine, GONE, 0);
    call.stage.raw_type = 0x57;
    call.stage.actor_fade = None;
    call.stage.id = name;
    call
}

fn routine(name: [u8; 4], stages: Vec<TimedStage>) -> Scheduler {
    Scheduler { name, stages }
}

struct Rig {
    app: App,
    wire: Entity,
    root: Entity,
    slot: u32,
}

impl Rig {
    fn new(kind: EntityKind) -> Self {
        let mut app = App::new();
        app.add_message::<SchedulerStageEvent>()
            .add_message::<CutsceneMotionDone>()
            .init_resource::<Assets<FfxiSkinnedMaterial>>()
            .init_resource::<FfxiSkinnedMaterialCache>()
            .init_resource::<FfxiSkinRegistry>()
            .init_resource::<Time>()
            .add_plugins(BaselineActorFadePlugin)
            .add_systems(
                Update,
                (
                    tick_active_schedulers,
                    routine_colour::dispatch_routine_colour_stages,
                    routine_colour::tick_routine_colour,
                    routine_colour::clear_revived_routine_colour,
                )
                    .chain()
                    .in_set(RoutineColourSystems),
            );
        let world = app.world_mut();
        let opaque = world.resource_scope(|world, mut cache: Mut<FfxiSkinnedMaterialCache>| {
            cache.get_or_create(
                None,
                &mut world.resource_mut::<Assets<FfxiSkinnedMaterial>>(),
            )
        });
        let wire = world
            .spawn(WorldEntity {
                id: 1,
                act_index: 1,
                kind,
            })
            .id();
        let root = world.spawn((Transform::default(), ChildOf(wire))).id();
        let slot = world
            .resource_mut::<FfxiSkinRegistry>()
            .alloc_instance(FfxiInstance::default());
        world.spawn((
            Mesh3d(Handle::default()),
            MeshMaterial3d(opaque),
            MeshTag::new(slot),
            FfxiInstanceSlot(slot),
            FfxiActorMeshChild,
            ChildOf(root),
        ));
        world.entity_mut(wire).insert(FfxiRenderRoot(root));
        Self {
            app,
            wire,
            root,
            slot,
        }
    }

    /// Runs `routine` from `schedulers` on the wire entity.
    fn run(&mut self, name: [u8; 4], schedulers: &[Scheduler]) {
        let active =
            ActiveScheduler::from_routine(&RoutineLookup::new().with_dat(schedulers), &name)
                .expect("routine")
                .with_target(Some(self.wire));
        self.app
            .world_mut()
            .entity_mut(self.wire)
            .insert(ActiveSchedulers::one(active));
    }

    fn frames(&mut self, count: u32) {
        for _ in 0..count {
            self.app
                .world_mut()
                .resource_mut::<Time>()
                .advance_by(FRAME);
            self.app.update();
        }
    }

    fn gain(&mut self) -> f32 {
        self.app
            .world_mut()
            .resource_mut::<FfxiSkinRegistry>()
            .instance_mut(self.slot)
            .composite_gain
    }

    fn colour(&self) -> Option<RoutineActorColour> {
        self.app
            .world()
            .get::<RoutineActorColour>(self.wire)
            .copied()
    }

    /// Replaces the render root and its part, and announces the new look.
    fn publish_new_look(&mut self, npc_model_changed: bool) {
        let world = self.app.world_mut();
        let opaque = world.resource_scope(|world, mut cache: Mut<FfxiSkinnedMaterialCache>| {
            cache.get_or_create(
                None,
                &mut world.resource_mut::<Assets<FfxiSkinnedMaterial>>(),
            )
        });
        world.despawn(self.root);
        self.root = world.spawn((Transform::default(), ChildOf(self.wire))).id();
        self.slot = world
            .resource_mut::<FfxiSkinRegistry>()
            .alloc_instance(FfxiInstance::default());
        world.spawn((
            Mesh3d(Handle::default()),
            MeshMaterial3d(opaque),
            MeshTag::new(self.slot),
            FfxiInstanceSlot(self.slot),
            FfxiActorMeshChild,
            ChildOf(self.root),
        ));
        world
            .entity_mut(self.wire)
            .insert(FfxiRenderRoot(self.root));
        world.write_message(ActorLookPublished {
            wire_entity: self.wire,
            actor_root: self.root,
            seat_change_only: false,
            npc_model_changed,
        });
    }

    fn mark_dead(&mut self) {
        self.app
            .world_mut()
            .entity_mut(self.root)
            .insert(DeadFromAction::default());
    }
}

#[test]
fn a_colour_over_n_frames_reaches_alpha_zero_n_frames_after_it_starts() {
    let task = RoutineActorColour::starting([128.0; 4], GONE, 50, false);
    for (elapsed, alpha) in [(0.0, 1.0), (25.0, 0.5), (50.0, 0.0), (80.0, 0.0)] {
        let at = RoutineActorColour {
            elapsed_frames: elapsed,
            ..task
        };
        assert!((at.alpha() - alpha).abs() < 1e-6, "{elapsed} frames");
    }
    assert!(RoutineActorColour::starting([128.0; 4], GONE, 0, false).hides_body());
}

/// Model 11 `ele_/dead`: the colour starts at frame 120 and takes 50 frames (alpha 0 at 170).
#[test]
fn earth_elemental_dead_fades_the_body_out_between_frames_120_and_170() {
    let mut rig = Rig::new(EntityKind::Mob);
    rig.run(*b"dead", &[routine(*b"dead", vec![caster(120, GONE, 50)])]);
    rig.frames(118);
    assert!(rig.colour().is_none());
    assert_eq!(rig.gain(), 0.0, "opaque before the stage");
    rig.frames(30);
    let mid = rig.gain();
    assert!(mid > 0.3 && mid < 0.9, "mid-fade gain {mid}");
    rig.frames(18);
    assert!(rig.gain() > INVISIBLE_GAIN, "still visible at frame 166");
    rig.frames(8);
    assert_eq!(rig.gain(), INVISIBLE_GAIN, "gone by frame 174");
}

/// Zone 168 event 5: the script fades the player to 0, then the warp routine of file 5014 (`main`:
/// alpha 0 at once, alpha 128 over 40 frames from frame 20) shows the player again.
#[test]
fn a_routine_colour_takes_over_an_actor_that_the_event_script_hid() {
    use kuluu_render_actors::ffxi_actor_render::CutsceneOpacity;
    let mut rig = Rig::new(EntityKind::Mob);
    rig.app
        .world_mut()
        .entity_mut(rig.wire)
        .insert(CutsceneOpacity(0.0));
    let warp = vec![caster(0, GONE, 0), caster(20, OPAQUE, 40)];
    rig.run(*b"main", &[routine(*b"main", warp)]);
    rig.frames(10);
    assert!(rig.app.world().get::<CutsceneOpacity>(rig.wire).is_none());
    assert_eq!(rig.gain(), INVISIBLE_GAIN);
    rig.frames(60);
    assert_eq!(rig.colour().map(|colour| colour.alpha()), Some(1.0));
}

/// A colour stage starts from the opacity that the event script left.
#[test]
fn a_routine_fade_starts_from_the_event_opacity() {
    use kuluu_render_actors::ffxi_actor_render::CutsceneOpacity;
    let mut rig = Rig::new(EntityKind::Mob);
    rig.app
        .world_mut()
        .entity_mut(rig.wire)
        .insert(CutsceneOpacity(0.5));
    rig.run(*b"main", &[routine(*b"main", vec![caster(0, OPAQUE, 40)])]);
    rig.frames(3);
    assert_eq!(rig.colour().map(|colour| colour.from[3]), Some(64.0));
}

/// Model 27 `alex/main`: the colour starts at frame 120 and takes 71 frames (alpha 0 at 191).
#[test]
fn alexander_effect_fades_the_body_out_between_frames_120_and_191() {
    let mut rig = Rig::new(EntityKind::Mob);
    rig.run(*b"main", &[routine(*b"main", vec![caster(120, GONE, 71)])]);
    rig.frames(186);
    assert!(rig.gain() > INVISIBLE_GAIN, "still visible at frame 186");
    rig.frames(8);
    assert_eq!(rig.gain(), INVISIBLE_GAIN, "gone by frame 194");
}

/// Model 2782: `dead` calls `efde` in another directory; `efde` sets alpha 0 at its tick 68,
/// which the call's birth ticks bring to tick 64 of `dead`. `dead` ends at frame 2, and the
/// body stays invisible after the routine retires.
#[test]
fn a_called_routine_hides_the_body_at_its_frame_and_the_task_outlives_the_routine() {
    let mut rig = Rig::new(EntityKind::Mob);
    let schedulers = [
        routine(*b"dead", vec![call(0, *b"efde")]),
        routine(*b"efde", vec![caster(68, GONE, 0)]),
    ];
    rig.run(*b"dead", &schedulers);
    rig.frames(60);
    assert_eq!(rig.gain(), 0.0, "opaque before tick 64");
    rig.frames(8);
    assert_eq!(rig.gain(), INVISIBLE_GAIN);
    rig.frames(600);
    assert!(
        rig.app.world().get::<ActiveSchedulers>(rig.wire).is_none(),
        "the routine has retired"
    );
    assert_eq!(rig.gain(), INVISIBLE_GAIN, "the task outlives its routine");
    assert!(rig.colour().is_some());
}

#[test]
fn a_later_stage_replaces_the_colour_from_the_value_it_had_reached() {
    let mut rig = Rig::new(EntityKind::Mob);
    rig.run(
        *b"main",
        &[routine(
            *b"main",
            vec![caster(0, GONE, 60), caster(30, OPAQUE, 0)],
        )],
    );
    rig.frames(20);
    let fading = rig.colour().expect("task");
    assert_eq!(fading.to, GONE);
    rig.frames(20);
    let restored = rig.colour().expect("replacement");
    assert_eq!(restored.to, OPAQUE);
    // The fade started from the initial alpha 128, so the value reached lies between it and 0.
    let reached = restored.from[3];
    assert!(reached < 128.0 && reached > 0.0, "{reached}");
    assert_eq!(restored.alpha(), 1.0);
    assert_eq!(rig.gain(), 0.0, "the ordinary opaque draw again");
}

#[test]
fn the_target_stage_colours_the_target_not_the_caster() {
    let mut rig = Rig::new(EntityKind::Mob);
    let caster_entity = rig.app.world_mut().spawn_empty().id();
    let active = ActiveScheduler::from_scheduler(&routine(
        *b"main",
        vec![colour_stage(0, StageKind::ActorFadeOnTarget, GONE, 0)],
    ))
    .with_target(Some(rig.wire));
    rig.app
        .world_mut()
        .entity_mut(caster_entity)
        .insert(ActiveSchedulers::one(active));
    rig.frames(3);
    assert!(rig.colour().is_some_and(|c| c.hides_body()));
    assert!(rig
        .app
        .world()
        .get::<RoutineActorColour>(caster_entity)
        .is_none());
}

#[test]
fn a_revival_clears_the_colour_a_death_routine_set() {
    let mut rig = Rig::new(EntityKind::Mob);
    rig.mark_dead();
    rig.run(*b"dead", &[routine(*b"dead", vec![caster(0, GONE, 0)])]);
    rig.frames(5);
    assert_eq!(rig.gain(), INVISIBLE_GAIN);

    rig.app
        .world_mut()
        .entity_mut(rig.root)
        .remove::<DeadFromAction>();
    rig.frames(3);
    assert!(rig.colour().is_none());
    assert!(rig.app.world().get::<WholeActorFade>(rig.wire).is_none());
    assert_eq!(rig.gain(), 0.0, "the revived actor draws opaque");
}

#[test]
fn a_colour_set_on_a_living_actor_survives_the_latch_staying_absent() {
    let mut rig = Rig::new(EntityKind::Mob);
    rig.run(*b"main", &[routine(*b"main", vec![caster(0, GONE, 0)])]);
    rig.frames(30);
    assert_eq!(rig.gain(), INVISIBLE_GAIN);
    assert!(rig.colour().is_some());
}

#[test]
fn removing_the_actor_removes_its_colour_and_parts() {
    let mut rig = Rig::new(EntityKind::Mob);
    rig.run(*b"dead", &[routine(*b"dead", vec![caster(0, GONE, 0)])]);
    rig.frames(5);
    rig.app.world_mut().entity_mut(rig.wire).despawn();
    rig.frames(2);
    assert!(rig.app.world().get_entity(rig.wire).is_err());
    assert!(rig.app.world().get_entity(rig.root).is_err());
}

#[test]
fn the_routine_alpha_multiplies_with_the_despawn_fade() {
    let mut rig = Rig::new(EntityKind::Mob);
    rig.app
        .world_mut()
        .entity_mut(rig.wire)
        .insert(RoutineActorColour::starting(
            [128.0; 4],
            [128, 128, 128, 64],
            0,
            false,
        ));
    rig.frames(2);
    // Colour alpha 64 draws at 0.43.
    let alone = rig.gain();
    assert!((alone - 0.43).abs() < 0.001, "routine alpha alone: {alone}");

    rig.app
        .world_mut()
        .entity_mut(rig.wire)
        .insert(WholeActorFade {
            elapsed: CORPSE_FADE_SECS / 2.0,
            actor_root: rig.root,
            kind: WholeActorFadeKind::Departure,
        });
    rig.frames(1);
    let both = rig.gain();
    assert!((both - alone * 0.5).abs() < 0.05, "both fades: {both}");
}

#[test]
fn a_colour_does_not_start_before_the_actor_has_parts_to_draw() {
    let mut rig = Rig::new(EntityKind::Mob);
    let empty_root = rig.app.world_mut().spawn(ChildOf(rig.wire)).id();
    rig.app
        .world_mut()
        .entity_mut(rig.wire)
        .insert(FfxiRenderRoot(empty_root));
    rig.app
        .world_mut()
        .entity_mut(rig.wire)
        .insert(RoutineActorColour::starting([128.0; 4], GONE, 0, false));
    rig.frames(3);
    assert!(rig.app.world().get::<WholeActorFade>(rig.wire).is_none());
}

#[test]
fn mount_actors_get_no_colour() {
    let mut rig = Rig::new(EntityKind::Mob);
    rig.app
        .world_mut()
        .entity_mut(rig.wire)
        .insert(WorldEntity {
            id: kuluu_render_actors::scene::mount_actor_id(7),
            act_index: 1,
            kind: EntityKind::Mob,
        });
    rig.run(*b"coff", &[routine(*b"coff", vec![caster(0, GONE, 10)])]);
    rig.frames(5);
    assert!(rig.colour().is_none());
}

/// Longer than the arrival fade of a new look.
const AFTER_ARRIVAL_FADE_FRAMES: u32 = 40;

/// A rig whose caster colour has hidden the body and whose routine has run out. The stage is
/// the one of zone 261 event 36 on actor 17846786: frame 58, alpha 0 over 40 frames.
fn hidden_by_routine_colour() -> Rig {
    let mut rig = Rig::new(EntityKind::Npc);
    rig.run(*b"main", &[routine(*b"main", vec![caster(58, GONE, 40)])]);
    rig.frames(220);
    assert_eq!(rig.gain(), INVISIBLE_GAIN);
    rig
}

#[test]
fn an_npc_model_change_ends_the_routine_colour() {
    let mut rig = hidden_by_routine_colour();
    rig.publish_new_look(true);
    rig.frames(AFTER_ARRIVAL_FADE_FRAMES);
    assert!(rig.colour().is_none());
    assert_eq!(rig.gain(), 0.0, "the new model is drawn");
}

#[test]
fn a_look_change_that_keeps_the_npc_model_keeps_the_routine_colour() {
    let mut rig = hidden_by_routine_colour();
    rig.publish_new_look(false);
    rig.frames(AFTER_ARRIVAL_FADE_FRAMES);
    assert!(rig.colour().is_some());
    assert_eq!(rig.gain(), INVISIBLE_GAIN);
}

fn lock(frame: u32, frames: u16) -> TimedStage {
    colour_stage(frame, StageKind::ActorColourLock, OPAQUE, frames)
}

/// Runs `stages` as a routine on a second actor, with the rig's actor as its target.
fn run_from_another(rig: &mut Rig, stages: Vec<TimedStage>) {
    let caster_entity = rig.app.world_mut().spawn_empty().id();
    let active =
        ActiveScheduler::from_scheduler(&routine(*b"oth0", stages)).with_target(Some(rig.wire));
    rig.app
        .world_mut()
        .entity_mut(caster_entity)
        .insert(ActiveSchedulers::one(active));
}

#[test]
fn a_lock_stops_another_routines_colour_and_ends_in_neutral() {
    let mut rig = Rig::new(EntityKind::Mob);
    rig.run(
        *b"main",
        &[routine(*b"main", vec![lock(0, 30), caster(0, GONE, 0)])],
    );
    rig.frames(3);
    assert!(
        rig.colour().is_some_and(|c| c.hides_body()),
        "the locking routine's own stage colours the actor"
    );
    let tint = colour_stage(0, StageKind::ActorFadeOnTarget, [240, 128, 128, 128], 0);
    run_from_another(&mut rig, vec![tint]);
    rig.frames(3);
    assert!(rig.colour().is_some_and(|c| c.hides_body()));
    rig.frames(30);
    assert!(rig.colour().is_none(), "the lock's end writes neutral");
}

#[test]
fn a_blocked_stage_ends_the_fade_that_runs_where_it_stands() {
    let mut rig = Rig::new(EntityKind::Mob);
    rig.run(
        *b"main",
        &[routine(*b"main", vec![lock(0, 60), caster(0, GONE, 40)])],
    );
    rig.frames(20);
    assert!(rig.colour().is_some_and(|c| c.to == GONE));
    let tint = colour_stage(0, StageKind::ActorFadeOnTarget, [240, 128, 128, 128], 0);
    run_from_another(&mut rig, vec![tint]);
    rig.frames(3);
    let held = rig.colour().expect("the lock still runs");
    assert!(held.alpha() > 0.0 && held.alpha() < 1.0, "{}", held.alpha());
    assert_eq!(held.ambient_multiplier(), Vec3::ONE, "no tint");
    rig.frames(10);
    assert_eq!(rig.colour(), Some(held), "the fade does not go on");
    rig.frames(40);
    assert!(rig.colour().is_none(), "the lock's end writes neutral");
}

/// A `0xA1` stage from [`colour_stage`]'s `0x2A` shape.
fn finishing(frame: u32, to: [u8; 4], frames: u16) -> TimedStage {
    let mut stage = colour_stage(frame, StageKind::ActorFadeOnTarget, to, frames);
    stage.stage.raw_type = 0xA1;
    stage
}

#[test]
fn a_replaced_finishing_fade_starts_the_next_fade_from_its_target() {
    let mut rig = Rig::new(EntityKind::Mob);
    rig.run(
        *b"main",
        &[routine(
            *b"main",
            vec![finishing(0, GONE, 40), caster(20, OPAQUE, 40)],
        )],
    );
    rig.frames(23);
    let next = rig.colour().expect("the second fade runs");
    assert_eq!(next.to, OPAQUE);
    assert_eq!(next.from, GONE.map(f32::from), "not the half-way colour");
}

#[test]
fn a_blocked_finishing_stage_writes_its_target_under_the_lock() {
    let mut rig = Rig::new(EntityKind::Mob);
    rig.run(*b"main", &[routine(*b"main", vec![lock(0, 60)])]);
    rig.frames(3);
    run_from_another(&mut rig, vec![finishing(0, GONE, 40)]);
    rig.frames(3);
    let held = rig.colour().expect("the blocked stage set its target");
    assert_eq!(held.current(), GONE.map(f32::from));
    rig.frames(70);
    assert!(rig.colour().is_none(), "the lock's end writes neutral");
}

#[test]
fn a_neutral_reset_applies_to_a_defeated_actor_only() {
    use kuluu_render_core::entity_table::EntityTable;
    use kuluu_snapshot::{Entity as WireEntity, Vec3 as WireVec3};
    for (status, reset) in [(0, false), (1, false), (2, true), (3, true)] {
        let mut rig = Rig::new(EntityKind::Mob);
        let mut table = EntityTable::default();
        table.upsert(&WireEntity {
            id: 1,
            act_index: 1,
            kind: EntityKind::Mob,
            name: None,
            pos: WireVec3 {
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
            animation: status,
            animationsub: 0,
            mount: None,
            status: 0,
            char_flags: Default::default(),
            monstrosity: false,
            monster_name: None,
            costume: None,
            name_vis: None,
        });
        rig.app.insert_resource(table);
        rig.run(*b"main", &[routine(*b"main", vec![caster(0, GONE, 0)])]);
        rig.frames(3);
        let clear = colour_stage(0, StageKind::ActorColourResetTarget, OPAQUE, 0);
        run_from_another(&mut rig, vec![clear]);
        rig.frames(3);
        assert_eq!(rig.colour().is_none(), reset, "status {status}");
    }
}
