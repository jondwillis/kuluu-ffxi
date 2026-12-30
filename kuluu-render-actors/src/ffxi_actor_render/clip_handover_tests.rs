//! How long one clip takes to hand a slot to the next, and the key the next clip starts on
//! (docs/clip-handover-blend-static-implement-084c-w346-20261224.json). One unit is 1/60 s, and
//! the clips and stage values here are the ones that record lists.

use super::baseline_motion_tests::{baseline_actor, frame, step};
use super::engage_turn_tests::paced_clip;
use super::pose_resolution_tests::{ranged_overlay_world, synth_routines};
use super::prepared_motion_tests::role;
use super::*;
use bevy::ecs::system::RunSystemOnce;
use ffxi_actor::motion_queue::MotionNodeState;
use ffxi_proto::melee::{AttackAnimation, CATEGORY_BASIC_ATTACK};

/// Queue units in one drawn frame at 30 frames per second.
const FRAME_UNITS: f32 = 2.0;

/// The units an incoming time of 0 blends over: a cut.
const CUT: f32 = 1.0;

/// One Motion stage as a DAT authors it.
struct Authored {
    at: u32,
    clip: &'static [u8; 4],
    duration: i16,
    /// Transition-in and transition-out.
    blend: (u16, u16),
    loops: u16,
}

fn routine(name: &[u8; 4], stages: &[Authored]) -> (DatId, Scheduler) {
    let id = DatId::from_name(name);
    let template = synth_routines(&[(name, b"tmp?")])[&id].stages[0];
    let stages = stages
        .iter()
        .map(|authored| {
            let mut timed = template;
            timed.frame = authored.at;
            timed.stage.id = *authored.clip;
            timed.stage.duration_frames = authored.duration;
            timed.stage.transition_in = authored.blend.0;
            timed.stage.transition_out = authored.blend.1;
            timed.stage.max_loops = authored.loops;
            timed
        })
        .collect();
    (
        id,
        Scheduler {
            name: *name,
            stages,
        },
    )
}

/// A routine of one stage that plays its clip once.
fn once(
    name: &[u8; 4],
    clip: &'static [u8; 4],
    duration: i16,
    blend: (u16, u16),
) -> (DatId, Scheduler) {
    let stage = Authored {
        at: 0,
        clip,
        duration,
        blend,
        loops: 1,
    };
    routine(name, &[stage])
}

/// `stem0` and `stem1`: `keys` keys at `rate` keys per frame.
fn both_slots(stem: &str, keys: usize, rate: f32) -> [SkeletonAnimation; 2] {
    [
        paced_clip(&format!("{stem}0"), keys, rate),
        paced_clip(&format!("{stem}1"), keys, rate),
    ]
}

/// The frame a clip starts on.
struct Start {
    /// The blend it comes in over.
    units: f32,
    /// Its key at the end of that frame.
    key: f32,
    /// The newest clip of its slot on the frame before.
    replaced: MotionNodeState,
}

/// An actor on the baseline queue, played at 30 frames per second.
struct Play {
    actor: FfxiRenderActor,
    sequence: u64,
    pose: PoseState,
    engaged: bool,
}

impl Play {
    /// Stands idle for five frames, which leaves `idl0` on key 1.25.
    fn new(
        own: Vec<SkeletonAnimation>,
        battle: Vec<SkeletonAnimation>,
        routines: Vec<(DatId, Scheduler)>,
    ) -> Self {
        let mut actor = baseline_actor(&[], &[]);
        actor.animations = Arc::new(own);
        actor.battle_clips = Arc::new(battle);
        actor.routines = Arc::new(routines.into_iter().collect());
        let mut play = Self {
            actor,
            sequence: 0,
            pose: PoseState::Idle,
            engaged: false,
        };
        play.run(5);
        play
    }

    fn prepare(&mut self) {
        let engage = step_engage(&mut self.actor, self.engaged, false, 1.0);
        self.actor.inputs = inputs_for_pose(self.pose, false);
        self.actor.inputs.engage_state = engage;
    }

    fn run(&mut self, frames: usize) {
        for _ in 0..frames {
            self.prepare();
            frame(&mut self.actor, &mut self.sequence);
        }
    }

    /// Two frames in which the queue takes one unit each, so a clip that plays now completes one
    /// frame after its window ends.
    fn lag_the_queue(&mut self) {
        for _ in 0..2 {
            self.prepare();
            self.sequence += 1;
            step(&mut self.actor, self.sequence);
        }
    }

    /// Delivers one server action of this actor.
    fn act(&mut self, action_kind: u8, action_id: u32, animation: Option<u16>) {
        let actor = std::mem::replace(&mut self.actor, render_actor_stub(0));
        let actor_id = actor.world_id;
        let (mut world, entity) = ranged_overlay_world(actor);
        world
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::ActionStarted {
                actor_id,
                action_id,
                action_kind,
                target_id: None,
                result: None,
                animation,
                outcome: None,
                first_value: None,
                first_resolution: None,
            });
        world.run_system_once(dispatch_action_overlay).unwrap();
        self.actor = world
            .entity_mut(entity)
            .take::<FfxiRenderActor>()
            .expect("the actor");
    }

    fn swing(&mut self) {
        let animation = AttackAnimation::RightAttack.to_wire();
        self.act(CATEGORY_BASIC_ATTACK, 0, Some(animation));
    }

    fn newest(&self, slot: usize) -> Option<MotionNodeState> {
        self.actor
            .prepared_motions()
            .expect("the baseline queue")
            .nodes(role(slot))
            .last()
    }

    /// Runs until `clip` starts on `slot`.
    fn until_start(&mut self, slot: usize, clip: &str) -> Start {
        for _ in 0..200 {
            let replaced = self.newest(slot).expect("a clip to replace");
            self.run(1);
            let node = self.newest(slot).expect("a clip");
            if node.id != replaced.id && node.clip.as_str() == clip {
                return Start {
                    units: node.ramp_remaining + FRAME_UNITS,
                    key: node.key_clock,
                    replaced,
                };
            }
        }
        panic!("{clip} never starts on slot {slot}");
    }
}

fn standing_clips() -> Vec<SkeletonAnimation> {
    both_slots("idl", 15, 0.25).to_vec()
}

/// A battle set with the stance, and a draw and a sheathe of 18 clip frames at half rate.
fn weapon_clips() -> Vec<SkeletonAnimation> {
    [
        both_slots("btl", 15, 0.35),
        both_slots("ind", 19, 0.5),
        both_slots("otd", 19, 0.5),
    ]
    .concat()
}

#[test]
fn a_draw_and_a_sheathe_blend_over_the_times_their_stages_author() {
    // The motion sets 9672 and 9682.
    for blend in [(8, 8), (10, 20)] {
        let mut play = Play::new(
            standing_clips(),
            weapon_clips(),
            vec![
                once(b"in 0", b"ind?", 72, blend),
                once(b"out0", b"otd?", 72, blend),
            ],
        );
        for (engaged, clip) in [(true, "ind"), (false, "otd")] {
            play.engaged = engaged;
            let start = play.until_start(0, &format!("{clip}0"));
            assert_eq!(start.units, f32::from(blend.0), "{clip}0 in");
            for slot in 0..2 {
                let node = play.newest(slot).unwrap();
                assert_eq!(node.clip.as_str(), format!("{clip}{slot}"));
                assert_eq!(node.outgoing_duration, f32::from(blend.1), "{clip}{slot}");
            }
            play.run(60);
        }
    }
}

#[test]
fn a_draw_with_two_stages_blends_each_over_its_own_times() {
    let mut battle = weapon_clips();
    battle.extend(both_slots("inb", 19, 0.5));
    let stages =
        [(0, b"ind?", (8, 8)), (20, b"inb?", (10, 12))].map(|(at, clip, blend)| Authored {
            at,
            clip,
            duration: 72,
            blend,
            loops: 1,
        });
    let mut play = Play::new(standing_clips(), battle, vec![routine(b"in 0", &stages)]);
    play.engaged = true;
    assert_eq!(play.until_start(0, "ind0").units, 8.0);
    assert_eq!(play.until_start(0, "inb0").units, 10.0);
    assert_eq!(play.newest(0).unwrap().outgoing_duration, 12.0);
}

/// The rest and sit routines of Hume M, file 7072.
fn rest_routines() -> Vec<(DatId, Scheduler)> {
    let enter = |name: &[u8; 4], clip, duration, blend, held, pass| {
        routine(
            name,
            &[
                Authored {
                    at: 0,
                    clip,
                    duration,
                    blend,
                    loops: 1,
                },
                Authored {
                    at: duration as u32,
                    clip: held,
                    duration: pass,
                    blend: (0, 0),
                    loops: 0,
                },
            ],
        )
    };
    vec![
        enter(b"res0", b"rx0?", 52, (10, 0), b"rx1?", 93),
        once(b"res2", b"rx2?", 56, (10, 20)),
        enter(b"sit0", b"si0?", 120, (10, 10), b"si1?", 150),
        once(b"sit2", b"si2?", 120, (10, 10)),
    ]
}

/// The clips those routines play. `rx21` is one key shorter than `rx20`.
fn rest_clips() -> Vec<SkeletonAnimation> {
    let mut clips = [
        both_slots("idl", 15, 0.25),
        both_slots("rx0", 14, 0.5),
        both_slots("rx1", 15, 0.25),
        both_slots("si0", 31, 0.5),
        both_slots("si1", 16, 0.2),
        both_slots("si2", 31, 0.5),
    ]
    .concat();
    clips.push(paced_clip("rx20", 15, 0.5));
    clips.push(paced_clip("rx21", 14, 0.5));
    clips
}

#[test]
fn rest_clips_blend_over_the_times_their_stages_author() {
    for (pose, clips) in [
        (
            PoseState::Heal,
            [
                ("rx00", 10.0, 0.0),
                ("rx10", CUT, 0.0),
                ("rx20", 10.0, 20.0),
            ],
        ),
        (
            PoseState::Sit,
            [
                ("si00", 10.0, 10.0),
                ("si10", CUT, 0.0),
                ("si20", 10.0, 10.0),
            ],
        ),
    ] {
        let mut play = Play::new(rest_clips(), Vec::new(), rest_routines());
        for (clip, units, out) in clips {
            play.pose = if clip.as_bytes()[2] == b'2' {
                PoseState::Idle
            } else {
                pose
            };
            let start = play.until_start(0, clip);
            assert_eq!(start.units, units, "{clip} in");
            assert_eq!(play.newest(0).unwrap().outgoing_duration, out, "{clip} out");
        }
    }
}

#[test]
fn a_model_without_rest_routines_still_rests() {
    let mut play = Play::new(rest_clips(), Vec::new(), Vec::new());
    play.pose = PoseState::Heal;
    assert_eq!(play.until_start(0, "rx00").units, CUT);
    assert_eq!(play.until_start(0, "rx10").units, CUT);
}

#[test]
fn a_standing_swing_blends_over_its_stage_times_and_plays_once() {
    // The player's `ati0` of 9672, and the rabbit's `ati2` of 1568.
    for (duration, blend) in [(98, (12, 20)), (76, (10, 0))] {
        let keys = duration as usize / 2 + 1;
        let mut battle = weapon_clips();
        battle.extend(both_slots("at0", keys, 1.0));
        let mut play = Play::new(
            standing_clips(),
            battle,
            vec![once(b"ati0", b"at0?", duration, blend)],
        );
        play.engaged = true;
        play.run(20);
        play.swing();
        let start = play.until_start(0, "at00");
        assert_eq!(start.units, f32::from(blend.0));
        let swing = play.newest(0).unwrap();
        assert_eq!(swing.outgoing_duration, f32::from(blend.1));
        assert_eq!(swing.requested_loops, 1);
    }
}

#[test]
fn each_stage_of_a_chained_swing_blends_over_its_own_times() {
    let stages = [
        (0, b"atf?", 16, (10, 2)),
        (16, b"ats?", 22, (6, 4)),
        (38, b"atb?", 12, (4, 12)),
    ];
    let battle = [
        both_slots("btl", 15, 0.35),
        both_slots("atf", 9, 1.0),
        both_slots("ats", 12, 1.0),
        both_slots("atb", 7, 1.0),
    ]
    .concat();
    let authored = stages.map(|(at, clip, duration, blend)| Authored {
        at,
        clip,
        duration,
        blend,
        loops: 1,
    });
    let mut play = Play::new(standing_clips(), battle, vec![routine(b"ati0", &authored)]);
    play.engaged = true;
    play.run(20);
    play.swing();
    for (clip, blend) in [("atf0", (10u16, 2u16)), ("ats0", (6, 4)), ("atb0", (4, 12))] {
        assert_eq!(
            play.until_start(0, clip).units,
            f32::from(blend.0),
            "{clip}"
        );
        let out = play.newest(0).unwrap().outgoing_duration;
        assert_eq!(out, f32::from(blend.1), "{clip}");
    }
}

#[test]
fn a_cast_pose_blends_over_the_times_of_its_own_or_its_linked_stage() {
    let mut linking = once(b"cate", b"cast", 0, (0, 0));
    linking.1.stages[0].stage.kind = StageKind::SubRoutine;
    let routines = vec![
        once(b"cawh", b"mw0?", 93, (16, 10)),
        linking,
        once(b"cast", b"ma0?", 24, (15, 6)),
    ];
    for (kind, id, clip, units, out) in [
        (MAGIC_START_CATEGORY, b"cawh", "mw00", 16.0, 10.0),
        (
            ffxi_proto::melee::CATEGORY_SKILL_START,
            b"cate",
            "ma00",
            15.0,
            6.0,
        ),
    ] {
        let mut own = standing_clips();
        own.extend(both_slots("mw0", 15, 0.3));
        own.extend(both_slots("ma0", 13, 1.0));
        let mut play = Play::new(own, Vec::new(), routines.clone());
        play.act(kind, u32::from_le_bytes(*id), None);
        assert_eq!(play.until_start(0, clip).units, units, "{clip}");
        let pose = play.newest(0).unwrap();
        assert_eq!(pose.outgoing_duration, out, "{clip}");
        assert_eq!(pose.requested_loops, 0, "{clip} holds until the finish");
    }
}

#[test]
fn the_stage_a_wind_up_settles_into_brings_its_own_times() {
    let stages = [(0, b"mi0?", 28, (16, 0), 1), (28, b"mi1?", 99, (0, 10), 17)].map(
        |(at, clip, duration, blend, loops)| Authored {
            at,
            clip,
            duration,
            blend,
            loops,
        },
    );
    let mut own = standing_clips();
    own.extend(both_slots("mi0", 8, 0.5));
    own.extend(both_slots("mi1", 26, 0.5));
    let mut play = Play::new(own, Vec::new(), vec![routine(b"cait", &stages)]);
    play.act(
        ffxi_proto::melee::CATEGORY_ITEM_START,
        u32::from_le_bytes(*b"cait"),
        None,
    );
    assert_eq!(play.until_start(0, "mi00").units, 16.0);
    assert_eq!(play.until_start(0, "mi10").units, CUT);
    assert_eq!(play.newest(0).unwrap().outgoing_duration, 10.0);
}

/// The last clip of a window that ended while the queue still had one frame of it to play.
fn assert_ended_early(start: &Start) {
    assert_eq!(start.replaced.remaining_loops, 1, "the clip still plays");
}

#[test]
fn a_draw_or_sheathe_window_that_ends_early_still_leaves_over_its_own_time() {
    for blend in [(8, 8), (10, 20)] {
        let mut play = Play::new(
            standing_clips(),
            weapon_clips(),
            vec![
                once(b"in 0", b"ind?", 72, blend),
                once(b"out0", b"otd?", 72, blend),
            ],
        );
        for (engaged, clip, next, rate) in
            [(true, "ind0", "btl0", 0.35), (false, "otd0", "idl0", 0.25)]
        {
            play.engaged = engaged;
            play.until_start(0, clip);
            play.lag_the_queue();
            let start = play.until_start(0, next);
            assert_ended_early(&start);
            assert_eq!(start.units, f32::from(blend.1), "{clip} to {next}");
            assert_eq!(start.key, rate, "{next} starts on its first key");
            play.run(30);
        }
    }
}

#[test]
fn a_stand_up_that_ends_early_still_leaves_over_its_own_time() {
    for (pose, last, out) in [
        (PoseState::Heal, "rx20", 20.0),
        (PoseState::Sit, "si20", 10.0),
    ] {
        let mut play = Play::new(rest_clips(), Vec::new(), rest_routines());
        play.pose = pose;
        play.run(100);
        play.pose = PoseState::Idle;
        play.until_start(0, last);
        play.lag_the_queue();
        let start = play.until_start(0, "idl0");
        assert_ended_early(&start);
        assert_eq!((start.units, start.key), (out, 0.25), "{last}");
    }
}

#[test]
fn a_swing_that_ends_early_still_leaves_over_its_own_time() {
    // The rabbit's `ati2` authors no transition-out, so the stance cuts in.
    for (blend, units) in [((12, 20), 20.0), ((10, 0), CUT)] {
        let mut battle = weapon_clips();
        battle.extend(both_slots("at0", 50, 1.0));
        let mut play = Play::new(
            standing_clips(),
            battle,
            vec![once(b"ati0", b"at0?", 98, blend)],
        );
        play.engaged = true;
        play.run(20);
        play.swing();
        play.until_start(0, "at00");
        play.lag_the_queue();
        let start = play.until_start(0, "btl0");
        assert_ended_early(&start);
        assert_eq!((start.units, start.key), (units, 0.35));
    }
}

/// The status falls when the busy stage of the killing swing ends, 76 of the 98 units into its clip.
#[test]
fn a_sheathe_takes_the_pose_from_a_killing_swing_on_the_frame_it_starts() {
    let mut battle = weapon_clips();
    battle.extend(both_slots("at0", 50, 1.0));
    let mut play = Play::new(
        standing_clips(),
        battle,
        vec![
            once(b"ati0", b"at0?", 98, (12, 12)),
            once(b"out0", b"otd?", 72, (10, 20)),
        ],
    );
    play.engaged = true;
    play.run(20);
    play.swing();
    play.until_start(0, "at00");
    play.run(37);
    assert_eq!(play.newest(0).unwrap().clip.as_str(), "at00");
    play.engaged = false;
    play.run(1);
    for slot in 0..2 {
        let node = play.newest(slot).unwrap();
        assert_eq!(node.clip.as_str(), format!("otd{slot}"));
    }
    play.run(30);
    assert_eq!(play.newest(0).unwrap().clip.as_str(), "otd0");
}

/// The key a clip of `keys` keys at `rate` shows on the frame it starts in phase with
/// `replaced`, a clip of `old_keys` keys at `old_rate` (`rule.proof.aligned_start`).
fn in_phase(
    replaced: &MotionNodeState,
    (old_keys, old_rate): (f32, f32),
    (keys, rate): (f32, f32),
) -> f32 {
    let old_span = (old_keys - 1.0) / old_rate;
    let span = (keys - 1.0) / rate;
    let lead = 0.5 * rate * 16.0;
    let frames = ((replaced.key_clock + lead) * span / old_span).rem_euclid(span);
    (frames * rate + rate).rem_euclid(keys - 1.0)
}

fn assert_in_phase(start: &Start, old: (f32, f32), new: (f32, f32)) {
    assert_eq!(start.units, 16.0);
    let expected = in_phase(&start.replaced, old, new);
    assert!(
        (start.key - expected).abs() < 1e-3,
        "starts on {}, in phase is {expected}",
        start.key
    );
}

#[test]
fn a_base_pick_over_a_playing_clip_starts_in_phase_over_16_units() {
    let mut own = standing_clips();
    own.extend(both_slots("wlk", 19, 0.5));
    let mut play = Play::new(own, Vec::new(), Vec::new());
    play.pose = PoseState::Walk;
    let start = play.until_start(0, "wlk0");
    assert_in_phase(&start, (15.0, 0.25), (19.0, 0.5));
    play.run(20);
    play.pose = PoseState::Idle;
    let start = play.until_start(0, "idl0");
    assert_in_phase(&start, (19.0, 0.5), (15.0, 0.25));
    assert_eq!(play.newest(1).unwrap().key_clock, start.key);
}

#[test]
fn a_base_pick_starts_an_empty_slot_on_its_first_key() {
    let mut own = vec![paced_clip("idl0", 15, 0.25)];
    own.extend(both_slots("wlk", 19, 0.5));
    let mut play = Play::new(own, Vec::new(), Vec::new());
    assert!(play.newest(1).is_none());
    play.pose = PoseState::Walk;
    play.until_start(0, "wlk0");
    assert_eq!(play.newest(1).unwrap().key_clock, 0.5);
}

#[test]
fn an_interrupted_cast_pose_hands_over_in_phase() {
    let mut own = standing_clips();
    own.extend(both_slots("mw0", 15, 0.3));
    let routines = vec![once(b"cawh", b"mw0?", 93, (16, 10))];
    let mut play = Play::new(own, Vec::new(), routines);
    play.act(MAGIC_START_CATEGORY, u32::from_le_bytes(*b"cawh"), None);
    play.run(30);
    play.act(MAGIC_START_CATEGORY, u32::from_le_bytes(*b"spwh"), None);
    let start = play.until_start(0, "idl0");
    assert_in_phase(&start, (15.0, 0.3), (15.0, 0.25));
}

#[test]
fn a_run_that_interrupts_a_swing_starts_in_phase() {
    let mut own = standing_clips();
    own.extend(both_slots("run", 13, 0.5));
    let mut battle = weapon_clips();
    battle.extend(both_slots("at0", 50, 1.0));
    let mut play = Play::new(own, battle, Vec::new());
    play.engaged = true;
    play.run(20);
    play.actor.begin_swing_motion(
        DatId::from_str("at0?"),
        CompletionMotion {
            local_clips: &[],
            duration_frames: 98.0,
            max_loops: 1,
            transition_in: HalfFrames::from_dat(12),
            transition_out: HalfFrames::from_dat(20),
            clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
        },
    );
    play.run(10);
    play.pose = PoseState::Run;
    let start = play.until_start(0, "run0");
    assert_eq!(start.replaced.clip.as_str(), "at00");
    assert_in_phase(&start, (50.0, 1.0), (13.0, 0.5));
}

/// The w295 case: a turn's `idl0` still plays on slot 0 and leaves over 30 units, and the draw
/// that slot 1 has finished leaves over 20.
#[test]
fn a_draw_finished_on_slot_1_gives_the_stance_the_longer_time_of_both_slots() {
    for lags in [false, true] {
        let mut play = Play::new(
            standing_clips(),
            weapon_clips(),
            vec![once(b"in 0", b"ind?", 72, (10, 20))],
        );
        play.engaged = true;
        play.run(2);
        play.actor.begin_turn_motion(
            DatId::from_str("idl?"),
            CompletionMotion {
                local_clips: &[],
                duration_frames: 240.0,
                max_loops: 1,
                transition_in: HalfFrames::from_dat(30),
                transition_out: HalfFrames::from_dat(30),
                clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
            },
        );
        if lags {
            play.lag_the_queue();
        }
        let start = play.until_start(0, "btl0");
        assert_eq!(start.replaced.clip.as_str(), "idl0");
        assert!(start.replaced.remaining_loops > 0, "idl0 still plays");
        assert_eq!((start.units, start.key), (30.0, 0.35));
        let upper = play.newest(1).unwrap();
        assert_eq!(upper.clip.as_str(), "btl1");
        assert_eq!(upper.ramp_remaining + FRAME_UNITS, 30.0);
    }
}

/// Starts a Motion stage of a turn routine that blends in and out over 30 units.
fn begin_turn(play: &mut Play, clip: &str, units: f32) {
    play.actor.begin_turn_motion(
        DatId::from_str(clip),
        CompletionMotion {
            local_clips: &[],
            duration_frames: units,
            max_loops: 1,
            transition_in: HalfFrames::from_dat(30),
            transition_out: HalfFrames::from_dat(30),
            clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
        },
    );
}

/// An armed model at rest whose turn routine has just started its `idl?`, a pass of 120 frames.
fn turned_at_rest() -> Play {
    let mut own = standing_clips();
    own.extend(both_slots("wlk", 19, 0.5));
    let draw = once(b"in 0", b"ind?", 72, (10, 20));
    let mut play = Play::new(own, weapon_clips(), vec![draw]);
    begin_turn(&mut play, "wlk?", 48.0);
    play.run(7);
    begin_turn(&mut play, "idl?", 240.0);
    play.run(1);
    play
}

#[test]
fn a_turn_at_rest_plays_its_idle_on_both_slots() {
    let mut play = turned_at_rest();
    let started = [0, 1].map(|slot| play.newest(slot).unwrap());
    for (slot, node) in started.iter().enumerate() {
        assert_eq!(node.clip.as_str(), format!("idl{slot}"));
        assert_eq!(node.requested_loops, 1);
    }
    play.run(100);
    for (slot, node) in started.iter().enumerate() {
        assert_eq!(play.newest(slot).unwrap().id, node.id, "slot {slot}");
    }
}

/// An engage whose turn starts `wait` frames after an earlier turn's idle. The second turn's
/// `idl?` takes slot 0 only, and empties slot 1 when a clip there, incoming or outgoing, has
/// played out (docs/engage-turn-slot-1-rule-implement-084c-w721-20261226.json).
#[test]
fn a_turn_over_the_draw_empties_slot_1_when_a_clip_there_has_played_out() {
    let mut seen = [false; 2];
    for wait in 100..=120 {
        let mut play = turned_at_rest();
        play.run(wait);
        begin_turn(&mut play, "wlk?", 48.0);
        play.run(3);
        play.engaged = true;
        play.run(4);
        assert_eq!(play.newest(1).unwrap().clip.as_str(), "ind1");
        let played_out = play
            .actor
            .prepared_motions()
            .unwrap()
            .nodes(role(1))
            .any(|node| node.remaining_loops < 0);
        begin_turn(&mut play, "idl?", 240.0);
        play.run(1);
        assert_eq!(play.newest(1).is_none(), played_out, "wait {wait}");
        seen[usize::from(played_out)] = true;

        let start = play.until_start(0, "btl0");
        assert_eq!(start.replaced.clip.as_str(), "idl0");
        if played_out {
            assert_eq!(start.units, 16.0, "wait {wait}");
            assert!((start.key - 1.98).abs() < 0.1, "key {}", start.key);
        } else {
            assert_eq!((start.units, start.key), (30.0, 0.35), "wait {wait}");
        }
    }
    assert_eq!(seen, [true; 2], "both cases are covered");
}

/// The w316 case: a travelling swing holds slot 1 only, and its end restarts the stance.
#[test]
fn a_swing_finished_on_slot_1_restarts_the_stance_over_its_own_time() {
    let mut battle = weapon_clips();
    battle.push(paced_clip("amb1", 35, 1.0));
    let routines = vec![once(b"ati0", b"amb?", 68, (10, 20))];
    let mut play = Play::new(standing_clips(), battle, routines);
    play.engaged = true;
    play.run(20);
    play.swing();
    play.until_start(1, "amb1");
    let start = play.until_start(0, "btl0");
    assert_eq!(start.replaced.clip.as_str(), "btl0");
    assert_eq!((start.units, start.key), (20.0, 0.35));
}

/// Keys the newest clip of `slot` advances in one frame.
fn keys_per_frame(play: &mut Play, slot: usize) -> f32 {
    let before = play.newest(slot).expect("a clip");
    play.run(1);
    let after = play.newest(slot).expect("a clip");
    assert_eq!(before.id, after.id);
    after.key_clock - before.key_clock
}

/// One pass of a rest clip fits its stage: 14 keys in 93 units for `rx1?`, 0.3011 keys a frame in
/// the reference. The other stages author their clips' natural lengths.
#[test]
fn a_rest_clip_plays_one_pass_in_its_stage_time() {
    for (routines, looped) in [(rest_routines(), 28.0 / 93.0), (Vec::new(), 0.25)] {
        let mut play = Play::new(rest_clips(), Vec::new(), routines);
        for (pose, clip, rate) in [
            (PoseState::Heal, "rx00", 0.5),
            (PoseState::Heal, "rx10", looped),
            (PoseState::Idle, "rx20", 0.5),
        ] {
            play.pose = pose;
            play.until_start(0, clip);
            for slot in 0..2 {
                let keys = keys_per_frame(&mut play, slot);
                assert!(
                    (keys - rate).abs() < 1e-4,
                    "{clip} slot {slot} plays {keys} keys a frame, not {rate}"
                );
            }
        }
    }
}

/// A stage longer than its clip stretches the stand-up, and the window waits for it.
#[test]
fn a_fitted_stand_up_plays_to_its_last_key() {
    let mut routines = rest_routines();
    routines.push(once(b"res2", b"rx2?", 84, (10, 20)));
    let mut play = Play::new(rest_clips(), Vec::new(), routines);
    play.pose = PoseState::Heal;
    play.run(40);
    play.pose = PoseState::Idle;
    play.until_start(0, "rx20");
    let start = play.until_start(0, "idl0");
    assert_eq!(start.replaced.clip.as_str(), "rx20");
    assert!(
        start.replaced.key_clock > 13.0,
        "the stand-up ends on key {}",
        start.replaced.key_clock
    );
}
