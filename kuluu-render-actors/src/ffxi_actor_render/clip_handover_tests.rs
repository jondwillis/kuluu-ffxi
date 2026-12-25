//! How long one clip takes to hand a slot to the next, and the key the next clip starts on
//! (docs/clip-handover-blend-static-implement-084c-w346-20261224.json). One unit is 1/60 s, and
//! the clips and stage values here are the ones that record lists.

use super::baseline_motion_tests::{baseline_actor, frame, step};
use super::engage_turn_tests::paced_clip;
use super::pose_resolution_tests::synth_routines;
use super::prepared_motion_tests::role;
use super::*;
use ffxi_actor::motion_queue::MotionNodeState;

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
